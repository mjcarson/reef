//! A search of a project's index, scoped as a read is and filtered, each hit with its snippet
//! (C171)
//!
//! - **Scoped as a read is.** A plan's search keeps its own documents, its project's and its
//!   asker's own notes, and the nearest scope wins a name: a project's page or note the plan has
//!   its own of is left out, as is an asker's note the plan or the project names too. A search of
//!   every plan keeps each plan's own beside the project's and the asker's, where only the
//!   project's notes hide the asker's, since no one plan is nearest.
//! - **Nobody else's notes.** Every user's own notes are in every project's index, and a search
//!   keeps only its asker's.
//! - **Filters leave documents out and never score them.** A scope keeps that scope's alone; a
//!   node's kind or status keeps only nodes, an unwritten status counted as to do; a note's type
//!   keeps only notes. [`Bm25::ranked`] scores every live document, so a filter only picks among
//!   them.

use reef_api::{HitKind, NoteScope, SearchHit, Wanted};

use super::bm25::Bm25;
use super::documents::{Document, Kind, Scope};
use super::fuse::{DEPTH, K, fuse};
use super::snippet::snippet;
use super::vectors::Vectors;

/// What a search may find: the plan whose read it is scoped as, who asks, and its filters
#[derive(Debug, Clone, Copy)]
pub struct Filter<'a> {
    /// The plan searched, or `None` for every plan of the project
    pub plan: Option<&'a str>,
    /// Who asks, whose own notes alone may be hits, or `None` for no one signed in
    pub user: Option<&'a str>,
    /// The search's filters and limit
    pub wanted: &'a Wanted,
}

impl Filter<'_> {
    /// Whether a document may be a hit: in the search's scope, not hidden by a nearer one of its
    /// name, and of what the filters ask for
    ///
    /// # Arguments
    ///
    /// * `index` - The index the document is in, which says what a nearer scope holds
    /// * `doc` - The document
    pub fn keeps(&self, index: &Bm25, doc: &Document) -> bool {
        self.in_scope(index, doc) && self.asked_for(doc)
    }

    /// Whether a document is in the search's scope and no nearer scope has its own of its name
    ///
    /// # Arguments
    ///
    /// * `index` - The index the document is in
    /// * `doc` - The document
    fn in_scope(&self, index: &Bm25, doc: &Document) -> bool {
        // the one scope the search names, if it names one
        if self
            .wanted
            .scope
            .is_some_and(|wanted| wanted != scope_of(&doc.scope))
        {
            return false;
        }
        match &doc.scope {
            // a plan's own, for the plan searched, or any plan's for every plan
            Scope::Plan(plan) => self.plan.is_none_or(|searched| searched == plan),
            // the project's, unless the plan searched has its own of the same path or name
            Scope::Project => !self.plan_has(index, doc),
            // the asker's own alone, unless the plan searched or the project names it too
            Scope::User(user) => {
                Some(user.as_str()) == self.user
                    && !self.plan_has(index, doc)
                    && !index.has_source(&Scope::Project, &doc.source)
            }
        }
    }

    /// Whether the plan searched has its own document of what made this one: a page of its path,
    /// or a note of its name
    ///
    /// # Arguments
    ///
    /// * `index` - The index the document is in
    /// * `doc` - The project's or a user's document
    fn plan_has(&self, index: &Bm25, doc: &Document) -> bool {
        self.plan
            .is_some_and(|plan| index.has_source(&Scope::Plan(plan.to_string()), &doc.source))
    }

    /// Whether a document is what the filters ask for: the kind of document named, a node of the
    /// kind and status named, or a note of the type named
    ///
    /// # Arguments
    ///
    /// * `doc` - The document
    fn asked_for(&self, doc: &Document) -> bool {
        let wanted = self.wanted;
        let facets = &doc.facets;
        // the kind of document
        if let Some(within) = wanted.within
            && !within.admits(hit_kind(doc.kind))
        {
            return false;
        }
        // a node's kind, an unwritten one generic
        if let Some(kind) = &wanted.node_kind {
            let written = facets
                .node_kind
                .as_ref()
                .map_or("generic", |kind| kind.as_str());
            if doc.kind != Kind::Node || written != kind.as_str() {
                return false;
            }
        }
        // a node's status, an unwritten one to do
        if let Some(status) = wanted.status
            && (doc.kind != Kind::Node || facets.status.unwrap_or_default() != status)
        {
            return false;
        }
        // a note's type
        if let Some(note_type) = wanted.note_type
            && (doc.kind != Kind::Note || facets.note_type.as_deref() != Some(note_type.as_str()))
        {
            return false;
        }
        true
    }
}

/// The scope a search names a document's scope by
///
/// # Arguments
///
/// * `scope` - Where the index keeps the document
pub(super) fn scope_of(scope: &Scope) -> NoteScope {
    match scope {
        Scope::Plan(_) => NoteScope::Plan,
        Scope::Project => NoteScope::Project,
        Scope::User(_) => NoteScope::Mine,
    }
}

/// The plan a document is kept in, for a plan's own
///
/// # Arguments
///
/// * `scope` - Where the index keeps the document
pub(super) fn plan_of(scope: &Scope) -> Option<String> {
    match scope {
        Scope::Plan(plan) => Some(plan.clone()),
        Scope::Project | Scope::User(_) => None,
    }
}

/// What a hit on a document of a kind opens
///
/// # Arguments
///
/// * `kind` - What the document is
pub(super) fn hit_kind(kind: Kind) -> HitKind {
    match kind {
        Kind::Node => HitKind::Node,
        Kind::Section => HitKind::Section,
        Kind::Choice => HitKind::Choice,
        Kind::Decision => HitKind::Decision,
        Kind::Note => HitKind::Note,
        Kind::Code => HitKind::Code,
    }
}

/// A hit on a document, with its score and its snippet around the query's terms
///
/// # Arguments
///
/// * `index` - The project's index, whose analyzer finds the snippet's words
/// * `doc` - The document hit
/// * `score` - Its score
/// * `terms` - The query's terms as the index splits them
fn hit(index: &Bm25, doc: &Document, score: f32, terms: &[String]) -> SearchHit {
    SearchHit {
        link: doc.link.clone(),
        kind: hit_kind(doc.kind),
        // a node by its name as text lists print it, anything else by its title
        title: doc
            .facets
            .listed
            .clone()
            .unwrap_or_else(|| doc.title.clone()),
        scope: scope_of(&doc.scope),
        plan: plan_of(&doc.scope),
        score,
        snippet: snippet(index.analyzer(), doc, terms),
        node_kind: doc.facets.node_kind.clone(),
        status: doc.facets.status,
        note_type: doc.facets.note_type.clone(),
        stale: Vec::new(),
        flagged: Vec::new(),
    }
}

/// The best hits in an index for a query that a filter keeps, best first, each with its snippet,
/// ranked by BM25 alone
///
/// # Arguments
///
/// * `index` - The project's index
/// * `query` - The query's text
/// * `filter` - What may be a hit, and how many
pub fn hits(index: &Bm25, query: &str, filter: &Filter<'_>) -> Vec<SearchHit> {
    // the query's terms as the index splits them, which each snippet marks
    let terms = index.analyzer().unique_terms(query);
    index
        .ranked(query, filter.wanted.limit, |doc| filter.keeps(index, doc))
        .into_iter()
        .map(|(doc, score)| hit(index, doc, score, &terms))
        .collect()
}

/// The best hits in an index for a query that a filter keeps, best first, each with its snippet,
/// BM25's best [`DEPTH`] and the vectors' fused by Reciprocal Rank Fusion (C178)
///
/// Both rankings keep only what the filter keeps, so a hit is in the search's scope whichever
/// found it, and its score is its fused score. A hit only its meaning found has no word to mark,
/// so its snippet is its text's opening.
///
/// # Arguments
///
/// * `index` - The project's index
/// * `vectors` - Its documents' vectors
/// * `query` - The query's text
/// * `vector` - The query's vector, by the model that embedded the documents
/// * `filter` - What may be a hit, and how many
pub fn fused(
    index: &Bm25,
    vectors: &Vectors,
    query: &str,
    vector: &[f32],
    filter: &Filter<'_>,
) -> Vec<SearchHit> {
    // the query's terms as the index splits them, which each snippet marks
    let terms = index.analyzer().unique_terms(query);
    // BM25's best and the vectors' best, each by its document's scope and link
    let words: Vec<(&Scope, &str)> = index
        .ranked(query, DEPTH, |doc| filter.keeps(index, doc))
        .into_iter()
        .map(|(doc, _)| (&doc.scope, doc.link.as_str()))
        .collect();
    let meaning: Vec<(&Scope, &str)> = vectors
        .ranked(vector, DEPTH, |scope, link| {
            index
                .document(scope, link)
                .is_some_and(|doc| filter.keeps(index, doc))
        })
        .into_iter()
        .map(|(scope, link, _)| (scope, link))
        .collect();
    // fused, then each made a hit from its document
    fuse(&[&words, &meaning], K, filter.wanted.limit)
        .into_iter()
        .filter_map(|((scope, link), score)| {
            index
                .document(scope, link)
                .map(|doc| hit(index, doc, score, &terms))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Filter, fused, hits};
    use crate::index::bm25::Bm25;
    use crate::index::documents::{Document, Facets, Kind, Scope, Source};
    use crate::index::vectors::Vectors;
    use reef_api::{HitKind, NoteScope, SearchQuery, Wanted, Within};
    use reef_model::{NodeKind, NoteType, Status};

    /// A document of a scope, made from a source
    ///
    /// # Arguments
    ///
    /// * `scope` - Where it is kept
    /// * `source` - What made it, which names its link too
    /// * `title` - Its title
    /// * `body` - Its body
    fn doc(scope: Scope, source: Source, title: &str, body: &str) -> Document {
        let (link, kind) = match &source {
            Source::Node(id) => (format!("node:{id}"), Kind::Node),
            Source::Page(path) => (format!("{path}#rows"), Kind::Section),
            Source::Decisions(id) => (format!("node:{id}#decision-1"), Kind::Decision),
            Source::Note(name) => (format!("note:{name}"), Kind::Note),
            Source::Code(path) => (format!("code:{path}"), Kind::Code),
        };
        let facets = match kind {
            Kind::Note => Facets {
                note_type: Some("gotcha".to_string()),
                ..Facets::default()
            },
            _ => Facets::default(),
        };
        Document {
            scope,
            source,
            link,
            kind,
            title: title.to_string(),
            description: String::new(),
            body: body.to_string(),
            facets,
        }
    }

    /// A plan's scope
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's name
    fn plan(plan: &str) -> Scope {
        Scope::Plan(plan.to_string())
    }

    /// A user's scope
    ///
    /// # Arguments
    ///
    /// * `user` - The user's name
    fn user(user: &str) -> Scope {
        Scope::User(user.to_string())
    }

    /// The scope and link of each hit, best first
    ///
    /// # Arguments
    ///
    /// * `index` - The index
    /// * `query` - The query
    /// * `filter` - What may be a hit
    fn found(index: &Bm25, query: &str, filter: Filter<'_>) -> Vec<(NoteScope, String)> {
        hits(index, query, &filter)
            .into_iter()
            .map(|hit| (hit.scope, hit.link))
            .collect()
    }

    /// A term in a title outranks the same term in a body, and an inflected form matches:
    /// "decisions" finds "decision" in both
    #[test]
    fn a_title_outranks_a_body_and_inflections_match() {
        let central = plan("central");
        let index = Bm25::build([
            doc(
                central.clone(),
                Source::Note("kept".to_string()),
                "kept",
                "Each decision is kept beside its node.",
            ),
            doc(
                central.clone(),
                Source::Node("C9".to_string()),
                "C9 The decision log",
                "Nothing else.",
            ),
            doc(
                central.clone(),
                Source::Node("C10".to_string()),
                "C10 Unrelated",
                "Rows alone.",
            ),
        ]);
        let wanted = SearchQuery::new("decisions").checked().unwrap();
        let filter = Filter {
            plan: Some("central"),
            user: None,
            wanted: &wanted,
        };
        let found = hits(&index, "decisions", &filter);
        // the title's first, then the body's, and nothing without the word
        let links: Vec<&str> = found.iter().map(|hit| hit.link.as_str()).collect();
        assert_eq!(links, vec!["node:C9", "note:kept"]);
        assert!(found[0].score > found[1].score);
        // the body's snippet marks the word as the text writes it
        let snippet = &found[1].snippet;
        let [from, to] = snippet.marks[0];
        assert_eq!(&snippet.text[from..to], "decision");
        assert_eq!(found[1].kind, HitKind::Note);
        assert_eq!(found[1].plan.as_deref(), Some("central"));
    }

    /// A plan's search sees its own, its project's and its asker's, the nearest of each name;
    /// every plan's sees each plan's; nobody sees another user's; and filters narrow the hits
    #[test]
    fn filters_and_nearer_scopes_decide_the_hits() {
        let page = || Source::Page("design/store.md".to_string());
        let note = |name: &str| Source::Note(name.to_string());
        let index = Bm25::build([
            // central's own node and page, and a page of the same path the project keeps
            doc(
                plan("central"),
                Source::Node("C1".to_string()),
                "C1",
                "reef",
            ),
            doc(plan("central"), page(), "Rows", "reef central page"),
            doc(Scope::Project, page(), "Rows", "reef project page"),
            // another plan's node, which a search of central never sees
            doc(plan("other"), Source::Node("O1".to_string()), "O1", "reef"),
            // a project's note, and ada's of the same name, which it hides, and one of her own
            doc(Scope::Project, note("shared"), "shared", "reef"),
            doc(user("ada"), note("shared"), "shared", "reef"),
            doc(user("ada"), note("hers"), "hers", "reef"),
            // and bob's, which ada never sees
            doc(user("bob"), note("his"), "his", "reef"),
        ]);
        let wanted = Wanted {
            limit: 50,
            ..Wanted::default()
        };
        let central = Filter {
            plan: Some("central"),
            user: Some("ada"),
            wanted: &wanted,
        };
        let mut seen = found(&index, "reef", central);
        seen.sort();
        let plan_link = |link: &str| (NoteScope::Plan, link.to_string());
        assert_eq!(
            seen,
            vec![
                plan_link("design/store.md#rows"),
                plan_link("node:C1"),
                (NoteScope::Project, "note:shared".to_string()),
                (NoteScope::Mine, "note:hers".to_string()),
            ]
        );
        // every plan's, where the project's page is no longer hidden, and still not bob's
        let every = Filter {
            plan: None,
            ..central
        };
        let mut seen = found(&index, "reef", every);
        seen.sort();
        assert_eq!(
            seen,
            vec![
                plan_link("design/store.md#rows"),
                plan_link("node:C1"),
                plan_link("node:O1"),
                (NoteScope::Project, "design/store.md#rows".to_string()),
                (NoteScope::Project, "note:shared".to_string()),
                (NoteScope::Mine, "note:hers".to_string()),
            ]
        );
        // and bob sees his own, never ada's
        let bob = Filter {
            user: Some("bob"),
            ..central
        };
        let mine: Vec<String> = found(&index, "reef", bob)
            .into_iter()
            .filter(|(scope, _)| *scope == NoteScope::Mine)
            .map(|(_, link)| link)
            .collect();
        assert_eq!(mine, vec!["note:his"]);
        // one scope's alone
        let only = Wanted {
            scope: Some(NoteScope::Mine),
            ..wanted.clone()
        };
        let seen = found(
            &index,
            "reef",
            Filter {
                wanted: &only,
                ..central
            },
        );
        assert_eq!(seen, vec![(NoteScope::Mine, "note:hers".to_string())]);
        // a note's type keeps notes, and a node's kind and status nodes, unwritten ones generic
        // and to do
        let typed = Wanted {
            note_type: Some(NoteType::Gotcha),
            ..wanted.clone()
        };
        let mut seen = found(
            &index,
            "reef",
            Filter {
                wanted: &typed,
                ..central
            },
        );
        seen.sort();
        assert_eq!(
            seen,
            vec![
                (NoteScope::Project, "note:shared".to_string()),
                (NoteScope::Mine, "note:hers".to_string()),
            ]
        );
        let kinded = Wanted {
            node_kind: NodeKind::parse("generic"),
            status: Some(Status::Todo),
            ..wanted.clone()
        };
        let seen = found(
            &index,
            "reef",
            Filter {
                wanted: &kinded,
                ..central
            },
        );
        assert_eq!(seen, vec![plan_link("node:C1")]);
        let done = Wanted {
            status: Some(Status::Done),
            ..wanted.clone()
        };
        let seen = found(
            &index,
            "reef",
            Filter {
                wanted: &done,
                ..central
            },
        );
        assert!(seen.is_empty(), "{seen:?}");
        // one kind of document's alone: the docs' sections, or the notes (C182)
        let docs = Wanted {
            within: Within::parse("docs"),
            ..wanted.clone()
        };
        let seen = found(
            &index,
            "reef",
            Filter {
                wanted: &docs,
                ..central
            },
        );
        assert_eq!(seen, vec![plan_link("design/store.md#rows")]);
        let notes = Wanted {
            within: Within::parse("notes"),
            ..wanted.clone()
        };
        let mut seen = found(
            &index,
            "reef",
            Filter {
                wanted: &notes,
                ..central
            },
        );
        seen.sort();
        assert_eq!(
            seen,
            vec![
                (NoteScope::Project, "note:shared".to_string()),
                (NoteScope::Mine, "note:hers".to_string()),
            ]
        );
    }

    /// A fused search finds by meaning what its words miss, keeps a hit both rankings hold
    /// first, and leaves out by meaning what its filter would leave out by words
    #[test]
    fn a_fused_search_finds_by_meaning_within_its_scope() {
        let central = plan("central");
        let index = Bm25::build([
            // the words' answer, the meaning's answer, and another plan's node of that meaning
            doc(
                central.clone(),
                Source::Node("C1".to_string()),
                "C1 Passwords",
                "Kept as argon2 hashes.",
            ),
            doc(
                central.clone(),
                Source::Note("secrets".to_string()),
                "secrets",
                "Credentials are salted and stretched.",
            ),
            doc(
                plan("other"),
                Source::Node("O1".to_string()),
                "O1 Secrets",
                "Credentials elsewhere.",
            ),
        ]);
        // two dimensions: passwords and credentials, and anything else
        let mut vectors = Vectors::new(2);
        vectors.insert((central.clone(), "node:C1".to_string()), 1, &[0.6, 0.8]);
        vectors.insert(
            (central.clone(), "note:secrets".to_string()),
            2,
            &[1.0, 0.0],
        );
        vectors.insert((plan("other"), "node:O1".to_string()), 3, &[1.0, 0.0]);
        let wanted = SearchQuery::new("passwords").checked().unwrap();
        let filter = Filter {
            plan: Some("central"),
            user: None,
            wanted: &wanted,
        };
        // the word and the meaning both rank C1 first; the note only by meaning, O1 never
        let found = fused(&index, &vectors, "passwords", &[1.0, 0.0], &filter);
        let links: Vec<&str> = found.iter().map(|hit| hit.link.as_str()).collect();
        assert_eq!(links, ["node:C1", "note:secrets"]);
        assert!((found[0].score - (1.0 / 61.0 + 1.0 / 62.0)).abs() < 1e-6);
        // the meaning's hit has no word to mark, so it shows its text's opening
        assert!(found[1].snippet.marks.is_empty());
        assert!(found[1].snippet.text.starts_with("Credentials"));
        // and a note's type leaves the node out of both rankings
        let mut notes = SearchQuery::new("passwords");
        notes.note_type = Some("gotcha".to_string());
        let wanted = notes.checked().unwrap();
        let filter = Filter {
            plan: Some("central"),
            user: None,
            wanted: &wanted,
        };
        let found = fused(&index, &vectors, "passwords", &[1.0, 0.0], &filter);
        let links: Vec<&str> = found.iter().map(|hit| hit.link.as_str()).collect();
        assert_eq!(links, ["note:secrets"]);
    }
}
