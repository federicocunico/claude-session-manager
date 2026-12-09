//! Tauri application shell for Claude Session Manager.

mod commands;
mod hooks;
mod launcher;
mod notify;
mod paths;
mod restore_svc;
mod state;
mod switcher;
mod tracker;
mod tray;
mod windows_svc;

use std::sync::Arc;

use csm_core::layout::Layouts;
use csm_core::profiles::initialize_profiles;
use csm_core::store::LoadOutcome;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::ShortcutState;

use crate::paths::Paths;
use crate::state::AppState;

/// WebView2 arguments shared by every window (all webviews of the process
/// must use the same ones). Tauri's defaults plus software rendering: the
/// UI is simple and the GPU process alone costs ~100 MB.
pub const BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu --disable-gpu-compositing";

/// Command-line flag added by the autostart entry.
const AUTOSTART_ARG: &str = "--autostart";

/// Shows the main window, creating it if it was closed (it is destroyed on
/// close to release the WebView's memory).
pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let built = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .additional_browser_args(BROWSER_ARGS)
        .title("Claude Session Manager")
        .inner_size(1040.0, 700.0)
        .min_inner_size(720.0, 420.0)
        .build();
    match built {
        Ok(w) => {
            let _ = w.set_focus();
        }
        Err(e) => log::error!("main window: {e}"),
    }
}

pub fn apply_autostart(app: &AppHandle, enabled: bool) {
    // A debug build must not register its temporary exe in the Windows startup.
    if cfg!(debug_assertions) {
        log::info!("autostart({enabled}) skipped in debug builds");
        return;
    }
    let al = app.autolaunch();
    let r = if enabled { al.enable() } else { al.disable() };
    if let Err(e) = r {
        log::warn!("autostart({enabled}): {e}");
    }
}

fn init_state(app: &AppHandle) -> Result<Arc<AppState>, Box<dyn std::error::Error>> {
    let paths = Paths::resolve();
    std::fs::create_dir_all(&paths.state)?;
    let store = csm_core::store::ConfigStore::new(&paths.data);
    let (mut config, outcome) = store.load()?;
    let first_run = outcome == LoadOutcome::FirstRun;
    if initialize_profiles(&mut config, &paths.home) || first_run {
        store.save(&config)?;
    }
    let layouts = Layouts::load(&paths.layouts);
    let state = Arc::new(AppState::new(app.clone(), paths, config, layouts));

    match outcome {
        LoadOutcome::RecoveredFromBackup { corrupt_copy } => state.add_warning(format!(
            "La configurazione era danneggiata ed è stata ripristinata dall'ultima copia valida. Il file danneggiato è stato conservato in {}.",
            corrupt_copy.display()
        )),
        LoadOutcome::ResetToDefaults { corrupt_copy } => state.add_warning(format!(
            "La configurazione era danneggiata e non esisteva una copia valida: si riparte da zero. Il file danneggiato è in {}.",
            corrupt_copy.display()
        )),
        _ => {}
    }
    if !state.config().duplicate_titles().is_empty() {
        state.add_warning("Alcuni progetti hanno lo stesso titolo: rinominali per un'associazione affidabile delle finestre.");
    }
    if let Err(e) = hooks::ensure_settings_file(&state) {
        state.add_warning(format!("Tracciamento delle sessioni non disponibile: {e}"));
    }
    if first_run {
        let a = state.settings().autostart;
        apply_autostart(app, a);
    }
    Ok(state)
}

pub fn run() {
    csm_win::dpi::ensure_per_monitor_v2();
    let started_at_login = std::env::args().any(|a| a == AUTOSTART_ARG);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main(app)
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        switcher::show(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::pick_folders,
            commands::add_projects,
            commands::update_project,
            commands::remove_project,
            commands::set_enabled,
            commands::move_project,
            commands::launch_project,
            commands::focus_project,
            commands::reposition_project,
            commands::reposition_all,
            commands::save_layout_now,
            commands::link_window,
            commands::start_restore,
            commands::cancel_restore,
            commands::restore_prompt,
            commands::dismiss_restore_prompt,
            commands::list_open_sessions,
            commands::list_history,
            commands::import_projects,
            commands::update_settings,
            commands::upsert_profile,
            commands::delete_profile,
            commands::dismiss_warning,
            commands::hide_switcher,
            commands::switch_to,
        ])
        .setup(move |app| {
            log::info!(
                "DPI awareness PerMonitorV2: {}",
                csm_win::dpi::is_per_monitor_v2()
            );
            let handle = app.handle().clone();
            let state = init_state(&handle)?;
            app.manage(state.clone());

            windows_svc::reassociate(&state);
            windows_svc::start(state.clone());
            tracker::refresh(&state);
            tracker::start(state.clone());
            tray::create(&handle, &state)?;
            switcher::create(&handle)?;
            switcher::register_hotkey(&handle, &state);

            if started_at_login {
                restore_svc::on_login(state);
            } else {
                show_main(&handle);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Claude Session Manager");

    app.run(|app, event| match event {
        // Closing the last window keeps the app in the tray; only "Esci"
        // (an explicit exit code) quits.
        RunEvent::ExitRequested { api, code, .. } if code.is_none() => api.prevent_exit(),
        RunEvent::Exit => {
            if let Some(state) = app.try_state::<Arc<AppState>>() {
                windows_svc::capture_all(&state);
                state.save_seen();
            }
        }
        _ => {}
    });
}
