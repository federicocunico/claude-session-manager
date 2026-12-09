//! Aggregated status of a project's session.

use serde::Serialize;
use std::path::Path;

use crate::claude_files::{LiveSession, LiveStatus};
use crate::hook::{HookState, HookStatus};
use crate::registry::normalize_path;

/// Status shown for a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionStatus {
    /// No Claude process for the project.
    Closed,
    /// Claude is processing (session launched by the app).
    Working,
    /// Claude waits for input or permission (session launched by the app).
    Waiting,
    /// A Claude session runs in the folder but was not launched by the app:
    /// its activity is not tracked.
    RunningUnknown,
}

impl SessionStatus {
    pub fn is_running(self) -> bool {
        self != SessionStatus::Closed
    }
}

/// Picks, among live sessions (already filtered to alive ones of the
/// project's profile), the one belonging to the project folder. Prefers the
/// session recorded by the hook, then the most recently updated one.
pub fn match_live<'a>(
    cwd: &Path,
    hook: Option<&HookState>,
    live: &'a [LiveSession],
) -> Option<&'a LiveSession> {
    let key = normalize_path(cwd);
    let mut candidates: Vec<&LiveSession> = live
        .iter()
        .filter(|s| normalize_path(&s.cwd) == key)
        .collect();
    if let Some(h) = hook {
        if let Some(s) = candidates.iter().find(|s| s.session_id == h.session_id) {
            return Some(s);
        }
    }
    candidates.sort_by_key(|s| std::cmp::Reverse(s.status_updated_at.unwrap_or(0)));
    candidates.first().copied()
}

/// Combines the hook state and the matched live session.
///
/// * No live session: `Closed` (also when the hook last said working or
///   waiting: closing the terminal window does not run `SessionEnd`).
/// * Live session that is the one recorded by the hook (launched by the
///   app): the most recent of the hook event and Claude's own `status`
///   (`busy` → working, `idle` → waiting) wins.
/// * Any other live session: `RunningUnknown`.
pub fn aggregate(hook: Option<&HookState>, live: Option<&LiveSession>) -> SessionStatus {
    let Some(live) = live else {
        return SessionStatus::Closed;
    };
    let Some(hook) = hook.filter(|h| h.session_id == live.session_id) else {
        return SessionStatus::RunningUnknown;
    };
    let from_hook = match hook.status {
        HookStatus::Working => Some(SessionStatus::Working),
        HookStatus::Waiting => Some(SessionStatus::Waiting),
        // Stale: the process is alive, so the session did not end.
        HookStatus::Closed => None,
    };
    let from_live = match &live.status {
        Some(LiveStatus::Busy) => Some(SessionStatus::Working),
        Some(LiveStatus::Idle) => Some(SessionStatus::Waiting),
        _ => None,
    };
    let live_is_newer = live.status_updated_at.unwrap_or(0) > hook.updated_at;
    match (from_hook, from_live) {
        (Some(h), Some(l)) => {
            if live_is_newer {
                l
            } else {
                h
            }
        }
        (Some(h), None) => h,
        (None, Some(l)) => l,
        (None, None) => SessionStatus::Waiting,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn hook(id: &str, status: HookStatus, at: u64) -> HookState {
        HookState {
            session_id: id.into(),
            transcript_path: None,
            cwd: None,
            status,
            event: "x".into(),
            updated_at: at,
        }
    }

    fn live(id: &str, cwd: &str, status: Option<LiveStatus>, at: u64) -> LiveSession {
        LiveSession {
            pid: 1,
            session_id: id.into(),
            cwd: PathBuf::from(cwd),
            proc_start: None,
            kind: Some("interactive".into()),
            status,
            status_updated_at: Some(at),
        }
    }

    #[test]
    fn no_process_is_closed_even_if_hook_said_waiting() {
        assert_eq!(
            aggregate(Some(&hook("a", HookStatus::Waiting, 5)), None),
            SessionStatus::Closed
        );
        assert_eq!(aggregate(None, None), SessionStatus::Closed);
    }

    #[test]
    fn manual_session_is_running_unknown() {
        let l = live("m", r"D:\x", Some(LiveStatus::Busy), 10);
        assert_eq!(aggregate(None, Some(&l)), SessionStatus::RunningUnknown);
        // Hook state from an older app-launched session does not count.
        assert_eq!(
            aggregate(Some(&hook("old", HookStatus::Waiting, 50)), Some(&l)),
            SessionStatus::RunningUnknown
        );
    }

    #[test]
    fn newest_signal_wins_for_app_sessions() {
        // Permission prompt (Notification → waiting) at t=100...
        let h = hook("a", HookStatus::Waiting, 100);
        // ...then the user approves and Claude reports busy at t=120.
        let busy = live("a", r"D:\x", Some(LiveStatus::Busy), 120);
        assert_eq!(aggregate(Some(&h), Some(&busy)), SessionStatus::Working);
        // Claude's status is older than the hook event: the hook wins.
        let old_busy = live("a", r"D:\x", Some(LiveStatus::Busy), 90);
        assert_eq!(aggregate(Some(&h), Some(&old_busy)), SessionStatus::Waiting);
        // Prompt submitted after Claude went idle.
        let idle = live("a", r"D:\x", Some(LiveStatus::Idle), 130);
        assert_eq!(
            aggregate(Some(&hook("a", HookStatus::Working, 140)), Some(&idle)),
            SessionStatus::Working
        );
    }

    #[test]
    fn stale_closed_hook_with_live_process_uses_live_status() {
        let l = live("a", r"D:\x", Some(LiveStatus::Idle), 1);
        assert_eq!(
            aggregate(Some(&hook("a", HookStatus::Closed, 9)), Some(&l)),
            SessionStatus::Waiting
        );
        let l = live("a", r"D:\x", None, 1);
        assert_eq!(
            aggregate(Some(&hook("a", HookStatus::Closed, 9)), Some(&l)),
            SessionStatus::Waiting
        );
        assert_eq!(
            aggregate(Some(&hook("a", HookStatus::Working, 9)), Some(&l)),
            SessionStatus::Working
        );
    }

    #[test]
    fn match_live_prefers_hook_session_then_most_recent() {
        let sessions = vec![
            live("other", r"D:\Github\proj", None, 300),
            live("hooked", r"d:/github/PROJ/", None, 100),
            live("elsewhere", r"D:\Github\x", None, 999),
        ];
        let h = hook("hooked", HookStatus::Waiting, 1);
        assert_eq!(
            match_live(Path::new(r"D:\Github\proj"), Some(&h), &sessions)
                .unwrap()
                .session_id,
            "hooked"
        );
        assert_eq!(
            match_live(Path::new(r"D:\Github\proj"), None, &sessions)
                .unwrap()
                .session_id,
            "other"
        );
        assert!(match_live(Path::new(r"D:\none"), None, &sessions).is_none());
    }
}
