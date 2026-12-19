//! Mermaid syntax parser.
//!
//! [`parse`] reads a whole Mermaid document: optional YAML-ish front matter,
//! `%%{init: ...}%%` directives, comments, and the diagram itself. The diagram
//! type is detected from its header keyword. Each diagram type has its own
//! hand-written parser module (flowchart, sequence).
//!
//! Errors carry a 1-based line and column and never panic on bad input.

mod config;
mod flowchart;
mod sequence;
mod state;
mod text;

use g2mermaid_core::{Diagram, Document};

/// A syntax error with its position in the source (1-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl ParseError {
    pub(crate) fn new(line: usize, column: usize, message: impl Into<String>) -> Self {
        Self { line, column, message: message.into() }
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}, column {}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for ParseError {}

/// One source line with its 1-based number.
#[derive(Debug, Clone)]
pub(crate) struct Line<'a> {
    pub no: usize,
    pub text: &'a str,
}

/// Parse a Mermaid document.
pub fn parse(src: &str) -> Result<Document, ParseError> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let (cfg, lines) = config::split_config(src)?;

    let first = lines
        .iter()
        .position(|l| !l.text.trim().is_empty())
        .ok_or_else(|| ParseError::new(1, 1, "empty diagram: expected a header such as `flowchart TD`"))?;
    let header = lines[first].text.trim();
    let keyword: String = header.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();

    let diagram = match keyword.as_str() {
        "graph" | "flowchart" | "flowchart-elk" => Diagram::Flowchart(flowchart::parse_flowchart(&lines[first..])?),
        "sequenceDiagram" => Diagram::Sequence(sequence::parse_sequence(&lines[first..])?),
        "stateDiagram" | "stateDiagram-v2" => Diagram::State(state::parse_state(&lines[first..])?),
        "" => return Err(ParseError::new(lines[first].no, 1, "expected a diagram type such as `flowchart`")),
        other => {
            return Err(ParseError::new(
                lines[first].no,
                1,
                format!("diagram type `{other}` is not supported yet (supported: flowchart, graph, sequenceDiagram, stateDiagram)"),
            ))
        }
    };
    Ok(Document { diagram, config: cfg })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_type() {
        let e = parse("pie\n  \"a\": 1").unwrap_err();
        assert_eq!(e.line, 1);
        assert!(e.message.contains("pie"));
    }

    #[test]
    fn empty_is_error() {
        assert!(parse("   \n %% just a comment\n").is_err());
    }
}
