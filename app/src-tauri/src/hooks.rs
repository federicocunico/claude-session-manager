//! The `--settings` file that registers `csm-hook.exe`.

use csm_core::hook::hooks_settings;
use csm_core::store::write_json_if_changed;

use crate::state::AppState;

/// Hook timeout passed to Claude (seconds).
const HOOK_TIMEOUT_SECS: u32 = 5;

/// Writes `hooks-settings.json` pointing at the hook next to the app
/// executable. Fails if the hook binary is missing.
pub fn ensure_settings_file(state: &AppState) -> Result<(), String> {
    let exe = &state.paths.hook_exe;
    if !exe.is_file() {
        return Err(format!("componente mancante: {}", exe.display()));
    }
    std::fs::create_dir_all(&state.paths.state).map_err(|e| e.to_string())?;
    write_json_if_changed(
        &state.paths.hooks_settings,
        &hooks_settings(exe, HOOK_TIMEOUT_SECS),
    )
    .map(|_| ())
    .map_err(|e| format!("hooks-settings.json: {e}"))
}
