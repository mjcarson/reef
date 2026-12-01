//! The queries ranked by each engine: where the document each one wants falls in its top 10

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::docs::Corpus;
use crate::queries::{Queries, Query};
use crate::{Engine, Hit, LIMIT};

/// Where one engine placed each query's answer
pub struct Ranked {
    /// The engine
    pub engine: &'static str,
    /// Each query's answer's place in its top 10, from 1, or `None` where it isn't there
    pub places: Vec<Option<usize>>,
    /// Each query's top three links, for reading what outranked a miss
    pub tops: Vec<Vec<String>>,
}

/// Ranks every query on one engine, each over its own project's corpus
///
/// # Arguments
///
/// * `queries` - The queries
/// * `corpora` - Each project's corpus, by project
pub fn rank<E: Engine>(
    queries: &[Query],
    corpora: &BTreeMap<String, Corpus>,
) -> anyhow::Result<Ranked> {
    // one index for each project
    let mut indexes = BTreeMap::new();
    for (project, corpus) in corpora {
        indexes.insert(project.clone(), E::build(&corpus.documents)?);
    }
    let mut places = Vec::with_capacity(queries.len());
    let mut tops = Vec::with_capacity(queries.len());
    for query in queries {
        // its project's index, searched for its top 10
        let index = indexes
            .get(&query.project)
            .ok_or_else(|| anyhow::anyhow!("no corpus for project `{}`", query.project))?;
        let hits: Vec<Hit> = index.search(&query.text, LIMIT)?;
        // where its answer falls, and what led
        places.push(
            hits.iter()
                .position(|hit| hit.link == query.expect)
                .map(|at| at + 1),
        );
        tops.push(hits.iter().take(3).map(|hit| hit.link.clone()).collect());
    }
    Ok(Ranked {
        engine: E::NAME,
        places,
        tops,
    })
}

/// Checks every query's answer is a document of its project's corpus
///
/// # Arguments
///
/// * `queries` - The queries
/// * `corpora` - Each project's corpus, by project
pub fn check(queries: &Queries, corpora: &BTreeMap<String, Corpus>) -> anyhow::Result<()> {
    for query in &queries.query {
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
    }
    Ok(())
}

/// MRR@10, hits@1 and hits@5 of a set of places
///
/// # Arguments
///
/// * `places` - Each query's answer's place, or `None`
fn scores(places: &[Option<usize>]) -> (f64, usize, usize) {
    // the mean of each reciprocal place, a miss counting 0
    let mrr = places
        .iter()
        .map(|place| place.map_or(0.0, |at| 1.0 / at as f64))
        .sum::<f64>()
        / places.len() as f64;
    let hits = |within: usize| places.iter().flatten().filter(|at| **at <= within).count();
    (mrr, hits(1), hits(5))
}

/// The ranking as markdown: each query's answer's place on each engine, then each engine's
/// MRR@10, hits@1 and hits@5, overall and for each project
///
/// # Arguments
///
/// * `queries` - The queries
/// * `ranked` - Each engine's places
pub fn markdown(queries: &[Query], ranked: &[Ranked]) -> String {
    let mut out = String::new();
    // what it is, and how it was made
    out.push_str("# X7: twenty queries, ranked\n\n");
    out.push_str(
        "Each query asks what an agent would, in its own words rather than the answer's title. \
         The answer was picked from the corpus before either engine ran. Each engine's column is \
         the answer's place in its top 10, or — where it isn't there. Written by \
         `x7-search rank`.\n\n",
    );
    // a row for each query
    out.push_str("| # | Project | Query | Answer |");
    for engine in ranked {
        let _ = write!(out, " {} |", engine.engine);
    }
    out.push_str("\n|---|---|---|---|");
    for _ in ranked {
        out.push_str("---|");
    }
    out.push('\n');
    for (i, query) in queries.iter().enumerate() {
        let _ = write!(
            out,
            "| {} | {} | {} | `{}` |",
            i + 1,
            query.project,
            query.text,
            query.expect
        );
        for engine in ranked {
            match engine.places[i] {
                Some(at) => {
                    let _ = write!(out, " {at} |");
                }
                None => out.push_str(" — |"),
            }
        }
        out.push('\n');
    }
    // each engine's scores, overall and per project
    out.push_str("\n| Engine | Queries | MRR@10 | hits@1 | hits@5 |\n|---|---|---|---|---|\n");
    let mut projects: Vec<&str> = queries.iter().map(|q| q.project.as_str()).collect();
    projects.dedup();
    for engine in ranked {
        let mut sets = vec![("all".to_string(), engine.places.clone())];
        for project in &projects {
            let places = queries
                .iter()
                .zip(&engine.places)
                .filter(|(query, _)| query.project == *project)
                .map(|(_, place)| *place)
                .collect();
            sets.push((project.to_string(), places));
        }
        for (name, places) in sets {
            let (mrr, at1, at5) = scores(&places);
            let n = places.len();
            let _ = writeln!(
                out,
                "| {} | {name} | {mrr:.3} | {at1}/{n} | {at5}/{n} |",
                engine.engine
            );
        }
    }
    out
}

/// MRR@10 and hits@5 over every query, for the plan's figures
///
/// # Arguments
///
/// * `ranked` - One engine's places
pub fn summary(ranked: &Ranked) -> (f64, usize) {
    let (mrr, _, at5) = scores(&ranked.places);
    (mrr, at5)
}
