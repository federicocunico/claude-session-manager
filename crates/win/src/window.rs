//! Enumerating and identifying Windows Terminal windows.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowTextW, IsWindow, IsWindowVisible,
};

/// Window class of Windows Terminal top-level windows (verified in
/// `docs/spikes.md`).
pub const WT_WINDOW_CLASS: &str = "CASCADIA_HOSTING_WINDOW_CLASS";

/// A window handle as a plain integer, convenient to store and compare.
pub type Hwnd = isize;

pub(crate) fn hwnd(h: Hwnd) -> HWND {
    HWND(h as *mut core::ffi::c_void)
}

/// Basic information about a top-level window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub hwnd: Hwnd,
    pub class: String,
    pub title: String,
    pub visible: bool,
}

pub fn class_name(h: Hwnd) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd(h), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn title(h: Hwnd) -> String {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetWindowTextW(hwnd(h), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn is_window(h: Hwnd) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() }
}

pub fn is_visible(h: Hwnd) -> bool {
    unsafe { IsWindowVisible(hwnd(h)).as_bool() }
}

unsafe extern "system" fn collect(h: HWND, lparam: LPARAM) -> BOOL {
    let v = &mut *(lparam.0 as *mut Vec<Hwnd>);
    v.push(h.0 as isize);
    BOOL(1)
}

/// All top-level window handles, in Z order.
pub fn top_level_windows() -> Vec<Hwnd> {
    let mut v: Vec<Hwnd> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

/// Visible Windows Terminal windows.
pub fn terminal_windows() -> Vec<WindowInfo> {
    top_level_windows()
        .into_iter()
        .filter(|&h| is_visible(h))
        .filter_map(|h| {
            let class = class_name(h);
            (class == WT_WINDOW_CLASS).then(|| WindowInfo {
                hwnd: h,
                class,
                title: title(h),
                visible: true,
            })
        })
        .collect()
}

/// Snapshot of the existing terminal windows, taken before a launch.
pub fn terminal_snapshot() -> HashSet<Hwnd> {
    terminal_windows().into_iter().map(|w| w.hwnd).collect()
}

/// True if `h` is still a Windows Terminal window titled `expected_title`.
pub fn is_terminal_titled(h: Hwnd, expected_title: &str) -> bool {
    is_window(h) && class_name(h) == WT_WINDOW_CLASS && title(h) == expected_title
}

/// Visible terminal windows titled exactly `expected_title`.
pub fn find_terminals_by_title(expected_title: &str) -> Vec<Hwnd> {
    terminal_windows()
        .into_iter()
        .filter(|w| w.title == expected_title)
        .map(|w| w.hwnd)
        .collect()
}

/// Polls until a terminal window that was not in `before` appears with
/// `expected_title`, or `timeout` elapses. Launches are sequential, so the
/// difference is unambiguous.
pub fn wait_for_new_terminal(
    before: &HashSet<Hwnd>,
    expected_title: &str,
    timeout: Duration,
) -> Option<Hwnd> {
    let start = Instant::now();
    loop {
        let found = terminal_windows()
            .into_iter()
            .find(|w| !before.contains(&w.hwnd) && w.title == expected_title);
        if let Some(w) = found {
            return Some(w.hwnd);
        }
        if start.elapsed() >= timeout {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// True once the taskbar (`Shell_TrayWnd`) exists, i.e. Explorer is ready.
pub fn shell_ready() -> bool {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|h| !h.is_invalid()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerates_some_windows() {
        let all = top_level_windows();
        assert!(!all.is_empty());
        assert!(all.iter().all(|&h| is_window(h)));
    }

    #[test]
    fn invalid_handle_is_not_a_window() {
        assert!(!is_window(0x7FFF_0001));
        assert!(!is_terminal_titled(0x7FFF_0001, "x"));
    }

    #[test]
    #[ignore = "opens a Windows Terminal window; run manually"]
    fn detects_new_terminal_window() {
        let before = terminal_snapshot();
        crate::process::spawn_wt(&[
            "-w".into(),
            "new".into(),
            "new-tab".into(),
            "--title".into(),
            "csm-detect-test".into(),
            "--suppressApplicationTitle".into(),
            "cmd.exe".into(),
            "/c".into(),
            "timeout".into(),
            "5".into(),
        ])
        .unwrap();
        let h = wait_for_new_terminal(&before, "csm-detect-test", Duration::from_secs(10)).unwrap();
        assert!(is_terminal_titled(h, "csm-detect-test"));
        assert_eq!(find_terminals_by_title("csm-detect-test"), vec![h]);
    }
}
