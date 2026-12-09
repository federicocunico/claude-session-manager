//! Bulk launch / restore runs and the login restore flow.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use csm_core::layout::fingerprint;
use csm_core::readiness::{Readiness, ReadinessTracker};
use csm_core::restore::{run, Summary};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::launcher::{is_open, BulkLauncher};
use crate::state::{lock, AppState};

/// Starts launching every enabled project not already open, in order, on a
/// background thread. Progress is emitted as `restore-progress` events and
/// the summary as `restore-done`. Returns false if a run is in progress.
pub fn start_bulk(state: &Arc<AppState>) -> bool {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut slot = lock(&state.restore_cancel);
        if slot.is_some() {
            return false;
        }
        *slot = Some(cancel.clone());
    }
    *lock(&state.restore_prompt) = None;
    state.notify_changed();
    let state = state.clone();
    std::thread::Builder::new()
        .name("csm-restore".into())
        .spawn(move || {
            let projects: Vec<_> = state.config().enabled_projects().cloned().collect();
            let app = state.app.clone();
            let summary: Summary =
                run(&projects, &BulkLauncher(state.clone()), &cancel, &mut |p| {
                    let _ = app.emit("restore-progress", p);
                });
            log::info!(
                "bulk launch: {} restored, {} already open, {} failed, cancelled={}",
                summary.restored,
                summary.already_running,
                summary.failed.len(),
                summary.cancelled
            );
            *lock(&state.restore_cancel) = None;
            let _ = app.emit("restore-done", &summary);
            state.notify_changed();
        })
        .is_ok()
}

pub fn cancel(state: &AppState) {
    if let Some(flag) = lock(&state.restore_cancel).as_ref() {
        flag.store(true, Ordering::SeqCst);
    }
}

/// Number of enabled projects that a restore would open now.
pub fn pending_count(state: &AppState) -> usize {
    state
        .config()
        .enabled_projects()
        .filter(|p| !is_open(state, &p.id))
        .count()
}

/// After login: wait for a stable desktop, then propose the restore.
pub fn on_login(state: Arc<AppState>) {
    std::thread::Builder::new()
        .name("csm-login".into())
        .spawn(move || {
            let s = state.settings();
            let mut tracker = ReadinessTracker::new(
                Duration::from_secs(u64::from(s.login_min_delay_secs)),
                Duration::from_secs(u64::from(s.login_max_wait_secs)),
            );
            let start = Instant::now();
            loop {
                let fp = fingerprint(&csm_win::monitors::monitors());
                match tracker.observe(start.elapsed(), csm_win::window::shell_ready(), &fp) {
                    Readiness::Ready { timed_out } => {
                        log::info!(
                            "desktop ready after {:?} (timed out: {timed_out})",
                            start.elapsed()
                        );
                        break;
                    }
                    Readiness::Wait => std::thread::sleep(Duration::from_millis(500)),
                }
            }
            // Statuses must be fresh before counting what is already open.
            crate::tracker::refresh(&state);
            let n = pending_count(&state);
            if n > 0 {
                show_prompt(&state, n);
            }
        })
        .expect("login thread");
}

/// Shows the small "restore N sessions?" window near the tray.
pub fn show_prompt(state: &AppState, count: usize) {
    *lock(&state.restore_prompt) = Some(count);
    let app = state.app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if let Some(w) = app.get_webview_window("restore") {
            let _ = w.show();
            let _ = w.set_focus();
            let _ = app.emit("state-changed", ());
            return;
        }
        let (w, h) = (380.0, 170.0);
        let built =
            WebviewWindowBuilder::new(&app, "restore", WebviewUrl::App("restore.html".into()))
                .additional_browser_args(crate::BROWSER_ARGS)
                .title("Ripristino sessioni")
                .inner_size(w, h)
                .resizable(false)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .build();
        match built {
            Ok(win) => {
                // Bottom-right of the primary monitor's work area, above the tray.
                if let Some(m) = csm_win::monitors::monitors()
                    .into_iter()
                    .find(|m| m.primary)
                {
                    let scale = f64::from(m.dpi) / 96.0;
                    let x = f64::from(m.work.right) - (w + 16.0) * scale;
                    let y = f64::from(m.work.bottom) - (h + 16.0) * scale;
                    let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
                }
                let _ = win.show();
                let _ = win.set_focus();
            }
            Err(e) => log::error!("restore prompt: {e}"),
        }
    });
}

pub fn dismiss_prompt(state: &AppState) {
    *lock(&state.restore_prompt) = None;
    if let Some(w) = state.app.get_webview_window("restore") {
        let _ = w.destroy();
    }
}
