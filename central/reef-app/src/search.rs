//! The plan bar's search of a project's knowledge (C173)
//!
//! A field in the plan bar searches what the project knows, as `reef search` and `reef grep` do:
//! its plans' nodes, page sections, design choices, session decisions and notes, from the plan
//! open, which sees its own, its project's and the reader's, or from every plan of the project.
//! Typing opens a pop-over over the stage, under the bar, which ranks the hits, or with Grep
//! matches them line by line, and searches again after each write the index reads, in any plan,
//! so it follows the plan live.
//!
//! A hit opens what it names and closes the pop-over: a node is shown on the plan's canvas, a
//! session decision at its node's Decisions tab, and a page section, a design choice or a note
//! opens in the sidebar's docs, beside whatever the main area shows. Another plan's hit opens
//! that plan's page, or its docs.

use dioxus::prelude::*;
use reef_api::{
    GrepLine, GrepMatches, GrepQuery, HitKind, NoteScope, SearchHit, SearchQuery, Snippet,
};
use reef_model::{NOTE_TYPES, Status};

use crate::app::Route;
use crate::calls;
use crate::notes::note_path;
use crate::panes::{Open, Panes, Side};
use crate::side::Tab;
use crate::sign_in::CallFailed;

/// How the pop-over searches
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    /// Ranked by BM25, as `reef search` ranks
    #[default]
    Ranked,
    /// Matched line by line, as `reef grep` matches
    Grep,
}

/// What a search keeps to: one scope, one kind of node, one status and one type of note, each
/// none for any
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filters {
    /// The one scope a hit may be kept in
    pub scope: Option<NoteScope>,
    /// The one kind of node a hit may be
    pub kind: Option<String>,
    /// The one status a node hit may have written
    pub status: Option<Status>,
    /// The one type of note a hit may be
    pub note_type: Option<String>,
}

/// How a grep matches: as ripgrep's `-i`, `-F` and `-w`, and its `-C`
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GrepFlags {
    /// Whether case is ignored
    pub ignore_case: bool,
    /// Whether the pattern is literal text
    pub fixed_strings: bool,
    /// Whether a match must be a whole word
    pub word_regexp: bool,
    /// How many lines to show either side of a match
    pub context: usize,
}

impl Filters {
    /// A ranked search for some words, kept to these filters
    ///
    /// # Arguments
    ///
    /// * `q` - The words
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::search::Filters;
    ///
    /// let filters = Filters { note_type: Some("gotcha".into()), ..Filters::default() };
    /// let query = filters.search("format".to_string());
    /// assert_eq!((query.q.as_str(), query.note_type.as_deref()), ("format", Some("gotcha")));
    /// ```
    pub fn search(&self, q: String) -> SearchQuery {
        SearchQuery {
            q,
            scope: self.scope,
            kind: self.kind.clone(),
            note_type: self.note_type.clone(),
            status: self.status,
            limit: None,
        }
    }

    /// A grep for a pattern, matched as its flags say and kept to these filters
    ///
    /// # Arguments
    ///
    /// * `pattern` - The pattern
    /// * `flags` - How it is matched, and how much context is shown
    pub fn grep(&self, pattern: String, flags: GrepFlags) -> GrepQuery {
        GrepQuery {
            pattern,
            ignore_case: flags.ignore_case,
            fixed_strings: flags.fixed_strings,
            word_regexp: flags.word_regexp,
            context: (flags.context > 0).then_some(flags.context),
            scope: self.scope,
            kind: self.kind.clone(),
            note_type: self.note_type.clone(),
            status: self.status,
            limit: None,
        }
    }
}

/// The plan page's search: what is typed, whether the pop-over is open, and how it searches,
/// which the bar's field and the pop-over share
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Search {
    /// What is typed
    pub text: Signal<String>,
    /// Whether the pop-over is open
    pub open: Signal<bool>,
    /// How it searches
    pub mode: Signal<Mode>,
    /// Whether it searches every plan of the project, rather than the plan open
    pub all_plans: Signal<bool>,
    /// What it keeps to
    pub filters: Signal<Filters>,
    /// How a grep matches
    pub flags: Signal<GrepFlags>,
}

impl Search {
    /// Closes the pop-over, keeping what was typed for the next time it opens
    pub fn close(self) {
        let mut open = self.open;
        open.set(false);
    }
}

/// The plan page's search, empty and closed as the page opens
pub fn use_search() -> Search {
    Search {
        text: use_signal(String::new),
        open: use_signal(|| false),
        mode: use_signal(Mode::default),
        all_plans: use_signal(|| false),
        filters: use_signal(Filters::default),
        flags: use_signal(GrepFlags::default),
    }
}

/// A node a hit asks the plan's canvas to show, and the tab to show it at, if it names one
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The node's id
    pub id: String,
    /// The sidebar's tab to show it at, if not the one open
    pub tab: Option<Tab>,
}

/// The ask a hit leaves for the plan's canvas, which the plan page provides and the canvas takes,
/// as a queue entry's click asks it to show a node (C144)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeAsk(pub Signal<Option<Shown>>);

/// Provides the plan page's ask, which nothing has made yet, to everything inside the page
pub fn use_node_ask() -> NodeAsk {
    let asked = use_signal(|| None::<Shown>);
    use_context_provider(|| NodeAsk(asked))
}

impl NodeAsk {
    /// Asks the canvas to show a node, at a tab if one is named
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    /// * `tab` - The sidebar's tab to show it at, if not the one open
    pub fn show(self, id: String, tab: Option<Tab>) {
        let mut asked = self.0;
        asked.set(Some(Shown { id, tab }));
    }

    /// Takes the node a hit asked to show, if one did, so each ask shows it once
    ///
    /// It reads the ask, so an effect that calls it runs again on the next.
    pub fn take(self) -> Option<Shown> {
        // followed, and put back to none once taken
        let shown = self.0.read().clone()?;
        let mut asked = self.0;
        asked.set(None);
        Some(shown)
    }
}

/// What a hit opens: a node, maybe at its decisions, or a doc of the plan at a heading
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opens {
    /// A node, by its id
    Node {
        /// The node's id
        id: String,
        /// Whether its Decisions tab opens, for one of its sessions' decisions
        decisions: bool,
    },
    /// A doc, a page or a note's, by its path from the root of the plan's docs
    Doc {
        /// The doc's path
        path: String,
        /// The heading to open it at, or empty for its top
        anchor: String,
    },
}

impl Opens {
    /// What a hit's link opens, told by its kind, or `None` for one that names nothing to open
    ///
    /// # Arguments
    ///
    /// * `link` - The hit's link, such as `node:C12` or `design/store.md#rows:2`
    /// * `kind` - What the hit is
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::HitKind;
    /// use reef_app::search::Opens;
    ///
    /// let node = |id: &str, decisions| Opens::Node { id: id.to_string(), decisions };
    /// let doc = |path: &str, anchor: &str| Opens::Doc { path: path.to_string(), anchor: anchor.to_string() };
    /// assert_eq!(Opens::of("node:C12", HitKind::Node), Some(node("C12", false)));
    /// assert_eq!(Opens::of("node:C12#decision-2", HitKind::Decision), Some(node("C12", true)));
    /// assert_eq!(Opens::of("design/store.md#rows", HitKind::Section), Some(doc("design/store.md", "rows")));
    /// assert_eq!(Opens::of("design/store.md", HitKind::Section), Some(doc("design/store.md", "")));
    /// assert_eq!(Opens::of("design/store.md#rows:3", HitKind::Choice), Some(doc("design/store.md", "rows")));
    /// assert_eq!(Opens::of("note:a-trap", HitKind::Note), Some(doc("notes/a-trap.md", "")));
    /// assert_eq!(Opens::of("C12", HitKind::Node), None);
    /// ```
    pub fn of(link: &str, kind: HitKind) -> Option<Opens> {
        match kind {
            // a node, or one of its sessions' decisions, by the id before any heading
            HitKind::Node | HitKind::Decision => {
                let named = link.strip_prefix("node:")?;
                let id = named.split('#').next().unwrap_or(named);
                (!id.is_empty()).then(|| Opens::Node {
                    id: id.to_string(),
                    decisions: kind == HitKind::Decision,
                })
            }
            // a page's section, or one of its design choices, at the section's heading
            HitKind::Section | HitKind::Choice => {
                let (path, anchor) = link.split_once('#').unwrap_or((link, ""));
                let anchor = match kind {
                    HitKind::Choice => anchor.rsplit_once(':').map_or(anchor, |(at, _)| at),
                    _ => anchor,
                };
                (!path.is_empty()).then(|| Opens::Doc {
                    path: path.to_string(),
                    anchor: anchor.to_string(),
                })
            }
            // a note, at its page
            HitKind::Note => {
                let name = link.strip_prefix("note:").filter(|name| !name.is_empty())?;
                Some(Opens::Doc {
                    path: note_path(name),
                    anchor: String::new(),
                })
            }
        }
    }
}

/// A line's text split at its marks: each run of it, and whether it is marked
///
/// A mark that leaves the text, runs backwards or cuts a character is passed over.
///
/// # Arguments
///
/// * `text` - The text
/// * `marks` - Each mark, by its first byte and the byte after its last
///
/// # Examples
///
/// ```
/// use reef_app::search::marked;
///
/// let runs = marked("run cargo fmt here", &[[4, 9], [10, 13]]);
/// let runs: Vec<(&str, bool)> = runs.iter().map(|(run, on)| (run.as_str(), *on)).collect();
/// assert_eq!(runs, [("run ", false), ("cargo", true), (" ", false), ("fmt", true), (" here", false)]);
/// assert_eq!(marked("é", &[[0, 1]]), [("é".to_string(), false)]);
/// ```
pub fn marked(text: &str, marks: &[[usize; 2]]) -> Vec<(String, bool)> {
    let mut runs = Vec::new();
    let mut at = 0;
    // each mark in order, after the last, within the text and on characters' bounds
    let mut sorted: Vec<[usize; 2]> = marks.to_vec();
    sorted.sort();
    for [start, end] in sorted {
        let fits = at <= start
            && start < end
            && end <= text.len()
            && text.is_char_boundary(start)
            && text.is_char_boundary(end);
        if !fits {
            continue;
        }
        if at < start {
            runs.push((text[at..start].to_string(), false));
        }
        runs.push((text[start..end].to_string(), true));
        at = end;
    }
    // and the rest after the last mark
    if at < text.len() {
        runs.push((text[at..].to_string(), false));
    }
    runs
}

/// A document's lines in the groups grep prints them in: runs of lines that meet, which a `--`
/// parts
///
/// # Arguments
///
/// * `lines` - The document's lines, by number
fn grouped(lines: &[GrepLine]) -> Vec<Vec<GrepLine>> {
    let mut groups: Vec<Vec<GrepLine>> = Vec::new();
    for line in lines {
        // a line right after the last one shown joins its group, any other starts one
        let follows = groups
            .last()
            .and_then(|group| group.last())
            .is_some_and(|last| last.number + 1 == line.number);
        match groups.last_mut() {
            Some(group) if follows => group.push(line.clone()),
            _ => groups.push(vec![line.clone()]),
        }
    }
    groups
}

/// What a search found: ranked hits, or a grep's matches
#[derive(Debug, Clone, PartialEq)]
enum Found {
    /// A ranked search's hits, best first
    Hits(Vec<SearchHit>),
    /// A grep's matched documents
    Lines(GrepMatches),
}

/// The plan bar's search field: what is typed opens the pop-over, and Escape closes it
///
/// # Arguments
///
/// * `search` - The plan page's search
#[component]
pub fn SearchField(search: Search) -> Element {
    let Search { text, open, .. } = search;
    rsx! {
        input {
            class: "reef-app-search-field",
            r#type: "search",
            placeholder: "Search docs, notes",
            title: "Search the plan's docs, nodes and notes",
            aria_label: "Search the plan's docs, nodes and notes",
            autocomplete: "off",
            value: "{text}",
            oninput: move |event| {
                let mut text = text;
                let mut open = open;
                text.set(event.value());
                open.set(!event.value().trim().is_empty());
            },
            onfocus: move |_| {
                let mut open = open;
                if !text.peek().trim().is_empty() {
                    open.set(true);
                }
            },
            onkeydown: move |event| {
                // the view's own keys don't hear what is typed here
                event.stop_propagation();
                if event.key() == Key::Escape {
                    search.close();
                }
            },
        }
    }
}

/// The search's pop-over, over the stage under the bar while it is open: how it searches, then
/// what it found, searched again after each write the project's index reads
///
/// # Arguments
///
/// * `search` - The plan page's search
/// * `project` - The project the plan belongs to
/// * `plan` - The plan open
/// * `panes` - The plan's panes, whose sidebar a doc's hit opens in
/// * `index` - How many writes the project's index reads have come, which search again
#[component]
pub fn SearchPanel(
    search: Search,
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    panes: Panes,
    index: ReadSignal<u64>,
) -> Element {
    // shown only while open with something typed
    if !(search.open)() || search.text.read().trim().is_empty() {
        return rsx! {};
    }
    rsx! {
        div {
            class: "reef-app-search-backdrop",
            onclick: move |_| search.close(),
        }
        section {
            class: "reef-app-search-pop",
            role: "dialog",
            aria_label: "Search results",
            SearchHead { search }
            Results { search, project, plan, panes, index }
        }
    }
}

/// The pop-over's head: Ranked or Grep, whether every plan is searched, what it keeps to, and a
/// grep's flags
///
/// # Arguments
///
/// * `search` - The plan page's search
#[component]
fn SearchHead(search: Search) -> Element {
    let Search {
        mut mode,
        mut all_plans,
        mut filters,
        mut flags,
        ..
    } = search;
    let now = mode();
    let kept = filters();
    let grep = flags();
    // a select's value as the filter it sets, none for its first, empty, choice
    let picked = |value: String| (!value.is_empty()).then_some(value);
    rsx! {
        div { class: "reef-app-search-head",
            div {
                class: "reef-app-mode",
                role: "group",
                aria_label: "How it searches",
                button {
                    class: "reef-app-mode-pick",
                    "data-mode": "ranked",
                    "aria-pressed": "{now == Mode::Ranked}",
                    title: "Rank what matches the words, as reef search does",
                    onclick: move |_| mode.set(Mode::Ranked),
                    "Ranked"
                }
                button {
                    class: "reef-app-mode-pick",
                    "data-mode": "grep",
                    "aria-pressed": "{now == Mode::Grep}",
                    title: "Match each line against a pattern, as reef grep does",
                    onclick: move |_| mode.set(Mode::Grep),
                    "Grep"
                }
            }
            label { class: "reef-app-search-check",
                input {
                    r#type: "checkbox",
                    "data-flag": "all-plans",
                    checked: all_plans(),
                    onchange: move |event| all_plans.set(event.checked()),
                }
                "All plans"
            }
            button {
                class: "reef-close",
                title: "Close (Esc)",
                onclick: move |_| search.close(),
                "×"
            }
        }
        div { class: "reef-app-search-filters",
            select {
                aria_label: "Scope",
                "data-filter": "scope",
                onchange: move |event| {
                    let scope = picked(event.value()).and_then(|scope| NoteScope::parse(&scope));
                    filters.write().scope = scope;
                },
                option { value: "", "Any scope" }
                for scope in [NoteScope::Plan, NoteScope::Project, NoteScope::Mine] {
                    option {
                        value: "{scope}",
                        selected: kept.scope == Some(scope),
                        "{scope}"
                    }
                }
            }
            select {
                aria_label: "Kind of node",
                "data-filter": "kind",
                onchange: move |event| filters.write().kind = picked(event.value()),
                option { value: "", "Any kind" }
                for kind in reef_model::kind::KINDS {
                    option {
                        value: kind,
                        selected: kept.kind.as_deref() == Some(kind),
                        {kind}
                    }
                }
            }
            select {
                aria_label: "Status",
                "data-filter": "status",
                onchange: move |event| filters.write().status = status_of(&event.value()),
                option { value: "", "Any status" }
                for status in [Status::Todo, Status::InProgress, Status::Done, Status::Blocked] {
                    option {
                        value: "{status.as_str()}",
                        selected: kept.status == Some(status),
                        "{status.as_str()}"
                    }
                }
            }
            select {
                aria_label: "Type of note",
                "data-filter": "type",
                onchange: move |event| filters.write().note_type = picked(event.value()),
                option { value: "", "Any type" }
                for note_type in NOTE_TYPES {
                    option {
                        value: note_type,
                        selected: kept.note_type.as_deref() == Some(note_type),
                        {note_type}
                    }
                }
            }
            if now == Mode::Grep {
                label { class: "reef-app-search-check", title: "Ignore case, as -i",
                    input {
                        r#type: "checkbox",
                        "data-flag": "ignore-case",
                        checked: grep.ignore_case,
                        onchange: move |event| flags.write().ignore_case = event.checked(),
                    }
                    "-i"
                }
                label { class: "reef-app-search-check", title: "Literal text, as -F",
                    input {
                        r#type: "checkbox",
                        "data-flag": "fixed-strings",
                        checked: grep.fixed_strings,
                        onchange: move |event| flags.write().fixed_strings = event.checked(),
                    }
                    "-F"
                }
                label { class: "reef-app-search-check", title: "Whole words, as -w",
                    input {
                        r#type: "checkbox",
                        "data-flag": "word-regexp",
                        checked: grep.word_regexp,
                        onchange: move |event| flags.write().word_regexp = event.checked(),
                    }
                    "-w"
                }
                select {
                    aria_label: "Lines of context",
                    "data-filter": "context",
                    onchange: move |event| {
                        flags.write().context = event.value().parse().unwrap_or(0);
                    },
                    for lines in 0..=3usize {
                        option {
                            value: "{lines}",
                            selected: grep.context == lines,
                            "-C {lines}"
                        }
                    }
                }
            }
        }
    }
}

/// The status a filter's value names, or `None` for any
///
/// # Arguments
///
/// * `value` - The value, as a status writes it
fn status_of(value: &str) -> Option<Status> {
    [
        Status::Todo,
        Status::InProgress,
        Status::Done,
        Status::Blocked,
    ]
    .into_iter()
    .find(|status| status.as_str() == value)
}

/// The text a search's failure says: the service's own words for a query it refused
///
/// # Arguments
///
/// * `error` - What the call failed with
fn said(error: &ServerFnError) -> String {
    match error {
        ServerFnError::ServerError { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

/// What a search found, searched again after each write the index reads: each hit, or each
/// matched document's lines, opening what it names when picked
///
/// # Arguments
///
/// * `search` - The plan page's search
/// * `project` - The project the plan belongs to
/// * `plan` - The plan open
/// * `panes` - The plan's panes, whose sidebar a doc's hit opens in
/// * `index` - How many writes the project's index reads have come
#[component]
fn Results(
    search: Search,
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    panes: Panes,
    index: ReadSignal<u64>,
) -> Element {
    // the ask the canvas takes a node's hit from
    let ask = use_context::<NodeAsk>();
    // searched again as what is typed, how and with what changes, and after each write
    let found = use_resource(move || async move {
        let _ = index();
        let text = search.text.read().trim().to_string();
        let from = match (search.all_plans)() {
            true => None,
            false => Some(plan()),
        };
        let filters = (search.filters)();
        match (search.mode)() {
            Mode::Ranked => calls::search(project(), from, filters.search(text))
                .await
                .map(Found::Hits),
            Mode::Grep => calls::grep(project(), from, filters.grep(text, (search.flags)()))
                .await
                .map(Found::Lines),
        }
    });
    // a hit picked opens what it names, here or in its own plan, and closes the pop-over
    let pick = move |(hit_plan, opens): (Option<String>, Opens)| {
        let here = plan();
        match (hit_plan.filter(|other| *other != here), opens) {
            (Some(other), Opens::Node { id, .. }) => {
                navigator().push(Route::PlanPage {
                    project: project(),
                    plan: other,
                    node: id,
                });
            }
            (Some(other), Opens::Doc { path, anchor }) => {
                navigator().push(Route::DocsPage {
                    project: project(),
                    plan: other,
                    path: path.split('/').map(str::to_string).collect(),
                    anchor,
                });
            }
            (None, Opens::Node { id, decisions }) => {
                ask.show(id, decisions.then_some(Tab::Decisions));
            }
            (None, Opens::Doc { path, anchor }) => {
                panes.open_side(Open { path, anchor });
                panes.set_side(Side::Docs);
            }
        }
        search.close();
    };
    let all = (search.all_plans)();
    let read = found.read();
    let body = match &*read {
        None => rsx! {
            p { class: "reef-app-muted", "Searching…" }
        },
        Some(Err(error)) if calls::signed_out(error) => rsx! {
            CallFailed { error: error.clone(), doing: "Searching" }
        },
        Some(Err(error)) => rsx! {
            p { class: "reef-app-error reef-app-search-refused", "{said(error)}" }
        },
        Some(Ok(Found::Hits(hits))) if hits.is_empty() => rsx! {
            p { class: "reef-app-muted reef-app-search-none", "Nothing found." }
        },
        Some(Ok(Found::Hits(hits))) => rsx! {
            ol { class: "reef-app-search-hits",
                for (i, hit) in hits.iter().cloned().enumerate() {
                    HitRow { key: "{i}:{hit.link}", hit, all, pick }
                }
            }
        },
        Some(Ok(Found::Lines(matches))) if matches.documents.is_empty() => rsx! {
            p { class: "reef-app-muted reef-app-search-none", "No line matches." }
        },
        Some(Ok(Found::Lines(matches))) => {
            let returned = matches.returned();
            rsx! {
                if matches.matched > returned {
                    p { class: "reef-app-muted reef-app-search-cut",
                        "Showing {returned} of {matches.matched} matching lines."
                    }
                }
                ol { class: "reef-app-search-docs",
                    for (i, document) in matches.documents.iter().cloned().enumerate() {
                        GrepRow {
                            key: "{i}:{document.link}",
                            document,
                            all,
                            pick,
                        }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: "reef-app-search-body", {body} }
    }
}

/// A hit's link as it is shown: led by its plan when every plan is searched and it is a plan's
///
/// # Arguments
///
/// * `link` - The hit's link
/// * `plan` - The plan it is kept in, for a plan's own
/// * `all` - Whether every plan was searched
fn shown_link(link: &str, plan: Option<&str>, all: bool) -> String {
    match plan.filter(|_| all) {
        Some(plan) => format!("{plan}/{link}"),
        None => link.to_string(),
    }
}

/// Whether a hit's link says its title already, as a note's names it, so the title is left out,
/// as `reef search` leaves it out
///
/// # Arguments
///
/// * `link` - The hit's link
/// * `title` - Its title
///
/// # Examples
///
/// ```
/// use reef_app::search::says_title;
///
/// assert!(says_title("note:a-trap", "a-trap"));
/// assert!(!says_title("node:C12", "Feature 12 Rows"));
/// ```
pub fn says_title(link: &str, title: &str) -> bool {
    // the link itself, or a note's by its name
    link == title || link.strip_prefix("note:") == Some(title)
}

/// A snippet's or a line's text, its marked runs in `mark`
///
/// # Arguments
///
/// * `text` - The text
/// * `marks` - Its marks
#[component]
fn Marked(text: String, marks: Vec<[usize; 2]>) -> Element {
    rsx! {
        for (i, (run, on)) in marked(&text, &marks).into_iter().enumerate() {
            if on {
                mark { key: "{i}", {run} }
            } else {
                span { key: "{i}", {run} }
            }
        }
    }
}

/// One ranked hit: its link, its title and its snippet, opening what it names when picked
///
/// # Arguments
///
/// * `hit` - The hit
/// * `all` - Whether every plan was searched, so its plan leads its link
/// * `pick` - What picking a hit does, given its plan and what it opens
#[component]
fn HitRow(hit: SearchHit, all: bool, pick: EventHandler<(Option<String>, Opens)>) -> Element {
    let opens = Opens::of(&hit.link, hit.kind);
    let link = shown_link(&hit.link, hit.plan.as_deref(), all);
    let Snippet { text, marks } = hit.snippet.clone();
    let plan = hit.plan.clone();
    let kind = serde_json::to_value(hit.kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default();
    rsx! {
        li { class: "reef-app-search-hit", "data-link": "{hit.link}", "data-kind": kind,
            button {
                class: "reef-app-search-open",
                r#type: "button",
                disabled: opens.is_none(),
                title: "Open {link}",
                onclick: move |_| {
                    if let Some(opens) = opens.clone() {
                        pick.call((plan.clone(), opens));
                    }
                },
                span { class: "reef-app-search-head-line",
                    code { class: "reef-app-search-link", {link.clone()} }
                    if hit.scope != NoteScope::Plan {
                        span { class: "reef-app-note-scope", "{hit.scope}" }
                    }
                    if !says_title(&hit.link, &hit.title) {
                        strong { class: "reef-app-search-title", "{hit.title}" }
                    }
                }
                if !text.is_empty() {
                    span { class: "reef-app-search-snippet",
                        Marked { text, marks }
                    }
                }
            }
        }
    }
}

/// One document a grep matched: its link, which opens it, then its lines in the groups grep
/// prints them in, each by its number, a matched one's matches marked and a context line muted
///
/// # Arguments
///
/// * `document` - The document and its lines
/// * `all` - Whether every plan was matched, so its plan leads its link
/// * `pick` - What picking a document does, given its plan and what it opens
#[component]
fn GrepRow(
    document: reef_api::GrepDocument,
    all: bool,
    pick: EventHandler<(Option<String>, Opens)>,
) -> Element {
    let opens = Opens::of(&document.link, document.kind);
    let link = shown_link(&document.link, document.plan.as_deref(), all);
    let plan = document.plan.clone();
    let groups = grouped(&document.lines);
    rsx! {
        li { class: "reef-app-search-doc", "data-link": "{document.link}",
            button {
                class: "reef-app-search-open",
                r#type: "button",
                disabled: opens.is_none(),
                title: "Open {link}",
                onclick: move |_| {
                    if let Some(opens) = opens.clone() {
                        pick.call((plan.clone(), opens));
                    }
                },
                code { class: "reef-app-search-link", {link.clone()} }
            }
            for (g, group) in groups.into_iter().enumerate() {
                if g > 0 {
                    div { class: "reef-app-grep-gap", "--" }
                }
                for line in group {
                    div {
                        key: "{line.number}",
                        class: if line.matched { "reef-app-grep-line matched" } else { "reef-app-grep-line" },
                        span { class: "reef-app-grep-num", "{line.number}" }
                        span { class: "reef-app-grep-text",
                            Marked { text: line.text.clone(), marks: line.marks.clone() }
                        }
                    }
                }
            }
        }
    }
}
