//! The account page: your password, your tokens, your preferences, and, for an admin, every user
//!
//! The bar's name links here once the server asks callers to sign in. Your own password changes
//! with your current one, and leaves your tokens signing in. Each token is listed by its id, kind,
//! label and dates, this browser's marked, and any other is revoked from here. Each preference
//! reef knows is set for everything you work, or overridden for a project or a plan, and each
//! override is listed with what it is for and cleared from here (C136). Each one set for everyone
//! working a project or a plan is listed with who set it, and an admin sets and clears them here
//! (C151). An admin sees every user, sets another's password, which revokes that user's tokens,
//! and removes a user, asked to confirm first, and never the last admin.
//!
//! No password field sits in a `form`, so nothing typed is sent before the page's script runs.

use dioxus::prelude::*;
use reef_api::preference::{KEYS, key as known_key};
use reef_api::{
    HistoryPage, PasswordChange, Preference, Preferences, Scope, SetPreference, TokenInfo,
    TokenKind, User, UserRemoved,
};

use crate::app::Route;
use crate::calls;
use crate::side::history::HistoryList;
use crate::sign_in::{CallFailed, SignedInAs};

/// A time the service stamped, in milliseconds since the epoch, as a date and minute in UTC
///
/// # Arguments
///
/// * `ms` - The milliseconds since the epoch
pub fn utc_minute(ms: u64) -> String {
    // whole days, and the minute within the last
    let minutes = ms / 60_000;
    let (days, minute) = (minutes / (24 * 60), minutes % (24 * 60));
    // the civil date of a count of days since 1970-01-01, as Howard Hinnant reckons it
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year}-{month:02}-{day:02} {:02}:{:02} UTC",
        minute / 60,
        minute % 60
    )
}

/// The account page: who you are, your password and your tokens, and every user to an admin
#[component]
pub fn Account() -> Element {
    // read on the server as the page renders, and again after each change
    let mut account = use_server_future(calls::account)?;
    let changed = move |_| account.restart();
    rsx! {
        main { class: "reef-app-picker reef-app-account",
            header { class: "reef-app-picker-head",
                h1 { "Account" }
                Link { to: Route::Explorer {}, "← Plans" }
                SignedInAs {}
            }
            match &*account.read() {
                Some(Ok(account)) => match &account.me.user {
                    Some(user) => rsx! {
                        p { class: "reef-app-muted",
                            "Signed in as "
                            strong { "{user.name}" }
                            if user.admin { ", an admin" }
                            "."
                        }
                        OwnPassword { name: user.name.clone() }
                        Tokens { tokens: account.tokens.clone(), changed }
                        YourPreferences {
                            preferences: account.preferences.clone(),
                            places: account.places.clone(),
                            admin: user.admin,
                            changed,
                        }
                        if user.admin {
                            Users { users: account.users.clone(), me: user.name.clone(), changed }
                            AdminLog { log: account.log.clone() }
                        }
                    },
                    None => rsx! {
                        p { class: "reef-app-muted", "Sign in to see your account." }
                    },
                },
                Some(Err(error)) => rsx! {
                    p { CallFailed { error: error.clone(), doing: "Reading your account" } }
                },
                None => rsx! {
                    p { class: "reef-app-muted", "Loading…" }
                },
            }
        }
    }
}

/// Changing your own password: your current one, and the new one twice
///
/// # Arguments
///
/// * `name` - Your name
#[component]
fn OwnPassword(name: String) -> Element {
    let mut current = use_signal(String::new);
    let mut new = use_signal(String::new);
    let mut again = use_signal(String::new);
    let mut said = use_signal(|| None::<(bool, String)>);
    let mut busy = use_signal(|| false);
    let change = move |_| {
        // the two new ones the same, before anything is sent
        if *new.peek() != *again.peek() {
            said.set(Some((false, "The two new passwords differ.".to_string())));
            return;
        }
        let change = PasswordChange {
            current: Some(current.peek().clone()),
            password: new.peek().clone(),
        };
        let name = name.clone();
        busy.set(true);
        spawn(async move {
            // what came of it, the fields emptied once it is changed
            let outcome = match calls::change_password(name, change).await {
                Ok(_) => {
                    current.set(String::new());
                    new.set(String::new());
                    again.set(String::new());
                    (
                        true,
                        "Your password is changed. Your tokens still sign you in.".to_string(),
                    )
                }
                Err(error) => (false, format!("Changing your password failed: {error}")),
            };
            said.set(Some(outcome));
            busy.set(false);
        });
    };
    let empty = current.read().is_empty() || new.read().is_empty();
    rsx! {
        section { class: "reef-app-account-part",
            h2 { "Your password" }
            div { class: "reef-app-fields",
                label { r#for: "account-current", "Current password" }
                input {
                    id: "account-current",
                    r#type: "password",
                    autocomplete: "current-password",
                    value: "{current}",
                    oninput: move |event| current.set(event.value()),
                }
                label { r#for: "account-new", "New password" }
                input {
                    id: "account-new",
                    r#type: "password",
                    autocomplete: "new-password",
                    value: "{new}",
                    oninput: move |event| new.set(event.value()),
                }
                label { r#for: "account-again", "The new one again" }
                input {
                    id: "account-again",
                    r#type: "password",
                    autocomplete: "new-password",
                    value: "{again}",
                    oninput: move |event| again.set(event.value()),
                }
            }
            div { class: "reef-app-actions",
                button {
                    class: "reef-button",
                    "data-act": "change-password",
                    disabled: empty || *busy.read(),
                    onclick: change,
                    "Change password"
                }
            }
            Said { said: said() }
        }
    }
}

/// What an action on the page came to, said beside it
///
/// # Arguments
///
/// * `said` - Whether it went through, and what to say, if anything is to be said
#[component]
fn Said(said: Option<(bool, String)>) -> Element {
    match said {
        Some((done, text)) => rsx! {
            p {
                class: if done { "reef-app-account-said" } else { "reef-app-account-said reef-app-error" },
                role: "status",
                {text}
            }
        },
        None => rsx! {},
    }
}

/// Your tokens, oldest first, each revoked from here but this browser's
///
/// # Arguments
///
/// * `tokens` - Your tokens
/// * `changed` - Called once a token is revoked, to read the account again
#[component]
fn Tokens(tokens: Vec<TokenInfo>, changed: EventHandler) -> Element {
    let mut said = use_signal(|| None::<(bool, String)>);
    let revoke = move |id: String| {
        move |_| {
            let id = id.clone();
            spawn(async move {
                // what came of it, and the list read again
                let outcome = match calls::revoke_token(id.clone()).await {
                    Ok(revoked) if revoked.revoked => (true, format!("Revoked {id}.")),
                    Ok(_) => (false, format!("{id} was revoked already.")),
                    Err(error) => (false, format!("Revoking {id} failed: {error}")),
                };
                said.set(Some(outcome));
                changed.call(());
            });
        }
    };
    rsx! {
        section { class: "reef-app-account-part",
            h2 { "Your tokens" }
            p { class: "reef-app-muted",
                "Each signs you in: a terminal's until "
                code { "reef logout" }
                ", a browser's for 30 days. Revoke one you no longer use, or don't know."
            }
            table { class: "reef-app-account-table",
                thead {
                    tr {
                        th { "Id" }
                        th { "Kind" }
                        th { "For" }
                        th { "Issued" }
                        th { "Expires" }
                        th {}
                    }
                }
                tbody {
                    for token in tokens {
                        tr { key: "{token.id}", "data-token": "{token.id}",
                            td { code { "{token.id}" } }
                            td {
                                match token.kind {
                                    TokenKind::Cli => "terminal",
                                    TokenKind::Browser => "browser",
                                }
                            }
                            td { class: "reef-app-account-label", "{token.label}" }
                            td { "{utc_minute(token.created_at)}" }
                            td {
                                match token.expires_at {
                                    Some(at) => utc_minute(at),
                                    None => "never".to_string(),
                                }
                            }
                            td {
                                if token.current {
                                    span { class: "reef-app-muted", "this browser" }
                                } else {
                                    button {
                                        class: "reef-button",
                                        "data-act": "revoke",
                                        onclick: revoke(token.id.clone()),
                                        "Revoke"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Said { said: said() }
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
/// use reef_app::account::picked_scope;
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
/// * `changed` - Called once one is set or cleared, to read the account again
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

/// Every user, to an admin: each but you removed or given a new password from here
///
/// # Arguments
///
/// * `users` - Every user
/// * `me` - Your name
/// * `changed` - Called once a user is removed or their password set, to read the account again
#[component]
fn Users(users: Vec<User>, me: String, changed: EventHandler) -> Element {
    let said = use_signal(|| None::<(bool, String)>);
    rsx! {
        section { class: "reef-app-account-part",
            h2 { "Users" }
            p { class: "reef-app-muted",
                "Setting another user's password revokes their tokens, and removing a user revokes them too. Add a user with "
                code { "reef user add NAME" }
                "."
            }
            table { class: "reef-app-account-table",
                thead {
                    tr {
                        th { "Name" }
                        th { "Added" }
                        th { "Added by" }
                        th {}
                    }
                }
                tbody {
                    for user in users {
                        UserRow {
                            key: "{user.name}",
                            own: user.name == me,
                            user,
                            said,
                            changed,
                        }
                    }
                }
            }
            Said { said: said() }
        }
    }
}

/// The log of acts on users, to an admin: who added or removed each, set a password or revoked a
/// token, newest first, the newest 200 of them
///
/// # Arguments
///
/// * `log` - The log's newest page
#[component]
fn AdminLog(log: HistoryPage) -> Element {
    rsx! {
        section { class: "reef-app-account-part reef-app-admin-log",
            h2 { "Log" }
            HistoryList {
                entries: log.edits.clone(),
                none: "No act on a user is kept yet. Each one from now on is, with who made it.".to_string(),
            }
            if log.older.is_some() {
                p { class: "reef-app-muted",
                    "Older acts are kept too: "
                    code { "reef user log --all" }
                    " prints them."
                }
            }
        }
    }
}

/// One user, to an admin: their name and whether they are an admin, and setting their password
/// or removing them, unless they are you
///
/// # Arguments
///
/// * `user` - The user
/// * `own` - Whether they are you
/// * `said` - Where to say what came of an action
/// * `changed` - Called once they are removed or their password set
#[component]
fn UserRow(
    user: User,
    own: bool,
    said: Signal<Option<(bool, String)>>,
    changed: EventHandler,
) -> Element {
    let mut confirming = use_signal(|| false);
    let mut setting = use_signal(|| false);
    let mut password = use_signal(String::new);
    let name = user.name.clone();
    let remove = {
        let name = name.clone();
        move |_| {
            let name = name.clone();
            confirming.set(false);
            spawn(async move {
                // what came of it, the list read again
                let outcome = match calls::remove_user(name.clone()).await {
                    Ok(UserRemoved::Removed { revoked }) => (
                        true,
                        format!("Removed {name}, revoking {revoked} token(s)."),
                    ),
                    Ok(UserRemoved::NoSuchUser) => (false, format!("{name} was removed already.")),
                    Ok(UserRemoved::LastAdmin) => (
                        false,
                        format!("{name} is the last admin, so stays until another is added."),
                    ),
                    Err(error) => (false, format!("Removing {name} failed: {error}")),
                };
                said.set(Some(outcome));
                changed.call(());
            });
        }
    };
    let set = {
        let name = name.clone();
        move |_| {
            let name = name.clone();
            let change = PasswordChange {
                current: None,
                password: password.peek().clone(),
            };
            spawn(async move {
                // what came of it, the field emptied once it is set
                let outcome = match calls::change_password(name.clone(), change).await {
                    Ok(changed) => {
                        password.set(String::new());
                        setting.set(false);
                        (
                            true,
                            format!(
                                "Set the password of {name}, revoking {} token(s).",
                                changed.revoked
                            ),
                        )
                    }
                    Err(error) => (
                        false,
                        format!("Setting the password of {name} failed: {error}"),
                    ),
                };
                said.set(Some(outcome));
                changed.call(());
            });
        }
    };
    rsx! {
        tr { "data-user": "{user.name}",
            td {
                strong { "{user.name}" }
                if user.admin { span { class: "reef-app-muted", " admin" } }
                if own { span { class: "reef-app-muted", " (you)" } }
            }
            td { "{utc_minute(user.created_at)}" }
            td { class: "reef-app-added-by",
                match user.added_by.describe() {
                    Some(who) => rsx! { span { class: "reef-app-author", "{who}" } },
                    None => rsx! { span { class: "reef-app-muted", "—" } },
                }
            }
            td {
                div { class: "reef-app-account-acts",
                    if !own {
                        if confirming() {
                            span { "Remove {name}? " }
                            button { class: "reef-button", "data-act": "confirm-remove", onclick: remove, "Yes, remove" }
                            button { class: "reef-button", "data-act": "keep", onclick: move |_| confirming.set(false), "Keep" }
                        } else if setting() {
                            input {
                                r#type: "password",
                                autocomplete: "new-password",
                                placeholder: "Their new password",
                                "aria-label": "New password for {name}",
                                value: "{password}",
                                oninput: move |event| password.set(event.value()),
                            }
                            button {
                                class: "reef-button",
                                "data-act": "confirm-password",
                                disabled: password.read().is_empty(),
                                onclick: set,
                                "Set"
                            }
                            button { class: "reef-button", "data-act": "keep", onclick: move |_| setting.set(false), "Cancel" }
                        } else {
                            button { class: "reef-button", "data-act": "set-password", onclick: move |_| setting.set(true), "Set password" }
                            button { class: "reef-button", "data-act": "remove", onclick: move |_| confirming.set(true), "Remove" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::utc_minute;

    /// A time the service stamped reads as a date and minute in UTC
    #[test]
    fn times_read_as_utc_minutes() {
        // the epoch, a leap day, and a time this year, as `date -u` writes them
        assert_eq!(utc_minute(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc_minute(951_782_400_000), "2000-02-29 00:00 UTC");
        assert_eq!(utc_minute(1_795_000_000_123), "2026-11-18 11:06 UTC");
        assert_eq!(utc_minute(1_798_761_599_000), "2026-12-31 23:59 UTC");
    }
}
