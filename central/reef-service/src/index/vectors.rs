//! A project's documents' vectors, searched brute force, as X8's spike searched them (C178)
//!
//! Each document keeps a vector of each of its windows, one after another in one buffer, and
//! scores by its best window's cosine with a query's vector. At reef's sizes no approximate index
//! is needed: shoal/scans' 17,737 windows are scanned in about 2 ms.
//!
//! A document is keyed by its scope and its link, as [`Bm25`](super::Bm25) keys it, never by
//! BM25's slot, which a re-add or a compaction moves. Each also keeps the hash of the text its
//! windows were cut from, so a document written again with the same text keeps its vectors, and
//! another document with the same text, such as a node moved to another plan, takes them rather
//! than be embedded again. A replaced or removed document's windows are left dead in the buffer
//! until they outnumber the live ones, then the live ones are copied into a fresh buffer.

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};

use super::documents::Scope;
use crate::semantic::dot;

/// How many dead windows the buffer keeps before it compacts, whatever its size
const COMPACT_FLOOR: usize = 1_024;

/// One document's vectors
#[derive(Debug, Clone)]
struct Entry {
    /// Its document's scope and link
    key: (Scope, String),
    /// The hash of the text its windows were cut from
    hash: u64,
    /// Its first window's index in the buffer
    start: usize,
    /// How many windows it has
    windows: usize,
}

/// A document's score while a query's best are picked
#[derive(Debug, Clone, Copy, PartialEq)]
struct Scored {
    /// Its best window's cosine
    score: f32,
    /// Its entry's index
    entry: u32,
}

impl Eq for Scored {}

impl Ord for Scored {
    /// Higher scores first, then earlier entries
    ///
    /// # Arguments
    ///
    /// * `other` - The score to compare with
    fn cmp(&self, other: &Self) -> Ordering {
        self.score
            .total_cmp(&other.score)
            .then_with(|| other.entry.cmp(&self.entry))
    }
}

impl PartialOrd for Scored {
    /// Orders as [`Ord`] does
    ///
    /// # Arguments
    ///
    /// * `other` - The score to compare with
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A project's documents' vectors
#[derive(Debug, Clone)]
pub struct Vectors {
    /// How many dimensions each vector has
    dims: usize,
    /// Each window's vector, one after another
    data: Vec<f32>,
    /// Each entry, or `None` once its document was replaced or removed
    entries: Vec<Option<Entry>>,
    /// Each live entry's index, by its document's scope and link
    keys: HashMap<(Scope, String), u32>,
    /// A live entry of each text hash, which a document of the same text takes vectors from
    hashes: HashMap<u64, u32>,
    /// How many windows of the buffer are dead
    dead: usize,
}

impl Vectors {
    /// No document's vectors, each to have this many dimensions
    ///
    /// # Arguments
    ///
    /// * `dims` - How many dimensions each vector has
    pub fn new(dims: usize) -> Self {
        Vectors {
            dims: dims.max(1),
            data: Vec::new(),
            entries: Vec::new(),
            keys: HashMap::new(),
            hashes: HashMap::new(),
            dead: 0,
        }
    }

    /// How many dimensions each vector has
    pub fn dims(&self) -> usize {
        self.dims
    }

    /// How many documents have vectors
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Whether no document has vectors
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// How many windows the live documents have
    pub fn windows(&self) -> usize {
        self.data.len() / self.dims - self.dead
    }

    /// The hash of the text a document's vectors were cut from, if it has vectors
    ///
    /// # Arguments
    ///
    /// * `key` - The document's scope and link
    pub fn hash_of(&self, key: &(Scope, String)) -> Option<u64> {
        self.keys
            .get(key)
            .and_then(|at| self.entries[*at as usize].as_ref())
            .map(|entry| entry.hash)
    }

    /// The vectors of a document cut from a text of this hash, any document's, if one has them
    ///
    /// # Arguments
    ///
    /// * `hash` - The text's hash
    pub fn of_hash(&self, hash: u64) -> Option<&[f32]> {
        self.hashes
            .get(&hash)
            .and_then(|at| self.entries[*at as usize].as_ref())
            .map(|entry| self.slice(entry))
    }

    /// The hash of the text each live document's vectors are of (C206)
    pub fn hashes(&self) -> impl Iterator<Item = u64> + '_ {
        self.entries.iter().flatten().map(|entry| entry.hash)
    }

    /// Whether any live document's vectors are of a text of this hash, though another of its
    /// text was taken out since (C206)
    ///
    /// # Arguments
    ///
    /// * `hash` - The text's hash
    pub fn holds(&self, hash: u64) -> bool {
        // the hash's own entry, else any other live entry of it
        self.of_hash(hash).is_some()
            || self
                .entries
                .iter()
                .flatten()
                .any(|entry| entry.hash == hash)
    }

    /// A document's vectors, if it has them
    ///
    /// # Arguments
    ///
    /// * `key` - The document's scope and link
    pub fn get(&self, key: &(Scope, String)) -> Option<&[f32]> {
        self.keys
            .get(key)
            .and_then(|at| self.entries[*at as usize].as_ref())
            .map(|entry| self.slice(entry))
    }

    /// Every document with vectors, by its scope and link
    pub fn keys(&self) -> impl Iterator<Item = &(Scope, String)> {
        self.keys.keys()
    }

    /// An entry's windows' vectors
    ///
    /// # Arguments
    ///
    /// * `entry` - The entry
    fn slice(&self, entry: &Entry) -> &[f32] {
        &self.data[entry.start * self.dims..(entry.start + entry.windows) * self.dims]
    }

    /// Sets a document's vectors, over any it had, a whole number of windows' worth
    ///
    /// # Arguments
    ///
    /// * `key` - The document's scope and link
    /// * `hash` - The hash of the text its windows were cut from
    /// * `vectors` - Each window's vector, one after another
    pub fn insert(&mut self, key: (Scope, String), hash: u64, vectors: &[f32]) {
        // a document with none, or a ragged buffer, has no windows to search
        if vectors.is_empty() || !vectors.len().is_multiple_of(self.dims) {
            self.remove(&key);
            return;
        }
        self.take(&key);
        // its windows at the buffer's end, found by its key and its text's hash
        let at = self.entries.len() as u32;
        let start = self.data.len() / self.dims;
        self.data.extend_from_slice(vectors);
        self.entries.push(Some(Entry {
            key: key.clone(),
            hash,
            start,
            windows: vectors.len() / self.dims,
        }));
        self.keys.insert(key, at);
        self.hashes.insert(hash, at);
        self.compact_if_due();
    }

    /// Drops a document's vectors, saying whether it had any
    ///
    /// # Arguments
    ///
    /// * `key` - The document's scope and link
    pub fn remove(&mut self, key: &(Scope, String)) -> bool {
        let took = self.take(key);
        self.compact_if_due();
        took
    }

    /// Takes a document's entry out, leaving its windows dead, without compacting
    ///
    /// # Arguments
    ///
    /// * `key` - The document's scope and link
    fn take(&mut self, key: &(Scope, String)) -> bool {
        let Some(at) = self.keys.remove(key) else {
            return false;
        };
        let Some(entry) = self.entries[at as usize].take() else {
            return false;
        };
        self.dead += entry.windows;
        // another document of its text may still lend vectors, but not this one
        if self.hashes.get(&entry.hash) == Some(&at) {
            self.hashes.remove(&entry.hash);
        }
        true
    }

    /// Copies every live document's windows into a fresh buffer, in the order they were in, once
    /// the dead windows outnumber the live ones and the floor
    fn compact_if_due(&mut self) {
        // only once the dead windows are both many and most of the buffer
        if self.dead < COMPACT_FLOOR || self.dead <= self.windows() {
            return;
        }
        let entries: Vec<Entry> = std::mem::take(&mut self.entries)
            .into_iter()
            .flatten()
            .collect();
        let data = std::mem::take(&mut self.data);
        let mut fresh = Vectors::new(self.dims);
        for entry in entries {
            let vectors = &data[entry.start * self.dims..(entry.start + entry.windows) * self.dims];
            fresh.insert(entry.key, entry.hash, vectors);
        }
        *self = fresh;
    }

    /// The best documents for a query's vector among those `keep` keeps, each by its best
    /// window's cosine, best first
    ///
    /// # Arguments
    ///
    /// * `query` - The query's vector, normalised, of as many dimensions
    /// * `limit` - How many documents to return at most
    /// * `keep` - Whether a document, by its scope and link, may be a hit
    pub fn ranked<F: Fn(&Scope, &str) -> bool>(
        &self,
        query: &[f32],
        limit: usize,
        keep: F,
    ) -> Vec<(&Scope, &str, f32)> {
        // nothing to find, or a query of another model's dimensions
        if self.is_empty() || limit == 0 || query.len() != self.dims {
            return Vec::new();
        }
        // keep the best the filter allows by a min-heap no larger than the limit
        let mut best: BinaryHeap<Reverse<Scored>> = BinaryHeap::with_capacity(limit + 1);
        for (at, entry) in self.entries.iter().enumerate() {
            let Some(entry) = entry else {
                continue;
            };
            // its best window's cosine
            let score = self
                .slice(entry)
                .chunks_exact(self.dims)
                .map(|window| dot(query, window))
                .fold(f32::NEG_INFINITY, f32::max);
            if !score.is_finite() {
                continue;
            }
            let scored = Scored {
                score,
                entry: at as u32,
            };
            // the filter is asked only of a contender
            let contends =
                best.len() < limit || best.peek().is_some_and(|Reverse(worst)| scored > *worst);
            if !contends || !keep(&entry.key.0, &entry.key.1) {
                continue;
            }
            if best.len() == limit {
                best.pop();
            }
            best.push(Reverse(scored));
        }
        // best first, each with its key
        let mut best: Vec<Scored> = best.into_iter().map(|Reverse(scored)| scored).collect();
        best.sort_by(|a, b| b.cmp(a));
        best.into_iter()
            .filter_map(|scored| {
                self.entries[scored.entry as usize]
                    .as_ref()
                    .map(|entry| (&entry.key.0, entry.key.1.as_str(), scored.score))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{COMPACT_FLOOR, Vectors};
    use crate::index::documents::Scope;

    /// A plan's document's key
    ///
    /// # Arguments
    ///
    /// * `link` - Its link
    fn key(link: &str) -> (Scope, String) {
        (Scope::Plan("central".to_string()), link.to_string())
    }

    /// The links of a query's best, best first
    ///
    /// # Arguments
    ///
    /// * `vectors` - The vectors to search
    /// * `query` - The query's vector
    fn links(vectors: &Vectors, query: &[f32]) -> Vec<String> {
        vectors
            .ranked(query, 10, |_, _| true)
            .into_iter()
            .map(|(_, link, _)| link.to_string())
            .collect()
    }

    /// A document scores by its best window, and a filter only leaves documents out
    #[test]
    fn a_document_scores_by_its_best_window() {
        let mut vectors = Vectors::new(2);
        // one window along x, and one with a second window along y
        vectors.insert(key("a"), 1, &[1.0, 0.0]);
        vectors.insert(key("b"), 2, &[0.6, 0.8, 0.0, 1.0]);
        assert_eq!(vectors.windows(), 3);
        assert_eq!(links(&vectors, &[0.0, 1.0]), ["b", "a"]);
        assert_eq!(links(&vectors, &[1.0, 0.0]), ["a", "b"]);
        // a filter leaves b out without rescoring a
        let kept = vectors.ranked(&[0.0, 1.0], 10, |_, link| link != "b");
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].1, "a");
        // a query of other dimensions finds nothing
        assert!(vectors.ranked(&[1.0, 0.0, 0.0], 10, |_, _| true).is_empty());
    }

    /// A replace drops the old windows, a removal drops the document, and a document of the same
    /// text lends its vectors
    #[test]
    fn replacing_and_removing_and_lending() {
        let mut vectors = Vectors::new(2);
        vectors.insert(key("a"), 1, &[1.0, 0.0]);
        vectors.insert(key("a"), 2, &[0.0, 1.0]);
        assert_eq!(vectors.len(), 1);
        assert_eq!(vectors.hash_of(&key("a")), Some(2));
        assert_eq!(vectors.get(&key("a")), Some(&[0.0, 1.0][..]));
        assert_eq!(vectors.of_hash(2), Some(&[0.0, 1.0][..]));
        assert_eq!(vectors.of_hash(1), None);
        // gone, with nothing to lend
        assert!(vectors.remove(&key("a")));
        assert!(!vectors.remove(&key("a")));
        assert!(vectors.is_empty());
        assert_eq!(vectors.of_hash(2), None);
        // nothing, or a ragged buffer, is no vectors at all
        vectors.insert(key("b"), 3, &[1.0, 0.0, 1.0]);
        assert!(vectors.is_empty());
    }

    /// Compaction keeps every live document's vectors and their order
    #[test]
    fn compaction_keeps_every_document() {
        let mut vectors = Vectors::new(2);
        vectors.insert(key("kept"), 1, &[0.0, 1.0]);
        // replaced over and over, past the floor
        for round in 0..COMPACT_FLOOR * 2 {
            vectors.insert(key("churned"), round as u64 + 10, &[1.0, 0.0]);
        }
        assert!(vectors.data.len() < COMPACT_FLOOR * 2 * 2);
        assert_eq!(vectors.len(), 2);
        assert_eq!(vectors.windows(), 2);
        assert_eq!(links(&vectors, &[0.0, 1.0]), ["kept", "churned"]);
        assert_eq!(vectors.get(&key("kept")), Some(&[0.0, 1.0][..]));
    }
}
