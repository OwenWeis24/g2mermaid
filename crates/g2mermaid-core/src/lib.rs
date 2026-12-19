//! Shared data model for g2mermaid.
//!
//! Every stage of the pipeline talks through the types in this crate:
//!
//! ```text
//! source text --parse--> Diagram (AST) --layout--> Scene --render--> SVG / PNG / JSON
//! ```
//!
//! * [`flowchart`] and [`sequence`] hold the ASTs produced by `g2mermaid-parse`.
//! * [`scene`] is the fully positioned, fully styled result of layout. Renderers
//!   only translate it into an output format; they make no layout decisions.
//! * [`theme`] holds the visual settings (colors, fonts) layout resolves into the scene.
//! * [`shape`] knows node shape geometry (sizing and outlines) shared by layout and render.
//! * [`text`] measures and wraps text with real font metrics (an embedded Lato by default),
//!   and defines the small inline markup labels use for bold and italic runs.
//! * [`icons`] resolves `fa:fa-name` label icons to vector paths.

pub mod flowchart;
pub mod geom;
pub mod icons;
pub mod scene;
pub mod sequence;
pub mod shape;
pub mod text;
pub mod theme;

pub use flowchart::Flowchart;
pub use geom::{Point, Rect, Size};
pub use scene::Scene;
pub use text::TextMeasurer;
pub use theme::Theme;

/// A parsed diagram of any supported type.
#[derive(Debug, Clone, PartialEq)]
pub enum Diagram {
    Flowchart(Flowchart),
    Sequence(sequence::Sequence),
    /// State diagrams (`stateDiagram`, `stateDiagram-v2`). They are stored as a
    /// flowchart: states are nodes, composite states and concurrent regions are
    /// subgraphs, `[*]` becomes `Start`/`Stop` nodes, and notes are `Note` nodes.
    State(Flowchart),
}

/// Settings found in the diagram source itself (front matter or `%%{init: ...}%%`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourceConfig {
    /// Optional diagram title (front matter `title:`).
    pub title: Option<String>,
    /// Theme name requested by the source (`theme: dark`).
    pub theme: Option<String>,
    /// `themeVariables` entries, flattened to `key -> value` strings.
    pub theme_variables: Vec<(String, String)>,
}

/// A parsed document: the diagram plus any configuration found in the source.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub diagram: Diagram,
    pub config: SourceConfig,
}
