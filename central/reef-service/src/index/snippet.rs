//! A hit's snippet: a few words of its text around the query's words it matched (C171)
//!
//! X7 chose an in-house index over tantivy, so there is no `SnippetGenerator` to lean on. A
//! snippet is cut by the byte ranges the index's own [`Analyzer`] gives each word of a field, so a
//! word is matched as the search matched it, stemmed: a search for "decisions" marks "decision".
//!
//! - **The field with the best window.** Of a hit's description and body, the one holding a
//!   window of at most [`WIDTH`] bytes with the most distinct query terms, then the most
//!   matches. The description wins a tie, since it is the hit's own summary.
//! - **Cut at words.** The snippet opens up to [`LEAD`] bytes before the window's first match, at
//!   a word's start, and runs [`WIDTH`] bytes, at least to its last match, ending at a word's end,
//!   with `…` where the text was cut.
//! - **One line of plain words.** Runs of whitespace become one space and markdown's `**` is
//!   dropped, so a snippet reads as a line whatever the text's layout, and a mark drawn bold can't
//!   run into the text's own bold.
//! - **A hit only its title matched** shows its description's opening, else its body's, with no
//!   marks.

use reef_api::Snippet;

use super::analyze::Analyzer;
use super::documents::Document;

/// How many bytes of text a snippet holds, about, before its `…`
pub const WIDTH: usize = 160;

/// How many bytes before its first match a snippet may open
pub const LEAD: usize = 40;

/// What `**` markdown's bold is written with, which a snippet drops
const BOLD: &str = "**";

/// One query term found in a field's text
#[derive(Debug, Clone, Copy)]
struct Found {
    /// Its first byte
    from: usize,
    /// The byte after its last
    to: usize,
    /// Which of the query's terms it is
    term: usize,
}

/// How good a window of matches is: more distinct terms first, then more matches
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    /// How many of the query's terms it holds
    distinct: usize,
    /// How many matches it holds
    count: usize,
}

/// The best window of a field's matches
struct Window<'a> {
    /// How good it is
    rank: Rank,
    /// The field's text
    text: &'a str,
    /// Every match in the field, in order
    found: Vec<Found>,
    /// The window's first match
    first: usize,
    /// The match after its last
    last: usize,
}

/// A hit's snippet: its description's or body's words around the query's terms it matched, or its
/// opening if it matched none there
///
/// # Arguments
///
/// * `analyzer` - The analyzer the index split the document by
/// * `doc` - The hit's document
/// * `terms` - The query's terms, each once, as the analyzer gives them
pub fn snippet(analyzer: &Analyzer, doc: &Document, terms: &[String]) -> Snippet {
    // the best window of each field holding a term, the description's kept on a tie
    let mut best: Option<Window<'_>> = None;
    for text in [doc.description.as_str(), doc.body.as_str()] {
        let found = found(analyzer, text, terms);
        let Some((rank, first, last)) = window(&found, terms.len()) else {
            continue;
        };
        if best.as_ref().is_none_or(|kept| rank > kept.rank) {
            best = Some(Window {
                rank,
                text,
                found,
                first,
                last,
            });
        }
    }
    match best {
        // cut around the window, marking every match the cut holds
        Some(window) => cut(&window),
        // a hit its title alone matched opens its description, else its body
        None if !doc.description.trim().is_empty() => opening(&doc.description),
        None => opening(&doc.body),
    }
}

/// Every query term a field's text holds, in order
///
/// # Arguments
///
/// * `analyzer` - The analyzer the index split the document by
/// * `text` - The field's text
/// * `terms` - The query's terms
fn found(analyzer: &Analyzer, text: &str, terms: &[String]) -> Vec<Found> {
    // each word the analyzer cuts that is one of the terms, by its range, stemming only the
    // words that start as a term does
    let firsts: Vec<char> = terms
        .iter()
        .filter_map(|term| term.chars().next())
        .collect();
    let mut found = Vec::new();
    analyzer.each_starting(text, Some(&firsts), |term, from, to| {
        if let Some(term) = terms.iter().position(|wanted| wanted == term) {
            found.push(Found { from, to, term });
        }
    });
    found
}

/// The run of matches that fits in [`WIDTH`] bytes with the most distinct terms, then the most
/// matches, the earliest of equals: its rank, its first match and the match after its last
///
/// # Arguments
///
/// * `found` - Every match in a field, in order
/// * `terms` - How many terms the query has
fn window(found: &[Found], terms: usize) -> Option<(Rank, usize, usize)> {
    let mut best: Option<(Rank, usize, usize)> = None;
    let mut seen = vec![false; terms];
    for first in 0..found.len() {
        // every match from this one that ends within the width, this one always
        seen.fill(false);
        let mut rank = Rank {
            distinct: 0,
            count: 0,
        };
        let mut last = first;
        while last < found.len() && (last == first || found[last].to - found[first].from <= WIDTH) {
            if !seen[found[last].term] {
                seen[found[last].term] = true;
                rank.distinct += 1;
            }
            rank.count += 1;
            last += 1;
        }
        // a later window must be better to win
        if best.is_none_or(|(kept, _, _)| rank > kept) {
            best = Some((rank, first, last));
        }
    }
    best
}

/// A snippet cut around a window: from a word's start up to [`LEAD`] bytes before its first
/// match to a word's end about [`WIDTH`] bytes on, every match within it marked
///
/// # Arguments
///
/// * `window` - The window to cut around
fn cut(window: &Window<'_>) -> Snippet {
    let text = window.text;
    let first = window.found[window.first].from;
    let last = window.found[window.last - 1].to;
    // open up to the lead before the first match, at a word's start
    let mut start = floor(text, first.saturating_sub(LEAD));
    if start > 0 && !text[..start].ends_with(char::is_whitespace) {
        // past the word we landed in, or at the match if no space comes first
        start = text[start..first]
            .char_indices()
            .find(|(_, c)| c.is_whitespace())
            .map_or(first, |(at, c)| start + at + c.len_utf8());
    }
    // run the width from there, at least to the last match, ending at a word's end
    let mut end = ceil(text, (start + WIDTH).max(last));
    if end < text.len() && !text[end..].starts_with(char::is_whitespace) {
        // back to the last space after the last match, else on to the next one
        end = match text[last..end].rfind(char::is_whitespace) {
            Some(at) => last + at,
            None => text[end..]
                .find(char::is_whitespace)
                .map_or(text.len(), |at| end + at),
        };
    }
    // the words, each match within them marked where it lands
    let mut snippet = Snippet::default();
    if start > 0 {
        snippet.text.push_str("… ");
    }
    let mut at = start;
    for found in &window.found {
        // a match outside the cut, or within one marked already, such as a camel-case name's
        // part after the whole name (C206), is left unmarked
        if found.from < start || found.to > end || found.from < at {
            continue;
        }
        plain(&mut snippet.text, &text[at..found.from]);
        let from = snippet.text.len();
        snippet.text.push_str(&text[found.from..found.to]);
        snippet.marks.push([from, snippet.text.len()]);
        at = found.to;
    }
    plain(&mut snippet.text, &text[at..end]);
    close(&mut snippet, end < text.len());
    snippet
}

/// A snippet of a text's opening, cut at a word's end about [`WIDTH`] bytes in, with no marks
///
/// # Arguments
///
/// * `text` - The text to open
fn opening(text: &str) -> Snippet {
    let text = text.trim();
    // the width, back to the last space within it if it ends mid-word
    let mut end = ceil(text, WIDTH);
    if end < text.len()
        && !text[end..].starts_with(char::is_whitespace)
        && let Some(at) = text[..end].rfind(char::is_whitespace)
    {
        end = at;
    }
    let mut snippet = Snippet::default();
    plain(&mut snippet.text, &text[..end]);
    close(&mut snippet, end < text.len());
    snippet
}

/// Ends a snippet: its trailing space dropped, and `…` after it if the text goes on
///
/// # Arguments
///
/// * `snippet` - The snippet to end
/// * `cut` - Whether its text goes on past it
fn close(snippet: &mut Snippet, cut: bool) {
    // no mark ends in a space, so trimming the end moves none
    let kept = snippet.text.trim_end().len();
    snippet.text.truncate(kept);
    if cut {
        snippet.text.push_str(" …");
    }
}

/// Adds a piece of text to a snippet as plain words: whitespace runs as one space, never one
/// first, and markdown's `**` dropped
///
/// # Arguments
///
/// * `out` - The snippet's text so far
/// * `piece` - The text to add
fn plain(out: &mut String, piece: &str) {
    for c in piece.replace(BOLD, "").chars() {
        if !c.is_whitespace() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
}

/// The char boundary at or before a byte
///
/// # Arguments
///
/// * `text` - The text
/// * `at` - The byte
fn floor(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The char boundary at or after a byte, at most the text's end
///
/// # Arguments
///
/// * `text` - The text
/// * `at` - The byte
fn ceil(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at += 1;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::{LEAD, WIDTH, snippet};
    use crate::index::analyze::Analyzer;
    use crate::index::documents::{Document, Facets, Kind, Scope, Source};
    use reef_api::Snippet;

    /// A section's document with a description and a body
    ///
    /// # Arguments
    ///
    /// * `description` - Its description
    /// * `body` - Its body
    fn doc(description: &str, body: &str) -> Document {
        Document {
            scope: Scope::Project,
            source: Source::Page("design/store.md".to_string()),
            link: "design/store.md#rows".to_string(),
            kind: Kind::Section,
            title: "Rows".to_string(),
            description: description.to_string(),
            body: body.to_string(),
            facets: Facets::default(),
        }
    }

    /// The snippet of a document for a query
    ///
    /// # Arguments
    ///
    /// * `doc` - The document
    /// * `query` - The query
    fn of(doc: &Document, query: &str) -> Snippet {
        let analyzer = Analyzer::default();
        let terms = analyzer.unique_terms(query);
        snippet(&analyzer, doc, &terms)
    }

    /// The words a snippet marks
    ///
    /// # Arguments
    ///
    /// * `snippet` - The snippet
    fn marked(snippet: &Snippet) -> Vec<&str> {
        snippet
            .marks
            .iter()
            .map(|[from, to]| &snippet.text[*from..*to])
            .collect()
    }

    /// A match far into a long text is cut around at words, `…` either side, its stemmed form
    /// marked as written
    #[test]
    fn a_match_is_cut_around_at_words() {
        let filler = "word ".repeat(60);
        let body = format!("{filler}the decisions were kept\nin   rows {filler}");
        let snippet = of(&doc("", &body), "decision");
        // opened and closed at words, with the text cut either side
        assert!(snippet.text.starts_with("… word "), "{}", snippet.text);
        assert!(snippet.text.ends_with(" word …"), "{}", snippet.text);
        // the match marked as the text writes it, and its spaces on one line
        assert_eq!(marked(&snippet), vec!["decisions"]);
        assert!(snippet.text.contains("decisions were kept in rows"));
        // no longer than its lead, its width and its marks
        assert!(snippet.text.len() <= LEAD + WIDTH + 10, "{}", snippet.text);
        // and it opens no more than its lead before the match
        let at = snippet.marks[0][0];
        assert!(at <= LEAD + "… ".len(), "{at}");
    }

    /// The window with the most distinct terms wins over an earlier one with fewer
    #[test]
    fn the_window_with_most_terms_wins() {
        let filler = "pad ".repeat(80);
        let body = format!("rows first. {filler} then rows and shards together.");
        let snippet = of(&doc("", &body), "rows shards");
        assert_eq!(marked(&snippet), vec!["rows", "shards"]);
        assert!(snippet.text.starts_with("… "), "{}", snippet.text);
    }

    /// Markdown's bold is dropped, so a mark is never inside the text's own, and the description
    /// wins a tie with the body
    #[test]
    fn bold_is_dropped_and_the_description_wins_a_tie() {
        let snippet = of(&doc("", "**One write.** Atomic,\n  and checked."), "write");
        assert_eq!(snippet.text, "One write. Atomic, and checked.");
        assert_eq!(marked(&snippet), vec!["write"]);
        // the same one term in each field: the description's
        let snippet = of(&doc("A write here.", "A write there."), "writes");
        assert_eq!(snippet.text, "A write here.");
        // but a body with more of the query's terms beats it
        let snippet = of(
            &doc("A write here.", "A write of rows there."),
            "write rows",
        );
        assert_eq!(snippet.text, "A write of rows there.");
        assert_eq!(marked(&snippet), vec!["write", "rows"]);
    }

    /// A hit only its title matched opens its description, else its body, unmarked
    #[test]
    fn a_title_hit_opens_its_text() {
        let snippet = of(&doc("Rows go out together.", "Body text."), "zebra");
        assert_eq!(
            snippet,
            Snippet {
                text: "Rows go out together.".to_string(),
                marks: Vec::new(),
            }
        );
        let long = "many words ".repeat(40);
        let snippet = of(&doc("", &long), "zebra");
        assert!(snippet.text.ends_with(" …"), "{}", snippet.text);
        assert!(snippet.text.len() <= WIDTH + " …".len());
        assert!(snippet.marks.is_empty());
        // and a document with no text has an empty snippet
        assert_eq!(of(&doc("", ""), "zebra"), Snippet::default());
    }

    /// Text that isn't ASCII is cut at char boundaries
    #[test]
    fn text_is_cut_at_chars() {
        let filler = "ünïcødé ".repeat(40);
        let body = format!("{filler}rows {filler}");
        let snippet = of(&doc("", &body), "rows");
        assert_eq!(marked(&snippet), vec!["rows"]);
    }
}
