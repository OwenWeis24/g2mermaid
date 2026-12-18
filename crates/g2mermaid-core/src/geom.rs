//! Basic 2D geometry. All coordinates are in SVG user units (CSS pixels), y grows downward.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

// Named methods (not operator traits) keep call sites explicit in geometry-heavy code.
#[allow(clippy::should_implement_trait)]
impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn add(self, o: Point) -> Point {
        Point::new(self.x + o.x, self.y + o.y)
    }
    pub fn sub(self, o: Point) -> Point {
        Point::new(self.x - o.x, self.y - o.y)
    }
    pub fn scale(self, k: f64) -> Point {
        Point::new(self.x * k, self.y * k)
    }
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }
    /// Unit vector in the same direction (zero vector stays zero).
    pub fn norm(self) -> Point {
        let l = self.len();
        if l < 1e-9 {
            Point::default()
        } else {
            self.scale(1.0 / l)
        }
    }
    pub fn dist(self, o: Point) -> f64 {
        self.sub(o).len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Size {
    pub w: f64,
    pub h: f64,
}

impl Size {
    pub const fn new(w: f64, h: f64) -> Self {
        Self { w, h }
    }
}

/// Axis-aligned rectangle given by its top-left corner and size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    pub fn from_center(c: Point, s: Size) -> Self {
        Self::new(c.x - s.w / 2.0, c.y - s.h / 2.0, s.w, s.h)
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn center(&self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x > self.x && p.x < self.right() && p.y > self.y && p.y < self.bottom()
    }
    /// Smallest rectangle containing both.
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    /// True if the two rectangles overlap by more than `eps` on both axes.
    pub fn overlaps(&self, o: &Rect, eps: f64) -> bool {
        self.x + eps < o.right() && o.x + eps < self.right() && self.y + eps < o.bottom() && o.y + eps < self.bottom()
    }
}

/// Intersection of segment `a -> b` with the boundary of `r`, the first one met going from `a`.
pub fn segment_rect_intersection(a: Point, b: Point, r: &Rect) -> Option<Point> {
    let mut best: Option<(f64, Point)> = None;
    let d = b.sub(a);
    let mut try_t = |t: f64| {
        if (0.0..=1.0).contains(&t) {
            let p = a.add(d.scale(t));
            let inside_x = p.x >= r.x - 1e-6 && p.x <= r.right() + 1e-6;
            let inside_y = p.y >= r.y - 1e-6 && p.y <= r.bottom() + 1e-6;
            if inside_x && inside_y && best.map_or(true, |(bt, _)| t < bt) {
                best = Some((t, p));
            }
        }
    };
    if d.x.abs() > 1e-12 {
        try_t((r.x - a.x) / d.x);
        try_t((r.right() - a.x) / d.x);
    }
    if d.y.abs() > 1e-12 {
        try_t((r.y - a.y) / d.y);
        try_t((r.bottom() - a.y) / d.y);
    }
    best.map(|(_, p)| p)
}
