//! Opening one project's session.

use std::sync::Arc;
use std::time::Duration;

use csm_core::launch::{wt_args, LaunchSpec};
use csm_core::model::Project;
use csm_core::profiles::validate_profile;
use csm_core::resume::{fs_transcript_exists, resolve, ResumeCandidates, ResumeDecision};
use csm_win::window::{self as wnd};
use csm_win::{placement, process};

use crate::state::{lock, AppState};
use crate::windows_svc;

/// Time allowed for the new terminal window to appear.
const WINDOW_TIMEOUT: Duration = Duration::from_secs(10);

/// What a launch request did.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LaunchResult {
    Launched,
    /// Already open: its window was brought to the foreground.
    Focused,
    /// Already running outside a window the app knows (e.g. a tab of
    /// another terminal window).
    AlreadyRunning,
}

/// True if the project's session is open: a live Claude process in its
/// folder, or its terminal window still open.
pub fn is_open(state: &AppState, project_id: &str) -> bool {
    state.status_of(project_id).is_running()
        || state.window_of(project_id).is_some_and(wnd::is_window)
}

fn candidates(state: &AppState, project: &Project) -> ResumeCandidates {
    let t = lock(&state.tracking);
    let hook = t
        .hooks
        .get(&project.id)
        .map(|h| (h.session_id.clone(), h.transcript_path.clone()));
    let last_seen = t.seen.get(&project.id).cloned();
    drop(t);
    let config_dir = state
        .config()
        .profile(&project.profile_id)
        .map(|p| p.config_dir.clone());
    let history_latest = config_dir.and_then(|dir| {
        lock(&state.history)
            .entry(project.profile_id.clone())
            .or_default()
            .entry_for(&dir, &project.path)
            .map(|e| e.latest_session_id)
    });
    ResumeCandidates {
        hook,
        last_seen,
        history_latest,
    }
}

/// Opens (or focuses) the session of `project_id`.
///
/// `force_new` opens a new window with a new conversation even if the
/// session is already open ("Avvia nuova istanza").
pub fn launch(
    state: &Arc<AppState>,
    project_id: &str,
    force_new: bool,
) -> Result<LaunchResult, String> {
    let config = state.config();
    let project = config
        .project(project_id)
        .ok_or("progetto sconosciuto")?
        .clone();
    let profile = config
        .profile(&project.profile_id)
        .ok_or_else(|| format!("profilo sconosciuto: {}", project.profile_id))?
        .clone();

    if !force_new && is_open(state, &project.id) {
        return match state.window_of(&project.id).filter(|h| wnd::is_window(*h)) {
            Some(h) => {
                placement::focus(h);
                Ok(LaunchResult::Focused)
            }
            None => Ok(LaunchResult::AlreadyRunning),
        };
    }

    if !project.path.is_dir() {
        return Err(format!(
            "la cartella non esiste: {}",
            project.path.display()
        ));
    }
    validate_profile(&profile).map_err(|e| format!("profilo {}: {e}", profile.id))?;
    if process::find_wt().is_none() {
        return Err(process::LaunchError::TerminalNotFound.to_string());
    }
    crate::hooks::ensure_settings_file(state)?;

    let decision = resolve(
        project.resume,
        force_new,
        &candidates(state, &project),
        &fs_transcript_exists(&profile.config_dir),
    );
    if let ResumeDecision::Resume { session_id, source } = &decision {
        log::info!("{}: resume {session_id} ({source:?})", project.title);
    } else {
        log::info!("{}: {decision:?}", project.title);
    }

    let target = windows_svc::target_for(state, &project.id);
    let spec = LaunchSpec {
        project: &project,
        profile: &profile,
        decision: &decision,
        hooks_settings: &state.paths.hooks_settings,
        state_dir: &state.paths.state,
        pos: target.map(|(r, _)| (r.left, r.top)),
    };
    let args = wt_args(&spec);

    let before = wnd::terminal_snapshot();
    process::spawn_wt(&args).map_err(|e| e.to_string())?;
    let hwnd = wnd::wait_for_new_terminal(&before, &project.title, WINDOW_TIMEOUT).ok_or(
        "la finestra del terminale non è comparsa entro 10 secondi (usa \"Collega finestra\")",
    )?;
    windows_svc::associate(state, &project.id, hwnd);
    if let Some((rect, show)) = target {
        if placement::apply(hwnd, &rect, show).is_none() {
            log::warn!("{}: placement not applied", project.title);
        }
    }
    // Make the first poll capture the actual placement.
    windows_svc::capture_all(state);
    Ok(LaunchResult::Launched)
}

/// Adapter for the bulk launch sequencing in `csm_core::restore`.
pub struct BulkLauncher(pub Arc<AppState>);

impl csm_core::restore::Launcher for BulkLauncher {
    fn is_running(&self, project: &Project) -> bool {
        is_open(&self.0, &project.id)
    }

    fn launch(&self, project: &Project) -> Result<(), String> {
        launch(&self.0, &project.id, false).map(|_| ())
    }
}
