//! Finding the Windows Terminal window that hosts a process's console.
//!
//! Every Windows Terminal tab has a pseudo console window (class
//! `PseudoConsoleWindow`) owned by the terminal window that shows it.
//! Attaching to a process's console gives that pseudo console window, and
//! its owner is the terminal window. Only console metadata is read: nothing
//! is written to the console and no input is sent.
//!
//! Attaching changes the console of the whole calling process, and a console
//! closed while attached would terminate it. So the attach runs only in a
//! short-lived child process (`csm.exe --console-host <pid>…`, see
//! [`run_probe`]) that the app starts with [`probe_console_hosts`].

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use csm_core::attach::{format_probe_output, parse_probe_output};
use windows::Win32::System::Console::{
    AttachConsole, FreeConsole, GetConsoleWindow, GetStdHandle, SetConsoleCtrlHandler,
    SetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetWindow, GA_ROOTOWNER, GW_OWNER};

use crate::window::{class_name, is_window, Hwnd, WT_WINDOW_CLASS};

/// Command-line switch of the probe mode.
pub const PROBE_ARG: &str = "--console-host";

/// `CreateProcess` flag: the child gets no console at all.
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// True if `h` is a live Windows Terminal window.
pub fn is_terminal_window(h: Hwnd) -> bool {
    h != 0 && is_window(h) && class_name(h) == WT_WINDOW_CLASS
}

/// The Windows Terminal window hosting the console of `pid`, if any.
///
/// Attaches the calling process to that console for a moment: call it only
/// from the probe process.
pub fn console_host_window(pid: u32) -> Option<Hwnd> {
    unsafe {
        let _ = FreeConsole();
        AttachConsole(pid).ok()?;
        let console = GetConsoleWindow();
        let mut host = None;
        if !console.is_invalid() {
            let owner = GetWindow(console, GW_OWNER)
                .ok()
                .filter(|h| !h.is_invalid())
                .unwrap_or_else(|| GetAncestor(console, GA_ROOTOWNER));
            let h = owner.0 as Hwnd;
            if owner != console && is_terminal_window(h) {
                host = Some(h);
            }
        }
        let _ = FreeConsole();
        host
    }
}

/// Body of the probe process: probes each pid and returns the JSON to print.
/// Keeps the standard handles it was started with, so the output reaches
/// the parent even though attaching changes the console.
pub fn run_probe(pids: &[u32]) -> String {
    let saved = unsafe {
        [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|k| (k, GetStdHandle(k)))
    };
    // Ignore Ctrl+C / Ctrl+Break of the consoles we attach to.
    unsafe {
        let _ = SetConsoleCtrlHandler(None, true);
    }
    let results: BTreeMap<u32, Option<Hwnd>> = pids
        .iter()
        .map(|&pid| (pid, console_host_window(pid)))
        .collect();
    unsafe {
        for (k, h) in saved {
            if let Ok(h) = h {
                let _ = SetStdHandle(k, h);
            }
        }
    }
    format_probe_output(&results)
}

/// Starts `exe --console-host <pids>` without a console and reads its
/// answer. Gives up after `timeout` (the child is killed). `None` if the
/// probe could not run or answered something unreadable. Returned windows
/// are checked again here: a window that is gone or not a terminal is
/// left out of the map, as if the probe had not answered for that pid.
pub fn probe_console_hosts(
    exe: &Path,
    pids: &[u32],
    timeout: Duration,
) -> Option<HashMap<u32, Option<Hwnd>>> {
    if pids.is_empty() {
        return Some(HashMap::new());
    }
    let mut child = Command::new(exe)
        .arg(PROBE_ARG)
        .args(pids.iter().map(u32::to_string))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .map_err(|e| log::warn!("console probe: {e}"))
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        let _ = tx.send(s);
    });
    let out = rx.recv_timeout(timeout);
    if out.is_err() {
        log::warn!("console probe: no answer within {timeout:?}");
        let _ = child.kill();
    }
    let _ = child.wait();
    let parsed = parse_probe_output(&out.ok()?);
    if parsed.is_none() {
        log::warn!("console probe: unreadable output");
    }
    let mut map = parsed?;
    map.retain(|_, h| h.is_none_or(is_terminal_window));
    Some(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_handle_is_not_a_terminal_window() {
        assert!(!is_terminal_window(0));
    }

    #[test]
    #[ignore = "needs open Claude sessions; run manually with --nocapture"]
    fn prints_hosts_of_open_sessions() {
        let home = std::env::var("USERPROFILE").unwrap();
        let mut pids = Vec::new();
        for dir in [".claude-personal", ".claude", ".claude-work"] {
            let Ok(rd) = std::fs::read_dir(Path::new(&home).join(dir).join("sessions")) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "json") {
                    if let Some(pid) = p.file_stem().and_then(|s| s.to_str()?.parse().ok()) {
                        pids.push(pid);
                    }
                }
            }
        }
        // In-process here on purpose: this is a manual diagnostic.
        println!("{}", run_probe(&pids));
        for pid in pids {
            if let Some(h) = console_host_window(pid) {
                eprintln!("{pid}: {h:X} '{}'", crate::window::title(h));
            } else {
                eprintln!("{pid}: none");
            }
        }
    }
}
