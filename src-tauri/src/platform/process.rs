//! Process path and display name resolution from PID.

use focus_fader_core::names::{display_name_from_exe, normalize_exe_name};

#[derive(Debug, Clone)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub exe_path: Option<String>,
    pub exe_name: String,
    pub display_name: String,
}

#[cfg(windows)]
pub fn resolve_process(pid: u32) -> Option<ProcessIdentity> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 {
        return None;
    }

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let query_res =
            QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(handle);

        if query_res.is_err() || len == 0 {
            return None;
        }

        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let exe_name = normalize_exe_name(&path);
        if exe_name.is_empty() {
            return None;
        }
        let display_name = display_name_from_exe(&path);
        Some(ProcessIdentity {
            pid,
            exe_path: Some(path),
            exe_name,
            display_name,
        })
    }
}

#[cfg(not(windows))]
pub fn resolve_process(pid: u32) -> Option<ProcessIdentity> {
    if pid == 0 {
        return None;
    }
    let exe_name = format!("app_{pid}.exe");
    Some(ProcessIdentity {
        pid,
        exe_path: None,
        display_name: display_name_from_exe(&exe_name),
        exe_name,
    })
}

#[cfg(windows)]
pub fn current_foreground_process() -> Option<focus_fader_core::engine::Foreground> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let exe_name = resolve_process(pid)
            .map(|p| p.exe_name)
            .unwrap_or_default();
        Some(focus_fader_core::engine::Foreground::new(pid, exe_name))
    }
}

#[cfg(not(windows))]
pub fn current_foreground_process() -> Option<focus_fader_core::engine::Foreground> {
    None
}
