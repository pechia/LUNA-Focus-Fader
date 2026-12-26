//! Cursor-monitor geometry resolution (for opening the drawer on the monitor
//! containing the user's mouse cursor) and optional screen-edge hover detection.

#[derive(Debug, Clone, Copy)]
pub struct WorkAreaRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl WorkAreaRect {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(1)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(1)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CursorMonitorInfo {
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub work_area: WorkAreaRect,
}

/// Computes the top-left physical position to center the panel cleanly on the
/// monitor where the mouse cursor currently resides (avoiding the bottom-right
/// game HUD corner).
pub fn compute_drawer_position(
    info: CursorMonitorInfo,
    panel_width: i32,
    panel_height: i32,
) -> (i32, i32) {
    let centered_x = info.work_area.left + (info.work_area.width() - panel_width) / 2;
    let centered_y = info.work_area.top + (info.work_area.height() - panel_height) / 2;
    let max_x = (info.work_area.right - panel_width).max(info.work_area.left);
    let max_y = (info.work_area.bottom - panel_height).max(info.work_area.top);
    (
        centered_x.clamp(info.work_area.left, max_x),
        centered_y.clamp(info.work_area.top, max_y),
    )
}

/// True when the cursor is resting within the right-edge hover trigger zone
/// (within 6px of the right edge, middle 60% vertical band to avoid corner misfires).
pub fn is_cursor_at_right_edge_trigger(info: CursorMonitorInfo) -> bool {
    let near_right = info.cursor_x >= info.work_area.right - 6;
    let h = info.work_area.height();
    let band_top = info.work_area.top + (h / 5);
    let band_bottom = info.work_area.bottom - (h / 5);
    near_right && info.cursor_y >= band_top && info.cursor_y <= band_bottom
}

#[cfg(windows)]
pub fn cursor_monitor_info() -> Option<CursorMonitorInfo> {
    use std::mem::{size_of, zeroed};
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_err() {
            return None;
        }
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        if hmon.is_invalid() {
            return None;
        }
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return None;
        }
        Some(CursorMonitorInfo {
            cursor_x: pt.x,
            cursor_y: pt.y,
            work_area: WorkAreaRect {
                left: mi.rcWork.left,
                top: mi.rcWork.top,
                right: mi.rcWork.right,
                bottom: mi.rcWork.bottom,
            },
        })
    }
}

#[cfg(not(windows))]
pub fn cursor_monitor_info() -> Option<CursorMonitorInfo> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_panel_on_primary_monitor() {
        let info = CursorMonitorInfo {
            cursor_x: 960,
            cursor_y: 540,
            work_area: WorkAreaRect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            },
        };
        let (x, y) = compute_drawer_position(info, 740, 490);
        assert_eq!(x, 590);
        assert_eq!(y, 275);
    }

    #[test]
    fn centers_panel_on_secondary_offset_monitor() {
        let info = CursorMonitorInfo {
            cursor_x: 2500,
            cursor_y: 500,
            work_area: WorkAreaRect {
                left: 1920,
                top: 0,
                right: 3840,
                bottom: 1040,
            },
        };
        let (x, y) = compute_drawer_position(info, 740, 490);
        assert_eq!(x, 1920 + 590);
        assert_eq!(y, 275);
    }

    #[test]
    fn right_edge_trigger_matches_middle_band_only() {
        let wa = WorkAreaRect {
            left: 48,
            top: 0,
            right: 3440,
            bottom: 1440,
        };
        assert!(is_cursor_at_right_edge_trigger(CursorMonitorInfo {
            cursor_x: 3439,
            cursor_y: 720,
            work_area: wa,
        }));
        assert!(is_cursor_at_right_edge_trigger(CursorMonitorInfo {
            cursor_x: 3434,
            cursor_y: 720,
            work_area: wa,
        }));
        assert!(!is_cursor_at_right_edge_trigger(CursorMonitorInfo {
            cursor_x: 3430,
            cursor_y: 720,
            work_area: wa,
        }));
        // Top corner excluded to avoid misfires
        assert!(!is_cursor_at_right_edge_trigger(CursorMonitorInfo {
            cursor_x: 3439,
            cursor_y: 100,
            work_area: wa,
        }));
    }
}
