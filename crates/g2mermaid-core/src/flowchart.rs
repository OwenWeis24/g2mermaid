//! Flowchart AST (`graph` / `flowchart` diagrams), as produced by the parser.
//!
//! The AST keeps the source's meaning, not its spelling: shapes, link kinds and
//! styles are normalized enums and key/value lists. Ids are kept as written.

use crate::shape::NodeShape;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// CSS-like style declarations, e.g. `[("fill", "#f9f"), ("stroke-width", "2px")]`.
pub type StyleDecls = Vec<(String, String)>;

/// Flow direction of the main axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum Direction {
    /// Top to bottom (`TB` or `TD`).
    #[default]
    TB,
    /// Bottom to top.
    BT,
    /// Left to right.
    LR,
    /// Right to left.
    RL,
}

impl Direction {
    pub fn parse(s: &str) -> Option<Direction> {
        match s.to_ascii_uppercase().as_str() {
            "TB" | "TD" | "V" | "^" => Some(Direction::TB),
            "BT" => Some(Direction::BT),
            "LR" | ">" => Some(Direction::LR),
            "RL" | "<" => Some(Direction::RL),
            _ => None,
        }
    }
    /// True when the rank (flow) axis is horizontal.
    pub fn is_horizontal(self) -> bool {
        matches!(self, Direction::LR | Direction::RL)
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Node {
    pub id: String,
    /// Display text. Line breaks are `\n` (the parser converts `<br>`).
    pub label: String,
    pub shape: NodeShape,
    /// Class names from `:::name` and `class` statements, in order.
    pub classes: Vec<String>,
    /// Inline styles from `style id ...` statements.
    pub style: StyleDecls,
    /// True if the node was given a shape or label somewhere (not just referenced).
    pub explicit: bool,
    /// From `click id "url" "tooltip" _blank` (or `click id href ...`).
    pub link: Option<NodeLink>,
}

/// A node's `click` directive. Callbacks (`click id myFn`) have no static
/// meaning; only their tooltip is kept.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct NodeLink {
    /// Target URL. Only `http(s):`, `mailto:`, `#anchor` and relative URLs are kept.
    pub url: Option<String>,
    pub tooltip: Option<String>,
    /// `_blank`, `_self`, `_parent` or `_top`.
    pub target: Option<String>,
}

/// How a link's line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum LineStyle {
    #[default]
    Solid,
    Dotted,
    Thick,
    /// `~~~`: takes part in layout, is not drawn.
    Invisible,
}

/// Decoration at one end of a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum ArrowHead {
    #[default]
    None,
    Arrow,
    Circle,
    Cross,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Edge {
    /// Source node id, or a subgraph id.
    pub from: String,
    /// Target node id, or a subgraph id.
    pub to: String,
    pub label: Option<String>,
    pub line: LineStyle,
    pub head_start: ArrowHead,
    pub head_end: ArrowHead,
    /// Minimum rank distance (`-->` = 1, `--->` = 2, ...).
    pub length: usize,
    /// Styles from `linkStyle` statements.
    pub style: StyleDecls,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Subgraph {
    pub id: String,
    pub title: String,
    /// Ids of nodes that belong directly to this subgraph (not to a nested one).
    pub nodes: Vec<String>,
    /// Index of the enclosing subgraph in [`Flowchart::subgraphs`].
    pub parent: Option<usize>,
    /// `direction` statement inside the subgraph (currently informational, see docs/ROADMAP.md).
    pub direction: Option<Direction>,
    pub classes: Vec<String>,
    pub style: StyleDecls,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Flowchart {
    pub direction: Direction,
    /// Nodes in order of first appearance.
    pub nodes: Vec<Node>,
    /// Edges in source order (this order is what `linkStyle` indices refer to).
    pub edges: Vec<Edge>,
    pub subgraphs: Vec<Subgraph>,
    /// `classDef` statements: class name -> declarations. `default` applies to every node.
    pub class_defs: Vec<(String, StyleDecls)>,
    /// `linkStyle default ...` declarations.
    pub default_link_style: StyleDecls,
}

impl Flowchart {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn subgraph_index(&self, id: &str) -> Option<usize> {
        self.subgraphs.iter().position(|s| s.id == id)
    }
    pub fn class_def(&self, name: &str) -> Option<&StyleDecls> {
        self.class_defs.iter().find(|(n, _)| n == name).map(|(_, d)| d)
    }
}
