//! A direction-agnostic layered ("Sugiyama-style") graph layout engine.
//!
//! The engine works in abstract coordinates: the **rank axis** runs along the
//! flow (down for `TB`) and the **cross axis** runs across it. Only the final
//! step maps abstract coordinates onto the physical direction.
//!
//! Phases (see docs/ARCHITECTURE.md for the reasoning behind each):
//!
//! 1. **Cycle removal**: DFS; back edges are laid out reversed and drawn back.
//! 2. **Ranking**: longest path from sources, then nodes with more out- than
//!    in-edges are pulled down toward their successors (shorter edges).
//! 3. **Normalization**: edges spanning several ranks get dummy vertices; a
//!    labelled edge gets a label vertex sized like its label in a middle rank,
//!    so labels reserve real space and never overlap anything.
//! 4. **Ordering**: barycenter sweeps down and up, keeping the order with the
//!    fewest crossings, then adjacent transposes. Ordering is cluster-aware:
//!    each layer is sorted hierarchically so a cluster's vertices stay contiguous,
//!    and sibling clusters keep one consistent order in every layer.
//! 5. **Cross-axis positions**: a separation-constraint graph (neighbors in a
//!    layer, plus cluster border vertices shared by every layer a cluster spans)
//!    is packed, then refined iteratively toward neighbor positions with node,
//!    and whole-cluster block, moves that never break a constraint.
//! 6. **Ports and tracks**: several edges on one side of a node get spread
//!    ports; horizontal edge segments in each gap between ranks are assigned
//!    to separate tracks so they never overlap.
//! 7. **Rank-axis positions**: gaps grow to fit tracks and cluster padding/titles.
//! 8. **Routing**: orthogonal (rounded corners), smooth curves, or straight lines.

use g2mermaid_core::flowchart::Direction;
use g2mermaid_core::geom::{segment_rect_intersection, Point, Rect, Size};
use g2mermaid_core::scene::PathCmd;
use g2mermaid_core::shape::NodeShape;
use std::collections::HashMap;

/// How edges are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EdgeStyle {
    /// Horizontal and vertical segments with rounded corners.
    #[default]
    Orthogonal,
    /// Smooth cubic curves that leave and enter nodes along the flow.
    Curved,
    /// Straight segments between consecutive ranks.
    Straight,
}

impl EdgeStyle {
    pub fn parse(s: &str) -> Option<EdgeStyle> {
        match s.to_ascii_lowercase().as_str() {
            "orthogonal" | "ortho" | "step" => Some(EdgeStyle::Orthogonal),
            "curved" | "curve" | "smooth" | "basis" => Some(EdgeStyle::Curved),
            "straight" | "linear" | "line" => Some(EdgeStyle::Straight),
            _ => None,
        }
    }
}

/// Spacing knobs, all in px.
#[derive(Debug, Clone, PartialEq)]
pub struct Spacing {
    /// Space between neighboring nodes in a rank.
    pub node_sep: f64,
    /// Minimum space between ranks.
    pub rank_sep: f64,
    /// Space between parallel edges (and between an edge and a node).
    pub edge_sep: f64,
    /// Padding inside cluster boxes.
    pub cluster_pad: f64,
    /// Minimum distance between horizontal edge tracks in a gap.
    pub track_sep: f64,
    /// Corner radius of orthogonal edge bends.
    pub corner_radius: f64,
    /// How far a self-loop sticks out of its node.
    pub loop_size: f64,
    /// Empty border around the whole drawing.
    pub margin: f64,
    pub edge_style: EdgeStyle,
    /// Give boxes in a straight chain (one edge in, one edge out) the same
    /// cross-axis size, so columns read as tidy, consistent stacks.
    pub equalize_chains: bool,
}

impl Default for Spacing {
    fn default() -> Self {
        Spacing {
            node_sep: 36.0,
            rank_sep: 44.0,
            edge_sep: 14.0,
            cluster_pad: 14.0,
            track_sep: 9.0,
            corner_radius: 6.0,
            loop_size: 18.0,
            margin: 12.0,
            edge_style: EdgeStyle::Orthogonal,
            equalize_chains: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InNode {
    /// Physical size.
    pub size: Size,
    pub shape: NodeShape,
    pub cluster: Option<usize>,
    /// Never resized (chain width equalization skips it).
    pub fixed: bool,
}

#[derive(Debug, Clone)]
pub struct InEdge {
    pub from: usize,
    pub to: usize,
    pub minlen: usize,
    /// Physical size of the label box, if any.
    pub label: Option<Size>,
    /// Set when the edge was written to a cluster; the route is clipped at its box.
    pub from_cluster: Option<usize>,
    pub to_cluster: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct InCluster {
    pub parent: Option<usize>,
    /// Physical size of the title (zero for none).
    pub title: Size,
    /// Own flow direction (`direction LR` inside a subgraph). Honored when the
    /// cluster is self-contained: no edge links its insides with the outside
    /// (edges to the cluster itself are fine). Otherwise ignored, as in Mermaid.
    pub direction: Option<Direction>,
}

#[derive(Debug, Clone)]
pub struct Input {
    pub direction: Direction,
    pub nodes: Vec<InNode>,
    pub edges: Vec<InEdge>,
    pub clusters: Vec<InCluster>,
}

pub struct OutEdge {
    pub path: Vec<PathCmd>,
    /// Unit direction of travel at the start (pointing out of the source).
    pub start_dir: Point,
    /// Unit direction of travel at the end (pointing into the target).
    pub end_dir: Point,
    pub label_center: Option<Point>,
}

pub struct Output {
    pub nodes: Vec<Point>,
    pub edges: Vec<OutEdge>,
    /// Final node sizes (nodes in a straight chain may have been widened to match).
    pub sizes: Vec<Size>,
    /// `None` for clusters with no members (not drawn).
    pub clusters: Vec<Option<Rect>>,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Real(usize),
    Dummy,
    Label,
    Border { cluster: usize, left: bool },
}

#[derive(Debug, Clone)]
struct V {
    kind: Kind,
    rank: usize,
    /// Size along the cross axis.
    cross: f64,
    /// Size along the rank axis.
    thick: f64,
    cluster: Option<usize>,
    /// Extra room on the cross+ side (self-loops).
    right_extra: f64,
}

/// (edge, segment) -> (offset at the upper vertex, offset at the lower vertex).
type Ports = HashMap<(usize, usize), (f64, f64)>;
/// (edge, segment) -> track index; `(usize::MAX, gap)` -> number of tracks in that gap.
type Tracks = HashMap<(usize, usize), f64>;
/// A horizontal segment on a track: (lo, hi, source port key, target port key).
type TrackSeg = (f64, f64, (usize, i64), (usize, i64));

struct Engine<'a> {
    inp: &'a Input,
    sp: &'a Spacing,
    dir: Direction,
    vs: Vec<V>,
    layers: Vec<Vec<usize>>,
    pos: Vec<usize>,
    ups: Vec<Vec<usize>>,
    downs: Vec<Vec<usize>>,
    /// Per input edge: vertex chain in layered (top to bottom) order. Empty for self-loops.
    chains: Vec<Vec<usize>>,
    reversed: Vec<bool>,
    /// Per input edge: (from, to) node actually connected (differs for cluster endpoints).
    ends: Vec<(usize, usize)>,
    /// Path from the root to each cluster (inclusive).
    cchain: Vec<Vec<usize>>,
    span: Vec<Option<(usize, usize)>>,
    ckey: Vec<f64>,
    x: Vec<f64>,
    /// Physical node sizes (input sizes, possibly equalized along chains).
    sizes: Vec<Size>,
    y_rank: Vec<f64>,
    thick: Vec<f64>,
}

/// Lay out a graph.
pub fn layout(inp: &Input, sp: &Spacing) -> Output {
    match nested_candidate(inp) {
        Some(c) => layout_nested(inp, sp, c),
        None => layout_flat(inp, sp),
    }
}

/// True if cluster `k` is `c` or inside it.
fn within(inp: &Input, k: usize, c: usize) -> bool {
    let mut x = Some(k);
    while let Some(y) = x {
        if y == c {
            return true;
        }
        x = inp.clusters[y].parent;
    }
    false
}

/// How one edge relates to cluster `c`.
#[derive(PartialEq)]
enum Side {
    Inside,
    Outside,
    Crossing,
}

fn edge_side(inp: &Input, e: &InEdge, c: usize) -> Side {
    let member = |n: usize| inp.nodes[n].cluster.is_some_and(|k| within(inp, k, c));
    // An end is "inside" if it is a member node, or a cluster strictly inside `c`.
    // An end attached to `c` itself or to an enclosing cluster is outside.
    let inside = |n: usize, cl: Option<usize>| match cl {
        Some(k) => k != c && within(inp, k, c),
        None => member(n),
    };
    match (inside(e.from, e.from_cluster), inside(e.to, e.to_cluster)) {
        (true, true) => {
            let ok = |cl: Option<usize>| cl.map_or(true, |k| within(inp, k, c));
            if ok(e.from_cluster) && ok(e.to_cluster) {
                Side::Inside
            } else {
                Side::Crossing
            }
        }
        (false, false) => Side::Outside,
        _ => Side::Crossing,
    }
}

/// The outermost cluster whose own direction should be honored, if any.
fn nested_candidate(inp: &Input) -> Option<usize> {
    let depth = |mut c: usize| {
        let mut d = 0;
        while let Some(p) = inp.clusters[c].parent {
            d += 1;
            c = p;
        }
        d
    };
    let mut order: Vec<usize> = (0..inp.clusters.len()).collect();
    order.sort_by_key(|&c| depth(c));
    order.into_iter().find(|&c| {
        // Effective direction around `c`: the nearest enclosing cluster's own direction, else the diagram's.
        let mut around = inp.direction;
        let mut p = inp.clusters[c].parent;
        while let Some(k) = p {
            if let Some(d) = inp.clusters[k].direction {
                around = d;
                break;
            }
            p = inp.clusters[k].parent;
        }
        inp.clusters[c].direction.is_some_and(|d| d != around)
            && inp.nodes.iter().any(|n| n.cluster.is_some_and(|k| within(inp, k, c)))
            && inp.edges.iter().all(|e| edge_side(inp, e, c) != Side::Crossing)
    })
}

fn shift_cmd(c: PathCmd, d: Point) -> PathCmd {
    let t = |p: Point| Point::new(p.x + d.x, p.y + d.y);
    match c {
        PathCmd::MoveTo(p) => PathCmd::MoveTo(t(p)),
        PathCmd::LineTo(p) => PathCmd::LineTo(t(p)),
        PathCmd::QuadTo(a, p) => PathCmd::QuadTo(t(a), t(p)),
        PathCmd::CubicTo(a, b, p) => PathCmd::CubicTo(t(a), t(b), t(p)),
    }
}

/// Lay out cluster `c` on its own in its own direction, then the rest of the
/// graph with `c` as one fixed-size box, and put the two together.
fn layout_nested(inp: &Input, sp: &Spacing, c: usize) -> Output {
    let member = |n: usize| inp.nodes[n].cluster.is_some_and(|k| within(inp, k, c));
    // --- the cluster on its own ---
    let mut sub_of = vec![usize::MAX; inp.nodes.len()];
    let mut sub_nodes = Vec::new();
    for (i, n) in inp.nodes.iter().enumerate() {
        if member(i) {
            sub_of[i] = sub_nodes.len();
            sub_nodes.push(n.clone());
        }
    }
    let mut sub_clusters = inp.clusters.clone();
    sub_clusters[c].parent = None;
    let mut sub_edges = Vec::new();
    let mut sub_edge_ids = Vec::new();
    let mut par_edges = Vec::new();
    let mut par_edge_ids = Vec::new();
    for (ei, e) in inp.edges.iter().enumerate() {
        if edge_side(inp, e, c) == Side::Inside {
            sub_edges.push(InEdge { from: sub_of[e.from], to: sub_of[e.to], ..e.clone() });
            sub_edge_ids.push(ei);
        } else {
            par_edges.push(ei);
        }
    }
    let sub = Input {
        direction: inp.clusters[c].direction.unwrap_or(inp.direction),
        nodes: sub_nodes,
        edges: sub_edges,
        clusters: sub_clusters,
    };
    let sub_out = layout(&sub, sp);
    let box_rect = sub_out.clusters[c].expect("cluster with members has a box");

    // --- the rest, with the cluster as one box ---
    let mut par_of = vec![usize::MAX; inp.nodes.len()];
    let mut par_nodes = Vec::new();
    for (i, n) in inp.nodes.iter().enumerate() {
        if !member(i) {
            par_of[i] = par_nodes.len();
            par_nodes.push(n.clone());
        }
    }
    let proxy = par_nodes.len();
    par_nodes.push(InNode {
        size: Size::new(box_rect.w, box_rect.h),
        shape: NodeShape::Rect,
        cluster: inp.clusters[c].parent,
        fixed: true,
    });
    let map_end = |n: usize| if member(n) { proxy } else { par_of[n] };
    let gone = |cl: Option<usize>| cl.filter(|&k| !within(inp, k, c));
    par_edge_ids.extend(par_edges.iter().copied());
    let par = Input {
        direction: inp.direction,
        nodes: par_nodes,
        edges: par_edges
            .iter()
            .map(|&ei| {
                let e = &inp.edges[ei];
                InEdge {
                    from: map_end(e.from),
                    to: map_end(e.to),
                    from_cluster: gone(e.from_cluster),
                    to_cluster: gone(e.to_cluster),
                    ..e.clone()
                }
            })
            .collect(),
        clusters: inp.clusters.clone(),
    };
    let par_out = layout(&par, sp);

    // --- merge ---
    let center = par_out.nodes[proxy];
    let d = Point::new(center.x - (box_rect.x + box_rect.w / 2.0), center.y - (box_rect.y + box_rect.h / 2.0));
    let mut nodes = vec![Point::default(); inp.nodes.len()];
    let mut sizes = vec![Size::default(); inp.nodes.len()];
    for i in 0..inp.nodes.len() {
        if member(i) {
            let p = sub_out.nodes[sub_of[i]];
            nodes[i] = Point::new(p.x + d.x, p.y + d.y);
            sizes[i] = sub_out.sizes[sub_of[i]];
        } else {
            nodes[i] = par_out.nodes[par_of[i]];
            sizes[i] = par_out.sizes[par_of[i]];
        }
    }
    let mut edges: Vec<Option<OutEdge>> = (0..inp.edges.len()).map(|_| None).collect();
    for (k, oe) in par_out.edges.into_iter().enumerate() {
        edges[par_edge_ids[k]] = Some(oe);
    }
    for (k, oe) in sub_out.edges.into_iter().enumerate() {
        edges[sub_edge_ids[k]] = Some(OutEdge {
            path: oe.path.into_iter().map(|cmd| shift_cmd(cmd, d)).collect(),
            label_center: oe.label_center.map(|p| Point::new(p.x + d.x, p.y + d.y)),
            ..oe
        });
    }
    let clusters = (0..inp.clusters.len())
        .map(|k| {
            if within(inp, k, c) {
                sub_out.clusters[k].map(|r| Rect::new(r.x + d.x, r.y + d.y, r.w, r.h))
            } else {
                par_out.clusters[k]
            }
        })
        .collect();
    Output {
        nodes,
        edges: edges.into_iter().map(|e| e.expect("every edge laid out")).collect(),
        sizes,
        clusters,
        width: par_out.width,
        height: par_out.height,
    }
}

fn layout_flat(inp: &Input, sp: &Spacing) -> Output {
    let mut e = Engine {
        inp,
        sp,
        dir: inp.direction,
        vs: Vec::new(),
        layers: Vec::new(),
        pos: Vec::new(),
        ups: Vec::new(),
        downs: Vec::new(),
        chains: vec![Vec::new(); inp.edges.len()],
        reversed: vec![false; inp.edges.len()],
        ends: inp.edges.iter().map(|e| (e.from, e.to)).collect(),
        cchain: Vec::new(),
        span: Vec::new(),
        ckey: Vec::new(),
        x: Vec::new(),
        sizes: inp.nodes.iter().map(|n| n.size).collect(),
        y_rank: Vec::new(),
        thick: Vec::new(),
    };
    e.cluster_chains();
    let ranks = e.rank();
    e.build_vertices(&ranks);
    e.order();
    e.insert_borders();
    if sp.equalize_chains {
        e.equalize_chain_widths();
    }
    e.position_cross();
    let (ports, tracks) = e.ports_and_tracks();
    e.position_rank(&tracks);
    e.finish(&ports, &tracks)
}

// ---------- abstract <-> physical ----------

fn map_vec(dir: Direction, v: Point) -> Point {
    match dir {
        Direction::TB => Point::new(v.x, v.y),
        Direction::BT => Point::new(v.x, -v.y),
        Direction::LR => Point::new(v.y, v.x),
        Direction::RL => Point::new(-v.y, v.x),
    }
}

/// (cross, rank) sizes of a physical size.
fn abstract_size(dir: Direction, s: Size) -> (f64, f64) {
    if dir.is_horizontal() {
        (s.h, s.w)
    } else {
        (s.w, s.h)
    }
}

impl<'a> Engine<'a> {
    fn cluster_chains(&mut self) {
        let n = self.inp.clusters.len();
        self.cchain = (0..n)
            .map(|c| {
                let mut ch = vec![c];
                let mut cur = self.inp.clusters[c].parent;
                let mut guard = 0;
                while let Some(p) = cur {
                    ch.push(p);
                    cur = self.inp.clusters[p].parent;
                    guard += 1;
                    if guard > n {
                        break;
                    }
                }
                ch.reverse();
                ch
            })
            .collect();
    }

    fn lca(&self, a: Option<usize>, b: Option<usize>) -> Option<usize> {
        let (a, b) = (a?, b?);
        let (ca, cb) = (&self.cchain[a], &self.cchain[b]);
        let mut res = None;
        for (x, y) in ca.iter().zip(cb.iter()) {
            if x == y {
                res = Some(*x);
            } else {
                break;
            }
        }
        res
    }

    // ---------- phases 1-2: cycles and ranks ----------

    fn rank(&mut self) -> Vec<usize> {
        let n = self.inp.nodes.len();
        let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, e) in self.inp.edges.iter().enumerate() {
            if e.from != e.to {
                out[e.from].push(i);
            }
        }
        // DFS cycle removal (iterative), nodes in input order.
        let mut state = vec![0u8; n];
        for s in 0..n {
            if state[s] != 0 {
                continue;
            }
            let mut stack: Vec<(usize, usize)> = vec![(s, 0)];
            state[s] = 1;
            while let Some(&mut (v, ref mut k)) = stack.last_mut() {
                if *k < out[v].len() {
                    let ei = out[v][*k];
                    *k += 1;
                    let w = self.inp.edges[ei].to;
                    match state[w] {
                        0 => {
                            state[w] = 1;
                            stack.push((w, 0));
                        }
                        1 => self.reversed[ei] = true,
                        _ => {}
                    }
                } else {
                    state[v] = 2;
                    stack.pop();
                }
            }
        }
        // Oriented adjacency.
        let mut o_out: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        let mut o_in: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        for (i, e) in self.inp.edges.iter().enumerate() {
            if e.from == e.to {
                continue;
            }
            let (u, v) = if self.reversed[i] { (e.to, e.from) } else { (e.from, e.to) };
            let m = e.minlen.max(1);
            o_out[u].push((v, m));
            o_in[v].push((u, m));
        }
        // Kahn topological order.
        let mut indeg: Vec<usize> = o_in.iter().map(|v| v.len()).collect();
        let mut queue: std::collections::VecDeque<usize> = (0..n).filter(|&v| indeg[v] == 0).collect();
        let mut topo = Vec::with_capacity(n);
        while let Some(v) = queue.pop_front() {
            topo.push(v);
            for &(w, _) in &o_out[v] {
                indeg[w] -= 1;
                if indeg[w] == 0 {
                    queue.push_back(w);
                }
            }
        }
        let mut rank = vec![0usize; n];
        for &v in &topo {
            for &(w, m) in &o_out[v] {
                rank[w] = rank[w].max(rank[v] + m);
            }
        }
        // Edges written to a cluster constrain every member: `A --> cluster` puts
        // A above the whole cluster, `cluster --> B` puts B below all of it.
        let members = |c: usize| -> Vec<usize> {
            (0..n).filter(|&i| self.inp.nodes[i].cluster.is_some_and(|nc| self.cchain[nc].contains(&c))).collect()
        };
        let mut base: Vec<(usize, usize, usize)> = Vec::new();
        for (u, outs) in o_out.iter().enumerate() {
            for &(v, m) in outs {
                base.push((u, v, m));
            }
        }
        // Longest-path relaxation; `None` if the constraints contain a cycle.
        let relax = |cons: &[(usize, usize, usize)], start: &[usize]| -> Option<Vec<usize>> {
            let mut r = start.to_vec();
            for _ in 0..=n {
                let mut changed = false;
                for &(u, v, m) in cons {
                    if r[v] < r[u] + m {
                        r[v] = r[u] + m;
                        changed = true;
                    }
                }
                if !changed {
                    return Some(r);
                }
            }
            None
        };
        // Add each cluster edge's constraints only if they keep the graph acyclic.
        for (i, e) in self.inp.edges.iter().enumerate() {
            if e.from == e.to || self.reversed[i] || (e.from_cluster.is_none() && e.to_cluster.is_none()) {
                continue;
            }
            let srcs = e.from_cluster.map_or(vec![e.from], members);
            let dsts = e.to_cluster.map_or(vec![e.to], members);
            let mut group = Vec::new();
            for &a in &srcs {
                for &b in &dsts {
                    if a != b && !srcs.contains(&b) {
                        group.push((a, b, e.minlen.max(1)));
                    }
                }
            }
            let mut trial = base.clone();
            trial.extend(group.iter().copied());
            if let Some(r) = relax(&trial, &rank) {
                rank = r;
                base = trial;
                for &(u, v, m) in &group {
                    o_out[u].push((v, m));
                    o_in[v].push((u, m));
                }
            }
        }
        // Pull nodes toward their successors when that shortens more edges than it stretches.
        for _ in 0..2 {
            for &v in topo.iter().rev() {
                let outs = &o_out[v];
                if outs.is_empty() || outs.len() <= o_in[v].len() {
                    continue;
                }
                let lim = outs.iter().map(|&(w, m)| rank[w] - m).min().unwrap();
                if lim > rank[v] {
                    rank[v] = lim;
                }
            }
        }
        let min = rank.iter().copied().min().unwrap_or(0);
        rank.iter_mut().for_each(|r| *r -= min);
        // Effective endpoints: a cluster edge leaves from the cluster's lowest
        // member and enters its highest one.
        for (i, e) in self.inp.edges.iter().enumerate() {
            let pick = |c: usize, low: bool| -> Option<usize> {
                let ms = members(c);
                if low {
                    ms.into_iter().max_by_key(|&m| (rank[m], std::cmp::Reverse(m)))
                } else {
                    ms.into_iter().min_by_key(|&m| (rank[m], m))
                }
            };
            let mut from = e.from;
            let mut to = e.to;
            if !self.reversed[i] {
                if let Some(c) = e.from_cluster {
                    from = pick(c, true).unwrap_or(from);
                }
                if let Some(c) = e.to_cluster {
                    to = pick(c, false).unwrap_or(to);
                }
            }
            if from == to || rank[from] >= rank[to] {
                from = e.from;
                to = e.to;
            }
            self.ends[i] = (from, to);
        }
        rank
    }

    // ---------- phase 3: vertices, dummies, labels ----------

    fn build_vertices(&mut self, rank: &[usize]) {
        let dir = self.dir;
        let mut loop_extra = vec![0.0f64; self.inp.nodes.len()];
        for e in &self.inp.edges {
            if e.from == e.to {
                let lw = e.label.map_or(0.0, |s| abstract_size(dir, s).0 + 6.0);
                loop_extra[e.from] += self.sp.loop_size + lw;
            }
        }
        for (i, n) in self.inp.nodes.iter().enumerate() {
            let (c, t) = abstract_size(dir, n.size);
            self.vs.push(V {
                kind: Kind::Real(i),
                rank: rank[i],
                cross: c,
                thick: t,
                cluster: n.cluster,
                right_extra: loop_extra[i],
            });
        }
        for (ei, e) in self.inp.edges.iter().enumerate() {
            if e.from == e.to {
                continue;
            }
            let (f, t) = self.ends[ei];
            let (u, v) = if self.reversed[ei] { (t, f) } else { (f, t) };
            let (ru, rv) = (rank[u], rank[v]);
            let span = rv - ru;
            let cl = self.lca(self.inp.nodes[u].cluster, self.inp.nodes[v].cluster);
            let label_rank = e.label.filter(|_| span >= 2).map(|_| ru + span / 2);
            let mut chain = vec![u];
            for r in ru + 1..rv {
                let (kind, cross, thick) = if Some(r) == label_rank {
                    let (c, t) = abstract_size(dir, e.label.unwrap());
                    (Kind::Label, c, t)
                } else {
                    (Kind::Dummy, 0.0, 0.0)
                };
                self.vs.push(V { kind, rank: r, cross, thick, cluster: cl, right_extra: 0.0 });
                chain.push(self.vs.len() - 1);
            }
            chain.push(v);
            self.chains[ei] = chain;
        }
        let nr = self.vs.iter().map(|v| v.rank + 1).max().unwrap_or(0);
        self.layers = vec![Vec::new(); nr];
        for (i, v) in self.vs.iter().enumerate() {
            self.layers[v.rank].push(i);
        }
        self.ups = vec![Vec::new(); self.vs.len()];
        self.downs = vec![Vec::new(); self.vs.len()];
        for ch in &self.chains {
            for w in ch.windows(2) {
                self.downs[w[0]].push(w[1]);
                self.ups[w[1]].push(w[0]);
            }
        }
        // Cluster spans.
        let nc = self.inp.clusters.len();
        self.span = vec![None; nc];
        for v in &self.vs {
            if let Some(c) = v.cluster {
                for &a in &self.cchain[c] {
                    self.span[a] = Some(match self.span[a] {
                        None => (v.rank, v.rank),
                        Some((lo, hi)) => (lo.min(v.rank), hi.max(v.rank)),
                    });
                }
            }
        }
        self.ckey = vec![0.5; nc];
        self.pos = vec![0; self.vs.len()];
        self.refresh_pos();
    }

    fn refresh_pos(&mut self) {
        if self.pos.len() < self.vs.len() {
            self.pos.resize(self.vs.len(), 0);
        }
        for l in &self.layers {
            for (i, &v) in l.iter().enumerate() {
                self.pos[v] = i;
            }
        }
    }

    fn norm_pos(&self, v: usize) -> f64 {
        let len = self.layers[self.vs[v].rank].len();
        if len <= 1 {
            0.5
        } else {
            self.pos[v] as f64 / (len - 1) as f64
        }
    }

    // ---------- phase 4: ordering ----------

    /// The child of `level` (None = root) on the path to cluster `vc`, or None if `vc == level`.
    fn child_under(&self, level: Option<usize>, vc: Option<usize>) -> Option<usize> {
        let vc = vc?;
        let ch = &self.cchain[vc];
        match level {
            None => ch.first().copied(),
            Some(l) => {
                let i = ch.iter().position(|&c| c == l)?;
                ch.get(i + 1).copied()
            }
        }
    }

    fn update_ckeys(&mut self) {
        let nc = self.inp.clusters.len();
        let mut sum = vec![0.0; nc];
        let mut cnt = vec![0usize; nc];
        for v in 0..self.vs.len() {
            if let Some(c) = self.vs[v].cluster {
                let p = self.norm_pos(v);
                for &a in &self.cchain[c] {
                    sum[a] += p;
                    cnt[a] += 1;
                }
            }
        }
        for c in 0..nc {
            if cnt[c] > 0 {
                self.ckey[c] = sum[c] / cnt[c] as f64;
            }
        }
    }

    /// Sort `items` by `key`, keeping each cluster's items contiguous and ordering
    /// sibling clusters by their global key.
    fn arrange(&self, items: &[usize], level: Option<usize>, key: &[f64]) -> Vec<usize> {
        enum Ent {
            Item(usize),
            Group(usize, Vec<usize>),
        }
        let mut direct = Vec::new();
        let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
        for &v in items {
            match self.child_under(level, self.vs[v].cluster) {
                None => direct.push(v),
                Some(c) => match groups.iter_mut().find(|(g, _)| *g == c) {
                    Some((_, l)) => l.push(v),
                    None => groups.push((c, vec![v])),
                },
            }
        }
        let mut ents: Vec<(f64, f64, Ent)> = Vec::new();
        for v in direct {
            ents.push((key[v], self.pos[v] as f64, Ent::Item(v)));
        }
        for (c, l) in groups {
            ents.push((self.ckey[c], c as f64 * 1e-6 + 1e9, Ent::Group(c, l)));
        }
        ents.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.partial_cmp(&b.1).unwrap()));
        let mut out = Vec::with_capacity(items.len());
        for (_, _, e) in ents {
            match e {
                Ent::Item(v) => out.push(v),
                Ent::Group(c, l) => out.extend(self.arrange(&l, Some(c), key)),
            }
        }
        out
    }

    fn crossings(&self) -> usize {
        let mut total = 0;
        for r in 0..self.layers.len().saturating_sub(1) {
            let mut segs: Vec<(usize, usize)> = Vec::new();
            for &u in &self.layers[r] {
                for &w in &self.downs[u] {
                    segs.push((self.pos[u], self.pos[w]));
                }
            }
            segs.sort();
            for i in 0..segs.len() {
                for j in i + 1..segs.len() {
                    if segs[i].0 < segs[j].0 && segs[i].1 > segs[j].1 {
                        total += 1;
                    }
                }
            }
        }
        total
    }

    fn sweep(&mut self, down: bool) {
        self.update_ckeys();
        let nr = self.layers.len();
        let ranks: Vec<usize> = if down { (1..nr).collect() } else { (0..nr.saturating_sub(1)).rev().collect() };
        let mut key = vec![0.0; self.vs.len()];
        for r in ranks {
            for &v in &self.layers[r] {
                let nb = if down { &self.ups[v] } else { &self.downs[v] };
                key[v] = if nb.is_empty() {
                    self.norm_pos(v)
                } else {
                    nb.iter().map(|&n| self.norm_pos(n)).sum::<f64>() / nb.len() as f64
                };
            }
            let items = self.layers[r].clone();
            self.layers[r] = self.arrange(&items, None, &key);
            for (i, &v) in self.layers[r].iter().enumerate() {
                self.pos[v] = i;
            }
        }
    }

    fn pair_cross(&self, u: usize, v: usize) -> usize {
        let mut c = 0;
        for nbs in [(&self.ups[u], &self.ups[v]), (&self.downs[u], &self.downs[v])] {
            for &a in nbs.0 {
                for &b in nbs.1 {
                    if self.pos[a] > self.pos[b] {
                        c += 1;
                    }
                }
            }
        }
        c
    }

    fn transpose(&mut self) {
        for _ in 0..8 {
            let mut improved = false;
            for r in 0..self.layers.len() {
                for i in 0..self.layers[r].len().saturating_sub(1) {
                    let (u, v) = (self.layers[r][i], self.layers[r][i + 1]);
                    if self.vs[u].cluster != self.vs[v].cluster {
                        continue;
                    }
                    if self.pair_cross(v, u) < self.pair_cross(u, v) {
                        self.layers[r].swap(i, i + 1);
                        self.pos[u] = i + 1;
                        self.pos[v] = i;
                        improved = true;
                    }
                }
            }
            if !improved {
                break;
            }
        }
    }

    fn order(&mut self) {
        // Initial order: arrange creation order once so clusters are contiguous.
        self.update_ckeys();
        let key: Vec<f64> = (0..self.vs.len()).map(|v| self.norm_pos(v)).collect();
        for r in 0..self.layers.len() {
            let items = self.layers[r].clone();
            self.layers[r] = self.arrange(&items, None, &key);
        }
        self.refresh_pos();
        let mut best = self.layers.clone();
        let mut best_c = self.crossings();
        for it in 0..12 {
            if best_c == 0 {
                break;
            }
            self.sweep(it % 2 == 0);
            self.transpose();
            let c = self.crossings();
            if c < best_c {
                best_c = c;
                best = self.layers.clone();
            }
        }
        self.layers = best;
        self.refresh_pos();
        // Final consistent arrangement (one global sibling-cluster order).
        self.update_ckeys();
        let key: Vec<f64> = (0..self.vs.len()).map(|v| self.norm_pos(v)).collect();
        for r in 0..self.layers.len() {
            let items = self.layers[r].clone();
            self.layers[r] = self.arrange(&items, None, &key);
        }
        self.refresh_pos();
    }

    // ---------- borders ----------

    fn insert_borders(&mut self) {
        let nc = self.inp.clusters.len();
        let mut border = vec![(usize::MAX, usize::MAX); nc];
        for c in 0..nc {
            if self.span[c].is_some() {
                self.vs.push(V {
                    kind: Kind::Border { cluster: c, left: true },
                    rank: 0,
                    cross: 0.0,
                    thick: 0.0,
                    cluster: Some(c),
                    right_extra: 0.0,
                });
                let l = self.vs.len() - 1;
                self.vs.push(V {
                    kind: Kind::Border { cluster: c, left: false },
                    rank: 0,
                    cross: 0.0,
                    thick: 0.0,
                    cluster: Some(c),
                    right_extra: 0.0,
                });
                border[c] = (l, l + 1);
            }
        }
        for r in 0..self.layers.len() {
            let items = self.layers[r].clone();
            self.layers[r] = self.with_borders(&items, None, r, &border);
        }
    }

    fn with_borders(&self, items: &[usize], level: Option<usize>, r: usize, border: &[(usize, usize)]) -> Vec<usize> {
        let mut direct = Vec::new();
        let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
        for (c, cl) in self.inp.clusters.iter().enumerate() {
            if cl.parent == level && self.span[c].is_some_and(|(lo, hi)| lo <= r && r <= hi) {
                groups.push((c, Vec::new()));
            }
        }
        for &v in items {
            match self.child_under(level, self.vs[v].cluster) {
                None => direct.push(v),
                Some(c) => {
                    if let Some((_, l)) = groups.iter_mut().find(|(g, _)| *g == c) {
                        l.push(v)
                    }
                }
            }
        }
        let mut ents: Vec<(f64, usize, Option<usize>, Vec<usize>)> = Vec::new();
        for v in direct {
            ents.push((self.norm_pos(v), v, None, Vec::new()));
        }
        for (c, l) in groups {
            ents.push((self.ckey[c], usize::MAX - c, Some(c), l));
        }
        ents.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
        let mut out = Vec::new();
        for (_, v, c, l) in ents {
            match c {
                None => out.push(v),
                Some(c) => {
                    out.push(border[c].0);
                    out.extend(self.with_borders(&l, Some(c), r, border));
                    out.push(border[c].1);
                }
            }
        }
        out
    }

    // ---------- phase 5: cross-axis positions ----------

    /// Box-like nodes joined in a straight chain get the widest member's cross size.
    fn equalize_chain_widths(&mut self) {
        let n = self.vs.len();
        let boxy = |e: &Engine, v: usize| match e.vs[v].kind {
            Kind::Real(i) => {
                !e.inp.nodes[i].fixed
                    && !matches!(e.inp.nodes[i].shape, NodeShape::Circle | NodeShape::DoubleCircle | NodeShape::Rhombus)
            }
            _ => false,
        };
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(p: &mut [usize], mut v: usize) -> usize {
            while p[v] != v {
                p[v] = p[p[v]];
                v = p[v];
            }
            v
        }
        for u in 0..n {
            if !boxy(self, u) || self.downs[u].len() != 1 {
                continue;
            }
            let w = self.downs[u][0];
            if boxy(self, w) && self.ups[w].len() == 1 {
                let (a, b) = (find(&mut parent, u), find(&mut parent, w));
                parent[b] = a;
            }
        }
        let mut widest = vec![0.0f64; n];
        for v in 0..n {
            if boxy(self, v) {
                let r = find(&mut parent, v);
                widest[r] = widest[r].max(self.vs[v].cross);
            }
        }
        for v in 0..n {
            if let (true, Kind::Real(i)) = (boxy(self, v), self.vs[v].kind) {
                let c = widest[find(&mut parent, v)];
                self.vs[v].cross = c;
                let s = self.sizes[i];
                self.sizes[i] = if self.dir.is_horizontal() { Size::new(s.w, c) } else { Size::new(c, s.h) };
            }
        }
    }

    fn title_on_cross(&self) -> bool {
        self.dir.is_horizontal()
    }

    fn gap(&self, a: usize, b: usize) -> f64 {
        let sp = self.sp;
        let (ka, kb) = (self.vs[a].kind, self.vs[b].kind);
        let is_dummy = |k: Kind| matches!(k, Kind::Dummy);
        match (ka, kb) {
            (Kind::Border { cluster, left: true }, _) => {
                let title = if self.title_on_cross() { self.inp.clusters[cluster].title.h } else { 0.0 };
                let empty = matches!(kb, Kind::Border { cluster: c2, left: false } if c2 == cluster);
                sp.cluster_pad + title + if empty { sp.cluster_pad } else { 0.0 }
            }
            (_, Kind::Border { left: false, .. }) => sp.cluster_pad,
            (Kind::Border { left: false, .. }, Kind::Border { left: true, .. }) => sp.node_sep * 0.75,
            (Kind::Border { left: false, .. }, k) | (k, Kind::Border { left: true, .. }) => {
                if is_dummy(k) {
                    sp.edge_sep
                } else {
                    sp.node_sep * 0.75
                }
            }
            (k1, k2) if is_dummy(k1) || is_dummy(k2) => sp.edge_sep,
            _ => sp.node_sep,
        }
    }

    fn position_cross(&mut self) {
        let n = self.vs.len();
        let mut cons: HashMap<(usize, usize), f64> = HashMap::new();
        let mut order: Vec<(usize, usize)> = Vec::new();
        let mut add = |a: usize, b: usize, s: f64, cons: &mut HashMap<(usize, usize), f64>| {
            let e = cons.entry((a, b)).or_insert_with(|| {
                order.push((a, b));
                f64::MIN
            });
            *e = e.max(s);
        };
        for l in &self.layers {
            for w in l.windows(2) {
                let (a, b) = (w[0], w[1]);
                let s = self.vs[a].cross / 2.0 + self.vs[a].right_extra + self.vs[b].cross / 2.0 + self.gap(a, b);
                add(a, b, s, &mut cons);
            }
        }
        // Cluster boxes wide enough for their titles (title on the rank side).
        if !self.title_on_cross() {
            let mut lr: HashMap<usize, (usize, usize)> = HashMap::new();
            for (i, v) in self.vs.iter().enumerate() {
                if let Kind::Border { cluster, left } = v.kind {
                    let e = lr.entry(cluster).or_insert((0, 0));
                    if left {
                        e.0 = i
                    } else {
                        e.1 = i
                    }
                }
            }
            let mut keys: Vec<_> = lr.keys().copied().collect();
            keys.sort();
            for c in keys {
                let (l, r) = lr[&c];
                add(l, r, self.inp.clusters[c].title.w + 2.0 * self.sp.cluster_pad, &mut cons);
            }
        }
        let mut succ: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        let mut pred: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for (a, b) in order {
            let s = cons[&(a, b)];
            succ[a].push((b, s));
            pred[b].push((a, s));
        }
        // Topological order of the constraint DAG.
        let mut indeg: Vec<usize> = pred.iter().map(|p| p.len()).collect();
        let mut q: std::collections::VecDeque<usize> = (0..n).filter(|&v| indeg[v] == 0).collect();
        let mut topo = Vec::with_capacity(n);
        while let Some(v) = q.pop_front() {
            topo.push(v);
            for &(w, _) in &succ[v] {
                indeg[w] -= 1;
                if indeg[w] == 0 {
                    q.push_back(w);
                }
            }
        }
        if topo.len() < n {
            // Should not happen (sibling clusters are ordered consistently). Stay robust.
            let seen: std::collections::HashSet<usize> = topo.iter().copied().collect();
            topo.extend((0..n).filter(|v| !seen.contains(v)));
        }
        let mut x = vec![0.0f64; n];
        for &v in &topo {
            for &(p, s) in &pred[v] {
                x[v] = x[v].max(x[p] + s);
            }
        }
        self.x = x;
        let block: Vec<usize> = match self.aligned_positions(&succ) {
            Some((bx, block)) => {
                self.x = bx;
                block
            }
            None => (0..n).collect(),
        };
        let mut bmembers: Vec<Vec<usize>> = vec![Vec::new(); n];
        for v in 0..n {
            bmembers[block[v]].push(v);
        }
        let is_border = |e: &Engine, v: usize| matches!(e.vs[v].kind, Kind::Border { .. });
        let units: Vec<usize> = (0..n).filter(|&b| block[b] == b && !is_border(self, b)).collect();

        let lo = |x: &[f64], v: usize| pred[v].iter().map(|&(p, s)| x[p] + s).fold(f64::NEG_INFINITY, f64::max);
        let hi = |x: &[f64], v: usize| succ[v].iter().map(|&(q, s)| x[q] - s).fold(f64::INFINITY, f64::min);
        // How far a set of vertices can move right / left together.
        let slack = |x: &[f64], set: &dyn Fn(usize) -> bool, verts: &[usize]| -> (f64, f64) {
            let (mut r, mut l) = (f64::INFINITY, f64::INFINITY);
            for &v in verts {
                for &(q, s) in &succ[v] {
                    if !set(q) {
                        r = r.min(x[q] - s - x[v]);
                    }
                }
                for &(p, s) in &pred[v] {
                    if !set(p) {
                        l = l.min(x[v] - x[p] - s);
                    }
                }
            }
            (r.max(0.0), l.max(0.0))
        };

        // Cluster membership lists for block moves (innermost clusters first).
        let nc = self.inp.clusters.len();
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); nc];
        for (i, v) in self.vs.iter().enumerate() {
            if let Some(c) = v.cluster {
                for &a in &self.cchain[c] {
                    members[a].push(i);
                }
            }
        }
        let mut cl_order: Vec<usize> = (0..nc).filter(|&c| self.span[c].is_some()).collect();
        cl_order.sort_by_key(|&c| std::cmp::Reverse(self.cchain[c].len()));

        // Refinement moves whole alignment blocks, so straight chains stay straight.
        // which: 0 = toward upper neighbors, 1 = lower, 2 = both.
        let mut passes: Vec<u8> = Vec::new();
        for _ in 0..10 {
            passes.extend([0, 1]);
        }
        passes.extend([2, 2, 2, 2]);
        for which in passes {
            let mut want: Vec<Option<f64>> = vec![None; n];
            for &u in &units {
                let mut xs: Vec<f64> = Vec::new();
                for &m in &bmembers[u] {
                    let nb: Vec<usize> = match which {
                        0 => self.ups[m].clone(),
                        1 => self.downs[m].clone(),
                        _ => self.ups[m].iter().chain(self.downs[m].iter()).copied().collect(),
                    };
                    for o in nb {
                        if block[o] != u {
                            xs.push(self.x[o] - self.x[m]);
                        }
                    }
                }
                if !xs.is_empty() {
                    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                    let k = xs.len();
                    want[u] = Some(if k % 2 == 1 { xs[k / 2] } else { (xs[k / 2 - 1] + xs[k / 2]) / 2.0 });
                }
            }
            let mut order = units.clone();
            order.sort_by(|&a, &b| self.x[b].partial_cmp(&self.x[a]).unwrap());
            for (phase, list) in [(0, order.clone()), (1, order.into_iter().rev().collect::<Vec<_>>())] {
                for u in list {
                    let Some(d) = want[u] else { continue };
                    if (phase == 0 && d <= 0.0) || (phase == 1 && d >= 0.0) {
                        continue;
                    }
                    let inb = |v: usize| block[v] == u;
                    let (r, l) = slack(&self.x, &inb, &bmembers[u]);
                    let delta = if d > 0.0 { d.min(r) } else { -((-d).min(l)) };
                    if delta.abs() > 1e-6 {
                        for &m in &bmembers[u] {
                            self.x[m] += delta;
                        }
                        want[u] = Some(d - delta);
                    }
                }
            }
            // Whole-cluster moves toward where its members' outside neighbors are.
            for &c in &cl_order {
                let mut set_v: Vec<usize> = Vec::new();
                let mut seen = std::collections::HashSet::new();
                for &v in &members[c] {
                    for &m in &bmembers[block[v]] {
                        if seen.insert(m) {
                            set_v.push(m);
                        }
                    }
                    if seen.insert(v) {
                        set_v.push(v);
                    }
                }
                let (mut sum, mut cnt) = (0.0, 0);
                for &v in &set_v {
                    if is_border(self, v) {
                        continue;
                    }
                    for &o in self.ups[v].iter().chain(self.downs[v].iter()) {
                        if !seen.contains(&o) {
                            sum += self.x[o] - self.x[v];
                            cnt += 1;
                        }
                    }
                }
                if cnt == 0 {
                    continue;
                }
                let want = sum / cnt as f64;
                let ins = |v: usize| seen.contains(&v);
                let (r, l) = slack(&self.x, &ins, &set_v);
                let delta = if want > 0.0 { want.min(r) } else { -((-want).min(l)) };
                if delta.abs() > 1e-6 {
                    for &v in &set_v {
                        self.x[v] += delta;
                    }
                }
            }
            // Pull cluster borders tight around their contents (inner clusters first).
            for &c in &cl_order {
                for &v in &members[c] {
                    if let Kind::Border { cluster, left } = self.vs[v].kind {
                        if cluster == c {
                            self.x[v] = if left { hi(&self.x, v).max(lo(&self.x, v)) } else { lo(&self.x, v) };
                        }
                    }
                }
            }
        }
        let min = self.x.iter().copied().fold(f64::INFINITY, f64::min);
        if min.is_finite() {
            self.x.iter_mut().for_each(|v| *v -= min);
        }
    }

    /// Vertical alignment (in the spirit of Brandes-Koepf): chain vertices into
    /// blocks that share one cross position (long edges become straight lines,
    /// a parent lines up with its median child), as long as the block
    /// constraint graph stays acyclic. Then pack the blocks.
    fn aligned_positions(&self, succ: &[Vec<(usize, f64)>]) -> Option<(Vec<f64>, Vec<usize>)> {
        let n = self.vs.len();
        let is_border = |v: usize| matches!(self.vs[v].kind, Kind::Border { .. });
        let median = |list: &[usize]| -> Option<usize> {
            if list.is_empty() {
                return None;
            }
            let mut l = list.to_vec();
            l.sort_by_key(|&w| self.pos[w]);
            Some(l[(l.len() - 1) / 2])
        };
        let mut cands: Vec<(u8, usize, usize, usize, usize)> = Vec::new();
        for u in 0..n {
            if is_border(u) {
                continue;
            }
            if let Some(v) = median(&self.downs[u]) {
                if median(&self.ups[v]) == Some(u) {
                    let real = |w: usize| u8::from(matches!(self.vs[w].kind, Kind::Real(_)));
                    cands.push((real(u) + real(v), self.vs[u].rank, self.pos[u], u, v));
                }
            }
        }
        cands.sort();
        let mut block: Vec<usize> = (0..n).collect();
        let mut members: Vec<Vec<usize>> = (0..n).map(|v| vec![v]).collect();
        let acyclic = |block: &[usize]| -> bool {
            let mut indeg = vec![0usize; n];
            let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
            for a in 0..n {
                for &(b, _) in &succ[a] {
                    let (ba, bb) = (block[a], block[b]);
                    if ba == bb {
                        return false;
                    }
                    adj[ba].push(bb);
                    indeg[bb] += 1;
                }
            }
            let roots: Vec<usize> = (0..n).filter(|&b| block[b] == b).collect();
            let mut q: Vec<usize> = roots.iter().copied().filter(|&b| indeg[b] == 0).collect();
            let mut seen = 0;
            while let Some(b) = q.pop() {
                seen += 1;
                for &c in &adj[b] {
                    indeg[c] -= 1;
                    if indeg[c] == 0 {
                        q.push(c);
                    }
                }
            }
            seen == roots.len()
        };
        for (_, _, _, u, v) in cands {
            let (bu, bv) = (block[u], block[v]);
            if bu == bv || members[bu].last() != Some(&u) || members[bv].first() != Some(&v) {
                continue;
            }
            for &w in &members[bv] {
                block[w] = bu;
            }
            if acyclic(&block) {
                let moved = std::mem::take(&mut members[bv]);
                members[bu].extend(moved);
            } else {
                for &w in &members[bv] {
                    block[w] = bv;
                }
            }
        }
        // Pack blocks: longest path over the block graph.
        let mut bsucc: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        let mut indeg = vec![0usize; n];
        for a in 0..n {
            for &(b, s) in &succ[a] {
                bsucc[block[a]].push((block[b], s));
                indeg[block[b]] += 1;
            }
        }
        let mut q: std::collections::VecDeque<usize> = (0..n).filter(|&b| block[b] == b && indeg[b] == 0).collect();
        let mut bx = vec![0.0f64; n];
        let mut done = 0;
        while let Some(b) = q.pop_front() {
            done += 1;
            for &(c, s) in &bsucc[b] {
                bx[c] = bx[c].max(bx[b] + s);
                indeg[c] -= 1;
                if indeg[c] == 0 {
                    q.push_back(c);
                }
            }
        }
        if done != (0..n).filter(|&b| block[b] == b).count() {
            return None;
        }
        Some(((0..n).map(|v| bx[block[v]]).collect(), block))
    }

    // ---------- phase 6: ports and tracks ----------

    fn port_spread(&self, v: usize) -> f64 {
        match self.vs[v].kind {
            Kind::Real(i) => {
                let w = self.vs[v].cross;
                match self.inp.nodes[i].shape {
                    NodeShape::Rhombus | NodeShape::Circle | NodeShape::DoubleCircle | NodeShape::Hexagon => w * 0.3,
                    _ => w * 0.6,
                }
            }
            _ => 0.0,
        }
    }

    /// For each (edge, segment index): (out offset at upper vertex, in offset at lower vertex).
    fn ports_and_tracks(&self) -> (Ports, Tracks) {
        // segment list per vertex side
        let mut outs: HashMap<usize, Vec<(usize, usize)>> = HashMap::new(); // v -> (edge, seg)
        let mut ins: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for (e, ch) in self.chains.iter().enumerate() {
            for s in 0..ch.len().saturating_sub(1) {
                outs.entry(ch[s]).or_default().push((e, s));
                ins.entry(ch[s + 1]).or_default().push((e, s));
            }
        }
        let mut ports: HashMap<(usize, usize), (f64, f64)> = HashMap::new();
        let assign = |map: &HashMap<usize, Vec<(usize, usize)>>,
                      is_out: bool,
                      ports: &mut HashMap<(usize, usize), (f64, f64)>| {
            let mut keys: Vec<_> = map.keys().copied().collect();
            keys.sort();
            for v in keys {
                let mut list = map[&v].clone();
                // Sort by the other end's position to avoid crossings at the node.
                list.sort_by(|a, b| {
                    let oa = self.chains[a.0][if is_out { a.1 + 1 } else { a.1 }];
                    let ob = self.chains[b.0][if is_out { b.1 + 1 } else { b.1 }];
                    self.x[oa].partial_cmp(&self.x[ob]).unwrap().then(a.0.cmp(&b.0))
                });
                let n = list.len();
                let spread = self.port_spread(v);
                // Fan-outs to distinct targets leave from one shared port and split on a
                // common track (a clean tree, all turns at the same height).
                let others: std::collections::HashSet<usize> =
                    list.iter().map(|a| self.chains[a.0][if is_out { a.1 + 1 } else { a.1 }]).collect();
                // (Not when a reversed edge is among them: its arrowhead lands on that port.)
                let shared = is_out && others.len() == n && list.iter().all(|a| !self.reversed[a.0]);
                let step = if n > 1 && !shared { (spread / (n - 1) as f64).min(self.sp.edge_sep * 2.0) } else { 0.0 };
                for (k, key) in list.into_iter().enumerate() {
                    let off = (k as f64 - (n - 1) as f64 / 2.0) * step;
                    let p = ports.entry(key).or_insert((0.0, 0.0));
                    if is_out {
                        p.0 = off
                    } else {
                        p.1 = off
                    }
                }
            }
        };
        assign(&outs, true, &mut ports);
        assign(&ins, false, &mut ports);

        // Remove small jogs: when the two ends of a segment are only slightly
        // offset, slide one port so the segment is straight (if it stays on the node).
        let within = |v: usize, off: f64| -> bool {
            matches!(self.vs[v].kind, Kind::Real(_)) && off.abs() <= self.port_spread(v) / 2.0 + 0.01
        };
        let mut keys: Vec<(usize, usize)> = ports.keys().copied().collect();
        keys.sort();
        for (e, s) in keys {
            let ch = &self.chains[e];
            let (u, w) = (ch[s], ch[s + 1]);
            let p = ports[&(e, s)];
            let (x1, x2) = (self.x[u] + p.0, self.x[w] + p.1);
            let d = x2 - x1;
            if d.abs() < 0.5 || d.abs() > 2.5 * self.sp.edge_sep {
                continue;
            }
            let taken = |v: usize, off: f64, out: bool| {
                ports.iter().any(|(&(e2, s2), &(o, i))| {
                    (e2, s2) != (e, s)
                        && if out {
                            self.chains[e2][s2] == v && (o - off).abs() < 4.0
                        } else {
                            self.chains[e2][s2 + 1] == v && (i - off).abs() < 4.0
                        }
                })
            };
            if within(w, p.1 - d) && !taken(w, p.1 - d, false) {
                ports.get_mut(&(e, s)).unwrap().1 = p.1 - d;
            } else if within(u, p.0 + d) && !taken(u, p.0 + d, true) {
                ports.get_mut(&(e, s)).unwrap().0 = p.0 + d;
            }
        }

        // Horizontal segments per gap -> tracks.
        let mut per_gap: Vec<Vec<(usize, usize, f64, f64)>> = vec![Vec::new(); self.layers.len()];
        for (e, ch) in self.chains.iter().enumerate() {
            for s in 0..ch.len().saturating_sub(1) {
                let (u, w) = (ch[s], ch[s + 1]);
                let p = ports[&(e, s)];
                let (x1, x2) = (self.x[u] + p.0, self.x[w] + p.1);
                if (x1 - x2).abs() > 0.5 {
                    per_gap[self.vs[u].rank].push((e, s, x1, x2));
                }
            }
        }
        let mut tracks: HashMap<(usize, usize), f64> = HashMap::new(); // value: track index for now
        let mut counts = vec![0usize; self.layers.len()];
        for (r, segs) in per_gap.iter_mut().enumerate() {
            segs.sort_by(|a, b| a.2.min(a.3).partial_cmp(&b.2.min(b.3)).unwrap().then(a.0.cmp(&b.0)));
            // each track: list of (lo, hi, src_key, dst_key)
            let mut tr: Vec<Vec<TrackSeg>> = Vec::new();
            for &(e, s, x1, x2) in segs.iter() {
                let (lo, hi) = (x1.min(x2), x1.max(x2));
                let ch = &self.chains[e];
                let sk = (ch[s], (x1 * 10.0).round() as i64);
                let dk = (ch[s + 1], (x2 * 10.0).round() as i64);
                let fits = |t: &Vec<TrackSeg>| {
                    t.iter().all(|&(l, h, a, b)| {
                        hi + self.sp.track_sep * 0.8 < l || lo > h + self.sp.track_sep * 0.8 || a == sk || b == dk
                    })
                };
                let idx = match tr.iter().position(fits) {
                    Some(i) => i,
                    None => {
                        tr.push(Vec::new());
                        tr.len() - 1
                    }
                };
                tr[idx].push((lo, hi, sk, dk));
                tracks.insert((e, s), idx as f64);
            }
            counts[r] = tr.len();
        }
        // Encode the track count per gap under a sentinel key.
        for (r, c) in counts.iter().enumerate() {
            tracks.insert((usize::MAX, r), *c as f64);
        }
        (ports, tracks)
    }

    // ---------- phase 7: rank-axis positions ----------

    fn depth_extra(&self, r: usize, ends: bool) -> f64 {
        let sp = self.sp;
        let title_at_start = matches!(self.dir, Direction::TB);
        let title_at_end = matches!(self.dir, Direction::BT);
        let mut best = 0.0f64;
        for &v in &self.layers[r] {
            if matches!(self.vs[v].kind, Kind::Border { .. }) {
                continue;
            }
            let Some(c) = self.vs[v].cluster else { continue };
            let mut sum = 0.0;
            for &a in &self.cchain[c] {
                if let Some((lo, hi)) = self.span[a] {
                    if ends && hi == r {
                        sum += sp.cluster_pad + if title_at_end { self.inp.clusters[a].title.h } else { 0.0 };
                    }
                    if !ends && lo == r {
                        sum += sp.cluster_pad + if title_at_start { self.inp.clusters[a].title.h } else { 0.0 };
                    }
                }
            }
            best = best.max(sum);
        }
        best
    }

    fn position_rank(&mut self, tracks: &HashMap<(usize, usize), f64>) {
        let nr = self.layers.len();
        self.thick = (0..nr)
            .map(|r| {
                self.layers[r]
                    .iter()
                    .filter(|&&v| matches!(self.vs[v].kind, Kind::Real(_) | Kind::Label))
                    .map(|&v| self.vs[v].thick)
                    .fold(0.0, f64::max)
            })
            .collect();
        self.y_rank = vec![0.0; nr];
        for r in 1..nr {
            let t = tracks.get(&(usize::MAX, r - 1)).copied().unwrap_or(0.0);
            let core = self.sp.rank_sep.max((t + 1.0) * self.sp.track_sep);
            self.y_rank[r] = self.y_rank[r - 1]
                + self.thick[r - 1] / 2.0
                + self.depth_extra(r - 1, true)
                + core
                + self.depth_extra(r, false)
                + self.thick[r] / 2.0;
        }
    }

    fn track_y(&self, r: usize, idx: f64, tracks: &HashMap<(usize, usize), f64>) -> f64 {
        let t = tracks.get(&(usize::MAX, r)).copied().unwrap_or(1.0);
        let top = self.y_rank[r] + self.thick[r] / 2.0 + self.depth_extra(r, true);
        let bottom = self.y_rank[r + 1] - self.thick[r + 1] / 2.0 - self.depth_extra(r + 1, false);
        let core = bottom - top;
        top + (idx + 1.0) * core / (t + 1.0)
    }

    // ---------- phase 8: routing and output ----------

    /// Distance from a node's center to its outline along the rank axis.
    fn ext(&self, node: usize, cross_off: f64, downward: bool) -> f64 {
        let n = &self.inp.nodes[node];
        let origin = map_vec(self.dir, Point::new(cross_off, 0.0));
        let dir = map_vec(self.dir, Point::new(0.0, if downward { 1.0 } else { -1.0 }));
        n.shape.ray_exit(self.sizes[node], origin, dir)
    }

    fn ext_cross(&self, node: usize, rank_off: f64) -> f64 {
        let n = &self.inp.nodes[node];
        let origin = map_vec(self.dir, Point::new(0.0, rank_off));
        let dir = map_vec(self.dir, Point::new(1.0, 0.0));
        n.shape.ray_exit(self.sizes[node], origin, dir)
    }

    fn finish(&self, ports: &HashMap<(usize, usize), (f64, f64)>, tracks: &HashMap<(usize, usize), f64>) -> Output {
        let dir = self.dir;
        let to_phys = |p: Point| map_vec(dir, p);
        let ab = |v: usize| Point::new(self.x[v], self.y_rank[self.vs[v].rank]);

        // Nodes
        let mut nodes: Vec<Point> = vec![Point::default(); self.inp.nodes.len()];
        for (v, vx) in self.vs.iter().enumerate() {
            if let Kind::Real(i) = vx.kind {
                nodes[i] = to_phys(ab(v));
            }
        }

        // Clusters (abstract), bottom-up.
        let nc = self.inp.clusters.len();
        let mut cl_abs: Vec<Option<(f64, f64, f64, f64)>> = vec![None; nc]; // x0, x1, y0, y1
        let mut border_x: HashMap<(usize, bool), f64> = HashMap::new();
        for (v, vx) in self.vs.iter().enumerate() {
            if let Kind::Border { cluster, left } = vx.kind {
                border_x.insert((cluster, left), self.x[v]);
            }
        }
        let mut by_depth: Vec<usize> = (0..nc).filter(|&c| self.span[c].is_some()).collect();
        by_depth.sort_by_key(|&c| std::cmp::Reverse(self.cchain[c].len()));
        for &c in &by_depth {
            let mut y0 = f64::INFINITY;
            let mut y1 = f64::NEG_INFINITY;
            for vx in &self.vs {
                if vx.cluster == Some(c) && matches!(vx.kind, Kind::Real(_) | Kind::Label) {
                    let y = self.y_rank[vx.rank];
                    y0 = y0.min(y - vx.thick / 2.0);
                    y1 = y1.max(y + vx.thick / 2.0);
                }
            }
            for (k, cl) in self.inp.clusters.iter().enumerate() {
                if cl.parent == Some(c) {
                    if let Some((_, _, a, b)) = cl_abs[k] {
                        y0 = y0.min(a);
                        y1 = y1.max(b);
                    }
                }
            }
            if !y0.is_finite() {
                // Only dummies inside: use the span's ranks.
                let (lo, hi) = self.span[c].unwrap();
                y0 = self.y_rank[lo];
                y1 = self.y_rank[hi];
            }
            let t = self.inp.clusters[c].title.h;
            let top_extra = if dir == Direction::TB { t } else { 0.0 };
            let bot_extra = if dir == Direction::BT { t } else { 0.0 };
            cl_abs[c] = Some((
                border_x[&(c, true)],
                border_x[&(c, false)],
                y0 - self.sp.cluster_pad - top_extra,
                y1 + self.sp.cluster_pad + bot_extra,
            ));
        }
        let mut clusters: Vec<Option<Rect>> = cl_abs
            .iter()
            .map(|o| {
                o.map(|(x0, x1, y0, y1)| {
                    let a = to_phys(Point::new(x0, y0));
                    let b = to_phys(Point::new(x1, y1));
                    Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
                })
            })
            .collect();

        // Edges
        let style = self.sp.edge_style;
        let mut routes: Vec<(Vec<Point>, Option<Point>, bool)> = Vec::new(); // physical points, label, is_loop
        let mut loop_count: HashMap<usize, usize> = HashMap::new();
        for (ei, e) in self.inp.edges.iter().enumerate() {
            if e.from == e.to {
                let v = e.from;
                let k = loop_count.entry(v).or_insert(0);
                *k += 1;
                let c = ab(v);
                let q = (self.vs[v].thick / 4.0).min(10.0) + (*k - 1) as f64 * 3.0;
                let reach = self.vs[v].cross / 2.0 + self.sp.loop_size * *k as f64;
                let p1 = Point::new(c.x + self.ext_cross(v, -q), c.y - q);
                let p2 = Point::new(c.x + reach, c.y - q);
                let p3 = Point::new(c.x + reach, c.y + q);
                let p4 = Point::new(c.x + self.ext_cross(v, q), c.y + q);
                let label = e.label.map(|s| {
                    let (lc, _) = abstract_size(dir, s);
                    to_phys(Point::new(c.x + reach + 4.0 + lc / 2.0, c.y))
                });
                routes.push((vec![to_phys(p1), to_phys(p2), to_phys(p3), to_phys(p4)], label, true));
                continue;
            }
            let ch = &self.chains[ei];
            let mut pts: Vec<Point> = Vec::new();
            let mut label = None;
            let first = ch[0];
            let last = *ch.last().unwrap();
            let p0 = ports[&(ei, 0)].0;
            let Kind::Real(n0) = self.vs[first].kind else { unreachable!() };
            let Kind::Real(n1) = self.vs[last].kind else { unreachable!() };
            let start = Point::new(self.x[first] + p0, self.y_rank[self.vs[first].rank] + self.ext(n0, p0, true));
            pts.push(start);
            for s in 0..ch.len() - 1 {
                let (u, w) = (ch[s], ch[s + 1]);
                let (po, pi) = ports[&(ei, s)];
                let (x1, x2) = (self.x[u] + po, self.x[w] + pi);
                if style == EdgeStyle::Orthogonal {
                    if let Some(&ti) = tracks.get(&(ei, s)) {
                        let ty = self.track_y(self.vs[u].rank, ti, tracks);
                        pts.push(Point::new(x1, ty));
                        pts.push(Point::new(x2, ty));
                    }
                }
                if w != last {
                    pts.push(ab(w));
                    if self.vs[w].kind == Kind::Label {
                        label = Some(to_phys(ab(w)));
                    }
                }
            }
            let pl = ports[&(ei, ch.len() - 2)].1;
            pts.push(Point::new(self.x[last] + pl, self.y_rank[self.vs[last].rank] - self.ext(n1, pl, false)));
            if style == EdgeStyle::Orthogonal {
                dedup_collinear(&mut pts);
            }
            let mut phys: Vec<Point> = pts.into_iter().map(to_phys).collect();
            if self.reversed[ei] {
                phys.reverse();
            }
            if e.label.is_some() && label.is_none() {
                // No label vertex (span 1): put the label mid-route.
                label = Some(midpoint(&phys));
            }
            routes.push((phys, label, false));
        }

        // Bounds and translation.
        let mut bb: Option<Rect> = None;
        let mut add = |r: Rect| bb = Some(bb.map_or(r, |b| b.union(&r)));
        for (i, n) in self.inp.nodes.iter().enumerate() {
            let _ = n;
            add(Rect::from_center(nodes[i], self.sizes[i]));
        }
        for r in clusters.iter().flatten() {
            add(*r);
        }
        for (i, (pts, label, _)) in routes.iter().enumerate() {
            for p in pts {
                add(Rect::new(p.x, p.y, 0.0, 0.0));
            }
            if let (Some(c), Some(s)) = (label, self.inp.edges[i].label) {
                add(Rect::from_center(*c, s));
            }
        }
        let bb = bb.unwrap_or_default();
        let m = self.sp.margin;
        let shift = Point::new(m - bb.x, m - bb.y);
        for n in nodes.iter_mut() {
            *n = n.add(shift);
        }
        for r in clusters.iter_mut().flatten() {
            r.x += shift.x;
            r.y += shift.y;
        }
        let rank_axis = map_vec(dir, Point::new(0.0, 1.0));
        let mut edges = Vec::new();
        for (i, (pts, label, is_loop)) in routes.into_iter().enumerate() {
            let mut pts: Vec<Point> = pts.into_iter().map(|p| p.add(shift)).collect();
            let e = &self.inp.edges[i];
            if let Some(c) = e.to_cluster.and_then(|c| clusters[c]) {
                let f = self.ends[i].0;
                clip_end(&mut pts, &c, nodes[f], self.sizes[f]);
            }
            if let Some(c) = e.from_cluster.and_then(|c| clusters[c]) {
                pts.reverse();
                let t = self.ends[i].1;
                clip_end(&mut pts, &c, nodes[t], self.sizes[t]);
                pts.reverse();
            }
            let path = match (style, is_loop) {
                (EdgeStyle::Curved, false) => curve_path(&pts, rank_axis),
                (EdgeStyle::Straight, false) => line_path(&pts),
                _ => rounded_path(&pts, self.sp.corner_radius),
            };
            let (start_dir, end_dir) = end_dirs(&path);
            edges.push(OutEdge { path, start_dir, end_dir, label_center: label.map(|l| l.add(shift)) });
        }
        Output { nodes, edges, sizes: self.sizes.clone(), clusters, width: bb.w + 2.0 * m, height: bb.h + 2.0 * m }
    }
}

fn midpoint(pts: &[Point]) -> Point {
    let total: f64 = pts.windows(2).map(|w| w[0].dist(w[1])).sum();
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let d = w[0].dist(w[1]);
        if acc + d >= total / 2.0 && d > 0.0 {
            let t = (total / 2.0 - acc) / d;
            return w[0].add(w[1].sub(w[0]).scale(t));
        }
        acc += d;
    }
    pts.first().copied().unwrap_or_default()
}

/// Cut the route where it first enters `r` (unless the source itself is inside it).
fn clip_end(pts: &mut Vec<Point>, r: &Rect, src_center: Point, src_size: Size) {
    if r.contains(src_center) || Rect::from_center(src_center, src_size).overlaps(r, 0.0) && r.contains(pts[0]) {
        return;
    }
    for i in 0..pts.len().saturating_sub(1) {
        if let Some(hit) = segment_rect_intersection(pts[i], pts[i + 1], r) {
            if hit.dist(pts[i]) > 0.5 || i > 0 {
                pts.truncate(i + 1);
                pts.push(hit);
                return;
            }
        }
    }
}

fn dedup_collinear(pts: &mut Vec<Point>) {
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for &p in pts.iter() {
        if let Some(&l) = out.last() {
            if l.dist(p) < 0.01 {
                continue;
            }
        }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let cross = (b.x - a.x) * (p.y - b.y) - (b.y - a.y) * (p.x - b.x);
            if cross.abs() < 0.01 {
                out.pop();
            }
        }
        out.push(p);
    }
    *pts = out;
}

fn line_path(pts: &[Point]) -> Vec<PathCmd> {
    let mut v = vec![PathCmd::MoveTo(pts[0])];
    v.extend(pts[1..].iter().map(|&p| PathCmd::LineTo(p)));
    v
}

fn rounded_path(pts: &[Point], radius: f64) -> Vec<PathCmd> {
    let mut v = vec![PathCmd::MoveTo(pts[0])];
    for i in 1..pts.len() {
        let p = pts[i];
        if i + 1 < pts.len() {
            let a = pts[i - 1];
            let b = pts[i + 1];
            let r = radius.min(a.dist(p) / 2.0).min(p.dist(b) / 2.0);
            if r > 0.5 {
                let p1 = p.sub(p.sub(a).norm().scale(r));
                let p2 = p.add(b.sub(p).norm().scale(r));
                v.push(PathCmd::LineTo(p1));
                v.push(PathCmd::QuadTo(p, p2));
                continue;
            }
        }
        v.push(PathCmd::LineTo(p));
    }
    v
}

/// Smooth cubic segments that leave and enter each point along the rank axis.
fn curve_path(pts: &[Point], axis: Point) -> Vec<PathCmd> {
    let mut v = vec![PathCmd::MoveTo(pts[0])];
    for w in pts.windows(2) {
        let (p, q) = (w[0], w[1]);
        let d = (q.x - p.x) * axis.x + (q.y - p.y) * axis.y;
        let c1 = p.add(axis.scale(d / 2.0));
        let c2 = q.sub(axis.scale(d / 2.0));
        v.push(PathCmd::CubicTo(c1, c2, q));
    }
    v
}

fn end_dirs(path: &[PathCmd]) -> (Point, Point) {
    let start = path[0].end();
    let after_start = match path.get(1) {
        Some(PathCmd::QuadTo(c, _)) | Some(PathCmd::CubicTo(c, _, _)) => *c,
        Some(c) => c.end(),
        None => start,
    };
    let mut sd = after_start.sub(start);
    if sd.len() < 1e-6 {
        if let Some(c) = path.get(1) {
            sd = c.end().sub(start);
        }
    }
    let end = path.last().unwrap().end();
    let before_end = match path.last() {
        Some(PathCmd::QuadTo(c, _)) => *c,
        Some(PathCmd::CubicTo(_, c2, _)) => *c2,
        _ => path.get(path.len().saturating_sub(2)).map_or(end, |c| c.end()),
    };
    let mut ed = end.sub(before_end);
    if ed.len() < 1e-6 && path.len() >= 2 {
        ed = end.sub(path[path.len() - 2].end());
    }
    (sd.norm(), ed.norm())
}
