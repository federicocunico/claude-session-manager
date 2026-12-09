//! System tray icon and menu.

use std::sync::Arc;

use csm_core::status::SessionStatus;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

use crate::state::AppState;

const TRAY_ID: &str = "main";
const ICON: &[u8] = include_bytes!("../icons/tray.png");
const ICON_WAITING: &[u8] = include_bytes!("../icons/tray-waiting.png");

fn status_mark(s: SessionStatus) -> &'static str {
    match s {
        SessionStatus::Closed => "○",
        SessionStatus::Working => "◐",
        SessionStatus::Waiting => "●",
        SessionStatus::RunningUnknown => "◌",
    }
}

fn status_label(s: SessionStatus) -> &'static str {
    match s {
        SessionStatus::Closed => "chiusa",
        SessionStatus::Working => "in lavorazione",
        SessionStatus::Waiting => "in attesa",
        SessionStatus::RunningUnknown => "in esecuzione",
    }
}

fn build_menu<R: Runtime>(app: &AppHandle<R>, state: &AppState) -> tauri::Result<Menu<R>> {
    let menu = Menu::new(app)?;
    let config = state.config();
    if config.projects.is_empty() {
        menu.append(&MenuItem::with_id(
            app,
            "none",
            "Nessun progetto",
            false,
            None::<&str>,
        )?)?;
    }
    for p in &config.projects {
        let s = state.status_of(&p.id);
        let text = format!("{}  {}  ({})", status_mark(s), p.title, status_label(s));
        menu.append(&MenuItem::with_id(
            app,
            format!("p:{}", p.id),
            text,
            true,
            None::<&str>,
        )?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        "restore",
        "Ripristina sessioni",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "reposition",
        "Riposiziona tutte",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "save-layout",
        "Salva layout ora",
        true,
        None::<&str>,
    )?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        "open",
        "Apri Claude Session Manager",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Esci", true, None::<&str>)?)?;
    Ok(menu)
}

fn any_waiting(state: &AppState) -> bool {
    crate::state::lock(&state.tracking)
        .statuses
        .values()
        .any(|s| *s == SessionStatus::Waiting)
}

fn on_menu(app: &AppHandle, id: &str) {
    let Some(state) = app.try_state::<Arc<AppState>>() else {
        return;
    };
    let state = state.inner().clone();
    match id {
        "open" => crate::show_main(app),
        "quit" => app.exit(0),
        "restore" => {
            crate::restore_svc::start_bulk(&state);
        }
        "reposition" => {
            std::thread::spawn(move || crate::windows_svc::reposition_all(&state));
        }
        "save-layout" => {
            std::thread::spawn(move || crate::windows_svc::capture_all(&state));
        }
        other => {
            if let Some(pid) = other.strip_prefix("p:") {
                let pid = pid.to_string();
                std::thread::spawn(move || {
                    if let Err(e) = crate::launcher::launch(&state, &pid, false) {
                        crate::notify::error(&state, &e);
                    }
                });
            }
        }
    }
}

/// Creates the tray icon.
pub fn create(app: &AppHandle, state: &AppState) -> tauri::Result<()> {
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(Image::from_bytes(ICON)?)
        .tooltip("Claude Session Manager")
        .menu(&build_menu(app, state)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id.as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Rebuilds the menu and updates the icon (waiting indicator).
pub fn refresh(app: &AppHandle) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(state) = app2.try_state::<Arc<AppState>>() else {
            return;
        };
        let Some(tray) = app2.tray_by_id(TRAY_ID) else {
            return;
        };
        if let Ok(menu) = build_menu(&app2, &state) {
            let _ = tray.set_menu(Some(menu));
        }
        let waiting = any_waiting(&state);
        let icon = if waiting { ICON_WAITING } else { ICON };
        if let Ok(img) = Image::from_bytes(icon) {
            let _ = tray.set_icon(Some(img));
        }
        let tip = if waiting {
            "Claude Session Manager — sessioni in attesa"
        } else {
            "Claude Session Manager"
        };
        let _ = tray.set_tooltip(Some(tip));
    });
}
