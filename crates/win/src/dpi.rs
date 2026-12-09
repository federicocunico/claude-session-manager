//! DPI awareness helpers.

use windows::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, GetThreadDpiAwarenessContext, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

/// Ensures the process is Per-Monitor-V2 DPI aware. Safe to call when the
/// awareness was already set by the manifest or the windowing library.
pub fn ensure_per_monitor_v2() {
    // Fails with ERROR_ACCESS_DENIED if already set: that is fine.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Returns true if the calling thread runs with Per-Monitor-V2 awareness.
pub fn is_per_monitor_v2() -> bool {
    unsafe {
        AreDpiAwarenessContextsEqual(
            GetThreadDpiAwarenessContext(),
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        )
        .as_bool()
    }
}
