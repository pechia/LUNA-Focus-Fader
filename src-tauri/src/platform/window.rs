//! Win32 non-activating window helpers and UIPI-safe outside-click detector so
//! operating the Focus Fader panel never steals foreground focus from a game,
//! while unpinned drawer auto-hide responds reliably even when clicking elevated
//! windows or games.

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetWindowLongW, GetWindowRect, SetForegroundWindow, SetWindowLongW,
        SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, WS_EX_NOACTIVATE,
    };

    static WATCH_ENABLED: AtomicBool = AtomicBool::new(false);
    static WATCH_HWND: AtomicIsize = AtomicIsize::new(0);
    static WATCH_GRACE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

    fn now_ms_u64() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    pub fn set_window_no_activate(hwnd_raw: isize, enabled: bool) {
        if hwnd_raw == 0 {
            return;
        }
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        unsafe {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let next = if enabled {
                ex | WS_EX_NOACTIVATE.0
            } else {
                ex & !WS_EX_NOACTIVATE.0
            };
            if next != ex {
                SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    pub fn ensure_topmost_no_activate(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn activate_window_for_input(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        set_window_no_activate(hwnd_raw, false);
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
    }

    pub fn hide_window_direct(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }

    pub fn update_outside_click_watch(hwnd_raw: isize, enabled: bool, grace_ms: u64) {
        WATCH_HWND.store(hwnd_raw, Ordering::SeqCst);
        if enabled && grace_ms > 0 {
            WATCH_GRACE_UNTIL_MS.store(now_ms_u64().saturating_add(grace_ms), Ordering::SeqCst);
        }
        WATCH_ENABLED.store(enabled, Ordering::SeqCst);
    }

    #[inline]
    unsafe fn any_mouse_button_down() -> bool {
        (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_MBUTTON.0 as i32) as u16 & 0x8000) != 0
    }

    /// Spawns a lightweight edge-triggered outside-click watcher using
    /// `GetAsyncKeyState` + `GetCursorPos` (active only while the unpinned
    /// drawer panel is visible). Immune to Windows UIPI and LowLevelHooksTimeout.
    pub fn spawn_outside_click_hook<F>(on_outside_click: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        std::thread::Builder::new()
            .name("luna-outside-click-watch".to_string())
            .spawn(move || {
                let mut prev_down = false;
                loop {
                    if !WATCH_ENABLED.load(Ordering::Relaxed) {
                        prev_down = false;
                        std::thread::sleep(Duration::from_millis(120));
                        continue;
                    }

                    let down = unsafe { any_mouse_button_down() };
                    if down && !prev_down {
                        if now_ms_u64() >= WATCH_GRACE_UNTIL_MS.load(Ordering::Relaxed) {
                            let hwnd_raw = WATCH_HWND.load(Ordering::Relaxed);
                            if hwnd_raw != 0 {
                                let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
                                let mut rect = RECT::default();
                                let mut pt = POINT::default();
                                let got_rect = unsafe { GetWindowRect(hwnd, &mut rect).is_ok() };
                                let got_pt = unsafe { GetCursorPos(&mut pt).is_ok() };
                                if got_rect && got_pt {
                                    let inside = pt.x >= rect.left
                                        && pt.x < rect.right
                                        && pt.y >= rect.top
                                        && pt.y < rect.bottom;
                                    if !inside {
                                        on_outside_click();
                                    }
                                }
                            }
                        }
                    }
                    prev_down = down;
                    std::thread::sleep(Duration::from_millis(25));
                }
            })
            .ok();
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set_window_no_activate(_hwnd_raw: isize, _enabled: bool) {}
    pub fn ensure_topmost_no_activate(_hwnd_raw: isize) {}
    pub fn activate_window_for_input(_hwnd_raw: isize) {}
    pub fn hide_window_direct(_hwnd_raw: isize) {}
    pub fn update_outside_click_watch(_hwnd_raw: isize, _enabled: bool, _grace_ms: u64) {}
    pub fn spawn_outside_click_hook<F>(_on_outside_click: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
    }
}

pub use imp::{
    activate_window_for_input, ensure_topmost_no_activate, hide_window_direct,
    set_window_no_activate, spawn_outside_click_hook, update_outside_click_watch,
};
