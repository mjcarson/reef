//! The analyzer documents and queries are split by, as X7's spike priced it
//!
//! Text is split on every character that isn't alphanumeric, each piece lowercased, then stemmed
//! by English Snowball, so "decisions" and "Decision" are both `decis`. tantivy's
//! `SimpleTokenizer`, `LowerCaser` and `Stemmer` chained do the same.
//!
//! Code is split the same way, and each run in camel case is followed by its parts too
//! ([`Analyzer::code`], C206), as X11's spike split names: `CodeView` is `codeview`, `code` and
//! `view`, so a query typing either finds it, and a snippet marks the part it matched. An
//! underscore splits a run already, so `read_blob` is `read` and `blob`.

use frostem::{Algorithm, Stemmer};
use std::collections::HashSet;

/// Splits text into the lowercased, stemmed terms the index keeps and a query is matched by
#[derive(Clone, Copy)]
pub struct Analyzer {
    /// English Snowball
    stemmer: Stemmer,
    /// Whether each run in camel case is followed by its parts, as code is split (C206)
    camel: bool,
}

impl Default for Analyzer {
    /// An analyzer stemming English, as knowledge is split
    fn default() -> Self {
        Analyzer {
            stemmer: Stemmer::new(Algorithm::English),
            camel: false,
        }
    }
}

/// The byte ranges of a run's parts, cut where its case changes: before an upper case letter
/// that follows a lower case letter or a digit, and before the last of a run of upper case
/// letters that a lower case letter follows, so `HTTPServer` is `HTTP` and `Server` (C206)
///
/// # Arguments
///
/// * `run` - A run of alphanumerics
///
/// # Examples
///
/// ```
/// use reef_service::index::analyze::parts;
///
/// let cut = |run: &str| -> Vec<String> {
///     parts(run).into_iter().map(|(from, to)| run[from..to].to_string()).collect()
/// };
/// assert_eq!(cut("CodeView"), ["Code", "View"]);
/// assert_eq!(cut("HTTPServer"), ["HTTP", "Server"]);
/// assert_eq!(cut("toJSON"), ["to", "JSON"]);
/// assert_eq!(cut("Base64Url"), ["Base64", "Url"]);
/// assert_eq!(cut("opened"), ["opened"]);
/// ```
pub fn parts(run: &str) -> Vec<(usize, usize)> {
    // the run's chars with their offsets, a cut before each that starts a part
    let chars: Vec<(usize, char)> = run.char_indices().collect();
    let mut parts = Vec::new();
    let mut from = 0;
    for (i, &(offset, c)) in chars.iter().enumerate() {
        if i == 0 || !c.is_uppercase() {
            continue;
        }
        let prev = chars[i - 1].1;
        let next_lower = chars
            .get(i + 1)
            .is_some_and(|(_, next)| next.is_lowercase());
        let cut =
            prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_lower);
        if cut && offset > from {
            parts.push((from, offset));
            from = offset;
        }
    }
    if from < run.len() {
        parts.push((from, run.len()));
    }
    parts
}

impl Analyzer {
    /// An analyzer for code: English stemmed, and each run in camel case followed by its parts,
    /// each with the bytes it was cut from (C206)
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_service::index::Analyzer;
    ///
    /// assert_eq!(Analyzer::code().terms("CodeView read_blob"), ["codeview", "code", "view", "read", "blob"]);
    /// assert_eq!(Analyzer::default().terms("CodeView"), ["codeview"]);
    /// ```
    pub fn code() -> Self {
        Analyzer {
            camel: true,
            ..Analyzer::default()
        }
    }

    /// Calls `found` with each term of a text and the byte range it was cut from
    ///
    /// # Arguments
    ///
    /// * `text` - The text to analyze
    /// * `found` - Called with each term, its first byte and the byte after its last
    pub fn each<F: FnMut(&str, usize, usize)>(&self, text: &str, found: F) {
        // every word stemmed
        self.each_starting(text, None, found);
    }

    /// Calls `found` with each term of a text that starts with one of some letters, and the byte
    /// range it was cut from, stemming no other (C171)
    ///
    /// English Snowball only ever changes a word's end, so a word's stem starts with the
    /// lowercased word's first letter, and a word whose first letter starts none of a query's
    /// terms can't stem to one. A snippet finds a query's words this way, stemming a few words of
    /// a hit's text rather than all of it.
    ///
    /// # Arguments
    ///
    /// * `text` - The text to analyze
    /// * `firsts` - The letters a term must start with, or `None` for every term
    /// * `found` - Called with each term, its first byte and the byte after its last
    pub fn each_starting<F: FnMut(&str, usize, usize)>(
        &self,
        text: &str,
        firsts: Option<&[char]>,
        mut found: F,
    ) {
        // the start of the run of alphanumerics we are in, if we are in one
        let mut start = None;
        // a buffer each piece is lowercased into, reused for every piece
        let mut lower = String::new();
        // walk the text's characters, ending each run of alphanumerics at the first that isn't
        for (offset, c) in text
            .char_indices()
            .chain(std::iter::once((text.len(), ' ')))
        {
            match (c.is_alphanumeric() && offset < text.len(), start) {
                // a run starts here
                (true, None) => start = Some(offset),
                // a run goes on
                (true, Some(_)) => (),
                // a run ends here: hand it on, then its parts if it is in camel case and code
                // is split
                (false, Some(from)) => {
                    start = None;
                    self.piece(text, from, offset, firsts, &mut lower, &mut found);
                    if !self.camel {
                        continue;
                    }
                    let cut = parts(&text[from..offset]);
                    if cut.len() > 1 {
                        for (part_from, part_to) in cut {
                            self.piece(
                                text,
                                from + part_from,
                                from + part_to,
                                firsts,
                                &mut lower,
                                &mut found,
                            );
                        }
                    }
                }
                // between runs
                (false, None) => (),
            }
        }
    }

    /// Lowercases, stems and hands on one piece of a text, unless it can't stem to a term asked
    /// for
    ///
    /// # Arguments
    ///
    /// * `text` - The text the piece is in
    /// * `from` - The piece's first byte
    /// * `to` - The byte after its last
    /// * `firsts` - The letters a term must start with, or `None` for every term
    /// * `lower` - A buffer the piece is lowercased into, reused for every piece
    /// * `found` - Called with the piece's term, its first byte and the byte after its last
    fn piece<F: FnMut(&str, usize, usize)>(
        &self,
        text: &str,
        from: usize,
        to: usize,
        firsts: Option<&[char]>,
        lower: &mut String,
        found: &mut F,
    ) {
        // a piece whose first letter starts no term asked for can't stem to one
        if let Some(firsts) = firsts {
            let first = text[from..]
                .chars()
                .next()
                .and_then(|c| c.to_lowercase().next());
            if !first.is_some_and(|first| firsts.contains(&first)) {
                return;
            }
        }
        lower.clear();
        lower.extend(text[from..to].chars().flat_map(char::to_lowercase));
        found(&self.stemmer.stem(lower), from, to);
    }

    /// The terms of a text, in order, repeats kept
    ///
    /// # Arguments
    ///
    /// * `text` - The text to analyze
    pub fn terms(&self, text: &str) -> Vec<String> {
        // collect each term the text holds
        let mut terms = Vec::new();
        self.each(text, |term, _, _| terms.push(term.to_string()));
        terms
    }

    /// A text's terms, each once, in the order they first appear, as a query takes them
    ///
    /// # Arguments
    ///
    /// * `text` - The text, such as a query
    pub fn unique_terms(&self, text: &str) -> Vec<String> {
        // keep the first of each repeated term
        let mut terms = self.terms(text);
        let mut seen = HashSet::new();
        terms.retain(|term| seen.insert(term.clone()));
        terms
    }
}

#[cfg(test)]
mod tests {
    use super::Analyzer;

    /// Text is split on non-alphanumerics, lowercased and stemmed, each term with its range
    #[test]
    fn splits_lowercases_and_stems() {
        let analyzer = Analyzer::default();
        // the pieces, lowercased and stemmed
        assert_eq!(
            analyzer.terms("Decisions: reef's x7-search, RUNNING"),
            vec!["decis", "reef", "s", "x7", "search", "run"]
        );
        // each with the bytes it was cut from
        let mut ranges = Vec::new();
        analyzer.each("ab, cd", |_, from, to| ranges.push((from, to)));
        assert_eq!(ranges, vec![(0, 2), (4, 6)]);
        // a query's terms each once, in the order they first appear
        assert_eq!(
            analyzer.unique_terms("decision Decisions index"),
            vec!["decis", "index"]
        );
    }

    /// Code's analyzer follows each run in camel case with its parts, each by the bytes it was
    /// cut from, an acronym kept whole, and knowledge's splits no run (C206)
    #[test]
    fn code_splits_camel_case_into_parts() {
        let code = Analyzer::code();
        // a type, an acronym and a fn, each run whole first
        assert_eq!(code.terms("CodeView"), vec!["codeview", "code", "view"]);
        assert_eq!(
            code.terms("HTTPServer"),
            vec!["httpserver", "http", "server"]
        );
        assert_eq!(code.terms("read_blob"), vec!["read", "blob"]);
        // each part by its own bytes, so a snippet marks the part a query matched
        let mut ranges = Vec::new();
        code.each("let v = CodeView::new();", |term, from, to| {
            ranges.push((term.to_string(), from, to))
        });
        assert_eq!(
            ranges,
            vec![
                ("let".to_string(), 0, 3),
                ("v".to_string(), 4, 5),
                ("codeview".to_string(), 8, 16),
                ("code".to_string(), 8, 12),
                ("view".to_string(), 12, 16),
                ("new".to_string(), 18, 21),
            ]
        );
        // a part is asked for by its own first letter
        let mut views = Vec::new();
        code.each_starting("CodeView", Some(&['v']), |term, from, to| {
            views.push((term.to_string(), from, to))
        });
        assert_eq!(views, vec![("view".to_string(), 4, 8)]);
        // and knowledge's analyzer keeps the run alone
        assert_eq!(Analyzer::default().terms("CodeView"), vec!["codeview"]);
    }

    /// Only the words starting with a letter asked for are stemmed, and each of those is the
    /// term `each` gives it, so no word that stems to a term starting so is missed (C171)
    #[test]
    fn a_stem_keeps_its_words_first_letter() {
        let analyzer = Analyzer::default();
        // words whose stems change most: Snowball's exceptions, its y and its long suffixes
        let text = "Dying lying tying skies skis idly gently ugly early only singly news \
                    Yearly yelling generously Ärger Über Decisions RUNNING happily x7-search";
        let mut every = Vec::new();
        analyzer.each(text, |term, from, to| {
            every.push((term.to_string(), from, to))
        });
        // each term's first letter is its word's, lowercased
        for (term, from, _) in &every {
            let word = text[*from..].chars().next().unwrap().to_lowercase().next();
            assert_eq!(term.chars().next(), word, "{term}");
        }
        // so asking for some letters gives exactly the terms starting with them
        let firsts = ['d', 'y', 'ä', 'r'];
        let mut some = Vec::new();
        analyzer.each_starting(text, Some(&firsts), |term, from, to| {
            some.push((term.to_string(), from, to))
        });
        every.retain(|(term, _, _)| term.starts_with(&firsts[..]));
        assert_eq!(some, every);
        assert_eq!(some.len(), 6, "{some:?}");
    }
}
