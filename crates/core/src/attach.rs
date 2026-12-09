//! Attaching the windows of Claude sessions opened outside the app.
//!
//! The Win32 side finds, for a session's process, the Windows Terminal
//! window that hosts its console. This module decides what to do with those
//! windows ([`plan_attachments`]), remembers probe results
//! ([`ProbeCache`]) and parses the probe process output
//! ([`parse_probe_output`]).

use std::collections::{BTreeMap, HashMap};

/// A window handle as a plain integer (same representation as `csm-win`).
pub type WindowId = isize;

/// What to change after a probe pass.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AttachPlan {
    /// New associations, in project list order.
    pub attach: Vec<(String, WindowId)>,
    /// Projects whose session lives in a window linked to another project:
    /// project id → id of the project the window is linked to.
    pub shared: BTreeMap<String, String>,
}

/// Decides which windows to link.
///
/// - `order`: project ids in list order;
/// - `sessions`: project id → pid of its running session;
/// - `hosts`: pid → hosting Windows Terminal window, for the pids resolved;
/// - `linked`: current associations (project id → window), all alive.
///
/// Rules: an existing association never changes; a window linked to a
/// project is never given to another one; among projects without a window
/// that share a free window, the first in list order gets it. The others are
/// reported in [`AttachPlan::shared`].
pub fn plan_attachments(
    order: &[String],
    sessions: &HashMap<String, u32>,
    hosts: &HashMap<u32, WindowId>,
    linked: &BTreeMap<String, WindowId>,
) -> AttachPlan {
    let mut owner_of: HashMap<WindowId, String> =
        linked.iter().map(|(p, h)| (*h, p.clone())).collect();
    let mut plan = AttachPlan::default();
    for project in order {
        if linked.contains_key(project) {
            continue;
        }
        let Some(hwnd) = sessions.get(project).and_then(|pid| hosts.get(pid)) else {
            continue;
        };
        match owner_of.get(hwnd) {
            Some(owner) => {
                plan.shared.insert(project.clone(), owner.clone());
            }
            None => {
                owner_of.insert(*hwnd, project.clone());
                plan.attach.push((project.clone(), *hwnd));
            }
        }
    }
    plan
}

/// How long a probe result is trusted before probing again, when it can
/// change (a tab moved to another window) or the probe failed.
pub const PROBE_RETRY_MS: u64 = 10_000;

/// Result of probing one process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// Hosted by this Windows Terminal window.
    Window(WindowId),
    /// Not hosted by Windows Terminal, or not accessible (elevated): final
    /// for this process.
    NoWindow,
    /// No answer (timeout, malformed output, window gone): try again later.
    Failed,
}

/// What the cache knows about a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup {
    /// Known result: the hosting window, or none.
    Known(Option<WindowId>),
    /// Unknown or stale: probe it.
    Probe,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    proc_start: Option<u64>,
    outcome: ProbeOutcome,
    at_ms: u64,
}

/// Probe results per process. Keyed by pid and process start time, so a
/// recycled pid never inherits an old result. Time is passed in (ms) by the
/// caller.
#[derive(Debug, Default)]
pub struct ProbeCache {
    entries: HashMap<u32, Entry>,
}

impl ProbeCache {
    pub fn lookup(&self, pid: u32, proc_start: Option<u64>, now_ms: u64) -> Lookup {
        let Some(e) = self
            .entries
            .get(&pid)
            .filter(|e| e.proc_start == proc_start)
        else {
            return Lookup::Probe;
        };
        let fresh = now_ms.saturating_sub(e.at_ms) < PROBE_RETRY_MS;
        match e.outcome {
            ProbeOutcome::NoWindow => Lookup::Known(None),
            ProbeOutcome::Window(h) if fresh => Lookup::Known(Some(h)),
            ProbeOutcome::Failed if fresh => Lookup::Known(None),
            _ => Lookup::Probe,
        }
    }

    pub fn record(
        &mut self,
        pid: u32,
        proc_start: Option<u64>,
        outcome: ProbeOutcome,
        now_ms: u64,
    ) {
        self.entries.insert(
            pid,
            Entry {
                proc_start,
                outcome,
                at_ms: now_ms,
            },
        );
    }

    /// Forgets the processes not in `alive`.
    pub fn retain_pids(&mut self, alive: impl Fn(u32) -> bool) {
        self.entries.retain(|pid, _| alive(*pid));
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Parses the probe process output: a JSON object `{"<pid>": hwnd | null}`.
/// `None` if the output is not exactly such an object (empty, truncated,
/// other values).
pub fn parse_probe_output(out: &str) -> Option<HashMap<u32, Option<WindowId>>> {
    let v: serde_json::Value = serde_json::from_str(out.trim()).ok()?;
    let mut map = HashMap::new();
    for (k, v) in v.as_object()? {
        let pid: u32 = k.parse().ok()?;
        let hwnd = match v {
            serde_json::Value::Null => None,
            serde_json::Value::Number(n) => Some(WindowId::try_from(n.as_i64()?).ok()?),
            _ => return None,
        };
        map.insert(pid, hwnd);
    }
    Some(map)
}

/// Formats probe results as [`parse_probe_output`] reads them.
pub fn format_probe_output(results: &BTreeMap<u32, Option<WindowId>>) -> String {
    let obj: serde_json::Map<String, serde_json::Value> = results
        .iter()
        .map(|(pid, h)| {
            (
                pid.to_string(),
                h.map_or(serde_json::Value::Null, |h| (h as i64).into()),
            )
        })
        .collect();
    serde_json::Value::Object(obj).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn map<K: Clone + Eq + std::hash::Hash, V: Clone>(v: &[(K, V)]) -> HashMap<K, V> {
        v.iter().cloned().collect()
    }

    fn linked(v: &[(&str, WindowId)]) -> BTreeMap<String, WindowId> {
        v.iter().map(|(p, h)| (p.to_string(), *h)).collect()
    }

    #[test]
    fn project_without_window_is_attached() {
        let plan = plan_attachments(
            &ids(&["a", "b"]),
            &map(&[("a".to_string(), 10), ("b".to_string(), 20)]),
            &map(&[(10, 100), (20, 200)]),
            &linked(&[]),
        );
        assert_eq!(
            plan.attach,
            vec![("a".to_string(), 100), ("b".to_string(), 200)]
        );
        assert!(plan.shared.is_empty());
    }

    #[test]
    fn linked_project_is_left_alone() {
        // `a` was linked by the user to window 999; its session is in 100.
        let plan = plan_attachments(
            &ids(&["a"]),
            &map(&[("a".to_string(), 10)]),
            &map(&[(10, 100)]),
            &linked(&[("a", 999)]),
        );
        assert_eq!(plan, AttachPlan::default());
    }

    #[test]
    fn linked_window_is_not_reassigned() {
        // Window 100 is linked to `a` (launched by the app); `b` has a tab
        // in it.
        let plan = plan_attachments(
            &ids(&["b", "a"]),
            &map(&[("a".to_string(), 10), ("b".to_string(), 20)]),
            &map(&[(10, 100), (20, 100)]),
            &linked(&[("a", 100)]),
        );
        assert!(plan.attach.is_empty());
        assert_eq!(plan.shared.get("b").map(String::as_str), Some("a"));
    }

    #[test]
    fn first_in_list_wins_a_free_shared_window() {
        let plan = plan_attachments(
            &ids(&["hivetex", "hmr"]),
            &map(&[("hmr".to_string(), 20), ("hivetex".to_string(), 10)]),
            &map(&[(10, 100), (20, 100)]),
            &linked(&[]),
        );
        assert_eq!(plan.attach, vec![("hivetex".to_string(), 100)]);
        assert_eq!(plan.shared.get("hmr").map(String::as_str), Some("hivetex"));
    }

    #[test]
    fn unknown_host_or_missing_session_does_nothing() {
        let plan = plan_attachments(
            &ids(&["a", "b", "c"]),
            // `b` has a session in VS Code (no host); `c` has no session.
            &map(&[("a".to_string(), 10), ("b".to_string(), 20)]),
            &map(&[(10, 100)]),
            &linked(&[]),
        );
        assert_eq!(plan.attach, vec![("a".to_string(), 100)]);
        assert!(plan.shared.is_empty());
    }

    #[test]
    fn cache_probes_unknown_and_recycled_pids() {
        let mut c = ProbeCache::default();
        assert_eq!(c.lookup(10, Some(1), 0), Lookup::Probe);
        c.record(10, Some(1), ProbeOutcome::Window(100), 0);
        assert_eq!(c.lookup(10, Some(1), 5), Lookup::Known(Some(100)));
        // Same pid, other process.
        assert_eq!(c.lookup(10, Some(2), 5), Lookup::Probe);
    }

    #[test]
    fn cache_no_window_is_final() {
        let mut c = ProbeCache::default();
        c.record(10, Some(1), ProbeOutcome::NoWindow, 0);
        assert_eq!(
            c.lookup(10, Some(1), 10 * PROBE_RETRY_MS),
            Lookup::Known(None)
        );
    }

    #[test]
    fn cache_retries_failures_after_the_delay() {
        let mut c = ProbeCache::default();
        c.record(10, None, ProbeOutcome::Failed, 1_000);
        assert_eq!(
            c.lookup(10, None, 1_000 + PROBE_RETRY_MS - 1),
            Lookup::Known(None)
        );
        assert_eq!(c.lookup(10, None, 1_000 + PROBE_RETRY_MS), Lookup::Probe);
    }

    #[test]
    fn cache_reprobes_windows_after_the_delay() {
        // A shared tab can be moved to another window.
        let mut c = ProbeCache::default();
        c.record(10, Some(1), ProbeOutcome::Window(100), 0);
        assert_eq!(c.lookup(10, Some(1), PROBE_RETRY_MS), Lookup::Probe);
    }

    #[test]
    fn cache_forgets_dead_pids() {
        let mut c = ProbeCache::default();
        c.record(10, None, ProbeOutcome::NoWindow, 0);
        c.record(20, None, ProbeOutcome::NoWindow, 0);
        c.retain_pids(|p| p == 20);
        assert_eq!(c.len(), 1);
        assert_eq!(c.lookup(10, None, 0), Lookup::Probe);
    }

    #[test]
    fn probe_output_round_trip() {
        let r: BTreeMap<u32, Option<WindowId>> = [(17980, Some(0x6D1136)), (35900, None)].into();
        let parsed = parse_probe_output(&format_probe_output(&r)).unwrap();
        assert_eq!(parsed.get(&17980), Some(&Some(0x6D1136)));
        assert_eq!(parsed.get(&35900), Some(&None));
    }

    #[test]
    fn probe_output_rejects_garbage() {
        assert_eq!(parse_probe_output("{}"), Some(HashMap::new()));
        assert!(parse_probe_output("").is_none());
        assert!(parse_probe_output(r#"{"17980": 12"#).is_none());
        assert!(parse_probe_output(r#"{"x": 1}"#).is_none());
        assert!(parse_probe_output(r#"{"1": "a"}"#).is_none());
        assert!(parse_probe_output("[1]").is_none());
    }
}
