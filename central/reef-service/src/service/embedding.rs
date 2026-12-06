//! Embedding's progress: the worker's queues sampled every few seconds, kept for a day, and read
//! in buckets over a range (C207)
//!
//! - **The worker says what it embedded:** each batch's windows and time are tallied by its
//!   queue, a project's documents or its code, until the next sample takes them.
//! - **What it took still waits:** the keys the worker takes from an index's queue are held in
//!   flight until it is done with them, so a sample counts the documents being embedded too.
//! - **A sample judges what waits as the worker would:** a queued or taken document whose text
//!   no vector of its index is of, or for code no vector of any of its project's branches. An
//!   index whose kept vectors aren't read yet can't be judged, so its queue is counted unread.
//! - **A sample never waits on a lock:** an index being written is passed over, and its queue
//!   keeps its last figures.
//! - **Windows are cut once a text,** a few hundred a sample, the rest estimated at the mean of
//!   those cut.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use reef_api::embedding::{
    KEPT_MS, Model, Now, Point, Progress as Read, Queue, RATE_OVER_MS, SAMPLE_EVERY_MS, Series,
    Source, step_ms,
};
use tokio::sync::OwnedRwLockReadGuard;
use tokio::time::MissedTickBehavior;
use tracing::{instrument, warn};

use super::Service;
use super::code_search::CodeIndex;
use super::sessions::now_ms;
use crate::backend::Backend;
use crate::index::{Document, Index, Key};
use crate::semantic::{Embedder, text_hash};

/// The most waiting documents whose windows one sample cuts, so a repo's first sample never
/// keeps a core busy for long; the rest are estimated until later samples cut them
const COUNTED_AT_ONCE: usize = 512;

/// One queue's figures at one sample
#[derive(Debug, Clone, Default, PartialEq)]
struct Row {
    /// How many documents wait
    documents: u64,
    /// How many windows wait
    windows: u64,
    /// Whether some of the windows are estimated, not cut
    estimated: bool,
    /// How many documents of indexes whose kept vectors aren't read yet are queued
    unread: u64,
    /// How many windows were embedded since the sample before
    embedded: u64,
    /// How many batches ended since the sample before
    batches: u64,
    /// How long those batches took in all, in milliseconds
    batch_ms: f64,
}

impl Row {
    /// Whether nothing waits on the queue and nothing was embedded for it, so a sample needn't
    /// keep it
    fn is_idle(&self) -> bool {
        self.documents == 0 && self.unread == 0 && self.embedded == 0 && self.batches == 0
    }
}

/// The queues' figures at one moment
#[derive(Debug, Clone, PartialEq)]
struct Sample {
    /// When it was taken, in milliseconds since the epoch
    at: u64,
    /// How long since the sample before, in milliseconds, which its rates are over
    span_ms: u64,
    /// Each queue with anything waiting or embedded
    rows: BTreeMap<Queue, Row>,
}

/// What the worker embedded for a queue since the last sample
#[derive(Debug, Clone, Default)]
struct Tally {
    /// How many windows it embedded
    embedded: u64,
    /// How many batches ended
    batches: u64,
    /// How long they took in all, in milliseconds
    batch_ms: f64,
}

/// The keys the worker took from one index's queue and isn't done with
#[derive(Debug, Clone)]
struct Flight {
    /// The queue they were taken from
    queue: Queue,
    /// The branch whose index they are of, or empty for documents
    branch: String,
    /// The keys
    keys: Vec<Key>,
}

/// What the sampler and the worker share, under one lock
#[derive(Debug, Default)]
struct Held {
    /// What the worker embedded since the last sample, by queue
    tallies: BTreeMap<Queue, Tally>,
    /// The keys the worker holds, by the id of the guard that holds them
    flights: HashMap<u64, Flight>,
    /// The id the next guard takes
    next_flight: u64,
    /// The samples of the last day, oldest first
    samples: VecDeque<Sample>,
    /// Each queue's newest batch: when it ended and how long it took
    last_batch: BTreeMap<Queue, (u64, f64)>,
}

/// Embedding's progress as the service keeps it
#[derive(Debug, Default)]
pub(super) struct Progress {
    /// The tallies, flights and samples
    held: Mutex<Held>,
    /// Whether the worker is loading the model
    loading: AtomicBool,
    /// How many windows each waiting text cuts into, by its text's hash
    counted: Arc<Mutex<HashMap<u64, u32>>>,
}

/// The keys the worker took from a queue, waiting until the guard drops, whether the worker
/// finished with them, failed or was cancelled
pub(super) struct InFlight<'a> {
    /// The progress the keys are held in
    progress: &'a Progress,
    /// The id they are held under
    id: u64,
}

impl Drop for InFlight<'_> {
    /// Lets go of the keys
    fn drop(&mut self) {
        self.progress.with(|held| {
            held.flights.remove(&self.id);
        });
    }
}

impl Progress {
    /// Runs a closure over what the sampler and the worker share
    ///
    /// # Arguments
    ///
    /// * `f` - What to do with it
    fn with<T>(&self, f: impl FnOnce(&mut Held) -> T) -> T {
        // a lock poisoned by a panic still holds whole samples
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut held)
    }

    /// Says the worker is loading the model
    pub(super) fn loading(&self) {
        self.loading.store(true, Ordering::Relaxed);
    }

    /// Whether the worker is loading the model
    fn is_loading(&self) -> bool {
        self.loading.load(Ordering::Relaxed)
    }

    /// Holds the keys the worker took from a queue as waiting until the guard drops
    ///
    /// # Arguments
    ///
    /// * `project` - The project whose index they were taken from
    /// * `source` - The queue's source
    /// * `branch` - The branch whose index they are of, or empty for documents
    /// * `keys` - The keys
    pub(super) fn in_flight(
        &self,
        project: &str,
        source: Source,
        branch: &str,
        keys: &[Key],
    ) -> InFlight<'_> {
        let flight = Flight {
            queue: Queue {
                project: project.to_string(),
                source,
            },
            branch: branch.to_string(),
            keys: keys.to_vec(),
        };
        // held under an id of their own, which the guard lets go of
        let id = self.with(|held| {
            let id = held.next_flight;
            held.next_flight += 1;
            held.flights.insert(id, flight);
            id
        });
        InFlight { progress: self, id }
    }

    /// Tallies a batch the worker embedded
    ///
    /// # Arguments
    ///
    /// * `project` - The project it was of
    /// * `source` - The queue's source
    /// * `windows` - How many windows it embedded
    /// * `took` - How long it took
    /// * `at` - When it ended, in milliseconds since the epoch
    pub(super) fn embedded(
        &self,
        project: &str,
        source: Source,
        windows: u64,
        took: Duration,
        at: u64,
    ) {
        let queue = Queue {
            project: project.to_string(),
            source,
        };
        let ms = took.as_secs_f64() * 1000.0;
        self.with(|held| {
            // tallied for the next sample, and kept as the queue's newest batch
            let tally = held.tallies.entry(queue.clone()).or_default();
            tally.embedded += windows;
            tally.batches += 1;
            tally.batch_ms += ms;
            held.last_batch.insert(queue, (at, ms));
        });
    }

    /// Every key the worker holds: its queue, its branch and the keys
    fn flights(&self) -> Vec<Flight> {
        self.with(|held| held.flights.values().cloned().collect())
    }

    /// Keeps a sample of what waits, with what the worker embedded since the last, and lets go
    /// of the samples older than a day
    ///
    /// # Arguments
    ///
    /// * `at` - When it was taken, in milliseconds since the epoch
    /// * `waiting` - What waits on each queue that could be judged
    /// * `carried` - The queues whose index was being written, which keep their last figures
    fn push(&self, at: u64, waiting: BTreeMap<Queue, Row>, carried: BTreeSet<Queue>) {
        self.with(|held| {
            // the time since the last sample, which its rates are over
            let last = held.samples.back();
            let span_ms = last.map_or(SAMPLE_EVERY_MS, |last| at.saturating_sub(last.at).max(1));
            let mut rows = waiting;
            // a queue whose index was busy keeps what waited at the last sample
            for queue in carried {
                if let Some(before) = last.and_then(|last| last.rows.get(&queue)) {
                    let row = rows.entry(queue).or_default();
                    row.documents = before.documents;
                    row.windows = before.windows;
                    row.estimated = before.estimated;
                    row.unread = before.unread;
                }
            }
            // what the worker embedded since
            for (queue, tally) in std::mem::take(&mut held.tallies) {
                let row = rows.entry(queue).or_default();
                row.embedded += tally.embedded;
                row.batches += tally.batches;
                row.batch_ms += tally.batch_ms;
            }
            rows.retain(|_, row| !row.is_idle());
            held.samples.push_back(Sample { at, span_ms, rows });
            // a day kept
            while held
                .samples
                .front()
                .is_some_and(|oldest| oldest.at + KEPT_MS < at)
            {
                held.samples.pop_front();
            }
        });
    }

    /// The samples read over a range, of the queues a reader is shown
    ///
    /// # Arguments
    ///
    /// * `model` - Where the model stands
    /// * `shown` - Whether a queue is shown
    /// * `projects` - Every project the reader may read
    /// * `from` - When the range starts, in milliseconds since the epoch
    /// * `to` - When it ends
    /// * `now` - The time it is read at
    fn read(
        &self,
        model: Model,
        shown: &dyn Fn(&Queue) -> bool,
        projects: Vec<String>,
        from: u64,
        to: u64,
        now: u64,
    ) -> Read {
        self.with(|held| {
            let (step, series) = bucket(&held.samples, shown, from, to);
            Read {
                model,
                at: now,
                sampled_since: held.samples.front().map(|sample| sample.at),
                sampled_at: held.samples.back().map(|sample| sample.at),
                from,
                to,
                step_ms: step,
                now: newest(&held.samples, &held.last_batch, shown),
                series,
                projects,
            }
        })
    }
}

/// The samples of a range shared out into buckets, each queue's series in its order: a bucket's
/// depth is its last sample's, its rate the windows embedded over the time its samples cover,
/// and its batch time the mean of its batches; a bucket with no sample has no figures
///
/// Buckets start on whole steps, so a range that doesn't takes one bucket more than
/// [`POINTS_MAX`](reef_api::embedding::POINTS_MAX).
///
/// # Arguments
///
/// * `samples` - The samples kept, oldest first
/// * `shown` - Whether a queue is shown
/// * `from` - When the range starts, in milliseconds since the epoch
/// * `to` - When it ends
fn bucket(
    samples: &VecDeque<Sample>,
    shown: &dyn Fn(&Queue) -> bool,
    from: u64,
    to: u64,
) -> (u64, Vec<Series>) {
    // buckets on whole steps, so a range read again a little later buckets the same samples
    let step = step_ms(from, to);
    let start = from - from % step;
    let count = to.saturating_sub(start).div_ceil(step).max(1);
    // the samples in the range, and the queues they hold
    let first = samples.partition_point(|sample| sample.at < start);
    let end = samples.partition_point(|sample| sample.at <= to);
    let inside: Vec<&Sample> = samples.range(first..end).collect();
    let queues: BTreeSet<&Queue> = inside
        .iter()
        .flat_map(|sample| sample.rows.keys())
        .filter(|queue| shown(queue))
        .collect();
    // each queue's buckets, in step
    let series = queues
        .into_iter()
        .map(|queue| {
            let mut at = 0;
            let points = (0..count)
                .map(|k| {
                    let lo = start + k * step;
                    let hi = lo + step;
                    // the samples that fall in this bucket
                    let begin = at;
                    while at < inside.len() && inside[at].at < hi {
                        at += 1;
                    }
                    point(queue, &inside[begin..at], lo)
                })
                .collect();
            Series {
                queue: queue.clone(),
                points,
            }
        })
        .collect();
    (step, series)
}

/// One bucket's figures for a queue
///
/// # Arguments
///
/// * `queue` - The queue
/// * `samples` - The bucket's samples, oldest first
/// * `at` - When the bucket starts
fn point(queue: &Queue, samples: &[&Sample], at: u64) -> Point {
    // no sample, no figures
    let Some(last) = samples.last() else {
        return Point {
            at,
            documents: None,
            windows: None,
            rate: None,
            batch_ms: None,
        };
    };
    // the depth at the last sample, nothing waiting where it has no row
    let depth = last.rows.get(queue);
    // the windows over the time the samples cover, and the batches' mean
    let span: u64 = samples.iter().map(|sample| sample.span_ms).sum();
    let rows = samples.iter().filter_map(|sample| sample.rows.get(queue));
    let (embedded, batches, batch_ms) = rows.fold((0, 0, 0.0), |(w, b, ms), row| {
        (w + row.embedded, b + row.batches, ms + row.batch_ms)
    });
    Point {
        at,
        documents: Some(depth.map_or(0, |row| row.documents)),
        windows: Some(depth.map_or(0, |row| row.windows)),
        rate: Some(embedded as f64 * 1000.0 / span.max(1) as f64),
        batch_ms: (batches > 0).then(|| batch_ms / batches as f64),
    }
}

/// Where each queue shown stands at the newest sample: what waits then, the rate over the
/// samples of the last minute, and its newest batch
///
/// # Arguments
///
/// * `samples` - The samples kept, oldest first
/// * `last_batch` - Each queue's newest batch
/// * `shown` - Whether a queue is shown
fn newest(
    samples: &VecDeque<Sample>,
    last_batch: &BTreeMap<Queue, (u64, f64)>,
    shown: &dyn Fn(&Queue) -> bool,
) -> Vec<Now> {
    let Some(newest) = samples.back() else {
        return Vec::new();
    };
    // the samples of the last minute, and the time they cover
    let since = newest.at.saturating_sub(RATE_OVER_MS);
    let recent: Vec<&Sample> = samples
        .iter()
        .rev()
        .take_while(|sample| sample.at > since)
        .collect();
    let span: u64 = recent.iter().map(|sample| sample.span_ms).sum();
    // every queue with anything to tell
    let queues: BTreeSet<&Queue> = newest
        .rows
        .keys()
        .chain(recent.iter().flat_map(|sample| sample.rows.keys()))
        .chain(last_batch.keys())
        .filter(|queue| shown(queue))
        .collect();
    queues
        .into_iter()
        .map(|queue| {
            let depth = newest.rows.get(queue).cloned().unwrap_or_default();
            let embedded: u64 = recent
                .iter()
                .filter_map(|sample| sample.rows.get(queue))
                .map(|row| row.embedded)
                .sum();
            let batch = last_batch.get(queue);
            Now {
                queue: queue.clone(),
                documents: depth.documents,
                windows: depth.windows,
                estimated: depth.estimated,
                unread: depth.unread,
                rate: embedded as f64 * 1000.0 / span.max(1) as f64,
                last_batch_ms: batch.map(|(_, ms)| *ms),
                last_batch_at: batch.map(|(at, _)| *at),
            }
        })
        .collect()
}

/// What waits on one queue, as a sample judges it
#[derive(Default)]
struct Waiting {
    /// The hashes of the texts to embed, one a text, since the worker embeds a text once
    hashes: HashSet<u64>,
    /// How many documents of indexes whose kept vectors aren't read yet are queued
    unread: u64,
    /// The texts whose windows aren't counted yet, up to the sample's budget
    uncounted: Vec<(u64, Document)>,
}

/// Each project's branches' code indexes, read
type CodeReads = Vec<(
    String,
    Vec<(String, OwnedRwLockReadGuard<Option<CodeIndex>>)>,
)>;

/// The keys queued on an index and those the worker took from it, once each
///
/// # Arguments
///
/// * `index` - The index
/// * `taken` - The keys the worker took from it
fn queued<'a>(index: &'a Index, taken: &'a [&'a Key]) -> BTreeSet<&'a Key> {
    index.pending().chain(taken.iter().copied()).collect()
}

/// The keys the worker holds from one index
///
/// # Arguments
///
/// * `flights` - Every key the worker holds
/// * `queue` - The index's queue
/// * `branch` - Its branch, or empty for documents
fn taken_from<'a>(flights: &'a [Flight], queue: &Queue, branch: &str) -> Vec<&'a Key> {
    flights
        .iter()
        .filter(|flight| flight.queue == *queue && flight.branch == branch)
        .flat_map(|flight| flight.keys.iter())
        .collect()
}

/// Judges what waits on every queue that could be read, then cuts the windows of the texts not
/// counted yet, once the indexes are let go of
///
/// # Arguments
///
/// * `embedder` - The model, whose name the texts are hashed with and which cuts windows
/// * `knowledge` - Each project's documents' index, read
/// * `code` - Each project's branches' code indexes, read
/// * `flights` - Every key the worker holds
/// * `counted` - How many windows each text cuts into, by its hash
fn judge(
    embedder: &dyn Embedder,
    knowledge: Vec<(String, OwnedRwLockReadGuard<Option<Index>>)>,
    code: CodeReads,
    flights: Vec<Flight>,
    counted: &Mutex<HashMap<u64, u32>>,
) -> BTreeMap<Queue, Row> {
    let model = embedder.model().to_string();
    let mut waiting: BTreeMap<Queue, Waiting> = BTreeMap::new();
    {
        // what is counted already, which the texts found are checked against
        let cache = counted.lock().unwrap_or_else(PoisonError::into_inner);
        // a waiting text is kept once, and cloned to be counted while the budget lasts
        let found = |entry: &mut Waiting, hash: u64, doc: &Document, budget: &mut usize| {
            if entry.hashes.insert(hash) && !cache.contains_key(&hash) && *budget > 0 {
                entry.uncounted.push((hash, doc.clone()));
                *budget -= 1;
            }
        };
        let mut budget = COUNTED_AT_ONCE;
        // each project's documents: a text no vector of the index is of waits
        for (project, read) in &knowledge {
            let Some(index) = read.as_ref() else {
                continue;
            };
            let queue = Queue {
                project: project.clone(),
                source: Source::Documents,
            };
            let taken = taken_from(&flights, &queue, "");
            let keys = queued(index, &taken);
            let entry = waiting.entry(queue).or_default();
            // an index whose kept vectors aren't read can't be judged yet
            let Some(vectors) = index.vectors() else {
                entry.unread += keys.len() as u64;
                continue;
            };
            for key in keys {
                let Some(doc) = index.bm25().document(&key.0, &key.1) else {
                    continue;
                };
                let hash = text_hash(&model, doc);
                if vectors.hash_of(key) == Some(hash) || index.of_hash(hash).is_some() {
                    continue;
                }
                found(entry, hash, doc, &mut budget);
            }
        }
        // each project's code: a text no vector of any of its branches is of waits
        for (project, branches) in &code {
            let built: Vec<(&String, &Index)> = branches
                .iter()
                .filter_map(|(branch, read)| read.as_ref().map(|code| (branch, code.index())))
                .collect();
            if built.is_empty() {
                continue;
            }
            let queue = Queue {
                project: project.clone(),
                source: Source::Code,
            };
            let entry = waiting.entry(queue.clone()).or_default();
            for (branch, index) in &built {
                let taken = taken_from(&flights, &queue, branch);
                let keys = queued(index, &taken);
                // a branch whose kept vectors aren't read can't be judged yet
                if !index.is_loaded() {
                    entry.unread += keys.len() as u64;
                    continue;
                }
                for key in keys {
                    let Some(doc) = index.bm25().document(&key.0, &key.1) else {
                        continue;
                    };
                    let hash = text_hash(&model, doc);
                    let held = built
                        .iter()
                        .any(|(_, other)| other.is_loaded() && other.holds(hash));
                    if held {
                        continue;
                    }
                    found(entry, hash, doc, &mut budget);
                }
            }
        }
    }
    // the indexes let go of before any window is cut
    drop(knowledge);
    drop(code);
    // the windows of the texts not counted yet
    let mut cut = Vec::new();
    for entry in waiting.values_mut() {
        for (hash, doc) in std::mem::take(&mut entry.uncounted) {
            // a text the model can't cut is one window, as the worker would fail on it anyway
            let windows = embedder
                .windows(&doc)
                .map_or(1, |windows| windows.len().max(1));
            cut.push((hash, windows as u32));
        }
    }
    let mut cache = counted.lock().unwrap_or_else(PoisonError::into_inner);
    cache.extend(cut);
    // each queue's windows: those counted, and the rest at the mean of those counted
    let mut rows = BTreeMap::new();
    for (queue, entry) in &waiting {
        let known: Vec<u32> = entry
            .hashes
            .iter()
            .filter_map(|hash| cache.get(hash).copied())
            .collect();
        let unknown = entry.hashes.len() - known.len();
        let sum: u64 = known.iter().map(|windows| *windows as u64).sum();
        let mean = if known.is_empty() {
            1.0
        } else {
            sum as f64 / known.len() as f64
        };
        let row = Row {
            documents: entry.hashes.len() as u64,
            windows: sum + (unknown as f64 * mean).round() as u64,
            estimated: unknown > 0,
            unread: entry.unread,
            ..Row::default()
        };
        rows.insert(queue.clone(), row);
    }
    // only the texts still waiting stay counted
    let still: HashSet<u64> = waiting
        .values()
        .flat_map(|entry| entry.hashes.iter().copied())
        .collect();
    cache.retain(|hash, _| still.contains(hash));
    rows
}

impl<B: Backend> Service<B> {
    /// Samples what waits on every project's queues, and what the worker embedded since the last
    /// sample, keeping it for a day
    ///
    /// A server samples every few seconds beside its worker; a test samples at times of its
    /// own. With no model loaded it does nothing. It never waits on an index being written: that
    /// index's queue keeps its last figures.
    ///
    /// # Arguments
    ///
    /// * `now` - When the sample is taken, in milliseconds since the epoch
    #[instrument(name = "Service::sample_embedding", skip_all)]
    pub async fn sample_embedding(&self, now: u64) {
        let Some(embedder) = self.embedder() else {
            return;
        };
        let progress = &self.semantic.progress;
        // each project's documents' index, read if no write holds it
        let mut carried = BTreeSet::new();
        let mut knowledge = Vec::new();
        for (project, slot) in self.knowledge.slots() {
            match slot.try_read_owned() {
                Ok(read) => knowledge.push((project, read)),
                Err(_) => {
                    carried.insert(Queue {
                        project,
                        source: Source::Documents,
                    });
                }
            }
        }
        // each project's branches' code, read whole or not at all
        let mut code = Vec::new();
        for (project, branches) in self.code_search.by_project() {
            let mut reads = Vec::with_capacity(branches.len());
            let mut busy = false;
            for (branch, slot) in branches {
                match slot.try_read_owned() {
                    Ok(read) => reads.push((branch, read)),
                    Err(_) => {
                        busy = true;
                        break;
                    }
                }
            }
            if busy {
                carried.insert(Queue {
                    project,
                    source: Source::Code,
                });
            } else {
                code.push((project, reads));
            }
        }
        // judged off the async threads, the windows cut once the indexes are let go of
        let flights = progress.flights();
        let counted = progress.counted.clone();
        let judged = tokio::task::spawn_blocking(move || {
            judge(&*embedder, knowledge, code, flights, &counted)
        })
        .await;
        match judged {
            Ok(waiting) => progress.push(now, waiting, carried),
            Err(error) => warn!(error = %error, "sampling the embedding queues failed"),
        }
    }

    /// Samples the embedding queues every [`SAMPLE_EVERY_MS`], never returning, as the worker
    /// runs beside it once the model is loaded
    async fn sample_embedding_every(&self) {
        let mut every = tokio::time::interval(Duration::from_millis(SAMPLE_EVERY_MS));
        every.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            self.sample_embedding(now_ms()).await;
        }
    }

    /// Runs the worker's loop beside the sampler, never returning
    ///
    /// # Arguments
    ///
    /// * `worker` - The worker's loop
    pub(super) async fn sampled<F: Future<Output = ()>>(&self, worker: F) {
        tokio::select! {
            () = worker => {}
            () = self.sample_embedding_every() => {}
        }
    }

    /// Says the worker is loading the model, so a reader is told why nothing is embedded yet
    pub(super) fn loading_model(&self) {
        self.semantic.progress.loading();
    }

    /// Embedding's progress over a range: each shown queue's figures in buckets, where each
    /// stands at the newest sample, and where the model stands
    ///
    /// # Arguments
    ///
    /// * `readable` - Every project the reader may read, whose queues alone are shown
    /// * `only` - The one project to show, if the reader picked one
    /// * `from` - When the range starts, in milliseconds since the epoch
    /// * `to` - When it ends
    /// * `now` - The time it is read at
    pub fn embedding_progress(
        &self,
        readable: &[String],
        only: Option<&str>,
        from: u64,
        to: u64,
        now: u64,
    ) -> Read {
        let progress = &self.semantic.progress;
        // where the model stands
        let model = if self.embedder().is_some() {
            Model::On
        } else if progress.is_loading() {
            Model::Loading
        } else {
            Model::Off
        };
        // a queue is shown if the reader may read its project and picked it or none
        let shown = |queue: &Queue| {
            readable.contains(&queue.project) && only.is_none_or(|only| only == queue.project)
        };
        progress.read(model, &shown, readable.to_vec(), from, to, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A queue of the project `reef`
    ///
    /// # Arguments
    ///
    /// * `source` - Its source
    fn reef(source: Source) -> Queue {
        Queue {
            project: "reef".to_string(),
            source,
        }
    }

    /// A row of a queue's figures at a sample
    ///
    /// # Arguments
    ///
    /// * `windows` - How many windows wait, as many as twice the documents
    /// * `embedded` - How many were embedded since the sample before
    /// * `batch_ms` - How long its one batch took, if it had one
    fn row(windows: u64, embedded: u64, batch_ms: Option<f64>) -> Row {
        Row {
            documents: windows / 2,
            windows,
            embedded,
            batches: batch_ms.map_or(0, |_| 1),
            batch_ms: batch_ms.unwrap_or(0.0),
            ..Row::default()
        }
    }

    /// Samples every 5 s from a time, each of the code's queue: its windows draining by 10 a
    /// sample, a batch in each
    ///
    /// # Arguments
    ///
    /// * `start` - When the first is taken
    /// * `count` - How many
    fn draining(start: u64, count: u64) -> VecDeque<Sample> {
        (0..count)
            .map(|k| Sample {
                at: start + k * SAMPLE_EVERY_MS,
                span_ms: SAMPLE_EVERY_MS,
                rows: BTreeMap::from([(
                    reef(Source::Code),
                    row(1_000 - k * 10, 10, Some(500.0 + k as f64)),
                )]),
            })
            .collect()
    }

    #[test]
    fn a_range_is_read_in_buckets_of_its_samples() {
        // two minutes of samples, read over their minute and a half in 5 s buckets
        let samples = draining(1_000_000, 24);
        let (step, series) = bucket(&samples, &|_| true, 1_000_000, 1_090_000);
        assert_eq!(step, SAMPLE_EVERY_MS);
        assert_eq!(series.len(), 1);
        let points = &series[0].points;
        assert_eq!(points.len(), 18);
        // each bucket its sample: the depth falling and two windows a second
        assert_eq!(points[0].windows, Some(1_000));
        assert_eq!(points[0].documents, Some(500));
        assert_eq!(points[17].windows, Some(830));
        assert_eq!(points[3].rate, Some(2.0));
        assert_eq!(points[3].batch_ms, Some(503.0));
    }

    #[test]
    fn a_wide_range_sums_its_buckets_and_leaves_gaps() {
        // two minutes of samples read over a day: 4 minute buckets, all of them in one
        let start = 1_796_472_000_000;
        let samples = draining(start, 24);
        let (step, series) = bucket(
            &samples,
            &|_| true,
            start + 120_000 - KEPT_MS,
            start + 120_000,
        );
        assert_eq!(step, 240_000);
        let points = &series[0].points;
        assert!(points.len() as u64 <= reef_api::embedding::POINTS_MAX + 1);
        let filled: Vec<&Point> = points.iter().filter(|p| p.windows.is_some()).collect();
        assert_eq!(filled.len(), 1);
        // its depth the last sample's, its rate over all of them, its batches' mean
        assert_eq!(filled[0].windows, Some(770));
        assert_eq!(filled[0].rate, Some(2.0));
        assert_eq!(filled[0].batch_ms, Some(511.5));
        // the buckets before have no figures
        assert_eq!(points[0].rate, None);
        assert_eq!(points[0].documents, None);
    }

    #[test]
    fn a_queue_not_shown_is_left_out() {
        // documents and code both, the documents hidden
        let mut samples = draining(0, 3);
        for sample in &mut samples {
            sample
                .rows
                .insert(reef(Source::Documents), row(40, 0, None));
        }
        let shown = |queue: &Queue| queue.source == Source::Code;
        let (_, series) = bucket(&samples, &shown, 0, 15_000);
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].queue, reef(Source::Code));
        let now = newest(&samples, &BTreeMap::new(), &shown);
        assert_eq!(now.len(), 1);
        assert_eq!(now[0].windows, 980);
    }

    #[test]
    fn the_newest_figures_reckon_the_rate_over_the_last_minute() {
        // two minutes of samples, the code's newest batch known
        let samples = draining(0, 24);
        let last_batch = BTreeMap::from([(reef(Source::Code), (115_000, 523.0))]);
        let now = newest(&samples, &last_batch, &|_| true);
        assert_eq!(now.len(), 1);
        assert_eq!(now[0].windows, 770);
        assert_eq!(now[0].rate, 2.0);
        assert_eq!(now[0].last_batch_ms, Some(523.0));
        assert_eq!(now[0].last_batch_at, Some(115_000));
    }

    #[test]
    fn a_sample_takes_the_tallies_and_keeps_a_day() {
        let progress = Progress::default();
        // a batch of the code's, then a sample of it waiting
        progress.embedded("reef", Source::Code, 16, Duration::from_millis(900), 4_000);
        let waiting = BTreeMap::from([(reef(Source::Code), row(100, 0, None))]);
        progress.push(5_000, waiting, BTreeSet::new());
        // a sample whose index was busy keeps the last depth, with nothing embedded since
        progress.push(
            10_000,
            BTreeMap::new(),
            BTreeSet::from([reef(Source::Code)]),
        );
        // then a day after the first, it goes
        progress.push(5_000 + KEPT_MS + 1, BTreeMap::new(), BTreeSet::new());
        progress.with(|held| {
            let first = &held.samples[0];
            assert_eq!(first.at, 10_000);
            assert_eq!(first.rows[&reef(Source::Code)].windows, 100);
            assert_eq!(first.rows[&reef(Source::Code)].embedded, 0);
            assert_eq!(held.samples.len(), 2);
            assert!(held.tallies.is_empty());
        });
        // the tally went into the first sample, which a read before the cut would have shown
        let progress = Progress::default();
        progress.embedded("reef", Source::Code, 16, Duration::from_millis(900), 4_000);
        progress.push(5_000, BTreeMap::new(), BTreeSet::new());
        let read = progress.read(
            Model::On,
            &|_| true,
            vec!["reef".to_string()],
            0,
            5_000,
            5_000,
        );
        assert_eq!(read.now[0].rate, 3.2);
        assert_eq!(read.now[0].last_batch_ms, Some(900.0));
        assert_eq!(read.sampled_since, Some(5_000));
    }

    #[test]
    fn a_flight_is_let_go_of_when_its_guard_drops() {
        let progress = Progress::default();
        let key = (
            crate::index::Scope::Project,
            "code:src/lib.rs::f".to_string(),
        );
        {
            let _flight =
                progress.in_flight("reef", Source::Code, "main", std::slice::from_ref(&key));
            let flights = progress.flights();
            assert_eq!(flights.len(), 1);
            assert_eq!(flights[0].branch, "main");
            assert_eq!(flights[0].keys, vec![key]);
        }
        assert!(progress.flights().is_empty());
    }
}
