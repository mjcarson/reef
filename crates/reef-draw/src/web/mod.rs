//! What only a browser can do for a viewer: read a doc's rendered page for the sidebar, measure
//! text in the view's font, play a cast in place, and expand a picture in a pop-up

pub mod cast;
pub mod docs;
mod measure;
pub mod zoom;

pub use measure::Measure;
