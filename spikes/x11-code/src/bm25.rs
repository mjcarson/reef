//! Items searched by words: X7's in-house BM25, as C171 ranks knowledge, over each item's path,
//! its doc comments and head, and its source, in that order of weight, names split into their
//! words

use x7_search::Engine as _;
use x7_search::Hit;
use x7_search::docs::{Document, Kind};
use x7_search::inhouse::InHouse;

use crate::corpus::Item;
use crate::split::split;

/// An item as a document BM25 indexes: its path its title, its docs and head its description,
/// and its source its body, each with its names split
///
/// # Arguments
///
/// * `item` - The item
pub fn document(item: &Item) -> Document {
    Document {
        link: item.link.clone(),
        // the kind is never read by a search, only by X7's reports
        kind: Kind::Node,
        title: split(&item.path),
        description: split(&format!("{}\n{}", item.docs, item.head)),
        body: split(&item.source),
    }
}

/// A project's items indexed by words
pub struct Words {
    /// The in-house index
    index: InHouse,
}

impl Words {
    /// Indexes every item
    ///
    /// # Arguments
    ///
    /// * `items` - The items
    pub fn build(items: &[Item]) -> anyhow::Result<Words> {
        // each item as a document, then the index of them
        let docs: Vec<Document> = items.iter().map(document).collect();
        Ok(Words {
            index: InHouse::build(&docs)?,
        })
    }

    /// The best items for a query, best first, its names split as items' are
    ///
    /// # Arguments
    ///
    /// * `query` - The query
    /// * `limit` - How many to return at most
    pub fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Hit>> {
        self.index.search(&split(query), limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An item, its path and source given
    ///
    /// # Arguments
    ///
    /// * `link` - Its link
    /// * `path` - Its path
    /// * `source` - Its source
    fn item(link: &str, path: &str, source: &str) -> Item {
        Item {
            link: link.into(),
            path: path.into(),
            kind: "fn".into(),
            member: false,
            head: String::new(),
            docs: String::new(),
            source: source.into(),
            lines: 1,
        }
    }

    /// A part of a camel-case name finds its item, as does the whole name
    #[test]
    fn a_part_of_a_name_finds_it() {
        let items = vec![
            item("a.rs::opened", "app::CodeView::opened", "fn opened() {}"),
            item("b.rs::drawn", "app::Board::drawn", "fn drawn() {}"),
        ];
        let words = Words::build(&items).unwrap();
        for query in ["view", "CodeView", "code view"] {
            let hits = words.search(query, 10).unwrap();
            assert_eq!(hits[0].link, "a.rs::opened", "{query}");
        }
    }
}
