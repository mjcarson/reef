//! Rendering for reef planning graphs, over any source of docs: a node's markdown rendered for
//! the sidebar (`markdown`), its doc links resolved with mdbook's path conventions (`paths`), and
//! its why, what and design choices taken from the docs it links to (`extract`, `docs`).
//!
//! Docs are read through a [`DocSource`]: [`FsSource`] reads a book's files, [`RepoSource`] a
//! repo's working tree, which no link may leave, and [`MemSource`] holds docs in memory, as a
//! server holding a plan's pages does. [`Layered`] reads one source over another, as a plan's
//! pages over its repo, and [`Cached`] reads each doc of a source once. [`render_page`] renders
//! a doc as the page mdbook would write for it, for a server with no book to serve, and
//! [`render_runs`] as the app's docs view draws it, its ```` ```reef ```` fences as views. With
//! the `highlight` feature, a fenced block is highlighted by its language (`highlight`).
//!
//! A book's own files are read by [`book`]: its node files, and the plan they make, checked
//! and briefed, as mdbook-reef draws it and `reef import` lifts it into a central plan. The
//! links written in a node are moved with it by [`links`], so they lead where they did. The docs
//! a central plan names are read as a book of chapters by [`chapters`], from a folder or a
//! summary in mdbook's format, over any source that lists its folders. A fence naming a kind
//! draws a register of the plan's nodes of that kind, and a plan's book ends with them
//! ([`registers`]), then with its notes, a page each ([`note_pages`]). A section tied to code is
//! marked beside its heading for the app to open its code from ([`tied`], C191).

pub mod book;
pub mod chapters;
pub mod docs;
pub mod extract;
pub mod highlight;
pub mod links;
pub mod markdown;
pub mod note_pages;
pub mod notes;
pub mod paths;
pub mod registers;
pub mod source;
pub mod tied;

pub use docs::{KnownAttachments, Renderer, Sections};
pub use markdown::{
    HeadingSpan, ROOT, heading_spans, headings_of, inline_html, is_reef, md_options, page_title,
    render, render_body, render_comment, render_page, render_runs, render_runs_in,
    render_runs_with,
};
pub use source::{
    Cached, DocSource, Entry, FsSource, Headings, Layered, MemSource, RepoSource, doc_body, leaves,
};
