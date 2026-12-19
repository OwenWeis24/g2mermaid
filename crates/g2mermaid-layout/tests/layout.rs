use g2mermaid_core::{Diagram, TextMeasurer, Theme};
use g2mermaid_layout::{layout_flowchart, EdgeStyle, LayoutOptions};

fn scene(src: &str, style: EdgeStyle) -> g2mermaid_core::Scene {
    let Diagram::Flowchart(fc) = g2mermaid_parse::parse(src).unwrap().diagram;
    let mut o = LayoutOptions::default();
    o.spacing.edge_style = style;
    layout_flowchart(&fc, &Theme::light(), &o, &TextMeasurer::default_font())
}

const SAMPLES: &[&str] = &[
    "graph TD\nA-->B\nA-->C\nB-->D\nC-->D",
    "graph LR\nA[Start] --> B{Ok?}\nB -->|yes| C[Done]\nB -->|no| D[Retry]\nD --> A",
    "flowchart TB\n c1-->a2\n subgraph one\n a1-->a2\n end\n subgraph two\n b1-->b2\n end\n subgraph three\n c1-->c2\n end\n one --> two\n three --> two\n two --> c2",
    "graph BT\nA-->B-->C-->A\nC-->C",
    "flowchart RL\nA & B & C --> D & E\nE --> F\nsubgraph S [Group]\n direction LR\n D\n E\nend",
];

#[test]
fn no_node_overlaps_and_inside_canvas() {
    for style in [EdgeStyle::Orthogonal, EdgeStyle::Curved, EdgeStyle::Straight] {
        for src in SAMPLES {
            let s = scene(src, style);
            for (i, a) in s.nodes.iter().enumerate() {
                let ra = a.rect();
                assert!(
                    ra.x >= 0.0 && ra.y >= 0.0 && ra.right() <= s.width + 0.01 && ra.bottom() <= s.height + 0.01,
                    "{src}: node {} outside canvas",
                    a.id
                );
                for b in &s.nodes[i + 1..] {
                    assert!(!ra.overlaps(&b.rect(), 0.5), "{src}: nodes {} and {} overlap", a.id, b.id);
                }
            }
        }
    }
}

#[test]
fn clusters_contain_their_nodes_and_exclude_others() {
    let src = SAMPLES[2];
    let s = scene(src, EdgeStyle::Orthogonal);
    let Diagram::Flowchart(fc) = g2mermaid_parse::parse(src).unwrap().diagram;
    for c in &s.clusters {
        let sg = fc.subgraphs.iter().find(|g| g.id == c.id).unwrap();
        for n in &s.nodes {
            let inside = sg.nodes.contains(&n.id);
            let r = n.rect();
            if inside {
                assert!(
                    r.x >= c.rect.x && r.right() <= c.rect.right() && r.y >= c.rect.y && r.bottom() <= c.rect.bottom(),
                    "{} not inside {}",
                    n.id,
                    c.id
                );
            } else {
                assert!(!r.overlaps(&c.rect, 0.5), "{} overlaps cluster {}", n.id, c.id);
            }
        }
    }
    for (i, a) in s.clusters.iter().enumerate() {
        for b in &s.clusters[i + 1..] {
            assert!(!a.rect.overlaps(&b.rect, 0.5), "clusters {} and {} overlap", a.id, b.id);
        }
    }
}

#[test]
fn labels_do_not_overlap_nodes() {
    let s = scene(SAMPLES[1], EdgeStyle::Orthogonal);
    for e in &s.edges {
        if let Some(l) = &e.label {
            for n in &s.nodes {
                assert!(!l.rect.overlaps(&n.rect(), 0.5), "label overlaps {}", n.id);
            }
        }
    }
}

#[test]
fn deterministic() {
    for src in SAMPLES {
        assert_eq!(scene(src, EdgeStyle::Orthogonal), scene(src, EdgeStyle::Orthogonal));
    }
}

#[test]
fn edges_start_and_end_on_node_outlines() {
    let s = scene("graph TD\nA[Alpha]-->B[Beta]", EdgeStyle::Orthogonal);
    let e = &s.edges[0];
    let a = s.nodes[0].rect();
    let start = e.path[0].end();
    assert!((start.y - a.bottom()).abs() < 0.5, "starts at {start:?}, node bottom {}", a.bottom());
    let tip = e.heads[0].tip;
    let b = s.nodes[1].rect();
    assert!((tip.y - b.y).abs() < 0.5);
}

#[test]
fn straight_chains_are_aligned_and_equal_width() {
    let src = "flowchart TD\nA[Start here] --> B[x] --> C[A much longer label] --> D[y]\nA --> E[side]";
    let s = scene(src, EdgeStyle::Orthogonal);
    let get = |id: &str| s.nodes.iter().find(|n| n.id == id).unwrap().rect();
    let (b, c, d) = (get("B"), get("C"), get("D"));
    for r in [c, d] {
        assert!((r.x - b.x).abs() < 0.01 && (r.w - b.w).abs() < 0.01, "chain drifted: {b:?} vs {r:?}");
    }
}

#[test]
fn self_contained_subgraph_uses_its_own_direction() {
    let src = "flowchart TB\nX --> S\nsubgraph S\n direction LR\n a --> b --> c\nend\nS --> Y";
    let s = scene(src, EdgeStyle::Orthogonal);
    let get = |id: &str| s.nodes.iter().find(|n| n.id == id).unwrap().center;
    let (a, b, c, x, y) = (get("a"), get("b"), get("c"), get("X"), get("Y"));
    assert!((a.y - b.y).abs() < 0.01 && (b.y - c.y).abs() < 0.01, "members not in a row");
    assert!(a.x < b.x && b.x < c.x);
    assert!(x.y < a.y && a.y < y.y, "outer flow should stay top to bottom");
    // A link into the subgraph's insides makes Mermaid (and us) ignore its direction.
    let s2 = scene("flowchart TB\nX --> b\nsubgraph S\n direction LR\n a --> b\nend", EdgeStyle::Orthogonal);
    let g2 = |id: &str| s2.nodes.iter().find(|n| n.id == id).unwrap().center;
    assert!(g2("a").y < g2("b").y);
}

#[test]
fn long_labels_wrap() {
    let s = scene(
        "flowchart LR\nA[This is a rather long label that should certainly wrap onto several lines]",
        EdgeStyle::Orthogonal,
    );
    let n = &s.nodes[0];
    assert!(n.label.lines.len() >= 3 && n.label.size.w <= 200.01);
}
