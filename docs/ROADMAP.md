# Roadmap and status

Last updated: 2026-12-19.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| M0 | Workspace, crates, embedded font, CLI stub | done |
| M1 | Flowchart parsing (full classic syntax, `@{ shape }`, styles, front matter, init directives) | done |
| M2 | Flowchart layout + SVG + themes + transparent output, PNG, JSON scene, CLI, gallery | done (owner reviewed against mermaid.js; consistency fixes made) |
| M3 | PDF export, label wrapping, bold/italic, icons, `click` links, subgraph `direction`, title placement | done |
| M4 | Hardening: fuzzing (`cargo-fuzz` on the parser), `proptest` random graphs, crossing-count regression benchmark, better errors, API docs | planned |
| M5 | Sequence diagrams: full syntax (participants and types, all message kinds, activations, notes, blocks, boxes, autonumber, create/destroy) | done |
| M6 | State diagrams: states, composites, regions, choice, fork/join, notes, styling | done |
| M7+ | Other diagrams, one at a time, each with parser, layout, examples, gallery checkpoint: class, ER, then gantt, timeline, pie, mindmap, gitgraph, quadrant | planned |

## Known limitations (flowcharts) and ideas to fix them

- **Ranking is longest-path + pull-down**, not network simplex. Graphs with many parallel paths may
  be taller than necessary. Network simplex would balance ranks optimally.
- **Cyclic subgraph constraints are dropped** (e.g. a cluster both feeding and fed by another): the
  edge then leaves the cluster through its side. Acceptable but not pretty.
- **Subgraph `direction` needs a self-contained subgraph**, like Mermaid. A subgraph with links
  between its nodes and the outside keeps the diagram's direction.
- **Cluster titles can still be crossed** when edges enter a narrow cluster across its whole title
  band; the title then sits on its backing over the lines. A full fix would reserve the title
  width beside incoming ports in the engine.
- **Two separate entry points** appear when two edges from different sources enter one node side
  (by design: merging them would hide which edge is which).
- **Bold and italic are synthesized** (outline and skew), identical in every output but not the
  true Lato Bold/Italic faces. Embedding those fonts (OFL) would allow real faces in PNG/PDF.
- **SVG text uses the viewer's fonts** if Lato is not installed; centered lines adapt, but lines
  with icons or italics are placed run by run and may space slightly differently. Idea: an
  `SvgOptions::embed_font` that inlines Lato as a base64 `@font-face`.
- **Not supported yet**: images in nodes, edge ids/animations, the newer extended shape set beyond
  the 14 classic shapes and their aliases, `flowchart-elk` layout options (treated as a normal
  flowchart), `click` callbacks (no static meaning).
- **PNG/PDF text fallback** for scripts Lato lacks needs system fonts (`system_fonts: true`, the
  default); with it off such characters may be missing.

## Next steps for whoever picks this up

1. M4 hardening: fuzz the parser, random-graph property tests (no overlaps, edges end on
   outlines), a crossing-count benchmark over `examples/`.
2. Optional polish: embedded font in SVG, real bold/italic faces, network-simplex ranking.
3. Next diagram type: class and ER diagrams. Both can reuse `layered::layout`, but need
   multi-compartment boxes (name, attributes, methods) and relation end markers.

## Known limitations (state diagrams)

- Concurrent regions inside one composite are sized independently (not equal widths).
- A note whose both sides are taken falls back to a dotted node on the next rank.

## Known limitations (sequence diagrams)

- Messages and notes are not wrapped automatically; use `<br>`.
- Boundary, control and entity glyphs are simplified.
- Very long single messages between neighbors widen the gap for the whole diagram (as in Mermaid).
