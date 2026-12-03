//! The preferences page: each preference reef knows, set for everything you work, your overrides
//! of them for a project or a plan, and those set for everyone working one
//!
//! The menu under the bar's name opens it (C184), as it opens the account page, which held these
//! before. Each preference reef knows is set for everything you work, or overridden for a project
//! or a plan, and each override is listed with what it is for and cleared from here (C136). Each
//! one set for everyone working a project or a plan is listed with who set it, and an admin sets
//! and clears them here (C151).

use dioxus::prelude::*;
use reef_api::preference::{KEYS, key as known_key};
use reef_api::{Preference, Preferences, Scope, SetPreference};

use crate::account::{Said, utc_minute};
use crate::app::Route;
use crate::calls;
use crate::sign_in::{CallFailed, SignedInAs};

/// The preferences page: who you are, then your preferences, your overrides and those set for
/// everyone
#[component]
pub fn PreferencesPage() -> Element {
    // read on the server as the page renders, and again after each change
    let mut read = use_server_future(calls::preferences_page)?;
    let changed = move |_| read.restart();
    rsx! {
        main { class: "reef-app-picker reef-app-account",
            header { class: "reef-app-picker-head",
                h1 { "Preferences" }
                Link { to: Route::Explorer {}, "← Plans" }
                SignedInAs {}
            }
            match &*read.read() {
                Some(Ok(page)) => match &page.me.user {
                    Some(user) => rsx! {
                        YourPreferences {
                            preferences: page.preferences.clone(),
                            places: page.places.clone(),
                            admin: user.admin,
                            changed,
                        }
                    },
                    None => rsx! {
                        p { class: "reef-app-muted", "Sign in to see your preferences." }
                    },
                },
                Some(Err(error)) => rsx! {
                    p { CallFailed { error: error.clone(), doing: "Reading your preferences" } }
                },
                None => rsx! {
                    p { class: "reef-app-muted", "Loading…" }
                },
            }
        }
    }
}

/// Where an override is for, as the page's picker names it: `project:<name>` or
/// `plan:<project>/<plan>`
///
/// # Arguments
///
/// * `picked` - The picker's value
///
/// # Examples
///
/// ```
/// use reef_api::Scope;
/// use reef_app::preferences::picked_scope;
///
/// let reef = Scope::Project { project: "reef".to_string() };
/// assert_eq!(picked_scope("project:reef"), Some(reef));
/// let central = Scope::plan(&"reef/central".parse().unwrap());
/// assert_eq!(picked_scope("plan:reef/central"), Some(central));
/// assert_eq!(picked_scope(""), None);
/// ```
pub fn picked_scope(picked: &str) -> Option<Scope> {
    // a project by its name, or a plan by its full name
    match picked.split_once(':')? {
        ("project", project) if !project.is_empty() => Some(Scope::Project {
            project: project.to_string(),
        }),
        ("plan", plan) => plan.parse().ok().map(|plan| Scope::plan(&plan)),
        _ => None,
    }
}

/// What an override is for, as its row names it: a project's every plan, or one plan
///
/// # Arguments
///
/// * `scope` - Where it was set
fn scope_shown(scope: &Scope) -> String {
    match scope {
        Scope::Project { project } => format!("{project}, every plan"),
        scope => scope.to_string(),
    }
}

/// What setting or clearing a preference came to, as the page says it
///
/// # Arguments
///
/// * `set` - What was set or cleared
fn preferred(set: &SetPreference) -> String {
    // your own, an override for a project or a plan, or one for everyone working one
    let place = match (&set.scope, set.everyone) {
        (scope, true) => format!("for everyone working {}", scope_shown(scope)),
        (Scope::Own, false) => "for everything".to_string(),
        (scope, false) => format!("for {}", scope_shown(scope)),
    };
    match &set.value {
        Some(value) => format!("{} is now {value} {place}, from the next node on.", set.key),
        None => format!("Cleared {} {place}, from the next node on.", set.key),
    }
}

/// Your preferences: each one reef knows, set for everything you work, then each override for
/// a project or a plan, cleared from here, and a row adding another, then each one set for
/// everyone working a project or a plan, with who set it, which an admin sets and clears here
///
/// # Arguments
///
/// * `preferences` - Every preference you set, and every one set for everyone
/// * `places` - Every project with its plans, which an override can be set for
/// * `admin` - Whether you are an admin, who sets them for everyone
/// * `changed` - Called once one is set or cleared, to read the page again
#[component]
fn YourPreferences(
    preferences: Preferences,
    places: Vec<calls::Places>,
    admin: bool,
    changed: EventHandler,
) -> Element {
    let mut said = use_signal(|| None::<(bool, String)>);
    // sends a change, says what came of it, and reads the account again
    let send = move |set: SetPreference| {
        spawn(async move {
            let outcome = match calls::set_preference(set.clone()).await {
                Ok(_) => (true, preferred(&set)),
                Err(error) => (false, format!("Setting {} failed: {error}", set.key)),
            };
            said.set(Some(outcome));
            changed.call(());
        });
    };
    // your own, each by its key, and the overrides, each with what it is for
    let own_values: Vec<(&'static str, Option<String>)> = KEYS
        .iter()
        .map(|known| {
            let own = preferences.find(known.key, &Scope::Own);
            (known.key, own.map(|set| set.value.clone()))
        })
        .collect();
    let overrides: Vec<Preference> = preferences
        .set
        .iter()
        .filter(|set| set.scope != Scope::Own)
        .cloned()
        .collect();
    rsx! {
        section { class: "reef-app-account-part reef-app-preferences",
            h2 { "Your preferences" }
            p { class: "reef-app-muted",
                "How reef works for you. Each holds for everything you work, unless one set for "
                "everyone working a project or a plan says otherwise there, or an override of "
                "yours sets it again for one, where your most specific wins. A change takes "
                "effect at the next node, never the one under way."
            }
            table { class: "reef-app-account-table",
                thead {
                    tr {
                        th { "Preference" }
                        th { "Yours" }
                        th { "What it does" }
                    }
                }
                tbody {
                    for (known , (key , current)) in KEYS.iter().zip(own_values) {
                        tr { key: "{key}", "data-key": "{key}",
                            td { code { "{key}" } }
                            td {
                                select {
                                    "data-act": "prefer",
                                    "aria-label": "Your {key}",
                                    onchange: move |event: FormEvent| {
                                        // the default clears your own
                                        let picked = event.value();
                                        send(SetPreference {
                                            key: key.to_string(),
                                            value: (!picked.is_empty()).then_some(picked),
                                            scope: Scope::Own,
                                            everyone: false,
                                        });
                                    },
                                    option { value: "", selected: current.is_none(),
                                        "{known.default}, the default"
                                    }
                                    for taken in known.takes.iter() {
                                        option {
                                            key: "{taken}",
                                            value: "{taken}",
                                            selected: current.as_deref() == Some(*taken),
                                            "{taken}"
                                        }
                                    }
                                }
                            }
                            td { class: "reef-app-muted reef-app-pref-about", "{known.about}" }
                        }
                    }
                }
            }
            h3 { "Overrides" }
            if overrides.is_empty() {
                p { class: "reef-app-muted reef-app-no-overrides",
                    "None: your own hold for every project and plan."
                }
            } else {
                table { class: "reef-app-account-table reef-app-overrides",
                    thead {
                        tr {
                            th { "For" }
                            th { "Preference" }
                            th { "Value" }
                            th { "Set" }
                            th {}
                        }
                    }
                    tbody {
                        for set in overrides {
                            tr {
                                key: "{set.scope}/{set.key}",
                                "data-override": "{set.scope}",
                                "data-key": "{set.key}",
                                td { "{scope_shown(&set.scope)}" }
                                td { code { "{set.key}" } }
                                td { class: "reef-app-override-value", "{set.value}" }
                                td { "{utc_minute(set.set_at)}" }
                                td {
                                    button {
                                        class: "reef-button",
                                        "data-act": "clear-override",
                                        onclick: {
                                            let (key, scope) = (set.key.clone(), set.scope.clone());
                                            move |_| {
                                                send(SetPreference {
                                                    key: key.clone(),
                                                    value: None,
                                                    scope: scope.clone(),
                                                    everyone: false,
                                                })
                                            }
                                        },
                                        "Clear"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            AddForPlace {
                act: "override",
                prompt: "Override for…",
                label: "What the override is for",
                places: places.clone(),
                everyone: false,
                send,
            }
            h3 { "For everyone" }
            p { class: "reef-app-muted",
                "Set by an admin for everyone working a project or a plan. One holds for you "
                "there over your own for everything, and an override of yours wins over it."
            }
            if preferences.everyone.is_empty() {
                p { class: "reef-app-muted reef-app-no-everyone",
                    "None: each holds as you set it, or as its default."
                }
            } else {
                table { class: "reef-app-account-table reef-app-everyone",
                    thead {
                        tr {
                            th { "For" }
                            th { "Preference" }
                            th { "Value" }
                            th { "Set by" }
                            th { "Set" }
                            if admin {
                                th {}
                            }
                        }
                    }
                    tbody {
                        for set in preferences.everyone.clone() {
                            tr {
                                key: "{set.scope}/{set.key}",
                                "data-everyone": "{set.scope}",
                                "data-key": "{set.key}",
                                td { "{scope_shown(&set.scope)}" }
                                td { code { "{set.key}" } }
                                td { class: "reef-app-everyone-value", "{set.value}" }
                                td {
                                    span { class: "reef-app-author",
                                        {set.set_by.describe().unwrap_or_else(|| "nobody".to_string())}
                                    }
                                }
                                td { "{utc_minute(set.set_at)}" }
                                if admin {
                                    td {
                                        button {
                                            class: "reef-button",
                                            "data-act": "clear-everyone",
                                            onclick: {
                                                let (key, scope) = (set.key.clone(), set.scope.clone());
                                                move |_| {
                                                    send(SetPreference {
                                                        key: key.clone(),
                                                        value: None,
                                                        scope: scope.clone(),
                                                        everyone: true,
                                                    })
                                                }
                                            },
                                            "Clear"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if admin {
                AddForPlace {
                    act: "everyone",
                    prompt: "For everyone working…",
                    label: "The project or plan it is set for",
                    places,
                    everyone: true,
                    send,
                }
            }
            Said { said: said() }
        }
    }
}

/// A row setting a preference for a project or a plan: where, which key, its value there, and
/// a button that sets it, then starts the picker over
///
/// # Arguments
///
/// * `act` - What it adds, `override` or `everyone`, naming its pickers' and button's
///   `data-act`s
/// * `prompt` - The picker of where's first choice, which picks nothing
/// * `label` - The picker of where's label, for a screen reader
/// * `places` - Every project with its plans, which it can be set for
/// * `everyone` - Whether it is set for everyone working there, rather than for you alone
/// * `send` - Called with what to set
#[component]
fn AddForPlace(
    act: &'static str,
    prompt: &'static str,
    label: &'static str,
    places: Vec<calls::Places>,
    everyone: bool,
    send: EventHandler<SetPreference>,
) -> Element {
    // where, which key and which value
    let mut place = use_signal(String::new);
    let mut adding = use_signal(|| KEYS[0].key.to_string());
    let mut value = use_signal(|| KEYS[0].takes[0].to_string());
    // the values the key being added takes
    let takes: Vec<&'static str> = known_key(&adding())
        .map(|known| known.takes.to_vec())
        .unwrap_or_default();
    rsx! {
        div { class: "reef-app-account-acts reef-app-add-{act}",
            select {
                "data-act": "{act}-place",
                "aria-label": label,
                onchange: move |event: FormEvent| place.set(event.value()),
                option { value: "", selected: place().is_empty(), {prompt} }
                for places in places {
                    option {
                        key: "project:{places.project}",
                        value: "project:{places.project}",
                        "{places.project}, every plan"
                    }
                    for plan in places.plans.iter() {
                        option {
                            key: "plan:{places.project}/{plan}",
                            value: "plan:{places.project}/{plan}",
                            "{places.project}/{plan}"
                        }
                    }
                }
            }
            select {
                "data-act": "{act}-key",
                "aria-label": "The preference",
                onchange: move |event: FormEvent| {
                    // a new key starts at the first value it takes
                    let picked = event.value();
                    if let Some(known) = known_key(&picked) {
                        value.set(known.takes[0].to_string());
                    }
                    adding.set(picked);
                },
                for known in KEYS.iter() {
                    option { key: "{known.key}", value: "{known.key}", "{known.key}" }
                }
            }
            select {
                "data-act": "{act}-value",
                "aria-label": "Its value there",
                onchange: move |event: FormEvent| value.set(event.value()),
                for taken in takes {
                    option {
                        key: "{taken}",
                        value: "{taken}",
                        selected: value() == taken,
                        "{taken}"
                    }
                }
            }
            button {
                class: "reef-button",
                "data-act": "set-{act}",
                disabled: picked_scope(&place()).is_none(),
                onclick: move |_| {
                    // set where it was picked for, then the picker starts over
                    let Some(scope) = picked_scope(&place()) else {
                        return;
                    };
                    send.call(SetPreference {
                        key: adding(),
                        value: Some(value()),
                        scope,
                        everyone,
                    });
                    place.set(String::new());
                },
                "Set"
            }
        }
    }
}
