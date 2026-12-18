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
| Markdown strings | ``A["`**bold** text`"]`` | parsed; formatting stripped |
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
| `direction` in subgraph | `direction LR` | parsed, not applied (see ROADMAP) |
| `classDef`, `class`, `:::` | `classDef hot fill:#f96` | yes (`default` class too) |
| `style` | `style A fill:#f9f,stroke:#333,stroke-width:4px` | yes (nodes and subgraphs) |
| `linkStyle` | `linkStyle 0,2 stroke:#f00`, `linkStyle default ...` | yes |
| Style keys honored | `fill stroke stroke-width stroke-dasharray color font-weight font-size fill-opacity` | yes |
| `click`, `accTitle`, `accDescr` | | accepted, ignored |
| Font Awesome icons | `fa:fa-car` | no (shown as text) |
