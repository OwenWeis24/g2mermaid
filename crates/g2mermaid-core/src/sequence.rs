//! Sequence diagram AST (`sequenceDiagram`).
//!
//! The diagram is a list of participants plus a flat list of [`Event`]s in
//! source order. Blocks (`loop`, `alt`, ...) are start/section/end events
//! rather than a tree, which keeps the layout a single top-to-bottom pass.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// How a participant is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum ParticipantKind {
    /// A box (`participant`).
    #[default]
    Participant,
    /// A stick figure (`actor`).
    Actor,
    /// A cylinder (`participant X@{ "type": "database" }`).
    Database,
    /// Stacked boxes (`collections`).
    Collections,
    /// A horizontal cylinder (`queue`).
    Queue,
    /// UML boundary symbol.
    Boundary,
    /// UML control symbol.
    Control,
    /// UML entity symbol.
    Entity,
}

impl ParticipantKind {
    /// From a `type` value or keyword: `actor`, `database`, `collections`, ...
    pub fn from_name(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "participant" => Self::Participant,
            "actor" => Self::Actor,
            "database" => Self::Database,
            "collections" => Self::Collections,
            "queue" => Self::Queue,
            "boundary" => Self::Boundary,
            "control" => Self::Control,
            "entity" => Self::Entity,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Participant {
    pub id: String,
    /// Display text (`participant A as Alice`), else the id.
    pub label: String,
    pub kind: ParticipantKind,
    /// Index into [`Sequence::boxes`] if declared inside a `box ... end`.
    pub group: Option<usize>,
    /// Declared with `create`: its box appears where it is first messaged.
    pub created: bool,
}

/// A `box [color] [title] ... end` around some participants.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ParticipantGroup {
    pub title: String,
    /// Fill color as written (`Aqua`, `rgb(33,66,99)`, `#eef`), if any.
    pub color: Option<String>,
}

/// The decoration at the receiving end of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum MessageHead {
    /// `->` / `-->`: no head.
    None,
    /// `->>` / `-->>`: filled arrowhead.
    #[default]
    Arrow,
    /// `-)` / `--)`: open arrowhead (asynchronous).
    Open,
    /// `-x` / `--x`: a cross.
    Cross,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Message {
    /// Participant indices.
    pub from: usize,
    pub to: usize,
    pub text: String,
    /// `--` lines are dotted.
    pub dotted: bool,
    pub head: MessageHead,
    /// `<<->>` / `<<-->>`: arrowheads at both ends.
    pub both_ends: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum NotePlacement {
    LeftOf(usize),
    RightOf(usize),
    /// Over one participant (both the same) or spanning two.
    Over(usize, usize),
}

/// Kind of a block (combined fragment).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum BlockKind {
    Loop,
    Alt,
    Opt,
    Par,
    Critical,
    Break,
    /// `rect <color>`: a background highlight, no frame.
    Rect(String),
}

impl BlockKind {
    /// The keyword shown in the frame's tab.
    pub fn keyword(&self) -> &'static str {
        match self {
            BlockKind::Loop => "loop",
            BlockKind::Alt => "alt",
            BlockKind::Opt => "opt",
            BlockKind::Par => "par",
            BlockKind::Critical => "critical",
            BlockKind::Break => "break",
            BlockKind::Rect(_) => "rect",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum Event {
    Message(Message),
    Note {
        placement: NotePlacement,
        text: String,
    },
    /// Start of an activation bar (`activate X` or `->>+X`).
    Activate(usize),
    /// End of the innermost activation bar (`deactivate X` or `-->>-`).
    Deactivate(usize),
    BlockStart {
        kind: BlockKind,
        label: String,
    },
    /// `else` (alt), `and` (par) or `option` (critical).
    BlockSection {
        label: String,
    },
    BlockEnd,
    /// `destroy X`: the lifeline ends at X's next message.
    Destroy(usize),
    /// `autonumber [start [step]]` (`None` = `autonumber off`).
    Autonumber(Option<(u32, u32)>),
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Sequence {
    pub participants: Vec<Participant>,
    pub groups: Vec<ParticipantGroup>,
    pub events: Vec<Event>,
    /// `title` statement.
    pub title: Option<String>,
}

impl Sequence {
    pub fn participant(&self, id: &str) -> Option<usize> {
        self.participants.iter().position(|p| p.id == id)
    }
}
