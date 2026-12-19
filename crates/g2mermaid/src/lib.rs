//! # g2mermaid
//!
//! A pure-Rust renderer for [Mermaid](https://mermaid.js.org) diagram syntax.
//! No JavaScript, browser or Node is involved: text goes in, SVG, PNG, PDF or JSON
//! comes out. Backgrounds are transparent by default so diagrams sit cleanly
//! on any page, slide or document.
//!
//! ```
//! let svg = g2mermaid::render_svg("flowchart LR\n  A[Write] --> B[Render]", &Default::default()).unwrap();
//! assert!(svg.starts_with("<svg"));
//! ```
//!
//! The pipeline is `parse -> layout -> render`; each step is exposed so hosts
//! can stop anywhere (for example take the [`Scene`] and draw it natively).
//!
//! Supported diagram types: flowchart (`flowchart` / `graph`) and sequence (`sequenceDiagram`). See the
//! repository's `docs/ROADMAP.md` for what comes next.

pub use g2mermaid_core as core;
pub use g2mermaid_core::{Diagram, Document, Scene, TextMeasurer, Theme};
pub use g2mermaid_layout::{EdgeStyle, LayoutOptions, SequenceSpacing, Spacing};
pub use g2mermaid_parse::ParseError;
pub use g2mermaid_render::SvgOptions;

/// Output formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Svg,
    #[cfg(feature = "png")]
    Png,
    #[cfg(feature = "pdf")]
    Pdf,
    #[cfg(feature = "json")]
    Json,
}

impl Format {
    /// Guess a format from a file extension (`svg`, `png`, `pdf`, `json`).
    pub fn from_extension(ext: &str) -> Option<Format> {
        match ext.to_ascii_lowercase().as_str() {
            "svg" => Some(Format::Svg),
            #[cfg(feature = "png")]
            "png" => Some(Format::Png),
            #[cfg(feature = "pdf")]
            "pdf" => Some(Format::Pdf),
            #[cfg(feature = "json")]
            "json" => Some(Format::Json),
            _ => None,
        }
    }
}

/// Everything that controls rendering. `Options::default()` gives the light
/// theme, transparent background, orthogonal edges.
#[derive(Debug, Clone)]
pub struct Options {
    /// Theme to use. `None`: the source's `theme` setting if any, else light.
    pub theme: Option<Theme>,
    /// Apply `themeVariables` and `theme` from the diagram source.
    pub use_source_config: bool,
    pub layout: LayoutOptions,
    /// Background color; `None` = the theme's (transparent for built-in themes).
    pub background: Option<String>,
    pub svg: SvgOptions,
    /// PNG pixel density (2.0 = sharp on high-DPI screens).
    pub png_scale: f32,
    /// Load system fonts for PNG/PDF output (fallback for characters Lato lacks).
    pub system_fonts: bool,
    /// Font used for measuring text. Defaults to the embedded Lato.
    pub measurer: TextMeasurer,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            theme: None,
            use_source_config: true,
            layout: LayoutOptions::default(),
            background: None,
            svg: SvgOptions::default(),
            png_scale: 2.0,
            system_fonts: true,
            measurer: TextMeasurer::default_font(),
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Parse(ParseError),
    #[cfg(feature = "png")]
    Png(g2mermaid_render::PngError),
    #[cfg(feature = "pdf")]
    Pdf(g2mermaid_render::PdfError),
    #[cfg(feature = "json")]
    Json(serde_json::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Parse(e) => write!(f, "syntax error at {e}"),
            #[cfg(feature = "png")]
            Error::Png(e) => write!(f, "{e}"),
            #[cfg(feature = "pdf")]
            Error::Pdf(e) => write!(f, "{e}"),
            #[cfg(feature = "json")]
            Error::Json(e) => write!(f, "JSON: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<ParseError> for Error {
    fn from(e: ParseError) -> Self {
        Error::Parse(e)
    }
}

/// Parse Mermaid source.
pub fn parse(src: &str) -> Result<Document, Error> {
    Ok(g2mermaid_parse::parse(src)?)
}

/// The theme that will be used for `doc` under `opts`.
pub fn resolve_theme(doc: &Document, opts: &Options) -> Theme {
    let mut theme = match (&opts.theme, opts.use_source_config) {
        (Some(t), _) => t.clone(),
        (None, true) => doc.config.theme.as_deref().and_then(Theme::by_name).unwrap_or_default(),
        (None, false) => Theme::default(),
    };
    if opts.use_source_config {
        theme.apply_mermaid_variables(&doc.config.theme_variables);
    }
    if let Some(bg) = &opts.background {
        theme.background = Some(bg.clone());
    }
    theme
}

/// Lay out a parsed document.
pub fn layout(doc: &Document, opts: &Options) -> Scene {
    let theme = resolve_theme(doc, opts);
    match &doc.diagram {
        Diagram::Flowchart(fc) => g2mermaid_layout::layout_flowchart(fc, &theme, &opts.layout, &opts.measurer),
        Diagram::Sequence(sq) => g2mermaid_layout::layout_sequence(sq, &theme, &opts.layout, &opts.measurer),
        Diagram::State(fc) => g2mermaid_layout::layout_state(fc, &theme, &opts.layout, &opts.measurer),
    }
}

/// Mermaid source to an SVG document.
pub fn render_svg(src: &str, opts: &Options) -> Result<String, Error> {
    let doc = parse(src)?;
    let scene = layout(&doc, opts);
    let mut so = opts.svg.clone();
    if so.title.is_none() {
        so.title = doc.config.title.clone();
    }
    Ok(g2mermaid_render::to_svg(&scene, &so))
}

/// Mermaid source to PNG bytes.
#[cfg(feature = "png")]
pub fn render_png(src: &str, opts: &Options) -> Result<Vec<u8>, Error> {
    let svg = render_svg(src, opts)?;
    let po = g2mermaid_render::PngOptions {
        scale: opts.png_scale,
        fonts: vec![opts.measurer.font_data().to_vec()],
        system_fonts: opts.system_fonts,
    };
    g2mermaid_render::svg_to_png(&svg, &po).map_err(Error::Png)
}

/// Mermaid source to vector PDF bytes (page size = diagram size, text embedded and selectable).
#[cfg(feature = "pdf")]
pub fn render_pdf(src: &str, opts: &Options) -> Result<Vec<u8>, Error> {
    let svg = render_svg(src, opts)?;
    let po = g2mermaid_render::PdfOptions {
        fonts: vec![opts.measurer.font_data().to_vec()],
        system_fonts: opts.system_fonts,
    };
    g2mermaid_render::svg_to_pdf(&svg, &po).map_err(Error::Pdf)
}

/// Mermaid source to the laid-out scene as JSON (for hosts that draw natively).
#[cfg(feature = "json")]
pub fn render_json(src: &str, opts: &Options) -> Result<String, Error> {
    let doc = parse(src)?;
    serde_json::to_string_pretty(&layout(&doc, opts)).map_err(Error::Json)
}

/// Render to any format, as bytes.
pub fn render(src: &str, format: Format, opts: &Options) -> Result<Vec<u8>, Error> {
    match format {
        Format::Svg => render_svg(src, opts).map(String::into_bytes),
        #[cfg(feature = "png")]
        Format::Png => render_png(src, opts),
        #[cfg(feature = "pdf")]
        Format::Pdf => render_pdf(src, opts),
        #[cfg(feature = "json")]
        Format::Json => render_json(src, opts).map(String::into_bytes),
    }
}
