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
//!
//! A search ([`query`], C171) is scoped as a read is and filtered by scope, node kind, status and
//! note type, and each hit carries a [`snippet`] of its text around the words it matched.
//!
//! [`grep`] (C172) matches a pattern line by line against the same documents' written text, as
//! ripgrep matches a file's lines, scoped and filtered as a search is.
//!
//! Each document's windows are kept as [`vectors`] too, once embedded (C178), beside its BM25 in
//! the project's [`Index`], and a search fuses the two rankings ([`fuse`]), so a document asked
//! for in other words than its own is found by meaning.
//!
//! Code is indexed apart (C206): each branch's head's items are the documents of an [`Index`] of
//! their own ([`code`]), split with camel-case names' parts, and searched only when asked.

pub mod analyze;
pub mod bm25;
pub mod code;
pub mod documents;
pub mod fuse;
pub mod grep;
pub mod project;
pub mod query;
pub mod snippet;
pub mod vectors;

pub use analyze::Analyzer;
pub use bm25::{Bm25, Hit};
pub use documents::{Document, Facets, Kind, Scope, Source};
pub use project::{Index, Key};
pub use query::Filter;
pub use vectors::Vectors;
