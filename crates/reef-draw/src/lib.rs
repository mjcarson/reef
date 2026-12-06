//! What reef's viewers draw a plan from.
//!
//! reef-view, the static mode's wasm viewer, and reef-app's Dioxus canvas draw the same boxes,
//! sidebar and charts, so everything that decides what they draw lives here, apart from either
//! one's DOM: how big each box is and where the layout puts it ([`Scene`]), the pan and zoom
//! ([`Camera`]), the search, the acceptance filter, the kinds muted, the Performance section's
//! charts, and the diagram and sidebar as markup, which reef-view writes into the page and the
//! canvas is checked against. It is pure, so it is tested natively.
//!
//! The `series` feature adds the time series charts the app's embedding page draws (`series`),
//! which reef-view leaves out.
//!
//! The plan is one graph it draws: any graph whose boxes give their own label, kind and state
//! ([`Boxes`]) is laid out, drawn and searched as the plan is (C193).
//!
//! The `web` feature adds what only a browser can do: read a doc's rendered page for the
//! sidebar, measure text in the view's font, play a cast in place, and expand a picture in a
//! pop-up ([`zoom`]).

pub mod accept;
pub mod boxes;
pub mod kinds;
pub mod markup;
pub mod perf;
// apart from reef-view's wasm, whose bundle a module more would change (C207)
#[cfg(any(test, feature = "series"))]
pub mod series;
mod view;
#[cfg(feature = "web")]
pub mod web;
pub mod zoom;

pub use accept::Filter;
pub use boxes::{Boxes, Pill, Row};
pub use kinds::KindFilter;
pub use markup::{BoxRows, BoxSize, RowLine};
pub use view::{
    Camera, MAX_K, MIN_K, Scene, groups_from_stored, groups_to_stored, plan_key, search,
    search_where, side_w_key,
};
