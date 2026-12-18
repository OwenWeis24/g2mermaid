//! Visual themes. A theme is only colors, fonts and stroke settings; spacing lives
//! in the layout options. Colors are any CSS color string (`#rrggbb`, `rgb()`, names).

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Theme {
    pub name: String,
    /// CSS font-family list written into SVG. The first family should match the
    /// font used for measuring (Lato by default).
    pub font_family: String,
    pub font_size: f64,

    pub node_fill: String,
    pub node_stroke: String,
    pub node_stroke_width: f64,
    pub node_text: String,
    /// Corner radius of plain rectangle nodes.
    pub node_corner_radius: f64,

    pub edge_stroke: String,
    pub edge_stroke_width: f64,
    pub edge_text: String,
    /// Backing behind edge labels so they stay readable over lines.
    pub edge_label_background: String,
    pub edge_label_background_opacity: f64,

    pub cluster_fill: String,
    pub cluster_fill_opacity: f64,
    pub cluster_stroke: String,
    pub cluster_stroke_width: f64,
    pub cluster_text: String,
    pub cluster_corner_radius: f64,

    /// Page background. `None` (the default) means transparent.
    pub background: Option<String>,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::light()
    }
}

const FONT_STACK: &str = "Lato, 'Helvetica Neue', Helvetica, Arial, sans-serif";

impl Theme {
    /// Names of the built-in themes.
    pub const BUILTIN: [&'static str; 4] = ["light", "dark", "neutral", "mono"];

    /// Look up a built-in theme by name. Mermaid's names map onto ours:
    /// `default`/`base`/`forest` -> light, `dark` -> dark, `neutral` -> neutral.
    pub fn by_name(name: &str) -> Option<Theme> {
        match name.trim().to_ascii_lowercase().as_str() {
            "light" | "default" | "base" | "forest" => Some(Theme::light()),
            "dark" => Some(Theme::dark()),
            "neutral" => Some(Theme::neutral()),
            "mono" | "monochrome" => Some(Theme::mono()),
            _ => None,
        }
    }

    /// Soft blue on light pages.
    pub fn light() -> Theme {
        Theme {
            name: "light".into(),
            font_family: FONT_STACK.into(),
            font_size: 15.0,
            node_fill: "#EEF3FF".into(),
            node_stroke: "#5B7BD5".into(),
            node_stroke_width: 1.4,
            node_text: "#1E293B".into(),
            node_corner_radius: 3.0,
            edge_stroke: "#64748B".into(),
            edge_stroke_width: 1.4,
            edge_text: "#334155".into(),
            edge_label_background: "#FFFFFF".into(),
            edge_label_background_opacity: 0.9,
            cluster_fill: "#F1F5F9".into(),
            cluster_fill_opacity: 0.55,
            cluster_stroke: "#CBD5E1".into(),
            cluster_stroke_width: 1.2,
            cluster_text: "#475569".into(),
            cluster_corner_radius: 6.0,
            background: None,
        }
    }

    /// Light text and strokes for dark pages.
    pub fn dark() -> Theme {
        Theme {
            name: "dark".into(),
            node_fill: "#1E293B".into(),
            node_stroke: "#7C9CF0".into(),
            node_text: "#E2E8F0".into(),
            edge_stroke: "#94A3B8".into(),
            edge_text: "#E2E8F0".into(),
            edge_label_background: "#0F172A".into(),
            edge_label_background_opacity: 0.85,
            cluster_fill: "#334155".into(),
            cluster_fill_opacity: 0.25,
            cluster_stroke: "#475569".into(),
            cluster_text: "#CBD5E1".into(),
            ..Theme::light()
        }
    }

    /// Grays only.
    pub fn neutral() -> Theme {
        Theme {
            name: "neutral".into(),
            node_fill: "#F4F4F5".into(),
            node_stroke: "#71717A".into(),
            node_text: "#18181B".into(),
            edge_stroke: "#71717A".into(),
            edge_text: "#27272A".into(),
            cluster_fill: "#FAFAFA".into(),
            cluster_stroke: "#D4D4D8".into(),
            cluster_text: "#52525B".into(),
            ..Theme::light()
        }
    }

    /// Black outlines, no fills: prints well and suits technical docs.
    pub fn mono() -> Theme {
        Theme {
            name: "mono".into(),
            node_fill: "none".into(),
            node_stroke: "#111111".into(),
            node_text: "#111111".into(),
            edge_stroke: "#111111".into(),
            edge_text: "#111111".into(),
            cluster_fill: "none".into(),
            cluster_fill_opacity: 0.0,
            cluster_stroke: "#111111".into(),
            cluster_text: "#111111".into(),
            ..Theme::light()
        }
    }

    /// Apply Mermaid `themeVariables` that have an equivalent here.
    pub fn apply_mermaid_variables(&mut self, vars: &[(String, String)]) {
        for (k, v) in vars {
            let v = v.clone();
            match k.as_str() {
                "fontFamily" => self.font_family = v,
                "fontSize" => {
                    if let Ok(n) = v.trim_end_matches("px").trim().parse::<f64>() {
                        self.font_size = n;
                    }
                }
                "primaryColor" | "mainBkg" => self.node_fill = v,
                "primaryBorderColor" | "nodeBorder" => self.node_stroke = v,
                "primaryTextColor" | "nodeTextColor" => self.node_text = v,
                "lineColor" => self.edge_stroke = v,
                "edgeLabelBackground" => self.edge_label_background = v,
                "clusterBkg" => self.cluster_fill = v,
                "clusterBorder" => self.cluster_stroke = v,
                "titleColor" => self.cluster_text = v,
                "textColor" => {
                    self.edge_text = v.clone();
                    self.cluster_text = v;
                }
                "background" => self.background = Some(v),
                _ => {}
            }
        }
    }
}
