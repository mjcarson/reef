//! A merged plan's review: what its merge left to promote to its project or leave in the plan,
//! opened from the plan bar (C174)
//!
//! - **A button in the bar while anything is left.** [`ReviewButton`] counts the open items, and
//!   shows only while there are any, or while its panel is open, so a plan that never merged
//!   keeps the bar as it was.
//! - **A panel over the stage**, as the Sessions panel is: [`ReviewPanel`] lists each item by its
//!   link, what it is, why it was listed, its title, and why a flagged one was held, with a
//!   Promote and a Leave button. A refusal is shown in its row.
//! - **An item's link opens it** as a search hit does: a node on the canvas, a note or a page in
//!   the sidebar's docs.
//! - **It follows the plan's stream.** An item listed, promoted or left anywhere reads the list
//!   again, through [`use_promotion_changes`], so a row decided goes with no reload.

use dioxus::prelude::*;
use reef_api::{ItemOf, Promoted, PromotionItem, PromotionKind};

use crate::calls;
use crate::live::use_promotion_changes;
use crate::notes::note_path;
use crate::panes::{Open, Panes, Side};
use crate::search::NodeAsk;
use crate::sign_in::CallFailed;

/// What a plan's review shares between its button and its panel
#[derive(Clone, Copy)]
pub struct ReviewList {
    /// The open items, read again after each change to them
    items: Resource<Result<Vec<PromotionItem>, ServerFnError>>,
    /// Whether the panel is open
    open: Signal<bool>,
}

impl ReviewList {
    /// How many items are open, none while they are read
    fn count(&self) -> usize {
        match &*self.items.read() {
            Some(Ok(items)) => items.len(),
            _ => 0,
        }
    }
}

/// Reads what a plan's merge left to promote or leave, again after each change to it, and
/// provides it to the bar's button and the stage's panel
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
pub fn use_review(project: ReadSignal<String>, plan: ReadSignal<String>) -> ReviewList {
    let changes = use_promotion_changes();
    let items = use_resource(move || async move {
        let _ = changes();
        calls::promotions(project(), plan()).await
    });
    let open = use_signal(|| false);
    use_context_provider(|| ReviewList { items, open })
}

/// The bar's button that opens the review, counting what is left to promote or leave, shown
/// only while anything is
#[component]
pub fn ReviewButton() -> Element {
    let review = use_context::<ReviewList>();
    let mut open = review.open;
    let count = review.count();
    if count == 0 && !open() {
        return rsx! {};
    }
    rsx! {
        button {
            class: "reef-button reef-app-review-toggle",
            "aria-pressed": "{open}",
            title: "What this plan's merge left to promote to its project or leave in the plan",
            onclick: move |_| {
                let shown = *open.peek();
                open.set(!shown);
            },
            "Review"
            span { class: "reef-app-count", "{count}" }
        }
    }
}

/// The review panel: each item a plan's merge left open, with a Promote and a Leave button
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `panes` - The plan's panes, whose sidebar a note's or a page's link opens in
#[component]
pub fn ReviewPanel(project: ReadSignal<String>, plan: ReadSignal<String>, panes: Panes) -> Element {
    let review = use_context::<ReviewList>();
    let mut open = review.open;
    if !open() {
        return rsx! {};
    }
    let body = match &*review.items.read() {
        None => rsx! {
            p { class: "reef-app-muted", "Loading…" }
        },
        Some(Err(error)) => rsx! {
            CallFailed { error: error.clone(), doing: "Reading what the merge left" }
        },
        Some(Ok(items)) if items.is_empty() => rsx! {
            p { class: "reef-app-muted reef-app-review-none", "Nothing is left to promote or leave." }
        },
        Some(Ok(items)) => rsx! {
            ul { class: "reef-app-review-items",
                for item in items.clone() {
                    ReviewRow { key: "{item.item}", item, project, plan, panes }
                }
            }
        },
    };
    rsx! {
        aside { class: "reef-app-review", "aria-label": "Review",
            div { class: "reef-app-sessions-head",
                h2 { "Review" }
                button {
                    class: "reef-app-queue-off",
                    title: "Close",
                    onclick: move |_| open.set(false),
                    "×"
                }
            }
            p { class: "reef-app-muted reef-app-review-hint",
                "What this plan's merge left. Promote copies a note or a page to the project, over its own, or keeps a feature or an issue in its registers. Leave keeps it in the plan alone."
            }
            {body}
        }
    }
}

/// What an item's kind says in its row
///
/// # Arguments
///
/// * `item` - The listed item
fn kind_said(item: &PromotionItem) -> String {
    match item.kind {
        PromotionKind::Note | PromotionKind::Page => {
            format!("{}, {}", item.kind.as_str(), item.listed.as_str())
        }
        PromotionKind::Feature | PromotionKind::Issue => item.kind.as_str().to_string(),
    }
}

/// One listed item: its link, which opens it, what it is and why it was listed, its title, why
/// a flagged one was held, and its buttons
///
/// # Arguments
///
/// * `item` - The listed item
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `panes` - The plan's panes, whose sidebar a note's or a page's link opens in
#[component]
fn ReviewRow(
    item: PromotionItem,
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    panes: Panes,
) -> Element {
    let review = use_context::<ReviewList>();
    let ask = try_use_context::<NodeAsk>();
    let mut problem = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    // what its link opens: a node on the canvas, a note or a page in the sidebar's docs
    let link = item.item.clone();
    let opens = move |_| match ItemOf::parse(&link) {
        Some(ItemOf::Node(id)) => {
            if let Some(ask) = ask {
                ask.show(id.to_string(), None);
            }
        }
        Some(ItemOf::Note(name)) => {
            panes.open_side(Open {
                path: note_path(name),
                anchor: String::new(),
            });
            panes.set_side(Side::Docs);
        }
        Some(ItemOf::Page(path)) => {
            panes.open_side(Open {
                path: path.to_string(),
                anchor: String::new(),
            });
            panes.set_side(Side::Docs);
        }
        None => {}
    };
    // promoting or leaving it, its refusal said in its row, the list read again either way
    let decide = move |item: String, leave: bool| {
        let mut items = review.items;
        async move {
            busy.set(true);
            let decided = calls::promote(project(), plan(), item.clone(), leave).await;
            let said = match decided {
                Ok(Promoted::Applied { .. } | Promoted::Left { .. }) => None,
                Ok(Promoted::Unknown { reason, .. }) => Some(reason),
                Ok(Promoted::Refused(problems)) => Some(
                    problems
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("; "),
                ),
                Err(error) => Some(error.to_string()),
            };
            problem.set(said);
            busy.set(false);
            items.restart();
        }
    };
    let gone = item.gone;
    let kind = kind_said(&item);
    let (to_promote, to_leave) = (item.item.clone(), item.item.clone());
    rsx! {
        li { class: "reef-app-review-item", "data-item": "{item.item}",
            div { class: "reef-app-review-top",
                button { class: "reef-app-review-link", title: "Open it", onclick: opens, "{item.item}" }
                span { class: "reef-app-review-kind", {kind} }
            }
            if gone {
                p { class: "reef-app-review-title reef-app-muted", "Gone from the plan" }
            } else if !item.title.is_empty() {
                p { class: "reef-app-review-title", "{item.title}" }
            }
            if let Some(held) = item.held.clone().filter(|held| !held.is_empty()) {
                p { class: "reef-app-review-held", "Held: {held}" }
            }
            if let Some(said) = problem() {
                p { class: "reef-app-error reef-app-review-refused", {said} }
            }
            div { class: "reef-app-actions reef-app-review-acts",
                button {
                    class: "reef-button",
                    "data-act": "promote",
                    disabled: gone || busy(),
                    onclick: move |_| decide(to_promote.clone(), false),
                    "Promote"
                }
                button {
                    class: "reef-button",
                    "data-act": "leave",
                    disabled: busy(),
                    onclick: move |_| decide(to_leave.clone(), true),
                    "Leave"
                }
            }
        }
    }
}
