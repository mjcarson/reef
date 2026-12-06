//! The plan's canvas: its toolbar, its diagram and its sidebar, drawn by Dioxus
//!
//! What it draws comes from reef-draw, as reef-view's does: the scene (each box's size and the
//! layout), the camera (pan and zoom), the search and the charts. Its state is Dioxus's, held by
//! id: the open groups, the selection, the acceptance filter and the kinds of nodes muted
//! (C147). A newer revision of the plan
//! is drawn where the old one was, keeping all of it, and another plan remounts the canvas,
//! which [`PlanPage`](crate::app::PlanPage) keys by the plan's name. On a plan's page the docs
//! or the timeline can take the diagram's place, and any of the three the sidebar's, as its
//! [`Panes`] say (C124, C181): the diagram in the sidebar has the selected node's tabs below it.
//! Its sidebar can float free of the stage's edge as a panel over the page (C125). There it also
//! shows the node a click on a queue entry asks for, as a docs link's is shown (C144).

mod diagram;
pub mod dom;
pub mod float;
mod menu;
mod toolbar;

pub use diagram::{Diagram, Drawing, Hit, Hits, Marks, Shown, use_hits};
pub use float::DockToggle;
pub use menu::Menu;
pub use toolbar::Chip;

use crate::activity::{MainTimeline, SideTimeline};
use crate::code_graph::{MainCode, SideCode, use_code_view};
use crate::panes::{DocsSide, Main, MainDocs, Panes, Side, ToSide};
use crate::queue::{Queue, QueuePlaces, QueueSpots, spots_for};
use crate::search::{NodeAsk, Search};
use crate::side::{DiffMode, Sidebar, Tab};
use dioxus::prelude::*;
use dom::{El, Measure};
use float::{DockZone, FloatDrag, Rect, SideSlot};
use menu::NodeMenu;
use reef_draw::{Camera, Filter, KindFilter, Scene, kinds};
use reef_layout::Dir;
use reef_model::{Direction, Graph, Kind, Layout, Payload, PlanName, ViewSpec};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use toolbar::{Legend, Toolbar};

/// A plan's payload, with the name of the plan it is of, as `project/plan`
pub type Keyed = (String, Payload);

/// The narrowest the sidebar can be dragged
const SIDE_MIN_W: f64 = 240.0;
/// How far the arrow keys move the sidebar's edge
const SIDE_STEP: f64 = 32.0;

/// The event every view on the page hears when the kinds of nodes muted change, as reef-view's
/// views do (C147)
const KINDS_EVENT: &str = "reef-kinds";

/// A plan's graph, shared, and compared by identity, so a memo over it sees each new one
#[derive(Clone)]
pub struct Plan(pub Rc<Graph>);

impl PartialEq for Plan {
    /// The same graph, not an equal one
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// A tooltip to show: its markup, and the pointer it follows, in client pixels
#[derive(Debug, Clone, PartialEq)]
pub struct Tip {
    /// The tooltip's markup
    pub html: String,
    /// The pointer's x
    pub x: f64,
    /// The pointer's y
    pub y: f64,
}

/// A pointer pressed on the diagram: where, whether it has moved, and what it was pressed on
#[derive(Debug, Clone, PartialEq)]
struct Press {
    /// Where it went down, in client pixels
    x: f64,
    /// Where it went down, in client pixels
    y: f64,
    /// Whether it has moved far enough to be a pan
    moved: bool,
    /// The box, group or toggle it went down on, if any
    hit: Option<Hit>,
}

/// A view's state, shared with the toolbar and the sidebar through context
#[derive(Clone, Copy, PartialEq)]
pub struct View {
    /// The plan's name, `project/plan`, which its open groups are kept under
    name: Signal<String>,
    /// The plan drawn, once its payload has come
    pub plan: Signal<Option<Plan>>,
    /// What the view shows of it: its root or focus, its direction, and its layout
    spec: Signal<ViewSpec>,
    /// The open groups, by id
    pub expanded: Signal<HashSet<String>>,
    /// Which kinds of acceptance criteria are shown
    pub filter: Signal<Filter>,
    /// Which kinds of nodes are shown in full, the rest muted, as every view on the page shows
    pub kinds: Signal<KindFilter>,
    /// The selected node, by id
    pub selected: Signal<Option<String>>,
    /// The pan and zoom
    pub camera: Signal<Camera>,
    /// The box the pointer is over, whose lineage lights up, with the layout it is an item of:
    /// a new layout lets it go, as reef-view's does, until the pointer moves again
    pub hover: Signal<Option<(usize, u64)>>,
    /// Measures labels in the view's font, once its element is mounted
    measure: Signal<Option<Rc<Measure>>>,
    /// What is drawn now, laid out
    pub shown: Memo<Option<Shown>>,
    /// The view's element
    pub root: Signal<Option<El>>,
    /// The diagram's SVG element
    svg: Signal<Option<El>>,
    /// The stage, which holds the diagram and the sidebar
    stage: Signal<Option<El>>,
    /// The search box
    pub search_box: Signal<Option<El>>,
    /// The sidebar's width as dragged, if it was
    side_w: Signal<Option<f64>>,
    /// The pointer dragging the sidebar's edge, and whether it has moved
    side_drag: Signal<Option<(i32, bool)>>,
    /// Where the sidebar floats, in the window's pixels, or `None` while it is docked at the
    /// stage's right edge
    floating: Signal<Option<Rect>>,
    /// The pointer dragging one of the floating panel's grips, if one is
    float_drag: Signal<Option<FloatDrag>>,
    /// Whether the pointer dragging the panel's head is near enough the stage's right edge to
    /// dock it there on a drop
    dock_near: Signal<bool>,
    /// The stage's size last laid out for, to keep the view centred when it changes
    seen: Signal<(f64, f64)>,
    /// The width of the part of the diagram the sidebar left free, as last laid out or as the
    /// sidebar last changed, to keep its middle as the diagram moves between the panes (C181)
    seen_free: Signal<f64>,
    /// Whether the diagram was in the sidebar when last laid out (C181)
    seen_in_side: Signal<bool>,
    /// Whether the view has been fitted for the first time
    fitted: Signal<bool>,
    /// Whether the diagram is flashing to show where a node is
    flash: Signal<bool>,
    /// The timer that hides the scroll hint, while it shows
    hint: Signal<Option<i32>>,
    /// What is typed in the search box
    pub search: Signal<String>,
    /// Whether the search results are open
    pub results: Signal<bool>,
    /// The chart tooltip shown, if any
    pub tip: Signal<Option<Tip>>,
    /// The sidebar's tab
    pub tab: Signal<Tab>,
    /// How the Changes tab draws a revision's files, kept by the browser across nodes and pages
    pub diff_mode: Signal<DiffMode>,
    /// The node menu shown, if a right-click opened one
    pub menu: Signal<Option<Menu>>,
    /// The plan page's panes, which can show its docs in the diagram's place or the sidebar's,
    /// or none for a view in a chapter's text
    pub panes: Option<Panes>,
    /// A node to show once the diagram is drawn and fitted, as a link or the sidebar asked
    asked: Signal<Option<String>>,
}

impl View {
    /// Whether the canvas is still mounted, for a timer that may outlive it
    fn alive(self) -> bool {
        self.name.try_peek().is_ok()
    }

    /// Whether the diagram shows, in the main area or the sidebar, as it does but where the
    /// plan's docs or timeline fill the main area and the sidebar holds no graph, read by whoever
    /// draws it
    pub fn board_shown(self) -> bool {
        self.panes
            .is_none_or(|panes| panes.main() == Main::Graph || panes.side() == Side::Graph)
    }

    /// Whether the diagram shows now, in the main area or the sidebar, for an event or a timer,
    /// which draws nothing
    fn board_now(self) -> bool {
        self.panes
            .is_none_or(|panes| panes.main_now() == Main::Graph || panes.side_now() == Side::Graph)
    }

    /// Whether the diagram shows in the main area, as it does but where the plan's docs or
    /// timeline fill it, read by whoever draws it
    pub fn board_in_main(self) -> bool {
        self.panes.is_none_or(|panes| panes.main() == Main::Graph)
    }

    /// Whether the diagram shows in the sidebar now (C181), for an event or a timer, which draws
    /// nothing
    fn board_in_side_now(self) -> bool {
        self.panes
            .is_some_and(|panes| panes.side_now() == Side::Graph)
    }

    /// Whether the sidebar shows, for a node selected or for a view it holds, read by whoever
    /// draws it
    pub fn side_shown(self) -> bool {
        self.selected.read().is_some() || self.panes.is_some_and(|panes| panes.side() != Side::Node)
    }

    /// Whether the sidebar shows now, for an event or a timer, which draws nothing
    fn side_now(self) -> bool {
        self.selected.peek().is_some()
            || self
                .panes
                .is_some_and(|panes| panes.side_now() != Side::Node)
    }

    /// The plan drawn now, if one is
    pub fn graph(self) -> Option<Rc<Graph>> {
        self.plan.read().as_ref().map(|p| p.0.clone())
    }

    /// What is drawn now, laid out afresh if anything it is drawn from changed
    pub fn drawn(self) -> Option<Rc<Drawing>> {
        self.shown.read().as_ref().map(|s| s.0.clone())
    }

    /// Whether the view fills the page, where a plain wheel zooms
    fn page_mode(self) -> bool {
        self.spec.peek().layout == Layout::Page
    }

    /// The diagram's size on the page, in the main area or the sidebar, or the stage's while it
    /// shows in neither, since the diagram's element is gone then
    fn stage_size(self) -> (f64, f64) {
        let el = if self.board_now() {
            self.svg
        } else {
            self.stage
        };
        let b = el.peek().as_ref().map(dom::bounds).unwrap_or_default();
        (b.width.max(1.0), b.height.max(1.0))
    }

    /// How wide the sidebar is drawn at a stage width, as reef.css sizes it
    ///
    /// # Arguments
    ///
    /// * `w` - The stage's width
    fn side_width(self, w: f64) -> f64 {
        match *self.side_w.peek() {
            Some(px) => px.max(SIDE_MIN_W).min(w - 120.0),
            // a view filling a page has a wider sidebar, unless the window is narrow
            None if self.page_mode() && dom::viewport_width() > 900.0 => 560f64.min(w * 0.45),
            None => 400f64.min(w * 0.88),
        }
    }

    /// The part of the diagram the sidebar leaves free: all of it while the sidebar floats, or
    /// while the diagram is in the sidebar
    fn free_width(self) -> f64 {
        let (w, _) = self.stage_size();
        // the sidebar shows while a node is selected, or it holds a view, and covers the stage's
        // right only while it is docked there, never the diagram it holds itself
        if !self.side_now() || self.floating_now() || self.board_in_side_now() {
            w
        } else {
            (w - self.side_width(w)).max(w * 0.3)
        }
    }

    /// The sidebar's width for the stage's style, if it was dragged
    fn side_style(self) -> Option<String> {
        let px = *self.side_w.read();
        px.map(|px| {
            format!(
                "--reef-side-w: min({:.0}px, calc(100% - 120px))",
                px.max(SIDE_MIN_W)
            )
        })
    }

    /// Fits the whole plan in the free part of the stage, while the diagram shows
    pub fn fit(mut self) {
        if !self.board_now() {
            return;
        }
        let Some(d) = self.drawn() else { return };
        let (_, h) = self.stage_size();
        let w = self.free_width();
        self.camera.write().fit(&d.scene.out, w, h);
    }

    /// Fits the plan, or starts it at a readable size if fitting would make it too small
    fn initial_view(mut self) {
        let Some(d) = self.drawn() else { return };
        let (_, h) = self.stage_size();
        let w = self.free_width();
        self.camera.write().initial(&d.scene.out, w, h);
    }

    /// Zooms about the middle of the free part of the stage
    ///
    /// # Arguments
    ///
    /// * `factor` - How much to scale by
    pub fn zoom_center(mut self, factor: f64) {
        let (_, h) = self.stage_size();
        let w = self.free_width();
        self.camera.write().zoom_at(factor, w / 2.0, h / 2.0);
    }

    /// The stage changed size: keeps what was in the middle there, or fits for the first time
    ///
    /// The docs in the diagram's place leave the camera be, and the diagram drawn again after them
    /// finds the size it had, or keeps its middle if the window changed meanwhile. The diagram
    /// moved between the main area and the sidebar keeps what was in the middle of the part the
    /// sidebar left free in the middle of the part it leaves free now (C181).
    fn resized(mut self) {
        if !self.board_now() {
            return;
        }
        let (w, h) = self.stage_size();
        let (pw, ph) = *self.seen.peek();
        let in_side = self.board_in_side_now();
        let moved = in_side != *self.seen_in_side.peek();
        if !moved && (w - pw).abs() < 1.0 && (h - ph).abs() < 1.0 {
            return;
        }
        // a stage with no size before is fitted as a new view is, once there is a plan to fit
        if !*self.fitted.peek() {
            if self.drawn().is_some() && w > 1.0 && h > 1.0 {
                self.seen.set((w, h));
                self.seen_free.set(self.free_width());
                self.seen_in_side.set(in_side);
                self.initial_view();
                self.fitted.set(true);
            }
            return;
        }
        // moved between the panes, the free part's middle stays its middle, and resized in place,
        // the diagram's own
        let free = self.free_width();
        if moved {
            let was = *self.seen_free.peek();
            self.camera.write().recentre((was, ph), (free, h));
        } else {
            self.camera.write().recentre((pw, ph), (w, h));
        }
        self.seen.set((w, h));
        self.seen_free.set(free);
        self.seen_in_side.set(in_side);
    }

    /// Keeps the width the sidebar leaves free of the diagram in the main area, as the sidebar
    /// shows, goes, floats or is resized, for the diagram moving to the sidebar to keep its middle
    fn keep_free(mut self) {
        // only the main area's diagram, measured where it was last laid out, since a move's own
        // resize keeps the width it moved from
        if !self.board_now() || self.board_in_side_now() || *self.seen_in_side.peek() {
            return;
        }
        let free = self.free_width();
        if (free - *self.seen_free.peek()).abs() >= 0.5 {
            self.seen_free.set(free);
        }
    }

    /// Keeps the open groups, under the plan's name
    fn save(self) {
        let ids: Vec<String> = self.expanded.peek().iter().cloned().collect();
        dom::store(
            &reef_draw::plan_key(&self.name.peek()),
            &reef_draw::groups_to_stored(ids.iter().map(String::as_str)),
        );
    }

    /// Opens or closes the group shown as an item, keeping it where it is on screen
    ///
    /// # Arguments
    ///
    /// * `item` - The group's item
    pub fn toggle(mut self, item: usize) {
        let Some(d) = self.drawn() else { return };
        let Some(it) = d.scene.vis.items.get(item) else {
            return;
        };
        if !d.graph.is_group(it.node) {
            return;
        }
        // where it is now, then flip it
        let before = d.scene.out.rects[item];
        let id = d.graph.id(it.node).to_string();
        {
            let mut open = self.expanded.write();
            if !open.remove(&id) {
                open.insert(id);
            }
        }
        self.save();
        // laid out again, the group stays where it was
        let Some(now) = self.drawn() else { return };
        if let Some(after) = now.scene.item_of(it.node).map(|i| now.scene.out.rects[i]) {
            self.camera.write().keep(before, after);
        }
    }

    /// Opens every group, or closes them all, then fits the plan
    ///
    /// # Arguments
    ///
    /// * `open` - Whether to open them
    pub fn set_all(mut self, open: bool) {
        let Some(g) = self.graph() else { return };
        let ids = if open {
            (0..g.len())
                .filter(|&i| g.is_group(i))
                .map(|i| g.node(i).id.clone())
                .collect()
        } else {
            HashSet::new()
        };
        self.expanded.set(ids);
        self.save();
        self.fit();
    }

    /// Closes the node menu, giving the keyboard back to the view
    pub fn close_menu(mut self) {
        if self.menu.peek().is_some() {
            self.menu.set(None);
        }
        if let Some(el) = self.root.peek().as_ref() {
            dom::focus(el);
        }
    }

    /// The id of the node an item of the drawing shows
    ///
    /// # Arguments
    ///
    /// * `item` - The item
    fn item_id(self, item: usize) -> Option<String> {
        self.drawn().and_then(|d| {
            d.scene
                .vis
                .items
                .get(item)
                .map(|it| d.graph.id(it.node).to_string())
        })
    }

    /// Selects a node, or none
    ///
    /// A node selected shows its tabs in the sidebar, in place of the docs or the timeline it
    /// holds, or below the graph it holds.
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    pub fn select(mut self, id: Option<String>) {
        if id.is_some()
            && let Some(panes) = self.panes
        {
            panes.show_tabs(true);
        }
        if *self.selected.peek() != id {
            self.selected.set(id);
        }
    }

    /// Closes what the sidebar shows last: the selected node's tabs below the graph it holds,
    /// leaving the graph, or else the whole sidebar, as Escape and a node's × do
    pub fn close_side(self) {
        // the graph in the sidebar stays while only its node's tabs close
        let split = self.board_in_side_now() && self.selected.peek().is_some();
        if split {
            self.select(None);
            return;
        }
        self.close_sidebar();
    }

    /// Closes the sidebar: the node selected is let go, and the view it holds closes
    pub fn close_sidebar(self) {
        if let Some(panes) = self.panes {
            panes.close_side();
        }
        self.select(None);
    }

    /// Shows a node: opens the groups hiding it, selects it and pans to it, in the main area or
    /// the sidebar, wherever the diagram is
    ///
    /// While the diagram shows in neither it is only selected, so the diagram's camera and open
    /// groups stay as they were.
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    pub fn goto(mut self, id: &str) {
        let (Some(g), Some(d)) = (self.graph(), self.drawn()) else {
            return;
        };
        // with the diagram in neither pane, it is left be
        if !self.board_now() {
            if g.index_of(id).is_some() {
                self.results.set(false);
                self.select(Some(id.to_string()));
            }
            return;
        }
        let Some(node) = g.index_of(id) else { return };
        // a node hidden in a collapsed group opens it, up to the view's root
        if d.scene.own_item(node).is_none() {
            {
                let mut open = self.expanded.write();
                for a in g.ancestors(node) {
                    if Some(a) == d.root {
                        break;
                    }
                    open.insert(g.node(a).id.clone());
                }
            }
            self.save();
        }
        self.results.set(false);
        self.select(Some(id.to_string()));
        self.center_on(node);
    }

    /// Shows a node in the diagram, bringing the diagram back to the main area first if it shows
    /// in neither pane
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    pub fn show_in_diagram(mut self, id: &str) {
        match self.panes {
            // shown once the diagram is drawn again and has its size
            Some(panes) if !self.board_now() => {
                self.select(Some(id.to_string()));
                self.asked.set(Some(id.to_string()));
                panes.set_main(Main::Graph);
            }
            _ => self.goto(id),
        }
    }

    /// Lets go of what the diagram had under the pointer, its menu and its search's results, as
    /// it goes from both panes
    fn let_go(mut self) {
        if self.hover.peek().is_some() {
            self.hover.set(None);
        }
        if self.tip.peek().is_some() {
            self.tip.set(None);
        }
        if self.menu.peek().is_some() {
            self.menu.set(None);
        }
        if *self.results.peek() {
            self.results.set(false);
        }
    }

    /// Centres a node in the free part of the stage, and flashes the diagram
    ///
    /// # Arguments
    ///
    /// * `node` - The node's index
    fn center_on(mut self, node: usize) {
        let Some(d) = self.drawn() else { return };
        let Some(item) = d.scene.item_of(node) else {
            return;
        };
        let (_, h) = self.stage_size();
        let w = self.free_width();
        self.camera.write().center_on(d.scene.out.rects[item], w, h);
        // the flash fades once its animation is done
        self.flash.set(true);
        let mut flash = self.flash;
        dom::later(900, move || {
            let _ = flash.try_write().map(|mut f| *f = false);
        });
    }

    /// Opens or closes the selected group, opening the groups hiding it first
    pub fn toggle_selected(self) {
        let (Some(g), Some(d), Some(id)) =
            (self.graph(), self.drawn(), self.selected.peek().clone())
        else {
            return;
        };
        let Some(node) = g.index_of(&id) else { return };
        match d.scene.own_item(node) {
            Some(item) => self.toggle(item),
            None => {
                self.goto(&id);
                if let Some(item) = self.drawn().and_then(|d| d.scene.item_of(node)) {
                    self.toggle(item);
                }
            }
        }
    }

    /// Shows or hides a kind of acceptance criteria, in every view
    ///
    /// # Arguments
    ///
    /// * `k` - The kind
    pub fn toggle_kind(mut self, k: Kind) {
        let f = self.filter.peek().toggled(k);
        dom::store(Filter::STORAGE_KEY, &f.to_stored());
        self.filter.set(f);
    }

    /// Mutes or shows a kind of nodes, in every view on the page (C147)
    ///
    /// # Arguments
    ///
    /// * `key` - The kind's key, such as `feature`
    pub fn toggle_shown_kind(mut self, key: &str) {
        // kept for every view, and the other views on the page told to follow
        let f = self.kinds.peek().toggled(key);
        dom::store(KindFilter::STORAGE_KEY, &f.to_stored());
        self.kinds.set(f);
        dom::fire(KINDS_EVENT);
    }

    /// Draws the Changes tab's files as the semantic view or the classic one, and keeps the pick
    ///
    /// # Arguments
    ///
    /// * `mode` - How to draw them
    pub fn set_diff_mode(mut self, mode: DiffMode) {
        dom::store(DiffMode::STORAGE_KEY, mode.key());
        self.diff_mode.set(mode);
    }

    /// Shows or leaves full screen
    pub fn fullscreen(self) {
        if let Some(el) = self.root.peek().as_ref() {
            dom::toggle_fullscreen(el);
        }
    }

    /// Shows the scroll hint for a moment
    fn flash_hint(mut self) {
        if let Some(t) = self.hint.take() {
            dom::cancel(t);
        }
        // shown until the timer hides it
        let mut hint = self.hint;
        let timer = dom::later(1400, move || {
            let _ = hint.try_write().map(|mut h| *h = None);
        });
        self.hint.set(Some(timer.unwrap_or(0)));
    }

    /// Where a client point is on the stage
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

    /// Sets the sidebar's width from where its edge was dragged to, as reef.css bounds it
    ///
    /// # Arguments
    ///
    /// * `px` - The width, or `None` for the stylesheet's
    fn set_side_w(mut self, px: Option<f64>) {
        self.side_w.set(px.map(|px| px.max(SIDE_MIN_W)));
    }

    /// Keeps the sidebar's width as drawn now, for the next view
    fn save_side_w(self) {
        let (w, _) = self.stage_size();
        let px = self.side_width(w);
        dom::store(reef_draw::side_w_key(self.page_mode()), &format!("{px:.0}"));
    }
}

/// What the app shows of every plan: all of it, filling the stage
fn whole_plan() -> ViewSpec {
    ViewSpec {
        layout: Layout::Page,
        ..ViewSpec::default()
    }
}

/// The plan's canvas: its toolbar, diagram, legend and sidebar, and a node's menu
///
/// Keyed by the plan's name, so another plan starts it afresh, while each newer revision of the
/// same plan is drawn in place. It shows the whole plan filling the stage, or what a
/// ```` ```reef ```` fence asks for, inline in a chapter's text at the fence's height.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `payload` - The plan's payload, as it is read and read again, named for its plan
/// * `changes` - How many changes to the plan have come, which the editor reads the node again on
/// * `spec` - What a fence asks the view to show, or `None` for the whole plan filling the stage
/// * `select` - A node to show once the plan is first drawn, as a link to it asks
/// * `panes` - The plan page's panes, which show its docs in the diagram's place or the
///   sidebar's, or `None` for a view in a chapter's text
#[component]
pub fn Canvas(
    project: String,
    plan: String,
    payload: Resource<Result<Keyed, ServerFnError>>,
    changes: ReadSignal<u64>,
    #[props(default)] spec: Option<ViewSpec>,
    #[props(default)] select: Option<String>,
    #[props(default)] panes: Option<Panes>,
) -> Element {
    let name = format!("{project}/{plan}");
    let mut view = use_view(name.clone(), spec, panes, select);
    // the code of the plan's branch as a graph, which the plan's page shows in either pane
    // (C194), read only once it shows
    use_code_view(project.clone(), plan.clone(), panes);
    // whether the sidebar is docked, and the cursor a floating one's drag shows, as memos so a
    // drag's every move draws only the panel again
    let docked = use_memo(move || view.floating.read().is_none());
    let float_cursor = use_memo(move || (*view.float_drag.read()).map(|drag| drag.cursor()));
    // the plan's comment threads, which the toolbar counts and the sidebar shows
    let (threads_project, threads_plan) = (project.clone(), plan.clone());
    crate::side::threads::use_threads(
        use_signal(move || threads_project).into(),
        use_signal(move || threads_plan).into(),
    );
    // each queued node's spot, from the page's queue walked with the plan this canvas draws,
    // none for a canvas of another plan (C158)
    let queue = try_use_context::<QueuePlaces>();
    let named = PlanName::new(project.clone(), plan.clone()).ok();
    let spots = use_memo(move || {
        let Some(graph) = view.graph() else {
            return HashMap::new();
        };
        match queue {
            Some(QueuePlaces(queue)) => spots_for(queue.read().as_ref(), named.as_ref(), &graph),
            None => HashMap::new(),
        }
    });
    use_context_provider(|| QueueSpots(spots.into()));
    // take each payload of this plan as it comes, built into its graph
    use_effect(move || take(view, &payload.read()));
    // fit the view once there is a plan and a stage to fit it in
    use_effect(move || {
        let _ = view.shown.read();
        if !*view.fitted.peek() {
            view.resized();
        }
    });
    // and once it is fitted, or drawn again after the docs were in its place, show the node a
    // link or the sidebar asked for, if the plan has it
    use_effect(move || {
        let fitted = *view.fitted.read();
        let _ = view.svg.read();
        let Some(id) = view.asked.read().clone() else {
            return;
        };
        if !fitted || !view.board_now() {
            return;
        }
        if view.graph().is_some_and(|g| g.index_of(&id).is_some()) {
            view.asked.set(None);
            view.goto(&id);
        }
    });
    // a queue entry clicked shows its node, on the plan page's own canvas alone, since a fence
    // drawn in its docs finds the same queue (C144)
    let queue = try_use_context::<Queue>();
    use_effect(move || {
        let Some(queue) = queue.filter(|_| view.panes.is_some()) else {
            return;
        };
        let Some(node) = queue.take_shown() else {
            return;
        };
        // an entry of another plan shows nothing, and goto passes over an id the plan lacks
        if node.plan.to_string() == *view.name.peek() {
            view.goto(&node.id);
        }
    });
    // the plan page's own canvas is where its bar's search hands the focus back to on Escape
    // (C182)
    let search = try_use_context::<Search>();
    use_effect(move || {
        let Some(search) = search.filter(|_| view.panes.is_some()) else {
            return;
        };
        let root = view.root.read().clone();
        let mut canvas = search.canvas;
        canvas.set(root);
    });
    // a search hit picked shows its node, at the tab it names, on the plan page's own canvas
    // alone, as a queue entry's click does (C173)
    let asked = try_use_context::<NodeAsk>();
    use_effect(move || {
        let Some(asked) = asked.filter(|_| view.panes.is_some()) else {
            return;
        };
        let Some(shown) = asked.take() else {
            return;
        };
        view.goto(&shown.id);
        if let Some(tab) = shown.tab {
            let mut open = view.tab;
            open.set(tab);
        }
    });
    // the sidebar showing, going, floating or resized changes the part of the main area's
    // diagram it leaves free, which a move to the sidebar keeps the middle of (C181)
    use_effect(move || {
        let _ = view.side_shown();
        let _ = view.floating.read();
        let _ = view.side_w.read();
        view.keep_free();
    });
    // the diagram gone from both panes lets go of what it had under the pointer
    use_effect(move || {
        if !view.board_shown() {
            view.let_go();
        }
    });
    // leaving full screen, or entering it, fits the view once the new size settles
    use_hook(move || {
        Rc::new(dom::on_document("fullscreenchange", move || {
            dom::later(60, move || {
                if view.alive() {
                    view.fit();
                }
            });
        }))
    });
    // the drawing and the toolbar's state, a fence's view drawn at its height in the text, and
    // no toolbar while the docs or the timeline are in the diagram's place, even with the
    // diagram in the sidebar
    let drawn = view.drawn();
    let board = view.board_in_main();
    let page = view.spec.read().layout == Layout::Page;
    let height = match page {
        true => None,
        false => Some(format!(
            "height: {}",
            view.spec.read().height.as_deref().unwrap_or("70vh")
        )),
    };
    // the sidebar docked takes the stage's right, which a floating one leaves free, and a
    // floating one's drag keeps its grip's cursor wherever the pointer goes
    let docked = docked();
    let float_cursor = float_cursor();
    let classes = format!(
        "reef{} reef-mounted reef-app-graph{}{}{}",
        if page { " reef-page" } else { "" },
        if view.side_shown() && docked {
            " reef-has-side"
        } else {
            ""
        },
        if view.side_drag.read().is_some() {
            " reef-resizing"
        } else {
            ""
        },
        if float_cursor.is_some() {
            " reef-float-drag"
        } else {
            ""
        },
    );
    let style = [
        height,
        float_cursor.map(|c| format!("--reef-drag-cursor: {c}")),
    ]
    .into_iter()
    .flatten()
    .reduce(|a, b| format!("{a}; {b}"));
    let boxes = drawn.as_ref().map(|d| d.scene.vis.items.len().to_string());
    let layout_ms = drawn.as_ref().map(|d| format!("{:.1}", d.ms));
    let draws = drawn.as_ref().map(|d| d.draws.to_string());
    // the kinds of nodes muted, by a class each on the root, which reef.css fades them by, so
    // muting lays nothing out again (C147)
    let mut classes = classes;
    if let Some(g) = view.graph() {
        for key in view.kinds.read().muted(&kinds::of_plan(&g)) {
            classes.push_str(&format!(" reef-mute-{key}"));
        }
    }
    // what is said over the view until its plan is drawn: over the stage for the whole plan,
    // and inside the view for a fence's, which sits in a chapter's text
    let note = match &*payload.read() {
        Some(Err(error)) => rsx! {
            p { class: "reef-app-error reef-app-over", "Reading the plan failed: {error}" }
        },
        None => rsx! {
            p { class: "reef-app-muted reef-app-over", "Loading the plan…" }
        },
        Some(Ok(_)) => rsx! {},
    };
    rsx! {
        div {
            class: "{classes}",
            style,
            tabindex: "0",
            "data-boxes": boxes,
            "data-layout-ms": layout_ms,
            "data-draws": draws,
            onmounted: move |event| mounted(view, &event.data()),
            onkeydown: move |event| keyed(view, event),
            if board {
                Toolbar {}
            }
            Stage { changes, project: project.clone(), plan: plan.clone() }
            ChartTip {}
            NodeMenu { project: project.clone(), plan: plan.clone() }
            if !page {
                {note.clone()}
            }
        }
        if page {
            {note}
        }
    }
}

/// Makes a view's state, provided to everything the canvas holds
///
/// # Arguments
///
/// * `name` - The plan's name, `project/plan`
/// * `spec` - What a fence asks the view to show, or `None` for the whole plan
/// * `panes` - The plan page's panes, or `None` for a view in a chapter's text
/// * `select` - A node to show once the plan is first drawn, as a link to it asks
fn use_view(
    name: String,
    spec: Option<ViewSpec>,
    panes: Option<Panes>,
    select: Option<String>,
) -> View {
    // the signals, each starting as a newly mounted view's does
    let name = use_signal(|| name);
    let plan = use_signal(|| None::<Plan>);
    let spec = use_signal(move || spec.unwrap_or_else(whole_plan));
    let expanded = use_signal(HashSet::<String>::new);
    let mut filter = use_signal(Filter::default);
    let mut kinds = use_signal(KindFilter::default);
    let measure = use_signal(|| None::<Rc<Measure>>);
    let mut side_w = use_signal(|| None);
    let mut floating = use_signal(|| None::<Rect>);
    let mut diff_mode = use_signal(|| DiffMode::Semantic);
    // only the plan's page floats its sidebar
    let floats = panes.is_some();
    // what the browser keeps is read once the page is live, since the server's HTML had none of it
    use_effect(move || {
        if let Some(stored) = dom::load(Filter::STORAGE_KEY) {
            filter.set(Filter::from_stored(&stored));
        }
        if let Some(stored) = dom::load(KindFilter::STORAGE_KEY) {
            kinds.set(KindFilter::from_stored(&stored));
        }
        if let Some(px) = dom::load(reef_draw::side_w_key(true)).and_then(|w| w.parse().ok()) {
            side_w.set(Some(px));
        }
        if let Some(rect) = float::load().filter(|_| floats) {
            floating.set(Some(rect));
        }
        if let Some(stored) = dom::load(DiffMode::STORAGE_KEY) {
            diff_mode.set(DiffMode::from_stored(&stored));
        }
    });
    // another view on the page muting or showing a kind of nodes is followed (C147)
    use_hook(move || {
        Rc::new(dom::on_document(KINDS_EVENT, move || {
            // a view let go of hears nothing, and one that made the change has it already
            if kinds.try_peek().is_err() {
                return;
            }
            let f = dom::load(KindFilter::STORAGE_KEY).map_or_else(KindFilter::default, |stored| {
                KindFilter::from_stored(&stored)
            });
            if *kinds.peek() != f {
                kinds.set(f);
            }
        }))
    });
    // how many layouts the view has done, which the page shows as `data-draws`
    let draws = use_hook(|| Rc::new(Cell::new(0u64)));
    // what is drawn: laid out again when the plan, the open groups, the filter or the font change
    let shown = use_memo(move || {
        let plan = plan.read().clone()?;
        let measure = measure.read().clone()?;
        let spec = spec.read();
        let g = &plan.0;
        let root = spec.root_id().and_then(|id| g.index_of(id));
        let dir = if spec.direction == Direction::LR {
            Dir::LR
        } else {
            Dir::TB
        };
        let open: HashSet<usize> = expanded
            .read()
            .iter()
            .filter_map(|id| g.index_of(id))
            .collect();
        // time the layout, as reef-view does, and count it
        let started = dom::now();
        let scene = Scene::build(
            g,
            root,
            spec.focus.is_some(),
            &open,
            &filter.read(),
            dir,
            &|s| measure.width(s),
        );
        draws.set(draws.get() + 1);
        Some(Shown(Rc::new(Drawing {
            graph: g.clone(),
            scene,
            rows: Vec::new(),
            inlined: Default::default(),
            marks: Default::default(),
            dir,
            root,
            ms: dom::now() - started,
            draws: draws.get(),
        })))
    });
    let view = View {
        name,
        plan,
        spec,
        expanded,
        filter,
        kinds,
        selected: use_signal(|| None),
        camera: use_signal(Camera::default),
        hover: use_signal(|| None),
        measure,
        shown,
        root: use_signal(|| None),
        svg: use_signal(|| None),
        stage: use_signal(|| None),
        search_box: use_signal(|| None),
        side_w,
        side_drag: use_signal(|| None),
        floating,
        float_drag: use_signal(|| None),
        dock_near: use_signal(|| false),
        seen: use_signal(|| (0.0, 0.0)),
        seen_free: use_signal(|| 0.0),
        seen_in_side: use_signal(|| false),
        fitted: use_signal(|| false),
        flash: use_signal(|| false),
        hint: use_signal(|| None),
        search: use_signal(String::new),
        results: use_signal(|| false),
        tip: use_signal(|| None),
        tab: use_signal(|| Tab::Details),
        menu: use_signal(|| None),
        diff_mode,
        panes,
        asked: use_signal(move || select),
    };
    use_context_provider(|| view);
    view
}

/// Takes a payload of the view's plan into it, built into its graph
///
/// The first one opens the groups saved for the plan, or the view's own. A selected node a
/// newer revision lacks is let go.
///
/// # Arguments
///
/// * `view` - The view
/// * `payload` - The payload read last, if one has come
fn take(mut view: View, payload: &Option<Result<Keyed, ServerFnError>>) {
    // a payload that failed or hasn't come yet, or is still another plan's, leaves the view be
    let Some(Ok((name, payload))) = payload else {
        return;
    };
    if *name != *view.name.peek() {
        return;
    }
    // build it, warning of anything wrong, which doesn't stop it drawing
    let (g, problems) = Graph::build(payload.nodes.clone());
    for problem in problems {
        dom::warn(&format!("reef: {problem}"));
    }
    let g = Rc::new(g);
    // the first revision opens the groups saved for the plan, else its view's
    if view.plan.peek().is_none() {
        let saved = dom::load(&reef_draw::plan_key(&view.name.peek()))
            .and_then(|s| reef_draw::groups_from_stored(&s));
        let ids: HashSet<String> = match saved {
            Some(ids) => ids.into_iter().collect(),
            None => view
                .spec
                .peek()
                .initial_expanded(&g)
                .into_iter()
                .map(|i| g.node(i).id.clone())
                .collect(),
        };
        view.expanded.set(ids);
    }
    // a node the revision lacks can't stay selected
    let gone = view
        .selected
        .peek()
        .as_ref()
        .is_some_and(|id| g.index_of(id).is_none());
    if gone {
        view.selected.set(None);
    }
    view.plan.set(Some(Plan(g)));
}

/// The view's element is in the page: measure its font, from now on
///
/// # Arguments
///
/// * `view` - The view
/// * `data` - The element as Dioxus mounted it
fn mounted(mut view: View, data: &MountedData) {
    let Some(el) = dom::mounted(data) else { return };
    view.measure.set(Some(Rc::new(Measure::new(&el))));
    view.root.set(Some(el));
}

/// What keeps the keys typed in it: a text box, a text area, a select or an editable element
pub(crate) const FIELDS: &str =
    "input, textarea, select, [contenteditable]:not([contenteditable='false'])";

/// The view's keys, while it has the focus: zoom, fit, full screen, search, and letting go
///
/// A key typed in a field inside the view, such as the sidebar's comment box, is left to it, and
/// so is one pressed reading the plan's docs or its timeline, or while the diagram shows in
/// neither pane, but Escape.
///
/// # Arguments
///
/// * `view` - The view
/// * `event` - The key pressed
fn keyed(view: View, event: KeyboardEvent) {
    // a key typed in a field is the field's, so the view's keys answer only outside one
    let target = dom::target(&*event.data());
    if target
        .as_ref()
        .is_some_and(|el| dom::closest(el, FIELDS).is_some())
    {
        return;
    }
    // a key held with Ctrl, Cmd or Alt is the browser's
    let mods = event.modifiers();
    if mods.ctrl() || mods.meta() || mods.alt() {
        return;
    }
    // a key pressed in the docs' text, outside a view of their own, or in the timeline, is the
    // page's, as is any while the diagram shows in neither pane, but Escape, which closes what it
    // always does
    let reading = !view.board_now()
        || target.as_ref().is_some_and(|el| {
            (dom::closest(el, ".reef-app-book").is_some()
                && dom::closest(el, ".reef-app-fence").is_none())
                || dom::closest(el, ".reef-app-activity").is_some()
        });
    if reading && event.key() != Key::Escape {
        return;
    }
    let handled = match event.key() {
        Key::Character(c) => match c.as_str() {
            "+" | "=" => {
                view.zoom_center(1.25);
                true
            }
            "-" | "_" => {
                view.zoom_center(0.8);
                true
            }
            "0" => {
                view.fit();
                true
            }
            "f" => {
                view.fullscreen();
                true
            }
            // a view of its own searches in its toolbar, and the plan page's canvas, which has
            // none, leaves `/` to the page, whose bar searches (C182)
            "/" => match view.search_box.peek().as_ref() {
                Some(el) => {
                    dom::focus(el);
                    true
                }
                None => false,
            },
            _ => false,
        },
        Key::Escape => {
            // an open menu closes first, and the sidebar after, its docs or its node
            if view.menu.peek().is_some() {
                view.close_menu();
            } else {
                view.close_side();
            }
            true
        }
        _ => false,
    };
    if handled {
        event.prevent_default();
        event.stop_propagation();
    }
}

/// The stage: the diagram, or the plan's docs, timeline or code in its place, the corner button that
/// moves it to the sidebar, the sidebar, docked with its edge or floating, where a floating one
/// docks, the legend and the scroll hint
///
/// # Arguments
///
/// * `changes` - How many changes to the plan have come
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[component]
fn Stage(changes: ReadSignal<u64>, project: String, plan: String) -> Element {
    let view = use_context::<View>();
    // the stage's width as it was last laid out, which keeps a chapter bar opened over the
    // graph from the sidebar's docs inside the stage (C179)
    let mut stage_w = use_signal(|| None::<f64>);
    let style = [
        view.side_style(),
        stage_w().map(|w| format!("--reef-stage-w: {w:.0}px")),
    ]
    .into_iter()
    .flatten()
    .reduce(|a, b| format!("{a}; {b}"));
    // the diagram, or the docs or the timeline in its place, a fence's view drawing the diagram
    let board = view.board_in_main();
    let main = match view.panes.map(|panes| (panes, panes.main())) {
        Some((panes, Main::Timeline)) => rsx! {
            MainTimeline { panes, project: project.clone(), plan: plan.clone(), changes }
        },
        Some((panes, Main::Docs)) => rsx! {
            MainDocs { panes, project: project.clone(), plan: plan.clone(), changes }
        },
        Some((_, Main::Code)) => rsx! {
            MainCode {}
        },
        _ => rsx! {
            Board {}
        },
    };
    // the view the sidebar holds, the graph with the selected node's tabs below it, or the
    // node's tabs alone, in place of the docs or the timeline while they are picked, or no
    // sidebar (C181)
    let selected = view.selected.read().clone();
    let held = view
        .panes
        .map(|panes| (panes, panes.side(), panes.tabs() && selected.is_some()));
    let side = match (held, selected) {
        (Some((_, Side::Graph, _)), id) => rsx! {
            SideGraph { id, project: project.clone(), plan: plan.clone(), changes }
        },
        (Some((panes, Side::Docs, false)), _) => rsx! {
            DocsSide { panes, project: project.clone(), plan: plan.clone(), changes }
        },
        (Some((panes, Side::Timeline, false)), _) => rsx! {
            SideTimeline { panes, project: project.clone(), plan: plan.clone(), changes }
        },
        (Some((_, Side::Code, false)), _) => rsx! {
            SideCode {}
        },
        (_, Some(id)) => rsx! {
            Sidebar { id, project: project.clone(), plan: plan.clone(), changes }
        },
        (_, None) => rsx! {},
    };
    rsx! {
        div {
            class: "reef-stage",
            style,
            onmounted: move |event| {
                let mut stage = view.stage;
                stage.set(dom::mounted(&event.data()));
            },
            // the window changing size brings a floating sidebar back inside it, and the stage's
            // new width is kept for its style
            onresize: move |event| {
                view.keep_float_in();
                if let Ok(size) = event.data().get_border_box_size()
                    && stage_w.peek().is_none_or(|w| (w - size.width).abs() >= 0.5)
                {
                    stage_w.set(Some(size.width));
                }
            },
            {main}
            // on a plan's page, the corner button that moves what the main area shows to the
            // sidebar
            if let Some(panes) = view.panes {
                ToSide { panes }
            }
            SideSlot { {side} }
            Grip {}
            DockZone {}
            if board {
                Legend {}
                div { class: if view.hint.read().is_some() { "reef-hint on" } else { "reef-hint" },
                    if view.page_mode() {
                        "Scroll to zoom · drag to pan"
                    } else {
                        "Ctrl + scroll to zoom · drag to pan"
                    }
                }
            }
        }
    }
}

/// The graph in the sidebar (C181): its head, with zoom and fit, the diagram, and the selected
/// node's tabs below it
///
/// The diagram is the main area's own [`Board`], so it pans, zooms and selects as it does there,
/// and the view's camera, open groups and selection carry over as it moves between them. Its ×
/// closes the whole sidebar, and the node's own × its tabs alone.
///
/// # Arguments
///
/// * `id` - The selected node, whose tabs show below the diagram, if one is
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `changes` - How many changes to the plan have come
#[component]
fn SideGraph(
    id: Option<String>,
    project: String,
    plan: String,
    changes: ReadSignal<u64>,
) -> Element {
    let view = use_context::<View>();
    // a node selected splits the sidebar, the diagram above its tabs
    let class = if id.is_some() {
        "reef-side reef-app-side-graph split"
    } else {
        "reef-side reef-app-side-graph"
    };
    rsx! {
        aside { class,
            div { class: "reef-app-side-head",
                strong { class: "reef-app-side-title", "Graph" }
                div {
                    class: "reef-app-side-zoom",
                    role: "group",
                    "aria-label": "Zoom the graph",
                    button {
                        class: "reef-button",
                        "data-act": "side-out",
                        title: "Zoom out ( - )",
                        onclick: move |_| view.zoom_center(0.8),
                        "−"
                    }
                    button {
                        class: "reef-button",
                        "data-act": "side-in",
                        title: "Zoom in ( + )",
                        onclick: move |_| view.zoom_center(1.25),
                        "+"
                    }
                    button {
                        class: "reef-button",
                        "data-act": "side-fit",
                        title: "Fit to view ( 0 )",
                        onclick: move |_| view.fit(),
                        "Fit"
                    }
                }
                DockToggle {}
                button {
                    class: "reef-close",
                    "data-act": "close",
                    title: "Close the sidebar",
                    onclick: move |_| view.close_sidebar(),
                    "×"
                }
            }
            div { class: "reef-app-side-board",
                Board {}
            }
            if let Some(id) = id {
                Sidebar { id, project, plan, changes }
            }
        }
    }
}

/// The diagram's SVG: pan, pinch, wheel, clicks, right-clicks and hover, over the diagram itself
#[component]
fn Board() -> Element {
    let mut view = use_context::<View>();
    // what each box's own handlers say the pointer is on, and the pointers down
    let hits = use_hits();
    let mut press = use_signal(|| None::<Press>);
    // what the last press landed on: the SVG holds the pointer from the press, so the browser
    // sends the click and double-click that follow it to the SVG, not to the box
    let mut last_hit = use_signal(|| None::<Hit>);
    let mut pointers = use_signal(Vec::<(i32, f64, f64)>::new);
    let mut pinch = use_signal(|| None::<f64>);
    let mut panning = use_signal(|| false);
    // the arrows' marker, named as reef-view names a view's; the page holds one canvas, and the
    // name must be the server's too, or the arrows would point at a marker hydration never made
    let uid = "app".to_string();
    let sel = use_memo(move || {
        let id = view.selected.read().clone()?;
        let d = view.shown.read().clone()?;
        d.0.graph.index_of(&id).and_then(|n| d.0.scene.item_of(n))
    });
    let lit = use_memo(move || {
        let (item, at) = (*view.hover.read())?;
        let d = view.shown.read().clone()?;
        (d.0.draws == at && item < d.0.scene.vis.items.len()).then(|| d.0.scene.lineage(item))
    });
    // the items the bar's who and when filters light, on the plan's own canvas alone, a group
    // drawn lit for any node in it lit, the rest faded while any filter is typed (C183)
    let search = try_use_context::<Search>().filter(|_| view.panes.is_some());
    let sifted = use_memo(move || {
        let lit = search?.lit.read().clone()?;
        let d = view.shown.read().clone()?;
        let (g, items) = (&d.0.graph, &d.0.scene.vis.items);
        let is_lit = |n: usize| lit.contains(g.id(n));
        let sifted = (0..items.len())
            .filter(|&i| {
                let item = &items[i];
                let group = item.open || item.collapsed;
                is_lit(item.node) || (group && g.descendants(item.node).into_iter().any(is_lit))
            })
            .collect::<HashSet<usize>>();
        Some(sifted)
    });
    let class = format!(
        "reef-svg{}{}{}{}",
        if lit.read().is_some() {
            " reef-dim"
        } else {
            ""
        },
        if sifted.read().is_some() {
            " reef-sift"
        } else {
            ""
        },
        if panning() { " reef-panning" } else { "" },
        if (view.flash)() { " reef-flash" } else { "" },
    );
    let transform = view.camera.read().transform();
    rsx! {
        svg {
            class: "{class}",
            xmlns: "http://www.w3.org/2000/svg",
            role: "img",
            "aria-label": "Plan diagram",
            onmounted: move |event| {
                let mut svg = view.svg;
                svg.set(dom::mounted(&event.data()));
            },
            onresize: move |_| view.resized(),
            onpointerdown: move |event| {
                let (x, y) = point(&event);
                let id = event.pointer_id();
                // a mouse presses with its main button alone, though what another button
                // landed on is kept for the node menu a right-click opens
                if event.pointer_type() == "mouse" && event.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) {
                    last_hit.set(hits.take_press());
                    return;
                }
                if let Some(svg) = view.svg.peek().as_ref() {
                    dom::capture(svg, id);
                }
                pointers.with_mut(|p| {
                    p.retain(|q| q.0 != id);
                    p.push((id, x, y));
                });
                let hit = hits.take_press();
                last_hit.set(hit);
                if pointers.peek().len() == 1 {
                    press.set(Some(Press { x, y, moved: false, hit }));
                } else {
                    press.set(None);
                    pinch.set(None);
                }
            },
            onpointermove: move |event| {
                let (x, y) = point(&event);
                let id = event.pointer_id();
                // the box the pointer moved over, if it said so
                let over = hits.take_over();
                let Some(at) = pointers.peek().iter().position(|p| p.0 == id) else {
                    // with nothing pressed, the box under the pointer lights its lineage
                    let now = over.zip(view.drawn().map(|d| d.draws));
                    if *view.hover.peek() != now {
                        view.hover.set(now);
                    }
                    return;
                };
                let (_, px, py) = pointers.peek()[at];
                pointers.write()[at] = (id, x, y);
                // two pointers pinch to zoom about their middle
                if pointers.peek().len() >= 2 {
                    let (a, b) = (pointers.peek()[0], pointers.peek()[1]);
                    let d = ((a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt();
                    let (mx, my) = view.local((a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0);
                    if let Some(prev) = *pinch.peek()
                        && prev > 0.0
                    {
                        view.camera.write().zoom_at(d / prev, mx, my);
                    }
                    pinch.set(Some(d));
                    return;
                }
                // one pointer pans, once it has moved past a click's wobble
                let Some(mut p) = press.peek().clone() else {
                    return;
                };
                if !p.moved && ((x - p.x).powi(2) + (y - p.y).powi(2)).sqrt() > 4.0 {
                    p.moved = true;
                    press.set(Some(p.clone()));
                    panning.set(true);
                }
                if p.moved {
                    let mut cam = view.camera.write();
                    cam.tx += x - px;
                    cam.ty += y - py;
                }
            },
            onpointerup: move |event| released(view, event.pointer_id(), false, press, pointers, pinch, panning),
            onpointercancel: move |event| released(view, event.pointer_id(), true, press, pointers, pinch, panning),
            onpointerleave: move |_| {
                if view.hover.peek().is_some() {
                    view.hover.set(None);
                }
            },
            oncontextmenu: move |event| {
                // a right-click on a box, a group or its head opens its node's menu in place
                // of the browser's, while one on nothing leaves the browser's alone
                let Some(Hit::Item(item) | Hit::Toggle(item)) = *last_hit.peek() else {
                    return;
                };
                let Some(id) = view.item_id(item) else {
                    return;
                };
                event.prevent_default();
                let c = event.client_coordinates();
                view.menu.set(Some(Menu { id, x: c.x, y: c.y }));
            },
            ondoubleclick: move |_| {
                // a collapsed box opens; its toggle already did on the press
                if let Some(Hit::Item(item)) = *last_hit.peek()
                    && view.drawn().is_some_and(|d| d.scene.vis.items.get(item).is_some_and(|it| it.collapsed))
                {
                    view.toggle(item);
                }
            },
            onwheel: move |event| {
                let mods = event.modifiers();
                // in a page of text, a plain wheel scrolls the page, and says how to zoom
                let fullscreen = view.root.peek().as_ref().is_some_and(dom::is_fullscreen);
                if !(mods.ctrl() || mods.meta() || view.page_mode() || fullscreen) {
                    view.flash_hint();
                    return;
                }
                event.prevent_default();
                let dy = match event.delta() {
                    dioxus::html::geometry::WheelDelta::Pixels(v) => v.y,
                    dioxus::html::geometry::WheelDelta::Lines(v) => v.y * 16.0,
                    dioxus::html::geometry::WheelDelta::Pages(v) => v.y * 400.0,
                }
                .clamp(-120.0, 120.0);
                let c = event.client_coordinates();
                let (sx, sy) = view.local(c.x, c.y);
                view.camera.write().zoom_at((-dy * 0.004).exp(), sx, sy);
            },
            defs {
                marker {
                    id: "reef-arrow-{uid}",
                    view_box: "0 0 10 10",
                    ref_x: "9",
                    ref_y: "5",
                    marker_units: "userSpaceOnUse",
                    marker_width: "9",
                    marker_height: "9",
                    orient: "auto-start-reverse",
                    path { class: "reef-arrowhead", d: "M0,0 L10,5 L0,10 z" }
                }
            }
            g { class: "reef-viewport", transform: "{transform}",
                Diagram { shown: view.shown, sel, lit, sifted, uid: uid.clone(), hits }
            }
        }
    }
}

/// Where a pointer event happened, in client pixels
///
/// # Arguments
///
/// * `event` - The event
fn point(event: &PointerEvent) -> (f64, f64) {
    let c = event.client_coordinates();
    (c.x, c.y)
}

/// A pointer let go of the diagram: a press that didn't move selects, toggles or lets go
///
/// # Arguments
///
/// * `view` - The view
/// * `id` - The pointer's id
/// * `cancel` - Whether the browser took the pointer away, which is never a click
/// * `press` - The press, if one pointer was down
/// * `pointers` - The pointers down
/// * `pinch` - The pinch's last span
/// * `panning` - Whether the diagram is being panned
fn released(
    view: View,
    id: i32,
    cancel: bool,
    mut press: Signal<Option<Press>>,
    mut pointers: Signal<Vec<(i32, f64, f64)>>,
    mut pinch: Signal<Option<f64>>,
    mut panning: Signal<bool>,
) {
    // the pointer is up, and a pinch with one finger left is over
    pointers.write().retain(|p| p.0 != id);
    if pointers.peek().len() < 2 {
        pinch.set(None);
    }
    if *panning.peek() {
        panning.set(false);
    }
    let Some(p) = press.take() else { return };
    if p.moved || cancel {
        return;
    }
    // a click: on a toggle, a box or a group, or on nothing
    match p.hit {
        Some(Hit::Toggle(item)) => view.toggle(item),
        Some(Hit::Item(item)) => view.select(view.item_id(item)),
        None => view.select(None),
    }
}

/// The sidebar's edge: dragged to resize, double-clicked to reset, moved by the arrow keys
#[component]
fn Grip() -> Element {
    let view = use_context::<View>();
    let mut grip = use_signal(|| None::<El>);
    let mut drag = view.side_drag;
    rsx! {
        div {
            class: "reef-side-grip",
            role: "separator",
            "aria-orientation": "vertical",
            "aria-label": "Resize sidebar",
            tabindex: "0",
            title: "Drag to resize · double-click to reset",
            onmounted: move |event| grip.set(dom::mounted(&event.data())),
            onpointerdown: move |event| {
                if event.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) {
                    return;
                }
                event.prevent_default();
                if let Some(el) = grip.peek().as_ref() {
                    dom::capture(el, event.pointer_id());
                    dom::focus(el);
                }
                drag.set(Some((event.pointer_id(), false)));
            },
            onpointermove: move |event| {
                let Some((id, _)) = *drag.peek() else { return };
                if id != event.pointer_id() {
                    return;
                }
                drag.set(Some((id, true)));
                // the sidebar reaches from the pointer to the stage's right edge
                let right = view.stage.peek().as_ref().map(dom::bounds).unwrap_or_default().right();
                view.set_side_w(Some(right - event.client_coordinates().x));
            },
            onpointerup: move |event| grip_released(view, grip, drag, event.pointer_id()),
            onpointercancel: move |event| grip_released(view, grip, drag, event.pointer_id()),
            ondoubleclick: move |_| {
                view.set_side_w(None);
                dom::forget(reef_draw::side_w_key(view.page_mode()));
            },
            onkeydown: move |event| {
                let step = match event.key() {
                    Key::ArrowLeft => SIDE_STEP,
                    Key::ArrowRight => -SIDE_STEP,
                    _ => return,
                };
                event.prevent_default();
                event.stop_propagation();
                let (w, _) = view.stage_size();
                view.set_side_w(Some(view.side_width(w) + step));
                view.save_side_w();
            },
        }
    }
}

/// The sidebar's edge let go: its width is kept if it moved
///
/// # Arguments
///
/// * `view` - The view
/// * `grip` - The edge's element
/// * `drag` - The drag
/// * `id` - The pointer let go
fn grip_released(
    view: View,
    grip: Signal<Option<El>>,
    mut drag: Signal<Option<(i32, bool)>>,
    id: i32,
) {
    let Some((held, moved)) = *drag.peek() else {
        return;
    };
    if held != id {
        return;
    }
    drag.set(None);
    if let Some(el) = grip.peek().as_ref() {
        dom::release(el, id);
    }
    if moved {
        view.save_side_w();
    }
}

/// The charts' tooltip, kept inside the view and clear of the pointer
#[component]
fn ChartTip() -> Element {
    let view = use_context::<View>();
    // the tooltip's own size, to keep it inside the view
    let mut size = use_signal(|| (0.0, 0.0));
    let Some(tip) = view.tip.read().clone() else {
        return rsx! {
            div { class: "reef-tip", role: "tooltip", hidden: true }
        };
    };
    // beside the pointer, or before it where the view ends
    let c = view
        .root
        .peek()
        .as_ref()
        .map(dom::bounds)
        .unwrap_or_default();
    let (w, h) = size();
    let mut x = tip.x - c.left + 14.0;
    let mut y = tip.y - c.top + 14.0;
    if x + w > c.width - 4.0 {
        x = (tip.x - c.left - w - 14.0).max(4.0);
    }
    if y + h > c.height - 4.0 {
        y = (tip.y - c.top - h - 14.0).max(4.0);
    }
    rsx! {
        div {
            class: "reef-tip",
            role: "tooltip",
            style: "left: {x:.0}px; top: {y:.0}px",
            onresize: move |event| {
                if let Ok(s) = event.data().get_border_box_size() {
                    size.set((s.width, s.height));
                }
            },
            dangerous_inner_html: "{tip.html}",
        }
    }
}
