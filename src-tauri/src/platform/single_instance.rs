//! Single-instance guard (named mutex, released by Windows when the process ends).

/// Returns false when another copy is already running. Waits briefly first, because after an
/// update the new process can start before the old one has finished exiting.
#[cfg(windows)]
pub fn acquire() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};

    unsafe {
        let Ok(mutex) = CreateMutexW(None, false, w!("Local\\LUNA-Focus-Fader-single-instance"))
        else {
            return true;
        };
        if WaitForSingleObject(mutex, 5_000) == WAIT_TIMEOUT {
            let _ = CloseHandle(mutex);
            return false;
        }
        // Owned by the main thread and kept open for the whole process lifetime.
        true
    }
}

#[cfg(not(windows))]
pub fn acquire() -> bool {
    true
}
