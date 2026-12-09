//! End-to-end tests of the `csm-hook` binary.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn fixture(name: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/hooks")
        .join(name);
    std::fs::read(p).unwrap()
}

/// Runs the hook with `payload` on stdin. Returns (exit code, stdout).
fn run(env: &[(&str, &Path)], payload: &[u8]) -> (i32, Vec<u8>) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_csm-hook"));
    cmd.env_remove("CSM_PROJECT_ID")
        .env_remove("CSM_STATE_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    child.stdin.take().unwrap().write_all(payload).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap(), out.stdout)
}

fn state(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

#[test]
fn writes_state_silently_and_exits_zero() {
    let d = tempfile::tempdir().unwrap();
    let id = Path::new("01JPROJECT");
    let (code, stdout) = run(
        &[("CSM_PROJECT_ID", id), ("CSM_STATE_DIR", d.path())],
        &fixture("session_start_startup.json"),
    );
    assert_eq!(code, 0);
    assert!(stdout.is_empty(), "hook must not write to stdout");
    let s: serde_json::Value =
        serde_json::from_slice(&std::fs::read(state(d.path(), "01JPROJECT")).unwrap()).unwrap();
    assert_eq!(s["sessionId"], "ba8a7ab1-2b44-4711-9aa3-c6c00bb6805d");
    assert_eq!(s["status"], "waiting");

    // /clear: SessionEnd(clear) keeps the file, SessionStart(clear) switches id.
    run(
        &[("CSM_PROJECT_ID", id), ("CSM_STATE_DIR", d.path())],
        &fixture("session_end_clear.json"),
    );
    let s: serde_json::Value =
        serde_json::from_slice(&std::fs::read(state(d.path(), "01JPROJECT")).unwrap()).unwrap();
    assert_eq!(s["sessionId"], "ba8a7ab1-2b44-4711-9aa3-c6c00bb6805d");
    run(
        &[("CSM_PROJECT_ID", id), ("CSM_STATE_DIR", d.path())],
        &fixture("session_start_clear.json"),
    );
    let s: serde_json::Value =
        serde_json::from_slice(&std::fs::read(state(d.path(), "01JPROJECT")).unwrap()).unwrap();
    assert_eq!(s["sessionId"], "32ea21e1-ccba-41e7-861f-8366ee344644");
}

#[test]
fn without_project_variable_nothing_is_written() {
    let d = tempfile::tempdir().unwrap();
    let (code, stdout) = run(&[("CSM_STATE_DIR", d.path())], &fixture("stop.json"));
    assert_eq!(code, 0);
    assert!(stdout.is_empty());
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}

#[test]
fn unsafe_project_id_and_garbage_input_are_ignored() {
    let d = tempfile::tempdir().unwrap();
    let (code, _) = run(
        &[
            ("CSM_PROJECT_ID", Path::new("..\\x")),
            ("CSM_STATE_DIR", d.path()),
        ],
        &fixture("stop.json"),
    );
    assert_eq!(code, 0);
    let (code, _) = run(
        &[
            ("CSM_PROJECT_ID", Path::new("ok")),
            ("CSM_STATE_DIR", d.path()),
        ],
        b"not json at all",
    );
    assert_eq!(code, 0);
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}
