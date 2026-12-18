//! Label text normalization: quotes, `<br>`, entity codes, markdown strings.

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
        out = out.replace("**", "").replace("__", "");
        // Markdown strings wrap on real newlines and keep them.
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

/// Remove simple HTML tags such as `<b>` or `</i>` (but not `a < b`).
fn strip_tags(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            let j = i + 1 + usize::from(chars.get(i + 1) == Some(&'/'));
            if chars.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                if let Some(end) = chars[j..].iter().position(|&c| c == '>') {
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
        assert_eq!(normalize_label("<b>bold</b> a < b"), "bold a < b");
        assert_eq!(normalize_label("`**Big** deal`"), "Big deal");
        assert_eq!(normalize_label("C# & F#"), "C# & F#");
    }
}
