//! OS audio backend abstraction.
//!
//! - Per-app session control uses `IAudioSessionManager2` / `IAudioSessionControl2`
//!   / `ISimpleAudioVolume` (plus `IAudioMeterInformation` for real-time VU meters).
//! - Default render device master volume display (% units) uses `IAudioEndpointVolume`.

use focus_fader_core::ownership::{AudioState, SessionKey};

#[cfg(windows)]
pub mod windows_core_audio;
#[cfg(any(not(windows), test))]
pub mod mock_audio;

/// Active Windows render device entry for the output device switcher.
#[derive(Debug, Clone)]
pub struct OutputDeviceInfo {
    pub device_id: String,
    pub friendly_name: String,
    pub is_default: bool,
}

/// Live default output device master volume information (from `IAudioEndpointVolume`).
#[derive(Debug, Clone)]
pub struct MasterDeviceInfo {
    pub device_id: String,
    pub friendly_name: String,
    /// Master output volume as scalar `0.0..=1.0` (displayed in UI as integer `%`).
    pub volume: f32,
    pub muted: bool,
}

impl Default for MasterDeviceInfo {
    fn default() -> Self {
        Self {
            device_id: String::new(),
            friendly_name: "Default Output".to_string(),
            volume: 1.0,
            muted: false,
        }
    }
}

/// Live audio session record enumerated from the active output chain.
#[derive(Debug, Clone)]
pub struct LiveAudioSession {
    pub key: SessionKey,
    pub exe_name: String,
    pub exe_path: Option<String>,
    pub display_name: String,
    pub device_name: String,
    pub state: AudioState,
    /// Real-time peak level `0.0..=1.0` from `IAudioMeterInformation`.
    pub peak: f32,
    pub is_playing: bool,
}

/// Complete snapshot polled from the audio backend.
#[derive(Debug, Clone, Default)]
pub struct AudioSnapshot {
    pub master: MasterDeviceInfo,
    pub output_devices: Vec<OutputDeviceInfo>,
    pub sessions: Vec<LiveAudioSession>,
    /// Devices whose sessions are listed in `sessions`.
    pub watched_device_ids: Vec<String>,
    /// False when the audio worker did not answer. An empty session list then means
    /// "unknown", not "every app has gone".
    pub ok: bool,
}

/// Thread-safe backend interface implemented by Windows Core Audio (real) and mock (non-Windows).
pub trait AudioBackend: Send + Sync {
    /// Enumerates live sessions on the active output chain plus default device master volume.
    fn snapshot(&self) -> AudioSnapshot;

    /// Immediately sets a session's master volume scalar (`0.0..=1.0`) and returns the
    /// post-write live `(volume, muted)` state read back from Core Audio.
    fn set_session_volume(&self, key: &SessionKey, volume: f32) -> Result<AudioState, String>;

    /// Immediately sets a session's mute flag and returns the post-write live `(volume, muted)` state.
    fn set_session_mute(&self, key: &SessionKey, muted: bool) -> Result<AudioState, String>;

    /// Reads the current live `(volume, muted)` state of a single session.
    fn read_session_state(&self, key: &SessionKey) -> Result<AudioState, String>;

    /// Smoothly fades a session's volume from its current level to `target_volume` over
    /// `duration_ms` (or sets immediately when `!fade_enabled`). Aborts early if an
    /// external user volume/mute change is detected mid-fade, returning the actual
    /// post-operation state read back from the session.
    fn fade_session_volume(
        &self,
        key: &SessionKey,
        target_volume: f32,
        target_muted: Option<bool>,
        fade_enabled: bool,
        duration_ms: u32,
    ) -> Result<AudioState, String>;

    /// Sets the Windows default render device master volume scalar (`0.0..=1.0`).
    fn set_master_volume(&self, volume: f32) -> Result<(), String>;

    /// Sets the Windows default render device master mute state.
    fn set_master_mute(&self, muted: bool) -> Result<(), String>;

    /// Switches the Windows default output (render) device by endpoint device ID.
    fn set_default_output_device(&self, device_id: &str) -> Result<(), String>;
}

#[cfg(windows)]
pub fn create_audio_backend<F>(on_topology_or_session_change: F) -> Box<dyn AudioBackend>
where
    F: Fn() + Send + Sync + 'static,
{
    Box::new(windows_core_audio::WindowsCoreAudioBackend::spawn(
        on_topology_or_session_change,
    ))
}

#[cfg(not(windows))]
pub fn create_audio_backend<F>(_on_topology_or_session_change: F) -> Box<dyn AudioBackend>
where
    F: Fn() + Send + Sync + 'static,
{
    Box::new(mock_audio::MockAudioBackend::new())
}
