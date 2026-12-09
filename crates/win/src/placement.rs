//! Reading and applying window placements, DPI-aware; bringing windows to
//! the foreground.

use csm_core::geometry::{Rect, ShowState, WindowSnapshot};
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowPlacement, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsZoomed, SetForegroundWindow, SetWindowPos, ShowWindow,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE, SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE,
    WINDOWPLACEMENT,
};

use crate::window::{hwnd, Hwnd};

/// Edge tolerance when verifying an applied placement.
pub const TOLERANCE_PX: i32 = 4;

fn to_rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

pub fn window_rect(h: Hwnd) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd(h), &mut r).ok()? };
    Some(to_rect(r))
}

pub fn show_state(h: Hwnd) -> ShowState {
    unsafe {
        if IsIconic(hwnd(h)).as_bool() {
            ShowState::Minimized
        } else if IsZoomed(hwnd(h)).as_bool() {
            ShowState::Maximized
        } else {
            ShowState::Normal
        }
    }
}

/// Current placement of a window.
///
/// `workspace_offset` converts `WINDOWPLACEMENT` coordinates (relative to
/// the primary monitor's work area) to screen coordinates: it is
/// `primary.work.left - primary.rect.left`, `primary.work.top - primary.rect.top`.
pub fn snapshot(h: Hwnd, workspace_offset: (i32, i32)) -> Option<WindowSnapshot> {
    let show = show_state(h);
    let normal_rect = match show {
        ShowState::Normal => window_rect(h)?,
        _ => {
            let mut wp = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            unsafe { GetWindowPlacement(hwnd(h), &mut wp).ok()? };
            to_rect(wp.rcNormalPosition).offset(workspace_offset.0, workspace_offset.1)
        }
    };
    Some(WindowSnapshot { normal_rect, show })
}

fn set_rect(h: Hwnd, r: &Rect) -> bool {
    unsafe {
        SetWindowPos(
            hwnd(h),
            None,
            r.left,
            r.top,
            r.width(),
            r.height(),
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .is_ok()
    }
}

/// Moves `h` to `normal` and then applies `show`.
///
/// Moving to a monitor with a different DPI makes the window resize itself
/// (`WM_DPICHANGED`), so the rectangle is applied twice and verified; one
/// extra attempt is made if it is still off by more than [`TOLERANCE_PX`].
/// Returns the normal rectangle actually obtained.
pub fn apply(h: Hwnd, normal: &Rect, show: ShowState) -> Option<Rect> {
    unsafe {
        if show_state(h) != ShowState::Normal {
            let _ = ShowWindow(hwnd(h), SW_RESTORE);
        }
    }
    let mut actual = None;
    for _ in 0..2 {
        // First call moves to the target monitor (may trigger a DPI change),
        // the second fixes the size the window picked for the new DPI.
        set_rect(h, normal);
        set_rect(h, normal);
        actual = window_rect(h);
        if actual.is_some_and(|a| a.max_edge_delta(normal) <= TOLERANCE_PX) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    unsafe {
        match show {
            ShowState::Maximized => {
                let _ = ShowWindow(hwnd(h), SW_SHOWMAXIMIZED);
            }
            ShowState::Minimized => {
                let _ = ShowWindow(hwnd(h), SW_SHOWMINNOACTIVE);
            }
            ShowState::Normal => {}
        }
    }
    actual
}

/// Restores `h` if minimized and brings it to the foreground.
///
/// Windows only lets the foreground process change the foreground window;
/// the app has that right when the action starts from the tray, a hotkey or a
/// notification. Otherwise input queues are attached briefly to the current
/// foreground thread.
pub fn focus(h: Hwnd) -> bool {
    unsafe {
        let w = hwnd(h);
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        if SetForegroundWindow(w).as_bool() && GetForegroundWindow() == w {
            return true;
        }
        let fg_thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let me = GetCurrentThreadId();
        let attached =
            fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = BringWindowToTop(w);
        let ok = SetForegroundWindow(w).as_bool();
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        ok
    }
}

/// The current foreground window (0 if none).
pub fn foreground() -> Hwnd {
    unsafe { GetForegroundWindow().0 as isize }
}
