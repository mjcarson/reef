//! The items X11's queries are written for, drawn at random before any engine ranks
//!
//! Each project's items are drawn alike, so each kind is asked about as often as the code holds
//! it. Only items of a kind an agent searches for, fns, types, traits, constants, statics, type
//! aliases and macros, of at least [`MIN_LINES`] lines of their own, are drawn. A seeded shuffle
//! orders them, so the draw can be made again. The first are asked about, each query's style
//! alternating from `doc` to `body` in the draw's order, and those after them are spares, taken
//! in order where a drawn one is something no agent would search for.

use std::fmt::Write as _;

use x8_semantic::draw::SplitMix;

use crate::corpus::{Corpus, Item};

/// The fewest lines of its own a drawn item holds
pub const MIN_LINES: usize = 5;

/// The kinds of item drawn
pub const KINDS: [&str; 9] = [
    "fn", "struct", "enum", "union", "trait", "const", "static", "type", "macro",
];

/// Whether an item may be drawn
///
/// # Arguments
///
/// * `item` - The item
pub fn drawable(item: &Item) -> bool {
    KINDS.contains(&item.kind.as_str()) && item.lines >= MIN_LINES
}

/// A project's drawable items in their drawn order
///
/// # Arguments
///
/// * `corpus` - The project's items
/// * `seed` - The draw's seed
pub fn draw(corpus: &Corpus, seed: u64) -> Vec<&Item> {
    // every drawable item, shuffled by the seed
    let mut items: Vec<&Item> = corpus.items.iter().filter(|item| drawable(item)).collect();
    SplitMix::new(seed).shuffle(&mut items);
    items
}

/// The style the query for the drawn item at an index is written in
///
/// # Arguments
///
/// * `at` - The item's index in the draw, from 0
pub fn style(at: usize) -> &'static str {
    if at % 2 == 0 { "doc" } else { "body" }
}

/// A project's draw as markdown: the items asked about, then the spares
///
/// # Arguments
///
/// * `corpus` - The project's items
/// * `drawn` - Its items in their drawn order
/// * `asked` - How many are asked about
/// * `spares` - How many spares to list after them
pub fn markdown(corpus: &Corpus, drawn: &[&Item], asked: usize, spares: usize) -> String {
    // the project and its pool, then a row for each drawn item
    let pool = corpus.items.iter().filter(|item| drawable(item)).count();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "## {} at `{}`\n\n{} items, {} of them drawable.\n",
        corpus.project,
        &corpus.commit[..12.min(corpus.commit.len())],
        corpus.items.len(),
        pool
    );
    out.push_str("| # | Style | Kind | Lines | Item |\n|---:|---|---|---:|---|\n");
    for (at, item) in drawn.iter().take(asked).enumerate() {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | `{}` |",
            at + 1,
            style(at),
            item.kind,
            item.lines,
            item.link
        );
    }
    out.push_str("\nSpares, in order:\n\n");
    for item in drawn.iter().skip(asked).take(spares) {
        let _ = writeln!(
            out,
            "- {} `{}` ({} lines)",
            item.kind, item.link, item.lines
        );
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An item of a kind and length
    ///
    /// # Arguments
    ///
    /// * `link` - Its link
    /// * `kind` - Its kind
    /// * `lines` - Its own lines
    fn item(link: &str, kind: &str, lines: usize) -> Item {
        Item {
            link: link.into(),
            path: link.into(),
            kind: kind.into(),
            member: false,
            head: String::new(),
            docs: String::new(),
            source: String::new(),
            lines,
        }
    }

    /// Only long enough items of an asked kind are drawn, in the same order for a seed
    #[test]
    fn the_draw_keeps_asked_kinds_and_is_seeded() {
        let corpus = Corpus {
            project: "reef".into(),
            commit: "abc".into(),
            files: 1,
            unread: Vec::new(),
            items: vec![
                item("a", "fn", 10),
                item("b", "fn", 2),
                item("c", "mod", 50),
                item("d", "impl", 9),
                item("e", "struct", 5),
                item("f", "macro", 7),
            ],
        };
        let drawn: Vec<&str> = draw(&corpus, 11).iter().map(|i| i.link.as_str()).collect();
        let mut sorted = drawn.clone();
        sorted.sort();
        assert_eq!(sorted, ["a", "e", "f"]);
        let again: Vec<&str> = draw(&corpus, 11).iter().map(|i| i.link.as_str()).collect();
        assert_eq!(drawn, again);
        assert_eq!((style(0), style(1), style(2)), ("doc", "body", "doc"));
    }
}
