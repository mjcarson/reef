//! The docs ties are written in, split into sections, and the names of code they mention
//!
//! Three sets are read: the plan's design pages and notes, from their export under `plan/src`,
//! and the docs book's `internals` pages. A section runs from a heading to the next heading, and
//! a mention belongs to the innermost heading above it. A note has no headings, so it is one
//! section, named `note:<name>`.

use std::collections::HashMap;
use std::path::Path;

/// One section of a doc
#[derive(Debug, Clone)]
pub struct Section {
    /// The doc and anchor a tie names it by, such as `design/code-ties.md#fingerprints` or
    /// `note:schema-pins`
    pub doc: String,
    /// Its heading, or the note's name
    pub heading: String,
    /// Its lines, the heading's first, to the next heading
    pub lines: Vec<String>,
}

/// One name of code a section mentions, as written
#[derive(Debug, Clone)]
pub struct Mention {
    /// The section's doc and anchor
    pub doc: String,
    /// The name, as written between backticks or in a link
    pub name: String,
    /// The line it is on
    pub line: String,
}

/// The docs X9 reads, from the repo's root: each file's path and the doc name its sections
/// take
///
/// # Arguments
///
/// * `root` - The repo's root
pub fn doc_files(root: &Path) -> anyhow::Result<Vec<(String, String)>> {
    let mut files = Vec::new();
    // each set's directory, the doc name its files take, and whether it holds notes
    let sets = [
        ("plan/src/design", "design/"),
        ("plan/src/notes", "note:"),
        ("docs/src/internals", "docs/src/internals/"),
    ];
    for (dir, prefix) in sets {
        let mut names: Vec<String> = std::fs::read_dir(root.join(dir))?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".md"))
            .collect();
        names.sort();
        for name in names {
            // a note is named without its `.md`
            let doc = if prefix == "note:" {
                format!("note:{}", name.trim_end_matches(".md"))
            } else {
                format!("{prefix}{name}")
            };
            files.push((format!("{dir}/{name}"), doc));
        }
    }
    Ok(files)
}

/// The file a doc name is read from
///
/// # Arguments
///
/// * `doc` - The doc's name, without an anchor
pub fn file_of(doc: &str) -> String {
    if let Some(note) = doc.strip_prefix("note:") {
        format!("plan/src/notes/{note}.md")
    } else if let Some(page) = doc.strip_prefix("design/") {
        format!("plan/src/design/{page}")
    } else {
        doc.to_string()
    }
}

/// A heading's anchor, as mdbook makes it: lowercased, spaces as dashes, and only letters,
/// digits, dashes and underscores kept
///
/// # Arguments
///
/// * `heading` - The heading's text
pub fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

/// The sections of one doc
///
/// # Arguments
///
/// * `doc` - The doc's name
/// * `text` - Its text
pub fn sections(doc: &str, text: &str) -> Vec<Section> {
    // a note is one section; its frontmatter's description is part of it
    if doc.starts_with("note:") {
        return vec![Section {
            doc: doc.to_string(),
            heading: doc.to_string(),
            lines: text.lines().map(str::to_string).collect(),
        }];
    }
    let mut found: Vec<Section> = Vec::new();
    let mut seen: HashMap<String, u32> = HashMap::new();
    let mut fenced = false;
    // the text before the first heading is a section of its own
    let mut current = Section {
        doc: doc.to_string(),
        heading: String::new(),
        lines: Vec::new(),
    };
    for line in text.lines() {
        // a code fence's lines are never headings
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let heading = (!fenced && line.starts_with('#'))
            .then(|| line.trim_start_matches('#'))
            .filter(|rest| rest.starts_with(' '));
        if let Some(rest) = heading {
            // a heading ends the section before it and starts its own, a repeated anchor numbered
            found.push(std::mem::replace(
                &mut current,
                Section {
                    doc: String::new(),
                    heading: rest.trim().to_string(),
                    lines: Vec::new(),
                },
            ));
            let base = slug(rest);
            let count = seen.entry(base.clone()).or_default();
            let anchor = if *count == 0 {
                base
            } else {
                format!("{base}-{count}")
            };
            *count += 1;
            current.doc = format!("{doc}#{anchor}");
        }
        current.lines.push(line.to_string());
    }
    found.push(current);
    // an empty lead before the first heading isn't a section
    found.retain(|section| section.lines.iter().any(|line| !line.trim().is_empty()));
    found
}

/// The names of code a section mentions: each backticked span and each link's target, outside
/// code fences
///
/// # Arguments
///
/// * `section` - The section
pub fn mentions(section: &Section) -> Vec<Mention> {
    let mut found = Vec::new();
    let mut fenced = false;
    for line in &section.lines {
        // a fence's lines are examples, not mentions
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        // every other backtick opens a span, which the next closes
        let mut parts = line.split('`');
        parts.next();
        while let Some(span) = parts.next() {
            found.push(Mention {
                doc: section.doc.clone(),
                name: span.to_string(),
                line: line.clone(),
            });
            parts.next();
        }
        // a markdown link's target, `](...)`, when it names a Rust file
        let mut rest = line.as_str();
        while let Some(at) = rest.find("](") {
            let after = &rest[at + 2..];
            let end = after.find(')').unwrap_or(after.len());
            let target = after[..end].split('#').next().unwrap_or_default();
            if target.ends_with(".rs") || target.ends_with('/') {
                found.push(Mention {
                    doc: section.doc.clone(),
                    name: target.to_string(),
                    line: line.clone(),
                });
            }
            rest = &after[end..];
        }
    }
    found
}
