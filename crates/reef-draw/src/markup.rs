//! The SVG and HTML reef-view draws, as strings, and the sizes both viewers give boxes. Pure, so
//! it is tested natively.

use reef_layout::{Dir, Output, svg_path};
use crate::accept::{self, Filter};
use crate::boxes::{Boxes, Pill, Row};
use reef_model::{EdgeKind, Graph, NodeKind, Status, Visible};
use std::fmt::Write;

pub const FONT_PX: f64 = 13.0;
pub const LINE_H: f64 = 17.0;
pub const PAD_X: f64 = 12.0;
pub const PAD_Y: f64 = 9.0;
pub const MAX_TEXT_W: f64 = 210.0;
pub const BAR_H: f64 = 20.0;
pub const HEADER_H: f64 = 30.0;
/// The row of acceptance pills under a box's title.
pub const PILL_H: f64 = 15.0;
const PILL_GAP: f64 = 4.0;
/// The pills' 10.5px text against the 13px it is measured in.
const PILL_FONT: f64 = 10.5 / FONT_PX;

/// What a box needs to show: its wrapped title and its size.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxSize {
    pub lines: Vec<String>,
    /// The pills in the row under its title, as its graph gave them, each with its width: a plan
    /// node's acceptance pills, one for each kind shown.
    pub pills: Vec<(Pill, f64)>,
    /// The box's kind's badge, first in the pill row or before an open group's title, or
    /// `None` for a box with none, such as a generic node
    pub kind: Option<KindBadge>,
    pub w: f64,
    pub h: f64,
}

/// Wrap words greedily into lines no wider than `max`.
pub fn wrap(text: &str, max: f64, measure: &dyn Fn(&str) -> f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if cur.is_empty() {
            cur = word.to_string();
            continue;
        }
        let candidate = format!("{cur} {word}");
        if measure(&candidate) <= max {
            cur = candidate;
        } else {
            lines.push(std::mem::replace(&mut cur, word.to_string()));
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// The size of each visible item, of any graph (C193). An open group's size is its minimum:
/// room for its title.
///
/// # Arguments
///
/// * `g` - The graph, such as the plan
/// * `vis` - What the view shows of it
/// * `pills` - The pills a box shows, given its index and whether it is drawn collapsed: for a
///   plan, the acceptance pills its filter shows
/// * `measure` - How wide a string is in the boxes' 13px font
pub fn sizes<G: Boxes + ?Sized>(g: &G, vis: &Visible, pills: &dyn Fn(usize, bool) -> Vec<Pill>, measure: &dyn Fn(&str) -> f64) -> Vec<BoxSize> {
    vis.items
        .iter()
        .map(|it| {
            let title = g.label(it.node);
            // the kind's badge, first in the pill row or between an open group's chevron and title
            let kind = g.badge(it.node).map(|(label, number)| KindBadge::of(g.kind(it.node), label, number, measure));
            if it.open {
                let lead = kind.as_ref().map_or_else(|| measure("▾  "), |badge| CHEV_W + badge.width() + KIND_GAP);
                let w = measure(title) + lead + measure(" 000/000") + 2.0 * PAD_X + 16.0;
                return BoxSize { lines: vec![title.to_string()], pills: Vec::new(), kind, w, h: HEADER_H + 10.0 };
            }
            let lines = wrap(title, MAX_TEXT_W, measure);
            let text_w = lines.iter().map(|l| measure(l)).fold(0.0, f64::max);
            let mut w = (text_w + 2.0 * PAD_X).max(96.0);
            let mut h = lines.len() as f64 * LINE_H + 2.0 * PAD_Y;
            // each pill as wide as its text at the pills' font, with room either side
            let pills: Vec<(Pill, f64)> = pills(it.node, it.collapsed)
                .into_iter()
                .map(|pill| {
                    let w = (measure(&pill.text) * PILL_FONT + 12.0).ceil();
                    (pill, w)
                })
                .collect();
            if !pills.is_empty() || kind.is_some() {
                // the pills, and the badge before them with a gap if there are any
                let pills_w = match pills.len() {
                    0 => 0.0,
                    n => pills.iter().map(|p| p.1).sum::<f64>() + PILL_GAP * (n - 1) as f64,
                };
                let gap = if pills.is_empty() { 0.0 } else { KIND_GAP };
                let row = kind.as_ref().map_or(0.0, |badge| badge.width() + gap) + pills_w;
                let indent = if it.collapsed { 16.0 } else { 0.0 };
                w = w.max(row + indent + 2.0 * PAD_X);
                h += PILL_H + 5.0;
            }
            if it.collapsed {
                w = w.max(150.0) + 18.0;
                h += BAR_H;
            }
            BoxSize { lines, pills, kind, w: w.ceil(), h: h.ceil() }
        })
        .collect()
}

/// A link off this book, which a page cannot read across.
pub fn is_external(href: &str) -> bool {
    href.contains("://") || href.starts_with("mailto:") || href.starts_with("//")
}

pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The class a node's status draws it with, ready counted as a status of its own
pub fn status_class(g: &Graph, i: usize) -> &'static str {
    if g.is_ready(i) {
        return "s-ready";
    }
    match g.status(i) {
        Status::Todo => "s-todo",
        Status::InProgress => "s-progress",
        Status::Done => "s-done",
        Status::Blocked => "s-blocked",
    }
}

/// The diagram's contents: open groups' frames, then the arrows, then the boxes, each as its
/// graph gives it (C193).
///
/// # Arguments
///
/// * `g` - The graph, such as the plan
/// * `vis` - What the view shows of it
/// * `out` - Where the layout put each item and arrow
/// * `sizes` - Each item's size, wrapped title, badge and pills
/// * `dir` - Which way the arrows run
/// * `uid` - The view's id, which names its arrowhead marker
/// * `selected` - The selected item, whose arrows are highlighted
pub fn diagram<G: Boxes + ?Sized>(g: &G, vis: &Visible, out: &Output, sizes: &[BoxSize], dir: Dir, uid: &str, selected: Option<usize>) -> String {
    let mut s = String::with_capacity(vis.items.len() * 400);
    // Outer frames first so inner ones draw over them.
    let depth = |mut i: usize| {
        let mut d = 0;
        while let Some(p) = vis.items[i].parent {
            d += 1;
            i = p;
        }
        d
    };
    let mut frames: Vec<usize> = (0..vis.items.len()).filter(|&i| vis.items[i].open).collect();
    frames.sort_by_key(|&i| depth(i));
    for i in frames {
        let it = &vis.items[i];
        let r = out.rects[i];
        let label = g.label(it.node);
        let (done, total) = g.count(it.node);
        // a kind's badge sits between the chevron and the title, which is placed past it
        let (title, badge) = match &sizes[i].kind {
            Some(badge) => {
                let at = r.x + PAD_X + CHEV_W;
                let title = format!(r#"<tspan x="{:.1}">{}</tspan>"#, at + badge.width() + KIND_GAP, esc(label));
                (title, badge.svg(at, r.y + KIND_HEAD_Y))
            }
            None => (format!(" {}", esc(label)), String::new()),
        };
        let _ = write!(
            s,
            r#"<g class="reef-group {cls} kind-{kd}{opt}" data-item="{i}"><rect class="reef-frame" x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="8"/><g class="reef-head" data-toggle="{i}"><rect class="reef-head-hit" x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{hh}"/><text class="reef-group-title" x="{tx:.1}" y="{ty:.1}"><tspan class="reef-chev">▾</tspan>{title}</text>{badge}</g><text class="reef-count" x="{cx:.1}" y="{ty:.1}" text-anchor="end">{done}/{total}</text></g>"#,
            cls = g.state(it.node),
            kd = g.kind(it.node),
            opt = if g.optional(it.node) { " optional" } else { "" },
            x = r.x,
            y = r.y,
            w = r.w,
            h = r.h,
            hh = HEADER_H,
            tx = r.x + PAD_X,
            ty = r.y + 20.0,
            cx = r.right() - PAD_X,
        );
    }
    for (k, e) in vis.edges.iter().enumerate() {
        let pts = &out.edges[k];
        if pts.len() < 2 {
            continue;
        }
        let hl = selected.is_some_and(|sel| e.from == sel || e.to == sel);
        let kind = if e.kind == EdgeKind::Helps { "helps" } else { "needs" };
        let width = if e.count > 1 { format!(r#" style="stroke-width:{:.1}px""#, (1.4 + (e.count as f64).ln()).min(4.0)) } else { String::new() };
        let _ = write!(
            s,
            r#"<path class="reef-edge {kind} kind-from-{a} kind-to-{b}{hl}" data-edge="{k}" data-from="{f}" data-to="{t}" d="{d}" marker-end="url(#reef-arrow-{uid})"{width}>"#,
            a = g.kind(vis.items[e.from].node),
            b = g.kind(vis.items[e.to].node),
            hl = if hl { " hl" } else { "" },
            f = e.from,
            t = e.to,
            d = svg_path(pts, dir),
        );
        if e.count > 1 {
            let _ = write!(s, "<title>{} arrows</title>", e.count);
        }
        s.push_str("</path>");
    }
    for (i, it) in vis.items.iter().enumerate() {
        if it.open {
            continue;
        }
        let r = out.rects[i];
        let sz = &sizes[i];
        let mut cls = format!("reef-node {} kind-{}", g.state(it.node), g.kind(it.node));
        if g.optional(it.node) {
            cls.push_str(" optional");
        }
        if it.collapsed {
            cls.push_str(" collapsed");
        }
        if it.ghost {
            cls.push_str(" ghost");
        }
        if selected == Some(i) {
            cls.push_str(" sel");
        }
        let _ = write!(
            s,
            r#"<g class="{cls}" data-item="{i}" transform="translate({x:.1},{y:.1})"><rect class="reef-box" width="{w:.1}" height="{h:.1}" rx="6"/>"#,
            x = r.x,
            y = r.y,
            w = r.w,
            h = r.h,
        );
        if g.done(it.node) {
            s.push_str(r#"<text class="reef-tick" x="-6" y="6">✓</text>"#);
        }
        let text_x = if it.collapsed { PAD_X + 16.0 } else { PAD_X };
        s.push_str(r#"<text class="reef-label">"#);
        for (l, line) in sz.lines.iter().enumerate() {
            let _ = write!(s, r#"<tspan x="{text_x:.1}" y="{:.1}">{}</tspan>"#, PAD_Y + 12.5 + l as f64 * LINE_H, esc(line));
        }
        s.push_str("</text>");
        let mut px = text_x;
        let py = PAD_Y + sz.lines.len() as f64 * LINE_H + 3.0;
        // the kind's badge first in the pill row, the pills after it
        if let Some(badge) = &sz.kind {
            s.push_str(&badge.svg(px, py));
            px += badge.width() + KIND_GAP;
        }
        if !sz.pills.is_empty() {
            // each pill classed as its graph gives it, such as a plan's acceptance pill by its kind
            for (pill, pw) in &sz.pills {
                let pw = *pw;
                let _ = write!(
                    s,
                    r#"<g class="{class}"><title>{title}</title><rect x="{px:.1}" y="{py:.1}" width="{pw:.1}" height="{PILL_H}" rx="7.5"/><text x="{tx:.1}" y="{ty:.1}" text-anchor="middle">{text}</text></g>"#,
                    class = esc(&pill.class),
                    title = esc(&pill.title),
                    tx = px + pw / 2.0,
                    ty = py + 11.0,
                    text = esc(&pill.text),
                );
                px += pw + PILL_GAP;
            }
        }
        if it.collapsed {
            let (done, total) = g.count(it.node);
            let bar_y = r.h - PAD_Y - 6.0;
            let bar_w = r.w - 2.0 * PAD_X - 52.0;
            let frac = if total == 0 { 0.0 } else { done as f64 / total as f64 };
            let _ = write!(
                s,
                r#"<g class="reef-expand" data-toggle="{i}"><rect class="reef-expand-hit" x="2" y="2" width="24" height="24"/><text class="reef-chev" x="{PAD_X}" y="{cy:.1}">▸</text></g><rect class="reef-bar-bg" x="{PAD_X}" y="{bar_y:.1}" width="{bar_w:.1}" height="5" rx="2.5"/><rect class="reef-bar" x="{PAD_X}" y="{bar_y:.1}" width="{fw:.1}" height="5" rx="2.5"/><text class="reef-count" x="{cx:.1}" y="{ty:.1}" text-anchor="end">{done}/{total}</text>"#,
                cy = PAD_Y + 12.5,
                fw = bar_w * frac,
                cx = r.w - PAD_X,
                ty = bar_y + 6.0,
            );
        }
        s.push_str("</g>");
    }
    s
}

/// One line in a sidebar list: a node, its status, and a link that selects it.
fn entry(g: &Graph, j: usize, note: &str) -> String {
    format!(
        r#"<li><a href="javascript:void 0" data-goto="{id}"><span class="reef-dot {cls}"></span>{title}</a>{note}</li>"#,
        id = esc(&g.node(j).id),
        cls = status_class(g, j),
        title = esc(&g.node(j).title),
        note = if note.is_empty() { String::new() } else { format!(r#" <span class="reef-note">{}</span>"#, esc(note)) },
    )
}

/// A node's status in words, ready counted as a status of its own
pub fn status_label(g: &Graph, i: usize) -> &'static str {
    if g.is_ready(i) {
        return "ready to start";
    }
    match g.status(i) {
        Status::Todo => "to do",
        Status::InProgress => "in progress",
        Status::Done => "done",
        Status::Blocked => "blocked",
    }
}

/// A sidebar section, open, whose header folds it and sticks to the sidebar's top while the
/// section is scrolled through. `head` is markup; `class` is added to the section's own.
pub fn sec(head: &str, class: &str, body: &str) -> String {
    let class = if class.is_empty() { String::new() } else { format!(" {class}") };
    format!(r#"<details class="reef-sec{class}" open><summary class="reef-sec-head"><h3>{head}</h3></summary><div class="reef-sec-body">{body}</div></details>"#)
}

/// A note saying which doc heading a brief part was taken from, or nothing when it was written.
///
/// # Arguments
///
/// * `from` - The doc heading or table row the part was taken from, if it was
pub fn from_note(from: Option<&str>) -> String {
    from.map_or(String::new(), |f| format!(r#" <span class="reef-note">from <em>{}</em></span>"#, esc(f)))
}

/// The sidebar's Description section: why the work is needed and what finishing it will do,
/// each labelled, then the longer explanation. Empty when the node has none of them.
///
/// # Arguments
///
/// * `n` - The node to describe
fn description(n: &reef_model::Node) -> String {
    // the labelled parts that have text, each with where it was taken from
    let parts = [("Why", &n.why, n.why_from.as_deref()), ("What", &n.what, n.what_from.as_deref())];
    let mut body = String::new();
    let mut list = String::new();
    for (label, html, from) in parts {
        if !html.trim().is_empty() {
            let _ = write!(list, "<dt>{label}{}</dt><dd>{html}</dd>", from_note(from));
        }
    }
    if !list.is_empty() {
        let _ = write!(body, r#"<dl class="reef-ww">{list}</dl>"#);
    }
    // the longer explanation goes below them
    if !n.details.trim().is_empty() {
        let _ = write!(body, r#"<div class="reef-desc">{}</div>"#, n.details);
    }
    if body.is_empty() {
        return String::new();
    }
    sec("Description", "", &body)
}

/// The sidebar for node `i`. `open` says whether it is a group shown open; `filter`, which
/// acceptance criteria show.
pub fn sidebar(g: &Graph, i: usize, open: Option<bool>, filter: &Filter) -> String {
    let n = g.node(i);
    let mut s = String::new();
    s.push_str(r#"<button class="reef-close" data-act="close" title="Close (Esc)">×</button>"#);
    let _ = write!(s, r#"<div class="reef-badges"><span class="reef-badge {}">{}</span>"#, status_class(g, i), status_label(g, i));
    if n.optional {
        s.push_str(r#"<span class="reef-badge optional">optional</span>"#);
    }
    // its kind's badge, before its id
    s.push_str(&kind_html(&n.kind));
    let _ = write!(s, r#"<code class="reef-id">{}</code></div>"#, esc(&n.id));
    let _ = write!(s, "<h2>{}</h2>", esc(&n.title));
    let ancestors = g.ancestors(i);
    if !ancestors.is_empty() {
        s.push_str(r#"<div class="reef-crumbs">"#);
        for (k, &a) in ancestors.iter().rev().enumerate() {
            if k > 0 {
                s.push_str(" › ");
            }
            let _ = write!(s, r#"<a href="javascript:void 0" data-goto="{}">{}</a>"#, esc(&g.node(a).id), esc(&g.node(a).title));
        }
        s.push_str("</div>");
    }
    s.push_str(r#"<div class="reef-actions">"#);
    if let Some(page) = &n.page {
        let _ = write!(s, r#"<a class="reef-button" href="{}">Open page</a>"#, esc(page));
    }
    if let Some(open) = open {
        let _ = write!(s, r#"<button class="reef-button" data-act="toggle-sel">{}</button>"#, if open { "Collapse" } else { "Expand" });
    }
    s.push_str(r#"<button class="reef-button" data-act="center">Show in diagram</button></div>"#);
    s.push_str(&description(n));
    s.push_str(&accept::section(g, i, filter));
    s.push_str(&crate::perf::section(g, i));
    if !n.docs.is_empty() {
        let mut body = String::new();
        for d in &n.docs {
            let href = esc(&d.href);
            let label = esc(&d.label);
            let head = format!(
                r#"<a href="{href}">{label}</a><a class="reef-button reef-open" href="{href}" title="Open this doc's page">Open page ↗</a>"#
            );
            if is_external(&d.href) {
                let _ = write!(body, r#"<div class="reef-doc reef-doc-ext"><div class="reef-doc-head">{head}</div></div>"#);
            } else {
                // The header is the toggle. It starts open: the viewer fetches its text as it shows the sidebar.
                let _ = write!(
                    body,
                    r#"<details class="reef-doc reef-doc-read" data-href="{href}" open><summary class="reef-doc-head" title="Read here">{head}</summary><div class="reef-doc-text"><p class="reef-note">Loading…</p></div></details>"#
                );
            }
        }
        s.push_str(&sec("Documentation", "", &body));
    }
    if !n.design.trim().is_empty() {
        let from = from_note(n.design_from.as_deref());
        s.push_str(&sec(&format!("Design choices{from}"), "", &format!(r#"<div class="reef-design">{}</div>"#, n.design)));
    }
    if g.is_group(i) {
        let (done, total) = g.progress(i);
        let members: String = g.children(i).iter().map(|&c| entry(g, c, if g.is_group(c) { "group" } else { "" })).collect();
        let head = format!(r#"Members <span class="reef-note">{done} of {total} done</span>"#);
        s.push_str(&sec(&head, "", &format!("<ul>{members}</ul>")));
    }
    let needs: Vec<String> = g.needs(i).iter().map(|&j| entry(g, j, "")).chain(g.helps(i).iter().map(|&j| entry(g, j, "helps"))).collect();
    if !needs.is_empty() {
        s.push_str(&sec("Needs", "", &format!("<ul>{}</ul>", needs.concat())));
    }
    let inherited: Vec<String> = ancestors
        .iter()
        .flat_map(|&a| g.needs(a).iter().map(move |&j| (a, j)))
        .map(|(a, j)| entry(g, j, &format!("via {}", g.node(a).id)))
        .collect();
    if !inherited.is_empty() {
        s.push_str(&sec("Its groups need", "", &format!("<ul>{}</ul>", inherited.concat())));
    }
    let deps: Vec<String> = g
        .dependents(i)
        .into_iter()
        .map(|(j, k)| entry(g, j, if k == EdgeKind::Helps { "helped" } else { "" }))
        .collect();
    if !deps.is_empty() {
        s.push_str(&sec("Needed by", "", &format!("<ul>{}</ul>", deps.concat())));
    }
    if !n.html.trim().is_empty() {
        let _ = write!(s, r#"<div class="reef-body">{}</div>"#, n.html);
    }
    let _ = write!(s, r#"<div class="reef-source">{}</div>"#, esc(&n.origin.to_string()));
    s
}

/// How far after a kind's badge what follows it starts: the pills, or an open group's title
pub const KIND_GAP: f64 = 4.0;

/// Where an open group's badge starts past its frame's padding, clear of its chevron
pub const CHEV_W: f64 = 12.0;

/// How far below its frame's top edge an open group's badge starts, centred on its title's line
pub const KIND_HEAD_Y: f64 = 9.0;

/// How far a numbered badge's tinted half is inset in its filled pill
const KIND_INSET: f64 = 1.2;

/// How far below a badge's top edge its text sits, as a pill's does
const KIND_TEXT_Y: f64 = 11.0;

/// A node's kind as its badge draws it, as GitLab draws a scoped label: the kind's name filled
/// in its colour, beside its number on the colour's tint, the whole framed in the colour (C146)
#[derive(Debug, Clone, PartialEq)]
pub struct KindBadge {
    /// The kind's key, which its `kind-<key>` class names
    pub key: &'static str,
    /// The kind's name, on the filled half
    pub label: &'static str,
    /// Its number, on the tinted half, or `None` for an unnumbered kind drawn as its name alone
    pub number: Option<u32>,
    /// How wide its filled half is
    pub label_w: f64,
    /// How wide its tinted half is, `0` with no number
    pub number_w: f64,
}

impl KindBadge {
    /// The badge a box's kind draws, measured, as its graph gives it ([`Boxes::badge`])
    ///
    /// # Arguments
    ///
    /// * `key` - The kind's key, which its `kind-<key>` class names
    /// * `label` - The kind's name, on the filled half
    /// * `number` - Its number, on the tinted half, if it has one
    /// * `measure` - How wide a text is at the boxes' font
    pub fn of(key: &'static str, label: &'static str, number: Option<u32>, measure: &dyn Fn(&str) -> f64) -> KindBadge {
        // each half is as wide as its text at the pills' font, with the pills' room either side
        let half = |text: &str| (measure(text) * PILL_FONT + 12.0).ceil();
        KindBadge {
            key,
            label,
            number,
            label_w: half(label),
            number_w: number.map_or(0.0, |number| half(&number.to_string())),
        }
    }

    /// How wide the whole badge is, both halves
    pub fn width(&self) -> f64 {
        self.label_w + self.number_w
    }

    /// Its tooltip: the kind's name and its number, as a text list tags a node (`Feature 146`)
    pub fn title(&self) -> String {
        match self.number {
            Some(number) => format!("{} {number}", self.label),
            None => self.label.to_string(),
        }
    }

    /// Where its name's text is centred
    ///
    /// # Arguments
    ///
    /// * `x` - Its left edge
    pub fn label_x(&self, x: f64) -> f64 {
        x + self.label_w / 2.0
    }

    /// Where its number's text is centred, in its tinted half
    ///
    /// # Arguments
    ///
    /// * `x` - Its left edge
    pub fn number_x(&self, x: f64) -> f64 {
        (x + self.label_w + x + self.width() - KIND_INSET) / 2.0
    }

    /// Where its text's baseline is
    ///
    /// # Arguments
    ///
    /// * `y` - Its top edge
    pub fn text_y(&self, y: f64) -> f64 {
        y + KIND_TEXT_Y
    }

    /// Its tinted half's outline: inset in the filled pill, its left edge straight against the
    /// name's half and its right end round
    ///
    /// # Arguments
    ///
    /// * `x` - Its left edge
    /// * `y` - Its top edge
    pub fn half_path(&self, x: f64, y: f64) -> String {
        // the half's corners, inside the pill's border
        let (left, top, bottom) = (x + self.label_w, y + KIND_INSET, y + PILL_H - KIND_INSET);
        // its round end, a half circle as tall as it is
        let r = (PILL_H - 2.0 * KIND_INSET) / 2.0;
        let arc_x = x + self.width() - KIND_INSET - r;
        format!("M{left:.1},{top:.1} H{arc_x:.1} A{r:.1},{r:.1} 0 0 1 {arc_x:.1},{bottom:.1} H{left:.1} Z")
    }

    /// The badge as SVG, its top left corner where it is placed
    ///
    /// # Arguments
    ///
    /// * `x` - Its left edge
    /// * `y` - Its top edge
    pub fn svg(&self, x: f64, y: f64) -> String {
        let mut s = String::with_capacity(400);
        // the whole pill, filled in the kind's colour, with its tooltip
        let _ = write!(
            s,
            r#"<g class="reef-kind kind-{key}"><title>{title}</title><rect class="reef-kind-key" x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{PILL_H}" rx="{rx}"/>"#,
            key = self.key,
            title = esc(&self.title()),
            w = self.width(),
            rx = PILL_H / 2.0,
        );
        // a numbered kind's tinted half, under the number
        if self.number.is_some() {
            let _ = write!(s, r#"<path class="reef-kind-tint" d="{}"/>"#, self.half_path(x, y));
        }
        // the kind's name on its filled half
        let ty = self.text_y(y);
        let _ = write!(
            s,
            r#"<text class="reef-kind-label" x="{lx:.1}" y="{ty:.1}" text-anchor="middle">{label}</text>"#,
            lx = self.label_x(x),
            label = self.label,
        );
        // and its number on the tinted half
        if let Some(number) = self.number {
            let _ = write!(
                s,
                r#"<text class="reef-kind-num" x="{nx:.1}" y="{ty:.1}" text-anchor="middle">{number}</text>"#,
                nx = self.number_x(x),
            );
        }
        s.push_str("</g>");
        s
    }
}

/// A node's kind as the sidebar's head draws it, its name filled beside its number, or nothing
/// for a generic node (C146)
///
/// # Arguments
///
/// * `kind` - The node's kind, resolved
pub fn kind_html(kind: &NodeKind) -> String {
    // a generic node has no badge
    let Some(tag) = kind.tag() else {
        return String::new();
    };
    let mut s = format!(
        r#"<span class="reef-kind kind-{key}" title="{tag}"><span class="reef-kind-label">{label}</span>"#,
        key = kind.as_str(),
        tag = esc(&tag),
        label = kind.label(),
    );
    // a numbered kind's number on its tint
    if let Some(number) = kind.number() {
        let _ = write!(s, r#"<span class="reef-kind-num">{number}</span>"#);
    }
    s.push_str("</span>");
    s
}

// What follows sizes and draws the rows a box lists under its pills (C205). It sits after
// everything reef-view draws with, since moving that code changes reef.js.

/// How tall each of a box's rows is
pub const ROW_H: f64 = 15.0;

/// How wide each character of a row is, in its 11px monospace font at 0.6em a character
pub const ROW_CHAR_W: f64 = 6.6;

/// The widest a box's rows widen it to, its padding aside: 40 characters
pub const ROW_MAX_W: f64 = 264.0;

/// How far below what a box drew before its rows the rule over them is
const ROW_RULE_GAP: f64 = 4.0;

/// How far below the rule the first row's top is
const ROW_TOP: f64 = 3.0;

/// How far below a row's top its baseline is
const ROW_BASE: f64 = 11.0;

/// The room under a box's last row
const ROW_FOOT: f64 = PAD_Y - 2.0;

/// A row as a box draws it, cut to fit, with its whole text for its tooltip (C205)
#[derive(Debug, Clone, PartialEq)]
pub struct RowLine {
    /// Its class beside `reef-row`, as its graph gave it
    pub class: String,
    /// What it names, cut with `…` only if it alone is too wide
    pub name: String,
    /// What it says of it, cut with `…` to the box's width
    pub value: String,
    /// Its whole text, uncut, which its tooltip shows
    pub whole: String,
    /// Its baseline, from its box's top
    pub y: f64,
}

/// The rows a box lists under its pills, as drawn: the rule over them and each row, or none
/// (C205)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoxRows {
    /// Where the rule over the rows is, from the box's top
    pub rule: f64,
    /// Each row, in order
    pub lines: Vec<RowLine>,
}

impl BoxRows {
    /// Whether the box lists no rows
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// How many characters a text is, as a row's monospace font draws it
///
/// # Arguments
///
/// * `text` - The text
fn row_chars(text: &str) -> usize {
    text.chars().count()
}

/// A text's first characters, as many as asked, and an ellipsis after them
///
/// # Arguments
///
/// * `text` - The text
/// * `keep` - How many of its characters to keep
fn cut(text: &str, keep: usize) -> String {
    let mut kept: String = text.chars().take(keep).collect();
    kept.push('…');
    kept
}

/// A row cut to a number of characters: its value cut first, keeping its name whole, and its
/// name cut, with no value, only if it alone is too wide
///
/// # Arguments
///
/// * `row` - The row
/// * `room` - How many characters fit
/// * `y` - Its baseline, from its box's top
fn row_line(row: &Row, room: usize, y: f64) -> RowLine {
    let whole = format!("{}{}", row.name, row.value);
    let (name_n, value_n) = (row_chars(&row.name), row_chars(&row.value));
    // a row that fits is drawn whole, one whose name fits has its value cut, and one whose name
    // alone is too wide has its name cut and no value
    let (name, value) = if name_n + value_n <= room {
        (row.name.clone(), row.value.clone())
    } else if name_n < room {
        (row.name.clone(), cut(&row.value, room - name_n - 1))
    } else {
        (cut(&row.name, room.saturating_sub(1)), String::new())
    };
    RowLine {
        class: row.class.clone(),
        name,
        value,
        whole,
        y,
    }
}

/// The rows each box lists under its pills, cut to fit, each box made room for: widened to its
/// widest row, up to [`ROW_MAX_W`], and made taller for a rule and its rows (C205)
///
/// Only a box drawn as itself lists rows; an open group's frame and a collapsed group list
/// none, and a box whose graph gives it none keeps its size.
///
/// # Arguments
///
/// * `g` - The graph, which gives each box its rows
/// * `vis` - What the view shows of it
/// * `sizes` - Each item's size, as [`sizes`] gave it, made room for its rows
pub fn rows_sized<G: Boxes + ?Sized>(g: &G, vis: &Visible, sizes: &mut [BoxSize]) -> Vec<BoxRows> {
    vis.items
        .iter()
        .zip(sizes.iter_mut())
        .map(|(it, size)| {
            // an open group's frame and a collapsed group list no rows
            if it.open || it.collapsed {
                return BoxRows::default();
            }
            let rows = g.rows(it.node);
            if rows.is_empty() {
                return BoxRows::default();
            }
            // the box widened to its widest row, up to the most rows widen it
            let widest = rows
                .iter()
                .map(|row| (row_chars(&row.name) + row_chars(&row.value)) as f64 * ROW_CHAR_W)
                .fold(0.0, f64::max);
            size.w = size.w.max(widest.min(ROW_MAX_W) + 2.0 * PAD_X).ceil();
            // as many characters as fit its width, inside its padding, a width of whole
            // characters counting them all however it rounds
            let room = ((size.w - 2.0 * PAD_X) / ROW_CHAR_W + 1e-6)
                .floor()
                .max(1.0) as usize;
            // the rule under what the box drew before, then each row under it
            let rule = size.h - PAD_Y + ROW_RULE_GAP;
            let top = rule + ROW_TOP;
            let lines: Vec<RowLine> = rows
                .iter()
                .enumerate()
                .map(|(n, row)| row_line(row, room, top + n as f64 * ROW_H + ROW_BASE))
                .collect();
            // and the box made taller for them
            size.h = (top + lines.len() as f64 * ROW_H + ROW_FOOT).ceil();
            BoxRows { rule, lines }
        })
        .collect()
}

/// A box's rows as SVG, inside its box's own translated group: the rule across it, then each
/// row with its whole text as its tooltip, as the app's canvas draws them (C205)
///
/// # Arguments
///
/// * `rows` - The box's rows
/// * `w` - The box's width
pub fn rows_svg(rows: &BoxRows, w: f64) -> String {
    // a box with no rows draws none
    if rows.is_empty() {
        return String::new();
    }
    let mut s = String::with_capacity(rows.lines.len() * 160 + 120);
    // the rule across the box
    let _ = write!(
        s,
        r#"<g class="reef-rows"><line class="reef-rows-rule" x1="0" y1="{y:.1}" x2="{w:.1}" y2="{y:.1}"/>"#,
        y = rows.rule,
    );
    // each row, its name and its value apart, either left out where it is empty
    for line in &rows.lines {
        let _ = write!(
            s,
            r#"<text class="reef-row {class}" x="{PAD_X:.1}" y="{y:.1}"><title>{whole}</title>"#,
            class = esc(&line.class),
            y = line.y,
            whole = esc(&line.whole),
        );
        if !line.name.is_empty() {
            let _ = write!(
                s,
                r#"<tspan class="reef-row-name">{}</tspan>"#,
                esc(&line.name)
            );
        }
        if !line.value.is_empty() {
            let _ = write!(
                s,
                r#"<tspan class="reef-row-value">{}</tspan>"#,
                esc(&line.value)
            );
        }
        s.push_str("</text>");
    }
    s.push_str("</g>");
    s
}

// What follows sizes and draws a box's code inlined, and says where its arrows leave and enter
// it (C209). It sits after everything reef-view draws with, since moving that code changes
// reef.js.

/// The most characters of a line of code a box draws, as many as rustfmt writes on one; a
/// longer line is cut, ending in `…`
pub const CODE_MAX_CHARS: usize = 100;

/// The room between a line's number and its code
const CODE_NUMBER_GAP: f64 = 8.0;

/// A line of a box's code as drawn, cut to fit (C209)
#[derive(Debug, Clone, PartialEq)]
pub struct CodeLine {
    /// The number its file gives it
    pub number: u32,
    /// Its runs: the class a run is coloured by, and its text
    pub runs: Vec<(String, String)>,
    /// Its baseline, from its box's top
    pub y: f64,
}

/// A box's code as drawn: the rule over it, where its numbers end and its lines start, and each
/// line, or none (C209)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoxCode {
    /// Where the rule over the code is, from the box's top
    pub rule: f64,
    /// Where each line's number ends, from the box's left
    pub numbers: f64,
    /// Where each line's code starts, from the box's left
    pub text: f64,
    /// Which of its lines declares it, from 0
    pub head: usize,
    /// Each line, in order
    pub lines: Vec<CodeLine>,
}

impl BoxCode {
    /// Whether the box draws no code
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// How far below its box's top the middle of a line of its file is, or none for a line
    /// it doesn't draw
    ///
    /// # Arguments
    ///
    /// * `number` - The number its file gives the line
    pub fn port(&self, number: u32) -> Option<f64> {
        self.lines
            .iter()
            .find(|line| line.number == number)
            .map(|line| line.y - ROW_BASE + ROW_H / 2.0)
    }

    /// How far below its box's top the middle of the line declaring it is, where an arrow into
    /// it enters, or none for a box with no code
    pub fn head_port(&self) -> Option<f64> {
        let line = self.lines.get(self.head)?;
        self.port(line.number)
    }
}

/// What a view with code inlined draws beside its scene: each box's code, and the line of its
/// box's code each arrow leaves from, with how many calls it stands for, by the arrow's index
/// (C209)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inlined {
    /// Each visible item's code, none for a box that draws none
    pub code: Vec<BoxCode>,
    /// For each arrow, the number of the line it leaves from and the calls on it, or none for
    /// an arrow that leaves its box as a whole
    pub lines: Vec<Option<(u32, usize)>>,
}

/// A line's runs cut to [`CODE_MAX_CHARS`] characters, its last kept run ending in `…`, or as
/// they are where they fit
///
/// # Arguments
///
/// * `runs` - The line's runs
fn code_cut(runs: &[(String, String)]) -> Vec<(String, String)> {
    // as they are where they fit
    let chars: usize = runs.iter().map(|(_, text)| row_chars(text)).sum();
    if chars <= CODE_MAX_CHARS {
        return runs.to_vec();
    }
    // else the runs that fit before the `…`, the last of them cut
    let mut room = CODE_MAX_CHARS - 1;
    let mut kept = Vec::new();
    for (class, text) in runs {
        let count = row_chars(text);
        if count >= room {
            kept.push((class.clone(), cut(text, room)));
            break;
        }
        room -= count;
        kept.push((class.clone(), text.clone()));
    }
    kept
}

/// The code each box draws inlined under its pills, each line numbered as its file numbers it
/// and cut to [`CODE_MAX_CHARS`], each box made room for: widened to its numbers and its widest
/// line, and made taller for a rule and its lines (C209)
///
/// Only a box drawn as itself draws code; an open group's frame and a collapsed group draw
/// none, and a box whose graph gives it none keeps its size.
///
/// # Arguments
///
/// * `g` - The graph, which gives each box its code
/// * `vis` - What the view shows of it
/// * `sizes` - Each item's size, made room for its code
pub fn code_sized<G: Boxes + ?Sized>(g: &G, vis: &Visible, sizes: &mut [BoxSize]) -> Vec<BoxCode> {
    vis.items
        .iter()
        .zip(sizes.iter_mut())
        .map(|(it, size)| {
            // an open group's frame and a collapsed group draw no code
            if it.open || it.collapsed {
                return BoxCode::default();
            }
            let Some(code) = g.code(it.node).filter(|code| !code.lines.is_empty()) else {
                return BoxCode::default();
            };
            // its lines cut to fit, and its numbers as wide as its last one
            let runs: Vec<Vec<(String, String)>> =
                code.lines.iter().map(|line| code_cut(line)).collect();
            let last = code.first + runs.len() as u32 - 1;
            let numbers = PAD_X + last.to_string().len() as f64 * ROW_CHAR_W;
            let text = numbers + CODE_NUMBER_GAP;
            // the box widened to its widest line
            let widest = runs
                .iter()
                .map(|line| line.iter().map(|(_, text)| row_chars(text)).sum::<usize>())
                .max()
                .unwrap_or(0);
            size.w = size.w.max(text + widest as f64 * ROW_CHAR_W + PAD_X).ceil();
            // the rule under what the box drew before, then each line under it
            let rule = size.h - PAD_Y + ROW_RULE_GAP;
            let top = rule + ROW_TOP;
            let lines: Vec<CodeLine> = runs
                .into_iter()
                .enumerate()
                .map(|(n, runs)| CodeLine {
                    number: code.first + n as u32,
                    runs,
                    y: top + n as f64 * ROW_H + ROW_BASE,
                })
                .collect();
            // and the box made taller for them
            size.h = (top + lines.len() as f64 * ROW_H + ROW_FOOT).ceil();
            let head = (code.head as usize).min(lines.len() - 1);
            BoxCode {
                rule,
                numbers,
                text,
                head,
                lines,
            }
        })
        .collect()
}

/// A box's code as SVG, inside its box's own translated group: the rule across it, then each
/// line's number and its runs, as the app's canvas draws them (C209)
///
/// # Arguments
///
/// * `code` - The box's code
/// * `w` - The box's width
pub fn code_svg(code: &BoxCode, w: f64) -> String {
    // a box with no code draws none
    if code.is_empty() {
        return String::new();
    }
    let mut s = String::with_capacity(code.lines.len() * 240 + 120);
    // the rule across the box
    let _ = write!(
        s,
        r#"<g class="reef-code"><line class="reef-rows-rule" x1="0" y1="{y:.1}" x2="{w:.1}" y2="{y:.1}"/>"#,
        y = code.rule,
    );
    // each line's number, then its runs
    for line in &code.lines {
        let _ = write!(
            s,
            r#"<text class="reef-code-no" x="{x:.1}" y="{y:.1}">{n}</text><text class="reef-code-line" data-line="{n}" x="{t:.1}" y="{y:.1}">"#,
            x = code.numbers,
            t = code.text,
            y = line.y,
            n = line.number,
        );
        for (class, text) in &line.runs {
            let _ = write!(s, r#"<tspan class="{}">{}</tspan>"#, esc(class), esc(text));
        }
        s.push_str("</text>");
    }
    s.push_str("</g>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use reef_model::{Kind, Node, Shape};
    use std::collections::HashSet;

    fn measure(s: &str) -> f64 {
        s.chars().count() as f64 * 7.0
    }

    /// Each visible item's size in a view of a plan, its pills those a filter shows
    ///
    /// # Arguments
    ///
    /// * `g` - The plan
    /// * `vis` - What the view shows of it
    /// * `filter` - Which kinds of acceptance criteria the pills count
    fn plan_sizes(g: &Graph, vis: &Visible, filter: &Filter) -> Vec<BoxSize> {
        sizes(g, vis, &|i, deep| accept::box_pills(g, i, filter, deep), &measure)
    }

    #[test]
    fn wraps() {
        let lines = wrap("one two three four five six", 70.0, &measure);
        assert_eq!(lines, vec!["one two", "three four", "five six"]);
        assert_eq!(wrap("", 70.0, &measure), vec![""]);
    }

    #[test]
    fn draws() {
        let mk = |id: &str, parent: Option<&str>, needs: &[&str]| Node {
            id: id.into(),
            title: format!("<{id}>"),
            parent: parent.map(Into::into),
            needs: needs.iter().map(|s| s.to_string()).collect(),
            ..Node::default()
        };
        let (g, _) = Graph::build(vec![mk("a", None, &[]), mk("g", None, &["a"]), mk("x", Some("g"), &[])]);
        let vis = g.visible(None, false, &HashSet::new());
        let sz = plan_sizes(&g, &vis, &Filter::default());
        let input = reef_layout::Input {
            dir: Dir::TB,
            nodes: vis.items.iter().zip(&sz).map(|(it, s)| reef_layout::LNode { parent: it.parent, w: s.w, h: s.h, container: it.open }).collect(),
            edges: vis.edges.iter().map(|e| reef_layout::LEdge { from: e.from, to: e.to }).collect(),
            spacing: Default::default(),
        };
        let out = reef_layout::layout(&input);
        let svg = diagram(&g, &vis, &out, &sz, Dir::TB, "u", None);
        assert!(svg.contains("&lt;a&gt;"), "escaped");
        assert!(svg.contains("collapsed"));
        assert!(svg.contains("reef-edge needs"));
        let sb = sidebar(&g, g.index_of("g").unwrap(), Some(false), &Filter::default());
        assert!(sb.contains("Members"));
        assert!(sb.contains("data-goto=\"x\""));
    }

    #[test]
    fn sidebar_says_why_and_what() {
        // a node whose why was taken from a doc and whose what and details were written
        let a = Node {
            id: "a".into(),
            title: "a".into(),
            why: "<p>Slow.</p>".into(),
            why_from: Some("Context".into()),
            what: "<p>Fast.</p>".into(),
            details: "<p>More.</p>".into(),
            ..Node::default()
        };
        let b = Node { id: "b".into(), title: "b".into(), ..Node::default() };
        let (g, _) = Graph::build(vec![a, b]);
        let sb = sidebar(&g, g.index_of("a").unwrap(), None, &Filter::default());
        // each part is labelled, in order, and only the taken one says where it came from
        let ww = r#"<dl class="reef-ww"><dt>Why <span class="reef-note">from <em>Context</em></span></dt><dd><p>Slow.</p></dd><dt>What</dt><dd><p>Fast.</p></dd></dl>"#;
        assert!(sb.contains(ww), "{sb}");
        // the longer explanation follows them
        assert!(sb.contains(&format!(r#"{ww}<div class="reef-desc"><p>More.</p></div>"#)), "{sb}");
        // a node with none of them has no Description section
        assert!(!sidebar(&g, g.index_of("b").unwrap(), None, &Filter::default()).contains("Description"));
    }

    #[test]
    fn boxes_show_acceptance_pills() {
        use reef_model::Criterion;
        let crit = |kind| Criterion { kind, text: "t".into(), ..Criterion::default() };
        let a = Node { id: "a".into(), title: "a".into(), acceptance: vec![crit(Kind::Unit), crit(Kind::Unit), crit(Kind::Feature)], ..Node::default() };
        let b = Node { id: "b".into(), title: "b".into(), ..Node::default() };
        let (g, _) = Graph::build(vec![a, b]);
        let vis = g.visible(None, false, &HashSet::new());
        let all = plan_sizes(&g, &vis, &Filter::default());
        let (ia, ib) = (vis.shown_as[0].unwrap(), vis.shown_as[1].unwrap());
        let pills: Vec<(&str, &str)> = all[ia].pills.iter().map(|p| (p.0.class.as_str(), p.0.text.as_str())).collect();
        assert_eq!(pills, vec![("reef-acc-pill k-unit", "U 0/2"), ("reef-acc-pill k-feature", "F 0/1")]);
        assert!(all[ia].h > all[ib].h, "the pills take a row");
        let some = plan_sizes(&g, &vis, &Filter::default().toggled(Kind::Unit).toggled(Kind::Feature));
        assert!(some[ia].pills.is_empty());
        assert_eq!(some[ia].h, some[ib].h, "a box with nothing shown has no pill row");
        let input = reef_layout::Input {
            dir: Dir::TB,
            nodes: vis.items.iter().zip(&all).map(|(it, s)| reef_layout::LNode { parent: it.parent, w: s.w, h: s.h, container: it.open }).collect(),
            edges: vec![],
            spacing: Default::default(),
        };
        let out = reef_layout::layout(&input);
        let svg = diagram(&g, &vis, &out, &all, Dir::TB, "u", None);
        assert!(svg.contains(r#"class="reef-acc-pill k-unit""#), "{svg}");
        assert!(svg.contains("<title>unit tests: 0 of 2 met</title>"), "{svg}");
        assert!(svg.contains(">U 0/2<"), "{svg}");
    }

    /// A numbered kind draws its name and its number, an unnumbered kind its name alone and a
    /// generic node no badge, on its box, its open group's frame and its sidebar, the box sized
    /// to hold it (C146)
    #[test]
    fn a_kind_draws_as_a_badge() {
        use reef_model::Numbered;
        // a node of each sort of kind, and a group whose kind is drawn in its frame when open
        let mk = |id: &str, parent: Option<&str>, kind: NodeKind| Node {
            id: id.into(),
            title: format!("{id} work"),
            parent: parent.map(Into::into),
            kind,
            ..Node::default()
        };
        let numbered = |number| Numbered { number: Some(number), name: None };
        let nodes = vec![
            mk("f", None, NodeKind::Feature(numbered(146))),
            mk("r", None, NodeKind::Refactor),
            mk("n", None, NodeKind::Generic),
            mk("m", None, NodeKind::Milestone(numbered(17))),
            mk("x", Some("m"), NodeKind::Generic),
        ];
        let (g, problems) = Graph::build(nodes);
        assert!(problems.is_empty(), "{problems:?}");
        // laid out with the group collapsed, then open
        let draw = |open: &HashSet<usize>| {
            let vis = g.visible(None, false, open);
            let sz = plan_sizes(&g, &vis, &Filter::default());
            let input = reef_layout::Input {
                dir: Dir::TB,
                nodes: vis.items.iter().zip(&sz).map(|(it, s)| reef_layout::LNode { parent: it.parent, w: s.w, h: s.h, container: it.open }).collect(),
                edges: vec![],
                spacing: Default::default(),
            };
            let out = reef_layout::layout(&input);
            let svg = diagram(&g, &vis, &out, &sz, Dir::TB, "u", None);
            (vis, sz, svg)
        };
        let (vis, sz, svg) = draw(&HashSet::new());
        let at = |id: &str| vis.shown_as[g.index_of(id).unwrap()].unwrap();
        // a numbered kind's badge has both halves, and its box is wider and taller than a
        // generic node's with as long a title
        let feature = sz[at("f")].kind.as_ref().expect("a feature's badge");
        assert_eq!((feature.key, feature.label, feature.number), ("feature", "Feature", Some(146)));
        assert!(feature.label_w > 0.0 && feature.number_w > 0.0, "{feature:?}");
        assert!(sz[at("f")].h > sz[at("n")].h, "the badge takes a row");
        assert!(sz[at("f")].w >= feature.width() + 2.0 * PAD_X, "the box holds the badge");
        // an unnumbered kind's is its name alone, and a generic node has none and no pill row
        let refactor = sz[at("r")].kind.as_ref().expect("a refactor's badge");
        assert_eq!((refactor.number, refactor.number_w), (None, 0.0));
        assert!(sz[at("n")].kind.is_none());
        assert_eq!(sz[at("n")].h, (LINE_H + 2.0 * PAD_Y).ceil(), "no pill row");
        // the boxes draw them: a feature's name and number, a refactor's name alone
        assert!(svg.contains(r#"<g class="reef-kind kind-feature"><title>Feature 146</title>"#), "{svg}");
        assert!(svg.contains(r#"text-anchor="middle">Feature</text><text class="reef-kind-num""#), "{svg}");
        assert!(svg.contains(">146</text>"), "{svg}");
        assert!(svg.contains(r#"<g class="reef-kind kind-refactor"><title>Refactor</title>"#), "{svg}");
        assert_eq!(svg.matches("reef-kind-num").count(), 2, "the feature's and the collapsed milestone's: {svg}");
        assert_eq!(svg.matches(r#"<g class="reef-kind "#).count(), 3, "no badge on a generic node: {svg}");
        // an open group draws its badge in its head, its title placed past it, and is wider for it
        let (open_vis, open_sz, open_svg) = draw(&HashSet::from([g.index_of("m").unwrap()]));
        let im = open_vis.shown_as[g.index_of("m").unwrap()].unwrap();
        assert!(open_vis.items[im].open);
        let milestone = open_sz[im].kind.as_ref().expect("a milestone's badge");
        let title_x = open_svg.split(r#"<tspan class="reef-chev">▾</tspan><tspan x=""#).nth(1).expect("the title placed past the badge");
        assert!(title_x.contains(r#"">m work</tspan></text><g class="reef-kind kind-milestone">"#), "{open_svg}");
        let plain = measure("m work") + measure("▾  ") + measure(" 000/000") + 2.0 * PAD_X + 16.0;
        assert_eq!(open_sz[im].w, measure("m work") + CHEV_W + milestone.width() + KIND_GAP + measure(" 000/000") + 2.0 * PAD_X + 16.0);
        assert!(open_sz[im].w > plain, "the frame is wider for its badge");
        // the sidebar draws the badge before the id, and none for a generic node
        let sb = sidebar(&g, g.index_of("f").unwrap(), None, &Filter::default());
        let badge = r#"<span class="reef-kind kind-feature" title="Feature 146"><span class="reef-kind-label">Feature</span><span class="reef-kind-num">146</span></span><code class="reef-id">f</code>"#;
        assert!(sb.contains(badge), "{sb}");
        let sb = sidebar(&g, g.index_of("r").unwrap(), None, &Filter::default());
        assert!(sb.contains(r#"<span class="reef-kind kind-refactor" title="Refactor"><span class="reef-kind-label">Refactor</span></span>"#), "{sb}");
        assert!(!sidebar(&g, g.index_of("n").unwrap(), None, &Filter::default()).contains("reef-kind"));
    }

    /// Each box and open group's frame names its kind as a class, generic too, and each arrow
    /// its two ends' kinds, so a kind is muted by the view root's class alone (C147)
    #[test]
    fn boxes_and_arrows_name_their_kinds() {
        use reef_model::Numbered;
        // a feature an issue needs, a generic node that needs the issue, and an open milestone
        let mk = |id: &str, parent: Option<&str>, needs: &[&str], kind: NodeKind| Node {
            id: id.into(),
            title: id.into(),
            parent: parent.map(Into::into),
            needs: needs.iter().map(|s| s.to_string()).collect(),
            kind,
            ..Node::default()
        };
        let numbered = |number| Numbered { number: Some(number), name: None };
        let (g, problems) = Graph::build(vec![
            mk("f", None, &[], NodeKind::Feature(numbered(1))),
            mk("i", None, &["f"], NodeKind::Issue(numbered(2))),
            mk("n", None, &["i"], NodeKind::Generic),
            mk("m", None, &["f"], NodeKind::Milestone(numbered(3))),
            mk("x", Some("m"), &[], NodeKind::Refactor),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        // drawn with the milestone open
        let vis = g.visible(None, false, &HashSet::from([g.index_of("m").unwrap()]));
        let sz = plan_sizes(&g, &vis, &Filter::default());
        let input = reef_layout::Input {
            dir: Dir::TB,
            nodes: vis.items.iter().zip(&sz).map(|(it, s)| reef_layout::LNode { parent: it.parent, w: s.w, h: s.h, container: it.open }).collect(),
            edges: vis.edges.iter().map(|e| reef_layout::LEdge { from: e.from, to: e.to }).collect(),
            spacing: Default::default(),
        };
        let out = reef_layout::layout(&input);
        let svg = diagram(&g, &vis, &out, &sz, Dir::TB, "u", None);
        // each box names its kind after its status, a generic one too
        for kind in ["feature", "issue", "generic", "refactor"] {
            let class = format!(r#" kind-{kind}" data-item="#);
            let boxed = svg.split(r#"<g class="reef-node s-"#).skip(1).any(|rest| rest.split_once('>').is_some_and(|(head, _)| head.contains(&class)));
            assert!(boxed, "{kind}: {svg}");
        }
        // the open milestone's frame names its kind
        assert!(svg.contains(r#"class="reef-group s-todo kind-milestone" data-item="#), "{svg}");
        // each arrow names its two ends' kinds
        assert!(svg.contains(r#"class="reef-edge needs kind-from-feature kind-to-issue""#), "{svg}");
        assert!(svg.contains(r#"class="reef-edge needs kind-from-issue kind-to-generic""#), "{svg}");
        assert!(svg.contains(r#"class="reef-edge needs kind-from-feature kind-to-milestone""#), "{svg}");
    }
}
