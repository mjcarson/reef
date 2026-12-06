//! The service's search by meaning: its model, and the worker that keeps each project's vectors
//! in step with its documents (C178)
//!
//! - **The model is loaded in the background,** from shoal, where the first service to need it
//!   kept its files ([`Weights::load`]), so a server answers by BM25 alone while it loads, and
//!   one that can't load it tries again every ten minutes.
//! - **Each project's vectors are read from the store first,** once its index is built: every
//!   kept row whose model and text hash match its live document is taken as it is, so a restart
//!   embeds only the documents changed since, and every row with no live document is dropped.
//! - **Then whatever changed is embedded,** a few documents at a time, apart from the writes that
//!   queued them, so a write never waits on the model. A document whose text another holds lends
//!   that one's vectors, and one whose kept row already matches, such as a user's note another
//!   project's index embedded, takes the row's. A document written again while it was embedded is
//!   embedded again, never swapped in stale.
//! - **A search embeds its query only once its project has vectors,** and answers by BM25 alone
//!   if the query can't be embedded.
//! - **The queues are sampled beside the worker** every few seconds once the model is loaded,
//!   each batch the worker embeds tallied and each key it takes held as waiting until it is done
//!   (C207, [`embedding`](super::embedding)).

use reef_api::embedding::Source as Queued;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tracing::{instrument, warn};

use super::Service;
use super::embedding::Progress;
use super::knowledge::Slot;
use super::sessions::now_ms;
use crate::backend::Backend;
use crate::conf::SearchSettings;
use crate::index::documents::Document;
use crate::index::{Key, Scope, Vectors};
use crate::schema::VectorRow;
use crate::semantic::model::Bge;
use crate::semantic::weights::{Taken, Weights};
use crate::semantic::{Embedder, text_hash};
use crate::store::vector_shard;

/// How long a service that couldn't load the model waits to try again
const MODEL_RETRY: Duration = Duration::from_secs(10 * 60);

/// How long the worker waits to try again after a pass failed partway
const PASS_RETRY: Duration = Duration::from_secs(60);

/// How many queued documents the worker judges at once, under one lock
const JUDGED_AT_ONCE: usize = 256;

/// How many documents the worker embeds at once, then keeps and swaps in, as a code pass embeds
/// items too (C206)
pub(super) const EMBEDDED_AT_ONCE: usize = 16;

/// The model, once loaded, and the bell that wakes the worker
#[derive(Default)]
pub(super) struct Semantic {
    /// The model documents and queries are embedded by, or `None` before it is loaded
    embedder: RwLock<Option<Arc<dyn Embedder>>>,
    /// Rung by each index built or brought up to date, so the worker looks again
    wake: Notify,
    /// What waits on each queue and what the worker embedded, sampled every few seconds (C207)
    pub(super) progress: Progress,
}

/// Where a scope's documents' vectors are kept: the project and the scope's partition name
///
/// # Arguments
///
/// * `project` - The project whose index holds the document
/// * `scope` - The document's scope
fn home(project: &str, scope: &Scope) -> (String, String) {
    match scope {
        // a plan's own under its project and plan, the project's under its project
        Scope::Plan(plan) => (project.to_string(), plan.clone()),
        Scope::Project => (project.to_string(), String::new()),
        // a user's own under the user alone, since every project's index holds them
        Scope::User(user) => (String::new(), user.clone()),
    }
}

/// One document to embed, as the worker took it from the index
struct Judged {
    /// Its scope and link
    key: Key,
    /// The hash of its text by the model
    hash: u64,
    /// The document as it was when judged
    doc: Document,
}

impl<B: Backend> Service<B> {
    /// Sets the model documents and queries are embedded by, and wakes the worker to embed what
    /// waits, as the worker does once it loads the model and a test does with a toy
    ///
    /// # Arguments
    ///
    /// * `embedder` - The model
    pub fn set_embedder(&self, embedder: Arc<dyn Embedder>) {
        // a lock poisoned by a panic still holds a whole model or none
        *self
            .semantic
            .embedder
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(embedder);
        self.semantic.wake.notify_one();
    }

    /// The model documents and queries are embedded by, if it is loaded
    pub fn embedder(&self) -> Option<Arc<dyn Embedder>> {
        self.semantic
            .embedder
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Wakes the worker, since an index was built or a write queued documents to embed
    pub(super) fn wake_embedder(&self) {
        self.semantic.wake.notify_one();
    }

    /// Loads the model and keeps every project's vectors in step with its documents, never
    /// returning, as a server runs it beside what it serves
    ///
    /// With search by meaning turned off it waits forever and loads nothing.
    ///
    /// # Arguments
    ///
    /// * `settings` - Whether a search finds by meaning, and where the model's files come from
    /// * `say` - Where to say what it did with the model, or why it couldn't
    #[instrument(name = "Service::search_by_meaning", skip_all)]
    pub async fn search_by_meaning<S: Fn(String) + Send + Sync>(
        &self,
        settings: &SearchSettings,
        say: S,
    ) {
        // nothing to load or embed with search by meaning turned off
        if !settings.semantic {
            return std::future::pending().await;
        }
        // the model, from shoal or fetched once, tried again until it loads
        self.loading_model();
        let model = loop {
            match self.load_model(settings).await {
                Ok((model, taken)) => {
                    say(match taken {
                        Taken::Kept => {
                            "search by meaning: read bge-small-en-v1.5 from shoal".to_string()
                        }
                        Taken::Imported => format!(
                            "search by meaning: imported bge-small-en-v1.5 from {} and kept it \
                             in shoal",
                            settings
                                .model
                                .as_deref()
                                .unwrap_or(std::path::Path::new("?"))
                                .display()
                        ),
                        Taken::Fetched => "search by meaning: fetched bge-small-en-v1.5 from \
                                           Hugging Face and kept it in shoal"
                            .to_string(),
                    });
                    break model;
                }
                Err(error) => {
                    say(format!(
                        "search by meaning: can't load bge-small-en-v1.5, so searches rank by \
                         BM25 alone; trying again in ten minutes: {error:#}"
                    ));
                    tokio::time::sleep(MODEL_RETRY).await;
                }
            }
        };
        self.set_embedder(model);
        // then each project's documents, whenever an index is built or written, its queues
        // sampled beside it
        let worker = async {
            loop {
                match self.embed_pending().await {
                    Ok(embedded) => {
                        if embedded >= EMBEDDED_AT_ONCE {
                            say(format!("search by meaning: embedded {embedded} documents"));
                        }
                        self.semantic.wake.notified().await;
                    }
                    Err(error) => {
                        say(format!(
                            "search by meaning: embedding failed partway, trying again in a \
                             minute: {error:#}"
                        ));
                        tokio::time::sleep(PASS_RETRY).await;
                    }
                }
            }
        };
        self.sampled(worker).await;
    }

    /// Reads the model's files from shoal, or fetches them once, and loads the model
    ///
    /// # Arguments
    ///
    /// * `settings` - Where the model's files come from
    #[instrument(name = "Service::load_model", skip_all, err(Debug))]
    async fn load_model(
        &self,
        settings: &SearchSettings,
    ) -> anyhow::Result<(Arc<dyn Embedder>, Taken)> {
        // its files, checked, then the model built from them off the async threads
        let (weights, taken) = Weights::load(&self.store, settings.model.as_deref()).await?;
        let model = tokio::task::spawn_blocking(move || Bge::load(weights)).await??;
        Ok((Arc::new(model), taken))
    }

    /// Brings every built project's vectors in step with its documents: reading the kept ones
    /// first, then embedding what changed and dropping what went, then each built branch's code
    /// the same, answering how many documents and items the model embedded
    ///
    /// A server's worker runs it each time it is woken; a test runs it to see what a pass does.
    /// With no model loaded it does nothing. A project whose pass fails is left for the next.
    /// Code waits behind knowledge (C206): its pass runs once knowledge's is done, and gives way
    /// as soon as a write gives knowledge work again, whose wake runs the worker again at once.
    #[instrument(name = "Service::embed_pending", skip_all, err(Debug))]
    pub async fn embed_pending(&self) -> anyhow::Result<usize> {
        let Some(embedder) = self.embedder() else {
            return Ok(0);
        };
        let mut embedded = 0;
        let mut failed = None;
        for (project, slot) in self.knowledge.slots() {
            match self.embed_project(&project, &slot, &embedder).await {
                Ok(count) => embedded += count,
                Err(error) => {
                    warn!(
                        project,
                        error = format!("{error:#}"),
                        "a project's embedding failed"
                    );
                    failed = Some(error);
                }
            }
        }
        if let Some(error) = failed {
            return Err(error);
        }
        // then code, behind knowledge (C206)
        Ok(embedded + self.embed_code(&embedder).await?)
    }

    /// Brings one project's vectors in step with its documents, answering how many documents
    /// the model embedded
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `slot` - Its index
    /// * `embedder` - The model
    #[instrument(name = "Service::embed_project", skip_all, fields(project = %project), err(Debug))]
    async fn embed_project(
        &self,
        project: &str,
        slot: &Slot,
        embedder: &Arc<dyn Embedder>,
    ) -> anyhow::Result<usize> {
        // an index not built is left to its first search
        let loaded = match slot.read().await.as_ref() {
            Some(index) if !index.has_work() => return Ok(0),
            Some(index) => index.is_loaded(),
            None => return Ok(0),
        };
        if !loaded {
            self.load_vectors(project, slot, embedder).await?;
        }
        // what changed, a batch at a time, until nothing is queued
        let mut embedded = 0;
        loop {
            let keys = match slot.write().await.as_mut() {
                Some(index) => index.take_pending(JUDGED_AT_ONCE),
                None => return Ok(embedded),
            };
            if keys.is_empty() {
                break;
            }
            // what was taken waits until it is embedded, kept or queued again
            let _flight = self
                .semantic
                .progress
                .in_flight(project, Queued::Documents, "", &keys);
            match self.embed_keys(project, slot, embedder, &keys).await {
                Ok(count) => embedded += count,
                // what was taken is queued again for the next pass
                Err(error) => {
                    if let Some(index) = slot.write().await.as_mut() {
                        index.requeue(keys);
                    }
                    return Err(error);
                }
            }
        }
        // then the kept rows of what went, unless it came back meanwhile
        let gone = match slot.write().await.as_mut() {
            Some(index) => {
                let gone = index.take_gone();
                gone.into_iter()
                    .filter(|(scope, link)| index.bm25().document(scope, link).is_none())
                    .collect::<Vec<Key>>()
            }
            None => Vec::new(),
        };
        if !gone.is_empty() {
            let keys = gone
                .into_iter()
                .map(|(scope, link)| {
                    let (project, partition) = home(project, &scope);
                    (project, partition, link)
                })
                .collect();
            self.store.drop_vectors(keys).await?;
        }
        Ok(embedded)
    }

    /// Reads a project's kept vectors into its index: each row whose model and text hash match
    /// its live document is taken, and each with no live document is queued to be dropped
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `slot` - Its index
    /// * `embedder` - The model
    #[instrument(name = "Service::load_vectors", skip_all, err(Debug))]
    async fn load_vectors(
        &self,
        project: &str,
        slot: &Slot,
        embedder: &Arc<dyn Embedder>,
    ) -> anyhow::Result<()> {
        // every scope the index holds: each plan's, the project's and every user's
        let mut scopes = Vec::new();
        for plan in self.store.plans(project).await? {
            scopes.push(Scope::Plan(plan.name.plan.clone()));
        }
        scopes.push(Scope::Project);
        for stored in self.store.users().await? {
            scopes.push(Scope::User(stored.user.name.clone()));
        }
        let mut rows: Vec<(Scope, VectorRow)> = Vec::new();
        for scope in scopes {
            let (owner, partition) = home(project, &scope);
            for row in self.store.vectors(&owner, &partition).await? {
                rows.push((scope.clone(), row));
            }
        }
        // each row judged against its live document under the index's lock
        let model = embedder.model();
        let mut held = slot.write().await;
        let Some(index) = held.as_mut() else {
            return Ok(());
        };
        let mut vectors = Vectors::new(embedder.dims());
        let mut orphans = Vec::new();
        for (scope, row) in rows {
            match index.bm25().document(&scope, &row.link) {
                // a match is the document's own, whose judging then finds nothing to embed
                Some(doc) if row.model == model && row.hash == text_hash(model, doc) => {
                    vectors.insert((scope, row.link), row.hash, &row.vectors);
                }
                // a stale one is embedded again, as its document is queued already
                Some(_) => {}
                None => orphans.push((scope, row.link)),
            }
        }
        tracing::info!(
            project,
            kept = vectors.len(),
            documents = index.bm25().len(),
            "read a project's kept vectors"
        );
        index.load(vectors, Vec::new(), orphans);
        Ok(())
    }

    /// Embeds the documents of some queued keys whose text changed, keeps their vectors and
    /// swaps them into the index, answering how many the model embedded
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `slot` - Its index
    /// * `embedder` - The model
    /// * `keys` - The queued documents' keys
    async fn embed_keys(
        &self,
        project: &str,
        slot: &Slot,
        embedder: &Arc<dyn Embedder>,
        keys: &[Key],
    ) -> anyhow::Result<usize> {
        let model = embedder.model().to_string();
        // judged under the lock: what is gone or unchanged is passed over, and a document of a
        // text another has lends its vectors
        let mut lent: Vec<(Key, u64, Vec<f32>)> = Vec::new();
        let mut judged: Vec<Judged> = Vec::new();
        {
            let held = slot.read().await;
            let Some(index) = held.as_ref() else {
                return Ok(0);
            };
            for key in keys {
                let Some(doc) = index.bm25().document(&key.0, &key.1) else {
                    continue;
                };
                let hash = text_hash(&model, doc);
                let kept = index.vectors().and_then(|vectors| vectors.hash_of(key));
                if kept == Some(hash) {
                    continue;
                }
                match index.of_hash(hash) {
                    Some(vectors) => lent.push((key.clone(), hash, vectors.to_vec())),
                    None => judged.push(Judged {
                        key: key.clone(),
                        hash,
                        doc: doc.clone(),
                    }),
                }
            }
        }
        // what was lent is kept under its own key, then swapped in
        let mut done: Vec<(Key, u64, Vec<f32>)> = Vec::new();
        self.keep_rows(project, &model, &lent).await?;
        done.extend(lent);
        // the rest a few at a time: a kept row that matches is taken, else the model embeds it
        let mut embedded = 0;
        for batch in judged.chunks(EMBEDDED_AT_ONCE) {
            let mut fresh = Vec::new();
            let mut taken = Vec::new();
            for judged in batch {
                let (owner, partition) = home(project, &judged.key.0);
                match self.store.vector(&owner, &partition, &judged.key.1).await? {
                    Some(row) if row.model == model && row.hash == judged.hash => {
                        taken.push((judged.key.clone(), judged.hash, row.vectors));
                    }
                    _ => fresh.push(judged),
                }
            }
            // embedded off the async threads, every window of the batch's documents at once
            let docs: Vec<Document> = fresh.iter().map(|judged| judged.doc.clone()).collect();
            let model_ref = embedder.clone();
            let started = Instant::now();
            let vectors =
                tokio::task::spawn_blocking(move || embed_documents(&*model_ref, &docs)).await??;
            // tallied by its windows and its time, if the model embedded any
            if !fresh.is_empty() {
                let windows = windows_of(&vectors, embedder.dims());
                self.semantic.progress.embedded(
                    project,
                    Queued::Documents,
                    windows,
                    started.elapsed(),
                    now_ms(),
                );
            }
            let made: Vec<(Key, u64, Vec<f32>)> = fresh
                .iter()
                .zip(vectors)
                .map(|(judged, vectors)| (judged.key.clone(), judged.hash, vectors))
                .collect();
            embedded += made.len();
            self.keep_rows(project, &model, &made).await?;
            done.extend(made);
            done.extend(taken);
            // swapped in only where the document still holds the text they were cut from
            self.swap_in(slot, &model, std::mem::take(&mut done)).await;
        }
        self.swap_in(slot, &model, done).await;
        Ok(embedded)
    }

    /// Keeps documents' vectors in the store, each over whatever its key held
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `model` - The model's name and revision
    /// * `made` - Each document's key, text hash and vectors
    async fn keep_rows(
        &self,
        project: &str,
        model: &str,
        made: &[(Key, u64, Vec<f32>)],
    ) -> anyhow::Result<()> {
        let rows = made
            .iter()
            .map(|((scope, link), hash, vectors)| {
                let (owner, partition) = home(project, scope);
                VectorRow {
                    project: owner,
                    scope: partition,
                    shard: vector_shard(link),
                    link: link.clone(),
                    model: model.to_string(),
                    hash: *hash,
                    vectors: vectors.clone(),
                }
            })
            .collect();
        self.store.keep_vectors(rows).await
    }

    /// Swaps documents' vectors into an index, each only if its document still holds the text
    /// they were cut from, since one written meanwhile is queued to be embedded again
    ///
    /// # Arguments
    ///
    /// * `slot` - The project's index
    /// * `model` - The model's name and revision
    /// * `done` - Each document's key, text hash and vectors
    async fn swap_in(&self, slot: &Slot, model: &str, done: Vec<(Key, u64, Vec<f32>)>) {
        if done.is_empty() {
            return;
        }
        let mut held = slot.write().await;
        let Some(index) = held.as_mut() else {
            return;
        };
        for (key, hash, vectors) in done {
            let current = index
                .bm25()
                .document(&key.0, &key.1)
                .map(|doc| text_hash(model, doc));
            if current != Some(hash) {
                continue;
            }
            if let Some(kept) = index.vectors_mut() {
                kept.insert(key, hash, &vectors);
            }
        }
    }

    /// A query's vector for a search of a project, if the model is loaded and the project's
    /// index has vectors to rank by, or `None` to rank by BM25 alone
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `query` - The query's words
    #[instrument(name = "Service::query_vector", skip_all)]
    pub(super) async fn query_vector(&self, project: &str, query: &str) -> Option<Vec<f32>> {
        // only a project whose index holds vectors already ranks by them
        let embedder = self.embedder()?;
        let slot = self.knowledge.slot(project)?;
        let ready = slot.read().await.as_ref().is_some_and(|index| {
            index
                .vectors()
                .is_some_and(|vectors| !vectors.is_empty() && vectors.dims() == embedder.dims())
        });
        if !ready {
            return None;
        }
        self.embed_query(embedder, query).await
    }

    /// A query's vector, embedded off the async threads, or `None` if it can't be, as a search
    /// then ranks by BM25 alone
    ///
    /// # Arguments
    ///
    /// * `embedder` - The model
    /// * `query` - The query's words
    pub(super) async fn embed_query(
        &self,
        embedder: Arc<dyn Embedder>,
        query: &str,
    ) -> Option<Vec<f32>> {
        let text = query.to_string();
        match tokio::task::spawn_blocking(move || embedder.query(&text)).await {
            Ok(Ok(vector)) => Some(vector),
            Ok(Err(error)) => {
                warn!(error = format!("{error:#}"), "a query couldn't be embedded");
                None
            }
            Err(error) => {
                warn!(error = %error, "a query's embedding panicked");
                None
            }
        }
    }
}

/// How many windows some documents' vectors are of
///
/// # Arguments
///
/// * `vectors` - Each document's vectors, one after another in one buffer
/// * `dims` - How many dimensions each vector has
pub(super) fn windows_of(vectors: &[Vec<f32>], dims: usize) -> u64 {
    vectors
        .iter()
        .map(|vectors| (vectors.len() / dims.max(1)) as u64)
        .sum()
}

/// Each document's windows embedded, every window of them all at once, then split back into
/// each document's vectors
///
/// # Arguments
///
/// * `embedder` - The model
/// * `docs` - The documents
pub(super) fn embed_documents(
    embedder: &dyn Embedder,
    docs: &[Document],
) -> anyhow::Result<Vec<Vec<f32>>> {
    // every document's windows, and how many each has
    let mut windows = Vec::new();
    let mut counts = Vec::with_capacity(docs.len());
    for doc in docs {
        let own = embedder.windows(doc)?;
        counts.push(own.len());
        windows.extend(own);
    }
    // embedded together, so the model batches windows of like length across documents
    let flat = embedder.passages(&windows)?;
    let dims = embedder.dims();
    let mut out = Vec::with_capacity(docs.len());
    let mut at = 0;
    for count in counts {
        out.push(flat[at * dims..(at + count) * dims].to_vec());
        at += count;
    }
    Ok(out)
}
