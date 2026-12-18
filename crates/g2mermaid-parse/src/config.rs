//! Front matter (`---` ... `---`), `%%{init: ...}%%` directives and comments.

use crate::{Line, ParseError};
use g2mermaid_core::SourceConfig;

/// Split off configuration and comments. Returns the config and the remaining
/// lines (comment and directive lines are blanked so line numbers stay true).
pub(crate) fn split_config(src: &str) -> Result<(SourceConfig, Vec<Line<'_>>), ParseError> {
    let mut cfg = SourceConfig::default();
    let raw: Vec<&str> = src.lines().collect();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;

    // Front matter must start on the first non-empty line.
    if let Some(start) = raw.iter().position(|l| !l.trim().is_empty()) {
        if raw[start].trim() == "---" {
            let end = raw[start + 1..]
                .iter()
                .position(|l| l.trim() == "---")
                .map(|p| p + start + 1)
                .ok_or_else(|| ParseError::new(start + 1, 1, "front matter is not closed with `---`"))?;
            parse_front_matter(&raw[start + 1..end], &mut cfg);
            for _ in 0..=end {
                out.push(Line { no: i + 1, text: "" });
                i += 1;
            }
        }
    }

    while i < raw.len() {
        let t = raw[i].trim();
        if t.starts_with("%%{") {
            parse_directive(t, &mut cfg);
            out.push(Line { no: i + 1, text: "" });
        } else if t.starts_with("%%") {
            out.push(Line { no: i + 1, text: "" });
        } else {
            out.push(Line { no: i + 1, text: raw[i] });
        }
        i += 1;
    }
    Ok((cfg, out))
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\''))) {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

/// Minimal YAML subset: `title: x`, `config:` with nested `theme:` and `themeVariables:`.
fn parse_front_matter(lines: &[&str], cfg: &mut SourceConfig) {
    let mut in_vars = false;
    let mut vars_indent = 0;
    for l in lines {
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            continue;
        }
        let indent = l.len() - l.trim_start().len();
        let Some((k, v)) = l.trim().split_once(':') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if in_vars && indent > vars_indent {
            if !v.is_empty() {
                cfg.theme_variables.push((k.to_string(), unquote(v)));
            }
            continue;
        }
        in_vars = false;
        match k {
            "title" => cfg.title = Some(unquote(v)),
            "theme" => cfg.theme = Some(unquote(v)),
            "themeVariables" => {
                in_vars = true;
                vars_indent = indent;
            }
            _ => {}
        }
    }
}

/// `%%{init: {"theme": "dark", "themeVariables": {"primaryColor": "#fff"}}}%%`
/// (single or double quotes, also `%%{initialize: ...}%%`).
fn parse_directive(line: &str, cfg: &mut SourceConfig) {
    let body = line.trim_start_matches("%%{").trim_end_matches("}%%");
    let mut p = MiniJson { s: body.chars().collect(), i: 0 };
    p.ws();
    // `init:` / `initialize:` prefix
    let key = p.word();
    if !(key == "init" || key == "initialize") {
        return;
    }
    p.ws();
    if !p.eat(':') {
        return;
    }
    if let Some(v) = p.value() {
        collect(&v, "", cfg);
    }
}

#[derive(Debug)]
enum Val {
    Str(String),
    Obj(Vec<(String, Val)>),
    Other,
}

fn collect(v: &Val, path: &str, cfg: &mut SourceConfig) {
    if let Val::Obj(items) = v {
        for (k, v) in items {
            match (path, k.as_str(), v) {
                ("", "theme", Val::Str(s)) => cfg.theme = Some(s.clone()),
                ("", "themeVariables", Val::Obj(vars)) => {
                    for (vk, vv) in vars {
                        if let Val::Str(s) = vv {
                            cfg.theme_variables.push((vk.clone(), s.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// A tolerant JSON5-ish reader: quoted or bare keys, single or double quotes.
struct MiniJson {
    s: Vec<char>,
    i: usize,
}

impl MiniJson {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_whitespace() {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: char) -> bool {
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn word(&mut self) -> String {
        let st = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_alphanumeric() || "_-.#".contains(self.s[self.i])) {
            self.i += 1;
        }
        self.s[st..self.i].iter().collect()
    }
    fn string(&mut self) -> Option<String> {
        let q = *self.s.get(self.i)?;
        if q != '"' && q != '\'' {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        while let Some(&c) = self.s.get(self.i) {
            self.i += 1;
            if c == q {
                return Some(out);
            }
            if c == '\\' {
                if let Some(&n) = self.s.get(self.i) {
                    out.push(n);
                    self.i += 1;
                }
                continue;
            }
            out.push(c);
        }
        Some(out)
    }
    fn value(&mut self) -> Option<Val> {
        self.ws();
        match self.s.get(self.i)? {
            '{' => {
                self.i += 1;
                let mut items = Vec::new();
                loop {
                    self.ws();
                    if self.eat('}') {
                        break;
                    }
                    let k = match self.string() {
                        Some(k) => k,
                        None => {
                            let w = self.word();
                            if w.is_empty() {
                                return None;
                            }
                            w
                        }
                    };
                    self.ws();
                    if !self.eat(':') {
                        return None;
                    }
                    let v = self.value()?;
                    items.push((k, v));
                    self.ws();
                    self.eat(',');
                }
                Some(Val::Obj(items))
            }
            '[' => {
                // Skip arrays (not used by anything we read).
                let mut depth = 0;
                while let Some(&c) = self.s.get(self.i) {
                    self.i += 1;
                    if c == '[' {
                        depth += 1;
                    } else if c == ']' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
                Some(Val::Other)
            }
            '"' | '\'' => self.string().map(Val::Str),
            _ => {
                let w = self.word();
                if w.is_empty() {
                    None
                } else {
                    Some(Val::Str(w))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_directive() {
        let (cfg, _) =
            split_config("%%{init: {'theme':'dark', 'themeVariables': {'primaryColor': '#ff0000'}}}%%\ngraph TD")
                .unwrap();
        assert_eq!(cfg.theme.as_deref(), Some("dark"));
        assert_eq!(cfg.theme_variables, vec![("primaryColor".to_string(), "#ff0000".to_string())]);
    }

    #[test]
    fn front_matter() {
        let src = "---\ntitle: Hello\nconfig:\n  theme: neutral\n  themeVariables:\n    lineColor: \"#333\"\n---\nflowchart LR\n  A-->B";
        let (cfg, lines) = split_config(src).unwrap();
        assert_eq!(cfg.title.as_deref(), Some("Hello"));
        assert_eq!(cfg.theme.as_deref(), Some("neutral"));
        assert_eq!(cfg.theme_variables[0].1, "#333");
        assert_eq!(lines[7].text, "flowchart LR");
        assert_eq!(lines[7].no, 8);
    }
}
