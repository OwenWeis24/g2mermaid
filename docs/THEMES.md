# Themes

A theme is colors, font and stroke settings (`g2mermaid_core::Theme`). Spacing is separate
(`LayoutOptions`).

Built-in: `light` (default; also Mermaid's `default`/`base`/`forest`), `dark`, `neutral`, `mono`.
All are transparent (no background). Use `dark` on dark pages.

Precedence: CLI `--theme` / `Options::theme` > source `theme:` setting > `light`. Then source
`themeVariables` are applied (unless `--ignore-source-config`), then `--background`.

## Custom themes

```bash
g2mermaid --dump-theme light > my-theme.toml   # edit it
g2mermaid diagram.mmd -t my-theme.toml -o out.svg
```

Missing keys fall back to the light theme. JSON files (`.json`) work too.

| Key | Meaning |
| --- | --- |
| `font_family`, `font_size` | SVG font list (keep `Lato` first to match measurement), size in px |
| `node_fill`, `node_stroke`, `node_stroke_width`, `node_text`, `node_corner_radius` | nodes, and sequence participants |
| `edge_stroke`, `edge_stroke_width`, `edge_text` | links and sequence messages, and their labels |
| `edge_label_background`, `edge_label_background_opacity` | backing behind link, message and frame labels |
| `cluster_fill`, `cluster_fill_opacity`, `cluster_stroke`, `cluster_stroke_width`, `cluster_text`, `cluster_corner_radius` | subgraphs and sequence `box` groups |
| `note_fill`, `note_stroke`, `note_text` | sequence notes |
| `activation_fill`, `activation_stroke` | sequence activation bars |
| `frame_stroke`, `frame_tab_fill`, `frame_text` | sequence block frames (`loop`, `alt`, ...) and lifelines |
| `background` | page color; omit for transparent |

## Mermaid `themeVariables` mapping

`primaryColor`/`mainBkg` → node_fill, `primaryBorderColor`/`nodeBorder` → node_stroke,
`primaryTextColor`/`nodeTextColor` → node_text, `lineColor` → edge_stroke,
`edgeLabelBackground` → edge_label_background, `clusterBkg` → cluster_fill,
`clusterBorder` → cluster_stroke, `titleColor` → cluster_text, `textColor` → edge and cluster text,
`fontFamily`, `fontSize`, `background`.

Sequence diagrams: `actorBkg`, `actorBorder`, `actorTextColor` → node colors, `signalColor` →
edge_stroke, `signalTextColor` → edge_text, `noteBkgColor`, `noteBorderColor`, `noteTextColor` →
note colors, `activationBkgColor`, `activationBorderColor` → activation colors,
`labelBoxBkgColor` → frame_tab_fill, `labelBoxBorderColor` → frame_stroke,
`labelTextColor`/`loopTextColor` → frame_text.
