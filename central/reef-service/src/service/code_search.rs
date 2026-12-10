//! The service's code search (C206): each branch's newest ingested commit's items, searched by
//! their words and their meaning, apart from a project's knowledge
//!
//! - **One index per project and branch, in memory,** built on the first code search of a plan
//!   that follows the branch, from the commit's blobs read once, as the code graph reads them.
//!   Each item is a document of its own text ([`crate::index::code`]).
//! - **Moved to a new head in place.** A search finds its index behind and moves it inline, and
//!   the worker moves each at the start of its code pass, woken by an ingest of a branch whose
//!   index is built: files whose blob or module changed are read again and their documents
//!   swapped in, gone files' documents taken out, and a walker's new version reads every file.
//! - **Vectors kept by text hash,** in the vectors table under the project and `#code`, which no
//!   plan's name can be, each row linked by its hash as 16 hex digits. Items of one text share
//!   one row across commits and branches, so a commit embeds only the items it changed. A row no
//!   built index holds goes: on load, once an item embedded again no longer holds its old text,
//!   and once an item taken out leaves its text to none. A project's removal takes its rows.
//! - **Behind knowledge.** The worker's code pass runs after its knowledge pass, a few items a
//!   batch, and gives way as soon as any project's knowledge has work, so a repo's first embed
//!   never holds up a note's.
//! - **Let go once no search uses it** (C214). An index no search has used for
//!   [`CODE_INDEX_UNUSED_FOR`] is let go, though ingests still move it, so a branch no longer
//!   searched holds nothing: shoal's holds about 150 MiB. Its next search builds it again and
//!   reads its vectors back by hash, embedding only items whose rows went meanwhile, as rows no
//!   built index holds may.

use reef_api::code::CodeFile;
use reef_api::{CodeHead, NoteScope, SearchHit, SearchQuery, StoredCommit, Wanted};
use reef_model::PlanName;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::RwLock;
use tracing::{instrument, warn};

use super::Service;
use super::knowledge::BadSearch;
use super::semantic::{EMBEDDED_AT_ONCE, embed_documents, windows_of};
use super::sessions::now_ms;
use crate::backend::Backend;
use crate::index::code::{file_documents, ranked};
use crate::index::documents::Document;
use crate::index::{Index, Key, Scope, Source, Vectors};
use crate::schema::VectorRow;
use crate::semantic::{Embedder, text_hash};
use crate::store::{CODE_VECTORS as CODE_SCOPE, vector_shard};

/// One branch's code, indexed at a commit
pub(super) struct CodeIndex {
    /// The commit its items are of
    commit: String,
    /// The version of the walker that read its blobs
    version: u32,
    /// Each file it holds, by its path: its blob and the module it names
    files: HashMap<String, (String, String)>,
    /// Its items' BM25, and their vectors once read
    index: Index,
}

impl CodeIndex {
    /// Its items' BM25 and vectors, which embedding's progress reads (C207)
    pub(super) fn index(&self) -> &Index {
        &self.index
    }
}

/// How long a branch's code index is kept once no search uses it (C214)
pub const CODE_INDEX_UNUSED_FOR: Duration = Duration::from_secs(60 * 60);

/// One branch's code index: built, or not yet
pub(super) type CodeSlot = Arc<RwLock<Option<CodeIndex>>>;

/// A branch's slot as the map keeps it
struct Used {
    /// The slot
    slot: CodeSlot,
    /// When a search last used it, in milliseconds since the epoch
    at: u64,
}

/// Each project's branches' code indexes
#[derive(Default)]
pub(super) struct CodeSearch {
    /// Each branch's index, by its project and branch, held only to find or add a slot, never
    /// across a wait
    slots: Mutex<HashMap<(String, String), Used>>,
}

impl CodeSearch {
    /// Runs a closure over the map of branches' indexes
    ///
    /// # Arguments
    ///
    /// * `with` - What to do with the map
    fn with<T, F: FnOnce(&mut HashMap<(String, String), Used>) -> T>(&self, with: F) -> T {
        // a lock poisoned by a panic still holds a map whose slots are each whole
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        with(&mut slots)
    }

    /// A branch's index, if a search has made it a slot
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The branch
    pub(super) fn slot(&self, project: &str, branch: &str) -> Option<CodeSlot> {
        self.with(|slots| {
            slots
                .get(&(project.to_string(), branch.to_string()))
                .map(|used| used.slot.clone())
        })
    }

    /// A branch's index for a search, its slot made empty if it has none yet, and marked used
    /// now
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The branch
    fn slot_or_new(&self, project: &str, branch: &str) -> CodeSlot {
        let now = now_ms();
        self.with(|slots| {
            let used = slots
                .entry((project.to_string(), branch.to_string()))
                .or_insert_with(|| Used {
                    slot: CodeSlot::default(),
                    at: now,
                });
            used.at = now;
            used.slot.clone()
        })
    }

    /// Every project's branches' indexes, by project, then branch
    pub(super) fn by_project(&self) -> BTreeMap<String, Vec<(String, CodeSlot)>> {
        self.with(|slots| {
            let mut projects: BTreeMap<String, Vec<(String, CodeSlot)>> = BTreeMap::new();
            for ((project, branch), used) in slots.iter() {
                projects
                    .entry(project.clone())
                    .or_default()
                    .push((branch.clone(), used.slot.clone()));
            }
            for branches in projects.values_mut() {
                branches.sort_by(|a, b| a.0.cmp(&b.0));
            }
            projects
        })
    }

    /// A project's branches' indexes
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn of_project(&self, project: &str) -> Vec<CodeSlot> {
        self.with(|slots| {
            slots
                .iter()
                .filter(|((kept, _), _)| kept == project)
                .map(|(_, used)| used.slot.clone())
                .collect()
        })
    }

    /// Drops a branch's index, if it is still this slot
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The branch
    /// * `slot` - The slot to drop, so one made since is kept
    fn forget(&self, project: &str, branch: &str, slot: &CodeSlot) {
        self.with(|slots| {
            let key = (project.to_string(), branch.to_string());
            if slots
                .get(&key)
                .is_some_and(|kept| Arc::ptr_eq(&kept.slot, slot))
            {
                slots.remove(&key);
            }
        });
    }

    /// Lets go of each branch's index no search has used for [`CODE_INDEX_UNUSED_FOR`],
    /// answering each one's project and branch (C214)
    ///
    /// A request still holding one keeps it until it is done, and a search after builds the
    /// branch's index again.
    ///
    /// # Arguments
    ///
    /// * `now` - The time, in milliseconds since the epoch
    pub(super) fn let_go_unused(&self, now: u64) -> Vec<(String, String)> {
        let unused_for = u64::try_from(CODE_INDEX_UNUSED_FOR.as_millis()).unwrap_or(u64::MAX);
        self.with(|slots| {
            // each used too long ago taken out of the map, which held its index's last owner
            let unused: Vec<(String, String)> = slots
                .iter()
                .filter(|(_, used)| now.saturating_sub(used.at) > unused_for)
                .map(|(key, _)| key.clone())
                .collect();
            for key in &unused {
                slots.remove(key);
            }
            unused
        })
    }

    /// Drops every branch's index of a project, as its removal does
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub(super) fn drop_project(&self, project: &str) {
        self.with(|slots| slots.retain(|(kept, _), _| kept != project));
    }
}

/// A text's hash as its kept row's link: 16 hex digits
///
/// # Arguments
///
/// * `hash` - The text's hash
fn hash_link(hash: u64) -> String {
    format!("{hash:016x}")
}

/// Whether the worker's code pass ran out of items to embed, or gave way to knowledge
enum Pass {
    /// Every item queued was judged, with how many the model embedded
    Done(usize),
    /// It gave way to knowledge with work, with how many the model embedded first
    GaveWay(usize),
}

/// One item to embed, as the worker took it from its index
struct Judged {
    /// Its scope and link
    key: Key,
    /// The hash of its text by the model
    hash: u64,
    /// Its document as it was when judged
    doc: Document,
}

/// Each file's documents, as a commit's blobs make them
///
/// # Arguments
///
/// * `files` - The files, each with its blob, if kept
fn documents_of(
    files: Vec<(CodeFile, Option<reef_api::CodeBlob>)>,
) -> Vec<(String, Vec<Document>)> {
    files
        .into_iter()
        .map(|(file, blob)| {
            // a file kept unread, or whose blob isn't kept, holds no item
            let docs = match blob {
                Some(blob) if blob.unread.is_none() => match &blob.text {
                    Some(text) => file_documents(&file.path, &file.module, text, &blob.items),
                    None => Vec::new(),
                },
                _ => Vec::new(),
            };
            (file.path, docs)
        })
        .collect()
}

impl<B: Backend> Service<B> {
    /// The branch a code search reads: the one a plan follows, or with no plan the project's own,
    /// or `None` where a local project's working tree is on a detached HEAD
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan searched, within the project, or `None` for the project's own branch
    #[instrument(name = "Service::code_branch", skip_all, err(Debug))]
    async fn code_branch(
        &self,
        project: &str,
        plan: Option<&str>,
    ) -> anyhow::Result<Option<String>> {
        // refused if the project isn't registered, or its plan isn't listed
        let registered = self.project_named(project).await?;
        if let Some(plan) = plan {
            let plan = PlanName::new(project, plan)?;
            self.listed(&plan).await?;
            // the branch its row names, else its project's own
            if let Some(branch) = self.store.plan_branch(&plan).await? {
                return Ok(Some(branch));
            }
        }
        self.own_branch(&registered).await
    }

    /// The best items of a branch's newest ingested commit for a search, best first, each with
    /// its snippet, ranked by BM25 fused with their vectors once embedded (C206)
    ///
    /// A plan's search reads the branch the plan follows, and with no plan the project's own.
    /// Each hit is given the plan searched, so no list marks where it is kept.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan searched, within the project, or `None` for the project's own branch
    /// * `query` - The search's words
    /// * `wanted` - Its filters and limit, read and checked
    #[instrument(name = "Service::search_code", skip_all, err(Debug))]
    pub(super) async fn search_code(
        &self,
        project: &str,
        plan: Option<&str>,
        query: &SearchQuery,
        wanted: &Wanted,
    ) -> anyhow::Result<Vec<SearchHit>> {
        // the branch read, and its newest ingested commit
        let branch = self.code_branch(project, plan).await?.ok_or_else(|| {
            BadSearch(
                "the plan follows no branch, as its project's working tree is on a detached \
                 HEAD: name one with `reef plan branch` to search its code"
                    .to_string(),
            )
        })?;
        let head = self
            .store
            .code_head(project, &branch)
            .await?
            .ok_or_else(|| {
                BadSearch(format!(
                    "no code is ingested on branch `{branch}`: `reef code ingest` in a checkout of \
                 it sends it"
                ))
            })?;
        let mut hits = self
            .code_hits(project, &head, &query.q, wanted.limit)
            .await?;
        // each the plan's, so nothing marks where it is kept
        for hit in &mut hits {
            hit.scope = NoteScope::Plan;
            hit.plan = plan.map(str::to_string);
        }
        Ok(hits)
    }

    /// The best items of a branch's head for some words, best first, each with its snippet,
    /// building or moving the branch's index first
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `head` - The branch's newest ingested commit
    /// * `q` - The words searched for
    /// * `limit` - How many hits to return at most
    #[instrument(name = "Service::code_hits", skip_all, err(Debug))]
    pub(super) async fn code_hits(
        &self,
        project: &str,
        head: &CodeHead,
        q: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<SearchHit>> {
        // the branch's index at its head, and the query's vector once it has vectors
        let slot = self.code_slot(project, head).await?;
        let vector = self.code_query_vector(&slot, q).await;
        let held = slot.read().await;
        Ok(held.as_ref().map_or_else(Vec::new, |code| {
            ranked(&code.index, q, vector.as_deref(), limit)
        }))
    }

    /// A branch's index, built at its head if it isn't, or moved to its head if it is behind,
    /// then the worker woken to embed what changed
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `head` - The branch's newest ingested commit
    async fn code_slot(&self, project: &str, head: &CodeHead) -> anyhow::Result<CodeSlot> {
        let slot = self.code_search.slot_or_new(project, &head.branch);
        let sha = &head.commit.commit.sha;
        // read at once if it is at the head
        if slot
            .read()
            .await
            .as_ref()
            .is_some_and(|code| &code.commit == sha)
        {
            return Ok(slot);
        }
        // else built or moved by the first search to hold its lock, which every other waits for
        let mut held = slot.write().await;
        match held.as_mut() {
            Some(code) if &code.commit == sha => return Ok(slot.clone()),
            Some(code) => {
                // a move that fails leaves the slot empty, to be built again
                if let Err(error) = self.move_code(project, code, &head.commit).await {
                    *held = None;
                    return Err(error);
                }
            }
            None => match self.build_code(project, &head.commit).await {
                Ok(code) => *held = Some(code),
                // a branch whose code can't be read keeps no slot
                Err(error) => {
                    drop(held);
                    self.code_search.forget(project, &head.branch, &slot);
                    return Err(error);
                }
            },
        }
        drop(held);
        // what it put embedded, and what it took out dropped, apart from the search
        self.wake_embedder();
        Ok(slot)
    }

    /// Reads some files' blobs of a project's code, each shard once, and makes each file's
    /// documents off the async threads
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `version` - The walker's version the blobs were read at
    /// * `files` - The files
    async fn code_documents(
        &self,
        project: &str,
        version: u32,
        files: Vec<CodeFile>,
    ) -> anyhow::Result<Vec<(String, Vec<Document>)>> {
        // each blob once
        let ids: Vec<String> = files
            .iter()
            .map(|file| file.blob.clone())
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        let mut blobs: HashMap<String, reef_api::CodeBlob> = self
            .store
            .code_blobs(project, &ids, version)
            .await?
            .into_iter()
            .map(|blob| (blob.id.clone(), blob))
            .collect();
        // each file with its blob, a blob two files share given to both
        let paired: Vec<(CodeFile, Option<reef_api::CodeBlob>)> = files
            .into_iter()
            .map(|file| {
                let blob = blobs.get(&file.blob).cloned();
                (file, blob)
            })
            .collect();
        blobs.clear();
        Ok(tokio::task::spawn_blocking(move || documents_of(paired)).await?)
    }

    /// Builds a branch's index of a commit's items
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `commit` - The commit
    #[instrument(name = "Service::build_code", skip_all, err(Debug))]
    async fn build_code(&self, project: &str, commit: &StoredCommit) -> anyhow::Result<CodeIndex> {
        // every file's documents, indexed off the async threads
        let files = commit.commit.files.clone();
        let made = self
            .code_documents(project, commit.commit.version, files)
            .await?;
        let docs: Vec<Document> = made.into_iter().flat_map(|(_, docs)| docs).collect();
        let index = tokio::task::spawn_blocking(move || Index::build_code(docs)).await?;
        tracing::info!(
            project,
            commit = %commit.commit.sha,
            items = index.bm25().len(),
            "built a branch's code index"
        );
        Ok(CodeIndex {
            commit: commit.commit.sha.clone(),
            version: commit.commit.version,
            files: files_of(commit),
            index,
        })
    }

    /// Moves a branch's index to another commit in place: each file whose blob or module
    /// changed read again, each gone taken out, and every file read again for a walker's new
    /// version
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `code` - The branch's index
    /// * `commit` - The commit to move it to
    #[instrument(name = "Service::move_code", skip_all, err(Debug))]
    async fn move_code(
        &self,
        project: &str,
        code: &mut CodeIndex,
        commit: &StoredCommit,
    ) -> anyhow::Result<()> {
        let files = files_of(commit);
        let whole = commit.commit.version != code.version;
        // the files to read again, and those gone
        let changed: Vec<CodeFile> = commit
            .commit
            .files
            .iter()
            .filter(|file| {
                whole
                    || code.files.get(&file.path) != Some(&(file.blob.clone(), file.module.clone()))
            })
            .cloned()
            .collect();
        let gone: Vec<String> = code
            .files
            .keys()
            .filter(|path| !files.contains_key(*path))
            .cloned()
            .collect();
        let read = changed.len();
        let made = self
            .code_documents(project, commit.commit.version, changed)
            .await?;
        // swapped in, so each item kept keeps its vectors until it is judged again
        if whole {
            let docs = made.into_iter().flat_map(|(_, docs)| docs).collect();
            code.index.replace_scope(&Scope::Project, docs);
        } else {
            for (path, docs) in made {
                code.index
                    .replace_source(&Scope::Project, &Source::Code(path), docs);
            }
            for path in &gone {
                code.index
                    .remove_source(&Scope::Project, &Source::Code(path.clone()));
            }
        }
        tracing::info!(
            project,
            from = %code.commit,
            to = %commit.commit.sha,
            read,
            gone = gone.len(),
            "moved a branch's code index"
        );
        code.commit = commit.commit.sha.clone();
        code.version = commit.commit.version;
        code.files = files;
        Ok(())
    }

    /// A query's vector for a branch's code search, if the model is loaded and the branch's
    /// index holds vectors to rank by, or `None` to rank by BM25 alone
    ///
    /// # Arguments
    ///
    /// * `slot` - The branch's index
    /// * `q` - The query's words
    async fn code_query_vector(&self, slot: &CodeSlot, q: &str) -> Option<Vec<f32>> {
        // only an index holding vectors already ranks by them
        let embedder = self.embedder()?;
        let ready = slot.read().await.as_ref().is_some_and(|code| {
            code.index
                .vectors()
                .is_some_and(|vectors| !vectors.is_empty() && vectors.dims() == embedder.dims())
        });
        if !ready {
            return None;
        }
        self.embed_query(embedder, q).await
    }

    /// Wakes the worker if a branch's index is built, as an ingest that made a commit the
    /// branch's newest does, so the worker moves it and embeds what changed
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The branch
    pub(super) fn code_moved(&self, project: &str, branch: &str) {
        if self.code_search.slot(project, branch).is_some() {
            self.wake_embedder();
        }
    }

    /// Brings every built branch's index to its head and its vectors in step with its items,
    /// project by project, giving way as soon as any project's knowledge has work, answering
    /// how many items the model embedded (C206)
    ///
    /// A project whose pass fails is left for the next pass.
    ///
    /// # Arguments
    ///
    /// * `embedder` - The model
    #[instrument(name = "Service::embed_code", skip_all, err(Debug))]
    pub(super) async fn embed_code(&self, embedder: &Arc<dyn Embedder>) -> anyhow::Result<usize> {
        let mut embedded = 0;
        let mut failed = None;
        for (project, branches) in self.code_search.by_project() {
            match self.embed_project_code(&project, &branches, embedder).await {
                Ok(Pass::Done(count)) => embedded += count,
                // knowledge's write woke the worker, which runs again at once
                Ok(Pass::GaveWay(count)) => return Ok(embedded + count),
                Err(error) => {
                    warn!(
                        project,
                        error = format!("{error:#}"),
                        "a project's code embedding failed"
                    );
                    failed = Some(error);
                }
            }
        }
        match failed {
            Some(error) => Err(error),
            None => Ok(embedded),
        }
    }

    /// Brings one project's branches' indexes to their heads and their vectors in step
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branches` - Its branches' indexes
    /// * `embedder` - The model
    #[instrument(name = "Service::embed_project_code", skip_all, fields(project = %project), err(Debug))]
    async fn embed_project_code(
        &self,
        project: &str,
        branches: &[(String, CodeSlot)],
        embedder: &Arc<dyn Embedder>,
    ) -> anyhow::Result<Pass> {
        // each built index moved to its branch's head
        for (branch, slot) in branches {
            self.code_to_head(project, branch, slot).await?;
        }
        // the project's kept rows read into each index that hasn't read them
        self.load_code_vectors(project, branches, embedder).await?;
        // then what changed, index by index
        let mut embedded = 0;
        for (branch, slot) in branches {
            match self.embed_branch(project, branch, slot, embedder).await? {
                Pass::Done(count) => embedded += count,
                Pass::GaveWay(count) => return Ok(Pass::GaveWay(embedded + count)),
            }
        }
        Ok(Pass::Done(embedded))
    }

    /// Moves a built branch's index to its branch's newest ingested commit if it is behind,
    /// leaving it empty if the move fails, to be built again by its next search
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The branch
    /// * `slot` - Its index
    async fn code_to_head(
        &self,
        project: &str,
        branch: &str,
        slot: &CodeSlot,
    ) -> anyhow::Result<()> {
        // a slot not built, or already at its head, is left as it is
        let built = slot.read().await.as_ref().map(|code| code.commit.clone());
        let Some(at) = built else {
            return Ok(());
        };
        let Some(head) = self.store.code_head(project, branch).await? else {
            return Ok(());
        };
        if head.commit.commit.sha == at {
            return Ok(());
        }
        let mut held = slot.write().await;
        let Some(code) = held.as_mut() else {
            return Ok(());
        };
        if code.commit == head.commit.commit.sha {
            return Ok(());
        }
        if let Err(error) = self.move_code(project, code, &head.commit).await {
            *held = None;
            return Err(error);
        }
        Ok(())
    }

    /// Reads a project's kept code rows into each of its built indexes that hasn't read them:
    /// each item whose text a row of the model was embedded from takes its vectors, and every
    /// row no index holds then goes
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branches` - Its branches' indexes
    /// * `embedder` - The model
    #[instrument(name = "Service::load_code_vectors", skip_all, err(Debug))]
    async fn load_code_vectors(
        &self,
        project: &str,
        branches: &[(String, CodeSlot)],
        embedder: &Arc<dyn Embedder>,
    ) -> anyhow::Result<()> {
        // only where a built index hasn't read them
        let mut unread = Vec::new();
        for (_, slot) in branches {
            if slot
                .read()
                .await
                .as_ref()
                .is_some_and(|code| !code.index.is_loaded())
            {
                unread.push(slot);
            }
        }
        if unread.is_empty() {
            return Ok(());
        }
        // every row of the project's code, by its text's hash, of this model alone
        let model = embedder.model().to_string();
        let rows = self.store.vectors(project, CODE_SCOPE).await?;
        let by_hash: HashMap<u64, &VectorRow> = rows
            .iter()
            .filter(|row| row.model == model && row.link == hash_link(row.hash))
            .map(|row| (row.hash, row))
            .collect();
        for slot in unread {
            let mut held = slot.write().await;
            let Some(code) = held.as_mut() else {
                continue;
            };
            if code.index.is_loaded() {
                continue;
            }
            // each item whose text a row holds takes its vectors, and the rest stay queued
            let mut vectors = Vectors::new(embedder.dims());
            for doc in code.index.bm25().documents() {
                let hash = text_hash(&model, doc);
                if let Some(row) = by_hash.get(&hash) {
                    vectors.insert((doc.scope.clone(), doc.link.clone()), hash, &row.vectors);
                }
            }
            tracing::info!(
                project,
                commit = %code.commit,
                kept = vectors.len(),
                items = code.index.bm25().len(),
                "read a branch's kept code vectors"
            );
            code.index.load(vectors, Vec::new(), Vec::new());
        }
        // every row no built index holds goes, another model's among them
        let kept: Vec<u64> = rows.iter().map(|row| row.hash).collect();
        let others: Vec<String> = rows
            .iter()
            .filter(|row| row.model != model)
            .map(|row| row.link.clone())
            .collect();
        self.drop_unheld(project, kept, others).await
    }

    /// Embeds what changed in one branch's index, a batch at a time, giving way before a batch
    /// once any project's knowledge has work, then drops the rows of the texts its items no
    /// longer hold that no index does
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The branch
    /// * `slot` - The branch's index
    /// * `embedder` - The model
    async fn embed_branch(
        &self,
        project: &str,
        branch: &str,
        slot: &CodeSlot,
        embedder: &Arc<dyn Embedder>,
    ) -> anyhow::Result<Pass> {
        let mut embedded = 0;
        let mut replaced = Vec::new();
        let pass = loop {
            // knowledge first: its write woke the worker, which comes back to code after it
            if self.knowledge_has_work().await {
                break Pass::GaveWay(embedded);
            }
            let keys = match slot.write().await.as_mut() {
                Some(code) if code.index.is_loaded() => code.index.take_pending(EMBEDDED_AT_ONCE),
                _ => Vec::new(),
            };
            if keys.is_empty() {
                break Pass::Done(embedded);
            }
            // what was taken waits until it is embedded, kept or queued again (C207)
            let _flight = self.semantic.progress.in_flight(
                project,
                reef_api::embedding::Source::Code,
                branch,
                &keys,
            );
            match self.embed_code_keys(project, slot, embedder, &keys).await {
                Ok((count, old)) => {
                    embedded += count;
                    replaced.extend(old);
                }
                // what was taken is queued again for the next pass
                Err(error) => {
                    if let Some(code) = slot.write().await.as_mut() {
                        code.index.requeue(keys);
                    }
                    return Err(error);
                }
            }
        };
        // the texts its items replaced, and once every item is judged those its items taken out
        // lent, whose rows go once no index holds them
        if matches!(pass, Pass::Done(_))
            && let Some(code) = slot.write().await.as_mut()
        {
            replaced.extend(code.index.take_lent());
        }
        self.drop_unheld(project, replaced, Vec::new()).await?;
        Ok(pass)
    }

    /// Whether any project's knowledge has work, which code gives way to
    async fn knowledge_has_work(&self) -> bool {
        for (_, slot) in self.knowledge.slots() {
            if slot.read().await.as_ref().is_some_and(Index::has_work) {
                return true;
            }
        }
        false
    }

    /// Embeds the items of some queued keys whose text changed, keeps their rows and swaps
    /// their vectors in, answering how many the model embedded and the hashes of the texts their
    /// vectors replaced
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `slot` - The branch's index
    /// * `embedder` - The model
    /// * `keys` - The queued items' keys
    async fn embed_code_keys(
        &self,
        project: &str,
        slot: &CodeSlot,
        embedder: &Arc<dyn Embedder>,
        keys: &[Key],
    ) -> anyhow::Result<(usize, Vec<u64>)> {
        let model = embedder.model().to_string();
        // judged under the lock: what is gone or unchanged is passed over, and an item of a text
        // the index holds takes its vectors
        let mut done: Vec<(Key, u64, Vec<f32>)> = Vec::new();
        let mut judged: Vec<Judged> = Vec::new();
        {
            let held = slot.read().await;
            let Some(code) = held.as_ref() else {
                return Ok((0, Vec::new()));
            };
            for key in keys {
                let Some(doc) = code.index.bm25().document(&key.0, &key.1) else {
                    continue;
                };
                let hash = text_hash(&model, doc);
                let kept = code
                    .index
                    .vectors()
                    .and_then(|vectors| vectors.hash_of(key));
                if kept == Some(hash) {
                    continue;
                }
                match code.index.of_hash(hash) {
                    Some(vectors) => done.push((key.clone(), hash, vectors.to_vec())),
                    None => judged.push(Judged {
                        key: key.clone(),
                        hash,
                        doc: doc.clone(),
                    }),
                }
            }
        }
        // an item of a text another branch's index holds takes that one's vectors
        let mut fresh = Vec::new();
        for item in judged {
            match self.code_vectors_of(project, slot, item.hash).await {
                Some(vectors) => done.push((item.key, item.hash, vectors)),
                None => fresh.push(item),
            }
        }
        // the rest embedded off the async threads, every window of them at once
        let docs: Vec<Document> = fresh.iter().map(|item| item.doc.clone()).collect();
        let model_ref = embedder.clone();
        let started = std::time::Instant::now();
        let vectors =
            tokio::task::spawn_blocking(move || embed_documents(&*model_ref, &docs)).await??;
        // tallied by its windows and its time, if the model embedded any (C207)
        if !fresh.is_empty() {
            self.semantic.progress.embedded(
                project,
                reef_api::embedding::Source::Code,
                windows_of(&vectors, embedder.dims()),
                started.elapsed(),
                now_ms(),
            );
        }
        let embedded = fresh.len();
        done.extend(
            fresh
                .into_iter()
                .zip(vectors)
                .map(|(item, vectors)| (item.key, item.hash, vectors)),
        );
        // kept by hash, then swapped in where the item still holds the text
        self.keep_code_rows(project, &model, &done).await?;
        let replaced = swap_code(slot, &model, done).await;
        Ok((embedded, replaced))
    }

    /// The vectors of a text of this hash that another of a project's branches' indexes holds
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `slot` - The index asking, which isn't read again
    /// * `hash` - The text's hash
    async fn code_vectors_of(&self, project: &str, slot: &CodeSlot, hash: u64) -> Option<Vec<f32>> {
        for other in self.code_search.of_project(project) {
            if Arc::ptr_eq(&other, slot) {
                continue;
            }
            let held = other.read().await;
            if let Some(vectors) = held.as_ref().and_then(|code| code.index.of_hash(hash)) {
                return Some(vectors.to_vec());
            }
        }
        None
    }

    /// Keeps items' vectors in the store by their texts' hashes, a text once
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `model` - The model's name and revision
    /// * `made` - Each item's key, text hash and vectors
    async fn keep_code_rows(
        &self,
        project: &str,
        model: &str,
        made: &[(Key, u64, Vec<f32>)],
    ) -> anyhow::Result<()> {
        let mut seen = HashSet::new();
        let rows: Vec<VectorRow> = made
            .iter()
            .filter(|(_, hash, _)| seen.insert(*hash))
            .map(|(_, hash, vectors)| {
                let link = hash_link(*hash);
                VectorRow {
                    project: project.to_string(),
                    scope: CODE_SCOPE.to_string(),
                    shard: vector_shard(&link),
                    link,
                    model: model.to_string(),
                    hash: *hash,
                    vectors: vectors.clone(),
                }
            })
            .collect();
        if rows.is_empty() {
            return Ok(());
        }
        self.store.keep_vectors(rows).await
    }

    /// Drops the kept rows of texts no built index of a project holds, beside some rows to go
    /// whatever, such as another model's; a project with an index that hasn't read its rows
    /// can't be judged, so only those rows go then
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `hashes` - The texts whose rows go if nothing holds them
    /// * `whatever` - The links of rows that go whatever
    async fn drop_unheld(
        &self,
        project: &str,
        hashes: Vec<u64>,
        whatever: Vec<String>,
    ) -> anyhow::Result<()> {
        let mut links: BTreeSet<String> = whatever.into_iter().collect();
        if !hashes.is_empty()
            && let Some(held) = self.code_held(project).await
        {
            links.extend(
                hashes
                    .into_iter()
                    .filter(|hash| !held.contains(hash))
                    .map(hash_link),
            );
        }
        if links.is_empty() {
            return Ok(());
        }
        let keys = links
            .into_iter()
            .map(|link| (project.to_string(), CODE_SCOPE.to_string(), link))
            .collect();
        self.store.drop_vectors(keys).await
    }

    /// The hashes of every text a project's built indexes hold vectors of, or lent since the
    /// worker last looked, or `None` while one of them hasn't read its kept rows
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn code_held(&self, project: &str) -> Option<HashSet<u64>> {
        let mut held = HashSet::new();
        for slot in self.code_search.of_project(project) {
            let read = slot.read().await;
            let Some(code) = read.as_ref() else {
                continue;
            };
            if !code.index.is_loaded() {
                return None;
            }
            held.extend(code.index.held_hashes());
        }
        Some(held)
    }
}

/// Each file of a commit, by its path: its blob and the module it names
///
/// # Arguments
///
/// * `commit` - The commit
fn files_of(commit: &StoredCommit) -> HashMap<String, (String, String)> {
    commit
        .commit
        .files
        .iter()
        .map(|file| (file.path.clone(), (file.blob.clone(), file.module.clone())))
        .collect()
}

/// Swaps items' vectors into a branch's index, each only if its item still holds the text they
/// were cut from, answering the hashes of the texts the vectors they replaced were of
///
/// # Arguments
///
/// * `slot` - The branch's index
/// * `model` - The model's name and revision
/// * `done` - Each item's key, text hash and vectors
async fn swap_code(slot: &CodeSlot, model: &str, done: Vec<(Key, u64, Vec<f32>)>) -> Vec<u64> {
    let mut replaced = Vec::new();
    if done.is_empty() {
        return replaced;
    }
    let mut held = slot.write().await;
    let Some(code) = held.as_mut() else {
        return replaced;
    };
    for (key, hash, vectors) in done {
        // an item written meanwhile is queued to be embedded again
        let current = code
            .index
            .bm25()
            .document(&key.0, &key.1)
            .map(|doc| text_hash(model, doc));
        if current != Some(hash) {
            continue;
        }
        if let Some(kept) = code.index.vectors_mut() {
            if let Some(old) = kept.hash_of(&key)
                && old != hash
            {
                replaced.push(old);
            }
            kept.insert(key, hash, &vectors);
        }
    }
    replaced
}
