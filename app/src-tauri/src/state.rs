//! Shared application state and the views sent to the UI.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use csm_core::attach::ProbeCache;
use csm_core::claude_files::{HistoryIndex, LiveSession};
use csm_core::hook::HookState;
use csm_core::layout::Layouts;
use csm_core::model::{Config, Profile, ResumeStrategy, Settings};
use csm_core::profiles::validate_profile;
use csm_core::status::SessionStatus;
use csm_core::store::{read_json, write_json_atomic, ConfigStore};
use csm_win::window::Hwnd;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::paths::Paths;

/// Tracking data refreshed by the tracker.
#[derive(Debug, Default)]
pub struct Tracking {
    /// Hook state per project id.
    pub hooks: HashMap<String, HookState>,
    /// Alive interactive sessions per profile id.
    pub live: HashMap<String, Vec<LiveSession>>,
    /// Matched live session per project id.
    pub matched: HashMap<String, LiveSession>,
    pub statuses: HashMap<String, SessionStatus>,
    /// Last session id seen running per project (persisted in `seen.json`).
    pub seen: BTreeMap<String, String>,
}

pub struct AppState {
    pub app: AppHandle,
    pub paths: Paths,
    pub store: ConfigStore,
    pub config: Mutex<Config>,
    pub layouts: Mutex<Layouts>,
    /// Window of each project's session (current login session).
    pub windows: Mutex<BTreeMap<String, Hwnd>>,
    /// Mirror of `windows` values, read by the Win32 event callback.
    pub tracked: Arc<RwLock<HashSet<Hwnd>>>,
    pub tracking: Mutex<Tracking>,
    pub history: Mutex<HashMap<String, HistoryIndex>>,
    /// Cancel flag of the bulk launch in progress, if any.
    pub restore_cancel: Mutex<Option<Arc<AtomicBool>>>,
    /// Time (ms) of the last move/size event not yet saved; 0 if none.
    pub layout_dirty_since: AtomicU64,
    /// Messages shown at the top of the main window.
    pub warnings: Mutex<Vec<String>>,
    pub hotkey_error: Mutex<Option<String>>,
    /// Pending login restore proposal (count of projects), if any.
    pub restore_prompt: Mutex<Option<usize>>,
    /// Wakes the thread that attaches windows of open sessions.
    pub attach_tx: Mutex<Option<Sender<()>>>,
    /// Console probe results per session process.
    pub probe_cache: Mutex<ProbeCache>,
    /// Projects whose session is in a window linked to another project:
    /// project id → owner project id. Recomputed, never saved.
    pub shared_windows: Mutex<BTreeMap<String, String>>,
}

/// Locks a mutex, recovering the data if a previous holder panicked.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl AppState {
    pub fn new(app: AppHandle, paths: Paths, config: Config, layouts: Layouts) -> AppState {
        let seen: BTreeMap<String, String> =
            read_json(&paths.seen).ok().flatten().unwrap_or_default();
        AppState {
            app,
            store: ConfigStore::new(&paths.data),
            config: Mutex::new(config),
            layouts: Mutex::new(layouts),
            windows: Mutex::new(BTreeMap::new()),
            tracked: Arc::new(RwLock::new(HashSet::new())),
            tracking: Mutex::new(Tracking {
                seen,
                ..Default::default()
            }),
            history: Mutex::new(HashMap::new()),
            restore_cancel: Mutex::new(None),
            layout_dirty_since: AtomicU64::new(0),
            warnings: Mutex::new(Vec::new()),
            hotkey_error: Mutex::new(None),
            restore_prompt: Mutex::new(None),
            attach_tx: Mutex::new(None),
            probe_cache: Mutex::new(ProbeCache::default()),
            shared_windows: Mutex::new(BTreeMap::new()),
            paths,
        }
    }

    pub fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    pub fn settings(&self) -> Settings {
        lock(&self.config).settings.clone()
    }

    /// Applies `f` to the configuration and saves it.
    pub fn update_config<R>(
        &self,
        f: impl FnOnce(&mut Config) -> Result<R, String>,
    ) -> Result<R, String> {
        let mut c = lock(&self.config);
        let mut draft = c.clone();
        let r = f(&mut draft)?;
        self.store
            .save(&draft)
            .map_err(|e| format!("salvataggio della configurazione fallito: {e}"))?;
        *c = draft;
        drop(c);
        self.notify_changed();
        Ok(r)
    }

    pub fn save_seen(&self) {
        let seen = lock(&self.tracking).seen.clone();
        if let Err(e) = write_json_atomic(&self.paths.seen, &seen) {
            log::warn!("seen.json: {e}");
        }
    }

    pub fn window_of(&self, project_id: &str) -> Option<Hwnd> {
        lock(&self.windows).get(project_id).copied()
    }

    pub fn status_of(&self, project_id: &str) -> SessionStatus {
        lock(&self.tracking)
            .statuses
            .get(project_id)
            .copied()
            .unwrap_or(SessionStatus::Closed)
    }

    pub fn add_warning(&self, w: impl Into<String>) {
        let w = w.into();
        let mut ws = lock(&self.warnings);
        if !ws.contains(&w) {
            ws.push(w);
        }
    }

    /// Tells the UI and the tray that something changed.
    pub fn notify_changed(&self) {
        let _ = self.app.emit("state-changed", ());
        crate::tray::refresh(&self.app);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub id: String,
    pub title: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub color: Option<String>,
    pub profile_id: String,
    pub extra_args: Vec<String>,
    pub resume: ResumeStrategy,
    pub status: SessionStatus,
    pub window_open: bool,
    pub last_session_id: Option<String>,
    pub has_layout: bool,
    /// Where the window is (open) or will appear (saved placement).
    pub placement: Option<csm_core::geometry::Rect>,
    /// Why the project cannot be launched, if it cannot.
    pub problem: Option<String>,
    /// Title of the project whose window also hosts this project's session,
    /// when that window cannot be linked to both.
    pub shared_window_with: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    #[serde(flatten)]
    pub profile: Profile,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateView {
    pub projects: Vec<ProjectView>,
    pub profiles: Vec<ProfileView>,
    pub settings: Settings,
    pub warnings: Vec<String>,
    pub wt_persisted_layout: Vec<PathBuf>,
    pub restore_running: bool,
    pub hotkey_error: Option<String>,
    pub data_dir: PathBuf,
    pub monitors: Vec<csm_core::geometry::Monitor>,
}

impl AppState {
    pub fn view(&self) -> StateView {
        let config = self.config();
        let windows = lock(&self.windows).clone();
        let shared = lock(&self.shared_windows).clone();
        let (statuses, hooks, seen) = {
            let t = lock(&self.tracking);
            (t.statuses.clone(), t.hooks.clone(), t.seen.clone())
        };
        let layouts = lock(&self.layouts);
        let monitors = csm_win::monitors::monitors();
        let fp = csm_core::layout::fingerprint(&monitors);
        let profile_problems: HashMap<String, Option<String>> = config
            .profiles
            .iter()
            .map(|p| {
                (
                    p.id.clone(),
                    validate_profile(p).err().map(|e| e.to_string()),
                )
            })
            .collect();
        let projects = config
            .projects
            .iter()
            .map(|p| {
                let problem = if !p.path.is_dir() {
                    Some(format!("cartella inesistente: {}", p.path.display()))
                } else {
                    match profile_problems.get(&p.profile_id) {
                        None => Some(format!("profilo sconosciuto: {}", p.profile_id)),
                        Some(Some(e)) => Some(format!("profilo {}: {e}", p.profile_id)),
                        Some(None) => None,
                    }
                };
                ProjectView {
                    id: p.id.clone(),
                    title: p.title.clone(),
                    path: p.path.clone(),
                    enabled: p.enabled,
                    color: p.color.clone(),
                    profile_id: p.profile_id.clone(),
                    extra_args: p.extra_args.clone(),
                    resume: p.resume,
                    status: statuses
                        .get(&p.id)
                        .copied()
                        .unwrap_or(SessionStatus::Closed),
                    window_open: windows.contains_key(&p.id),
                    last_session_id: hooks
                        .get(&p.id)
                        .map(|h| h.session_id.clone())
                        .or_else(|| seen.get(&p.id).cloned()),
                    has_layout: layouts.last_known.contains_key(&p.id),
                    placement: windows
                        .get(&p.id)
                        .filter(|h| {
                            csm_win::window::is_window(**h)
                                && csm_win::placement::show_state(**h)
                                    == csm_core::geometry::ShowState::Normal
                        })
                        .and_then(|h| csm_win::placement::window_rect(*h))
                        .or_else(|| {
                            layouts
                                .placement_for(&fp, &p.id)
                                .and_then(|pl| csm_core::layout::resolve(pl, &monitors))
                                .map(|(r, _)| r)
                        }),
                    problem,
                    shared_window_with: shared
                        .get(&p.id)
                        .filter(|_| !windows.contains_key(&p.id))
                        .and_then(|owner| config.project(owner))
                        .map(|o| o.title.clone()),
                }
            })
            .collect();
        drop(layouts);
        let profiles = config
            .profiles
            .iter()
            .map(|p| ProfileView {
                profile: p.clone(),
                problem: profile_problems.get(&p.id).cloned().flatten(),
            })
            .collect();
        StateView {
            projects,
            profiles,
            settings: config.settings.clone(),
            warnings: lock(&self.warnings).clone(),
            wt_persisted_layout: csm_core::wt_settings::find_persisted_layout(
                &self.paths.local_app_data,
            ),
            restore_running: lock(&self.restore_cancel).is_some(),
            hotkey_error: lock(&self.hotkey_error).clone(),
            data_dir: self.paths.data.clone(),
            monitors,
        }
    }
}
