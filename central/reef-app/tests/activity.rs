//! A plan's timeline, drawn on the server: each write to its nodes and pages, newest first,
//! saying when, who, and what it changed of each (C141)

use dioxus::prelude::*;
use reef_api::{Author, Edited, Touched, Writer, Wrote};
use reef_app::activity::Writes;
use reef_model::Status;
use std::collections::BTreeMap;

/// When the server read the writes below, which their relative times count back from
const READ_AT: u64 = 1_795_381_165_854;

/// An element's class, or nothing
///
/// # Arguments
///
/// * `node` - The element
fn class<'a>(node: roxmltree::Node<'a, 'a>) -> &'a str {
    node.attribute("class").unwrap_or_default()
}

/// The text an element holds, its children's included
///
/// # Arguments
///
/// * `node` - The element
fn text(node: roxmltree::Node) -> String {
    node.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect()
}

/// The elements under one that carry a class
///
/// # Arguments
///
/// * `node` - The element to look under
/// * `name` - The class
fn having<'a>(node: roxmltree::Node<'a, 'a>, name: &str) -> Vec<roxmltree::Node<'a, 'a>> {
    node.descendants()
        .filter(|n| class(*n).split(' ').any(|c| c == name))
        .collect()
}

/// What the page below draws the timeline with
#[derive(Props, Clone, PartialEq)]
struct Drawn {
    /// The writes, newest first
    writes: Vec<Wrote>,
}

/// The timeline as the plan's page draws it, inside the runtime its handlers need, with C1 the
/// one node the plan has now
///
/// # Arguments
///
/// * `props` - What to draw it with
#[allow(non_snake_case)]
fn Page(props: Drawn) -> Element {
    // the plan has C1 alone now, so C9 is named by its id
    let titles = BTreeMap::from([("C1".to_string(), "C1 The first".to_string())]);
    rsx! {
        Writes {
            writes: props.writes,
            read_at: READ_AT,
            titles,
            on_node: move |_: String| {},
            on_page: move |_: String| {},
        }
    }
}

/// The timeline drawn with the writes given, rendered natively
///
/// # Arguments
///
/// * `writes` - The writes, newest first
fn native(writes: Vec<Wrote>) -> String {
    let mut dom = VirtualDom::new_with_props(Page, Drawn { writes });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// Each write is a line, newest first: when, relative and exact, who if anyone known, a whole
/// plan's tag, then each node with its id, title, done badge and what changed, and each page
#[test]
fn the_timeline_says_who_changed_what() {
    // ada set C1 done and edited a page five minutes ago, and nobody known imported the plan,
    // removing C9, three hours ago
    let writes = vec![
        Wrote {
            at: READ_AT - 5 * 60_000,
            author: Author {
                user: Some("ada".to_string()),
                since: Some(1),
                by: Writer::User,
            },
            whole_plan: false,
            nodes: vec![Touched {
                name: "C1".to_string(),
                version: Some(4),
                edits: vec![Edited::Status {
                    from: Some(Status::InProgress),
                    to: Some(Status::Done),
                }],
            }],
            pages: vec![Touched {
                name: "design/a.md".to_string(),
                version: Some(2),
                edits: vec![Edited::Text],
            }],
            notes: Vec::new(),
            done: vec!["C1".to_string()],
        },
        Wrote {
            at: READ_AT - 3 * 3_600_000,
            author: Author::default(),
            whole_plan: true,
            nodes: vec![Touched {
                name: "C9".to_string(),
                version: None,
                edits: vec![Edited::Removed],
            }],
            pages: Vec::new(),
            notes: Vec::new(),
            done: Vec::new(),
        },
    ];
    let html = native(writes);
    let doc = roxmltree::Document::parse(&html).expect("the timeline is well formed");
    let root = doc.root_element();
    let lines = having(root, "reef-app-write");
    assert_eq!(lines.len(), 2, "{html}");
    // the first says when, relative and exact on hover, and who
    let when = having(lines[0], "reef-app-write-when")[0];
    assert_eq!(text(when), "5 min ago");
    assert_eq!(when.attribute("title"), Some("2026-11-22 20:54 UTC"));
    assert_eq!(
        having(lines[0], "reef-app-author")
            .first()
            .map(|n| text(*n)),
        Some("ada".to_string())
    );
    assert!(having(lines[0], "reef-app-whole-plan").is_empty(), "{html}");
    // C1 is the plan's, so its id opens it, beside its title, its done badge and what changed
    let node = having(lines[0], "reef-app-write-node")[0];
    assert_eq!(node.attribute("data-node"), Some("C1"));
    let id = having(node, "reef-app-write-id")[0];
    assert_eq!(id.tag_name().name(), "button", "{html}");
    assert_eq!(text(id), "C1");
    assert_eq!(text(having(node, "reef-app-write-version")[0]), "v4");
    assert_eq!(
        text(having(node, "reef-app-write-title")[0]),
        "C1 The first"
    );
    assert_eq!(text(having(node, "s-done")[0]), "done");
    assert_eq!(
        text(having(node, "reef-app-write-what")[0]),
        "status in-progress → done"
    );
    // and the page it edited opens in the docs
    let page = having(lines[0], "reef-app-write-page")[0];
    assert_eq!(page.attribute("data-page"), Some("design/a.md"));
    let path = having(page, "reef-app-write-path")[0];
    assert_eq!(path.tag_name().name(), "button", "{html}");
    assert_eq!(text(path), "design/a.md");
    assert_eq!(text(having(page, "reef-app-write-version")[0]), "v2");
    assert_eq!(
        text(having(page, "reef-app-write-what")[0]),
        "edited the text"
    );
    // the second names nobody, carries the whole plan's tag, and names C9 by its id alone
    assert_eq!(text(having(lines[1], "reef-app-write-when")[0]), "3 h ago");
    assert!(having(lines[1], "reef-app-author").is_empty(), "{html}");
    assert_eq!(
        text(having(lines[1], "reef-app-whole-plan")[0]),
        "whole plan"
    );
    let gone = having(lines[1], "reef-app-write-id")[0];
    assert_eq!(gone.tag_name().name(), "code", "{html}");
    assert_eq!(text(gone), "C9");
    assert!(
        having(lines[1], "reef-app-write-title").is_empty(),
        "{html}"
    );
    assert!(
        having(lines[1], "reef-app-write-version").is_empty(),
        "{html}"
    );
    assert!(having(lines[1], "s-done").is_empty(), "{html}");
    assert_eq!(text(having(lines[1], "reef-app-write-what")[0]), "removed");
    // and a plan never written since its activity was kept says so
    let html = native(Vec::new());
    assert!(html.contains("reef-app-history-none"), "{html}");
}
