//! reef's ties (C187): a note's or a page section's `code:` links, each resolved to the item it
//! names and stamped with that item's fingerprints by the writer's checkout
//!
//! ```text
//! reef link ls [PATH] [--scope project]   # each stamped section of the plan's pages and docs
//! reef link confirm <PATH>[#ANCHOR]       # say a flagged section still holds (C188)
//! reef link changed                       # the sections this worktree's node left behind (C189)
//! reef link suggest [PLACE]               # the ties its own text asks for (C190)
//! reef link accept <PLACE> <NAME> <LINK>  # ties a name a section or a note writes (C190)
//! ```
//!
//! - **Resolved where the writer is.** A tie's item is often one the writer's own change adds or
//!   edits, which central reef hasn't ingested, so a note's or a page's links are resolved from
//!   the worktree on disk, as it is, and a repo doc's from the commit that changed it.
//! - **A link that resolves to no one item refuses the put,** naming the closest items, before
//!   anything is sent, so a typo is caught as it is written. The post-commit hook can't refuse
//!   a commit, so it says such a link and leaves it out.
//! - **A section is the text under its nearest heading,** up to the next heading of any level,
//!   the text before the first heading its own; each of its `code:` links is one of its ties.
//! - **Outside a checkout nothing is stamped,** and a note or a page is put as it is.
//! - **A node finishes with its sections in step** (C189). Each tie whose file the node's diff
//!   changed is resolved on both of the node's sides, its base and its worktree as a seal takes
//!   it, from the checkout alone, so nothing waits on an ingest. One whose watched print the diff
//!   changed, and whose section wasn't stamped again against the change since, waits on an edit
//!   or a confirm ([`untended`]), which `reef link changed` lists, and Stop holds the loop's turn
//!   once for.
//! - **Ties a text asks for are offered** (C190, [`suggest`]): a backticked name of one item of
//!   the repo, or of one item the node changed, each accepted or left by the agent.

use reef_api::code::{CODE_TEXT_MAX, CodeItem, Unread, Unresolved, resolve};
use reef_api::{
    NoteScope, NotesOf, PagesOf, SectionTies, StoredTies, TieHome, TiesPut, WorkRecord,
};
use reef_model::{CODE_SCHEME, CodeLink, NodeName, NoteSpec, PlanName, Tie, TieChange};
use reef_render::markdown::sections;
use reef_render::source::doc_body;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::io::Write;
use std::path::Path;

use crate::capture;
use crate::cli::{self, Pick};
use crate::client::Client;
use crate::git::Checkout;
use crate::outline::{grammar_for, text_print};
use crate::start::checkout_in;
use crate::update::short;

pub mod suggest;

/// Where a resolver reads the files a tie's link names from
enum Tree {
    /// The worktree on disk, as it is, uncommitted edits included
    Worktree,
    /// A commit's tree: each file's blob by its path
    Commit(BTreeMap<String, String>),
}

/// Why a file's items are unknown to a resolver
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unknown {
    /// Nothing is at its path
    NoFile,
    /// No grammar reads it
    NoGrammar,
    /// It is too large, not UTF-8 or doesn't parse
    Unread(Unread),
}

/// Resolves `code:` links to the items they name, reading each file once
pub struct Resolver<'a> {
    /// The checkout the files are in
    checkout: &'a Checkout,
    /// Where the files are read from
    tree: Tree,
    /// Each file read so far: its items, or why they are unknown
    files: HashMap<String, Result<Vec<CodeItem>, Unknown>>,
}

impl<'a> Resolver<'a> {
    /// A resolver reading the worktree on disk, as it is
    ///
    /// # Arguments
    ///
    /// * `checkout` - The writer's checkout
    pub fn worktree(checkout: &'a Checkout) -> Self {
        Resolver {
            checkout,
            tree: Tree::Worktree,
            files: HashMap::new(),
        }
    }

    /// A resolver reading a commit's tree, or any tree's, such as a node's sides (C189)
    ///
    /// # Arguments
    ///
    /// * `checkout` - The checkout the commit is in
    /// * `files` - Each of the commit's files' blobs, by path
    pub fn commit(checkout: &'a Checkout, files: BTreeMap<String, String>) -> Self {
        Resolver {
            checkout,
            tree: Tree::Commit(files),
            files: HashMap::new(),
        }
    }

    /// A file's bytes, or `None` where nothing is at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The file's path from the repo's root
    fn read(&self, path: &str) -> anyhow::Result<Option<Vec<u8>>> {
        match &self.tree {
            // a file on disk, as the worktree has it
            Tree::Worktree => {
                let file = self.checkout.root().join(path);
                if !file.is_file() {
                    return Ok(None);
                }
                Ok(Some(std::fs::read(&file).map_err(|error| {
                    anyhow::anyhow!("reading {}: {error}", file.display())
                })?))
            }
            // or the commit's blob at its path
            Tree::Commit(files) => match files.get(path) {
                Some(blob) => Ok(Some(self.checkout.blob(blob)?)),
                None => Ok(None),
            },
        }
    }

    /// A file's items, read and parsed once, or why they are unknown
    ///
    /// # Arguments
    ///
    /// * `path` - The file's path from the repo's root
    fn items(&mut self, path: &str) -> anyhow::Result<&Result<Vec<CodeItem>, Unknown>> {
        if !self.files.contains_key(path) {
            let read = self.parse(path)?;
            self.files.insert(path.to_string(), read);
        }
        Ok(&self.files[path])
    }

    /// Reads and parses a file's items, as an ingest of it would
    ///
    /// # Arguments
    ///
    /// * `path` - The file's path from the repo's root
    fn parse(&self, path: &str) -> anyhow::Result<Result<Vec<CodeItem>, Unknown>> {
        // a file no grammar reads has no items to tie
        let Some(bytes) = self.read(path)? else {
            return Ok(Err(Unknown::NoFile));
        };
        let Some(grammar) = grammar_for(path) else {
            return Ok(Err(Unknown::NoGrammar));
        };
        // one too large, not UTF-8 or not parsing is unread, as an ingest keeps it
        if bytes.len() > CODE_TEXT_MAX {
            return Ok(Err(Unknown::Unread(Unread::TooLarge)));
        }
        let Ok(text) = String::from_utf8(bytes) else {
            return Ok(Err(Unknown::Unread(Unread::NotUtf8)));
        };
        Ok(grammar.code(&text).ok_or(Unknown::Unread(Unread::Unparsed)))
    }

    /// The stamp of a link's item, or why it resolves to no one item
    ///
    /// # Arguments
    ///
    /// * `link` - The link
    pub fn resolve(&mut self, link: &CodeLink) -> anyhow::Result<Result<Tie, Unresolved>> {
        // the file's items, or why they are unknown
        let items = match self.items(&link.path)? {
            Ok(items) => items,
            Err(Unknown::NoFile) => return Ok(Err(Unresolved::NoFile(link.clone()))),
            Err(Unknown::NoGrammar) => return Ok(Err(Unresolved::NoGrammar(link.clone()))),
            Err(Unknown::Unread(unread)) => {
                return Ok(Err(Unresolved::Unread(link.clone(), *unread)));
            }
        };
        // then the one item it names
        Ok(resolve(items, link).map(Tie::from))
    }

    /// The stamp of a link as written, or what is wrong with it: one that doesn't read, or that
    /// resolves to no one item
    ///
    /// # Arguments
    ///
    /// * `link` - The link as written
    pub fn tie(&mut self, link: &str) -> anyhow::Result<Result<Tie, String>> {
        let code = match CodeLink::parse(link) {
            Ok(code) => code,
            Err(error) => return Ok(Err(error.to_string())),
        };
        Ok(self.resolve(&code)?.map_err(|why| why.to_string()))
    }
}

/// The stamp of each `code:` link a note names, resolved in the writer's worktree, refusing the
/// put if any doesn't resolve
///
/// # Arguments
///
/// * `checkout` - The writer's checkout
/// * `note` - The note
pub fn note_ties(checkout: &Checkout, note: &NoteSpec) -> anyhow::Result<BTreeMap<String, Tie>> {
    // each link resolved, every problem kept to be said at once
    let mut resolver = Resolver::worktree(checkout);
    let mut ties = BTreeMap::new();
    let mut problems = Vec::new();
    for link in note.code_links() {
        match resolver.tie(link)? {
            Ok(tie) => {
                ties.insert(link.to_string(), tie);
            }
            Err(problem) => problems.push(format!("- {problem}")),
        }
    }
    // any link that resolves to no item refuses the note
    if !problems.is_empty() {
        anyhow::bail!(
            "note `{}` ties code that doesn't resolve in {}, so nothing was put:\n{}",
            note.name,
            checkout.root().display(),
            problems.join("\n")
        );
    }
    Ok(ties)
}

/// Each section of markdown that holds ties, stamped, and a line for each link that resolves to
/// no one item
///
/// # Arguments
///
/// * `resolver` - Resolves the links
/// * `md` - The page's or the doc's markdown, its frontmatter included if it has any
pub fn section_ties(
    resolver: &mut Resolver<'_>,
    md: &str,
) -> anyhow::Result<(Vec<SectionTies>, Vec<String>)> {
    let mut found = Vec::new();
    let mut problems = Vec::new();
    for section in sections(doc_body(md)) {
        // each of its links resolved, those that don't said with where they are
        let mut ties = BTreeMap::new();
        for link in &section.links {
            match resolver.tie(link)? {
                Ok(tie) => {
                    ties.insert(link.clone(), tie);
                }
                Err(problem) => problems.push(format!("- {}: {problem}", at(&section.anchor))),
            }
        }
        // a section holding no tie keeps no stamp
        if !ties.is_empty() {
            found.push(SectionTies {
                anchor: section.anchor,
                text: text_print(section.text.trim()),
                ties,
            });
        }
    }
    Ok((found, problems))
}

/// Where a section is, as a problem says it: its heading's anchor, or the text before the first
///
/// # Arguments
///
/// * `anchor` - The section's anchor
fn at(anchor: &str) -> String {
    match anchor.is_empty() {
        true => "the text before its first heading".to_string(),
        false => format!("section `#{anchor}`"),
    }
}

/// The ties of a page being put, stamped at the checkout a directory is in, or `None` outside a
/// checkout with a commit, refusing the put if any link doesn't resolve
///
/// # Arguments
///
/// * `cwd` - The directory, in the writer's checkout
/// * `path` - The page's path
/// * `text` - The page's markdown, as it is put
pub fn page_ties(cwd: &Path, path: &str, text: &str) -> anyhow::Result<Option<TiesPut>> {
    // a directory in no checkout stamps nothing
    let Ok(checkout) = Checkout::open(cwd) else {
        return Ok(None);
    };
    sections_put(&checkout, TieHome::Page, path, text)
}

/// The ties of a page's or a repo doc's sections, stamped at a checkout's HEAD from its worktree
/// as it is, or `None` in a repo with no commit yet, refusing if any link doesn't resolve
///
/// # Arguments
///
/// * `checkout` - The writer's checkout
/// * `home` - Where the stamps are kept: with a page the service keeps, or for a repo doc
/// * `path` - The page's or doc's path
/// * `text` - Its markdown, as it is put or written
pub(crate) fn sections_put(
    checkout: &Checkout,
    home: TieHome,
    path: &str,
    text: &str,
) -> anyhow::Result<Option<TiesPut>> {
    // a repo with no commit yet has none to stamp at
    let Some(commit) = checkout.head()? else {
        return Ok(None);
    };
    // each section's ties, from the worktree as it is
    let mut resolver = Resolver::worktree(checkout);
    let (sections, problems) = section_ties(&mut resolver, text)?;
    if !problems.is_empty() {
        let what = match home {
            TieHome::Page => "page",
            TieHome::Repo => "doc",
        };
        anyhow::bail!(
            "{what} `{path}` ties code that doesn't resolve in {}, so nothing was put:\n{}",
            checkout.root().display(),
            problems.join("\n")
        );
    }
    Ok(Some(TiesPut {
        home,
        path: path.to_string(),
        commit,
        sections,
        confirm: Vec::new(),
    }))
}

/// Sends a put page's ties, saying what came of them where any were stamped or dropped
///
/// A page that holds no tie is sent too, so ties taken out are dropped, but a service too old to
/// keep ties is passed over for it, since it can have none to drop.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose pages the page is
/// * `ties` - The page's ties
/// * `out` - Where to say what came of them
pub async fn put_page_ties<W: Write>(
    client: &Client,
    of: PagesOf<'_>,
    ties: &TiesPut,
    out: &mut W,
) -> anyhow::Result<()> {
    let sent = client.put_ties(of, ties).await;
    let stamped = match sent {
        Ok(stamped) => stamped,
        // a page holding none asks nothing of a service that can't keep them
        Err(_) if ties.sections.is_empty() => return Ok(()),
        Err(error) => {
            return Err(error.context(format!(
                "page `{}` was put, but its ties weren't stamped",
                ties.path
            )));
        }
    };
    // said only where the page holds or held any
    if stamped.stamped + stamped.kept + stamped.dropped > 0 {
        writeln!(
            out,
            "stamped the ties of page `{}`'s sections at {}: {} stamped, {} kept, {} dropped",
            ties.path,
            short(&ties.commit),
            stamped.stamped,
            stamped.kept,
            stamped.dropped
        )?;
    }
    Ok(())
}

/// Stamps each repo doc a commit changed that holds or held a `code:` link, as git's
/// post-commit hook does, saying each link that resolves to no item and leaving it out
///
/// A doc's sections are resolved against the commit's tree. Which plan they are the project's
/// only plan's, else the one the checkout picks; with none, nothing is stamped.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The checkout the commit was made in
/// * `out` - Where to say what didn't resolve
pub async fn stamp_docs<W: Write>(
    client: &Client,
    checkout: &Checkout,
    out: &mut W,
) -> anyhow::Result<()> {
    // a repo with no commit, or no project, has nothing to stamp
    let Some(head) = checkout.head()? else {
        return Ok(());
    };
    let Some(project) = client.find_project(checkout.root()).await? else {
        return Ok(());
    };
    // the docs it changed that hold or held a tie, so most commits ask nothing of the service
    let files: BTreeMap<String, String> = checkout.files_at(&head)?.into_iter().collect();
    let parent: BTreeMap<String, String> = match checkout.parents(&head)?.first() {
        Some(parent) => checkout.files_at(parent)?.into_iter().collect(),
        None => BTreeMap::new(),
    };
    let text = |blob: Option<&String>| -> anyhow::Result<Option<String>> {
        match blob {
            Some(blob) => Ok(String::from_utf8(checkout.blob(blob)?).ok()),
            None => Ok(None),
        }
    };
    let mut changed: Vec<(String, Option<String>)> = Vec::new();
    for path in files.keys().chain(parent.keys()) {
        if !path.ends_with(".md") || changed.iter().any(|(seen, _)| seen == path) {
            continue;
        }
        let (old, new) = (parent.get(path), files.get(path));
        if old == new {
            continue;
        }
        let new_text = text(new)?;
        let tied = |text: &Option<String>| {
            text.as_deref()
                .is_some_and(|text| text.contains(CODE_SCHEME))
        };
        if !tied(&new_text) && !tied(&text(old)?) {
            continue;
        }
        changed.push((path.clone(), new_text));
    }
    if changed.is_empty() {
        return Ok(());
    }
    // the plan they are stamped in: the project's only one, else the checkout's
    let plans = client.plans(&project.name).await?;
    let plan: Option<PlanName> = match plans.as_slice() {
        [only] => Some(only.name.clone()),
        _ => cli::checkout_plan(client, checkout.root(), &project, &plans).await?,
    };
    let Some(plan) = plan else {
        return Ok(());
    };
    // each doc's sections, resolved against the commit, its unresolved links said and left out
    let mut resolver = Resolver::commit(checkout, files.clone());
    for (path, new_text) in changed {
        let sections = match new_text {
            Some(text) => {
                let (sections, problems) = section_ties(&mut resolver, &text)?;
                for problem in problems {
                    writeln!(
                        out,
                        "reef: doc ties: `{path}` {}",
                        problem.trim_start_matches("- ")
                    )?;
                }
                sections
            }
            // a doc taken out holds no ties
            None => Vec::new(),
        };
        let put = TiesPut {
            home: TieHome::Repo,
            path,
            commit: head.clone(),
            sections,
            confirm: Vec::new(),
        };
        client.put_ties(PagesOf::Plan(&plan), &put).await?;
    }
    Ok(())
}

/// Each stamped section, as `reef link ls` lists it: its path and anchor, its home and the commit
/// it was stamped at, then each tie with its item, kind and fingerprints, and how its item
/// changed since, if it did (C188)
///
/// # Arguments
///
/// * `ties` - The sections
///
/// # Examples
///
/// ```
/// use reef_api::{StoredTies, TieHome};
/// use reef_model::code::{FlaggedTie, Fingerprint, ItemKind, Tie, TieChange};
/// use std::collections::BTreeMap;
///
/// let tie = Tie { name: "S::m".into(), kind: ItemKind::Fn, sig: Fingerprint(1), body: Fingerprint(2), commit: None };
/// let stored = StoredTies {
///     home: TieHome::Page,
///     path: "design/a.md".into(),
///     anchor: "ties".into(),
///     commit: "0123456789abcdef".into(),
///     text: Fingerprint(3),
///     ties: BTreeMap::from([("code:src/lib.rs::S::m".to_string(), tie)]),
///     at: 0,
///     author: Default::default(),
///     flagged: Vec::new(),
/// };
/// assert_eq!(
///     reef::tie::listed(&[stored.clone()]),
///     "design/a.md#ties  (page) at 0123456789ab\n  code:src/lib.rs::S::m  fn S::m  sig 0000000000000001  body 0000000000000002\n"
/// );
/// // a tie whose item changed since says so after it
/// let changed = FlaggedTie { link: "code:src/lib.rs::S::m".into(), change: TieChange::Changed };
/// let flagged = StoredTies { flagged: vec![changed], ..stored.clone() };
/// assert!(reef::tie::listed(&[flagged]).ends_with("body 0000000000000002  (changed)\n"));
/// // and one confirmed alone in the app names the commit it was stamped at
/// let own = Tie { commit: Some("fedcba9876543210".into()), ..stored.ties["code:src/lib.rs::S::m"].clone() };
/// let confirmed = StoredTies { ties: BTreeMap::from([("code:src/lib.rs::S::m".to_string(), own)]), ..stored };
/// assert!(reef::tie::listed(&[confirmed]).ends_with("body 0000000000000002  at fedcba987654\n"));
/// ```
pub fn listed(ties: &[StoredTies]) -> String {
    let mut out = String::new();
    for section in ties {
        // the section, by its page or doc and its heading
        let place = match section.anchor.is_empty() {
            true => section.path.clone(),
            false => format!("{}#{}", section.path, section.anchor),
        };
        out.push_str(&format!(
            "{place}  ({}) at {}\n",
            section.home,
            short(&section.commit)
        ));
        // then each of its ties, and how its item changed since, if it did
        for (link, tie) in &section.ties {
            let change = section
                .flagged
                .iter()
                .find(|flagged| &flagged.link == link)
                .map(|flagged| format!("  ({})", flagged.change))
                .unwrap_or_default();
            // a tie confirmed alone in the app was stamped at its own commit (C191)
            let own = tie
                .commit
                .as_deref()
                .map(|commit| format!("  at {}", short(commit)))
                .unwrap_or_default();
            out.push_str(&format!(
                "  {link}  {} {}  sig {}  body {}{own}{change}\n",
                tie.kind.label(),
                tie.name,
                tie.sig,
                tie.body
            ));
        }
    }
    out
}

/// `reef link ls`: each stamped section of a plan's pages and repo docs, or of a project's pages,
/// or of one page or doc
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose pages' ties
/// * `path` - The one page's or doc's path, if one is named
/// * `out` - Where to list them
pub async fn ls<W: Write>(
    client: &Client,
    of: PagesOf<'_>,
    path: Option<&str>,
    out: &mut W,
) -> anyhow::Result<()> {
    let ties = client.ties(of, path).await?;
    // none says so, and whose it looked in
    if ties.is_empty() {
        match path {
            Some(path) => writeln!(out, "no section of `{path}` holds a tie in {of}")?,
            None => writeln!(out, "no section holds a tie in {of}")?,
        }
        return Ok(());
    }
    write!(out, "{}", listed(&ties))?;
    Ok(())
}

/// `reef link confirm`: says a page's or a repo doc's sections still hold, though code they tie
/// changed since they were stamped, by stamping their ties again at the writer's checkout, so
/// they are flagged no more (C188)
///
/// A page's text is read as the service keeps it, and a repo doc's as the worktree has it, and
/// each of its sections' links resolved in the worktree as it is, as a put of either does. A
/// link that resolves to no item refuses the confirm, naming the closest, since its section no
/// longer names what it did: edit it instead. Every section is sent, so none is dropped, while
/// only the one named, or every one where none is, is stamped anew.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose pages: the plan's, its repo docs among them, or the project's own
/// * `cwd` - A directory in the writer's checkout
/// * `place` - The page's or doc's path, then `#` and one section's anchor, if one is named
/// * `out` - Where to say what was confirmed
pub async fn confirm<W: Write>(
    client: &Client,
    of: PagesOf<'_>,
    cwd: &Path,
    place: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // the page's or doc's path, and the one section named, `""` for the text before the first
    // heading
    let (path, anchor) = match place.split_once('#') {
        Some((path, anchor)) => (path, Some(anchor)),
        None => (place, None),
    };
    // where its stamps are kept: a page the service keeps hides the repo's doc at its path
    let stored = client.ties(of, Some(path)).await?;
    let home = match (
        stored.iter().any(|section| section.home == TieHome::Page),
        stored.iter().any(|section| section.home == TieHome::Repo),
    ) {
        (true, _) => TieHome::Page,
        (false, true) => TieHome::Repo,
        (false, false) => anyhow::bail!(
            "no section of `{path}` holds a tie in {of}, so there is nothing to confirm"
        ),
    };
    // the writer's checkout, at the commit its stamps are made at
    let checkout = Checkout::open(cwd)?;
    let Some(commit) = checkout.head()? else {
        anyhow::bail!(
            "{} has no commit yet, so nothing can be stamped at one",
            checkout.root().display()
        );
    };
    // its text, a page's as the service keeps it and a doc's as the worktree has it
    let text = match home {
        TieHome::Page => client.page(of, path).await?.text,
        TieHome::Repo => std::fs::read_to_string(checkout.root().join(path)).map_err(|error| {
            anyhow::anyhow!(
                "`{path}` can't be read in {}: {error}",
                checkout.root().display()
            )
        })?,
    };
    // each section's ties, from the worktree as it is
    let mut resolver = Resolver::worktree(&checkout);
    let (sections, problems) = section_ties(&mut resolver, &text)?;
    if !problems.is_empty() {
        anyhow::bail!(
            "`{path}` ties code that doesn't resolve in {}, so nothing was confirmed: edit the \
             links that no longer name what they did\n{}",
            checkout.root().display(),
            problems.join("\n")
        );
    }
    // the one section named, which must hold a tie, else every one
    let confirm: Vec<String> = match anchor {
        Some(anchor) => {
            if !sections.iter().any(|section| section.anchor == anchor) {
                let which = match anchor.is_empty() {
                    true => format!("the text before `{path}`'s first heading"),
                    false => format!("section `#{anchor}` of `{path}`"),
                };
                anyhow::bail!("{which} holds no tie, so there is nothing to confirm");
            }
            vec![anchor.to_string()]
        }
        None => sections
            .iter()
            .map(|section| section.anchor.clone())
            .collect(),
    };
    let put = TiesPut {
        home,
        path: path.to_string(),
        commit,
        sections,
        confirm,
    };
    let stamped = client.put_ties(of, &put).await?;
    // said with the commit it was stamped at, and any other section a text edit stamped too
    let places = put
        .confirm
        .iter()
        .map(|anchor| match anchor.is_empty() {
            true => format!("`{path}`"),
            false => format!("`{path}#{anchor}`"),
        })
        .collect::<Vec<String>>()
        .join(", ");
    writeln!(
        out,
        "confirmed {places} at {}: {} stamped, {} kept, {} dropped",
        short(&put.commit),
        stamped.stamped,
        stamped.kept,
        stamped.dropped
    )?;
    Ok(())
}

/// Where a section tied to code is kept, as a person names it and confirms it (C189)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TiedPlace {
    /// A note, whose links tie it
    Note {
        /// The note's name
        name: String,
        /// The scope it is kept in
        scope: NoteScope,
    },
    /// A section of a page or a repo doc, whose text ties it
    Section {
        /// Where its stamps are kept: with a page the service keeps, or for a doc in the repo
        home: TieHome,
        /// The page's or the doc's path
        path: String,
        /// The section's anchor, `""` for the text before its first heading
        anchor: String,
        /// Whether it is a page of the project's own, rather than one of the plan's
        project: bool,
    },
}

impl TiedPlace {
    /// The command that says it still holds, stamping its ties again at the writer's checkout
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::tie::TiedPlace;
    /// use reef_api::{NoteScope, TieHome};
    ///
    /// let note = TiedPlace::Note { name: "a-trap".into(), scope: NoteScope::Project };
    /// assert_eq!(note.confirm(), "reef note confirm a-trap --scope project");
    /// let section = TiedPlace::Section {
    ///     home: TieHome::Repo,
    ///     path: "docs/a.md".into(),
    ///     anchor: String::new(),
    ///     project: false,
    /// };
    /// assert_eq!(section.confirm(), "reef link confirm docs/a.md#");
    /// ```
    pub fn confirm(&self) -> String {
        match self {
            // a note of the plan's own is the default scope
            TiedPlace::Note { name, scope } => match scope {
                NoteScope::Plan => format!("reef note confirm {name}"),
                other => format!("reef note confirm {name} --scope {}", other.as_str()),
            },
            // a section by its anchor, `#` alone for the text before the first heading
            TiedPlace::Section {
                path,
                anchor,
                project,
                ..
            } => match project {
                true => format!("reef link confirm {path}#{anchor} --scope project"),
                false => format!("reef link confirm {path}#{anchor}"),
            },
        }
    }
}

impl fmt::Display for TiedPlace {
    /// Writes the place as a person reads it: a note by its name, a section by its page's or
    /// doc's path and its anchor
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TiedPlace::Note { name, .. } => write!(f, "note `{name}`"),
            TiedPlace::Section {
                home, path, anchor, ..
            } => {
                // a page or a doc, then its section, if it is past the first heading
                let what = match home {
                    TieHome::Page => "page",
                    TieHome::Repo => "doc",
                };
                match anchor.is_empty() {
                    true => write!(f, "{what} `{path}`"),
                    false => write!(f, "{what} `{path}#{anchor}`"),
                }
            }
        }
    }
}

/// A section tied to code a node changed in a way its ties watch, and that wasn't edited or
/// confirmed since, so it waits on one (C189)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untended {
    /// Where the section is kept
    pub place: TiedPlace,
    /// Each of its ties the node changed, by its link as written, and how: changed, or gone
    pub ties: Vec<(String, TieChange)>,
}

/// Whether a tie waits on its section's edit or confirm, judged on the two sides of a node's
/// changes: what its item was at the node's base and what it is now, `None` for no item (C189)
///
/// A tie whose item the node added was written against it as it is, and one whose watched print
/// the node left alone has nothing new to say. One the node changed waits unless its stamp
/// already holds the print it watches now, as an edit or a confirm since would have stamped it.
///
/// # Arguments
///
/// * `link` - The tie's link, which says whether it watches the item's body
/// * `stamp` - What the section's writer stamped it with
/// * `before` - The item at the node's base, if it had one
/// * `now` - The item in the node's worktree, if it has one
///
/// # Examples
///
/// ```
/// use reef_model::{CodeLink, Fingerprint, ItemKind, Tie, TieChange};
///
/// let tie = |sig, body| Tie { name: "f".into(), kind: ItemKind::Fn, sig: Fingerprint(sig), body: Fingerprint(body), commit: None };
/// let link = CodeLink::parse("code:src/lib.rs::f").unwrap();
/// // a signature changed waits, until the section is stamped against it
/// assert_eq!(reef::tie::waiting(&link, &tie(1, 2), Some(&tie(1, 2)), Some(&tie(3, 2))), Some(TieChange::Changed));
/// assert_eq!(reef::tie::waiting(&link, &tie(3, 2), Some(&tie(1, 2)), Some(&tie(3, 2))), None);
/// ```
pub fn waiting(
    link: &CodeLink,
    stamp: &Tie,
    before: Option<&Tie>,
    now: Option<&Tie>,
) -> Option<TieChange> {
    // an item the node added has nothing older for its section to be behind
    let before = before?;
    let watched = |tie: &Tie| link.watched(tie.sig, tie.body);
    let held = now.map(watched);
    // what the tie watches is as the node found it
    if held == Some(watched(before)) {
        return None;
    }
    // or its section was stamped against the change since, by an edit or a confirm
    if held == Some(watched(stamp)) {
        return None;
    }
    match held {
        Some(_) => Some(TieChange::Changed),
        None => Some(TieChange::Gone),
    }
}

/// What a resolver finds at a tie's place: the item's stamp, `Some(None)` for no item, or `None`
/// where its file is unread, so nothing can be said of it
///
/// # Arguments
///
/// * `resolver` - Reads one side of a node's changes
/// * `link` - The tie's link
fn side(resolver: &mut Resolver<'_>, link: &CodeLink) -> anyhow::Result<Option<Option<Tie>>> {
    Ok(match resolver.resolve(link)? {
        Ok(tie) => Some(Some(tie)),
        // a file too large, not UTF-8 or not parsing has unknown items
        Err(Unresolved::Unread(..)) => None,
        Err(_) => Some(None),
    })
}

/// Each section the node a checkout worked changed code under, in a way its ties watch, that
/// wasn't edited or confirmed since: the plan's pages' and repo docs' sections, its project's
/// pages' and the notes the plan reads (C189)
///
/// The node's two sides are read from the checkout alone, so nothing waits on an ingest, and
/// the service is asked for the stamps only when the node changed a file a grammar reads. A
/// service older than ties keeps none, so it has nothing waiting.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The checkout the node's work happens in
/// * `record` - The node's work record
pub async fn untended(
    client: &Client,
    checkout: &Checkout,
    record: &WorkRecord,
) -> anyhow::Result<Vec<Untended>> {
    // the node's two sides, as a capture diffs them, and the files a grammar reads that changed
    let (base, tree) = capture::sides(checkout, &record.start)?;
    let before: BTreeMap<String, String> = checkout.files_at(&base)?.into_iter().collect();
    let now: BTreeMap<String, String> = checkout.files_at(&tree)?.into_iter().collect();
    let changed: BTreeSet<&String> = before
        .iter()
        .filter(|(path, blob)| now.get(*path) != Some(*blob) && grammar_for(path).is_some())
        .map(|(path, _)| path)
        .collect();
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    // every tied section the node's plan reads: its pages' and docs', its project's pages'
    let plan = &record.node.plan;
    let mut places: Vec<(TiedPlace, BTreeMap<String, Tie>)> = Vec::new();
    for (of, project) in [
        (PagesOf::Plan(plan), false),
        (PagesOf::Project(&plan.project), true),
    ] {
        // a service older than ties keeps no stamps
        let sections = client.ties_if_served(of).await?.unwrap_or_default();
        for section in sections {
            let place = TiedPlace::Section {
                home: section.home,
                path: section.path,
                anchor: section.anchor,
                project,
            };
            places.push((place, section.ties));
        }
    }
    // and its notes, with its project's and the caller's own
    if let Some(listing) = client.notes(NotesOf::Plan(plan)).await? {
        for stored in listing.notes {
            let Some(written) = stored.note.written else {
                continue;
            };
            if written.code.is_empty() {
                continue;
            }
            let place = TiedPlace::Note {
                name: stored.note.name,
                scope: stored.scope,
            };
            places.push((place, written.code));
        }
    }
    // each tie whose file the node changed, resolved on both sides and judged
    let mut then = Resolver::commit(checkout, before.clone());
    let mut held = Resolver::commit(checkout, now.clone());
    let mut found = Vec::new();
    for (place, ties) in places {
        let mut waits = Vec::new();
        for (written, stamp) in ties {
            // a link that no longer reads was refused when it was written
            let Ok(link) = CodeLink::parse(&written) else {
                continue;
            };
            if !changed.contains(&link.path) {
                continue;
            }
            // an unread file on either side says nothing
            let (Some(was), Some(is)) = (side(&mut then, &link)?, side(&mut held, &link)?) else {
                continue;
            };
            if let Some(change) = waiting(&link, &stamp, was.as_ref(), is.as_ref()) {
                waits.push((written, change));
            }
        }
        if !waits.is_empty() {
            found.push(Untended { place, ties: waits });
        }
    }
    Ok(found)
}

/// Each section waiting on an edit or a confirm, a line each: where it is, each tie the node
/// changed and how, then what clears it (C189)
///
/// # Arguments
///
/// * `untended` - The sections
///
/// # Examples
///
/// ```
/// use reef::tie::{TiedPlace, Untended, listed_untended};
/// use reef_api::{NoteScope, TieHome};
/// use reef_model::TieChange;
///
/// let section = Untended {
///     place: TiedPlace::Section { home: TieHome::Page, path: "design/a.md".into(), anchor: "ties".into(), project: false },
///     ties: vec![("code:src/lib.rs::f".into(), TieChange::Changed)],
/// };
/// let note = Untended {
///     place: TiedPlace::Note { name: "a-trap".into(), scope: NoteScope::Plan },
///     ties: vec![("code:src/lib.rs::g".into(), TieChange::Gone)],
/// };
/// assert_eq!(
///     listed_untended(&[section, note]),
///     "- page `design/a.md#ties`: `code:src/lib.rs::f` changed. Edit it, or if it still holds, \
///      `reef link confirm design/a.md#ties`\n\
///      - note `a-trap`: `code:src/lib.rs::g` gone. Edit it: a link that names no item can't be \
///      confirmed\n"
/// );
/// ```
pub fn listed_untended(untended: &[Untended]) -> String {
    let mut out = String::new();
    for section in untended {
        // each tie the node changed, and how
        let changes: Vec<String> = section
            .ties
            .iter()
            .map(|(link, change)| format!("`{link}` {change}"))
            .collect();
        // a gone item's link refuses a confirm, so only an edit clears it
        let gone = section
            .ties
            .iter()
            .any(|(_, change)| *change == TieChange::Gone);
        let clears = match gone {
            true => "Edit it: a link that names no item can't be confirmed".to_string(),
            false => format!(
                "Edit it, or if it still holds, `{}`",
                section.place.confirm()
            ),
        };
        out.push_str(&format!(
            "- {}: {}. {clears}\n",
            section.place,
            changes.join(", ")
        ));
    }
    out
}

/// What Stop tells Claude when a node done left sections tied to the code it changed unedited
/// and unconfirmed, once (C189)
///
/// # Arguments
///
/// * `node` - The node done
/// * `untended` - The sections it left
///
/// # Examples
///
/// ```
/// use reef::tie::{TiedPlace, Untended, held_open};
/// use reef_api::NoteScope;
/// use reef_model::TieChange;
///
/// let node = "reef/central/C44".parse().unwrap();
/// let note = Untended {
///     place: TiedPlace::Note { name: "a-trap".into(), scope: NoteScope::Plan },
///     ties: vec![("code:src/lib.rs::f".into(), TieChange::Changed)],
/// };
/// let said = held_open(&node, &[note]);
/// assert!(said.starts_with("`reef/central/C44` is done, but it changed code these sections tie"));
/// assert!(said.contains("- note `a-trap`: `code:src/lib.rs::f` changed."));
/// assert!(said.ends_with("what is left stays flagged for people."));
/// ```
pub fn held_open(node: &NodeName, untended: &[Untended]) -> String {
    format!(
        "`{node}` is done, but it changed code these sections tie, and they weren't edited or \
         confirmed since:\n{}Edit each that no longer holds, or confirm each that does, then end \
         the turn. reef asks this once: what is left stays flagged for people.",
        listed_untended(untended)
    )
}

/// `reef link changed`: the sections tied to code the node this worktree is on changed, in a way
/// their ties watch, that weren't edited or confirmed since (C189)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in the node's worktree
/// * `pick` - The project named, if one was
/// * `out` - Where to list them
pub async fn changed<W: Write>(
    client: &Client,
    cwd: &Path,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the checkout, and the node started last in it
    let (checkout, project) = checkout_in(client, cwd, pick, "list the ties of").await?;
    let record = cli::worktree_record(client, &project, checkout.root())
        .await?
        .ok_or_else(|| {
            anyhow::anyhow!(
                "no node of `{}` has been started in {}: `reef take <ID> --here` starts one",
                project.name,
                checkout.root().display()
            )
        })?;
    // the sections it left, or that none waits
    let untended = untended(client, &checkout, &record).await?;
    if untended.is_empty() {
        writeln!(
            out,
            "no section tied to code `{}` changed waits on an edit or a confirm",
            record.node
        )?;
        return Ok(());
    }
    writeln!(
        out,
        "`{}` changed code these sections tie, and they weren't edited or confirmed since:",
        record.node
    )?;
    write!(out, "{}", listed_untended(&untended))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::waiting;
    use reef_model::{CodeLink, Fingerprint, ItemKind, Tie, TieChange};

    /// A stamp of `f`'s, with its signature and body prints
    ///
    /// # Arguments
    ///
    /// * `sig` - Its signature's print
    /// * `body` - Its every token's print
    fn tie(sig: u64, body: u64) -> Tie {
        Tie {
            name: "f".to_string(),
            kind: ItemKind::Fn,
            sig: Fingerprint(sig),
            body: Fingerprint(body),
            commit: None,
        }
    }

    /// A tie waits on its section only where the node changed what it watches, and only until the
    /// section is stamped against that change
    #[test]
    fn a_tie_waits_on_what_the_node_changed_of_what_it_watches() {
        let sig = CodeLink::parse("code:src/lib.rs::f").unwrap();
        let body = CodeLink::parse("code:src/lib.rs::f?body").unwrap();
        let before = tie(1, 2);
        // a signature changed waits, whichever print the tie watches
        assert_eq!(
            waiting(&sig, &before, Some(&before), Some(&tie(3, 4))),
            Some(TieChange::Changed)
        );
        assert_eq!(
            waiting(&body, &before, Some(&before), Some(&tie(3, 4))),
            Some(TieChange::Changed)
        );
        // a body or a comment changed alone leaves a signature tie be, but not a `?body` tie
        assert_eq!(
            waiting(&sig, &before, Some(&before), Some(&tie(1, 4))),
            None
        );
        assert_eq!(
            waiting(&body, &before, Some(&before), Some(&tie(1, 4))),
            Some(TieChange::Changed)
        );
        // a section stamped against the change since, by an edit or a confirm, waits no more
        assert_eq!(
            waiting(&sig, &tie(3, 4), Some(&before), Some(&tie(3, 4))),
            None
        );
        assert_eq!(
            waiting(&body, &tie(1, 4), Some(&before), Some(&tie(1, 4))),
            None
        );
        // a stamp older than the node's base waits too, once the node changed the item
        assert_eq!(
            waiting(&sig, &tie(9, 9), Some(&before), Some(&tie(3, 4))),
            Some(TieChange::Changed)
        );
        // an item gone waits on an edit, whatever the stamp
        assert_eq!(
            waiting(&sig, &before, Some(&before), None),
            Some(TieChange::Gone)
        );
        // and an item the node added has no older text to be behind
        assert_eq!(waiting(&sig, &tie(3, 4), None, Some(&tie(3, 4))), None);
        assert_eq!(waiting(&sig, &tie(3, 4), None, None), None);
    }
}
