//! Grep over a project's index: a pattern matched line by line against each document's written
//! text, as ripgrep matches a file's lines (C172)
//!
//! - **ripgrep's flags.** `-F` escapes the pattern, `-i` ignores case as Unicode folds it, and
//!   `-w` bounds it by half word boundaries, `\b{start-half}(?:…)\b{end-half}`, as ripgrep 14 on
//!   does, so `-w -- -foo` still matches `-foo`. `-C N` shows N lines either side of each match.
//! - **A bad pattern says where.** The pattern is compiled as written before `-w` wraps it, so
//!   regex's error shows the asker's own pattern with a caret under its fault.
//! - **What was written, numbered from 1.** A node's title, its why, what and details, and its
//!   body; a note's name, description and body; a section's heading and text; and only the body of
//!   a design choice, a session decision or a page's opening. The headings above a section, a
//!   choice's lead, a decision's title and outcome and an opening's path are made from other text,
//!   so `Knowledge` doesn't match every section under that heading.
//! - **Scoped and filtered as a search is,** by the same [`Filter`].
//! - **In a stable order:** by scope, a plan's own first, then pages by path, nodes by id, each
//!   followed by its decisions, and notes by name, numbers in names compared as numbers, and a
//!   page's sections in its own order.
//! - **Cut at a limit of matching lines,** counted in that order. The last kept match keeps its
//!   trailing context, and a line there that matched shows as a match, as ripgrep's `-m` does.

use reef_api::{GrepDocument, GrepLine, GrepMatches, GrepQuery};
use regex::{Regex, RegexBuilder};
use std::cmp::Ordering;

use super::bm25::Bm25;
use super::documents::{Document, Kind, Source};
use super::query::{Filter, hit_kind, plan_of, scope_of};

/// A line a pattern matched: its place among its document's lines, from 0, and each match's
/// byte range in it
type Match = (usize, Vec<[usize; 2]>);

/// A document with a line the pattern matched
struct Found<'a> {
    /// The document
    doc: &'a Document,
    /// The lines grep reads of it
    lines: Vec<&'a str>,
    /// Each line it matched, in order
    matches: Vec<Match>,
}

/// The regex a grep matches each line with, built from its pattern and flags as ripgrep builds
/// its own, or what is wrong with the pattern, shown under the pattern as written
///
/// # Arguments
///
/// * `query` - The grep's pattern and flags
pub fn matcher(query: &GrepQuery) -> Result<Regex, String> {
    // the pattern as written, or escaped to match itself for `-F`
    let pattern = if query.fixed_strings {
        regex::escape(&query.pattern)
    } else {
        query.pattern.clone()
    };
    // built with `-i` if asked, a fault said under the pattern it is in
    let build = |pattern: &str| {
        RegexBuilder::new(pattern)
            .case_insensitive(query.ignore_case)
            .build()
            .map_err(|error| {
                format!(
                    "grep can't read `{}` as a regex (`-F` matches it as plain text):\n{error}",
                    query.pattern
                )
            })
    };
    // compiled alone first, so a fault is shown in the pattern as the asker wrote it
    let regex = build(&pattern)?;
    if !query.word_regexp {
        return Ok(regex);
    }
    // whole words for `-w`, bounded only on the side of each end that ripgrep checks
    build(&format!(r"\b{{start-half}}(?:{pattern})\b{{end-half}}"))
}

/// The lines grep reads of a document, in turn: what was written of it, never the text made from
/// other text
///
/// # Arguments
///
/// * `doc` - The document
pub fn written(doc: &Document) -> impl Iterator<Item = &str> {
    let fields: [&str; 3] = match doc.kind {
        // a node's title, its why, what and details, and its body; a note's name, description and
        // body
        Kind::Node | Kind::Note => [&doc.title, &doc.description, &doc.body],
        // a section's heading and text, where a page's opening is titled by its path alone
        Kind::Section if doc.title != doc.link => [&doc.title, "", &doc.body],
        // a choice's lead and a decision's title are cut from their bodies, and their
        // descriptions say where they sit or what came of them
        Kind::Section | Kind::Choice | Kind::Decision => ["", "", &doc.body],
        // an item's source, which a grep never reads, as no knowledge index holds it (C206)
        Kind::Code => ["", "", &doc.body],
    };
    fields.into_iter().flat_map(str::lines)
}

/// Each line of a document's written text a regex matches, with each match's byte range
///
/// # Arguments
///
/// * `regex` - The grep's regex
/// * `lines` - The lines grep reads of the document
fn matched(regex: &Regex, lines: &[&str]) -> Vec<Match> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| regex.is_match(line))
        .map(|(at, line)| {
            let marks = regex
                .find_iter(line)
                .map(|found| [found.start(), found.end()])
                .collect();
            (at, marks)
        })
        .collect()
}

/// Every line of an index's documents that a filter keeps which a regex matches, each document's
/// matched lines with the context around them, in grep's order and cut at the filter's limit
///
/// # Arguments
///
/// * `index` - The project's index
/// * `regex` - The grep's regex, as [`matcher`] built it
/// * `filter` - What may be matched, and how many matching lines to return
/// * `context` - How many lines to show either side of a match
pub fn grep(index: &Bm25, regex: &Regex, filter: &Filter<'_>, context: usize) -> GrepMatches {
    // every document the filter keeps that holds a line the regex matches
    let mut found: Vec<Found<'_>> = index
        .documents()
        .filter(|doc| filter.keeps(index, doc))
        .filter_map(|doc| {
            let lines: Vec<&str> = written(doc).collect();
            let matches = matched(regex, &lines);
            (!matches.is_empty()).then_some(Found {
                doc,
                lines,
                matches,
            })
        })
        .collect();
    // in grep's order, a sort that keeps a source's documents in the order they were added
    found.sort_by(|a, b| ordered(a.doc, b.doc));
    // every matching line counted, then the documents returned until the limit is reached
    let matched = found.iter().map(|found| found.matches.len()).sum();
    let mut left = filter.wanted.limit;
    let mut documents = Vec::new();
    for found in &found {
        if left == 0 {
            break;
        }
        let kept = found.matches.len().min(left);
        left -= kept;
        documents.push(shown(found, kept, context));
    }
    GrepMatches { documents, matched }
}

/// A document's matched lines grep returns, its first `kept` matches with the lines of context
/// around them, as ripgrep shows them
///
/// # Arguments
///
/// * `found` - The document and every line it matched
/// * `kept` - How many of its matches the limit leaves
/// * `context` - How many lines to show either side of a match
fn shown(found: &Found<'_>, kept: usize, context: usize) -> GrepDocument {
    let doc = found.doc;
    // a line by its place, a match if the regex matched it, cut or not, as ripgrep's `-m` shows
    // a match in the last kept one's trailing context
    let line = |at: usize| {
        let hit = found
            .matches
            .binary_search_by_key(&at, |(matched, _)| *matched)
            .ok();
        GrepLine {
            number: at + 1,
            text: found.lines[at].to_string(),
            matched: hit.is_some(),
            marks: hit.map_or_else(Vec::new, |index| found.matches[index].1.clone()),
        }
    };
    let kept = &found.matches[..kept];
    let mut lines = Vec::new();
    // the first line not shown yet, so context shared by two matches is shown once
    let mut next = 0;
    for (i, (at, _)) in kept.iter().enumerate() {
        // the context before it, from wherever the last match's ended
        let from = at.saturating_sub(context).max(next);
        lines.extend((from..*at).map(line));
        // the match itself
        lines.push(line(*at));
        // and the context after it, up to the next kept match
        let until = (at + context + 1)
            .min(found.lines.len())
            .min(kept.get(i + 1).map_or(usize::MAX, |(next, _)| *next));
        lines.extend((at + 1..until).map(line));
        next = until.max(at + 1);
    }
    GrepDocument {
        link: doc.link.clone(),
        kind: hit_kind(doc.kind),
        scope: scope_of(&doc.scope),
        plan: plan_of(&doc.scope),
        lines,
    }
}

/// Which of two documents grep prints first: by scope, then pages by path, nodes by id each
/// followed by its decisions, and notes by name, so the same documents always print in the same
/// order whatever order the index added them in
///
/// # Arguments
///
/// * `a` - One document
/// * `b` - The other
fn ordered(a: &Document, b: &Document) -> Ordering {
    let (a_rank, a_name, a_then) = source_key(&a.source);
    let (b_rank, b_name, b_then) = source_key(&b.source);
    a.scope
        .cmp(&b.scope)
        .then(a_rank.cmp(&b_rank))
        .then_with(|| natural(a_name, b_name))
        .then(a_then.cmp(&b_then))
}

/// Where a source sorts among the rest of its scope's: what it is, its name, and a node before
/// its decisions
///
/// # Arguments
///
/// * `source` - What made the document
fn source_key(source: &Source) -> (u8, &str, u8) {
    match source {
        Source::Page(path) => (0, path, 0),
        Source::Node(id) => (1, id, 0),
        Source::Decisions(id) => (1, id, 1),
        Source::Note(name) => (2, name, 0),
        Source::Code(path) => (3, path, 0),
    }
}

/// Compares two names with each run of digits as the number it is, so `C9` comes before `C10`
///
/// # Arguments
///
/// * `a` - One name
/// * `b` - The other
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (runs(a), runs(b));
    loop {
        match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                // two numbers by their value, their digits past any leading zeros, else as text
                let numbers = x.starts_with(|c: char| c.is_ascii_digit())
                    && y.starts_with(|c: char| c.is_ascii_digit());
                let order = if numbers {
                    let (x_value, y_value) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                    x_value
                        .len()
                        .cmp(&y_value.len())
                        .then_with(|| x_value.cmp(y_value))
                        .then_with(|| x.len().cmp(&y.len()))
                } else {
                    x.cmp(y)
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

/// A name's runs of ASCII digits and of anything else, in order
///
/// # Arguments
///
/// * `name` - The name to split
fn runs(name: &str) -> impl Iterator<Item = &str> {
    let mut rest = name;
    std::iter::from_fn(move || {
        // the run at the front, of digits or of anything but
        let first = rest.chars().next()?;
        let digits = first.is_ascii_digit();
        let end = rest
            .find(|c: char| c.is_ascii_digit() != digits)
            .unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        rest = after;
        Some(run)
    })
}

#[cfg(test)]
mod tests {
    use super::{grep, matcher, natural, written};
    use crate::index::bm25::Bm25;
    use crate::index::documents::{self, Document, Facets, Kind, Scope, Source};
    use crate::index::query::Filter;
    use reef_api::{GrepMatches, GrepQuery, NoteScope, StoredNote, Wanted};
    use reef_model::NoteSpec;
    use std::cmp::Ordering;

    /// A note's document in a scope, its body as given
    ///
    /// # Arguments
    ///
    /// * `scope` - Where it is kept
    /// * `name` - Its name
    /// * `body` - Its body
    fn note(scope: Scope, name: &str, body: &str) -> Document {
        let stored = StoredNote {
            note: NoteSpec {
                name: name.to_string(),
                note_type: "gotcha".to_string(),
                description: format!("About {name}"),
                links: Vec::new(),
                promote: false,
                body: body.to_string(),
                written: None,
            },
            version: 1,
            scope: Default::default(),
            stale: Vec::new(),
            flagged: Vec::new(),
        };
        documents::note(&scope, &stored)
    }

    /// A node's document in central, its title and body as given
    ///
    /// # Arguments
    ///
    /// * `id` - Its id
    /// * `body` - Its body
    fn node(id: &str, body: &str) -> Document {
        Document {
            scope: central(),
            source: Source::Node(id.to_string()),
            link: format!("node:{id}"),
            kind: Kind::Node,
            title: format!("{id} Work"),
            description: String::new(),
            body: body.to_string(),
            facets: Facets::default(),
        }
    }

    /// central's scope
    fn central() -> Scope {
        Scope::Plan("central".to_string())
    }

    /// A grep of central's index as one plan reads it, with no filter
    ///
    /// # Arguments
    ///
    /// * `index` - The index
    /// * `query` - The grep
    fn grepped(index: &Bm25, query: &GrepQuery) -> GrepMatches {
        let wanted = query.checked().unwrap();
        let filter = Filter {
            plan: Some("central"),
            user: Some("ada"),
            wanted: &wanted,
        };
        let regex = matcher(query).unwrap();
        grep(index, &regex, &filter, query.context_lines())
    }

    /// Each returned line as ripgrep prints one: `link:N:text` for a match, `link-N-text` for
    /// context
    ///
    /// # Arguments
    ///
    /// * `found` - What a grep matched
    fn rg(found: &GrepMatches) -> Vec<String> {
        found
            .documents
            .iter()
            .flat_map(|doc| {
                doc.lines.iter().map(|line| {
                    let sep = if line.matched { ':' } else { '-' };
                    format!("{}{sep}{}{sep}{}", doc.link, line.number, line.text)
                })
            })
            .collect()
    }

    /// The lines a pattern matches in a few lines of text, by their numbers, with a flag set
    ///
    /// # Arguments
    ///
    /// * `pattern` - The pattern
    /// * `flags` - What to set on the query
    fn numbers(pattern: &str, flags: fn(&mut GrepQuery)) -> Vec<usize> {
        let index = Bm25::build([note(
            central(),
            "trap",
            "Foo bar\nfoo(bar)\nfoobar\n-foo here\nFOO\na.b\naxb",
        )]);
        let mut query = GrepQuery::new(pattern);
        flags(&mut query);
        grepped(&index, &query)
            .documents
            .iter()
            .flat_map(|doc| doc.lines.iter().map(|line| line.number))
            .collect()
    }

    /// `-i`, `-F` and `-w` match the lines ripgrep's do: `rg -n`, `-i`, `-F` and `-w` over the
    /// same text, the note's name and description before it as lines 1 and 2
    #[test]
    fn flags_match_as_ripgreps_do() {
        // a regex, case kept: `foo` in `foo(bar)`, `foobar` and `-foo here`
        assert_eq!(numbers("foo", |_| ()), vec![4, 5, 6]);
        // `-i` folds case
        assert_eq!(
            numbers("foo", |query| query.ignore_case = true),
            vec![3, 4, 5, 6, 7]
        );
        // `-F` matches `(` and `.` as themselves, where a regex's `.` matches any character
        assert_eq!(numbers("a.b", |_| ()), vec![8, 9]);
        assert_eq!(numbers("a.b", |query| query.fixed_strings = true), vec![8]);
        assert_eq!(
            numbers("foo(bar)", |query| query.fixed_strings = true),
            vec![4]
        );
        // `-w` keeps whole words, so not `foobar`, and bounds a pattern only where it starts or
        // ends with a word's character, so `-foo` still matches at the start of a line
        assert_eq!(numbers("foo", |query| query.word_regexp = true), vec![4, 6]);
        assert_eq!(numbers("-foo", |query| query.word_regexp = true), vec![6]);
        assert_eq!(
            numbers("foo", |query| {
                query.word_regexp = true;
                query.ignore_case = true;
            }),
            vec![3, 4, 6, 7]
        );
        // and an alternation is a whole word as one, as `-w` wraps it in a group
        assert_eq!(
            numbers("bar|FOO", |query| query.word_regexp = true),
            vec![3, 4, 7]
        );
    }

    /// `-C` shows context either side of each match as ripgrep's does, merged where two matches'
    /// context meet, and stopping at a document's edges
    #[test]
    fn context_shows_lines_around_matches() {
        let body = "one\nhit\ntwo\nthree\nfour\nfive\nhit\nsix\nhit";
        let index = Bm25::build([note(central(), "lines", body), node("C1", "hit\nafter")]);
        let mut query = GrepQuery::new("hit");
        query.context = Some(1);
        // what `rg -n -C1 hit` prints of the same lines, the note's name and description first
        assert_eq!(
            rg(&grepped(&index, &query)),
            vec![
                "node:C1-1-C1 Work",
                "node:C1:2:hit",
                "node:C1-3-after",
                "note:lines-3-one",
                "note:lines:4:hit",
                "note:lines-5-two",
                "note:lines-8-five",
                "note:lines:9:hit",
                "note:lines-10-six",
                "note:lines:11:hit",
            ]
        );
        // two lines of context run the first two matches' context together
        query.context = Some(2);
        let found = grepped(&index, &query);
        let numbers: Vec<usize> = found.documents[1]
            .lines
            .iter()
            .map(|line| line.number)
            .collect();
        assert_eq!(numbers, vec![2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        // each match carries its byte range, and context none
        let hit = &found.documents[1].lines[2];
        assert!(hit.matched);
        assert_eq!(hit.marks, vec![[0, 3]]);
        assert!(found.documents[1].lines[0].marks.is_empty());
        assert_eq!(found.matched, 4);
    }

    /// A note's body opens at line 3, after its name and description, and the headings above a
    /// section, which aren't written in it, are never matched
    #[test]
    fn only_written_text_is_numbered() {
        let schema = note(central(), "schema-pins", "Move all three.\nThen test.");
        let lines: Vec<&str> = written(&schema).collect();
        assert_eq!(
            lines,
            vec![
                "schema-pins",
                "About schema-pins",
                "Move all three.",
                "Then test."
            ]
        );
        // a page: its opening, a section under `Knowledge`, and a design choice
        let page = documents::page(
            &central(),
            "design/knowledge.md",
            "Opening.\n\n# Knowledge\n\n## Rows\n\nRows go out.\n\n### Design choices\n\n\
             - **One write.** Atomic.\n",
        );
        let index = Bm25::build(page.into_iter().chain([schema]));
        let found = grepped(&index, &GrepQuery::new("Knowledge|Opening|One write|Move"));
        assert_eq!(
            rg(&found),
            vec![
                "design/knowledge.md:1:Opening.",
                "design/knowledge.md#knowledge:1:Knowledge",
                "design/knowledge.md#design-choices:1:1:**One write.** Atomic.",
                "note:schema-pins:3:Move all three.",
            ]
        );
    }

    /// Documents print by scope, then pages, nodes with their decisions, and notes, numbers in
    /// names compared as numbers, whatever order they were added in; and a limit cuts the
    /// matching lines in that order, keeping the last match's trailing context
    #[test]
    fn documents_print_in_order_and_a_limit_cuts() {
        let decision = Document {
            scope: central(),
            source: Source::Decisions("C9".to_string()),
            link: "node:C9#decision-1".to_string(),
            kind: Kind::Decision,
            title: "Plan".to_string(),
            description: "approved".to_string(),
            body: "# Plan\n\nhit".to_string(),
            facets: Facets::default(),
        };
        let index = Bm25::build([
            note(Scope::User("ada".to_string()), "mine", "hit"),
            note(Scope::Project, "shared", "hit"),
            note(central(), "own", "hit"),
            node("C10", "hit"),
            decision,
            node("C9", "hit\nhit"),
            documents::page(&central(), "design/a.md", "# A\n\nhit\n")
                .into_iter()
                .next()
                .unwrap(),
        ]);
        let mut query = GrepQuery::new("hit");
        let found = grepped(&index, &query);
        let links: Vec<&str> = found
            .documents
            .iter()
            .map(|doc| doc.link.as_str())
            .collect();
        assert_eq!(
            links,
            vec![
                "design/a.md#a",
                "node:C9",
                "node:C9#decision-1",
                "node:C10",
                "note:own",
                "note:shared",
                "note:mine",
            ]
        );
        assert_eq!(found.documents[5].scope, NoteScope::Project);
        assert_eq!(found.documents[0].plan.as_deref(), Some("central"));
        // the first two matching lines alone, the second within C9, and a match in its trailing
        // context shown as a match
        query.limit = Some(2);
        query.context = Some(1);
        let found = grepped(&index, &query);
        assert_eq!(
            rg(&found),
            vec![
                "design/a.md#a-1-A",
                "design/a.md#a:2:hit",
                "node:C9-1-C9 Work",
                "node:C9:2:hit",
                "node:C9:3:hit",
            ]
        );
        assert_eq!(found.matched, 8);
        assert_eq!(found.returned(), 3);
        // numbers in names compare as numbers
        assert_eq!(natural("C9", "C10"), Ordering::Less);
        assert_eq!(natural("C10", "C10#a"), Ordering::Less);
        assert_eq!(natural("x007", "x7"), Ordering::Greater);
        assert_eq!(natural("design/b.md", "design/a.md"), Ordering::Greater);
    }

    /// A grep's filters are a search's: only the asker's own notes, only one scope, a node's
    /// status
    #[test]
    fn filters_are_a_searchs() {
        let index = Bm25::build([
            note(Scope::User("ada".to_string()), "hers", "hit"),
            note(Scope::User("bob".to_string()), "his", "hit"),
            node("C1", "hit"),
        ]);
        // ada's grep finds her note and the node, never bob's
        let found = grepped(&index, &GrepQuery::new("hit"));
        let links: Vec<&str> = found
            .documents
            .iter()
            .map(|doc| doc.link.as_str())
            .collect();
        assert_eq!(links, vec!["node:C1", "note:hers"]);
        // one scope's alone
        let wanted = Wanted {
            scope: Some(NoteScope::Mine),
            limit: 10,
            ..Wanted::default()
        };
        let filter = Filter {
            plan: Some("central"),
            user: Some("ada"),
            wanted: &wanted,
        };
        let regex = matcher(&GrepQuery::new("hit")).unwrap();
        let found = grep(&index, &regex, &filter, 0);
        assert_eq!(found.documents.len(), 1);
        assert_eq!(found.documents[0].link, "note:hers");
    }

    /// A pattern regex can't read is refused under the pattern as written, with a caret at its
    /// fault, even when `-w` wraps it; `-F` reads the same text as itself
    #[test]
    fn a_bad_pattern_says_where() {
        let mut query = GrepQuery::new("rows (open");
        query.word_regexp = true;
        let error = matcher(&query).unwrap_err();
        assert!(
            error.starts_with("grep can't read `rows (open` as a regex"),
            "{error}"
        );
        // regex's own message: the pattern as written, a caret under the open group, and why
        let lines: Vec<&str> = error.lines().collect();
        assert_eq!(lines[1], "regex parse error:", "{error}");
        assert_eq!(lines[2].trim(), "rows (open", "{error}");
        let caret = lines[3].find('^').unwrap() - lines[2].find('r').unwrap();
        assert_eq!(caret, 5, "{error}");
        assert_eq!(lines[4], "error: unclosed group", "{error}");
        // and as plain text it is fine
        query.fixed_strings = true;
        assert!(matcher(&query).is_ok());
    }
}
