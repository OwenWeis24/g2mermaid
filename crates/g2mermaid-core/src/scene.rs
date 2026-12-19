//! The positioned, styled result of layout.
//!
//! A [`Scene`] is everything a renderer needs and nothing more: exact
//! coordinates, sizes, path commands, resolved colors and text lines. Renderers
//! (SVG, PNG, PDF, or a host application drawing natively from the JSON form)
//! must not make layout decisions of their own.

use crate::flowchart::ArrowHead;
use crate::geom::{Point, Rect, Size};
use crate::shape::NodeShape;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Scene {
    /// Diagram type (`flowchart`, `sequence`), written as a CSS class on the SVG root.
    #[cfg_attr(feature = "serde", serde(default))]
    pub kind: String,
    pub width: f64,
    pub height: f64,
    /// Background fill; `None` = transparent.
    pub background: Option<String>,
    /// Drawn first, outermost first (parents before children).
    pub clusters: Vec<SceneCluster>,
    /// Free-standing shapes and text, drawn first, in order (sequence diagrams
    /// and other diagram types that are not nodes and edges).
    #[cfg_attr(feature = "serde", serde(default))]
    pub items: Vec<SceneItem>,
    pub edges: Vec<SceneEdge>,
    pub nodes: Vec<SceneNode>,
}

/// A block of text lines, centered on `center`.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TextBlock {
    /// Plain text of each line (styling and icons removed).
    pub lines: Vec<String>,
    /// The same lines as styled runs. A run is bold/italic text or one icon.
    pub spans: Vec<Vec<TextSpan>>,
    /// Measured width of each line.
    pub line_widths: Vec<f64>,
    pub center: Point,
    pub font_family: String,
    pub font_size: f64,
    pub color: String,
    pub bold: bool,
    /// Distance between baselines.
    pub line_height: f64,
    /// Distance from the top of a line box to its baseline.
    pub ascent: f64,
    /// Measured size of the whole block.
    pub size: Size,
}

/// One run of text with a single style, or one inline icon.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TextSpan {
    /// The text (empty for an icon).
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    /// An inline icon drawn in place of text, one em wide.
    pub icon: Option<crate::icons::Icon>,
    /// Measured advance width.
    pub width: f64,
}

impl TextBlock {
    /// True if any run is styled or an icon (renderers can take a simpler path otherwise).
    pub fn is_rich(&self) -> bool {
        self.spans.iter().flatten().any(|s| s.bold || s.italic || s.icon.is_some())
    }

    /// Baseline y of each line, top to bottom.
    pub fn baselines(&self) -> Vec<f64> {
        let total = self.line_height * self.lines.len() as f64;
        let top = self.center.y - total / 2.0;
        // Center the glyph box (ascent + descent ~ font_size * 1.2) within each line box.
        let lead = (self.line_height - self.font_size * 1.2) / 2.0;
        (0..self.lines.len()).map(|i| top + i as f64 * self.line_height + lead + self.ascent).collect()
    }
}

/// Stroke and fill resolved for one element.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Paint {
    /// Fill color, `"none"` for no fill.
    pub fill: String,
    pub fill_opacity: f64,
    pub stroke: String,
    pub stroke_width: f64,
    /// SVG `stroke-dasharray`, if dashed.
    pub dash: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct SceneNode {
    pub id: String,
    pub shape: NodeShape,
    pub center: Point,
    pub size: Size,
    pub paint: Paint,
    pub label: TextBlock,
    /// Class names (from `classDef`/`class`/`:::`), emitted as CSS classes.
    pub classes: Vec<String>,
    /// Corner radius for rectangle nodes.
    pub corner_radius: f64,
    /// Hyperlink and tooltip from a `click` directive.
    pub link: Option<crate::flowchart::NodeLink>,
}

impl SceneNode {
    pub fn rect(&self) -> Rect {
        Rect::from_center(self.center, self.size)
    }
}

/// One drawing command of an edge path (absolute coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum PathCmd {
    MoveTo(Point),
    LineTo(Point),
    QuadTo(Point, Point),
    CubicTo(Point, Point, Point),
}

impl PathCmd {
    pub fn end(&self) -> Point {
        match *self {
            PathCmd::MoveTo(p) | PathCmd::LineTo(p) | PathCmd::QuadTo(_, p) | PathCmd::CubicTo(_, _, p) => p,
        }
    }
}

/// Decoration drawn at an edge end. `tip` is where it touches the node, `dir`
/// the unit vector pointing into the node.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct EdgeHead {
    pub kind: ArrowHead,
    pub tip: Point,
    pub dir: Point,
    /// Length along `dir` the head occupies.
    pub size: f64,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct SceneEdge {
    pub from: String,
    pub to: String,
    pub path: Vec<PathCmd>,
    pub paint: Paint,
    pub heads: Vec<EdgeHead>,
    /// `false` for invisible (`~~~`) links: present for completeness, not drawn.
    pub visible: bool,
    pub label: Option<EdgeLabel>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct EdgeLabel {
    pub text: TextBlock,
    /// Backing rectangle behind the text.
    pub rect: Rect,
    pub background: String,
    pub background_opacity: f64,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct SceneCluster {
    pub id: String,
    pub rect: Rect,
    pub paint: Paint,
    pub corner_radius: f64,
    pub title: TextBlock,
    /// Backing behind the title (drawn above edges, so lines crossing it are masked).
    pub title_background: String,
    pub title_background_opacity: f64,
    pub classes: Vec<String>,
}

impl SceneCluster {
    /// Area covered by the title text.
    pub fn title_rect(&self) -> Rect {
        Rect::from_center(self.title.center, self.title.size)
    }
}

impl Scene {
    /// Move everything drawn by `(dx, dy)` (the canvas size is unchanged).
    pub fn translate(&mut self, dx: f64, dy: f64) {
        let t = |p: &mut Point| {
            p.x += dx;
            p.y += dy;
        };
        for c in &mut self.clusters {
            c.rect.x += dx;
            c.rect.y += dy;
            t(&mut c.title.center);
        }
        for i in &mut self.items {
            i.translate(dx, dy);
        }
        for n in &mut self.nodes {
            t(&mut n.center);
            t(&mut n.label.center);
        }
        for e in &mut self.edges {
            translate_path(&mut e.path, dx, dy);
            for h in &mut e.heads {
                t(&mut h.tip);
            }
            if let Some(l) = &mut e.label {
                l.rect.x += dx;
                l.rect.y += dy;
                t(&mut l.text.center);
            }
        }
    }

    /// Bounding box of everything drawn.
    pub fn content_bounds(&self) -> Option<Rect> {
        let mut r: Option<Rect> = None;
        let mut add = |x: Rect| r = Some(r.map_or(x, |a| a.union(&x)));
        for c in &self.clusters {
            add(c.rect);
        }
        for n in &self.nodes {
            add(n.rect());
        }
        for e in &self.edges {
            for c in &e.path {
                let p = c.end();
                add(Rect::new(p.x, p.y, 0.0, 0.0));
            }
            if let Some(l) = &e.label {
                add(l.rect);
            }
        }
        r
    }
}

/// A free-standing drawing primitive.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum SceneItem {
    Rect {
        rect: Rect,
        radius: f64,
        paint: Paint,
        class: String,
    },
    /// An open (stroked) or closed (filled and stroked) path.
    Path {
        path: Vec<PathCmd>,
        closed: bool,
        paint: Paint,
        class: String,
    },
    Ellipse {
        center: Point,
        rx: f64,
        ry: f64,
        paint: Paint,
        class: String,
    },
    Text {
        text: TextBlock,
        class: String,
    },
}

impl SceneItem {
    /// Move by `(dx, dy)`.
    pub fn translate(&mut self, dx: f64, dy: f64) {
        let t = |p: &mut Point| {
            p.x += dx;
            p.y += dy;
        };
        match self {
            SceneItem::Rect { rect, .. } => {
                rect.x += dx;
                rect.y += dy;
            }
            SceneItem::Path { path, .. } => translate_path(path, dx, dy),
            SceneItem::Ellipse { center, .. } => t(center),
            SceneItem::Text { text, .. } => t(&mut text.center),
        }
    }

    /// Bounding box (text uses its measured size).
    pub fn bounds(&self) -> Rect {
        match self {
            SceneItem::Rect { rect, .. } => *rect,
            SceneItem::Path { path, .. } => {
                let pts: Vec<Point> = path
                    .iter()
                    .flat_map(|c| match *c {
                        PathCmd::MoveTo(p) | PathCmd::LineTo(p) => vec![p],
                        PathCmd::QuadTo(a, p) => vec![a, p],
                        PathCmd::CubicTo(a, b, p) => vec![a, b, p],
                    })
                    .collect();
                let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for p in pts {
                    x0 = x0.min(p.x);
                    y0 = y0.min(p.y);
                    x1 = x1.max(p.x);
                    y1 = y1.max(p.y);
                }
                Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
            }
            SceneItem::Ellipse { center, rx, ry, .. } => Rect::new(center.x - rx, center.y - ry, 2.0 * rx, 2.0 * ry),
            SceneItem::Text { text, .. } => Rect::from_center(text.center, text.size),
        }
    }
}

fn translate_path(path: &mut [PathCmd], dx: f64, dy: f64) {
    let t = |p: &mut Point| {
        p.x += dx;
        p.y += dy;
    };
    for c in path {
        match c {
            PathCmd::MoveTo(p) | PathCmd::LineTo(p) => t(p),
            PathCmd::QuadTo(a, p) => {
                t(a);
                t(p);
            }
            PathCmd::CubicTo(a, b, p) => {
                t(a);
                t(b);
                t(p);
            }
        }
    }
}
