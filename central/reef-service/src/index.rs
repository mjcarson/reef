//! A project's knowledge, indexed for search (C170)
//!
//! Shoal can't search text, and reef reads it by known partitions only, so the index is the
//! service's own, in memory, one per project ([`Service::search`](crate::Service::search)). It
//! holds a document for each thing a search hit should open ([`documents`]): each plan's nodes,
//! page sections, *Design choices* bullets, session decisions and notes, the project's pages and
//! notes, and every user's own notes, each kept under its [`Scope`]. X7 priced an in-house BM25
//! against tantivy and chose the in-house one ([`bm25`]): it ranks as tantivy does, answers
//! faster, updates in place in microseconds, and adds no engine to reef-serve. Text is split by
//! one [`analyze::Analyzer`], lowercased and stemmed by English Snowball.

pub mod analyze;
pub mod bm25;
pub mod documents;

pub use analyze::Analyzer;
pub use bm25::{Bm25, Hit};
pub use documents::{Document, Facets, Kind, Scope, Source};
