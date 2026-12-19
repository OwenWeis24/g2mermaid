# Architecture

```
Mermaid text
   │  g2mermaid-parse     (front matter, %%{init}%%, comments, diagram syntax)
   ▼
Document { Diagram (AST), SourceConfig }
   │  g2mermaid-layout    (+ Theme, LayoutOptions, TextMeasurer)
   ▼
Scene  (every position, path, color and text line resolved)
   │  g2mermaid-render
   ├──► SVG string ──► PNG (resvg)      [PDF planned: svg2pdf]
   └──► JSON (serde, facade feature `json`)
```

The facade crate `g2mermaid` wires these together (`parse`, `layout`, `render_svg`, `render_png`,
`render_pdf`, `render_json`, `render`). The CLI is a thin wrapper over the facade.

## Design decisions

- **Scene as the contract.** Layout outputs a `Scene` with absolute coordinates, path commands
  (move/line/quad/cubic), resolved paints and text lines with baselines. A renderer never decides
  geometry, so every output format matches, and hosts can draw the JSON scene natively.
- **Real font metrics.** `core::text::TextMeasurer` uses `ttf-parser` advances of an embedded font
  (Lato Regular, OFL). The SVG names `Lato` first in `font-family`, and the PNG path registers the
  same font bytes with resvg, so measured size and drawn size agree. Characters missing from Lato
  are estimated (CJK/emoji = 1 em) and drawn with a system fallback font in PNG.
- **Presentation attributes, not CSS variables.** resvg and many converters ignore `var()`. All
  colors are attributes; class names on every group let web pages override them with CSS.
- **Arrowheads are drawn paths, not `<marker>`s.** Markers render inconsistently across consumers
  and cannot easily match line color; explicit triangles/circles/crosses are exact everywhere. The
  edge path is shortened so the line never pokes through the arrow tip.
- **Transparent by default.** No background rectangle unless a background color is set.

## The layered layout engine (`g2mermaid-layout/src/layered.rs`)

Direction-agnostic: works in abstract coordinates (rank axis = flow direction, cross axis =
across) and maps to TB/BT/LR/RL only at the end (`map_vec`). Input is a generic graph (`Input`:
node sizes and shapes, edges with min length and optional label size, cluster tree), so other
graph diagrams can reuse it.

0. **Nested directions** (`layout` → `layout_nested`): a cluster with its own `direction` that
   differs from its surroundings, has members, and is self-contained (`edge_side` finds no edge
   linking its insides with the outside) is laid out on its own in its direction. The rest of the
   graph is then laid out with that cluster replaced by one fixed-size proxy box (`InNode::fixed`,
   never widened), edges to the cluster attach to the proxy, and the two results are merged by
   translating the inner layout into the proxy's place. Recursive, so clusters can nest
   directions. Everything else goes straight to `layout_flat`, the pipeline below.
1. **Cycle removal**: iterative DFS in input order; back edges are laid out reversed and their final
   route is reversed again (arrow at the true target).
2. **Ranking**: longest path from sources, then nodes with more out- than in-edges are pulled toward
   successors (shorter edges). Edges written to/from a subgraph (`A --> sub`) add constraints
   against **every** member, so the source sits above (or below) the whole cluster. Each such edge's
   constraints are added only if they keep the constraint graph acyclic (Bellman-Ford check);
   afterwards the edge is attached to the cluster's lowest (source side) / highest (target side)
   member and clipped at the cluster box.
3. **Normalization**: dummy vertices for edges spanning several ranks. A labelled edge gets minimum
   length 2 and a **label vertex** with the label's size in a middle rank: labels take real space,
   so they never overlap nodes or each other.
4. **Ordering** (crossing reduction): 12 alternating barycenter sweeps + adjacent transposes, keep the
   best. Cluster-aware: `arrange()` sorts each layer hierarchically; a cluster's vertices stay
   contiguous, and sibling clusters are ordered by one global key in every layer (needed so the
   border constraints below stay acyclic).
5. **Cross-axis positions**:
   - Each cluster gets a left and right **border vertex** that appears in every layer the cluster
     spans. Separation constraints between neighbors in each layer (sizes + gaps; cluster padding;
     title space when the title sits on the cross side) form a DAG over vertices.
   - **Vertical alignment** (Brandes-Köpf style): vertices are merged into blocks along
     mutual-median edges (dummy chains first, then real nodes) as long as the block graph stays
     acyclic; blocks are packed by longest path. This is what keeps chains and long edges straight.
   - **Refinement** moves whole alignment *blocks*, never single vertices, so a chain that was
     aligned stays perfectly straight (no box-to-box drift). Each block moves toward the median of
     its neighbors outside the block, clamped to the slack its constraints allow (10 down/up passes
     plus 4 two-sided passes). Whole clusters shift (with every block touching them) toward their
     outside neighbors; borders are then pulled tight around their contents.
   - **Chain width equalization** (`Spacing::equalize_chains`, on by default): boxy nodes linked
     one-to-one along a straight chain get the widest cross-size of their chain, so stacked
     boxes line up edge to edge like mermaid.js. Circles and diamonds keep their own size.
     Updated sizes are returned in `layered::Output::sizes` and used for clipping and the scene.
6. **Ports and tracks**: a fan-out (one node to several distinct targets, no reversed edge among
   them) leaves from one shared port and splits on a common track, so all its turns sit at the
   same height. Otherwise several edges on one side of a node get spread ports (step up to
   `2 × edge_sep`), sorted by the other end's position (no crossings at the node). Near-aligned ports are snapped straight
   to remove small jogs. Horizontal segments in each gap between ranks get **tracks** (interval
   coloring; segments sharing a port may share a track, forming a clean bus).
7. **Rank-axis positions**: each gap is `max(rank_sep, tracks × track_sep)` plus room for cluster
   padding and titles of clusters ending/starting there.
8. **Routing**: orthogonal polylines with rounded corners (default), or cubic curves leaving and
   entering along the flow axis, or straight lines. Endpoints are clipped to the true node outline
   (`NodeShape::ray_exit`), so arrows touch diamonds and circles exactly. Self-loops are drawn on the
   cross+ side with reserved space.

## Flowchart specifics (`g2mermaid-layout/src/flowchart.rs`)

Resolves styles in Mermaid's precedence: theme, `classDef default`, classes in order, inline
`style`; edges: theme, `linkStyle default`, `linkStyle N`. Thick links are 2.2× width, dotted links
dashed. Applies arrowheads and edge labels to the engine output.

**Labels** (`rich_text`): the parser turns bold/italic into the private-use markers
`text::BOLD_MARK` / `ITALIC_MARK`. `TextMeasurer::tokenize` splits a label into measured words,
spaces, icons (`fa:fa-name`, resolved through `LayoutOptions::icons`) and forced breaks;
`TextMeasurer::wrap` breaks greedily at `LayoutOptions::wrap_width` (200 px default, over-long
words split between characters). The result is a `TextBlock` with plain `lines`, styled `spans`
and `line_widths`. Bold is measured 5% wider and italic gets a little extra room, matching how
the SVG writer draws them: bold as a thin outline in the text color and italic as a skew, because
resvg and svg2pdf only have the regular font and do not synthesize either. Lines with icons or
italics are drawn run by run at measured positions; other lines stay one centered `<text>`.

**Cluster titles** go in the leftmost stretch of the title band that no edge crosses (checked at
the band's top, middle and bottom); if none is wide enough, at whichever of left/center/right is
crossed least, on a soft backing drawn above the edges.

**Links**: `click` directives become `SceneNode::link`; the SVG wraps the node in `<a>` with a
`<title>` tooltip. The parser drops any URL scheme other than http(s)/mailto.

## Sequence diagrams (`g2mermaid-layout/src/sequence.rs`)

Sequence diagrams do not use the layered engine. The AST (`core/src/sequence.rs`) is a list of
participants plus a flat list of events in source order; blocks are start/section/end events.

1. **Sizes**: one width for every participant box (widest label, at least `actor_min_width`) and
   one header height; headers are bottom-aligned so all lifelines start at the same height.
2. **Horizontal**: constraints `x[b] - x[a] >= d` for neighbors (box width + gap, plus group
   padding), every message label between its two lifelines, self-messages and notes beside a
   lifeline, and group titles. Solved left to right in one pass (every constraint has `a < b`).
3. **Vertical**: one pass over the events with a cursor `y`. Messages put their text above the
   line; an `Activate` right after a message makes the arrow end at the new bar. Open activation
   bars are a stack per participant (nested bars shift right by `activation_step`). Open blocks
   are a stack of frames that record the horizontal extent of everything drawn inside them;
   on `end` a frame takes that extent (at least its participants' box widths) plus padding, and
   its parent grows by `frame_nesting`. `create`d participants get their box at their first
   message; `destroy` ends the lifeline at the next message with a cross.
4. **Output**: everything becomes `SceneItem`s (`Scene::items`) in drawing order: groups,
   `rect` highlights, lifelines, frames, activation bars, frame labels, messages, notes,
   participants. Finally all items are translated so the drawing starts at the margin.

The SVG writer draws `Scene::items` before clusters, edges and nodes, and writes `scene.kind`
as a class on the root element (`g2mermaid sequence`).

## State diagrams (`g2mermaid-parse/src/state.rs`, `g2mermaid-layout/src/state.rs`)

The parser turns a state diagram into a `Flowchart` (`Diagram::State`): states are `Round`
nodes, composite states are subgraphs, concurrent regions are untitled subgraphs with a
dashed border (ids `__region<N>`, class `region`), `[*]` becomes `Start`/`Stop` nodes with
ids `__start_<scope>` / `__end_<scope>`, choice is an empty `Rhombus` (drawn 28 px), fork
and join are `Fork` bars, and notes are `Note` nodes (ids `__note<N>`) joined by a dotted
edge (note → state for `left of`, state → note for `right of`).

`layout_state` lays the diagram out without its notes, then places each note level with
its state when the spot is clear of nodes, edges, labels and cluster borders; otherwise it
falls back to the layout with notes as nodes. The flowchart layout treats `Start`, `Stop`,
`Fork` and empty diamonds as fixed-size markers (no width equalization).

## Tests

- Parser unit tests (syntax coverage, error positions) in each parser module.
- Layout property tests (`crates/g2mermaid-layout/tests/layout.rs`): no node overlaps, nodes in
  canvas, clusters contain members and exclude others, labels clear of nodes, determinism, edges
  touching outlines.
- End-to-end (`crates/g2mermaid/tests/examples.rs`): every file in `examples/` renders to SVG, PNG
  and JSON; transparency; source theme; an `insta` SVG snapshot.
