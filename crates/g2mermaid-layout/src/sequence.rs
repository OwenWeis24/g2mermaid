//! Sequence diagram layout: participants in a row, events top to bottom.
//!
//! One pass places participants horizontally: each pair of lifelines must be
//! far enough apart for every message label, self-message and note between
//! them (constraints `x[b] - x[a] >= d`, solved left to right). A second pass
//! walks the events top to bottom, keeping a cursor `y`, the open activation
//! bars and the open block frames. Everything is emitted as
//! [`SceneItem`]s in drawing order.

use crate::flowchart::rich_text;
use crate::LayoutOptions;
use g2mermaid_core::geom::{Point, Rect, Size};
use g2mermaid_core::scene::{Paint, PathCmd, Scene, SceneItem, TextBlock};
use g2mermaid_core::sequence::{BlockKind, Event, MessageHead, NotePlacement, ParticipantKind, Sequence};
use g2mermaid_core::text::TextMeasurer;
use g2mermaid_core::theme::Theme;

/// Spacing for sequence diagrams.
#[derive(Debug, Clone, PartialEq)]
pub struct SequenceSpacing {
    /// Minimum participant box width. All boxes share the widest box's width.
    pub actor_min_width: f64,
    /// Minimum space between neighboring participant boxes.
    pub actor_gap: f64,
    /// Padding inside participant boxes.
    pub actor_padding: Size,
    /// Vertical space between consecutive events.
    pub event_gap: f64,
    /// Space between a message's text and its line.
    pub label_gap: f64,
    pub self_loop: Size,
    pub note_padding: Size,
    /// Gap between a lifeline and a `left of`/`right of` note.
    pub note_offset: f64,
    pub activation_width: f64,
    /// Horizontal shift of each nested activation bar.
    pub activation_step: f64,
    /// Space between a frame and the participants or messages inside it.
    pub frame_padding: f64,
    /// Extra space between nested frames.
    pub frame_nesting: f64,
    /// Padding inside `box` groups.
    pub group_padding: f64,
    /// Repeat participants at the bottom.
    pub mirror_actors: bool,
    pub margin: f64,
}

impl Default for SequenceSpacing {
    fn default() -> Self {
        SequenceSpacing {
            actor_min_width: 110.0,
            actor_gap: 44.0,
            actor_padding: Size::new(16.0, 10.0),
            event_gap: 18.0,
            label_gap: 5.0,
            self_loop: Size::new(34.0, 22.0),
            note_padding: Size::new(10.0, 7.0),
            note_offset: 10.0,
            activation_width: 10.0,
            activation_step: 5.0,
            frame_padding: 10.0,
            frame_nesting: 8.0,
            group_padding: 12.0,
            mirror_actors: true,
            margin: 12.0,
        }
    }
}

const GLYPH: f64 = 34.0;
const HEAD: f64 = 9.0;

fn paint(fill: &str, stroke: &str, width: f64) -> Paint {
    Paint { fill: fill.into(), fill_opacity: 1.0, stroke: stroke.into(), stroke_width: width, dash: None }
}

fn line(a: Point, b: Point, p: Paint, class: &str) -> SceneItem {
    SceneItem::Path { path: vec![PathCmd::MoveTo(a), PathCmd::LineTo(b)], closed: false, paint: p, class: class.into() }
}

/// Text on a soft backing, so lifelines passing behind it do not cut through the letters.
fn backed(t: TextBlock, center: Point, class: &str, theme: &Theme) -> [SceneItem; 2] {
    let (w, h) = (t.size.w + 6.0, t.size.h + 2.0);
    let mut p = paint(&theme.edge_label_background, "none", 0.0);
    p.fill_opacity = theme.edge_label_background_opacity;
    [
        SceneItem::Rect {
            rect: Rect::new(center.x - w / 2.0, center.y - h / 2.0, w, h),
            radius: 3.0,
            paint: p,
            class: format!("{class}-background"),
        },
        text_at(t, center, class),
    ]
}

fn text_at(mut t: TextBlock, center: Point, class: &str) -> SceneItem {
    t.center = center;
    SceneItem::Text { text: t, class: class.into() }
}

struct Frame {
    kind: BlockKind,
    label: String,
    top: f64,
    tab_h: f64,
    sections: Vec<(f64, String)>,
    min_x: f64,
    max_x: f64,
    lo: usize,
    hi: usize,
}

impl Frame {
    fn touch_x(&mut self, a: f64, b: f64) {
        self.min_x = self.min_x.min(a.min(b));
        self.max_x = self.max_x.max(a.max(b));
    }
    fn touch_p(&mut self, a: usize, b: usize) {
        self.lo = self.lo.min(a.min(b));
        self.hi = self.hi.max(a.max(b));
    }
}

/// Lay out a sequence diagram.
pub fn layout_sequence(sq: &Sequence, theme: &Theme, opts: &LayoutOptions, m: &TextMeasurer) -> Scene {
    let sp = &opts.sequence;
    let fs = theme.font_size;
    let tb = |s: &str, color: &str, bold: bool| rich_text(m, &opts.icons, s, fs, bold, None, &theme.font_family, color);
    let n = sq.participants.len();

    // --- participant sizes ---
    let labels: Vec<TextBlock> = sq.participants.iter().map(|p| tb(&p.label, &theme.node_text, false)).collect();
    let max_label = labels.iter().map(|l| l.size.w).fold(0.0, f64::max);
    let w = (max_label + 2.0 * sp.actor_padding.w).max(sp.actor_min_width);
    let box_h = labels.iter().map(|l| l.size.h).fold(m.line_height(fs), f64::max) + 2.0 * sp.actor_padding.h;
    let glyph_kind = |k: ParticipantKind| {
        matches!(
            k,
            ParticipantKind::Actor | ParticipantKind::Boundary | ParticipantKind::Control | ParticipantKind::Entity
        )
    };
    let heights: Vec<f64> = sq
        .participants
        .iter()
        .zip(&labels)
        .map(|(p, l)| match p.kind {
            k if glyph_kind(k) => GLYPH + 4.0 + l.size.h,
            ParticipantKind::Database => box_h + 8.0,
            ParticipantKind::Collections => box_h + 4.0,
            _ => box_h,
        })
        .collect();
    let header_h = heights.iter().copied().fold(0.0, f64::max);
    // Half-width an arrow stops at when it points at a participant's box (create).
    let half_box = |i: usize| if glyph_kind(sq.participants[i].kind) { labels[i].size.w / 2.0 + 6.0 } else { w / 2.0 };

    // --- horizontal positions ---
    let mut cons: Vec<(usize, usize, f64)> = Vec::new();
    for i in 1..n {
        let (ga, gb) = (sq.participants[i - 1].group, sq.participants[i].group);
        let extra = if ga != gb {
            sp.group_padding * (f64::from(u8::from(ga.is_some())) + f64::from(u8::from(gb.is_some())))
        } else {
            0.0
        };
        cons.push((i - 1, i, w + sp.actor_gap + extra));
    }
    let mut numbered = false;
    for ev in &sq.events {
        match ev {
            Event::Autonumber(a) => numbered = a.is_some(),
            Event::Message(msg) => {
                let tw = tb(&msg.text, "", false).size.w + if numbered { 22.0 } else { 0.0 };
                if msg.from != msg.to {
                    cons.push((msg.from.min(msg.to), msg.from.max(msg.to), tw + 36.0));
                } else if msg.from + 1 < n {
                    cons.push((msg.from, msg.from + 1, tw.max(sp.self_loop.w) + 34.0));
                }
            }
            Event::Note { placement, text } => {
                let nw = tb(text, "", false).size.w + 2.0 * sp.note_padding.w;
                match *placement {
                    NotePlacement::RightOf(i) if i + 1 < n => cons.push((i, i + 1, nw + sp.note_offset + 18.0)),
                    NotePlacement::LeftOf(i) if i > 0 => cons.push((i - 1, i, nw + sp.note_offset + 18.0)),
                    NotePlacement::Over(a, b) if a == b => {
                        if a > 0 {
                            cons.push((a - 1, a, nw / 2.0 + 12.0));
                        }
                        if a + 1 < n {
                            cons.push((a, a + 1, nw / 2.0 + 12.0));
                        }
                    }
                    NotePlacement::Over(a, b) => cons.push((a, b, nw - 40.0)),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    for (g, grp) in sq.groups.iter().enumerate() {
        let members: Vec<usize> = (0..n).filter(|&i| sq.participants[i].group == Some(g)).collect();
        if let (Some(&f), Some(&l)) = (members.first(), members.last()) {
            if f < l {
                let tw = tb(&grp.title, "", false).size.w;
                cons.push((f, l, tw + 2.0 * sp.group_padding - w + 10.0));
            }
        }
    }
    let mut x = vec![0.0; n];
    for b in 1..n {
        x[b] = cons.iter().filter(|c| c.1 == b).map(|&(a, _, d)| x[a] + d).fold(x[b - 1], f64::max);
    }

    // --- layers ---
    let mut bg: Vec<SceneItem> = Vec::new();
    let mut frames_l: Vec<SceneItem> = Vec::new();
    let mut acts_l: Vec<SceneItem> = Vec::new();
    // Frame labels sit above activation bars so their backing hides the bars.
    let mut frame_text_l: Vec<SceneItem> = Vec::new();
    let mut msgs_l: Vec<SceneItem> = Vec::new();
    let mut notes_l: Vec<SceneItem> = Vec::new();
    let mut heads_l: Vec<SceneItem> = Vec::new();

    let mut y = 0.0;
    let title_block = sq.title.as_ref().filter(|t| !t.trim().is_empty()).map(|t| tb(t, &theme.cluster_text, true));
    let title_y = y;
    if let Some(t) = &title_block {
        y += t.size.h + 12.0;
    }
    let groups_top = y;
    if !sq.groups.is_empty() {
        let titled = sq.groups.iter().any(|g| !g.title.trim().is_empty());
        y += if titled { m.line_height(fs) + 10.0 } else { sp.group_padding };
    }
    let header_top = y;
    let header_bottom = header_top + header_h;
    let mut life_start: Vec<f64> = (0..n).map(|i| header_bottom - header_h + heights[i]).collect();
    let mut placed: Vec<bool> = sq.participants.iter().map(|p| !p.created).collect();
    for i in 0..n {
        if placed[i] {
            // Bottom-align headers so every lifeline starts at the same height.
            let top = header_bottom - heights[i];
            heads_l.extend(participant(sq.participants[i].kind, x[i], top, w, heights[i], &labels[i], theme));
            life_start[i] = header_bottom;
        }
    }
    y = header_bottom + sp.event_gap;

    let mut stacks: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut acts: Vec<(usize, usize, f64, f64)> = Vec::new();
    let mut frames: Vec<Frame> = Vec::new();
    let mut auto: Option<(u32, u32)> = None;
    let mut destroy_pending = vec![false; n];
    let mut destroyed: Vec<Option<f64>> = vec![None; n];
    let mut last_line: Option<(f64, usize, usize)> = None;
    let aw = sp.activation_width;
    let edge_x = |stacks: &Vec<Vec<f64>>, i: usize, right: bool, extra: usize| -> f64 {
        let d = stacks[i].len() + extra;
        if d == 0 {
            return x[i];
        }
        let left = x[i] - aw / 2.0 + (d - 1) as f64 * sp.activation_step;
        if right {
            left + aw
        } else {
            left
        }
    };
    let edge_paint = |dotted: bool| {
        let mut p = paint("none", &theme.edge_stroke, theme.edge_stroke_width);
        if dotted {
            p.dash = Some("5 4".into());
        }
        p
    };

    for (k, ev) in sq.events.iter().enumerate() {
        let mut this_line = None;
        match ev {
            Event::Autonumber(a) => auto = *a,
            Event::Message(msg) => {
                let label = tb(&msg.text, &theme.edge_text, false);
                let th = if msg.text.trim().is_empty() { 0.0 } else { label.size.h };
                let next_activates = matches!(sq.events.get(k + 1), Some(Event::Activate(t)) if *t == msg.to);
                let p = edge_paint(msg.dotted);
                let number = auto.map(|(c, s)| {
                    auto = Some((c + s, s));
                    c
                });
                if msg.from != msg.to {
                    y += th + if th > 0.0 { sp.label_gap } else { 0.0 };
                    let ly = y;
                    let rightward = x[msg.to] > x[msg.from];
                    let xs = edge_x(&stacks, msg.from, rightward, 0);
                    let mut xe = edge_x(&stacks, msg.to, !rightward, usize::from(next_activates));
                    if !placed[msg.to] {
                        let top = ly - heights[msg.to] / 2.0;
                        heads_l.extend(participant(
                            sq.participants[msg.to].kind,
                            x[msg.to],
                            top,
                            w,
                            heights[msg.to],
                            &labels[msg.to],
                            theme,
                        ));
                        placed[msg.to] = true;
                        life_start[msg.to] = top + heights[msg.to];
                        xe = x[msg.to] + if rightward { -half_box(msg.to) } else { half_box(msg.to) };
                        y = y.max(top + heights[msg.to] - sp.event_gap / 2.0);
                    }
                    let dir = if rightward { 1.0 } else { -1.0 };
                    let end_trim = if msg.head == MessageHead::Arrow { HEAD * 0.8 } else { 0.0 };
                    let start_trim = if msg.both_ends && msg.head == MessageHead::Arrow { HEAD * 0.8 } else { 0.0 };
                    msgs_l.push(line(
                        Point::new(xs + dir * start_trim, ly),
                        Point::new(xe - dir * end_trim, ly),
                        p.clone(),
                        "message-line",
                    ));
                    msgs_l.extend(head(msg.head, Point::new(xe, ly), dir, &theme.edge_stroke, theme.edge_stroke_width));
                    if msg.both_ends {
                        msgs_l.extend(head(
                            msg.head,
                            Point::new(xs, ly),
                            -dir,
                            &theme.edge_stroke,
                            theme.edge_stroke_width,
                        ));
                    }
                    let mid = (xs + xe) / 2.0;
                    if th > 0.0 {
                        msgs_l.extend(backed(
                            label.clone(),
                            Point::new(mid, ly - sp.label_gap - th / 2.0),
                            "message-text",
                            theme,
                        ));
                    }
                    if let Some(num) = number {
                        msgs_l.extend(number_badge(num, Point::new(xs, ly), m, theme));
                    }
                    for f in frames.iter_mut() {
                        f.touch_x(xs.min(xe), xs.max(xe));
                        f.touch_x(mid - label.size.w / 2.0, mid + label.size.w / 2.0);
                        f.touch_p(msg.from, msg.to);
                    }
                    this_line = Some((ly, msg.from, msg.to));
                    y = y.max(ly) + sp.event_gap;
                } else {
                    y += th + if th > 0.0 { sp.label_gap } else { 0.0 };
                    let top = y;
                    let x0 = edge_x(&stacks, msg.from, true, 0);
                    let (lw, lh) = (sp.self_loop.w, sp.self_loop.h);
                    let r = 6.0;
                    let x1 = x0 + lw;
                    let bot = top + lh;
                    let tip_x = edge_x(&stacks, msg.from, true, usize::from(next_activates));
                    let end_trim = if msg.head == MessageHead::Arrow { HEAD * 0.8 } else { 0.0 };
                    msgs_l.push(SceneItem::Path {
                        path: vec![
                            PathCmd::MoveTo(Point::new(x0, top)),
                            PathCmd::LineTo(Point::new(x1 - r, top)),
                            PathCmd::QuadTo(Point::new(x1, top), Point::new(x1, top + r)),
                            PathCmd::LineTo(Point::new(x1, bot - r)),
                            PathCmd::QuadTo(Point::new(x1, bot), Point::new(x1 - r, bot)),
                            PathCmd::LineTo(Point::new(tip_x + end_trim, bot)),
                        ],
                        closed: false,
                        paint: p.clone(),
                        class: "message-line".into(),
                    });
                    msgs_l.extend(head(
                        msg.head,
                        Point::new(tip_x, bot),
                        -1.0,
                        &theme.edge_stroke,
                        theme.edge_stroke_width,
                    ));
                    let tx = x0 + 6.0 + label.size.w / 2.0;
                    if th > 0.0 {
                        msgs_l.extend(backed(
                            label.clone(),
                            Point::new(tx, top - sp.label_gap - th / 2.0),
                            "message-text",
                            theme,
                        ));
                    }
                    if let Some(num) = number {
                        msgs_l.extend(number_badge(num, Point::new(x0, top), m, theme));
                    }
                    for f in frames.iter_mut() {
                        f.touch_x(x0, x1.max(x0 + 6.0 + label.size.w));
                        f.touch_p(msg.from, msg.from);
                    }
                    this_line = Some((bot, msg.from, msg.from));
                    y = bot + sp.event_gap;
                }
                // `destroy X`: the lifeline ends at X's next message.
                for who in [msg.to, msg.from] {
                    if destroy_pending[who] {
                        destroy_pending[who] = false;
                        let ly = this_line.unwrap().0;
                        destroyed[who] = Some(ly);
                        // The message's own cross head already marks the end when it points here.
                        if !(who == msg.to && msg.head == MessageHead::Cross) {
                            msgs_l.extend(cross(
                                Point::new(x[who], ly),
                                6.0,
                                &theme.edge_stroke,
                                theme.edge_stroke_width,
                            ));
                        }
                    }
                }
            }
            Event::Note { placement, text } => {
                let label = tb(text, &theme.note_text, false);
                let nw = label.size.w + 2.0 * sp.note_padding.w;
                let nh = label.size.h + 2.0 * sp.note_padding.h;
                let (left, right) = match *placement {
                    NotePlacement::RightOf(i) => {
                        let l = edge_x(&stacks, i, true, 0) + sp.note_offset;
                        (l, l + nw)
                    }
                    NotePlacement::LeftOf(i) => {
                        let r = edge_x(&stacks, i, false, 0) - sp.note_offset;
                        (r - nw, r)
                    }
                    NotePlacement::Over(a, b) => {
                        let (mut l, mut r) =
                            if a == b { (x[a] - nw / 2.0, x[a] + nw / 2.0) } else { (x[a] - 20.0, x[b] + 20.0) };
                        if r - l < nw {
                            let c = (l + r) / 2.0;
                            l = c - nw / 2.0;
                            r = c + nw / 2.0;
                        }
                        (l, r)
                    }
                };
                let top = y;
                notes_l.push(SceneItem::Rect {
                    rect: Rect::new(left, top, right - left, nh),
                    radius: 2.0,
                    paint: paint(&theme.note_fill, &theme.note_stroke, 1.0),
                    class: "note".into(),
                });
                notes_l.push(text_at(label, Point::new((left + right) / 2.0, top + nh / 2.0), "note-text"));
                let (a, b) = match *placement {
                    NotePlacement::RightOf(i) | NotePlacement::LeftOf(i) => (i, i),
                    NotePlacement::Over(a, b) => (a, b),
                };
                for f in frames.iter_mut() {
                    f.touch_x(left, right);
                    f.touch_p(a, b);
                }
                y = top + nh + sp.event_gap;
            }
            Event::Activate(i) => {
                let start = match last_line {
                    Some((ly, a, b)) if a == *i || b == *i => ly,
                    _ => y - sp.event_gap / 2.0,
                };
                stacks[*i].push(start);
            }
            Event::Deactivate(i) => {
                if let Some(start) = stacks[*i].pop() {
                    let mut end = match last_line {
                        Some((ly, a, b)) if a == *i || b == *i => ly,
                        _ => y - sp.event_gap / 2.0,
                    };
                    end = end.max(start + 10.0);
                    y = y.max(end + sp.event_gap / 2.0);
                    acts.push((*i, stacks[*i].len(), start, end));
                }
            }
            Event::BlockStart { kind, label } => {
                let tab_h = if matches!(kind, BlockKind::Rect(_)) { 0.0 } else { m.line_height(fs) + 6.0 };
                frames.push(Frame {
                    kind: kind.clone(),
                    label: label.clone(),
                    top: y - sp.event_gap / 2.0,
                    tab_h,
                    sections: Vec::new(),
                    min_x: f64::MAX,
                    max_x: f64::MIN,
                    lo: usize::MAX,
                    hi: 0,
                });
                y += tab_h + if tab_h > 0.0 { 6.0 } else { 4.0 };
            }
            Event::BlockSection { label } => {
                let div = y - sp.event_gap / 2.0;
                if let Some(f) = frames.last_mut() {
                    f.sections.push((div, label.clone()));
                }
                y = div + m.line_height(fs) + 8.0 + sp.event_gap / 2.0;
            }
            Event::BlockEnd => {
                if let Some(f) = frames.pop() {
                    let bottom = y - sp.event_gap / 2.0 + 4.0;
                    let (lo, hi) = if f.lo == usize::MAX { (0, n.saturating_sub(1)) } else { (f.lo, f.hi) };
                    let pad = sp.frame_padding;
                    let mut x0 = f.min_x.min(x.get(lo).copied().unwrap_or(0.0) - w / 2.0) - pad;
                    let mut x1 = f.max_x.max(x.get(hi).copied().unwrap_or(0.0) + w / 2.0) + pad;
                    if x0 > x1 {
                        (x0, x1) = (0.0, w);
                    }
                    let is_rect = matches!(f.kind, BlockKind::Rect(_));
                    let kw = tb(f.kind.keyword(), &theme.frame_text, true);
                    let tab_w = kw.size.w + 18.0;
                    let cond =
                        (!f.label.trim().is_empty()).then(|| tb(&format!("[{}]", f.label), &theme.frame_text, false));
                    let need = tab_w + cond.as_ref().map_or(0.0, |c| c.size.w + 16.0);
                    if !is_rect && x1 - x0 < need {
                        x1 = x0 + need;
                    }
                    if let Some(parent) = frames.last_mut() {
                        parent.touch_x(x0 - sp.frame_nesting + pad, x1 + sp.frame_nesting - pad);
                        if f.lo != usize::MAX {
                            parent.touch_p(f.lo, f.hi);
                        }
                    }
                    let rect = Rect::new(x0, f.top, x1 - x0, bottom - f.top);
                    if let BlockKind::Rect(color) = &f.kind {
                        let c = if color.trim().is_empty() { theme.cluster_fill.clone() } else { color.clone() };
                        bg.push(SceneItem::Rect {
                            rect,
                            radius: 3.0,
                            paint: paint(&c, "none", 0.0),
                            class: "rect-block".into(),
                        });
                    } else {
                        frames_l.push(SceneItem::Rect {
                            rect,
                            radius: 2.0,
                            paint: paint("none", &theme.frame_stroke, 1.1),
                            class: format!("frame frame-{}", f.kind.keyword()),
                        });
                        let (t, th) = (f.top, f.tab_h);
                        frames_l.push(SceneItem::Path {
                            path: vec![
                                PathCmd::MoveTo(Point::new(x0, t)),
                                PathCmd::LineTo(Point::new(x0 + tab_w, t)),
                                PathCmd::LineTo(Point::new(x0 + tab_w, t + th - 7.0)),
                                PathCmd::LineTo(Point::new(x0 + tab_w - 7.0, t + th)),
                                PathCmd::LineTo(Point::new(x0, t + th)),
                            ],
                            closed: true,
                            paint: paint(&theme.frame_tab_fill, &theme.frame_stroke, 1.1),
                            class: "frame-tab".into(),
                        });
                        frames_l.push(text_at(kw, Point::new(x0 + tab_w / 2.0 - 2.0, t + th / 2.0), "frame-keyword"));
                        if let Some(c) = cond {
                            let cw = c.size.w;
                            frame_text_l.extend(backed(
                                c,
                                Point::new(x0 + tab_w + 8.0 + cw / 2.0, t + th / 2.0),
                                "frame-label",
                                theme,
                            ));
                        }
                        for (dy, label) in &f.sections {
                            let mut p = paint("none", &theme.frame_stroke, 1.1);
                            p.dash = Some("5 4".into());
                            frames_l.push(line(Point::new(x0, *dy), Point::new(x1, *dy), p, "frame-divider"));
                            if !label.trim().is_empty() {
                                let c = tb(&format!("[{label}]"), &theme.frame_text, false);
                                let ch = c.size.h;
                                frame_text_l.extend(backed(
                                    c,
                                    Point::new((x0 + x1) / 2.0, dy + 4.0 + ch / 2.0),
                                    "frame-label",
                                    theme,
                                ));
                            }
                        }
                    }
                    y = bottom + sp.event_gap;
                }
            }
            Event::Destroy(i) => destroy_pending[*i] = true,
        }
        if this_line.is_some() || !matches!(ev, Event::Activate(_) | Event::Deactivate(_) | Event::Autonumber(_)) {
            last_line = this_line;
        }
    }

    // --- bottom ---
    let footer_top = y - sp.event_gap / 2.0 + 10.0;
    for (i, st) in stacks.iter().enumerate() {
        for (d, &start) in st.iter().enumerate() {
            acts.push((i, d, start, (footer_top - 8.0).max(start + 10.0)));
        }
    }
    acts.sort_by_key(|a| a.1);
    for (i, d, y0, y1) in acts {
        let left = x[i] - aw / 2.0 + d as f64 * sp.activation_step;
        acts_l.push(SceneItem::Rect {
            rect: Rect::new(left, y0, aw, y1 - y0),
            radius: 1.5,
            paint: paint(&theme.activation_fill, &theme.activation_stroke, 1.0),
            class: "activation".into(),
        });
    }
    let mut lifelines = Vec::new();
    let mut footer_bottom = footer_top;
    for i in 0..n {
        let end = destroyed[i].unwrap_or(footer_top);
        if placed[i] && end > life_start[i] {
            lifelines.push(line(
                Point::new(x[i], life_start[i]),
                Point::new(x[i], end),
                paint("none", &theme.frame_stroke, 1.0),
                "lifeline",
            ));
        }
        if sp.mirror_actors && destroyed[i].is_none() && placed[i] {
            heads_l.extend(participant(sq.participants[i].kind, x[i], footer_top, w, heights[i], &labels[i], theme));
            footer_bottom = footer_bottom.max(footer_top + heights[i]);
        }
    }

    // --- participant groups ---
    let mut groups_l = Vec::new();
    for (g, grp) in sq.groups.iter().enumerate() {
        let members: Vec<usize> = (0..n).filter(|&i| sq.participants[i].group == Some(g)).collect();
        let (Some(&f), Some(&l)) = (members.first(), members.last()) else { continue };
        let gp = sp.group_padding;
        let title = tb(&grp.title, &theme.cluster_text, false);
        let x0 = x[f] - w / 2.0 - gp;
        let x1 = (x[l] + w / 2.0 + gp).max(x0 + title.size.w + 2.0 * gp);
        let rect = Rect::new(x0, groups_top, x1 - x0, footer_bottom + gp - groups_top);
        let mut p = paint(
            grp.color.as_deref().unwrap_or(&theme.cluster_fill),
            &theme.cluster_stroke,
            theme.cluster_stroke_width,
        );
        if grp.color.is_none() {
            p.fill_opacity = theme.cluster_fill_opacity;
        }
        groups_l.push(SceneItem::Rect { rect, radius: theme.cluster_corner_radius, paint: p, class: "group".into() });
        if !grp.title.trim().is_empty() {
            let th = title.size.h;
            groups_l.push(text_at(title, Point::new((x0 + x1) / 2.0, groups_top + 5.0 + th / 2.0), "group-title"));
        }
    }

    let mut items = groups_l;
    items.extend(bg);
    items.extend(lifelines);
    items.extend(frames_l);
    items.extend(acts_l);
    items.extend(frame_text_l);
    items.extend(msgs_l);
    items.extend(notes_l);
    items.extend(heads_l);

    // --- title, bounds ---
    let bounds = items.iter().map(SceneItem::bounds).fold(None::<Rect>, |acc, r| {
        Some(match acc {
            None => r,
            Some(a) => {
                let (x0, y0) = (a.x.min(r.x), a.y.min(r.y));
                Rect::new(x0, y0, a.right().max(r.right()) - x0, a.bottom().max(r.bottom()) - y0)
            }
        })
    });
    let mut b = bounds.unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
    if let Some(t) = title_block {
        let th = t.size.h;
        let tw = t.size.w;
        items.push(text_at(t, Point::new(b.x + b.w / 2.0, title_y + th / 2.0), "diagram-title"));
        let x0 = b.x.min(b.x + b.w / 2.0 - tw / 2.0);
        let x1 = b.right().max(b.x + b.w / 2.0 + tw / 2.0);
        b = Rect::new(x0, b.y.min(title_y), x1 - x0, b.bottom().max(title_y + th) - b.y.min(title_y));
    }
    let (dx, dy) = (sp.margin - b.x, sp.margin - b.y);
    for it in &mut items {
        it.translate(dx, dy);
    }
    Scene {
        kind: "sequence".into(),
        width: b.w + 2.0 * sp.margin,
        height: b.h + 2.0 * sp.margin,
        background: theme.background.clone(),
        clusters: Vec::new(),
        items,
        edges: Vec::new(),
        nodes: Vec::new(),
    }
}

/// Arrowhead at `tip`, pointing along `dir` (+1 right, -1 left).
fn head(kind: MessageHead, tip: Point, dir: f64, color: &str, width: f64) -> Vec<SceneItem> {
    let back = tip.x - dir * HEAD;
    match kind {
        MessageHead::None => Vec::new(),
        MessageHead::Arrow => vec![SceneItem::Path {
            path: vec![
                PathCmd::MoveTo(tip),
                PathCmd::LineTo(Point::new(back, tip.y - HEAD * 0.5)),
                PathCmd::LineTo(Point::new(back, tip.y + HEAD * 0.5)),
            ],
            closed: true,
            paint: paint(color, color, 1.0),
            class: "arrowhead".into(),
        }],
        MessageHead::Open => vec![SceneItem::Path {
            path: vec![
                PathCmd::MoveTo(Point::new(back, tip.y - HEAD * 0.55)),
                PathCmd::LineTo(tip),
                PathCmd::LineTo(Point::new(back, tip.y + HEAD * 0.55)),
            ],
            closed: false,
            paint: paint("none", color, width),
            class: "arrowhead".into(),
        }],
        MessageHead::Cross => cross(Point::new(tip.x - dir * 5.0, tip.y), 5.0, color, width),
    }
}

fn cross(c: Point, r: f64, color: &str, width: f64) -> Vec<SceneItem> {
    let p = paint("none", color, width * 1.2);
    vec![
        line(Point::new(c.x - r, c.y - r), Point::new(c.x + r, c.y + r), p.clone(), "cross"),
        line(Point::new(c.x - r, c.y + r), Point::new(c.x + r, c.y - r), p, "cross"),
    ]
}

fn number_badge(num: u32, at: Point, m: &TextMeasurer, theme: &Theme) -> Vec<SceneItem> {
    let fs = theme.font_size * 0.72;
    let s = num.to_string();
    let tw = m.line_width(&s, fs);
    let r = (tw / 2.0 + 4.0).max(8.5);
    let block = TextBlock {
        lines: vec![s.clone()],
        spans: vec![vec![g2mermaid_core::scene::TextSpan { text: s, width: tw, ..Default::default() }]],
        line_widths: vec![tw],
        center: at,
        font_family: theme.font_family.clone(),
        font_size: fs,
        color: theme.edge_label_background.clone(),
        bold: true,
        line_height: m.line_height(fs),
        ascent: m.ascent(fs),
        size: Size::new(tw, m.line_height(fs)),
    };
    vec![
        SceneItem::Ellipse {
            center: at,
            rx: r,
            ry: r,
            paint: paint(&theme.edge_stroke, "none", 0.0),
            class: "sequence-number".into(),
        },
        SceneItem::Text { text: block, class: "sequence-number-text".into() },
    ]
}

/// A participant drawn with its top edge at `top`.
fn participant(
    kind: ParticipantKind,
    cx: f64,
    top: f64,
    w: f64,
    h: f64,
    label: &TextBlock,
    theme: &Theme,
) -> Vec<SceneItem> {
    let body = paint(&theme.node_fill, &theme.node_stroke, theme.node_stroke_width);
    let stroke = paint("none", &theme.node_stroke, theme.node_stroke_width + 0.2);
    let (x0, x1, bot) = (cx - w / 2.0, cx + w / 2.0, top + h);
    let lbl = |cy: f64| text_at(label.clone(), Point::new(cx, cy), "actor-label");
    let k = 4.0 / 3.0;
    let mut out = Vec::new();
    match kind {
        ParticipantKind::Participant => {
            out.push(SceneItem::Rect {
                rect: Rect::new(x0, top, w, h),
                radius: theme.node_corner_radius,
                paint: body,
                class: "actor".into(),
            });
            out.push(lbl(top + h / 2.0));
        }
        ParticipantKind::Collections => {
            out.push(SceneItem::Rect {
                rect: Rect::new(x0 + 4.0, top, w - 4.0, h - 4.0),
                radius: theme.node_corner_radius,
                paint: body.clone(),
                class: "actor".into(),
            });
            out.push(SceneItem::Rect {
                rect: Rect::new(x0, top + 4.0, w - 4.0, h - 4.0),
                radius: theme.node_corner_radius,
                paint: body,
                class: "actor".into(),
            });
            out.push(text_at(label.clone(), Point::new(cx - 2.0, top + 4.0 + (h - 4.0) / 2.0), "actor-label"));
        }
        ParticipantKind::Database => {
            let ry = 6.0;
            let (yt, yb) = (top + ry, bot - ry);
            out.push(SceneItem::Path {
                path: vec![
                    PathCmd::MoveTo(Point::new(x0, yt)),
                    PathCmd::LineTo(Point::new(x0, yb)),
                    PathCmd::CubicTo(Point::new(x0, yb + k * ry), Point::new(x1, yb + k * ry), Point::new(x1, yb)),
                    PathCmd::LineTo(Point::new(x1, yt)),
                    PathCmd::CubicTo(Point::new(x1, yt - k * ry), Point::new(x0, yt - k * ry), Point::new(x0, yt)),
                ],
                closed: true,
                paint: body,
                class: "actor".into(),
            });
            out.push(SceneItem::Path {
                path: vec![
                    PathCmd::MoveTo(Point::new(x0, yt)),
                    PathCmd::CubicTo(Point::new(x0, yt + k * ry), Point::new(x1, yt + k * ry), Point::new(x1, yt)),
                ],
                closed: false,
                paint: stroke,
                class: "actor".into(),
            });
            out.push(lbl(top + h / 2.0 + ry / 2.0));
        }
        ParticipantKind::Queue => {
            let rx = 7.0;
            out.push(SceneItem::Path {
                path: vec![
                    PathCmd::MoveTo(Point::new(x0 + rx, top)),
                    PathCmd::LineTo(Point::new(x1 - rx, top)),
                    PathCmd::CubicTo(
                        Point::new(x1 - rx + k * rx, top),
                        Point::new(x1 - rx + k * rx, bot),
                        Point::new(x1 - rx, bot),
                    ),
                    PathCmd::LineTo(Point::new(x0 + rx, bot)),
                    PathCmd::CubicTo(
                        Point::new(x0 + rx - k * rx, bot),
                        Point::new(x0 + rx - k * rx, top),
                        Point::new(x0 + rx, top),
                    ),
                ],
                closed: true,
                paint: body,
                class: "actor".into(),
            });
            out.push(SceneItem::Path {
                path: vec![
                    PathCmd::MoveTo(Point::new(x1 - rx, top)),
                    PathCmd::CubicTo(
                        Point::new(x1 - rx - k * rx, top),
                        Point::new(x1 - rx - k * rx, bot),
                        Point::new(x1 - rx, bot),
                    ),
                ],
                closed: false,
                paint: stroke,
                class: "actor".into(),
            });
            out.push(text_at(label.clone(), Point::new(cx - rx / 2.0, top + h / 2.0), "actor-label"));
        }
        ParticipantKind::Actor | ParticipantKind::Boundary | ParticipantKind::Control | ParticipantKind::Entity => {
            // Glyph in the top GLYPH px, label underneath; the lifeline starts below the label.
            let g = top + (h - GLYPH - 4.0 - label.size.h).max(0.0);
            let s = stroke.clone();
            let circle = |c: Point, r: f64| SceneItem::Ellipse {
                center: c,
                rx: r,
                ry: r,
                paint: body.clone(),
                class: "actor".into(),
            };
            match kind {
                ParticipantKind::Actor => {
                    out.push(circle(Point::new(cx, g + 7.0), 7.0));
                    out.push(line(Point::new(cx, g + 14.0), Point::new(cx, g + 24.0), s.clone(), "actor"));
                    out.push(line(
                        Point::new(cx - 11.0, g + 18.0),
                        Point::new(cx + 11.0, g + 18.0),
                        s.clone(),
                        "actor",
                    ));
                    out.push(line(Point::new(cx, g + 24.0), Point::new(cx - 9.0, g + GLYPH), s.clone(), "actor"));
                    out.push(line(Point::new(cx, g + 24.0), Point::new(cx + 9.0, g + GLYPH), s, "actor"));
                }
                ParticipantKind::Boundary => {
                    out.push(line(Point::new(cx - 15.0, g + 6.0), Point::new(cx - 15.0, g + 28.0), s.clone(), "actor"));
                    out.push(line(Point::new(cx - 15.0, g + 17.0), Point::new(cx - 6.0, g + 17.0), s, "actor"));
                    out.push(circle(Point::new(cx + 5.0, g + 17.0), 11.0));
                }
                ParticipantKind::Control => {
                    out.push(circle(Point::new(cx, g + 19.0), 12.0));
                    out.push(SceneItem::Path {
                        path: vec![
                            PathCmd::MoveTo(Point::new(cx + 1.0, g + 3.0)),
                            PathCmd::LineTo(Point::new(cx - 5.0, g + 7.0)),
                            PathCmd::LineTo(Point::new(cx + 1.0, g + 11.0)),
                        ],
                        closed: false,
                        paint: s,
                        class: "actor".into(),
                    });
                }
                _ => {
                    out.push(circle(Point::new(cx, g + 15.0), 12.0));
                    out.push(line(Point::new(cx - 12.0, g + 31.0), Point::new(cx + 12.0, g + 31.0), s, "actor"));
                }
            }
            out.push(lbl(g + GLYPH + 4.0 + label.size.h / 2.0));
        }
    }
    out
}
