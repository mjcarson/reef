//! The queries ranked, from `queries.toml`: X7's twenty, and X8's forty drawn at random

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

use x7_search::docs::Corpus;

/// Which set a query comes from
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Set {
    /// X7's twenty, written from answers picked by hand
    X7,
    /// X8's forty, written from answers drawn at random
    X8,
}

/// How a query is worded
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    /// A whole question, as an agent asks a person
    Question,
    /// A few keywords, as an agent types into a search tool
    Phrase,
}

/// One query with the answer it wants
#[derive(Deserialize, Debug, Clone)]
pub struct Query {
    /// The project it asks of
    pub project: String,
    /// What it asks, as an agent would
    pub text: String,
    /// The link of the document that answers it
    pub expect: String,
    /// Which set it comes from
    pub set: Set,
    /// How it is worded
    pub style: Style,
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

    /// Checks every query's answer is a document of its project's corpus, and no answer is
    /// wanted twice
    ///
    /// # Arguments
    ///
    /// * `corpora` - Each project's corpus, by project
    pub fn check(&self, corpora: &BTreeMap<String, Corpus>) -> anyhow::Result<()> {
        let mut seen = std::collections::BTreeSet::new();
        for query in &self.query {
            // its project's corpus must hold its answer
            let corpus = corpora
                .get(&query.project)
                .ok_or_else(|| anyhow::anyhow!("no corpus for project `{}`", query.project))?;
            anyhow::ensure!(
                corpus.documents.iter().any(|doc| doc.link == query.expect),
                "`{}` wants `{}`, which {}'s corpus doesn't hold",
                query.text,
                query.expect,
                query.project
            );
            // and no other query may want the same answer
            anyhow::ensure!(
                seen.insert((&query.project, &query.expect)),
                "`{}` is wanted by two queries",
                query.expect
            );
        }
        Ok(())
    }

    /// The queries of one project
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
