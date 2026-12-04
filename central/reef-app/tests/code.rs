//! A section's code draws its items, each flagged one marked with how it changed, and an item
//! opened draws its diff since its stamp with **Confirm** for one that changed, then its
//! highlighted source (C191)
//!
//! The components are rendered natively and parsed, so each check is of elements, classes and
//! text, not of how the renderer escapes or closes its tags.

use dioxus::prelude::*;
use reef_api::{Hunk, Line, LineKind, Span, TiedSource};
use reef_app::code::{Opened, TiedItems};
use reef_model::{ItemKind, SectionCode, TieChange, TiedItem};

/// A section tying `f`, which changed, and `S`, which didn't
fn section() -> SectionCode {
    let item = |name: &str, kind, change| TiedItem {
        link: format!("code:src/lib.rs::{name}"),
        name: name.to_string(),
        kind,
        path: "src/lib.rs".to_string(),
        change,
    };
    SectionCode {
        anchor: "calling".to_string(),
        title: "Calling".to_string(),
        items: vec![
            item("f", ItemKind::Fn, Some(TieChange::Changed)),
            item("S", ItemKind::Struct, None),
        ],
    }
}

/// `f` opened, changed as given since its stamp, its parameter's line diffed
///
/// # Arguments
///
/// * `change` - How it changed
fn opened(change: TieChange) -> TiedSource {
    let line = |kind, old, new, text: &str| Line {
        kind,
        old,
        new,
        text: text.to_string(),
        no_newline: false,
    };
    TiedSource {
        commit: "b".repeat(40),
        stamped: "a".repeat(40),
        file: "src/lib.rs".to_string(),
        path: "tied::f".to_string(),
        span: Some(Span { start: 3, end: 6 }),
        html: Some("<pre><code class=\"language-rs reef-hl\"><span class=\"hl-keyword\">pub</span> fn f</code></pre>".to_string()),
        change: Some(change),
        diff: Some(vec![Hunk {
            old_start: 4,
            old_lines: 2,
            new_start: 4,
            new_lines: 2,
            lines: vec![
                line(LineKind::Removed, Some(4), None, "pub fn f(x: u32) -> u32 {"),
                line(LineKind::Added, None, Some(4), "pub fn f(x: u64) -> u32 {"),
                line(LineKind::Context, Some(5), Some(5), "    x + 1"),
            ],
        }]),
    }
}

/// What the section's list draws with
#[derive(Props, Clone, PartialEq)]
struct Listed {
    /// The section
    section: SectionCode,
}

/// The section's list, as the panel draws it
///
/// # Arguments
///
/// * `props` - What to draw it with
#[allow(non_snake_case)]
fn List(props: Listed) -> Element {
    rsx! {
        TiedItems {
            project: "p".to_string(),
            plan: "central".to_string(),
            path: "design/calls.md".to_string(),
            section: props.section,
            on_confirmed: |_| {},
        }
    }
}

/// What an opened item draws with
#[derive(Props, Clone, PartialEq)]
struct Shown {
    /// The item as read
    source: TiedSource,
}

/// An opened item, as its list draws it
///
/// # Arguments
///
/// * `props` - What to draw it with
#[allow(non_snake_case)]
fn Open(props: Shown) -> Element {
    rsx! {
        Opened {
            project: "p".to_string(),
            plan: "central".to_string(),
            path: "design/calls.md".to_string(),
            anchor: "calling".to_string(),
            link: "code:src/lib.rs::f".to_string(),
            source: props.source,
            on_confirmed: |_| {},
            on_stale: |_| {},
        }
    }
}

/// Parses rendered markup, wrapped so its several roots are one document
///
/// # Arguments
///
/// * `html` - The markup
fn parsed(html: &str) -> roxmltree::Document<'_> {
    roxmltree::Document::parse(html).expect("the markup parses")
}

/// The elements of a document with a class
///
/// # Arguments
///
/// * `doc` - The document
/// * `class` - The class
fn with_class<'a>(doc: &'a roxmltree::Document<'a>, class: &str) -> Vec<roxmltree::Node<'a, 'a>> {
    doc.descendants()
        .filter(|node| {
            node.attribute("class")
                .is_some_and(|classes| classes.split(' ').any(|c| c == class))
        })
        .collect()
}

/// The text a node holds, its text nodes' in order
///
/// # Arguments
///
/// * `node` - The node
fn text(node: roxmltree::Node<'_, '_>) -> String {
    node.descendants()
        .filter(|node| node.is_text())
        .filter_map(|node| node.text())
        .collect()
}

/// Each item is a row naming it, its kind and its file, a flagged one marked with how it
/// changed, and none opened
#[test]
fn a_sections_items_are_listed_flagged() {
    let mut dom = VirtualDom::new_with_props(List, Listed { section: section() });
    dom.rebuild_in_place();
    let html = format!("<root>{}</root>", dioxus_ssr::render(&dom));
    let doc = parsed(&html);
    let rows = with_class(&doc, "reef-app-tied-item");
    let read: Vec<(Option<&str>, bool, String)> = rows
        .iter()
        .map(|row| {
            let flagged = row
                .attribute("class")
                .is_some_and(|classes| classes.contains("flagged"));
            let text: String = row
                .descendants()
                .filter(|node| node.is_text())
                .filter_map(|node| node.text())
                .collect::<Vec<_>>()
                .join("|");
            (row.attribute("data-link"), flagged, text)
        })
        .collect();
    assert_eq!(
        read,
        [
            (
                Some("code:src/lib.rs::f"),
                true,
                "\u{2691} changed|f|fn|src/lib.rs".to_string()
            ),
            (
                Some("code:src/lib.rs::S"),
                false,
                "S|struct|src/lib.rs".to_string()
            ),
        ]
    );
    // each closed, so nothing is read until one opens
    assert!(with_class(&doc, "reef-app-tied-view").is_empty(), "{html}");
    let expanded: Vec<Option<&str>> = with_class(&doc, "reef-app-tied-head")
        .iter()
        .map(|head| head.attribute("aria-expanded"))
        .collect();
    assert_eq!(expanded, [Some("false"), Some("false")]);
}

/// A changed item opened draws where it is, its diff since its stamp with its file's line
/// numbers, Confirm, then its source as highlighted
#[test]
fn a_changed_item_draws_its_diff_confirm_and_source() {
    let mut dom = VirtualDom::new_with_props(
        Open,
        Shown {
            source: opened(TieChange::Changed),
        },
    );
    dom.rebuild_in_place();
    let html = format!("<root>{}</root>", dioxus_ssr::render(&dom));
    let doc = parsed(&html);
    // where it is and at which commit
    let at: String = with_class(&doc, "reef-app-tied-at")[0]
        .descendants()
        .filter(|node| node.is_text())
        .filter_map(|node| node.text())
        .collect();
    assert_eq!(at, "tied::f in src/lib.rs:3\u{2013}6 at bbbbbbbbbbbb");
    // since its stamp, its lines numbered as the file's
    let since: String = with_class(&doc, "reef-app-tied-since")[0]
        .descendants()
        .filter(|node| node.is_text())
        .filter_map(|node| node.text())
        .collect();
    assert!(
        since.starts_with("\u{2691} changed since its stamp at aaaaaaaaaaaa."),
        "{since}"
    );
    let rows: Vec<(String, Vec<String>)> = with_class(&doc, "reef-app-line")
        .iter()
        .map(|row| {
            let class = row.attribute("class").unwrap_or_default().to_string();
            let cells = row
                .children()
                .filter(|cell| cell.is_element())
                .map(|cell| {
                    cell.descendants()
                        .filter(|node| node.is_text())
                        .filter_map(|node| node.text())
                        .collect()
                })
                .collect();
            (class, cells)
        })
        .collect();
    let cells = |old: &str, new: &str, sign: &str, text: &str| {
        vec![old.to_string(), new.to_string(), format!("{sign}{text}")]
    };
    assert_eq!(
        rows,
        [
            (
                "reef-app-line removed".to_string(),
                cells("4", "", "-", "pub fn f(x: u32) -> u32 {")
            ),
            (
                "reef-app-line added".to_string(),
                cells("", "4", "+", "pub fn f(x: u64) -> u32 {")
            ),
            (
                "reef-app-line context".to_string(),
                cells("5", "5", " ", "    x + 1")
            ),
        ]
    );
    // its lines take no comment, as a node's revision's do
    let diff = with_class(&doc, "reef-app-diff");
    assert_eq!(diff[0].attribute("class"), Some("reef-app-diff"));
    // Confirm, then the source as the service highlighted it
    let confirm = with_class(&doc, "reef-app-confirm");
    assert_eq!(confirm.len(), 1, "{html}");
    assert_eq!(confirm[0].attribute("data-act"), Some("confirm"));
    let source = with_class(&doc, "reef-app-tied-source");
    assert!(
        source[0]
            .descendants()
            .any(|node| node.attribute("class") == Some("hl-keyword")),
        "{html}"
    );
}

/// A gone item opened draws its diff and says it wants an edit, with no Confirm, and nothing at
/// its place now
#[test]
fn a_gone_item_wants_an_edit_and_offers_no_confirm() {
    let mut gone = opened(TieChange::Gone);
    gone.html = None;
    gone.span = None;
    let mut dom = VirtualDom::new_with_props(Open, Shown { source: gone });
    dom.rebuild_in_place();
    let html = format!("<root>{}</root>", dioxus_ssr::render(&dom));
    let doc = parsed(&html);
    assert!(with_class(&doc, "reef-app-confirm").is_empty(), "{html}");
    let since: String = with_class(&doc, "reef-app-tied-since")[0]
        .descendants()
        .filter(|node| node.is_text())
        .filter_map(|node| node.text())
        .collect();
    assert!(
        since.contains("Its item is gone: edit the section"),
        "{since}"
    );
    assert!(
        with_class(&doc, "reef-app-tied-source").is_empty(),
        "{html}"
    );
    assert!(
        html.contains("No item is at <code>src/lib.rs</code> now."),
        "{html}"
    );
}
