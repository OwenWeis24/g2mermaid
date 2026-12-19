use g2mermaid_core::flowchart::ArrowHead;
use g2mermaid_core::geom::Point;
use g2mermaid_core::scene::{EdgeHead, Paint, PathCmd, Scene, SceneItem, SceneNode, TextBlock, TextSpan};
use g2mermaid_core::shape::{cylinder_ry, round_radius, NodeShape};
use std::fmt::Write;

/// SVG output settings.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgOptions {
    /// Prefix for element ids, so several diagrams can share one HTML page.
    pub id_prefix: String,
    /// Background color; overrides the scene's. `None` keeps the scene's (transparent by default).
    pub background: Option<String>,
    /// Write `width`/`height` attributes (otherwise only `viewBox`, which scales to its container).
    pub fixed_size: bool,
    /// Accessible title (`<title>` and `aria-label`).
    pub title: Option<String>,
}

impl Default for SvgOptions {
    fn default() -> Self {
        SvgOptions { id_prefix: "g2m".into(), background: None, fixed_size: true, title: None }
    }
}

fn f(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c => o.push(c),
        }
    }
    o
}

fn sanitize_id(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn paint_attrs(p: &Paint) -> String {
    let mut s = format!(r#" fill="{}""#, esc(&p.fill));
    if p.fill != "none" && p.fill_opacity < 1.0 {
        let _ = write!(s, r#" fill-opacity="{}""#, f(p.fill_opacity));
    }
    let _ = write!(s, r#" stroke="{}" stroke-width="{}""#, esc(&p.stroke), f(p.stroke_width));
    if let Some(d) = &p.dash {
        let _ = write!(s, r#" stroke-dasharray="{}""#, esc(d));
    }
    s
}

/// Bold is drawn as a thin outline in the text color rather than with
/// `font-weight`, so it looks the same in every output even when only the
/// regular font is available (resvg and svg2pdf do not synthesize bold).
fn bold_attrs(t: &TextBlock) -> String {
    format!(r#" stroke="{}" stroke-width="{}" stroke-linejoin="round""#, esc(&t.color), f(t.font_size * 0.05))
}

fn span_style(sp: &TextSpan, t: &TextBlock) -> String {
    match (sp.bold, t.bold) {
        (true, false) => bold_attrs(t),
        (false, true) => r#" stroke="none""#.to_string(),
        _ => String::new(),
    }
}

fn text(out: &mut String, t: &TextBlock, class: &str) {
    if t.lines.iter().all(|l| l.is_empty()) {
        return;
    }
    let weight = if t.bold { bold_attrs(t) } else { String::new() };
    // Icons and italics (a skew, for the same reason as bold) need each run placed at its measured x.
    let positioned = t.spans.iter().flatten().any(|s| s.icon.is_some() || s.italic);
    let baselines = t.baselines();
    if !positioned {
        // One <text>, centered by the consumer: stays centered even if a viewer substitutes the font.
        let _ = write!(
            out,
            r#"<text class="{class}" x="{}" font-family="{}" font-size="{}" fill="{}" text-anchor="middle"{weight}>"#,
            f(t.center.x),
            esc(&t.font_family),
            f(t.font_size),
            esc(&t.color)
        );
        for (k, y) in baselines.iter().enumerate() {
            let _ = write!(out, r#"<tspan x="{}" y="{}">"#, f(t.center.x), f(*y));
            match t.spans.get(k) {
                Some(spans) if !spans.is_empty() => {
                    for sp in spans {
                        let st = span_style(sp, t);
                        if st.is_empty() {
                            out.push_str(&esc(&sp.text));
                        } else {
                            let _ = write!(out, "<tspan{st}>{}</tspan>", esc(&sp.text));
                        }
                    }
                }
                _ => out.push_str(&esc(t.lines.get(k).map_or("", String::as_str))),
            }
            out.push_str("</tspan>");
        }
        out.push_str("</text>");
        return;
    }
    // Every run is placed at its measured position.
    let _ = write!(out, r#"<g class="{class}">"#);
    for (k, y) in baselines.iter().enumerate() {
        let Some(spans) = t.spans.get(k) else { continue };
        let lw = t.line_widths.get(k).copied().unwrap_or(0.0);
        let mut x = t.center.x - lw / 2.0;
        for sp in spans {
            if let Some(icon) = &sp.icon {
                let s = t.font_size * 0.95;
                let k = s / icon.view_box;
                let (ix, iy) = (x + (sp.width - s) / 2.0, y - t.font_size * 0.36 - s / 2.0);
                let paint = if icon.stroked {
                    format!(
                        r#" fill="none" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round""#,
                        esc(&t.color),
                        f(icon.view_box / 12.0)
                    )
                } else {
                    format!(r#" fill="{}""#, esc(&t.color))
                };
                let _ = write!(
                    out,
                    r#"<path class="icon icon-{}" transform="translate({} {}) scale({})" d="{}"{paint}/>"#,
                    sanitize_id(&icon.name),
                    f(ix),
                    f(iy),
                    (k * 10000.0).round() / 10000.0,
                    esc(&icon.path)
                );
            } else if !sp.text.trim().is_empty() {
                let pos = if sp.italic {
                    format!(r#" x="0" y="0" transform="translate({} {}) skewX(-12)""#, f(x), f(*y))
                } else {
                    format!(r#" x="{}" y="{}""#, f(x), f(*y))
                };
                let _ = write!(
                    out,
                    r#"<text{pos} font-family="{}" font-size="{}" fill="{}" xml:space="preserve"{weight}{}>{}</text>"#,
                    esc(&t.font_family),
                    f(t.font_size),
                    esc(&t.color),
                    span_style(sp, t),
                    esc(&sp.text)
                );
            }
            x += sp.width;
        }
    }
    out.push_str("</g>");
}

fn path_d(cmds: &[PathCmd]) -> String {
    let mut d = String::new();
    for c in cmds {
        match *c {
            PathCmd::MoveTo(p) => {
                let _ = write!(d, "M{},{}", f(p.x), f(p.y));
            }
            PathCmd::LineTo(p) => {
                let _ = write!(d, " L{},{}", f(p.x), f(p.y));
            }
            PathCmd::QuadTo(c, p) => {
                let _ = write!(d, " Q{},{} {},{}", f(c.x), f(c.y), f(p.x), f(p.y));
            }
            PathCmd::CubicTo(a, b, p) => {
                let _ = write!(d, " C{},{} {},{} {},{}", f(a.x), f(a.y), f(b.x), f(b.y), f(p.x), f(p.y));
            }
        }
    }
    d
}

fn item(out: &mut String, it: &SceneItem) {
    match it {
        SceneItem::Rect { rect, radius, paint, class } => {
            let rx = if *radius > 0.0 { format!(r#" rx="{}""#, f(*radius)) } else { String::new() };
            let _ = write!(
                out,
                r#"<rect class="{}" x="{}" y="{}" width="{}" height="{}"{rx}{}/>"#,
                esc(class),
                f(rect.x),
                f(rect.y),
                f(rect.w),
                f(rect.h),
                paint_attrs(paint)
            );
        }
        SceneItem::Path { path, closed, paint, class } => {
            let z = if *closed { " Z" } else { "" };
            let mut p = paint.clone();
            if !closed {
                p.fill = "none".into();
            }
            let _ = write!(
                out,
                r#"<path class="{}" d="{}{z}"{} stroke-linecap="round" stroke-linejoin="round"/>"#,
                esc(class),
                path_d(path),
                paint_attrs(&p)
            );
        }
        SceneItem::Ellipse { center, rx, ry, paint, class } => {
            let _ = write!(
                out,
                r#"<ellipse class="{}" cx="{}" cy="{}" rx="{}" ry="{}"{}/>"#,
                esc(class),
                f(center.x),
                f(center.y),
                f(*rx),
                f(*ry),
                paint_attrs(paint)
            );
        }
        SceneItem::Text { text: t, class } => text(out, t, class),
    }
}

fn polygon(pts: &[Point], c: Point) -> String {
    pts.iter().map(|p| format!("{},{}", f(p.x + c.x), f(p.y + c.y))).collect::<Vec<_>>().join(" ")
}

fn node_shape(out: &mut String, n: &SceneNode) {
    let pa = paint_attrs(&n.paint);
    let r = n.rect();
    let (c, s) = (n.center, n.size);
    match n.shape {
        NodeShape::Rect => {
            let _ = write!(
                out,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}"{pa}/>"#,
                f(r.x),
                f(r.y),
                f(r.w),
                f(r.h),
                f(n.corner_radius)
            );
        }
        NodeShape::Round | NodeShape::Stadium => {
            let rx = if n.shape == NodeShape::Round { round_radius(s) } else { s.h / 2.0 };
            let _ = write!(
                out,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}"{pa}/>"#,
                f(r.x),
                f(r.y),
                f(r.w),
                f(r.h),
                f(rx)
            );
        }
        NodeShape::Subroutine => {
            let _ = write!(out, r#"<rect x="{}" y="{}" width="{}" height="{}"{pa}/>"#, f(r.x), f(r.y), f(r.w), f(r.h));
            for x in [r.x + 8.0, r.right() - 8.0] {
                let _ = write!(
                    out,
                    r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="{}"/>"#,
                    f(x),
                    f(r.y),
                    f(x),
                    f(r.bottom()),
                    esc(&n.paint.stroke),
                    f(n.paint.stroke_width)
                );
            }
        }
        NodeShape::Cylinder => {
            let ry = cylinder_ry(s.w);
            let rx = s.w / 2.0;
            let (x0, x1, y0, y1) = (r.x, r.right(), r.y + ry, r.bottom() - ry);
            let _ = write!(
                out,
                r#"<path d="M{x0},{y0} A{rx},{ry} 0 0 1 {x1},{y0} L{x1},{y1} A{rx},{ry} 0 0 1 {x0},{y1} Z"{pa}/>"#,
                x0 = f(x0),
                x1 = f(x1),
                y0 = f(y0),
                y1 = f(y1),
                rx = f(rx),
                ry = f(ry)
            );
            let _ = write!(
                out,
                r#"<path d="M{x0},{y0} A{rx},{ry} 0 0 0 {x1},{y0}" fill="none" stroke="{}" stroke-width="{}"/>"#,
                esc(&n.paint.stroke),
                f(n.paint.stroke_width),
                x0 = f(x0),
                x1 = f(x1),
                y0 = f(y0),
                rx = f(rx),
                ry = f(ry)
            );
        }
        NodeShape::Circle | NodeShape::Start => {
            let _ = write!(out, r#"<circle cx="{}" cy="{}" r="{}"{pa}/>"#, f(c.x), f(c.y), f(s.w / 2.0));
        }
        NodeShape::Stop => {
            // Ring in the stroke color, then a filled dot.
            let _ = write!(
                out,
                r#"<circle cx="{}" cy="{}" r="{}" fill="none" stroke="{}" stroke-width="{}"/>"#,
                f(c.x),
                f(c.y),
                f(s.w / 2.0 - 1.0),
                esc(&n.paint.fill),
                f(n.paint.stroke_width.max(1.5))
            );
            let _ = write!(out, r#"<circle cx="{}" cy="{}" r="{}"{pa}/>"#, f(c.x), f(c.y), f(s.w / 2.0 - 5.0));
        }
        NodeShape::Fork => {
            let _ = write!(
                out,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}"{pa}/>"#,
                f(r.x),
                f(r.y),
                f(r.w),
                f(r.h),
                f(r.w.min(r.h) / 2.0)
            );
        }
        NodeShape::Note => {
            let k = g2mermaid_core::shape::NOTE_FOLD;
            let (x0, y0, x1, y1) = (r.x, r.y, r.right(), r.bottom());
            let _ = write!(
                out,
                r#"<path d="M{x0},{y0} L{xf},{y0} L{x1},{yf} L{x1},{y1} L{x0},{y1} Z" stroke-linejoin="round"{pa}/>"#,
                x0 = f(x0),
                y0 = f(y0),
                x1 = f(x1),
                y1 = f(y1),
                xf = f(x1 - k),
                yf = f(y0 + k)
            );
            let _ = write!(
                out,
                r#"<path d="M{xf},{y0} L{xf},{yf} L{x1},{yf}" fill="none" stroke="{}" stroke-width="{}" stroke-linejoin="round"/>"#,
                esc(&n.paint.stroke),
                f(n.paint.stroke_width),
                y0 = f(y0),
                xf = f(x1 - k),
                yf = f(y0 + k),
                x1 = f(x1)
            );
        }
        NodeShape::DoubleCircle => {
            let _ = write!(out, r#"<circle cx="{}" cy="{}" r="{}"{pa}/>"#, f(c.x), f(c.y), f(s.w / 2.0));
            let _ = write!(
                out,
                r#"<circle cx="{}" cy="{}" r="{}" fill="none" stroke="{}" stroke-width="{}"/>"#,
                f(c.x),
                f(c.y),
                f(s.w / 2.0 - 4.0),
                esc(&n.paint.stroke),
                f(n.paint.stroke_width)
            );
        }
        _ => {
            let pts = n.shape.outline(s);
            let _ = write!(out, r#"<polygon points="{}" stroke-linejoin="round"{pa}/>"#, polygon(&pts, c));
        }
    }
}

fn head(out: &mut String, h: &EdgeHead, color: &str, width: f64) {
    let d = h.dir;
    let perp = Point::new(-d.y, d.x);
    match h.kind {
        ArrowHead::Arrow => {
            let base = h.tip.sub(d.scale(h.size));
            let w = h.size * 0.5;
            let a = base.add(perp.scale(w));
            let b = base.sub(perp.scale(w));
            let _ = write!(
                out,
                r#"<path class="arrowhead" d="M{},{} L{},{} L{},{} Z" fill="{}" stroke="{}" stroke-width="1" stroke-linejoin="round"/>"#,
                f(h.tip.x),
                f(h.tip.y),
                f(a.x),
                f(a.y),
                f(b.x),
                f(b.y),
                esc(color),
                esc(color)
            );
        }
        ArrowHead::Circle => {
            let r = h.size * 0.45;
            let c = h.tip.sub(d.scale(r));
            let _ = write!(
                out,
                r#"<circle class="arrowhead" cx="{}" cy="{}" r="{}" fill="{}" stroke="{}" stroke-width="1"/>"#,
                f(c.x),
                f(c.y),
                f(r),
                esc(color),
                esc(color)
            );
        }
        ArrowHead::Cross => {
            let k = h.size * 0.4;
            let c = h.tip.sub(d.scale(k + 1.0));
            let u = d.add(perp).scale(k * std::f64::consts::FRAC_1_SQRT_2);
            let v = d.sub(perp).scale(k * std::f64::consts::FRAC_1_SQRT_2);
            let _ = write!(
                out,
                r#"<path class="arrowhead" d="M{},{} L{},{} M{},{} L{},{}" stroke="{}" stroke-width="{}" stroke-linecap="round" fill="none"/>"#,
                f(c.x - u.x),
                f(c.y - u.y),
                f(c.x + u.x),
                f(c.y + u.y),
                f(c.x - v.x),
                f(c.y - v.y),
                f(c.x + v.x),
                f(c.y + v.y),
                esc(color),
                f(width.max(1.5))
            );
        }
        ArrowHead::None => {}
    }
}

/// Render a scene as a standalone SVG document.
pub fn to_svg(scene: &Scene, opts: &SvgOptions) -> String {
    let mut o = String::with_capacity(4096);
    let (w, h) = (f(scene.width), f(scene.height));
    let p = sanitize_id(&opts.id_prefix);
    let size = if opts.fixed_size { format!(r#" width="{w}" height="{h}""#) } else { String::new() };
    let kind = if scene.kind.is_empty() { "diagram".to_string() } else { sanitize_id(&scene.kind) };
    let aria = opts.title.as_ref().map(|t| format!(r#" aria-label="{}""#, esc(t))).unwrap_or_default();
    let _ = write!(
        o,
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="g2mermaid {kind}" id="{p}"{size} viewBox="0 0 {w} {h}" role="img"{aria}>"#
    );
    if let Some(t) = &opts.title {
        let _ = write!(o, "<title>{}</title>", esc(t));
    }
    if let Some(bg) = opts.background.as_ref().or(scene.background.as_ref()) {
        let _ = write!(o, r#"<rect class="background" width="100%" height="100%" fill="{}"/>"#, esc(bg));
    }

    if !scene.items.is_empty() {
        o.push_str(r#"<g class="items">"#);
        for it in &scene.items {
            item(&mut o, it);
        }
        o.push_str("</g>");
    }

    o.push_str(r#"<g class="clusters">"#);
    for c in &scene.clusters {
        let r = c.rect;
        let classes: String = c.classes.iter().map(|x| format!(" {}", sanitize_id(x))).collect();
        let _ = write!(o, r#"<g class="cluster{classes}" id="{p}-cluster-{}">"#, sanitize_id(&c.id));
        let _ = write!(
            o,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}"{}/>"#,
            f(r.x),
            f(r.y),
            f(r.w),
            f(r.h),
            f(c.corner_radius),
            paint_attrs(&c.paint)
        );
        o.push_str("</g>");
    }
    o.push_str("</g>");

    o.push_str(r#"<g class="edges">"#);
    for e in scene.edges.iter().filter(|e| e.visible) {
        let _ = write!(o, r#"<g class="edge" data-from="{}" data-to="{}">"#, esc(&e.from), esc(&e.to));
        let dash = e.paint.dash.as_ref().map(|d| format!(r#" stroke-dasharray="{}""#, esc(d))).unwrap_or_default();
        let _ = write!(
            o,
            r#"<path d="{}" fill="none" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"{dash}/>"#,
            path_d(&e.path),
            esc(&e.paint.stroke),
            f(e.paint.stroke_width)
        );
        for h in &e.heads {
            head(&mut o, h, &e.paint.stroke, e.paint.stroke_width);
        }
        o.push_str("</g>");
    }
    o.push_str("</g>");

    // Cluster titles go above edges, with a soft backing, so crossing lines never run through text.
    o.push_str(r#"<g class="cluster-titles">"#);
    for c in &scene.clusters {
        if c.title.lines.iter().all(|l| l.is_empty()) {
            continue;
        }
        let t = &c.title;
        if c.title_background_opacity > 0.0 && c.title_background != "none" {
            let (w, h) = (t.size.w + 6.0, t.size.h);
            let _ = write!(
                o,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3" fill="{}" fill-opacity="{}"/>"#,
                f(t.center.x - w / 2.0),
                f(t.center.y - h / 2.0),
                f(w),
                f(h),
                esc(&c.title_background),
                f(c.title_background_opacity)
            );
        }
        text(&mut o, t, "cluster-title");
    }
    o.push_str("</g>");

    o.push_str(r#"<g class="edge-labels">"#);
    for e in scene.edges.iter().filter(|e| e.visible) {
        if let Some(l) = &e.label {
            let r = l.rect;
            o.push_str(r#"<g class="edge-label">"#);
            if l.background_opacity > 0.0 && l.background != "none" {
                let _ = write!(
                    o,
                    r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3" fill="{}" fill-opacity="{}"/>"#,
                    f(r.x),
                    f(r.y),
                    f(r.w),
                    f(r.h),
                    esc(&l.background),
                    f(l.background_opacity)
                );
            }
            text(&mut o, &l.text, "edge-label-text");
            o.push_str("</g>");
        }
    }
    o.push_str("</g>");

    o.push_str(r#"<g class="nodes">"#);
    for n in &scene.nodes {
        let classes: String = n.classes.iter().map(|x| format!(" {}", sanitize_id(x))).collect();
        let url = n.link.as_ref().and_then(|l| l.url.as_deref());
        if let Some(u) = url {
            let target = n.link.as_ref().and_then(|l| l.target.as_deref());
            let t = target.map(|t| format!(r#" target="{}""#, esc(t))).unwrap_or_default();
            let rel = if target == Some("_blank") { r#" rel="noopener noreferrer""# } else { "" };
            let _ = write!(o, r#"<a href="{}"{t}{rel}>"#, esc(u));
        }
        let _ = write!(o, r#"<g class="node {}{classes}" id="{p}-node-{}">"#, n.shape.name(), sanitize_id(&n.id));
        if let Some(tip) = n.link.as_ref().and_then(|l| l.tooltip.as_deref()) {
            let _ = write!(o, "<title>{}</title>", esc(tip));
        }
        node_shape(&mut o, n);
        text(&mut o, &n.label, "node-label");
        o.push_str("</g>");
        if url.is_some() {
            o.push_str("</a>");
        }
    }
    o.push_str("</g></svg>\n");
    o
}
