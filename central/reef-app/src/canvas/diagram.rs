//! The diagram: open groups' frames, then the arrows, then the boxes, as reef-draw's markup
//! draws them for reef-view
//!
//! Each box, group and toggle says it is under the pointer through [`Hits`], since its handlers
//! run before the SVG's own as the event bubbles. The SVG takes what they said, so it never
//! looks the target up in the DOM, and nothing stops the event on its way.
//!
//! A queued node's box, or its open group's frame, carries a badge with its spot in the plan's
//! queue at its top right (C138), and a node's box a live test run's bar along its foot (C105).
//! Beside the queue's badge, to its left, a box counts its open comment threads waiting on
//! Claude and Claude's questions waiting on the user (C158). Each badge is drawn as GitLab draws
//! a scoped label: its scope on a filled half and its value on a light one. They are the app's
//! own, read from what the plan's page shares, so a canvas outside it and reef-view draw none.
//!
//! A node's kind is drawn as reef-view draws it (C146): first in a box's pill row, and between
//! an open group's chevron and its title, through reef-draw's `KindBadge`, which `sizes()` made
//! room for, so both viewers place it alike.

use crate::queue::{QueueSpot, QueueSpots};
use crate::side::threads::{CommentCounts, ThreadCounts};
use crate::test_runs::{BoxRun, BoxRuns};
use dioxus::prelude::*;
use reef_draw::markup::{
    BoxCode, CHEV_W, HEADER_H, Inlined, KIND_GAP, KIND_HEAD_Y, KindBadge, LINE_H, PAD_X, PAD_Y,
    PILL_H, ROW_H,
};
use reef_draw::{BoxRows, Boxes, Scene};
use reef_layout::{Dir, svg_path};
use reef_model::EdgeKind;
use std::collections::HashSet;
use std::rc::Rc;

/// The gap between a box's pills
const PILL_GAP: f64 = 4.0;

/// How tall a live test run's bar is along a box's foot
const RUN_BAR_H: f64 = 3.0;

/// How far above a box's bottom edge its test run's bar starts, inside its padding
const RUN_BAR_FOOT: f64 = 5.0;

/// How tall a box's scoped badge is
const BADGE_H: f64 = 16.0;

/// How wide each character of a scoped badge's text is, at its 10px bold
const BADGE_CHAR_W: f64 = 6.6;

/// The room either side of each half's text in a scoped badge
const BADGE_PAD: f64 = 5.0;

/// How far apart a box's badges sit
const BADGE_GAP: f64 = 4.0;

/// How far past its box's right edge a box's row of badges runs
const BADGE_OVERHANG: f64 = 6.0;

/// How far a scoped badge's value half is inset in its filled border
const BADGE_INSET: f64 = 1.5;

/// The elements rsx can make, with an SVG `<title>`
///
/// dioxus-html's `title` is the document's, made in the HTML namespace, where a browser gives
/// it no tooltip. `svgtitle` is made as SVG's own.
#[allow(non_camel_case_types, non_upper_case_globals, dead_code)]
mod dioxus_elements {
    pub use dioxus::prelude::dioxus_elements::*;

    /// An SVG `<title>`: the tooltip of the element it is in
    pub mod svgtitle {
        /// Its tag
        pub const TAG_NAME: &str = "title";
        /// SVG's namespace
        pub const NAME_SPACE: Option<&str> = Some("http://www.w3.org/2000/svg");
    }

    /// Every element rsx can make, with the SVG title
    pub mod elements {
        pub use super::svgtitle;
        pub use dioxus::prelude::dioxus_elements::elements::*;
    }
}

/// What a value's graph marks on its drawing (C210): what the value becomes where each arrow
/// ends, and the lines of each box's code that read it, none at all for any other graph
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    /// Each arrow's label, by its place in `scene.vis.edges`, none where it has none
    pub labels: Vec<Option<String>>,
    /// The lines of each visible item's code that read the value, by its place in
    /// `scene.vis.items`, as its file numbers them
    pub lit: Vec<Vec<u32>>,
}

/// How far from where an arrow enters its box its label sits, back along its route (C210)
const LABEL_BACK: f64 = 26.0;

/// Where an arrow's label sits: back along its route from where it enters its box, so it names
/// what the value becomes there, and two arrows between the same boxes each way part, or none
/// for a route with no leg (C210)
///
/// # Arguments
///
/// * `route` - The arrow's route
/// * `dir` - Which way the arrows run, which shapes each leg's curve as `svg_path` draws it
fn label_at(route: &[reef_layout::Point], dir: Dir) -> Option<(f64, f64)> {
    let end = *route.last()?;
    // a point of one leg's curve, as `svg_path` draws it
    let on = |p: reef_layout::Point, q: reef_layout::Point, t: f64| {
        let (c1, c2) = match dir {
            Dir::TB => {
                let dy = (q.y - p.y) / 2.0;
                ((p.x, p.y + dy), (q.x, q.y - dy))
            }
            Dir::LR => {
                let dx = (q.x - p.x) / 2.0;
                ((p.x + dx, p.y), (q.x - dx, q.y))
            }
        };
        let u = 1.0 - t;
        let mix = |a: f64, b: f64, c: f64, d: f64| {
            u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
        };
        (mix(p.x, c1.0, c2.0, q.x), mix(p.y, c1.1, c2.1, q.y))
    };
    // back along each leg from the end, until a label's distance from it
    for leg in route.windows(2).rev() {
        for step in (0..=50).rev() {
            let (x, y) = on(leg[0], leg[1], f64::from(step) / 50.0);
            if (x - end.x).hypot(y - end.y) >= LABEL_BACK {
                return Some((x, y));
            }
        }
    }
    // a route shorter than that is labelled at its start
    route.first().map(|start| (start.x, start.y))
}

/// A graph laid out, such as a plan, with what it was laid out from
pub struct Drawing {
    /// The graph, whose boxes give their own label, kind and state (C193)
    pub graph: Rc<dyn Boxes>,
    /// What is visible, each box's size, and where each goes
    pub scene: Scene,
    /// The rows each visible item lists under its pills, in `scene.vis.items` order, such as a
    /// fn's params, or none at all, as a plan's boxes list none (C205)
    pub rows: Vec<BoxRows>,
    /// The code each visible item draws inlined and the line each arrow leaves from, or none
    /// at all, as a plan draws none (C209)
    pub inlined: Inlined,
    /// What a value's graph marks: each arrow's label and each box's lit lines, or none at all
    /// (C210)
    pub marks: Marks,
    /// Which way the arrows run
    pub dir: Dir,
    /// The group the view is of, if any
    pub root: Option<usize>,
    /// How long the layout took, in milliseconds
    pub ms: f64,
    /// How many layouts the view has done, this one included
    pub draws: u64,
}

impl std::fmt::Debug for Drawing {
    /// The layout and what it was laid out from, all but the graph
    ///
    /// # Arguments
    ///
    /// * `f` - Where it is written
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawing")
            .field("scene", &self.scene)
            .field("rows", &self.rows)
            .field("inlined", &self.inlined)
            .field("marks", &self.marks)
            .field("dir", &self.dir)
            .field("root", &self.root)
            .field("ms", &self.ms)
            .field("draws", &self.draws)
            .finish_non_exhaustive()
    }
}

/// A drawing, shared, and compared by identity, so a memo over it sees each new layout
#[derive(Debug, Clone)]
pub struct Shown(pub Rc<Drawing>);

impl PartialEq for Shown {
    /// The same layout, not an equal one
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What a press landed on
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    /// A group's header or a collapsed group's toggle, which opens or closes the group
    Toggle(usize),
    /// A box or a group's frame, which selects it
    Item(usize),
}

/// What the diagram's own handlers say is under the pointer, for the SVG's handlers to take
///
/// The innermost element says first, and the first to say wins, as `closest` would find it.
#[derive(Clone, Copy, PartialEq)]
pub struct Hits {
    /// What the last press landed on
    pub press: Signal<Option<Hit>>,
    /// The box the pointer last moved over
    pub over: Signal<Option<usize>>,
}

impl Hits {
    /// Takes what the last press landed on, leaving nothing for the next
    pub fn take_press(self) -> Option<Hit> {
        let mut press = self.press;
        press.take()
    }

    /// Takes the box the pointer last moved over, leaving nothing for the next
    pub fn take_over(self) -> Option<usize> {
        let mut over = self.over;
        over.take()
    }

    /// Says a press landed on something, unless something inside it said so first
    ///
    /// # Arguments
    ///
    /// * `hit` - What it landed on
    fn pressed(mut self, hit: Hit) {
        if self.press.peek().is_none() {
            self.press.set(Some(hit));
        }
    }

    /// Says the pointer moved over a box
    ///
    /// # Arguments
    ///
    /// * `item` - The box's item
    fn came_over(mut self, item: usize) {
        if self.over.peek().is_none() {
            self.over.set(Some(item));
        }
    }
}

/// Makes what the diagram's handlers say is under the pointer, as a component's hooks
pub fn use_hits() -> Hits {
    Hits {
        press: use_signal(|| None),
        over: use_signal(|| None),
    }
}

/// The diagram's contents: frames (outer first), arrows, then boxes
///
/// # Arguments
///
/// * `shown` - What is drawn, laid out
/// * `sel` - The selected node's item, if it is drawn
/// * `lit` - The items lit by the pointer's hover, if it is over a box
/// * `sifted` - The items the search's who and when filters light, if any are typed (C183)
/// * `uid` - The view's id, which names its arrowhead marker
/// * `hits` - Where its handlers say what the pointer is on
#[component]
pub fn Diagram(
    shown: Memo<Option<Shown>>,
    sel: Memo<Option<usize>>,
    lit: Memo<Option<HashSet<usize>>>,
    sifted: Memo<Option<HashSet<usize>>>,
    uid: String,
    hits: Hits,
) -> Element {
    // the plan's live test runs by node, its queued nodes' spots and its nodes' open threads,
    // which only a plan's page has
    let runs = try_use_context::<BoxRuns>();
    let queued = try_use_context::<QueueSpots>();
    let comments = try_use_context::<CommentCounts>();
    let Some(Shown(d)) = shown.read().clone() else {
        return rsx! {};
    };
    let runs = runs
        .map(|BoxRuns(runs)| runs.read().clone())
        .unwrap_or_default();
    let queued = queued
        .map(|QueueSpots(spots)| spots.read().clone())
        .unwrap_or_default();
    let comments = comments
        .map(|CommentCounts(counts)| counts.read().clone())
        .unwrap_or_default();
    // an item's badges: its spot in the queue, by its node's id, and its node's open threads,
    // a collapsed group's members' added so a thread inside it still shows
    let badges = |i: usize| -> Vec<Badge> {
        let item = &d.scene.vis.items[i];
        let spot = queued.get(d.graph.id(item.node)).copied();
        let of = |n: usize| comments.get(d.graph.id(n)).copied().unwrap_or_default();
        let mut counts = of(item.node);
        if item.collapsed {
            for member in d.graph.descendants(item.node) {
                counts.add(of(member));
            }
        }
        badge_row(spot, counts)
    };
    let sel = *sel.read();
    let lit = lit.read().clone().unwrap_or_default();
    let sifted = sifted.read().clone().unwrap_or_default();
    let (vis, out) = (&d.scene.vis, &d.scene.out);
    // outer frames first, so inner ones draw over them
    let depth = |mut i: usize| {
        let mut n = 0;
        while let Some(p) = vis.items[i].parent {
            n += 1;
            i = p;
        }
        n
    };
    let mut frames: Vec<usize> = (0..vis.items.len())
        .filter(|&i| vis.items[i].open)
        .collect();
    frames.sort_by_key(|&i| depth(i));
    // each with its badges: its spot in the queue if the group itself is queued, and its own
    // open threads
    let frames: Vec<(usize, Vec<Badge>)> = frames.into_iter().map(|i| (i, badges(i))).collect();
    // each box, with the live run on its node, which a collapsed group's own bar leaves out, and
    // its badges
    let boxes: Vec<(usize, Option<BoxRun>, Vec<Badge>)> = (0..vis.items.len())
        .filter(|&i| !vis.items[i].open)
        .map(|i| {
            let item = &vis.items[i];
            let run = match item.collapsed {
                true => None,
                false => runs.get(d.graph.id(item.node)).cloned(),
            };
            (i, run, badges(i))
        })
        .collect();
    // each arrow drawn, highlighted with the selection, lit with the hover, and kept bright by
    // the search's filters where they light both its ends
    let edges: Vec<(usize, bool, bool, bool)> = (0..vis.edges.len())
        .filter(|&k| out.edges[k].len() >= 2)
        .map(|k| {
            let e = &vis.edges[k];
            let hl = sel.is_some_and(|s| e.from == s || e.to == s);
            let lit = lit.contains(&e.from) && lit.contains(&e.to);
            (
                k,
                hl,
                lit,
                sifted.contains(&e.from) && sifted.contains(&e.to),
            )
        })
        .collect();
    // each arrow's label, back along its route from the box it enters, drawn over the boxes (C210)
    let labels: Vec<(usize, String, f64, f64)> = d
        .marks
        .labels
        .iter()
        .enumerate()
        .filter_map(|(k, label)| {
            let label = label.clone()?;
            let (x, y) = label_at(out.edges.get(k)?, d.dir)?;
            Some((k, label, x, y))
        })
        .collect();
    rsx! {
        for (i, badges) in frames {
            Frame {
                d: Shown(d.clone()),
                i,
                lit: lit.contains(&i),
                sifted: sifted.contains(&i),
                hits,
                badges,
            }
        }
        for (k, hl, lit, sifted) in edges {
            Arrow { d: Shown(d.clone()), k, hl, lit, sifted, uid: uid.clone() }
        }
        for (i, run, badges) in boxes {
            NodeBox {
                d: Shown(d.clone()),
                i,
                sel: sel == Some(i),
                lit: lit.contains(&i),
                sifted: sifted.contains(&i),
                hits,
                run,
                badges,
            }
        }
        for (k, label, x, y) in labels {
            text {
                class: "reef-edge-label",
                "data-edge": "{k}",
                x: "{x:.1}",
                y: "{y:.1}",
                text_anchor: "middle",
                dominant_baseline: "middle",
                {label}
            }
        }
    }
}

/// An open group's frame, header and count, and its badges: its spot in the queue if it is
/// queued whole, and its own open threads
///
/// # Arguments
///
/// * `d` - The drawing
/// * `i` - The group's item
/// * `lit` - Whether the pointer's hover lights it
/// * `sifted` - Whether the search's who and when filters light a node in it (C183)
/// * `hits` - Where it says it was pressed
/// * `badges` - Its badges, right to left along its head's top edge
#[component]
fn Frame(d: Shown, i: usize, lit: bool, sifted: bool, hits: Hits, badges: Vec<Badge>) -> Element {
    let (g, it, r) = (&d.0.graph, &d.0.scene.vis.items[i], d.0.scene.out.rects[i]);
    let (done, total) = g.count(it.node);
    let class = format!(
        "reef-group {} kind-{}{}{}{}",
        g.state(it.node),
        g.kind(it.node),
        if g.optional(it.node) { " optional" } else { "" },
        if lit { " lit" } else { "" },
        if sifted { " sifted" } else { "" }
    );
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    let (tx, ty, cx) = (r.x + PAD_X, r.y + 20.0, r.right() - PAD_X);
    let title = format!(" {}", g.label(it.node));
    // a kind's badge sits between the chevron and the title, which is placed past it (C146)
    let kind = d.0.scene.sizes[i].kind.clone();
    let (kind_x, kind_y) = (r.x + PAD_X + CHEV_W, r.y + KIND_HEAD_Y);
    let title_x = kind.as_ref().map(|badge| kind_x + badge.width() + KIND_GAP);
    let name = g.label(it.node).to_string();
    rsx! {
        g {
            class: "{class}",
            "data-item": "{i}",
            onpointerdown: move |_| hits.pressed(Hit::Item(i)),
            rect {
                class: "reef-frame",
                x: "{x:.1}",
                y: "{y:.1}",
                width: "{w:.1}",
                height: "{h:.1}",
                rx: "8",
            }
            g {
                class: "reef-head",
                "data-toggle": "{i}",
                onpointerdown: move |_| hits.pressed(Hit::Toggle(i)),
                rect {
                    class: "reef-head-hit",
                    x: "{x:.1}",
                    y: "{y:.1}",
                    width: "{w:.1}",
                    height: "{HEADER_H}",
                }
                text { class: "reef-group-title", x: "{tx:.1}", y: "{ty:.1}",
                    tspan { class: "reef-chev", "▾" }
                    if let Some(title_x) = title_x {
                        tspan { x: "{title_x:.1}", "{name}" }
                    } else {
                        "{title}"
                    }
                }
                if let Some(badge) = kind {
                    KindMark { x: kind_x, y: kind_y, badge }
                }
            }
            text {
                class: "reef-count",
                x: "{cx:.1}",
                y: "{ty:.1}",
                text_anchor: "end",
                "{done}/{total}"
            }
            // along the head's top edge from its right corner, outside the head, so a press
            // selects the group
            BadgeRow {
                right: r.right() + BADGE_OVERHANG,
                y: r.y,
                room: w + BADGE_OVERHANG,
                badges,
            }
        }
    }
}

/// One of a box's badges, as GitLab draws a scoped label: what it badges and what it says
#[derive(Debug, Clone, PartialEq)]
struct Badge {
    /// Its scope, which its class and `data-badge` name too: `queue`, `comments` or `questions`
    scope: &'static str,
    /// The class its colour is picked by within its scope
    state: &'static str,
    /// What it says on its light half
    value: String,
    /// Its tooltip
    title: String,
    /// Whether it is drawn compact, its value alone on its scope's colour, for a row too wide
    /// for its box
    compact: bool,
}

impl Badge {
    /// How wide its scope's half is, none while it is compact
    fn scope_w(&self) -> f64 {
        match self.compact {
            true => 0.0,
            false => half_width(self.scope),
        }
    }

    /// How wide it is, both halves
    fn width(&self) -> f64 {
        self.scope_w() + half_width(&self.value)
    }
}

/// How wide a row of badges is, the gaps between them included
///
/// # Arguments
///
/// * `badges` - The badges
fn row_width(badges: &[Badge]) -> f64 {
    let gaps = badges.len().saturating_sub(1) as f64 * BADGE_GAP;
    badges.iter().map(Badge::width).sum::<f64>() + gaps
}

/// A row of badges made to fit its box: if it is wider than the room it has, each comment
/// badge is drawn compact, its count alone on its scope's colour, and the queue's keeps both
/// halves (C158)
///
/// # Arguments
///
/// * `badges` - The badges, right to left
/// * `room` - How wide the row may be, from its right end to its box's left edge
fn fitted(mut badges: Vec<Badge>, room: f64) -> Vec<Badge> {
    // a row that fits is drawn whole
    if row_width(&badges) <= room {
        return badges;
    }
    // otherwise the comment badges give up their scope's half
    for badge in badges.iter_mut().filter(|badge| badge.scope != "queue") {
        badge.compact = true;
    }
    badges
}

/// How wide one half of a scoped badge is, for the text it holds
///
/// # Arguments
///
/// * `text` - The half's text
fn half_width(text: &str) -> f64 {
    text.chars().count() as f64 * BADGE_CHAR_W + 2.0 * BADGE_PAD
}

/// A box's badges, right to left: its spot in the queue, then its comment threads waiting on
/// Claude, then those waiting on the user, each only if it has any (C158)
///
/// # Arguments
///
/// * `spot` - Its spot in the plan's queue, if it is queued
/// * `counts` - Its open threads, counted by who they wait on
fn badge_row(spot: Option<QueueSpot>, counts: ThreadCounts) -> Vec<Badge> {
    let mut row = Vec::with_capacity(3);
    // the queue's badge is rightmost, on the corner
    if let Some(spot) = spot {
        row.push(Badge {
            scope: "queue",
            state: spot.state(),
            value: spot.value(),
            title: spot.title(),
            compact: false,
        });
    }
    // then the threads waiting on Claude
    if counts.comments > 0 {
        let title = match counts.comments {
            1 => "1 comment thread waits on Claude".to_string(),
            n => format!("{n} comment threads wait on Claude"),
        };
        row.push(Badge {
            scope: "comments",
            state: "count",
            value: counts.comments.to_string(),
            title,
            compact: false,
        });
    }
    // then Claude's questions, waiting on the user
    if counts.questions > 0 {
        let title = match counts.questions {
            1 => "1 thread waits on your answer to Claude".to_string(),
            n => format!("{n} threads wait on your answer to Claude"),
        };
        row.push(Badge {
            scope: "questions",
            state: "count",
            value: counts.questions.to_string(),
            title,
            compact: false,
        });
    }
    row
}

/// A box's badges in a row along its top edge, right to left from a corner, its comment badges
/// compact if the row is too wide for its box (C158)
///
/// It is drawn inside its box, so a press on a badge lands on the box.
///
/// # Arguments
///
/// * `right` - Where the row's right end is
/// * `y` - The edge the row is centred on
/// * `room` - How wide the row may be, from its right end to its box's left edge
/// * `badges` - The badges, right to left
#[component]
fn BadgeRow(right: f64, y: f64, room: f64, badges: Vec<Badge>) -> Element {
    // made to fit its box, so it never reaches a neighbour's
    let badges = fitted(badges, room);
    // each badge's right end, the next one left of the last with a gap between
    let mut placed = Vec::with_capacity(badges.len());
    let mut x = right;
    for badge in badges {
        let w = badge.width();
        placed.push((x, badge));
        x -= w + BADGE_GAP;
    }
    rsx! {
        for (right, badge) in placed {
            ScopedBadge { right, y, badge }
        }
    }
}

/// One badge, as GitLab draws a scoped label: its scope white on a filled half, and its value
/// on a light half inside the same filled border, or compact, its value alone on its scope's
/// colour (C158)
///
/// # Arguments
///
/// * `right` - Where its right end is
/// * `y` - The edge it is centred on
/// * `badge` - What it badges and says
#[component]
fn ScopedBadge(right: f64, y: f64, badge: Badge) -> Element {
    // the whole pill, from its left end to its right
    let (w, scope_w) = (badge.width(), badge.scope_w());
    let (left, top) = (right - w, y - BADGE_H / 2.0);
    // the light half, inset in the border, its left edge straight and its right end round
    let (vx, vtop, vbottom) = (
        left + scope_w,
        top + BADGE_INSET,
        top + BADGE_H - BADGE_INSET,
    );
    let r = (BADGE_H - 2.0 * BADGE_INSET) / 2.0;
    let arc_x = right - BADGE_INSET - r;
    let half = format!(
        "M{vx:.1},{vtop:.1} H{arc_x:.1} A{r:.1},{r:.1} 0 0 1 {arc_x:.1},{vbottom:.1} H{vx:.1} Z"
    );
    // each half's text centred in it, on the edge's line, a compact badge's value in the whole
    let value_x = match badge.compact {
        true => left + w / 2.0,
        false => (vx + right - BADGE_INSET) / 2.0,
    };
    let (scope_x, ty) = (left + scope_w / 2.0, y + 3.5);
    let compact = if badge.compact { " compact" } else { "" };
    rsx! {
        g {
            class: "reef-scoped k-{badge.scope} s-{badge.state}{compact}",
            "data-badge": "{badge.scope}",
            "data-value": "{badge.value}",
            svgtitle { "{badge.title}" }
            rect {
                class: "reef-scoped-key",
                x: "{left:.1}",
                y: "{top:.1}",
                width: "{w:.1}",
                height: "{BADGE_H}",
                rx: "{BADGE_H / 2.0}",
            }
            // a compact badge has no light half and no scope
            if !badge.compact {
                path { class: "reef-scoped-half", d: half }
                text {
                    class: "reef-scoped-scope",
                    x: "{scope_x:.1}",
                    y: "{ty:.1}",
                    text_anchor: "middle",
                    "{badge.scope}"
                }
            }
            text {
                class: "reef-scoped-value",
                x: "{value_x:.1}",
                y: "{ty:.1}",
                text_anchor: "middle",
                "{badge.value}"
            }
        }
    }
}

/// A node's kind as a badge, its name filled in its colour beside its number on the colour's
/// tint, drawn as reef-draw's `KindBadge::svg` draws it for reef-view (C146)
///
/// # Arguments
///
/// * `x` - Its left edge
/// * `y` - Its top edge
/// * `badge` - The kind it badges, measured
#[component]
fn KindMark(x: f64, y: f64, badge: KindBadge) -> Element {
    // the whole pill, round at both ends
    let (w, rx) = (badge.width(), PILL_H / 2.0);
    // each half's text centred in it, on the pills' baseline
    let (label_x, number_x, ty) = (badge.label_x(x), badge.number_x(x), badge.text_y(y));
    // a numbered kind's tinted half, under its number
    let half = badge.half_path(x, y);
    let (class, title, label) = (
        format!("reef-kind kind-{}", badge.key),
        badge.title(),
        badge.label,
    );
    rsx! {
        g { class: "{class}",
            svgtitle { "{title}" }
            rect {
                class: "reef-kind-key",
                x: "{x:.1}",
                y: "{y:.1}",
                width: "{w:.1}",
                height: "{PILL_H}",
                rx: "{rx}",
            }
            if badge.number.is_some() {
                path { class: "reef-kind-tint", d: half }
            }
            text {
                class: "reef-kind-label",
                x: "{label_x:.1}",
                y: "{ty:.1}",
                text_anchor: "middle",
                "{label}"
            }
            if let Some(number) = badge.number {
                text {
                    class: "reef-kind-num",
                    x: "{number_x:.1}",
                    y: "{ty:.1}",
                    text_anchor: "middle",
                    "{number}"
                }
            }
        }
    }
}

/// An arrow, lit up with the selection or the pointer's hover
///
/// # Arguments
///
/// * `d` - The drawing
/// * `k` - The arrow's index among the visible ones
/// * `hl` - Whether it leads to or from the selected box
/// * `lit` - Whether the pointer's hover lights both its ends
/// * `sifted` - Whether the search's who and when filters light both its ends (C183)
/// * `uid` - The view's id, which names its arrowhead marker
#[component]
fn Arrow(d: Shown, k: usize, hl: bool, lit: bool, sifted: bool, uid: String) -> Element {
    let e = &d.0.scene.vis.edges[k];
    let path = svg_path(&d.0.scene.out.edges[k], d.0.dir);
    // the kinds of its two ends, which a muted kind fades it by (C147)
    let kind_of = |item: usize| d.0.graph.kind(d.0.scene.vis.items[item].node);
    let class = format!(
        "reef-edge {} kind-from-{} kind-to-{}{}{}{}",
        if e.kind == EdgeKind::Helps {
            "helps"
        } else {
            "needs"
        },
        kind_of(e.from),
        kind_of(e.to),
        if hl { " hl" } else { "" },
        if lit { " lit" } else { "" },
        if sifted { " sifted" } else { "" },
    );
    // several arrows drawn as one are thicker, and say how many
    let width = (e.count > 1).then(|| {
        format!(
            "stroke-width:{:.1}px",
            (1.4 + (e.count as f64).ln()).min(4.0)
        )
    });
    let (count, from, to) = (e.count, e.from, e.to);
    // the line of its box's code it leaves from, where it leaves from one (C209)
    let line =
        d.0.inlined
            .lines
            .get(k)
            .copied()
            .flatten()
            .map(|(number, _)| number.to_string());
    rsx! {
        path {
            class: "{class}",
            "data-edge": "{k}",
            "data-from": "{from}",
            "data-to": "{to}",
            "data-line": line,
            d: "{path}",
            marker_end: "url(#reef-arrow-{uid})",
            style: width,
            if count > 1 {
                svgtitle { "{count} arrows" }
            }
        }
    }
}

/// A pill on a box, such as a plan node's acceptance pill: its class, tooltip and text, and
/// where it sits
struct Pill {
    /// Its classes, by kind and whether every criterion is met
    class: String,
    /// Its tooltip
    title: String,
    /// Its text
    text: String,
    /// Its left edge
    x: f64,
    /// Its width
    w: f64,
    /// Its text's centre
    tx: f64,
}

/// A box: a node, or a collapsed group with its toggle and progress bar, as its graph gives it
///
/// # Arguments
///
/// * `d` - The drawing
/// * `i` - The box's item
/// * `sel` - Whether it is selected
/// * `lit` - Whether the pointer's hover lights it
/// * `sifted` - Whether the search's who and when filters light it, or a node in it (C183)
/// * `hits` - Where it says it was pressed or moved over
/// * `run` - The live test run on its node, drawn as a thin bar along its foot, if there is one
/// * `badges` - Its badges, its spot in the plan's queue and its open threads, drawn right to
///   left along its top edge from its top right corner
#[component]
fn NodeBox(
    d: Shown,
    i: usize,
    sel: bool,
    lit: bool,
    sifted: bool,
    hits: Hits,
    run: Option<BoxRun>,
    badges: Vec<Badge>,
) -> Element {
    let (g, it, r, sz) = (
        &d.0.graph,
        &d.0.scene.vis.items[i],
        d.0.scene.out.rects[i],
        &d.0.scene.sizes[i],
    );
    let mut class = format!("reef-node {} kind-{}", g.state(it.node), g.kind(it.node));
    for (on, name) in [
        (g.optional(it.node), " optional"),
        (it.collapsed, " collapsed"),
        (it.ghost, " ghost"),
        (sel, " sel"),
        (lit, " lit"),
        (sifted, " sifted"),
    ] {
        if on {
            class.push_str(name);
        }
    }
    let done = g.done(it.node);
    let text_x = if it.collapsed { PAD_X + 16.0 } else { PAD_X };
    // each line of the title, where it sits
    let lines: Vec<(f64, String)> = sz
        .lines
        .iter()
        .enumerate()
        .map(|(l, line)| (PAD_Y + 12.5 + l as f64 * LINE_H, line.clone()))
        .collect();
    // the kind's badge first in the row under the title, then the acceptance pills (C146)
    let py = PAD_Y + sz.lines.len() as f64 * LINE_H + 3.0;
    let kind = sz.kind.clone();
    let mut px = text_x;
    if let Some(badge) = &kind {
        px += badge.width() + KIND_GAP;
    }
    let mut pills = Vec::with_capacity(sz.pills.len());
    for (pill, pw) in &sz.pills {
        // each classed as its graph gives it, such as a plan's acceptance pill by its kind
        pills.push(Pill {
            class: pill.class.clone(),
            title: pill.title.clone(),
            text: pill.text.clone(),
            x: px,
            w: *pw,
            tx: px + pw / 2.0,
        });
        px += pw + PILL_GAP;
    }
    let (pty, x, y, w, h) = (py + 11.0, r.x, r.y, r.w, r.h);
    // the rows it lists under its pills, if any, as reef-draw's `rows_svg` draws them (C205)
    let rows = d.0.rows.get(i).filter(|rows| !rows.is_empty()).cloned();
    // and its code, inlined, if it draws any, as reef-draw's `code_svg` draws it (C209)
    let code =
        d.0.inlined
            .code
            .get(i)
            .filter(|code| !code.is_empty())
            .cloned();
    // and its lines reading a value followed, lit (C210)
    let lit_lines = d.0.marks.lit.get(i).cloned().unwrap_or_default();
    // a collapsed group's progress bar and count
    let collapsed = it.collapsed;
    let (pdone, ptotal) = g.count(it.node);
    let bar_y = r.h - PAD_Y - 6.0;
    let bar_w = r.w - 2.0 * PAD_X - 52.0;
    let frac = if ptotal == 0 {
        0.0
    } else {
        pdone as f64 / ptotal as f64
    };
    let (cy, fw, cx, cty) = (PAD_Y + 12.5, bar_w * frac, r.w - PAD_X, bar_y + 6.0);
    // a live test run's bar, inside the box's foot, so its size and the layout stay as they were
    let run = run.map(|run| {
        let class = match run.failed {
            0 => format!("reef-run s-{}", run.state.describe()),
            _ => format!("reef-run s-{} failing", run.state.describe()),
        };
        let run_w = (r.w - 2.0 * PAD_X).max(0.0);
        let filled = run_w * run.fraction();
        (class, run.title, run_w, filled, r.h - RUN_BAR_FOOT)
    });
    rsx! {
        g {
            class: "{class}",
            "data-item": "{i}",
            transform: "translate({x:.1},{y:.1})",
            onpointerdown: move |_| hits.pressed(Hit::Item(i)),
            onpointermove: move |_| hits.came_over(i),
            rect { class: "reef-box", width: "{w:.1}", height: "{h:.1}", rx: "6" }
            if done {
                text { class: "reef-tick", x: "-6", y: "6", "✓" }
            }
            text { class: "reef-label",
                for (y, line) in lines {
                    tspan { x: "{text_x:.1}", y: "{y:.1}", "{line}" }
                }
            }
            if let Some(badge) = kind {
                KindMark { x: text_x, y: py, badge }
            }
            for pill in pills {
                g { class: "{pill.class}",
                    svgtitle { "{pill.title}" }
                    rect {
                        x: "{pill.x:.1}",
                        y: "{py:.1}",
                        width: "{pill.w:.1}",
                        height: "{PILL_H}",
                        rx: "7.5",
                    }
                    text {
                        x: "{pill.tx:.1}",
                        y: "{pty:.1}",
                        text_anchor: "middle",
                        "{pill.text}"
                    }
                }
            }
            if let Some(rows) = rows {
                Rows { rows, w }
            }
            if let Some(code) = code {
                InlinedCode { code, w, lit: lit_lines }
            }
            if collapsed {
                g {
                    class: "reef-expand",
                    "data-toggle": "{i}",
                    onpointerdown: move |_| hits.pressed(Hit::Toggle(i)),
                    rect {
                        class: "reef-expand-hit",
                        x: "2",
                        y: "2",
                        width: "24",
                        height: "24",
                    }
                    text { class: "reef-chev", x: "{PAD_X}", y: "{cy:.1}", "▸" }
                }
                rect {
                    class: "reef-bar-bg",
                    x: "{PAD_X}",
                    y: "{bar_y:.1}",
                    width: "{bar_w:.1}",
                    height: "5",
                    rx: "2.5",
                }
                rect {
                    class: "reef-bar",
                    x: "{PAD_X}",
                    y: "{bar_y:.1}",
                    width: "{fw:.1}",
                    height: "5",
                    rx: "2.5",
                }
                text {
                    class: "reef-count",
                    x: "{cx:.1}",
                    y: "{cty:.1}",
                    text_anchor: "end",
                    "{pdone}/{ptotal}"
                }
            }
            if let Some((class, title, run_w, filled, run_y)) = run {
                g { class: "{class}",
                    svgtitle { "{title}" }
                    rect {
                        class: "reef-run-bg",
                        x: "{PAD_X}",
                        y: "{run_y:.1}",
                        width: "{run_w:.1}",
                        height: "{RUN_BAR_H}",
                        rx: "1.5",
                    }
                    rect {
                        class: "reef-run-bar",
                        x: "{PAD_X}",
                        y: "{run_y:.1}",
                        width: "{filled:.1}",
                        height: "{RUN_BAR_H}",
                        rx: "1.5",
                    }
                }
            }
            // last, so they draw over the box's edge
            BadgeRow {
                right: w + BADGE_OVERHANG,
                y: 0.0,
                room: w + BADGE_OVERHANG,
                badges,
            }
        }
    }
}

/// A box's rows under its pills: a rule across the box, then each row, its name and its value
/// apart, with its whole text as its tooltip, as reef-draw's `rows_svg` draws them (C205)
///
/// # Arguments
///
/// * `rows` - The box's rows
/// * `w` - The box's width
#[component]
fn Rows(rows: BoxRows, w: f64) -> Element {
    let rule = rows.rule;
    rsx! {
        g { class: "reef-rows",
            line {
                class: "reef-rows-rule",
                x1: "0",
                y1: "{rule:.1}",
                x2: "{w:.1}",
                y2: "{rule:.1}",
            }
            for line in rows.lines {
                text {
                    class: "reef-row {line.class}",
                    x: "{PAD_X:.1}",
                    y: "{line.y:.1}",
                    svgtitle { {line.whole} }
                    if !line.name.is_empty() {
                        tspan { class: "reef-row-name", {line.name} }
                    }
                    if !line.value.is_empty() {
                        tspan { class: "reef-row-value", {line.value} }
                    }
                }
            }
        }
    }
}

/// A box's code inlined under its pills: a rule across the box, then each line's number and
/// its runs, each coloured by its class, as reef-draw's `code_svg` draws them (C209)
///
/// # Arguments
///
/// * `code` - The box's code
/// * `w` - The box's width
/// * `lit` - The lines that read a value followed, as its file numbers them (C210)
#[component]
fn InlinedCode(code: BoxCode, w: f64, lit: Vec<u32>) -> Element {
    let (rule, numbers, text) = (code.rule, code.numbers, code.text);
    // each lit line's band, behind its text, a row high about its middle
    let bands: Vec<(u32, f64)> = lit
        .iter()
        .filter_map(|&number| Some((number, code.port(number)? - ROW_H / 2.0)))
        .collect();
    rsx! {
        g { class: "reef-code",
            line {
                class: "reef-rows-rule",
                x1: "0",
                y1: "{rule:.1}",
                x2: "{w:.1}",
                y2: "{rule:.1}",
            }
            for (number, top) in bands {
                rect {
                    class: "reef-code-lit",
                    "data-line": "{number}",
                    x: "1",
                    y: "{top:.1}",
                    width: "{w - 2.0:.1}",
                    height: "{ROW_H}",
                }
            }
            for line in code.lines {
                text {
                    class: "reef-code-no",
                    x: "{numbers:.1}",
                    y: "{line.y:.1}",
                    "{line.number}"
                }
                text {
                    class: if lit.contains(&line.number) { "reef-code-line lit" } else { "reef-code-line" },
                    "data-line": "{line.number}",
                    x: "{text:.1}",
                    y: "{line.y:.1}",
                    for (class, run) in line.runs {
                        tspan { class, {run} }
                    }
                }
            }
        }
    }
}
