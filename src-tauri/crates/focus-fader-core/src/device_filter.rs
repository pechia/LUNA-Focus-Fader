//! Active output chain filtering.
//!
//! Per specification:
//! - Do NOT list all audio endpoints indiscriminately (inactive/unrelated devices
//!   clutter the mixer).
//! - Target the active output flow:
//!   1. Default render endpoint (`eConsole`)
//!   2. Default communications render endpoint (`eCommunications`)
//!   3. Upstream virtual mixer endpoints feeding the active output chain
//!      (e.g. SteelSeries Sonar Game/Chat/Media/Aux, VoiceMeeter, Elgato Wave Link)
//!      when active.
//! - System sounds sessions (`is_system_sounds == true` or `pid == 0`) are always
//!   excluded from both display and automation.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointDescriptor {
    pub device_id: String,
    pub friendly_name: String,
    pub is_default_console: bool,
    pub is_default_communications: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualMixerFamily {
    SteelSeriesSonar,
    VoiceMeeter,
    ElgatoWaveLink,
    GoXlr,
}

/// Identifies known virtual audio mixer families from an endpoint friendly name.
pub fn detect_virtual_mixer_family(friendly_name: &str) -> Option<VirtualMixerFamily> {
    let lower = friendly_name.to_ascii_lowercase();
    if lower.contains("steelseries sonar") {
        Some(VirtualMixerFamily::SteelSeriesSonar)
    } else if lower.contains("voicemeeter") || lower.contains("vb-audio voicemeeter") {
        Some(VirtualMixerFamily::VoiceMeeter)
    } else if lower.contains("wave link") || lower.contains("elgato wave") {
        Some(VirtualMixerFamily::ElgatoWaveLink)
    } else if lower.contains("tc-helicon goxlr") || lower.contains("goxlr") {
        Some(VirtualMixerFamily::GoXlr)
    } else {
        None
    }
}

/// Filters active render endpoints down to the user's current output flow.
///
/// Rules:
/// - Inactive endpoints are never included.
/// - Default console and default communications endpoints are always included.
/// - If any default endpoint belongs to a known virtual mixer family (e.g.
///   SteelSeries Sonar Gaming as default), all active sibling channels in that
///   same virtual mixer family (e.g. Sonar Chat, Sonar Media, Sonar Aux) are
///   included as part of the upstream virtual device chain.
/// - Even if a physical headset is set as default console while Sonar/Wave Link
///   is active as default communications (or vice versa), sibling virtual channels
///   for any active virtual mixer family present on a default endpoint are included.
/// - Results are deterministically sorted by `device_id` for stable ordering.
pub fn select_output_chain_endpoints(endpoints: &[EndpointDescriptor]) -> Vec<EndpointDescriptor> {
    let mut active_families: Vec<VirtualMixerFamily> = Vec::new();
    for ep in endpoints {
        if !ep.is_active {
            continue;
        }
        if ep.is_default_console || ep.is_default_communications {
            if let Some(fam) = detect_virtual_mixer_family(&ep.friendly_name) {
                if !active_families.contains(&fam) {
                    active_families.push(fam);
                }
            }
        }
    }

    let mut selected: Vec<EndpointDescriptor> = endpoints
        .iter()
        .filter(|ep| {
            if !ep.is_active {
                return false;
            }
            if ep.is_default_console || ep.is_default_communications {
                return true;
            }
            if let Some(fam) = detect_virtual_mixer_family(&ep.friendly_name) {
                return active_families.contains(&fam);
            }
            false
        })
        .cloned()
        .collect();

    selected.sort_by(|a, b| a.device_id.cmp(&b.device_id));
    selected
}

/// Returns `true` if a session should be hidden/ignored as a Windows system sound.
pub fn is_excluded_system_session(is_system_sounds: bool, pid: u32, exe_name: &str) -> bool {
    if is_system_sounds || pid == 0 {
        return true;
    }
    let lower = exe_name.trim().to_ascii_lowercase();
    lower == "idle" || lower == "system"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(id: &str, name: &str, def_con: bool, def_comm: bool, active: bool) -> EndpointDescriptor {
        EndpointDescriptor {
            device_id: id.to_string(),
            friendly_name: name.to_string(),
            is_default_console: def_con,
            is_default_communications: def_comm,
            is_active: active,
        }
    }

    #[test]
    fn selects_default_plus_sonar_virtual_chain_and_excludes_unrelated_hdmi() {
        let endpoints = vec![
            ep(
                "dev-3",
                "SteelSeries Sonar - Gaming (SteelSeries Sonar Virtual Audio Device)",
                true,
                false,
                true,
            ),
            ep(
                "dev-1",
                "SteelSeries Sonar - Chat (SteelSeries Sonar Virtual Audio Device)",
                false,
                true,
                true,
            ),
            ep(
                "dev-2",
                "SteelSeries Sonar - Media (SteelSeries Sonar Virtual Audio Device)",
                false,
                false,
                true,
            ),
            ep(
                "dev-4",
                "SteelSeries Sonar - Aux (SteelSeries Sonar Virtual Audio Device)",
                false,
                false,
                true,
            ),
            ep("dev-5", "DELL U2723QE (NVIDIA High Definition Audio)", false, false, true),
            ep("dev-6", "Headphones (Disconnected)", false, false, false),
        ];

        let selected = select_output_chain_endpoints(&endpoints);
        let ids: Vec<&str> = selected.iter().map(|e| e.device_id.as_str()).collect();
        assert_eq!(ids, vec!["dev-1", "dev-2", "dev-3", "dev-4"]);
    }

    #[test]
    fn excludes_unused_virtual_mixer_when_physical_speaker_is_default() {
        let endpoints = vec![
            ep("dev-spk", "Speakers (Realtek High Definition Audio)", true, true, true),
            ep("dev-sonar", "SteelSeries Sonar - Media", false, false, true),
            ep("dev-hdmi", "Monitor HDMI Audio", false, false, true),
        ];

        let selected = select_output_chain_endpoints(&endpoints);
        let ids: Vec<&str> = selected.iter().map(|e| e.device_id.as_str()).collect();
        assert_eq!(ids, vec!["dev-spk"]);
    }

    #[test]
    fn excludes_system_sounds_sessions() {
        assert!(is_excluded_system_session(true, 1234, "explorer.exe"));
        assert!(is_excluded_system_session(false, 0, ""));
        assert!(!is_excluded_system_session(false, 4242, "ffxiv_dx11.exe"));
    }
}
