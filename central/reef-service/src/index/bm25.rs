//! An in-house BM25 over an inverted index, per field, as X7's spike priced it
//!
//! Each field (title, description, body) has its own postings, `(slot, tf)` sorted by slot, and
//! its own lengths, so each has its own idf and average length, as tantivy keeps them. A query's
//! score for a document is the sum, over its terms and the fields holding them, of the field's
//! boost times BM25 (k1 1.2, b 0.75, tantivy's idf). Lengths are kept exact, where tantivy
//! rounds a length above 40 terms to one of 256 steps.
//!
//! A document is keyed by its scope and its link, and replaced with every other document of its
//! source at once: the old ones' postings are taken out (their slots tombstoned) and the new ones
//! added at the end, so postings stay sorted by slot and the statistics stay exact. Once the
//! tombstones outnumber the live documents, the live ones are added again into fresh slots, so a
//! long-lived index's slots don't grow with every write. Each document is kept whole, for the
//! hits it names and for grep (C172).

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};

use super::analyze::Analyzer;
use super::documents::{Document, Kind, Scope, Source};

/// Each field's boost, title over description over body
pub const BOOSTS: [f32; 3] = [3.0, 2.0, 1.0];

/// BM25's term saturation, tantivy's
pub const K1: f32 = 1.2;

/// BM25's length normalization, tantivy's
pub const B: f32 = 0.75;

/// How many tombstoned slots an index keeps before it compacts, whatever its size
const COMPACT_FLOOR: usize = 1_024;

/// One document's count of a term, in one field
#[derive(Debug, Clone, Copy)]
struct Posting {
    /// The document's slot
    slot: u32,
    /// How many times the term is in the field
    tf: u32,
}

/// One field's inverted index
#[derive(Default)]
struct Field {
    /// Each term's postings, sorted by slot
    postings: HashMap<String, Vec<Posting>>,
    /// Each slot's length in terms, 0 for an empty slot
    lengths: Vec<u32>,
    /// The terms in this field over every live document
    total: u64,
}

/// One hit of a search
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// Where its document is kept
    pub scope: Scope,
    /// Its document's link, which the hit leads with
    pub link: String,
    /// What its document is
    pub kind: Kind,
    /// Its document's title
    pub title: String,
    /// Its score
    pub score: f32,
}

/// A document's score while a query's best are picked
#[derive(Debug, Clone, Copy, PartialEq)]
struct Scored {
    /// Its score
    score: f32,
    /// Its slot
    slot: u32,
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
            .then_with(|| other.slot.cmp(&self.slot))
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

/// A BM25 index over a project's documents
pub struct Bm25 {
    /// The analyzer documents and queries are split by
    analyzer: Analyzer,
    /// Each field's index: title, description, body
    fields: [Field; 3],
    /// Each slot's document, or `None` once it was replaced or removed
    docs: Vec<Option<Document>>,
    /// Each live document's slot, by its scope and link
    slots: HashMap<(Scope, String), u32>,
    /// The links of each source's live documents, by the source's scope and the source
    sources: HashMap<(Scope, Source), Vec<String>>,
    /// How many slots are tombstoned
    dead: usize,
}

impl Default for Bm25 {
    /// An empty index
    fn default() -> Self {
        Bm25::new()
    }
}

impl Bm25 {
    /// An empty index, its text split as knowledge is
    pub fn new() -> Self {
        Bm25::new_with(Analyzer::default())
    }

    /// An empty index, its text split by an analyzer, such as code's (C206)
    ///
    /// # Arguments
    ///
    /// * `analyzer` - The analyzer documents and queries are split by
    pub fn new_with(analyzer: Analyzer) -> Self {
        Bm25 {
            analyzer,
            fields: Default::default(),
            docs: Vec::new(),
            slots: HashMap::new(),
            sources: HashMap::new(),
            dead: 0,
        }
    }

    /// An index of these documents, each added in turn, their text split as knowledge is
    ///
    /// # Arguments
    ///
    /// * `docs` - The documents to index
    pub fn build<I: IntoIterator<Item = Document>>(docs: I) -> Self {
        Bm25::build_with(Analyzer::default(), docs)
    }

    /// An index of these documents, each added in turn, their text split by an analyzer, such
    /// as code's (C206)
    ///
    /// # Arguments
    ///
    /// * `analyzer` - The analyzer documents and queries are split by
    /// * `docs` - The documents to index
    pub fn build_with<I: IntoIterator<Item = Document>>(analyzer: Analyzer, docs: I) -> Self {
        // add each document in order
        let mut index = Bm25::new_with(analyzer);
        for doc in docs {
            index.add(doc);
        }
        index
    }

    /// The analyzer its documents and queries are split by, which a snippet finds its words by
    pub fn analyzer(&self) -> &Analyzer {
        &self.analyzer
    }

    /// How many documents are live
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether no document is live
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// How many slots the index holds, live or tombstoned
    pub fn slots(&self) -> usize {
        self.docs.len()
    }

    /// Every live document, in slot order
    pub fn documents(&self) -> impl Iterator<Item = &Document> {
        self.docs.iter().flatten()
    }

    /// Whether a source has any live document in a scope
    ///
    /// # Arguments
    ///
    /// * `scope` - Where the source is kept
    /// * `source` - The source
    pub fn has_source(&self, scope: &Scope, source: &Source) -> bool {
        self.sources.contains_key(&(scope.clone(), source.clone()))
    }

    /// A live document, by its scope and link
    ///
    /// # Arguments
    ///
    /// * `scope` - Where it is kept
    /// * `link` - Its link
    pub fn document(&self, scope: &Scope, link: &str) -> Option<&Document> {
        self.slots
            .get(&(scope.clone(), link.to_string()))
            .and_then(|slot| self.docs[*slot as usize].as_ref())
    }

    /// The links of a source's live documents in a scope
    ///
    /// # Arguments
    ///
    /// * `scope` - Where the source is kept
    /// * `source` - The source
    pub fn links_of(&self, scope: &Scope, source: &Source) -> Vec<String> {
        self.sources
            .get(&(scope.clone(), source.clone()))
            .cloned()
            .unwrap_or_default()
    }

    /// The links of every live document of a scope
    ///
    /// # Arguments
    ///
    /// * `scope` - The scope
    pub fn scope_links(&self, scope: &Scope) -> Vec<String> {
        self.sources
            .iter()
            .filter(|((kept, _), _)| kept == scope)
            .flat_map(|(_, links)| links.iter().cloned())
            .collect()
    }

    /// Replaces every document a source made in a scope with the ones it makes now, which may be
    /// none
    ///
    /// # Arguments
    ///
    /// * `scope` - Where the source is kept
    /// * `source` - The source
    /// * `docs` - Its documents as they now are, each of that scope and source
    pub fn replace_source(&mut self, scope: &Scope, source: &Source, docs: Vec<Document>) {
        // take out what it made before, then add what it makes now
        self.take_source(scope, source);
        for doc in docs {
            debug_assert!(&doc.scope == scope && &doc.source == source);
            self.add(doc);
        }
        self.compact_if_due();
    }

    /// Takes out every document a source made in a scope
    ///
    /// # Arguments
    ///
    /// * `scope` - Where the source is kept
    /// * `source` - The source
    pub fn remove_source(&mut self, scope: &Scope, source: &Source) {
        // take its documents out, then compact if the tombstones now outnumber the living
        self.take_source(scope, source);
        self.compact_if_due();
    }

    /// Takes out every document of a scope, such as a plan's or a user's own
    ///
    /// # Arguments
    ///
    /// * `scope` - The scope to empty
    pub fn remove_scope(&mut self, scope: &Scope) {
        // empty it, then compact if the tombstones now outnumber the living
        self.take_scope(scope);
        self.compact_if_due();
    }

    /// Replaces every document of a scope with the ones it holds now, such as a plan's after a
    /// whole plan was written
    ///
    /// # Arguments
    ///
    /// * `scope` - The scope to replace
    /// * `docs` - Its documents as they now are, each of that scope
    pub fn replace_scope(&mut self, scope: &Scope, docs: Vec<Document>) {
        // take out what it held before, then add what it holds now
        self.take_scope(scope);
        for doc in docs {
            debug_assert!(&doc.scope == scope);
            self.add(doc);
        }
        self.compact_if_due();
    }

    /// The best hits for a query among the documents `keep` keeps: Σ terms Σ fields boost ×
    /// BM25, best first
    ///
    /// Every live document counts toward each term's idf and each field's average length,
    /// whether `keep` keeps it or not, so a filter changes which documents are returned and
    /// never their scores.
    ///
    /// # Arguments
    ///
    /// * `query` - The query's text
    /// * `limit` - How many hits to return at most
    /// * `keep` - Whether a document may be a hit
    pub fn search<F: Fn(&Document) -> bool>(&self, query: &str, limit: usize, keep: F) -> Vec<Hit> {
        // each of the best documents by its link and title
        self.ranked(query, limit, keep)
            .into_iter()
            .map(|(doc, score)| Hit {
                scope: doc.scope.clone(),
                link: doc.link.clone(),
                kind: doc.kind,
                title: doc.title.clone(),
                score,
            })
            .collect()
    }

    /// The best documents for a query among those `keep` keeps, each with its score, best first,
    /// as [`search`](Bm25::search) ranks them
    ///
    /// # Arguments
    ///
    /// * `query` - The query's text
    /// * `limit` - How many documents to return at most
    /// * `keep` - Whether a document may be a hit
    pub fn ranked<F: Fn(&Document) -> bool>(
        &self,
        query: &str,
        limit: usize,
        keep: F,
    ) -> Vec<(&Document, f32)> {
        // nothing to find in an empty index, nor anything to return for no hits
        if self.is_empty() || limit == 0 {
            return Vec::new();
        }
        // one score for each slot, summed over the query's terms and the fields holding them
        let live = self.len() as f32;
        let mut scores = vec![0f32; self.docs.len()];
        for term in self.analyzer.unique_terms(query) {
            for (field, boost) in self.fields.iter().zip(BOOSTS) {
                let Some(postings) = field.postings.get(&term) else {
                    continue;
                };
                // tantivy's idf and the field's average length over every live document
                let df = postings.len() as f32;
                let idf = (1.0 + (live - df + 0.5) / (df + 0.5)).ln();
                let average = field.total as f32 / live;
                let weight = boost * idf * (1.0 + K1);
                for posting in postings {
                    let length = field.lengths[posting.slot as usize] as f32;
                    let norm = K1 * (1.0 - B + B * length / average);
                    let tf = posting.tf as f32;
                    scores[posting.slot as usize] += weight * tf / (tf + norm);
                }
            }
        }
        // keep the best the filter allows by a min-heap no larger than the limit
        let mut best: BinaryHeap<Reverse<Scored>> = BinaryHeap::with_capacity(limit + 1);
        for (slot, score) in scores.into_iter().enumerate() {
            if score <= 0.0 {
                continue;
            }
            let scored = Scored {
                score,
                slot: slot as u32,
            };
            // a document only scores if it is live, but the filter is asked only of a contender
            let contends =
                best.len() < limit || best.peek().is_some_and(|Reverse(worst)| scored > *worst);
            if !contends || !self.docs[slot].as_ref().is_some_and(&keep) {
                continue;
            }
            if best.len() == limit {
                best.pop();
            }
            best.push(Reverse(scored));
        }
        // best first, each with its document
        let mut best: Vec<Scored> = best.into_iter().map(|Reverse(scored)| scored).collect();
        best.sort_by(|a, b| b.cmp(a));
        best.into_iter()
            .filter_map(|scored| {
                self.docs[scored.slot as usize]
                    .as_ref()
                    .map(|doc| (doc, scored.score))
            })
            .collect()
    }

    /// Adds a document in a new slot, after taking out any of its scope and link
    ///
    /// # Arguments
    ///
    /// * `doc` - The document to add
    fn add(&mut self, doc: Document) {
        // a document of this scope and link already is taken out first
        let key = (doc.scope.clone(), doc.link.clone());
        if let Some(slot) = self.slots.get(&key).copied() {
            self.take_slot(slot);
        }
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
                    .push(Posting { slot, tf });
            }
            field.lengths.push(length);
            field.total += u64::from(length);
        }
        // find it by its key, and among its source's documents
        self.sources
            .entry((doc.scope.clone(), doc.source.clone()))
            .or_default()
            .push(doc.link.clone());
        self.slots.insert(key, slot);
        self.docs.push(Some(doc));
    }

    /// Takes out every document a source made in a scope, without compacting
    ///
    /// # Arguments
    ///
    /// * `scope` - Where the source is kept
    /// * `source` - The source
    fn take_source(&mut self, scope: &Scope, source: &Source) {
        // the source's links, each found by its key
        let Some(links) = self.sources.remove(&(scope.clone(), source.clone())) else {
            return;
        };
        for link in links {
            if let Some(slot) = self.slots.get(&(scope.clone(), link)).copied() {
                self.take_slot(slot);
            }
        }
    }

    /// Takes out every document of a scope, without compacting
    ///
    /// # Arguments
    ///
    /// * `scope` - The scope to empty
    fn take_scope(&mut self, scope: &Scope) {
        // every source of the scope, then each source's documents
        let sources: Vec<Source> = self
            .sources
            .keys()
            .filter(|(kept, _)| kept == scope)
            .map(|(_, source)| source.clone())
            .collect();
        for source in sources {
            self.take_source(scope, &source);
        }
    }

    /// Takes the live document in a slot out, tombstoning the slot
    ///
    /// # Arguments
    ///
    /// * `slot` - The document's slot
    fn take_slot(&mut self, slot: u32) {
        // an empty slot has nothing to take out
        let Some(doc) = self.docs[slot as usize].take() else {
            return;
        };
        self.dead += 1;
        self.slots.remove(&(doc.scope.clone(), doc.link.clone()));
        // and it leaves its source's links, the source with it once it has none
        let source = (doc.scope.clone(), doc.source.clone());
        if let Some(links) = self.sources.get_mut(&source) {
            links.retain(|link| link != &doc.link);
            if links.is_empty() {
                self.sources.remove(&source);
            }
        }
        // take its postings out of each field, by the terms its text holds
        for (field, text) in self.fields.iter_mut().zip(doc.fields()) {
            for term in self.analyzer.unique_terms(text) {
                let Some(postings) = field.postings.get_mut(&term) else {
                    continue;
                };
                // postings are sorted by slot, so its posting is found by a search
                if let Ok(at) = postings.binary_search_by_key(&slot, |posting| posting.slot) {
                    postings.remove(at);
                }
                if postings.is_empty() {
                    field.postings.remove(&term);
                }
            }
            field.total -= u64::from(field.lengths[slot as usize]);
            field.lengths[slot as usize] = 0;
        }
    }

    /// Adds every live document again into fresh slots, in the order they were in, once the
    /// tombstones outnumber the live documents and the floor
    fn compact_if_due(&mut self) {
        // only once the tombstones are both many and most of the slots
        if self.dead < COMPACT_FLOOR || self.dead <= self.len() {
            return;
        }
        // the live documents in slot order, so ties still break as they did
        let docs: Vec<Document> = std::mem::take(&mut self.docs)
            .into_iter()
            .flatten()
            .collect();
        *self = Bm25::build_with(self.analyzer, docs);
    }
}

#[cfg(test)]
mod tests {
    use super::{Bm25, COMPACT_FLOOR, Hit};
    use crate::index::documents::{Document, Facets, Kind, Scope, Source};

    /// A note's document in a plan's scope
    ///
    /// # Arguments
    ///
    /// * `name` - The note's name, its title
    /// * `body` - Its body
    fn note(name: &str, body: &str) -> Document {
        Document {
            scope: Scope::Plan("central".to_string()),
            source: Source::Note(name.to_string()),
            link: format!("note:{name}"),
            kind: Kind::Note,
            title: name.to_string(),
            description: String::new(),
            body: body.to_string(),
            facets: Facets::default(),
        }
    }

    /// The links of a query's hits, best first
    ///
    /// # Arguments
    ///
    /// * `index` - The index to search
    /// * `query` - The query
    fn links(index: &Bm25, query: &str) -> Vec<String> {
        index
            .search(query, 10, |_| true)
            .into_iter()
            .map(|hit| hit.link)
            .collect()
    }

    /// A title outranks a body, inflected forms match, and a filter only leaves documents out
    #[test]
    fn titles_outrank_bodies_and_filters_leave_out() {
        let index = Bm25::build([
            note("rows", "nothing of note"),
            note("other", "rows go out together, and rows are slow"),
            note("third", "the decisions were kept"),
        ]);
        // the title's term first, then the body's
        assert_eq!(links(&index, "row"), vec!["note:rows", "note:other"]);
        // "decision" finds "decisions"
        assert_eq!(links(&index, "decision"), vec!["note:third"]);
        // a filter leaves a hit out, and leaves the others' scores as they were
        let all = index.search("rows", 10, |_| true);
        let kept = index.search("rows", 10, |doc| doc.link != "note:rows");
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0], all[1]);
        // no terms, no hits
        assert!(links(&index, "zebra").is_empty());
    }

    /// A source replaced is found by its new text at once, and no longer by its old; removed,
    /// it is found by neither
    #[test]
    fn replacing_and_removing_a_source() {
        let mut index = Bm25::build([note("rows", "alpha"), note("other", "beta")]);
        let scope = Scope::Plan("central".to_string());
        let source = Source::Note("rows".to_string());
        // its new text found, its old not, and still one document
        index.replace_source(&scope, &source, vec![note("rows", "gamma")]);
        assert_eq!(links(&index, "gamma"), vec!["note:rows"]);
        assert!(links(&index, "alpha").is_empty());
        assert_eq!(index.len(), 2);
        // removed, found by nothing
        index.remove_source(&scope, &source);
        assert!(links(&index, "gamma").is_empty());
        assert!(!index.has_source(&scope, &source));
        assert_eq!(index.len(), 1);
        // a whole scope emptied
        index.remove_scope(&scope);
        assert!(index.is_empty());
    }

    /// Compaction drops the tombstones and keeps every hit, its score and its place
    #[test]
    fn compaction_keeps_every_hit() {
        let mut index = Bm25::build([
            note("rows", "rows rows"),
            note("other", "rows once"),
            note("third", "rows and more words"),
        ]);
        let scope = Scope::Plan("central".to_string());
        let before: Vec<Hit> = index.search("rows", 10, |_| true);
        // rewrite one note until the tombstones pass the floor and outnumber the living
        let source = Source::Note("churn".to_string());
        for round in 0..=COMPACT_FLOOR {
            let text = format!("churn {round}");
            index.replace_source(&scope, &source, vec![note("churn", &text)]);
        }
        index.remove_source(&scope, &source);
        // compacted along the way: far fewer slots than writes, and the same hits, scores and
        // order once the churn is gone
        assert_eq!(index.len(), 3);
        assert!(index.slots() < 10, "{} slots", index.slots());
        assert_eq!(index.search("rows", 10, |_| true), before);
    }
}
