//! Flowchart parser (`graph` / `flowchart`).
//!
//! The source is split into statements (newlines and `;` outside brackets and
//! quotes). Each statement is either a keyword statement (`subgraph`, `end`,
//! `direction`, `classDef`, `class`, `style`, `linkStyle`, `click`, ...) or a
//! chain: `nodes (link nodes)*`, where `nodes` is `node (& node)*`.

use crate::text::normalize_label;
use crate::{Line, ParseError};
use g2mermaid_core::flowchart::{
    ArrowHead, Direction, Edge, Flowchart, LineStyle, Node, NodeLink, StyleDecls, Subgraph,
};
use g2mermaid_core::shape::NodeShape;
use std::collections::HashMap;

pub(crate) fn parse_flowchart(lines: &[Line]) -> Result<Flowchart, ParseError> {
    let mut b = Builder::default();
    let header = lines[0].text;
    let lead = header.len() - header.trim_start().len();
    let h = header.trim_start();
    let kw_len = h.find(|c: char| c.is_whitespace() || c == ';').unwrap_or(h.len());
    let mut rest = &h[kw_len..];
    let mut col = lead + kw_len;
    // Optional direction.
    let trimmed = rest.trim_start();
    col += rest.len() - trimmed.len();
    rest = trimmed;
    let dir_len = rest.find(|c: char| c.is_whitespace() || c == ';').unwrap_or(rest.len());
    if dir_len > 0 {
        let tok = &rest[..dir_len];
        match Direction::parse(tok) {
            Some(d) => {
                b.fc.direction = d;
                rest = &rest[dir_len..];
                col += dir_len;
            }
            None => {
                return Err(ParseError::new(
                    lines[0].no,
                    col + 1,
                    format!("unknown direction `{tok}` (use TB, TD, BT, LR or RL)"),
                ))
            }
        }
    }
    b.line(rest, lines[0].no, col)?;
    for l in &lines[1..] {
        b.line(l.text, l.no, 0)?;
    }
    b.finish(lines.last().map_or(1, |l| l.no))
}

#[derive(Default)]
struct Builder {
    fc: Flowchart,
    node_index: HashMap<String, usize>,
    stack: Vec<usize>,
    member_of: HashMap<String, usize>,
    link_styles: Vec<(usize, Vec<usize>, StyleDecls)>,
}

/// A link as written between two node groups.
#[derive(Debug, Clone, PartialEq)]
struct Link {
    line: LineStyle,
    head_start: ArrowHead,
    head_end: ArrowHead,
    length: usize,
    label: Option<String>,
}

impl Builder {
    fn line(&mut self, text: &str, no: usize, col0: usize) -> Result<(), ParseError> {
        for (off, stmt) in split_statements(text) {
            let t = stmt.trim_start();
            if t.trim().is_empty() {
                continue;
            }
            let col = col0 + off + (stmt.len() - t.len());
            self.statement(t.trim_end(), no, col)?;
        }
        Ok(())
    }

    fn statement(&mut self, s: &str, no: usize, col: usize) -> Result<(), ParseError> {
        let word_end = s.find(char::is_whitespace).unwrap_or(s.len());
        let word = &s[..word_end];
        let rest = s[word_end..].trim();
        let err = |c: usize, m: String| ParseError::new(no, col + c + 1, m);
        match word {
            "subgraph" => {
                let (id, title) = parse_subgraph_header(rest, self.fc.subgraphs.len());
                let parent = self.stack.last().copied();
                self.fc.subgraphs.push(Subgraph {
                    id,
                    title,
                    nodes: Vec::new(),
                    parent,
                    direction: None,
                    classes: Vec::new(),
                    style: Vec::new(),
                });
                self.stack.push(self.fc.subgraphs.len() - 1);
            }
            "end" if rest.is_empty() => {
                if self.stack.pop().is_none() {
                    return Err(err(0, "`end` without a matching `subgraph`".into()));
                }
            }
            "direction" => {
                let d =
                    Direction::parse(rest).ok_or_else(|| err(word_end + 1, format!("unknown direction `{rest}`")))?;
                match self.stack.last() {
                    Some(&i) => self.fc.subgraphs[i].direction = Some(d),
                    None => self.fc.direction = d,
                }
            }
            "classDef" => {
                let (names, decls) = split_first_word(rest);
                if names.is_empty() {
                    return Err(err(word_end, "`classDef` needs a class name".into()));
                }
                let decls = parse_decls(decls);
                for n in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                    match self.fc.class_defs.iter_mut().find(|(k, _)| k == n) {
                        Some((_, d)) => d.extend(decls.clone()),
                        None => self.fc.class_defs.push((n.to_string(), decls.clone())),
                    }
                }
            }
            "class" => {
                let mut toks: Vec<&str> = rest.split_whitespace().collect();
                let class = toks.pop().filter(|_| !toks.is_empty()).ok_or_else(|| {
                    err(word_end, "`class` needs node ids and a class name, e.g. `class a,b important`".into())
                })?;
                let ids = toks.join(" ");
                for id in ids.split(',').map(str::trim).filter(|i| !i.is_empty()) {
                    if let Some(si) = self.fc.subgraph_index(id) {
                        self.fc.subgraphs[si].classes.push(class.to_string());
                    } else {
                        let i = self.ensure_node(id, false);
                        self.fc.nodes[i].classes.push(class.to_string());
                    }
                }
            }
            "style" => {
                let (id, decls) = split_first_word(rest);
                if id.is_empty() {
                    return Err(err(word_end, "`style` needs a node id".into()));
                }
                let decls = parse_decls(decls);
                if let Some(si) = self.fc.subgraph_index(id) {
                    self.fc.subgraphs[si].style.extend(decls);
                } else {
                    let i = self.ensure_node(id, false);
                    self.fc.nodes[i].style.extend(decls);
                }
            }
            "linkStyle" => {
                let (which, decls) = split_first_word(rest);
                let decls = parse_decls(decls);
                if which == "default" {
                    self.fc.default_link_style.extend(decls);
                } else {
                    let mut idx = Vec::new();
                    for n in which.split(',') {
                        let n = n.trim();
                        idx.push(n.parse::<usize>().map_err(|_| {
                            err(word_end + 1, format!("`linkStyle` expects link numbers or `default`, got `{n}`"))
                        })?);
                    }
                    self.link_styles.push((no, idx, decls));
                }
            }
            "click" => {
                let (id, rest) = split_first_word(rest);
                if !id.is_empty() {
                    let link = parse_click(rest);
                    if link != NodeLink::default() {
                        let i = self.ensure_node(id, false);
                        self.fc.nodes[i].link = Some(link);
                    }
                }
            }
            // Accessibility statements do not affect static output.
            "callback" | "href" => {}
            w if w.starts_with("accTitle") || w.starts_with("accDescr") => {}
            _ => self.chain(s, no, col)?,
        }
        Ok(())
    }

    fn chain(&mut self, s: &str, no: usize, col: usize) -> Result<(), ParseError> {
        let mut cur = Cur { c: s.chars().collect(), i: 0, line: no, col0: col };
        let mut prev = self.node_group(&mut cur)?;
        loop {
            cur.ws();
            if cur.eof() {
                break;
            }
            skip_edge_id(&mut cur);
            let link = parse_link(&mut cur)?
                .ok_or_else(|| cur.err(format!("expected a link such as `-->` but found `{}`", cur.rest_preview())))?;
            cur.ws();
            if cur.eof() {
                return Err(cur.err("expected a node after the link".into()));
            }
            let next = self.node_group(&mut cur)?;
            for a in &prev {
                for b in &next {
                    self.fc.edges.push(Edge {
                        from: a.clone(),
                        to: b.clone(),
                        label: link.label.clone(),
                        line: link.line,
                        head_start: link.head_start,
                        head_end: link.head_end,
                        length: link.length.max(1),
                        style: Vec::new(),
                    });
                }
            }
            prev = next;
        }
        Ok(())
    }

    fn node_group(&mut self, cur: &mut Cur) -> Result<Vec<String>, ParseError> {
        let mut ids = vec![self.node_ref(cur)?];
        loop {
            let save = cur.i;
            cur.ws();
            if cur.peek() == Some('&') {
                cur.i += 1;
                cur.ws();
                ids.push(self.node_ref(cur)?);
            } else {
                cur.i = save;
                break;
            }
        }
        Ok(ids)
    }

    fn node_ref(&mut self, cur: &mut Cur) -> Result<String, ParseError> {
        cur.ws();
        let id = cur.ident();
        if id.is_empty() {
            return Err(cur.err(format!("expected a node id but found `{}`", cur.rest_preview())));
        }
        let shape = parse_shape(cur)?;
        let mut classes = Vec::new();
        while cur.starts_with(":::") {
            cur.i += 3;
            let c = cur.ident();
            if c.is_empty() {
                return Err(cur.err("expected a class name after `:::`".into()));
            }
            classes.push(c);
        }
        let i = self.ensure_node(&id, true);
        let node = &mut self.fc.nodes[i];
        if let Some((sh, label)) = shape {
            if let Some(sh) = sh {
                node.shape = sh;
            }
            if let Some(label) = label {
                node.label = label;
            }
            node.explicit = true;
        }
        node.classes.extend(classes);
        Ok(id)
    }

    /// Find or create a node. `in_scope` records subgraph membership.
    fn ensure_node(&mut self, id: &str, in_scope: bool) -> usize {
        let i = match self.node_index.get(id) {
            Some(&i) => i,
            None => {
                self.fc.nodes.push(Node {
                    id: id.to_string(),
                    label: id.to_string(),
                    shape: NodeShape::Rect,
                    classes: Vec::new(),
                    style: Vec::new(),
                    explicit: false,
                    link: None,
                });
                self.node_index.insert(id.to_string(), self.fc.nodes.len() - 1);
                self.fc.nodes.len() - 1
            }
        };
        if in_scope {
            if let Some(&sg) = self.stack.last() {
                if !self.member_of.contains_key(id) && self.fc.subgraphs[sg].id != id {
                    self.member_of.insert(id.to_string(), sg);
                    self.fc.subgraphs[sg].nodes.push(id.to_string());
                }
            }
        }
        i
    }

    fn finish(mut self, last_line: usize) -> Result<Flowchart, ParseError> {
        if let Some(&open) = self.stack.last() {
            return Err(ParseError::new(
                last_line,
                1,
                format!("subgraph `{}` is not closed with `end`", self.fc.subgraphs[open].id),
            ));
        }
        // A bare reference to a subgraph id (e.g. `A --> mySubgraph`) is an edge
        // to the cluster, not a new node.
        let sub_ids: Vec<String> = self.fc.subgraphs.iter().map(|s| s.id.clone()).collect();
        self.fc.nodes.retain(|n| n.explicit || !sub_ids.contains(&n.id));
        let kept: std::collections::HashSet<String> = self.fc.nodes.iter().map(|n| n.id.clone()).collect();
        for sg in &mut self.fc.subgraphs {
            sg.nodes.retain(|n| kept.contains(n));
        }
        let n_edges = self.fc.edges.len();
        for (line, idx, decls) in self.link_styles {
            for i in idx {
                let e = self.fc.edges.get_mut(i).ok_or_else(|| {
                    ParseError::new(
                        line,
                        1,
                        format!("`linkStyle {i}`: there are only {n_edges} links (numbered from 0)"),
                    )
                })?;
                e.style.extend(decls.clone());
            }
        }
        Ok(self.fc)
    }
}

/// `id`, `id [Title]`, `id["Title"]`, `"Title"`, or `Several words`.
fn parse_subgraph_header(rest: &str, n: usize) -> (String, String) {
    let rest = rest.trim();
    if rest.is_empty() {
        let id = format!("subgraph{n}");
        return (id, String::new());
    }
    if let (Some(open), true) = (rest.find('['), rest.ends_with(']')) {
        let id = rest[..open].trim();
        let inner = rest[open + 1..rest.len() - 1].trim();
        let title = normalize_label(strip_quotes(inner));
        let id = if id.is_empty() { title.clone() } else { id.to_string() };
        return (id, title);
    }
    let title = normalize_label(strip_quotes(rest));
    (strip_quotes(rest).to_string(), title)
}

/// The part of `click id ...` after the id:
/// `"url"`, `href "url"`, `callback`, `call fn(args)`, then optional `"tooltip"` and target.
fn parse_click(rest: &str) -> NodeLink {
    // Split into words, keeping quoted strings whole.
    let mut words: Vec<(String, bool)> = Vec::new();
    let mut chars = rest.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let w: String = chars.by_ref().take_while(|&c| c != '"').collect();
            words.push((w, true));
        } else {
            let mut w = String::new();
            let mut depth = 0;
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() && depth == 0 {
                    break;
                }
                depth += i32::from(c == '(') - i32::from(c == ')');
                w.push(c);
                chars.next();
            }
            words.push((w, false));
        }
    }
    let mut link = NodeLink::default();
    let mut it = words.into_iter().peekable();
    match it.peek() {
        Some((w, false)) if w == "href" => {
            it.next();
            link.url = it.next().filter(|(_, q)| *q).map(|(u, _)| u);
        }
        Some((_, true)) => link.url = it.next().map(|(u, _)| u),
        Some((w, false)) if w == "call" => {
            it.next();
            it.next();
        }
        Some(_) => {
            it.next(); // callback name
        }
        None => {}
    }
    for (w, quoted) in it {
        if quoted && link.tooltip.is_none() {
            link.tooltip = Some(normalize_label(&w)).map(|t| g2mermaid_core::text::strip_markup(&t));
        } else if !quoted && matches!(w.as_str(), "_blank" | "_self" | "_parent" | "_top") {
            link.target = Some(w);
        }
    }
    link.url = link.url.filter(|u| safe_url(u));
    link
}

/// Keep only links that cannot run script: http(s), mailto, anchors and relative paths.
fn safe_url(u: &str) -> bool {
    let t = u.trim().to_ascii_lowercase();
    if t.is_empty() {
        return false;
    }
    match t.find(':') {
        Some(p) if !t[..p].contains(['/', '?', '#']) => matches!(&t[..p], "http" | "https" | "mailto"),
        _ => true,
    }
}

fn strip_quotes(s: &str) -> &str {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn split_first_word(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], s[i..].trim()),
        None => (s, ""),
    }
}

/// `fill:#f9f,stroke:#333,stroke-width:4px` (commas inside parentheses are kept).
pub(crate) fn parse_decls(s: &str) -> StyleDecls {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut push = |cur: &mut String| {
        if let Some((k, v)) = cur.split_once(':') {
            let (k, v) = (k.trim(), v.trim().trim_end_matches(';').trim());
            if !k.is_empty() && !v.is_empty() {
                out.push((k.to_string(), v.to_string()));
            }
        }
        cur.clear();
    };
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth <= 0 => {
                push(&mut cur);
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    push(&mut cur);
    out
}

/// Split a line into statements at `;`, ignoring `;` inside quotes, brackets and `|labels|`.
/// Returns (byte offset, statement).
fn split_statements(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote = false;
    let mut pipe = false;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match c {
            '"' => quote = !quote,
            _ if quote => {}
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth -= 1,
            '|' if depth <= 0 => pipe = !pipe,
            ';' if depth <= 0 && !pipe => {
                out.push((start, &text[start..i]));
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push((start, &text[start..]));
    out
}

/// Character cursor over one statement.
struct Cur {
    c: Vec<char>,
    i: usize,
    line: usize,
    col0: usize,
}

impl Cur {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn at(&self, k: usize) -> Option<char> {
        self.c.get(self.i + k).copied()
    }
    fn eof(&self) -> bool {
        self.i >= self.c.len()
    }
    fn ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }
    fn starts_with(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(k, ch)| self.c.get(self.i + k) == Some(&ch))
    }
    fn count(&mut self, ch: char) -> usize {
        let st = self.i;
        while self.peek() == Some(ch) {
            self.i += 1;
        }
        self.i - st
    }
    fn err(&self, m: String) -> ParseError {
        ParseError::new(self.line, self.col0 + self.i + 1, m)
    }
    fn rest_preview(&self) -> String {
        self.c[self.i.min(self.c.len())..].iter().take(20).collect()
    }
    /// A node id: letters, digits, `_`, plus `-` and `.` when followed by a
    /// letter or digit (so `a-b` is one id but `a-->b` is not).
    fn ident(&mut self) -> String {
        let st = self.i;
        while let Some(c) = self.peek() {
            let ok = c.is_alphanumeric()
                || c == '_'
                || ((c == '-' || c == '.')
                    && self.i > st
                    && self.at(1).is_some_and(|n| n.is_alphanumeric() || n == '_'));
            if !ok {
                break;
            }
            self.i += 1;
        }
        self.c[st..self.i].iter().collect()
    }
}

/// Skip an edge id such as `e1@` in `A e1@--> B`.
fn skip_edge_id(cur: &mut Cur) {
    let save = cur.i;
    let id = cur.ident();
    if !id.is_empty() && cur.peek() == Some('@') && cur.at(1).is_some_and(|c| "-=~<ox".contains(c)) {
        cur.i += 1;
    } else {
        cur.i = save;
    }
}

const SHAPES: &[(&str, &str, NodeShape)] = &[
    ("(((", ")))", NodeShape::DoubleCircle),
    ("((", "))", NodeShape::Circle),
    ("([", "])", NodeShape::Stadium),
    ("(", ")", NodeShape::Round),
    ("[[", "]]", NodeShape::Subroutine),
    ("[(", ")]", NodeShape::Cylinder),
    ("{{", "}}", NodeShape::Hexagon),
    ("{", "}", NodeShape::Rhombus),
    (">", "]", NodeShape::Asymmetric),
];

/// Parse a shape right after a node id. Returns (shape, label) if present.
#[allow(clippy::type_complexity)]
fn parse_shape(cur: &mut Cur) -> Result<Option<(Option<NodeShape>, Option<String>)>, ParseError> {
    if cur.starts_with("@{") {
        return parse_at_shape(cur).map(Some);
    }
    // Slanted shapes: [/ /]  [\ \]  [/ \]  [\ /]
    if cur.starts_with("[/") || cur.starts_with("[\\") {
        let lean_right = cur.at(1) == Some('/');
        cur.i += 2;
        let (text, closer) = read_text(cur, &["/]", "\\]"], None)?;
        let shape = match (lean_right, closer) {
            (true, 0) => NodeShape::Parallelogram,
            (true, _) => NodeShape::Trapezoid,
            (false, 1) => NodeShape::ParallelogramAlt,
            (false, _) => NodeShape::TrapezoidAlt,
        };
        return Ok(Some((Some(shape), Some(text))));
    }
    for (open, close, shape) in SHAPES {
        if cur.starts_with(open) {
            cur.i += open.chars().count();
            let nest = if open.len() == 1 {
                Some((open.chars().next().unwrap(), close.chars().next().unwrap()))
            } else {
                None
            };
            let (text, _) = read_text(cur, &[close], nest)?;
            return Ok(Some((Some(*shape), Some(text))));
        }
    }
    if cur.peek() == Some('[') {
        cur.i += 1;
        let (text, _) = read_text(cur, &["]"], Some(('[', ']')))?;
        return Ok(Some((Some(NodeShape::Rect), Some(text))));
    }
    Ok(None)
}

/// Read label text up to one of `closers`. Returns the normalized text and
/// which closer ended it. `nest` allows balanced inner brackets for 1-char closers.
fn read_text(cur: &mut Cur, closers: &[&str], nest: Option<(char, char)>) -> Result<(String, usize), ParseError> {
    let start = cur.i;
    cur.ws();
    if cur.peek() == Some('"') {
        cur.i += 1;
        let st = cur.i;
        while cur.peek().is_some_and(|c| c != '"') {
            cur.i += 1;
        }
        if cur.eof() {
            return Err(cur.err("unterminated string: missing closing `\"`".into()));
        }
        let text: String = cur.c[st..cur.i].iter().collect();
        cur.i += 1;
        cur.ws();
        for (k, cl) in closers.iter().enumerate() {
            if cur.starts_with(cl) {
                cur.i += cl.chars().count();
                return Ok((normalize_label(&text), k));
            }
        }
        return Err(cur.err(format!("expected `{}` after the quoted label", closers[0])));
    }
    cur.i = start;
    let mut depth = 0;
    while !cur.eof() {
        if let Some((o, c)) = nest {
            if cur.peek() == Some(o) {
                depth += 1;
                cur.i += 1;
                continue;
            }
            if cur.peek() == Some(c) && depth > 0 {
                depth -= 1;
                cur.i += 1;
                continue;
            }
        }
        for (k, cl) in closers.iter().enumerate() {
            if cur.starts_with(cl) {
                let text: String = cur.c[start..cur.i].iter().collect();
                cur.i += cl.chars().count();
                return Ok((normalize_label(&text), k));
            }
        }
        cur.i += 1;
    }
    cur.i = start;
    Err(cur.err(format!("missing `{}` to close the node label", closers[0])))
}

/// `id@{ shape: diamond, label: "Decide" }`
fn parse_at_shape(cur: &mut Cur) -> Result<(Option<NodeShape>, Option<String>), ParseError> {
    cur.i += 2;
    let st = cur.i;
    let mut quote = false;
    while let Some(c) = cur.peek() {
        if c == '"' {
            quote = !quote;
        } else if c == '}' && !quote {
            break;
        }
        cur.i += 1;
    }
    if cur.eof() {
        return Err(cur.err("missing `}` to close `@{ ... }`".into()));
    }
    let body: String = cur.c[st..cur.i].iter().collect();
    cur.i += 1;
    let (mut shape, mut label) = (None, None);
    for (k, v) in split_kv(&body) {
        match k.as_str() {
            "shape" => {
                shape = Some(NodeShape::from_name(&v).ok_or_else(|| cur.err(format!("unknown shape `{v}`")))?);
            }
            "label" => label = Some(normalize_label(&v)),
            _ => {}
        }
    }
    Ok((shape, label))
}

fn split_kv(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut parts = Vec::new();
    let mut quote = false;
    let mut cur = String::new();
    for c in body.chars() {
        if c == '"' {
            quote = !quote;
        }
        if (c == ',' || c == '\n') && !quote {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    parts.push(cur);
    for p in parts {
        if let Some((k, v)) = p.split_once(':') {
            out.push((k.trim().to_string(), strip_quotes(v.trim()).to_string()));
        }
    }
    out
}

fn end_head(cur: &mut Cur) -> ArrowHead {
    match cur.peek() {
        Some('>') => {
            cur.i += 1;
            ArrowHead::Arrow
        }
        Some(c @ ('o' | 'x')) if !cur.at(1).is_some_and(|n| n.is_alphanumeric() || n == '_') => {
            cur.i += 1;
            if c == 'o' {
                ArrowHead::Circle
            } else {
                ArrowHead::Cross
            }
        }
        _ => ArrowHead::None,
    }
}

/// Parse a link at the cursor. `Ok(None)` if there is no link here.
fn parse_link(cur: &mut Cur) -> Result<Option<Link>, ParseError> {
    let save = cur.i;
    let mut head_start = ArrowHead::None;
    match (cur.peek(), cur.at(1)) {
        (Some('<'), Some('-' | '=' | '.')) => {
            head_start = ArrowHead::Arrow;
            cur.i += 1;
        }
        (Some('o'), Some('-' | '=' | '.')) => {
            head_start = ArrowHead::Circle;
            cur.i += 1;
        }
        (Some('x'), Some('-' | '=' | '.')) => {
            head_start = ArrowHead::Cross;
            cur.i += 1;
        }
        _ => {}
    }
    let fail = |cur: &mut Cur| {
        cur.i = save;
        Ok(None)
    };
    let mut link = match cur.peek() {
        Some('~') => {
            let n = cur.count('~');
            if n < 3 {
                return fail(cur);
            }
            Link { line: LineStyle::Invisible, head_start, head_end: ArrowHead::None, length: n - 2, label: None }
        }
        Some(ch @ ('-' | '=')) => {
            let n = cur.count(ch);
            let line = if ch == '=' { LineStyle::Thick } else { LineStyle::Solid };
            if ch == '-' && cur.peek() == Some('.') {
                let dots = cur.count('.');
                if cur.peek() == Some('-') {
                    cur.i += 1;
                    let head_end = end_head(cur);
                    Link { line: LineStyle::Dotted, head_start, head_end, length: dots, label: None }
                } else if n == 1 && dots == 1 {
                    // `-. text .->`
                    labelled(cur, LineStyle::Dotted, head_start)?
                } else {
                    return fail(cur);
                }
            } else {
                let head_end = end_head(cur);
                if head_end != ArrowHead::None {
                    if n < 2 {
                        return fail(cur);
                    }
                    Link { line, head_start, head_end, length: n - 1, label: None }
                } else if n >= 3 {
                    Link { line, head_start, head_end, length: n - 2, label: None }
                } else if n == 2 {
                    // `-- text -->` / `== text ==>`
                    labelled(cur, line, head_start)?
                } else {
                    return fail(cur);
                }
            }
        }
        _ => return fail(cur),
    };
    // `-->|text|`
    let after = cur.i;
    cur.ws();
    if cur.peek() == Some('|') {
        cur.i += 1;
        let st = cur.i;
        while cur.peek().is_some_and(|c| c != '|') {
            cur.i += 1;
        }
        if cur.eof() {
            return Err(cur.err("missing closing `|` for the link label".into()));
        }
        let text: String = cur.c[st..cur.i].iter().collect();
        cur.i += 1;
        link.label = Some(normalize_label(strip_quotes(&text)));
    } else {
        cur.i = after;
    }
    Ok(Some(link))
}

/// Label form: the opener (`--`, `==`, `-.`) was consumed; read text up to the closer.
fn labelled(cur: &mut Cur, line: LineStyle, head_start: ArrowHead) -> Result<Link, ParseError> {
    let st = cur.i;
    let closer_at = |cur: &Cur, k: usize| -> bool {
        let c = |o: usize| cur.c.get(k + o).copied();
        match line {
            LineStyle::Solid => c(0) == Some('-') && c(1) == Some('-'),
            LineStyle::Thick => c(0) == Some('=') && c(1) == Some('='),
            _ => {
                c(0) == Some('.') && {
                    let mut o = 0;
                    while c(o) == Some('.') {
                        o += 1;
                    }
                    c(o) == Some('-')
                }
            }
        }
    };
    let mut k = st;
    // Skip a quoted label as a unit.
    let mut quote = false;
    while k < cur.c.len() {
        if cur.c[k] == '"' {
            quote = !quote;
        } else if !quote && closer_at(cur, k) && k > st {
            break;
        }
        k += 1;
    }
    if k >= cur.c.len() {
        return Err(cur.err("link label is not closed (expected e.g. `-- text -->`)".into()));
    }
    let text: String = cur.c[st..k].iter().collect();
    cur.i = k;
    let length = match line {
        LineStyle::Dotted => {
            let dots = cur.count('.');
            cur.i += 1; // the '-'
            dots
        }
        LineStyle::Thick => cur.count('=').saturating_sub(1),
        _ => cur.count('-').saturating_sub(1),
    };
    let head_end = end_head(cur);
    let length =
        if head_end == ArrowHead::None && line != LineStyle::Dotted { length.saturating_sub(1) } else { length };
    Ok(Link {
        line,
        head_start,
        head_end,
        length: length.max(1),
        label: Some(normalize_label(strip_quotes(text.trim()))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fc(src: &str) -> Flowchart {
        match crate::parse(src).unwrap().diagram {
            g2mermaid_core::Diagram::Flowchart(f) => f,
            _ => panic!("not a flowchart"),
        }
    }

    fn link(s: &str) -> Link {
        let mut cur = Cur { c: s.chars().collect(), i: 0, line: 1, col0: 0 };
        let l = parse_link(&mut cur).unwrap().unwrap_or_else(|| panic!("no link in {s}"));
        assert!(cur.eof(), "leftover after {s}: {}", cur.rest_preview());
        l
    }

    #[test]
    fn click_directives() {
        let f = fc("flowchart LR\nA-->B-->C-->D\nclick A \"https://example.com\" \"Open it\" _blank\nclick B href \"/docs\"\nclick C myCallback \"Tip\"\nclick D \"javascript:alert(1)\"");
        let a = f.node("A").unwrap().link.clone().unwrap();
        assert_eq!(a.url.as_deref(), Some("https://example.com"));
        assert_eq!(a.tooltip.as_deref(), Some("Open it"));
        assert_eq!(a.target.as_deref(), Some("_blank"));
        assert_eq!(f.node("B").unwrap().link.as_ref().unwrap().url.as_deref(), Some("/docs"));
        let c = f.node("C").unwrap().link.clone().unwrap();
        assert_eq!((c.url, c.tooltip.as_deref()), (None, Some("Tip")));
        assert!(f.node("D").unwrap().link.is_none());
    }

    #[test]
    fn header_and_direction() {
        assert_eq!(fc("graph LR\nA-->B").direction, Direction::LR);
        assert_eq!(fc("flowchart TD\nA").direction, Direction::TB);
        assert_eq!(fc("flowchart\nA").direction, Direction::TB);
        assert_eq!(fc("graph RL; A-->B").edges.len(), 1);
        assert!(crate::parse("graph XY\nA").is_err());
    }

    #[test]
    fn links() {
        use ArrowHead::*;
        use LineStyle::*;
        let l = link("-->");
        assert_eq!((l.line, l.head_end, l.length), (Solid, Arrow, 1));
        assert_eq!(link("--->").length, 2);
        let l = link("---");
        assert_eq!((l.head_end, l.length), (None, 1));
        let l = link("-.->");
        assert_eq!((l.line, l.head_end), (Dotted, Arrow));
        assert_eq!(link("-..->").length, 2);
        assert_eq!(link("-.-").head_end, None);
        let l = link("==>");
        assert_eq!((l.line, l.head_end), (Thick, Arrow));
        assert_eq!(link("===").head_end, None);
        assert_eq!(link("~~~").line, Invisible);
        assert_eq!(link("--o").head_end, Circle);
        assert_eq!(link("--x").head_end, Cross);
        let l = link("<-->");
        assert_eq!((l.head_start, l.head_end), (Arrow, Arrow));
        let l = link("o--o");
        assert_eq!((l.head_start, l.head_end), (Circle, Circle));
        let l = link("x==x");
        assert_eq!((l.line, l.head_start, l.head_end), (Thick, Cross, Cross));
        let l = link("-->|yes|");
        assert_eq!(l.label.as_deref(), Some("yes"));
        let l = link("-- some text -->");
        assert_eq!((l.label.as_deref(), l.head_end), (Some("some text"), Arrow));
        let l = link("-- open text ---");
        assert_eq!((l.label.as_deref(), l.head_end), (Some("open text"), None));
        let l = link("-. maybe .->");
        assert_eq!((l.line, l.label.as_deref()), (Dotted, Some("maybe")));
        let l = link("== strong ==>");
        assert_eq!((l.line, l.label.as_deref()), (Thick, Some("strong")));
    }

    #[test]
    fn shapes() {
        let f = fc("flowchart TD\n a[Rect] --> b(Round) --> c([Stadium]) --> d[[Sub]] --> e[(DB)]\n f((Circle)) --> g(((Double))) --> h>Flag] --> i{Decide} --> j{{Hex}}\n k[/Lean R/] --> l[\\Lean L\\] --> m[/Trap\\] --> n[\\Inv/]");
        let shapes: Vec<NodeShape> = f.nodes.iter().map(|n| n.shape).collect();
        use NodeShape::*;
        assert_eq!(
            shapes,
            vec![
                Rect,
                Round,
                Stadium,
                Subroutine,
                Cylinder,
                Circle,
                DoubleCircle,
                Asymmetric,
                Rhombus,
                Hexagon,
                Parallelogram,
                ParallelogramAlt,
                Trapezoid,
                TrapezoidAlt
            ]
        );
        assert_eq!(f.node("i").unwrap().label, "Decide");
        assert_eq!(f.node("e").unwrap().label, "DB");
    }

    #[test]
    fn labels_and_quotes() {
        let f = fc("graph TD\nA[\"Quoted (with) [brackets]\"] --> B[line1<br>line2]\nC(outer (inner) text)");
        assert_eq!(f.node("A").unwrap().label, "Quoted (with) [brackets]");
        assert_eq!(f.node("B").unwrap().label, "line1\nline2");
        assert_eq!(f.node("C").unwrap().label, "outer (inner) text");
    }

    #[test]
    fn chains_and_ampersand() {
        let f = fc("graph TD\nA --> B --> C\nD & E --> F & G");
        assert_eq!(f.edges.len(), 2 + 4);
        assert_eq!((f.edges[2].from.as_str(), f.edges[2].to.as_str()), ("D", "F"));
        assert_eq!((f.edges[5].from.as_str(), f.edges[5].to.as_str()), ("E", "G"));
    }

    #[test]
    fn ids_with_dashes_and_no_spaces() {
        let f = fc("graph TD\nmy-node-->other_node\na-.->b\nc==>d");
        let ids: Vec<&str> = f.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, vec!["my-node", "other_node", "a", "b", "c", "d"]);
    }

    #[test]
    fn subgraphs() {
        let f = fc("flowchart TB\n c1-->a2\n subgraph one\n  a1-->a2\n end\n subgraph two [Second]\n  direction LR\n  b1-->b2\n  subgraph inner\n   x\n  end\n end\n one --> two");
        assert_eq!(f.subgraphs.len(), 3);
        // Mentions outside a subgraph do not bind; the first subgraph mentioning a node owns it.
        assert_eq!(f.subgraphs[0].nodes, vec!["a1", "a2"]);
        assert_eq!(f.subgraphs[1].title, "Second");
        assert_eq!(f.subgraphs[1].direction, Some(Direction::LR));
        assert_eq!(f.subgraphs[2].parent, Some(1));
        assert!(f.node("one").is_none(), "edge to a subgraph id must not create a node");
        assert_eq!(f.edges.last().unwrap().to, "two");
    }

    #[test]
    fn styles() {
        let f = fc("graph TD\nA:::hot --> B\nclassDef hot fill:#f96,stroke:#333,stroke-width:2px\nclass B hot\nstyle A fill:rgb(1, 2, 3),color:#fff\nlinkStyle 0 stroke:#f00,stroke-width:3px\nlinkStyle default stroke:#999");
        assert_eq!(f.node("A").unwrap().classes, vec!["hot"]);
        assert_eq!(f.node("B").unwrap().classes, vec!["hot"]);
        assert_eq!(f.class_def("hot").unwrap().len(), 3);
        assert_eq!(f.node("A").unwrap().style[0], ("fill".into(), "rgb(1, 2, 3)".into()));
        assert_eq!(f.edges[0].style.len(), 2);
        assert_eq!(f.default_link_style.len(), 1);
    }

    #[test]
    fn at_shape_syntax() {
        let f = fc("flowchart LR\nA@{ shape: diamond, label: \"Ready?\" } --> B@{shape: cyl}");
        assert_eq!(f.node("A").unwrap().shape, NodeShape::Rhombus);
        assert_eq!(f.node("A").unwrap().label, "Ready?");
        assert_eq!(f.node("B").unwrap().shape, NodeShape::Cylinder);
    }

    #[test]
    fn semicolons_and_comments() {
        let f = fc("graph TD;\n%% comment\nA-->B; B-->C;\nD[has; semicolon]");
        assert_eq!(f.edges.len(), 2);
        assert_eq!(f.node("D").unwrap().label, "has; semicolon");
    }

    #[test]
    fn errors_have_positions() {
        let e = crate::parse("graph TD\nA --> ").unwrap_err();
        assert_eq!(e.line, 2);
        let e = crate::parse("graph TD\n  A[unclosed --> B").unwrap_err();
        assert_eq!(e.line, 2);
        assert!(e.message.contains("]"));
        let e = crate::parse("graph TD\nsubgraph x\nA").unwrap_err();
        assert!(e.message.contains("not closed"));
        let e = crate::parse("graph TD\nend").unwrap_err();
        assert!(e.message.contains("end"));
        let e = crate::parse("graph TD\nA --> B\nlinkStyle 5 stroke:#f00").unwrap_err();
        assert_eq!(e.line, 3);
    }
}
