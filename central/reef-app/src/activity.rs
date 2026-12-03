//! A plan's timeline: every write to its nodes and pages, newest first, in the main area (C141)
//!
//! - **A third choice for the main area,** beside the graph and the docs, kept per plan as they
//!   are. It takes the diagram's place as the docs do, so the camera, open groups and selection
//!   stand while it shows, and it moves to the sidebar as they do (C181).
//! - **A line a write,** as `reef plan log` prints them: when, relative and exact on hover as
//!   the front page's times are, who, a whole plan's write tagged, then each node it changed,
//!   with its id, the version it left it at, its title and what it changed, and each page it
//!   edited. A node it took to done
//!   carries the done badge.
//! - **The titles are the plan's own now,** from the graph drawn, so a node removed or moved
//!   since is named by its id alone, with nothing to open.
//! - **Its links open beside it.** A node's id selects the node with its sidebar open, as a
//!   `node:` link in the docs does, and a page's path opens it in the docs beside it: the
//!   sidebar's beside the timeline in the main area, the main area's beside the timeline in the
//!   sidebar, so the timeline stays as it was.
//! - **The newest 200 first, older ones on asking.** "Older changes" reads 200 more, from the
//!   newest each time, so a write while older ones are shown leaves no gap among them.
//! - **Read again on each change to the plan,** to its nodes or its pages, so a write from the
//!   terminal shows at the top while it is open.
//! - **A calendar of its node changes atop it** (C142, `calendar`), a cell a day or an hour, read
//!   again on each change as the writes are. Pressing a cell shows only the writes within its
//!   span, read from the server as the timeline's are, and pressing it again all of them.

use dioxus::prelude::*;
use reef_api::{Edited, HISTORY_MAX, Touched, Wrote};
use std::collections::BTreeMap;

use crate::calendar::{Calendar, CalendarSwitch, Picked, keep_by, use_calendar_by};
use crate::calls;
use crate::canvas::{View, dom};
use crate::explorer::{ago, use_clock};
use crate::panes::{Open, Panes, SideHead};
use crate::side::when;

/// What a plan's timeline with no write kept says
const NO_WRITE: &str =
    "No change to this plan is kept yet. Each write from now on is, with who made it.";

/// The plan's timeline in the main area, in the graph's place, left of the sidebar when it shows
///
/// # Arguments
///
/// * `panes` - The plan's panes
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `changes` - How many changes to the plan have come, which read the timeline again
#[component]
pub fn MainTimeline(
    panes: Panes,
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    changes: ReadSignal<u64>,
) -> Element {
    rsx! {
        div { class: "reef-app-activity-main",
            PlanTimeline { panes, project, plan, changes }
        }
    }
}

/// The plan's timeline in the sidebar, beside the graph or the docs (C181)
///
/// # Arguments
///
/// * `panes` - The plan's panes
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `changes` - How many changes to the plan have come, which read the timeline again
#[component]
pub fn SideTimeline(
    panes: Panes,
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    changes: ReadSignal<u64>,
) -> Element {
    rsx! {
        aside { class: "reef-side reef-app-side-timeline",
            SideHead {}
            PlanTimeline { panes, project, plan, changes }
        }
    }
}

/// The plan's timeline, in either pane: its calendar, then its writes, read again after each
/// change to the plan
///
/// # Arguments
///
/// * `panes` - The plan's panes
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `changes` - How many changes to the plan have come, which read the timeline again
#[component]
fn PlanTimeline(
    panes: Panes,
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    changes: ReadSignal<u64>,
) -> Element {
    let view = use_context::<View>();
    // how many writes to show, more on asking
    let mut count = use_signal(|| HISTORY_MAX);
    // the calendar's cell a day or an hour, as the browser kept it, and the cell picked, if any
    let mut by = use_calendar_by();
    let mut picked = use_signal(|| None::<Picked>);
    // the calendar's counts in the browser's zone, read again after each change to the plan
    let counts = use_resource(move || async move {
        let _ = changes();
        calls::activity_counts(project(), plan(), by(), dom::time_zone()).await
    });
    // read in the client alone, after each change to the plan, a cell picked or ask for older
    // writes, the last read standing meanwhile
    let activity = use_resource(move || async move {
        let _ = changes();
        let (from, to) = picked().map_or((0, u64::MAX), |cell| (cell.start, cell.end));
        calls::plan_activity(project(), plan(), count(), from, to).await
    });
    // a cell picked or unpicked shows its writes from the newest
    let on_pick = move |cell: Option<Picked>| {
        count.set(HISTORY_MAX);
        picked.set(cell);
    };
    // and Days or Hours, kept, lets go of the cell picked
    let on_by = move |next| {
        keep_by(next);
        count.set(HISTORY_MAX);
        picked.set(None);
        by.set(next);
    };
    let calendar = match &*counts.read() {
        None => rsx! {
            p { class: "reef-app-muted reef-app-calendar-wait", "Loading…" }
        },
        Some(Err(error)) => rsx! {
            p { class: "reef-app-error", "Counting the plan's changes failed: {error}" }
        },
        Some(Ok(counts)) => rsx! {
            Calendar { counts: counts.clone(), picked: picked(), on_pick }
        },
    };
    // the heading names the cell picked, if one is
    let shown = picked();
    let heading = match &shown {
        Some(cell) => format!("Changes on {}", cell.label),
        None => "Changes".to_string(),
    };
    let read = activity.read();
    let body = match &*read {
        None => rsx! {
            p { class: "reef-app-muted", "Loading…" }
        },
        Some(Err(error)) => rsx! {
            p { class: "reef-app-error", "Reading the plan's changes failed: {error}" }
        },
        // a cell picked that holds no write says so, rather than that none is kept
        Some(Ok(activity)) if activity.page.writes.is_empty() && shown.is_some() => {
            let on = shown
                .as_ref()
                .map(|cell| cell.label.clone())
                .unwrap_or_default();
            rsx! {
                p { class: "reef-app-muted reef-app-history-none", "No change to the plan on {on}." }
            }
        }
        Some(Ok(activity)) => {
            // the title of each node its writes name that the plan has now
            let titles = titles(view, &activity.page.writes);
            rsx! {
                Writes {
                    writes: activity.page.writes.clone(),
                    read_at: activity.now,
                    titles,
                    on_node: move |id: String| view.goto(&id),
                    on_page: move |path: String| {
                        // the page opens in the docs beside the timeline, in whichever pane
                        panes.open_docs(Open { path, anchor: String::new() });
                    },
                }
                if activity.page.older.is_some() {
                    p { class: "reef-app-actions reef-app-history-more",
                        button {
                            class: "reef-button reef-app-activity-older",
                            r#type: "button",
                            title: "Show the next 200 changes, older than these",
                            onclick: move |_| count.set(count() + HISTORY_MAX),
                            "Older changes"
                        }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: "reef-app-activity",
            div { class: "reef-app-activity-head",
                h2 { class: "reef-app-activity-title", "Activity" }
                CalendarSwitch { by: by(), on_by }
            }
            {calendar}
            div { class: "reef-app-activity-head",
                h2 { class: "reef-app-activity-title reef-app-changes-title", "{heading}" }
                if shown.is_some() {
                    button {
                        class: "reef-button reef-app-activity-all",
                        r#type: "button",
                        title: "Show every change to the plan again",
                        onclick: move |_| {
                            count.set(HISTORY_MAX);
                            picked.set(None);
                        },
                        "All changes"
                    }
                }
            }
            {body}
        }
    }
}

/// The title of each node some writes name that the plan's graph has now, by id
///
/// # Arguments
///
/// * `view` - The plan's view, whose graph is drawn
/// * `writes` - The writes
fn titles(view: View, writes: &[Wrote]) -> BTreeMap<String, String> {
    // nothing is named until the plan's payload has come
    let Some(graph) = view.graph() else {
        return BTreeMap::new();
    };
    // each node named, looked up in the graph, a node it no longer has left out
    writes
        .iter()
        .flat_map(|wrote| wrote.nodes.iter())
        .filter_map(|touched| {
            graph
                .index_of(&touched.name)
                .map(|i| (touched.name.clone(), graph.node(i).title.clone()))
        })
        .collect()
}

/// A plan's writes as a list, newest first, a line a write, or a word that none is kept
///
/// # Arguments
///
/// * `writes` - The writes, newest first
/// * `read_at` - When the server read them, which relative times count from
/// * `titles` - The title of each node they name that the plan has now, by id
/// * `on_node` - Opens a node, by id
/// * `on_page` - Opens a page, by path
#[component]
pub fn Writes(
    writes: Vec<Wrote>,
    read_at: u64,
    titles: BTreeMap<String, String>,
    on_node: EventHandler<String>,
    on_page: EventHandler<String>,
) -> Element {
    // the server's clock as it read them, ticking on
    let now = use_clock(read_at);
    // nothing kept is said plainly
    if writes.is_empty() {
        return rsx! {
            p { class: "reef-app-muted reef-app-history-none", "{NO_WRITE}" }
        };
    }
    rsx! {
        ol { class: "reef-app-writes",
            for wrote in writes.iter() {
                {write_line(wrote, now(), &titles, on_node, on_page)}
            }
        }
    }
}

/// One write as a line: when, who and whether it wrote the whole plan, then each node and page
/// it changed
///
/// # Arguments
///
/// * `wrote` - The write
/// * `now` - The time now, which relative times count back from
/// * `titles` - The title of each node it names that the plan has now, by id
/// * `on_node` - Opens a node, by id
/// * `on_page` - Opens a page, by path
fn write_line(
    wrote: &Wrote,
    now: u64,
    titles: &BTreeMap<String, String>,
    on_node: EventHandler<String>,
    on_page: EventHandler<String>,
) -> Element {
    // when, relative and exact, and who made it, if anyone known did
    let relative = ago(now, wrote.at);
    let exact = when(wrote.at);
    let who = wrote.author.describe();
    rsx! {
        li { class: "reef-app-write", "data-at": "{wrote.at}",
            div { class: "reef-app-write-head",
                span { class: "reef-app-muted reef-app-write-when", title: "{exact}", "{relative}" }
                if let Some(who) = who {
                    " · "
                    span { class: "reef-app-author", "{who}" }
                }
                if wrote.whole_plan {
                    " "
                    span {
                        class: "reef-app-tag reef-app-whole-plan",
                        title: "Written with the whole plan at once, as an import is",
                        "whole plan"
                    }
                }
            }
            ul { class: "reef-app-write-subjects",
                for touched in wrote.nodes.iter() {
                    {node_line(touched, titles, wrote.done.contains(&touched.name), on_node)}
                }
                for touched in wrote.pages.iter() {
                    {page_line(touched, on_page)}
                }
            }
        }
    }
}

/// One node a write changed: its id, which opens it while the plan has it, the version the
/// write left it at, its title, whether the write took it to done, and what it changed
///
/// # Arguments
///
/// * `touched` - What the write changed of it
/// * `titles` - The title of each node the plan has now, by id
/// * `done` - Whether the write took it to done
/// * `on_node` - Opens a node, by id
fn node_line(
    touched: &Touched,
    titles: &BTreeMap<String, String>,
    done: bool,
    on_node: EventHandler<String>,
) -> Element {
    // the version it was left at, its title if the plan has it now, and what the write changed
    let id = &touched.name;
    let version = touched.version.map(|version| format!("v{version}"));
    let title = titles.get(id).filter(|title| !title.is_empty()).cloned();
    let what = touched.describe();
    // the id its button opens
    let open = id.clone();
    rsx! {
        li { class: "reef-app-write-node", "data-node": "{id}",
            if titles.contains_key(id) {
                button {
                    class: "reef-app-write-id",
                    r#type: "button",
                    title: "Show {id} in the sidebar",
                    onclick: move |_| on_node.call(open.clone()),
                    code { "{touched.name}" }
                }
            } else {
                code {
                    class: "reef-app-write-id gone",
                    title: "The plan has no {touched.name} now",
                    "{touched.name}"
                }
            }
            if let Some(version) = version {
                " "
                span { class: "reef-app-write-version", "{version}" }
            }
            if let Some(title) = title {
                " "
                span { class: "reef-app-write-title", "{title}" }
            }
            if done {
                " "
                span { class: "reef-badge s-done", "done" }
            }
            " "
            span { class: "reef-app-write-what", "{what}" }
        }
    }
}

/// One page a write changed: its path, which opens it in the docs beside the timeline unless the
/// write removed it, the version the write left it at, and what it changed
///
/// # Arguments
///
/// * `touched` - What the write changed of it
/// * `on_page` - Opens a page, by path
fn page_line(touched: &Touched, on_page: EventHandler<String>) -> Element {
    // a page the write removed has nothing left to open
    let removed = touched.edits.contains(&Edited::Removed);
    let path = &touched.name;
    let version = touched.version.map(|version| format!("v{version}"));
    let what = touched.describe();
    // the path its button opens
    let open = path.clone();
    rsx! {
        li { class: "reef-app-write-page", "data-page": "{path}",
            if removed {
                span { class: "reef-app-write-path gone", "{touched.name}" }
            } else {
                button {
                    class: "reef-app-write-path",
                    r#type: "button",
                    title: "Open {path} in the docs beside the timeline",
                    onclick: move |_| on_page.call(open.clone()),
                    "{touched.name}"
                }
            }
            if let Some(version) = version {
                " "
                span { class: "reef-app-write-version", "{version}" }
            }
            " "
            span { class: "reef-app-write-what", "{what}" }
        }
    }
}
