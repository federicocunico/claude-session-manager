//! Windows toast notifications.
//!
//! Toasts of unpackaged apps need an AppUserModelID registered through a
//! Start-menu shortcut; the installer creates it with the bundle identifier.
//! Without it (development builds) the PowerShell AUMID is used, as
//! `tauri-winrt-notification` documents. Clicking the toast is handled
//! in-process while the app runs.

use std::path::PathBuf;
use std::sync::Arc;

use csm_win::placement;
use tauri::Manager;
use tauri_winrt_notification::Toast;

use crate::state::AppState;

fn app_id(state: &AppState) -> String {
    let shortcut: PathBuf = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(r"Microsoft\Windows\Start Menu\Programs\Claude Session Manager.lnk");
    if shortcut.exists() {
        state.app.config().identifier.clone()
    } else {
        Toast::POWERSHELL_APP_ID.to_string()
    }
}

/// Toast "<title> è in attesa" when a session launched by the app starts
/// waiting while its window is not in the foreground.
pub fn session_waiting(state: &AppState, project_id: &str) {
    if !state.settings().notify_waiting {
        return;
    }
    let Some(project) = state.config().project(project_id).cloned() else {
        return;
    };
    let hwnd = state.window_of(project_id);
    if hwnd.is_some_and(|h| h == placement::foreground()) {
        return;
    }
    let app = state.app.clone();
    let pid = project_id.to_string();
    let result = Toast::new(&app_id(state))
        .title(&format!("{} è in attesa", project.title))
        .text1("Claude ha bisogno di te. Clicca per aprire la sessione.")
        .on_activated(move |_| {
            if let Some(st) = app.try_state::<Arc<AppState>>() {
                if let Some(h) = st.window_of(&pid) {
                    placement::focus(h);
                }
            }
            Ok(())
        })
        .show();
    if let Err(e) = result {
        log::warn!("toast failed: {e}");
    }
}

/// Toast for an error of an action started from the tray or a hotkey.
pub fn error(state: &AppState, message: &str) {
    let _ = Toast::new(&app_id(state))
        .title("Claude Session Manager")
        .text1(message)
        .show();
}
