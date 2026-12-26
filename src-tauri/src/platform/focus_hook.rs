//! Event-driven foreground window watcher using `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`.
//!
//! Captures rapid Alt+Tab intermediate foreground transitions into a coalesced queue
//! so the pure engine receives both the final foreground process and any intermediate
//! processes passed through during the burst.

use std::sync::{Arc, Mutex};

use focus_fader_core::engine::Foreground;

/// Shared queue of foreground change events posted by the WinEvent hook callback.
#[derive(Default)]
pub struct ForegroundEventQueue {
    history: Mutex<Vec<Foreground>>,
}

impl ForegroundEventQueue {
    pub fn push(&self, fg: Foreground) {
        if let Ok(mut guard) = self.history.lock() {
            // Avoid consecutive duplicates; cap burst history to 32 entries.
            if guard.last() != Some(&fg) {
                if guard.len() >= 32 {
                    guard.remove(0);
                }
                guard.push(fg);
            }
        }
    }

    /// Drains queued foreground changes, returning `(intermediates, latest)`.
    pub fn drain_coalesced(&self) -> (Vec<Foreground>, Option<Foreground>) {
        if let Ok(mut guard) = self.history.lock() {
            if guard.is_empty() {
                return (Vec::new(), None);
            }
            let latest = guard.pop();
            let intermediates = std::mem::take(&mut *guard);
            (intermediates, latest)
        } else {
            (Vec::new(), None)
        }
    }
}

/// Spawns the background Win32 WinEvent hook thread. Whenever a foreground change
/// occurs, `on_change` is invoked immediately to wake the automation loop.
#[cfg(windows)]
pub fn spawn_foreground_hook<F>(queue: Arc<ForegroundEventQueue>, on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
    use std::cell::RefCell;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, GetWindowThreadProcessId, TranslateMessage,
        EVENT_SYSTEM_FOREGROUND, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    struct HookCtx {
        queue: Arc<ForegroundEventQueue>,
        on_change: Box<dyn Fn() + Send + Sync>,
    }

    thread_local! {
        static HOOK_CTX: RefCell<Option<HookCtx>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn win_event_proc(
        _hook: HWINEVENTHOOK,
        _event: u32,
        hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _event_thread: u32,
        _event_time: u32,
    ) {
        if hwnd.0.is_null() {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return;
        }
        let exe_name = crate::platform::process::resolve_process(pid)
            .map(|p| p.exe_name)
            .unwrap_or_default();
        let fg = Foreground::new(pid, exe_name);

        HOOK_CTX.with(|cell| {
            if let Some(ctx) = cell.borrow().as_ref() {
                ctx.queue.push(fg);
                (ctx.on_change)();
            }
        });
    }

    std::thread::Builder::new()
        .name("luna-win-event-hook".to_string())
        .spawn(move || {
            HOOK_CTX.with(|cell| {
                *cell.borrow_mut() = Some(HookCtx {
                    queue,
                    on_change: Box::new(on_change),
                });
            });

            unsafe {
                let hook = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );

                if !hook.is_invalid() {
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    let _ = UnhookWinEvent(hook);
                }
            }

            HOOK_CTX.with(|cell| {
                *cell.borrow_mut() = None;
            });
        })
        .ok();
}

#[cfg(not(windows))]
pub fn spawn_foreground_hook<F>(_queue: Arc<ForegroundEventQueue>, _on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
    // No-op on non-Windows platforms.
}
