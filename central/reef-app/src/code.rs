//! A section's code (C191): the items a page's section or a note ties, each opened from the
//! code central reef keeps
//!
//! A tied section's heading carries a mark the service rendered into it, which opens the
//! section's code in a panel at the docs pane's right edge, and a note's page lists its code
//! below its text. Either lists each tied item, flagged where it changed since its section was
//! stamped. An item opened shows its source at the newest commit ingested, highlighted, and a
//! flagged one its diff since its stamp first, with **Confirm** for one that changed, which
//! stamps that tie alone again at the commit it showed.

use dioxus::prelude::*;
use reef_api::{FileDiff, FileStatus, TieConfirmed, TiedSource};
use reef_model::{SectionCode, TieChange, TiedItem};
use std::collections::BTreeSet;

use crate::calls;
use crate::side::diff::Diff;
use crate::sign_in::CallFailed;

/// The first twelve digits of a commit's id, as a reader is shown one
///
/// # Arguments
///
/// * `sha` - The commit's full id
///
/// # Examples
///
/// ```
/// use reef_app::code::short;
///
/// assert_eq!(short(&"ab".repeat(20)), "abababababab");
/// assert_eq!(short("abc"), "abc");
/// ```
pub fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

/// What a flagged item's change says it wants of its section
///
/// # Arguments
///
/// * `change` - How the item changed since its section was stamped
fn wants(change: &TieChange) -> &'static str {
    match change {
        TieChange::Changed => "Its section may no longer hold: edit it, or confirm it still does.",
        TieChange::Gone => "Its item is gone: edit the section to say what took its place.",
        TieChange::Moved { .. } => "Its item moved: edit the section's link to name it there.",
    }
}

/// A tied item's diff since its stamp, as the Changes tab draws a file's
///
/// # Arguments
///
/// * `source` - The item opened, with its hunks
fn diff_file(source: &TiedSource) -> FileDiff {
    // a file of one piece, which no thread can be started on
    FileDiff {
        status: FileStatus::Modified,
        old_path: Some(source.file.clone()),
        new_path: Some(source.file.clone()),
        old_mode: None,
        new_mode: None,
        old_id: None,
        new_id: None,
        binary: false,
        too_large: false,
        hunks: source.diff.clone().unwrap_or_default(),
        outline: None,
    }
}

/// The items one section or note ties, each opening its source below it, flagged ones marked
/// with how they changed
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The chapter's path from the root of the plan's docs
/// * `section` - The section's or note's tied items
/// * `on_confirmed` - What a confirm that stamped a tie does, such as reading the chapter again
#[component]
pub fn TiedItems(
    project: String,
    plan: String,
    path: String,
    section: SectionCode,
    on_confirmed: EventHandler<()>,
) -> Element {
    // the items open, by their links
    let mut open = use_signal(BTreeSet::<String>::new);
    rsx! {
        ul { class: "reef-app-tied", "data-anchor": "{section.anchor}",
            for item in section.items.iter().cloned() {
                {
                    let shown = open.read().contains(&item.link);
                    let link = item.link.clone();
                    let flagged = item.change.is_some();
                    rsx! {
                        li {
                            key: "{item.link}",
                            class: if flagged { "reef-app-tied-item flagged" } else { "reef-app-tied-item" },
                            "data-link": "{item.link}",
                            button {
                                r#type: "button",
                                class: "reef-app-tied-head",
                                "aria-expanded": "{shown}",
                                title: "{item.link}",
                                onclick: move |_| {
                                    let mut open = open.write();
                                    if !open.remove(&link) {
                                        open.insert(link.clone());
                                    }
                                },
                                ItemHead { item: item.clone() }
                            }
                            if shown {
                                ItemView {
                                    project: project.clone(),
                                    plan: plan.clone(),
                                    path: path.clone(),
                                    anchor: section.anchor.clone(),
                                    link: item.link.clone(),
                                    on_confirmed,
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A tied item's line in its list: how it changed if it is flagged, its name, its kind and its
/// file
///
/// # Arguments
///
/// * `item` - The item
#[component]
pub fn ItemHead(item: TiedItem) -> Element {
    rsx! {
        if let Some(change) = &item.change {
            span { class: "reef-app-tied-flag", "data-change": "{change}", "\u{2691} {change}" }
        }
        code { class: "reef-app-tied-name", "{item.name}" }
        span { class: "reef-app-tied-kind", "{item.kind.label()}" }
        span { class: "reef-app-tied-file", "{item.path}" }
    }
}

/// One tied item opened: read from the code central reef keeps, then its diff since its stamp
/// for a flagged one, with **Confirm** for one that changed, then its source today
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The chapter's path from the root of the plan's docs
/// * `anchor` - The section's anchor, or empty for a note's
/// * `link` - The tie's link as written
/// * `on_confirmed` - What a confirm that stamped the tie does
#[component]
pub fn ItemView(
    project: String,
    plan: String,
    path: String,
    anchor: String,
    link: String,
    on_confirmed: EventHandler<()>,
) -> Element {
    // read when it opens, and again once a confirm says how it stands
    let mut reread = use_signal(|| 0_u64);
    let read = (
        project.clone(),
        plan.clone(),
        path.clone(),
        anchor.clone(),
        link.clone(),
    );
    let source = use_resource(move || {
        let (project, plan, path, anchor, link) = read.clone();
        async move {
            let _ = reread();
            calls::tied_source(project, plan, path, anchor, link).await
        }
    });
    rsx! {
        div { class: "reef-app-tied-view",
            match &*source.read() {
                Some(Ok(Some(source))) => rsx! {
                    Opened {
                        project: project.clone(),
                        plan: plan.clone(),
                        path: path.clone(),
                        anchor: anchor.clone(),
                        link: link.clone(),
                        source: source.clone(),
                        on_confirmed: move |_| {
                            reread += 1;
                            on_confirmed.call(());
                        },
                        on_stale: move |_| reread += 1,
                    }
                },
                Some(Ok(None)) => rsx! {
                    p { class: "reef-app-muted", "Its section no longer ties " code { "{link}" } "." }
                },
                Some(Err(error)) => rsx! {
                    CallFailed { error: error.clone(), doing: "Reading the item's code" }
                },
                None => rsx! {
                    p { class: "reef-app-muted", "Loading…" }
                },
            }
        }
    }
}

/// A tied item as read: where it is and at which commit, a flagged one's diff and what it
/// wants, **Confirm** for one that changed, then its source highlighted
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The chapter's path from the root of the plan's docs
/// * `anchor` - The section's anchor, or empty for a note's
/// * `link` - The tie's link as written
/// * `source` - The item as read
/// * `on_confirmed` - What a confirm that stamped the tie does
/// * `on_stale` - What a confirm refused as stale does, such as reading the item again
#[component]
pub fn Opened(
    project: String,
    plan: String,
    path: String,
    anchor: String,
    link: String,
    source: TiedSource,
    on_confirmed: EventHandler<()>,
    on_stale: EventHandler<()>,
) -> Element {
    // a confirm being sent, and what the last one said if it stamped nothing
    let mut sending = use_signal(|| false);
    let mut said = use_signal(|| None::<String>);
    let lines = source
        .span
        .map(|span| format!("{}:{}\u{2013}{}", source.file, span.start, span.end))
        .unwrap_or_else(|| source.file.clone());
    let at = short(&source.commit).to_string();
    let since = short(&source.stamped).to_string();
    let changed = source.change == Some(TieChange::Changed);
    let commit = source.commit.clone();
    let on_confirm = move |_| {
        let (project, plan, path, anchor, link, commit) = (
            project.clone(),
            plan.clone(),
            path.clone(),
            anchor.clone(),
            link.clone(),
            commit.clone(),
        );
        spawn(async move {
            sending.set(true);
            match calls::confirm_tie(project, plan, path, anchor, link, commit).await {
                Ok(TieConfirmed::Confirmed) => {
                    said.set(None);
                    on_confirmed.call(());
                }
                Ok(TieConfirmed::Stale(why)) => {
                    said.set(Some(why));
                    on_stale.call(());
                }
                Ok(TieConfirmed::Refused(why)) => said.set(Some(why)),
                Err(error) => said.set(Some(format!("Confirming it failed: {error}"))),
            }
            sending.set(false);
        });
    };
    rsx! {
        p { class: "reef-app-tied-at",
            code { "{source.path}" }
            " in {lines} at "
            code { class: "reef-app-tied-commit", "{at}" }
        }
        if let Some(change) = &source.change {
            div { class: "reef-app-tied-change", "data-change": "{change}",
                p { class: "reef-app-tied-since",
                    "\u{2691} {change} since its stamp at "
                    code { "{since}" }
                    ". {wants(change)}"
                }
                Diff { revision: 0, file: diff_file(&source) }
                if changed {
                    div { class: "reef-app-tied-confirm",
                        button {
                            r#type: "button",
                            class: "reef-button reef-app-confirm",
                            "data-act": "confirm",
                            disabled: sending(),
                            title: "Say its section still holds: stamp this tie again at {at}",
                            onclick: on_confirm,
                            if sending() { "Confirming…" } else { "Confirm" }
                        }
                    }
                }
                if let Some(said) = said() {
                    p { class: "reef-app-error reef-app-tied-said", "{said}" }
                }
            }
        }
        match &source.html {
            Some(html) => rsx! {
                div { class: "reef-app-tied-source", dangerous_inner_html: "{html}" }
            },
            None => rsx! {
                p { class: "reef-app-muted", "No item is at " code { "{source.file}" } " now." }
            },
        }
    }
}
