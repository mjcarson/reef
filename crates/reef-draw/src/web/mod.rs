//! What only a browser can do for a viewer: read a doc's rendered page for the sidebar, measure
//! text in the view's font, and play a cast in place

pub mod cast;
pub mod docs;
mod measure;

pub use measure::Measure;
