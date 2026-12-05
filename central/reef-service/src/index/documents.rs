//! The documents a project's index holds, one for each thing a search hit should open
//!
//! These are the documents `design/knowledge.md#the-index` names, as X7's spike made them:
//!
//! - a node, `node:<ID>`, its title its id and title, its description its why, what and details,
//!   and its body its body, its criteria and its own design choices;
//! - a page section, `path#anchor`, for each heading, under the id mdbook gives it, and the text
//!   before a page's first heading, if any, as `path`;
//! - each *Design choices* bullet on its own, `path#anchor:<n>`, titled by its bold lead, where
//!   `anchor` is its *Design choices* heading's. Such a section makes a section document only of
//!   the text outside its bullets, such as choices written as prose;
//! - each session decision, `node:<ID>#decision-<n>`: a plan's markdown, or its questions and the
//!   choices they offered, described by what came of it;
//! - each note, `note:<name>`.
//!
//! A section's or a bullet's description is the headings above it, so a hit for "the index's
//! design choices" can match the page's own words for where it sits. A link is unique within its
//! [`Scope`] alone: two plans may each have a `node:C12`, and a plan's page or note may hide its
//! project's at the same path or name, so the index keys a document by both.

use reef_api::{Decision, DecisionKind, StoredNode, StoredNote};
use reef_model::{NodeKind, NodeSpec, Status};
use reef_render::markdown::heading_spans;

/// Where a document is kept, which its link is unique within
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scope {
    /// One plan's own, by the plan's name within its project
    Plan(String),
    /// The project's own, which every plan of it reads
    Project,
    /// A user's own, by their name, which they alone read
    User(String),
}

/// What a document is, which says what a hit on it opens
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A node of a plan
    Node,
    /// A page's section, under one heading
    Section,
    /// One bullet of a page section's *Design choices*
    Choice,
    /// A plan or questions a session asked approval for on a node
    Decision,
    /// A note
    Note,
    /// An item of code, which only a code index holds (C206)
    Code,
}

/// What a document was made from, which a write of it re-reads to replace them all at once
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    /// A node, by its id
    Node(String),
    /// A page, by its path, which makes a document of each of its sections and choices
    Page(String),
    /// A node's session decisions, by the node's id
    Decisions(String),
    /// A note, by its name
    Note(String),
    /// A file of code, by its path from the repo's root, which makes a document of each item
    /// searched in it (C206)
    Code(String),
}

/// What a search's filters may ask of a document beyond its kind and scope
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facets {
    /// A node's kind, as its spec writes it
    pub node_kind: Option<NodeKind>,
    /// A node's status, as its spec writes it
    pub status: Option<Status>,
    /// A note's type, as written
    pub note_type: Option<String>,
    /// A node's name as text lists print it, its kind's tag first, which its hit shows (C171),
    /// or an item's kind and path (C206)
    pub listed: Option<String>,
    /// An item's head on one line, such as a fn's signature, which leads each of its windows
    /// after the first (C206)
    pub head: Option<String>,
}

/// One document of a project's index
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// Where it is kept
    pub scope: Scope,
    /// What it was made from
    pub source: Source,
    /// What a hit on it leads with and opens, such as `node:C12` or `design/store.md#rows`
    pub link: String,
    /// What it is
    pub kind: Kind,
    /// Its title, the field weighted highest
    pub title: String,
    /// Its description, weighted below its title
    pub description: String,
    /// Its body, weighted lowest
    pub body: String,
    /// What a search's filters may ask of it
    pub facets: Facets,
}

impl Document {
    /// Its three searched fields, in the order their boosts are listed: title, description, body
    pub fn fields(&self) -> [&str; 3] {
        [&self.title, &self.description, &self.body]
    }
}

/// Whether a page's sections are indexed: every page but a book's `SUMMARY.md`, which is a
/// table of contents rather than knowledge
///
/// # Arguments
///
/// * `path` - The page's path
pub fn is_indexed_page(path: &str) -> bool {
    path.rsplit('/').next() != Some("SUMMARY.md")
}

/// A node's document
///
/// # Arguments
///
/// * `scope` - Where the node is kept
/// * `stored` - The node as the store holds it
pub fn node(scope: &Scope, stored: &StoredNode) -> Document {
    let spec = &stored.spec;
    // its id leads its title, so a search for the id finds it, unless the title leads with it
    let title = match spec.title.as_deref() {
        Some(title) if title.starts_with(&format!("{} ", spec.id)) => title.to_string(),
        Some(title) => format!("{} {title}", spec.id),
        None => spec.id.clone(),
    };
    // its why, what and details, those it has, a line each
    let description = spec
        .description
        .as_ref()
        .map(|described| {
            [&described.why, &described.what, &described.details]
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    // its body, an inline node's from its spec, then its criteria and own design choices
    let mut body = spec
        .body
        .as_deref()
        .unwrap_or(&stored.body)
        .trim()
        .to_string();
    let criteria = spec
        .acceptance
        .iter()
        .map(|criterion| criterion.text.as_str());
    for line in criteria.chain(spec.decisions.iter().map(String::as_str)) {
        body.push('\n');
        body.push_str(line);
    }
    Document {
        scope: scope.clone(),
        source: Source::Node(spec.id.clone()),
        link: format!("node:{}", spec.id),
        kind: Kind::Node,
        title,
        description,
        body: body.trim().to_string(),
        facets: Facets {
            node_kind: spec.kind.clone(),
            status: spec.status,
            note_type: None,
            listed: Some(listed(spec)),
            head: None,
        },
    }
}

/// A node's name as text lists print it: its kind's tag, then its name or title, as `reef next`
/// prints it
///
/// # Arguments
///
/// * `spec` - The node as written
fn listed(spec: &NodeSpec) -> String {
    // its title as written, else its id, which a numbered kind may name it by instead
    let title = spec.title.as_deref().unwrap_or(&spec.id);
    spec.kind
        .clone()
        .unwrap_or_default()
        .resolve(&spec.id, title)
        .listed(title)
}

/// A page's documents: a section for each heading, a document for each *Design choices* bullet
///
/// # Arguments
///
/// * `scope` - Where the page is kept
/// * `path` - The page's path, which its links start with
/// * `text` - The page's markdown
pub fn page(scope: &Scope, path: &str, text: &str) -> Vec<Document> {
    // every document of the page names it as its source, and has no facets
    let document = |link: String, kind: Kind, title: String, description: String, body| Document {
        scope: scope.clone(),
        source: Source::Page(path.to_string()),
        link,
        kind,
        title,
        description,
        body,
        facets: Facets::default(),
    };
    let mut docs = Vec::new();
    // each heading with mdbook's id and its byte range
    let spans = heading_spans(text);
    // text before the first heading, if any, is a document of the page itself
    let first = spans.first().map_or(text.len(), |span| span.start);
    if !text[..first].trim().is_empty() {
        let body = text[..first].trim().to_string();
        docs.push(document(
            path.to_string(),
            Kind::Section,
            path.to_string(),
            String::new(),
            body,
        ));
    }
    // the headings above the one we are at, by level, for each section's description
    let mut above: Vec<(u8, String)> = Vec::new();
    for (i, span) in spans.iter().enumerate() {
        // its text runs to the next heading, whatever its level
        let end = spans.get(i + 1).map_or(text.len(), |next| next.start);
        let section = text[span.end..end].trim();
        // drop the headings at its level or below from those above it
        above.retain(|(level, _)| *level < span.level);
        let breadcrumb = above
            .iter()
            .map(|(_, heading)| heading.as_str())
            .collect::<Vec<_>>()
            .join(" > ");
        // a *Design choices* section is its bullets, each on its own, and any text outside
        // them, such as choices written as prose, a section of its own
        let (choices, rest) = if span.text.trim().eq_ignore_ascii_case("design choices") {
            bullets(section)
        } else {
            (Vec::new(), section.to_string())
        };
        for (n, bullet) in choices.into_iter().enumerate() {
            docs.push(document(
                format!("{path}#{}:{}", span.id, n + 1),
                Kind::Choice,
                lead(&bullet),
                breadcrumb.clone(),
                bullet,
            ));
        }
        // a section with no text of its own but its bullets makes no section document
        if !rest.is_empty() || section.is_empty() {
            docs.push(document(
                format!("{path}#{}", span.id),
                Kind::Section,
                span.text.trim().to_string(),
                breadcrumb,
                rest,
            ));
        }
        above.push((span.level, span.text.trim().to_string()));
    }
    docs
}

/// The top-level bullets of a section, each with its continuation lines and sub-bullets, and
/// the text outside them
///
/// # Arguments
///
/// * `section` - The section's markdown, below its heading
fn bullets(section: &str) -> (Vec<String>, String) {
    let mut bullets: Vec<String> = Vec::new();
    let mut rest = String::new();
    // whether the line before was part of a bullet
    let mut open = false;
    for line in section.lines() {
        if let Some(bullet) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            // a new top-level bullet, without its marker
            bullets.push(bullet.to_string());
            open = true;
        } else if open && (line.starts_with(' ') || line.starts_with('\t') || line.is_empty()) {
            // an indented line or a blank one goes on the bullet before it
            if let Some(bullet) = bullets.last_mut() {
                bullet.push('\n');
                bullet.push_str(line);
            }
        } else {
            // any other line ends the list, and is text of the section's own
            open = false;
            rest.push_str(line);
            rest.push('\n');
        }
    }
    let bullets = bullets
        .into_iter()
        .map(|bullet| bullet.trim().to_string())
        .collect();
    (bullets, rest.trim().to_string())
}

/// A bullet's title: its bold lead without its closing punctuation, else its first line
///
/// # Arguments
///
/// * `bullet` - The bullet's markdown, without its marker
fn lead(bullet: &str) -> String {
    // the text between a leading `**` and the next one
    if let Some(rest) = bullet.strip_prefix("**")
        && let Some(end) = rest.find("**")
    {
        return rest[..end]
            .trim()
            .trim_end_matches(['.', ':', ',', ';'])
            .to_string();
    }
    // else its first line, cut short
    let first = bullet.lines().next().unwrap_or_default();
    first.chars().take(80).collect()
}

/// A session decision's document: a plan a session asked approval for, or questions it asked
///
/// # Arguments
///
/// * `scope` - Where its node is kept
/// * `id` - The node it was asked on
/// * `decision` - The decision as the store holds it
pub fn decision(scope: &Scope, id: &str, decision: &Decision) -> Document {
    // what came of it, as the Decisions tab says it
    let description = decision.decided.outcome.as_ref().map_or_else(
        || "not answered yet".to_string(),
        |outcome| outcome.describe(),
    );
    let (title, body) = match &decision.decided.kind {
        // a plan's title is its first heading, else says whose plan it is
        DecisionKind::Plan { plan, .. } => {
            let title = plan
                .lines()
                .find_map(|line| line.strip_prefix('#'))
                .map(|heading| heading.trim_start_matches('#').trim().to_string())
                .unwrap_or_else(|| format!("Plan for {id}"));
            (title, plan.trim().to_string())
        }
        // questions are their own title, and their labels and choices their body
        DecisionKind::Question { questions } => {
            let title = questions
                .iter()
                .map(|asked| asked.question.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let mut body = String::new();
            for asked in questions {
                body.push_str(&format!("{}: {}\n", asked.header, asked.question));
                for choice in &asked.options {
                    body.push_str(&format!("- {}: {}\n", choice.label, choice.description));
                }
            }
            (title, body.trim().to_string())
        }
    };
    Document {
        scope: scope.clone(),
        source: Source::Decisions(id.to_string()),
        link: format!("node:{id}#decision-{}", decision.number),
        kind: Kind::Decision,
        title,
        description,
        body,
        facets: Facets::default(),
    }
}

/// A note's document
///
/// # Arguments
///
/// * `scope` - Where the note is kept
/// * `stored` - The note as the store holds it
pub fn note(scope: &Scope, stored: &StoredNote) -> Document {
    let note = &stored.note;
    Document {
        scope: scope.clone(),
        source: Source::Note(note.name.clone()),
        link: format!("note:{}", note.name),
        kind: Kind::Note,
        title: note.name.clone(),
        description: note.description.clone(),
        body: note.body.trim().to_string(),
        facets: Facets {
            note_type: Some(note.note_type.clone()),
            ..Facets::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Scope, Source, decision, is_indexed_page, node, note, page};
    use reef_api::{Author, Decided, Decision, DecisionKind, Outcome, StoredNode, StoredNote, Via};
    use reef_model::{Description, NodeSpec, NoteSpec};

    /// A page of the shape reef's design pages take: an opening, sections, and Design choices
    const PAGE: &str = "Opening words.\n\n# Store\n\n## Rows\n\nRows go out together.\n\n\
                        ### Design choices\n\n- **One write.** Atomic,\n  and checked.\n\
                        - **Sorted by name:** a row each.\n\n## Ranks\n\n### Design choices\n\n\
                        - Plain choice with no lead\n\nChosen in prose too.\n";

    /// A page is a document a section, and each design-choice bullet one of its own, each named
    /// by `path#anchor`
    #[test]
    fn a_page_is_a_document_a_section_and_a_choice() {
        let scope = Scope::Plan("central".to_string());
        let docs = page(&scope, "design/store.md", PAGE);
        // each document's link, kind and title, in the page's order
        let named: Vec<(&str, Kind, &str)> = docs
            .iter()
            .map(|doc| (doc.link.as_str(), doc.kind, doc.title.as_str()))
            .collect();
        assert_eq!(
            named,
            vec![
                ("design/store.md", Kind::Section, "design/store.md"),
                ("design/store.md#store", Kind::Section, "Store"),
                ("design/store.md#rows", Kind::Section, "Rows"),
                (
                    "design/store.md#design-choices:1",
                    Kind::Choice,
                    "One write"
                ),
                (
                    "design/store.md#design-choices:2",
                    Kind::Choice,
                    "Sorted by name"
                ),
                ("design/store.md#ranks", Kind::Section, "Ranks"),
                (
                    "design/store.md#design-choices-1:1",
                    Kind::Choice,
                    "Plain choice with no lead"
                ),
                (
                    "design/store.md#design-choices-1",
                    Kind::Section,
                    "Design choices"
                ),
            ]
        );
        // a bullet keeps its continuation lines, and is described by the headings above its
        // Design choices
        let atomic = &docs[3];
        assert_eq!(atomic.body, "**One write.** Atomic,\n  and checked.");
        assert_eq!(atomic.description, "Store > Rows");
        // a section's text runs to the next heading, and a choices section of bullets alone
        // makes no section document, while one with prose keeps the prose
        assert_eq!(docs[2].body, "Rows go out together.");
        assert_eq!(docs[7].body, "Chosen in prose too.");
        // every one is the page's, in the scope it was read from
        assert!(docs.iter().all(|doc| doc.scope == scope));
        assert!(
            docs.iter()
                .all(|doc| doc.source == Source::Page("design/store.md".to_string()))
        );
        // a book's table of contents is no knowledge
        assert!(is_indexed_page("design/store.md"));
        assert!(!is_indexed_page("book/SUMMARY.md"));
        assert!(!is_indexed_page("SUMMARY.md"));
    }

    /// A node's document leads its title with its id, describes it by its why, what and
    /// details, and holds its body, criteria and design choices
    #[test]
    fn a_node_is_its_title_description_and_body() {
        let spec = NodeSpec {
            id: "C12".to_string(),
            title: Some("Rows in batches".to_string()),
            description: Some(Description {
                why: Some("Rows are slow.".to_string()),
                what: Some("Rows go out together.".to_string()),
                details: None,
            }),
            decisions: vec!["One write".to_string()],
            ..NodeSpec::default()
        };
        let stored = StoredNode {
            spec,
            body: "\nThe body.\n".to_string(),
            order: 0,
            version: 1,
        };
        let doc = node(&Scope::Plan("central".to_string()), &stored);
        assert_eq!(doc.link, "node:C12");
        assert_eq!(doc.title, "C12 Rows in batches");
        assert_eq!(doc.description, "Rows are slow.\nRows go out together.");
        assert_eq!(doc.body, "The body.\nOne write");
        assert_eq!(doc.source, Source::Node("C12".to_string()));
        // a generic node is listed by its title, and a feature by its tag and name (C171)
        assert_eq!(doc.facets.listed.as_deref(), Some("Rows in batches"));
        let mut featured = stored.clone();
        featured.spec.kind = reef_model::NodeKind::parse("feature");
        let doc = node(&Scope::Plan("central".to_string()), &featured);
        assert_eq!(
            doc.facets.listed.as_deref(),
            Some("Feature 12 Rows in batches")
        );
    }

    /// A decision is titled by its plan's first heading and described by what came of it, and a
    /// note by its name and description
    #[test]
    fn decisions_and_notes_are_documents() {
        let scope = Scope::Plan("central".to_string());
        // a plan approved, kept as the second decision on its node
        let kept = Decision {
            number: 2,
            version: 1,
            decided: Decided {
                call: "toolu_1".to_string(),
                session: "s1".to_string(),
                via: Via::Terminal,
                asked_at: 1_000,
                answered_at: Some(2_000),
                kind: DecisionKind::Plan {
                    plan: "# Rows in batches\n\nWrite them together.".to_string(),
                    html: String::new(),
                },
                outcome: Some(Outcome::Approved),
                author: Author::default(),
            },
        };
        let doc = decision(&scope, "C12", &kept);
        assert_eq!(doc.link, "node:C12#decision-2");
        assert_eq!(doc.title, "Rows in batches");
        assert_eq!(doc.description, "approved");
        assert_eq!(doc.body, "# Rows in batches\n\nWrite them together.");
        assert_eq!(doc.source, Source::Decisions("C12".to_string()));
        // a note in a user's scope
        let stored = StoredNote {
            note: NoteSpec {
                name: "schema-pins".to_string(),
                note_type: "gotcha".to_string(),
                description: "A new table moves the pinned schema id".to_string(),
                links: Vec::new(),
                promote: false,
                body: "Move all three.\n".to_string(),
                written: None,
            },
            version: 1,
            scope: Default::default(),
            stale: Vec::new(),
            flagged: Vec::new(),
        };
        let doc = note(&Scope::User("ada".to_string()), &stored);
        assert_eq!(doc.link, "note:schema-pins");
        assert_eq!(doc.kind, Kind::Note);
        assert_eq!(doc.body, "Move all three.");
        assert_eq!(doc.facets.note_type.as_deref(), Some("gotcha"));
    }
}
