//! Text measurement with real font metrics.
//!
//! Layout must know how big every label is. Guessing from character counts
//! makes boxes that are too wide or too narrow once the text is actually drawn,
//! so labels are measured with the glyph advances of a real font. The default
//! font (Lato Regular, SIL OFL 1.1) is embedded, and renderers register the
//! same font, so measured and drawn text always agree.

use crate::geom::Size;
use std::borrow::Cow;

/// The embedded default font (Lato Regular). See `assets/fonts/OFL.txt`.
pub static DEFAULT_FONT: &[u8] = include_bytes!("../../../assets/fonts/Lato-Regular.ttf");
/// Family name of [`DEFAULT_FONT`].
pub const DEFAULT_FONT_FAMILY: &str = "Lato";

/// Measures text using one font's metrics.
#[derive(Clone)]
pub struct TextMeasurer {
    data: Cow<'static, [u8]>,
    units_per_em: f64,
    ascender: f64,
    descender: f64,
    line_gap: f64,
}

impl std::fmt::Debug for TextMeasurer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextMeasurer").field("units_per_em", &self.units_per_em).finish()
    }
}

impl Default for TextMeasurer {
    fn default() -> Self {
        Self::default_font()
    }
}

impl TextMeasurer {
    /// Measurer for the embedded default font.
    pub fn default_font() -> Self {
        Self::from_font_data(Cow::Borrowed(DEFAULT_FONT)).expect("embedded font parses")
    }

    /// Measurer for any TrueType/OpenType font. Returns `None` if it does not parse.
    pub fn from_font_data(data: Cow<'static, [u8]>) -> Option<Self> {
        let face = ttf_parser::Face::parse(&data, 0).ok()?;
        let upem = face.units_per_em() as f64;
        let (asc, desc, gap) = (face.ascender() as f64, face.descender() as f64, face.line_gap() as f64);
        Some(Self { units_per_em: upem, ascender: asc, descender: desc, line_gap: gap, data })
    }

    /// The font bytes (renderers register these so drawing matches measuring).
    pub fn font_data(&self) -> &[u8] {
        &self.data
    }

    /// Distance from the top of a line box to its baseline, at `size` px.
    pub fn ascent(&self, size: f64) -> f64 {
        self.ascender / self.units_per_em * size
    }
    /// Positive distance from the baseline to the bottom of the glyph box.
    pub fn descent(&self, size: f64) -> f64 {
        -self.descender / self.units_per_em * size
    }
    /// Recommended distance between baselines, at `size` px (at least 1.2 em).
    pub fn line_height(&self, size: f64) -> f64 {
        let natural = (self.ascender - self.descender + self.line_gap) / self.units_per_em * size;
        natural.max(size * 1.2)
    }

    /// Advance width of one line of text, in px.
    pub fn line_width(&self, text: &str, size: f64) -> f64 {
        let face = match ttf_parser::Face::parse(&self.data, 0) {
            Ok(f) => f,
            Err(_) => return text.chars().count() as f64 * size * 0.55,
        };
        let k = size / self.units_per_em;
        let mut w = 0.0;
        for ch in text.chars() {
            match face.glyph_index(ch).and_then(|g| face.glyph_hor_advance(g)) {
                Some(adv) => w += adv as f64 * k,
                // Not in this font: the renderer falls back to a system font.
                // Estimate: CJK and other wide scripts take a full em.
                None => w += if is_wide(ch) { size } else { size * 0.6 },
            }
        }
        w
    }

    /// Size of a block of lines at `size` px.
    pub fn measure(&self, lines: &[String], size: f64) -> Size {
        let w = lines.iter().map(|l| self.line_width(l, size)).fold(0.0, f64::max);
        let h = self.line_height(size) * lines.len().max(1) as f64;
        Size::new(w, h)
    }
}

/// Inline markup inside label strings: toggles bold on/off. Parsers turn
/// `**x**`, `<b>x</b>` and `<strong>` into a pair of these. Private-use code
/// point, so it never clashes with real text. Use [`strip_markup`] for plain text.
pub const BOLD_MARK: char = '\u{E000}';
/// Inline markup: toggles italic on/off (`*x*`, `_x_`, `<i>`, `<em>`).
pub const ITALIC_MARK: char = '\u{E001}';

/// Remove [`BOLD_MARK`] / [`ITALIC_MARK`] from a label.
pub fn strip_markup(s: &str) -> String {
    s.chars().filter(|&c| c != BOLD_MARK && c != ITALIC_MARK).collect()
}

/// A measured piece of a label, ready for line breaking.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// A word (no spaces) in one style.
    Word { text: String, bold: bool, italic: bool, width: f64 },
    /// An inline icon reference such as `fa:fa-car` (the part after `fa-`).
    Icon { name: String, width: f64 },
    /// One or more spaces.
    Space { width: f64 },
    /// A forced line break.
    Newline,
}

impl Token {
    fn width(&self) -> f64 {
        match self {
            Token::Word { width, .. } | Token::Icon { width, .. } | Token::Space { width } => *width,
            Token::Newline => 0.0,
        }
    }
}

/// Parse `fa:fa-car`, `fab:fa-github`, `fas:fa-user` ... into the icon name.
pub fn icon_ref(word: &str) -> Option<&str> {
    let (prefix, rest) = word.split_once(':')?;
    if !matches!(prefix, "fa" | "fab" | "fas" | "far" | "fal" | "fad" | "fak") {
        return None;
    }
    let name = rest.strip_prefix("fa-")?;
    (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some(name)
}

/// Bold text is drawn slightly wider (see the SVG renderer); measure it the same way.
pub const BOLD_WIDTH_FACTOR: f64 = 1.05;

impl TextMeasurer {
    /// Split a label (with inline markup, `\n` breaks and icon references)
    /// into measured tokens. `bold` is the base weight from styles.
    pub fn tokenize(&self, text: &str, size: f64, bold: bool) -> Vec<Token> {
        let (mut b, mut i) = (bold, false);
        let mut out = Vec::new();
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut Vec<Token>, b: bool, i: bool| {
            if word.is_empty() {
                return;
            }
            let w = std::mem::take(word);
            if let Some(name) = icon_ref(&w) {
                out.push(Token::Icon { name: name.to_string(), width: size * 1.15 });
            } else {
                let width = self.line_width(&w, size) * if b { BOLD_WIDTH_FACTOR } else { 1.0 }
                    + if i { size * 0.08 } else { 0.0 };
                out.push(Token::Word { text: w, bold: b, italic: i, width });
            }
        };
        let space = self.line_width(" ", size);
        for c in text.chars() {
            match c {
                BOLD_MARK => {
                    flush(&mut word, &mut out, b, i);
                    b = !b;
                }
                ITALIC_MARK => {
                    flush(&mut word, &mut out, b, i);
                    i = !i;
                }
                '\n' => {
                    flush(&mut word, &mut out, b, i);
                    out.push(Token::Newline);
                }
                c if c.is_whitespace() && c != '\u{a0}' => {
                    flush(&mut word, &mut out, b, i);
                    if !matches!(out.last(), Some(Token::Space { .. })) {
                        out.push(Token::Space { width: space });
                    }
                }
                c => word.push(c),
            }
        }
        flush(&mut word, &mut out, b, i);
        out
    }

    /// Greedy line breaking: lines no wider than `max_width` (when given),
    /// breaking at spaces; a single word wider than the limit is split between
    /// characters. Leading/trailing spaces of each line are dropped.
    pub fn wrap(&self, tokens: Vec<Token>, size: f64, max_width: Option<f64>) -> Vec<Vec<Token>> {
        let max = max_width.unwrap_or(f64::INFINITY);
        let mut lines: Vec<Vec<Token>> = vec![Vec::new()];
        let mut width = 0.0;
        let mut pending_space: Option<Token> = None;
        for t in tokens {
            match t {
                Token::Newline => {
                    lines.push(Vec::new());
                    width = 0.0;
                    pending_space = None;
                }
                Token::Space { .. } => {
                    if !lines.last().unwrap().is_empty() {
                        pending_space = Some(t);
                    }
                }
                t => {
                    let sw = pending_space.as_ref().map_or(0.0, Token::width);
                    if !lines.last().unwrap().is_empty() && width + sw + t.width() > max {
                        lines.push(Vec::new());
                        width = 0.0;
                        pending_space = None;
                    }
                    if let Some(sp) = pending_space.take() {
                        width += sp.width();
                        lines.last_mut().unwrap().push(sp);
                    }
                    // Over-long word on its own line: split it.
                    if let (Token::Word { text, bold, italic, .. }, true) = (&t, t.width() > max) {
                        let k = if *bold { BOLD_WIDTH_FACTOR } else { 1.0 };
                        let mut piece = String::new();
                        for c in text.chars() {
                            let mut trial = piece.clone();
                            trial.push(c);
                            if !piece.is_empty() && self.line_width(&trial, size) * k > max {
                                let w = self.line_width(&piece, size) * k;
                                let full = std::mem::take(&mut piece);
                                lines.last_mut().unwrap().push(Token::Word {
                                    text: full,
                                    bold: *bold,
                                    italic: *italic,
                                    width: w,
                                });
                                lines.push(Vec::new());
                                trial = c.to_string();
                            }
                            piece = trial;
                        }
                        width = self.line_width(&piece, size) * k;
                        lines.last_mut().unwrap().push(Token::Word {
                            text: piece,
                            bold: *bold,
                            italic: *italic,
                            width,
                        });
                        continue;
                    }
                    width += t.width();
                    lines.last_mut().unwrap().push(t);
                }
            }
        }
        lines
    }
}

fn is_wide(c: char) -> bool {
    let u = c as u32;
    (0x1100..=0x115F).contains(&u)
        || (0x2E80..=0xA4CF).contains(&u)
        || (0xAC00..=0xD7A3).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0xFE30..=0xFE4F).contains(&u)
        || (0xFF00..=0xFF60).contains(&u)
        || (0x1F300..=0x1FAFF).contains(&u)
        || (0x20000..=0x3FFFD).contains(&u)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_markup_and_icons() {
        let m = TextMeasurer::default_font();
        let t = m.tokenize("fa:fa-car \u{E000}fast\u{E000} car", 16.0, false);
        assert!(matches!(&t[0], Token::Icon { name, .. } if name == "car"));
        assert!(matches!(&t[2], Token::Word { text, bold: true, .. } if text == "fast"));
        assert!(matches!(&t[4], Token::Word { text, bold: false, .. } if text == "car"));
    }

    #[test]
    fn wraps_at_width() {
        let m = TextMeasurer::default_font();
        let toks = m.tokenize("the quick brown fox jumps over the lazy dog again and again", 16.0, false);
        let lines = m.wrap(toks, 16.0, Some(120.0));
        assert!(lines.len() > 3);
        for l in &lines {
            let w: f64 = l.iter().map(Token::width).sum();
            assert!(w <= 120.0 + 0.01, "line too wide: {w}");
            assert!(!matches!(l.first(), Some(Token::Space { .. })) && !matches!(l.last(), Some(Token::Space { .. })));
        }
        let long = m.wrap(m.tokenize("Supercalifragilisticexpialidocious", 16.0, false), 16.0, Some(80.0));
        assert!(long.len() >= 3);
    }

    #[test]
    fn measures_real_widths() {
        let m = TextMeasurer::default_font();
        let narrow = m.line_width("iiii", 16.0);
        let wide = m.line_width("WWWW", 16.0);
        assert!(narrow > 0.0 && wide > narrow * 2.0);
        assert!(m.line_height(16.0) >= 19.2);
    }
}
