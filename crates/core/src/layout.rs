//! Window placements per display configuration (`layouts.json`) and the
//! geometry used to capture and restore them.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

use crate::geometry::{Monitor, Rect, ShowState, WindowSnapshot};

/// A rectangle expressed as fractions of a monitor's work area.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RelRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Saved placement of one project's window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    /// Monitor the window was on (largest overlap).
    pub monitor_id: String,
    /// Normal-state rectangle in physical screen coordinates.
    pub normal_rect: Rect,
    /// The same rectangle relative to the monitor's work area.
    pub rel: RelRect,
    pub show: ShowState,
}

/// Identity of a display configuration: a stable hash of the connected
/// monitors (id, position, resolution, DPI). Not sensitive to their order.
pub fn fingerprint(monitors: &[Monitor]) -> String {
    let mut parts: Vec<String> = monitors
        .iter()
        .map(|m| {
            format!(
                "{}|{},{},{},{}|{}",
                m.id, m.rect.left, m.rect.top, m.rect.right, m.rect.bottom, m.dpi
            )
        })
        .collect();
    parts.sort();
    // FNV-1a 64: stable across runs and Rust versions.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in parts.join("\n").bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Monitor with the largest overlap with `r`; if none overlaps, the one
/// whose work area centre is nearest; `None` only without monitors.
pub fn monitor_for<'a>(r: &Rect, monitors: &'a [Monitor]) -> Option<&'a Monitor> {
    let best = monitors
        .iter()
        .filter_map(|m| m.rect.intersection(r).map(|i| (i.area(), m)))
        .max_by_key(|(a, _)| *a)
        .map(|(_, m)| m);
    best.or_else(|| {
        let (cx, cy) = (
            i64::from(r.left + r.width() / 2),
            i64::from(r.top + r.height() / 2),
        );
        monitors.iter().min_by_key(|m| {
            let (mx, my) = (
                i64::from(m.work.left + m.work.width() / 2),
                i64::from(m.work.top + m.work.height() / 2),
            );
            (mx - cx).pow(2) + (my - cy).pow(2)
        })
    })
}

fn to_rel(r: &Rect, work: &Rect) -> RelRect {
    let (ww, wh) = (
        f64::from(work.width().max(1)),
        f64::from(work.height().max(1)),
    );
    RelRect {
        x: f64::from(r.left - work.left) / ww,
        y: f64::from(r.top - work.top) / wh,
        w: f64::from(r.width()) / ww,
        h: f64::from(r.height()) / wh,
    }
}

fn from_rel(rel: &RelRect, work: &Rect) -> Rect {
    let (ww, wh) = (f64::from(work.width()), f64::from(work.height()));
    Rect::from_xywh(
        work.left + (rel.x * ww).round() as i32,
        work.top + (rel.y * wh).round() as i32,
        (rel.w * ww).round() as i32,
        (rel.h * wh).round() as i32,
    )
}

/// Minimum window size kept when shrinking to fit.
const MIN_W: i32 = 320;
const MIN_H: i32 = 200;

/// Shrinks `r` to fit `work` if needed and moves it fully inside.
pub fn clamp_into(r: &Rect, work: &Rect) -> Rect {
    let w = r.width().clamp(MIN_W.min(work.width()), work.width());
    let h = r.height().clamp(MIN_H.min(work.height()), work.height());
    let x = r.left.clamp(work.left, work.right - w);
    let y = r.top.clamp(work.top, work.bottom - h);
    Rect::from_xywh(x, y, w, h)
}

/// True if every corner of `r` lies on some monitor (the window is fully
/// visible, possibly spanning monitors).
fn fully_visible(r: &Rect, monitors: &[Monitor]) -> bool {
    let corners = [
        (r.left, r.top),
        (r.right - 1, r.top),
        (r.left, r.bottom - 1),
        (r.right - 1, r.bottom - 1),
    ];
    corners.iter().all(|&(x, y)| {
        monitors
            .iter()
            .any(|m| x >= m.rect.left && x < m.rect.right && y >= m.rect.top && y < m.rect.bottom)
    })
}

/// Captures a placement from a window snapshot.
pub fn capture(snapshot: &WindowSnapshot, monitors: &[Monitor]) -> Option<Placement> {
    let m = monitor_for(&snapshot.normal_rect, monitors)?;
    Some(Placement {
        monitor_id: m.id.clone(),
        normal_rect: snapshot.normal_rect,
        rel: to_rel(&snapshot.normal_rect, &m.work),
        show: snapshot.show,
    })
}

/// Target normal rectangle and show state to restore `p` on `monitors`.
///
/// * Same monitor connected, unchanged: the exact saved rectangle.
/// * Same monitor with a different resolution or position: the relative
///   rectangle on its current work area.
/// * Monitor missing: the relative rectangle on the primary monitor.
///
/// The result is always fully visible, shrunk if necessary.
pub fn resolve(p: &Placement, monitors: &[Monitor]) -> Option<(Rect, ShowState)> {
    let primary = monitors.iter().find(|m| m.primary).or(monitors.first())?;
    let (target, rect) = match monitors.iter().find(|m| m.id == p.monitor_id) {
        Some(m) => {
            let exact_fits = to_rel(&p.normal_rect, &m.work);
            let unchanged = (exact_fits.x - p.rel.x).abs() < 1e-9
                && (exact_fits.y - p.rel.y).abs() < 1e-9
                && (exact_fits.w - p.rel.w).abs() < 1e-9
                && (exact_fits.h - p.rel.h).abs() < 1e-9;
            let r = if unchanged {
                p.normal_rect
            } else {
                from_rel(&p.rel, &m.work)
            };
            (m, r)
        }
        None => (primary, from_rel(&p.rel, &primary.work)),
    };
    let rect = if fully_visible(&rect, monitors) {
        rect
    } else {
        clamp_into(&rect, &target.work)
    };
    Some((rect, p.show))
}

/// Last placement of a project in any configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastKnown {
    pub fingerprint: String,
    pub placement: Placement,
}

/// Content of `layouts.json`. `BTreeMap`s keep the serialization
/// deterministic, so unchanged layouts produce identical bytes.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Layouts {
    /// fingerprint → project id → placement.
    pub by_fingerprint: BTreeMap<String, BTreeMap<String, Placement>>,
    /// project id → last placement in any configuration.
    pub last_known: BTreeMap<String, LastKnown>,
}

impl Layouts {
    /// Records the placement of `project_id` in configuration `fp`.
    pub fn record(&mut self, fp: &str, project_id: &str, p: Placement) {
        self.by_fingerprint
            .entry(fp.to_string())
            .or_default()
            .insert(project_id.to_string(), p.clone());
        self.last_known.insert(
            project_id.to_string(),
            LastKnown {
                fingerprint: fp.to_string(),
                placement: p,
            },
        );
    }

    /// Placement to restore for `project_id` in configuration `fp`: the one
    /// saved for that configuration, otherwise the last known one.
    pub fn placement_for(&self, fp: &str, project_id: &str) -> Option<&Placement> {
        self.by_fingerprint
            .get(fp)
            .and_then(|m| m.get(project_id))
            .or_else(|| self.last_known.get(project_id).map(|l| &l.placement))
    }

    /// Forgets a removed project.
    pub fn remove_project(&mut self, project_id: &str) {
        for m in self.by_fingerprint.values_mut() {
            m.remove(project_id);
        }
        self.by_fingerprint.retain(|_, m| !m.is_empty());
        self.last_known.remove(project_id);
    }

    pub fn load(path: &Path) -> Layouts {
        match crate::store::read_json::<Layouts>(path) {
            Ok(Some(l)) => l,
            Ok(None) => Layouts::default(),
            Err(e) => {
                log::warn!("layouts.json unreadable, starting empty: {e}");
                Layouts::default()
            }
        }
    }

    /// Writes the file only if the content changed. Returns true if written.
    pub fn save_if_changed(&self, path: &Path) -> std::io::Result<bool> {
        crate::store::write_json_if_changed(path, self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference machine (physical pixels): 4K primary at 150% plus two
    /// 96-DPI monitors, one at negative coordinates.
    fn monitors() -> Vec<Monitor> {
        vec![
            Monitor {
                id: "SAM".into(),
                name: "U28E590".into(),
                gdi_name: r"\\.\DISPLAY1".into(),
                rect: Rect::new(0, 0, 3840, 2160),
                work: Rect::new(0, 0, 3840, 2088),
                dpi: 144,
                primary: true,
            },
            Monitor {
                id: "DEL-L".into(),
                name: "P2010H".into(),
                gdi_name: r"\\.\DISPLAY2".into(),
                rect: Rect::new(-1600, 589, 0, 1489),
                work: Rect::new(-1600, 589, 0, 1441),
                dpi: 96,
                primary: false,
            },
            Monitor {
                id: "DEL-R".into(),
                name: "2009W".into(),
                gdi_name: r"\\.\DISPLAY3".into(),
                rect: Rect::new(3840, 432, 5520, 1482),
                work: Rect::new(3840, 432, 5520, 1434),
                dpi: 96,
                primary: false,
            },
        ]
    }

    fn snap(r: Rect, show: ShowState) -> WindowSnapshot {
        WindowSnapshot {
            normal_rect: r,
            show,
        }
    }

    #[test]
    fn fingerprint_is_stable_and_order_independent() {
        let m = monitors();
        let mut rev = m.clone();
        rev.reverse();
        assert_eq!(fingerprint(&m), fingerprint(&rev));
        assert_eq!(fingerprint(&m).len(), 16);
        let mut changed = m.clone();
        changed[1].dpi = 120;
        assert_ne!(fingerprint(&m), fingerprint(&changed));
        assert_ne!(fingerprint(&m), fingerprint(&m[..1]));
    }

    #[test]
    fn monitor_for_picks_largest_overlap_or_nearest() {
        let m = monitors();
        // Mostly on the left monitor, overhanging onto the primary.
        let r = Rect::new(-1000, 700, 200, 1200);
        assert_eq!(monitor_for(&r, &m).unwrap().id, "DEL-L");
        // Completely off-screen far right → nearest is DEL-R.
        let off = Rect::from_xywh(9000, 800, 400, 300);
        assert_eq!(monitor_for(&off, &m).unwrap().id, "DEL-R");
    }

    #[test]
    fn unchanged_setup_restores_exact_rect_on_negative_coordinates() {
        let m = monitors();
        let r = Rect::from_xywh(-1560, 619, 900, 600);
        let p = capture(&snap(r, ShowState::Normal), &m).unwrap();
        assert_eq!(p.monitor_id, "DEL-L");
        assert_eq!(resolve(&p, &m), Some((r, ShowState::Normal)));
    }

    #[test]
    fn maximized_state_is_preserved() {
        let m = monitors();
        let r = Rect::from_xywh(3900, 500, 800, 500);
        let p = capture(&snap(r, ShowState::Maximized), &m).unwrap();
        assert_eq!(p.monitor_id, "DEL-R");
        assert_eq!(resolve(&p, &m), Some((r, ShowState::Maximized)));
    }

    #[test]
    fn spanning_window_is_kept_as_is() {
        let m = monitors();
        let r = Rect::new(-400, 700, 600, 1200);
        let p = capture(&snap(r, ShowState::Normal), &m).unwrap();
        assert_eq!(resolve(&p, &m).unwrap().0, r);
    }

    #[test]
    fn resolution_change_scales_relative_rect() {
        let m = monitors();
        // Left half of the primary work area.
        let r = Rect::new(0, 0, 1920, 1044);
        let p = capture(&snap(r, ShowState::Normal), &m).unwrap();
        let mut m2 = m.clone();
        m2[0].rect = Rect::new(0, 0, 2560, 1440);
        m2[0].work = Rect::new(0, 0, 2560, 1392);
        assert_eq!(resolve(&p, &m2).unwrap().0, Rect::new(0, 0, 1280, 696));
    }

    #[test]
    fn missing_monitor_falls_back_to_primary_fully_visible() {
        let m = monitors();
        let r = Rect::from_xywh(3840, 432, 1680, 1002); // whole DEL-R work area
        let p = capture(&snap(r, ShowState::Normal), &m).unwrap();
        let only_primary = vec![m[0].clone()];
        let (got, show) = resolve(&p, &only_primary).unwrap();
        assert_eq!(show, ShowState::Normal);
        assert!(m[0].work.contains_rect(&got), "{got:?}");
        assert_eq!(
            got, m[0].work,
            "full work area of the missing monitor maps to the full primary"
        );
    }

    #[test]
    fn offscreen_rect_is_clamped_and_shrunk() {
        let m = monitors();
        let p = Placement {
            monitor_id: "SAM".into(),
            normal_rect: Rect::from_xywh(3500, 1900, 5000, 3000),
            rel: RelRect {
                x: 0.9,
                y: 0.9,
                w: 1.3,
                h: 1.4,
            },
            show: ShowState::Normal,
        };
        let (got, _) = resolve(&p, &m).unwrap();
        assert_eq!(got, m[0].work);
        let small = clamp_into(&Rect::from_xywh(-5000, -5000, 100, 50), &m[1].work);
        assert_eq!(small, Rect::from_xywh(-1600, 589, 320, 200));
    }

    #[test]
    fn layouts_prefer_current_configuration_then_last_known() {
        let m = monitors();
        let fp3 = fingerprint(&m);
        let fp1 = fingerprint(&m[..1]);
        let three = capture(
            &snap(Rect::from_xywh(-1500, 600, 800, 500), ShowState::Normal),
            &m,
        )
        .unwrap();
        let one = capture(
            &snap(Rect::from_xywh(100, 100, 800, 500), ShowState::Normal),
            &m[..1],
        )
        .unwrap();
        let mut l = Layouts::default();
        l.record(&fp3, "p1", three.clone());
        l.record(&fp1, "p1", one.clone());
        // Back to three monitors: the three-monitor placement, not the last one.
        assert_eq!(l.placement_for(&fp3, "p1"), Some(&three));
        assert_eq!(l.placement_for(&fp1, "p1"), Some(&one));
        // Unknown configuration: last known.
        assert_eq!(l.placement_for("other", "p1"), Some(&one));
        assert_eq!(l.placement_for(&fp3, "p2"), None);
        l.remove_project("p1");
        assert!(l.by_fingerprint.is_empty());
        assert!(l.last_known.is_empty());
    }

    #[test]
    fn saving_identical_layouts_does_not_touch_the_file() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("layouts.json");
        let m = monitors();
        let mut l = Layouts::default();
        l.record(
            &fingerprint(&m),
            "p1",
            capture(
                &snap(Rect::from_xywh(10, 10, 800, 600), ShowState::Normal),
                &m,
            )
            .unwrap(),
        );
        assert!(l.save_if_changed(&path).unwrap());
        let mtime = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let reloaded = Layouts::load(&path);
        assert_eq!(reloaded, l);
        assert!(!reloaded.save_if_changed(&path).unwrap());
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), mtime);
    }
}
