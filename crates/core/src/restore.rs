//! Sequential bulk launch ("Avvia tutti" and the restore after login).

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::model::Project;

/// Side effects of a bulk launch, injected so the sequencing logic can be
/// tested without Windows.
pub trait Launcher {
    /// True if the project's session is already open.
    fn is_running(&self, project: &Project) -> bool;
    /// Opens the session (launch, wait for the window, apply placement).
    fn launch(&self, project: &Project) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "reason")]
pub enum ItemOutcome {
    Restored,
    AlreadyRunning,
    Failed(String),
}

/// Progress event, emitted before (`outcome: None`) and after each project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub index: usize,
    pub total: usize,
    pub project_id: String,
    pub title: String,
    pub outcome: Option<ItemOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedItem {
    pub project_id: String,
    pub title: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub restored: usize,
    pub already_running: usize,
    pub failed: Vec<FailedItem>,
    /// Projects not processed because the run was cancelled.
    pub skipped: usize,
    pub cancelled: bool,
}

/// Launches `projects` one at a time, in order. A failure does not stop the
/// run; cancelling stops before the next project and keeps the sessions
/// already opened.
pub fn run(
    projects: &[Project],
    launcher: &dyn Launcher,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(&Progress),
) -> Summary {
    let total = projects.len();
    let mut s = Summary::default();
    for (index, p) in projects.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            s.cancelled = true;
            s.skipped = total - index;
            break;
        }
        let mut progress = Progress {
            index,
            total,
            project_id: p.id.clone(),
            title: p.title.clone(),
            outcome: None,
        };
        on_progress(&progress);
        let outcome = if launcher.is_running(p) {
            s.already_running += 1;
            ItemOutcome::AlreadyRunning
        } else {
            match launcher.launch(p) {
                Ok(()) => {
                    s.restored += 1;
                    ItemOutcome::Restored
                }
                Err(reason) => {
                    s.failed.push(FailedItem {
                        project_id: p.id.clone(),
                        title: p.title.clone(),
                        reason: reason.clone(),
                    });
                    ItemOutcome::Failed(reason)
                }
            }
        };
        progress.outcome = Some(outcome);
        on_progress(&progress);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ResumeStrategy;
    use std::cell::RefCell;

    fn p(id: &str) -> Project {
        Project {
            id: id.into(),
            title: format!("T{id}"),
            path: format!(r"D:\{id}").into(),
            enabled: true,
            color: None,
            profile_id: "personal".into(),
            extra_args: vec![],
            resume: ResumeStrategy::Last,
        }
    }

    struct Fake<'a> {
        running: Vec<&'static str>,
        failing: Vec<&'static str>,
        launched: RefCell<Vec<String>>,
        cancel_after: Option<(usize, &'a AtomicBool)>,
    }

    impl Launcher for Fake<'_> {
        fn is_running(&self, project: &Project) -> bool {
            self.running.contains(&project.id.as_str())
        }
        fn launch(&self, project: &Project) -> Result<(), String> {
            self.launched.borrow_mut().push(project.id.clone());
            if let Some((n, flag)) = self.cancel_after {
                if self.launched.borrow().len() == n {
                    flag.store(true, Ordering::SeqCst);
                }
            }
            if self.failing.contains(&project.id.as_str()) {
                Err("cartella inesistente".into())
            } else {
                Ok(())
            }
        }
    }

    fn fake<'a>(running: Vec<&'static str>, failing: Vec<&'static str>) -> Fake<'a> {
        Fake {
            running,
            failing,
            launched: RefCell::new(vec![]),
            cancel_after: None,
        }
    }

    #[test]
    fn launches_in_order_skipping_running_and_continuing_after_failures() {
        let projects: Vec<_> = ["1", "2", "3", "4"].iter().map(|i| p(i)).collect();
        let f = fake(vec!["2"], vec!["3"]);
        let mut events = vec![];
        let s = run(&projects, &f, &AtomicBool::new(false), &mut |e| {
            events.push(e.clone())
        });
        assert_eq!(*f.launched.borrow(), ["1", "3", "4"]);
        assert_eq!(s.restored, 2);
        assert_eq!(s.already_running, 1);
        assert_eq!(
            s.failed,
            vec![FailedItem {
                project_id: "3".into(),
                title: "T3".into(),
                reason: "cartella inesistente".into()
            }]
        );
        assert!(!s.cancelled);
        assert_eq!(events.len(), 8);
        assert_eq!(events[0].outcome, None);
        assert_eq!(events[3].outcome, Some(ItemOutcome::AlreadyRunning));
        assert_eq!(
            events[5].outcome,
            Some(ItemOutcome::Failed("cartella inesistente".into()))
        );
        assert_eq!(events[7].index, 3);
        assert_eq!(events[7].total, 4);
    }

    #[test]
    fn cancel_stops_before_next_project_and_keeps_opened_ones() {
        let projects: Vec<_> = ["1", "2", "3", "4", "5"].iter().map(|i| p(i)).collect();
        let flag = AtomicBool::new(false);
        let mut f = fake(vec![], vec![]);
        f.cancel_after = Some((3, &flag));
        let s = run(&projects, &f, &flag, &mut |_| {});
        assert_eq!(*f.launched.borrow(), ["1", "2", "3"]);
        assert_eq!(s.restored, 3);
        assert!(s.cancelled);
        assert_eq!(s.skipped, 2);
    }

    #[test]
    fn empty_list_is_a_no_op() {
        let s = run(
            &[],
            &fake(vec![], vec![]),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert_eq!(s, Summary::default());
    }

    #[test]
    fn outcome_serializes_for_the_ui() {
        let j = serde_json::to_string(&ItemOutcome::Failed("x".into())).unwrap();
        assert_eq!(j, r#"{"kind":"failed","reason":"x"}"#);
        let j = serde_json::to_string(&ItemOutcome::Restored).unwrap();
        assert_eq!(j, r#"{"kind":"restored"}"#);
    }
}
