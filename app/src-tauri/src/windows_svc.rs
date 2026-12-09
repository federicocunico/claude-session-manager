//! Window associations, layout capture and repositioning.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use csm_core::geometry::Monitor;
use csm_core::layout::{capture, fingerprint, resolve};
use csm_core::store::{read_json, write_json_atomic};
use csm_win::events::{EventSink, WinEventKind};
use csm_win::window::{self as wnd, Hwnd};
use csm_win::{monitors, placement};

use crate::state::{lock, now_ms, AppState};

/// Debounce after a move/size event before saving.
const MOVE_DEBOUNCE_MS: u64 = 1000;

fn workspace_offset(mons: &[Monitor]) -> (i32, i32) {
    mons.iter()
        .find(|m| m.primary)
        .map(|p| (p.work.left - p.rect.left, p.work.top - p.rect.top))
        .unwrap_or((0, 0))
}

fn sync_tracked(state: &AppState, windows: &BTreeMap<String, Hwnd>) {
    if let Ok(mut t) = state.tracked.write() {
        *t = windows.values().copied().collect();
    }
}

fn save_runtime(state: &AppState, windows: &BTreeMap<String, Hwnd>) {
    if let Err(e) = write_json_atomic(&state.paths.runtime, windows) {
        log::warn!("runtime.json: {e}");
    }
}

/// Associates `hwnd` with a project.
pub fn associate(state: &AppState, project_id: &str, hwnd: Hwnd) {
    let mut w = lock(&state.windows);
    // A window belongs to one project only.
    w.retain(|_, h| *h != hwnd);
    w.insert(project_id.to_string(), hwnd);
    sync_tracked(state, &w);
    save_runtime(state, &w);
    drop(w);
    state.notify_changed();
}

/// Forgets associations whose window no longer exists. Returns true if any.
pub fn prune(state: &AppState) -> bool {
    let mut w = lock(&state.windows);
    let before = w.len();
    w.retain(|_, h| wnd::is_window(*h));
    let changed = w.len() != before;
    if changed {
        sync_tracked(state, &w);
        save_runtime(state, &w);
    }
    changed
}

/// Re-associates windows still open after an app restart: first the
/// handles saved in `runtime.json` (same class and title), then a unique
/// terminal window with the project's title.
pub fn reassociate(state: &AppState) {
    let config = state.config();
    let saved: BTreeMap<String, Hwnd> = read_json(&state.paths.runtime)
        .ok()
        .flatten()
        .unwrap_or_default();
    let mut w = BTreeMap::new();
    for p in &config.projects {
        if let Some(&h) = saved.get(&p.id) {
            if wnd::is_terminal_titled(h, &p.title) {
                w.insert(p.id.clone(), h);
                continue;
            }
        }
        let found = wnd::find_terminals_by_title(&p.title);
        if let [h] = found.as_slice() {
            if !w.values().any(|v| v == h) {
                w.insert(p.id.clone(), *h);
            }
        }
    }
    log::info!("re-associated {} window(s)", w.len());
    sync_tracked(state, &w);
    save_runtime(state, &w);
    *lock(&state.windows) = w;
}

/// Captures the placement of every associated window and saves
/// `layouts.json` if something changed.
pub fn capture_all(state: &AppState) {
    if prune(state) {
        state.notify_changed();
    }
    let windows = lock(&state.windows).clone();
    if windows.is_empty() {
        return;
    }
    let mons = monitors::monitors();
    let fp = fingerprint(&mons);
    let offset = workspace_offset(&mons);
    let mut layouts = lock(&state.layouts);
    for (pid, h) in &windows {
        if let Some(p) = placement::snapshot(*h, offset).and_then(|s| capture(&s, &mons)) {
            layouts.record(&fp, pid, p);
        }
    }
    match layouts.save_if_changed(&state.paths.layouts) {
        Ok(true) => log::debug!("layouts saved"),
        Ok(false) => {}
        Err(e) => log::warn!("layouts.json: {e}"),
    }
}

/// Target rectangle for a project on the current monitors, if a placement
/// is known.
pub fn target_for(
    state: &AppState,
    project_id: &str,
) -> Option<(csm_core::geometry::Rect, csm_core::geometry::ShowState)> {
    let mons = monitors::monitors();
    let fp = fingerprint(&mons);
    let layouts = lock(&state.layouts);
    let p = layouts.placement_for(&fp, project_id)?;
    resolve(p, &mons)
}

/// Moves a project's window back to its saved placement.
pub fn reposition(state: &AppState, project_id: &str) -> Result<(), String> {
    let h = state
        .window_of(project_id)
        .filter(|h| wnd::is_window(*h))
        .ok_or("la finestra della sessione non è aperta")?;
    let (rect, show) =
        target_for(state, project_id).ok_or("nessuna posizione salvata per questo progetto")?;
    placement::apply(h, &rect, show).ok_or("impossibile spostare la finestra")?;
    Ok(())
}

/// Repositions every associated window. Returns (moved, failed).
pub fn reposition_all(state: &AppState) -> (usize, usize) {
    let ids: Vec<String> = lock(&state.windows).keys().cloned().collect();
    let (mut ok, mut ko) = (0, 0);
    for id in ids {
        match reposition(state, &id) {
            Ok(()) => ok += 1,
            Err(e) => {
                log::info!("reposition {id}: {e}");
                ko += 1
            }
        }
    }
    (ok, ko)
}

/// Waits up to 10 s for a terminal window to become foreground (the user
/// clicks it) and associates it with the project.
pub fn link_foreground_window(state: &AppState, project_id: &str) -> Result<(), String> {
    let start = std::time::Instant::now();
    let initial = placement::foreground();
    while start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(150));
        let fg = placement::foreground();
        if fg != initial && fg != 0 && wnd::class_name(fg) == wnd::WT_WINDOW_CLASS {
            associate(state, project_id, fg);
            capture_all(state);
            return Ok(());
        }
    }
    Err("nessuna finestra di Windows Terminal selezionata entro 10 secondi".into())
}

/// Receives Win32 events.
pub struct Sink(pub Arc<AppState>);

impl EventSink for Sink {
    fn window_event(&self, kind: WinEventKind, _hwnd: Hwnd) {
        match kind {
            WinEventKind::Destroyed => {
                // The window is gone: its last placement was captured at the
                // last move or poll. Drop the association soon.
                self.0.layout_dirty_since.store(now_ms(), Ordering::SeqCst);
            }
            _ => self.0.layout_dirty_since.store(now_ms(), Ordering::SeqCst),
        }
    }

    fn display_changed(&self) {
        log::info!("display configuration changed");
        self.0.layout_dirty_since.store(now_ms(), Ordering::SeqCst);
    }

    fn end_session(&self) {
        log::info!("Windows session ending: saving layouts");
        capture_all(&self.0);
        self.0.save_seen();
    }
}

/// Starts the Win32 event thread and the periodic/debounced saver.
pub fn start(state: Arc<AppState>) {
    csm_win::events::start(Arc::new(Sink(state.clone())), state.tracked.clone());
    std::thread::Builder::new()
        .name("csm-layout-saver".into())
        .spawn(move || {
            let mut last_poll = std::time::Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let dirty = state.layout_dirty_since.load(Ordering::SeqCst);
                let poll_every =
                    Duration::from_secs(u64::from(state.settings().poll_interval_secs.max(5)));
                if (dirty != 0 && now_ms().saturating_sub(dirty) >= MOVE_DEBOUNCE_MS)
                    || last_poll.elapsed() >= poll_every
                {
                    state.layout_dirty_since.store(0, Ordering::SeqCst);
                    last_poll = std::time::Instant::now();
                    capture_all(&state);
                }
            }
        })
        .expect("layout saver thread");
}
