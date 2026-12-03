//! X10's spike: what a Rust code graph's call edges cost, three ways
//!
//! Every call site in a repo's fns is found by tree-sitter, then resolved to the repo's fns by
//! name matching, by name matching with rustdoc's resolved names, and by rust-analyzer's SCIP
//! index. A sample of sites judged by hand scores each way's precision and recall.

pub mod edges;
pub mod facts;
pub mod index;
pub mod resolve;
pub mod rustdoc;
pub mod sample;
pub mod scip;
pub mod score;
pub mod stdnames;
pub mod update;
