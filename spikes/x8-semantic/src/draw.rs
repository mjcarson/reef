//! The answers X8's new queries are written for, drawn at random before any engine ranks
//!
//! Each project's documents are drawn by kind, so every kind is asked about. Only documents with
//! enough text to ask about are drawn, never one an X7 query wants already. A seeded shuffle
//! orders each kind, so the draw can be made again, and the documents after the first few are
//! spares, taken in order where a drawn one is something no agent would ask for.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use x7_search::docs::{Corpus, Document, Kind};

/// The fewest characters a drawn document's text holds
pub const MIN_CHARS: usize = 200;

/// A small seeded generator, splitmix64, so a draw needs no crate and is the same every time
pub struct SplitMix(u64);

impl SplitMix {
    /// A generator from a seed
    ///
    /// # Arguments
    ///
    /// * `seed` - The seed
    pub fn new(seed: u64) -> Self {
        SplitMix(seed)
    }

    /// The next number
    pub fn next_u64(&mut self) -> u64 {
        // splitmix64's step and mix
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Shuffles a slice in place, Fisher-Yates
    ///
    /// # Arguments
    ///
    /// * `items` - The slice to shuffle
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        // swap each place from the end with one at or before it
        for i in (1..items.len()).rev() {
            let j = (self.next_u64() % (i as u64 + 1)) as usize;
            items.swap(i, j);
        }
    }
}

/// How many characters a document's text holds, over its three fields
///
/// # Arguments
///
/// * `doc` - The document
pub fn chars(doc: &Document) -> usize {
    doc.fields().iter().map(|field| field.chars().count()).sum()
}

/// Each kind's documents of a corpus in a seeded order, those an X7 query wants and those too
/// short to ask about left out
///
/// # Arguments
///
/// * `corpus` - The project's documents
/// * `taken` - The links X7's queries want
/// * `seed` - The draw's seed
pub fn draw<'a>(
    corpus: &'a Corpus,
    taken: &BTreeSet<String>,
    seed: u64,
) -> BTreeMap<Kind, Vec<&'a Document>> {
    // each kind's candidates, in the corpus's order
    let mut kinds: BTreeMap<Kind, Vec<&Document>> = BTreeMap::new();
    for doc in &corpus.documents {
        if chars(doc) >= MIN_CHARS && !taken.contains(&doc.link) {
            kinds.entry(doc.kind).or_default().push(doc);
        }
    }
    // each kind shuffled by its own generator, so one kind's size never moves another's draw
    for (offset, docs) in kinds.values_mut().enumerate() {
        SplitMix::new(seed.wrapping_add(offset as u64 * 1_000_003)).shuffle(docs);
    }
    kinds
}

/// The draw as markdown: each kind's drawn documents in order, its spares after a rule
///
/// # Arguments
///
/// * `project` - The project drawn from
/// * `kinds` - Each kind's documents in their drawn order
/// * `each` - How many of each kind are asked about
/// * `spares` - How many more of each kind are listed, to take in order
pub fn markdown(
    project: &str,
    kinds: &BTreeMap<Kind, Vec<&Document>>,
    each: usize,
    spares: usize,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "## {project}\n");
    out.push_str("| Kind | # | Link | Title | Chars |\n|---|---:|---|---|---:|\n");
    for (kind, docs) in kinds {
        for (i, doc) in docs.iter().take(each + spares).enumerate() {
            // a spare is marked as one
            let place = if i < each {
                format!("{}", i + 1)
            } else {
                format!("spare {}", i + 1 - each)
            };
            let _ = writeln!(
                out,
                "| {kind:?} | {place} | `{}` | {} | {} |",
                doc.link,
                doc.title.replace('|', "\\|"),
                chars(doc)
            );
        }
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same seed shuffles the same way, and a different one differently
    #[test]
    fn a_seed_shuffles_the_same_every_time() {
        // two shuffles of one seed, and one of another
        let mut a: Vec<u32> = (0..50).collect();
        let mut b = a.clone();
        let mut c = a.clone();
        SplitMix::new(8).shuffle(&mut a);
        SplitMix::new(8).shuffle(&mut b);
        SplitMix::new(9).shuffle(&mut c);
        assert_eq!(a, b);
        assert_ne!(a, c);
        // a shuffle keeps every item
        let mut sorted = a.clone();
        sorted.sort();
        assert_eq!(sorted, (0..50).collect::<Vec<_>>());
    }
}
