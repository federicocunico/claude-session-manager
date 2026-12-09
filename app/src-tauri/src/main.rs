// Prevents an additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::Write;

fn main() {
    // Probe mode (see `csm_win::console`): answer and exit before Tauri
    // starts, so no single-instance check, tray or WebView.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(csm_win::console::PROBE_ARG) {
        let pids: Vec<u32> = args[1..].iter().filter_map(|a| a.parse().ok()).collect();
        let out = csm_win::console::run_probe(&pids);
        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(out.as_bytes());
        let _ = stdout.flush();
        return;
    }
    csm_app::run()
}
