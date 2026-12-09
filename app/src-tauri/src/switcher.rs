//! Global hotkey and the pre-warmed quick switcher window.

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

use crate::state::{lock, AppState};

const LABEL: &str = "switcher";
const W: f64 = 560.0;
const H: f64 = 420.0;

/// Creates the hidden switcher window once, so showing it is instant.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("switcher.html".into()))
        .additional_browser_args(crate::BROWSER_ARGS)
        .title("Selettore sessioni")
        .inner_size(W, H)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    Ok(())
}

/// Shows the switcher centred on the monitor under the mouse cursor.
pub fn show(app: &AppHandle) {
    let Some(w) = app.get_webview_window(LABEL) else {
        return;
    };
    if let Ok(Some(m)) = app
        .cursor_position()
        .and_then(|p| app.monitor_from_point(p.x, p.y))
    {
        let (pos, size, scale) = (m.position(), m.size(), m.scale_factor());
        let x = f64::from(pos.x) + (f64::from(size.width) - W * scale) / 2.0;
        let y = f64::from(pos.y) + (f64::from(size.height) - H * scale) / 3.0;
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    }
    let _ = w.show();
    let _ = w.set_focus();
    let _ = app.emit_to(LABEL, "switcher-shown", ());
}

/// (Re)registers the switcher hotkey from the settings and records a
/// conflict for the settings page.
pub fn register_hotkey(app: &AppHandle, state: &AppState) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let hotkey = state.settings().switcher_hotkey;
    let err = if hotkey.trim().is_empty() {
        None
    } else {
        gs.register(hotkey.as_str()).err().map(|e| {
            log::warn!("hotkey {hotkey}: {e}");
            format!("la scorciatoia {hotkey} non è disponibile (già usata da un'altra applicazione?): scegline un'altra")
        })
    };
    *lock(&state.hotkey_error) = err;
    state.notify_changed();
}
