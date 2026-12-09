//! Read-only, tolerant readers for Claude Code's internal files.
//!
//! These files are not a public API (see `docs/spikes.md`): every reader
//! ignores unknown fields, treats missing fields as "unknown" and skips
//! entries it cannot understand instead of failing.

use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::registry::normalize_path;

/// Activity reported by Claude itself in `sessions/<pid>.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveStatus {
    Busy,
    Idle,
    Other(String),
}

/// One entry of `<configDir>/sessions/<pid>.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveSession {
    pub pid: u32,
    pub session_id: String,
    pub cwd: PathBuf,
    /// Process creation time as a FILETIME (100 ns since 1601, UTC).
    pub proc_start: Option<u64>,
    /// `kind` field; interactive sessions report `interactive`.
    pub kind: Option<String>,
    pub status: Option<LiveStatus>,
    /// Last status update, ms since the Unix epoch.
    pub status_updated_at: Option<u64>,
}

impl LiveSession {
    /// Sessions without a `kind` are assumed interactive (older versions).
    pub fn is_interactive(&self) -> bool {
        self.kind.as_deref().is_none_or(|k| k == "interactive")
    }
}

fn as_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Parses the content of one `sessions/<pid>.json`. `None` if the required
/// fields (`pid`, `sessionId`, `cwd`) are missing or malformed.
pub fn parse_live_session(json: &str) -> Option<LiveSession> {
    let v: Value = serde_json::from_str(json).ok()?;
    let pid = u32::try_from(as_u64(v.get("pid")?)?).ok()?;
    let session_id = v.get("sessionId")?.as_str()?.to_string();
    let cwd = PathBuf::from(v.get("cwd")?.as_str()?);
    if session_id.is_empty() {
        return None;
    }
    let status = v.get("status").and_then(Value::as_str).map(|s| match s {
        "busy" => LiveStatus::Busy,
        "idle" => LiveStatus::Idle,
        other => LiveStatus::Other(other.to_string()),
    });
    let status_updated_at = v
        .get("statusUpdatedAt")
        .or_else(|| v.get("updatedAt"))
        .and_then(as_u64);
    Some(LiveSession {
        pid,
        session_id,
        cwd,
        proc_start: v.get("procStart").and_then(as_u64),
        kind: v.get("kind").and_then(Value::as_str).map(str::to_string),
        status,
        status_updated_at,
    })
}

/// Reads every parsable `*.json` in `<config_dir>/sessions`. Unreadable or
/// unknown files are skipped.
pub fn read_live_sessions(config_dir: &Path) -> Vec<LiveSession> {
    let Ok(entries) = fs::read_dir(config_dir.join("sessions")) else {
        return Vec::new();
    };
    let mut out: Vec<LiveSession> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| fs::read_to_string(&p).ok())
        .filter_map(|s| parse_live_session(&s))
        .collect();
    out.sort_by_key(|s| s.pid);
    out
}

/// Reports the creation time (FILETIME) of a running process, if any.
/// Implemented with Win32 in `csm-win`; mocked in tests.
pub trait ProcessProbe {
    fn creation_time(&self, pid: u32) -> Option<u64>;
}

/// True if the process of `session` is alive and is the same process that
/// wrote the file (creation time matches, ruling out recycled PIDs).
pub fn is_alive(session: &LiveSession, probe: &dyn ProcessProbe) -> bool {
    match (probe.creation_time(session.pid), session.proc_start) {
        (Some(actual), Some(expected)) => actual == expected,
        // No procStart recorded: trust the PID alone.
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// Live interactive sessions whose process is still running.
pub fn alive_sessions(sessions: Vec<LiveSession>, probe: &dyn ProcessProbe) -> Vec<LiveSession> {
    sessions
        .into_iter()
        .filter(|s| s.is_interactive() && is_alive(s, probe))
        .collect()
}

// ---------------------------------------------------------------------------
// Conversation history (`<configDir>/projects/<encoded>/<sessionId>.jsonl`)
// ---------------------------------------------------------------------------

/// Max lines inspected at the start of a transcript to find its `cwd`.
const CWD_SCAN_LINES: usize = 64;

/// Finds the working directory recorded in a transcript: the first record
/// carrying a `cwd` string within the first lines.
pub fn transcript_cwd(path: &Path) -> Option<PathBuf> {
    let file = fs::File::open(path).ok()?;
    BufReader::new(file)
        .lines()
        .take(CWD_SCAN_LINES)
        .map_while(Result::ok)
        .filter(|l| l.contains("\"cwd\""))
        .find_map(|l| {
            serde_json::from_str::<Value>(&l)
                .ok()?
                .get("cwd")?
                .as_str()
                .map(PathBuf::from)
        })
}

/// Main transcripts (`*.jsonl` directly inside each project folder). Nested
/// files, such as sub-agent transcripts, are ignored.
fn transcript_files(config_dir: &Path) -> Vec<(PathBuf, SystemTime)> {
    let Ok(dirs) = fs::read_dir(config_dir.join("projects")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dir in dirs
        .flatten()
        .filter(|d| d.file_type().is_ok_and(|t| t.is_dir()))
    {
        let Ok(files) = fs::read_dir(dir.path()) else {
            continue;
        };
        for f in files.flatten() {
            let p = f.path();
            if p.extension().is_some_and(|x| x == "jsonl") {
                if let Ok(m) = f.metadata().and_then(|m| m.modified()) {
                    out.push((p, m));
                }
            }
        }
    }
    out
}

/// Locates the transcript of `session_id` in any project folder.
pub fn find_transcript(config_dir: &Path, session_id: &str) -> Option<PathBuf> {
    let name = format!("{session_id}.jsonl");
    let dirs = fs::read_dir(config_dir.join("projects")).ok()?;
    dirs.flatten()
        .map(|d| d.path().join(&name))
        .find(|p| p.is_file())
}

/// One folder Claude was used in, aggregated over its transcripts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub cwd: PathBuf,
    pub session_count: usize,
    pub last_used: SystemTime,
    /// Most recently modified conversation in this folder.
    pub latest_session_id: String,
    pub latest_transcript: PathBuf,
}

/// Index of a profile's conversation history, caching each transcript's
/// `cwd` by modification time so re-scans only read new or changed files.
#[derive(Debug, Default)]
pub struct HistoryIndex {
    cache: HashMap<PathBuf, (SystemTime, Option<PathBuf>)>,
}

impl HistoryIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Scans `<config_dir>/projects` and returns folders sorted by most
    /// recent use. Folders that no longer exist on disk are excluded.
    pub fn scan(&mut self, config_dir: &Path) -> Vec<HistoryEntry> {
        let files = transcript_files(config_dir);
        let mut groups: HashMap<String, HistoryEntry> = HashMap::new();
        let mut seen = std::collections::HashSet::new();
        for (path, mtime) in files {
            seen.insert(path.clone());
            let cwd = match self.cache.get(&path) {
                Some((cached_m, cwd)) if *cached_m == mtime => cwd.clone(),
                _ => {
                    let cwd = transcript_cwd(&path);
                    self.cache.insert(path.clone(), (mtime, cwd.clone()));
                    cwd
                }
            };
            let Some(cwd) = cwd else { continue };
            let Some(session_id) = path.file_stem().map(|s| s.to_string_lossy().into_owned())
            else {
                continue;
            };
            let key = normalize_path(&cwd);
            groups
                .entry(key)
                .and_modify(|e| {
                    e.session_count += 1;
                    if mtime > e.last_used {
                        e.last_used = mtime;
                        e.latest_session_id = session_id.clone();
                        e.latest_transcript = path.clone();
                    }
                })
                .or_insert_with(|| HistoryEntry {
                    cwd: cwd.clone(),
                    session_count: 1,
                    last_used: mtime,
                    latest_session_id: session_id.clone(),
                    latest_transcript: path.clone(),
                });
        }
        self.cache.retain(|p, _| seen.contains(p));
        let mut out: Vec<_> = groups.into_values().filter(|e| e.cwd.is_dir()).collect();
        out.sort_by_key(|e| std::cmp::Reverse(e.last_used));
        out
    }

    /// History entry for one folder, if any.
    pub fn entry_for(&mut self, config_dir: &Path, cwd: &Path) -> Option<HistoryEntry> {
        let key = normalize_path(cwd);
        self.scan(config_dir)
            .into_iter()
            .find(|e| normalize_path(&e.cwd) == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn fixture(name: &str) -> String {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/sessions")
            .join(name);
        fs::read_to_string(p).unwrap()
    }

    #[test]
    fn parses_full_session_file() {
        let s = parse_live_session(&fixture("46668.json")).unwrap();
        assert_eq!(s.pid, 46668);
        assert_eq!(s.session_id, "32ea21e1-ccba-41e7-861f-8366ee344644");
        assert_eq!(s.cwd, PathBuf::from(r"D:\Work\demo"));
        assert_eq!(s.proc_start, Some(134412722401712202));
        assert_eq!(s.status, Some(LiveStatus::Idle));
        assert_eq!(s.status_updated_at, Some(1796799021207));
        assert!(s.is_interactive());
    }

    #[test]
    fn parses_busy_and_minimal_files() {
        let s = parse_live_session(&fixture("17980.json")).unwrap();
        assert_eq!(s.status, Some(LiveStatus::Busy));
        let m = parse_live_session(&fixture("minimal.json")).unwrap();
        assert_eq!(m.pid, 21920);
        assert_eq!(m.proc_start, None);
        assert_eq!(m.status, None);
        assert!(m.is_interactive());
    }

    #[test]
    fn rejects_corrupt_or_incomplete_files() {
        assert!(parse_live_session(&fixture("corrupt.json")).is_none());
        assert!(parse_live_session(r#"{"pid":1,"cwd":"x"}"#).is_none());
        assert!(parse_live_session(r#"{"pid":-1,"sessionId":"a","cwd":"x"}"#).is_none());
        assert!(parse_live_session(r#"{"pid":1,"sessionId":"","cwd":"x"}"#).is_none());
        let other = parse_live_session(
            r#"{"pid":1,"sessionId":"a","cwd":"x","status":"thinking","kind":"sdk"}"#,
        )
        .unwrap();
        assert_eq!(other.status, Some(LiveStatus::Other("thinking".into())));
        assert!(!other.is_interactive());
    }

    #[test]
    fn reads_directory_skipping_bad_files() {
        let d = tempfile::tempdir().unwrap();
        let s = d.path().join("sessions");
        fs::create_dir_all(&s).unwrap();
        fs::write(s.join("46668.json"), fixture("46668.json")).unwrap();
        fs::write(s.join("bad.json"), "{").unwrap();
        fs::write(s.join("46668.abc.key"), "x").unwrap();
        let all = read_live_sessions(d.path());
        assert_eq!(all.len(), 1);
        assert!(read_live_sessions(&d.path().join("missing")).is_empty());
    }

    struct Probe(Vec<(u32, u64)>);
    impl ProcessProbe for Probe {
        fn creation_time(&self, pid: u32) -> Option<u64> {
            self.0.iter().find(|(p, _)| *p == pid).map(|(_, t)| *t)
        }
    }

    #[test]
    fn liveness_requires_matching_creation_time() {
        let s = parse_live_session(&fixture("46668.json")).unwrap();
        assert!(is_alive(&s, &Probe(vec![(46668, 134412722401712202)])));
        // Recycled PID.
        assert!(!is_alive(&s, &Probe(vec![(46668, 1)])));
        // Process gone (leftover file after a crash).
        assert!(!is_alive(&s, &Probe(vec![])));
        let m = parse_live_session(&fixture("minimal.json")).unwrap();
        assert!(is_alive(&m, &Probe(vec![(21920, 5)])));
        let alive = alive_sessions(vec![s, m], &Probe(vec![(21920, 5)]));
        assert_eq!(alive.len(), 1);
        assert_eq!(alive[0].pid, 21920);
    }

    fn write_transcript(dir: &Path, folder: &str, id: &str, cwd: &Path, age_secs: u64) -> PathBuf {
        let d = dir.join("projects").join(folder);
        fs::create_dir_all(&d).unwrap();
        let p = d.join(format!("{id}.jsonl"));
        let cwd_json = serde_json::to_string(&cwd.to_string_lossy()).unwrap();
        let body = format!(
            "{{\"type\":\"summary\",\"leafUuid\":\"x\"}}\n{{\"type\":\"permission-mode\"}}\n{{\"type\":\"user\",\"cwd\":{cwd_json},\"sessionId\":\"{id}\"}}\n"
        );
        fs::write(&p, body).unwrap();
        let t = SystemTime::now() - Duration::from_secs(age_secs);
        fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(t)
            .unwrap();
        p
    }

    #[test]
    fn history_groups_by_cwd_sorted_and_excludes_missing_folders() {
        let cfg = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let a = work.path().join("alpha");
        let b = work.path().join("beta");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let gone = work.path().join("gone");

        write_transcript(cfg.path(), "enc-alpha", "a-old", &a, 500);
        let newest_a = write_transcript(cfg.path(), "enc-alpha", "a-new", &a, 100);
        write_transcript(cfg.path(), "enc-beta", "b-1", &b, 50);
        write_transcript(cfg.path(), "enc-gone", "g-1", &gone, 10);
        // Sub-agent transcript must be ignored.
        let sub = cfg.path().join("projects/enc-alpha/a-new/subagents");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("agent.jsonl"), "{\"cwd\":\"C:\\\\elsewhere\"}\n").unwrap();
        // A transcript without cwd is skipped.
        fs::write(cfg.path().join("projects/enc-beta/empty.jsonl"), "{}\n").unwrap();

        let mut idx = HistoryIndex::new();
        let h = idx.scan(cfg.path());
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].cwd, b);
        assert_eq!(h[1].cwd, a);
        assert_eq!(h[1].session_count, 2);
        assert_eq!(h[1].latest_session_id, "a-new");
        assert_eq!(h[1].latest_transcript, newest_a);

        let e = idx.entry_for(cfg.path(), &a).unwrap();
        assert_eq!(e.latest_session_id, "a-new");
        assert!(idx.entry_for(cfg.path(), &gone).is_none());
    }

    #[test]
    fn history_cache_is_refreshed_when_files_change() {
        let cfg = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let a = work.path().join("alpha");
        fs::create_dir_all(&a).unwrap();
        let p = write_transcript(cfg.path(), "enc", "s1", &a, 100);
        let mut idx = HistoryIndex::new();
        assert_eq!(idx.scan(cfg.path()).len(), 1);
        fs::remove_file(&p).unwrap();
        assert!(idx.scan(cfg.path()).is_empty());
        assert!(idx.cache.is_empty());
    }

    #[test]
    fn finds_transcript_by_session_id() {
        let cfg = tempfile::tempdir().unwrap();
        let p = write_transcript(cfg.path(), "enc", "abc", Path::new(r"D:\x"), 1);
        assert_eq!(find_transcript(cfg.path(), "abc"), Some(p));
        assert_eq!(find_transcript(cfg.path(), "zzz"), None);
    }
}
