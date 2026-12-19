//! State diagram layout: the flowchart layout, with notes placed beside their state.

use crate::flowchart::layout_flowchart;
use crate::LayoutOptions;
use g2mermaid_core::flowchart::Flowchart;
use g2mermaid_core::geom::{Point, Rect};
use g2mermaid_core::scene::{PathCmd, Scene, SceneEdge, SceneNode};
use g2mermaid_core::shape::NodeShape;
use g2mermaid_core::text::TextMeasurer;
use g2mermaid_core::theme::Theme;

/// Gap between a note and its state.
const NOTE_GAP: f64 = 28.0;

/// Lay out a state diagram (parsed into a [`Flowchart`] by `g2mermaid-parse`).
///
/// Notes go level with their state, on the side the source asked for
/// (`note left of` / `note right of`, else the other side), joined by a short
/// dotted line. First the diagram is laid out without its notes, so they do not
/// bend chains of states; if a note has no free spot there, the layout is redone
/// with the notes as ordinary nodes (each still moved beside its state when
/// that spot is free).
pub fn layout_state(fc: &Flowchart, theme: &Theme, opts: &LayoutOptions, m: &TextMeasurer) -> Scene {
    let mut full = layout_flowchart(fc, theme, opts, m);
    full.kind = "state".into();
    let notes = take_notes(&mut full);
    if notes.is_empty() {
        return full;
    }

    let note_ids: Vec<&str> = notes.iter().map(|(n, _)| n.id.as_str()).collect();
    let mut lean_fc = fc.clone();
    lean_fc.nodes.retain(|n| !note_ids.contains(&n.id.as_str()));
    lean_fc.edges.retain(|e| !note_ids.contains(&e.from.as_str()) && !note_ids.contains(&e.to.as_str()));
    for sg in &mut lean_fc.subgraphs {
        sg.nodes.retain(|n| !note_ids.contains(&n.as_str()));
    }
    let mut lean = layout_flowchart(&lean_fc, theme, opts, m);
    lean.kind = "state".into();
    let before = lean.content_bounds();
    if notes.iter().all(|(n, e)| place(&mut lean, n.clone(), e.clone())) {
        refit(&mut lean, before);
        return lean;
    }

    // Fallback: notes stay where the layered layout put them unless their spot is free.
    let before = full.content_bounds();
    for (n, e) in notes.iter().cloned() {
        if !place(&mut full, n.clone(), e.clone()) {
            full.nodes.push(n);
            full.edges.push(e);
        }
    }
    refit(&mut full, before);
    full
}

/// Remove note nodes and their connectors from the scene.
fn take_notes(scene: &mut Scene) -> Vec<(SceneNode, SceneEdge)> {
    let mut out = Vec::new();
    while let Some(ni) = scene.nodes.iter().position(|n| n.shape == NodeShape::Note) {
        let n = scene.nodes.remove(ni);
        if let Some(ei) = scene.edges.iter().position(|e| e.from == n.id || e.to == n.id) {
            let e = scene.edges.remove(ei);
            out.push((n, e));
        }
    }
    out
}

/// Put a note beside its state if there is room. Returns false (and changes
/// nothing) when neither side is free.
fn place(scene: &mut Scene, mut note: SceneNode, mut edge: SceneEdge) -> bool {
    let left = edge.from == note.id;
    let target = if left { &edge.to } else { &edge.from };
    let Some(ti) = scene.nodes.iter().position(|n| &n.id == target) else { return false };
    let t = scene.nodes[ti].rect();
    let size = note.size;
    let cy = t.y + t.h / 2.0;
    let spot = |left: bool| {
        let cx = if left { t.x - NOTE_GAP - size.w / 2.0 } else { t.right() + NOTE_GAP + size.w / 2.0 };
        (left, cx, Rect::new(cx - size.w / 2.0, cy - size.h / 2.0, size.w, size.h))
    };
    let Some((left, cx, r)) = [spot(left), spot(!left)].into_iter().find(|(_, _, r)| free(scene, r, ti)) else {
        return false;
    };
    let c = Point::new(cx, cy);
    note.center = c;
    note.label.center = c;
    let (a, b) = if left { (r.right(), t.x) } else { (t.right(), r.x) };
    edge.path = vec![PathCmd::MoveTo(Point::new(a, cy)), PathCmd::LineTo(Point::new(b, cy))];
    edge.heads.clear();
    edge.label = None;
    scene.nodes.push(note);
    scene.edges.push(edge);
    true
}

/// Refit the canvas to the drawing, keeping the margins it had at `before`.
fn refit(scene: &mut Scene, before: Option<Rect>) {
    let (Some(before), Some(after)) = (before, scene.content_bounds()) else { return };
    let (mr, mb) = (scene.width - before.right(), scene.height - before.bottom());
    scene.translate(before.x - after.x, before.y - after.y);
    scene.width = before.x + after.w + mr;
    scene.height = before.y + after.h + mb;
}

/// Whether `r` (with a small clearance) touches no node other than `target`,
/// no cluster border, edge or edge label.
fn free(scene: &Scene, r: &Rect, target: usize) -> bool {
    let pad = 10.0;
    let big = Rect::new(r.x - pad, r.y - pad, r.w + 2.0 * pad, r.h + 2.0 * pad);
    let hits = |o: &Rect| big.x < o.right() && o.x < big.right() && big.y < o.bottom() && o.y < big.bottom();
    for (i, n) in scene.nodes.iter().enumerate() {
        if i != target && hits(&n.rect()) {
            return false;
        }
    }
    let t = scene.nodes[target].rect();
    for c in &scene.clusters {
        let inside = |q: &Rect| {
            q.x >= c.rect.x && q.right() <= c.rect.right() && q.y >= c.rect.y && q.bottom() <= c.rect.bottom()
        };
        // The note must stay on the same side of every cluster border as its state.
        if inside(&t) != inside(r) || (!inside(r) && hits(&c.rect)) {
            return false;
        }
        if inside(r) && hits(&c.title_rect()) {
            return false;
        }
    }
    for e in &scene.edges {
        if e.label.as_ref().is_some_and(|l| hits(&l.rect)) {
            return false;
        }
        let mut prev: Option<Point> = None;
        for cmd in &e.path {
            let p = cmd.end();
            if let Some(q) = prev {
                let seg = Rect::new(q.x.min(p.x), q.y.min(p.y), (q.x - p.x).abs(), (q.y - p.y).abs());
                if hits(&seg) {
                    return false;
                }
            }
            prev = Some(p);
        }
    }
    true
}
