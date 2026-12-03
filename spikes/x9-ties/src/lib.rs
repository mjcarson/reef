//! X9's spike: which code changes should flag a doc tied to code
//!
//! It writes ties by hand for the items this repo's docs name, replays the repo's history over
//! them, and counts how often each trigger (any change to the item's file, to its tokens, or to
//! its signature) would flag them, for a sample judged by hand.

pub mod candidates;
pub mod docs;
pub mod git;
pub mod items;
pub mod paths;
pub mod replay;
pub mod sample;
pub mod score;
