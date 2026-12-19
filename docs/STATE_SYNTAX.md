# State diagram syntax support

Reference: <https://mermaid.js.org/syntax/stateDiagram.html>. Parser:
`crates/g2mermaid-parse/src/state.rs`; layout: `crates/g2mermaid-layout/src/state.rs`.

State diagrams are parsed into the flowchart model and placed by the same layered
engine, so they share its look: straight chains, right-angle edges, consistent boxes.

| Feature | Example | Status |
| --- | --- | --- |
| Header | `stateDiagram`, `stateDiagram-v2` | yes |
| States | `Still`, `state "Long name" as s1`, `s1 : description` | yes; a second description adds a line |
| Transitions | `A --> B`, `A --> B : label` | yes |
| Start and end | `[*] --> A`, `A --> [*]` | yes; one start and one end per composite state or region |
| Composite states | `state Busy { ... }`, `state "Busy" as B { ... }`, nested | yes |
| Transitions to composites | `A --> Busy` | yes (the arrow meets the composite's border) |
| Choice | `state c <<choice>>` | yes (small diamond) |
| Fork and join | `state f <<fork>>`, `state j <<join>>` | yes (bar, turned for `LR`) |
| Concurrency | `--` inside a composite state | yes (dashed regions) |
| Notes | `note right of A : text`, `note left of A` ... `end note` | yes, placed level with the state |
| Direction | `direction LR` at top level or inside a composite | yes |
| Styling | `classDef`, `class a,b name`, `a:::name`, `style a fill:#f00` | yes |
| Labels | `<br>`, `**bold**`, `fa:fa-name` | yes, as in flowcharts |
| `hide empty description`, `scale`, `accTitle`, `accDescr` | | accepted, ignored |

## Layout notes

- `[*]` draws a filled circle (start) or a ringed dot (end) in the line color.
- Notes are first left out of the layered layout, then placed beside their state on the
  side asked for, or the other side if that one is taken. If neither side is free, the
  diagram is laid out again with the note as an ordinary node joined by a dotted line.
- The new node shapes are also available in flowcharts: `id@{ shape: start }` (alias
  `sm-circ`), `stop` (`fr-circ`), `fork` (`join`) and `note`.
