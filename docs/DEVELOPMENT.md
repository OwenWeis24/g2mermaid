# Development

## Checks

```sh
cargo test                                  # all tests
cargo clippy --all-targets -- -D warnings   # lint (kept clean)
cargo fmt                                   # format (rustfmt.toml: width 120)
cargo run -p g2mermaid --example gallery    # regenerate gallery/, then open gallery/index.html
INSTA_UPDATE=always cargo test              # accept changed SVG snapshots (review the diff first)
```

Layout changes should be checked visually: regenerate the gallery and compare the light and dark
renders of every example before and after.

## Repository layout

```
crates/
  g2mermaid-core     shared types: AST, geometry, Scene, Theme, shapes, icons, text metrics (+ embedded font)
  g2mermaid-parse    Mermaid parser (front matter, %%{init}%%, flowchart syntax)
  g2mermaid-layout   layered layout engine, flowchart and state -> Scene, sequence -> Scene
  g2mermaid-render   Scene -> SVG, SVG -> PNG (resvg), SVG -> PDF (svg2pdf)
  g2mermaid          public facade crate (what users depend on)
  g2mermaid-cli      the `g2mermaid` binary
examples/            sample diagrams (.mmd) per type (flowchart/, sequence/, state/), also used by tests
gallery/             generated renders of the examples (non-flowchart names are prefixed, e.g. sequence-01-basic)
docs/                syntax support, themes, architecture, roadmap, README images
assets/fonts/        embedded Lato font and its license (SIL OFL 1.1)
```

## README images

`docs/images/` holds light and dark renders of a few examples, regenerated with:

```sh
for t in light dark; do for e in 05-ci-pipeline 12-rich-labels 13-subgraph-direction; do
  ./target/release/g2mermaid examples/flowchart/$e.mmd -t $t -s 2 -o docs/images/${e#*-}-$t.png
done
./target/release/g2mermaid examples/sequence/02-checkout.mmd -t $t -s 2 -o docs/images/sequence-$t.png
done
```

## Picking up the work

Read [ARCHITECTURE.md](ARCHITECTURE.md) for how the pipeline and layout engine work, and
[ROADMAP.md](ROADMAP.md) for status, known limitations and next steps.
