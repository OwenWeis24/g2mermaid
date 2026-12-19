//! Label text normalization: quotes, `<br>`, entity codes, markdown strings.
//!
//! Bold and italic (from markdown strings or `<b>`/`<i>`/`<strong>`/`<em>` tags)
//! become the inline markers of `g2mermaid_core::text` (`BOLD_MARK`, `ITALIC_MARK`).

use g2mermaid_core::text::{BOLD_MARK, ITALIC_MARK};

/// Turn a raw label as written in the source into display text with `\n` line breaks.
pub(crate) fn normalize_label(raw: &str) -> String {
    let mut s = raw.trim();
    // Markdown strings: "`**bold** text`"
    let markdown = s.len() >= 2 && s.starts_with('`') && s.ends_with('`');
    if markdown {
        s = &s[1..s.len() - 1];
    }
    let mut out = replace_br(s);
    if markdown {
        out = markdown_emphasis(&out);
        // Markdown strings keep their real newlines.
        out = out.lines().map(str::trim).collect::<Vec<_>>().join("\n");
    }
    out = strip_tags(&out);
    decode_entities(&out)
}

fn replace_br(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if lower[i..].starts_with("<br") {
            if let Some(end) = lower[i..].find('>') {
                let inner = &lower[i + 3..i + end];
                if inner.trim().trim_end_matches('/').trim().is_empty() {
                    out.push('\n');
                    i += end + 1;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `**bold**` / `__bold__` and `*italic*` / `_italic_` to markers. Underscores
/// only count at word edges, so `snake_case_name` stays as written.
fn markdown_emphasis(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let (mut bold, mut italic) = (false, false);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '*' || c == '_' {
            let double = chars.get(i + 1) == Some(&c);
            let n = if double { 2 } else { 1 };
            let prev = i.checked_sub(1).map(|k| chars[k]);
            let next = chars.get(i + n).copied();
            let word = |x: Option<char>| x.is_some_and(|x| x.is_alphanumeric());
            // Opening needs text after it; closing needs text before it.
            let open = !word(prev) || c == '*';
            let can_open = next.is_some_and(|x| !x.is_whitespace()) && open;
            let can_close = prev.is_some_and(|x| !x.is_whitespace()) && (!word(next) || c == '*');
            let active = if double { bold } else { italic };
            if (active && can_close) || (!active && can_open && closes_later(&chars, i + n, c, n)) {
                out.push(if double { BOLD_MARK } else { ITALIC_MARK });
                if double {
                    bold = !bold;
                } else {
                    italic = !italic;
                }
                i += n;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn closes_later(chars: &[char], from: usize, c: char, n: usize) -> bool {
    (from..chars.len())
        .any(|k| chars[k] == c && (n == 1 || chars.get(k + 1) == Some(&c)) && !chars[k - 1].is_whitespace() && k > from)
}

/// Remove simple HTML tags such as `<span>` (but not `a < b`); `<b>`, `<strong>`,
/// `<i>` and `<em>` become bold/italic markers.
fn strip_tags(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            let j = i + 1 + usize::from(chars.get(i + 1) == Some(&'/'));
            if chars.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                if let Some(end) = chars[j..].iter().position(|&c| c == '>') {
                    let name: String = chars[j..j + end]
                        .iter()
                        .take_while(|c| c.is_ascii_alphanumeric())
                        .collect::<String>()
                        .to_ascii_lowercase();
                    match name.as_str() {
                        "b" | "strong" => out.push(BOLD_MARK),
                        "i" | "em" => out.push(ITALIC_MARK),
                        _ => {}
                    }
                    i = j + end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Mermaid entity codes: `#quot;`, `#35;` (decimal), plus HTML `&amp;` style.
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find(['#', '&']) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        if let Some(semi) = after.find(';') {
            let name = &after[..semi];
            let decoded = match name {
                "quot" => Some('"'),
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                "semi" => Some(';'),
                "colon" => Some(':'),
                "hash" | "num" => Some('#'),
                n if !n.is_empty() && n.len() <= 7 => {
                    let n = n.strip_prefix('#').unwrap_or(n);
                    if let Some(hex) = n.strip_prefix('x').or_else(|| n.strip_prefix('X')) {
                        u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                    } else {
                        n.parse::<u32>().ok().and_then(char::from_u32)
                    }
                }
                _ => None,
            };
            if let Some(c) = decoded {
                out.push(c);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push_str(&rest[pos..pos + 1]);
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(normalize_label("a<br>b<BR/>c<br />d"), "a\nb\nc\nd");
        assert_eq!(normalize_label("say #quot;hi#quot; #35;1"), "say \"hi\" #1");
        assert_eq!(normalize_label("<b>bold</b> a < b"), "\u{E000}bold\u{E000} a < b");
        assert_eq!(normalize_label("`**Big** deal`"), "\u{E000}Big\u{E000} deal");
        assert_eq!(
            normalize_label("`*so* _very_ snake_case 2*3`"),
            "\u{E001}so\u{E001} \u{E001}very\u{E001} snake_case 2*3"
        );
        assert_eq!(normalize_label("<em>x</em>"), "\u{E001}x\u{E001}");
        assert_eq!(normalize_label("C# & F#"), "C# & F#");
    }
}
