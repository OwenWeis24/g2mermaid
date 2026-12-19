# Sequence diagram syntax support

Reference: <https://mermaid.js.org/syntax/sequenceDiagram.html>. Parser:
`crates/g2mermaid-parse/src/sequence.rs`; layout: `crates/g2mermaid-layout/src/sequence.rs`.

| Feature | Example | Status |
| --- | --- | --- |
| Header | `sequenceDiagram` | yes |
| Participants | `participant A`, `participant A as Alice` | yes; also created implicitly by first use |
| Actors | `actor B as Bob` | yes (stick figure) |
| Participant types | `participant D@{ "type": "database" }`, `collections`, `queue`, `boundary`, `control`, `entity` | yes |
| Messages | `->` `-->` `->>` `-->>` `-x` `--x` `-)` `--)` | yes: solid/dotted, no head, arrow, cross, open (async) |
| Bidirectional | `<<->>`, `<<-->>` | yes |
| Self messages | `A->>A: think` | yes (loop to the right) |
| Activations | `activate A`, `deactivate A`, `A->>+B`, `B-->>-A` | yes, nested bars stack to the right |
| Notes | `Note left of A`, `Note right of A`, `Note over A`, `Note over A,B` | yes |
| Blocks | `loop`, `alt`/`else`, `opt`, `par`/`and`, `critical`/`option`, `break` | yes, nestable |
| Background highlight | `rect rgb(200, 220, 255) ... end` | yes |
| Groups | `box Aqua Title ... end`, `box rgb(...) Title`, `box Title` | yes |
| Autonumber | `autonumber`, `autonumber 10 5`, `autonumber off` | yes |
| Create and destroy | `create participant X`, `destroy X` | yes: box appears at its first message; lifeline ends with a cross |
| Title | `title Text`, front matter `title:` | yes |
| Line breaks, styling | `<br>`, `**bold**` (markdown strings), `<b>`, `fa:fa-name` | yes, as in flowcharts |
| Participant menus | `link`, `links`, `properties`, `details` | accepted, ignored (no static meaning) |
| `accTitle`, `accDescr` | | accepted, ignored |

## Layout rules

- Every participant box has the same width (the widest label, at least 110 px) and the same
  height, so rows of boxes line up at the top and the bottom.
- Lifelines are spaced so every message label, self-message, note and group title fits
  between them.
- Message, frame and section labels sit on a soft backing, so lifelines behind them never cut
  through the text.
- Participants are repeated at the bottom (`SequenceSpacing::mirror_actors`).

## Differences from Mermaid

- Messages and notes are not wrapped automatically (Mermaid's `wrap` option); break them with
  `<br>`.
- Participant type glyphs (boundary, control, entity) are simplified UML symbols.
