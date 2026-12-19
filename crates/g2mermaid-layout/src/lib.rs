//! Layout engines for g2mermaid.
//!
//! [`layout_flowchart`] turns a flowchart AST into a fully positioned and styled
//! [`Scene`](g2mermaid_core::Scene); [`layout_sequence`] does the same for sequence diagrams. The heavy lifting is done by the generic layered engine in
//! [`layered`], which later diagram types (state, class, ER) can reuse.

pub mod flowchart;
pub mod layered;
pub mod sequence;
pub mod state;

pub use flowchart::layout_flowchart;
pub use layered::{EdgeStyle, Spacing};
pub use sequence::{layout_sequence, SequenceSpacing};
pub use state::layout_state;

use g2mermaid_core::geom::Size;
use g2mermaid_core::icons::IconSet;

/// All layout settings.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOptions {
    pub spacing: Spacing,
    /// Padding between a node's label and its outline (horizontal, vertical).
    pub node_padding: Size,
    /// Padding around edge label text inside its backing box.
    pub label_padding: Size,
    /// Wrap node and edge labels to this width in px (Mermaid's default is 200).
    /// `None` only breaks lines where the source does.
    pub wrap_width: Option<f64>,
    /// Icons available to `fa:fa-name` references in labels.
    pub icons: IconSet,
    /// Spacing for sequence diagrams.
    pub sequence: SequenceSpacing,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        LayoutOptions {
            spacing: Spacing::default(),
            node_padding: Size::new(15.0, 9.0),
            label_padding: Size::new(5.0, 2.0),
            wrap_width: Some(200.0),
            icons: IconSet::builtin(),
            sequence: SequenceSpacing::default(),
        }
    }
}
