//! The analyzer documents and queries are split by, as X7's spike priced it
//!
//! Text is split on every character that isn't alphanumeric, each piece lowercased, then stemmed
//! by English Snowball, so "decisions" and "Decision" are both `decis`. tantivy's
//! `SimpleTokenizer`, `LowerCaser` and `Stemmer` chained do the same.

use frostem::{Algorithm, Stemmer};
use std::collections::HashSet;

/// Splits text into the lowercased, stemmed terms the index keeps and a query is matched by
#[derive(Clone, Copy)]
pub struct Analyzer {
    /// English Snowball
    stemmer: Stemmer,
}

impl Default for Analyzer {
    /// An analyzer stemming English
    fn default() -> Self {
        Analyzer {
            stemmer: Stemmer::new(Algorithm::English),
        }
    }
}

impl Analyzer {
    /// Calls `found` with each term of a text and the byte range it was cut from
    ///
    /// # Arguments
    ///
    /// * `text` - The text to analyze
    /// * `found` - Called with each term, its first byte and the byte after its last
    pub fn each<F: FnMut(&str, usize, usize)>(&self, text: &str, mut found: F) {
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
                // a run ends here: lowercase it, stem it and hand it on
                (false, Some(from)) => {
                    lower.clear();
                    lower.extend(text[from..offset].chars().flat_map(char::to_lowercase));
                    found(&self.stemmer.stem(&lower), from, offset);
                    start = None;
                }
                // between runs
                (false, None) => (),
            }
        }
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
}
