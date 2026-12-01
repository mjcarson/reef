//! Both engines over a small inline corpus, and a page cut into its documents

use x7_search::Engine;
use x7_search::docs::{self, Document, Kind, NodeText};
use x7_search::inhouse::InHouse;
use x7_search::tantivy_engine::Tantivy;

/// A small corpus whose fields stay under 40 terms, where tantivy keeps lengths exactly
fn corpus() -> Vec<Document> {
    // nodes with their why and what, and a page's sections and choices
    let mut docs = vec![
        docs::node(&NodeText {
            id: "C1",
            title: Some("Decisions kept with their nodes"),
            description: vec![
                "A session's plans and questions are lost once it ends.",
                "Each decision is kept on its node.",
            ],
            body: "Read from the transcript at each turn's end.",
            criteria: vec!["A plan's approval is kept"],
            choices: vec![],
        }),
        docs::node(&NodeText {
            id: "C2",
            title: Some("The search index"),
            description: vec!["Nothing can be searched.", "A project's text is indexed."],
            body: "Built lazily on the first search, kept current on each write.",
            criteria: vec!["A search finds a decision"],
            choices: vec![],
        }),
        docs::node(&NodeText {
            id: "C3",
            title: Some("Grep over the knowledge"),
            description: vec![
                "Patterns can't be matched.",
                "Lines are matched by a regex.",
            ],
            body: "Each line led by its link, as ripgrep prints it.",
            criteria: vec![],
            choices: vec![],
        }),
    ];
    docs.extend(docs::page(
        "design/k.md",
        "# Knowledge\n\nWhat a plan learns.\n\n## The index\n\nThe service's own index.\n\n\
         ### Design choices\n\n- **In memory.** One index for each project.\n\
         - **Built lazily.** On a project's first search.\n",
    ));
    docs
}

/// Both engines rank the same documents in the same order, their scores within 1e-3
#[test]
fn both_engines_agree_on_a_small_corpus() {
    let docs = corpus();
    let inhouse = InHouse::build(&docs).unwrap();
    let tantivy = Tantivy::build(&docs).unwrap();
    for query in [
        "search",
        "decisions kept",
        "how is the index built",
        "a regex over lines",
        "the project's first search",
        "nothing matches zzz",
    ] {
        // the same links in the same order
        let ours = inhouse.search(query, 10).unwrap();
        let theirs = tantivy.search(query, 10).unwrap();
        let links =
            |hits: &[x7_search::Hit]| hits.iter().map(|h| h.link.clone()).collect::<Vec<_>>();
        assert_eq!(links(&ours), links(&theirs), "`{query}`");
        // and the same scores
        for (a, b) in ours.iter().zip(&theirs) {
            assert!(
                (a.score - b.score).abs() < 1e-3,
                "`{query}`: {a:?} against {b:?}"
            );
        }
    }
    // a query of the shared terms finds something
    assert!(!inhouse.search("search", 10).unwrap().is_empty());
}

/// A replaced document is found by its new text and not its old, on both engines
#[test]
fn a_replaced_document_is_found_by_its_new_text() {
    let docs = corpus();
    let mut inhouse = InHouse::build(&docs).unwrap();
    let mut tantivy = Tantivy::build(&docs).unwrap();
    // C3 rewritten to speak of something else
    let mut changed = docs[2].clone();
    changed.body = "Shards agree on ownership.".to_string();
    inhouse.replace(changed.clone()).unwrap();
    tantivy.replace(changed).unwrap();
    for hits in [
        inhouse.search("ownership", 10).unwrap(),
        tantivy.search("ownership", 10).unwrap(),
    ] {
        assert_eq!(hits.first().map(|h| h.link.as_str()), Some("node:C3"));
    }
    for hits in [
        inhouse.search("ripgrep", 10).unwrap(),
        tantivy.search("ripgrep", 10).unwrap(),
    ] {
        assert!(hits.is_empty(), "{hits:?}");
    }
}

/// Both engines grep the same lines
#[test]
fn both_engines_grep_the_same_lines() {
    let docs = corpus();
    let inhouse = InHouse::build(&docs).unwrap();
    let tantivy = Tantivy::build(&docs).unwrap();
    let pattern = regex::Regex::new(r"(?i)search").unwrap();
    // the same lines, whatever order each reads them in
    let mut ours = inhouse.grep(&pattern).unwrap();
    let mut theirs = tantivy.grep(&pattern).unwrap();
    ours.sort();
    theirs.sort();
    assert_eq!(ours, theirs);
    assert!(ours.iter().any(|line| line.link == "node:C2"));
}

/// A page splits into a section for each heading and a document for each *Design choices*
/// bullet, under mdbook's anchors, a repeated heading numbered, and choices written as prose
/// are a section
#[test]
fn a_page_is_sections_and_bullets() {
    let page = "# Knowledge\n\nWhat a plan learns.\n\n## Notes\n\nA note is one fact.\n\n\
                ### Design choices\n\n- **A row of its own.** Kept as JSON.\n  - nested detail\n\
                - **Six types:** gotcha and the rest.\n\nAfter the list.\n\n\
                ## The index\n\nIts own.\n\n### Design choices\n\n- **In memory.** In reef-serve.\n\n\
                ## What X7 found\n\nThe figures.\n\n\
                ## Failover\n\n### Design choices\n\nThe group's own election, as prose.\n";
    let docs = docs::page("design/knowledge.md", page);
    let summary: Vec<(&str, Kind, &str, &str)> = docs
        .iter()
        .map(|d| {
            (
                d.link.as_str(),
                d.kind,
                d.title.as_str(),
                d.description.as_str(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (
                "design/knowledge.md#knowledge",
                Kind::Section,
                "Knowledge",
                ""
            ),
            (
                "design/knowledge.md#notes",
                Kind::Section,
                "Notes",
                "Knowledge"
            ),
            (
                "design/knowledge.md#design-choices:1",
                Kind::Choice,
                "A row of its own",
                "Knowledge > Notes"
            ),
            (
                "design/knowledge.md#design-choices:2",
                Kind::Choice,
                "Six types",
                "Knowledge > Notes"
            ),
            (
                "design/knowledge.md#design-choices",
                Kind::Section,
                "Design choices",
                "Knowledge > Notes"
            ),
            (
                "design/knowledge.md#the-index",
                Kind::Section,
                "The index",
                "Knowledge"
            ),
            (
                "design/knowledge.md#design-choices-1:1",
                Kind::Choice,
                "In memory",
                "Knowledge > The index"
            ),
            (
                "design/knowledge.md#what-x7-found",
                Kind::Section,
                "What X7 found",
                "Knowledge"
            ),
            (
                "design/knowledge.md#failover",
                Kind::Section,
                "Failover",
                "Knowledge"
            ),
            (
                "design/knowledge.md#design-choices-2",
                Kind::Section,
                "Design choices",
                "Knowledge > Failover"
            ),
        ]
    );
    // a bullet keeps its nested lines, and the list ends at the text after it, which is kept
    assert_eq!(
        docs[2].body,
        "**A row of its own.** Kept as JSON.\n  - nested detail"
    );
    assert_eq!(docs[3].body, "**Six types:** gotcha and the rest.");
    assert_eq!(docs[4].body, "After the list.");
    // a section's text runs to the next heading, and prose choices are kept whole
    assert_eq!(docs[1].body, "A note is one fact.");
    assert_eq!(docs[9].body, "The group's own election, as prose.");
}
