//! `csm-hook.exe`: invoked by Claude Code for the events registered by
//! Claude Session Manager (via `claude --settings`).
//!
//! Contract:
//! * reads the hook payload (JSON) from stdin;
//! * does nothing unless `CSM_PROJECT_ID` and `CSM_STATE_DIR` are set, so
//!   sessions not launched by the app are never affected;
//! * writes `<CSM_STATE_DIR>/<CSM_PROJECT_ID>.json` atomically;
//! * never writes to stdout (SessionStart output would be injected into
//!   Claude's context) and always exits with code 0.

use std::io::Read;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use csm_core::hook::{apply_event, is_safe_project_id, state_file, ENV_PROJECT_ID, ENV_STATE_DIR};

/// Upper bound on the payload size read from stdin.
const MAX_PAYLOAD: u64 = 4 * 1024 * 1024;

fn run() -> Option<()> {
    let project_id = std::env::var(ENV_PROJECT_ID).ok()?;
    let state_dir = PathBuf::from(std::env::var_os(ENV_STATE_DIR)?);
    if !is_safe_project_id(&project_id) || state_dir.as_os_str().is_empty() {
        return None;
    }
    let mut input = String::new();
    std::io::stdin()
        .take(MAX_PAYLOAD)
        .read_to_string(&mut input)
        .ok()?;
    let event: serde_json::Value = serde_json::from_str(&input).ok()?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis() as u64;
    let state = apply_event(&event, now_ms)?;
    csm_core::store::write_json_atomic(&state_file(&state_dir, &project_id), &state).ok()
}

fn main() {
    // Any failure is swallowed: the hook must never disturb Claude.
    let _ = std::panic::catch_unwind(run);
}
