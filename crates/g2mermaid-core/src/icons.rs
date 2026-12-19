//! Inline label icons (`fa:fa-car Car`).
//!
//! Mermaid draws these with the Font Awesome web font, which only works when the
//! hosting page loads it. g2mermaid draws icons as vector paths instead, so they
//! appear in every output (SVG, PNG, PDF) with nothing to load.
//!
//! A small built-in set of simple, original line icons covers common names
//! (see [`IconSet::builtin`]). Hosts can add or replace icons with
//! [`IconSet::insert`], for example with path data from an icon set whose
//! license suits them. Unknown icon names are left out of the label (Mermaid
//! likewise shows nothing when the icon font is missing).

use std::collections::BTreeMap;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// A resolved icon: SVG path data on a square `view_box` grid.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Icon {
    pub name: String,
    /// SVG path data (`d` attribute).
    pub path: String,
    /// Size of the square grid the path is drawn on (24 for the built-ins).
    pub view_box: f64,
    /// Draw the path as a stroke (line icon) rather than a fill.
    pub stroked: bool,
}

/// Named icons available to labels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IconSet {
    icons: BTreeMap<String, Icon>,
}

/// Built-in line icons on a 24x24 grid, drawn as 2px strokes. Each entry lists
/// every name it answers to (Font Awesome 4/5/6 spellings).
const BUILTIN: &[(&[&str], &str)] = &[
    (&["car", "car-side"], "M3 16v-3l2-5h14l2 5v3zM6 16v2M18 16v2M3 13h18M7.5 13.5h.01M16.5 13.5h.01"),
    (&["user", "user-o", "circle-user"], "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21c0-4 4-6 8-6s8 2 8 6"),
    (&["users", "user-group", "people-group"], "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2 20c0-3.5 3-5.5 7-5.5s7 2 7 5.5M16 4.5a3.5 3.5 0 0 1 0 6.5M18 14.8c2.4.6 4 2.3 4 5.2"),
    (&["database"], "M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zM4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"),
    (&["server"], "M3 4h18v7H3zM3 13h18v7H3zM7 7.5h.01M7 16.5h.01"),
    (&["cloud"], "M7 19h10a4.5 4.5 0 0 0 .5-9 6 6 0 0 0-11.6 1.5A3.8 3.8 0 0 0 7 19z"),
    (&["envelope", "envelope-o", "at"], "M3 5h18v14H3zM3 6l9 7 9-7"),
    (&["lock"], "M5 11h14v10H5zM8 11V7a4 4 0 0 1 8 0v4"),
    (&["unlock", "lock-open"], "M5 11h14v10H5zM8 11V7a4 4 0 0 1 7.5-2"),
    (&["key"], "M8 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 12h9M18 12v3M21 12v2"),
    (&["check", "check-circle", "circle-check"], "M4 12.5l5 5L20 6.5"),
    (&["times", "xmark", "close", "x"], "M5 5l14 14M19 5L5 19"),
    (&["plus"], "M12 4v16M4 12h16"),
    (&["minus"], "M4 12h16"),
    (&["cog", "gear", "gears", "cogs"], "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"),
    (&["file", "file-o", "file-lines", "file-alt", "file-text"], "M6 2h8l5 5v15H6zM14 2v5h5M9 13h7M9 17h7"),
    (&["folder", "folder-o", "folder-open"], "M3 5h6l2 2h10v12H3z"),
    (&["home", "house"], "M3 11l9-8 9 8M5 9.5V21h5v-6h4v6h5V9.5"),
    (&["globe", "earth", "globe-americas"], "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c2.5 2.5 3.5 6 3.5 9s-1 6.5-3.5 9c-2.5-2.5-3.5-6-3.5-9s1-6.5 3.5-9z"),
    (&["bolt", "flash", "bolt-lightning"], "M13 2L4 14h7l-1 8 9-12h-7z"),
    (&["heart", "heart-o"], "M12 20s-8-5-8-11a4.5 4.5 0 0 1 8-2.8A4.5 4.5 0 0 1 20 9c0 6-8 11-8 11z"),
    (&["star", "star-o"], "M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"),
    (&["search", "magnifying-glass"], "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM15.5 15.5L21 21"),
    (&["bell", "bell-o"], "M6 17V11a6 6 0 0 1 12 0v6l2 2H4zM10 21h4"),
    (&["code"], "M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16"),
    (&["terminal"], "M4 6l6 6-6 6M12 19h8"),
    (&["mobile", "mobile-alt", "mobile-screen", "phone"], "M7 2h10v20H7zM11 18.5h2"),
    (&["laptop"], "M5 5h14v10H5zM2 19h20"),
    (&["desktop", "display", "tv"], "M3 4h18v12H3zM8 21h8M12 16v5"),
    (&["shopping-cart", "cart-shopping", "cart"], "M2 3h3l2.5 12h11L21 7H6.5M9 20a1 1 0 1 0 0-.01M18 20a1 1 0 1 0 0-.01"),
    (&["credit-card", "credit-card-alt"], "M2 5h20v14H2zM2 10h20M6 15h4"),
    (&["clock", "clock-o"], "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2"),
    (&["calendar", "calendar-days", "calendar-alt"], "M3 5h18v16H3zM3 10h18M8 3v4M16 3v4"),
    (&["link"], "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"),
    (&["info", "info-circle", "circle-info"], "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v6M12 7.5h.01"),
    (&["warning", "exclamation-triangle", "triangle-exclamation"], "M12 3L2 20h20zM12 9v5M12 17h.01"),
    (&["question", "question-circle", "circle-question"], "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.4-1 1-1 1.7v.5M12 17h.01"),
    (&["arrow-right"], "M4 12h16M14 6l6 6-6 6"),
    (&["arrow-left"], "M20 12H4M10 6l-6 6 6 6"),
    (&["download"], "M12 3v12M7 10l5 5 5-5M4 20h16"),
    (&["upload"], "M12 21V9M7 14l5-5 5 5M4 4h16"),
    (&["trash", "trash-o", "trash-can"], "M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15"),
    (&["pencil", "pen", "edit"], "M4 20l1-5L16 4l4 4L9 19zM14 6l4 4"),
    (&["comment", "comment-o", "message"], "M4 4h16v12H9l-5 4z"),
    (&["shield", "shield-alt", "shield-halved"], "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"),
    (&["bug"], "M8 9a4 4 0 0 1 8 0v6a4 4 0 0 1-8 0zM12 9v10M4 12h4M16 12h4M5 7l3 2M19 7l-3 2M5 18l3-2M19 18l-3-2"),
    (&["box", "cube", "archive"], "M3 7l9-4 9 4v10l-9 4-9-4zM3 7l9 4 9-4M12 11v10"),
    (&["rocket"], "M12 15l-3-3c1.5-5 4.5-8 10-9-1 5.5-4 8.5-9 10zM9 12l-4 1-2 3 4 1M12 15l-1 4 3 2 1-4M7 17l-3 4"),
    (&["github"], "M9 19c-4 1.5-4-2-6-2.5M15 21v-3.5a3 3 0 0 0-.8-2.3c2.8-.3 5.8-1.4 5.8-6.2a4.8 4.8 0 0 0-1.3-3.3 4.5 4.5 0 0 0-.1-3.3s-1-.3-3.4 1.3a11.7 11.7 0 0 0-6.2 0C6.6 2.1 5.6 2.4 5.6 2.4a4.5 4.5 0 0 0-.1 3.3A4.8 4.8 0 0 0 4.2 9c0 4.8 3 5.9 5.8 6.2a3 3 0 0 0-.8 2.3V21"),
];

impl IconSet {
    /// An empty set (labels then show no icons).
    pub fn empty() -> Self {
        Self::default()
    }

    /// The built-in line icons. Call [`IconSet::names`] for the full list.
    pub fn builtin() -> Self {
        let mut set = Self::default();
        for (names, d) in BUILTIN {
            for n in *names {
                set.insert(Icon { name: n.to_string(), path: d.to_string(), view_box: 24.0, stroked: true });
            }
        }
        set
    }

    /// Add or replace an icon, keyed by its name (without `fa-`).
    pub fn insert(&mut self, icon: Icon) {
        self.icons.insert(icon.name.clone(), icon);
    }

    /// Look up an icon by name (`car`, or `fa-car`).
    pub fn get(&self, name: &str) -> Option<&Icon> {
        self.icons.get(name.strip_prefix("fa-").unwrap_or(name))
    }

    /// All names, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.icons.keys().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_aliases() {
        let s = IconSet::builtin();
        assert_eq!(s.get("gear").unwrap().path, s.get("cog").unwrap().path);
        assert!(s.get("fa-car").is_some() && s.get("no-such-icon").is_none());
    }
}
