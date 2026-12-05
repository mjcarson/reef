//! The plan page's one search field (C173, C182)
//!
//! A field in the plan bar searches the plan's graph and what the project knows, as `reef search`
//! and `reef grep` do: its plans' nodes, page sections, design choices, session decisions and
//! notes, from the plan open, which sees its own, its project's and the reader's, or from every
//! plan of the project. `/` focuses it. Typing opens a pop-over over the stage, under the bar,
//! which lists the graph's own nodes the words find first, as the canvas's search found them, then
//! ranks the hits, or with Grep matches them line by line, and searches again after each write
//! the index reads, in any plan, so it follows the plan live. Enter goes to the first node the
//! graph's search found.
//!
//! Filters are typed in the field as GitLab's filtered search takes them, as `key:value` tokens
//! ([`tokens`]): typing offers each key and then its values, a token picked or ended by a space
//! shows as a pill, and a pill's `×`, or Backspace in an empty field, takes it out.
//!
//! `CreatedBy:`, `CreatedWhen:`, `CompletedBy:` and `CompletedWhen:` light the plan's canvas
//! rather than narrow the hits (C183): the nodes a user added, or took to done, within a span of
//! days in the browser's zone, read from the plan's writes and read again on each change to it,
//! show as they are and the rest fade, until the filters are taken out. Filters given together
//! all hold, and the graph's own matches keep to the nodes lit.
//!
//! A hit opens what it names and closes the pop-over: a node is shown on the plan's canvas, a
//! session decision at its node's Decisions tab, and a page section, a design choice or a note
//! opens in the docs, beside whatever else shows (C181's `Panes::open_docs`). Another plan's hit
//! opens that plan's page, or its docs.

pub mod tokens;

use dioxus::prelude::*;
use reef_api::{
    GrepLine, GrepMatches, GrepQuery, HitKind, NoteScope, SearchHit, SearchQuery, Snippet, Within,
};
use reef_model::{Graph, Node, Status};
use std::collections::HashSet;
use tokens::{Days, Dynamic, Offer, Pending, Token};

use crate::app::Route;
use crate::calls;
use crate::canvas::{Keyed, Plan, dom};
use crate::notes::note_path;
use crate::panes::{Open, Panes};
use crate::side::Tab;
use crate::sign_in::CallFailed;
use std::rc::Rc;

/// How the pop-over searches
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    /// Ranked by BM25, as `reef search` ranks
    #[default]
    Ranked,
    /// Matched line by line, as `reef grep` matches
    Grep,
}

/// What a search keeps to: one scope, one kind of node, one status, one type of note and one
/// kind of document, each none for any, and whether it searches every plan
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
    /// The one kind of document a hit may be
    pub within: Option<Within>,
    /// Whether it searches every plan of the project, rather than the plan open
    pub all_plans: bool,
    /// Who added the nodes the graph lights, and when, if `CreatedBy:` or `CreatedWhen:` says
    /// (C183)
    pub created: Option<WhoWhen>,
    /// Who took the nodes the graph lights to done, and when, if `CompletedBy:` or
    /// `CompletedWhen:` says (C183)
    pub completed: Option<WhoWhen>,
}

/// Whose write, and within which days, a node was added or taken to done in for the graph to
/// light it: a `…By:` filter's user and a `…When:` filter's span, either left open (C183)
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct WhoWhen {
    /// The user whose write it was, or `None` for anyone's
    pub user: Option<String>,
    /// The days it was within, open at either end
    pub days: Days,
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
    /// What the tokens typed keep a search to
    ///
    /// # Arguments
    ///
    /// * `tokens` - The tokens typed in the field
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::search::Filters;
    /// use reef_app::search::tokens::Token;
    ///
    /// let typed = ["kind:bug", "in:nodes", "plan:all"];
    /// let tokens: Vec<Token> = typed.into_iter().filter_map(Token::of).collect();
    /// let filters = Filters::of(&tokens);
    /// assert_eq!((filters.kind.as_deref(), filters.all_plans), (Some("issue"), true));
    /// assert_eq!(filters.within.map(|within| within.as_str()), Some("nodes"));
    /// assert!(!filters.lights());
    /// // who and when, apart for what was added and what was taken to done
    /// let typed = ["CreatedBy:ada", "CompletedWhen:2026-11-28.."];
    /// let tokens: Vec<Token> = typed.into_iter().filter_map(Token::of).collect();
    /// let filters = Filters::of(&tokens);
    /// let created = filters.created.clone().unwrap();
    /// assert_eq!((created.user.as_deref(), created.days.from), (Some("ada"), None));
    /// let completed = filters.completed.clone().unwrap();
    /// assert_eq!((completed.user, completed.days.from.as_deref()), (None, Some("2026-11-28")));
    /// assert!(filters.lights());
    /// ```
    pub fn of(tokens: &[Token]) -> Filters {
        let mut filters = Filters::default();
        // each token sets the filter its key names
        for token in tokens {
            let value = token.value.as_str();
            match token.key {
                tokens::Key::In => filters.within = Within::parse(value),
                tokens::Key::Kind => filters.kind = Some(value.to_string()),
                tokens::Key::Status => filters.status = tokens::status_of(value),
                tokens::Key::Type => filters.note_type = Some(value.to_string()),
                tokens::Key::Scope => filters.scope = NoteScope::parse(value),
                tokens::Key::Plan => filters.all_plans = true,
                tokens::Key::CreatedBy => {
                    filters.created.get_or_insert_default().user = Some(value.to_string());
                }
                tokens::Key::CreatedWhen => {
                    filters.created.get_or_insert_default().days =
                        Days::parse(value).unwrap_or_default();
                }
                tokens::Key::CompletedBy => {
                    filters.completed.get_or_insert_default().user = Some(value.to_string());
                }
                tokens::Key::CompletedWhen => {
                    filters.completed.get_or_insert_default().days =
                        Days::parse(value).unwrap_or_default();
                }
            }
        }
        filters
    }

    /// Whether any of its filters light the graph's nodes by who added them or took them to
    /// done, and when (C183)
    pub fn lights(&self) -> bool {
        self.created.is_some() || self.completed.is_some()
    }

    /// Whether the plan's own nodes may be found, so the graph's search is listed: not while
    /// they keep to other documents, to notes' types, or to a scope other than the plan's
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::search::Filters;
    ///
    /// assert!(Filters::default().finds_nodes());
    /// assert!(!Filters { note_type: Some("gotcha".into()), ..Filters::default() }.finds_nodes());
    /// ```
    pub fn finds_nodes(&self) -> bool {
        self.within.is_none_or(|within| within == Within::Nodes)
            && self.note_type.is_none()
            && self.scope.is_none_or(|scope| scope == NoteScope::Plan)
    }

    /// Whether a node of the plan's graph is one its kind and status keep, as the service keeps a
    /// node's hit: an unwritten kind is generic, and an unwritten status to do
    ///
    /// # Arguments
    ///
    /// * `node` - The node
    pub fn keeps(&self, node: &Node) -> bool {
        self.kind
            .as_deref()
            .is_none_or(|kind| node.kind.as_str() == kind)
            && self
                .status
                .is_none_or(|status| node.status.unwrap_or_default() == status)
    }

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
            within: self.within,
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
            within: self.within,
            limit: None,
        }
    }
}

/// One of the plan's nodes the graph's search found, as its list shows it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeMatch {
    /// The node's id
    pub id: String,
    /// Its title as a text list names it, its kind's tag first
    pub title: String,
    /// Its status's class, which colours its dot as the canvas colours its box
    pub status: &'static str,
}

/// The plan's own nodes some words find, best first, as the canvas's search found them, kept to
/// what the filters keep and the nodes they light, or none while the filters keep to other
/// documents
///
/// # Arguments
///
/// * `g` - The plan's graph
/// * `words` - The words typed
/// * `filters` - What the tokens typed keep the search to
/// * `lit` - The nodes the who and when filters light, by id, if any are typed (C183)
pub fn node_matches(
    g: &Graph,
    words: &str,
    filters: &Filters,
    lit: Option<&HashSet<String>>,
) -> Vec<NodeMatch> {
    // nodes aren't found while the filters keep to other documents
    if !filters.finds_nodes() {
        return Vec::new();
    }
    // the ones its filters keep, and of those, while any are lit, the ones lit
    let kept = |i: usize| {
        let node = g.node(i);
        filters.keeps(node) && lit.is_none_or(|lit| lit.contains(&node.id))
    };
    reef_draw::search_where(g, None, words, kept)
        .into_iter()
        .map(|i| {
            let node = g.node(i);
            NodeMatch {
                id: node.id.clone(),
                title: node.kind.listed(&node.title),
                status: reef_draw::markup::status_class(g, i),
            }
        })
        .collect()
}

/// The plan page's search: what is typed, the tokens it keeps to, whether the pop-over is open,
/// how it searches, and what the graph's search finds, which the bar's field, the pop-over and
/// the plan's canvas share
#[derive(Clone, Copy, PartialEq)]
pub struct Search {
    /// What is typed, but the tokens taken out of it
    pub text: Signal<String>,
    /// The filters typed, each a pill in the field
    pub tokens: Signal<Vec<Token>>,
    /// Whether the pop-over is open
    pub open: Signal<bool>,
    /// How it searches
    pub mode: Signal<Mode>,
    /// How a grep matches
    pub flags: Signal<GrepFlags>,
    /// The offer the arrow keys picked out, by its place among those offered, if they did
    pub chosen: Signal<Option<usize>>,
    /// Whether the field has the focus, which shows what it offers
    pub focused: Signal<bool>,
    /// The field, which `/` focuses
    pub field: Signal<Option<dom::El>>,
    /// The plan's canvas, which Escape hands the focus back to
    pub canvas: Signal<Option<dom::El>>,
    /// The plan's own nodes the words find, best first
    pub nodes: Memo<Vec<NodeMatch>>,
    /// The plan's nodes the who and when filters light, by id, or `None` while none is typed,
    /// which fades the rest of the plan's canvas (C183)
    pub lit: Memo<Option<Rc<HashSet<String>>>>,
    /// The users who wrote the plan, the newest writer first, read once a user's name is first
    /// typed for, and offered for it (C183)
    pub users: Resource<Vec<String>>,
    /// Whether a user's name has been typed for, which reads who wrote the plan
    pub asked: Signal<bool>,
}

impl Search {
    /// Closes the pop-over, keeping what was typed for the next time it opens
    pub fn close(self) {
        let mut open = self.open;
        open.set(false);
    }

    /// The words it searches for: what is typed, but a token still being typed
    pub fn words(self) -> String {
        tokens::words(&self.text.read())
    }

    /// What the tokens typed keep it to
    pub fn filters(self) -> Filters {
        Filters::of(&self.tokens.read())
    }

    /// Takes what is typed in: each token a space ended becomes a pill, a key's values are
    /// offered from the first, and the pop-over opens for any words
    ///
    /// # Arguments
    ///
    /// * `typed` - The field's text
    pub fn typed(self, typed: &str) {
        let Search {
            mut text,
            mut tokens,
            mut open,
            mut chosen,
            mut asked,
            ..
        } = self;
        // the tokens it ended taken out, each in the place of any of its key's
        let (taken, left) = tokens::take(typed);
        if !taken.is_empty() {
            let mut held = tokens.write();
            for token in taken {
                tokens::put(&mut held, token);
            }
        }
        // a key's values are picked from the first, and keys from none, as GitLab's are
        let pending = tokens::pending(&left);
        let first = matches!(pending, Pending::Value(..)).then_some(0);
        chosen.set(first);
        // a user's name typed for reads who wrote the plan, once
        if matches!(pending, Pending::Value(key, _) if key.names_user()) && !*asked.peek() {
            asked.set(true);
        }
        open.set(!tokens::words(&left).is_empty());
        text.set(left);
    }

    /// Picks an offer: a key is typed in to pick its value next, and a value becomes a pill
    ///
    /// # Arguments
    ///
    /// * `offer` - The offer picked
    pub fn pick(self, offer: Offer) {
        let mut tokens = self.tokens;
        let now = self.text.peek().clone();
        let left = tokens::pick(&now, offer, &mut tokens.write());
        self.typed(&left);
    }

    /// Takes a pill out
    ///
    /// # Arguments
    ///
    /// * `token` - The pill's token
    pub fn untoken(self, token: &Token) {
        let mut tokens = self.tokens;
        tokens.write().retain(|held| held != token);
    }

    /// Takes the last pill back into the empty field to be edited, as GitLab's Backspace does,
    /// saying whether there was one
    pub fn back(self) -> bool {
        let mut tokens = self.tokens;
        let Some(left) = tokens::back(&mut tokens.write()) else {
            return false;
        };
        self.typed(&left);
        true
    }
}

/// The plan page's search, empty and closed as the page opens, provided to everything inside
/// the page, its graph's search reading the plan's payload
///
/// # Arguments
///
/// * `payload` - The plan's payload, as it is read and read again, named for its plan
/// * `project` - The project the plan belongs to
/// * `plan` - The plan open
/// * `changes` - The plan's changes, which read again the nodes its filters light
pub fn use_search(
    payload: Resource<Result<Keyed, ServerFnError>>,
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    changes: ReadSignal<u64>,
) -> Search {
    let text = use_signal(String::new);
    let tokens = use_signal(Vec::<Token>::new);
    // the plan's graph, built from each payload of the plan open, as its canvas builds it
    let graph = use_memo(move || {
        let read = payload.read();
        let Some(Ok((name, payload))) = &*read else {
            return None;
        };
        let named = format!("{}/{}", project(), plan());
        (*name == named).then(|| Plan(Rc::new(Graph::build(payload.nodes.clone()).0)))
    });
    // the who and when filters typed, apart from the rest (C183)
    let sifts = use_memo(move || {
        let filters = Filters::of(&tokens.read());
        (filters.created, filters.completed)
    });
    // the nodes they light, read again after each change to the plan, the last read standing
    // meanwhile
    let worked = use_resource(move || async move {
        let _ = changes();
        let (created, completed) = sifts();
        lit_nodes(project(), plan(), created, completed).await
    });
    // none while none is typed, or while the read fails, so nothing fades
    let lit = use_memo(move || match &*worked.read() {
        Some(Ok(lit)) => lit.clone(),
        _ => None,
    });
    // who wrote the plan, read once a user's name is first typed for, and after each change
    let asked = use_signal(|| false);
    let users = use_resource(move || async move {
        let _ = changes();
        match asked() {
            true => calls::plan_authors(project(), plan())
                .await
                .unwrap_or_default(),
            false => Vec::new(),
        }
    });
    // and the nodes the words find on it, kept to the filters typed and the nodes they light
    let nodes = use_memo(move || {
        let Some(Plan(g)) = graph() else {
            return Vec::new();
        };
        let words = tokens::words(&text.read());
        let lit = lit.read();
        node_matches(&g, &words, &Filters::of(&tokens.read()), lit.as_deref())
    });
    let search = Search {
        text,
        tokens,
        open: use_signal(|| false),
        mode: use_signal(Mode::default),
        flags: use_signal(GrepFlags::default),
        chosen: use_signal(|| None),
        focused: use_signal(|| false),
        field: use_signal(|| None),
        canvas: use_signal(|| None),
        nodes,
        lit,
        users,
        asked,
    };
    use_context_provider(|| search)
}

/// The plan's nodes the who and when filters light, by id: those added as the `Created` ones
/// say, those taken to done as the `Completed` ones say, or the nodes both say where both are
/// typed; `None` where neither is (C183)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan open
/// * `created` - Who added the nodes, and when, if `CreatedBy:` or `CreatedWhen:` says
/// * `completed` - Who took the nodes to done, and when, if `CompletedBy:` or `CompletedWhen:`
///   says
async fn lit_nodes(
    project: String,
    plan: String,
    created: Option<WhoWhen>,
    completed: Option<WhoWhen>,
) -> Result<Option<Rc<HashSet<String>>>, ServerFnError> {
    // nothing typed lights nothing, and fades nothing
    if created.is_none() && completed.is_none() {
        return Ok(None);
    }
    // the days are the browser's own
    let query = |who: WhoWhen| reef_api::WorkedQuery {
        user: who.user,
        tz: Some(dom::time_zone()),
        from: who.days.from,
        to: who.days.to,
    };
    // the nodes added as the created filters say
    let mut lit: Option<HashSet<String>> = None;
    if let Some(who) = created {
        let worked = calls::nodes_worked(project.clone(), plan.clone(), query(who)).await?;
        lit = Some(worked.added.into_iter().collect());
    }
    // and those taken to done as the completed ones say, of those added where both are typed
    if let Some(who) = completed {
        let worked = calls::nodes_worked(project, plan, query(who)).await?;
        let done: HashSet<String> = worked.done.into_iter().collect();
        lit = Some(match lit {
            Some(added) => added.intersection(&done).cloned().collect(),
            None => done,
        });
    }
    Ok(lit.map(Rc::new))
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
    /// assert_eq!(Opens::of("code:src/a.rs::f", HitKind::Code), None);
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
            // code, which the plan bar never searches, as the Code view's field does (C206)
            HitKind::Code => None,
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

/// The plan bar's one search field: its pills, then what is typed, which opens the pop-over,
/// and under it what the word being typed is offered while it has the focus
///
/// Arrows pick out an offer, and Enter or Tab picks it; Enter with none picked out goes to the
/// first node the graph's search found. Backspace in an empty field takes the last pill back to
/// edit, and Escape closes the pop-over, handing the focus back to the plan's canvas.
///
/// # Arguments
///
/// * `search` - The plan page's search
#[component]
pub fn SearchField(search: Search) -> Element {
    let Search {
        text,
        tokens,
        mut open,
        mut chosen,
        mut focused,
        mut field,
        nodes,
        users,
        ..
    } = search;
    // the ask the canvas takes the first node's from
    let ask = use_context::<NodeAsk>();
    // what the word being typed is offered, while the field has the focus: the users who wrote
    // the plan for a user's name, and the days around today for a span (C183)
    let offers = use_memo(move || match focused() {
        true => {
            let dynamic = Dynamic {
                users: users.read().clone().unwrap_or_default(),
                spans: dom::day_spans(),
            };
            tokens::offered(&text.read(), &tokens.read(), &dynamic)
        }
        false => Vec::new(),
    });
    let held = tokens();
    let pills = held.len();
    let shown = offers();
    let offering = !shown.is_empty();
    let picked = chosen();
    // the offers sit under the field, fixed to the window, since the bar scrolls and would
    // clip them
    let under = match offering {
        true => field.peek().as_ref().map(dom::bounds).unwrap_or_default(),
        false => dom::Bounds::default(),
    };
    let place = format!(
        "left: {}px; top: {}px",
        under.left,
        under.top + under.height + 4.0
    );
    rsx! {
        div {
            class: "reef-app-search-box",
            "data-tokens": "{pills}",
            // a click beside the pills types in the field
            onclick: move |_| {
                if let Some(el) = field.peek().as_ref() {
                    dom::focus(el);
                }
            },
            for token in held {
                span {
                    key: "{token}",
                    class: "reef-app-search-token",
                    "data-key": token.key.as_str(),
                    "data-value": token.value.clone(),
                    span { class: "reef-app-search-token-key", "{token.key.as_str()}:" }
                    span { class: "reef-app-search-token-value", "{token.value}" }
                    button {
                        class: "reef-app-search-untoken",
                        r#type: "button",
                        title: "Remove {token}",
                        aria_label: "Remove {token}",
                        onclick: {
                            let token = token.clone();
                            move |event: MouseEvent| {
                                event.stop_propagation();
                                search.untoken(&token);
                            }
                        },
                        "×"
                    }
                }
            }
            input {
                class: "reef-app-search-field",
                r#type: "search",
                placeholder: "Search or filter ( / )",
                title: "Search the plan's nodes, docs and notes; filter with kind:, status:, type:, scope:, in: and plan:, and light the graph's nodes with CreatedBy:, CreatedWhen:, CompletedBy: and CompletedWhen:",
                aria_label: "Search the plan's nodes, docs and notes",
                role: "combobox",
                "aria-autocomplete": "list",
                "aria-expanded": "{offering}",
                "aria-controls": "reef-app-search-offers",
                autocomplete: "off",
                value: "{text}",
                onmounted: move |event| field.set(dom::mounted(&event.data())),
                oninput: move |event| search.typed(&event.value()),
                onfocus: move |_| {
                    focused.set(true);
                    if !search.words().is_empty() {
                        open.set(true);
                    }
                },
                onblur: move |_| focused.set(false),
                onkeydown: move |event| {
                    // the view's own keys don't hear what is typed here
                    event.stop_propagation();
                    let offered = offers.peek().clone();
                    let count = offered.len();
                    let now = *chosen.peek();
                    match event.key() {
                        // the arrows pick out an offer, round from either end
                        Key::ArrowDown if count > 0 => {
                            event.prevent_default();
                            chosen.set(Some(now.map_or(0, |at| (at + 1) % count)));
                        }
                        Key::ArrowUp if count > 0 => {
                            event.prevent_default();
                            chosen.set(Some(now.map_or(count - 1, |at| (at + count - 1) % count)));
                        }
                        // Tab picks the offer picked out, or the first
                        Key::Tab if count > 0 => {
                            event.prevent_default();
                            search.pick(offered[now.unwrap_or(0).min(count - 1)].clone());
                        }
                        // Enter picks the offer picked out, else goes to the first node found
                        Key::Enter => {
                            event.prevent_default();
                            match now.and_then(|at| offered.get(at)) {
                                Some(offer) => search.pick(offer.clone()),
                                None => {
                                    let first = nodes.peek().first().map(|found| found.id.clone());
                                    if let Some(id) = first {
                                        ask.show(id, None);
                                        search.close();
                                    }
                                }
                            }
                        }
                        // Backspace in an empty field takes the last pill back to edit
                        Key::Backspace if text.peek().is_empty() => {
                            if search.back() {
                                event.prevent_default();
                            }
                        }
                        // Escape closes the pop-over and hands the focus back to the canvas,
                        // keeping what was typed, which a search box would clear by default
                        Key::Escape => {
                            event.prevent_default();
                            search.close();
                            chosen.set(None);
                            if let Some(el) = search.canvas.peek().as_ref() {
                                dom::focus(el);
                            }
                        }
                        _ => {}
                    }
                },
            }
            if offering {
                ul {
                    class: "reef-app-search-offers",
                    id: "reef-app-search-offers",
                    style: place,
                    role: "listbox",
                    aria_label: "Filters offered",
                    for (i, offer) in shown.into_iter().enumerate() {
                        li {
                            key: "{offer.typed()}",
                            class: if picked == Some(i) { "reef-app-search-offer chosen" } else { "reef-app-search-offer" },
                            role: "option",
                            "aria-selected": "{picked == Some(i)}",
                            "data-offer": "{offer.typed()}",
                            // picked as the press goes down, so the field keeps the focus
                            onmousedown: {
                                let offer = offer.clone();
                                move |event: MouseEvent| {
                                    event.prevent_default();
                                    search.pick(offer.clone());
                                }
                            },
                            match &offer {
                                Offer::Key(key) => rsx! {
                                    code { "{key.as_str()}:" }
                                    span { class: "reef-app-muted", "{key.hint()}" }
                                },
                                Offer::Value(_, value, said) => rsx! {
                                    code { {value.clone()} }
                                    if let Some(said) = said {
                                        span { class: "reef-app-muted", {*said} }
                                    }
                                },
                            }
                        }
                    }
                }
            }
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
    // shown only while open with words typed
    if !(search.open)() || search.words().is_empty() {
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
            NodeList { search }
            Results { search, project, plan, panes, index }
        }
    }
}

/// The plan's own nodes the graph's search found, best first, each going to its node when
/// picked, the first marked as where Enter goes
///
/// # Arguments
///
/// * `search` - The plan page's search
#[component]
fn NodeList(search: Search) -> Element {
    // the ask the canvas takes a node's from
    let ask = use_context::<NodeAsk>();
    let found = (search.nodes)();
    if found.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "reef-app-search-part",
            h3 { class: "reef-app-search-part-head", "On the graph" }
            ul { class: "reef-app-search-nodes", aria_label: "Nodes on the graph",
                for (i, found) in found.into_iter().enumerate() {
                    li { key: "{found.id}",
                        a {
                            href: "javascript:void 0",
                            class: if i == 0 { "reef-app-search-node first" } else { "reef-app-search-node" },
                            "data-goto": "{found.id}",
                            title: if i == 0 { "Go to {found.id} on the graph (Enter)" } else { "Go to {found.id} on the graph" },
                            onclick: {
                                let id = found.id.clone();
                                move |event: MouseEvent| {
                                    event.prevent_default();
                                    ask.show(id.clone(), None);
                                    search.close();
                                }
                            },
                            span { class: "reef-dot {found.status}" }
                            "{found.title} "
                            code { "{found.id}" }
                        }
                    }
                }
            }
        }
    }
}

/// The pop-over's head: Ranked or Grep, and a grep's flags
///
/// # Arguments
///
/// * `search` - The plan page's search
#[component]
fn SearchHead(search: Search) -> Element {
    let Search {
        mut mode,
        mut flags,
        ..
    } = search;
    let now = mode();
    let grep = flags();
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
            if now == Mode::Grep {
                div { class: "reef-app-search-flags",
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
            button {
                class: "reef-close",
                title: "Close (Esc)",
                onclick: move |_| search.close(),
                "×"
            }
        }
    }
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
        let text = search.words();
        let filters = search.filters();
        let from = match filters.all_plans {
            true => None,
            false => Some(plan()),
        };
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
            (None, Opens::Doc { path, anchor }) => panes.open_docs(Open { path, anchor }),
        }
        search.close();
    };
    let all = search.filters().all_plans;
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
pub(crate) fn Marked(text: String, marks: Vec<[usize; 2]>) -> Element {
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
