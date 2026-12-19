//! End-to-end checks over every example diagram in the repository.

use g2mermaid::Options;
use std::path::Path;

fn examples() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/flowchart");
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "mmd"))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(&p).unwrap()))
        .collect();
    v.sort();
    v
}

#[test]
fn every_example_renders_to_svg_png_pdf_json() {
    let opts = Options { system_fonts: false, ..Default::default() };
    for (name, src) in examples() {
        let svg = g2mermaid::render_svg(&src, &opts).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"), "{name}");
        let png = g2mermaid::render_png(&src, &opts).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(&png[1..4], b"PNG", "{name}");
        let pdf = g2mermaid::render_pdf(&src, &opts).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(pdf.starts_with(b"%PDF"), "{name}");
        let json = g2mermaid::render_json(&src, &opts).unwrap();
        assert!(json.contains("\"nodes\""), "{name}");
    }
}

#[test]
fn transparent_by_default_and_background_on_request() {
    let svg = g2mermaid::render_svg("graph TD\nA-->B", &Options::default()).unwrap();
    assert!(!svg.contains("class=\"background\""));
    let opts = Options { background: Some("#ffffff".into()), ..Default::default() };
    let svg = g2mermaid::render_svg("graph TD\nA-->B", &opts).unwrap();
    assert!(svg.contains("class=\"background\""));
}

#[test]
fn source_theme_is_applied() {
    let svg = g2mermaid::render_svg("%%{init: {'theme':'dark'}}%%\ngraph TD\nA-->B", &Options::default()).unwrap();
    assert!(svg.contains(&g2mermaid::Theme::dark().node_fill));
}

#[test]
fn svg_snapshot_basic() {
    let (_, src) = examples().into_iter().find(|(n, _)| n == "01-basic").unwrap();
    insta::assert_snapshot!(g2mermaid::render_svg(&src, &Options::default()).unwrap());
}
