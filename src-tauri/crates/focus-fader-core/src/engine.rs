//! Pure focus-linked audio automation engine (no OS dependencies).
//!
//! Responsibilities:
//! - Matches foreground window `(pid, exe_name)` against active audio sessions.
//! - Processes intermediate foreground transitions (rapid Alt+Tab history).
//! - Plans ducking, muting, immediate fade-restoration, timed pause (`pause_until`),
//!   and best-effort crash recovery on startup.
//! - Enforces the Non-Interference Principle via `OwnedSessionMap`.

use std::collections::{BTreeMap, BTreeSet};

use crate::config::{AppConfig, BackgroundMode};
use crate::names::{normalize_exe_name, same_exe_name};
use crate::ownership::{
    AppliedEffect, AudioState, ObservationOutcome, OwnedSession, OwnedSessionMap, RestoreDecision,
    SessionKey, VOLUME_TOLERANCE,
};

/// Foreground process observation from `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreground {
    pub pid: u32,
    pub exe_name: String,
}

impl Foreground {
    pub fn new(pid: u32, exe_name: impl Into<String>) -> Self {
        Self {
            pid,
            exe_name: normalize_exe_name(&exe_name.into()),
        }
    }

    /// Matches a live audio session by either PID or normalized executable name.
    /// Matching by exe name handles multi-process apps (e.g., Chromium/Electron
    /// or launchers where the window process and audio process have different PIDs).
    pub fn matches(&self, session_pid: u32, session_exe: &str) -> bool {
        if self.pid != 0 && self.pid == session_pid {
            return true;
        }
        same_exe_name(&self.exe_name, session_exe)
    }
}

/// Snapshot of a live audio session passed into the pure engine.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    pub key: SessionKey,
    pub exe_name: String,
    pub state: AudioState,
    pub is_playing: bool,
}

/// Concrete audio operation planned by the pure engine for the OS audio layer to execute.
#[derive(Debug, Clone, PartialEq)]
pub enum PlannedAction {
    /// Apply background ducking to `target_volume` with smooth fade.
    ApplyDuck {
        key: SessionKey,
        exe_name: String,
        original: AudioState,
        target_volume: f32,
        fade: bool,
        duration_ms: u32,
    },
    /// Update an already-owned ducked session to a new `target_volume` (e.g., user adjusted DUCK %).
    UpdateDuck {
        key: SessionKey,
        exe_name: String,
        target_volume: f32,
        fade: bool,
        duration_ms: u32,
    },
    /// Apply background mute (preserving volume scalar).
    ApplyMute {
        key: SessionKey,
        exe_name: String,
        original: AudioState,
    },
    /// Restore a session owned by this tool back to its pre-link `(volume, muted)` pair.
    Restore {
        key: SessionKey,
        exe_name: String,
        target: AudioState,
        fade: bool,
        duration_ms: u32,
    },
    /// Best-effort startup recovery of a session left modified after a prior crash.
    CrashRecover {
        key: SessionKey,
        exe_name: String,
        target: AudioState,
    },
}

/// Recovery item queued at startup from persisted `managed_active = true` config rules.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingCrashRecovery {
    pub exe_name: String,
    /// Output device the session was on. Windows keeps per-app volume per device, so a session
    /// of the same app on another device must not receive this volume. Empty = unknown
    /// (marker read from the config at startup): any device matches.
    pub device_id: String,
    pub restore_volume: Option<f32>,
    pub restore_muted: Option<bool>,
}

/// Result of a single reconciliation pass.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ReconcilePlan {
    pub actions: Vec<PlannedAction>,
    /// True if timed pause (`pause_until_epoch_ms`) expired during this tick.
    pub auto_resumed: bool,
    /// Executable names whose `managed_active` recovery marker should be cleared.
    pub clear_recovery_markers: Vec<String>,
    /// True if any session had an uncertain identity and had restoration deferred
    /// (signals the adaptive timer to retry sooner at ~300ms).
    pub has_deferred_restore: bool,
    /// True if at least one user override was detected and ownership dropped.
    pub user_override_detected: bool,
    /// Owned sessions that left the snapshot on this pass. If the session is merely on an
    /// output that is no longer watched, the OS layer can still give its volume back.
    pub detached: Vec<OwnedSession>,
}

/// Fixed internal activation delay before DUCK/MUTE triggers on background transition
/// so brief focus flickers never cause unwanted volume dips.
pub const BACKGROUND_ACTIVATION_DELAY_MS: u64 = 180;

/// Pure automation state machine for LUNA Focus Fader.
#[derive(Debug, Default, Clone)]
pub struct FocusFaderEngine {
    ownership: OwnedSessionMap,
    /// Keyed by `(exe_name, device_id)`.
    crash_recovery_queue: BTreeMap<(String, String), PendingCrashRecovery>,
    /// Session keys seen on the previous pass (to tell new sessions from known ones).
    known_keys: BTreeSet<SessionKey>,
    /// Processes recently seen in intermediate foreground transitions (rapid Alt+Tab).
    last_observed_foregrounds: Vec<Foreground>,
    /// Last foreground observed on the previous reconciliation tick.
    last_foreground: Option<Foreground>,
    /// Epoch-ms timestamp when each linked app entered background (for per-app activation delay).
    background_since: BTreeMap<String, u64>,
    /// Apps where the user manually adjusted volume/mute while backgrounded.
    /// Cleared on the next foreground transition so manual control always wins
    /// until focus changes again.
    manual_override_exes: BTreeSet<String>,
}

impl FocusFaderEngine {
    /// Initializes engine and queues startup crash-recovery items for any rule
    /// marked `managed_active = true` in the persisted configuration.
    pub fn from_config(config: &AppConfig) -> Self {
        let mut engine = Self::default();
        for rule in &config.rules {
            if rule.managed_active {
                engine.crash_recovery_queue.insert(
                    (rule.exe_name.clone(), String::new()),
                    PendingCrashRecovery {
                        exe_name: rule.exe_name.clone(),
                        device_id: String::new(),
                        restore_volume: rule.last_restore_volume,
                        restore_muted: rule.last_restore_muted,
                    },
                );
            }
        }
        engine
    }

    pub fn ownership(&self) -> &OwnedSessionMap {
        &self.ownership
    }

    pub fn ownership_mut(&mut self) -> &mut OwnedSessionMap {
        &mut self.ownership
    }

    pub fn pending_crash_recoveries(&self) -> usize {
        self.crash_recovery_queue.len()
    }

    pub fn has_pending_recovery_for_exe(&self, exe_name: &str) -> bool {
        self.crash_recovery_queue.keys().any(|(exe, _)| exe == exe_name)
    }

    /// Remembers a session that may have been left modified (the OS call failed part-way),
    /// so a later pass gives its original state back.
    pub fn queue_recovery(&mut self, key: &SessionKey, exe_name: &str, original: AudioState) {
        let exe = normalize_exe_name(exe_name);
        self.crash_recovery_queue
            .entry((exe.clone(), key.device_id.clone()))
            .or_insert(PendingCrashRecovery {
                exe_name: exe,
                device_id: key.device_id.clone(),
                restore_volume: Some(original.volume),
                restore_muted: Some(original.muted),
            });
    }

    /// Drops the pending recovery of a detached session whose state was given back.
    pub fn forget_recovery(&mut self, key: &SessionKey, exe_name: &str) {
        self.remove_recoveries(exe_name, &key.device_id);
    }

    fn remove_recoveries(&mut self, exe_name: &str, device_id: &str) {
        let exe = normalize_exe_name(exe_name);
        self.crash_recovery_queue
            .retain(|(e, d), _| *e != exe || !(d.is_empty() || d == device_id));
    }

    /// Returns true if the engine has active managed sessions or pending crash
    /// recoveries / deferred work that benefit from safety-net polling.
    pub fn needs_safety_polling(&self, config: &AppConfig) -> bool {
        !self.ownership.is_empty()
            || !self.crash_recovery_queue.is_empty()
            || !self.background_since.is_empty()
            || config.pause_until_epoch_ms.is_some()
            || config.rules.iter().any(|r| r.linked && r.mode != BackgroundMode::Off)
    }

    /// Records intermediate foregrounds observed during rapid Alt+Tab bursts so
    /// apps briefly brought forward are recognized before settling on the final window.
    pub fn observe_intermediate_foregrounds(&mut self, intermediates: &[Foreground]) {
        self.last_observed_foregrounds.clear();
        for fg in intermediates {
            if !fg.exe_name.is_empty() || fg.pid != 0 {
                self.last_observed_foregrounds.push(fg.clone());
            }
        }
    }

    /// Notifies the engine that the user manually changed volume or mute via
    /// LUNA Focus Fader's own mixer UI. Drops ownership immediately and suppresses
    /// automatic re-application for this app until the next foreground transition
    /// so manual control always takes precedence.
    pub fn on_manual_ui_adjustment(&mut self, key: &SessionKey, exe_name: &str) -> bool {
        let released = self.ownership.release_on_manual_ui_action(key);
        let exe = normalize_exe_name(exe_name);
        if !exe.is_empty() {
            self.background_since.remove(&exe);
            self.remove_recoveries(&exe, &key.device_id);
            self.manual_override_exes.insert(exe);
        }
        released
    }

    /// Confirms that a `PlannedAction` succeeded in the OS audio layer with the
    /// given post-operation live state, updating ownership and config recovery markers.
    pub fn confirm_action(
        &mut self,
        config: &mut AppConfig,
        action: &PlannedAction,
        post_state: AudioState,
    ) -> bool {
        match action {
            PlannedAction::ApplyDuck {
                key,
                exe_name,
                original,
                target_volume,
                ..
            } => {
                let ok = self.ownership.record_confirmed(
                    key.clone(),
                    exe_name.clone(),
                    *original,
                    AppliedEffect::Duck {
                        target_volume: *target_volume,
                    },
                    post_state,
                );
                if ok {
                    config.set_recovery_marker(
                        exe_name,
                        true,
                        Some(original.volume),
                        Some(original.muted),
                    );
                }
                ok
            }
            PlannedAction::UpdateDuck {
                key, target_volume, ..
            } => self
                .ownership
                .update_duck_target(key, *target_volume, post_state),
            PlannedAction::ApplyMute {
                key,
                exe_name,
                original,
            } => {
                let ok = self.ownership.record_confirmed(
                    key.clone(),
                    exe_name.clone(),
                    *original,
                    AppliedEffect::Mute,
                    post_state,
                );
                if ok {
                    config.set_recovery_marker(
                        exe_name,
                        true,
                        Some(original.volume),
                        Some(original.muted),
                    );
                }
                ok
            }
            PlannedAction::Restore { key, exe_name, .. } => {
                self.ownership.release(key);
                if !self.ownership.has_owned_for_exe(exe_name) {
                    config.set_recovery_marker(exe_name, false, None, None);
                }
                true
            }
            PlannedAction::CrashRecover { key, exe_name, .. } => {
                self.remove_recoveries(exe_name, &key.device_id);
                if !self.ownership.has_owned_for_exe(exe_name) {
                    config.set_recovery_marker(exe_name, false, None, None);
                }
                true
            }
        }
    }

    /// Reconciles live audio sessions against current focus, intermediate focus
    /// history, rules, pause state, and pending crash recoveries.
    pub fn reconcile(
        &mut self,
        config: &mut AppConfig,
        now_ms: u64,
        foreground: Option<&Foreground>,
        intermediates: &[Foreground],
        sessions: &[SessionSnapshot],
    ) -> ReconcilePlan {
        let mut plan = ReconcilePlan::default();

        // 1. Check timed pause expiration (`pause_until_epoch_ms`).
        if config.check_pause_expiry(now_ms) {
            plan.auto_resumed = true;
        }

        // 2. Record intermediate foregrounds (rapid Alt+Tab) and detect focus changes.
        self.observe_intermediate_foregrounds(intermediates);
        let fg_changed = !intermediates.is_empty()
            || match (&self.last_foreground, foreground) {
                (Some(prev), Some(curr)) => prev != curr,
                (None, Some(_)) => true,
                _ => false,
            };
        if fg_changed {
            self.manual_override_exes.clear();
            if let Some(curr) = foreground {
                self.last_foreground = Some(curr.clone());
            }
        }

        // 3. Prune owned sessions whose processes/COM sessions have exited.
        // Preserve restore targets in `crash_recovery_queue` (and keep `managed_active`
        // in config) so if an app exits or recreates its audio session while background-
        // muted/ducked and Windows persists that 0%/MUTE state onto the next launch,
        // we restore it cleanly instead of abandoning it at 0%/MUTE.
        let live_keys: BTreeSet<&SessionKey> = sessions.iter().map(|s| &s.key).collect();
        let removed = self.ownership.retain_live_keys(|k| live_keys.contains(k));
        for dead in removed {
            let sibling_on_device = self
                .ownership
                .values()
                .any(|o| o.exe_name == dead.exe_name && o.key.device_id == dead.key.device_id);
            if !sibling_on_device {
                self.queue_recovery(&dead.key, &dead.exe_name, dead.original);
            }
            plan.detached.push(dead);
        }

        // 3b. Windows starts a new session with the app's saved volume/mute on that device. If a
        // sibling session is ducked/muted by us, that saved state is ours: own the new session
        // too, so both are given back together. Sessions already seen are never adopted here
        // (their mute may be the user's).
        for sess in sessions {
            if self.known_keys.contains(&sess.key) || self.ownership.contains(&sess.key) {
                continue;
            }
            let exe = normalize_exe_name(&sess.exe_name);
            let inherited = self
                .ownership
                .values()
                .find(|o| {
                    o.exe_name == exe
                        && o.key.device_id == sess.key.device_id
                        && o.last_applied.muted == sess.state.muted
                        && (o.last_applied.volume - sess.state.volume).abs() <= VOLUME_TOLERANCE
                })
                .map(|o| (o.original, o.effect));
            if let Some((original, effect)) = inherited {
                self.ownership
                    .record_confirmed(sess.key.clone(), exe, original, effect, sess.state);
            }
        }
        self.known_keys = sessions.iter().map(|s| s.key.clone()).collect();

        // 4. Process pending recovery queue (from prior crash, app exit while muted/ducked,
        //    or mid-run audio session recreation) before normal automation.
        let mut recovering: BTreeSet<SessionKey> = BTreeSet::new();
        if !self.crash_recovery_queue.is_empty() {
            let mut resolved: Vec<(String, String)> = Vec::new();
            let pending_entries: Vec<((String, String), PendingCrashRecovery)> = self
                .crash_recovery_queue
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();

            for (entry_key, recovery) in pending_entries {
                let exe = entry_key.0.clone();
                let matching: Vec<&SessionSnapshot> = sessions
                    .iter()
                    .filter(|s| same_exe_name(&s.exe_name, &exe) && s.key.has_reliable_identity())
                    .filter(|s| {
                        recovery.device_id.is_empty() || recovery.device_id == s.key.device_id
                    })
                    .collect();

                if matching.is_empty() {
                    // App has not re-appeared yet; keep the recovery entry until its
                    // audio session appears again (e.g. next game launch).
                    continue;
                }

                let rule = config.effective_rule(&exe);
                let is_foreground = foreground
                    .map(|fg| matching.iter().any(|s| fg.matches(s.key.pid, &exe)))
                    .unwrap_or(false);
                let should_stay_background_managed = !config.paused
                    && rule.linked
                    && rule.mode != BackgroundMode::Off
                    && !is_foreground
                    && !self.manual_override_exes.contains(&exe);

                let mut planned_any = false;
                for sess in &matching {
                    if self.ownership.contains(&sess.key) || recovering.contains(&sess.key) {
                        continue;
                    }
                    let target_vol = recovery.restore_volume.unwrap_or(sess.state.volume);
                    let target_muted = recovery.restore_muted.unwrap_or(false);
                    let needs_vol = (sess.state.volume - target_vol).abs() > VOLUME_TOLERANCE
                        && sess.state.volume < target_vol;
                    let needs_unmute = sess.state.muted && !target_muted;

                    if !needs_vol && !needs_unmute {
                        continue;
                    }

                    if should_stay_background_managed {
                        // App re-appeared while still in the background (e.g. launched from
                        // Steam while Steam is still foreground) with Windows carrying over
                        // our prior MUTE/DUCK state. Re-adopt ownership with the preserved
                        // pre-link baseline so it restores immediately once focused.
                        let effect = match rule.mode {
                            BackgroundMode::Mute => AppliedEffect::Mute,
                            BackgroundMode::Duck => AppliedEffect::Duck {
                                target_volume: rule.duck_volume_scalar(),
                            },
                            BackgroundMode::Off => continue,
                        };
                        let still_matches_effect = match effect {
                            AppliedEffect::Mute => sess.state.muted,
                            AppliedEffect::Duck { target_volume } => {
                                !sess.state.muted
                                    && (sess.state.volume - target_volume).abs() <= VOLUME_TOLERANCE
                            }
                        };
                        if still_matches_effect
                            && self.ownership.record_confirmed(
                                sess.key.clone(),
                                exe.clone(),
                                AudioState::new(target_vol, target_muted),
                                effect,
                                sess.state,
                            )
                        {
                            continue;
                        }
                    }

                    planned_any = true;
                    recovering.insert(sess.key.clone());
                    plan.actions.push(PlannedAction::CrashRecover {
                        key: sess.key.clone(),
                        exe_name: sess.exe_name.clone(),
                        target: AudioState::new(target_vol, target_muted),
                    });
                }

                // A planned recovery stays queued until `confirm_action` reports success.
                if !planned_any {
                    resolved.push(entry_key);
                }
            }

            for entry_key in resolved {
                self.crash_recovery_queue.remove(&entry_key);
                let exe = entry_key.0;
                // Keep the config marker while anything of this app is still ours to restore.
                if !self.ownership.has_owned_for_exe(&exe) && !self.has_pending_recovery_for_exe(&exe)
                {
                    plan.clear_recovery_markers.push(exe);
                }
            }
        }

        // 5. If paused globally, restore every owned session cleanly and do not apply new effects.
        if config.paused {
            self.background_since.clear();
            for sess in sessions {
                if self.ownership.contains(&sess.key) {
                    self.plan_restore_for_session(sess, config, &mut plan);
                }
            }
            return plan;
        }

        // 6. Reconcile each live session against its rule and foreground state.
        for sess in sessions {
            // Being recovered on this pass: its live state is not a valid baseline yet.
            if recovering.contains(&sess.key) {
                continue;
            }
            let exe = normalize_exe_name(&sess.exe_name);
            let rule = config.effective_rule(&exe);
            let is_owned = self.ownership.contains(&sess.key);

            if self.plan_user_mute_while_ducked(sess, &mut plan) {
                continue;
            }

            // First, verify existing ownership for user manual intervention.
            if is_owned {
                match self.ownership.observe_live(&sess.key, sess.state) {
                    ObservationOutcome::UserOverrode => {
                        plan.user_override_detected = true;
                        self.manual_override_exes.insert(exe.clone());
                        if !self.ownership.has_owned_for_exe(&exe) {
                            plan.clear_recovery_markers.push(exe.clone());
                        }
                        // User took manual control — do not touch this session on this tick.
                        continue;
                    }
                    ObservationOutcome::IdentityUncertain => {
                        plan.has_deferred_restore = true;
                        continue;
                    }
                    ObservationOutcome::Consistent => {}
                }
            }

            // LINK = OFF or Mode = OFF: never touch untouched sessions; if previously
            // owned by us (e.g., user just turned LINK off while ducked), restore it.
            if !rule.linked || rule.mode == BackgroundMode::Off {
                self.background_since.remove(&exe);
                if self.ownership.contains(&sess.key) {
                    self.plan_restore_for_session(sess, config, &mut plan);
                }
                continue;
            }

            let is_foreground = foreground
                .map(|fg| fg.matches(sess.key.pid, &exe))
                .unwrap_or(false);

            if is_foreground {
                // App gained focus: cancel any pending delay and restore immediately with smooth fade.
                self.background_since.remove(&exe);
                if self.ownership.contains(&sess.key) {
                    self.plan_restore_for_session(sess, config, &mut plan);
                }
                continue;
            }

            // User manually adjusted this channel while it was backgrounded: honor
            // manual control until the next foreground transition.
            if self.manual_override_exes.contains(&exe) {
                continue;
            }

            // App is in the background and LINK = ON with active mode (DUCK or MUTE).
            // Note: If the app briefly passed through intermediate foreground history
            // during a fast Alt+Tab, reset any pending delay timer to start fresh.
            let was_intermediate = self
                .last_observed_foregrounds
                .iter()
                .any(|fg| fg.matches(sess.key.pid, &exe));

            // Activation delay: always enforce the 180ms internal flicker debounce,
            // and honor per-app delay_seconds only when delay_enabled is true.
            if !self.ownership.contains(&sess.key) {
                if was_intermediate {
                    self.background_since.insert(exe.clone(), now_ms);
                }
                let since = *self.background_since.entry(exe.clone()).or_insert(now_ms);
                let per_app_ms = if rule.delay_enabled {
                    (rule.delay_seconds as u64).saturating_mul(1000)
                } else {
                    0
                };
                let required_ms = BACKGROUND_ACTIVATION_DELAY_MS.max(per_app_ms);
                if now_ms.saturating_sub(since) < required_ms {
                    plan.has_deferred_restore = true;
                    continue;
                }
            }

            match rule.mode {
                BackgroundMode::Duck => {
                    let target_vol = rule.duck_volume_scalar();
                    if let Some(owned) = self.ownership.get(&sess.key) {
                        match owned.effect {
                            AppliedEffect::Duck { target_volume } => {
                                if (target_volume - target_vol).abs() > VOLUME_TOLERANCE {
                                    // User changed duck_percent while app is backgrounded.
                                    plan.actions.push(PlannedAction::UpdateDuck {
                                        key: sess.key.clone(),
                                        exe_name: exe.clone(),
                                        target_volume: target_vol,
                                        fade: config.fade_enabled,
                                        duration_ms: config.fade_duration_ms,
                                    });
                                }
                            }
                            AppliedEffect::Mute => {
                                // Mode changed from MUTE -> DUCK while backgrounded:
                                // transition smoothly to DUCK while preserving original baseline.
                                let original = owned.original;
                                let _ = was_intermediate;
                                plan.actions.push(PlannedAction::ApplyDuck {
                                    key: sess.key.clone(),
                                    exe_name: exe.clone(),
                                    original,
                                    target_volume: target_vol,
                                    fade: config.fade_enabled,
                                    duration_ms: config.fade_duration_ms,
                                });
                            }
                        }
                    } else if OwnedSessionMap::can_adopt(
                        &sess.key,
                        sess.state,
                        AppliedEffect::Duck {
                            target_volume: target_vol,
                        },
                    ) {
                        plan.actions.push(PlannedAction::ApplyDuck {
                            key: sess.key.clone(),
                            exe_name: exe.clone(),
                            original: sess.state,
                            target_volume: target_vol,
                            fade: config.fade_enabled,
                            duration_ms: config.fade_duration_ms,
                        });
                    }
                }
                BackgroundMode::Mute => {
                    if let Some(owned) = self.ownership.get(&sess.key) {
                        if matches!(owned.effect, AppliedEffect::Duck { .. }) {
                            // Mode changed from DUCK -> MUTE while backgrounded:
                            // preserve original pre-link baseline and apply mute.
                            let original = owned.original;
                            plan.actions.push(PlannedAction::ApplyMute {
                                key: sess.key.clone(),
                                exe_name: exe.clone(),
                                original,
                            });
                        }
                    } else if OwnedSessionMap::can_adopt(&sess.key, sess.state, AppliedEffect::Mute) {
                        plan.actions.push(PlannedAction::ApplyMute {
                            key: sess.key.clone(),
                            exe_name: exe.clone(),
                            original: sess.state,
                        });
                    }
                }
                BackgroundMode::Off => {}
            }
        }

        // An app that is being ducked/muted on this very pass needs its marker.
        let ReconcilePlan {
            ref actions,
            ref mut clear_recovery_markers,
            ..
        } = plan;
        clear_recovery_markers.retain(|exe| {
            !actions.iter().any(|a| {
                matches!(a, PlannedAction::ApplyDuck { exe_name, .. }
                    | PlannedAction::ApplyMute { exe_name, .. } if exe_name == exe)
            })
        });

        plan
    }

    /// The user muted a session we had only ducked: give the volume back, keep their mute.
    fn plan_user_mute_while_ducked(
        &mut self,
        sess: &SessionSnapshot,
        plan: &mut ReconcilePlan,
    ) -> bool {
        let Some(target) = self.ownership.user_muted_while_ducked(&sess.key, sess.state) else {
            return false;
        };
        let exe = normalize_exe_name(&sess.exe_name);
        plan.user_override_detected = true;
        self.manual_override_exes.insert(exe.clone());
        plan.actions.push(PlannedAction::Restore {
            key: sess.key.clone(),
            exe_name: exe,
            target,
            fade: false,
            duration_ms: 0,
        });
        true
    }

    /// Generates a one-shot restoration plan for all owned sessions on clean exit.
    pub fn plan_shutdown_restore(&mut self, config: &mut AppConfig) -> Vec<PlannedAction> {
        let owned = self.ownership.drain_all();
        let mut actions = Vec::with_capacity(owned.len());
        for entry in owned {
            config.set_recovery_marker(&entry.exe_name, false, None, None);
            actions.push(PlannedAction::Restore {
                key: entry.key,
                exe_name: entry.exe_name,
                target: entry.original,
                fade: false,
                duration_ms: 0,
            });
        }
        actions
    }

    fn plan_restore_for_session(
        &mut self,
        sess: &SessionSnapshot,
        config: &AppConfig,
        plan: &mut ReconcilePlan,
    ) {
        if self.plan_user_mute_while_ducked(sess, plan) {
            return;
        }
        match self.ownership.evaluate_restore(&sess.key, sess.state) {
            RestoreDecision::Restore(target) => {
                plan.actions.push(PlannedAction::Restore {
                    key: sess.key.clone(),
                    exe_name: normalize_exe_name(&sess.exe_name),
                    target,
                    fade: config.fade_enabled,
                    duration_ms: config.fade_duration_ms,
                });
            }
            RestoreDecision::CancelledByUserOverride => {
                plan.user_override_detected = true;
                let exe = normalize_exe_name(&sess.exe_name);
                if !self.ownership.has_owned_for_exe(&exe) {
                    plan.clear_recovery_markers.push(exe);
                }
            }
            RestoreDecision::DeferredIdentityUncertain => {
                plan.has_deferred_restore = true;
            }
            RestoreDecision::NotOwned => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppRule;

    fn make_session(
        instance_id: &str,
        pid: u32,
        exe: &str,
        vol: f32,
        muted: bool,
    ) -> SessionSnapshot {
        SessionSnapshot {
            key: SessionKey::new("dev-default", instance_id, pid),
            exe_name: exe.to_string(),
            state: AudioState::new(vol, muted),
            is_playing: true,
        }
    }

    fn apply_plan_to_sessions(
        engine: &mut FocusFaderEngine,
        config: &mut AppConfig,
        plan: &ReconcilePlan,
        sessions: &mut [SessionSnapshot],
    ) {
        for action in &plan.actions {
            match action {
                PlannedAction::ApplyDuck {
                    key, target_volume, ..
                }
                | PlannedAction::UpdateDuck {
                    key, target_volume, ..
                } => {
                    if let Some(s) = sessions.iter_mut().find(|s| &s.key == key) {
                        s.state.volume = *target_volume;
                        engine.confirm_action(config, action, s.state);
                    }
                }
                PlannedAction::ApplyMute { key, .. } => {
                    if let Some(s) = sessions.iter_mut().find(|s| &s.key == key) {
                        s.state.muted = true;
                        engine.confirm_action(config, action, s.state);
                    }
                }
                PlannedAction::Restore { key, target, .. }
                | PlannedAction::CrashRecover { key, target, .. } => {
                    if let Some(s) = sessions.iter_mut().find(|s| &s.key == key) {
                        s.state = *target;
                        engine.confirm_action(config, action, s.state);
                    }
                }
            }
        }
        for exe in &plan.clear_recovery_markers {
            config.set_recovery_marker(exe, false, None, None);
        }
    }

    /// Simulates background transition followed by the fixed 180ms activation delay.
    fn reconcile_and_apply_after_delay(
        engine: &mut FocusFaderEngine,
        config: &mut AppConfig,
        now_ms: u64,
        fg: Option<&Foreground>,
        sessions: &mut [SessionSnapshot],
    ) -> ReconcilePlan {
        let p_start = engine.reconcile(config, now_ms, fg, &[], sessions);
        apply_plan_to_sessions(engine, config, &p_start, sessions);
        let p_done = engine.reconcile(
            config,
            now_ms + BACKGROUND_ACTIVATION_DELAY_MS,
            fg,
            &[],
            sessions,
        );
        apply_plan_to_sessions(engine, config, &p_done, sessions);
        p_done
    }

    #[test]
    fn ff14_and_manosaba_duck_and_mute_restore_on_focus_switch() {
        let mut config = AppConfig::default();

        let mut ff14 = AppRule::default_for("ffxiv_dx11.exe");
        ff14.linked = true;
        ff14.mode = BackgroundMode::Duck;
        ff14.duck_percent = 20;
        config.upsert_rule(ff14);

        let mut manosaba = AppRule::default_for("manosaba.exe");
        manosaba.linked = true;
        manosaba.mode = BackgroundMode::Mute;
        config.upsert_rule(manosaba);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![
            make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.85, false),
            make_session("s-mano", 1002, "manosaba.exe", 0.70, false),
            // New unlinked app: defaults to LINK=OFF -> must never be touched
            make_session("s-discord", 1003, "discord.exe", 0.90, false),
        ];

        // Focus is on FF14 -> after 180ms manosaba mutes, FF14 stays 85%, Discord untouched
        let fg_ff14 = Foreground::new(1001, "ffxiv_dx11.exe");
        let plan = reconcile_and_apply_after_delay(&mut engine, &mut config, 1000, Some(&fg_ff14), &mut sessions);
        assert_eq!(plan.actions.len(), 1);
        assert!(matches!(plan.actions[0], PlannedAction::ApplyMute { .. }));
        assert!((sessions[0].state.volume - 0.85).abs() < 1e-4);
        assert!(sessions[1].state.muted);
        assert!((sessions[2].state.volume - 0.90).abs() < 1e-4);

        // Switch focus to manosaba -> manosaba unmutes immediately, FF14 ducks to 20% after 180ms
        let fg_mano = Foreground::new(1002, "manosaba.exe");
        let plan2 = reconcile_and_apply_after_delay(&mut engine, &mut config, 2000, Some(&fg_mano), &mut sessions);
        assert_eq!(plan2.actions.len(), 1);
        assert!((sessions[0].state.volume - 0.20).abs() < 1e-4);
        assert!(!sessions[0].state.muted);
        assert!(!sessions[1].state.muted);
        assert!((sessions[1].state.volume - 0.70).abs() < 1e-4);
        // Recovery marker persisted for ff14, cleared for manosaba
        assert!(config.find_rule("ffxiv_dx11.exe").unwrap().managed_active);
        assert!(!config.find_rule("manosaba.exe").unwrap().managed_active);

        // Switch focus back to FF14 -> FF14 immediately restores to 85%, manosaba mutes after 180ms
        let _ = reconcile_and_apply_after_delay(&mut engine, &mut config, 3000, Some(&fg_ff14), &mut sessions);
        assert!((sessions[0].state.volume - 0.85).abs() < 1e-4);
        assert!(!sessions[0].state.muted);
        assert!(sessions[1].state.muted);
    }

    #[test]
    fn manual_mute_and_manual_volume_change_are_never_overwritten() {
        let mut config = AppConfig::default();
        let mut ff14 = AppRule::default_for("ffxiv_dx11.exe");
        ff14.linked = true;
        ff14.mode = BackgroundMode::Duck;
        ff14.duck_percent = 20;
        config.upsert_rule(ff14);

        let mut browser = AppRule::default_for("chrome.exe");
        browser.linked = true;
        browser.mode = BackgroundMode::Mute;
        config.upsert_rule(browser);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![
            make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.80, false),
            // User manually muted Chrome beforehand!
            make_session("s-chrome", 1002, "chrome.exe", 0.60, true),
        ];

        // Focus moves to Notepad -> after 180ms FF14 ducks to 20%, Chrome must NOT be adopted
        let fg_other = Foreground::new(9999, "notepad.exe");
        let _ = reconcile_and_apply_after_delay(&mut engine, &mut config, 1000, Some(&fg_other), &mut sessions);
        assert!((sessions[0].state.volume - 0.20).abs() < 1e-4);
        assert!(sessions[1].state.muted);
        assert!(!engine.ownership().contains(&sessions[1].key));

        // User manually changes FF14 volume to 50% while it is ducked
        sessions[0].state.volume = 0.50;

        // Focus returns to FF14 -> FF14 stays at user's 50%, NOT snapped back to 80%!
        let fg_ff14 = Foreground::new(1001, "ffxiv_dx11.exe");
        let plan2 = engine.reconcile(&mut config, 2000, Some(&fg_ff14), &[], &sessions);
        assert!(plan2.user_override_detected);
        assert!(plan2.actions.is_empty());
        assert!((sessions[0].state.volume - 0.50).abs() < 1e-4);

        // Focus moves to Chrome -> Chrome stays manually muted (untouched),
        // while FF14 ducks from its NEW user baseline (50%) down to 20% after 180ms.
        let fg_chrome = Foreground::new(1002, "chrome.exe");
        let plan3 = reconcile_and_apply_after_delay(&mut engine, &mut config, 3000, Some(&fg_chrome), &mut sessions);
        assert!(
            !plan3.actions.iter().any(|a| match a {
                PlannedAction::Restore { exe_name, .. }
                | PlannedAction::ApplyMute { exe_name, .. }
                | PlannedAction::ApplyDuck { exe_name, .. }
                | PlannedAction::UpdateDuck { exe_name, .. }
                | PlannedAction::CrashRecover { exe_name, .. } => exe_name == "chrome.exe",
            }),
            "manually muted Chrome must never be touched"
        );
        assert!(sessions[1].state.muted);
        assert!((sessions[0].state.volume - 0.20).abs() < 1e-4);

        // Return focus to FF14 -> restores to the user's new 50% baseline, NOT old 80%!
        let plan4 = engine.reconcile(&mut config, 4000, Some(&fg_ff14), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &plan4, &mut sessions);
        assert!((sessions[0].state.volume - 0.50).abs() < 1e-4);
    }

    #[test]
    fn switching_background_mode_does_not_alter_foreground_live_audio() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("ffxiv_dx11.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Duck;
        rule.duck_percent = 20;
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let sessions = vec![make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.80, false)];
        let fg_ff14 = Foreground::new(1001, "ffxiv_dx11.exe");

        // Switch mode DUCK -> MUTE while FF14 is in foreground
        let mut r = config.effective_rule("ffxiv_dx11.exe");
        r.mode = BackgroundMode::Mute;
        config.upsert_rule(r);

        let plan = engine.reconcile(&mut config, 1000, Some(&fg_ff14), &[], &sessions);
        assert!(
            plan.actions.is_empty(),
            "changing background mode must never mute or alter foreground audio"
        );
    }

    #[test]
    fn rapid_alt_tab_intermediate_foreground_handled_cleanly() {
        let mut config = AppConfig::default();
        let mut ff14 = AppRule::default_for("ffxiv_dx11.exe");
        ff14.linked = true;
        ff14.mode = BackgroundMode::Duck;
        ff14.duck_percent = 20;
        config.upsert_rule(ff14);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.85, false)];

        // FF14 is ducked while Notepad is active (after 180ms delay)
        let fg_note = Foreground::new(2000, "notepad.exe");
        let _ = reconcile_and_apply_after_delay(&mut engine, &mut config, 1000, Some(&fg_note), &mut sessions);
        assert!((sessions[0].state.volume - 0.20).abs() < 1e-4);

        // User rapidly Alt+Tabs through FF14 on the way to Discord:
        // intermediate=[FF14], final foreground=Discord -> FF14 stays safely owned & ducked
        let fg_ff14 = Foreground::new(1001, "ffxiv_dx11.exe");
        let fg_discord = Foreground::new(3000, "discord.exe");
        let p2 = engine.reconcile(
            &mut config,
            1100,
            Some(&fg_discord),
            &[fg_ff14.clone()],
            &sessions,
        );
        assert!(p2.actions.is_empty());
        assert!(engine.ownership().contains(&sessions[0].key));

        // Finally land on FF14 -> restores cleanly to 85%
        let p3 = engine.reconcile(&mut config, 1500, Some(&fg_ff14), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &p3, &mut sessions);
        assert!((sessions[0].state.volume - 0.85).abs() < 1e-4);
    }

    #[test]
    fn turning_link_off_restores_owned_session_and_never_touches_again() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("ffxiv_dx11.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Duck;
        rule.duck_percent = 25;
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.90, false)];

        let fg_other = Foreground::new(2000, "discord.exe");
        let _ = reconcile_and_apply_after_delay(&mut engine, &mut config, 1000, Some(&fg_other), &mut sessions);
        assert!((sessions[0].state.volume - 0.25).abs() < 1e-4);

        // User switches LINK OFF while FF14 is still in the background
        let mut updated = config.effective_rule("ffxiv_dx11.exe");
        updated.linked = false;
        config.upsert_rule(updated);

        let p2 = engine.reconcile(&mut config, 2000, Some(&fg_other), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &p2, &mut sessions);
        assert!((sessions[0].state.volume - 0.90).abs() < 1e-4);

        // Subsequent passes leave FF14 completely untouched
        let p3 = engine.reconcile(&mut config, 3000, Some(&fg_other), &[], &sessions);
        assert!(p3.actions.is_empty());
    }

    #[test]
    fn timed_pause_restores_sessions_and_auto_resumes_at_deadline() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("ffxiv_dx11.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Duck;
        rule.duck_percent = 15;
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.80, false)];
        let fg_other = Foreground::new(2000, "notepad.exe");

        let _ = reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&fg_other), &mut sessions);
        assert!((sessions[0].state.volume - 0.15).abs() < 1e-4);

        // Pause for 30 minutes (1_800_000 ms)
        config.paused = true;
        config.pause_until_epoch_ms = Some(1_801_000);
        let p2 = engine.reconcile(&mut config, 2_000, Some(&fg_other), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &p2, &mut sessions);
        assert!((sessions[0].state.volume - 0.80).abs() < 1e-4);
        assert!(!p2.auto_resumed);

        // Deadline reached -> auto-resume and duck backgrounded FF14 again (after 180ms delay)
        let p3 = engine.reconcile(&mut config, 1_801_000, Some(&fg_other), &[], &sessions);
        assert!(p3.auto_resumed);
        assert!(!config.paused);
        assert_eq!(config.pause_until_epoch_ms, None);
        let p3b = engine.reconcile(&mut config, 1_801_180, Some(&fg_other), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &p3b, &mut sessions);
        assert!((sessions[0].state.volume - 0.15).abs() < 1e-4);
    }

    #[test]
    fn startup_crash_recovery_restores_leftover_session_and_clears_marker() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("ffxiv_dx11.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Duck;
        rule.duck_percent = 20;
        // Simulate previous process crashing while FF14 was ducked from 85% to 20%
        rule.managed_active = true;
        rule.last_restore_volume = Some(0.85);
        rule.last_restore_muted = Some(false);
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        assert_eq!(engine.pending_crash_recoveries(), 1);

        let mut sessions = vec![make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.20, false)];
        let fg_ff14 = Foreground::new(1001, "ffxiv_dx11.exe");

        let plan = engine.reconcile(&mut config, 1_000, Some(&fg_ff14), &[], &sessions);
        assert_eq!(plan.actions.len(), 1);
        assert!(matches!(plan.actions[0], PlannedAction::CrashRecover { .. }));
        apply_plan_to_sessions(&mut engine, &mut config, &plan, &mut sessions);

        assert!((sessions[0].state.volume - 0.85).abs() < 1e-4);
        assert!(!sessions[0].state.muted);
        assert_eq!(engine.pending_crash_recoveries(), 0);
        assert!(!config.find_rule("ffxiv_dx11.exe").unwrap().managed_active);
    }

    #[test]
    fn duck_percent_update_while_backgrounded_preserves_original_volume() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("ffxiv_dx11.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Duck;
        rule.duck_percent = 30;
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.90, false)];
        let fg_other = Foreground::new(2000, "discord.exe");

        let _ = reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&fg_other), &mut sessions);
        assert!((sessions[0].state.volume - 0.30).abs() < 1e-4);

        // User lowers duck target from 30% -> 10% while FF14 is in background
        let mut r = config.effective_rule("ffxiv_dx11.exe");
        r.duck_percent = 10;
        config.upsert_rule(r);

        let p2 = engine.reconcile(&mut config, 2_000, Some(&fg_other), &[], &sessions);
        assert!(matches!(p2.actions[0], PlannedAction::UpdateDuck { .. }));
        apply_plan_to_sessions(&mut engine, &mut config, &p2, &mut sessions);
        assert!((sessions[0].state.volume - 0.10).abs() < 1e-4);

        // Return focus to FF14 -> must restore to original 90%, not 30%!
        let fg_ff14 = Foreground::new(1001, "ffxiv_dx11.exe");
        let p3 = engine.reconcile(&mut config, 3_000, Some(&fg_ff14), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &p3, &mut sessions);
        assert!((sessions[0].state.volume - 0.90).abs() < 1e-4);
    }

    #[test]
    fn clean_shutdown_restores_all_owned_sessions_immediately() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("ffxiv_dx11.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Duck;
        rule.duck_percent = 20;
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.75, false)];
        let fg_other = Foreground::new(2000, "notepad.exe");

        let _ = reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&fg_other), &mut sessions);
        assert!((sessions[0].state.volume - 0.20).abs() < 1e-4);

        let shutdown_actions = engine.plan_shutdown_restore(&mut config);
        assert_eq!(shutdown_actions.len(), 1);
        assert!(matches!(
            shutdown_actions[0],
            PlannedAction::Restore {
                target: AudioState { volume, muted: false },
                fade: false,
                ..
            } if (volume - 0.75).abs() < 1e-4
        ));
        assert!(engine.ownership().is_empty());
        assert!(!config.find_rule("ffxiv_dx11.exe").unwrap().managed_active);
    }

    #[test]
    fn fixed_180ms_delay_waits_cancels_on_return_and_triggers_after_elapsed() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("ffxiv_dx11.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Duck;
        rule.duck_percent = 20;
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.80, false)];
        let fg_game = Foreground::new(1001, "ffxiv_dx11.exe");
        let fg_other = Foreground::new(2000, "notepad.exe");

        // t=1000ms: goes to background -> starts 180ms internal delay, no action yet
        let p1 = engine.reconcile(&mut config, 1_000, Some(&fg_other), &[], &sessions);
        assert!(p1.actions.is_empty());
        assert!(p1.has_deferred_restore);

        // t=1120ms (120ms elapsed < 180ms): still no action
        let p2 = engine.reconcile(&mut config, 1_120, Some(&fg_other), &[], &sessions);
        assert!(p2.actions.is_empty());

        // t=1150ms: returns to foreground before 180ms -> cancels timer
        let p3 = engine.reconcile(&mut config, 1_150, Some(&fg_game), &[], &sessions);
        assert!(p3.actions.is_empty());

        // t=2000ms: goes to background again -> fresh 180ms timer (must NOT trigger at 2100ms)
        let p4 = engine.reconcile(&mut config, 2_000, Some(&fg_other), &[], &sessions);
        assert!(p4.actions.is_empty());
        let p5 = engine.reconcile(&mut config, 2_100, Some(&fg_other), &[], &sessions);
        assert!(p5.actions.is_empty());

        // t=2180ms (180ms elapsed since 2000ms): triggers DUCK!
        let p6 = engine.reconcile(&mut config, 2_180, Some(&fg_other), &[], &sessions);
        assert_eq!(p6.actions.len(), 1);
        apply_plan_to_sessions(&mut engine, &mut config, &p6, &mut sessions);
        assert!((sessions[0].state.volume - 0.20).abs() < 1e-4);

        // Returning to foreground restores immediately
        let p7 = engine.reconcile(&mut config, 2_250, Some(&fg_game), &[], &sessions);
        assert_eq!(p7.actions.len(), 1);
        apply_plan_to_sessions(&mut engine, &mut config, &p7, &mut sessions);
        assert!((sessions[0].state.volume - 0.80).abs() < 1e-4);
    }

    #[test]
    fn per_app_delay_seconds_coexists_with_180ms_and_cancels_on_return() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("ffxiv_dx11.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Mute;
        rule.delay_enabled = true;
        rule.delay_seconds = 3;
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s-ff14", 1001, "ffxiv_dx11.exe", 0.80, false)];
        let fg_game = Foreground::new(1001, "ffxiv_dx11.exe");
        let fg_other = Foreground::new(2000, "notepad.exe");

        // Goes to background at 1000ms -> no trigger at 1000ms or 2500ms (< 3000ms)
        let p1 = engine.reconcile(&mut config, 1_000, Some(&fg_other), &[], &sessions);
        assert!(p1.actions.is_empty());
        let p2 = engine.reconcile(&mut config, 2_500, Some(&fg_other), &[], &sessions);
        assert!(p2.actions.is_empty());

        // Returns to foreground at 3000ms -> cancels delay
        let p3 = engine.reconcile(&mut config, 3_000, Some(&fg_game), &[], &sessions);
        assert!(p3.actions.is_empty());

        // Goes to background again at 4000ms -> triggers MUTE at 7000ms
        let _ = engine.reconcile(&mut config, 4_000, Some(&fg_other), &[], &sessions);
        let p4 = engine.reconcile(&mut config, 6_500, Some(&fg_other), &[], &sessions);
        assert!(p4.actions.is_empty());
        let p5 = engine.reconcile(&mut config, 7_000, Some(&fg_other), &[], &sessions);
        assert_eq!(p5.actions.len(), 1);
        apply_plan_to_sessions(&mut engine, &mut config, &p5, &mut sessions);
        assert!(sessions[0].state.muted);

        // Return to foreground, then turn delay_enabled OFF while preserving delay_seconds = 3
        let p_ret = engine.reconcile(&mut config, 7_500, Some(&fg_game), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &p_ret, &mut sessions);
        assert!(!sessions[0].state.muted);

        let mut updated = config.effective_rule("ffxiv_dx11.exe");
        updated.delay_enabled = false;
        config.upsert_rule(updated);
        assert_eq!(config.find_rule("ffxiv_dx11.exe").unwrap().delay_seconds, 3);

        // Now background triggers immediately after 180ms (not 3000ms)
        let _ = engine.reconcile(&mut config, 8_000, Some(&fg_other), &[], &sessions);
        let p6 = engine.reconcile(&mut config, 8_180, Some(&fg_other), &[], &sessions);
        assert_eq!(p6.actions.len(), 1);
    }

    #[test]
    fn game_exit_while_muted_restores_on_relaunch_and_foreground() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("game_a.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Mute;
        rule.delay_enabled = false;
        rule.delay_seconds = 0;
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let fg_launcher = Foreground::new(5000, "launcher.exe");
        let fg_game = Foreground::new(6001, "game_a.exe");

        // 1. Target app is running at 100%, then goes background (e.g. during exit) and gets auto-muted.
        let mut sessions = vec![make_session("s-game-1", 6000, "game_a.exe", 1.0, false)];
        let _ = reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&fg_launcher), &mut sessions);
        assert!(sessions[0].state.muted);
        assert!(config.find_rule("game_a.exe").unwrap().managed_active);

        // 2. Target app exits while still muted -> recovery info MUST be preserved (not cleared!).
        let empty: Vec<SessionSnapshot> = Vec::new();
        let p_exit = engine.reconcile(&mut config, 2_000, Some(&fg_launcher), &[], &empty);
        assert!(p_exit.clear_recovery_markers.is_empty());
        assert_eq!(engine.pending_crash_recoveries(), 1);
        assert!(config.find_rule("game_a.exe").unwrap().managed_active);

        // 3. Target app relaunches; Windows carries over 0% + muted while launcher is still foreground.
        let mut relaunched = vec![make_session("s-game-2", 6001, "game_a.exe", 0.0, true)];
        let p_bg_launch = engine.reconcile(&mut config, 3_000, Some(&fg_launcher), &[], &relaunched);
        // Should silently re-adopt ownership without unmuting while launcher is still foreground.
        assert!(p_bg_launch.actions.is_empty());
        assert!(engine.ownership().contains(&relaunched[0].key));

        // 4. Target app window becomes foreground -> MUST immediately restore to 100% unmuted!
        let p_fg = engine.reconcile(&mut config, 3_500, Some(&fg_game), &[], &relaunched);
        assert_eq!(p_fg.actions.len(), 1);
        assert!(matches!(p_fg.actions[0], PlannedAction::Restore { .. }));
        apply_plan_to_sessions(&mut engine, &mut config, &p_fg, &mut relaunched);
        assert!(!relaunched[0].state.muted);
        assert!((relaunched[0].state.volume - 1.0).abs() < 1e-4);
        assert!(!config.find_rule("game_a.exe").unwrap().managed_active);
    }

    #[test]
    fn startup_recovery_waits_for_app_launch_and_restores_when_foreground() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("game_a.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Mute;
        rule.managed_active = true;
        rule.last_restore_volume = Some(0.90);
        rule.last_restore_muted = Some(false);
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let fg_other = Foreground::new(2000, "explorer.exe");

        // Tick while target app is not running yet -> recovery entry must NOT be discarded!
        let p_idle = engine.reconcile(&mut config, 1_000, Some(&fg_other), &[], &[]);
        assert!(p_idle.clear_recovery_markers.is_empty());
        assert_eq!(engine.pending_crash_recoveries(), 1);

        // Later, target app launches directly into foreground with Windows carrying over 0%/MUTE.
        let mut sessions = vec![make_session("s-game-new", 7001, "game_a.exe", 0.0, true)];
        let fg_game = Foreground::new(7001, "game_a.exe");
        let p_launch = engine.reconcile(&mut config, 5_000, Some(&fg_game), &[], &sessions);
        assert_eq!(p_launch.actions.len(), 1);
        assert!(matches!(p_launch.actions[0], PlannedAction::CrashRecover { .. }));
        apply_plan_to_sessions(&mut engine, &mut config, &p_launch, &mut sessions);
        assert!(!sessions[0].state.muted);
        assert!((sessions[0].state.volume - 0.90).abs() < 1e-4);
        assert_eq!(engine.pending_crash_recoveries(), 0);
        assert!(!config.find_rule("game_a.exe").unwrap().managed_active);
    }

    #[test]
    fn manual_slider_override_takes_priority_until_next_focus_change() {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for("game_a.exe");
        rule.linked = true;
        rule.mode = BackgroundMode::Mute;
        config.upsert_rule(rule);

        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s-game", 8001, "game_a.exe", 1.0, false)];
        let fg_chrome = Foreground::new(2000, "chrome.exe");
        let fg_discord = Foreground::new(3000, "discord.exe");

        // Target app goes background and gets auto-muted.
        let _ = reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&fg_chrome), &mut sessions);
        assert!(sessions[0].state.muted);
        assert!(engine.ownership().contains(&sessions[0].key));

        // User drags fader to 65% while Chrome is still foreground:
        // ownership is dropped, mute is cleared, and volume is set to 65%.
        engine.on_manual_ui_adjustment(&sessions[0].key, "game_a.exe");
        sessions[0].state.muted = false;
        sessions[0].state.volume = 0.65;

        // Subsequent ticks while foreground stays on Chrome must NOT re-mute target app!
        let p_stay1 = engine.reconcile(&mut config, 2_000, Some(&fg_chrome), &[], &sessions);
        let p_stay2 = engine.reconcile(&mut config, 2_500, Some(&fg_chrome), &[], &sessions);
        assert!(p_stay1.actions.is_empty());
        assert!(p_stay2.actions.is_empty());
        assert!(!sessions[0].state.muted);
        assert!((sessions[0].state.volume - 0.65).abs() < 1e-4);

        // Next focus change (Chrome -> Discord): normal background automation resumes
        // using the user's new 65% baseline!
        let p_next = reconcile_and_apply_after_delay(&mut engine, &mut config, 3_000, Some(&fg_discord), &mut sessions);
        assert_eq!(p_next.actions.len(), 1);
        assert!(matches!(p_next.actions[0], PlannedAction::ApplyMute { .. }));
        assert!(sessions[0].state.muted);

        // Focus returns to target app -> restores to user's 65% baseline.
        let fg_game = Foreground::new(8001, "game_a.exe");
        let p_restore = engine.reconcile(&mut config, 4_000, Some(&fg_game), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &p_restore, &mut sessions);
        assert!(!sessions[0].state.muted);
        assert!((sessions[0].state.volume - 0.65).abs() < 1e-4);
    }

    fn linked_config(exe: &str, mode: BackgroundMode) -> AppConfig {
        let mut config = AppConfig::default();
        let mut rule = AppRule::default_for(exe);
        rule.linked = true;
        rule.mode = mode;
        rule.duck_percent = 20;
        config.upsert_rule(rule);
        config
    }

    #[test]
    fn user_mute_while_ducked_gives_back_volume_but_stays_muted() {
        let mut config = linked_config("game_a.exe", BackgroundMode::Duck);
        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s", 10, "game_a.exe", 0.8, false)];
        let other = Foreground::new(99, "notepad.exe");
        reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&other), &mut sessions);
        assert!((sessions[0].state.volume - 0.2).abs() < 1e-4);

        sessions[0].state.muted = true; // user mutes in the Windows mixer
        let plan = engine.reconcile(&mut config, 5_000, Some(&other), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &plan, &mut sessions);
        assert_eq!(sessions[0].state, AudioState::new(0.8, true));
        assert!(!config.find_rule("game_a.exe").unwrap().managed_active);
    }

    #[test]
    fn new_session_of_a_muted_app_is_restored_together_with_its_sibling() {
        let mut config = linked_config("game_a.exe", BackgroundMode::Mute);
        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s1", 10, "game_a.exe", 0.8, false)];
        let other = Foreground::new(99, "notepad.exe");
        reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&other), &mut sessions);
        assert!(sessions[0].state.muted);

        // Windows starts the second session with the persisted (muted) app state.
        sessions.push(make_session("s2", 11, "game_a.exe", 0.8, true));
        let plan = engine.reconcile(&mut config, 5_000, Some(&other), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &plan, &mut sessions);

        let game = Foreground::new(10, "game_a.exe");
        let plan = engine.reconcile(&mut config, 9_000, Some(&game), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &plan, &mut sessions);
        assert!(!sessions[0].state.muted);
        assert!(!sessions[1].state.muted);
    }

    #[test]
    fn user_muted_sibling_is_never_adopted() {
        let mut config = linked_config("game_a.exe", BackgroundMode::Mute);
        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![
            make_session("s1", 10, "game_a.exe", 0.8, false),
            make_session("s2", 11, "game_a.exe", 0.8, true), // muted by the user beforehand
        ];
        let other = Foreground::new(99, "notepad.exe");
        reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&other), &mut sessions);
        let game = Foreground::new(10, "game_a.exe");
        let plan = engine.reconcile(&mut config, 9_000, Some(&game), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &plan, &mut sessions);
        assert!(!sessions[0].state.muted);
        assert!(sessions[1].state.muted);
    }

    #[test]
    fn recovery_and_automation_never_act_on_the_same_session_in_one_pass() {
        let mut config = linked_config("game_a.exe", BackgroundMode::Duck);
        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s1", 10, "game_a.exe", 0.8, false)];
        let other = Foreground::new(99, "notepad.exe");
        reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&other), &mut sessions);

        // The app exits while ducked, the user switches it to MUTE, then it comes back at 20%.
        engine.reconcile(&mut config, 5_000, Some(&other), &[], &[]);
        let mut rule = config.effective_rule("game_a.exe");
        rule.mode = BackgroundMode::Mute;
        config.upsert_rule(rule);
        let mut sessions = vec![make_session("s2", 11, "game_a.exe", 0.2, false)];
        for t in [6_000, 7_000, 8_000] {
            let plan = engine.reconcile(&mut config, t, Some(&other), &[], &sessions);
            apply_plan_to_sessions(&mut engine, &mut config, &plan, &mut sessions);
        }
        let game = Foreground::new(11, "game_a.exe");
        let plan = engine.reconcile(&mut config, 9_000, Some(&game), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &plan, &mut sessions);
        assert_eq!(sessions[0].state, AudioState::new(0.8, false));
    }

    #[test]
    fn failed_recovery_is_kept_for_the_next_pass() {
        let mut config = linked_config("game_a.exe", BackgroundMode::Mute);
        config.set_recovery_marker("game_a.exe", true, Some(0.8), Some(false));
        let mut engine = FocusFaderEngine::from_config(&config);
        let sessions = vec![make_session("s", 10, "game_a.exe", 0.8, true)];
        let game = Foreground::new(10, "game_a.exe");
        // The OS call fails: nothing is confirmed.
        let plan = engine.reconcile(&mut config, 1_000, Some(&game), &[], &sessions);
        assert_eq!(plan.actions.len(), 1);
        assert!(plan.clear_recovery_markers.is_empty());
        let plan = engine.reconcile(&mut config, 2_000, Some(&game), &[], &sessions);
        assert_eq!(plan.actions.len(), 1);
    }

    #[test]
    fn volume_of_one_device_is_never_written_to_another_device() {
        let mut config = linked_config("game_a.exe", BackgroundMode::Mute);
        let mut engine = FocusFaderEngine::from_config(&config);
        let mut sessions = vec![make_session("s1", 10, "game_a.exe", 0.8, false)];
        let other = Foreground::new(99, "notepad.exe");
        reconcile_and_apply_after_delay(&mut engine, &mut config, 1_000, Some(&other), &mut sessions);

        // The default output changes: same app, other device, where the user keeps it at 50%.
        let mut moved = vec![make_session("s2", 10, "game_a.exe", 0.5, false)];
        moved[0].key.device_id = "dev-headset".to_string();
        let game = Foreground::new(10, "game_a.exe");
        let plan = engine.reconcile(&mut config, 5_000, Some(&game), &[], &moved);
        assert!(plan.actions.is_empty());
        assert_eq!(plan.detached.len(), 1);
        assert_eq!(
            plan.detached[0].restore_target(AudioState::new(0.8, true)),
            Some(AudioState::new(0.8, false))
        );

        // Back on the first device, still muted by us: restored there.
        let plan = engine.reconcile(&mut config, 6_000, Some(&game), &[], &sessions);
        apply_plan_to_sessions(&mut engine, &mut config, &plan, &mut sessions);
        assert_eq!(sessions[0].state, AudioState::new(0.8, false));
    }
}
