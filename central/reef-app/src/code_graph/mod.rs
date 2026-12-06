//! The code graph (C194, C203): the code of a plan's branch drawn on the canvas as one graph whose
//! crates and modules open and close in place, with the edges between what is shown, and a
//! panel for the item clicked
//!
//! - **A fourth view of a plan's page.** **Code** sits in the bar beside Graph, Docs and
//!   Timeline, and comes after the timeline in the corner button's turn, so it moves to the
//!   sidebar as they do (C181).
//! - **Drawn as the plan is.** The graph's boxes give their own label, kind and badges
//!   ([`CodeBoxes`]), laid out by reef-draw's `Scene::of` and drawn by the canvas's own
//!   `Diagram`, with the plan's layout, camera and search.
//! - **Opened in place (C203).** Every crate is drawn, closed at first. A click on one opens it
//!   to its modules, and on a module to its items; a click on an open one's head closes it, and
//!   nothing else changes. Each open or close asks the service again, keeping the box clicked
//!   where it was on screen.
//! - **Arrows between what is shown.** The service draws each edge between the nearest shown
//!   boxes holding its ends and counts the edges each arrow stands for; the canvas adds up the
//!   counts of those its folded types draw as one.
//! - **Going to an item opens its way.** A test or an edge's other end in the panel, or a hit of
//!   **Find**, opens its crate and module, closing nothing, selects it and centres on it.
//! - **A selection lights its edges.** A selected item's arrows and the boxes at their ends are
//!   drawn full and the rest faded.
//! - **Signatures drawn (C205).** Each fn's box lists its params and its return type under its
//!   pills, laid out by reef-draw's `Scene::with_rows`, and a toggle hides them. An async, const
//!   or unsafe fn is marked by a pill in its box and in its panel's heading.
//! - **A fn's calls (C208).** A fn's panel's **Calls**, or a right-click on its box, draws every
//!   fn it reaches by its calls to a depth picked, each in its crate and module, the start at
//!   the top, and those past the cap folded into their modules, counted. A fn's `+N calls` pill,
//!   or a right-click on it, opens its calls in place, and a click on a folded box opens what it
//!   folds. The bar picks the depth, whether maybe calls are followed, and goes back to the
//!   whole graph as it was.
//! - **Code inlined (C209).** The bar's **Code** asks for each fn's source, which its box draws
//!   under its pills, highlighted and numbered as its file, in place of its signature, laid out
//!   by reef-draw's `Scene::with_code`. Each call's arrow leaves its box from the line of the
//!   call, and an arrow into a fn drawing its code enters at the line declaring it.
//! - **One state for both panes.** It is made once for a plan's page by [`use_code_view`], so
//!   what is open, the camera and the selection carry over as it moves between the main area
//!   and the sidebar, as the plan's graph does.
//! - **Kept per plan.** The browser keeps what is open, the camera, the item selected, whether
//!   signatures are hidden and whether code is inlined under `reef-app-code:{project}/{plan}`,
//!   so a reload shows them as they were.
//! - **Read on first showing.** Nothing is read until the view first shows.

mod board;
mod item;

use dioxus::prelude::*;
use reef_api::{
    CALLS_DEPTH_MAX, CALLS_FOLDED, CallsDrawn, CodeCalls, CodeFound, CodeGraph, CodeHit, CodeKind,
    CodeNode, CodeOpen, ItemKind, Signature,
};
use reef_draw::boxes::Code;
use reef_draw::markup::Inlined;
use reef_draw::{Boxes, Camera, Pill, Row, Scene};
use reef_layout::{Dir, Rect};
use reef_model::{EdgeKind, Shape, Visible};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::calls;
use crate::canvas::dom::{self, El, Measure};
use crate::canvas::{Drawing, Marks, Shown};
use crate::code::short;
use crate::panes::{Panes, SideHead};
use crate::search::Marked;
use crate::sign_in::CallFailed;
use board::CodeBoard;
use item::ItemPanel;
pub use item::{ItemBody, split_id};

/// The code graph as the canvas draws it: its boxes, their groups and the arrows into each
#[derive(Debug)]
pub struct CodeBoxes {
    /// The graph as the service answered it
    pub graph: CodeGraph,
    /// The boxes in no group
    roots: Vec<usize>,
    /// Each group's members
    children: Vec<Vec<usize>>,
    /// The boxes with a solid arrow into each, those that call it
    solid: Vec<Vec<usize>>,
    /// The boxes with a dashed arrow into each, those that only use or implement it
    dashed: Vec<Vec<usize>>,
    /// Each box's index, by its id
    ids: HashMap<String, usize>,
}

impl CodeBoxes {
    /// A graph's boxes, grouped and arrowed as the service answered them
    ///
    /// # Arguments
    ///
    /// * `graph` - The graph
    pub fn new(graph: CodeGraph) -> CodeBoxes {
        let len = graph.nodes.len();
        let mut boxes = CodeBoxes {
            roots: Vec::new(),
            children: vec![Vec::new(); len],
            solid: vec![Vec::new(); len],
            dashed: vec![Vec::new(); len],
            ids: HashMap::with_capacity(len),
            graph,
        };
        // each box under its group, or a root
        for (i, node) in boxes.graph.nodes.iter().enumerate() {
            boxes.ids.insert(node.id.clone(), i);
            match node.parent.filter(|&p| p < len) {
                Some(p) => boxes.children[p].push(i),
                None => boxes.roots.push(i),
            }
        }
        // and each arrow under the box it points to
        for arrow in &boxes.graph.arrows {
            if arrow.from >= len || arrow.to >= len {
                continue;
            }
            match arrow.calls {
                true => boxes.solid[arrow.to].push(arrow.from),
                false => boxes.dashed[arrow.to].push(arrow.from),
            }
        }
        boxes
    }

    /// One of its boxes
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    pub fn node(&self, i: usize) -> &CodeNode {
        &self.graph.nodes[i]
    }

    /// What a graph of a fn's calls was asked for and how much its walk reached, or none for
    /// the graph of crates and modules opened (C208)
    pub fn calls(&self) -> Option<&CallsDrawn> {
        self.graph.calls.as_ref()
    }

    /// Whether a box is a calls graph's folded box, counting the fns a module folds (C208)
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    pub fn is_folded(&self, i: usize) -> bool {
        self.node(i).id.starts_with(CALLS_FOLDED)
    }

    /// Whether a box is a fn a calls graph opened further, drawing every fn it calls (C208)
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    pub fn is_opened(&self, i: usize) -> bool {
        self.calls()
            .is_some_and(|calls| calls.asked.open.contains(&self.node(i).id))
    }

    /// What a box counts: the items it holds, the ties naming it and those flagged, its
    /// members' too where it is drawn collapsed
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    /// * `deep` - Whether its members count too
    fn counts(&self, i: usize, deep: bool) -> (u32, u32, u32) {
        let node = self.node(i);
        let (mut items, mut tied, mut flagged) = (node.items, node.tied, node.flagged);
        if deep {
            for member in self.descendants(i) {
                let it = self.node(member);
                items += it.items;
                tied += it.tied;
                flagged += it.flagged;
            }
        }
        (items, tied, flagged)
    }

    /// A box's pills: whether a fn is async, const or unsafe, how many items a crate or a
    /// module holds, how many ties name it and how many of those are flagged, and whether it is
    /// a test
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    /// * `deep` - Whether it is drawn collapsed, its members' counting too
    pub fn pills(&self, i: usize, deep: bool) -> Vec<Pill> {
        let (items, tied, flagged) = self.counts(i, deep);
        let mut pills = Vec::new();
        // a fn's async, const and unsafe first, as its signature was written (C205)
        if let Some(signature) = &self.node(i).signature {
            for (mark, title) in marks(signature) {
                pills.push(Pill {
                    class: format!("reef-code-pill k-{mark}"),
                    title: title.to_string(),
                    text: mark.to_string(),
                });
            }
        }
        // a calls graph's crate or module counts the fns it folds, its folded box saying so
        // itself, and a fn the calls it doesn't draw, which a click opens (C208)
        let node = self.node(i);
        if self.calls().is_some() {
            if node.kind.opens() && node.folded > 0 && !self.is_folded(i) {
                pills.push(Pill {
                    class: "reef-code-pill k-folded".to_string(),
                    title: format!(
                        "{} it reached that it holds aren't drawn: click to draw them",
                        plural(node.folded, "fn the walk", "fns the walk")
                    ),
                    text: format!("{} folded", node.folded),
                });
            }
            if node.more > 0 {
                pills.push(Pill {
                    class: "reef-code-pill k-calls".to_string(),
                    title: format!(
                        "It calls {} not drawn: click to draw them here, or right-click its box",
                        plural(node.more, "fn", "fns")
                    ),
                    text: format!("+{} calls", node.more),
                });
            }
        } else if node.kind.opens() {
            pills.push(Pill {
                class: "reef-code-pill k-items".to_string(),
                title: plural(items, "item", "items"),
                text: plural(items, "item", "items"),
            });
        }
        if tied > 0 {
            pills.push(Pill {
                class: "reef-code-pill k-tied".to_string(),
                title: format!(
                    "{} tie it",
                    plural(tied, "section or note", "sections or notes")
                ),
                text: format!("ties {tied}"),
            });
        }
        if flagged > 0 {
            pills.push(Pill {
                class: "reef-code-pill k-flagged".to_string(),
                title: format!(
                    "{} changed since it was stamped",
                    plural(flagged, "tie's item", "ties' items")
                ),
                text: format!("\u{2691} {flagged}"),
            });
        }
        if self.node(i).test {
            pills.push(Pill {
                class: "reef-code-pill k-test".to_string(),
                title: "A test".to_string(),
                text: "test".to_string(),
            });
        }
        pills
    }
}

impl CodeBoxes {
    /// Each arrow drawn counts every edge of the arrows the service answered that it stands
    /// for, rather than how many of those arrows it stands for, as a folded type draws its
    /// members' as one (C203)
    ///
    /// # Arguments
    ///
    /// * `scene` - The graph laid out
    pub fn count_arrows(&self, scene: &mut Scene) {
        // each pair of items drawn, and the edges the arrows between them stand for
        let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
        for arrow in &self.graph.arrows {
            let (Some(from), Some(to)) = (scene.item_of(arrow.from), scene.item_of(arrow.to))
            else {
                continue;
            };
            *counts.entry((from, to)).or_default() += arrow.count as usize;
        }
        for edge in &mut scene.vis.edges {
            if let Some(&count) = counts.get(&(edge.from, edge.to)) {
                edge.count = count.max(1);
            }
        }
    }

    /// What a value's graph marks on what is shown (C210): each arrow shown named by what the
    /// value becomes at the arrows the service answered that it stands for, and each box shown
    /// as its own fn lit at the lines that read the value; none at all for any other graph
    ///
    /// # Arguments
    ///
    /// * `vis` - What the view shows
    pub fn marks(&self, vis: &Visible) -> Marks {
        // only a value's graph marks anything
        if self.calls().is_none_or(|calls| calls.asked.value.is_none()) {
            return Marks::default();
        }
        // each pair of boxes shown, and the labels of the arrows between them
        let shown = |at: usize| vis.shown_as.get(at).copied().flatten();
        let mut named: HashMap<(usize, usize), Vec<String>> = HashMap::new();
        for arrow in &self.graph.arrows {
            let (Some(from), Some(to), Some(label)) =
                (shown(arrow.from), shown(arrow.to), arrow.label.as_ref())
            else {
                continue;
            };
            let labels = named.entry((from, to)).or_default();
            for one in label.split(", ") {
                if !labels.iter().any(|kept| kept == one) {
                    labels.push(one.to_string());
                }
            }
        }
        let labels = vis
            .edges
            .iter()
            .map(|edge| {
                named
                    .get(&(edge.from, edge.to))
                    .map(|labels| labels.join(", "))
            })
            .collect();
        // each box shown as its own fn, lit where it reads the value
        let lit = vis
            .items
            .iter()
            .map(|item| self.node(item.node).lit.clone())
            .collect();
        Marks { labels, lit }
    }
}

/// A count and the noun it counts, one or many
///
/// # Arguments
///
/// * `n` - The count
/// * `one` - The noun for one
/// * `many` - The noun for any other count
fn plural(n: u32, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        _ => format!("{n} {many}"),
    }
}

/// The words a fn's signature marks it with, `async`, `const` and `unsafe`, each it was written
/// with, in that order, beside what each says (C205)
///
/// # Arguments
///
/// * `signature` - The fn's signature
///
/// # Examples
///
/// ```
/// use reef_api::Signature;
/// use reef_app::code_graph::marks;
///
/// let signature = Signature {
///     is_async: true,
///     is_unsafe: true,
///     ..Signature::default()
/// };
/// let words: Vec<&str> = marks(&signature).into_iter().map(|(word, _)| word).collect();
/// assert_eq!(words, ["async", "unsafe"]);
/// assert!(marks(&Signature::default()).is_empty());
/// ```
pub fn marks(signature: &Signature) -> Vec<(&'static str, &'static str)> {
    [
        (signature.is_async, "async", "An async fn"),
        (signature.is_const, "const", "A const fn"),
        (signature.is_unsafe, "unsafe", "An unsafe fn"),
    ]
    .into_iter()
    .filter(|(on, _, _)| *on)
    .map(|(_, word, title)| (word, title))
    .collect()
}

impl Shape for CodeBoxes {
    /// How many boxes
    fn len(&self) -> usize {
        self.graph.nodes.len()
    }

    /// The boxes in no group
    fn roots(&self) -> &[usize] {
        &self.roots
    }

    /// A group's members
    ///
    /// # Arguments
    ///
    /// * `i` - The group
    fn children(&self, i: usize) -> &[usize] {
        &self.children[i]
    }

    /// The group a box is drawn in
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn parent(&self, i: usize) -> Option<usize> {
        self.node(i).parent.filter(|&p| p < self.len())
    }

    /// The boxes that call a box, drawn solid, or only use or implement it, drawn dashed
    ///
    /// # Arguments
    ///
    /// * `to` - The box
    /// * `kind` - How the arrows are drawn
    fn arrows_to(&self, to: usize, kind: EdgeKind) -> &[usize] {
        match kind {
            EdgeKind::Needs => &self.solid[to],
            EdgeKind::Helps => &self.dashed[to],
        }
    }
}

impl Boxes for CodeBoxes {
    /// A box's id: a crate's, a module's or an item's file and name
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn id(&self, i: usize) -> &str {
        &self.node(i).id
    }

    /// The box with an id
    ///
    /// # Arguments
    ///
    /// * `id` - Its id
    fn index_of(&self, id: &str) -> Option<usize> {
        self.ids.get(id).copied()
    }

    /// What a box says
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn label(&self, i: usize) -> &str {
        &self.node(i).label
    }

    /// A box's path within its crate, which a search matches too
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn listed(&self, i: usize) -> String {
        self.node(i).path.clone()
    }

    /// A box's kind: `crate`, `mod`, or its item's kind
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn kind(&self, i: usize) -> &'static str {
        self.node(i).kind.key()
    }

    /// A box's kind as its badge names it, with no number
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn badge(&self, i: usize) -> Option<(&'static str, Option<u32>)> {
        Some((self.node(i).kind.key(), None))
    }

    /// A box's state: a calls graph's start or folded box (C208), flagged where a tie naming it
    /// is, a test, or any other code
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn state(&self, i: usize) -> &'static str {
        let node = self.node(i);
        // a calls graph's start and its folded boxes stand out first
        if self
            .calls()
            .is_some_and(|calls| calls.asked.from == node.id)
        {
            return "s-code start";
        }
        if self.is_folded(i) {
            return "s-code folded";
        }
        match (node.flagged > 0 && !node.kind.opens(), node.test) {
            (true, _) => "s-code flagged",
            (false, true) => "s-code test",
            (false, false) => "s-code",
        }
    }

    /// What a group counts: how many of the boxes it holds are tied, of how many, a crate's
    /// modules or a module's items and members
    ///
    /// # Arguments
    ///
    /// * `i` - The group
    fn count(&self, i: usize) -> (usize, usize) {
        let members = self.descendants(i);
        let tied = members.iter().filter(|&&m| self.node(m).tied > 0).count();
        (tied, members.len())
    }

    /// A fn's rows under its pills, as its signature was written: each param, its pattern and
    /// its type, then the type it returns, or none for anything that isn't a fn (C205)
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn rows(&self, i: usize) -> Vec<Row> {
        // only a fn keeps a signature, and one drawing its code shows it there (C209)
        let node = self.node(i);
        let Some(signature) = node.signature.as_ref().filter(|_| node.code.is_none()) else {
            return Vec::new();
        };
        let mut rows = Vec::with_capacity(signature.params.len() + 1);
        // each param: its pattern and its type, a `self` written whole alone, or an
        // edition-2015 trait fn's bare type alone
        for param in &signature.params {
            let (name, value) = match (&param.ty, param.pattern.is_empty()) {
                (Some(ty), false) => (format!("{}: ", param.pattern), ty.clone()),
                (Some(ty), true) => (String::new(), ty.clone()),
                (None, _) => (param.pattern.clone(), String::new()),
            };
            rows.push(Row {
                class: "k-param".to_string(),
                name,
                value,
            });
        }
        // then what it returns, where it writes it
        if let Some(returns) = &signature.returns {
            rows.push(Row {
                class: "k-returns".to_string(),
                name: "\u{2192} ".to_string(),
                value: returns.clone(),
            });
        }
        rows
    }

    /// A fn's source, inlined, as the service answered it: its lines numbered from its first,
    /// each run classed by the kind it is coloured as, or `k-plain`, or none for a box the
    /// answer gave no code (C209)
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn code(&self, i: usize) -> Option<Code> {
        let code = self.node(i).code.as_ref()?;
        let lines = code
            .lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|run| {
                        let class = match run.0 {
                            Some(kind) => format!("k-{}", kind.name()),
                            None => "k-plain".to_string(),
                        };
                        (class, run.1.clone())
                    })
                    .collect()
            })
            .collect();
        Some(Code {
            first: code.first,
            head: code.head,
            lines,
        })
    }

    /// The lines each arrow shown leaves from: the lines of the calls each arrow the service
    /// answered stands for, where its caller is drawn as itself, gathered under the arrow shown
    /// between the boxes drawing its two ends (C209)
    ///
    /// # Arguments
    ///
    /// * `vis` - What the view shows
    fn call_lines(&self, vis: &Visible) -> Vec<Vec<u32>> {
        // each pair of boxes shown, and the lines of the calls between them
        let mut lines: HashMap<(usize, usize), Vec<u32>> = HashMap::new();
        for arrow in self
            .graph
            .arrows
            .iter()
            .filter(|arrow| !arrow.lines.is_empty())
        {
            let shown = |at: usize| vis.shown_as.get(at).copied().flatten();
            let (Some(from), Some(to)) = (shown(arrow.from), shown(arrow.to)) else {
                continue;
            };
            // only a caller drawn as itself leaves from its lines, not a type folding it
            if vis.items[from].node != arrow.from {
                continue;
            }
            lines.entry((from, to)).or_default().extend(&arrow.lines);
        }
        // each solid arrow shown given its calls' lines, and a dashed one, for uses alone, none
        vis.edges
            .iter()
            .map(|edge| match edge.kind {
                EdgeKind::Needs => {
                    let mut at = lines
                        .get(&(edge.from, edge.to))
                        .cloned()
                        .unwrap_or_default();
                    at.sort_unstable();
                    at
                }
                EdgeKind::Helps => Vec::new(),
            })
            .collect()
    }
}

/// A graph's boxes, shared, and compared by identity, so a memo over them sees each new answer
#[derive(Debug, Clone)]
pub struct Boxed(pub Rc<CodeBoxes>);

impl PartialEq for Boxed {
    /// The same answer read, not an equal one
    ///
    /// # Arguments
    ///
    /// * `other` - The other
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// A camera as the browser keeps it
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KeptCamera {
    /// The scale
    pub k: f64,
    /// The horizontal offset, in screen pixels
    pub tx: f64,
    /// The vertical offset, in screen pixels
    pub ty: f64,
}

impl From<Camera> for KeptCamera {
    /// The camera, kept
    ///
    /// # Arguments
    ///
    /// * `camera` - The camera
    fn from(camera: Camera) -> KeptCamera {
        KeptCamera {
            k: camera.k,
            tx: camera.tx,
            ty: camera.ty,
        }
    }
}

impl From<KeptCamera> for Camera {
    /// The camera kept, restored
    ///
    /// # Arguments
    ///
    /// * `kept` - The camera kept
    fn from(kept: KeptCamera) -> Camera {
        Camera {
            k: kept.k,
            tx: kept.tx,
            ty: kept.ty,
        }
    }
}

/// What the browser keeps of a plan's code graph: the crates and modules open, the item
/// selected, the camera (C203), whether fns' signatures are hidden (C205), the fn whose calls
/// are drawn (C208), and whether fns' code is inlined (C209)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CodeKept {
    /// The crates and modules open
    pub open: CodeOpen,
    /// The item selected, by its id, if one is
    pub selected: Option<String>,
    /// The camera, once it has been fitted or moved
    pub camera: Option<KeptCamera>,
    /// Whether each fn's params and return type are hidden, which they aren't at first (C205)
    pub hide_signatures: bool,
    /// Whether each fn's source is drawn inlined in its box, which it isn't at first (C209)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inline_code: bool,
    /// The fn whose calls are drawn in the whole graph's place, as asked for, if one is (C208)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calls: Option<CodeCalls>,
}

impl CodeKept {
    /// The key the browser keeps a plan's code graph under
    ///
    /// # Arguments
    ///
    /// * `name` - The plan's name, `project/plan`
    pub fn key(name: &str) -> String {
        format!("reef-app-code:{name}")
    }

    /// The code graph as the browser kept it, or nothing open for anything it can't read, such
    /// as the level C194 kept
    ///
    /// # Arguments
    ///
    /// * `stored` - What the browser kept
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::code_graph::{CodeKept, KeptCamera};
    /// use reef_api::{CodeCalls, CodeOpen};
    ///
    /// let mut open = CodeOpen::default();
    /// open.crates.insert("crate:a#a".to_string());
    /// open.modules.insert("mod:a#a::b".to_string());
    /// let mut calls = CodeCalls::new("a/src/b.rs::f");
    /// calls.open.insert("a/src/b.rs::g".to_string());
    /// let kept = CodeKept {
    ///     open,
    ///     selected: Some("a/src/b.rs::f".to_string()),
    ///     camera: Some(KeptCamera { k: 0.5, tx: 10.0, ty: -4.0 }),
    ///     hide_signatures: true,
    ///     inline_code: true,
    ///     calls: Some(calls),
    /// };
    /// assert_eq!(CodeKept::from_stored(&kept.to_stored()), kept);
    /// // what C203 kept shows the signatures, the whole graph, and no code inlined
    /// let open = r#"{"open":{"crates":["crate:a#a"],"modules":[]}}"#;
    /// assert!(!CodeKept::from_stored(open).hide_signatures);
    /// assert!(CodeKept::from_stored(open).calls.is_none());
    /// assert!(!CodeKept::from_stored(open).inline_code);
    /// assert_eq!(CodeKept::from_stored("not what was kept"), CodeKept::default());
    /// let level = r#"{"level":{"level":"module","id":"mod:a#a::b"}}"#;
    /// assert_eq!(CodeKept::from_stored(level), CodeKept::default());
    /// ```
    pub fn from_stored(stored: &str) -> CodeKept {
        serde_json::from_str(stored).unwrap_or_default()
    }

    /// The code graph as the browser keeps it
    pub fn to_stored(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// A box to keep where it is on screen once the answer that opens or closes it is drawn
#[derive(Debug, Clone)]
struct Anchor {
    /// Its id
    id: String,
    /// Where it was laid out
    at: Rect,
    /// The answer it was laid out in
    from: Boxed,
}

/// An item to select and centre on once an answer holds it
#[derive(Debug, Clone)]
struct Asked {
    /// Its id
    id: String,
    /// The answer drawn when it was asked for, which a newer one that lacks it lets it go
    from: Option<Boxed>,
}

/// A plan page's code graph: what is open and its answer, laid out, the camera, the item
/// selected and the types folded, shared by both panes through context
#[derive(Clone, Copy, PartialEq)]
pub struct CodeView {
    /// The plan's name, `project/plan`, which its state is kept under
    name: Signal<String>,
    /// The project the plan belongs to
    pub project: Signal<String>,
    /// The plan's name within it
    pub plan: Signal<String>,
    /// The crates and modules open
    pub open: Signal<CodeOpen>,
    /// The item selected, by its id
    pub selected: Signal<Option<String>>,
    /// Whether each fn's box lists its params and its return type (C205)
    pub signatures: Signal<bool>,
    /// Whether each fn's box draws its source inlined, each call's arrow from its line (C209)
    pub inlined: Signal<bool>,
    /// Whether the view has shown, so its graph is read
    wanted: Signal<bool>,
    /// The graph as read, once it has been
    pub answer: Resource<Result<Option<CodeGraph>, ServerFnError>>,
    /// The graph's boxes, once it has been read
    pub boxes: Memo<Option<Boxed>>,
    /// The types and impls folded, by id, every other group drawn open
    closed: Signal<HashSet<String>>,
    /// The pan and zoom
    pub camera: Signal<Camera>,
    /// The box the pointer is over, whose lineage lights up, with the layout it is an item of
    pub hover: Signal<Option<(usize, u64)>>,
    /// Measures labels in the view's font, once its board is mounted
    measure: Signal<Option<Rc<Measure>>>,
    /// What is drawn now, laid out
    pub shown: Memo<Option<Shown>>,
    /// The diagram's SVG element
    svg: Signal<Option<El>>,
    /// Whether the camera was fitted or restored, so later answers leave it where it is
    fitted: Signal<bool>,
    /// The board's size last laid out for, to keep its middle as it changes
    seen: Signal<(f64, f64)>,
    /// An item to centre on once it is drawn, as going to it asked
    asked: Signal<Option<Asked>>,
    /// A box opened or closed, to keep where it was once the answer is drawn
    anchor: Signal<Option<Anchor>>,
    /// What is typed in the search box
    pub search: Signal<String>,
    /// The plan page's panes, where a section's docs open
    pub panes: Option<Panes>,
    /// The fn whose calls are drawn in the whole graph's place, as asked for, if one is (C208)
    pub calls: Signal<Option<CodeCalls>>,
    /// The whole graph's camera when a fn's calls were first drawn, to go back to
    graph_camera: Signal<Option<Camera>>,
    /// A calls graph's start, to show at the top once its answer is drawn
    top: Signal<Option<String>>,
}

/// How far below the board's top edge a calls graph's start is shown when the whole graph is
/// too large to read at once (C208)
const TOP_GAP: f64 = 24.0;

/// Makes a plan page's code graph, provided to everything the canvas holds
///
/// It reads nothing until it first shows, then with what the browser kept open for the plan.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `panes` - The plan page's panes, or `None` for a view in a chapter's text
pub fn use_code_view(project: String, plan: String, panes: Option<Panes>) -> CodeView {
    let name = use_signal(|| format!("{project}/{plan}"));
    let project = use_signal(|| project);
    let plan = use_signal(|| plan);
    let mut open = use_signal(CodeOpen::default);
    let mut selected = use_signal(|| None::<String>);
    let mut signatures = use_signal(|| true);
    let mut inlined = use_signal(|| false);
    let mut camera = use_signal(Camera::default);
    let mut fitted = use_signal(|| false);
    let wanted = use_signal(|| false);
    let mut called = use_signal(|| None::<CodeCalls>);
    // what the browser kept, read once the page is live
    use_effect(move || {
        let kept = dom::load(&CodeKept::key(&name.peek()))
            .map(|stored| CodeKept::from_stored(&stored))
            .unwrap_or_default();
        open.set(kept.open);
        selected.set(kept.selected);
        signatures.set(!kept.hide_signatures);
        inlined.set(kept.inline_code);
        called.set(kept.calls);
        if let Some(kept) = kept.camera {
            camera.set(kept.into());
            fitted.set(true);
        }
    });
    // read again for each open or close, or a fn's calls as asked for (C208), or code inlined
    // or not (C209), once the view has shown, the last read standing meanwhile
    let answer = use_resource(move || async move {
        let (open, asked, code, wanted) = (open(), called(), inlined(), wanted());
        if !wanted {
            std::future::pending::<()>().await;
        }
        match asked {
            Some(asked) => {
                let query = asked.open_query();
                calls::code_calls(
                    project(),
                    plan(),
                    asked.from,
                    asked.value,
                    asked.depth,
                    asked.maybe,
                    query,
                    code,
                )
                .await
            }
            None => calls::code_graph(project(), plan(), open.to_query(), code).await,
        }
    });
    let boxes = use_memo(move || match &*answer.read() {
        Some(Ok(Some(graph))) => Some(Boxed(Rc::new(CodeBoxes::new(graph.clone())))),
        _ => None,
    });
    let closed = use_signal(HashSet::<String>::new);
    let measure = use_signal(|| None::<Rc<Measure>>);
    // how many layouts it has done
    let draws = use_hook(|| Rc::new(Cell::new(0u64)));
    // what is drawn: laid out again when the answer, the types folded, the font, whether
    // signatures show or whether code is inlined change, every other group open, each fn
    // listing its signature while they show or drawing its code while it is inlined, and each
    // arrow counting the edges it stands for
    let shown = use_memo(move || {
        let Boxed(boxes) = boxes.read().clone()?;
        let measure = measure.read().clone()?;
        let closed = closed.read();
        let open: HashSet<usize> = (0..boxes.len())
            .filter(|&i| boxes.is_group(i) && !closed.contains(boxes.id(i)))
            .collect();
        // time the layout, as the plan's is, and count it
        let started = dom::now();
        let pills = |i: usize, deep: bool| boxes.pills(i, deep);
        let width = |s: &str| measure.width(s);
        let signed = *signatures.read();
        let (mut scene, rows, inlined) = match (*inlined.read(), signed) {
            (true, _) => {
                Scene::with_code(&*boxes, None, false, &open, &pills, Dir::TB, &width, signed)
            }
            (false, true) => {
                let (scene, rows) =
                    Scene::with_rows(&*boxes, None, false, &open, &pills, Dir::TB, &width);
                (scene, rows, Inlined::default())
            }
            (false, false) => (
                Scene::of(&*boxes, None, false, &open, &pills, Dir::TB, &width),
                Vec::new(),
                Inlined::default(),
            ),
        };
        boxes.count_arrows(&mut scene);
        // an arrow from a line counts the calls on that line alone (C209)
        for (edge, line) in scene.vis.edges.iter_mut().zip(&inlined.lines) {
            if let Some((_, calls)) = line {
                edge.count = *calls;
            }
        }
        // a value's graph names its arrows and lights its lines (C210)
        let marks = boxes.marks(&scene.vis);
        draws.set(draws.get() + 1);
        Some(Shown(Rc::new(Drawing {
            graph: boxes.clone(),
            scene,
            rows,
            inlined,
            marks,
            dir: Dir::TB,
            root: None,
            ms: dom::now() - started,
            draws: draws.get(),
        })))
    });
    let view = CodeView {
        name,
        project,
        plan,
        open,
        selected,
        signatures,
        inlined,
        wanted,
        answer,
        boxes,
        closed,
        camera,
        hover: use_signal(|| None),
        measure,
        shown,
        svg: use_signal(|| None),
        fitted,
        seen: use_signal(|| (0.0, 0.0)),
        asked: use_signal(|| None),
        anchor: use_signal(|| None),
        search: use_signal(String::new),
        panes,
        calls: called,
        graph_camera: use_signal(|| None),
        top: use_signal(|| None),
    };
    // each answer drawn is fitted the first time, keeps the box opened or closed where it was,
    // and centres on the item asked for, once there is a board
    use_effect(move || {
        let Some(Shown(d)) = view.shown.read().clone() else {
            return;
        };
        let _ = view.svg.read();
        view.settle(&d);
    });
    use_context_provider(|| view);
    view
}

impl CodeView {
    /// The graph drawn now, laid out, if one is
    pub fn drawn(self) -> Option<Rc<Drawing>> {
        self.shown.read().as_ref().map(|shown| shown.0.clone())
    }

    /// The graph's boxes now, for an event, which draws nothing
    fn boxes_now(self) -> Option<Rc<CodeBoxes>> {
        self.boxes.peek().as_ref().map(|boxed| boxed.0.clone())
    }

    /// Says the view shows, so its graph is read
    fn shows(mut self) {
        if !*self.wanted.peek() {
            self.wanted.set(true);
        }
    }

    /// Keeps what is open, the item selected and the camera for the plan
    fn keep(self) {
        let kept = CodeKept {
            open: self.open.peek().clone(),
            selected: self.selected.peek().clone(),
            camera: self
                .fitted
                .peek()
                .then(|| KeptCamera::from(*self.camera.peek())),
            hide_signatures: !*self.signatures.peek(),
            inline_code: *self.inlined.peek(),
            calls: self.calls.peek().clone(),
        };
        dom::store(&CodeKept::key(&self.name.peek()), &kept.to_stored());
    }

    /// Shows each fn's params and return type in its box, or hides them, and keeps the choice
    /// for the plan (C205)
    fn flip_signatures(mut self) {
        let shown = !*self.signatures.peek();
        self.signatures.set(shown);
        self.keep();
    }

    /// Draws each fn's source inlined in its box, each call's arrow leaving from its line, or
    /// stops, keeping the item selected where it is on screen once the answer is drawn, and
    /// keeps the choice for the plan (C209)
    fn flip_inlined(mut self) {
        // the item selected stays where it is, as an open or a close keeps its box
        let selected = self.selected.peek().clone();
        let at = selected.and_then(|id| self.boxes_now()?.index_of(&id));
        if let Some(at) = at {
            self.hold(at);
        }
        let inlined = !*self.inlined.peek();
        self.inlined.set(inlined);
        self.keep();
    }

    /// Opens a crate or a module that is closed, or closes one that is open, keeping its box
    /// where it is on screen once the answer is drawn (C203)
    ///
    /// # Arguments
    ///
    /// * `node` - Its box
    fn flip(mut self, node: usize) {
        let Some(boxed) = self.boxes.peek().clone() else {
            return;
        };
        let picked = boxed.0.node(node).clone();
        // where it is now, which it stays at once the answer that opens or closes it is drawn
        self.hold(node);
        {
            let mut open = self.open.write();
            let ids = match picked.kind {
                CodeKind::Crate => &mut open.crates,
                _ => &mut open.modules,
            };
            if !ids.remove(&picked.id) {
                ids.insert(picked.id);
            }
        }
        self.keep();
    }

    /// Keeps a box where it is on screen once the next answer is drawn, as opening or closing
    /// something asks
    ///
    /// # Arguments
    ///
    /// * `node` - The box
    fn hold(mut self, node: usize) {
        let (Some(d), Some(boxed)) = (self.drawn(), self.boxes.peek().clone()) else {
            return;
        };
        // where it is now, which it stays at once the answer is drawn
        if let Some(item) = d.scene.item_of(node) {
            self.anchor.set(Some(Anchor {
                id: boxed.0.node(node).id.clone(),
                at: d.scene.out.rects[item],
                from: boxed.clone(),
            }));
        }
    }

    /// Draws a fn's calls in the whole graph's place, at the depth and with the maybe calls of
    /// the calls graph drawn now, if one is, its start shown at the top once drawn (C208)
    ///
    /// # Arguments
    ///
    /// * `id` - The fn's id
    pub fn calls_from(mut self, id: String) {
        // the whole graph's camera, to go back to
        let up = self.calls.peek().clone();
        if up.is_none() {
            self.graph_camera.set(Some(*self.camera.peek()));
        }
        // asked for at the depth picked, nothing opened further
        let mut asked = CodeCalls::new(id.clone());
        if let Some(up) = up {
            asked.depth = up.depth;
            asked.maybe = up.maybe;
        }
        self.anchor.set(None);
        self.asked.set(None);
        self.top.set(Some(id));
        self.calls.set(Some(asked));
        self.keep();
    }

    /// Follows a fn's param or `let` through its calls in the whole graph's place, at the depth
    /// and with the maybe steps of the graph drawn now, if one is, its start shown at the top
    /// once drawn (C210)
    ///
    /// # Arguments
    ///
    /// * `id` - The fn's id
    /// * `value` - The param or `let`, by its name, `#2` and on for a name bound again
    pub fn value_from(mut self, id: String, value: String) {
        // the whole graph's camera, to go back to
        let up = self.calls.peek().clone();
        if up.is_none() {
            self.graph_camera.set(Some(*self.camera.peek()));
        }
        // asked for at the depth picked, nothing opened further
        let mut asked = CodeCalls::of_value(id.clone(), value);
        if let Some(up) = up {
            asked.depth = up.depth;
            asked.maybe = up.maybe;
        }
        self.anchor.set(None);
        self.asked.set(None);
        self.top.set(Some(id));
        self.calls.set(Some(asked));
        self.keep();
    }

    /// Changes what the calls graph drawn asks for, keeping its start where it is on screen
    /// (C208)
    ///
    /// # Arguments
    ///
    /// * `change` - The change to what it asks for
    fn calls_ask(mut self, change: impl FnOnce(&mut CodeCalls)) {
        let Some(mut asked) = self.calls.peek().clone() else {
            return;
        };
        // the start stays where it is once the answer is drawn
        let start = self
            .boxes_now()
            .and_then(|boxes| boxes.index_of(&asked.from));
        if let Some(start) = start {
            self.hold(start);
        }
        change(&mut asked);
        self.calls.set(Some(asked));
        self.keep();
    }

    /// Walks the calls graph drawn to another depth (C208)
    ///
    /// # Arguments
    ///
    /// * `depth` - How many calls deep it walks, from 1 to [`CALLS_DEPTH_MAX`]
    pub fn calls_depth(self, depth: u32) {
        let depth = depth.clamp(1, CALLS_DEPTH_MAX);
        self.calls_ask(|asked| asked.depth = depth);
    }

    /// Follows maybe calls in the calls graph drawn, or stops following them (C208)
    pub fn calls_maybe(self) {
        self.calls_ask(|asked| asked.maybe = !asked.maybe);
    }

    /// Opens a box of the calls graph drawn further, or closes it again, keeping it where it is
    /// on screen: a fn draws every fn it calls, and a crate, a module or a folded box every fn
    /// the walk reached that it holds (C208)
    ///
    /// # Arguments
    ///
    /// * `node` - The box
    pub fn calls_flip(mut self, node: usize) {
        let Some(boxes) = self.boxes_now() else {
            return;
        };
        // a folded box opens its module, which stays where it is as the box goes
        let (id, held) = match boxes.is_folded(node) {
            true => (
                boxes.node(node).module.clone().unwrap_or_default(),
                boxes.parent(node).unwrap_or(node),
            ),
            false => (boxes.node(node).id.clone(), node),
        };
        if id.is_empty() || self.calls.peek().is_none() {
            return;
        }
        self.hold(held);
        {
            let mut calls = self.calls.write();
            if let Some(asked) = calls.as_mut()
                && !asked.open.remove(&id)
            {
                asked.open.insert(id);
            }
        }
        self.keep();
    }

    /// Goes back from a fn's calls to the whole graph, its camera as it was (C208)
    pub fn calls_close(mut self) {
        if self.calls.peek().is_none() {
            return;
        }
        self.calls.set(None);
        self.top.set(None);
        self.anchor.set(None);
        // the whole graph's camera as it was, or fitted afresh where none was kept
        match self.graph_camera.take() {
            Some(camera) => self.camera.set(camera),
            None => self.fitted.set(false),
        }
        self.keep();
    }

    /// A box right-clicked: a fn's calls drawn from it, or in a calls graph its calls opened or
    /// closed in place (C208)
    ///
    /// # Arguments
    ///
    /// * `item` - The box's item in the drawing
    fn context(self, item: usize) {
        let (Some(d), Some(boxes)) = (self.drawn(), self.boxes_now()) else {
            return;
        };
        let Some(it) = d.scene.vis.items.get(item) else {
            return;
        };
        // only a fn has calls
        let node = boxes.node(it.node);
        if node.kind != CodeKind::Item(ItemKind::Fn) {
            return;
        }
        match boxes.calls() {
            None => self.calls_from(node.id.clone()),
            Some(_) if node.more > 0 || boxes.is_opened(it.node) => self.calls_flip(it.node),
            Some(_) => {}
        }
    }

    /// Goes to an item: opens its crate and its module, closing nothing, selects it and centres
    /// on it once it is drawn (C203); a calls graph holding it selects it there, and one that
    /// doesn't goes back to the whole graph first (C208)
    ///
    /// # Arguments
    ///
    /// * `id` - The item's id
    /// * `krate` - Its crate's id
    /// * `module` - Its module's id
    pub fn goto(mut self, id: String, krate: String, module: String) {
        // a calls graph holding it selects it there
        if self.calls.peek().is_some() {
            if self
                .boxes_now()
                .is_some_and(|boxes| boxes.index_of(&id).is_some())
            {
                self.selected.set(Some(id.clone()));
                self.show(id);
                return;
            }
            self.calls_close();
        }
        let opens = {
            let open = self.open.peek();
            !open.crates.contains(&krate) || !open.modules.contains(&module)
        };
        if opens {
            let mut open = self.open.write();
            open.crates.insert(krate);
            open.modules.insert(module);
        }
        self.selected.set(Some(id.clone()));
        self.show(id);
    }

    /// Centres on a box once an answer holds it, now if the answer drawn does
    ///
    /// # Arguments
    ///
    /// * `id` - The box's id
    fn show(mut self, id: String) {
        self.asked.set(Some(Asked {
            id,
            from: self.boxes.peek().clone(),
        }));
        self.search.set(String::new());
        self.keep();
        // the answer drawn may hold it already
        if let Some(d) = self.shown.peek().clone() {
            self.settle(&d.0);
        }
    }

    /// Selects an item, or none
    ///
    /// # Arguments
    ///
    /// * `id` - The item's id
    pub fn select(mut self, id: Option<String>) {
        if *self.selected.peek() != id {
            self.selected.set(id);
            self.keep();
        }
    }

    /// The board's size on the page
    fn size(self) -> (f64, f64) {
        let b = self
            .svg
            .peek()
            .as_ref()
            .map(dom::bounds)
            .unwrap_or_default();
        (b.width.max(1.0), b.height.max(1.0))
    }

    /// Fits the first answer drawn, keeps a box opened or closed where it was, and centres on
    /// the item asked for once an answer holds it, opening the types folding it first
    ///
    /// # Arguments
    ///
    /// * `d` - The graph as drawn
    fn settle(mut self, d: &Drawing) {
        // nothing to fit in before the board has a size
        if self.svg.peek().is_none() {
            return;
        }
        let Some(boxed) = self.boxes.peek().clone() else {
            return;
        };
        let boxes = boxed.0.clone();
        let (w, h) = self.size();
        if w <= 1.0 || h <= 1.0 {
            return;
        }
        let mut moved = false;
        // a calls graph's start, once its answer is drawn, shows at the top: the graph fitted,
        // or where it is too large to read whole, read from its start, centred across (C208)
        let top = self.top.peek().clone();
        let start = top
            .filter(|top| boxes.calls().is_some_and(|calls| calls.asked.from == *top))
            .and_then(|top| boxes.index_of(&top))
            .and_then(|node| d.scene.item_of(node));
        if let Some(item) = start {
            self.top.set(None);
            self.fitted.set(true);
            self.seen.set((w, h));
            let out = &d.scene.out;
            let mut camera = self.camera.write();
            camera.initial(out, w, h);
            if out.width * camera.k > w + 1.0 || out.height * camera.k > h + 1.0 {
                let at = out.rects[item];
                camera.tx = w / 2.0 - at.cx() * camera.k;
                camera.ty = TOP_GAP - at.y * camera.k;
            }
            moved = true;
        }
        // the first answer drawn is fitted, unless the camera the plan kept was restored
        if !*self.fitted.peek() {
            self.fitted.set(true);
            self.seen.set((w, h));
            self.camera.write().initial(&d.scene.out, w, h);
            moved = true;
        }
        // a box opened or closed stays where it was, once the answer it asked for is drawn
        let anchor = self.anchor.peek().clone();
        if let Some(anchor) = anchor
            && anchor.from != boxed
        {
            self.anchor.set(None);
            if let Some(item) = boxes
                .index_of(&anchor.id)
                .and_then(|node| d.scene.item_of(node))
            {
                self.camera.write().keep(anchor.at, d.scene.out.rects[item]);
                moved = true;
            }
        }
        // and the item asked for, once an answer holds it, the types folding it opened first
        let asked = self.asked.peek().clone();
        if let Some(asked) = asked {
            match boxes.index_of(&asked.id) {
                Some(node) => {
                    let folded: Vec<String> = boxes
                        .ancestors(node)
                        .into_iter()
                        .map(|group| boxes.id(group).to_string())
                        .filter(|group| self.closed.peek().contains(group))
                        .collect();
                    if !folded.is_empty() {
                        // laid out again with them open, and settled then
                        self.closed.write().retain(|group| !folded.contains(group));
                    } else if let Some(item) = d.scene.item_of(node) {
                        self.asked.set(None);
                        self.camera.write().center_on(d.scene.out.rects[item], w, h);
                        // centred for the board as it is now, which a resize it hasn't told of
                        // yet mustn't move again
                        self.seen.set((w, h));
                        moved = true;
                    }
                }
                // a newer answer without it lets it go
                None if asked.from.as_ref() != Some(&boxed) => self.asked.set(None),
                None => {}
            }
        }
        if moved {
            self.keep();
        }
    }

    /// The board changed size: keeps what was in its middle there, or fits for the first time
    fn resized(mut self) {
        let (w, h) = self.size();
        let (pw, ph) = *self.seen.peek();
        if (w - pw).abs() < 1.0 && (h - ph).abs() < 1.0 {
            return;
        }
        if *self.fitted.peek() && pw > 1.0 && ph > 1.0 {
            self.camera.write().recentre((pw, ph), (w, h));
        }
        self.seen.set((w, h));
        if let Some(d) = self.drawn() {
            self.settle(&d);
        }
    }

    /// Fits the whole graph in the board
    pub fn fit(mut self) {
        let Some(d) = self.drawn() else { return };
        let (w, h) = self.size();
        self.camera.write().fit(&d.scene.out, w, h);
        self.seen.set((w, h));
        self.keep();
    }

    /// Zooms about the board's middle
    ///
    /// # Arguments
    ///
    /// * `factor` - How much to scale by
    pub fn zoom_center(mut self, factor: f64) {
        let (w, h) = self.size();
        self.camera.write().zoom_at(factor, w / 2.0, h / 2.0);
        self.keep();
    }

    /// Where a client point is on the board
    ///
    /// # Arguments
    ///
    /// * `x` - The point's client x
    /// * `y` - The point's client y
    fn local(self, x: f64, y: f64) -> (f64, f64) {
        let b = self
            .svg
            .peek()
            .as_ref()
            .map(dom::bounds)
            .unwrap_or_default();
        (x - b.left, y - b.top)
    }

    /// An open group's head clicked: a crate or a module closes, and a type or an impl folds or
    /// unfolds, staying where it is on screen
    ///
    /// # Arguments
    ///
    /// * `item` - The group's item in the drawing
    fn toggle(mut self, item: usize) {
        let Some(d) = self.drawn() else { return };
        let Some(it) = d.scene.vis.items.get(item) else {
            return;
        };
        if !d.graph.is_group(it.node) {
            return;
        }
        // a crate or a module closes in place, as the service answers it, and in a calls graph
        // one opened further alone, as the walk drew the rest (C208)
        if let Some(boxes) = self.boxes_now()
            && boxes.node(it.node).kind.opens()
        {
            match boxes.calls() {
                None => self.flip(it.node),
                Some(_) if boxes.is_opened(it.node) => self.calls_flip(it.node),
                Some(_) => {}
            }
            return;
        }
        let before = d.scene.out.rects[item];
        let id = d.graph.id(it.node).to_string();
        {
            let mut closed = self.closed.write();
            if !closed.remove(&id) {
                closed.insert(id);
            }
        }
        // laid out again, the group stays where it was
        let Some(now) = self.drawn() else { return };
        if let Some(after) = now.scene.item_of(it.node).map(|i| now.scene.out.rects[i]) {
            self.camera.write().keep(before, after);
            self.keep();
        }
    }

    /// A box clicked: a closed crate or module opens in place, in a calls graph a folded box
    /// too (C208), an item is selected, and a click on nothing, or inside an open crate or
    /// module, lets go of the selection
    ///
    /// # Arguments
    ///
    /// * `item` - The box's item in the drawing, or `None` for a click on nothing
    fn clicked(self, item: Option<usize>) {
        let (Some(d), Some(boxes)) = (self.drawn(), self.boxes_now()) else {
            return;
        };
        let Some(it) = item.and_then(|item| d.scene.vis.items.get(item)) else {
            self.select(None);
            return;
        };
        let picked = boxes.node(it.node);
        match picked.kind {
            // an open one closes by its head alone, so a click inside it selects nothing
            CodeKind::Crate | CodeKind::Module if it.open => self.select(None),
            // a calls graph's closed one draws the fns it folds
            CodeKind::Crate | CodeKind::Module if boxes.calls().is_some() => {
                self.calls_flip(it.node)
            }
            CodeKind::Crate | CodeKind::Module => self.flip(it.node),
            CodeKind::Item(_) => self.select(Some(picked.id.clone())),
        }
    }

    /// Finds what the search field lists for what is typed, and goes to the first: an item opens
    /// its way, selected, a module opens its crate, and either is centred on (C203, C206)
    fn find(self) {
        let text = self.search.peek().trim().to_string();
        if text.is_empty() {
            return;
        }
        let (project, plan) = (self.project.peek().clone(), self.plan.peek().clone());
        spawn(async move {
            let Ok(Some(found)) = calls::code_find(project, plan, text).await else {
                return;
            };
            if let Some(hit) = found.into_iter().next() {
                self.go_found(hit.found);
            }
        });
    }

    /// Goes to what a search found: an item opens its crate and module, selected, a module
    /// opens its crate, and a crate is shown
    ///
    /// # Arguments
    ///
    /// * `hit` - What was found
    fn go_found(mut self, hit: CodeFound) {
        // a crate or a module is shown in the whole graph, as an item no calls graph holds is
        if !matches!(hit.kind, CodeKind::Item(_)) {
            self.calls_close();
        }
        match (hit.kind, hit.module) {
            (CodeKind::Item(_), Some(module)) => self.goto(hit.id, hit.krate, module),
            (CodeKind::Module, _) => {
                if !self.open.peek().crates.contains(&hit.krate) {
                    self.open.write().crates.insert(hit.krate);
                }
                self.show(hit.id);
            }
            _ => self.show(hit.id),
        }
    }
}

/// The code graph in the main area, in the graph's place: its head, the board, and the panel of
/// the item selected at its right
#[component]
pub fn MainCode() -> Element {
    let code = use_context::<CodeView>();
    use_hook(move || code.shows());
    rsx! {
        div {
            class: "reef-app-code-main",
            tabindex: "-1",
            onkeydown: move |event| keyed(code, event),
            CodeHead {}
            div { class: "reef-app-code-body-row",
                CodeStage {}
                if code.selected.read().is_some() {
                    ItemPanel {}
                }
            }
        }
    }
}

/// The code graph in the sidebar (C181, C194): its head, with zoom and fit, the board, and the
/// panel of the item selected below it
#[component]
pub fn SideCode() -> Element {
    let code = use_context::<CodeView>();
    use_hook(move || code.shows());
    let class = match code.selected.read().is_some() {
        true => "reef-side reef-app-side-code split",
        false => "reef-side reef-app-side-code",
    };
    rsx! {
        aside {
            class,
            tabindex: "-1",
            onkeydown: move |event| keyed(code, event),
            SideHead {}
            CodeHead { side: true }
            div { class: "reef-app-side-board",
                CodeStage {}
            }
            if code.selected.read().is_some() {
                ItemPanel {}
            }
        }
    }
}

/// The board or what it says in its place: loading, a failed read, or no code ingested
#[component]
fn CodeStage() -> Element {
    let code = use_context::<CodeView>();
    let drawn = code.drawn();
    let boxes = drawn.as_ref().map(|d| d.scene.vis.items.len().to_string());
    let layout_ms = drawn.as_ref().map(|d| format!("{:.1}", d.ms));
    let draws = drawn.as_ref().map(|d| d.draws.to_string());
    let open = code
        .boxes
        .read()
        .as_ref()
        .map(|boxed| boxed.0.graph.open.len().to_string());
    // a calls graph's start, how deep it walked, and how many fns it reached and folded (C208)
    let calls = code
        .boxes
        .read()
        .as_ref()
        .and_then(|boxed| boxed.0.calls().cloned());
    let (from, depth, reached, folded) = match &calls {
        Some(calls) => (
            Some(calls.asked.from.clone()),
            Some(calls.asked.depth.to_string()),
            Some(calls.reached.to_string()),
            Some(calls.folded.to_string()),
        ),
        None => (None, None, None, None),
    };
    // and the value it follows, for a value's graph (C210)
    let value = calls.as_ref().and_then(|calls| calls.asked.value.clone());
    let said = match &*code.answer.read() {
        None => Some(rsx! {
            p { class: "reef-app-muted reef-app-over", "Loading the code…" }
        }),
        Some(Err(error)) => Some(rsx! {
            div { class: "reef-app-over",
                CallFailed { error: error.clone(), doing: "Reading the code graph" }
            }
        }),
        Some(Ok(None)) => Some(rsx! {
            p { class: "reef-app-muted reef-app-over reef-app-code-none",
                "No code is ingested on the plan's branch: "
                code { "reef code ingest" }
                " in a checkout of it sends it."
            }
        }),
        Some(Ok(Some(_))) => None,
    };
    rsx! {
        div {
            class: "reef-app-code",
            "data-open": open,
            "data-boxes": boxes,
            "data-layout-ms": layout_ms,
            "data-draws": draws,
            "data-calls": from,
            "data-value": value,
            "data-depth": depth,
            "data-reached": reached,
            "data-folded": folded,
            CodeBoard {}
            {said}
        }
    }
}

/// The code graph's head: the commit it was read at, a search of the commit's code listing its
/// crates, modules and items by name and path, then its items by words and meaning (C206), a
/// toggle of fns' signatures (C205), and zoom and fit
///
/// # Arguments
///
/// * `side` - Whether it heads the graph in the sidebar, whose own head holds its ×
#[component]
fn CodeHead(#[props(default)] side: bool) -> Element {
    let mut code = use_context::<CodeView>();
    // what the field lists, searched again as it is typed: names whole or begun, then what code
    // search finds, nothing for an empty field
    let found = use_resource(move || async move {
        let text = code.search.read().trim().to_string();
        if text.is_empty() {
            return None;
        }
        let (project, plan) = ((code.project)(), (code.plan)());
        let hits = calls::code_find(project, plan, text.clone()).await;
        Some((text, hits))
    });
    // listed only while it is of what the field holds, so Enter never opens an older text's
    let typed = code.search.read().trim().to_string();
    let listed: Option<Vec<CodeHit>> = match &*found.read() {
        Some(Some((text, Ok(Some(hits))))) if *text == typed => Some(hits.clone()),
        _ => None,
    };
    // the first listed, which Enter opens
    let first = listed
        .as_ref()
        .and_then(|hits| hits.first())
        .map(|hit| hit.found.clone());
    let at = code.boxes.read().as_ref().map(|boxed| {
        (
            short(&boxed.0.graph.commit).to_string(),
            boxed.0.graph.branch.clone(),
        )
    });
    // whether each fn's box lists its signature, which the toggle flips
    let signed = *code.signatures.read();
    let signed_title = match signed {
        true => "Hide each fn's params and return type",
        false => "Show each fn's params and return type",
    };
    // whether each fn's box draws its source, which its toggle flips (C209)
    let inlined = *code.inlined.read();
    let inlined_title = match inlined {
        true => "Stop drawing each fn's source in its box",
        false => "Draw each fn's source in its box, each call's arrow from its line",
    };
    rsx! {
        div { class: if side { "reef-app-code-bar side" } else { "reef-app-code-bar" },
            if let Some((commit, branch)) = at {
                span { class: "reef-app-code-at", title: "The newest commit ingested on {branch}",
                    code { {commit} }
                    " on {branch}"
                }
            }
            div { class: "reef-app-code-find",
                input {
                    class: "reef-app-code-search",
                    r#type: "search",
                    placeholder: "Find code by name, words or meaning",
                    "aria-label": "Find a crate, module or item by its name or path, or code by its words or meaning",
                    value: "{code.search}",
                    oninput: move |event| code.search.set(event.value()),
                    onkeydown: move |event| {
                        match event.key() {
                            // the first listed opens, or what a search of the text finds first
                            Key::Enter => {
                                event.prevent_default();
                                match first.clone() {
                                    Some(hit) => code.go_found(hit),
                                    None => code.find(),
                                }
                            }
                            // Escape clears the field, as its signal knows (note search-input-escape)
                            Key::Escape if !code.search.peek().is_empty() => {
                                event.prevent_default();
                                event.stop_propagation();
                                code.search.set(String::new());
                            }
                            _ => {}
                        }
                    },
                }
                if let Some(hits) = listed.filter(|hits| !hits.is_empty()) {
                    ol { class: "reef-app-code-hits", role: "listbox",
                        for (i, hit) in hits.into_iter().enumerate() {
                            CodeHitRow { key: "{i}:{hit.found.id}", hit, first: i == 0 }
                        }
                    }
                }
            }
            button {
                class: "reef-button reef-app-code-signatures",
                "data-act": "code-signatures",
                "aria-pressed": "{signed}",
                title: signed_title,
                onclick: move |_| code.flip_signatures(),
                "Signatures"
            }
            button {
                class: "reef-button reef-app-code-inline",
                "data-act": "code-inline",
                "aria-pressed": "{inlined}",
                title: inlined_title,
                onclick: move |_| code.flip_inlined(),
                "Code"
            }
            div { class: "reef-app-side-zoom", role: "group", "aria-label": "Zoom the code graph",
                button {
                    class: "reef-button",
                    "data-act": "code-out",
                    title: "Zoom out ( - )",
                    onclick: move |_| code.zoom_center(0.8),
                    "\u{2212}"
                }
                button {
                    class: "reef-button",
                    "data-act": "code-in",
                    title: "Zoom in ( + )",
                    onclick: move |_| code.zoom_center(1.25),
                    "+"
                }
                button {
                    class: "reef-button",
                    "data-act": "code-fit",
                    title: "Fit to view ( 0 )",
                    onclick: move |_| code.fit(),
                    "Fit"
                }
            }
        }
        if code.calls.read().is_some() {
            CallsBar {}
        }
    }
}

/// The bar of a fn's calls drawn in the whole graph's place: its start, the depth picked,
/// whether maybe calls are followed, how many fns the walk reached and folded, and the way back
/// to the whole graph (C208)
#[component]
fn CallsBar() -> Element {
    let code = use_context::<CodeView>();
    let Some(asked) = code.calls.read().clone() else {
        return rsx! {};
    };
    // the start's path once its answer is drawn, else its name, and what the walk reached
    let drawn = code
        .boxes
        .read()
        .as_ref()
        .map(|boxed| boxed.0.clone())
        .filter(|boxes| boxes.calls().is_some());
    let path = drawn
        .as_ref()
        .and_then(|boxes| boxes.index_of(&asked.from))
        .and_then(|node| drawn.as_ref().map(|boxes| boxes.node(node).path.clone()))
        .unwrap_or_else(|| split_id(&asked.from).1.to_string());
    let counted = drawn.as_ref().and_then(|boxes| boxes.calls()).map(|calls| {
        format!(
            "{} reached, {} folded",
            plural(calls.reached, "fn", "fns"),
            calls.folded
        )
    });
    let maybe_title = match (asked.maybe, asked.value.is_some()) {
        (true, false) => "Stop following maybe calls, each one of several fns may answer",
        (false, false) => "Follow maybe calls too, each one of several fns may answer, drawn faint",
        (true, true) => {
            "Stop following maybe steps: a receiver's, or a call several fns may answer"
        }
        (false, true) => {
            "Follow maybe steps too: a receiver's, or a call several fns may answer, drawn faint"
        }
    };
    // a value's graph says which value it follows, and in which fn (C210)
    let (said, maybe_said) = match &asked.value {
        Some(_) => ("Value", "Maybe steps"),
        None => ("Calls from", "Maybe calls"),
    };
    rsx! {
        div {
            class: "reef-app-code-calls",
            "data-depth": "{asked.depth}",
            "data-maybe": "{asked.maybe}",
            "data-value": asked.value.clone(),
            span { class: "reef-app-code-calls-label", {said} }
            if let Some(value) = asked.value.clone() {
                code { class: "reef-app-code-calls-value", {value} }
                span { class: "reef-app-code-calls-label", "in" }
            }
            code { class: "reef-app-code-calls-from", title: path.clone(), {path.clone()} }
            label { class: "reef-app-code-calls-depth",
                "Depth "
                select {
                    "aria-label": "How many calls deep it walks",
                    "data-act": "calls-depth",
                    value: "{asked.depth}",
                    onchange: move |event| {
                        if let Ok(depth) = event.value().parse::<u32>() {
                            code.calls_depth(depth);
                        }
                    },
                    for depth in 1..=CALLS_DEPTH_MAX {
                        option {
                            value: "{depth}",
                            selected: depth == asked.depth,
                            "{depth}"
                        }
                    }
                }
            }
            button {
                class: "reef-button reef-app-code-calls-maybe",
                "data-act": "calls-maybe",
                "aria-pressed": "{asked.maybe}",
                title: maybe_title,
                onclick: move |_| code.calls_maybe(),
                {maybe_said}
            }
            if let Some(counted) = counted {
                span { class: "reef-app-code-calls-n", {counted} }
            }
            button {
                class: "reef-button reef-app-code-calls-close",
                "data-act": "calls-close",
                title: "Back to the whole graph ( Esc )",
                onclick: move |_| code.calls_close(),
                "\u{00d7}"
            }
        }
    }
}

/// One row of the Code view's search: its kind, its path, and a search's snippet of its text
/// with the words it matched marked, opening its box when clicked (C206)
///
/// # Arguments
///
/// * `hit` - What was found
/// * `first` - Whether it is listed first, which Enter opens
#[component]
fn CodeHitRow(hit: CodeHit, first: bool) -> Element {
    let code = use_context::<CodeView>();
    let kind = hit.found.kind.key();
    let found = hit.found.clone();
    let snippet = hit
        .snippet
        .clone()
        .filter(|snippet| !snippet.text.is_empty());
    // its kind colours its badge, and the first is marked as Enter's
    let class = match first {
        true => format!("reef-app-code-hit first kind-{kind}"),
        false => format!("reef-app-code-hit kind-{kind}"),
    };
    // whether a name or a search found it
    let by = match snippet.is_some() {
        true => "search",
        false => "name",
    };
    rsx! {
        li {
            class,
            "data-id": hit.found.id.clone(),
            "data-found": by,
            button {
                class: "reef-app-code-hit-open",
                r#type: "button",
                title: "Open {hit.found.path}",
                onclick: move |_| code.go_found(found.clone()),
                span { class: "reef-app-code-hit-head",
                    span { class: "reef-app-code-hit-kind", {kind} }
                    code { class: "reef-app-code-hit-path", {hit.found.path.clone()} }
                }
                if let Some(snippet) = snippet {
                    span { class: "reef-app-code-hit-snippet",
                        Marked { text: snippet.text, marks: snippet.marks }
                    }
                }
            }
        }
    }
}

/// The view's keys, while the code graph has the focus: zoom, fit, and Escape letting go of the
/// item selected, then of a fn's calls (C208)
///
/// A key typed in a field is the field's. A key it handles goes no further, so the plan's
/// canvas, which holds it, doesn't close its own sidebar on the same Escape.
///
/// # Arguments
///
/// * `code` - The code graph
/// * `event` - The key pressed
fn keyed(code: CodeView, event: KeyboardEvent) {
    // a key typed in a field is the field's
    let target = dom::target(&*event.data());
    if target
        .as_ref()
        .is_some_and(|el| dom::closest(el, crate::canvas::FIELDS).is_some())
    {
        return;
    }
    let mods = event.modifiers();
    if mods.ctrl() || mods.meta() || mods.alt() {
        return;
    }
    let handled = match event.key() {
        Key::Character(c) => match c.as_str() {
            "+" | "=" => {
                code.zoom_center(1.25);
                true
            }
            "-" | "_" => {
                code.zoom_center(0.8);
                true
            }
            "0" => {
                code.fit();
                true
            }
            _ => false,
        },
        // an item selected is let go of first, then a fn's calls go back to the whole graph
        // (C208), and the plan's canvas closes what it does after
        Key::Escape if code.selected.peek().is_some() => {
            code.select(None);
            true
        }
        Key::Escape if code.calls.peek().is_some() => {
            code.calls_close();
            true
        }
        _ => false,
    };
    if handled {
        event.prevent_default();
        event.stop_propagation();
    }
}
