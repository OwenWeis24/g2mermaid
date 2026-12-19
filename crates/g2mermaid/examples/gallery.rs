//! Renders every diagram in `examples/` (repository root) into `gallery/`, in
//! the light and dark themes, as SVG and PNG, plus an `index.html` that shows
//! each one on light and dark page backgrounds (to check transparency).
//!
//! Run from the repository root: `cargo run -p g2mermaid --example gallery`

use g2mermaid::{Options, Theme};
use std::fmt::Write;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src_dir = root.join("examples");
    let out = root.join("gallery");
    std::fs::create_dir_all(&out).unwrap();
    let mut files: Vec<_> = walk(&src_dir);
    files.sort();
    let mut html = String::from(
        "<!doctype html><meta charset=utf-8><title>g2mermaid gallery</title>\
         <style>body{font:14px system-ui;margin:24px;background:#888}h2{margin:32px 0 8px}\
         .row{display:flex;gap:16px;flex-wrap:wrap}.light{background:#fff}.dark{background:#0d1117}\
         .cell{padding:16px;border-radius:8px}.cell img{max-width:100%}</style>\
         <h1>g2mermaid gallery</h1><p>Transparent output shown on a light and a dark page.</p>",
    );
    for f in files {
        // Flowcharts keep their bare names; other types are prefixed (`sequence-01-basic`).
        let stem = f.file_stem().unwrap().to_string_lossy().to_string();
        let kind = f.parent().and_then(|p| p.file_name()).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let name = if kind == "flowchart" { stem } else { format!("{kind}-{stem}") };
        let src = std::fs::read_to_string(&f).unwrap();
        let _ = write!(html, "<h2>{name}</h2><div class=row>");
        for theme in ["light", "dark"] {
            let opts =
                Options { theme: Some(Theme::by_name(theme).unwrap()), use_source_config: false, ..Default::default() };
            let svg = g2mermaid::render_svg(&src, &opts).unwrap_or_else(|e| panic!("{name}: {e}"));
            std::fs::write(out.join(format!("{name}-{theme}.svg")), &svg).unwrap();
            let png = g2mermaid::render_png(&src, &opts).unwrap();
            std::fs::write(out.join(format!("{name}-{theme}.png")), png).unwrap();
            let _ = write!(html, "<div class='cell {theme}'><img src='{name}-{theme}.svg'></div>");
        }
        html.push_str("</div>");
    }
    std::fs::write(out.join("index.html"), html).unwrap();
    println!("wrote {}", out.join("index.html").display());
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            v.extend(walk(&p));
        } else if p.extension().is_some_and(|x| x == "mmd") {
            v.push(p);
        }
    }
    v
}
