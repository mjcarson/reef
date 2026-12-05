//! The judged queries, from `queries.toml`: forty for each project, each naming every item that
//! answers it, written from items drawn at random before any engine ranked

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::corpus::Corpus;

/// How a query is worded
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    /// What the item is for, as its doc comment would put it
    Doc,
    /// How it does it, as its body does it
    Body,
}

/// One query with the items that answer it
#[derive(Deserialize, Debug, Clone)]
pub struct Query {
    /// The project it asks of
    pub project: String,
    /// How it is worded
    pub style: Style,
    /// What it asks, as an agent would
    pub text: String,
    /// The drawn item it was written for
    pub drawn: String,
    /// Every item that answers it, the drawn one first
    pub expect: Vec<String>,
}

/// Everything `queries.toml` holds
#[derive(Deserialize, Debug, Clone)]
pub struct Queries {
    /// The queries
    pub query: Vec<Query>,
}

impl Queries {
    /// Reads `queries.toml`
    ///
    /// # Arguments
    ///
    /// * `path` - The file to read
    pub fn load(path: &Path) -> anyhow::Result<Queries> {
        // read and parse it, saying which file was wrong
        let text = std::fs::read_to_string(path)
            .map_err(|error| anyhow::anyhow!("reading {}: {error}", path.display()))?;
        toml::from_str(&text)
            .map_err(|error| anyhow::anyhow!("parsing {}: {error}", path.display()))
    }

    /// Checks that every query asks a known project, names its drawn item first among its
    /// answers, and names only items its project's corpus holds, each once
    ///
    /// # Arguments
    ///
    /// * `corpora` - Each project's corpus, by project
    pub fn check(&self, corpora: &BTreeMap<String, Corpus>) -> anyhow::Result<()> {
        // each project's links, to look answers up in
        let links: BTreeMap<&str, BTreeSet<&str>> = corpora
            .iter()
            .map(|(project, corpus)| {
                let links = corpus.items.iter().map(|item| item.link.as_str()).collect();
                (project.as_str(), links)
            })
            .collect();
        let mut problems = Vec::new();
        for (at, query) in self.query.iter().enumerate() {
            let number = at + 1;
            let Some(known) = links.get(query.project.as_str()) else {
                problems.push(format!(
                    "query {number} asks unknown project {}",
                    query.project
                ));
                continue;
            };
            // the drawn item first, then every answer known and named once
            if query.expect.first() != Some(&query.drawn) {
                problems.push(format!("query {number} doesn't name its drawn item first"));
            }
            let mut seen = BTreeSet::new();
            for link in &query.expect {
                if !known.contains(link.as_str()) {
                    problems.push(format!("query {number} wants {link}, which isn't an item"));
                }
                if !seen.insert(link) {
                    problems.push(format!("query {number} names {link} twice"));
                }
            }
        }
        anyhow::ensure!(problems.is_empty(), "{}", problems.join("\n"));
        Ok(())
    }

    /// A project's queries, in order
    ///
    /// # Arguments
    ///
    /// * `project` - The project
    pub fn of<'a>(&'a self, project: &'a str) -> impl Iterator<Item = &'a Query> + 'a {
        self.query
            .iter()
            .filter(move |query| query.project == project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus::Item;

    /// A corpus of two items
    fn corpora() -> BTreeMap<String, Corpus> {
        let item = |link: &str| Item {
            link: link.into(),
            path: link.into(),
            kind: "fn".into(),
            member: false,
            head: String::new(),
            docs: String::new(),
            source: String::new(),
            lines: 5,
        };
        let corpus = Corpus {
            project: "reef".into(),
            commit: "abc".into(),
            files: 1,
            unread: Vec::new(),
            items: vec![item("a.rs::f"), item("b.rs::g")],
        };
        BTreeMap::from([("reef".to_string(), corpus)])
    }

    /// A query naming known items passes, and one naming an unknown item or another project
    /// is refused
    #[test]
    fn the_check_refuses_unknown_answers() {
        let good: Queries = toml::from_str(
            "[[query]]\nproject = \"reef\"\nstyle = \"doc\"\ntext = \"t\"\n\
             drawn = \"a.rs::f\"\nexpect = [\"a.rs::f\", \"b.rs::g\"]\n",
        )
        .unwrap();
        good.check(&corpora()).unwrap();
        let bad: Queries = toml::from_str(
            "[[query]]\nproject = \"reef\"\nstyle = \"body\"\ntext = \"t\"\n\
             drawn = \"a.rs::f\"\nexpect = [\"b.rs::g\", \"c.rs::h\"]\n\n\
             [[query]]\nproject = \"shoal\"\nstyle = \"doc\"\ntext = \"t\"\n\
             drawn = \"x\"\nexpect = [\"x\"]\n",
        )
        .unwrap();
        let error = bad.check(&corpora()).unwrap_err().to_string();
        assert!(
            error.contains("doesn't name its drawn item first"),
            "{error}"
        );
        assert!(error.contains("c.rs::h, which isn't an item"), "{error}");
        assert!(error.contains("unknown project shoal"), "{error}");
    }
}
