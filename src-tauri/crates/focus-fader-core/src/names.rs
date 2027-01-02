//! Executable and process name normalization utilities.

/// Normalizes a process path or executable name to a canonical lowercase filename.
///
/// Examples:
/// - `"C:\\Program Files\\Game\\FFXIV_DX11.exe"` -> `"ffxiv_dx11.exe"`
/// - `"  Discord.EXE  "` -> `"discord.exe"`
pub fn normalize_exe_name(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let file_part = trimmed
        .rsplit(|c| c == '\\' || c == '/')
        .next()
        .unwrap_or(trimmed);
    file_part.trim().to_ascii_lowercase()
}

/// Derives a clean human-readable display name from an executable filename when
/// no OS file description is available.
///
/// Example: `"ffxiv_dx11.exe"` -> `"ffxiv_dx11"`, `"Discord.exe"` -> `"Discord"`
pub fn display_name_from_exe(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let file_part = trimmed
        .rsplit(|c| c == '\\' || c == '/')
        .next()
        .unwrap_or(trimmed)
        .trim();
    if let Some(stripped) = strip_exe_suffix(file_part) {
        if !stripped.is_empty() {
            return stripped.to_string();
        }
    }
    file_part.to_string()
}

fn strip_exe_suffix(name: &str) -> Option<&str> {
    // `get` (not slicing): the last 4 bytes may fall inside a multibyte character.
    let split = name.len().checked_sub(4)?;
    name.get(split..)
        .filter(|suffix| suffix.eq_ignore_ascii_case(".exe"))
        .and_then(|_| name.get(..split))
}

/// Case-insensitive check on normalized executable names.
pub fn same_exe_name(a: &str, b: &str) -> bool {
    let na = normalize_exe_name(a);
    let nb = normalize_exe_name(b);
    !na.is_empty() && na == nb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_and_unix_paths() {
        assert_eq!(
            normalize_exe_name(r"C:\Games\FFXIV\game\ffxiv_dx11.exe"),
            "ffxiv_dx11.exe"
        );
        assert_eq!(normalize_exe_name("  \"Discord.EXE\"  "), "discord.exe");
        assert_eq!(normalize_exe_name("/usr/bin/Firefox"), "firefox");
    }

    #[test]
    fn derives_display_name() {
        assert_eq!(display_name_from_exe(r"C:\App\Spotify.exe"), "Spotify");
        assert_eq!(display_name_from_exe("chrome.EXE"), "chrome");
        assert_eq!(display_name_from_exe("custom_app"), "custom_app");
    }

    #[test]
    fn compares_exe_names_case_insensitively() {
        assert!(same_exe_name("FFXIV_DX11.exe", r"D:\Game\ffxiv_dx11.EXE"));
        assert!(!same_exe_name("", ""));
        assert!(!same_exe_name("game_a.exe", "game_b.exe"));
    }

    #[test]
    fn multibyte_name_without_exe_suffix_does_not_panic() {
        assert_eq!(display_name_from_exe("C:\\ゲーム"), "ゲーム");
    }
}
