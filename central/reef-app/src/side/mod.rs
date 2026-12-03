//! The sidebar: the selected node's header, then its tabs
//!
//! **Details** is what reef-view's sidebar shows: why and what, acceptance, performance, docs,
//! design choices and the nodes around it. **Changes** is the node's captured revisions, each
//! file's changes grouped by the types and functions they change, or each file's diff as git
//! draws it, with the threads on its lines. **Comments** is the
//! node's threads, general and on its lines, with how many are open. **Decisions** is each plan
//! its sessions asked approval for and each question they asked, and what came of it. **History** is
//! who made each edit of the node, what it changed and when. **Timeline** is everything that
//! happened to it, its edits, starts, captures and comments, newest first. **Tests** is its test run
//! as it goes, done and left, when it should end, each binary and each failure with its output.
//! **Edit** is the node's
//! YAML, saved as `reef node put` saves it. Inside a plan's page, its actions queue the node first or last in its project's
//! queue, a group as its members not done (C131), asking first about its needs not done or queued
//! ahead of it (C132), or take it off, its switch shows the plan's docs in its place (C124), and its button
//! floats it free of the stage's edge or docks it again (C125).

mod changes;
mod comments;
mod decisions;
mod details;
pub mod diff;
mod docs;
pub mod history;
pub mod outline;
mod perf;
pub mod tests;
pub mod threads;
pub mod timeline;

pub use changes::when;
pub use decisions::picked;

use crate::canvas::{DockToggle, View, dom};
use crate::panel::NodeEditor;
use crate::panes::{Side, SidePanes};
use crate::queue::{Queue, QueueActions, queue_title};
use changes::Changes;
use comments::Comments;
use decisions::Decisions;
use details::Details;
use dioxus::prelude::*;
use history::History;
use reef_api::{Anchor, Place, QueueEdit};
use reef_draw::markup::{status_class, status_label};
use reef_model::PlanName;
use std::collections::{HashMap, HashSet};
use tests::Tests;
use timeline::Timeline;

/// The sidebar's tabs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// What the plan says about the node
    Details,
    /// The node's captured revisions, and their files' diffs
    Changes,
    /// The node's comment threads
    Comments,
    /// The plans and questions its sessions asked, and what came of each
    Decisions,
    /// Who made each edit of the node, what it changed and when
    History,
    /// Everything that happened to the node, its edits, starts, captures and comments, newest
    /// first
    Timeline,
    /// The node's test run as it goes: done and left, when it should end, each binary and each
    /// failure with its output
    Tests,
    /// The node's YAML, to edit and save
    Edit,
}

impl Tab {
    /// Every tab, in the order the sidebar shows them
    pub const ALL: [Tab; 8] = [
        Tab::Details,
        Tab::Changes,
        Tab::Comments,
        Tab::Decisions,
        Tab::History,
        Tab::Timeline,
        Tab::Tests,
        Tab::Edit,
    ];

    /// The tab's name, as the sidebar labels it
    pub fn label(self) -> &'static str {
        match self {
            Tab::Details => "Details",
            Tab::Changes => "Changes",
            Tab::Comments => "Comments",
            Tab::Decisions => "Decisions",
            Tab::History => "History",
            Tab::Timeline => "Timeline",
            Tab::Tests => "Tests",
            Tab::Edit => "Edit",
        }
    }

    /// The tab's name in lower case, for a page's attributes
    pub fn key(self) -> &'static str {
        match self {
            Tab::Details => "details",
            Tab::Changes => "changes",
            Tab::Comments => "comments",
            Tab::Decisions => "decisions",
            Tab::History => "history",
            Tab::Timeline => "timeline",
            Tab::Tests => "tests",
            Tab::Edit => "edit",
        }
    }
}

/// How the Changes tab draws a revision's files, which the viewer picks and the browser keeps
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
    /// Each outlined file's changes grouped by the types and functions they change
    Semantic,
    /// Each file's hunks as git draws them
    Classic,
}

impl DiffMode {
    /// The key the browser keeps the mode under
    pub const STORAGE_KEY: &'static str = "reef-app-diff-mode";

    /// The mode as the browser keeps it, and as the toggle names it in its attributes
    pub fn key(self) -> &'static str {
        match self {
            DiffMode::Semantic => "semantic",
            DiffMode::Classic => "classic",
        }
    }

    /// The mode the browser kept, the semantic view for anything else
    ///
    /// # Arguments
    ///
    /// * `stored` - What the browser kept
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::side::DiffMode;
    ///
    /// assert_eq!(DiffMode::from_stored("classic"), DiffMode::Classic);
    /// assert_eq!(DiffMode::from_stored("anything"), DiffMode::Semantic);
    /// ```
    pub fn from_stored(stored: &str) -> DiffMode {
        if stored == DiffMode::Classic.key() {
            DiffMode::Classic
        } else {
            DiffMode::Semantic
        }
    }
}

/// What the Changes tab shows of the selected node, kept while another tab is open and let go
/// when another node is selected
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Review {
    /// The revision picked, or `None` for the latest
    pub revision: Signal<Option<u32>>,
    /// The files open, by the path each is shown under
    pub open: Signal<HashSet<String>>,
    /// The groups of each outlined file open, by the path it is shown under
    pub groups: Signal<HashMap<String, HashSet<String>>>,
    /// A line to bring into view once its file is drawn
    pub focus: Signal<Option<Anchor>>,
    /// The line the semantic view has opened the group of, so a group closed after stays closed
    pub applied: Signal<Option<Anchor>>,
}

/// The sidebar of the selected node
///
/// # Arguments
///
/// * `id` - The selected node's id
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `changes` - How many changes to the plan have come, which the editor reads the node again
///   on, and each doc's section too
#[component]
pub fn Sidebar(id: String, project: String, plan: String, changes: ReadSignal<u64>) -> Element {
    let mut view = use_context::<View>();
    // the plan's changes, which each doc it shows is read again on
    use_context_provider(|| docs::DocChanges(changes));
    // the project's queue, which a plan's page shares and a sidebar drawn alone lacks
    let queue = try_use_context::<Queue>();
    // what the Changes tab shows, which the tabs share
    let mut review = use_context_provider(|| Review {
        revision: Signal::new(None),
        open: Signal::new(HashSet::new()),
        groups: Signal::new(HashMap::new()),
        focus: Signal::new(None),
        applied: Signal::new(None),
    });
    // how many of the node's threads are open, which its tab says
    let open_threads = try_use_context::<threads::Threads>().map(|threads| {
        threads
            .of(&id)
            .iter()
            .filter(|thread| thread.is_open_published())
            .count()
    });
    // a newly selected node is read from its top, with none of its files open, while a newer
    // revision keeps the scroll
    let mut aside = use_signal(|| None::<dom::El>);
    let mut seen = use_signal(|| id.clone());
    use_effect(use_reactive!(|id| {
        if let Some(el) = aside.peek().as_ref() {
            dom::scroll_to_top(el);
        }
        if *seen.peek() != id {
            seen.set(id);
            review.revision.set(None);
            review.open.write().clear();
            review.groups.write().clear();
            review.focus.set(None);
            review.applied.set(None);
        }
    }));
    let Some(g) = view.graph() else {
        return rsx! {};
    };
    // a node the plan no longer has shows nothing until the selection lets it go
    let Some(i) = g.index_of(&id) else {
        return rsx! {};
    };
    let n = g.node(i);
    // its groups, outermost first, and whether it is a group drawn open
    let crumbs: Vec<(String, String)> = g
        .ancestors(i)
        .iter()
        .rev()
        .map(|&a| (g.node(a).id.clone(), g.node(a).title.clone()))
        .collect();
    let open = g.is_group(i).then(|| view.expanded.read().contains(&n.id));
    let (center_id, edit_id, changes_id, comments_id) =
        (id.clone(), id.clone(), id.clone(), id.clone());
    let (changes_project, changes_plan) = (project.clone(), plan.clone());
    let (decided_project, decided_plan, decided_id) = (project.clone(), plan.clone(), id.clone());
    let (history_project, history_plan, history_id) = (project.clone(), plan.clone(), id.clone());
    let (timeline_project, timeline_plan, timeline_id) =
        (project.clone(), plan.clone(), id.clone());
    let (tests_project, tests_plan, tests_id) = (project.clone(), plan.clone(), id.clone());
    let (details_project, details_plan) = (project.clone(), plan.clone());
    // what queuing it does: itself, or a group's members not done, and whether it is queued
    let queued = PlanName::new(project.clone(), plan.clone())
        .ok()
        .zip(queue)
        .and_then(|(name, queue)| queue.actions(&g, i, &name));
    let (status, status_text) = (status_class(&g, i), status_label(&g, i));
    // below the graph in the sidebar, whose head floats or docks the two together (C181)
    let split = view.panes.is_some_and(|panes| panes.side() == Side::Graph);
    let tab = *view.tab.read();
    let tab_class = |t: Tab| {
        if t == tab {
            "reef-app-tab on"
        } else {
            "reef-app-tab"
        }
    };
    rsx! {
        aside {
            class: "reef-side",
            onmounted: move |event| aside.set(dom::mounted(&event.data())),
            onclick: move |event| {
                let Some(clicked) = dom::target(&*event.data()) else {
                    return;
                };
                // a link in markup the sidebar was given, such as a trend's member, goes to its node
                if let Some(id) = dom::closest(&clicked, "[data-goto]").and_then(|a| dom::attr(&a, "data-goto")) {
                    event.prevent_default();
                    view.goto(&id);
                    return;
                }
                // a link naming a note opens its page in the docs, beside what shows, on a plan's
                // page (C173)
                if let Some(panes) = view.panes
                    && let Some(name) = dom::closest(&clicked, "[data-note]").and_then(|a| dom::attr(&a, "data-note"))
                {
                    event.prevent_default();
                    crate::notes::open_note(panes, &name);
                }
            },
            button {
                class: "reef-close",
                "data-act": "close",
                title: "Close (Esc)",
                onclick: move |_| view.close_side(),
                "×"
            }
            // on a plan's page, the button that floats the sidebar or docks it, but below the
            // graph, and the switch to the docs or the timeline the sidebar holds
            if !split {
                DockToggle {}
            }
            SidePanes {}
            div { class: "reef-badges",
                span { class: "reef-badge {status}", "{status_text}" }
                if n.optional {
                    span { class: "reef-badge optional", "optional" }
                }
                // its kind's badge before its id, as reef-draw's `kind_html` draws it (C146)
                if let Some(tag) = n.kind.tag() {
                    span { class: "reef-kind kind-{n.kind.as_str()}", title: "{tag}",
                        span { class: "reef-kind-label", "{n.kind.label()}" }
                        if let Some(number) = n.kind.number() {
                            span { class: "reef-kind-num", "{number}" }
                        }
                    }
                }
                code { class: "reef-id", "{n.id}" }
            }
            h2 { "{n.title}" }
            if !crumbs.is_empty() {
                div { class: "reef-crumbs",
                    for (k, (cid, ctitle)) in crumbs.into_iter().enumerate() {
                        if k > 0 {
                            " › "
                        }
                        a {
                            href: "javascript:void 0",
                            "data-goto": "{cid}",
                            onclick: move |event| {
                                event.prevent_default();
                                event.stop_propagation();
                                view.goto(&cid);
                            },
                            "{ctitle}"
                        }
                    }
                }
            }
            div { class: "reef-actions",
                if let Some(page) = n.page.clone() {
                    a { class: "reef-button", href: "{page}", "Open page" }
                }
                if let Some(open) = open {
                    button {
                        class: "reef-button",
                        "data-act": "toggle-sel",
                        onclick: move |_| view.toggle_selected(),
                        if open {
                            "Collapse"
                        } else {
                            "Expand"
                        }
                    }
                }
                button {
                    class: "reef-button",
                    "data-act": "center",
                    onclick: move |_| view.show_in_diagram(&center_id),
                    "Show in diagram"
                }
            }
            if let Some(actions) = queued {
                div { class: "reef-actions reef-app-queue-actions",
                    {
                        // each end asks first about its needs not done or queued ahead of it
                        let (top, bottom) = (actions.clone(), actions.clone());
                        rsx! {
                            button {
                                class: "reef-button",
                                "data-act": "queue-top",
                                disabled: actions.first.is_none(),
                                title: queue_title(&actions.first, "first"),
                                onclick: move |_| top.put(Place::Top),
                                "Queue first"
                            }
                            button {
                                class: "reef-button",
                                "data-act": "queue-bottom",
                                disabled: actions.last.is_none(),
                                title: queue_title(&actions.last, "last"),
                                onclick: move |_| bottom.put(Place::Bottom),
                                "Queue last"
                            }
                        }
                    }
                    if actions.held {
                        {
                            let QueueActions { queue, node, .. } = actions;
                            rsx! {
                                button {
                                    class: "reef-button",
                                    "data-act": "unqueue",
                                    onclick: move |_| queue.edit(QueueEdit::Remove { node: node.clone() }),
                                    "Off the queue"
                                }
                            }
                        }
                    }
                }
            }
            nav { class: "reef-app-tabs", role: "tablist",
                button {
                    class: tab_class(Tab::Details),
                    role: "tab",
                    "aria-selected": "{tab == Tab::Details}",
                    onclick: move |_| view.tab.set(Tab::Details),
                    "Details"
                }
                button {
                    class: tab_class(Tab::Changes),
                    role: "tab",
                    "aria-selected": "{tab == Tab::Changes}",
                    onclick: move |_| view.tab.set(Tab::Changes),
                    "Changes"
                }
                button {
                    class: tab_class(Tab::Comments),
                    role: "tab",
                    "aria-selected": "{tab == Tab::Comments}",
                    onclick: move |_| view.tab.set(Tab::Comments),
                    "Comments"
                    if let Some(open) = open_threads {
                        span { class: if open > 0 { "reef-app-count some" } else { "reef-app-count" }, "{open}" }
                    }
                }
                button {
                    class: tab_class(Tab::Decisions),
                    role: "tab",
                    "aria-selected": "{tab == Tab::Decisions}",
                    "data-tab": "decisions",
                    onclick: move |_| view.tab.set(Tab::Decisions),
                    "Decisions"
                }
                button {
                    class: tab_class(Tab::History),
                    role: "tab",
                    "aria-selected": "{tab == Tab::History}",
                    "data-tab": "history",
                    onclick: move |_| view.tab.set(Tab::History),
                    "History"
                }
                button {
                    class: tab_class(Tab::Timeline),
                    role: "tab",
                    "aria-selected": "{tab == Tab::Timeline}",
                    "data-tab": "timeline",
                    onclick: move |_| view.tab.set(Tab::Timeline),
                    "Timeline"
                }
                button {
                    class: tab_class(Tab::Tests),
                    role: "tab",
                    "aria-selected": "{tab == Tab::Tests}",
                    "data-tab": "tests",
                    onclick: move |_| view.tab.set(Tab::Tests),
                    "Tests"
                }
                button {
                    class: tab_class(Tab::Edit),
                    role: "tab",
                    "aria-selected": "{tab == Tab::Edit}",
                    onclick: move |_| view.tab.set(Tab::Edit),
                    "Edit"
                }
            }
            match tab {
                Tab::Details => rsx! {
                    Details { project: details_project, plan: details_plan, i }
                },
                Tab::Changes => rsx! {
                    Changes { project: changes_project, plan: changes_plan, id: changes_id }
                },
                Tab::Comments => rsx! {
                    Comments { id: comments_id }
                },
                Tab::Decisions => rsx! {
                    Decisions { project: decided_project, plan: decided_plan, id: decided_id }
                },
                Tab::History => rsx! {
                    History { project: history_project, plan: history_plan, id: history_id, changes }
                },
                Tab::Timeline => rsx! {
                    Timeline { project: timeline_project, plan: timeline_plan, id: timeline_id, changes }
                },
                Tab::Tests => rsx! {
                    Tests { project: tests_project, plan: tests_plan, id: tests_id }
                },
                Tab::Edit => rsx! {
                    NodeEditor { project, plan, id: edit_id, changes }
                },
            }
        }
    }
}

/// A sidebar section, open, whose header folds it
///
/// # Arguments
///
/// * `head` - The header's markup
/// * `class` - A class of its own, if any
/// * `children` - Its body
#[component]
pub fn Sec(head: String, class: Option<&'static str>, children: Element) -> Element {
    let class = match class {
        Some(c) => format!("reef-sec {c}"),
        None => "reef-sec".to_string(),
    };
    rsx! {
        details { class: "{class}", open: true,
            summary { class: "reef-sec-head",
                h3 { dangerous_inner_html: "{head}" }
            }
            div { class: "reef-sec-body", {children} }
        }
    }
}
