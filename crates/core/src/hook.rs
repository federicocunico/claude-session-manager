//! State recorded by `csm-hook` for sessions launched by the app, and the
//! generation of the `--settings` file that registers the hook.
//!
//! The state file (`<stateDir>/<projectId>.json`) never contains prompt or
//! response text: only identifiers, paths and the derived status.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Session status derived from hook events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookStatus {
    /// Claude is processing a prompt.
    Working,
    /// Claude finished its turn or needs input/permission.
    Waiting,
    /// The session ended.
    Closed,
}

/// Content of `<stateDir>/<projectId>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookState {
    pub session_id: String,
    #[serde(default)]
    pub transcript_path: Option<PathBuf>,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    pub status: HookStatus,
    /// Name of the last hook event applied.
    pub event: String,
    /// When the state was written, ms since the Unix epoch.
    pub updated_at: u64,
}

/// Events the app registers (see `docs/spikes.md` for why there is no
/// `PostToolUse`).
pub const HOOK_EVENTS: [&str; 5] = [
    "SessionStart",
    "UserPromptSubmit",
    "Stop",
    "Notification",
    "SessionEnd",
];

/// Computes the new state after a hook event. Returns `None` when the event
/// must not change the stored state.
pub fn apply_event(event: &Value, now_ms: u64) -> Option<HookState> {
    let name = event.get("hook_event_name")?.as_str()?;
    let session_id = event.get("session_id")?.as_str()?.to_string();
    if session_id.is_empty() {
        return None;
    }
    let status = match name {
        "SessionStart" | "Stop" | "Notification" => HookStatus::Waiting,
        "UserPromptSubmit" => HookStatus::Working,
        // `/clear` ends the old conversation and immediately starts a new one
        // (SessionStart source=clear): the session itself is still open.
        "SessionEnd" if event.get("reason").and_then(Value::as_str) == Some("clear") => {
            return None
        }
        "SessionEnd" => HookStatus::Closed,
        _ => return None,
    };
    let path = |k: &str| event.get(k).and_then(Value::as_str).map(PathBuf::from);
    Some(HookState {
        session_id,
        transcript_path: path("transcript_path"),
        cwd: path("cwd"),
        status,
        event: name.to_string(),
        updated_at: now_ms,
    })
}

/// True if `id` is safe to use as a file name (ULID-like: ASCII alphanumerics,
/// `-` and `_`). Guards against path traversal from the environment.
pub fn is_safe_project_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Path of the state file of a project.
pub fn state_file(state_dir: &Path, project_id: &str) -> PathBuf {
    state_dir.join(format!("{project_id}.json"))
}

/// Environment variable carrying the project id into the hook.
pub const ENV_PROJECT_ID: &str = "CSM_PROJECT_ID";
/// Environment variable carrying the state directory into the hook.
pub const ENV_STATE_DIR: &str = "CSM_STATE_DIR";

/// Builds the `--settings` JSON that registers `hook_exe` for every event in
/// [`HOOK_EVENTS`]. Forward slashes keep the command valid whichever shell
/// Claude uses to run hooks.
pub fn hooks_settings(hook_exe: &Path, timeout_secs: u32) -> Value {
    let exe = hook_exe.to_string_lossy().replace('\\', "/");
    let command = format!("\"{exe}\"");
    let entry =
        json!([{ "hooks": [{ "type": "command", "command": command, "timeout": timeout_secs }] }]);
    let mut hooks = serde_json::Map::new();
    for e in HOOK_EVENTS {
        hooks.insert(e.to_string(), entry.clone());
    }
    json!({ "hooks": hooks })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/hooks")
            .join(name);
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn session_start_records_id_and_transcript_as_waiting() {
        let s = apply_event(&fixture("session_start_startup.json"), 42).unwrap();
        assert_eq!(s.session_id, "ba8a7ab1-2b44-4711-9aa3-c6c00bb6805d");
        assert_eq!(s.status, HookStatus::Waiting);
        assert_eq!(s.event, "SessionStart");
        assert_eq!(s.updated_at, 42);
        assert!(s
            .transcript_path
            .unwrap()
            .ends_with("ba8a7ab1-2b44-4711-9aa3-c6c00bb6805d.jsonl"));
        assert_eq!(s.cwd, Some(PathBuf::from(r"D:\Work\demo")));
    }

    #[test]
    fn clear_sequence_switches_to_new_session_without_closing() {
        assert_eq!(apply_event(&fixture("session_end_clear.json"), 1), None);
        let s = apply_event(&fixture("session_start_clear.json"), 2).unwrap();
        assert_eq!(s.session_id, "32ea21e1-ccba-41e7-861f-8366ee344644");
        assert_eq!(s.status, HookStatus::Waiting);
    }

    #[test]
    fn prompt_stop_notification_and_end_map_to_statuses() {
        assert_eq!(
            apply_event(&fixture("user_prompt_submit.json"), 1)
                .unwrap()
                .status,
            HookStatus::Working
        );
        assert_eq!(
            apply_event(&fixture("stop.json"), 1).unwrap().status,
            HookStatus::Waiting
        );
        assert_eq!(
            apply_event(&fixture("notification.json"), 1)
                .unwrap()
                .status,
            HookStatus::Waiting
        );
        assert_eq!(
            apply_event(&fixture("session_end_other.json"), 1)
                .unwrap()
                .status,
            HookStatus::Closed
        );
    }

    #[test]
    fn state_never_contains_prompt_or_response_text() {
        for f in ["user_prompt_submit.json", "stop.json"] {
            let s = apply_event(&fixture(f), 1).unwrap();
            let json = serde_json::to_string(&s).unwrap();
            assert!(!json.contains("redacted"), "{f}: {json}");
        }
    }

    #[test]
    fn unknown_or_malformed_events_are_ignored() {
        assert_eq!(
            apply_event(&json!({"hook_event_name":"PreToolUse","session_id":"a"}), 1),
            None
        );
        assert_eq!(apply_event(&json!({"hook_event_name":"Stop"}), 1), None);
        assert_eq!(apply_event(&json!({"session_id":"a"}), 1), None);
        assert_eq!(
            apply_event(&json!({"hook_event_name":"Stop","session_id":""}), 1),
            None
        );
    }

    #[test]
    fn project_id_validation() {
        assert!(is_safe_project_id("01JF8Z3K2M4N5P6Q7R8S9T0VWX"));
        assert!(!is_safe_project_id(""));
        assert!(!is_safe_project_id("..\\evil"));
        assert!(!is_safe_project_id("a/b"));
        assert!(!is_safe_project_id(&"a".repeat(65)));
    }

    #[test]
    fn hooks_settings_snapshot() {
        let v = hooks_settings(Path::new(r"C:\Program Files\CSM\csm-hook.exe"), 5);
        let expected_entry = json!([{ "hooks": [{
            "type": "command",
            "command": "\"C:/Program Files/CSM/csm-hook.exe\"",
            "timeout": 5
        }]}]);
        let hooks = v["hooks"].as_object().unwrap();
        assert_eq!(hooks.len(), 5);
        for e in HOOK_EVENTS {
            assert_eq!(hooks[e], expected_entry, "{e}");
        }
        assert!(hooks.get("PostToolUse").is_none());
    }
}
