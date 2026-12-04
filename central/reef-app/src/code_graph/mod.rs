//! The code graph (C194): the code of a plan's branch drawn on the canvas one level at a time,
//! every crate, then a crate's modules, then a module's items with their edges, and a panel for
//! the item clicked
//!
//! - **A fourth view of a plan's page.** **Code** sits in the bar beside Graph, Docs and
//!   Timeline, and comes after the timeline in the corner button's turn, so it moves to the
//!   sidebar as they do (C181).
//! - **Drawn as the plan is.** Each level is a graph whose boxes give their own label, kind and
//!   badges ([`CodeBoxes`]), laid out by reef-draw's `Scene::of` and drawn by the canvas's own
//!   `Diagram`, with the plan's layout, camera and search. What a level opens is its focus,
//!   drawn as an open frame, and its neighbours outside are drawn faded, as reef-draw's ghosts.
//! - **One state for both panes.** It is made once for a plan's page by [`use_code_view`], so
//!   its level, camera and selection carry over as it moves between the main area and the
//!   sidebar, as the plan's graph does.
//! - **Kept per plan.** The browser keeps the level open and the item selected under
//!   `reef-app-code:{project}/{plan}`, so a reload shows them as they were.
//! - **Read on first showing.** Nothing is read until the view first shows, and each level is
//!   read when it opens.

mod board;
mod item;

use dioxus::prelude::*;
use reef_api::{CodeGraph, CodeKind, CodeLevel, CodeNode};
use reef_draw::{Boxes, Camera, Pill, Scene};
use reef_layout::Dir;
use reef_model::{EdgeKind, Shape};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::calls;
use crate::canvas::dom::{self, El, Measure};
use crate::canvas::{Drawing, Shown};
use crate::code::short;
use crate::panes::{Panes, SideHead};
use crate::sign_in::CallFailed;
use board::CodeBoard;
use item::ItemPanel;
pub use item::{ItemBody, split_id};

/// One level of the code graph as the canvas draws it: its boxes, their groups and the arrows
/// into each
#[derive(Debug)]
pub struct CodeBoxes {
    /// The level as the service answered it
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
    /// A level's boxes, grouped and arrowed as the service answered them
    ///
    /// # Arguments
    ///
    /// * `graph` - The level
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

    /// A box's pills: how many items a crate or a module holds, how many ties name it and how
    /// many of those are flagged, and whether it is a test
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    /// * `deep` - Whether it is drawn collapsed, its members' counting too
    pub fn pills(&self, i: usize, deep: bool) -> Vec<Pill> {
        let (items, tied, flagged) = self.counts(i, deep);
        let mut pills = Vec::new();
        if self.node(i).kind.opens() {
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

    /// A box's state: flagged where a tie naming it is, a test, or any other code
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn state(&self, i: usize) -> &'static str {
        let node = self.node(i);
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
}

/// A level's boxes, shared, and compared by identity, so a memo over them sees each new level
#[derive(Debug, Clone)]
pub struct Boxed(pub Rc<CodeBoxes>);

impl PartialEq for Boxed {
    /// The same level read, not an equal one
    ///
    /// # Arguments
    ///
    /// * `other` - The other
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What the browser keeps of a plan's code graph: the level open and the item selected
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CodeKept {
    /// The level open
    pub level: CodeLevel,
    /// The item selected, by its id, if one is
    pub selected: Option<String>,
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

    /// The code graph as the browser kept it, or every crate for anything it can't read
    ///
    /// # Arguments
    ///
    /// * `stored` - What the browser kept
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::code_graph::CodeKept;
    /// use reef_api::CodeLevel;
    ///
    /// let kept = CodeKept {
    ///     level: CodeLevel::Module("mod:a#a::b".to_string()),
    ///     selected: Some("a/src/b.rs::f".to_string()),
    /// };
    /// assert_eq!(CodeKept::from_stored(&kept.to_stored()), kept);
    /// assert_eq!(CodeKept::from_stored("not what was kept"), CodeKept::default());
    /// assert_eq!(CodeKept::default().level, CodeLevel::Crates);
    /// ```
    pub fn from_stored(stored: &str) -> CodeKept {
        serde_json::from_str(stored).unwrap_or_default()
    }

    /// The code graph as the browser keeps it
    pub fn to_stored(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// A plan page's code graph: the level open and its answer, laid out, the camera, the item
/// selected and the groups closed, shared by both panes through context
#[derive(Clone, Copy, PartialEq)]
pub struct CodeView {
    /// The plan's name, `project/plan`, which its level is kept under
    name: Signal<String>,
    /// The project the plan belongs to
    pub project: Signal<String>,
    /// The plan's name within it
    pub plan: Signal<String>,
    /// The level open
    pub level: Signal<CodeLevel>,
    /// The item selected, by its id
    pub selected: Signal<Option<String>>,
    /// Whether the view has shown, so its levels are read
    wanted: Signal<bool>,
    /// The level as read, once it has been
    pub answer: Resource<Result<Option<CodeGraph>, ServerFnError>>,
    /// The level's boxes, once it has been read
    pub boxes: Memo<Option<Boxed>>,
    /// The groups closed, by id, every other group drawn open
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
    /// The level and commit last fitted, so a new level is fitted once it is drawn
    fitted: Signal<Option<(CodeLevel, String)>>,
    /// The board's size last laid out for, to keep its middle as it changes
    seen: Signal<(f64, f64)>,
    /// An item to show once its level is drawn, as a click outside it or in the panel asked
    asked: Signal<Option<String>>,
    /// What is typed in the search box
    pub search: Signal<String>,
    /// The plan page's panes, where a section's docs open
    pub panes: Option<Panes>,
}

/// Makes a plan page's code graph, provided to everything the canvas holds
///
/// It reads nothing until it first shows, then the level the browser kept for the plan.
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
    let mut level = use_signal(CodeLevel::default);
    let mut selected = use_signal(|| None::<String>);
    let wanted = use_signal(|| false);
    // the level the browser kept, read once the page is live
    use_effect(move || {
        let kept = dom::load(&CodeKept::key(&name.peek()))
            .map(|stored| CodeKept::from_stored(&stored))
            .unwrap_or_default();
        level.set(kept.level);
        selected.set(kept.selected);
    });
    // each level read once the view has shown, the last read standing meanwhile
    let answer = use_resource(move || async move {
        let (level, wanted) = (level(), wanted());
        if !wanted {
            std::future::pending::<()>().await;
        }
        calls::code_graph(
            project(),
            plan(),
            level.name().to_string(),
            level.id().to_string(),
        )
        .await
    });
    let boxes = use_memo(move || match &*answer.read() {
        Some(Ok(Some(graph))) => Some(Boxed(Rc::new(CodeBoxes::new(graph.clone())))),
        _ => None,
    });
    let closed = use_signal(HashSet::<String>::new);
    let measure = use_signal(|| None::<Rc<Measure>>);
    // how many layouts it has done
    let draws = use_hook(|| Rc::new(Cell::new(0u64)));
    // what is drawn: laid out again when the level, the groups closed or the font change, its
    // focus an open frame and its neighbours outside faded
    let shown = use_memo(move || {
        let Boxed(boxes) = boxes.read().clone()?;
        let measure = measure.read().clone()?;
        let closed = closed.read();
        let focus = boxes.graph.focus;
        let open: HashSet<usize> = (0..boxes.len())
            .filter(|&i| boxes.is_group(i) && !closed.contains(boxes.id(i)))
            .collect();
        // time the layout, as the plan's is, and count it
        let started = dom::now();
        let pills = |i: usize, deep: bool| boxes.pills(i, deep);
        let scene = Scene::of(
            &*boxes,
            focus,
            focus.is_some(),
            &open,
            &pills,
            Dir::TB,
            &|s| measure.width(s),
        );
        draws.set(draws.get() + 1);
        Some(Shown(Rc::new(Drawing {
            graph: boxes.clone(),
            scene,
            dir: Dir::TB,
            root: focus,
            ms: dom::now() - started,
            draws: draws.get(),
        })))
    });
    let view = CodeView {
        name,
        project,
        plan,
        level,
        selected,
        wanted,
        answer,
        boxes,
        closed,
        camera: use_signal(Camera::default),
        hover: use_signal(|| None),
        measure,
        shown,
        svg: use_signal(|| None),
        fitted: use_signal(|| None),
        seen: use_signal(|| (0.0, 0.0)),
        asked: use_signal(|| None),
        search: use_signal(String::new),
        panes,
    };
    // a new level drawn is fitted, or centred on the item asked for, once there is a board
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
    /// The level drawn now, laid out, if one is
    pub fn drawn(self) -> Option<Rc<Drawing>> {
        self.shown.read().as_ref().map(|shown| shown.0.clone())
    }

    /// The level's boxes now, for an event, which draws nothing
    fn boxes_now(self) -> Option<Rc<CodeBoxes>> {
        self.boxes.peek().as_ref().map(|boxed| boxed.0.clone())
    }

    /// Says the view shows, so its level is read
    fn shows(mut self) {
        if !*self.wanted.peek() {
            self.wanted.set(true);
        }
    }

    /// Keeps the level and the item selected for the plan
    fn keep(self) {
        let kept = CodeKept {
            level: self.level.peek().clone(),
            selected: self.selected.peek().clone(),
        };
        dom::store(&CodeKept::key(&self.name.peek()), &kept.to_stored());
    }

    /// Opens a level, showing an item in it once it is drawn if one is asked for
    ///
    /// # Arguments
    ///
    /// * `level` - The level
    /// * `show` - The item to select and centre on, by its id, if any
    pub fn open(mut self, level: CodeLevel, show: Option<String>) {
        if *self.level.peek() != level {
            self.closed.set(HashSet::new());
            self.level.set(level);
        }
        self.selected.set(show.clone());
        self.asked.set(show);
        self.search.set(String::new());
        self.keep();
        // the same level drawn already shows the item now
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

    /// Fits a level drawn for the first time, or centres on the item asked for in it
    ///
    /// # Arguments
    ///
    /// * `d` - The level as drawn
    fn settle(mut self, d: &Drawing) {
        // nothing to fit in before the board has a size
        if self.svg.peek().is_none() {
            return;
        }
        let Some(boxes) = self.boxes_now() else {
            return;
        };
        let (w, h) = self.size();
        if w <= 1.0 || h <= 1.0 {
            return;
        }
        let key = (boxes.graph.level.clone(), boxes.graph.commit.clone());
        if self.fitted.peek().as_ref() != Some(&key) {
            self.fitted.set(Some(key));
            self.seen.set((w, h));
            self.camera.write().initial(&d.scene.out, w, h);
        }
        // and the item asked for, once its level has it
        let asked = self.asked.peek().clone();
        if let Some(id) = asked
            && let Some(node) = boxes.index_of(&id)
            && let Some(item) = d.scene.item_of(node)
        {
            self.asked.set(None);
            self.camera.write().center_on(d.scene.out.rects[item], w, h);
        }
    }

    /// The board changed size: keeps what was in its middle there, or fits for the first time
    fn resized(mut self) {
        let (w, h) = self.size();
        let (pw, ph) = *self.seen.peek();
        if (w - pw).abs() < 1.0 && (h - ph).abs() < 1.0 {
            return;
        }
        if self.fitted.peek().is_some() {
            self.camera.write().recentre((pw, ph), (w, h));
        }
        self.seen.set((w, h));
        if let Some(d) = self.drawn() {
            self.settle(&d);
        }
    }

    /// Fits the whole level in the board
    pub fn fit(mut self) {
        let Some(d) = self.drawn() else { return };
        let (w, h) = self.size();
        self.camera.write().fit(&d.scene.out, w, h);
    }

    /// Zooms about the board's middle
    ///
    /// # Arguments
    ///
    /// * `factor` - How much to scale by
    pub fn zoom_center(mut self, factor: f64) {
        let (w, h) = self.size();
        self.camera.write().zoom_at(factor, w / 2.0, h / 2.0);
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

    /// Opens or closes a group, keeping it where it is on screen
    ///
    /// # Arguments
    ///
    /// * `item` - The group's item in the drawing
    fn toggle(mut self, item: usize) {
        let Some(d) = self.drawn() else { return };
        let Some(it) = d.scene.vis.items.get(item) else {
            return;
        };
        // the level's own frame stays open
        if !d.graph.is_group(it.node) || Some(it.node) == d.root {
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
        }
    }

    /// A box clicked: a crate or a module opens its level, and an item is selected
    ///
    /// # Arguments
    ///
    /// * `item` - The box's item in the drawing, or `None` for a click on nothing
    fn clicked(self, item: Option<usize>) {
        let (Some(d), Some(boxes)) = (self.drawn(), self.boxes_now()) else {
            return;
        };
        let Some(node) = item
            .and_then(|item| d.scene.vis.items.get(item))
            .map(|it| it.node)
        else {
            self.select(None);
            return;
        };
        // the level's own frame selects nothing
        if Some(node) == d.root {
            self.select(None);
            return;
        }
        let picked = boxes.node(node);
        match picked.kind {
            CodeKind::Crate => self.open(CodeLevel::Crate(picked.id.clone()), None),
            CodeKind::Module => self.open(CodeLevel::Module(picked.id.clone()), None),
            CodeKind::Item(_) => self.select(Some(picked.id.clone())),
        }
    }

    /// A box double-clicked: an item outside the level opens its module, showing it there
    ///
    /// # Arguments
    ///
    /// * `item` - The box's item in the drawing
    fn opened(self, item: usize) {
        let (Some(d), Some(boxes)) = (self.drawn(), self.boxes_now()) else {
            return;
        };
        let Some(node) = d.scene.vis.items.get(item).map(|it| it.node) else {
            return;
        };
        let picked = boxes.node(node);
        if let (true, Some(module)) = (picked.outside, &picked.module) {
            self.open(CodeLevel::Module(module.clone()), Some(picked.id.clone()));
        }
    }

    /// Selects and centres on the first box a search finds
    fn find(self) {
        let Some(boxes) = self.boxes_now() else {
            return;
        };
        let text = self.search.peek().clone();
        let hits = reef_draw::search(&*boxes, boxes.graph.focus, &text);
        let Some(&hit) = hits.first() else {
            return;
        };
        let picked = boxes.node(hit);
        match picked.kind {
            CodeKind::Item(_) => self.open(self.level.peek().clone(), Some(picked.id.clone())),
            _ => self.clicked_node(hit),
        }
    }

    /// A box picked by its index in the level, as a click on it does
    ///
    /// # Arguments
    ///
    /// * `node` - The box
    fn clicked_node(self, node: usize) {
        let item = self.drawn().and_then(|d| d.scene.item_of(node));
        self.clicked(item);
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
    let level = code.level.read().name();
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
            "data-level": level,
            "data-boxes": boxes,
            "data-layout-ms": layout_ms,
            "data-draws": draws,
            CodeBoard {}
            {said}
        }
    }
}

/// The code graph's head: the trail up from the level open, the commit it was read at, a search
/// of the level's boxes, and zoom and fit
///
/// # Arguments
///
/// * `side` - Whether it heads the graph in the sidebar, whose own head holds its ×
#[component]
fn CodeHead(#[props(default)] side: bool) -> Element {
    let mut code = use_context::<CodeView>();
    let boxes = code.boxes.read().clone();
    let trail = boxes
        .as_ref()
        .map(|boxed| boxed.0.graph.trail.clone())
        .unwrap_or_default();
    let at = boxes.as_ref().map(|boxed| {
        (
            short(&boxed.0.graph.commit).to_string(),
            boxed.0.graph.branch.clone(),
        )
    });
    let last = trail.len().saturating_sub(1);
    rsx! {
        div { class: if side { "reef-app-code-bar side" } else { "reef-app-code-bar" },
            nav { class: "reef-app-code-trail", "aria-label": "Where the code graph is",
                for (n, crumb) in trail.into_iter().enumerate() {
                    if n > 0 {
                        span { class: "reef-app-code-sep", "aria-hidden": "true", "\u{203a}" }
                    }
                    if n == last {
                        strong { class: "reef-app-code-crumb", "aria-current": "page", "{crumb.label}" }
                    } else {
                        button {
                            class: "reef-app-code-crumb",
                            r#type: "button",
                            "data-level": crumb.level.name(),
                            title: "Open {crumb.label}",
                            onclick: move |_| code.open(crumb.level.clone(), None),
                            "{crumb.label}"
                        }
                    }
                }
            }
            if let Some((commit, branch)) = at {
                span { class: "reef-app-code-at", title: "The newest commit ingested on {branch}",
                    code { {commit} }
                    " on {branch}"
                }
            }
            input {
                class: "reef-app-code-search",
                r#type: "search",
                placeholder: "Find a box",
                "aria-label": "Find a box of this level",
                value: "{code.search}",
                oninput: move |event| code.search.set(event.value()),
                onkeydown: move |event| {
                    if event.key() == Key::Enter {
                        event.prevent_default();
                        code.find();
                    }
                },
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
    }
}

/// The view's keys, while the code graph has the focus: zoom, fit, and Escape letting go of the
/// item selected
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
        // an item selected is let go of first, and the plan's canvas closes what it does after
        Key::Escape if code.selected.peek().is_some() => {
            code.select(None);
            true
        }
        _ => false,
    };
    if handled {
        event.prevent_default();
        event.stop_propagation();
    }
}
