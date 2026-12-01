//! An in-house BM25 over an inverted index, per field
//!
//! Each field (title, description, body) has its own postings, `(doc, tf)` sorted by doc, and
//! its own lengths, so each has its own idf and average length, as tantivy keeps them. A query's
//! score for a document is the sum, over its terms and the fields holding them, of the field's
//! boost times BM25 (k1 1.2, b 0.75, tantivy's idf). That is what tantivy scores for a
//! `BooleanQuery` of `Should` clauses, one boosted `TermQuery` per term and field, which is what
//! its `QueryParser` builds from plain words over several fields. Lengths are kept exact, where
//! tantivy rounds a length above 40 tokens to one of 256 steps.
//!
//! A document is replaced by its link: the old one's postings are taken out (it is tombstoned,
//! its slot left empty) and the new one added at the end, so postings stay sorted by doc and the
//! statistics stay exact. Each document's text is kept too, for grep.

use regex::Regex;
use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};

use crate::analyze::Analyzer;
use crate::docs::Document;
use crate::{B, BOOSTS, Engine, Hit, K1, Line, grep_fields};

/// One document's count of a term, in one field
#[derive(Debug, Clone, Copy)]
struct Posting {
    /// The document's slot
    doc: u32,
    /// How many times the term is in the field
    tf: u32,
}

/// One field's inverted index
#[derive(Default)]
struct Field {
    /// Each term's postings, sorted by doc
    postings: HashMap<String, Vec<Posting>>,
    /// Each slot's length in terms, 0 for an empty slot
    lengths: Vec<u32>,
    /// The terms in this field over every live document
    total: u64,
}

/// An in-house BM25 index over a project's documents
pub struct InHouse {
    /// The analyzer documents and queries are split by
    analyzer: Analyzer,
    /// Each field's index: title, description, body
    fields: [Field; 3],
    /// Each slot's document, kept for grep, or `None` once replaced or removed
    docs: Vec<Option<Document>>,
    /// Each live document's slot, by its link
    slots: HashMap<String, u32>,
}

/// A document's score while a query's best are picked
#[derive(Debug, Clone, Copy, PartialEq)]
struct Scored {
    /// Its score
    score: f32,
    /// Its slot
    doc: u32,
}

impl Eq for Scored {}

impl Ord for Scored {
    /// Higher scores first, then earlier slots, as tantivy breaks ties by address
    ///
    /// # Arguments
    ///
    /// * `other` - The score to compare with
    fn cmp(&self, other: &Self) -> Ordering {
        self.score
            .total_cmp(&other.score)
            .then_with(|| other.doc.cmp(&self.doc))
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

impl InHouse {
    /// An empty index
    pub fn new() -> Self {
        InHouse {
            analyzer: Analyzer::default(),
            fields: Default::default(),
            docs: Vec::new(),
            slots: HashMap::new(),
        }
    }

    /// How many documents are live
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether no document is live
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Adds a document in a new slot, after taking out any with its link
    ///
    /// # Arguments
    ///
    /// * `doc` - The document to add
    pub fn add(&mut self, doc: Document) {
        // a document with this link already is taken out first
        self.remove(&doc.link);
        let slot = self.docs.len() as u32;
        // count each field's terms, then post them
        for (field, text) in self.fields.iter_mut().zip(doc.fields()) {
            let mut counts: HashMap<String, u32> = HashMap::new();
            let mut length = 0;
            self.analyzer.each(text, |term, _, _| {
                length += 1;
                match counts.get_mut(term) {
                    Some(count) => *count += 1,
                    None => {
                        counts.insert(term.to_string(), 1);
                    }
                }
            });
            for (term, tf) in counts {
                field
                    .postings
                    .entry(term)
                    .or_default()
                    .push(Posting { doc: slot, tf });
            }
            field.lengths.push(length);
            field.total += u64::from(length);
        }
        // keep its text, and find its slot by its link
        self.slots.insert(doc.link.clone(), slot);
        self.docs.push(Some(doc));
    }

    /// Takes out the document with a link, tombstoning its slot, if there is one
    ///
    /// # Arguments
    ///
    /// * `link` - The document's link
    pub fn remove(&mut self, link: &str) -> bool {
        // find its slot, else there is nothing to take out
        let Some(slot) = self.slots.remove(link) else {
            return false;
        };
        let doc = self.docs[slot as usize].take().expect("a live slot");
        // take its postings out of each field, by the terms its text holds
        for (field, text) in self.fields.iter_mut().zip(doc.fields()) {
            for term in self.analyzer.unique_terms(text) {
                let Some(postings) = field.postings.get_mut(&term) else {
                    continue;
                };
                // postings are sorted by doc, so its posting is found by a search
                if let Ok(at) = postings.binary_search_by_key(&slot, |posting| posting.doc) {
                    postings.remove(at);
                }
                if postings.is_empty() {
                    field.postings.remove(&term);
                }
            }
            field.total -= u64::from(field.lengths[slot as usize]);
            field.lengths[slot as usize] = 0;
        }
        true
    }

    /// Each document's text, for grep: its link and its fields
    pub fn texts(&self) -> impl Iterator<Item = &Document> {
        self.docs.iter().flatten()
    }
}

impl Default for InHouse {
    /// An empty index
    fn default() -> Self {
        InHouse::new()
    }
}

impl Engine for InHouse {
    const NAME: &'static str = "In-house BM25";

    /// Indexes a project's documents, each in turn
    ///
    /// # Arguments
    ///
    /// * `docs` - The documents to index
    fn build(docs: &[Document]) -> anyhow::Result<Self> {
        // add each document in order
        let mut index = InHouse::new();
        for doc in docs {
            index.add(doc.clone());
        }
        Ok(index)
    }

    /// The best hits for a query: Σ terms Σ fields boost × BM25, best first
    ///
    /// # Arguments
    ///
    /// * `query` - The query's text
    /// * `limit` - How many hits to return at most
    fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Hit>> {
        // one score for each slot, summed over the query's terms and the fields holding them
        let docs = self.len() as f32;
        let mut scores = vec![0f32; self.docs.len()];
        for term in self.analyzer.unique_terms(query) {
            for (field, boost) in self.fields.iter().zip(BOOSTS) {
                let Some(postings) = field.postings.get(&term) else {
                    continue;
                };
                // tantivy's idf and the field's average length over every live document
                let df = postings.len() as f32;
                let idf = (1.0 + (docs - df + 0.5) / (df + 0.5)).ln();
                let average = field.total as f32 / docs;
                let weight = boost * idf * (1.0 + K1);
                for posting in postings {
                    let length = field.lengths[posting.doc as usize] as f32;
                    let norm = K1 * (1.0 - B + B * length / average);
                    let tf = posting.tf as f32;
                    scores[posting.doc as usize] += weight * tf / (tf + norm);
                }
            }
        }
        // keep the best by a min-heap no larger than the limit
        let mut best: BinaryHeap<Reverse<Scored>> = BinaryHeap::with_capacity(limit + 1);
        for (doc, score) in scores.into_iter().enumerate() {
            if score <= 0.0 {
                continue;
            }
            let scored = Scored {
                score,
                doc: doc as u32,
            };
            if best.len() < limit {
                best.push(Reverse(scored));
            } else if best.peek().is_some_and(|Reverse(worst)| scored > *worst) {
                best.pop();
                best.push(Reverse(scored));
            }
        }
        // best first, each by its link
        let mut best: Vec<Scored> = best.into_iter().map(|Reverse(scored)| scored).collect();
        best.sort_by(|a, b| b.cmp(a));
        Ok(best
            .into_iter()
            .map(|scored| Hit {
                link: self.docs[scored.doc as usize]
                    .as_ref()
                    .expect("a scored slot is live")
                    .link
                    .clone(),
                score: scored.score,
            })
            .collect())
    }

    /// Replaces the document with this one's link, at once
    ///
    /// # Arguments
    ///
    /// * `doc` - The document as it now is
    fn replace(&mut self, doc: Document) -> anyhow::Result<()> {
        // adding takes out the old one first
        self.add(doc);
        Ok(())
    }

    /// Every line of every live document a pattern matches, over the text it keeps
    ///
    /// # Arguments
    ///
    /// * `pattern` - The pattern to match each line against
    fn grep(&self, pattern: &Regex) -> anyhow::Result<Vec<Line>> {
        // match each live document's lines in slot order
        let mut found = Vec::new();
        for doc in self.texts() {
            grep_fields(&doc.link, doc.fields(), pattern, &mut found);
        }
        Ok(found)
    }
}
