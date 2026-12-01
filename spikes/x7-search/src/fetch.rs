//! A project's corpus read from central reef, through the CLI's own client and config
//!
//! For each plan of the project: its nodes with their bodies, its own pages, and each node's
//! session decisions, made into the documents [`docs`](crate::docs) names. A book's
//! `SUMMARY.md` is a table of contents, not knowledge, so it is left out. Claude Code memory
//! files can stand in for notes, which reef doesn't keep yet (C167).

use reef_api::{DecisionKind, StoredNode};
use reef_model::PlanName;
use std::path::Path;

use crate::docs::{self, Asked, Corpus, Document, NodeText};

/// Reads a project's corpus from central reef, with stand-in notes if a directory is given
///
/// # Arguments
///
/// * `project` - The project's name
/// * `notes` - A directory of Claude Code memory files to read as notes
pub fn fetch(project: &str, notes: Option<&Path>) -> anyhow::Result<Corpus> {
    // the client's requests run on a runtime of their own
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let mut documents = runtime.block_on(read(project))?;
    // the notes, read from disk
    if let Some(dir) = notes {
        documents.extend(read_notes(dir)?);
    }
    Ok(Corpus {
        project: project.to_string(),
        documents,
    })
}

/// Reads every plan of a project into documents
///
/// # Arguments
///
/// * `project` - The project's name
async fn read(project: &str) -> anyhow::Result<Vec<Document>> {
    // the service reef's config names, signed in as the CLI is
    let conf = reef::Conf::load(None)?;
    let client = reef::Client::new(&conf)?;
    let mut documents = Vec::new();
    for plan in client.plans(project).await? {
        eprintln!("reading {}", plan.name);
        // each node, then its decisions
        let listing = client.list(&plan.name).await?;
        for stored in &listing.nodes {
            documents.push(node(stored));
            documents.extend(decisions(&client, &plan.name, &stored.spec.id).await?);
        }
        // each of its own pages but a book's table of contents
        for page in client.pages(&plan.name).await?.pages {
            if !page.path.ends_with("SUMMARY.md") {
                documents.extend(docs::page(&page.path, &page.text));
            }
        }
    }
    Ok(documents)
}

/// A stored node's document
///
/// # Arguments
///
/// * `stored` - The node as listed
fn node(stored: &StoredNode) -> Document {
    let spec = &stored.spec;
    // its why, what and details, those it has
    let description = spec
        .description
        .as_ref()
        .map(|d| {
            [&d.why, &d.what, &d.details]
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect()
        })
        .unwrap_or_default();
    docs::node(&NodeText {
        id: &spec.id,
        title: spec.title.as_deref(),
        description,
        body: spec.body.as_deref().unwrap_or(&stored.body),
        criteria: spec.acceptance.iter().map(|c| c.text.as_str()).collect(),
        choices: spec.decisions.iter().map(String::as_str).collect(),
    })
}

/// A node's session decisions as documents
///
/// # Arguments
///
/// * `client` - The client of central reef
/// * `plan` - The node's plan
/// * `id` - The node's id
async fn decisions(
    client: &reef::Client,
    plan: &PlanName,
    id: &str,
) -> anyhow::Result<Vec<Document>> {
    let name = plan.node(id)?;
    let mut documents = Vec::new();
    for decision in client.decisions(&name).await? {
        // what came of it, as the Decisions tab says it
        let outcome = decision
            .decided
            .outcome
            .as_ref()
            .map_or_else(|| "not answered yet".to_string(), |o| o.describe());
        // a plan's markdown, or its questions and their choices
        documents.push(match &decision.decided.kind {
            DecisionKind::Plan { plan, .. } => {
                docs::plan_decision(id, decision.number, plan, &outcome)
            }
            DecisionKind::Question { questions } => {
                let asked: Vec<Asked> = questions
                    .iter()
                    .map(|q| Asked {
                        question: &q.question,
                        header: &q.header,
                        choices: q
                            .options
                            .iter()
                            .map(|c| (c.label.as_str(), c.description.as_str()))
                            .collect(),
                    })
                    .collect();
                docs::question_decision(id, decision.number, &asked, &outcome)
            }
        });
    }
    Ok(documents)
}

/// Claude Code memory files read as notes, every `.md` but the `MEMORY.md` index
///
/// # Arguments
///
/// * `dir` - The memory directory
fn read_notes(dir: &Path) -> anyhow::Result<Vec<Document>> {
    // each memory file, in name order so the corpus is the same each time
    let mut paths: Vec<_> = std::fs::read_dir(dir)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    paths.sort();
    let mut notes = Vec::new();
    for path in paths {
        let is_note = path.extension().is_some_and(|ext| ext == "md")
            && path.file_name().is_some_and(|name| name != "MEMORY.md");
        if !is_note {
            continue;
        }
        // its frontmatter must name it
        let text = std::fs::read_to_string(&path)?;
        match docs::memory_note(&text) {
            Some(note) => notes.push(note),
            None => eprintln!(
                "{} has no name in its frontmatter; left out",
                path.display()
            ),
        }
    }
    Ok(notes)
}
