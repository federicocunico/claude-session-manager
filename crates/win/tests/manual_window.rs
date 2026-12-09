//! Manual integration tests: they open real Windows Terminal windows.
//! Run with `cargo test -p csm-win --test manual_window -- --ignored --nocapture`.
#![cfg(windows)]

use std::time::Duration;

use csm_core::geometry::{Rect, ShowState};
use csm_win::{dpi, monitors, placement, process, window};

fn open(title: &str) -> window::Hwnd {
    let before = window::terminal_snapshot();
    process::spawn_wt(&[
        "-w".into(),
        "new".into(),
        "new-tab".into(),
        "--title".into(),
        title.into(),
        "--suppressApplicationTitle".into(),
        "cmd.exe".into(),
        "/k".into(),
        "echo csm test window".into(),
    ])
    .unwrap();
    window::wait_for_new_terminal(&before, title, Duration::from_secs(10))
        .expect("window not detected")
}

fn close(h: window::Hwnd) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    unsafe {
        let _ = PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

#[test]
#[ignore = "opens a Windows Terminal window"]
fn placement_round_trip_across_monitors_with_different_dpi() {
    dpi::ensure_per_monitor_v2();
    let mons = monitors::monitors();
    let primary = mons.iter().find(|m| m.primary).unwrap().clone();
    let other = mons
        .iter()
        .find(|m| !m.primary && m.dpi != primary.dpi)
        .or_else(|| mons.iter().find(|m| !m.primary))
        .cloned();
    let h = open("csm-placement-test");
    let offset = (
        primary.work.left - primary.rect.left,
        primary.work.top - primary.rect.top,
    );

    let mut targets: Vec<(String, Rect)> = vec![(
        format!("primary {} dpi", primary.dpi),
        Rect::from_xywh(primary.work.left + 100, primary.work.top + 80, 1500, 900),
    )];
    if let Some(o) = &other {
        targets.push((
            format!("other {} dpi", o.dpi),
            Rect::from_xywh(o.work.left + 40, o.work.top + 30, 900, 600),
        ));
        // And back to the primary: DPI changes in both directions.
        targets.push((
            format!("primary again {} dpi", primary.dpi),
            Rect::from_xywh(primary.work.left + 300, primary.work.top + 200, 1200, 800),
        ));
    }
    for (label, target) in &targets {
        let got = placement::apply(h, target, ShowState::Normal).unwrap();
        println!(
            "{label}: target {target:?} got {got:?} delta {}",
            got.max_edge_delta(target)
        );
        assert!(
            got.max_edge_delta(target) <= placement::TOLERANCE_PX,
            "{label}"
        );
        let snap = placement::snapshot(h, offset).unwrap();
        assert_eq!(snap.show, ShowState::Normal);
        assert!(snap.normal_rect.max_edge_delta(target) <= placement::TOLERANCE_PX);
    }

    // Maximized on the other monitor keeps the normal rect for restore.
    if let Some(o) = &other {
        let normal = Rect::from_xywh(o.work.left + 60, o.work.top + 50, 800, 500);
        placement::apply(h, &normal, ShowState::Maximized);
        std::thread::sleep(Duration::from_millis(300));
        let snap = placement::snapshot(h, offset).unwrap();
        println!("maximized snapshot {snap:?}");
        assert_eq!(snap.show, ShowState::Maximized);
        assert!(snap.normal_rect.max_edge_delta(&normal) <= placement::TOLERANCE_PX);
        let r = placement::window_rect(h).unwrap();
        assert!(
            r.intersection(&o.rect).map(|i| i.area()).unwrap_or(0) > r.area() / 2,
            "maximized on the other monitor"
        );
    }
    close(h);
}
