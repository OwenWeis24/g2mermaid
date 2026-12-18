//! Layout engines for g2mermaid.
//!
//! [`layout_flowchart`] turns a flowchart AST into a fully positioned and styled
//! [`Scene`](g2mermaid_core::Scene). The heavy lifting is done by the generic layered engine in
//! [`layered`], which later diagram types (state, class, ER) can reuse.

pub mod flowchart;
pub mod layered;

pub use flowchart::layout_flowchart;
pub use layered::{EdgeStyle, Spacing};

use g2mermaid_core::geom::Size;

/// All layout settings.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOptions {
    pub spacing: Spacing,
    /// Padding between a node's label and its outline (horizontal, vertical).
    pub node_padding: Size,
    /// Padding around edge label text inside its backing box.
    pub label_padding: Size,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        LayoutOptions {
            spacing: Spacing::default(),
            node_padding: Size::new(15.0, 9.0),
            label_padding: Size::new(5.0, 2.0),
        }
    }
}
