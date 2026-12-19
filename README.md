# g2mermaid

A pure-Rust renderer for [Mermaid](https://mermaid.js.org) diagrams. Mermaid text goes in; SVG, PNG, PDF or a positioned JSON scene comes out. There is no JavaScript, browser, Node or headless Chrome involved.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)
[![Rust 1.80+](https://img.shields.io/badge/rust-1.80%2B-555)](#build)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ci-pipeline-dark.png">
  <img alt="A CI pipeline flowchart with two subgraphs, a decision and labelled branches" src="docs/images/ci-pipeline-light.png">
</picture>

## Features

- **Standard syntax.** Reads `.mmd` files and ```` ```mermaid ```` blocks in Markdown, with front matter and `%%{init}%%` directives. Flowcharts cover every classic shape, link type and label form, subgraphs, `classDef`, `style` and `linkStyle`. Sequence diagrams cover participant types, every message kind, activations, notes, blocks, boxes, autonumbering and create/destroy. State diagrams cover composite states, concurrent regions, choice, fork/join and notes.
- **Clean layout.** Engines written for this project. In flowcharts, chains stay straight, boxes in a chain share one width, and branches split from one point and turn at one height. In sequence diagrams, participant boxes share one size and lifelines are spaced to fit every label.
- **Fits any page.** Transparent backgrounds, four built-in themes, custom themes in TOML or JSON, and Mermaid `themeVariables`.
- **Exact text.** Labels are measured with an embedded font (Lato), so boxes fit their text in every format. Long labels wrap at 200 px.
- **Rich labels.** Bold and italic, `fa:fa-name` icons drawn as vector paths, and `click` links with tooltips.
- **Every format.** SVG with CSS classes, PNG through resvg, vector PDF through svg2pdf, or the laid-out scene as JSON for hosts that draw natively.
- **Library and CLI.** Embed it in any Rust program, or call the `g2mermaid` binary.

| | | |
| :---: | :---: | :---: |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/rich-labels-dark.png"><img alt="Labels with bold, italic, icons and wrapping" src="docs/images/rich-labels-light.png"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/subgraph-direction-dark.png"><img alt="Left-to-right subgraphs inside a top-to-bottom chart" src="docs/images/subgraph-direction-light.png"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/sequence-dark.png"><img alt="A sequence diagram with activations, an alt block and autonumbering" src="docs/images/sequence-light.png"></picture> |
| Bold, italic, icons and wrapping | Subgraphs with their own direction | Sequence diagram |

Flowcharts (`flowchart`, `graph`), sequence diagrams (`sequenceDiagram`) and state diagrams (`stateDiagram`) are supported today. Other diagram types follow; see the [roadmap](docs/ROADMAP.md).

## Usage

### Command line

```sh
g2mermaid diagram.mmd -o diagram.svg                  # format from the extension: svg, png, pdf, json
g2mermaid diagram.mmd -o diagram.png -t dark -s 3     # dark theme, 3x pixel density
g2mermaid notes.md -d out/ -f pdf                     # every mermaid block in a Markdown file
echo 'flowchart LR; A --> B' | g2mermaid -f svg > ab.svg
```

Run `g2mermaid --help` for themes, backgrounds, edge styles and label wrapping.

### Library

```rust
use g2mermaid::{Options, Theme};

let src = "flowchart TD\n  A[Start] --> B{Ok?}\n  B -->|yes| C[Done]";
let svg = g2mermaid::render_svg(src, &Options::default())?;

let opts = Options { theme: Some(Theme::dark()), ..Options::default() };
let pdf = g2mermaid::render_pdf(src, &opts)?;

// Or stop after layout and draw the positioned scene yourself.
let scene = g2mermaid::layout(&g2mermaid::parse(src)?, &opts);
```

The `png`, `pdf` and `json` Cargo features are on by default. With `default-features = false` the crate is parse, layout and SVG only, with no I/O and no system dependencies.

## Build

Requires a stable Rust toolchain, 1.80 or later.

```sh
cargo build --release
./target/release/g2mermaid examples/flowchart/01-basic.mmd -o basic.svg
```

## Documentation

| Guide | Contents |
| --- | --- |
| [Flowchart syntax](docs/FLOWCHART_SYNTAX.md) | Supported flowchart syntax, and differences from Mermaid |
| [Sequence syntax](docs/SEQUENCE_SYNTAX.md) | Supported sequence diagram syntax, and layout rules |
| [State syntax](docs/STATE_SYNTAX.md) | Supported state diagram syntax |
| [Themes](docs/THEMES.md) | Built-in themes, custom theme files and `themeVariables` |
| [Architecture](docs/ARCHITECTURE.md) | Crates, pipeline and the layout engines |
| [Roadmap](docs/ROADMAP.md) | Status, known limitations and next steps |
| [Development](docs/DEVELOPMENT.md) | Checks, repository layout and the gallery |

## License

g2mermaid is dual-licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your option. The embedded Lato font is under the [SIL Open Font License 1.1](assets/fonts/OFL.txt).
