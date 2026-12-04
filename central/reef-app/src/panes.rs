//! The plan page's panes: the main area and the sidebar, either of which shows any of the plan's
//! views (C124, C181)
//!
//! The main area shows the plan's graph, its docs, its timeline (C141) or its code (C194), and
//! the sidebar a node's tabs or any view the main area doesn't show (C181). The corner button
//! over the main area moves the view it shows to the sidebar, the main area turning to the next
//! of the four, and picking in the bar the view the sidebar holds swaps the two. The browser keeps each pane's
//! choice, the chapter it has open and whether its chapter bar is open (C179) per plan, so a
//! reload, or the plan opened again, shows them as they were. Every view is drawn inside the
//! plan's canvas, so the sidebar sits beside any main pane, and the graph's camera, open groups
//! and selection stand while the docs or the timeline show in its place, or while it moves
//! between the panes.

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use crate::canvas::{DockToggle, View, dom};
use crate::docs::DocsView;

/// What the main area shows
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Main {
    /// The plan's graph
    #[default]
    Graph,
    /// The plan's docs
    Docs,
    /// The plan's timeline: its writes, newest first (C141)
    Timeline,
    /// The code of the plan's branch as a graph: its crates, a crate's modules or a module's
    /// items (C194)
    Code,
}

impl Main {
    /// Every view, in the bar's order
    pub const ALL: [Main; 4] = [Main::Graph, Main::Docs, Main::Timeline, Main::Code];

    /// The view the main area turns to when this one moves to the sidebar: the docs after the
    /// graph, the timeline after the docs, the code after the timeline (C194), and the graph
    /// after the code (C181)
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::panes::Main;
    ///
    /// assert_eq!(Main::Graph.next(), Main::Docs);
    /// assert_eq!(Main::Docs.next(), Main::Timeline);
    /// assert_eq!(Main::Timeline.next(), Main::Code);
    /// assert_eq!(Main::Code.next(), Main::Graph);
    /// ```
    pub fn next(self) -> Main {
        match self {
            Main::Graph => Main::Docs,
            Main::Docs => Main::Timeline,
            Main::Timeline => Main::Code,
            Main::Code => Main::Graph,
        }
    }

    /// The view's name in a sentence, which is also its `data-pane`
    pub fn noun(self) -> &'static str {
        match self {
            Main::Graph => "graph",
            Main::Docs => "docs",
            Main::Timeline => "timeline",
            Main::Code => "code",
        }
    }

    /// The view's name on a switch
    pub fn label(self) -> &'static str {
        match self {
            Main::Graph => "Graph",
            Main::Docs => "Docs",
            Main::Timeline => "Timeline",
            Main::Code => "Code",
        }
    }
}

/// What the sidebar holds: a view the main area doesn't show, or none, when it shows the
/// selected node's tabs alone (C181)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// No view: the selected node's tabs, while a node is selected
    #[default]
    Node,
    /// The plan's graph, with the selected node's tabs below it
    Graph,
    /// The plan's docs
    Docs,
    /// The plan's timeline
    Timeline,
    /// The code of the plan's branch as a graph (C194)
    Code,
}

impl Side {
    /// The sidebar holding a view
    ///
    /// # Arguments
    ///
    /// * `main` - The view
    pub fn holding(main: Main) -> Side {
        match main {
            Main::Graph => Side::Graph,
            Main::Docs => Side::Docs,
            Main::Timeline => Side::Timeline,
            Main::Code => Side::Code,
        }
    }

    /// The view the sidebar holds, if it holds one
    pub fn view(self) -> Option<Main> {
        match self {
            Side::Node => None,
            Side::Graph => Some(Main::Graph),
            Side::Docs => Some(Main::Docs),
            Side::Timeline => Some(Main::Timeline),
            Side::Code => Some(Main::Code),
        }
    }
}

/// The chapter a pane has open
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Open {
    /// The chapter's doc, by its path from the root of the plan's docs, or empty for the book's
    /// first chapter, which a plan naming no docs opens as its root node's
    pub path: String,
    /// The heading it was opened at, or empty for its top
    pub anchor: String,
}

/// What the browser keeps of a plan's panes: what each shows, the chapter each has open, and
/// whether each one's chapter bar is open
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// What the main area shows
    pub main: Main,
    /// The chapter the main area has open
    pub main_at: Open,
    /// Whether the main area's chapter bar is open (C179)
    pub main_bar: bool,
    /// What the sidebar holds
    pub side: Side,
    /// The chapter the sidebar has open
    pub side_at: Open,
    /// Whether the sidebar's chapter bar is open (C179)
    pub side_bar: bool,
}

impl Default for Kept {
    /// The graph and a node's tabs, the main area's chapter bar open and the sidebar's closed, as
    /// a plan's page first opens
    fn default() -> Self {
        Kept {
            main: Main::default(),
            main_at: Open::default(),
            main_bar: true,
            side: Side::default(),
            side_at: Open::default(),
            side_bar: false,
        }
    }
}

impl Kept {
    /// The key the browser keeps a plan's panes under
    ///
    /// # Arguments
    ///
    /// * `name` - The plan's name, `project/plan`
    pub fn key(name: &str) -> String {
        format!("reef-app-panes:{name}")
    }

    /// The panes as the browser kept them, or the graph and a node's tabs for anything it can't
    /// read
    ///
    /// A sidebar kept holding what the main area shows, as the docs in both panes were before
    /// C181, holds nothing.
    ///
    /// # Arguments
    ///
    /// * `stored` - What the browser kept
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::panes::{Kept, Main, Open, Side};
    ///
    /// let kept = Kept {
    ///     main: Main::Docs,
    ///     main_at: Open { path: "book/views.md".to_string(), anchor: "a-view".to_string() },
    ///     main_bar: false,
    ///     side: Side::Graph,
    ///     side_at: Open::default(),
    ///     side_bar: true,
    /// };
    /// assert_eq!(Kept::from_stored(&kept.to_stored()), kept);
    /// assert_eq!(Kept::from_stored("not what was kept"), Kept::default());
    /// assert_eq!(Kept::from_stored(r#"{"main":"elsewhere"}"#).main, Main::Graph);
    /// assert_eq!(Kept::from_stored(r#"{"side":"docs"}"#).side, Side::Docs);
    /// assert_eq!(Kept::from_stored(r#"{"side":"timeline"}"#).side, Side::Timeline);
    /// assert_eq!(Kept::from_stored(r#"{"main":"timeline"}"#).main, Main::Timeline);
    /// assert_eq!(Kept::from_stored(r#"{"side":"code"}"#).side, Side::Code);
    /// // kept before the bars were, the main area's is open and the sidebar's closed
    /// let before = Kept::from_stored(r#"{"main":"docs","side":"docs"}"#);
    /// assert!(before.main_bar && !before.side_bar);
    /// // and the docs in both panes, as they could be before C181, stay in the main area alone
    /// assert_eq!((before.main, before.side), (Main::Docs, Side::Node));
    /// ```
    pub fn from_stored(stored: &str) -> Kept {
        // what was kept, or the default for anything unread
        let mut kept: Kept = serde_json::from_str(stored).unwrap_or_default();
        // a view shows in one pane at a time, the main area's first
        if kept.side.view() == Some(kept.main) {
            kept.side = Side::Node;
        }
        kept
    }

    /// The panes as the browser keeps them
    pub fn to_stored(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The panes the browser kept for a plan, or the graph and a node's tabs for none
    ///
    /// # Arguments
    ///
    /// * `name` - The plan's name, `project/plan`
    fn load(name: &str) -> Kept {
        dom::load(&Kept::key(name))
            .map(|stored| Kept::from_stored(&stored))
            .unwrap_or_default()
    }

    /// Shows a view in the main area, swapping it with what the main area shows if the sidebar
    /// holds it, the docs taking their chapter either way (C181)
    ///
    /// # Arguments
    ///
    /// * `main` - The view
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::panes::{Kept, Main, Open, Side};
    ///
    /// // the docs in the sidebar, at a chapter, beside the graph
    /// let views = Open { path: "views.md".to_string(), anchor: String::new() };
    /// let mut kept = Kept { side: Side::Docs, side_at: views.clone(), ..Kept::default() };
    /// // the timeline picked leaves the sidebar be
    /// kept.pick_main(Main::Timeline);
    /// assert_eq!((kept.main, kept.side), (Main::Timeline, Side::Docs));
    /// // and the docs picked swap with it, their chapter with them
    /// kept.pick_main(Main::Docs);
    /// assert_eq!((kept.main, kept.side), (Main::Docs, Side::Timeline));
    /// assert_eq!(kept.main_at, views);
    /// ```
    pub fn pick_main(&mut self, main: Main) {
        // the view shown already changes nothing
        if main == self.main {
            return;
        }
        // the sidebar holding it takes what the main area showed instead
        if self.side.view() == Some(main) {
            // the docs coming to the main area bring the sidebar's chapter, and those leaving it
            // take the main area's
            if main == Main::Docs {
                self.main_at = self.side_at.clone();
            }
            if self.main == Main::Docs {
                self.side_at = self.main_at.clone();
            }
            self.side = Side::holding(self.main);
        }
        self.main = main;
    }

    /// Moves the view the main area shows to the sidebar, the main area turning to the next of
    /// them, the docs taking their chapter (C181)
    ///
    /// A view the sidebar held before is let go, unless it is the one the main area turns to.
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::panes::{Kept, Main, Open, Side};
    ///
    /// let mut kept = Kept::default();
    /// // the graph to the sidebar shows the docs
    /// kept.to_side();
    /// assert_eq!((kept.main, kept.side), (Main::Docs, Side::Graph));
    /// // the docs, at a chapter, to the sidebar show the timeline, the chapter going with them
    /// let views = Open { path: "views.md".to_string(), anchor: String::new() };
    /// kept.main_at = views.clone();
    /// kept.to_side();
    /// assert_eq!((kept.main, kept.side), (Main::Timeline, Side::Docs));
    /// assert_eq!(kept.side_at, views);
    /// // the timeline to the sidebar shows the code (C194)
    /// kept.to_side();
    /// assert_eq!((kept.main, kept.side), (Main::Code, Side::Timeline));
    /// // and the code to the sidebar shows the graph, wrapping round
    /// kept.to_side();
    /// assert_eq!((kept.main, kept.side), (Main::Graph, Side::Code));
    /// ```
    pub fn to_side(&mut self) {
        let moved = self.main;
        let next = moved.next();
        // the docs the sidebar held, coming back to the main area, bring their chapter
        if next == Main::Docs && self.side == Side::Docs {
            self.main_at = self.side_at.clone();
        }
        // and the docs moving to the sidebar take theirs
        if moved == Main::Docs {
            self.side_at = self.main_at.clone();
        }
        self.side = Side::holding(moved);
        self.main = next;
    }

    /// Opens a chapter of the docs beside what shows: in the main area if the docs are there, in
    /// the sidebar if it holds them or no view, and in the main area in place of what it shows
    /// if the sidebar holds the graph, the timeline or the code
    ///
    /// Answers whether the chapter opened in the sidebar.
    ///
    /// # Arguments
    ///
    /// * `at` - The chapter, and the heading it opens at
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::panes::{Kept, Main, Open, Side};
    ///
    /// let log = Open { path: "log.md".to_string(), anchor: String::new() };
    /// // beside the graph, the docs open in the sidebar
    /// let mut kept = Kept::default();
    /// assert!(kept.open_docs(log.clone()));
    /// assert_eq!((kept.main, kept.side, kept.side_at.clone()), (Main::Graph, Side::Docs, log.clone()));
    /// // in the docs the main area shows, they open there
    /// let mut kept = Kept { main: Main::Docs, ..Kept::default() };
    /// assert!(!kept.open_docs(log.clone()));
    /// assert_eq!((kept.side, kept.main_at), (Side::Node, log.clone()));
    /// // and beside the timeline in the sidebar, they take the main area's place
    /// let mut kept = Kept { side: Side::Timeline, ..Kept::default() };
    /// assert!(!kept.open_docs(log.clone()));
    /// assert_eq!((kept.main, kept.side, kept.main_at), (Main::Docs, Side::Timeline, log));
    /// ```
    pub fn open_docs(&mut self, at: Open) -> bool {
        match (self.main, self.side) {
            // the docs the main area shows open the chapter
            (Main::Docs, _) => {
                self.main_at = at;
                false
            }
            // a sidebar holding the docs, or no view, shows them
            (_, Side::Docs | Side::Node) => {
                self.side = Side::Docs;
                self.side_at = at;
                true
            }
            // and a sidebar holding another view keeps it, the docs taking the main area's place
            _ => {
                self.main = Main::Docs;
                self.main_at = at;
                false
            }
        }
    }
}

/// Keeps what a plan's main area shows, for its page to open with, swapping it with the sidebar
/// as the bar's switch does if the sidebar holds it
///
/// # Arguments
///
/// * `name` - The plan's name, `project/plan`
/// * `main` - What its main area shows
pub fn keep_main(name: &str, main: Main) {
    // what was kept, with its main area changed
    let mut kept = Kept::load(name);
    kept.pick_main(main);
    dom::store(&Kept::key(name), &kept.to_stored());
}

/// A plan page's panes: what each shows, and the chapter each has open, kept by the browser as
/// they change
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Panes {
    /// The plan's name, `project/plan`, which its panes are kept under
    name: Signal<String>,
    /// What each pane shows, and the chapter each has open
    kept: Signal<Kept>,
    /// Whether the selected node's tabs show over the docs or the timeline the sidebar holds,
    /// which isn't kept, as the selection isn't
    tabs: Signal<bool>,
}

impl Panes {
    /// What the main area shows, read by whoever draws it
    pub fn main(self) -> Main {
        self.kept.read().main
    }

    /// What the main area shows now, for an event or a timer, which draws nothing
    pub fn main_now(self) -> Main {
        self.kept.peek().main
    }

    /// What the sidebar holds, read by whoever draws it
    pub fn side(self) -> Side {
        self.kept.read().side
    }

    /// What the sidebar holds now, for an event or a timer, which draws nothing
    pub fn side_now(self) -> Side {
        self.kept.peek().side
    }

    /// Whether the selected node's tabs show over the docs or the timeline the sidebar holds,
    /// read by whoever draws it
    pub fn tabs(self) -> bool {
        *self.tabs.read()
    }

    /// Shows the selected node's tabs over the docs or the timeline the sidebar holds, or that
    /// view over them
    ///
    /// # Arguments
    ///
    /// * `shown` - Whether the node's tabs show
    pub fn show_tabs(self, shown: bool) {
        // nothing changed draws nothing again
        let mut tabs = self.tabs;
        if *tabs.peek() != shown {
            tabs.set(shown);
        }
    }

    /// Changes the panes, keeping them for the plan if anything changed
    ///
    /// # Arguments
    ///
    /// * `change` - The change
    fn change(mut self, change: impl FnOnce(&mut Kept)) {
        // the panes as they are, changed
        let mut kept = self.kept.peek().clone();
        change(&mut kept);
        // nothing changed draws nothing again
        if kept == *self.kept.peek() {
            return;
        }
        dom::store(&Kept::key(&self.name.peek()), &kept.to_stored());
        self.kept.set(kept);
    }

    /// Shows the graph, the docs or the timeline in the main area, swapping it with what the
    /// main area shows if the sidebar holds it
    ///
    /// # Arguments
    ///
    /// * `main` - What it shows
    pub fn set_main(self, main: Main) {
        let held = self.side_now();
        self.change(|kept| kept.pick_main(main));
        // the view swapped into the sidebar shows there, over any node's tabs
        if self.side_now() != held {
            self.show_tabs(false);
        }
    }

    /// Moves the view the main area shows to the sidebar, the main area turning to the next of
    /// them (C181)
    pub fn to_side(self) {
        self.change(Kept::to_side);
        // the view moved shows in the sidebar, over any node's tabs
        self.show_tabs(false);
    }

    /// Opens a chapter of the docs beside what shows, as [`Kept::open_docs`] says where
    ///
    /// # Arguments
    ///
    /// * `at` - The chapter, and the heading it opens at
    pub fn open_docs(self, at: Open) {
        let mut beside = false;
        self.change(|kept| beside = kept.open_docs(at));
        // docs opened in the sidebar show over any node's tabs
        if beside {
            self.show_tabs(false);
        }
    }

    /// Closes the view the sidebar holds, leaving it the selected node's tabs alone
    pub fn close_side(self) {
        self.change(|kept| kept.side = Side::Node);
        self.show_tabs(false);
    }

    /// Opens a chapter in the main area
    ///
    /// # Arguments
    ///
    /// * `at` - The chapter, and the heading it opens at
    pub fn open_main(self, at: Open) {
        self.change(|kept| kept.main_at = at);
    }

    /// Opens a chapter in the sidebar
    ///
    /// # Arguments
    ///
    /// * `at` - The chapter, and the heading it opens at
    pub fn open_side(self, at: Open) {
        self.change(|kept| kept.side_at = at);
    }

    /// Whether the main area's chapter bar is open, read by whoever draws it
    pub fn main_bar(self) -> bool {
        self.kept.read().main_bar
    }

    /// Whether the sidebar's chapter bar is open, read by whoever draws it
    pub fn side_bar(self) -> bool {
        self.kept.read().side_bar
    }

    /// Opens or closes the main area's chapter bar
    ///
    /// # Arguments
    ///
    /// * `open` - Whether it is open
    pub fn set_main_bar(self, open: bool) {
        self.change(|kept| kept.main_bar = open);
    }

    /// Opens or closes the sidebar's chapter bar
    ///
    /// # Arguments
    ///
    /// * `open` - Whether it is open
    pub fn set_side_bar(self, open: bool) {
        self.change(|kept| kept.side_bar = open);
    }
}

/// Makes a plan page's panes, as the browser kept them for the plan its route names
///
/// They are read once the page is live, since the server's markup has none of them, and again
/// for each plan the route moves to, since the page isn't drawn afresh for it. A route naming a
/// node opens the graph, unless the sidebar holds it, so a link to a node from the plan's docs
/// shows it there.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `node` - The node the route asks to show, or empty
pub fn use_panes(
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    node: ReadSignal<String>,
) -> Panes {
    // the plan's name, and its panes as a page fresh from the server draws them
    let mut name = use_signal(|| format!("{}/{}", project.peek(), plan.peek()));
    let mut kept = use_signal(Kept::default);
    let mut tabs = use_signal(|| false);
    // what the browser kept, read for each plan the route names
    use_effect(move || {
        let named = format!("{}/{}", project(), plan());
        let mut read = Kept::load(&named);
        // a node the route names is shown on the graph, wherever the graph is
        if !node.peek().is_empty() && read.main != Main::Graph && read.side != Side::Graph {
            read.pick_main(Main::Graph);
            dom::store(&Kept::key(&named), &read.to_stored());
        }
        name.set(named);
        kept.set(read);
        tabs.set(false);
    });
    Panes { name, kept, tabs }
}

/// The plan bar's switch: the graph, the docs, the timeline or the code in the main area, the
/// one the sidebar holds marked, which a pick swaps with what the main area shows (C181)
///
/// # Arguments
///
/// * `panes` - The plan's panes
#[component]
pub fn PaneSwitch(panes: Panes) -> Element {
    // what the main area shows, and the view the sidebar holds
    let main = panes.main();
    let held = panes.side().view();
    rsx! {
        div {
            class: "reef-app-mode reef-app-panes",
            role: "group",
            "aria-label": "What the main area shows",
            for pick in Main::ALL {
                button {
                    key: "{pick.noun()}",
                    class: "reef-app-mode-pick",
                    "data-pane": pick.noun(),
                    "data-held": if held == Some(pick) { "true" },
                    "aria-pressed": "{main == pick}",
                    title: switch_title(pick, main, held),
                    onclick: move |_| panes.set_main(pick),
                    {pick.label()}
                }
            }
        }
    }
}

/// What picking a view on the plan bar's switch does, said on its button
///
/// # Arguments
///
/// * `pick` - The view picked
/// * `main` - What the main area shows
/// * `held` - The view the sidebar holds, if any
fn switch_title(pick: Main, main: Main, held: Option<Main>) -> String {
    match pick {
        // the view the sidebar holds swaps with the main area's
        _ if held == Some(pick) => format!(
            "Show the plan's {} here, and its {} in the sidebar",
            pick.noun(),
            main.noun()
        ),
        Main::Graph => "Show the plan's graph".to_string(),
        Main::Docs => "Show the plan's docs in place of its graph".to_string(),
        Main::Timeline => {
            "Show the plan's changes, newest first, in place of its graph".to_string()
        }
        Main::Code => {
            "Show the code of the plan's branch as a graph, in place of the plan's".to_string()
        }
    }
}

/// The main area's corner button: moves the view it shows to the sidebar, the main area turning
/// to the next of them, the docs after the graph, the timeline after the docs, the code after the
/// timeline and the graph after the code (C181, C194)
///
/// # Arguments
///
/// * `panes` - The plan's panes
#[component]
pub fn ToSide(panes: Panes) -> Element {
    // what moves, and what shows in its place
    let main = panes.main();
    let title = format!(
        "Move the {} to the sidebar, and show the {} here",
        main.noun(),
        main.next().noun()
    );
    rsx! {
        button {
            class: "reef-app-to-side",
            r#type: "button",
            "data-act": "to-side",
            "data-view": main.noun(),
            title: title.clone(),
            "aria-label": title,
            onclick: move |_| panes.to_side(),
            svg {
                class: "reef-dock-icon",
                view_box: "0 0 16 16",
                "aria-hidden": "true",
                // a window with its right side filled, an arrow going into it
                rect { x: "1.5", y: "2.5", width: "13", height: "11", rx: "1.5" }
                rect { class: "reef-dock-fill", x: "10", y: "2.5", width: "4.5", height: "11" }
                path { d: "M3.5 8 H8 M6 5.8 L8.2 8 L6 10.2" }
            }
        }
    }
}

/// The sidebar's switch: the selected node's tabs, which need a node selected, or the docs, the
/// timeline or the code the sidebar holds
///
/// A sidebar holding the graph draws the node's tabs below it, so it has no switch, and neither
/// has one holding no view.
#[component]
pub fn SidePanes() -> Element {
    // a view with no panes, such as a fence's, has no switch
    let view = use_context::<View>();
    let Some(panes) = view.panes else {
        return rsx! {};
    };
    // the view the node's tabs show over, if the sidebar holds one
    let held = match panes.side() {
        Side::Docs => Main::Docs,
        Side::Timeline => Main::Timeline,
        Side::Code => Main::Code,
        Side::Node | Side::Graph => return rsx! {},
    };
    // the node it would show, and whether its tabs show now
    let selected = view.selected.read().clone();
    let on_node = panes.tabs() && selected.is_some();
    let (label, title) = match &selected {
        Some(id) => (id.clone(), format!("Show {id}'s tabs")),
        None => (
            "Node".to_string(),
            "Select a node to show its tabs".to_string(),
        ),
    };
    rsx! {
        nav {
            class: "reef-app-mode reef-app-side-panes",
            "aria-label": "What the sidebar shows",
            button {
                class: "reef-app-mode-pick",
                "data-pane": "node",
                "aria-pressed": "{on_node}",
                disabled: selected.is_none(),
                title,
                onclick: move |_| panes.show_tabs(true),
                {label}
            }
            button {
                class: "reef-app-mode-pick",
                "data-pane": held.noun(),
                "aria-pressed": "{!on_node}",
                title: format!("Show the plan's {}", held.noun()),
                onclick: move |_| panes.show_tabs(false),
                {held.label()}
            }
        }
    }
}

/// The head of a sidebar holding a view: its switch, the button that floats it or docks it, and
/// its ×
#[component]
pub fn SideHead() -> Element {
    let view = use_context::<View>();
    rsx! {
        div { class: "reef-app-side-head",
            SidePanes {}
            DockToggle {}
            button {
                class: "reef-close",
                "data-act": "close",
                title: "Close (Esc)",
                onclick: move |_| view.close_side(),
                "×"
            }
        }
    }
}

/// The plan's docs in the main area, in the graph's place, left of the sidebar when it shows
///
/// A chapter opened here is kept as the main area's, and a link naming a node opens it in the
/// sidebar, leaving the graph as it was.
///
/// # Arguments
///
/// * `panes` - The plan's panes
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `changes` - How many changes to the plan have come, which read the docs again
#[component]
pub fn MainDocs(panes: Panes, project: String, plan: String, changes: ReadSignal<u64>) -> Element {
    let view = use_context::<View>();
    // the chapter the main area has open, and whether its chapter bar is
    let path = use_memo(move || panes.kept.read().main_at.path.clone());
    let anchor = use_memo(move || panes.kept.read().main_at.anchor.clone());
    let bar = use_memo(move || panes.main_bar());
    rsx! {
        div { class: "reef-app-docs-main",
            DocsView {
                project,
                plan,
                path,
                anchor,
                changes,
                on_node: move |id: String| view.goto(&id),
                on_open: move |at: Open| panes.open_main(at),
                bar,
                on_bar: move |open: bool| panes.set_main_bar(open),
            }
        }
    }
}

/// The plan's docs in the sidebar, with or without a node selected
///
/// A chapter opened here is kept as the sidebar's, and a link naming a node shows its tabs in
/// the sidebar, selecting it on the graph where the graph shows. Its chapter bar opens within it
/// while the sidebar is at least twice the bar's width, and over the graph to its left past that.
///
/// # Arguments
///
/// * `panes` - The plan's panes
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `changes` - How many changes to the plan have come, which read the docs again
#[component]
pub fn DocsSide(panes: Panes, project: String, plan: String, changes: ReadSignal<u64>) -> Element {
    let view = use_context::<View>();
    // the chapter the sidebar has open, and whether its chapter bar is
    let path = use_memo(move || panes.kept.read().side_at.path.clone());
    let anchor = use_memo(move || panes.kept.read().side_at.anchor.clone());
    let bar = use_memo(move || panes.side_bar());
    rsx! {
        aside { class: "reef-side reef-app-side-docs",
            SideHead {}
            DocsView {
                project,
                plan,
                path,
                anchor,
                changes,
                on_node: move |id: String| view.goto(&id),
                on_open: move |at: Open| panes.open_side(at),
                bar,
                on_bar: move |open: bool| panes.set_side_bar(open),
                side: true,
            }
        }
    }
}
