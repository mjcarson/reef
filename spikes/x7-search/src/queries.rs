//! The queries ranked and timed, and the patterns grep is timed with, from `queries.toml`

use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use std::path::Path;

/// One query with the answer it wants
#[derive(Deserialize, Debug, Clone)]
pub struct Query {
    /// The project it asks of
    pub project: String,
    /// What it asks, as an agent would
    pub text: String,
    /// The link of the document that answers it
    pub expect: String,
}

/// How a grep pattern is matched
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// As a fixed string, as `-F` would
    Literal,
    /// As a fixed string, ignoring case, as `-F -i` would
    IgnoreCase,
    /// As a regex
    Regex,
}

/// One grep pattern
#[derive(Deserialize, Debug, Clone)]
pub struct Pattern {
    /// The pattern's text
    pub pattern: String,
    /// How it is matched
    pub mode: Mode,
}

impl Pattern {
    /// The regex this pattern matches lines by
    pub fn regex(&self) -> anyhow::Result<Regex> {
        // a literal is escaped, and `-i` matches either case
        let source = match self.mode {
            Mode::Literal | Mode::IgnoreCase => regex::escape(&self.pattern),
            Mode::Regex => self.pattern.clone(),
        };
        Ok(RegexBuilder::new(&source)
            .case_insensitive(self.mode == Mode::IgnoreCase)
            .build()?)
    }

    /// The pattern as ripgrep's command line would give it
    pub fn describe(&self) -> String {
        match self.mode {
            Mode::Literal => format!("-F '{}'", self.pattern),
            Mode::IgnoreCase => format!("-F -i '{}'", self.pattern),
            Mode::Regex => format!("'{}'", self.pattern),
        }
    }
}

/// Everything `queries.toml` holds
#[derive(Deserialize, Debug, Clone)]
pub struct Queries {
    /// The queries, ten for each project
    pub query: Vec<Query>,
    /// The grep patterns
    pub grep: Vec<Pattern>,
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
}
