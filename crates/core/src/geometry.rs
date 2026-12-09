//! Screen geometry shared by the layout logic and the Win32 layer.
//! All coordinates are physical pixels of the virtual screen.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn from_xywh(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self::new(x, y, x + w, y + h)
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn area(&self) -> i64 {
        i64::from(self.width().max(0)) * i64::from(self.height().max(0))
    }

    pub fn intersection(&self, o: &Rect) -> Option<Rect> {
        let r = Rect::new(
            self.left.max(o.left),
            self.top.max(o.top),
            self.right.min(o.right),
            self.bottom.min(o.bottom),
        );
        (r.width() > 0 && r.height() > 0).then_some(r)
    }

    pub fn contains_rect(&self, o: &Rect) -> bool {
        o.left >= self.left && o.top >= self.top && o.right <= self.right && o.bottom <= self.bottom
    }

    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(
            self.left + dx,
            self.top + dy,
            self.right + dx,
            self.bottom + dy,
        )
    }

    /// Max absolute difference between corresponding edges.
    pub fn max_edge_delta(&self, o: &Rect) -> i32 {
        [
            (self.left - o.left).abs(),
            (self.top - o.top).abs(),
            (self.right - o.right).abs(),
            (self.bottom - o.bottom).abs(),
        ]
        .into_iter()
        .max()
        .unwrap_or(0)
    }
}

/// Window show state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ShowState {
    #[default]
    Normal,
    Maximized,
    Minimized,
}

/// A connected monitor.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    /// Stable identity: the monitor device path from the DisplayConfig API
    /// (unique per physical monitor and connector), or the GDI device name.
    pub id: String,
    /// Human-readable name (e.g. "DELL U2720Q").
    pub name: String,
    /// GDI device name (e.g. `\\.\DISPLAY1`).
    pub gdi_name: String,
    pub rect: Rect,
    pub work: Rect,
    /// Effective DPI (96 = 100%).
    pub dpi: u32,
    pub primary: bool,
}

/// Current state of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowSnapshot {
    /// The rectangle the window has (or would have, if maximized/minimized)
    /// in the normal state, in screen coordinates.
    pub normal_rect: Rect,
    pub show: ShowState,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_basics() {
        let a = Rect::from_xywh(-1600, 589, 1600, 900);
        assert_eq!(a, Rect::new(-1600, 589, 0, 1489));
        assert_eq!(a.width(), 1600);
        assert_eq!(a.area(), 1600 * 900);
        let b = Rect::new(-100, 600, 100, 700);
        assert_eq!(a.intersection(&b), Some(Rect::new(-100, 600, 0, 700)));
        assert_eq!(a.intersection(&Rect::new(0, 0, 10, 10)), None);
        assert!(a.contains_rect(&Rect::new(-1500, 600, -10, 1000)));
        assert!(!a.contains_rect(&b));
        assert_eq!(b.offset(10, -5), Rect::new(-90, 595, 110, 695));
        assert_eq!(a.max_edge_delta(&a.offset(3, -4)), 4);
    }
}
