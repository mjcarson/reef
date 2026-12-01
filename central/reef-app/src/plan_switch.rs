//! The plan page's switcher: a tab for each plan of the project in one row, the tabs the row has
//! no room for folded into a menu, and the shown plan's tab always in the row (C165)

use crate::app::{Route, follows};
use crate::calls::ProjectPlans;
use crate::canvas::dom::{self, El};
use dioxus::prelude::*;

/// The space between two of the row's tabs, in CSS pixels, as `.reef-app-plan-switch`'s gap
const GAP: f64 = 5.0;

/// Room kept beside the menu's button for its count to grow a digit once tabs fold
const SLACK: f64 = 10.0;

/// The space between the menu's button and the menu, and between the menu and the window's edge
const EDGE: f64 = 4.0;

/// Which of the switcher's tabs fold into its menu, given the room its row has
///
/// Every tab stays in the row when they all fit. Otherwise the shown plan's tab is kept first,
/// and the others fill what room is left beside the menu's button in their order, the first that
/// doesn't fit folding with every one after it. The shown plan's tab never folds, even into a
/// row too narrow for it.
///
/// # Arguments
///
/// * `widths` - Each tab's width, in the order the tabs are listed
/// * `shown` - Which of them is the shown plan's, if one is
/// * `room` - The width the row has for its tabs
/// * `gap` - The space between two tabs
/// * `more` - The width the menu's button takes, with its gap
pub fn fold(widths: &[f64], shown: Option<usize>, room: f64, gap: f64, more: f64) -> Vec<bool> {
    // every tab in the row, if they all fit
    let gaps = gap * widths.len().saturating_sub(1) as f64;
    let all: f64 = widths.iter().sum::<f64>() + gaps;
    if all <= room {
        return vec![false; widths.len()];
    }
    // the shown plan's tab first, then the others in order until one doesn't fit
    let budget = room - more;
    let mut used = shown.and_then(|i| widths.get(i)).copied().unwrap_or(0.0);
    let mut full = false;
    widths
        .iter()
        .enumerate()
        .map(|(i, width)| {
            // the shown plan's tab is always in the row
            if Some(i) == shown {
                return false;
            }
            // a tab after one that folded folds too, so the row keeps the listing's order
            let needs = if used > 0.0 { gap + width } else { *width };
            if full || used + needs > budget {
                full = true;
                return true;
            }
            used += needs;
            false
        })
        .collect()
}

/// A plan's tab in the switcher
#[derive(Debug, Clone, PartialEq)]
struct Tab {
    /// The plan's name within its project
    name: String,
    /// Its page
    route: Route,
    /// What it follows, as the front page shows it
    follows: String,
    /// Whether it is the plan shown
    on: bool,
}

/// The class of a tab that links another plan, folded into the menu or in the row
///
/// # Arguments
///
/// * `fold` - Whether it is folded into the menu
fn tab_class(fold: bool) -> &'static str {
    if fold {
        "reef-app-plan-tab folded"
    } else {
        "reef-app-plan-tab"
    }
}

/// The plan page's switcher: each plan of the project, with the branch it follows, the one shown
/// marked and each other a link to its page, those the row has no room for in a menu
///
/// # Arguments
///
/// * `listing` - The project and its plans
/// * `plan` - The plan shown
#[component]
pub fn PlanSwitch(listing: ProjectPlans, plan: String) -> Element {
    // each plan's name, its route, what it follows, and whether it is the one shown
    let tabs: Vec<Tab> = listing
        .plans
        .iter()
        .map(|info| Tab {
            name: info.name.plan.clone(),
            route: Route::PlanPage {
                project: info.name.project.clone(),
                plan: info.name.plan.clone(),
                node: String::new(),
            },
            follows: follows(&listing.project, info),
            on: info.name.plan == plan,
        })
        .collect();
    // the row once mounted, the room it has once measured, which tabs fold, and its least width
    let mut nav = use_signal(|| None::<El>);
    let mut room = use_signal(|| None::<f64>);
    let mut folded = use_signal(Vec::<bool>::new);
    let mut least = use_signal(|| 0.0_f64);
    // where the menu of folded plans is open, if it is, and its own size, to keep it inside
    let mut menu = use_signal(|| None::<(f64, f64)>);
    let mut size = use_signal(|| (0.0_f64, 0.0_f64));
    // the tabs measured again as the row's room changes, or the plans or the one shown do
    use_effect(use_reactive!(|listing, plan| {
        // nothing folds until the row is mounted and measured
        let Some(room) = room() else {
            return;
        };
        let Some(el) = nav.read().clone() else {
            return;
        };
        // each tab's own width, a folded one's too, and the menu's button's
        let widths: Vec<f64> = dom::query_all(&el, ".reef-app-plan-tab")
            .iter()
            .map(|tab| dom::bounds(tab).width)
            .collect();
        let more = dom::query(&el, ".reef-app-plan-more")
            .map(|button| dom::bounds(&button).width + GAP + SLACK)
            .unwrap_or(0.0);
        // the tabs that fold, if the row is drawn for these plans yet
        let shown = listing.plans.iter().position(|info| info.name.plan == plan);
        if widths.len() != listing.plans.len() {
            return;
        }
        let next = fold(&widths, shown, room, GAP, more);
        // the row never narrower than the shown plan's tab and the menu's button
        let mine = shown.and_then(|i| widths.get(i)).copied().unwrap_or(0.0);
        let keep = if widths.len() > 1 { mine + more } else { mine };
        // a menu left open with nothing folded any more closes
        if !next.contains(&true) && menu.peek().is_some() {
            menu.set(None);
        }
        if *folded.peek() != next {
            folded.set(next);
        }
        if (*least.peek() - keep).abs() > 0.5 {
            least.set(keep);
        }
    }));
    // the plans folded into the menu, and how many
    let hidden: Vec<bool> = {
        let now = folded.read();
        (0..tabs.len())
            .map(|i| now.get(i).copied().unwrap_or(false))
            .collect()
    };
    let count = hidden.iter().filter(|fold| **fold).count();
    let menued: Vec<Tab> = tabs
        .iter()
        .zip(&hidden)
        .filter(|(_, fold)| **fold)
        .map(|(tab, _)| tab.clone())
        .collect();
    // the menu's button, hidden while nothing folds but measured as if all but one did
    let label = if count > 0 {
        format!("+{count} ▾")
    } else {
        format!("+{} ▾", tabs.len().saturating_sub(1))
    };
    let more_class = if count > 0 {
        "reef-app-plan-more"
    } else {
        "reef-app-plan-more folded"
    };
    let project = listing.project.name.clone();
    // the menu beside its button, inside the window
    let (w, _) = size();
    let open = menu();
    let (x, y) = open.unwrap_or_default();
    let x = x.min(dom::viewport_width() - w - EDGE).max(EDGE);
    rsx! {
        nav {
            class: "reef-app-plan-switch",
            "aria-label": "The plans of {project}",
            // whether its tabs are folded to fit yet, which a check waits on
            "data-measured": "{least() > 0.0}",
            style: "min-width: {least:.0}px",
            onmounted: move |event| nav.set(dom::mounted(&event.data())),
            onresize: move |event| {
                if let Ok(s) = event.data().get_content_box_size() {
                    room.set(Some(s.width));
                }
            },
            for (tab, fold) in tabs.into_iter().zip(hidden) {
                if tab.on {
                    span { key: "{tab.name}", class: "reef-app-plan-tab on", "aria-current": "page",
                        "{tab.name}"
                        span { class: "reef-app-branch", "{tab.follows}" }
                    }
                } else {
                    Link {
                        key: "{tab.name}",
                        class: tab_class(fold),
                        to: tab.route,
                        "{tab.name}"
                        span { class: "reef-app-branch", "{tab.follows}" }
                    }
                }
            }
            if listing.plans.len() > 1 {
                button {
                    class: more_class,
                    "aria-haspopup": "dialog",
                    "aria-expanded": "{open.is_some()}",
                    title: "{count} more plans of {project}",
                    onclick: move |_| {
                        // open below the button, or close if open
                        if menu.peek().is_some() {
                            menu.set(None);
                            return;
                        }
                        let at = nav
                            .peek()
                            .as_ref()
                            .and_then(|el| dom::query(el, ".reef-app-plan-more"))
                            .map(|button| dom::bounds(&button))
                            .unwrap_or_default();
                        menu.set(Some((at.left, at.top + at.height + EDGE)));
                    },
                    {label}
                }
            }
        }
        if open.is_some() && !menued.is_empty() {
            div {
                class: "reef-app-menu-backdrop",
                onpointerdown: move |event| {
                    // a press outside the menu only closes it
                    event.prevent_default();
                    event.stop_propagation();
                    menu.set(None);
                },
            }
            div {
                class: "reef-app-menu reef-app-plan-menu",
                role: "dialog",
                "aria-label": "More plans of {project}",
                style: "left: {x:.0}px; top: {y:.0}px",
                onmounted: move |event| {
                    // the first of its plans takes the keyboard's focus
                    if let Some(first) = dom::mounted(&event.data()).and_then(|el| dom::query(&el, "a")) {
                        dom::focus(&first);
                    }
                },
                onresize: move |event| {
                    if let Ok(s) = event.data().get_border_box_size() {
                        size.set((s.width, s.height));
                    }
                },
                onkeydown: move |event| {
                    // Escape closes it
                    if event.key() == Key::Escape {
                        event.prevent_default();
                        menu.set(None);
                    }
                },
                div { class: "reef-app-menu-head", "{count} more plans of {project}" }
                div { class: "reef-app-menu-items",
                    for tab in menued {
                        Link {
                            key: "{tab.name}",
                            class: "reef-app-menu-item",
                            to: tab.route,
                            onclick: move |_| menu.set(None),
                            "{tab.name}"
                            span { class: "reef-app-branch", "{tab.follows}" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fold;

    /// Every tab stays in the row when they all fit
    #[test]
    fn none_fold_when_all_fit() {
        // three tabs of 100 with two gaps of 5 fit 310 exactly
        assert_eq!(
            fold(&[100.0, 100.0, 100.0], Some(0), 310.0, 5.0, 50.0),
            vec![false, false, false]
        );
    }

    /// The tabs after the first that doesn't fit beside the menu's button fold
    #[test]
    fn a_prefix_stays_in_the_row() {
        // 300 less the button's 50 holds two tabs and a gap, not three
        assert_eq!(
            fold(&[100.0, 100.0, 100.0, 100.0], Some(0), 300.0, 5.0, 50.0),
            vec![false, false, true, true]
        );
    }

    /// A late shown plan keeps its tab, and the ones before it fold to make room
    #[test]
    fn a_late_shown_plan_stays_in_the_row() {
        // the fourth is shown: it and the first fit beside the button
        assert_eq!(
            fold(&[100.0, 100.0, 100.0, 100.0], Some(3), 300.0, 5.0, 50.0),
            vec![false, true, true, false]
        );
    }

    /// The shown plan's tab stays in a row too narrow for it, and every other folds
    #[test]
    fn the_shown_plan_never_folds() {
        assert_eq!(
            fold(&[100.0, 100.0, 100.0], Some(1), 20.0, 5.0, 50.0),
            vec![true, false, true]
        );
    }

    /// A lone plan never folds, whatever the room
    #[test]
    fn a_lone_plan_never_folds() {
        assert_eq!(fold(&[100.0], Some(0), 0.0, 5.0, 0.0), vec![false]);
    }

    /// A row with no plan shown folds what doesn't fit beside the button
    #[test]
    fn no_plan_shown_folds_from_the_end() {
        assert_eq!(
            fold(&[100.0, 100.0, 100.0], None, 200.0, 5.0, 50.0),
            vec![false, true, true]
        );
    }
}
