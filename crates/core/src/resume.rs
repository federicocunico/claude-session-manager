//! Choosing which conversation Claude resumes for a project.

use std::path::{Path, PathBuf};

use crate::claude_files::find_transcript;
use crate::model::ResumeStrategy;

/// Where a resume candidate came from (shown in the UI and logs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateSource {
    /// Recorded by `csm-hook` in a session started by the app.
    Hook,
    /// Last session seen running in the project folder.
    LastSeen,
    /// Most recent conversation in the profile history for the folder.
    History,
}

/// How Claude is to be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeDecision {
    Resume {
        session_id: String,
        source: CandidateSource,
    },
    Continue,
    New,
}

/// Candidates known for a project, in priority order.
#[derive(Debug, Clone, Default)]
pub struct ResumeCandidates {
    /// Session id and transcript path recorded by the hook.
    pub hook: Option<(String, Option<PathBuf>)>,
    pub last_seen: Option<String>,
    pub history_latest: Option<String>,
}

/// Decides the resume arguments.
///
/// * `Last`: first candidate whose transcript still exists (hook → last seen →
///   history), otherwise `--continue`.
/// * `Continue` / `New`: as named.
/// * `force_new` ("start a new instance") always starts a new conversation.
pub fn resolve(
    strategy: ResumeStrategy,
    force_new: bool,
    candidates: &ResumeCandidates,
    transcript_exists: &dyn Fn(&str, Option<&Path>) -> bool,
) -> ResumeDecision {
    if force_new {
        return ResumeDecision::New;
    }
    match strategy {
        ResumeStrategy::New => ResumeDecision::New,
        ResumeStrategy::Continue => ResumeDecision::Continue,
        ResumeStrategy::Last => {
            let ordered = [
                candidates
                    .hook
                    .as_ref()
                    .map(|(id, p)| (id.as_str(), p.as_deref(), CandidateSource::Hook)),
                candidates
                    .last_seen
                    .as_deref()
                    .map(|id| (id, None, CandidateSource::LastSeen)),
                candidates
                    .history_latest
                    .as_deref()
                    .map(|id| (id, None, CandidateSource::History)),
            ];
            ordered
                .into_iter()
                .flatten()
                .find(|(id, path, _)| !id.is_empty() && transcript_exists(id, *path))
                .map(|(id, _, source)| ResumeDecision::Resume {
                    session_id: id.to_string(),
                    source,
                })
                .unwrap_or(ResumeDecision::Continue)
        }
    }
}

/// Transcript check against the filesystem: the recorded path if it exists,
/// otherwise a lookup by id under `<config_dir>/projects`.
pub fn fs_transcript_exists(config_dir: &Path) -> impl Fn(&str, Option<&Path>) -> bool + '_ {
    move |id, path| path.is_some_and(Path::is_file) || find_transcript(config_dir, id).is_some()
}

impl ResumeDecision {
    /// Claude command-line arguments for this decision.
    pub fn claude_args(&self) -> Vec<String> {
        match self {
            ResumeDecision::Resume { session_id, .. } => {
                vec!["--resume".into(), session_id.clone()]
            }
            ResumeDecision::Continue => vec!["--continue".into()],
            ResumeDecision::New => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn exists_only(ids: &'static [&'static str]) -> impl Fn(&str, Option<&Path>) -> bool {
        move |id, _| ids.contains(&id)
    }

    fn all() -> ResumeCandidates {
        ResumeCandidates {
            hook: Some(("hook-id".into(), None)),
            last_seen: Some("seen-id".into()),
            history_latest: Some("hist-id".into()),
        }
    }

    #[test]
    fn hook_candidate_wins_when_transcript_exists() {
        let d = resolve(
            ResumeStrategy::Last,
            false,
            &all(),
            &exists_only(&["hook-id", "seen-id"]),
        );
        assert_eq!(
            d,
            ResumeDecision::Resume {
                session_id: "hook-id".into(),
                source: CandidateSource::Hook
            }
        );
        assert_eq!(d.claude_args(), ["--resume", "hook-id"]);
    }

    #[test]
    fn deleted_hook_transcript_falls_back_to_last_seen_then_history() {
        let d = resolve(
            ResumeStrategy::Last,
            false,
            &all(),
            &exists_only(&["seen-id", "hist-id"]),
        );
        assert!(matches!(
            d,
            ResumeDecision::Resume {
                source: CandidateSource::LastSeen,
                ..
            }
        ));
        let d = resolve(
            ResumeStrategy::Last,
            false,
            &all(),
            &exists_only(&["hist-id"]),
        );
        assert!(matches!(
            d,
            ResumeDecision::Resume {
                source: CandidateSource::History,
                ..
            }
        ));
    }

    #[test]
    fn nothing_valid_means_continue() {
        let d = resolve(ResumeStrategy::Last, false, &all(), &exists_only(&[]));
        assert_eq!(d, ResumeDecision::Continue);
        assert_eq!(d.claude_args(), ["--continue"]);
        let d = resolve(
            ResumeStrategy::Last,
            false,
            &ResumeCandidates::default(),
            &exists_only(&[]),
        );
        assert_eq!(d, ResumeDecision::Continue);
    }

    #[test]
    fn explicit_strategies_and_force_new() {
        let yes = |_: &str, _: Option<&Path>| true;
        assert_eq!(
            resolve(ResumeStrategy::Continue, false, &all(), &yes),
            ResumeDecision::Continue
        );
        assert_eq!(
            resolve(ResumeStrategy::New, false, &all(), &yes),
            ResumeDecision::New
        );
        assert_eq!(
            resolve(ResumeStrategy::Last, true, &all(), &yes),
            ResumeDecision::New
        );
        assert!(ResumeDecision::New.claude_args().is_empty());
    }

    #[test]
    fn filesystem_check_uses_recorded_path_or_lookup() {
        let cfg = tempfile::tempdir().unwrap();
        let dir = cfg.path().join("projects").join("enc");
        fs::create_dir_all(&dir).unwrap();
        let t = dir.join("found.jsonl");
        fs::write(&t, "{}").unwrap();
        let check = fs_transcript_exists(cfg.path());
        assert!(check("found", None));
        assert!(check("whatever", Some(&t)));
        assert!(!check("missing", Some(&dir.join("missing.jsonl"))));

        let c = ResumeCandidates {
            hook: Some(("deleted".into(), Some(dir.join("deleted.jsonl")))),
            last_seen: None,
            history_latest: Some("found".into()),
        };
        assert_eq!(
            resolve(ResumeStrategy::Last, false, &c, &check),
            ResumeDecision::Resume {
                session_id: "found".into(),
                source: CandidateSource::History
            }
        );
    }
}
