//! SVG -> PDF via `svg2pdf`. The output is fully vector: text stays selectable
//! (the font is embedded and subset) and the page is exactly the diagram's size.
//!
//! `svg2pdf` pins its own `usvg` version (re-exported as `svg2pdf::usvg`), which
//! may differ from the one `resvg` uses for PNG. That is fine: both copies live
//! side by side and the SVG string is the only thing passed between them.

use svg2pdf::usvg;

/// PDF output settings.
#[derive(Debug, Clone)]
pub struct PdfOptions {
    /// Fonts to register and embed (the default font should be included).
    pub fonts: Vec<Vec<u8>>,
    /// Also load the operating system's fonts as a fallback.
    pub system_fonts: bool,
}

impl Default for PdfOptions {
    fn default() -> Self {
        PdfOptions { fonts: vec![g2mermaid_core::text::DEFAULT_FONT.to_vec()], system_fonts: true }
    }
}

#[derive(Debug)]
pub enum PdfError {
    Svg(String),
    Convert(String),
}

impl std::fmt::Display for PdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PdfError::Svg(e) => write!(f, "invalid SVG: {e}"),
            PdfError::Convert(e) => write!(f, "PDF conversion failed: {e}"),
        }
    }
}

impl std::error::Error for PdfError {}

/// Convert an SVG document to PDF bytes. Transparent areas stay unpainted, so
/// the PDF can be placed on any page background.
pub fn svg_to_pdf(svg: &str, opts: &PdfOptions) -> Result<Vec<u8>, PdfError> {
    let mut uo = usvg::Options::default();
    {
        let db = uo.fontdb_mut();
        if opts.system_fonts {
            db.load_system_fonts();
        }
        for f in &opts.fonts {
            db.load_font_data(f.clone());
        }
        db.set_sans_serif_family(g2mermaid_core::text::DEFAULT_FONT_FAMILY);
    }
    let tree = usvg::Tree::from_str(svg, &uo).map_err(|e| PdfError::Svg(e.to_string()))?;
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), svg2pdf::PageOptions::default())
        .map_err(|e| PdfError::Convert(e.to_string()))
}
