//! Process creation and liveness checks.

use std::path::{Path, PathBuf};
use std::process::Command;

use csm_core::claude_files::ProcessProbe;
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("Windows Terminal (wt.exe) non trovato: installalo da Microsoft Store o da https://aka.ms/terminal")]
    TerminalNotFound,
    #[error("avvio di Windows Terminal fallito: {0}")]
    Spawn(#[from] std::io::Error),
}

/// Locates `wt.exe`: first on `PATH`, then in the per-user app execution
/// alias folder.
pub fn find_wt() -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|p| p.join("wt.exe"))
            .find(|p| p.exists())
    });
    on_path.or_else(|| {
        let local = std::env::var_os("LOCALAPPDATA")?;
        let p = Path::new(&local).join(r"Microsoft\WindowsApps\wt.exe");
        p.exists().then_some(p)
    })
}

/// Starts `wt.exe` with `args` without waiting for it. The arguments are
/// quoted by the standard library following the MSVC rules, which is how
/// `wt` parses its command line.
pub fn spawn_wt(args: &[String]) -> Result<(), LaunchError> {
    let wt = find_wt().ok_or(LaunchError::TerminalNotFound)?;
    let child = Command::new(wt).args(args).spawn()?;
    // wt.exe hands the request to the running Terminal and exits; we do not
    // need to wait for it.
    drop(child);
    Ok(())
}

/// Creation time of a process as FILETIME (100 ns ticks since 1601 UTC),
/// or `None` if no such process is running.
pub fn process_creation_time(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut c, mut e, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let r = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u);
        let _ = CloseHandle(h);
        r.ok()?;
        // A process that already exited still has a handle while someone
        // holds it; its exit time is then non-zero.
        if e.dwHighDateTime != 0 || e.dwLowDateTime != 0 {
            return None;
        }
        Some((u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime))
    }
}

/// [`ProcessProbe`] backed by the Win32 process APIs.
#[derive(Debug, Default, Clone, Copy)]
pub struct Win32ProcessProbe;

impl ProcessProbe for Win32ProcessProbe {
    fn creation_time(&self, pid: u32) -> Option<u64> {
        process_creation_time(pid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_process_has_a_creation_time() {
        let t = process_creation_time(std::process::id()).unwrap();
        // After 2020-01-01 (FILETIME 132223104000000000).
        assert!(t > 132_223_104_000_000_000);
        // Stable across calls.
        assert_eq!(process_creation_time(std::process::id()), Some(t));
    }

    #[test]
    fn nonexistent_pid_has_none() {
        // PIDs are multiples of 4; an odd value never exists.
        assert_eq!(process_creation_time(0xFFFF_FFF1), None);
    }

    #[test]
    fn exited_child_is_not_alive() {
        let mut child = Command::new("cmd.exe")
            .args(["/c", "exit"])
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        // Our handle in `child` is still open, but the process has exited.
        assert_eq!(process_creation_time(pid), None);
    }

    #[test]
    #[ignore = "opens a Windows Terminal window; run manually"]
    fn spawns_a_terminal_window() {
        spawn_wt(&[
            "-w".into(),
            "new".into(),
            "new-tab".into(),
            "--title".into(),
            "csm-test".into(),
            "cmd.exe".into(),
            "/c".into(),
            "timeout".into(),
            "3".into(),
        ])
        .unwrap();
    }
}
