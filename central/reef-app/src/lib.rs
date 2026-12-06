//! reef's UI: a Dioxus 0.7 fullstack app on axum
//!
//! Its front page explores every project's plans, each summed up and kept live (`explorer`), and
//! each plan opens full-window, beside its queue of work to take first (`queue`), or as its docs,
//! read as a book with its fences drawn live (`docs`), which either of the plan page's panes can
//! show too, each kept per plan (`panes`), or as its timeline of writes in place of its graph
//! (`activity`), atop which a calendar shows its node changes by day or by hour (`calendar`).
//! The server
//! answers the app's server functions, which call `reef-service`, and serves reef's JSON API on
//! the same port, so the CLI, the MCP server and the app all reach one service. Every caller
//! signs in, so the bar says whom the server takes the browser for, its name opening a menu
//! (`sign_in`) of their account page, for their password and tokens, and every user to an admin
//! (`account`), and their preferences page (`preferences`).
//! Each test run reported to central shows on its node's box and Tests tab, or with the
//! project's sessions if it is on no node (`test_runs`). The plan bar searches the project's
//! knowledge, its hits opening beside the plan (`search`), and the plan's notes end its docs, a
//! page each, which a node's sidebar lists where they link it (`notes`). A merged plan's bar
//! opens what its merge left to promote or leave (`review`). A page's tied section, or a note,
//! opens the code it ties, a flagged item's diff since its stamp with it (`code`).
//!
//! dx builds two sides from this crate: the wasm client with `web`, and the server with
//! `server`, or `embedded` for shoal in-process.
//!
//! ```sh
//! dx serve @server --platform server --features embedded
//! ```

// a handler's future over shoal's client nests past the compiler's default depth
#![recursion_limit = "256"]

pub mod account;
pub mod activity;
pub mod app;
pub mod calendar;
pub mod calls;
pub mod canvas;
pub mod code;
pub mod code_graph;
pub mod docs;
pub mod embedding;
pub mod explorer;
pub mod live;
pub mod notes;
pub mod panel;
pub mod panes;
pub mod plan_switch;
pub mod preferences;
pub mod queue;
pub mod review;
pub mod search;
#[cfg(feature = "server")]
pub mod server;
pub mod session;
pub mod side;
pub mod sign_in;
pub mod test_runs;

pub use app::App;
