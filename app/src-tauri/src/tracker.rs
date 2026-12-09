//! Keeps session ids and statuses up to date: watches the hook state
//! directory and the profiles' `sessions` folders, and re-checks process
//! liveness periodically.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use csm_core::claude_files::{alive_sessions, read_live_sessions};
use csm_core::hook::HookState;
use csm_core::status::{aggregate, match_live, SessionStatus};
use csm_core::store::read_json;
use csm_win::process::Win32ProcessProbe;
use notify::{RecursiveMode, Watcher};

use crate::state::{lock, AppState};

/// Safety-net interval for liveness checks (process exit without file events).
const REFRESH_EVERY: Duration = Duration::from_secs(2);

fn read_hook_states(state: &AppState, project_ids: &[String]) -> HashMap<String, HookState> {
    project_ids
        .iter()
        .filter_map(|id| {
            let p = csm_core::hook::state_file(&state.paths.state, id);
            read_json::<HookState>(&p)
                .ok()
                .flatten()
                .map(|h| (id.clone(), h))
        })
        .collect()
}

/// Re-reads everything and recomputes statuses. Returns true if any status,
/// session id or match changed.
pub fn refresh(state: &AppState) -> bool {
    let config = state.config();
    let ids: Vec<String> = config.projects.iter().map(|p| p.id.clone()).collect();
    let hooks = read_hook_states(state, &ids);
    let live: HashMap<String, Vec<_>> = config
        .profiles
        .iter()
        .map(|p| {
            (
                p.id.clone(),
                alive_sessions(read_live_sessions(&p.config_dir), &Win32ProcessProbe),
            )
        })
        .collect();

    let mut matched = HashMap::new();
    let mut statuses = HashMap::new();
    for p in &config.projects {
        let hook = hooks.get(&p.id);
        let sessions = live.get(&p.profile_id).map(Vec::as_slice).unwrap_or(&[]);
        let m = match_live(&p.path, hook, sessions).cloned();
        statuses.insert(p.id.clone(), aggregate(hook, m.as_ref()));
        if let Some(m) = m {
            matched.insert(p.id.clone(), m);
        }
    }

    let mut t = lock(&state.tracking);
    let mut seen_changed = false;
    for (pid, s) in &matched {
        if t.seen.get(pid) != Some(&s.session_id) {
            t.seen.insert(pid.clone(), s.session_id.clone());
            seen_changed = true;
        }
    }
    let became_waiting: Vec<String> = statuses
        .iter()
        .filter(|(id, st)| {
            **st == SessionStatus::Waiting && t.statuses.get(*id) == Some(&SessionStatus::Working)
        })
        .map(|(id, _)| id.clone())
        .collect();
    let changed = seen_changed
        || t.statuses != statuses
        || t.hooks
            .iter()
            .map(|(k, v)| (k, &v.session_id))
            .collect::<HashMap<_, _>>()
            != hooks
                .iter()
                .map(|(k, v)| (k, &v.session_id))
                .collect::<HashMap<_, _>>();
    t.hooks = hooks;
    t.live = live;
    t.matched = matched;
    t.statuses = statuses;
    drop(t);

    if seen_changed {
        state.save_seen();
    }
    for id in became_waiting {
        crate::notify::session_waiting(state, &id);
    }
    changed
}

/// Starts the watcher and the refresh loop.
pub fn start(state: Arc<AppState>) {
    let (tx, rx) = mpsc::channel::<()>();
    let mut dirs: Vec<PathBuf> = vec![state.paths.state.clone()];
    dirs.extend(
        state
            .config()
            .profiles
            .iter()
            .map(|p| p.config_dir.join("sessions")),
    );

    std::thread::Builder::new()
        .name("csm-tracker".into())
        .spawn(move || {
            let watcher_tx = tx.clone();
            let mut watcher =
                notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                    if res.is_ok() {
                        let _ = watcher_tx.send(());
                    }
                })
                .ok();
            if let Some(w) = watcher.as_mut() {
                for d in &dirs {
                    let _ = std::fs::create_dir_all(d);
                    if let Err(e) = w.watch(d, RecursiveMode::NonRecursive) {
                        log::warn!("cannot watch {}: {e}", d.display());
                    }
                }
            }
            loop {
                if refresh(&state) {
                    state.notify_changed();
                }
                if crate::windows_svc::attach_needed(&state) {
                    crate::windows_svc::request_attach(&state);
                }
                // Wait for a file event or the periodic tick, then debounce a
                // burst of events (atomic writes produce several).
                if rx.recv_timeout(REFRESH_EVERY).is_ok() {
                    std::thread::sleep(Duration::from_millis(150));
                    while rx.try_recv().is_ok() {}
                }
            }
        })
        .expect("tracker thread");
}
