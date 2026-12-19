//! Sequence diagram parser (`sequenceDiagram`).

use crate::text::normalize_label;
use crate::{Line, ParseError};
use g2mermaid_core::sequence::{
    BlockKind, Event, Message, MessageHead, NotePlacement, Participant, ParticipantGroup, ParticipantKind, Sequence,
};

pub(crate) fn parse_sequence(lines: &[Line]) -> Result<Sequence, ParseError> {
    let mut p = Parser { sq: Sequence::default(), group: None, open_blocks: Vec::new(), pending_create: false };
    for (k, line) in lines.iter().enumerate() {
        let mut t = line.text.trim();
        if k == 0 {
            // Header; anything after `sequenceDiagram` on the same line is ignored.
            continue;
        }
        if let Some(s) = t.strip_suffix(';') {
            t = s.trim_end();
        }
        if t.is_empty() {
            continue;
        }
        let col = line.text.len() - line.text.trim_start().len() + 1;
        p.statement(t, line.no, col)?;
    }
    if let Some(&(no, ref what)) = p.open_blocks.last() {
        return Err(ParseError::new(no, 1, format!("`{what}` is never closed with `end`")));
    }
    Ok(p.sq)
}

struct Parser {
    sq: Sequence,
    /// Open `box`, if any.
    group: Option<usize>,
    /// Open blocks and boxes, for `end` matching: (line, keyword).
    open_blocks: Vec<(usize, String)>,
    pending_create: bool,
}

/// Message arrows, longest first. The cross forms come last: `-x` must not
/// split a name such as `api-xyz`.
const ARROWS: &[(&str, bool, MessageHead, bool)] = &[
    ("<<-->>", true, MessageHead::Arrow, true),
    ("<<->>", false, MessageHead::Arrow, true),
    ("-->>", true, MessageHead::Arrow, false),
    ("->>", false, MessageHead::Arrow, false),
    ("--)", true, MessageHead::Open, false),
    ("-)", false, MessageHead::Open, false),
    ("-->", true, MessageHead::None, false),
    ("->", false, MessageHead::None, false),
    ("--x", true, MessageHead::Cross, false),
    ("-x", false, MessageHead::Cross, false),
];

fn split_word(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], s[i..].trim()),
        None => (s, ""),
    }
}

/// Common CSS color names accepted as the first word of `box`.
const COLOR_NAMES: &[&str] = &[
    "aqua",
    "black",
    "blue",
    "fuchsia",
    "gray",
    "grey",
    "green",
    "lime",
    "maroon",
    "navy",
    "olive",
    "orange",
    "purple",
    "red",
    "silver",
    "teal",
    "white",
    "yellow",
    "pink",
    "gold",
    "beige",
    "lavender",
    "ivory",
    "khaki",
    "coral",
    "salmon",
    "tan",
    "plum",
    "orchid",
    "lightblue",
    "lightgreen",
    "lightgray",
    "lightgrey",
    "lightyellow",
    "lightpink",
    "aliceblue",
    "honeydew",
    "mintcream",
    "azure",
    "whitesmoke",
    "transparent",
];

fn split_color(s: &str) -> (Option<String>, &str) {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("rgb") || lower.starts_with("hsl") {
        if let Some(end) = s.find(')') {
            return (Some(s[..=end].to_string()), s[end + 1..].trim());
        }
    }
    let (w, rest) = split_word(s);
    if w.starts_with('#') || COLOR_NAMES.contains(&w.to_ascii_lowercase().as_str()) {
        return (Some(w.to_string()), rest);
    }
    (None, s)
}

impl Parser {
    fn participant(&mut self, id: &str) -> usize {
        if let Some(i) = self.sq.participant(id) {
            return i;
        }
        self.sq.participants.push(Participant { id: id.to_string(), label: id.to_string(), ..Default::default() });
        self.sq.participants.len() - 1
    }

    fn statement(&mut self, t: &str, no: usize, col: usize) -> Result<(), ParseError> {
        let err = |m: String| ParseError::new(no, col, m);
        let (word, rest) = split_word(t);
        let lower = word.to_ascii_lowercase();
        match lower.as_str() {
            "participant" | "actor" | "collections" | "queue" | "boundary" | "control" | "entity" | "database" => {
                self.declare(ParticipantKind::from_name(&lower).unwrap(), rest, no, col)
            }
            "create" => {
                let (kw, r) = split_word(rest);
                let kind = ParticipantKind::from_name(kw)
                    .ok_or_else(|| err(format!("expected `participant` or `actor` after `create`, found `{kw}`")))?;
                self.pending_create = true;
                self.declare(kind, r, no, col)
            }
            "destroy" => {
                if rest.is_empty() {
                    return Err(err("`destroy` needs a participant".into()));
                }
                let i = self.participant(rest);
                self.sq.events.push(Event::Destroy(i));
                Ok(())
            }
            "box" => {
                if self.group.is_some() {
                    return Err(err("boxes cannot be nested".into()));
                }
                let (color, title) = split_color(rest);
                self.sq.groups.push(ParticipantGroup { title: normalize_label(title), color });
                self.group = Some(self.sq.groups.len() - 1);
                self.open_blocks.push((no, "box".into()));
                Ok(())
            }
            "title" => {
                self.sq.title = Some(rest.trim_start_matches(':').trim().to_string());
                Ok(())
            }
            "autonumber" => {
                let ev = if rest.eq_ignore_ascii_case("off") {
                    None
                } else {
                    let mut nums = rest.split_whitespace().filter_map(|n| n.parse::<u32>().ok());
                    Some((nums.next().unwrap_or(1), nums.next().unwrap_or(1)))
                };
                self.sq.events.push(Event::Autonumber(ev));
                Ok(())
            }
            "activate" | "deactivate" => {
                if rest.is_empty() {
                    return Err(err(format!("`{lower}` needs a participant")));
                }
                let i = self.participant(rest);
                self.sq.events.push(if lower == "activate" { Event::Activate(i) } else { Event::Deactivate(i) });
                Ok(())
            }
            "note" => self.note(rest, no, col),
            "loop" | "alt" | "opt" | "par" | "critical" | "break" | "rect" => {
                let kind = match lower.as_str() {
                    "loop" => BlockKind::Loop,
                    "alt" => BlockKind::Alt,
                    "opt" => BlockKind::Opt,
                    "par" => BlockKind::Par,
                    "critical" => BlockKind::Critical,
                    "break" => BlockKind::Break,
                    _ => BlockKind::Rect(rest.to_string()),
                };
                let label = if matches!(kind, BlockKind::Rect(_)) { String::new() } else { normalize_label(rest) };
                self.open_blocks.push((no, lower.clone()));
                self.sq.events.push(Event::BlockStart { kind, label });
                Ok(())
            }
            "else" | "and" | "option" => {
                let parent = self.open_blocks.last().map(|b| b.1.as_str());
                let ok = matches!(
                    (lower.as_str(), parent),
                    ("else", Some("alt")) | ("and", Some("par")) | ("option", Some("critical"))
                );
                if !ok {
                    return Err(err(format!("`{lower}` outside of a matching block")));
                }
                self.sq.events.push(Event::BlockSection { label: normalize_label(rest) });
                Ok(())
            }
            "end" => {
                let Some((_, what)) = self.open_blocks.pop() else {
                    return Err(err("`end` without an open block".into()));
                };
                if what == "box" {
                    self.group = None;
                } else {
                    self.sq.events.push(Event::BlockEnd);
                }
                Ok(())
            }
            // Interactive and accessibility statements: no static meaning.
            "link" | "links" | "properties" | "details" => Ok(()),
            w if w.starts_with("acctitle") || w.starts_with("accdescr") => Ok(()),
            _ => self.message(t, no, col),
        }
    }

    /// `participant A`, `participant A as Alice`, `participant A@{ "type": "database" } as Alice`.
    fn declare(&mut self, mut kind: ParticipantKind, rest: &str, no: usize, col: usize) -> Result<(), ParseError> {
        let created = std::mem::take(&mut self.pending_create);
        let (mut id, mut tail) = match rest.find(|c: char| c.is_whitespace() || c == '@') {
            Some(i) => (&rest[..i], rest[i..].trim_start()),
            None => (rest, ""),
        };
        if id.is_empty() {
            return Err(ParseError::new(no, col, "expected a participant name"));
        }
        if let Some(meta) = tail.strip_prefix('@') {
            let meta = meta.trim_start();
            let end = meta.find('}').ok_or_else(|| ParseError::new(no, col, "`@{` is never closed"))?;
            let body = &meta[1.min(meta.len())..end];
            for pair in body.split(',') {
                if let Some((k, v)) = pair.split_once(':') {
                    if k.trim().trim_matches('"').eq_ignore_ascii_case("type") {
                        if let Some(kd) = ParticipantKind::from_name(v.trim().trim_matches('"')) {
                            kind = kd;
                        }
                    }
                }
            }
            tail = meta[end + 1..].trim_start();
        }
        let mut label = None;
        if let Some(l) = tail.strip_prefix("as ").or_else(|| tail.strip_prefix("as\t")) {
            label = Some(normalize_label(l.trim()));
        } else if !tail.is_empty() {
            // `participant Long name` is not valid Mermaid; keep the whole text as the id.
            id = rest.trim();
        }
        let i = self.participant(id);
        let p = &mut self.sq.participants[i];
        p.kind = kind;
        p.created |= created;
        if let Some(l) = label {
            p.label = l;
        }
        if let Some(g) = self.group {
            p.group = Some(g);
        }
        Ok(())
    }

    /// `left of A: text`, `right of A: text`, `over A: text`, `over A,B: text`.
    fn note(&mut self, rest: &str, no: usize, col: usize) -> Result<(), ParseError> {
        let (place, text) = rest.split_once(':').ok_or_else(|| ParseError::new(no, col, "a note needs `: text`"))?;
        let place = place.trim();
        let lower = place.to_ascii_lowercase();
        let placement = if let Some(who) = lower.strip_prefix("left of") {
            NotePlacement::LeftOf(self.participant(place[place.len() - who.len()..].trim()))
        } else if let Some(who) = lower.strip_prefix("right of") {
            NotePlacement::RightOf(self.participant(place[place.len() - who.len()..].trim()))
        } else if let Some(who) = lower.strip_prefix("over") {
            let who = &place[place.len() - who.len()..];
            let mut ids = who.split(',').map(str::trim).filter(|s| !s.is_empty());
            let a = ids.next().ok_or_else(|| ParseError::new(no, col, "`note over` needs a participant"))?;
            let a = self.participant(a);
            let b = ids.next().map(|b| self.participant(b)).unwrap_or(a);
            NotePlacement::Over(a.min(b), a.max(b))
        } else {
            return Err(ParseError::new(no, col, "expected `left of`, `right of` or `over` after `note`"));
        };
        self.sq.events.push(Event::Note { placement, text: normalize_label(text) });
        Ok(())
    }

    /// `A->>B: text`, with optional `+`/`-` activation shortcuts before the target.
    fn message(&mut self, t: &str, no: usize, col: usize) -> Result<(), ParseError> {
        let (head, text) = match t.split_once(':') {
            Some((h, x)) => (h, x.trim()),
            None => (t, ""),
        };
        let found = ARROWS.iter().find_map(|a| head.find(a.0).map(|pos| (pos, a)));
        let Some((pos, &(tok, dotted, kind, both))) = found else {
            return Err(ParseError::new(
                no,
                col,
                format!("unknown statement `{}`", t.chars().take(40).collect::<String>()),
            ));
        };
        let from = head[..pos].trim();
        let mut to = head[pos + tok.len()..].trim();
        let (mut act, mut deact) = (false, false);
        if let Some(r) = to.strip_prefix('+') {
            act = true;
            to = r.trim();
        } else if let Some(r) = to.strip_prefix('-') {
            deact = true;
            to = r.trim();
        }
        if from.is_empty() || to.is_empty() {
            return Err(ParseError::new(no, col, "a message needs a sender and a receiver, like `A->>B: hello`"));
        }
        let (f, d) = (self.participant(from), self.participant(to));
        self.sq.events.push(Event::Message(Message {
            from: f,
            to: d,
            text: normalize_label(text),
            dotted,
            head: kind,
            both_ends: both,
        }));
        if act {
            self.sq.events.push(Event::Activate(d));
        }
        if deact {
            self.sq.events.push(Event::Deactivate(f));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(src: &str) -> Sequence {
        match crate::parse(src).unwrap().diagram {
            g2mermaid_core::Diagram::Sequence(s) => s,
            _ => panic!("not a sequence diagram"),
        }
    }

    #[test]
    fn participants_and_messages() {
        let s = sq("sequenceDiagram\n participant A as Alice\n actor B as Bob\n A->>+B: Hello<br>there\n B-->>-A: Hi\n A-xB: lost\n A-)B: async\n A<<->>B: both\n A->B: plain");
        assert_eq!(s.participants.len(), 2);
        assert_eq!(s.participants[0].label, "Alice");
        assert_eq!(s.participants[1].kind, ParticipantKind::Actor);
        let msgs: Vec<&Message> =
            s.events.iter().filter_map(|e| if let Event::Message(m) = e { Some(m) } else { None }).collect();
        assert_eq!(msgs[0].text, "Hello\nthere");
        assert!(msgs[1].dotted && msgs[1].head == MessageHead::Arrow);
        assert_eq!(msgs[2].head, MessageHead::Cross);
        assert_eq!(msgs[3].head, MessageHead::Open);
        assert!(msgs[4].both_ends);
        assert_eq!(msgs[5].head, MessageHead::None);
        assert!(matches!(s.events[1], Event::Activate(1)));
        assert!(matches!(s.events[3], Event::Deactivate(1)));
    }

    #[test]
    fn hyphenated_names() {
        let s = sq("sequenceDiagram\n api-gateway->>user-db: query\n user-db-->>api-gateway: rows");
        assert_eq!(s.participants[0].id, "api-gateway");
        assert_eq!(s.participants[1].id, "user-db");
    }

    #[test]
    fn notes_blocks_boxes() {
        let s = sq("sequenceDiagram\n box Aqua Team\n participant A\n participant B\n end\n participant C@{ \"type\": \"database\" } as Store\n autonumber\n loop Every minute\n  A->>B: ping\n end\n alt ok\n  B->>C: save\n else failed\n  B->>A: retry\n end\n Note over A,B: shared\n Note right of C: db\n rect rgb(200, 220, 255)\n  A->>C: x\n end\n create participant D\n A->>D: make\n destroy D\n D-xA: bye");
        assert_eq!(s.groups.len(), 1);
        assert_eq!(s.groups[0].color.as_deref(), Some("Aqua"));
        assert_eq!(s.participants[0].group, Some(0));
        assert_eq!(s.participants[2].kind, ParticipantKind::Database);
        assert_eq!(s.participants[2].label, "Store");
        assert!(s.participants[3].created);
        assert!(s.events.iter().any(|e| matches!(e, Event::BlockSection { label } if label == "failed")));
        assert!(s.events.iter().any(|e| matches!(e, Event::Note { placement: NotePlacement::Over(0, 1), .. })));
        assert!(s
            .events
            .iter()
            .any(|e| matches!(e, Event::BlockStart { kind: BlockKind::Rect(c), .. } if c == "rgb(200, 220, 255)")));
        assert!(s.events.iter().any(|e| matches!(e, Event::Destroy(3))));
    }

    #[test]
    fn errors() {
        assert!(crate::parse("sequenceDiagram\n loop x\n A->>B: y").is_err());
        assert!(crate::parse("sequenceDiagram\n end").is_err());
        assert!(crate::parse("sequenceDiagram\n A B C").is_err());
        assert!(crate::parse("sequenceDiagram\n else x").is_err());
    }
}
