//! The documents a project's index holds, one for each thing a search hit should open
//!
//! These are the documents `design/knowledge.md#the-index` names:
//!
//! - a node, `node:<ID>`, its title its id and title, its description its why, what and details,
//!   and its body its body, its criteria and its design choices;
//! - a page section, `path#anchor`, for each heading, under the id mdbook gives it;
//! - each *Design choices* bullet on its own, `path#anchor:<n>`, titled by its bold lead, where
//!   `anchor` is its *Design choices* heading's (such a section makes a section document only of
//!   the text outside its bullets, such as choices written as prose);
//! - each session decision, `node:<ID>#decision-<n>`: a plan's markdown, or its questions and the
//!   answers picked;
//! - each note, `note:<name>`.
//!
//! A section's or a bullet's description is the headings above it, so a hit for "the index's
//! design choices" can match the page's own words for where it sits.

use reef_render::markdown::heading_spans;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// What a document is, which says what a hit on it opens
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A node of the plan
    Node,
    /// A page's section, under one heading
    Section,
    /// One bullet of a page section's *Design choices*
    Choice,
    /// A plan or questions a session asked approval for on a node
    Decision,
    /// A note
    Note,
}

/// One document of a project's index
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Document {
    /// What a hit on it leads with and opens, such as `node:C12` or `design/store.md#rows`
    pub link: String,
    /// What it is
    pub kind: Kind,
    /// Its title, the field weighted highest
    pub title: String,
    /// Its description, weighted below its title
    pub description: String,
    /// Its body, weighted lowest
    pub body: String,
}

impl Document {
    /// Its three searched fields, in the order their boosts are listed: title, description, body
    pub fn fields(&self) -> [&str; 3] {
        [&self.title, &self.description, &self.body]
    }
}

/// A project's documents, as `fetch` wrote them
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Corpus {
    /// The project they were read from
    pub project: String,
    /// Its documents
    pub documents: Vec<Document>,
}

impl Corpus {
    /// Reads a corpus `fetch` wrote
    ///
    /// # Arguments
    ///
    /// * `path` - The corpus's JSON file
    pub fn load(path: &Path) -> anyhow::Result<Corpus> {
        // read and parse it, saying which file was wrong
        let text = std::fs::read_to_string(path)
            .map_err(|error| anyhow::anyhow!("reading {}: {error}", path.display()))?;
        serde_json::from_str(&text)
            .map_err(|error| anyhow::anyhow!("parsing {}: {error}", path.display()))
    }

    /// Writes this corpus as JSON
    ///
    /// # Arguments
    ///
    /// * `path` - Where to write it
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        // make its directory, then write it
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string(self)?)?;
        Ok(())
    }

    /// This corpus copied `times` times over, each copy's links made its own, for the sweep
    ///
    /// # Arguments
    ///
    /// * `times` - How many copies to make, the first the corpus as it is
    pub fn copied(&self, times: usize) -> Corpus {
        // every copy after the first suffixes its links, so each stays unique
        let documents = (0..times)
            .flat_map(|copy| {
                self.documents.iter().map(move |doc| {
                    let mut doc = doc.clone();
                    if copy > 0 {
                        doc.link = format!("{}~{copy}", doc.link);
                    }
                    doc
                })
            })
            .collect();
        Corpus {
            project: self.project.clone(),
            documents,
        }
    }

    /// How many documents of each kind it holds
    pub fn counts(&self) -> std::collections::BTreeMap<Kind, usize> {
        // count each kind
        let mut counts = std::collections::BTreeMap::new();
        for doc in &self.documents {
            *counts.entry(doc.kind).or_insert(0) += 1;
        }
        counts
    }
}

/// The parts of a node a document is made from
pub struct NodeText<'a> {
    /// Its id
    pub id: &'a str,
    /// Its title, if it has one
    pub title: Option<&'a str>,
    /// Its why, what and details, those it has
    pub description: Vec<&'a str>,
    /// Its body
    pub body: &'a str,
    /// Its acceptance criteria's text
    pub criteria: Vec<&'a str>,
    /// Its own design choices
    pub choices: Vec<&'a str>,
}

/// A node's document
///
/// # Arguments
///
/// * `node` - The node's parts
pub fn node(node: &NodeText) -> Document {
    // its id leads its title, so a search for the id finds it, unless the title leads with it
    let title = match node.title {
        Some(title) if title.starts_with(&format!("{} ", node.id)) => title.to_string(),
        Some(title) => format!("{} {title}", node.id),
        None => node.id.to_string(),
    };
    // its body, then its criteria and its own design choices, a line each
    let mut body = node.body.trim().to_string();
    for line in node.criteria.iter().chain(&node.choices) {
        body.push('\n');
        body.push_str(line);
    }
    Document {
        link: format!("node:{}", node.id),
        kind: Kind::Node,
        title,
        description: node.description.join("\n"),
        body: body.trim().to_string(),
    }
}

/// A page's documents: a section for each heading, a document for each *Design choices* bullet
///
/// # Arguments
///
/// * `path` - The page's path, which its links start with
/// * `text` - The page's markdown
pub fn page(path: &str, text: &str) -> Vec<Document> {
    let mut docs = Vec::new();
    // each heading with mdbook's id and its byte range
    let spans = heading_spans(text);
    // text before the first heading, if any, is a document of the page itself
    let first = spans.first().map_or(text.len(), |span| span.start);
    if !text[..first].trim().is_empty() {
        docs.push(Document {
            link: path.to_string(),
            kind: Kind::Section,
            title: path.to_string(),
            description: String::new(),
            body: text[..first].trim().to_string(),
        });
    }
    // the headings above the one we are at, by level, for each section's description
    let mut above: Vec<(u8, String)> = Vec::new();
    for (i, span) in spans.iter().enumerate() {
        // its text runs to the next heading, whatever its level
        let end = spans.get(i + 1).map_or(text.len(), |next| next.start);
        let section = text[span.end..end].trim();
        // drop the headings at its level or below from those above it
        above.retain(|(level, _)| *level < span.level);
        let breadcrumb = above
            .iter()
            .map(|(_, heading)| heading.as_str())
            .collect::<Vec<_>>()
            .join(" > ");
        // a *Design choices* section is its bullets, each on its own, and any text outside
        // them, such as choices written as prose, a section of its own
        let (choices, rest) = if span.text.trim().eq_ignore_ascii_case("design choices") {
            bullets(section)
        } else {
            (Vec::new(), section.to_string())
        };
        for (n, bullet) in choices.into_iter().enumerate() {
            docs.push(Document {
                link: format!("{path}#{}:{}", span.id, n + 1),
                kind: Kind::Choice,
                title: lead(&bullet),
                description: breadcrumb.clone(),
                body: bullet,
            });
        }
        // a section with no text of its own but its bullets makes no section document
        if !rest.is_empty() || section.is_empty() {
            docs.push(Document {
                link: format!("{path}#{}", span.id),
                kind: Kind::Section,
                title: span.text.trim().to_string(),
                description: breadcrumb,
                body: rest,
            });
        }
        above.push((span.level, span.text.trim().to_string()));
    }
    docs
}

/// The top-level bullets of a section, each with its continuation lines and sub-bullets, and
/// the text outside them
///
/// # Arguments
///
/// * `section` - The section's markdown, below its heading
fn bullets(section: &str) -> (Vec<String>, String) {
    let mut bullets: Vec<String> = Vec::new();
    let mut rest = String::new();
    // whether the line before was part of a bullet
    let mut open = false;
    for line in section.lines() {
        if line.starts_with("- ") || line.starts_with("* ") {
            // a new top-level bullet, without its marker
            bullets.push(line[2..].to_string());
            open = true;
        } else if open && (line.starts_with(' ') || line.starts_with('\t') || line.is_empty()) {
            // an indented line or a blank one goes on the bullet before it
            let bullet = bullets.last_mut().expect("an open bullet");
            bullet.push('\n');
            bullet.push_str(line);
        } else {
            // any other line ends the list, and is text of the section's own
            open = false;
            rest.push_str(line);
            rest.push('\n');
        }
    }
    let bullets = bullets.into_iter().map(|b| b.trim().to_string()).collect();
    (bullets, rest.trim().to_string())
}

/// A bullet's title: its bold lead without its closing punctuation, else its first line
///
/// # Arguments
///
/// * `bullet` - The bullet's markdown, without its marker
fn lead(bullet: &str) -> String {
    // the text between a leading `**` and the next one
    if let Some(rest) = bullet.strip_prefix("**")
        && let Some(end) = rest.find("**")
    {
        return rest[..end]
            .trim()
            .trim_end_matches(['.', ':', ',', ';'])
            .to_string();
    }
    // else its first line, cut short
    let first = bullet.lines().next().unwrap_or_default();
    first.chars().take(80).collect()
}

/// A plan a session asked approval for, as a decision's document
///
/// # Arguments
///
/// * `id` - The node it was asked on
/// * `number` - Its number on the node, from 1
/// * `plan` - The plan's markdown
/// * `outcome` - What came of it, as a person reads it
pub fn plan_decision(id: &str, number: u32, plan: &str, outcome: &str) -> Document {
    // its title is its first heading, else says whose plan it is
    let title = plan
        .lines()
        .find_map(|line| line.strip_prefix('#'))
        .map(|heading| heading.trim_start_matches('#').trim().to_string())
        .unwrap_or_else(|| format!("Plan for {id}"));
    Document {
        link: format!("node:{id}#decision-{number}"),
        kind: Kind::Decision,
        title,
        description: outcome.to_string(),
        body: plan.trim().to_string(),
    }
}

/// One question a session asked, with its choices
pub struct Asked<'a> {
    /// The question
    pub question: &'a str,
    /// Its short label
    pub header: &'a str,
    /// Each choice's label and what picking it means
    pub choices: Vec<(&'a str, &'a str)>,
}

/// Questions a session asked, as a decision's document
///
/// # Arguments
///
/// * `id` - The node they were asked on
/// * `number` - Their number on the node, from 1
/// * `questions` - The questions, each with its choices
/// * `outcome` - The answers picked, as a person reads them
pub fn question_decision(id: &str, number: u32, questions: &[Asked], outcome: &str) -> Document {
    // the questions themselves are its title
    let title = questions
        .iter()
        .map(|asked| asked.question)
        .collect::<Vec<_>>()
        .join(" ");
    // each question's label and choices are its body
    let mut body = String::new();
    for asked in questions {
        body.push_str(&format!("{}: {}\n", asked.header, asked.question));
        for (label, meaning) in &asked.choices {
            body.push_str(&format!("- {label}: {meaning}\n"));
        }
    }
    Document {
        link: format!("node:{id}#decision-{number}"),
        kind: Kind::Decision,
        title,
        description: outcome.to_string(),
        body: body.trim().to_string(),
    }
}

/// A note's document
///
/// # Arguments
///
/// * `name` - Its name
/// * `description` - Its one-line description
/// * `body` - Its markdown
pub fn note(name: &str, description: &str, body: &str) -> Document {
    Document {
        link: format!("note:{name}"),
        kind: Kind::Note,
        title: name.to_string(),
        description: description.to_string(),
        body: body.trim().to_string(),
    }
}

/// A Claude Code memory file read as a stand-in note: its frontmatter's `name` and
/// `description`, and its body
///
/// # Arguments
///
/// * `text` - The memory file's markdown, with its `---` frontmatter
pub fn memory_note(text: &str) -> Option<Document> {
    // the frontmatter between the first two `---` lines, and the body after
    let rest = text.strip_prefix("---\n")?;
    let end = rest.find("\n---")?;
    let (front, body) = (&rest[..end], &rest[end + 4..]);
    // its top-level keys, read line by line
    let key = |name: &str| {
        front.lines().find_map(|line| {
            line.strip_prefix(name)
                .and_then(|value| value.strip_prefix(':'))
                .map(|value| value.trim().trim_matches('"').to_string())
        })
    };
    Some(note(
        &key("name")?,
        &key("description").unwrap_or_default(),
        body,
    ))
}
