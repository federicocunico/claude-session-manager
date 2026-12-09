//! Locations of the application's files.

use std::path::{Path, PathBuf};

/// Every file the app reads or writes.
#[derive(Debug, Clone)]
pub struct Paths {
    /// `%APPDATA%\ClaudeSessionManager` (override: `CSM_DATA_DIR`).
    pub data: PathBuf,
    /// Hook state files (`<projectId>.json`).
    pub state: PathBuf,
    pub layouts: PathBuf,
    /// Window associations of the current login session.
    pub runtime: PathBuf,
    /// Last session id seen running per project.
    pub seen: PathBuf,
    /// Settings file passed to `claude --settings`.
    pub hooks_settings: PathBuf,
    /// `csm-hook.exe`, next to the application executable.
    pub hook_exe: PathBuf,
    pub home: PathBuf,
    pub local_app_data: PathBuf,
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

impl Paths {
    pub fn resolve() -> Paths {
        let home = env_dir("USERPROFILE").unwrap_or_else(|| PathBuf::from(r"C:\"));
        let app_data = env_dir("APPDATA").unwrap_or_else(|| home.join(r"AppData\Roaming"));
        let local_app_data = env_dir("LOCALAPPDATA").unwrap_or_else(|| home.join(r"AppData\Local"));
        let data = env_dir("CSM_DATA_DIR").unwrap_or_else(|| app_data.join("ClaudeSessionManager"));
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        Paths {
            state: data.join("state"),
            layouts: data.join("layouts.json"),
            runtime: data.join("runtime.json"),
            seen: data.join("seen.json"),
            hooks_settings: data.join("hooks-settings.json"),
            hook_exe: exe_dir.join("csm-hook.exe"),
            data,
            home,
            local_app_data,
        }
    }
}
