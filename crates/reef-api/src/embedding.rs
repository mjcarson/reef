//! Embedding's progress: how deep each project's embedding queue is, how fast the worker drains
//! it and how long its batches take, as the service samples them every few seconds (C207)
//!
//! - **Sampled by the service** every [`SAMPLE_EVERY_MS`], per project and per source: its plan
//!   documents, or its code. The last [`KEPT_MS`] are kept in memory, so a restart starts afresh.
//! - **Waiting is what the model will embed:** a queued document whose text no kept vector is
//!   of, or one the worker has taken and not finished. A document whose text is held already is
//!   judged and passed over in a moment, so it never counts.
//! - **Unread documents are told apart:** before the worker reads an index's kept vectors, it
//!   can't tell which of its documents changed, so they are counted as unread, not waiting.
//! - **Windows are what the model embeds,** each up to 510 wordpieces of a document's text. Where
//!   a sample couldn't cut every waiting document's windows, the rest are estimated at the mean
//!   of those it cut, and the figure says so.
//! - **A range is read in buckets,** at most [`POINTS_MAX`] of them: each bucket's depth is its
//!   last sample's, its rate the windows embedded over the time its samples cover, and its batch
//!   time the mean of its batches.

use serde::{Deserialize, Serialize};

/// How often the service samples the embedding queue, in milliseconds
pub const SAMPLE_EVERY_MS: u64 = 5_000;

/// How far back the service keeps its samples, in milliseconds: a day
pub const KEPT_MS: u64 = 86_400_000;

/// The most buckets a range is read in
pub const POINTS_MAX: u64 = 360;

/// The ranges a reader picks from, in minutes: 15 minutes to 24 hours
pub const SPANS_MIN: [u64; 6] = [15, 60, 180, 360, 720, 1440];

/// How far back the rate the time left is reckoned from reaches, in milliseconds
pub const RATE_OVER_MS: u64 = 60_000;

/// The narrowest range a zoom reads, in milliseconds
pub const ZOOM_MIN_MS: u64 = 60_000;

/// What a project's documents were made from, which the worker embeds in turn
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// Its plans' nodes, pages, decisions and notes, its own and its users'
    Documents,
    /// The items of its code at each built branch's head, which wait behind documents
    Code,
}

impl Source {
    /// The source as a person reads it
    pub fn describe(self) -> &'static str {
        match self {
            Source::Documents => "documents",
            Source::Code => "code",
        }
    }
}

/// Where the model that embeds stands
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Model {
    /// Search by meaning is turned off, so nothing is embedded or sampled
    Off,
    /// The model is being read or fetched, so nothing is embedded yet
    Loading,
    /// The model is loaded and the queue is sampled
    On,
}

/// One queue the worker drains: a project's documents or its code
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Queue {
    /// The project's name
    pub project: String,
    /// What its documents were made from
    pub source: Source,
}

impl Queue {
    /// The queue as a chart's legend names it, such as `reef · code`
    pub fn label(&self) -> String {
        format!("{} · {}", self.project, self.source.describe())
    }
}

/// One bucket of a queue's samples
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// When the bucket starts, in milliseconds since the epoch
    pub at: u64,
    /// How many documents waited at the bucket's last sample, or `None` with no sample in it
    pub documents: Option<u64>,
    /// How many windows waited at the bucket's last sample, or `None` with no sample in it
    pub windows: Option<u64>,
    /// How many windows were embedded a second over the bucket, or `None` with no sample in it
    pub rate: Option<f64>,
    /// How long the bucket's batches took on average, in milliseconds, or `None` with none
    pub batch_ms: Option<f64>,
}

/// One queue's buckets over a range
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// The queue
    pub queue: Queue,
    /// Its buckets, oldest first, one for each step of the range
    pub points: Vec<Point>,
}

/// Where one queue stands at the newest sample
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Now {
    /// The queue
    pub queue: Queue,
    /// How many documents wait
    pub documents: u64,
    /// How many windows wait
    pub windows: u64,
    /// Whether some of the windows are estimated, not cut
    pub estimated: bool,
    /// How many documents of indexes whose kept vectors aren't read yet are still to judge
    pub unread: u64,
    /// How many windows were embedded a second over the last [`RATE_OVER_MS`]
    pub rate: f64,
    /// How long the newest batch took, in milliseconds, if one is kept
    pub last_batch_ms: Option<f64>,
    /// When the newest batch ended, in milliseconds since the epoch, if one is kept
    pub last_batch_at: Option<u64>,
}

/// How long a queue has left before it is empty
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind", content = "ms")]
pub enum Left {
    /// Nothing waits
    Done,
    /// Something waits, but nothing was embedded lately
    Stalled,
    /// About this many milliseconds at the rate lately
    In(u64),
}

/// How long the windows waiting take to embed at a rate
///
/// # Arguments
///
/// * `windows` - How many windows wait
/// * `rate` - How many windows are embedded a second
///
/// # Examples
///
/// ```
/// use reef_api::embedding::{left, Left};
///
/// assert_eq!(left(0, 0.0), Left::Done);
/// assert_eq!(left(30, 0.0), Left::Stalled);
/// assert_eq!(left(30, 15.0), Left::In(2_000));
/// ```
pub fn left(windows: u64, rate: f64) -> Left {
    // nothing waiting is done, whatever the rate
    if windows == 0 {
        return Left::Done;
    }
    // waiting with nothing embedded lately can't be reckoned
    if rate <= 0.0 || !rate.is_finite() {
        return Left::Stalled;
    }
    Left::In((windows as f64 / rate * 1000.0).round() as u64)
}

/// How wide each bucket of a range is: as many samples as keep it within [`POINTS_MAX`] buckets,
/// and never narrower than one sample
///
/// # Arguments
///
/// * `from` - When the range starts, in milliseconds since the epoch
/// * `to` - When it ends
///
/// # Examples
///
/// ```
/// use reef_api::embedding::step_ms;
///
/// // 15 minutes in 5 s samples, 24 hours in 4 minute buckets
/// assert_eq!(step_ms(0, 900_000), 5_000);
/// assert_eq!(step_ms(0, 86_400_000), 240_000);
/// ```
pub fn step_ms(from: u64, to: u64) -> u64 {
    // the range shared out over the most buckets, rounded up to whole samples
    let span = to.saturating_sub(from);
    let samples = span.div_ceil(POINTS_MAX).div_ceil(SAMPLE_EVERY_MS).max(1);
    samples * SAMPLE_EVERY_MS
}

/// Embedding's progress over a range, as the service sampled it
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// Where the model stands
    pub model: Model,
    /// When the service read this, in milliseconds since the epoch
    pub at: u64,
    /// When the oldest sample kept was taken, if any is
    pub sampled_since: Option<u64>,
    /// When the newest sample was taken, if any is
    pub sampled_at: Option<u64>,
    /// When the range starts, in milliseconds since the epoch
    pub from: u64,
    /// When it ends
    pub to: u64,
    /// How wide each bucket is, in milliseconds
    pub step_ms: u64,
    /// Where each queue shown stands at the newest sample
    pub now: Vec<Now>,
    /// Each queue shown's buckets over the range
    pub series: Vec<Series>,
    /// Every project the reader may read, which they may pick to show alone
    pub projects: Vec<String>,
}

impl Progress {
    /// How many documents wait across every queue shown
    pub fn documents(&self) -> u64 {
        self.now.iter().map(|now| now.documents).sum()
    }

    /// How many windows wait across every queue shown
    pub fn windows(&self) -> u64 {
        self.now.iter().map(|now| now.windows).sum()
    }

    /// How many documents are still to judge across every queue shown
    pub fn unread(&self) -> u64 {
        self.now.iter().map(|now| now.unread).sum()
    }

    /// Whether any queue shown estimated some of its windows
    pub fn estimated(&self) -> bool {
        self.now.iter().any(|now| now.estimated)
    }

    /// How many windows were embedded a second lately across every queue shown, since one model
    /// embeds them all in turn
    pub fn rate(&self) -> f64 {
        self.now.iter().map(|now| now.rate).sum()
    }

    /// How long every queue shown has left, at their rate lately
    pub fn left(&self) -> Left {
        left(self.windows(), self.rate())
    }

    /// How long the newest batch of any queue shown took, in milliseconds
    pub fn last_batch_ms(&self) -> Option<f64> {
        // the batch that ended last, whichever queue it was of
        self.now
            .iter()
            .filter_map(|now| Some((now.last_batch_at?, now.last_batch_ms?)))
            .max_by_key(|(at, _)| *at)
            .map(|(_, ms)| ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A queue's figures at the newest sample
    ///
    /// # Arguments
    ///
    /// * `source` - The queue's source
    /// * `windows` - How many windows wait
    /// * `rate` - How many are embedded a second
    /// * `batch` - When its newest batch ended and how long it took
    fn now(source: Source, windows: u64, rate: f64, batch: Option<(u64, f64)>) -> Now {
        Now {
            queue: Queue {
                project: "reef".to_string(),
                source,
            },
            documents: windows / 2,
            windows,
            estimated: false,
            unread: 0,
            rate,
            last_batch_ms: batch.map(|(_, ms)| ms),
            last_batch_at: batch.map(|(at, _)| at),
        }
    }

    #[test]
    fn a_progress_sums_its_queues_and_reckons_the_time_left() {
        // documents drained, code still going
        let progress = Progress {
            model: Model::On,
            at: 10_000,
            sampled_since: Some(0),
            sampled_at: Some(10_000),
            from: 0,
            to: 10_000,
            step_ms: SAMPLE_EVERY_MS,
            now: vec![
                now(Source::Documents, 0, 2.0, Some((4_000, 120.0))),
                now(Source::Code, 90, 16.0, Some((9_000, 900.0))),
            ],
            series: Vec::new(),
            projects: vec!["reef".to_string()],
        };
        assert_eq!(progress.windows(), 90);
        assert_eq!(progress.documents(), 45);
        assert_eq!(progress.rate(), 18.0);
        assert_eq!(progress.left(), Left::In(5_000));
        // the batch that ended last is the code's
        assert_eq!(progress.last_batch_ms(), Some(900.0));
    }

    #[test]
    fn every_span_fits_its_buckets() {
        // each span a reader picks reads in at most POINTS_MAX buckets of whole samples
        for minutes in SPANS_MIN {
            let span = minutes * 60_000;
            let step = step_ms(0, span);
            assert_eq!(step % SAMPLE_EVERY_MS, 0);
            assert!(
                span.div_ceil(step) <= POINTS_MAX,
                "{minutes} min in {step} ms steps"
            );
        }
        // a range narrower than a sample still steps by one
        assert_eq!(step_ms(0, 1_000), SAMPLE_EVERY_MS);
    }

    #[test]
    fn a_left_is_kept_as_its_kind() {
        // the time left travels tagged, so the app reads it back whole
        let json = serde_json::to_string(&Left::In(2_000)).unwrap();
        assert_eq!(json, r#"{"kind":"in","ms":2000}"#);
        assert_eq!(
            serde_json::from_str::<Left>(&json).unwrap(),
            Left::In(2_000)
        );
    }
}
