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
    fn measures_real_widths() {
        let m = TextMeasurer::default_font();
        let narrow = m.line_width("iiii", 16.0);
        let wide = m.line_width("WWWW", 16.0);
        assert!(narrow > 0.0 && wide > narrow * 2.0);
        assert!(m.line_height(16.0) >= 19.2);
    }
}
