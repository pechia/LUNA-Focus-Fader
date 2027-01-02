//! In-memory mock audio backend for non-Windows development and preview.

#![cfg(any(not(windows), test))]

use std::sync::Mutex;

use focus_fader_core::ownership::{AudioState, SessionKey};

use crate::audio::{
    AudioBackend, AudioSnapshot, LiveAudioSession, MasterDeviceInfo, OutputDeviceInfo,
};

pub struct MockAudioBackend {
    snapshot: Mutex<AudioSnapshot>,
}

impl MockAudioBackend {
    pub fn new() -> Self {
        let initial = AudioSnapshot {
            master: MasterDeviceInfo {
                device_id: "mock-sonar-gaming".to_string(),
                friendly_name: "SteelSeries Sonar - Gaming".to_string(),
                volume: 0.72,
                muted: false,
            },
            output_devices: vec![
                OutputDeviceInfo {
                    device_id: "mock-sonar-gaming".to_string(),
                    friendly_name: "SteelSeries Sonar - Gaming".to_string(),
                    is_default: true,
                },
                OutputDeviceInfo {
                    device_id: "mock-speakers".to_string(),
                    friendly_name: "Speakers (Realtek Audio)".to_string(),
                    is_default: false,
                },
            ],
            sessions: vec![
                LiveAudioSession {
                    key: SessionKey::new("mock-sonar-gaming", "mock-inst-ff14", 4201),
                    exe_name: "ffxiv_dx11.exe".to_string(),
                    exe_path: None,
                    display_name: "FINAL FANTASY XIV".to_string(),
                    device_name: "SteelSeries Sonar - Gaming".to_string(),
                    state: AudioState::new(0.82, false),
                    peak: 0.56,
                    is_playing: true,
                },
                LiveAudioSession {
                    key: SessionKey::new("mock-sonar-gaming", "mock-inst-manosaba", 4202),
                    exe_name: "manosaba.exe".to_string(),
                    exe_path: None,
                    display_name: "Manosaba".to_string(),
                    device_name: "SteelSeries Sonar - Gaming".to_string(),
                    state: AudioState::new(0.75, false),
                    peak: 0.34,
                    is_playing: true,
                },
                LiveAudioSession {
                    key: SessionKey::new("mock-sonar-chat", "mock-inst-discord", 4203),
                    exe_name: "discord.exe".to_string(),
                    exe_path: None,
                    display_name: "Discord".to_string(),
                    device_name: "SteelSeries Sonar - Chat".to_string(),
                    state: AudioState::new(0.90, false),
                    peak: 0.18,
                    is_playing: true,
                },
                LiveAudioSession {
                    key: SessionKey::new("mock-sonar-media", "mock-inst-spotify", 4204),
                    exe_name: "spotify.exe".to_string(),
                    exe_path: None,
                    display_name: "Spotify".to_string(),
                    device_name: "SteelSeries Sonar - Media".to_string(),
                    state: AudioState::new(0.55, false),
                    peak: 0.42,
                    is_playing: true,
                },
            ],
            watched_device_ids: vec![
                "mock-sonar-gaming".to_string(),
                "mock-sonar-chat".to_string(),
                "mock-sonar-media".to_string(),
            ],
            ok: true,
        };
        Self {
            snapshot: Mutex::new(initial),
        }
    }
}

impl AudioBackend for MockAudioBackend {
    fn snapshot(&self) -> AudioSnapshot {
        self.snapshot
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn set_session_volume(&self, key: &SessionKey, volume: f32) -> Result<AudioState, String> {
        let mut guard = self.snapshot.lock().map_err(|_| "lock poisoned".to_string())?;
        let sess = guard
            .sessions
            .iter_mut()
            .find(|s| &s.key == key)
            .ok_or_else(|| "session not found".to_string())?;
        sess.state.volume = volume.clamp(0.0, 1.0);
        Ok(sess.state)
    }

    fn set_session_mute(&self, key: &SessionKey, muted: bool) -> Result<AudioState, String> {
        let mut guard = self.snapshot.lock().map_err(|_| "lock poisoned".to_string())?;
        let sess = guard
            .sessions
            .iter_mut()
            .find(|s| &s.key == key)
            .ok_or_else(|| "session not found".to_string())?;
        sess.state.muted = muted;
        Ok(sess.state)
    }

    fn read_session_state(&self, key: &SessionKey) -> Result<AudioState, String> {
        let guard = self.snapshot.lock().map_err(|_| "lock poisoned".to_string())?;
        let sess = guard
            .sessions
            .iter()
            .find(|s| &s.key == key)
            .ok_or_else(|| "session not found".to_string())?;
        Ok(sess.state)
    }

    fn fade_session_volume(
        &self,
        key: &SessionKey,
        target_volume: f32,
        target_muted: Option<bool>,
        _fade_enabled: bool,
        _duration_ms: u32,
    ) -> Result<AudioState, String> {
        let mut guard = self.snapshot.lock().map_err(|_| "lock poisoned".to_string())?;
        let sess = guard
            .sessions
            .iter_mut()
            .find(|s| &s.key == key)
            .ok_or_else(|| "session not found".to_string())?;
        sess.state.volume = target_volume.clamp(0.0, 1.0);
        if let Some(m) = target_muted {
            sess.state.muted = m;
        }
        Ok(sess.state)
    }

    fn set_master_volume(&self, volume: f32) -> Result<(), String> {
        let mut guard = self.snapshot.lock().map_err(|_| "lock poisoned".to_string())?;
        guard.master.volume = volume.clamp(0.0, 1.0);
        Ok(())
    }

    fn set_master_mute(&self, muted: bool) -> Result<(), String> {
        let mut guard = self.snapshot.lock().map_err(|_| "lock poisoned".to_string())?;
        guard.master.muted = muted;
        Ok(())
    }

    fn set_default_output_device(&self, device_id: &str) -> Result<(), String> {
        let mut guard = self.snapshot.lock().map_err(|_| "lock poisoned".to_string())?;
        let mut found_name = None;
        for d in &mut guard.output_devices {
            d.is_default = d.device_id == device_id;
            if d.is_default {
                found_name = Some(d.friendly_name.clone());
            }
        }
        if let Some(name) = found_name {
            guard.master.device_id = device_id.to_string();
            guard.master.friendly_name = name;
            Ok(())
        } else {
            Err("device not found".to_string())
        }
    }
}
