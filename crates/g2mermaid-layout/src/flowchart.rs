//! Flowchart AST -> layered engine input -> styled [`Scene`].

use crate::layered::{self, InCluster, InEdge, InNode, Input};
use crate::LayoutOptions;
use g2mermaid_core::flowchart::{ArrowHead, Flowchart, LineStyle, StyleDecls};
use g2mermaid_core::geom::{Point, Rect, Size};
use g2mermaid_core::scene::{
    EdgeHead, EdgeLabel, Paint, PathCmd, Scene, SceneCluster, SceneEdge, SceneNode, TextBlock,
};
use g2mermaid_core::text::TextMeasurer;
use g2mermaid_core::theme::Theme;
use std::collections::HashMap;

/// Lay out a flowchart and resolve its styles into a scene.
pub fn layout_flowchart(fc: &Flowchart, theme: &Theme, opts: &LayoutOptions, m: &TextMeasurer) -> Scene {
    let fs = theme.font_size;
    let lh = m.line_height(fs);
    let text_block = |text: &str, color: &str, size: f64, bold: bool| -> TextBlock {
        let lines: Vec<String> = text.split('\n').map(|s| s.to_string()).collect();
        let sz = m.measure(&lines, size);
        TextBlock {
            lines,
            center: Point::default(),
            font_family: theme.font_family.clone(),
            font_size: size,
            color: color.to_string(),
            bold,
            line_height: m.line_height(size),
            ascent: m.ascent(size),
            size: sz,
        }
    };

    // --- nodes ---
    let node_idx: HashMap<&str, usize> = fc.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let mut node_cluster: Vec<Option<usize>> = vec![None; fc.nodes.len()];
    for (si, sg) in fc.subgraphs.iter().enumerate() {
        for id in &sg.nodes {
            if let Some(&i) = node_idx.get(id.as_str()) {
                node_cluster[i] = Some(si);
            }
        }
    }
    let mut scene_nodes = Vec::with_capacity(fc.nodes.len());
    let mut in_nodes = Vec::with_capacity(fc.nodes.len());
    for (i, n) in fc.nodes.iter().enumerate() {
        let decls = node_decls(fc, &n.classes, &n.style);
        let paint = Paint {
            fill: decl(&decls, "fill").unwrap_or(&theme.node_fill).to_string(),
            fill_opacity: decl(&decls, "fill-opacity").and_then(num).unwrap_or(1.0),
            stroke: decl(&decls, "stroke").unwrap_or(&theme.node_stroke).to_string(),
            stroke_width: decl(&decls, "stroke-width").and_then(num).unwrap_or(theme.node_stroke_width),
            dash: decl(&decls, "stroke-dasharray").map(str::to_string),
        };
        let color = decl(&decls, "color").unwrap_or(&theme.node_text);
        let bold = decl(&decls, "font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
        let size = decl(&decls, "font-size").and_then(num).unwrap_or(fs);
        let label = text_block(&n.label, color, size, bold);
        let text_size = if n.label.is_empty() { Size::new(0.0, lh) } else { label.size };
        let node_size = n.shape.size_for(text_size, opts.node_padding);
        let node_size = Size::new(node_size.w.max(30.0), node_size.h);
        in_nodes.push(InNode { size: node_size, shape: n.shape, cluster: node_cluster[i] });
        scene_nodes.push(SceneNode {
            id: n.id.clone(),
            shape: n.shape,
            center: Point::default(),
            size: node_size,
            paint,
            label,
            classes: n.classes.clone(),
            corner_radius: theme.node_corner_radius,
        });
    }

    // --- clusters ---
    let mut cluster_titles = Vec::new();
    let mut in_clusters = Vec::new();
    for sg in &fc.subgraphs {
        let tb = text_block(&sg.title, &theme.cluster_text, fs, false);
        let title =
            if sg.title.trim().is_empty() { Size::new(0.0, 0.0) } else { Size::new(tb.size.w + 8.0, tb.size.h + 2.0) };
        in_clusters.push(InCluster { parent: sg.parent, title });
        cluster_titles.push(tb);
    }

    // --- edges ---
    // Representative node for a cluster endpoint: its first member (depth-first).
    let rep = |si: usize| -> Option<usize> {
        let mut stack = vec![si];
        while let Some(c) = stack.pop() {
            if let Some(id) = fc.subgraphs[c].nodes.first() {
                return node_idx.get(id.as_str()).copied();
            }
            let mut kids: Vec<usize> = (0..fc.subgraphs.len()).filter(|&k| fc.subgraphs[k].parent == Some(c)).collect();
            kids.reverse();
            stack.extend(kids);
        }
        None
    };
    let resolve = |id: &str| -> Option<(usize, Option<usize>)> {
        if let Some(&i) = node_idx.get(id) {
            return Some((i, None));
        }
        let si = fc.subgraph_index(id)?;
        Some((rep(si)?, Some(si)))
    };
    let mut in_edges = Vec::new();
    let mut edge_src = Vec::new(); // index into fc.edges
    let mut label_blocks = Vec::new();
    for (ei, e) in fc.edges.iter().enumerate() {
        let (Some((from, fcl)), Some((to, tcl))) = (resolve(&e.from), resolve(&e.to)) else { continue };
        if from == to && (fcl.is_some() || tcl.is_some()) {
            continue; // edge between a cluster and its own member
        }
        let decls: StyleDecls = fc.default_link_style.iter().chain(e.style.iter()).cloned().collect();
        let color = decl(&decls, "color").unwrap_or(&theme.edge_text).to_string();
        let label = e.label.as_ref().filter(|l| !l.trim().is_empty()).map(|l| text_block(l, &color, fs, false));
        let label_size = label
            .as_ref()
            .map(|t| Size::new(t.size.w + 2.0 * opts.label_padding.w, t.size.h + 2.0 * opts.label_padding.h));
        let minlen = e.length.max(1) + usize::from(label_size.is_some() && from != to);
        in_edges.push(InEdge { from, to, minlen, label: label_size, from_cluster: fcl, to_cluster: tcl });
        edge_src.push(ei);
        label_blocks.push(label);
    }

    let input = Input { direction: fc.direction, nodes: in_nodes, edges: in_edges, clusters: in_clusters };
    let out = layered::layout(&input, &opts.spacing);

    for (i, n) in scene_nodes.iter_mut().enumerate() {
        n.size = out.sizes[i];
        n.center = out.nodes[i];
        n.label.center = out.nodes[i];
    }

    // Every point where an edge crosses a horizontal line, to keep titles clear of edges.
    let crossings_at = |y: f64| -> Vec<f64> {
        let mut xs = Vec::new();
        for oe in &out.edges {
            for w in oe.path.windows(2) {
                let (a, b) = (w[0].end(), w[1].end());
                if (a.y - y) * (b.y - y) <= 0.0 && (a.y - b.y).abs() > 1e-9 {
                    xs.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
                }
            }
        }
        xs
    };
    let mut clusters = Vec::new();
    // Parents first so children draw on top.
    let mut corder: Vec<usize> = (0..fc.subgraphs.len()).collect();
    let depth = |mut c: usize| {
        let mut d = 0;
        while let Some(p) = fc.subgraphs[c].parent {
            d += 1;
            c = p;
        }
        d
    };
    corder.sort_by_key(|&c| depth(c));
    for c in corder {
        let Some(rect) = out.clusters[c] else { continue };
        let sg = &fc.subgraphs[c];
        let decls = node_decls(fc, &sg.classes, &sg.style);
        let mut title = cluster_titles[c].clone();
        if let Some(col) = decl(&decls, "color") {
            title.color = col.to_string();
        }
        let th = input.clusters[c].title.h;
        // Left, center or right of the top band: whichever no edge (or the fewest) crosses.
        let ty = rect.y + (opts.spacing.cluster_pad + th) / 2.0;
        let inset = opts.spacing.cluster_pad * 0.6 + title.size.w / 2.0;
        let xs = crossings_at(ty);
        let half = title.size.w / 2.0 + 4.0;
        let tx = [rect.x + inset, rect.x + rect.w / 2.0, rect.right() - inset]
            .into_iter()
            .min_by_key(|&cx| xs.iter().filter(|&&x| (x - cx).abs() < half).count())
            .unwrap();
        title.center = Point::new(tx, ty);
        clusters.push(SceneCluster {
            id: sg.id.clone(),
            rect,
            paint: Paint {
                fill: decl(&decls, "fill").unwrap_or(&theme.cluster_fill).to_string(),
                fill_opacity: decl(&decls, "fill-opacity").and_then(num).unwrap_or(if decl(&decls, "fill").is_some() {
                    1.0
                } else {
                    theme.cluster_fill_opacity
                }),
                stroke: decl(&decls, "stroke").unwrap_or(&theme.cluster_stroke).to_string(),
                stroke_width: decl(&decls, "stroke-width").and_then(num).unwrap_or(theme.cluster_stroke_width),
                dash: decl(&decls, "stroke-dasharray").map(str::to_string),
            },
            corner_radius: theme.cluster_corner_radius,
            title,
            title_background: theme.edge_label_background.clone(),
            title_background_opacity: theme.edge_label_background_opacity,
            classes: sg.classes.clone(),
        });
    }

    let mut edges = Vec::new();
    for (k, oe) in out.edges.into_iter().enumerate() {
        let e = &fc.edges[edge_src[k]];
        let decls: StyleDecls = fc.default_link_style.iter().chain(e.style.iter()).cloned().collect();
        let base_w = decl(&decls, "stroke-width").and_then(num).unwrap_or(theme.edge_stroke_width);
        let width = if e.line == LineStyle::Thick { base_w * 2.2 } else { base_w };
        let paint = Paint {
            fill: "none".into(),
            fill_opacity: 1.0,
            stroke: decl(&decls, "stroke").unwrap_or(&theme.edge_stroke).to_string(),
            stroke_width: width,
            dash: decl(&decls, "stroke-dasharray").map(str::to_string).or_else(|| {
                (e.line == LineStyle::Dotted).then(|| format!("{} {}", 3.0 * base_w.max(1.0), 3.0 * base_w.max(1.0)))
            }),
        };
        let mut path = oe.path;
        let mut heads = Vec::new();
        let hs = head_size(width);
        if e.head_end != ArrowHead::None {
            let tip = path.last().unwrap().end();
            let cut = shorten(e.head_end, hs);
            shorten_end(&mut path, oe.end_dir, cut);
            heads.push(EdgeHead { kind: e.head_end, tip, dir: oe.end_dir, size: hs });
        }
        if e.head_start != ArrowHead::None {
            let tip = path[0].end();
            let cut = shorten(e.head_start, hs);
            shorten_start(&mut path, oe.start_dir, cut);
            heads.push(EdgeHead { kind: e.head_start, tip, dir: oe.start_dir.scale(-1.0), size: hs });
        }
        let label = match (label_blocks[k].clone(), oe.label_center) {
            (Some(mut t), Some(c)) => {
                t.center = c;
                let s = Size::new(t.size.w + 2.0 * opts.label_padding.w, t.size.h + 2.0 * opts.label_padding.h);
                Some(EdgeLabel {
                    text: t,
                    rect: Rect::from_center(c, s),
                    background: theme.edge_label_background.clone(),
                    background_opacity: theme.edge_label_background_opacity,
                })
            }
            _ => None,
        };
        edges.push(SceneEdge {
            from: e.from.clone(),
            to: e.to.clone(),
            path,
            paint,
            heads,
            visible: e.line != LineStyle::Invisible,
            label,
        });
    }

    Scene {
        width: out.width,
        height: out.height,
        background: theme.background.clone(),
        clusters,
        edges,
        nodes: scene_nodes,
    }
}

/// Arrowhead length for a stroke width.
fn head_size(stroke_width: f64) -> f64 {
    7.0 + stroke_width * 1.8
}

/// How much of the line the head replaces.
fn shorten(kind: ArrowHead, size: f64) -> f64 {
    match kind {
        ArrowHead::Arrow => size * 0.85,
        ArrowHead::Circle => size * 0.9,
        ArrowHead::Cross => size * 0.4,
        ArrowHead::None => 0.0,
    }
}

fn shorten_end(path: &mut [PathCmd], dir: Point, d: f64) {
    let off = dir.scale(-d);
    if let Some(last) = path.last_mut() {
        *last = match *last {
            PathCmd::LineTo(p) => PathCmd::LineTo(p.add(off)),
            PathCmd::QuadTo(c, p) => PathCmd::QuadTo(c, p.add(off)),
            PathCmd::CubicTo(c1, c2, p) => PathCmd::CubicTo(c1, c2.add(off), p.add(off)),
            PathCmd::MoveTo(p) => PathCmd::MoveTo(p),
        };
    }
}

fn shorten_start(path: &mut [PathCmd], dir: Point, d: f64) {
    let off = dir.scale(d);
    if let PathCmd::MoveTo(p) = path[0] {
        path[0] = PathCmd::MoveTo(p.add(off));
    }
    if let Some(PathCmd::CubicTo(c1, c2, p)) = path.get(1).copied() {
        path[1] = PathCmd::CubicTo(c1.add(off), c2, p);
    }
}

/// Declarations for an element: `classDef default`, then its classes, then inline styles.
fn node_decls(fc: &Flowchart, classes: &[String], style: &StyleDecls) -> StyleDecls {
    let mut out = Vec::new();
    if let Some(d) = fc.class_def("default") {
        out.extend(d.iter().cloned());
    }
    for c in classes {
        if let Some(d) = fc.class_def(c) {
            out.extend(d.iter().cloned());
        }
    }
    out.extend(style.iter().cloned());
    out
}

/// Last value for `key` (later declarations win).
fn decl<'a>(decls: &'a StyleDecls, key: &str) -> Option<&'a str> {
    decls.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn num(v: &str) -> Option<f64> {
    v.trim().trim_end_matches("px").trim().parse().ok()
}
