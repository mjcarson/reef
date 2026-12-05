//! The service's index of each project's knowledge, searched in memory (C170)
//!
//! - **One index per project, in memory,** since reef-serve is one process and shoal can't
//!   search text. It holds every plan's nodes, pages, decisions and notes, the project's pages and
//!   notes, and every user's own notes, each under its [`Scope`], so a search leaves out every
//!   user's notes but its asker's.
//! - **Built lazily, from the store alone,** on a project's first search, reading each thing by
//!   its known partitions, so a restart loses nothing a search needs.
//! - **Kept current by every write that applies,** beside the change it publishes: the write
//!   names what it touched ([`Touched`]), and the index re-reads that from the store under its
//!   own lock and swaps its documents in, so the next search sees it with no rebuild. A write's
//!   store locks are let go before it gets here, so two writes' updates may arrive in either
//!   order; re-reading, rather than indexing what each write held, means whichever runs last
//!   reads the newest rows. A build holds the same lock, so an update waits for it and then
//!   applies.
//! - **Searched as a read is** ([`query`](crate::index::query), C171): a plan's search sees its
//!   own, its project's and its asker's, the nearest of each name, and a search with no plan sees
//!   every plan's. A search that can't be run as asked is a [`BadSearch`].
//! - **Grepped the same way** ([`grep`](crate::index::grep), C172): a pattern matched line by
//!   line against the same documents' written text, scoped and filtered as a search is. A pattern
//!   regex can't read is a [`BadSearch`] too, showing where.
//! - **A note hit says whether it may be stale** (C177): each repo path it links that changed
//!   since it was written, judged where its note is read, a plan's own at its plan's commit and a
//!   wider one at the searched plan's, or with none searched at the project's own branch.
//! - **An index not built is left alone,** since its first search reads a store that already
//!   holds the write, and **one whose re-read fails is dropped,** so the next search builds it
//!   again rather than search what may be stale.
//! - **Searched by meaning too** (C178): once the worker ([`semantic`](super::semantic)) has read
//!   a project's kept vectors, a search embeds its query and fuses BM25's ranking with the
//!   vectors'. Each write wakes the worker, which embeds what it put apart from it, so a write
//!   never waits on the model, and a search answers by BM25 alone for what isn't embedded yet.

use futures_util::future::{BoxFuture, FutureExt};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use reef_api::{
    GrepMatches, GrepQuery, HitKind, NoteScope, SearchHit, SearchQuery, StoredNote, TieHome, Within,
};
use reef_model::{NOTE_SCHEME, NodeName, PlanName};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::RwLock;
use tracing::{instrument, warn};

use super::Service;
use super::judging::TiesAt;
use crate::backend::Backend;
use crate::index::documents::{self, Document, Scope, Source, is_indexed_page};
use crate::index::{Bm25, Filter, Index, grep, query};
use crate::store::Wide;
use crate::tree::Docs;

/// How many nodes' decisions a build reads at once, each node's partition a read of its own
const DECISION_READS: usize = 16;

/// A project's index: built, or not yet
pub(super) type Slot = Arc<RwLock<Option<Index>>>;

/// A search or a grep that can't be run as asked: no word to look for, a pattern regex can't
/// read, a filter that names nothing it knows, filters that together find nothing, or a limit or
/// context out of range (C171, C172)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadSearch(pub String);

impl std::fmt::Display for BadSearch {
    /// Says what is wrong with the search
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BadSearch {}

/// Each project's index, by the project's name
#[derive(Default)]
pub(super) struct Knowledge {
    /// Each project's index, held only to find or add a slot, never across a wait
    projects: Mutex<HashMap<String, Slot>>,
}

impl Knowledge {
    /// Runs a closure over the map of projects' indexes
    ///
    /// # Arguments
    ///
    /// * `with` - What to do with the map
    fn with<T, F: FnOnce(&mut HashMap<String, Slot>) -> T>(&self, with: F) -> T {
        // a lock poisoned by a panic still holds a map whose slots are each whole
        let mut projects = self.projects.lock().unwrap_or_else(PoisonError::into_inner);
        with(&mut projects)
    }

    /// A project's index, if a search has made it a slot
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub(super) fn slot(&self, project: &str) -> Option<Slot> {
        self.with(|projects| projects.get(project).cloned())
    }

    /// A project's index, its slot made empty if it has none yet
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn slot_or_new(&self, project: &str) -> Slot {
        self.with(|projects| projects.entry(project.to_string()).or_default().clone())
    }

    /// Every project's index, with the project's name
    pub(super) fn slots(&self) -> Vec<(String, Slot)> {
        self.with(|projects| {
            projects
                .iter()
                .map(|(project, slot)| (project.clone(), slot.clone()))
                .collect()
        })
    }

    /// Drops a project's index, if it is still this slot
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `slot` - The slot to drop, so one made since is kept
    fn forget(&self, project: &str, slot: &Slot) {
        self.with(|projects| {
            if projects
                .get(project)
                .is_some_and(|kept| Arc::ptr_eq(kept, slot))
            {
                projects.remove(project);
            }
        });
    }

    /// Drops a project's index, whatever it holds
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn drop_project(&self, project: &str) {
        self.with(|projects| projects.remove(project));
    }
}

/// What a write touched, which a project's index reads again from the store
#[derive(Debug, Clone, Copy)]
pub(super) enum Touched<'a> {
    /// A plan's nodes, put or removed
    Nodes {
        /// The plan's full name
        plan: &'a PlanName,
        /// Each node put or removed
        ids: &'a [String],
    },
    /// A whole plan, written as a new revision or with nodes moved in or out
    Plan(&'a PlanName),
    /// A plan removed, with everything it kept
    PlanGone(&'a PlanName),
    /// One of a plan's own pages, written or taken out
    Page {
        /// The plan's full name
        plan: &'a PlanName,
        /// The page's path
        path: &'a str,
    },
    /// One of a project's own pages, written or taken out
    ProjectPage {
        /// The project's name
        project: &'a str,
        /// The page's path
        path: &'a str,
    },
    /// One of a plan's own notes, written or taken out
    Note {
        /// The plan's full name
        plan: &'a PlanName,
        /// The note's name
        name: &'a str,
    },
    /// One of a project's notes, written or taken out
    ProjectNote {
        /// The project's name
        project: &'a str,
        /// The note's name
        name: &'a str,
    },
    /// One of a user's own notes, written or taken out, which every project's index holds
    UserNote {
        /// The user's name
        user: &'a str,
        /// The note's name
        name: &'a str,
    },
    /// A node's session decisions, kept or answered
    Decisions(&'a NodeName),
    /// A project removed, with everything it kept
    ProjectGone(&'a str),
    /// A user removed, with their own notes
    UserGone(&'a str),
}

/// The scope a plan's own documents are kept under
///
/// # Arguments
///
/// * `plan` - The plan's full name
fn plan_scope(plan: &PlanName) -> Scope {
    Scope::Plan(plan.plan.clone())
}

impl<B: Backend> Service<B> {
    /// The best hits in a project's knowledge for a search, best first, each with its snippet,
    /// building the project's index from the store on its first search (C171)
    ///
    /// A plan's search sees its own knowledge, its project's and the asker's own notes, the
    /// nearest of each name; with no plan, every plan's is searched beside the project's and the
    /// asker's. No other user's own notes are ever a hit. A search `in code` reads the code at
    /// the head of the branch the plan follows instead, or with no plan the project's own
    /// (C206).
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan searched, within the project, or `None` for every plan
    /// * `query` - The search's words, filters and limit
    /// * `user` - Who asks, whose own notes may be hits, or `None` for no one signed in
    #[instrument(name = "Service::search", skip_all, err(Debug))]
    pub async fn search(
        &self,
        project: &str,
        plan: Option<&str>,
        query: &SearchQuery,
        user: Option<&str>,
    ) -> anyhow::Result<Vec<SearchHit>> {
        // its words, filters and limit, refused before anything is read
        let wanted = query.checked().map_err(BadSearch)?;
        // code, asked for alone, is searched apart from knowledge (C206)
        if wanted.within == Some(Within::Code) {
            return self.search_code(project, plan, query, &wanted).await;
        }
        // a plan's search refused if the plan isn't listed
        if let Some(plan) = plan {
            self.listed(&PlanName::new(project, plan)?).await?;
        }
        let filter = Filter {
            plan,
            user,
            wanted: &wanted,
        };
        // the query's vector, once the project has vectors to rank by (C178)
        let vector = self.query_vector(project, &query.q).await;
        let mut hits = self
            .with_project_index(project, |index| match (&vector, index.vectors()) {
                // its words' ranking and its meaning's fused
                (Some(vector), Some(vectors)) => {
                    query::fused(index.bm25(), vectors, &query.q, vector, &filter)
                }
                // or its words' alone
                _ => query::hits(index.bm25(), &query.q, &filter),
            })
            .await?;
        // each note hit flagged if its paths changed since it was written (C177), and each note's
        // or section's if its ties' code did (C188)
        self.judge_hits(project, plan, user, &mut hits).await;
        self.flag_section_hits(project, plan, &mut hits).await;
        Ok(hits)
    }

    /// Flags each note hit whose linked repo paths changed or went since it was written, or
    /// whose ties' items changed, went or moved, or leaves one unflagged whose note or repo
    /// can't be read (C177, C188)
    ///
    /// A plan's own note is judged at its plan's commit, and a project's or the asker's own at
    /// the searched plan's, or with none searched at the project's own branch.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan searched, within the project, or `None` for every plan
    /// * `user` - Who asks, whose own notes may be hits
    /// * `hits` - The hits, each note's given what it is judged to have
    #[instrument(name = "Service::judge_hits", skip_all)]
    async fn judge_hits(
        &self,
        project: &str,
        plan: Option<&str>,
        user: Option<&str>,
        hits: &mut [SearchHit],
    ) {
        for hit in hits.iter_mut().filter(|hit| hit.kind == HitKind::Note) {
            let Some(name) = hit.link.strip_prefix(NOTE_SCHEME) else {
                continue;
            };
            // a plan's own note is read and judged in its plan, a wider one in the plan searched
            let at = hit.plan.as_deref().or(plan);
            let note = match self.hit_note(project, at, user, hit.scope, name).await {
                Ok(Some(note)) => note,
                Ok(None) => continue,
                Err(error) => {
                    warn!(error = %error, link = %hit.link, "a note hit can't be read to judge it");
                    continue;
                }
            };
            let docs = match at {
                Some(at) => match PlanName::new(project, at) {
                    Ok(at) => self.docs(&at).await,
                    Err(error) => Err(error.into()),
                },
                None => self
                    .project_named(project)
                    .await
                    .and_then(|project| Docs::of(&project, None)),
            };
            let mut notes = [note];
            self.judge_notes(docs, &mut notes).await;
            match at.map(|at| PlanName::new(project, at)) {
                Some(Ok(at)) => self.flag_note_ties(TiesAt::Plan(&at), &mut notes).await,
                Some(Err(_)) => (),
                None => {
                    self.flag_note_ties(TiesAt::Project(project), &mut notes)
                        .await
                }
            }
            let [note] = notes;
            hit.stale = note.stale;
            hit.flagged = note.flagged;
        }
    }

    /// Flags each section hit whose ties' items changed, went or moved since it was stamped, or
    /// leaves one unflagged whose ties can't be read (C188)
    ///
    /// A plan's own page or repo doc is judged at its plan's newest ingested commit, and a
    /// project's page at the searched plan's, or with none searched at the project's own
    /// branch's. A page the plan keeps hides the repo's doc at its path, as it does when read.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan searched, within the project, or `None` for every plan
    /// * `hits` - The hits, each section's given what it is judged to have
    #[instrument(name = "Service::flag_section_hits", skip_all)]
    async fn flag_section_hits(&self, project: &str, plan: Option<&str>, hits: &mut [SearchHit]) {
        for hit in hits.iter_mut().filter(|hit| hit.kind == HitKind::Section) {
            // its page's path and its heading's anchor, `""` for the text before the first
            let (path, anchor) = hit.link.split_once('#').unwrap_or((hit.link.as_str(), ""));
            // kept in its plan's ties, or a project's page in the project's
            let kept_in = match (hit.scope, hit.plan.as_deref()) {
                (NoteScope::Plan, Some(kept_in)) => kept_in,
                (NoteScope::Project, _) => "",
                _ => continue,
            };
            let mut sections = match self.store.ties(project, kept_in, Some(path)).await {
                Ok(sections) => sections,
                Err(error) => {
                    warn!(error = %error, link = %hit.link, "a section hit's ties can't be read");
                    continue;
                }
            };
            // its own section, a page's over a repo doc's at the same path
            sections.retain(|section| section.anchor == anchor);
            sections.sort_by_key(|section| section.home != TieHome::Page);
            sections.truncate(1);
            if sections.is_empty() {
                continue;
            }
            // judged in the plan it is kept in, or searched, else at the project's own branch
            let at = hit.plan.as_deref().or(plan);
            match at.map(|at| PlanName::new(project, at)) {
                Some(Ok(at)) => self.flag_sections(TiesAt::Plan(&at), &mut sections).await,
                Some(Err(_)) => continue,
                None => {
                    self.flag_sections(TiesAt::Project(project), &mut sections)
                        .await
                }
            }
            hit.flagged = std::mem::take(&mut sections[0].flagged);
        }
    }

    /// The note a search hit names, read from its own scope, or `None` where it is gone or names
    /// no scope the asker reads
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan the hit is kept in, or was searched, if any
    /// * `user` - Who asks, whose own notes may be hits
    /// * `scope` - Where the hit's note is kept
    /// * `name` - The note's name
    #[instrument(name = "Service::hit_note", skip_all, err(Debug))]
    async fn hit_note(
        &self,
        project: &str,
        plan: Option<&str>,
        user: Option<&str>,
        scope: NoteScope,
        name: &str,
    ) -> anyhow::Result<Option<StoredNote>> {
        match (scope, plan, user) {
            // a plan's own, from that plan
            (NoteScope::Plan, Some(plan), _) => {
                self.store.note(&PlanName::new(project, plan)?, name).await
            }
            // the project's, and the asker's own
            (NoteScope::Project, _, _) => self.store.wide_note(Wide::Project(project), name).await,
            (NoteScope::Mine, _, Some(user)) => self.store.wide_note(Wide::User(user), name).await,
            _ => Ok(None),
        }
    }

    /// Every line of a project's knowledge a grep's pattern matches, with the lines of context
    /// around each, each document led by its link, building the project's index from the store on
    /// its first search (C172)
    ///
    /// A grep is scoped and filtered as a search is: a plan's sees its own knowledge, its
    /// project's and the asker's own notes, the nearest of each name, and with no plan every
    /// plan's. No other user's own notes are ever matched.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan grepped, within the project, or `None` for every plan
    /// * `query` - The grep's pattern, flags, filters and limit
    /// * `user` - Who asks, whose own notes may be matched, or `None` for no one signed in
    #[instrument(name = "Service::grep", skip_all, err(Debug))]
    pub async fn grep(
        &self,
        project: &str,
        plan: Option<&str>,
        query: &GrepQuery,
        user: Option<&str>,
    ) -> anyhow::Result<GrepMatches> {
        // its filters, limit and context, then its pattern, refused before anything is read
        let wanted = query.checked().map_err(BadSearch)?;
        let regex = grep::matcher(query).map_err(BadSearch)?;
        // a plan's grep refused if the plan isn't listed
        if let Some(plan) = plan {
            self.listed(&PlanName::new(project, plan)?).await?;
        }
        let filter = Filter {
            plan,
            user,
            wanted: &wanted,
        };
        let context = query.context_lines();
        self.with_index(project, |index| grep::grep(index, &regex, &filter, context))
            .await
    }

    /// Runs a closure over a project's BM25 index, building it from the store first if no search
    /// has, as a bench or a check reads it
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `with` - What to do with its index
    #[instrument(name = "Service::with_index", skip_all, err(Debug))]
    pub async fn with_index<T, F: FnOnce(&Bm25) -> T>(
        &self,
        project: &str,
        with: F,
    ) -> anyhow::Result<T> {
        self.with_project_index(project, |index| with(index.bm25()))
            .await
    }

    /// Runs a closure over a project's index, its BM25 and its vectors, building it from the
    /// store first if no search has, then waking the worker to read its kept vectors
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `with` - What to do with its index
    #[instrument(name = "Service::with_project_index", skip_all, err(Debug))]
    pub async fn with_project_index<T, F: FnOnce(&Index) -> T>(
        &self,
        project: &str,
        with: F,
    ) -> anyhow::Result<T> {
        let slot = self.knowledge.slot_or_new(project);
        // read at once if it is built
        if let Some(index) = slot.read().await.as_ref() {
            return Ok(with(index));
        }
        // else built by the first search to hold its lock, which every other waits for
        let mut held = slot.write().await;
        if held.is_none() {
            match self.build_index(project).await {
                Ok(index) => {
                    *held = Some(index);
                    // its kept vectors read, and what changed since embedded, apart (C178)
                    self.wake_embedder();
                }
                // a project that can't be built, such as one never registered, keeps no slot
                Err(error) => {
                    drop(held);
                    self.knowledge.forget(project, &slot);
                    return Err(error);
                }
            }
        }
        let index = held.as_ref().expect("an index just built");
        Ok(with(index))
    }

    /// Builds a project's index from the store, reading each thing it holds by its partitions
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Service::build_index", skip_all, err(Debug))]
    async fn build_index(&self, project: &str) -> anyhow::Result<Index> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        // each plan's own nodes, decisions, pages and notes
        let mut docs = Vec::new();
        for plan in self.store.plans(project).await? {
            docs.extend(self.plan_documents(&plan.name).await?);
        }
        // the project's own pages and notes
        for page in self.store.project_pages(project).await? {
            if is_indexed_page(&page.path) {
                docs.extend(documents::page(&Scope::Project, &page.path, &page.text));
            }
        }
        for note in self.store.wide_notes(Wide::Project(project)).await? {
            docs.push(documents::note(&Scope::Project, &note));
        }
        // every user's own notes, each of which a search keeps to its user
        for stored in self.store.users().await? {
            let name = &stored.user.name;
            let scope = Scope::User(name.clone());
            for note in self.store.wide_notes(Wide::User(name)).await? {
                docs.push(documents::note(&scope, &note));
            }
        }
        let index = Index::build(docs);
        tracing::info!(
            project,
            documents = index.bm25().len(),
            "built a project's index"
        );
        Ok(index)
    }

    /// A plan's own documents: its nodes, their decisions, its pages and its notes
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Service::plan_documents", skip_all, err(Debug))]
    async fn plan_documents(&self, plan: &PlanName) -> anyhow::Result<Vec<Document>> {
        let scope = plan_scope(plan);
        // its nodes as they stand
        let listing = self.store.list(plan).await?;
        let mut docs: Vec<Document> = listing
            .nodes
            .iter()
            .map(|stored| documents::node(&scope, stored))
            .collect();
        // each node's decisions, a partition each, read a few at a time in the nodes' order;
        // boxed, since a stream of the futures themselves can't be shown to be `Send`
        let reads: Vec<BoxFuture<'_, anyhow::Result<Vec<Document>>>> = listing
            .nodes
            .iter()
            .map(|stored| self.decision_documents(plan, &stored.spec.id).boxed())
            .collect();
        let decided: Vec<Vec<Document>> = stream::iter(reads)
            .buffered(DECISION_READS)
            .try_collect()
            .await?;
        docs.extend(decided.into_iter().flatten());
        // its own pages, but a book's table of contents
        for page in self.store.pages(plan).await?.pages {
            if is_indexed_page(&page.path) {
                docs.extend(documents::page(&scope, &page.path, &page.text));
            }
        }
        // its own notes
        for note in self.store.notes(plan).await? {
            docs.push(documents::note(&scope, &note));
        }
        Ok(docs)
    }

    /// A node's session decisions as documents
    ///
    /// # Arguments
    ///
    /// * `plan` - The node's plan
    /// * `id` - The node's id
    async fn decision_documents(&self, plan: &PlanName, id: &str) -> anyhow::Result<Vec<Document>> {
        // the node's partition of decisions, each a document
        let scope = plan_scope(plan);
        let decisions = self.store.decisions(&plan.node(id)?).await?;
        Ok(decisions
            .iter()
            .map(|decision| documents::decision(&scope, id, decision))
            .collect())
    }

    /// Brings each built index a write touched up to date, reading what it touched again
    ///
    /// The write has applied, so this never fails it: an index whose re-read fails is dropped,
    /// to be built again by the next search.
    ///
    /// # Arguments
    ///
    /// * `touched` - What the write touched
    #[instrument(name = "Service::touched", skip_all)]
    pub(super) async fn touched(&self, touched: Touched<'_>) {
        match touched {
            // a project removed takes its index with it, and its branches' code's (C206)
            Touched::ProjectGone(project) => {
                self.knowledge.drop_project(project);
                self.code_search.drop_project(project);
            }
            // a user's own notes are in every project's index
            Touched::UserNote { .. } | Touched::UserGone(_) => {
                for (project, slot) in self.knowledge.slots() {
                    self.update(&project, &slot, touched).await;
                }
            }
            // anything else is its project's alone
            Touched::Nodes { plan, .. }
            | Touched::Plan(plan)
            | Touched::PlanGone(plan)
            | Touched::Page { plan, .. }
            | Touched::Note { plan, .. } => {
                if let Some(slot) = self.knowledge.slot(&plan.project) {
                    self.update(&plan.project, &slot, touched).await;
                }
            }
            Touched::Decisions(node) => {
                if let Some(slot) = self.knowledge.slot(&node.plan.project) {
                    self.update(&node.plan.project, &slot, touched).await;
                }
            }
            Touched::ProjectPage { project, .. } | Touched::ProjectNote { project, .. } => {
                if let Some(slot) = self.knowledge.slot(project) {
                    self.update(project, &slot, touched).await;
                }
            }
        }
    }

    /// Brings one project's index up to date with a write, if it is built, dropping it if the
    /// write's re-read fails
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `slot` - Its index
    /// * `touched` - What the write touched
    async fn update(&self, project: &str, slot: &Slot, touched: Touched<'_>) {
        // under the index's lock, so a build under way finishes first, and an index not built
        // is left to its first search
        let mut held = slot.write().await;
        let Some(index) = held.as_mut() else {
            return;
        };
        if let Err(error) = self.reindex(index, touched).await {
            tracing::warn!(
                project,
                ?touched,
                error = format!("{error:#}"),
                "dropped a project's index, since a write's re-read failed; its next search \
                 builds it again"
            );
            *held = None;
            return;
        }
        // what the write put embedded, and what it took out dropped, apart from it (C178)
        drop(held);
        self.wake_embedder();
    }

    /// Reads what a write touched again and swaps its documents into an index
    ///
    /// # Arguments
    ///
    /// * `index` - The project's index
    /// * `touched` - What the write touched
    async fn reindex(&self, index: &mut Index, touched: Touched<'_>) -> anyhow::Result<()> {
        match touched {
            Touched::Nodes { plan, ids } => {
                let scope = plan_scope(plan);
                for id in ids {
                    let source = Source::Node(id.clone());
                    let decisions = Source::Decisions(id.clone());
                    match self.store.get(plan, id).await? {
                        // a node put, its decisions read too if it is new to the index
                        Some(stored) => {
                            let fresh = !index.has_source(&scope, &source);
                            let doc = documents::node(&scope, &stored);
                            index.replace_source(&scope, &source, vec![doc]);
                            if fresh {
                                let docs = self.decision_documents(plan, id).await?;
                                index.replace_source(&scope, &decisions, docs);
                            }
                        }
                        // a node removed takes its decisions with it
                        None => {
                            index.remove_source(&scope, &source);
                            index.remove_source(&scope, &decisions);
                        }
                    }
                }
            }
            Touched::Plan(plan) => {
                // the whole plan read again
                let docs = self.plan_documents(plan).await?;
                index.replace_scope(&plan_scope(plan), docs);
            }
            Touched::PlanGone(plan) => index.remove_scope(&plan_scope(plan)),
            Touched::Page { plan, path } => {
                let scope = plan_scope(plan);
                let page = self.store.page(plan, path).await?;
                index.replace_source(
                    &scope,
                    &Source::Page(path.to_string()),
                    match page {
                        Some(page) if is_indexed_page(path) => {
                            documents::page(&scope, path, &page.text)
                        }
                        _ => Vec::new(),
                    },
                );
            }
            Touched::ProjectPage { project, path } => {
                let page = self.store.project_page(project, path).await?;
                let docs = match page {
                    Some(page) if is_indexed_page(path) => {
                        documents::page(&Scope::Project, path, &page.text)
                    }
                    _ => Vec::new(),
                };
                index.replace_source(&Scope::Project, &Source::Page(path.to_string()), docs);
            }
            Touched::Note { plan, name } => {
                let scope = plan_scope(plan);
                let note = self.store.note(plan, name).await?;
                let docs = note.map(|note| documents::note(&scope, &note));
                index.replace_source(
                    &scope,
                    &Source::Note(name.to_string()),
                    docs.into_iter().collect(),
                );
            }
            Touched::ProjectNote { project, name } => {
                let note = self.store.wide_note(Wide::Project(project), name).await?;
                let docs = note.map(|note| documents::note(&Scope::Project, &note));
                index.replace_source(
                    &Scope::Project,
                    &Source::Note(name.to_string()),
                    docs.into_iter().collect(),
                );
            }
            Touched::UserNote { user, name } => {
                let scope = Scope::User(user.to_string());
                let note = self.store.wide_note(Wide::User(user), name).await?;
                let docs = note.map(|note| documents::note(&scope, &note));
                index.replace_source(
                    &scope,
                    &Source::Note(name.to_string()),
                    docs.into_iter().collect(),
                );
            }
            Touched::Decisions(node) => {
                // kept only while their node is, as a removal takes them out with it
                let scope = plan_scope(&node.plan);
                if index.has_source(&scope, &Source::Node(node.id.clone())) {
                    let docs = self.decision_documents(&node.plan, &node.id).await?;
                    index.replace_source(&scope, &Source::Decisions(node.id.clone()), docs);
                }
            }
            Touched::UserGone(user) => index.remove_scope(&Scope::User(user.to_string())),
            // a removed project's index is dropped whole, never updated
            Touched::ProjectGone(_) => {}
        }
        Ok(())
    }
}
