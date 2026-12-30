//! Schema-versioned configuration model and safe atomic storage.
//!
//! Safety guarantees (following layered persistence best practices):
//! - Atomic write via sibling temp file + rename.
//! - File stamp verification (mtime + byte length + FNV-1a hash) before save so
//!   concurrent external edits are detected rather than silently overwritten.
//! - Corruption quarantine: invalid or oversized (>128 KiB) files are moved to
//!   `config.invalid-<timestamp>.json` and repaired with defaults.
//! - Lightweight write mode (`WriteMode::RecoveryMarkersOnly`) for updating
//!   crash-recovery markers without full normalization/fsync overhead.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::json::{self, JsonValue};
use crate::names::normalize_exe_name;

pub const CONFIG_SCHEMA_VERSION: u32 = 1;
pub const MAX_CONFIG_BYTES: usize = 128 * 1024;
pub const DEFAULT_DUCK_PERCENT: u8 = 20;
pub const DEFAULT_FADE_DURATION_MS: u32 = 500;
pub const DEFAULT_POLLING_INTERVAL_MS: u32 = 3000;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundMode {
    Duck,
    Mute,
    Off,
}

impl BackgroundMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            BackgroundMode::Duck => "duck",
            BackgroundMode::Mute => "mute",
            BackgroundMode::Off => "off",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "duck" => BackgroundMode::Duck,
            "mute" => BackgroundMode::Mute,
            "off" | "none" => BackgroundMode::Off,
            _ => BackgroundMode::Duck,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    Drawer,
    Window,
}

impl DisplayMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            DisplayMode::Drawer => "drawer",
            DisplayMode::Window => "window",
        }
    }

    pub fn from_str_lossy(_s: &str) -> Self {
        // Window mode retired: auto-migrate any legacy "window" setting to Drawer.
        DisplayMode::Drawer
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Ja,
    En,
}

impl Language {
    pub fn as_str(&self) -> &'static str {
        match self {
            Language::Ja => "ja",
            Language::En => "en",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        let lower = s.trim().to_ascii_lowercase();
        if lower == "en" || lower == "english" || lower.starts_with("en-") || lower.starts_with("en_") {
            Language::En
        } else {
            Language::Ja
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeId {
    DarkWhite,
    DarkRed,
    DarkGreen,
    DarkPink,
    DarkBlue,
    DarkYellow,
    LightBlack,
    LightRed,
    LightGreen,
    LightPink,
    LightBlue,
    LightYellow,
}

impl ThemeId {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThemeId::DarkWhite => "dark-white",
            ThemeId::DarkRed => "dark-red",
            ThemeId::DarkGreen => "dark-green",
            ThemeId::DarkPink => "dark-pink",
            ThemeId::DarkBlue => "dark-blue",
            ThemeId::DarkYellow => "dark-yellow",
            ThemeId::LightBlack => "light-black",
            ThemeId::LightRed => "light-red",
            ThemeId::LightGreen => "light-green",
            ThemeId::LightPink => "light-pink",
            ThemeId::LightBlue => "light-blue",
            ThemeId::LightYellow => "light-yellow",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            // New base-accent pair IDs
            "dark-white" => ThemeId::DarkWhite,
            "dark-red" => ThemeId::DarkRed,
            "dark-green" => ThemeId::DarkGreen,
            "dark-pink" => ThemeId::DarkPink,
            "dark-blue" => ThemeId::DarkBlue,
            "dark-yellow" => ThemeId::DarkYellow,
            "light-black" => ThemeId::LightBlack,
            "light-red" => ThemeId::LightRed,
            "light-green" => ThemeId::LightGreen,
            "light-pink" => ThemeId::LightPink,
            "light-blue" => ThemeId::LightBlue,
            "light-yellow" => ThemeId::LightYellow,
            // Legacy single-preset IDs migrated seamlessly
            "ivory" | "white" | "light" => ThemeId::LightBlack,
            "crimson" | "red" => ThemeId::DarkRed,
            "emerald" | "green" => ThemeId::DarkGreen,
            "rose" | "pink" => ThemeId::DarkPink,
            "cobalt" | "blue" => ThemeId::DarkBlue,
            "amber" | "yellow" => ThemeId::DarkYellow,
            _ => ThemeId::DarkWhite,
        }
    }
}

/// Clamps and snaps duck percentage to 5% increments in `[0, 95]`.
pub fn sanitize_duck_percent(percent: u8) -> u8 {
    let clamped = percent.min(95);
    ((clamped + 2) / 5) * 5
}

/// Fade duration is fixed internally at 500 ms regardless of any legacy value in config.json.
pub fn sanitize_fade_duration_ms(_ms: u32) -> u32 {
    DEFAULT_FADE_DURATION_MS
}

/// Clamps per-app background activation delay to `[0, 300]` seconds (default 0 = immediate).
pub fn sanitize_delay_seconds(secs: u32) -> u32 {
    secs.min(300)
}

/// Clamps safety-net polling interval to `[100, 10_000]` ms.
pub fn sanitize_polling_interval_ms(ms: u32) -> u32 {
    ms.clamp(100, 10_000)
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppRule {
    pub exe_name: String,
    pub display_name: Option<String>,
    /// Per-app LINK switch. Defaults to `false` for newly discovered apps
    /// (opt-in focus linking — untouched until the user enables LINK).
    pub linked: bool,
    /// Behavior when the app loses foreground focus. Defaults to `Duck`.
    pub mode: BackgroundMode,
    /// Target absolute volume percentage when `mode == Duck` (5% steps, default 20%).
    pub duck_percent: u8,
    /// Whether per-app background activation delay is enabled (default false = immediate).
    pub delay_enabled: bool,
    /// Per-app delay in seconds before background DUCK/MUTE activates (preserved while delay_enabled is false).
    pub delay_seconds: u32,
    /// Crash-recovery marker: true while this tool may have altered a live session
    /// of this app and has not yet restored it.
    pub managed_active: bool,
    /// Best-effort pre-link volume snapshot persisted for crash recovery.
    pub last_restore_volume: Option<f32>,
    /// Best-effort pre-link mute snapshot persisted for crash recovery.
    pub last_restore_muted: Option<bool>,
}

impl AppRule {
    /// Creates a rule with confirmed v1 defaults: `LINK = OFF`, `mode = DUCK`, `duck = 20%`.
    pub fn default_for(exe_name: &str) -> Self {
        Self {
            exe_name: normalize_exe_name(exe_name),
            display_name: None,
            linked: false,
            mode: BackgroundMode::Duck,
            duck_percent: DEFAULT_DUCK_PERCENT,
            delay_enabled: false,
            delay_seconds: 0,
            managed_active: false,
            last_restore_volume: None,
            last_restore_muted: None,
        }
    }

    pub fn duck_volume_scalar(&self) -> f32 {
        (sanitize_duck_percent(self.duck_percent) as f32) / 100.0
    }

    pub fn normalize(&mut self) {
        self.exe_name = normalize_exe_name(&self.exe_name);
        self.duck_percent = sanitize_duck_percent(self.duck_percent);
        self.delay_seconds = sanitize_delay_seconds(self.delay_seconds);
        if let Some(v) = self.last_restore_volume {
            self.last_restore_volume = Some(v.clamp(0.0, 1.0));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyConfig {
    pub open_panel: String,
    pub toggle_pause: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            open_panel: String::new(),
            toggle_pause: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppConfig {
    pub schema_version: u32,
    pub language: Language,
    pub theme: ThemeId,
    pub display_mode: DisplayMode,
    pub always_on_top: bool,
    pub edge_hover_enabled: bool,
    pub fade_enabled: bool,
    pub fade_duration_ms: u32,
    pub launch_at_startup: bool,
    pub startup_prompt_dismissed: bool,
    pub check_updates_on_startup: bool,
    pub paused: bool,
    pub pause_until_epoch_ms: Option<u64>,
    pub polling_interval_ms: u32,
    pub hotkeys: HotkeyConfig,
    /// Sorted by `exe_name` for O(log n) binary-search lookup.
    pub rules: Vec<AppRule>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            language: Language::Ja,
            theme: ThemeId::DarkWhite,
            display_mode: DisplayMode::Drawer,
            always_on_top: false,
            edge_hover_enabled: false,
            fade_enabled: true,
            fade_duration_ms: DEFAULT_FADE_DURATION_MS,
            launch_at_startup: false,
            startup_prompt_dismissed: false,
            check_updates_on_startup: true,
            paused: false,
            pause_until_epoch_ms: None,
            polling_interval_ms: DEFAULT_POLLING_INTERVAL_MS,
            hotkeys: HotkeyConfig::default(),
            rules: Vec::new(),
        }
    }
}

impl AppConfig {
    /// Normalizes fields, deduplicates, and sorts `rules` by `exe_name`.
    pub fn normalize(&mut self) {
        self.schema_version = CONFIG_SCHEMA_VERSION;
        self.display_mode = DisplayMode::Drawer;
        // Volume fade is always enabled at 200ms fixed regardless of legacy config values.
        self.fade_enabled = true;
        self.fade_duration_ms = sanitize_fade_duration_ms(self.fade_duration_ms);
        self.polling_interval_ms = sanitize_polling_interval_ms(self.polling_interval_ms);
        self.hotkeys.open_panel = self.hotkeys.open_panel.trim().to_string();
        self.hotkeys.toggle_pause = self.hotkeys.toggle_pause.trim().to_string();

        let mut deduped: BTreeMap<String, AppRule> = BTreeMap::new();
        for mut rule in self.rules.drain(..) {
            rule.normalize();
            if !rule.exe_name.is_empty() {
                deduped.insert(rule.exe_name.clone(), rule);
            }
        }
        self.rules = deduped.into_values().collect();
    }

    /// Binary-search lookup of an app rule by executable name.
    pub fn find_rule(&self, exe_name: &str) -> Option<&AppRule> {
        let key = normalize_exe_name(exe_name);
        self.rules
            .binary_search_by(|r| r.exe_name.as_str().cmp(key.as_str()))
            .ok()
            .map(|idx| &self.rules[idx])
    }

    /// Returns the stored rule for `exe_name`, or the confirmed v1 default rule
    /// (`LINK = OFF, mode = DUCK 20%`) without mutating config.
    pub fn effective_rule(&self, exe_name: &str) -> AppRule {
        self.find_rule(exe_name)
            .cloned()
            .unwrap_or_else(|| AppRule::default_for(exe_name))
    }

    /// Inserts or updates a rule while keeping `rules` sorted.
    pub fn upsert_rule(&mut self, mut rule: AppRule) {
        rule.normalize();
        if rule.exe_name.is_empty() {
            return;
        }
        match self
            .rules
            .binary_search_by(|r| r.exe_name.as_str().cmp(rule.exe_name.as_str()))
        {
            Ok(idx) => self.rules[idx] = rule,
            Err(idx) => self.rules.insert(idx, rule),
        }
    }

    /// Updates crash-recovery marker for a given exe; returns true if anything changed.
    pub fn set_recovery_marker(
        &mut self,
        exe_name: &str,
        managed_active: bool,
        restore_volume: Option<f32>,
        restore_muted: Option<bool>,
    ) -> bool {
        let key = normalize_exe_name(exe_name);
        if key.is_empty() {
            return false;
        }
        match self
            .rules
            .binary_search_by(|r| r.exe_name.as_str().cmp(key.as_str()))
        {
            Ok(idx) => {
                let r = &mut self.rules[idx];
                let vol_clamped = restore_volume.map(|v| v.clamp(0.0, 1.0));
                let changed = r.managed_active != managed_active
                    || r.last_restore_volume != vol_clamped
                    || r.last_restore_muted != restore_muted;
                r.managed_active = managed_active;
                r.last_restore_volume = vol_clamped;
                r.last_restore_muted = restore_muted;
                changed
            }
            Err(idx) => {
                if !managed_active {
                    return false;
                }
                let mut rule = AppRule::default_for(&key);
                rule.managed_active = true;
                rule.last_restore_volume = restore_volume.map(|v| v.clamp(0.0, 1.0));
                rule.last_restore_muted = restore_muted;
                self.rules.insert(idx, rule);
                true
            }
        }
    }

    /// Evaluates `pause_until_epoch_ms` at `now_ms`.
    /// Returns `true` if pause automatically expired and state transitioned to active.
    pub fn check_pause_expiry(&mut self, now_ms: u64) -> bool {
        if self.paused {
            if let Some(until) = self.pause_until_epoch_ms {
                if now_ms >= until {
                    self.paused = false;
                    self.pause_until_epoch_ms = None;
                    return true;
                }
            }
        }
        false
    }

    pub fn to_json_value(&self) -> JsonValue {
        let mut root = BTreeMap::new();
        root.insert(
            "schema_version".to_string(),
            JsonValue::Number(self.schema_version as f64),
        );
        root.insert(
            "language".to_string(),
            JsonValue::String(self.language.as_str().to_string()),
        );
        root.insert(
            "theme".to_string(),
            JsonValue::String(self.theme.as_str().to_string()),
        );
        root.insert(
            "display_mode".to_string(),
            JsonValue::String(self.display_mode.as_str().to_string()),
        );
        root.insert(
            "always_on_top".to_string(),
            JsonValue::Bool(self.always_on_top),
        );
        root.insert(
            "edge_hover_enabled".to_string(),
            JsonValue::Bool(self.edge_hover_enabled),
        );
        root.insert("fade_enabled".to_string(), JsonValue::Bool(self.fade_enabled));
        root.insert(
            "fade_duration_ms".to_string(),
            JsonValue::Number(self.fade_duration_ms as f64),
        );
        root.insert(
            "launch_at_startup".to_string(),
            JsonValue::Bool(self.launch_at_startup),
        );
        root.insert(
            "startup_prompt_dismissed".to_string(),
            JsonValue::Bool(self.startup_prompt_dismissed),
        );
        root.insert(
            "check_updates_on_startup".to_string(),
            JsonValue::Bool(self.check_updates_on_startup),
        );
        root.insert("paused".to_string(), JsonValue::Bool(self.paused));
        root.insert(
            "pause_until_epoch_ms".to_string(),
            match self.pause_until_epoch_ms {
                Some(ms) => JsonValue::Number(ms as f64),
                None => JsonValue::Null,
            },
        );
        root.insert(
            "polling_interval_ms".to_string(),
            JsonValue::Number(self.polling_interval_ms as f64),
        );

        let mut hk = BTreeMap::new();
        hk.insert(
            "open_panel".to_string(),
            JsonValue::String(self.hotkeys.open_panel.clone()),
        );
        hk.insert(
            "toggle_pause".to_string(),
            JsonValue::String(self.hotkeys.toggle_pause.clone()),
        );
        root.insert("hotkeys".to_string(), JsonValue::Object(hk));

        let rules_arr = self
            .rules
            .iter()
            .map(|r| {
                let mut m = BTreeMap::new();
                m.insert("exe_name".to_string(), JsonValue::String(r.exe_name.clone()));
                m.insert(
                    "display_name".to_string(),
                    match &r.display_name {
                        Some(d) => JsonValue::String(d.clone()),
                        None => JsonValue::Null,
                    },
                );
                m.insert("linked".to_string(), JsonValue::Bool(r.linked));
                m.insert(
                    "mode".to_string(),
                    JsonValue::String(r.mode.as_str().to_string()),
                );
                m.insert(
                    "duck_percent".to_string(),
                    JsonValue::Number(r.duck_percent as f64),
                );
                m.insert("delay_enabled".to_string(), JsonValue::Bool(r.delay_enabled));
                m.insert(
                    "delay_seconds".to_string(),
                    JsonValue::Number(r.delay_seconds as f64),
                );
                m.insert(
                    "managed_active".to_string(),
                    JsonValue::Bool(r.managed_active),
                );
                m.insert(
                    "last_restore_volume".to_string(),
                    match r.last_restore_volume {
                        Some(v) => JsonValue::Number((v as f64 * 10000.0).round() / 10000.0),
                        None => JsonValue::Null,
                    },
                );
                m.insert(
                    "last_restore_muted".to_string(),
                    match r.last_restore_muted {
                        Some(b) => JsonValue::Bool(b),
                        None => JsonValue::Null,
                    },
                );
                JsonValue::Object(m)
            })
            .collect();
        root.insert("rules".to_string(), JsonValue::Array(rules_arr));
        JsonValue::Object(root)
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        if raw.len() > MAX_CONFIG_BYTES {
            return Err(format!(
                "config exceeds maximum allowed size ({} > {} bytes)",
                raw.len(),
                MAX_CONFIG_BYTES
            ));
        }
        let val = json::parse(raw).map_err(|e| e.to_string())?;
        let obj = val
            .as_object()
            .ok_or_else(|| "config root must be a JSON object".to_string())?;

        let mut cfg = AppConfig::default();

        if let Some(v) = obj.get("schema_version").and_then(|v| v.as_u64()) {
            cfg.schema_version = v as u32;
        }
        if let Some(s) = obj.get("language").and_then(|v| v.as_str()) {
            cfg.language = Language::from_str_lossy(s);
        }
        if let Some(s) = obj.get("theme").and_then(|v| v.as_str()) {
            cfg.theme = ThemeId::from_str_lossy(s);
        }
        if let Some(s) = obj.get("display_mode").and_then(|v| v.as_str()) {
            cfg.display_mode = DisplayMode::from_str_lossy(s);
        }
        if let Some(b) = obj.get("always_on_top").and_then(|v| v.as_bool()) {
            cfg.always_on_top = b;
        }
        if let Some(b) = obj.get("edge_hover_enabled").and_then(|v| v.as_bool()) {
            cfg.edge_hover_enabled = b;
        }
        if let Some(b) = obj.get("fade_enabled").and_then(|v| v.as_bool()) {
            cfg.fade_enabled = b;
        }
        if let Some(n) = obj.get("fade_duration_ms").and_then(|v| v.as_u64()) {
            cfg.fade_duration_ms = sanitize_fade_duration_ms(n as u32);
        }
        if let Some(b) = obj.get("launch_at_startup").and_then(|v| v.as_bool()) {
            cfg.launch_at_startup = b;
        }
        if let Some(b) = obj
            .get("startup_prompt_dismissed")
            .and_then(|v| v.as_bool())
        {
            cfg.startup_prompt_dismissed = b;
        }
        if let Some(b) = obj
            .get("check_updates_on_startup")
            .and_then(|v| v.as_bool())
        {
            cfg.check_updates_on_startup = b;
        }
        if let Some(b) = obj.get("paused").and_then(|v| v.as_bool()) {
            cfg.paused = b;
        }
        if let Some(v) = obj.get("pause_until_epoch_ms") {
            cfg.pause_until_epoch_ms = v.as_u64();
        }
        if let Some(n) = obj.get("polling_interval_ms").and_then(|v| v.as_u64()) {
            cfg.polling_interval_ms = sanitize_polling_interval_ms(n as u32);
        }
        if let Some(hk) = obj.get("hotkeys").and_then(|v| v.as_object()) {
            if let Some(s) = hk.get("open_panel").and_then(|v| v.as_str()) {
                cfg.hotkeys.open_panel = s.to_string();
            }
            if let Some(s) = hk.get("toggle_pause").and_then(|v| v.as_str()) {
                cfg.hotkeys.toggle_pause = s.to_string();
            }
        }
        if let Some(arr) = obj.get("rules").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(ro) = item.as_object() {
                    let Some(exe) = ro.get("exe_name").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let mut rule = AppRule::default_for(exe);
                    rule.display_name = ro
                        .get("display_name")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    if let Some(b) = ro.get("linked").and_then(|v| v.as_bool()) {
                        rule.linked = b;
                    }
                    if let Some(s) = ro.get("mode").and_then(|v| v.as_str()) {
                        let parsed = BackgroundMode::from_str_lossy(s);
                        if parsed == BackgroundMode::Off {
                            // Legacy mode="off" migrates to LINK=false + mode=DUCK so the
                            // channel stays inactive until LINK is turned on.
                            rule.linked = false;
                            rule.mode = BackgroundMode::Duck;
                        } else {
                            rule.mode = parsed;
                        }
                    }
                    if let Some(n) = ro.get("duck_percent").and_then(|v| v.as_u64()) {
                        rule.duck_percent = sanitize_duck_percent(n as u8);
                    }
                    if let Some(n) = ro.get("delay_seconds").and_then(|v| v.as_u64()) {
                        rule.delay_seconds = sanitize_delay_seconds(n as u32);
                    }
                    if let Some(b) = ro.get("delay_enabled").and_then(|v| v.as_bool()) {
                        rule.delay_enabled = b;
                    } else {
                        // Migrate legacy configs that had delay_seconds > 0 without delay_enabled.
                        rule.delay_enabled = rule.delay_seconds > 0;
                    }
                    if let Some(b) = ro.get("managed_active").and_then(|v| v.as_bool()) {
                        rule.managed_active = b;
                    }
                    if let Some(v) = ro.get("last_restore_volume").and_then(|v| v.as_f64()) {
                        rule.last_restore_volume = Some((v as f32).clamp(0.0, 1.0));
                    }
                    if let Some(b) = ro.get("last_restore_muted").and_then(|v| v.as_bool()) {
                        rule.last_restore_muted = Some(b);
                    }
                    cfg.rules.push(rule);
                }
            }
        }

        cfg.normalize();
        Ok(cfg)
    }

    pub fn to_json_pretty(&self) -> String {
        self.to_json_value().to_pretty_string()
    }

    pub fn to_json_compact(&self) -> String {
        self.to_json_value().to_compact_string()
    }
}

/// Content + metadata stamp used to detect external modifications before saving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStamp {
    pub modified_nanos: u128,
    pub len: u64,
    pub content_hash: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteMode {
    /// Normalize, pretty-print, fsync, and atomic replace.
    Full,
    /// Lightweight marker update: compact write without fsync, atomic replace.
    RecoveryMarkersOnly,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadOutcome {
    pub config: AppConfig,
    pub quarantined_path: Option<PathBuf>,
    pub created_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// On-disk file was modified by an external editor since our last load/save.
    ExternalConflict,
}

/// Safe persistent config store supporting atomic writes, external-edit conflict
/// detection, and automatic corruption quarantine.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
    last_stamp: Option<FileStamp>,
}

impl ConfigStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            last_stamp: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn last_stamp(&self) -> Option<&FileStamp> {
        self.last_stamp.as_ref()
    }

    /// Loads config from disk.
    /// - Missing file: creates default config atomically.
    /// - Corrupted / oversized file: moves it to `config.invalid-<timestamp>.json`
    ///   and repairs by writing defaults.
    pub fn load_or_repair(&mut self) -> Result<LoadOutcome, String> {
        if !self.path.exists() {
            let cfg = AppConfig::default();
            self.write_atomic(&cfg, WriteMode::Full)?;
            return Ok(LoadOutcome {
                config: cfg,
                quarantined_path: None,
                created_default: true,
            });
        }

        let meta = fs::metadata(&self.path).map_err(|e| format!("metadata error: {e}"))?;
        if meta.len() as usize > MAX_CONFIG_BYTES {
            let backup = self.quarantine_corrupt_file()?;
            let cfg = AppConfig::default();
            self.write_atomic(&cfg, WriteMode::Full)?;
            return Ok(LoadOutcome {
                config: cfg,
                quarantined_path: Some(backup),
                created_default: true,
            });
        }

        let bytes = fs::read(&self.path).map_err(|e| format!("read error: {e}"))?;
        match std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(AppConfig::from_json_str)
        {
            Ok(cfg) => {
                self.last_stamp = Some(compute_stamp(&meta, &bytes));
                Ok(LoadOutcome {
                    config: cfg,
                    quarantined_path: None,
                    created_default: false,
                })
            }
            Err(_) => {
                let backup = self.quarantine_corrupt_file()?;
                let cfg = AppConfig::default();
                self.write_atomic(&cfg, WriteMode::Full)?;
                Ok(LoadOutcome {
                    config: cfg,
                    quarantined_path: Some(backup),
                    created_default: true,
                })
            }
        }
    }

    /// Reloads the file if its on-disk stamp changed externally.
    pub fn reload_if_changed_externally(&mut self) -> Result<Option<AppConfig>, String> {
        if !self.path.exists() {
            return Ok(None);
        }
        let current = read_stamp(&self.path)?;
        if self.last_stamp.as_ref() == Some(&current) {
            return Ok(None);
        }
        let outcome = self.load_or_repair()?;
        Ok(Some(outcome.config))
    }

    /// Saves `config` atomically if the on-disk file has not changed externally.
    pub fn save(&mut self, config: &AppConfig, mode: WriteMode) -> Result<SaveOutcome, String> {
        if let Some(expected) = &self.last_stamp {
            if self.path.exists() {
                let current = read_stamp(&self.path)?;
                if &current != expected {
                    return Ok(SaveOutcome::ExternalConflict);
                }
            }
        }
        self.write_atomic(config, mode)?;
        Ok(SaveOutcome::Saved)
    }

    /// Force-saves `config` atomically, updating the recorded stamp (used after merging).
    pub fn save_force(&mut self, config: &AppConfig, mode: WriteMode) -> Result<(), String> {
        self.write_atomic(config, mode)
    }

    fn write_atomic(&mut self, config: &AppConfig, mode: WriteMode) -> Result<(), String> {
        let mut to_write = config.clone();
        let serialized = match mode {
            WriteMode::Full => {
                to_write.normalize();
                to_write.to_json_pretty()
            }
            WriteMode::RecoveryMarkersOnly => to_write.to_json_compact(),
        };

        if serialized.len() > MAX_CONFIG_BYTES {
            return Err("serialized config exceeds 128 KiB limit".to_string());
        }

        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
            }
        }

        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let file_name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.json");
        let tmp_path = self.path.with_file_name(format!(".{file_name}.tmp.{pid}.{seq}"));

        {
            let mut file = File::create(&tmp_path).map_err(|e| format!("tmp create failed: {e}"))?;
            file.write_all(serialized.as_bytes())
                .map_err(|e| format!("tmp write failed: {e}"))?;
            if mode == WriteMode::Full {
                let _ = file.sync_all();
            }
        }

        replace_file_atomically(&tmp_path, &self.path)?;
        self.last_stamp = Some(read_stamp(&self.path)?);
        Ok(())
    }

    fn quarantine_corrupt_file(&self) -> Result<PathBuf, String> {
        let ts = now_epoch_secs();
        let stem = self
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("config");
        let ext = self
            .path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("json");
        let mut candidate = self
            .path
            .with_file_name(format!("{stem}.invalid-{ts}.{ext}"));
        let mut suffix = 1u32;
        while candidate.exists() {
            candidate = self
                .path
                .with_file_name(format!("{stem}.invalid-{ts}-{suffix}.{ext}"));
            suffix += 1;
        }
        fs::rename(&self.path, &candidate)
            .map_err(|e| format!("failed to quarantine invalid config: {e}"))?;
        Ok(candidate)
    }
}

fn replace_file_atomically(tmp: &Path, dst: &Path) -> Result<(), String> {
    match fs::rename(tmp, dst) {
        Ok(()) => Ok(()),
        Err(first_err) => {
            // On Windows, fs::rename may fail if destination exists.
            // Fallback: remove destination and retry rename.
            if dst.exists() {
                fs::remove_file(dst).map_err(|e| {
                    let _ = fs::remove_file(tmp);
                    format!("replace remove failed ({first_err}): {e}")
                })?;
                fs::rename(tmp, dst).map_err(|e| {
                    let _ = fs::remove_file(tmp);
                    format!("replace rename failed: {e}")
                })
            } else {
                let _ = fs::remove_file(tmp);
                Err(format!("atomic rename failed: {first_err}"))
            }
        }
    }
}

fn read_stamp(path: &Path) -> Result<FileStamp, String> {
    let meta = fs::metadata(path).map_err(|e| format!("stamp metadata error: {e}"))?;
    let bytes = fs::read(path).map_err(|e| format!("stamp read error: {e}"))?;
    Ok(compute_stamp(&meta, &bytes))
}

fn compute_stamp(meta: &fs::Metadata, bytes: &[u8]) -> FileStamp {
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    FileStamp {
        modified_nanos,
        len: meta.len(),
        content_hash: fnv1a64(bytes),
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config_path(tag: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        dir.push(format!(
            "luna_focus_fader_test_{}_{}_{}",
            std::process::id(),
            tag,
            seq
        ));
        dir.push("config.json");
        dir
    }

    #[test]
    fn default_rule_matches_confirmed_spec() {
        let rule = AppRule::default_for("FFXIV_DX11.exe");
        assert_eq!(rule.exe_name, "ffxiv_dx11.exe");
        assert!(!rule.linked, "new apps default to LINK = OFF");
        assert_eq!(rule.mode, BackgroundMode::Duck, "new apps default to DUCK");
        assert_eq!(rule.duck_percent, 20, "default duck percent is 20%");
    }

    #[test]
    fn duck_percent_snaps_to_5_percent_steps() {
        assert_eq!(sanitize_duck_percent(0), 0);
        assert_eq!(sanitize_duck_percent(2), 0);
        assert_eq!(sanitize_duck_percent(3), 5);
        assert_eq!(sanitize_duck_percent(22), 20);
        assert_eq!(sanitize_duck_percent(23), 25);
        assert_eq!(sanitize_duck_percent(100), 95);
    }

    #[test]
    fn roundtrip_full_config_json() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.language, Language::Ja);
        cfg.language = Language::En;
        cfg.theme = ThemeId::LightBlue;
        cfg.display_mode = DisplayMode::Drawer;
        cfg.always_on_top = true;
        cfg.edge_hover_enabled = true;
        cfg.fade_duration_ms = 500;
        cfg.paused = true;
        cfg.pause_until_epoch_ms = Some(1_798_000_000_000);
        cfg.hotkeys.open_panel = "Alt+Shift+F".to_string();
        cfg.hotkeys.toggle_pause = "Alt+Shift+P".to_string();

        let mut r1 = AppRule::default_for("ffxiv_dx11.exe");
        r1.linked = true;
        r1.mode = BackgroundMode::Duck;
        r1.duck_percent = 15;
        r1.delay_enabled = true;
        r1.delay_seconds = 30;
        r1.managed_active = true;
        r1.last_restore_volume = Some(0.8);
        r1.last_restore_muted = Some(false);
        cfg.upsert_rule(r1);

        let mut r2 = AppRule::default_for("manosaba.exe");
        r2.linked = true;
        r2.mode = BackgroundMode::Mute;
        r2.delay_enabled = false;
        r2.delay_seconds = 10;
        cfg.upsert_rule(r2);

        let json_str = cfg.to_json_pretty();
        let parsed = AppConfig::from_json_str(&json_str).expect("roundtrip parse");
        assert_eq!(parsed, cfg);
        assert!(parsed.find_rule("FFXIV_DX11.EXE").unwrap().delay_enabled);
        assert_eq!(parsed.find_rule("FFXIV_DX11.EXE").unwrap().delay_seconds, 30);
        assert!(!parsed.find_rule("manosaba.exe").unwrap().delay_enabled);
        assert_eq!(parsed.find_rule("manosaba.exe").unwrap().delay_seconds, 10);

        // Legacy fade_enabled=false / fade_duration_ms values must be ignored (always ON at 500ms)
        let legacy_fade = json_str
            .replace("\"fade_enabled\": true", "\"fade_enabled\": false")
            .replace("\"fade_duration_ms\": 500", "\"fade_duration_ms\": 120");
        let parsed_fade = AppConfig::from_json_str(&legacy_fade).expect("legacy fade parse");
        assert!(parsed_fade.fade_enabled);
        assert_eq!(parsed_fade.fade_duration_ms, DEFAULT_FADE_DURATION_MS);

        // Legacy "window" display_mode must auto-migrate to Drawer
        let legacy = json_str.replace("\"drawer\"", "\"window\"");
        let migrated = AppConfig::from_json_str(&legacy).expect("legacy window parse");
        assert_eq!(migrated.display_mode, DisplayMode::Drawer);
    }

    #[test]
    fn atomic_save_and_external_conflict_detection() {
        let path = temp_config_path("conflict");
        let mut store = ConfigStore::new(&path);
        let loaded = store.load_or_repair().expect("initial load");
        assert!(loaded.created_default);
        assert!(loaded.quarantined_path.is_none());

        let mut cfg = loaded.config;
        cfg.theme = ThemeId::DarkBlue;
        assert_eq!(
            store.save(&cfg, WriteMode::Full).expect("save"),
            SaveOutcome::Saved
        );

        // Simulate external modification
        let mut external = cfg.clone();
        external.theme = ThemeId::LightPink;
        fs::write(&path, external.to_json_pretty()).expect("external edit");

        cfg.theme = ThemeId::DarkYellow;
        assert_eq!(
            store.save(&cfg, WriteMode::Full).expect("conflict check"),
            SaveOutcome::ExternalConflict
        );

        // Reload detects the external change
        let reloaded = store
            .reload_if_changed_externally()
            .expect("reload")
            .expect("should have reloaded");
        assert_eq!(reloaded.theme, ThemeId::LightPink);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_config_is_quarantined_and_repaired() {
        let path = temp_config_path("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ broken json !!!").unwrap();

        let mut store = ConfigStore::new(&path);
        let outcome = store.load_or_repair().expect("repair");
        assert!(outcome.created_default);
        let backup = outcome
            .quarantined_path
            .expect("corrupt file should be quarantined");
        assert!(backup.exists());
        assert!(backup
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("config.invalid-"));

        // Repaired file should load cleanly now
        let reloaded = store.load_or_repair().expect("re-load repaired");
        assert!(!reloaded.created_default);
        assert!(reloaded.quarantined_path.is_none());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn recovery_markers_lightweight_write_persists() {
        let path = temp_config_path("markers");
        let mut store = ConfigStore::new(&path);
        let mut cfg = store.load_or_repair().unwrap().config;

        assert!(cfg.set_recovery_marker("ffxiv_dx11.exe", true, Some(0.75), Some(false)));
        assert_eq!(
            store.save(&cfg, WriteMode::RecoveryMarkersOnly).unwrap(),
            SaveOutcome::Saved
        );

        let mut store2 = ConfigStore::new(&path);
        let reloaded = store2.load_or_repair().unwrap().config;
        let r = reloaded.find_rule("ffxiv_dx11.exe").unwrap();
        assert!(r.managed_active);
        assert_eq!(r.last_restore_volume, Some(0.75));
        assert_eq!(r.last_restore_muted, Some(false));

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn pause_until_expires_and_resumes() {
        let mut cfg = AppConfig::default();
        cfg.paused = true;
        cfg.pause_until_epoch_ms = Some(1_000_000);
        assert!(!cfg.check_pause_expiry(999_999));
        assert!(cfg.paused);

        assert!(cfg.check_pause_expiry(1_000_000));
        assert!(!cfg.paused);
        assert_eq!(cfg.pause_until_epoch_ms, None);
    }

    #[test]
    fn legacy_config_without_updater_key_defaults_check_updates_to_true() {
        let legacy_json = r#"{"schema_version":1,"language":"ja","theme":"dark-white","rules":[]}"#;
        let parsed = AppConfig::from_json_str(legacy_json).expect("parse legacy config");
        assert!(parsed.check_updates_on_startup);

        let mut disabled = parsed;
        disabled.check_updates_on_startup = false;
        let roundtrip = AppConfig::from_json_str(&disabled.to_json_pretty()).expect("roundtrip");
        assert!(!roundtrip.check_updates_on_startup);
    }
}
