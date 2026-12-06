//! Who the app is signed in as, and a menu under their name, in the bar of every page
//!
//! The sign-in page itself is reef-service's, plain HTML with no script, so a browser that isn't
//! signed in never loads the app. Once it is, the bar names whom the server takes it for, and the
//! name opens a menu of their account page, their preferences page and signing out (C184). A
//! browser whose sign-in lapses, its token revoked or expired, finds the change stream refused
//! and its calls answered 401, and is offered the sign-in page again, which brings it back where
//! it was.

use dioxus::prelude::*;
use reef_api::{Me, paths};

use crate::app::Route;
use crate::calls;
use crate::canvas::dom::{self, El};

/// The space between the name and the menu under it, in CSS pixels
const EDGE: f64 = 4.0;

/// Whether the change stream was refused for good, as it is once a browser's sign-in lapses
pub static SIGN_IN_LOST: GlobalSignal<bool> = Signal::global(|| false);

/// The sign-in page's address, coming back to a route once signed in
///
/// # Arguments
///
/// * `route` - Where to come back to
pub fn sign_in_href(route: &Route) -> String {
    format!(
        "{}?next={}",
        paths::SIGN_IN,
        paths::encode(&route.to_string())
    )
}

/// Whom the server takes this browser for, the name opening a menu of Account, Preferences and
/// Sign out, or a way back to signing in
///
/// It shows nothing until the server says who it takes the browser for.
#[component]
pub fn SignedInAs() -> Element {
    // read as the page renders, so the bar says it from the first paint
    let me = use_server_future(calls::me)?;
    let route = use_route::<Route>();
    let lost = SIGN_IN_LOST();
    let me: Option<Me> = me.read().as_ref().and_then(|me| me.as_ref().ok().cloned());
    match me {
        // signed in, as every caller is asked to be
        Some(Me {
            user: Some(user), ..
        }) => rsx! {
            span { class: "reef-app-user",
                if lost {
                    a { class: "reef-app-error", href: sign_in_href(&route),
                        "Live updates stopped: sign in again"
                    }
                }
                UserMenu { name: user.name.clone() }
            }
        },
        // asked to sign in, and not
        Some(Me { user: None, .. }) => rsx! {
            span { class: "reef-app-user",
                a { href: sign_in_href(&route), "Sign in" }
            }
        },
        // it can't be told yet
        None => rsx! {},
    }
}

/// The signed-in user's name, a button opening a menu under it of their account page, their
/// preferences page and signing out, which Escape or a press outside closes (C184)
///
/// # Arguments
///
/// * `name` - The signed-in user's name
#[component]
fn UserMenu(name: String) -> Element {
    // the name's button once mounted, and where the menu's top right corner is while it is open
    let mut toggle = use_signal(|| None::<El>);
    let mut menu = use_signal(|| None::<(f64, f64)>);
    // closes the menu, handing the keyboard's focus back to the name
    let mut close = move || {
        menu.set(None);
        if let Some(el) = toggle.peek().as_ref() {
            dom::focus(el);
        }
    };
    let open = menu();
    let (x, y) = open.unwrap_or_default();
    rsx! {
        button {
            // a button of the bar's own kind, as tall as its Sessions and Review
            class: "reef-button reef-app-user-toggle",
            "aria-haspopup": "dialog",
            "aria-expanded": "{open.is_some()}",
            title: "Signed in as {name}",
            onmounted: move |event| toggle.set(dom::mounted(&event.data())),
            onclick: move |_| {
                // close if open, else open under the name, its right edge at the name's
                if menu.peek().is_some() {
                    menu.set(None);
                    return;
                }
                let at = toggle.peek().as_ref().map(dom::bounds).unwrap_or_default();
                menu.set(Some((at.right(), at.top + at.height + EDGE)));
            },
            strong { class: "reef-app-user-name", "{name}" }
            span { class: "reef-app-user-caret", " ▾" }
        }
        if open.is_some() {
            div {
                class: "reef-app-menu-backdrop",
                // a press outside the menu reaches nothing under it, and its click, which lands
                // on the backdrop still, only closes the menu, so a link under it isn't followed
                onpointerdown: move |event| {
                    event.prevent_default();
                    event.stop_propagation();
                },
                onclick: move |event| {
                    event.stop_propagation();
                    menu.set(None);
                },
                oncontextmenu: move |event| {
                    event.prevent_default();
                    menu.set(None);
                },
            }
            div {
                class: "reef-app-menu reef-app-user-menu",
                role: "dialog",
                "aria-label": "Signed in as {name}",
                style: "left: {x:.0}px; top: {y:.0}px",
                onmounted: move |event| {
                    // the first of its items takes the keyboard's focus
                    if let Some(first) = dom::mounted(&event.data()).and_then(|el| dom::query(&el, ".reef-app-menu-item")) {
                        dom::focus(&first);
                    }
                },
                onkeydown: move |event| {
                    // Escape closes it
                    if event.key() == Key::Escape {
                        event.prevent_default();
                        close();
                    }
                },
                div { class: "reef-app-menu-head",
                    "Signed in as "
                    strong { "{name}" }
                }
                div { class: "reef-app-menu-items",
                    Link {
                        class: "reef-app-menu-item",
                        "data-act": "account",
                        to: Route::Account {},
                        onclick: move |_| menu.set(None),
                        "Account"
                    }
                    Link {
                        class: "reef-app-menu-item",
                        "data-act": "preferences",
                        to: Route::PreferencesPage {},
                        onclick: move |_| menu.set(None),
                        "Preferences"
                    }
                    Link {
                        class: "reef-app-menu-item",
                        "data-act": "embedding",
                        to: Route::EmbeddingPage {},
                        onclick: move |_| menu.set(None),
                        "Embedding"
                    }
                    // a plain post, as the bar's button was, which the service answers by
                    // sending the browser to sign in
                    form { method: "post", action: paths::SIGN_OUT,
                        button {
                            class: "reef-app-menu-item",
                            r#type: "submit",
                            "data-act": "sign-out",
                            "Sign out"
                        }
                    }
                }
            }
        }
    }
}

/// What a call that failed says, with a way back to signing in if it was refused for want of it
///
/// # Arguments
///
/// * `error` - What the call failed with
/// * `doing` - What it was doing, such as `Reading the projects`
#[component]
pub fn CallFailed(error: ServerFnError, doing: String) -> Element {
    let route = use_route::<Route>();
    rsx! {
        span { class: "reef-app-error",
            if calls::signed_out(&error) {
                "{doing} needs you signed in: "
                a { href: sign_in_href(&route), "sign in again" }
            } else {
                "{doing} failed: {error}"
            }
        }
    }
}
