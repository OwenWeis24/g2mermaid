//! State diagram parser (`stateDiagram`, `stateDiagram-v2`).
//!
//! The result is a [`Flowchart`] so the layered layout engine can place it:
//! states are rounded nodes, composite states are subgraphs, concurrent regions
//! (`--`) are untitled dashed subgraphs inside their composite state, `[*]` is a
//! `Start` node when it is a transition's source and a `Stop` node when it is
//! its target (one of each per composite state or region), and notes are
//! `Note` nodes joined to their state by a dotted line.

use crate::flowchart::parse_decls;
use crate::text::normalize_label;
use crate::{Line, ParseError};
use g2mermaid_core::flowchart::{ArrowHead, Direction, Edge, Flowchart, LineStyle, Node, Subgraph};
use g2mermaid_core::shape::NodeShape;
use std::collections::HashMap;

pub(crate) fn parse_state(lines: &[Line]) -> Result<Flowchart, ParseError> {
    let mut p = Parser::default();
    p.fc.direction = Direction::TB;
    let mut k = 1; // line 0 is the header
    while k < lines.len() {
        let line = &lines[k];
        k += 1;
        let mut t = line.text.trim();
        if let Some(s) = t.strip_suffix(';') {
            t = s.trim_end();
        }
        if t.is_empty() {
            continue;
        }
        // Multi-line note: `note left of A` ... `end note`.
        if let Some((side, target)) = note_head(t).filter(|(_, rest)| !rest.contains(':')) {
            let mut body = Vec::new();
            loop {
                let Some(l) = lines.get(k) else {
                    return Err(ParseError::new(line.no, 1, "note is never closed with `end note`"));
                };
                k += 1;
                if l.text.trim().eq_ignore_ascii_case("end note") {
                    break;
                }
                body.push(l.text.trim());
            }
            p.note(side, target.trim(), &body.join("\n"));
            continue;
        }
        p.statement(t, line.no)?;
    }
    if let Some(&(no, _)) = p.stack.last() {
        return Err(ParseError::new(no, 1, "composite state is never closed with `}`"));
    }
    Ok(p.finish())
}

#[derive(Default)]
struct Parser {
    fc: Flowchart,
    index: HashMap<String, usize>,
    /// Open composite states and regions: (line, subgraph index).
    stack: Vec<(usize, usize)>,
    /// Notes created so far (for unique ids).
    notes: usize,
}

/// `note left of A ...` / `note right of A ...` → (left?, rest).
fn note_head(t: &str) -> Option<(bool, &str)> {
    let lower = t.to_ascii_lowercase();
    for (kw, left) in [("note left of ", true), ("note right of ", false)] {
        if lower.starts_with(kw) {
            return Some((left, &t[kw.len()..]));
        }
    }
    None
}

impl Parser {
    fn scope(&self) -> Option<usize> {
        self.stack.last().map(|&(_, s)| s)
    }

    fn statement(&mut self, t: &str, no: usize) -> Result<(), ParseError> {
        let lower = t.to_ascii_lowercase();
        let (word, rest) = match t.find(char::is_whitespace) {
            Some(i) => (&t[..i], t[i..].trim()),
            None => (t, ""),
        };
        match word {
            "}" => {
                // Leaving a region also leaves its composite state.
                let (_, s) = self.stack.pop().ok_or_else(|| ParseError::new(no, 1, "`}` without an open state"))?;
                if self.fc.subgraphs[s].id.starts_with("__region") {
                    self.stack.pop();
                }
                return Ok(());
            }
            "--" => return self.region(no),
            "direction" => {
                let d = Direction::parse(rest)
                    .ok_or_else(|| ParseError::new(no, 1, format!("unknown direction `{rest}`")))?;
                match self.scope() {
                    Some(s) => {
                        let c = self.composite_of(s);
                        self.fc.subgraphs[c].direction = Some(d);
                    }
                    None => self.fc.direction = d,
                }
                return Ok(());
            }
            "classDef" => {
                let (name, decls) = split_word(rest);
                for n in name.split(',') {
                    self.fc.class_defs.push((n.trim().to_string(), parse_decls(decls)));
                }
                return Ok(());
            }
            "class" => {
                let (ids, name) = split_word(rest);
                for id in ids.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    self.add_class(id, name.trim());
                }
                return Ok(());
            }
            "style" => {
                let (id, decls) = split_word(rest);
                let decls = parse_decls(decls);
                if let Some(si) = self.fc.subgraph_index(id) {
                    self.fc.subgraphs[si].style.extend(decls);
                } else {
                    let i = self.state(id);
                    self.fc.nodes[i].style.extend(decls);
                }
                return Ok(());
            }
            "state" => return self.state_decl(rest, no),
            "hide" | "scale" | "accTitle" | "accTitle:" | "accDescr" | "accDescr:" | "title" => return Ok(()),
            _ => {}
        }
        if lower.starts_with("note ") {
            let (left, rest) =
                note_head(t).ok_or_else(|| ParseError::new(no, 1, "expected `note left of` or `note right of`"))?;
            let (target, text) = rest.split_once(':').unwrap_or((rest, ""));
            self.note(left, target.trim(), text.trim());
            return Ok(());
        }
        if let Some(i) = t.find("-->") {
            let from = t[..i].trim();
            let (to, label) = match t[i + 3..].split_once(':') {
                Some((a, b)) => (a.trim(), Some(b.trim())),
                None => (t[i + 3..].trim(), None),
            };
            if from.is_empty() || to.is_empty() {
                return Err(ParseError::new(no, 1, "a transition needs a state on both sides of `-->`"));
            }
            let a = self.endpoint(from, true);
            let b = self.endpoint(to, false);
            self.fc.edges.push(Edge {
                from: a,
                to: b,
                label: label.filter(|l| !l.is_empty()).map(normalize_label),
                line: LineStyle::Solid,
                head_start: ArrowHead::None,
                head_end: ArrowHead::Arrow,
                length: 1,
                style: Vec::new(),
            });
            return Ok(());
        }
        // `A : description` or a bare `A`.
        // A `:` that is part of `:::class` does not start a description.
        let desc_at = t
            .match_indices(':')
            .map(|(i, _)| i)
            .find(|&i| !t[i..].starts_with(":::") && !t[..i].ends_with(':') && !t[..i].ends_with("::"));
        let (id, desc) = match desc_at {
            Some(i) if !t[..i].trim().is_empty() => (t[..i].trim(), Some(t[i + 1..].trim())),
            _ => (t, None),
        };
        let id = self.with_classes(id);
        if let Some(d) = desc {
            self.describe(&id, d);
        } else if self.fc.subgraph_index(&id).is_none() {
            self.state(&id);
        }
        Ok(())
    }

    /// `state "Description" as Id`, `state Id <<fork>>`, `state Id {`, ...
    fn state_decl(&mut self, rest: &str, no: usize) -> Result<(), ParseError> {
        let mut rest = rest.trim();
        let opens = rest.ends_with('{');
        if opens {
            rest = rest[..rest.len() - 1].trim_end();
        }
        let mut label = None;
        let id: String;
        if let Some(r) = rest.strip_prefix('"') {
            let end = r.find('"').ok_or_else(|| ParseError::new(no, 1, "unclosed quote in `state`"))?;
            label = Some(r[..end].to_string());
            let after = r[end + 1..].trim();
            let after = after
                .strip_prefix("as ")
                .ok_or_else(|| ParseError::new(no, 1, "expected `as Id` after the description"))?;
            let (i, tail) = split_word(after);
            id = i.to_string();
            rest = tail;
        } else {
            let (i, tail) = split_word(rest);
            if let Some((a, b)) = i.split_once(':') {
                id = a.to_string();
                label = Some(format!("{b} {tail}").trim().to_string());
                rest = "";
            } else {
                id = i.to_string();
                rest = tail;
            }
        }
        if id.is_empty() {
            return Err(ParseError::new(no, 1, "`state` needs an id"));
        }
        let id = self.with_classes(&id);
        let kind = rest.trim().to_ascii_lowercase();
        if let Some(d) = rest.trim().strip_prefix(':') {
            label = Some(d.trim().to_string());
        }
        if opens {
            let si = self.fc.subgraphs.len();
            self.fc.subgraphs.push(Subgraph {
                id: id.clone(),
                title: label.map_or_else(|| id.clone(), |l| normalize_label(&l)),
                nodes: Vec::new(),
                parent: self.scope(),
                direction: None,
                classes: Vec::new(),
                style: Vec::new(),
            });
            self.stack.push((no, si));
            return Ok(());
        }
        let i = self.state(&id);
        let n = &mut self.fc.nodes[i];
        match kind.as_str() {
            "<<fork>>" | "<<join>>" => n.shape = NodeShape::Fork,
            "<<choice>>" => {
                n.shape = NodeShape::Rhombus;
                n.label.clear();
            }
            _ => {}
        }
        if let Some(l) = label {
            n.label = normalize_label(&l);
        }
        n.explicit = true;
        Ok(())
    }

    /// `--` inside a composite state: start a new concurrent region.
    fn region(&mut self, no: usize) -> Result<(), ParseError> {
        let Some(cur) = self.scope() else {
            return Err(ParseError::new(no, 1, "`--` (concurrent regions) is only allowed inside a composite state"));
        };
        let composite = self.composite_of(cur);
        if cur == composite {
            // First divider: move everything so far into region 0.
            let r0 = self.new_region(composite);
            let moved = std::mem::take(&mut self.fc.subgraphs[composite].nodes);
            self.fc.subgraphs[r0].nodes = moved;
            for k in 0..self.fc.subgraphs.len() {
                if k != r0 && self.fc.subgraphs[k].parent == Some(composite) {
                    self.fc.subgraphs[k].parent = Some(r0);
                }
            }
            self.stack.push((no, r0));
        }
        self.stack.pop();
        let r = self.new_region(composite);
        self.stack.push((no, r));
        Ok(())
    }

    fn new_region(&mut self, composite: usize) -> usize {
        let si = self.fc.subgraphs.len();
        self.fc.subgraphs.push(Subgraph {
            id: format!("__region{si}"),
            title: String::new(),
            nodes: Vec::new(),
            parent: Some(composite),
            direction: None,
            classes: vec!["region".into()],
            style: vec![("stroke-dasharray".into(), "5 4".into()), ("fill-opacity".into(), "0".into())],
        });
        si
    }

    /// The composite state a scope belongs to (a region's parent, or itself).
    fn composite_of(&self, s: usize) -> usize {
        if self.fc.subgraphs[s].id.starts_with("__region") {
            self.fc.subgraphs[s].parent.unwrap_or(s)
        } else {
            s
        }
    }

    /// Strip `:::class` from an id, applying the class.
    fn with_classes(&mut self, raw: &str) -> String {
        let mut parts = raw.split(":::");
        let id = parts.next().unwrap_or("").trim().to_string();
        let classes: Vec<String> = parts.map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
        for c in classes {
            self.add_class(&id, &c);
        }
        id
    }

    fn add_class(&mut self, id: &str, class: &str) {
        if let Some(si) = self.fc.subgraph_index(id) {
            self.fc.subgraphs[si].classes.push(class.to_string());
        } else {
            let i = self.state(id);
            self.fc.nodes[i].classes.push(class.to_string());
        }
    }

    /// A transition endpoint: `[*]` becomes this scope's start or stop node.
    fn endpoint(&mut self, raw: &str, source: bool) -> String {
        let id = self.with_classes(raw);
        if id != "[*]" {
            if self.fc.subgraph_index(&id).is_none() {
                self.state(&id);
            }
            return id;
        }
        let scope = self.scope().map_or("root".to_string(), |s| s.to_string());
        let (pid, shape) = if source {
            (format!("__start_{scope}"), NodeShape::Start)
        } else {
            (format!("__end_{scope}"), NodeShape::Stop)
        };
        let i = self.state(&pid);
        let n = &mut self.fc.nodes[i];
        n.shape = shape;
        n.label.clear();
        n.explicit = true;
        pid
    }

    fn describe(&mut self, id: &str, d: &str) {
        if let Some(si) = self.fc.subgraph_index(id) {
            self.fc.subgraphs[si].title = normalize_label(d);
            return;
        }
        let i = self.state(id);
        let n = &mut self.fc.nodes[i];
        // The first description replaces the id; later ones are added on new lines.
        if n.explicit && n.label != n.id {
            n.label = format!("{}\n{}", n.label, normalize_label(d));
        } else {
            n.label = normalize_label(d);
        }
        n.explicit = true;
    }

    fn note(&mut self, left: bool, target: &str, text: &str) {
        let target = target.trim().to_string();
        if self.fc.subgraph_index(&target).is_none() {
            self.state(&target);
        }
        self.notes += 1;
        let id = format!("__note{}", self.notes);
        let i = self.state(&id);
        let n = &mut self.fc.nodes[i];
        n.shape = NodeShape::Note;
        n.label = normalize_label(text);
        n.explicit = true;
        n.classes.push("note".into());
        let (from, to) = if left { (id, target) } else { (target, id) };
        self.fc.edges.push(Edge {
            from,
            to,
            label: None,
            line: LineStyle::Dotted,
            head_start: ArrowHead::None,
            head_end: ArrowHead::None,
            length: 1,
            style: Vec::new(),
        });
    }

    /// Find or create a state in the current scope.
    fn state(&mut self, id: &str) -> usize {
        if let Some(&i) = self.index.get(id) {
            return i;
        }
        self.fc.nodes.push(Node {
            id: id.to_string(),
            label: id.to_string(),
            shape: NodeShape::Round,
            classes: Vec::new(),
            style: Vec::new(),
            explicit: false,
            link: None,
        });
        let i = self.fc.nodes.len() - 1;
        self.index.insert(id.to_string(), i);
        if let Some(s) = self.scope() {
            self.fc.subgraphs[s].nodes.push(id.to_string());
        }
        i
    }

    fn finish(mut self) -> Flowchart {
        // A state first used as a plain state and later opened as a composite
        // (`A --> B` then `state B { ... }`) is the composite: drop the node.
        let sub_ids: std::collections::HashSet<String> = self.fc.subgraphs.iter().map(|s| s.id.clone()).collect();
        self.fc.nodes.retain(|n| !sub_ids.contains(&n.id));
        for sg in &mut self.fc.subgraphs {
            sg.nodes.retain(|n| !sub_ids.contains(n));
        }
        self.fc
    }
}

fn split_word(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], s[i..].trim()),
        None => (s, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(src: &str) -> Flowchart {
        match crate::parse(src).unwrap().diagram {
            g2mermaid_core::Diagram::State(f) => f,
            _ => panic!("not a state diagram"),
        }
    }

    #[test]
    fn states_and_transitions() {
        let f = parse("stateDiagram-v2\n[*] --> Still\nStill --> Moving : push\nMoving --> [*]\nstate \"Crashed hard\" as Crash\nMoving --> Crash\nCrash : still smoking");
        let ids: Vec<_> = f.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["__start_root", "Still", "Moving", "__end_root", "Crash"]);
        assert_eq!(f.nodes[0].shape, NodeShape::Start);
        assert_eq!(f.nodes[3].shape, NodeShape::Stop);
        assert_eq!(f.nodes[1].shape, NodeShape::Round);
        assert_eq!(f.nodes[4].label, "Crashed hard\nstill smoking");
        assert_eq!(f.edges[1].label.as_deref(), Some("push"));
    }

    #[test]
    fn composites_regions_and_markers() {
        let f = parse(
            "stateDiagram\ndirection LR\n[*] --> Active\nstate Active {\n  direction TB\n  [*] --> A\n  A --> [*]\n  --\n  [*] --> B\n}\nstate f <<fork>>\nstate c <<choice>>\nActive --> f\nf --> c",
        );
        assert_eq!(f.direction, Direction::LR);
        assert!(f.node("Active").is_none(), "composite is a subgraph, not a node");
        let active = f.subgraph_index("Active").unwrap();
        assert_eq!(f.subgraphs[active].direction, Some(Direction::TB));
        let regions: Vec<_> = f.subgraphs.iter().filter(|s| s.parent == Some(active)).collect();
        assert_eq!(regions.len(), 2);
        assert!(regions[0].nodes.contains(&"A".to_string()) && regions[1].nodes.contains(&"B".to_string()));
        // Each region has its own start node.
        assert_eq!(f.nodes.iter().filter(|n| n.shape == NodeShape::Start).count(), 3);
        assert_eq!(f.node("f").unwrap().shape, NodeShape::Fork);
        assert_eq!(f.node("c").unwrap().shape, NodeShape::Rhombus);
        assert!(f.node("c").unwrap().label.is_empty());
    }

    #[test]
    fn notes_classes_and_errors() {
        let f = parse("stateDiagram-v2\nA --> B\nnote right of A : hi\nnote left of B\n  two\n  lines\nend note\nclassDef hot fill:#f00\nclass A hot\nB:::hot");
        let notes: Vec<_> = f.nodes.iter().filter(|n| n.shape == NodeShape::Note).collect();
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[1].label, "two\nlines");
        assert_eq!(f.edges.iter().filter(|e| e.line == LineStyle::Dotted).count(), 2);
        assert_eq!(f.node("A").unwrap().classes, ["hot"]);
        assert_eq!(f.node("B").unwrap().classes, ["hot"]);
        assert!(crate::parse("stateDiagram\nstate X {\nA --> B").is_err());
        assert!(crate::parse("stateDiagram\n--").is_err());
        assert!(crate::parse("stateDiagram\nnote left of A\nnever closed").is_err());
    }
}
