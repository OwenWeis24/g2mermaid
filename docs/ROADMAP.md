# Roadmap and status

Last updated: 2026-12-18.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| M0 | Workspace, crates, embedded font, CLI stub | done |
| M1 | Flowchart parsing (full classic syntax, `@{ shape }`, styles, front matter, init directives) | done |
| M2 | Flowchart layout + SVG + themes + transparent output, PNG, JSON scene, CLI, gallery | done; awaiting owner review of `gallery/` |
| M3 | PDF export (`svg2pdf`), label word-wrapping, theme polish, CLI batch for Markdown docs | next |
| M4 | Hardening: fuzzing (`cargo-fuzz` on the parser), `proptest` random graphs, crossing-count regression benchmark, better errors, API docs | planned |
| M5+ | Other diagrams, one at a time, each with parser, layout, examples, gallery checkpoint: sequence, class, state, ER, then pie, gantt, mindmap, timeline, gitgraph, quadrant | planned |

## Known limitations (flowcharts) and ideas to fix them

- **No automatic label wrapping.** Mermaid wraps long labels at ~200 px; we only break at `<br>`
  and newlines in markdown strings. Add width-limited greedy wrapping in `layout/flowchart.rs`
  (measure words with `TextMeasurer`). Planned for M3.
- **Subgraph `direction` is parsed but ignored.** (Mermaid also ignores it when the subgraph has
  links to the outside.) Implementing it needs recursive layout of self-contained clusters.
- **Ranking is longest-path + pull-down**, not network simplex. Graphs with many parallel paths may
  be taller than necessary. Network simplex would balance ranks optimally.
- **Cyclic subgraph constraints are dropped** (e.g. a cluster both feeding and fed by another): the
  edge then leaves the cluster through its side. Acceptable but not pretty.
- **Small jogs** can remain where several edges meet a diamond/circle (narrow port area).
- **Cluster title width in LR/RL** is not enforced: a very long title on a narrow cluster may stick
  out. TB/BT enforce it.
- **Not supported yet**: Font Awesome icons (`fa:fa-car` shows as text), images in nodes, click
  links/tooltips in SVG, edge ids/animations, markdown bold/italic rendering (stripped to plain
  text), the newer extended shape set beyond the 14 classic shapes and their aliases,
  `flowchart-elk` layout options (treated as a normal flowchart).
- **PNG text fallback** for scripts Lato lacks needs system fonts (`system_fonts: true`, the
  default); with it off such characters may be missing.

## Next steps for whoever picks this up

1. Get the owner's feedback on `gallery/` (M2 checkpoint).
2. M3: label wrapping; PDF via `svg2pdf` (check which `svg2pdf` version matches `usvg 0.47`, or
   pin versions together); `-f pdf` in the CLI.
3. M4 hardening, then start sequence diagrams (own layout engine: lifelines + messages) or
   state/class diagrams (reuse `layered::layout`).
