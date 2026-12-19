//! Renderers: [`Scene`](g2mermaid_core::Scene) -> SVG text, SVG -> PNG (feature `png`, via resvg)
//! and SVG -> vector PDF (feature `pdf`, via svg2pdf).
//!
//! The SVG writer emits plain presentation attributes (`fill="..."`) rather than
//! CSS variables, because many SVG consumers (resvg, PDF converters, some image
//! pipelines) ignore stylesheets. Every element also carries class names, so a
//! web page can still restyle the diagram with CSS, which beats presentation
//! attributes in specificity.

mod svg;

pub use svg::{to_svg, SvgOptions};

#[cfg(feature = "png")]
mod png;
#[cfg(feature = "png")]
pub use png::{svg_to_png, PngError, PngOptions};

#[cfg(feature = "pdf")]
mod pdf;
#[cfg(feature = "pdf")]
pub use pdf::{svg_to_pdf, PdfError, PdfOptions};
