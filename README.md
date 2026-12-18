# g2mermaid

A pure-Rust renderer for [Mermaid](https://mermaid.js.org) diagram syntax. Mermaid text goes in;
clean SVG, PNG or a JSON scene comes out. No JavaScript, browser, Node or headless Chrome anywhere.

- **Drop-in syntax**: reads standard Mermaid (`.mmd` files, or ```` ```mermaid ```` blocks in Markdown).
- **Clean layout**: a layered layout engine written for this project: few crossings, straight
  aligned chains, right-angle edges with rounded corners, labels that reserve their own space.
- **Fits anywhere**: transparent background by default, four built-in themes, custom themes from
  TOML/JSON, Mermaid `classDef`/`style`/`linkStyle` and `themeVariables` honored.
- **Real text metrics**: labels are measured with an embedded font (Lato), so boxes fit their text
  exactly in every output format.
- **Library + CLI**: embed it in any Rust program, or shell out to the `g2mermaid` binary.

Status: **flowcharts** (`flowchart` / `graph`) are supported. Other diagram types are planned; see
[docs/ROADMAP.md](docs/ROADMAP.md).

## Quick start

```bash
cargo build --release
./target/release/g2mermaid examples/flowchart/01-basic.mmd -o basic.svg
./target/release/g2mermaid examples/flowchart/01-basic.mmd -o basic.png --theme dark --scale 3
echo 'flowchart LR; A[Hello] --> B[World]' | ./target/release/g2mermaid -f svg > hello.svg
```

### CLI

```
g2mermaid [OPTIONS] [INPUTS]...

  INPUTS                 .mmd files, or .md files (every ```mermaid block is rendered). Nothing or `-` = stdin.
  -o, --output FILE      Output file; format from extension (.svg .png .json). `-` = stdout.
  -d, --out-dir DIR      Output directory for several inputs.
  -f, --format FMT       svg | png | json
  -t, --theme THEME      light | dark | neutral | mono | path/to/theme.toml | theme.json
  -b, --background COL   Background color (default: transparent)
  -e, --edges STYLE      orthogonal (default) | curved | straight
  -s, --scale N          PNG pixel density (default 2)
      --ignore-source-config   Ignore theme settings written in the diagram
      --no-system-fonts        PNG: use only the embedded font (faster)
      --dump-theme NAME        Print a built-in theme as TOML, to start a custom one
```

### Library

```rust
use g2mermaid::{Options, Theme, EdgeStyle};

let src = "flowchart TD\n  A[Start] --> B{Ok?}\n  B -->|yes| C[Done]";

// Defaults: light theme, transparent background, orthogonal edges.
let svg: String = g2mermaid::render_svg(src, &Options::default())?;

let mut opts = Options::default();
opts.theme = Some(Theme::dark());
opts.layout.spacing.edge_style = EdgeStyle::Curved;
let png: Vec<u8> = g2mermaid::render_png(src, &opts)?;

// Or stop after layout and draw the scene yourself (positions, paths, colors, text lines):
let doc = g2mermaid::parse(src)?;
let scene = g2mermaid::layout(&doc, &opts);
```

Cargo features of the `g2mermaid` crate: `png` (resvg rasterizer) and `json` (serde scene export),
both on by default. With `default-features = false` the library is parse + layout + SVG only, with
no I/O and no system dependencies.

## Output formats

| Format | How | Notes |
| --- | --- | --- |
| SVG | written directly from the scene | text stays selectable; every element has CSS classes for restyling |
| PNG | SVG rasterized with `resvg` | transparent, `--scale` for high-DPI |
| JSON | the laid-out `Scene` serialized | for hosts that draw natively (game engines, GUIs, PDFs of their own) |
| PDF | planned (M3) | via `svg2pdf` |

## Embedding the output

- **HTML**: `<img src="diagram.svg">` or inline the SVG. Inline SVG can be restyled with CSS, e.g.
  `.g2mermaid .node rect { stroke: hotpink }`. Use `SvgOptions::id_prefix` to keep ids unique when
  several diagrams share a page.
- **Markdown / docs sites / slides / chat apps**: use the PNG or SVG file like any image. The
  transparent background lets it sit on light or dark pages; pick the `dark` theme for dark pages.

## Repository layout

```
crates/
  g2mermaid-core     shared types: AST, geometry, Scene, Theme, shapes, text metrics (+ embedded font)
  g2mermaid-parse    Mermaid parser (front matter, %%{init}%%, flowchart syntax)
  g2mermaid-layout   layered layout engine + flowchart -> Scene
  g2mermaid-render   Scene -> SVG, SVG -> PNG
  g2mermaid          public facade crate (what users depend on)
  g2mermaid-cli      the `g2mermaid` binary
examples/            sample diagrams (.mmd), also used by tests
gallery/             generated renders of the examples (cargo run -p g2mermaid --example gallery)
docs/                architecture, roadmap, syntax support, themes
assets/fonts/        embedded Lato font and its license (SIL OFL 1.1)
```

## Development

```bash
cargo test                                  # all tests
cargo clippy --all-targets -- -D warnings   # lint (kept clean)
cargo fmt                                   # format (rustfmt.toml: width 120)
cargo run -p g2mermaid --example gallery    # regenerate gallery/ and open gallery/index.html
INSTA_UPDATE=always cargo test              # accept changed SVG snapshots (review the diff first)
```

Start with [AGENTS.md](AGENTS.md) if you are picking up the work, then
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/ROADMAP.md](docs/ROADMAP.md).

## License

Code: MIT OR Apache-2.0 (see `LICENSE-MIT`, `LICENSE-APACHE`).
Embedded font Lato: SIL Open Font License 1.1 (see `assets/fonts/OFL.txt`).
