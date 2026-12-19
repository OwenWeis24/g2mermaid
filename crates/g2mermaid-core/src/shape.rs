//! Node shape geometry shared by layout (sizing, edge clipping) and renderers (drawing).

use crate::geom::{Point, Size};

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Node shapes, named after their Mermaid syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum NodeShape {
    /// `id[text]`
    #[default]
    Rect,
    /// `id(text)`
    Round,
    /// `id([text])`
    Stadium,
    /// `id[[text]]`
    Subroutine,
    /// `id[(text)]`
    Cylinder,
    /// `id((text))`
    Circle,
    /// `id(((text)))`
    DoubleCircle,
    /// `id>text]`
    Asymmetric,
    /// `id{text}`
    Rhombus,
    /// `id{{text}}`
    Hexagon,
    /// `id[/text/]`
    Parallelogram,
    /// `id[\text\]`
    ParallelogramAlt,
    /// `id[/text\]`
    Trapezoid,
    /// `id[\text/]`
    TrapezoidAlt,
    /// Small filled circle: `id@{ shape: start }`, and a state diagram's `[*]` start.
    Start,
    /// Filled circle in a ring: `id@{ shape: stop }`, and a state diagram's `[*]` end.
    Stop,
    /// Solid bar: `id@{ shape: fork }`, and state diagram `<<fork>>` / `<<join>>`.
    /// Horizontal in top-to-bottom charts; the layout turns it for left-to-right ones.
    Fork,
    /// Note with a folded corner (state diagram notes).
    Note,
}

impl NodeShape {
    /// Shape name used in the `id@{ shape: ... }` syntax and in the SVG class list.
    pub fn name(self) -> &'static str {
        match self {
            NodeShape::Rect => "rect",
            NodeShape::Round => "rounded",
            NodeShape::Stadium => "stadium",
            NodeShape::Subroutine => "subroutine",
            NodeShape::Cylinder => "cylinder",
            NodeShape::Circle => "circle",
            NodeShape::DoubleCircle => "double-circle",
            NodeShape::Asymmetric => "asymmetric",
            NodeShape::Rhombus => "diamond",
            NodeShape::Hexagon => "hexagon",
            NodeShape::Parallelogram => "lean-right",
            NodeShape::ParallelogramAlt => "lean-left",
            NodeShape::Trapezoid => "trapezoid",
            NodeShape::TrapezoidAlt => "inv-trapezoid",
            NodeShape::Start => "start",
            NodeShape::Stop => "stop",
            NodeShape::Fork => "fork",
            NodeShape::Note => "note",
        }
    }

    /// Parse a shape name from the `@{ shape: ... }` syntax (Mermaid names and aliases).
    pub fn from_name(s: &str) -> Option<NodeShape> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "rect" | "rectangle" | "proc" | "process" | "square" => NodeShape::Rect,
            "rounded" | "event" => NodeShape::Round,
            "stadium" | "pill" | "terminal" => NodeShape::Stadium,
            "subroutine" | "subproc" | "fr-rect" | "framed-rectangle" | "subprocess" => NodeShape::Subroutine,
            "cyl" | "cylinder" | "db" | "database" => NodeShape::Cylinder,
            "circle" | "circ" => NodeShape::Circle,
            "dbl-circ" | "double-circle" => NodeShape::DoubleCircle,
            "odd" | "asymmetric" => NodeShape::Asymmetric,
            "diam" | "diamond" | "decision" | "question" | "rhombus" => NodeShape::Rhombus,
            "hex" | "hexagon" | "prepare" => NodeShape::Hexagon,
            "lean-r" | "lean-right" | "in-out" => NodeShape::Parallelogram,
            "lean-l" | "lean-left" | "out-in" => NodeShape::ParallelogramAlt,
            "trap-b" | "trapezoid" | "priority" | "trapezoid-bottom" => NodeShape::Trapezoid,
            "trap-t" | "inv-trapezoid" | "manual" | "trapezoid-top" => NodeShape::TrapezoidAlt,
            "sm-circ" | "small-circle" | "start" => NodeShape::Start,
            "fr-circ" | "framed-circle" | "stop" => NodeShape::Stop,
            "fork" | "join" => NodeShape::Fork,
            "note" => NodeShape::Note,
            _ => return None,
        })
    }

    /// Outer size of a node whose label measures `text`, with inner padding `pad`.
    pub fn size_for(self, text: Size, pad: Size) -> Size {
        let bw = text.w + 2.0 * pad.w;
        let bh = text.h + 2.0 * pad.h;
        match self {
            NodeShape::Rect | NodeShape::Round => Size::new(bw, bh),
            NodeShape::Note => Size::new(bw + 6.0, bh),
            NodeShape::Start => Size::new(START_D, START_D),
            NodeShape::Stop => Size::new(STOP_D, STOP_D),
            NodeShape::Fork => Size::new(FORK_LEN, FORK_THICK),
            NodeShape::Subroutine => Size::new(bw + 16.0, bh),
            NodeShape::Stadium => Size::new(text.w + pad.w + bh, bh),
            NodeShape::Cylinder => {
                let ry = cylinder_ry(bw);
                Size::new(bw, bh + 2.0 * ry)
            }
            NodeShape::Circle => {
                let d = text.w.hypot(text.h) + 2.0 * pad.h;
                Size::new(d, d)
            }
            NodeShape::DoubleCircle => {
                let d = text.w.hypot(text.h) + 2.0 * pad.h + 10.0;
                Size::new(d, d)
            }
            NodeShape::Asymmetric => Size::new(bw + bh / 3.0, bh),
            NodeShape::Rhombus => {
                // The padded text box (a x b) must fit inside the diamond:
                // a/w + b/h <= 1. Pick h first, then the w that satisfies it.
                let a = text.w + pad.w;
                let b = text.h + pad.h;
                let h = (2.0 * b).max(0.6 * a);
                let w = a / (1.0 - b / h);
                Size::new(w.max(h * 0.8), h)
            }
            NodeShape::Hexagon => Size::new(bw + 2.0 * hex_inset(bh), bh),
            NodeShape::Parallelogram | NodeShape::ParallelogramAlt | NodeShape::Trapezoid | NodeShape::TrapezoidAlt => {
                Size::new(bw + 2.0 * slant_inset(bh), bh)
            }
        }
    }

    /// Outline polygon, centered on the origin, for a node of size `s`.
    /// Curved shapes are approximated. Renderers draw polygonal shapes from this
    /// outline so edges clip exactly where the shape is drawn.
    pub fn outline(self, s: Size) -> Vec<Point> {
        let (hw, hh) = (s.w / 2.0, s.h / 2.0);
        let p = Point::new;
        match self {
            NodeShape::Rect | NodeShape::Subroutine | NodeShape::Fork | NodeShape::Note => {
                vec![p(-hw, -hh), p(hw, -hh), p(hw, hh), p(-hw, hh)]
            }
            NodeShape::Start | NodeShape::Stop => ellipse(hw, hh, 32),
            NodeShape::Round => rounded_rect(hw, hh, round_radius(s)),
            NodeShape::Stadium => rounded_rect(hw, hh, hh),
            NodeShape::Cylinder => {
                // Close enough for clipping: the visible outline is the rectangle
                // plus the bottom bulge; the top ellipse sits inside the box.
                vec![p(-hw, -hh), p(hw, -hh), p(hw, hh), p(-hw, hh)]
            }
            NodeShape::Circle | NodeShape::DoubleCircle => ellipse(hw, hh, 48),
            NodeShape::Asymmetric => {
                vec![p(-hw, -hh), p(hw, -hh), p(hw, hh), p(-hw, hh), p(-hw + s.h / 3.0, 0.0)]
            }
            NodeShape::Rhombus => vec![p(0.0, -hh), p(hw, 0.0), p(0.0, hh), p(-hw, 0.0)],
            NodeShape::Hexagon => {
                let k = hex_inset(s.h);
                vec![p(-hw + k, -hh), p(hw - k, -hh), p(hw, 0.0), p(hw - k, hh), p(-hw + k, hh), p(-hw, 0.0)]
            }
            NodeShape::Parallelogram => {
                let k = slant_inset(s.h);
                vec![p(-hw + k, -hh), p(hw, -hh), p(hw - k, hh), p(-hw, hh)]
            }
            NodeShape::ParallelogramAlt => {
                let k = slant_inset(s.h);
                vec![p(-hw, -hh), p(hw - k, -hh), p(hw, hh), p(-hw + k, hh)]
            }
            NodeShape::Trapezoid => {
                let k = slant_inset(s.h);
                vec![p(-hw + k, -hh), p(hw - k, -hh), p(hw, hh), p(-hw, hh)]
            }
            NodeShape::TrapezoidAlt => {
                let k = slant_inset(s.h);
                vec![p(-hw, -hh), p(hw, -hh), p(hw - k, hh), p(-hw + k, hh)]
            }
        }
    }

    /// Distance from `origin` (relative to the node center, inside the shape)
    /// along unit direction `dir` to the shape's outline.
    pub fn ray_exit(self, s: Size, origin: Point, dir: Point) -> f64 {
        let poly = self.outline(s);
        let mut best = f64::INFINITY;
        for i in 0..poly.len() {
            let a = poly[i];
            let b = poly[(i + 1) % poly.len()];
            if let Some(t) = ray_segment(origin, dir, a, b) {
                best = best.min(t);
            }
        }
        if best.is_finite() {
            best
        } else {
            0.0
        }
    }
}

/// Diameter of a `Start` circle.
pub const START_D: f64 = 16.0;
/// Diameter of a `Stop` circle (ring included).
pub const STOP_D: f64 = 20.0;
/// Length and thickness of a `Fork` bar.
pub const FORK_LEN: f64 = 80.0;
pub const FORK_THICK: f64 = 8.0;
/// Size of the folded corner on a `Note`.
pub const NOTE_FOLD: f64 = 10.0;

/// Shapes drawn at a fixed size with no label (start, stop, fork bars).
pub fn is_marker(shape: NodeShape) -> bool {
    matches!(shape, NodeShape::Start | NodeShape::Stop | NodeShape::Fork)
}

/// Corner radius used for `Round` nodes.
pub fn round_radius(s: Size) -> f64 {
    (s.h / 2.0).min(10.0)
}
/// Vertical radius of a cylinder's end ellipses.
pub fn cylinder_ry(w: f64) -> f64 {
    (w * 0.08).clamp(5.0, 10.0)
}
/// Horizontal inset of a hexagon's left/right points.
pub fn hex_inset(h: f64) -> f64 {
    h * 0.3
}
/// Horizontal inset of parallelogram/trapezoid slants.
pub fn slant_inset(h: f64) -> f64 {
    h * 0.35
}

fn rounded_rect(hw: f64, hh: f64, r: f64) -> Vec<Point> {
    let r = r.min(hw).min(hh);
    let mut pts = Vec::new();
    let corners = [(hw - r, -hh + r, -90.0), (hw - r, hh - r, 0.0), (-hw + r, hh - r, 90.0), (-hw + r, -hh + r, 180.0)];
    for (cx, cy, start) in corners {
        for k in 0..=6 {
            let a = (start + 15.0 * k as f64).to_radians();
            pts.push(Point::new(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    pts
}

fn ellipse(rx: f64, ry: f64, n: usize) -> Vec<Point> {
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            Point::new(rx * a.cos(), ry * a.sin())
        })
        .collect()
}

fn ray_segment(o: Point, d: Point, a: Point, b: Point) -> Option<f64> {
    let e = b.sub(a);
    let den = d.x * e.y - d.y * e.x;
    if den.abs() < 1e-12 {
        return None;
    }
    let w = a.sub(o);
    let t = (w.x * e.y - w.y * e.x) / den;
    let u = (w.x * d.y - w.y * d.x) / den;
    if t >= -1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u) {
        Some(t.max(0.0))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_exit_rect_and_diamond() {
        let s = Size::new(100.0, 40.0);
        let d = NodeShape::Rect.ray_exit(s, Point::default(), Point::new(0.0, 1.0));
        assert!((d - 20.0).abs() < 1e-6);
        let d = NodeShape::Rhombus.ray_exit(s, Point::new(25.0, 0.0), Point::new(0.0, 1.0));
        assert!((d - 10.0).abs() < 1e-6);
    }

    #[test]
    fn rhombus_fits_text() {
        let t = Size::new(120.0, 18.0);
        let pad = Size::new(14.0, 8.0);
        let s = NodeShape::Rhombus.size_for(t, pad);
        assert!((t.w / 2.0) / (s.w / 2.0) + (t.h / 2.0) / (s.h / 2.0) <= 1.0);
    }
}
