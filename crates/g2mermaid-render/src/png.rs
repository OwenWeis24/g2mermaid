use resvg::{tiny_skia, usvg};

/// PNG output settings.
#[derive(Debug, Clone)]
pub struct PngOptions {
    /// Pixel density: 1.0 = one pixel per SVG unit, 2.0 for high-DPI screens.
    pub scale: f32,
    /// Extra fonts to register (the default font should be included; see
    /// `TextMeasurer::font_data`).
    pub fonts: Vec<Vec<u8>>,
    /// Also load the operating system's fonts (fallback for scripts the
    /// embedded font lacks). Slower on first use.
    pub system_fonts: bool,
}

impl Default for PngOptions {
    fn default() -> Self {
        PngOptions { scale: 2.0, fonts: vec![g2mermaid_core::text::DEFAULT_FONT.to_vec()], system_fonts: true }
    }
}

#[derive(Debug)]
pub enum PngError {
    Svg(String),
    Size,
    Encode(String),
}

impl std::fmt::Display for PngError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PngError::Svg(e) => write!(f, "invalid SVG: {e}"),
            PngError::Size => write!(f, "image size is zero or too large"),
            PngError::Encode(e) => write!(f, "PNG encoding failed: {e}"),
        }
    }
}

impl std::error::Error for PngError {}

/// Rasterize an SVG document to PNG bytes. Transparent areas stay transparent.
pub fn svg_to_png(svg: &str, opts: &PngOptions) -> Result<Vec<u8>, PngError> {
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
    let tree = usvg::Tree::from_str(svg, &uo).map_err(|e| PngError::Svg(e.to_string()))?;
    let size = tree.size();
    let w = (size.width() * opts.scale).ceil() as u32;
    let h = (size.height() * opts.scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or(PngError::Size)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(opts.scale, opts.scale), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| PngError::Encode(e.to_string()))
}
