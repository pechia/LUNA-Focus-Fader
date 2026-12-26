//! App-level (process/executable) session aggregation.
//!
//! Windows Core Audio frequently exposes multiple audio sessions for a single
//! application (for example, Discord creating separate sessions for voice,
//! notifications, and stream audio, or across SteelSeries Sonar virtual
//! channels). Focus Fader presents one channel strip per normalized executable
//! name and applies manual volume/mute operations uniformly to all underlying
//! sessions belonging to that app.

use std::collections::BTreeMap;

use crate::names::normalize_exe_name;
use crate::ownership::SessionKey;

/// Lightweight input record representing one live Core Audio session before aggregation.
#[derive(Debug, Clone)]
pub struct RawSessionEntry {
    pub key: SessionKey,
    pub exe_name: String,
    pub display_name: String,
    pub device_name: String,
    pub exe_path: Option<String>,
    pub volume: f32,
    pub muted: bool,
    pub peak: f32,
    pub is_playing: bool,
    pub is_foreground: bool,
    pub automation_active: bool,
}

/// Aggregated app-level mixer entry representing one or more underlying sessions.
#[derive(Debug, Clone)]
pub struct AggregatedAppSession {
    /// Stable app-scoped identifier (`app:<normalized_exe_name>`).
    pub app_id: String,
    /// Normalized executable name (lowercase).
    pub exe_name: String,
    /// Representative display name.
    pub display_name: String,
    /// Joined unique device names (e.g. "SteelSeries Sonar - Chat").
    pub device_name: String,
    /// First available executable path for icon extraction.
    pub exe_path: Option<String>,
    /// Representative PID (prefers playing session, otherwise first session).
    pub representative_pid: u32,
    /// Representative device ID.
    pub representative_device_id: String,
    /// Representative instance ID.
    pub representative_instance_id: String,
    /// All underlying Core Audio session keys controlled by this app strip.
    pub keys: Vec<SessionKey>,
    /// Representative volume scalar in 0.0..=1.0 (prefers playing non-muted sessions;
    /// falls back to max volume across sessions so active level is always visible).
    pub volume: f32,
    /// True only when EVERY underlying session in the app group is muted.
    pub muted: bool,
    /// Maximum live peak across all underlying sessions.
    pub peak: f32,
    /// True if any underlying session is actively playing.
    pub is_playing: bool,
    /// True if any underlying session belongs to the foreground app.
    pub is_foreground: bool,
    /// True if automation currently owns any underlying session.
    pub automation_active: bool,
}

/// Builds a stable app-scoped identifier from an executable name.
pub fn app_session_id(exe_name: &str) -> String {
    format!("app:{}", normalize_exe_name(exe_name))
}

/// Aggregates raw audio sessions into one entry per normalized executable name.
///
/// Aggregation policy:
/// - **Grouping key**: `normalize_exe_name(exe_name)` (case-insensitive).
/// - **Volume**: Prefer unmuted playing sessions; otherwise unmuted sessions;
///   otherwise all sessions. Within the preferred set, take the maximum volume
///   so an active voice/game stream is not masked by an idle 0% helper session.
/// - **Mute**: `true` only if all sessions in the group are muted.
/// - **VU Peak**: Maximum `peak` across all sessions in the group.
/// - **Playback / Foreground / Automation flags**: Logical OR across all sessions.
/// - **Control target**: All `SessionKey`s in the group are preserved in `keys`
///   so manual volume/mute edits apply uniformly to every session of that app.
pub fn aggregate_sessions_by_app(raw: &[RawSessionEntry]) -> Vec<AggregatedAppSession> {
    let mut groups: BTreeMap<String, Vec<&RawSessionEntry>> = BTreeMap::new();
    for entry in raw {
        let exe = normalize_exe_name(&entry.exe_name);
        if exe.is_empty() {
            continue;
        }
        groups.entry(exe).or_default().push(entry);
    }

    let mut result = Vec::with_capacity(groups.len());

    for (exe, entries) in groups {
        let primary = entries
            .iter()
            .copied()
            .find(|e| e.is_playing && !e.muted)
            .or_else(|| entries.iter().copied().find(|e| !e.muted))
            .unwrap_or(entries[0]);

        let volume = select_representative_volume(&entries);
        let muted = entries.iter().all(|e| e.muted);
        let peak = entries
            .iter()
            .map(|e| e.peak.clamp(0.0, 1.0))
            .fold(0.0f32, f32::max);
        let is_playing = entries.iter().any(|e| e.is_playing);
        let is_foreground = entries.iter().any(|e| e.is_foreground);
        let automation_active = entries.iter().any(|e| e.automation_active);

        let mut unique_devices: Vec<&str> = Vec::new();
        for e in &entries {
            let dn = e.device_name.trim();
            if !dn.is_empty() && !unique_devices.contains(&dn) {
                unique_devices.push(dn);
            }
        }
        let device_name = unique_devices.join(" / ");

        let display_name = entries
            .iter()
            .find(|e| !e.display_name.trim().is_empty())
            .map(|e| e.display_name.clone())
            .unwrap_or_else(|| exe.clone());

        let exe_path = entries.iter().find_map(|e| e.exe_path.clone());
        let keys = entries.iter().map(|e| e.key.clone()).collect();

        result.push(AggregatedAppSession {
            app_id: app_session_id(&exe),
            exe_name: exe,
            display_name,
            device_name,
            exe_path,
            representative_pid: primary.key.pid,
            representative_device_id: primary.key.device_id.clone(),
            representative_instance_id: primary.key.instance_id.clone(),
            keys,
            volume,
            muted,
            peak,
            is_playing,
            is_foreground,
            automation_active,
        });
    }

    // Deterministic sort: display_name (case-insensitive), then exe_name
    result.sort_by(|a, b| {
        a.display_name
            .to_ascii_lowercase()
            .cmp(&b.display_name.to_ascii_lowercase())
            .then_with(|| a.exe_name.cmp(&b.exe_name))
    });

    result
}

fn select_representative_volume(entries: &[&RawSessionEntry]) -> f32 {
    let active_unmuted: Vec<f32> = entries
        .iter()
        .filter(|e| e.is_playing && !e.muted)
        .map(|e| e.volume.clamp(0.0, 1.0))
        .collect();
    if !active_unmuted.is_empty() {
        return active_unmuted.into_iter().fold(0.0f32, f32::max);
    }

    let unmuted: Vec<f32> = entries
        .iter()
        .filter(|e| !e.muted)
        .map(|e| e.volume.clamp(0.0, 1.0))
        .collect();
    if !unmuted.is_empty() {
        return unmuted.into_iter().fold(0.0f32, f32::max);
    }

    entries
        .iter()
        .map(|e| e.volume.clamp(0.0, 1.0))
        .fold(0.0f32, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_entry(
        exe: &str,
        display: &str,
        device: &str,
        pid: u32,
        inst: &str,
        vol: f32,
        muted: bool,
        peak: f32,
        playing: bool,
    ) -> RawSessionEntry {
        RawSessionEntry {
            key: SessionKey::new(device, inst, pid),
            exe_name: exe.to_string(),
            display_name: display.to_string(),
            device_name: device.to_string(),
            exe_path: Some(format!("C:\\Apps\\{exe}")),
            volume: vol,
            muted,
            peak,
            is_playing: playing,
            is_foreground: false,
            automation_active: false,
        }
    }

    #[test]
    fn aggregates_three_discord_sessions_into_one_strip() {
        let raw = vec![
            mk_entry("Discord.exe", "Discord", "Sonar - Chat", 1001, "inst-1", 0.80, false, 0.42, true),
            mk_entry("discord.exe", "Discord", "Sonar - Chat", 1002, "inst-2", 0.50, true, 0.00, false),
            mk_entry("DISCORD.EXE", "Discord", "Sonar - Game", 1003, "inst-3", 0.65, false, 0.18, true),
            mk_entry("ffxiv_dx11.exe", "FINAL FANTASY XIV", "Sonar - Game", 2001, "inst-ff", 0.90, false, 0.55, true),
        ];

        let grouped = aggregate_sessions_by_app(&raw);
        assert_eq!(grouped.len(), 2);

        let discord = grouped.iter().find(|g| g.exe_name == "discord.exe").unwrap();
        assert_eq!(discord.app_id, "app:discord.exe");
        assert_eq!(discord.keys.len(), 3);
        assert!((discord.volume - 0.80).abs() < 1e-6);
        assert!(!discord.muted);
        assert!((discord.peak - 0.42).abs() < 1e-6);
        assert!(discord.is_playing);
        assert_eq!(discord.device_name, "Sonar - Chat / Sonar - Game");
    }

    #[test]
    fn app_is_muted_only_when_every_session_is_muted() {
        let all_muted = vec![
            mk_entry("discord.exe", "Discord", "Sonar - Chat", 1001, "i1", 0.70, true, 0.0, false),
            mk_entry("discord.exe", "Discord", "Sonar - Chat", 1002, "i2", 0.70, true, 0.0, false),
        ];
        let g1 = aggregate_sessions_by_app(&all_muted);
        assert_eq!(g1.len(), 1);
        assert!(g1[0].muted);
        assert!((g1[0].volume - 0.70).abs() < 1e-6);

        let mixed = vec![
            mk_entry("discord.exe", "Discord", "Sonar - Chat", 1001, "i1", 0.70, true, 0.0, false),
            mk_entry("discord.exe", "Discord", "Sonar - Chat", 1002, "i2", 0.45, false, 0.1, true),
        ];
        let g2 = aggregate_sessions_by_app(&mixed);
        assert!(!g2[0].muted);
        assert!((g2[0].volume - 0.45).abs() < 1e-6);
    }

    #[test]
    fn merges_foreground_and_automation_flags_with_or() {
        let mut s1 = mk_entry("manosaba.exe", "Manosaba", "Sonar - Game", 3001, "i1", 0.2, false, 0.1, true);
        s1.automation_active = true;
        let mut s2 = mk_entry("manosaba.exe", "Manosaba", "Sonar - Game", 3002, "i2", 0.2, false, 0.3, false);
        s2.is_foreground = true;

        let grouped = aggregate_sessions_by_app(&[s1, s2]);
        assert_eq!(grouped.len(), 1);
        assert!(grouped[0].automation_active);
        assert!(grouped[0].is_foreground);
        assert!((grouped[0].peak - 0.3).abs() < 1e-6);
    }
}
