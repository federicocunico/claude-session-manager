//! Dedicated Win32 thread delivering window and system events:
//!
//! * `SetWinEventHook` (out of context) for move/size end, minimize start/end
//!   and destruction of the tracked windows;
//! * a hidden top-level window receiving `WM_QUERYENDSESSION` (logoff,
//!   restart, shutdown), `WM_DISPLAYCHANGE` and work-area changes.
//!
//! WinEvent callbacks run on the thread that installed the hook, which must
//! pump messages: this module owns that thread.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock, RwLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassExW,
    TranslateMessage, CHILDID_SELF, EVENT_OBJECT_DESTROY, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, MSG, OBJID_WINDOW, SPI_SETWORKAREA,
    WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_DISPLAYCHANGE,
    WM_ENDSESSION, WM_QUERYENDSESSION, WM_SETTINGCHANGE, WNDCLASSEXW, WS_OVERLAPPED,
};

use crate::window::Hwnd;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinEventKind {
    MoveSizeEnd,
    MinimizeStart,
    MinimizeEnd,
    Destroyed,
}

/// Receiver of the events. Methods run on the Win32 thread and must return
/// quickly; `end_session` is synchronous on purpose (save before Windows
/// terminates the process).
pub trait EventSink: Send + Sync + 'static {
    fn window_event(&self, kind: WinEventKind, hwnd: Hwnd);
    fn display_changed(&self);
    fn end_session(&self);
}

struct Shared {
    sink: Arc<dyn EventSink>,
    tracked: Arc<RwLock<HashSet<Hwnd>>>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

unsafe extern "system" fn win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 {
        return;
    }
    let Some(s) = SHARED.get() else { return };
    let h = hwnd.0 as isize;
    if !s.tracked.read().map(|t| t.contains(&h)).unwrap_or(false) {
        return;
    }
    let kind = match event {
        EVENT_SYSTEM_MOVESIZEEND => WinEventKind::MoveSizeEnd,
        EVENT_SYSTEM_MINIMIZESTART => WinEventKind::MinimizeStart,
        EVENT_SYSTEM_MINIMIZEEND => WinEventKind::MinimizeEnd,
        EVENT_OBJECT_DESTROY => WinEventKind::Destroyed,
        _ => return,
    };
    s.sink.window_event(kind, h);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_QUERYENDSESSION => {
            if let Some(s) = SHARED.get() {
                s.sink.end_session();
            }
            LRESULT(1)
        }
        WM_ENDSESSION => LRESULT(0),
        WM_DISPLAYCHANGE => {
            if let Some(s) = SHARED.get() {
                s.sink.display_changed();
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE if wparam.0 as u32 == SPI_SETWORKAREA.0 => {
            if let Some(s) = SHARED.get() {
                s.sink.display_changed();
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn hook(min: u32, max: u32) {
    unsafe {
        let h = SetWinEventHook(
            min,
            max,
            None,
            Some(win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if h.is_invalid() {
            log::warn!("SetWinEventHook({min:#x}..{max:#x}) failed");
        }
    }
}

/// Starts the event thread. Can be called once per process; later calls
/// return `false`. `tracked` is the set of window handles whose events are
/// forwarded; the caller keeps it up to date.
pub fn start(sink: Arc<dyn EventSink>, tracked: Arc<RwLock<HashSet<Hwnd>>>) -> bool {
    if SHARED.set(Shared { sink, tracked }).is_err() {
        return false;
    }
    std::thread::Builder::new()
        .name("csm-win32-events".into())
        .spawn(|| unsafe {
            crate::dpi::ensure_per_monitor_v2();
            let instance: HINSTANCE = GetModuleHandleW(PCWSTR::null())
                .map(Into::into)
                .unwrap_or_default();
            let class = w!("CsmEventWindow");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassExW(&wc);
            // A hidden top-level (not message-only) window: only top-level
            // windows receive WM_QUERYENDSESSION and WM_DISPLAYCHANGE.
            let created = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Claude Session Manager events"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            );
            if let Err(e) = created {
                log::error!("event window creation failed: {e}");
            }
            hook(EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND);
            hook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND);
            hook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_DESTROY);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .is_ok()
}
