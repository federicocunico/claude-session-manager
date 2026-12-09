//! Window associations, layout capture and repositioning.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use csm_core::attach::{plan_attachments, Lookup, ProbeOutcome};
use csm_core::geometry::Monitor;
use csm_core::layout::{capture, fingerprint, resolve};
use csm_core::store::{read_json, write_json_atomic};
use csm_win::events::{EventSink, WinEventKind};
use csm_win::window::{self as wnd, Hwnd};
use csm_win::{console, monitors, placement};

use crate::state::{lock, now_ms, AppState};

/// Debounce after a move/size event before saving.
const MOVE_DEBOUNCE_MS: u64 = 1000;

/// Longest wait for the console probe process.
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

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

/// Replaces the associations, keeping the event filter and `runtime.json`
/// in step.
fn set_windows(state: &AppState, w: BTreeMap<String, Hwnd>) {
    sync_tracked(state, &w);
    save_runtime(state, &w);
    *lock(&state.windows) = w;
}

/// Re-associates windows still open after an app restart, in order of
/// reliability: the handles saved in `runtime.json` (same class and title),
/// then the windows hosting the projects' running sessions, then a unique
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
            if wnd::is_terminal_titled(h, &p.title) && !w.values().any(|v| *v == h) {
                w.insert(p.id.clone(), h);
            }
        }
    }
    let from_runtime = w.len();
    set_windows(state, w);

    crate::tracker::refresh(state);
    attach_open_sessions(state);
    let mut w = lock(&state.windows).clone();
    let by_session = w.len() - from_runtime;

    for p in &config.projects {
        if w.contains_key(&p.id) {
            continue;
        }
        let found = wnd::find_terminals_by_title(&p.title);
        if let [h] = found.as_slice() {
            if !w.values().any(|v| v == h) {
                w.insert(p.id.clone(), *h);
            }
        }
    }
    log::info!(
        "re-associated {} window(s): {from_runtime} saved, {by_session} by session, {} by title",
        w.len(),
        w.len() - from_runtime - by_session
    );
    set_windows(state, w);
}

/// True if some running session's project has no window linked, or shares
/// a window with another project: an attach pass may change something.
pub fn attach_needed(state: &AppState) -> bool {
    if !lock(&state.shared_windows).is_empty() {
        return true;
    }
    let matched: Vec<String> = lock(&state.tracking).matched.keys().cloned().collect();
    let windows = lock(&state.windows);
    matched.iter().any(|p| !windows.contains_key(p))
}

/// Links the windows of running sessions to their projects (see
/// `csm_core::attach`). Probes, in a child process, only the sessions whose
/// window is not known yet.
pub fn attach_open_sessions(state: &AppState) {
    if prune(state) {
        state.notify_changed();
    }
    let order: Vec<String> = state
        .config()
        .projects
        .iter()
        .map(|p| p.id.clone())
        .collect();
    let matched: Vec<(String, u32, Option<u64>)> = lock(&state.tracking)
        .matched
        .iter()
        .map(|(p, s)| (p.clone(), s.pid, s.proc_start))
        .collect();
    let linked = lock(&state.windows).clone();

    let mut hosts: HashMap<u32, Hwnd> = HashMap::new();
    let mut to_probe: BTreeMap<u32, Option<u64>> = BTreeMap::new();
    {
        let now = now_ms();
        let cache = lock(&state.probe_cache);
        for (p, pid, proc_start) in &matched {
            if linked.contains_key(p) {
                continue;
            }
            match cache.lookup(*pid, *proc_start, now) {
                Lookup::Known(Some(h)) if console::is_terminal_window(h) => {
                    hosts.insert(*pid, h);
                }
                Lookup::Known(None) => {}
                _ => {
                    to_probe.insert(*pid, *proc_start);
                }
            }
        }
    }
    if !to_probe.is_empty() {
        let pids: Vec<u32> = to_probe.keys().copied().collect();
        let found = std::env::current_exe()
            .ok()
            .and_then(|exe| console::probe_console_hosts(&exe, &pids, PROBE_TIMEOUT));
        log::debug!("console probe {pids:?}: {found:?}");
        let now = now_ms();
        let mut cache = lock(&state.probe_cache);
        for (pid, proc_start) in to_probe {
            let outcome = match found.as_ref().map(|m| m.get(&pid)) {
                Some(Some(Some(h))) => {
                    hosts.insert(pid, *h);
                    ProbeOutcome::Window(*h)
                }
                Some(Some(None)) => ProbeOutcome::NoWindow,
                _ => ProbeOutcome::Failed,
            };
            cache.record(pid, proc_start, outcome, now);
        }
    }
    let alive: HashSet<u32> = matched.iter().map(|(_, pid, _)| *pid).collect();
    lock(&state.probe_cache).retain_pids(|pid| alive.contains(&pid));

    let sessions: HashMap<String, u32> = matched
        .iter()
        .map(|(p, pid, _)| (p.clone(), *pid))
        .collect();
    let plan = plan_attachments(&order, &sessions, &hosts, &linked);
    let attached = !plan.attach.is_empty();
    if attached {
        let mut w = lock(&state.windows);
        for (p, h) in &plan.attach {
            log::info!("attached the window of the open session of {p}");
            w.retain(|_, x| x != h);
            w.insert(p.clone(), *h);
        }
        sync_tracked(state, &w);
        save_runtime(state, &w);
    }
    let shared_changed = {
        let mut s = lock(&state.shared_windows);
        let changed = *s != plan.shared;
        if changed {
            log::info!(
                "sessions in a window linked to another project: {:?}",
                plan.shared
            );
        }
        *s = plan.shared;
        changed
    };
    if attached {
        capture_all(state);
    }
    if attached || shared_changed {
        state.notify_changed();
    }
}

/// Asks the attach thread for a pass. Requests made while a pass runs are
/// merged into one.
pub fn request_attach(state: &AppState) {
    if let Some(tx) = lock(&state.attach_tx).as_ref() {
        let _ = tx.send(());
    }
}

fn start_attacher(state: Arc<AppState>) {
    let (tx, rx) = mpsc::channel::<()>();
    *lock(&state.attach_tx) = Some(tx);
    std::thread::Builder::new()
        .name("csm-attach".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                while rx.try_recv().is_ok() {}
                attach_open_sessions(&state);
            }
        })
        .expect("attach thread");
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

/// Starts the attach thread, the Win32 event thread and the
/// periodic/debounced saver.
pub fn start(state: Arc<AppState>) {
    start_attacher(state.clone());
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
