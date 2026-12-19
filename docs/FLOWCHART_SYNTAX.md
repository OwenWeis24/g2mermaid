# Flowchart syntax support

Reference: https://mermaid.js.org/syntax/flowchart.html

| Feature | Example | Supported |
| --- | --- | --- |
| Header + direction | `flowchart LR`, `graph TD`, `TB BT LR RL` | yes |
| Statements separated by newline or `;` | `A-->B; B-->C` | yes |
| Comments | `%% note` | yes |
| Front matter | `---` `title:` / `config: theme:` / `themeVariables:` `---` | yes (subset of YAML) |
| Init directive | `%%{init: {'theme':'dark','themeVariables':{...}}}%%` | yes (`theme`, `themeVariables`) |
| Node ids with `-` and `.` | `my-node`, `a.b` | yes |
| Classic shapes | `[ ] ( ) ([ ]) [[ ]] [( )] (( )) ((( ))) > ] { } {{ }} [/ /] [\ \] [/ \] [\ /]` | yes (all 14) |
| New shape syntax | `A@{ shape: diamond, label: "x" }` | classic shapes + aliases |
| Quoted labels | `A["text (with) [brackets]"]` | yes |
| Line breaks | `<br>`, `<br/>`, markdown string newlines | yes |
| Entity codes | `#quot;`, `#35;`, `&amp;` | yes |
| Markdown strings | ``A["`**bold** _italic_ text`"]`` | yes: `**`/`__` bold, `*`/`_` italic (underscores only at word edges) |
| HTML emphasis | `<b>`, `<strong>`, `<i>`, `<em>` | yes (other tags are dropped) |
| Automatic wrapping | long labels | yes, at 200 px (`LayoutOptions::wrap_width`, CLI `--wrap`) |
| HTML tags in labels | `<b>x</b>` | stripped |
| Links | `-->` `---` `-.->` `-.-` `==>` `===` `~~~` | yes |
| Link heads | `--o` `--x` `<-->` `o--o` `x--x` | yes |
| Link length | `--->`, `-..->`, `====>` | yes (minimum rank distance) |
| Link labels | `-->|text|`, `-- text -->`, `-. text .->`, `== text ==>` | yes |
| Chaining | `A --> B --> C` | yes |
| Multiple nodes | `A & B --> C & D` | yes |
| Edge ids | `A e1@--> B` | id skipped |
| Subgraphs | `subgraph id [Title] ... end`, nested | yes |
| Links to subgraphs | `A --> subgraphId`, `sub1 --> sub2` | yes |
| `direction` in subgraph | `direction LR` | yes when the subgraph is self-contained (no link between its insides and the outside; links to the subgraph itself are fine). Otherwise ignored, as in Mermaid |
| `classDef`, `class`, `:::` | `classDef hot fill:#f96` | yes (`default` class too) |
| `style` | `style A fill:#f9f,stroke:#333,stroke-width:4px` | yes (nodes and subgraphs) |
| `linkStyle` | `linkStyle 0,2 stroke:#f00`, `linkStyle default ...` | yes |
| Style keys honored | `fill stroke stroke-width stroke-dasharray color font-weight font-size fill-opacity` | yes |
| `click` links | `click A "https://x" "tooltip" _blank`, `click A href "/page"` | yes: SVG `<a>` + `<title>` tooltip. Only `http(s):`, `mailto:`, `#anchors` and relative URLs; callbacks keep only the tooltip |
| `accTitle`, `accDescr` | | accepted, ignored |
| Icons | `fa:fa-car`, `fab:fa-github` | yes, as vector paths from `IconSet` (built-in line icons for ~50 common names; add your own with `IconSet::insert`). Unknown names are left out |

## Extra shapes

`id@{ shape: start }` (`sm-circ`, `small-circle`), `stop` (`fr-circ`, `framed-circle`),
`fork` (`join`) and `note` draw the markers used by state diagrams. Start, stop and fork
have a fixed size and no label.
