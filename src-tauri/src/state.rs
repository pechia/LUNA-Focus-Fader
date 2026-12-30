//! Application runtime state bridging `focus-fader-core`, OS audio backend,
//! WinEvent focus hook, config persistence, and Tauri IPC/tray updates.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use focus_fader_core::config::{
    sanitize_delay_seconds, sanitize_duck_percent, sanitize_fade_duration_ms, AppConfig,
    BackgroundMode, ConfigStore, DisplayMode, Language, SaveOutcome, ThemeId, WriteMode,
    DEFAULT_FADE_DURATION_MS,
};
use focus_fader_core::engine::{FocusFaderEngine, Foreground, PlannedAction, SessionSnapshot};
use focus_fader_core::grouping::{aggregate_sessions_by_app, app_session_id, RawSessionEntry};
use focus_fader_core::names::normalize_exe_name;
use focus_fader_core::ownership::{AudioState, SessionKey};
use serde::{Deserialize, Serialize};

use crate::audio::{AudioBackend, AudioSnapshot};
use crate::platform::focus_hook::ForegroundEventQueue;
use crate::platform::icon_extract::IconCache;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy)]
pub enum WakeReason {
    FocusChanged,
    AudioTopologyOrSession,
    ConfigUpdated,
    PanelVisibilityChanged,
    Shutdown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputDeviceDto {
    pub device_id: String,
    pub friendly_name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MasterOutputDto {
    pub device_id: String,
    pub friendly_name: String,
    /// Master device volume in integer percentage (`0..=100`, from `IAudioEndpointVolume`).
    pub volume_percent: u8,
    pub muted: bool,
    pub devices: Vec<OutputDeviceDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionItemDto {
    pub id: String,
    pub device_id: String,
    pub instance_id: String,
    pub pid: u32,
    pub exe_name: String,
    pub display_name: String,
    pub device_name: String,
    pub icon_data_url: Option<String>,
    pub volume_percent: u8,
    pub muted: bool,
    pub peak: f32,
    pub is_playing: bool,
    pub is_foreground: bool,
    pub linked: bool,
    pub mode: String,
    pub duck_percent: u8,
    pub delay_enabled: bool,
    pub delay_seconds: u32,
    /// True while this tool is actively ducking or muting this session in the background.
    pub automation_active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyConfigDto {
    pub open_panel: String,
    pub toggle_pause: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub language: String,
    pub theme: String,
    pub display_mode: String,
    pub always_on_top: bool,
    pub edge_hover_enabled: bool,
    pub fade_enabled: bool,
    pub fade_duration_ms: u32,
    pub launch_at_startup: bool,
    pub startup_prompt_dismissed: bool,
    pub check_updates_on_startup: bool,
    pub paused: bool,
    pub pause_until_epoch_ms: Option<u64>,
    pub hotkeys: HotkeyConfigDto,
    pub app_version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerSnapshotDto {
    pub master: MasterOutputDto,
    pub sessions: Vec<SessionItemDto>,
    pub settings: SettingsDto,
    pub now_epoch_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatchDto {
    pub language: Option<String>,
    pub theme: Option<String>,
    pub display_mode: Option<String>,
    pub always_on_top: Option<bool>,
    pub edge_hover_enabled: Option<bool>,
    pub fade_enabled: Option<bool>,
    pub fade_duration_ms: Option<u32>,
    pub launch_at_startup: Option<bool>,
    pub startup_prompt_dismissed: Option<bool>,
    pub check_updates_on_startup: Option<bool>,
    pub hotkey_open_panel: Option<String>,
    pub hotkey_toggle_pause: Option<String>,
}

pub struct RuntimeInner {
    pub store: ConfigStore,
    pub config: AppConfig,
    pub engine: FocusFaderEngine,
    pub last_foreground: Option<Foreground>,
    pub session_key_index: HashMap<String, Vec<SessionKey>>,
    pub last_snapshot: AudioSnapshot,
    pub shutdown_done: bool,
}

impl RuntimeInner {
    fn save_config(&mut self, mode: WriteMode) {
        save_config_safely(&mut self.store, &self.config, mode);
    }
}

pub struct AppRuntime {
    pub inner: Mutex<RuntimeInner>,
    pub audio: Box<dyn AudioBackend>,
    pub icons: IconCache,
    pub fg_queue: Arc<ForegroundEventQueue>,
    pub panel_visible: AtomicBool,
    pub wake_tx: Mutex<Option<mpsc::Sender<WakeReason>>>,
}

impl AppRuntime {
    pub fn new(
        config_path: PathBuf,
        audio: Box<dyn AudioBackend>,
        fg_queue: Arc<ForegroundEventQueue>,
    ) -> Self {
        let mut store = ConfigStore::new(config_path);
        let config = match store.load_or_repair() {
            Ok(mut outcome) => {
                // First-ever launch: default to Japanese, except if Windows UI language is English.
                if outcome.created_default
                    && outcome.quarantined_path.is_none()
                    && is_os_ui_language_english()
                {
                    outcome.config.language = Language::En;
                    save_config_safely(&mut store, &outcome.config, WriteMode::Full);
                }
                outcome.config
            }
            Err(_) => AppConfig::default(),
        };

        // Sync startup registry on boot only if explicitly enabled in persisted config.
        if config.launch_at_startup {
            let _ = crate::platform::startup::sync_launch_at_startup(true);
        }

        let engine = FocusFaderEngine::from_config(&config);
        let initial_fg = crate::platform::process::current_foreground_process()
            .filter(|fg| fg.pid != std::process::id());

        Self {
            inner: Mutex::new(RuntimeInner {
                store,
                config,
                engine,
                last_foreground: initial_fg,
                session_key_index: HashMap::new(),
                last_snapshot: AudioSnapshot::default(),
                shutdown_done: false,
            }),
            audio,
            icons: IconCache::default(),
            fg_queue,
            panel_visible: AtomicBool::new(false),
            wake_tx: Mutex::new(None),
        }
    }

    pub fn attach_waker(&self, tx: mpsc::Sender<WakeReason>) {
        if let Ok(mut guard) = self.wake_tx.lock() {
            *guard = Some(tx);
        }
    }

    pub fn wake(&self, reason: WakeReason) {
        if let Ok(guard) = self.wake_tx.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.send(reason);
            }
        }
    }

    pub fn set_panel_visible(&self, visible: bool) {
        self.panel_visible.store(visible, Ordering::Release);
        self.wake(WakeReason::PanelVisibilityChanged);
    }

    pub fn is_panel_visible(&self) -> bool {
        self.panel_visible.load(Ordering::Acquire)
    }

    /// Runs a full reconciliation tick (external config reload, focus queue drain,
    /// Core Audio snapshot, pure engine planning, OS audio execution, recovery marker save).
    /// When `on_pre_fade` is provided and the panel is visible, emits a target-state preview
    /// snapshot right before audio fades start so the UI fader bar animates in sync with the
    /// actual 150–250ms volume fade instead of jumping after the fade completes.
    /// Returns `(MixerSnapshotDto, pause_state_changed, has_deferred_restore)`.
    pub fn tick_reconcile<F>(&self, on_pre_fade: F) -> (MixerSnapshotDto, bool, bool)
    where
        F: FnOnce(&MixerSnapshotDto),
    {
        let now_ms = now_epoch_ms();
        let own_pid = std::process::id();
        let (intermediates, queued_latest) = self.fg_queue.drain_coalesced();
        let intermediates: Vec<Foreground> = intermediates
            .into_iter()
            .filter(|fg| fg.pid != own_pid)
            .collect();
        let polled_fg = queued_latest
            .filter(|fg| fg.pid != own_pid)
            .or_else(|| {
                crate::platform::process::current_foreground_process()
                    .filter(|fg| fg.pid != own_pid)
            });

        let audio_snap = self.audio.snapshot();
        let core_sessions: Vec<SessionSnapshot> = audio_snap
            .sessions
            .iter()
            .map(|s| SessionSnapshot {
                key: s.key.clone(),
                exe_name: s.exe_name.clone(),
                state: s.state,
                is_playing: s.is_playing,
            })
            .collect();

        let (plan, prev_paused, pre_fade_dto) = {
            let Ok(mut inner) = self.inner.lock() else {
                return (self.build_empty_dto(now_ms), false, false);
            };
            // Check for external config file edits.
            if let Ok(Some(reloaded)) = inner.store.reload_if_changed_externally() {
                inner.config = reloaded;
            }
            if let Some(fg) = polled_fg {
                inner.last_foreground = Some(fg);
            }
            let fg_clone = inner.last_foreground.clone();
            let prev_paused = inner.config.paused;

            // Split borrow: config and engine live in the same struct.
            let RuntimeInner {
                ref mut config,
                ref mut engine,
                ..
            } = *inner;
            let plan = engine.reconcile(
                config,
                now_ms,
                fg_clone.as_ref(),
                &intermediates,
                &core_sessions,
            );

            let pre_fade_dto = if !plan.actions.is_empty() && self.is_panel_visible() {
                let mut preview_snap = audio_snap.clone();
                for action in &plan.actions {
                    match action {
                        PlannedAction::ApplyDuck {
                            key, target_volume, ..
                        }
                        | PlannedAction::UpdateDuck {
                            key, target_volume, ..
                        } => {
                            if let Some(s) = preview_snap.sessions.iter_mut().find(|s| &s.key == key)
                            {
                                s.state.volume = *target_volume;
                                s.state.muted = false;
                            }
                        }
                        PlannedAction::ApplyMute { key, .. } => {
                            if let Some(s) = preview_snap.sessions.iter_mut().find(|s| &s.key == key)
                            {
                                s.state.muted = true;
                            }
                        }
                        PlannedAction::Restore { key, target, .. }
                        | PlannedAction::CrashRecover { key, target, .. } => {
                            if let Some(s) = preview_snap.sessions.iter_mut().find(|s| &s.key == key)
                            {
                                s.state.volume = target.volume;
                                s.state.muted = target.muted;
                            }
                        }
                    }
                }
                Some(self.build_dto_locked(&inner, &preview_snap, now_ms))
            } else {
                None
            };

            (plan, prev_paused, pre_fade_dto)
        };

        if let Some(ref dto) = pre_fade_dto {
            on_pre_fade(dto);
        }

        // Execute planned audio actions outside the mutex lock so smooth fades never block IPC.
        let mut results: Vec<(PlannedAction, AudioState)> = Vec::with_capacity(plan.actions.len());
        for action in &plan.actions {
            let outcome = match action {
                PlannedAction::ApplyDuck {
                    key,
                    target_volume,
                    fade,
                    duration_ms,
                    ..
                }
                | PlannedAction::UpdateDuck {
                    key,
                    target_volume,
                    fade,
                    duration_ms,
                    ..
                } => self.audio.fade_session_volume(
                    key,
                    *target_volume,
                    Some(false),
                    *fade,
                    *duration_ms,
                ),
                PlannedAction::ApplyMute { key, original, .. } => {
                    let res = self.audio.fade_session_volume(
                        key,
                        0.0,
                        Some(true),
                        true,
                        DEFAULT_FADE_DURATION_MS,
                    );
                    match res {
                        Ok(post_state) if post_state.muted => {
                            // Restore the pre-mute volume scalar while muted (silent) so the
                            // session never sits at 0% volume if unmuted via Windows mixer or
                            // carried over across process restarts.
                            self.audio
                                .set_session_volume(key, original.volume)
                                .or(Ok(post_state))
                        }
                        other => other,
                    }
                }
                PlannedAction::Restore {
                    key,
                    target,
                    fade,
                    duration_ms,
                    ..
                } => self.audio.fade_session_volume(
                    key,
                    target.volume,
                    Some(target.muted),
                    *fade,
                    *duration_ms,
                ),
                PlannedAction::CrashRecover { key, target, .. } => self
                    .audio
                    .fade_session_volume(key, target.volume, Some(target.muted), false, 0),
            };
            if let Ok(post_state) = outcome {
                results.push((action.clone(), post_state));
            }
        }

        // Refresh audio snapshot if we modified any sessions so UI gets post-write state immediately.
        let final_snap = if !results.is_empty() {
            self.audio.snapshot()
        } else {
            audio_snap
        };

        let mut pause_changed = false;
        let dto = {
            let Ok(mut inner) = self.inner.lock() else {
                return (self.build_empty_dto(now_ms), false, plan.has_deferred_restore);
            };
            let mut markers_dirty = false;
            {
                let RuntimeInner {
                    ref mut config,
                    ref mut engine,
                    ..
                } = *inner;
                for (action, post_state) in &results {
                    if engine.confirm_action(config, action, *post_state) {
                        markers_dirty = true;
                    }
                }
                for exe in &plan.clear_recovery_markers {
                    if config.set_recovery_marker(exe, false, None, None) {
                        markers_dirty = true;
                    }
                }
            }

            if plan.auto_resumed || inner.config.paused != prev_paused {
                pause_changed = true;
                inner.save_config(WriteMode::Full);
            } else if markers_dirty {
                inner.save_config(WriteMode::RecoveryMarkersOnly);
            }

            inner.session_key_index.clear();
            for s in &final_snap.sessions {
                inner
                    .session_key_index
                    .entry(app_session_id(&s.exe_name))
                    .or_default()
                    .push(s.key.clone());
            }
            inner.last_snapshot = final_snap.clone();

            self.build_dto_locked(&inner, &final_snap, now_ms)
        };

        (dto, pause_changed, plan.has_deferred_restore)
    }

    /// Lightweight UI snapshot refresh (reads Core Audio & builds DTO without mutating automation).
    pub fn build_ui_snapshot(&self) -> MixerSnapshotDto {
        let now_ms = now_epoch_ms();
        let snap = self.audio.snapshot();
        let Ok(mut inner) = self.inner.lock() else {
            return self.build_empty_dto(now_ms);
        };
        inner.session_key_index.clear();
        for s in &snap.sessions {
            inner
                .session_key_index
                .entry(app_session_id(&s.exe_name))
                .or_default()
                .push(s.key.clone());
        }
        inner.last_snapshot = snap.clone();
        self.build_dto_locked(&inner, &snap, now_ms)
    }

    pub fn set_master_volume(&self, volume_percent: u8) -> Result<(), String> {
        let scalar = (volume_percent.min(100) as f32) / 100.0;
        self.audio.set_master_volume(scalar)?;
        self.wake(WakeReason::AudioTopologyOrSession);
        Ok(())
    }

    pub fn set_master_mute(&self, muted: bool) -> Result<(), String> {
        self.audio.set_master_mute(muted)?;
        self.wake(WakeReason::AudioTopologyOrSession);
        Ok(())
    }

    pub fn set_default_output_device(&self, device_id: &str) -> Result<MixerSnapshotDto, String> {
        self.audio.set_default_output_device(device_id)?;
        self.wake(WakeReason::AudioTopologyOrSession);
        Ok(self.build_ui_snapshot())
    }

    pub fn set_manual_volume(&self, session_id: &str, volume_percent: u8) -> Result<(), String> {
        let keys = {
            let mut inner = self.inner.lock().map_err(|_| "lock error".to_string())?;
            let keys = inner
                .session_key_index
                .get(session_id)
                .cloned()
                .filter(|v| !v.is_empty())
                .ok_or_else(|| "session not found".to_string())?;
            let fallback_exe = session_id.strip_prefix("app:").unwrap_or_default().to_string();
            let mut cleared_any = false;
            for key in &keys {
                let exe = inner
                    .last_snapshot
                    .sessions
                    .iter()
                    .find(|s| &s.key == key)
                    .map(|s| s.exe_name.clone())
                    .unwrap_or_else(|| fallback_exe.clone());
                inner.engine.on_manual_ui_adjustment(key, &exe);
                if !exe.is_empty() && !inner.engine.ownership().has_owned_for_exe(&exe) {
                    if inner.config.set_recovery_marker(&exe, false, None, None) {
                        cleared_any = true;
                    }
                }
            }
            if cleared_any {
                inner.save_config(WriteMode::RecoveryMarkersOnly);
            }
            keys
        };
        let scalar = (volume_percent.min(100) as f32) / 100.0;
        let should_unmute = volume_percent > 0;
        let mut last_err = None;
        let mut any_ok = false;
        for key in &keys {
            if should_unmute {
                let _ = self.audio.set_session_mute(key, false);
            }
            match self.audio.set_session_volume(key, scalar) {
                Ok(_) => any_ok = true,
                Err(e) => last_err = Some(e),
            }
        }
        if any_ok {
            self.wake(WakeReason::AudioTopologyOrSession);
            Ok(())
        } else {
            Err(last_err.unwrap_or_else(|| "session not found".to_string()))
        }
    }

    pub fn set_manual_mute(&self, session_id: &str, muted: bool) -> Result<(), String> {
        let keys = {
            let mut inner = self.inner.lock().map_err(|_| "lock error".to_string())?;
            let keys = inner
                .session_key_index
                .get(session_id)
                .cloned()
                .filter(|v| !v.is_empty())
                .ok_or_else(|| "session not found".to_string())?;
            let fallback_exe = session_id.strip_prefix("app:").unwrap_or_default().to_string();
            let mut cleared_any = false;
            for key in &keys {
                let exe = inner
                    .last_snapshot
                    .sessions
                    .iter()
                    .find(|s| &s.key == key)
                    .map(|s| s.exe_name.clone())
                    .unwrap_or_else(|| fallback_exe.clone());
                inner.engine.on_manual_ui_adjustment(key, &exe);
                if !exe.is_empty() && !inner.engine.ownership().has_owned_for_exe(&exe) {
                    if inner.config.set_recovery_marker(&exe, false, None, None) {
                        cleared_any = true;
                    }
                }
            }
            if cleared_any {
                inner.save_config(WriteMode::RecoveryMarkersOnly);
            }
            keys
        };
        let mut last_err = None;
        let mut any_ok = false;
        for key in &keys {
            match self.audio.set_session_mute(key, muted) {
                Ok(_) => any_ok = true,
                Err(e) => last_err = Some(e),
            }
        }
        if any_ok {
            self.wake(WakeReason::AudioTopologyOrSession);
            Ok(())
        } else {
            Err(last_err.unwrap_or_else(|| "session not found".to_string()))
        }
    }

    pub fn set_app_link(&self, exe_name: &str, linked: bool) -> Result<SettingsDto, String> {
        let settings = {
            let mut inner = self.inner.lock().map_err(|_| "lock error".to_string())?;
            let mut rule = inner.config.effective_rule(exe_name);
            rule.linked = linked;
            inner.config.upsert_rule(rule);
            inner.save_config(WriteMode::Full);
            settings_dto_from(&inner.config)
        };
        self.wake(WakeReason::ConfigUpdated);
        Ok(settings)
    }

    pub fn set_app_mode(&self, exe_name: &str, mode_str: &str) -> Result<SettingsDto, String> {
        let settings = {
            let mut inner = self.inner.lock().map_err(|_| "lock error".to_string())?;
            let mut rule = inner.config.effective_rule(exe_name);
            let parsed = BackgroundMode::from_str_lossy(mode_str);
            // Mode selection never mutates LINK state; LINK is only toggled explicitly by the user.
            rule.mode = if parsed == BackgroundMode::Off {
                BackgroundMode::Duck
            } else {
                parsed
            };
            inner.config.upsert_rule(rule);
            inner.save_config(WriteMode::Full);
            settings_dto_from(&inner.config)
        };
        self.wake(WakeReason::ConfigUpdated);
        Ok(settings)
    }

    pub fn set_app_duck_percent(
        &self,
        exe_name: &str,
        duck_percent: u8,
    ) -> Result<SettingsDto, String> {
        let settings = {
            let mut inner = self.inner.lock().map_err(|_| "lock error".to_string())?;
            let mut rule = inner.config.effective_rule(exe_name);
            rule.duck_percent = sanitize_duck_percent(duck_percent);
            inner.config.upsert_rule(rule);
            inner.save_config(WriteMode::Full);
            settings_dto_from(&inner.config)
        };
        self.wake(WakeReason::ConfigUpdated);
        Ok(settings)
    }

    pub fn set_app_delay_enabled(
        &self,
        exe_name: &str,
        delay_enabled: bool,
    ) -> Result<SettingsDto, String> {
        let settings = {
            let mut inner = self.inner.lock().map_err(|_| "lock error".to_string())?;
            let mut rule = inner.config.effective_rule(exe_name);
            rule.delay_enabled = delay_enabled;
            inner.config.upsert_rule(rule);
            inner.save_config(WriteMode::Full);
            settings_dto_from(&inner.config)
        };
        self.wake(WakeReason::ConfigUpdated);
        Ok(settings)
    }

    pub fn set_app_delay_seconds(
        &self,
        exe_name: &str,
        delay_seconds: u32,
    ) -> Result<SettingsDto, String> {
        let settings = {
            let mut inner = self.inner.lock().map_err(|_| "lock error".to_string())?;
            let mut rule = inner.config.effective_rule(exe_name);
            rule.delay_seconds = sanitize_delay_seconds(delay_seconds);
            inner.config.upsert_rule(rule);
            inner.save_config(WriteMode::Full);
            settings_dto_from(&inner.config)
        };
        self.wake(WakeReason::ConfigUpdated);
        Ok(settings)
    }

    pub fn set_pause(
        &self,
        paused: bool,
        duration_minutes: Option<u32>,
    ) -> Result<SettingsDto, String> {
        let settings = {
            let mut inner = self.inner.lock().map_err(|_| "lock error".to_string())?;
            inner.config.paused = paused;
            inner.config.pause_until_epoch_ms = if paused {
                duration_minutes.map(|mins| now_epoch_ms() + (mins as u64) * 60_000)
            } else {
                None
            };
            inner.save_config(WriteMode::Full);
            settings_dto_from(&inner.config)
        };
        self.wake(WakeReason::ConfigUpdated);
        Ok(settings)
    }

    pub fn toggle_pause(&self) -> Result<SettingsDto, String> {
        let currently_paused = self
            .inner
            .lock()
            .map(|i| i.config.paused)
            .unwrap_or(false);
        self.set_pause(!currently_paused, None)
    }

    pub fn apply_settings_patch(
        &self,
        patch: SettingsPatchDto,
    ) -> Result<(SettingsDto, bool, bool, bool), String> {
        let mut display_changed = false;
        let mut hotkeys_changed = false;
        let mut language_changed = false;
        let mut startup_target: Option<bool> = None;

        let settings = {
            let mut inner = self.inner.lock().map_err(|_| "lock error".to_string())?;
            if let Some(lang) = patch.language {
                let next = Language::from_str_lossy(&lang);
                if inner.config.language != next {
                    inner.config.language = next;
                    language_changed = true;
                }
            }
            if let Some(t) = patch.theme {
                inner.config.theme = ThemeId::from_str_lossy(&t);
            }
            if let Some(dm) = patch.display_mode {
                let next = DisplayMode::from_str_lossy(&dm);
                if inner.config.display_mode != next {
                    inner.config.display_mode = next;
                    display_changed = true;
                }
            }
            if let Some(aot) = patch.always_on_top {
                if inner.config.always_on_top != aot {
                    inner.config.always_on_top = aot;
                    display_changed = true;
                }
            }
            if let Some(eh) = patch.edge_hover_enabled {
                inner.config.edge_hover_enabled = eh;
            }
            if patch.fade_enabled.is_some() {
                inner.config.fade_enabled = true;
            }
            if let Some(fd) = patch.fade_duration_ms {
                inner.config.fade_duration_ms = sanitize_fade_duration_ms(fd);
            }
            if let Some(ls) = patch.launch_at_startup {
                inner.config.launch_at_startup = ls;
                startup_target = Some(ls);
            }
            if let Some(dismissed) = patch.startup_prompt_dismissed {
                inner.config.startup_prompt_dismissed = dismissed;
            }
            if let Some(check_updates) = patch.check_updates_on_startup {
                inner.config.check_updates_on_startup = check_updates;
            }
            if let Some(hk_open) = patch.hotkey_open_panel {
                let cleaned = hk_open.trim().to_string();
                if inner.config.hotkeys.open_panel != cleaned {
                    inner.config.hotkeys.open_panel = cleaned;
                    hotkeys_changed = true;
                }
            }
            if let Some(hk_pause) = patch.hotkey_toggle_pause {
                let cleaned = hk_pause.trim().to_string();
                if inner.config.hotkeys.toggle_pause != cleaned {
                    inner.config.hotkeys.toggle_pause = cleaned;
                    hotkeys_changed = true;
                }
            }

            inner.save_config(WriteMode::Full);
            settings_dto_from(&inner.config)
        };

        if let Some(enable_startup) = startup_target {
            crate::platform::startup::sync_launch_at_startup(enable_startup)?;
        }

        self.wake(WakeReason::ConfigUpdated);
        Ok((settings, display_changed, hotkeys_changed, language_changed))
    }

    pub fn current_settings(&self) -> SettingsDto {
        self.inner
            .lock()
            .map(|i| settings_dto_from(&i.config))
            .unwrap_or_else(|_| settings_dto_from(&AppConfig::default()))
    }

    pub fn adaptive_poll_interval(&self, has_deferred_restore: bool) -> Duration {
        if self.is_panel_visible() {
            return Duration::from_millis(65);
        }
        if has_deferred_restore {
            return Duration::from_millis(90);
        }
        let ms = self
            .inner
            .lock()
            .map(|i| {
                if i.engine.needs_safety_polling(&i.config) {
                    i.config.polling_interval_ms
                } else {
                    // Idle with no linked rules: minimal heartbeat
                    5000
                }
            })
            .unwrap_or(3000);
        Duration::from_millis(ms as u64)
    }

    /// Cleanly restores every session owned by this tool once on application exit.
    pub fn shutdown_restore_all(&self) {
        let actions = {
            let Ok(mut inner) = self.inner.lock() else {
                return;
            };
            if inner.shutdown_done {
                return;
            }
            inner.shutdown_done = true;
            let RuntimeInner {
                ref mut config,
                ref mut engine,
                ref mut store,
                ..
            } = *inner;
            let actions = engine.plan_shutdown_restore(config);
            save_config_safely(store, config, WriteMode::Full);
            actions
        };

        for action in actions {
            if let PlannedAction::Restore { key, target, .. } = action {
                let _ = self
                    .audio
                    .fade_session_volume(&key, target.volume, Some(target.muted), false, 0);
            }
        }
        self.wake(WakeReason::Shutdown);
    }

    fn build_dto_locked(
        &self,
        inner: &RuntimeInner,
        snap: &AudioSnapshot,
        now_ms: u64,
    ) -> MixerSnapshotDto {
        let master = MasterOutputDto {
            device_id: snap.master.device_id.clone(),
            friendly_name: snap.master.friendly_name.clone(),
            volume_percent: (snap.master.volume * 100.0).round().clamp(0.0, 100.0) as u8,
            muted: snap.master.muted,
            devices: snap
                .output_devices
                .iter()
                .map(|d| OutputDeviceDto {
                    device_id: d.device_id.clone(),
                    friendly_name: d.friendly_name.clone(),
                    is_default: d.is_default,
                })
                .collect(),
        };

        let raw_entries: Vec<RawSessionEntry> = snap
            .sessions
            .iter()
            .map(|s| {
                let exe = normalize_exe_name(&s.exe_name);
                let is_foreground = inner
                    .last_foreground
                    .as_ref()
                    .map(|fg| fg.matches(s.key.pid, &exe))
                    .unwrap_or(false);
                RawSessionEntry {
                    key: s.key.clone(),
                    exe_name: exe,
                    display_name: s.display_name.clone(),
                    device_name: s.device_name.clone(),
                    exe_path: s.exe_path.clone(),
                    volume: s.state.volume,
                    muted: s.state.muted,
                    peak: s.peak,
                    is_playing: s.is_playing,
                    is_foreground,
                    automation_active: inner.engine.ownership().contains(&s.key),
                }
            })
            .collect();

        let aggregated = aggregate_sessions_by_app(&raw_entries);
        let sessions: Vec<SessionItemDto> = aggregated
            .into_iter()
            .map(|g| {
                let rule = inner.config.effective_rule(&g.exe_name);
                let icon_data_url = g
                    .exe_path
                    .as_deref()
                    .and_then(|path| self.icons.get_or_extract(path));
                SessionItemDto {
                    id: g.app_id,
                    device_id: g.representative_device_id,
                    instance_id: g.representative_instance_id,
                    pid: g.representative_pid,
                    exe_name: g.exe_name,
                    display_name: g.display_name,
                    device_name: g.device_name,
                    icon_data_url,
                    volume_percent: (g.volume * 100.0).round().clamp(0.0, 100.0) as u8,
                    muted: g.muted,
                    peak: g.peak,
                    is_playing: g.is_playing,
                    is_foreground: g.is_foreground,
                    linked: rule.linked,
                    mode: rule.mode.as_str().to_string(),
                    duck_percent: rule.duck_percent,
                    delay_enabled: rule.delay_enabled,
                    delay_seconds: rule.delay_seconds,
                    automation_active: g.automation_active,
                }
            })
            .collect();

        MixerSnapshotDto {
            master,
            sessions,
            settings: settings_dto_from(&inner.config),
            now_epoch_ms: now_ms,
        }
    }

    fn build_empty_dto(&self, now_ms: u64) -> MixerSnapshotDto {
        MixerSnapshotDto {
            master: MasterOutputDto {
                device_id: String::new(),
                friendly_name: "Default Output".to_string(),
                volume_percent: 100,
                muted: false,
                devices: Vec::new(),
            },
            sessions: Vec::new(),
            settings: settings_dto_from(&AppConfig::default()),
            now_epoch_ms: now_ms,
        }
    }
}

pub fn settings_dto_from(cfg: &AppConfig) -> SettingsDto {
    SettingsDto {
        language: cfg.language.as_str().to_string(),
        theme: cfg.theme.as_str().to_string(),
        display_mode: cfg.display_mode.as_str().to_string(),
        always_on_top: cfg.always_on_top,
        edge_hover_enabled: cfg.edge_hover_enabled,
        fade_enabled: cfg.fade_enabled,
        fade_duration_ms: cfg.fade_duration_ms,
        launch_at_startup: cfg.launch_at_startup,
        startup_prompt_dismissed: cfg.startup_prompt_dismissed,
        check_updates_on_startup: cfg.check_updates_on_startup,
        paused: cfg.paused,
        pause_until_epoch_ms: cfg.pause_until_epoch_ms,
        hotkeys: HotkeyConfigDto {
            open_panel: cfg.hotkeys.open_panel.clone(),
            toggle_pause: cfg.hotkeys.toggle_pause.clone(),
        },
        app_version: APP_VERSION.to_string(),
    }
}

fn save_config_safely(store: &mut ConfigStore, config: &AppConfig, mode: WriteMode) {
    match store.save(config, mode) {
        Ok(SaveOutcome::Saved) => {}
        Ok(SaveOutcome::ExternalConflict) => {
            // Respect external edits on disk by not clobbering blindly on lightweight writes;
            // on explicit Full UI saves, merge-save after refreshing stamp.
            if mode == WriteMode::Full {
                let _ = store.save_force(config, mode);
            }
        }
        Err(_) => {}
    }
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(windows)]
fn is_os_ui_language_english() -> bool {
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    // Primary language ID is lower 10 bits; 0x09 == LANG_ENGLISH.
    (lang_id & 0x03FF) == 0x09
}

#[cfg(not(windows))]
fn is_os_ui_language_english() -> bool {
    std::env::var("LANG")
        .map(|v| v.to_ascii_lowercase().starts_with("en"))
        .unwrap_or(false)
}
