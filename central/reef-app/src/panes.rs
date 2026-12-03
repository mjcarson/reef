//! The plan page's panes, either of which shows the plan's docs (C124)
//!
//! The main area shows the plan's graph, its docs or its timeline (C141), and the sidebar a
//! node's tabs or the docs, with or without a node selected. The browser keeps each pane's
//! choice, the chapter it has open and whether its chapter bar is open (C179) per plan, so a
//! reload, or the plan opened again, shows them as they were. Both docs panes, and the timeline, are drawn inside the plan's canvas, so the
//! sidebar sits beside any main pane, and the graph's camera, open groups and selection stand
//! while the docs or the timeline show in its place.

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
}

/// What the sidebar shows
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The selected node's tabs, while a node is selected
    #[default]
    Node,
    /// The plan's docs
    Docs,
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
    /// What the sidebar shows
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
    ///     side: Side::Docs,
    ///     side_at: Open::default(),
    ///     side_bar: true,
    /// };
    /// assert_eq!(Kept::from_stored(&kept.to_stored()), kept);
    /// assert_eq!(Kept::from_stored("not what was kept"), Kept::default());
    /// assert_eq!(Kept::from_stored(r#"{"main":"elsewhere"}"#).main, Main::Graph);
    /// assert_eq!(Kept::from_stored(r#"{"side":"docs"}"#).side, Side::Docs);
    /// assert_eq!(Kept::from_stored(r#"{"main":"timeline"}"#).main, Main::Timeline);
    /// // kept before the bars were, the main area's is open and the sidebar's closed
    /// let before = Kept::from_stored(r#"{"main":"docs","side":"docs"}"#);
    /// assert!(before.main_bar && !before.side_bar);
    /// ```
    pub fn from_stored(stored: &str) -> Kept {
        serde_json::from_str(stored).unwrap_or_default()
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
}

/// Keeps what a plan's main area shows, for its page to open with
///
/// # Arguments
///
/// * `name` - The plan's name, `project/plan`
/// * `main` - What its main area shows
pub fn keep_main(name: &str, main: Main) {
    // what was kept, with its main area changed
    let mut kept = Kept::load(name);
    kept.main = main;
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

    /// What the sidebar shows, read by whoever draws it
    pub fn side(self) -> Side {
        self.kept.read().side
    }

    /// What the sidebar shows now, for an event or a timer, which draws nothing
    pub fn side_now(self) -> Side {
        self.kept.peek().side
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

    /// Shows the graph, the docs or the timeline in the main area
    ///
    /// # Arguments
    ///
    /// * `main` - What it shows
    pub fn set_main(self, main: Main) {
        self.change(|kept| kept.main = main);
    }

    /// Shows a node's tabs or the docs in the sidebar
    ///
    /// # Arguments
    ///
    /// * `side` - What it shows
    pub fn set_side(self, side: Side) {
        self.change(|kept| kept.side = side);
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
/// node opens the graph, so a link to a node from the plan's docs shows it there.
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
    // what the browser kept, read for each plan the route names
    use_effect(move || {
        let named = format!("{}/{}", project(), plan());
        let mut read = Kept::load(&named);
        // a node the route names is shown on the graph
        if !node.peek().is_empty() && read.main != Main::Graph {
            read.main = Main::Graph;
            dom::store(&Kept::key(&named), &read.to_stored());
        }
        name.set(named);
        kept.set(read);
    });
    Panes { name, kept }
}

/// The plan bar's switches: the graph, the docs or the timeline in the main area, and the docs in
/// the sidebar or not
///
/// # Arguments
///
/// * `panes` - The plan's panes
#[component]
pub fn PaneSwitch(panes: Panes) -> Element {
    // what each pane shows now
    let main = panes.main();
    let side = panes.side();
    rsx! {
        div {
            class: "reef-app-mode reef-app-panes",
            role: "group",
            "aria-label": "What the main area shows",
            button {
                class: "reef-app-mode-pick",
                "data-pane": "graph",
                "aria-pressed": "{main == Main::Graph}",
                title: "Show the plan's graph",
                onclick: move |_| panes.set_main(Main::Graph),
                "Graph"
            }
            button {
                class: "reef-app-mode-pick",
                "data-pane": "docs",
                "aria-pressed": "{main == Main::Docs}",
                title: "Show the plan's docs in place of its graph",
                onclick: move |_| panes.set_main(Main::Docs),
                "Docs"
            }
            button {
                class: "reef-app-mode-pick",
                "data-pane": "timeline",
                "aria-pressed": "{main == Main::Timeline}",
                title: "Show the plan's changes, newest first, in place of its graph",
                onclick: move |_| panes.set_main(Main::Timeline),
                "Timeline"
            }
        }
        div { class: "reef-app-mode reef-app-panes",
            button {
                class: "reef-app-mode-pick",
                "data-pane": "side-docs",
                "aria-pressed": "{side == Side::Docs}",
                title: if side == Side::Docs { "Close the docs in the sidebar" } else { "Show the plan's docs in the sidebar" },
                onclick: move |_| {
                    panes.set_side(if side == Side::Docs { Side::Node } else { Side::Docs });
                },
                "Docs in sidebar"
            }
        }
    }
}

/// The sidebar's switch: the selected node's tabs, which need a node selected, or the docs
#[component]
pub fn SidePanes() -> Element {
    // a view with no panes, such as a fence's, has no switch
    let view = use_context::<View>();
    let Some(panes) = view.panes else {
        return rsx! {};
    };
    // what the sidebar shows, and the node it would show
    let side = panes.side();
    let selected = view.selected.read().clone();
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
                "aria-pressed": "{side == Side::Node}",
                disabled: selected.is_none(),
                title,
                onclick: move |_| panes.set_side(Side::Node),
                {label}
            }
            button {
                class: "reef-app-mode-pick",
                "data-pane": "docs",
                "aria-pressed": "{side == Side::Docs}",
                title: "Show the plan's docs",
                onclick: move |_| panes.set_side(Side::Docs),
                "Docs"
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
