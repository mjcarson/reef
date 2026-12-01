//! X7's spike: a project's knowledge searched by an in-house BM25 and by tantivy in RAM, priced
//!
//! Both engines index the same [`docs::Document`]s with the same [`analyze::Analyzer`] and score
//! them by the same BM25 over the same weighted fields, so what differs between them is the
//! engine alone: how long a build, a query, an update and a grep take, how much memory the index
//! holds, how long it compiles, and where each ranks the answer a query wants.

use regex::Regex;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

pub mod analyze;
pub mod bench;
pub mod docs;
#[cfg(feature = "fetch")]
pub mod fetch;
pub mod inhouse;
pub mod queries;
pub mod rank;
#[cfg(feature = "tantivy")]
pub mod tantivy_engine;

use docs::Document;

/// Each field's boost, title over description over body, as tantivy's `QueryParser` would be
/// given them
pub const BOOSTS: [f32; 3] = [3.0, 2.0, 1.0];

/// BM25's term saturation, tantivy's
pub const K1: f32 = 1.2;

/// BM25's length normalization, tantivy's
pub const B: f32 = 0.75;

/// How many hits a search returns
pub const LIMIT: usize = 10;

/// One hit of a search
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// The document's link
    pub link: String,
    /// Its score
    pub score: f32,
}

/// One line grep matched
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Line {
    /// The document's link
    pub link: String,
    /// The line's number in the document, from 1, over its title, description and body in turn
    pub number: usize,
}

/// A search engine over a project's documents
pub trait Engine: Sized {
    /// The engine's name, as the figures name it
    const NAME: &'static str;

    /// Indexes a project's documents
    ///
    /// # Arguments
    ///
    /// * `docs` - The documents to index
    fn build(docs: &[Document]) -> anyhow::Result<Self>;

    /// The best hits for a query, best first
    ///
    /// # Arguments
    ///
    /// * `query` - The query's text
    /// * `limit` - How many hits to return at most
    fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Hit>>;

    /// Replaces the document with this one's link, or adds it, so the next search sees it
    ///
    /// # Arguments
    ///
    /// * `doc` - The document as it now is
    fn replace(&mut self, doc: Document) -> anyhow::Result<()>;

    /// Every line of every document a pattern matches, as `reef grep` would find them
    ///
    /// # Arguments
    ///
    /// * `pattern` - The pattern to match each line against
    fn grep(&self, pattern: &Regex) -> anyhow::Result<Vec<Line>>;
}

/// Matches a document's lines against a pattern, numbering them over its fields in turn
///
/// # Arguments
///
/// * `link` - The document's link
/// * `fields` - Its title, description and body
/// * `pattern` - The pattern to match
/// * `found` - Where to add each line it matches
pub fn grep_fields(link: &str, fields: [&str; 3], pattern: &Regex, found: &mut Vec<Line>) {
    // number the lines across the fields, as one text
    let mut number = 0;
    for field in fields {
        for line in field.lines() {
            number += 1;
            // keep each matching line by its link and number
            if pattern.is_match(line) {
                found.push(Line {
                    link: link.to_string(),
                    number,
                });
            }
        }
    }
}

/// How many bytes are live on the heap, while [`Counting`] is the global allocator
static LIVE: AtomicUsize = AtomicUsize::new(0);

/// A global allocator that counts the bytes live on the heap, for an index's memory
///
/// The binary makes it its global allocator; tests leave the system's, and read 0.
pub struct Counting;

// SAFETY: every call goes on to the system allocator as given, and only the count is added
unsafe impl GlobalAlloc for Counting {
    /// Allocates through the system's allocator, counting what it hands out
    ///
    /// # Arguments
    ///
    /// * `layout` - The allocation's size and alignment
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's layout goes to the system allocator unchanged
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    /// Allocates zeroed memory through the system's allocator, counting what it hands out
    ///
    /// # Arguments
    ///
    /// * `layout` - The allocation's size and alignment
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's layout goes to the system allocator unchanged
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    /// Frees through the system's allocator, uncounting what it took back
    ///
    /// # Arguments
    ///
    /// * `ptr` - The allocation
    /// * `layout` - The size and alignment it was allocated with
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the pointer and layout are the caller's, from an allocation of ours
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
    }

    /// Reallocates through the system's allocator, moving the count by the change in size
    ///
    /// # Arguments
    ///
    /// * `ptr` - The allocation
    /// * `layout` - The size and alignment it was allocated with
    /// * `new_size` - Its new size
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the pointer and layout are the caller's, from an allocation of ours
        let moved = unsafe { System.realloc(ptr, layout, new_size) };
        if !moved.is_null() {
            LIVE.fetch_add(new_size, Ordering::Relaxed);
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        }
        moved
    }
}

/// How many bytes are live on the heap now, or 0 where [`Counting`] isn't the global allocator
pub fn live_bytes() -> usize {
    LIVE.load(Ordering::Relaxed)
}
