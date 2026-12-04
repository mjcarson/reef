//! Sections whose code changed: each `code:` tie of a note or a page's section judged against
//! its item at the plan's newest ingested commit, from the store alone (C188)
//!
//! The writer's checkout stamped each tie with the item its link resolved to, from the worktree
//! as it was, uncommitted edits included, at the commit HEAD was at (C187). The service judges
//! the print the tie watches, the item's signature, or its every token for a `?body` tie:
//!
//! - **The same print at the newest commit** is fresh, whether or not that commit has reached
//!   the stamp's.
//! - **A file kept unread**, too large, not UTF-8 or not parsing, isn't judged, since its items
//!   are unknown.
//! - **A stamp whose commit the newest hasn't reached** is not judged yet: its writer's work
//!   isn't ingested on the plan's branch, so the code read is older than what they read.
//! - **An item as it was at the stamp's commit** is fresh: the writer's uncommitted edits
//!   haven't landed.
//! - **Anything else changed**, or is **gone** where no item is at the tie's path, unless an
//!   item found elsewhere is offered as its new place ([`Places::moved_to`]).
//!
//! A variant or a named field is an item of its own, its print its every token, so a tie that
//! names one is never flagged by its siblings. Judging never runs on a write, so a flagged
//! section never refuses one.

use reef_api::code::{CodeItem, named, plain};
use reef_api::{StoredTies, TieHome};
use reef_model::NoteSpec;
use reef_model::code::{CodeLink, Fingerprint, FlaggedTie, ItemKind, Tie, TieChange};
use std::collections::HashMap;

/// What a commit holds at a tie's place
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found<'a> {
    /// The item the tie's stamp names, in the tie's file
    Item(&'a CodeItem),
    /// No item of that name in the file, or no file a grammar reads at that path
    Absent,
    /// The file is there but kept unread, so its items are unknown
    Unknown,
}

/// The print a tie watches of an item: its every token for a `?body` tie, else its signature
///
/// # Arguments
///
/// * `link` - The tie's link
/// * `sig` - The item's signature print
/// * `body` - The item's every token's print
fn watched(link: &CodeLink, sig: Fingerprint, body: Fingerprint) -> Fingerprint {
    match link.body {
        true => body,
        false => sig,
    }
}

/// What a tie watches of what a commit holds at its place: the item's print, `None` for no item,
/// or `Err(())` where its file is unread and nothing can be said
///
/// # Arguments
///
/// * `link` - The tie's link
/// * `found` - What the commit holds at the tie's place
fn state(link: &CodeLink, found: Found<'_>) -> Result<Option<Fingerprint>, ()> {
    match found {
        Found::Item(item) => Ok(Some(watched(link, item.sig, item.body))),
        Found::Absent => Ok(None),
        Found::Unknown => Err(()),
    }
}

/// Whether a tie needs no more judging at what a commit holds at its place: the print it watches
/// is as stamped, or its file is unread
///
/// Only a tie this leaves unsettled needs its stamp's commit read, and the walk that finds
/// whether it is reached.
///
/// # Arguments
///
/// * `link` - The tie's link
/// * `stamp` - What the writer's checkout stamped it with
/// * `now` - What the plan's newest ingested commit holds at its place
pub fn settled(link: &CodeLink, stamp: &Tie, now: Found<'_>) -> bool {
    match state(link, now) {
        Ok(held) => held == Some(watched(link, stamp.sig, stamp.body)),
        Err(()) => true,
    }
}

/// How a tie's item differs from its stamp, or `None` where it is fresh or can't be judged yet
///
/// A gone item is [`TieChange::Gone`] here, which [`Places::moved_to`] may find a new place for.
///
/// # Arguments
///
/// * `link` - The tie's link, which says whether it watches the body
/// * `stamp` - What the writer's checkout stamped it with
/// * `now` - What the plan's newest ingested commit holds at its place
/// * `then` - What the stamp's commit holds there, or `None` where the newest commit hasn't
///   reached it
///
/// # Examples
///
/// ```
/// use reef_api::code::CodeItem;
/// use reef_api::outline::Span;
/// use reef_model::code::{CodeLink, Fingerprint, ItemKind, Tie, TieChange};
/// use reef_service::tied::{Found, judge_tie};
///
/// let item = |sig, body| CodeItem { name: "f".into(), kind: ItemKind::Fn, owner: None, via: None, span: Span { start: 1, end: 1 }, sig: Fingerprint(sig), body: Fingerprint(body) };
/// let stamp = Tie { name: "f".into(), kind: ItemKind::Fn, sig: Fingerprint(1), body: Fingerprint(2) };
/// let link = CodeLink::parse("code:src/lib.rs::f").unwrap();
/// // a body changed leaves a signature tie fresh, and a signature changed flags it
/// assert_eq!(judge_tie(&link, &stamp, Found::Item(&item(1, 3)), Some(Found::Item(&item(1, 2)))), None);
/// assert_eq!(judge_tie(&link, &stamp, Found::Item(&item(4, 3)), Some(Found::Item(&item(1, 2)))), Some(TieChange::Changed));
/// // until the newest commit reaches the stamp's, it isn't judged
/// assert_eq!(judge_tie(&link, &stamp, Found::Item(&item(4, 3)), None), None);
/// ```
pub fn judge_tie(
    link: &CodeLink,
    stamp: &Tie,
    now: Found<'_>,
    then: Option<Found<'_>>,
) -> Option<TieChange> {
    // the same print now is fresh, and an unread file says nothing
    let stamped = watched(link, stamp.sig, stamp.body);
    let held = state(link, now).ok()?;
    if held == Some(stamped) {
        return None;
    }
    // judged only once the newest commit has reached the stamp's
    let then = then?;
    // as it was at the stamp's commit, its writer's uncommitted edits not landed yet, is fresh
    if state(link, then) == Ok(held) {
        return None;
    }
    match held {
        Some(_) => Some(TieChange::Changed),
        None => Some(TieChange::Gone),
    }
}

/// An item's own name: the last part of its plain name, `items` for `<Rust as Grammar>::items`
///
/// # Arguments
///
/// * `name` - The item's name in its file
fn own_name(name: &str) -> String {
    let plain = plain(name);
    plain.rsplit("::").next().unwrap_or(&plain).to_string()
}

/// Where each item of a commit is, by its body print and by its kind and own name, so a gone
/// tie's item can be looked for elsewhere
#[derive(Debug, Default)]
pub struct Places {
    /// Each file a grammar read, by its path, with its items
    files: Vec<(String, Vec<CodeItem>)>,
    /// Each item, by its kind and its every token's print, as its file's and its own index
    by_body: HashMap<(ItemKind, Fingerprint), Vec<(usize, usize)>>,
    /// Each item, by its kind and its own name, as its file's and its own index
    by_name: HashMap<(ItemKind, String), Vec<(usize, usize)>>,
}

impl Places {
    /// The places of a commit's items, from each of its files and their items
    ///
    /// # Arguments
    ///
    /// * `files` - Each file's path and its items
    pub fn new(files: Vec<(String, Vec<CodeItem>)>) -> Places {
        let mut places = Places::default();
        for (file, (_, items)) in files.iter().enumerate() {
            for (index, item) in items.iter().enumerate() {
                // by its tokens, and by its own name where it has one
                places
                    .by_body
                    .entry((item.kind, item.body))
                    .or_default()
                    .push((file, index));
                let own = own_name(&item.name);
                if !own.is_empty() {
                    places
                        .by_name
                        .entry((item.kind, own))
                        .or_default()
                        .push((file, index));
                }
            }
        }
        places.files = files;
        places
    }

    /// The link to where a gone tie's item went: the one item of its kind with its every token
    /// under another name or path, else the one item of its kind and own name, or `None` where
    /// neither finds one alone
    ///
    /// The link names the item by its plain name where that names it alone in its file, and
    /// watches what the tie does.
    ///
    /// # Arguments
    ///
    /// * `link` - The gone tie's link
    /// * `stamp` - What it was stamped with
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::CodeItem;
    /// use reef_api::outline::Span;
    /// use reef_model::code::{CodeLink, Fingerprint, ItemKind, Tie};
    /// use reef_service::tied::Places;
    ///
    /// let item = |name: &str, body| CodeItem { name: name.into(), kind: ItemKind::Fn, owner: None, via: None, span: Span { start: 1, end: 1 }, sig: Fingerprint(0), body: Fingerprint(body) };
    /// let places = Places::new(vec![
    ///     ("src/b.rs".into(), vec![item("<B as T>::f", 7)]),
    ///     ("src/c.rs".into(), vec![item("Service::shared", 8), item("g", 9)]),
    /// ]);
    /// let stamp = |name: &str, body| Tie { name: name.into(), kind: ItemKind::Fn, sig: Fingerprint(0), body: Fingerprint(body) };
    /// let link = CodeLink::parse("code:src/a.rs::f?body").unwrap();
    /// // found by its tokens, named by its plain name, watching the body still
    /// assert_eq!(places.moved_to(&link, &stamp("f", 7)).unwrap().to_string(), "code:src/b.rs::B::f?body");
    /// // or by its kind and own name, its tokens changed too
    /// let link = CodeLink::parse("code:src/a.rs::Store::shared").unwrap();
    /// assert_eq!(places.moved_to(&link, &stamp("Store::shared", 1)).unwrap().to_string(), "code:src/c.rs::Service::shared");
    /// // and nowhere for one neither finds
    /// assert_eq!(places.moved_to(&link, &stamp("h", 2)), None);
    /// ```
    pub fn moved_to(&self, link: &CodeLink, stamp: &Tie) -> Option<CodeLink> {
        // the one item with its every token, else the one of its own name
        let by_body = self
            .by_body
            .get(&(stamp.kind, stamp.body))
            .map(Vec::as_slice);
        let own = own_name(&stamp.name);
        let by_name = match own.is_empty() {
            true => None,
            false => self.by_name.get(&(stamp.kind, own)).map(Vec::as_slice),
        };
        let (file, index) = match (by_body, by_name) {
            (Some([only]), _) | (_, Some([only])) => *only,
            _ => return None,
        };
        // named as a link would name it: its plain name where that finds it alone
        let (path, items) = &self.files[file];
        let item = &items[index];
        let plain = item.plain();
        let name = match named(items, &plain).as_slice() {
            [only] if only.name == item.name => plain,
            _ => item.name.clone(),
        };
        Some(CodeLink {
            path: path.clone(),
            name,
            body: link.body,
        })
    }
}

/// A commit as git shows it, cut to seven characters
///
/// # Arguments
///
/// * `commit` - The commit's full id
fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// What a flagged tie's message says it became, and what to do about it
///
/// # Arguments
///
/// * `flag` - The flagged tie
/// * `since` - Since when, as `the note was written at 0123456`
/// * `confirm` - How its text is said to still hold, as ``reef note confirm a-trap` or put it
///   again`
fn flag_message(flag: &FlaggedTie, since: &str, confirm: &str) -> String {
    match &flag.change {
        // a move offers the new place to link
        TieChange::Moved { to } => format!(
            "ties `{}`, moved to `{to}` since {since}: link that instead, if it is the same item",
            flag.link
        ),
        change => format!(
            "ties `{}`, {change} since {since}: check it still holds, then {confirm}",
            flag.link
        ),
    }
}

/// The message check gives a note for one of its ties whose item changed, went or moved since
/// it was written
///
/// # Arguments
///
/// * `note` - The note
/// * `flag` - The tie, and how its item changed
///
/// # Examples
///
/// ```
/// use reef_model::{NoteSpec, NoteWritten};
/// use reef_model::code::{FlaggedTie, TieChange};
/// use reef_service::tied::note_message;
///
/// let note = NoteSpec { name: "a-trap".into(), written: Some(NoteWritten { commit: "0123456789".into(), ..NoteWritten::default() }), ..NoteSpec::default() };
/// let changed = FlaggedTie { link: "code:src/a.rs::f".into(), change: TieChange::Changed };
/// assert_eq!(
///     note_message(&note, &changed),
///     "ties `code:src/a.rs::f`, changed since the note was written at 0123456: check it still \
///      holds, then `reef note confirm a-trap` or put it again"
/// );
/// ```
pub fn note_message(note: &NoteSpec, flag: &FlaggedTie) -> String {
    // the commit it was written at, as git shows it
    let at = note
        .written
        .as_ref()
        .map(|written| written.short())
        .unwrap_or_default();
    flag_message(
        flag,
        &format!("the note was written at {at}"),
        &format!("`reef note confirm {}` or put it again", note.name),
    )
}

/// Where a section is, as check and `reef tie confirm` name it: its page's or doc's path, then
/// its anchor after a `#` unless it is the text before the first heading
///
/// # Arguments
///
/// * `section` - The section
pub fn section_place(section: &StoredTies) -> String {
    match section.anchor.is_empty() {
        true => section.path.clone(),
        false => format!("{}#{}", section.path, section.anchor),
    }
}

/// Whose problem a section's flag is, as check names it: ``page `design/a.md#ties` `` for a
/// page the service keeps, ``doc `docs/a.md#ties` `` for a file of the repo
///
/// # Arguments
///
/// * `section` - The section
pub fn section_source(section: &StoredTies) -> String {
    let home = match section.home {
        TieHome::Page => "page",
        TieHome::Repo => "doc",
    };
    format!("{home} `{}`", section_place(section))
}

/// The message check gives a page's or a repo doc's section for one of its ties whose item
/// changed, went or moved since it was stamped
///
/// # Arguments
///
/// * `section` - The section
/// * `flag` - The tie, and how its item changed
///
/// # Examples
///
/// ```
/// use reef_api::{StoredTies, TieHome};
/// use reef_model::code::{Fingerprint, FlaggedTie, TieChange};
/// use reef_service::tied::section_message;
///
/// let section = StoredTies { home: TieHome::Page, path: "design/a.md".into(), anchor: "ties".into(), commit: "0123456789".into(), text: Fingerprint(0), ties: Default::default(), at: 0, author: Default::default(), flagged: Vec::new() };
/// let gone = FlaggedTie { link: "code:src/a.rs::f".into(), change: TieChange::Gone };
/// assert_eq!(
///     section_message(&section, &gone),
///     "ties `code:src/a.rs::f`, gone since the section was stamped at 0123456: check it still \
///      holds, then `reef tie confirm design/a.md#ties` or edit it"
/// );
/// ```
pub fn section_message(section: &StoredTies, flag: &FlaggedTie) -> String {
    flag_message(
        flag,
        &format!("the section was stamped at {}", short(&section.commit)),
        &format!("`reef tie confirm {}` or edit it", section_place(section)),
    )
}

#[cfg(test)]
mod tests {
    use super::{Found, Places, judge_tie};
    use reef_api::code::CodeItem;
    use reef_api::outline::Span;
    use reef_model::code::{CodeLink, Fingerprint, ItemKind, Tie, TieChange};

    /// An item of a kind and a name, with its prints
    ///
    /// # Arguments
    ///
    /// * `name` - Its name in its file
    /// * `kind` - Its kind
    /// * `sig` - Its signature print
    /// * `body` - Its every token's print
    fn item(name: &str, kind: ItemKind, sig: u64, body: u64) -> CodeItem {
        CodeItem {
            name: name.to_string(),
            kind,
            owner: None,
            via: None,
            span: Span { start: 1, end: 1 },
            sig: Fingerprint(sig),
            body: Fingerprint(body),
        }
    }

    /// The stamp of an item, as the writer's checkout made it
    ///
    /// # Arguments
    ///
    /// * `item` - The item
    fn stamp(item: &CodeItem) -> Tie {
        Tie::from(item)
    }

    /// Reads a link, failing the test if it doesn't read
    ///
    /// # Arguments
    ///
    /// * `link` - The link as written
    fn link(link: &str) -> CodeLink {
        CodeLink::parse(link).unwrap_or_else(|error| panic!("{error}"))
    }

    /// A signature tie flags a signature changed alone, and a body tie any token changed
    #[test]
    fn a_tie_flags_what_it_watches() {
        let written = item("f", ItemKind::Fn, 1, 2);
        let tie = stamp(&written);
        let then = Some(Found::Item(&written));
        // the body changed: fresh for the signature, flagged for the body
        let body = item("f", ItemKind::Fn, 1, 3);
        assert_eq!(
            judge_tie(&link("code:a.rs::f"), &tie, Found::Item(&body), then),
            None
        );
        assert_eq!(
            judge_tie(&link("code:a.rs::f?body"), &tie, Found::Item(&body), then),
            Some(TieChange::Changed)
        );
        // the signature changed: flagged either way
        let sig = item("f", ItemKind::Fn, 4, 5);
        for watching in ["code:a.rs::f", "code:a.rs::f?body"] {
            assert_eq!(
                judge_tie(&link(watching), &tie, Found::Item(&sig), then),
                Some(TieChange::Changed)
            );
        }
        // and gone is gone
        assert_eq!(
            judge_tie(&link("code:a.rs::f"), &tie, Found::Absent, then),
            Some(TieChange::Gone)
        );
    }

    /// A tie isn't judged before its stamp's commit is reached, nor in a file kept unread, and
    /// its writer's own edits not landed yet flag nothing
    #[test]
    fn what_cant_be_told_yet_flags_nothing() {
        let committed = item("f", ItemKind::Fn, 1, 2);
        let edited = item("f", ItemKind::Fn, 3, 4);
        let tie = stamp(&edited);
        let signature = link("code:a.rs::f");
        // the newest commit hasn't reached the stamp's
        assert_eq!(
            judge_tie(&signature, &tie, Found::Item(&committed), None),
            None
        );
        // the file is unread now
        assert_eq!(
            judge_tie(
                &signature,
                &tie,
                Found::Unknown,
                Some(Found::Item(&committed))
            ),
            None
        );
        // the writer's edit is uncommitted, so the item is as it was at the stamp's commit
        assert_eq!(
            judge_tie(
                &signature,
                &tie,
                Found::Item(&committed),
                Some(Found::Item(&committed))
            ),
            None
        );
        // and an item the writer added but hasn't committed isn't gone either
        assert_eq!(
            judge_tie(&signature, &tie, Found::Absent, Some(Found::Absent)),
            None
        );
        // once it lands it is fresh, and a later change flags it
        assert_eq!(
            judge_tie(
                &signature,
                &tie,
                Found::Item(&edited),
                Some(Found::Item(&committed))
            ),
            None
        );
        let later = item("f", ItemKind::Fn, 5, 6);
        assert_eq!(
            judge_tie(
                &signature,
                &tie,
                Found::Item(&later),
                Some(Found::Item(&committed))
            ),
            Some(TieChange::Changed)
        );
    }

    /// A gone item is found elsewhere by its tokens, else by its kind and own name, only where
    /// one item alone matches
    #[test]
    fn a_gone_item_is_found_where_it_alone_matches() {
        let places = Places::new(vec![
            (
                "src/a.rs".to_string(),
                vec![
                    item("", ItemKind::Mod, 0, 100),
                    item("A::new", ItemKind::Fn, 1, 10),
                    item("B::new", ItemKind::Fn, 2, 10),
                    item("E::V", ItemKind::Variant, 3, 11),
                ],
            ),
            (
                "src/b.rs".to_string(),
                vec![
                    item("", ItemKind::Mod, 0, 101),
                    item("C::run", ItemKind::Fn, 4, 12),
                    item("<C as T>::stop", ItemKind::Fn, 5, 13),
                    item("<D as T>::stop", ItemKind::Fn, 6, 14),
                ],
            ),
        ]);
        let gone = |name: &str, kind, body| Tie {
            name: name.to_string(),
            kind,
            sig: Fingerprint(0),
            body: Fingerprint(body),
        };
        let at = link("code:src/old.rs::x");
        let found = |tie: &Tie| places.moved_to(&at, tie).map(|link| link.to_string());
        // its tokens under another owner
        assert_eq!(
            found(&gone("Old::run", ItemKind::Fn, 12)),
            Some("code:src/b.rs::C::run".to_string())
        );
        // tokens shared by two, and a name shared by two, find neither
        assert_eq!(found(&gone("Old::new", ItemKind::Fn, 10)), None);
        assert_eq!(found(&gone("<Old as T>::stop", ItemKind::Fn, 99)), None);
        // the kind must match too
        assert_eq!(found(&gone("Old::run", ItemKind::Const, 12)), None);
        // a variant by its own name, and a whole file by its tokens
        assert_eq!(
            found(&gone("F::V", ItemKind::Variant, 99)),
            Some("code:src/a.rs::E::V".to_string())
        );
        assert_eq!(
            found(&gone("", ItemKind::Mod, 101)),
            Some("code:src/b.rs".to_string())
        );
        // a trait's method named by its plain name where that is its alone
        let one = Places::new(vec![(
            "src/c.rs".to_string(),
            vec![item("<C as T>::stop", ItemKind::Fn, 5, 13)],
        )]);
        assert_eq!(
            one.moved_to(
                &link("code:src/old.rs::x?body"),
                &gone("stop", ItemKind::Fn, 13)
            )
            .map(|link| link.to_string()),
            Some("code:src/c.rs::C::stop?body".to_string())
        );
    }
}
