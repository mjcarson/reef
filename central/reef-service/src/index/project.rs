//! A project's index: its documents' BM25, and their vectors once they are embedded (C178)
//!
//! Every write's documents go through here, so the vectors follow BM25's documents. A document
//! put is queued to be embedded, which the service's worker does apart from the write, judging it
//! by its text's hash, so one written again with the same text embeds nothing. A document taken
//! out drops its vectors at once, so a search never finds what is gone, and is queued for its
//! kept row's removal. Until the worker has read a project's kept vectors from the store, the
//! index has none, and a search ranks by BM25 alone.

use std::collections::{BTreeSet, HashMap};

use super::analyze::Analyzer;
use super::bm25::Bm25;
use super::documents::{Document, Scope, Source};
use super::vectors::Vectors;

/// A document's scope and link, its key in both BM25 and the vectors
pub type Key = (Scope, String);

/// A project's index
#[derive(Default)]
pub struct Index {
    /// Its documents, ranked by BM25
    bm25: Bm25,
    /// Their vectors, once the worker has read the kept ones, or `None` before
    vectors: Option<Vectors>,
    /// The documents put since the worker last looked, to be embedded if their text changed
    pending: BTreeSet<Key>,
    /// The documents taken out since the worker last looked, whose kept rows go
    gone: BTreeSet<Key>,
    /// The vectors of the documents taken out since the worker last looked, by their text's
    /// hash, which a document of the same text put meanwhile takes, such as a node moved
    lent: HashMap<u64, Vec<f32>>,
}

impl Index {
    /// An index of these documents, none embedded yet, each queued to be
    ///
    /// # Arguments
    ///
    /// * `docs` - The documents to index
    pub fn build(docs: Vec<Document>) -> Self {
        Index::build_with(Analyzer::default(), docs)
    }

    /// An index of a branch's items, split as code is, none embedded yet, each queued to be
    /// (C206)
    ///
    /// # Arguments
    ///
    /// * `docs` - The items' documents
    pub fn build_code(docs: Vec<Document>) -> Self {
        Index::build_with(Analyzer::code(), docs)
    }

    /// An index of these documents, split by an analyzer, none embedded yet, each queued to be
    ///
    /// # Arguments
    ///
    /// * `analyzer` - The analyzer documents and queries are split by
    /// * `docs` - The documents to index
    fn build_with(analyzer: Analyzer, docs: Vec<Document>) -> Self {
        // every document is to be judged against the kept vectors once they are read
        let pending = docs
            .iter()
            .map(|doc| (doc.scope.clone(), doc.link.clone()))
            .collect();
        Index {
            bm25: Bm25::build_with(analyzer, docs),
            vectors: None,
            pending,
            gone: BTreeSet::new(),
            lent: HashMap::new(),
        }
    }

    /// Its documents' BM25, which grep and BM25's ranking read
    pub fn bm25(&self) -> &Bm25 {
        &self.bm25
    }

    /// Its documents' vectors, if the kept ones have been read
    pub fn vectors(&self) -> Option<&Vectors> {
        self.vectors.as_ref()
    }

    /// Its documents' vectors to change, if the kept ones have been read
    pub fn vectors_mut(&mut self) -> Option<&mut Vectors> {
        self.vectors.as_mut()
    }

    /// Whether the kept vectors have been read, so a search may rank by meaning too
    pub fn is_loaded(&self) -> bool {
        self.vectors.is_some()
    }

    /// Whether any document is waiting to be judged, or any row to be dropped
    pub fn has_work(&self) -> bool {
        !self.pending.is_empty() || !self.gone.is_empty() || self.vectors.is_none()
    }

    /// The documents queued to be judged, in key order, which embedding's progress counts (C207)
    pub fn pending(&self) -> impl Iterator<Item = &Key> {
        self.pending.iter()
    }

    /// Sets the vectors read from the store, which the documents still queued are judged against
    ///
    /// # Arguments
    ///
    /// * `vectors` - The kept vectors of live documents whose text they were cut from is theirs
    /// * `stale` - The documents to embed: those with no kept vectors, or vectors of another text
    /// * `orphans` - The kept rows of documents the index doesn't hold
    pub fn load(&mut self, vectors: Vectors, stale: Vec<Key>, orphans: Vec<Key>) {
        // a document written since the read is queued already, and judged again by its hash
        self.vectors = Some(vectors);
        self.pending.extend(stale);
        self.gone.extend(orphans);
    }

    /// Takes up to this many documents queued to be judged, in key order
    ///
    /// # Arguments
    ///
    /// * `limit` - How many to take at most
    pub fn take_pending(&mut self, limit: usize) -> Vec<Key> {
        let mut taken = Vec::with_capacity(limit.min(self.pending.len()));
        while taken.len() < limit {
            match self.pending.pop_first() {
                Some(key) => taken.push(key),
                None => break,
            }
        }
        taken
    }

    /// Queues documents to be judged again, such as those a failed embedding left
    ///
    /// # Arguments
    ///
    /// * `keys` - The documents' keys
    pub fn requeue(&mut self, keys: Vec<Key>) {
        self.pending.extend(keys);
    }

    /// Takes every document whose kept row is to go, and lets go of the vectors they lent
    pub fn take_gone(&mut self) -> Vec<Key> {
        self.lent.clear();
        std::mem::take(&mut self.gone).into_iter().collect()
    }

    /// Lets go of the documents taken out since the worker last looked, answering the hashes of
    /// the vectors they lent, whose kept rows may go once no document holds them, as a code
    /// index's rows are kept by hash alone (C206)
    pub fn take_lent(&mut self) -> Vec<u64> {
        self.gone.clear();
        std::mem::take(&mut self.lent).into_keys().collect()
    }

    /// The hashes of the texts its live documents' vectors are of, and those of the vectors
    /// lent by documents taken out since the worker last looked (C206)
    pub fn held_hashes(&self) -> impl Iterator<Item = u64> + '_ {
        self.lent
            .keys()
            .copied()
            .chain(self.vectors.iter().flat_map(|vectors| vectors.hashes()))
    }

    /// Whether a live document's vectors, or those of one taken out since the worker last
    /// looked, are of a text of this hash (C206)
    ///
    /// # Arguments
    ///
    /// * `hash` - The text's hash
    pub fn holds(&self, hash: u64) -> bool {
        self.lent.contains_key(&hash)
            || self
                .vectors
                .as_ref()
                .is_some_and(|vectors| vectors.holds(hash))
    }

    /// The vectors of a text of this hash: a live document's, or one taken out since the worker
    /// last looked
    ///
    /// # Arguments
    ///
    /// * `hash` - The text's hash
    pub fn of_hash(&self, hash: u64) -> Option<&[f32]> {
        self.vectors
            .as_ref()
            .and_then(|vectors| vectors.of_hash(hash))
            .or_else(|| self.lent.get(&hash).map(Vec::as_slice))
    }

    /// Whether a source has any live document in a scope
    ///
    /// # Arguments
    ///
    /// * `scope` - Where the source is kept
    /// * `source` - The source
    pub fn has_source(&self, scope: &Scope, source: &Source) -> bool {
        self.bm25.has_source(scope, source)
    }

    /// Replaces every document a source made in a scope with the ones it makes now
    ///
    /// # Arguments
    ///
    /// * `scope` - Where the source is kept
    /// * `source` - The source
    /// * `docs` - Its documents as they now are
    pub fn replace_source(&mut self, scope: &Scope, source: &Source, docs: Vec<Document>) {
        // what it made before and now, so the links it no longer makes drop their vectors
        let before = self.bm25.links_of(scope, source);
        let after: Vec<String> = docs.iter().map(|doc| doc.link.clone()).collect();
        self.bm25.replace_source(scope, source, docs);
        self.follow(scope, before, after);
    }

    /// Takes out every document a source made in a scope
    ///
    /// # Arguments
    ///
    /// * `scope` - Where the source is kept
    /// * `source` - The source
    pub fn remove_source(&mut self, scope: &Scope, source: &Source) {
        let before = self.bm25.links_of(scope, source);
        self.bm25.remove_source(scope, source);
        self.follow(scope, before, Vec::new());
    }

    /// Replaces every document of a scope with the ones it holds now
    ///
    /// # Arguments
    ///
    /// * `scope` - The scope to replace
    /// * `docs` - Its documents as they now are
    pub fn replace_scope(&mut self, scope: &Scope, docs: Vec<Document>) {
        let before = self.bm25.scope_links(scope);
        let after: Vec<String> = docs.iter().map(|doc| doc.link.clone()).collect();
        self.bm25.replace_scope(scope, docs);
        self.follow(scope, before, after);
    }

    /// Takes out every document of a scope
    ///
    /// # Arguments
    ///
    /// * `scope` - The scope to empty
    pub fn remove_scope(&mut self, scope: &Scope) {
        let before = self.bm25.scope_links(scope);
        self.bm25.remove_scope(scope);
        self.follow(scope, before, Vec::new());
    }

    /// Brings the vectors and the queues in step with a write's documents: each put is queued to
    /// be judged, and each taken out drops its vectors and is queued for its row's removal
    ///
    /// # Arguments
    ///
    /// * `scope` - Where the documents are kept
    /// * `before` - The links the write's sources made before it
    /// * `after` - The links they make now
    fn follow(&mut self, scope: &Scope, before: Vec<String>, after: Vec<String>) {
        let now: BTreeSet<&String> = after.iter().collect();
        for link in before.iter().filter(|link| !now.contains(link)) {
            let key = (scope.clone(), link.clone());
            if let Some(vectors) = self.vectors.as_mut() {
                // its vectors lent to a document of its text put meanwhile, then dropped
                if let (Some(hash), Some(kept)) = (vectors.hash_of(&key), vectors.get(&key)) {
                    self.lent.insert(hash, kept.to_vec());
                }
                vectors.remove(&key);
            }
            self.pending.remove(&key);
            self.gone.insert(key);
        }
        for link in after {
            let key = (scope.clone(), link);
            self.gone.remove(&key);
            self.pending.insert(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Index;
    use crate::index::documents::{Document, Facets, Kind, Scope, Source};
    use crate::index::vectors::Vectors;

    /// A plan's note's document
    ///
    /// # Arguments
    ///
    /// * `name` - The note's name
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

    /// A note's key
    ///
    /// # Arguments
    ///
    /// * `name` - The note's name
    fn key(name: &str) -> (Scope, String) {
        (Scope::Plan("central".to_string()), format!("note:{name}"))
    }

    /// Documents put are queued, documents taken out drop their vectors and queue their rows,
    /// and a scope written again keeps the vectors of what it still holds
    #[test]
    fn writes_queue_what_to_embed_and_drop() {
        let scope = Scope::Plan("central".to_string());
        let mut index = Index::build(vec![note("a", "one"), note("b", "two")]);
        // built: both queued, nothing loaded
        assert!(!index.is_loaded() && index.has_work());
        assert_eq!(index.take_pending(10), [key("a"), key("b")]);
        let mut vectors = Vectors::new(2);
        vectors.insert(key("a"), 1, &[1.0, 0.0]);
        vectors.insert(key("b"), 2, &[0.0, 1.0]);
        index.load(vectors, Vec::new(), Vec::new());
        assert!(index.is_loaded() && !index.has_work());
        // the scope written again without b: a is queued and keeps its vectors, b's go
        index.replace_scope(&scope, vec![note("a", "one")]);
        assert_eq!(index.take_pending(10), [key("a")]);
        assert_eq!(index.of_hash(2), Some(&[0.0, 1.0][..]));
        assert_eq!(index.take_gone(), [key("b")]);
        assert_eq!(index.of_hash(2), None);
        let vectors = index.vectors().unwrap();
        assert!(vectors.get(&key("a")).is_some() && vectors.get(&key("b")).is_none());
        // a note put back is queued again and its row no longer goes
        index.remove_source(&scope, &Source::Note("a".to_string()));
        index.replace_source(
            &scope,
            &Source::Note("a".to_string()),
            vec![note("a", "won")],
        );
        assert_eq!(index.take_pending(10), [key("a")]);
        assert!(index.take_gone().is_empty());
        assert!(index.bm25().document(&scope, "note:a").is_some());
    }
}
