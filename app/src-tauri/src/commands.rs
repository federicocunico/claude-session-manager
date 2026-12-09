//! Tauri commands invoked by the UI.

use std::path::PathBuf;
use std::sync::Arc;

use csm_core::model::{Profile, ResumeStrategy, Settings};
use csm_core::registry::{normalize_path, ProjectUpdate, RegistryError};
use serde::{Deserialize, Serialize};
use tauri::{Manager, State};

use crate::launcher::{self, LaunchResult};
use crate::state::{lock, AppState, StateView};
use crate::{restore_svc, switcher, windows_svc};

type S<'a> = State<'a, Arc<AppState>>;

fn reg_err(e: RegistryError) -> String {
    match e {
        RegistryError::DuplicatePath { .. } => "questa cartella è già registrata".into(),
        RegistryError::TitleTaken(t) => {
            format!("il titolo \"{t}\" è già usato da un altro progetto")
        }
        RegistryError::EmptyTitle => "il titolo non può essere vuoto".into(),
        RegistryError::UnknownProject(_) => "progetto sconosciuto".into(),
        RegistryError::UnknownProfile(p) => format!("profilo sconosciuto: {p}"),
        RegistryError::InvalidColor(c) => format!("colore non valido: {c} (atteso #RRGGBB)"),
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_state(state: S) -> StateView {
    state.view()
}

#[tauri::command]
pub async fn pick_folders() -> Result<Vec<PathBuf>, String> {
    blocking(|| {
        rfd::FileDialog::new()
            .set_title("Scegli le cartelle dei progetti")
            .pick_folders()
            .unwrap_or_default()
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddResult {
    pub added: Vec<String>,
    /// Ids of existing projects for folders already registered.
    pub duplicates: Vec<String>,
    pub errors: Vec<String>,
}

fn canonical(p: PathBuf) -> PathBuf {
    dunce_like(std::fs::canonicalize(&p).unwrap_or(p))
}

/// Strips the `\\?\` prefix that `canonicalize` adds on Windows.
fn dunce_like(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p,
    }
}

/// Adds folders as projects; `profile_id` overrides the default profile.
fn add_many(state: &AppState, items: Vec<(PathBuf, Option<String>)>) -> Result<AddResult, String> {
    state.update_config(|c| {
        let mut r = AddResult {
            added: vec![],
            duplicates: vec![],
            errors: vec![],
        };
        for (path, profile) in items {
            if !path.is_dir() {
                r.errors
                    .push(format!("non è una cartella: {}", path.display()));
                continue;
            }
            let path = canonical(path);
            match c.add_project(&path, None) {
                Ok(id) => {
                    if let Some(pid) = profile.filter(|p| c.profile(p).is_some()) {
                        c.project_mut(&id).expect("just added").profile_id = pid;
                    }
                    r.added.push(id);
                }
                Err(RegistryError::DuplicatePath { existing_id }) => r.duplicates.push(existing_id),
                Err(e) => r.errors.push(reg_err(e)),
            }
        }
        Ok(r)
    })
}

#[tauri::command]
pub fn add_projects(state: S, paths: Vec<PathBuf>) -> Result<AddResult, String> {
    add_many(&state, paths.into_iter().map(|p| (p, None)).collect())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUpdateDto {
    pub title: Option<String>,
    pub path: Option<PathBuf>,
    pub color: Option<String>,
    #[serde(default)]
    pub clear_color: bool,
    pub profile_id: Option<String>,
    pub extra_args: Option<Vec<String>>,
    pub resume: Option<ResumeStrategy>,
    pub enabled: Option<bool>,
}

#[tauri::command]
pub fn update_project(state: S, id: String, update: ProjectUpdateDto) -> Result<(), String> {
    let color = if update.clear_color {
        Some(None)
    } else {
        update.color.map(Some)
    };
    let u = ProjectUpdate {
        title: update.title,
        path: update.path.map(canonical),
        color,
        profile_id: update.profile_id,
        extra_args: update.extra_args,
        resume: update.resume,
        enabled: update.enabled,
    };
    if u.path.as_ref().is_some_and(|p| !p.is_dir()) {
        return Err("la cartella indicata non esiste".into());
    }
    state.update_config(|c| c.update_project(&id, u).map_err(reg_err))
}

#[tauri::command]
pub fn remove_project(state: S, id: String) -> Result<(), String> {
    state.update_config(|c| c.remove_project(&id).map(|_| ()).map_err(reg_err))?;
    // The session window, if open, is left untouched.
    lock(&state.windows).remove(&id);
    lock(&state.layouts).remove_project(&id);
    let _ = lock(&state.layouts).save_if_changed(&state.paths.layouts);
    let _ = std::fs::remove_file(csm_core::hook::state_file(&state.paths.state, &id));
    state.notify_changed();
    Ok(())
}

#[tauri::command]
pub fn set_enabled(state: S, id: String, enabled: bool) -> Result<(), String> {
    state.update_config(|c| c.set_enabled(&id, enabled).map_err(reg_err))
}

#[tauri::command]
pub fn move_project(state: S, id: String, index: usize) -> Result<(), String> {
    state.update_config(|c| c.move_project(&id, index).map_err(reg_err))
}

#[tauri::command]
pub async fn launch_project(
    state: S<'_>,
    id: String,
    force_new: bool,
) -> Result<LaunchResult, String> {
    let st = state.inner().clone();
    blocking(move || launcher::launch(&st, &id, force_new)).await?
}

#[tauri::command]
pub fn focus_project(state: S, id: String) -> Result<(), String> {
    let h = state
        .window_of(&id)
        .filter(|h| csm_win::window::is_window(*h))
        .ok_or("la finestra della sessione non è aperta")?;
    csm_win::placement::focus(h);
    Ok(())
}

#[tauri::command]
pub async fn reposition_project(state: S<'_>, id: String) -> Result<(), String> {
    let st = state.inner().clone();
    blocking(move || windows_svc::reposition(&st, &id)).await?
}

#[tauri::command]
pub async fn reposition_all(state: S<'_>) -> Result<(usize, usize), String> {
    let st = state.inner().clone();
    blocking(move || windows_svc::reposition_all(&st)).await
}

#[tauri::command]
pub async fn save_layout_now(state: S<'_>) -> Result<usize, String> {
    let st = state.inner().clone();
    blocking(move || {
        windows_svc::capture_all(&st);
        lock(&st.windows).len()
    })
    .await
}

#[tauri::command]
pub async fn link_window(state: S<'_>, id: String) -> Result<(), String> {
    let st = state.inner().clone();
    blocking(move || windows_svc::link_foreground_window(&st, &id)).await?
}

#[tauri::command]
pub fn start_restore(state: S) -> bool {
    restore_svc::start_bulk(&state)
}

#[tauri::command]
pub fn cancel_restore(state: S) {
    restore_svc::cancel(&state);
}

#[tauri::command]
pub fn restore_prompt(state: S) -> Option<usize> {
    *lock(&state.restore_prompt)
}

#[tauri::command]
pub fn dismiss_restore_prompt(state: S) {
    restore_svc::dismiss_prompt(&state);
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenSessionItem {
    pub path: PathBuf,
    pub profile_id: String,
    pub session_id: String,
    pub registered: bool,
}

/// Running interactive sessions of every profile, one per folder.
#[tauri::command]
pub fn list_open_sessions(state: S) -> Vec<OpenSessionItem> {
    crate::tracker::refresh(&state);
    let config = state.config();
    let live = lock(&state.tracking).live.clone();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for profile in &config.profiles {
        for s in live.get(&profile.id).into_iter().flatten() {
            if !s.cwd.is_dir() || !seen.insert((profile.id.clone(), normalize_path(&s.cwd))) {
                continue;
            }
            out.push(OpenSessionItem {
                registered: config.find_by_path(&s.cwd).is_some(),
                path: s.cwd.clone(),
                profile_id: profile.id.clone(),
                session_id: s.session_id.clone(),
            });
        }
    }
    out
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub path: PathBuf,
    pub last_used_ms: u64,
    pub session_count: usize,
    pub registered: bool,
}

#[tauri::command]
pub async fn list_history(state: S<'_>, profile_id: String) -> Result<Vec<HistoryItem>, String> {
    let st = state.inner().clone();
    blocking(move || {
        let config = st.config();
        let profile = config
            .profile(&profile_id)
            .ok_or("profilo sconosciuto")?
            .clone();
        let entries = lock(&st.history)
            .entry(profile_id.clone())
            .or_default()
            .scan(&profile.config_dir);
        Ok(entries
            .into_iter()
            .map(|e| HistoryItem {
                registered: config.find_by_path(&e.cwd).is_some(),
                last_used_ms: e
                    .last_used
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0),
                session_count: e.session_count,
                path: e.cwd,
            })
            .collect())
    })
    .await?
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportItem {
    pub path: PathBuf,
    pub profile_id: String,
    /// Session to resume first (from "import open sessions").
    pub session_id: Option<String>,
}

#[tauri::command]
pub fn import_projects(state: S, items: Vec<ImportItem>) -> Result<AddResult, String> {
    let sessions: Vec<(String, Option<String>)> = items
        .iter()
        .map(|i| (normalize_path(&i.path), i.session_id.clone()))
        .collect();
    let r = add_many(
        &state,
        items
            .into_iter()
            .map(|i| (i.path, Some(i.profile_id)))
            .collect(),
    )?;
    // Remember the imported session ids as resume candidates.
    let config = state.config();
    {
        let mut t = lock(&state.tracking);
        for id in &r.added {
            let Some(p) = config.project(id) else {
                continue;
            };
            let key = normalize_path(&p.path);
            if let Some((_, Some(sid))) = sessions.iter().find(|(k, _)| *k == key) {
                t.seen.insert(id.clone(), sid.clone());
            }
        }
    }
    state.save_seen();
    // Link the imported sessions' windows right away.
    crate::tracker::refresh(&state);
    crate::windows_svc::request_attach(&state);
    Ok(r)
}

#[tauri::command]
pub fn update_settings(state: S, settings: Settings) -> Result<(), String> {
    let old = state.settings();
    state.update_config(|c| {
        if let Some(p) = &settings.default_profile_id {
            if c.profile(p).is_none() {
                return Err(format!("profilo sconosciuto: {p}"));
            }
        }
        c.settings = settings.clone();
        Ok(())
    })?;
    if old.autostart != settings.autostart {
        crate::apply_autostart(&state.app, settings.autostart);
    }
    if old.switcher_hotkey != settings.switcher_hotkey {
        switcher::register_hotkey(&state.app, &state);
    }
    state.notify_changed();
    Ok(())
}

#[tauri::command]
pub fn upsert_profile(state: S, profile: Profile) -> Result<(), String> {
    let id = profile.id.trim().to_string();
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("l'id del profilo può contenere solo lettere, cifre, '-' e '_'".into());
    }
    state.update_config(|c| {
        match c.profiles.iter_mut().find(|p| p.id == id) {
            Some(p) => {
                *p = Profile {
                    id: id.clone(),
                    ..profile
                }
            }
            None => c.profiles.push(Profile {
                id: id.clone(),
                ..profile
            }),
        }
        if c.settings.default_profile_id.is_none() {
            c.settings.default_profile_id = Some(id.clone());
        }
        Ok(())
    })
}

#[tauri::command]
pub fn delete_profile(state: S, id: String) -> Result<(), String> {
    state.update_config(|c| {
        if c.projects.iter().any(|p| p.profile_id == id) {
            return Err("il profilo è usato da almeno un progetto".into());
        }
        c.profiles.retain(|p| p.id != id);
        if c.settings.default_profile_id.as_deref() == Some(id.as_str()) {
            c.settings.default_profile_id = c.profiles.first().map(|p| p.id.clone());
        }
        Ok(())
    })
}

#[tauri::command]
pub fn dismiss_warning(state: S, text: String) {
    lock(&state.warnings).retain(|w| *w != text);
    state.notify_changed();
}

#[tauri::command]
pub fn hide_switcher(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("switcher") {
        let _ = w.hide();
    }
}

/// From the quick switcher: focus the session or launch it.
#[tauri::command]
pub async fn switch_to(
    app: tauri::AppHandle,
    state: S<'_>,
    id: String,
) -> Result<LaunchResult, String> {
    hide_switcher(app);
    let st = state.inner().clone();
    blocking(move || launcher::launch(&st, &id, false)).await?
}
