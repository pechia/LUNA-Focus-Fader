//! Windows login startup registration (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
//!
//! Features:
//! - Idempotent write (checks existing registry value before mutating).
//! - Launches minimized to tray with `--minimized`.
//! - Enforces the 260 UTF-16 code-unit Run-key command limit.

#[cfg(windows)]
const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
#[cfg(windows)]
const RUN_VALUE_NAME: &str = "LUNA Focus Fader";
#[cfg(windows)]
const MAX_RUN_VALUE_UTF16: usize = 260;

#[cfg(windows)]
pub fn sync_launch_at_startup(enabled: bool) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, REG_VALUE_TYPE,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    let subkey = to_wide(RUN_KEY_PATH);
    let value_name = to_wide(RUN_VALUE_NAME);

    unsafe {
        let mut hkey = HKEY::default();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ | KEY_WRITE,
            &mut hkey,
        );
        if status.is_err() {
            return Err(format!("Failed to open HKCU Run key: {:?}", status));
        }

        let res = (|| -> Result<(), String> {
            // Read existing value for idempotency.
            let mut val_type = REG_VALUE_TYPE(0);
            let mut buf = vec![0u8; 1024];
            let mut buf_len = buf.len() as u32;
            let existing = if RegQueryValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                None,
                Some(&mut val_type),
                Some(buf.as_mut_ptr()),
                Some(&mut buf_len),
            )
            .is_ok()
                && val_type == REG_SZ
                && buf_len >= 2
            {
                let u16_slice: Vec<u16> = buf[..buf_len as usize]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .take_while(|&c| c != 0)
                    .collect();
                Some(String::from_utf16_lossy(&u16_slice))
            } else {
                None
            };

            if !enabled {
                if existing.is_some() {
                    let del = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
                    if del.is_err() {
                        return Err(format!("Failed to remove startup registry value: {:?}", del));
                    }
                }
                return Ok(());
            }

            let exe = std::env::current_exe()
                .map_err(|e| format!("Failed to resolve current executable: {e}"))?;
            let command = format!("\"{}\" --minimized", exe.display());
            let wide_cmd = to_wide(&command);
            if wide_cmd.len() > MAX_RUN_VALUE_UTF16 {
                return Err(format!(
                    "Startup command exceeds 260 UTF-16 limit ({} units)",
                    wide_cmd.len()
                ));
            }

            if existing.as_deref() == Some(command.as_str()) {
                return Ok(());
            }

            let byte_slice = std::slice::from_raw_parts(
                wide_cmd.as_ptr() as *const u8,
                wide_cmd.len() * 2,
            );
            let set = RegSetValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                0,
                REG_SZ,
                Some(byte_slice),
            );
            if set.is_err() {
                return Err(format!("Failed to write startup registry value: {:?}", set));
            }
            Ok(())
        })();

        let _ = RegCloseKey(hkey);
        res
    }
}

#[cfg(not(windows))]
pub fn sync_launch_at_startup(_enabled: bool) -> Result<(), String> {
    Ok(())
}
