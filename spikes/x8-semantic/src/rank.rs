//! Every query's answer placed by every engine: BM25, each model alone, and each model fused
//! with BM25
//!
//! Each query wants one document, so recall at 5 is the share of queries whose answer is in an
//! engine's top 5. MRR@10 is reported beside it, as X7 reported it.

use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use x7_search::docs::Corpus;
use x7_search::inhouse::InHouse;
use x7_search::{Engine as _, Hit, LIMIT};

use crate::DEPTH;
use crate::hybrid::{K, fuse};
use crate::model::{ModelName, Role};
use crate::queries::{Queries, Query, Set, Style};
use crate::vectors::Vectors;

/// One way of searching
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// X7's in-house BM25, as C171 ranks
    Bm25,
    /// A model's vectors alone
    Model(ModelName),
    /// BM25 and a model's vectors, fused
    Hybrid(ModelName),
}

impl Engine {
    /// Every engine: BM25, each model, then each model's hybrid
    pub fn all() -> Vec<Engine> {
        let mut engines = vec![Engine::Bm25];
        engines.extend(ModelName::ALL.map(Engine::Model));
        engines.extend(ModelName::ALL.map(Engine::Hybrid));
        engines
    }

    /// Its name, as the tables give it
    pub fn label(self) -> String {
        match self {
            Engine::Bm25 => "BM25".to_string(),
            Engine::Model(name) => name.slug().to_string(),
            Engine::Hybrid(name) => format!("BM25 + {}", name.slug()),
        }
    }
}

/// Where one engine placed each query's answer
#[derive(Serialize, Debug, Clone)]
pub struct Placed {
    /// The engine
    pub engine: String,
    /// Each query's answer's place in its top 10, from 1, or `None` where it isn't there
    pub places: Vec<Option<usize>>,
    /// Each query's top five links, for reading what outranked a miss
    pub tops: Vec<Vec<String>>,
}

impl Placed {
    /// Records where a query's answer fell in a ranking
    ///
    /// # Arguments
    ///
    /// * `query` - The query
    /// * `hits` - The engine's hits for it, best first
    fn record(&mut self, query: &Query, hits: &[Hit]) {
        // its place in the top 10, and the top five
        self.places.push(
            hits.iter()
                .take(LIMIT)
                .position(|hit| hit.link == query.expect)
                .map(|at| at + 1),
        );
        self.tops
            .push(hits.iter().take(5).map(|hit| hit.link.clone()).collect());
    }
}

/// Ranks every query on every engine, each over its own project's corpus
///
/// # Arguments
///
/// * `queries` - The queries
/// * `corpora` - Each project's corpus, by project
/// * `vectors` - The folder `embed` cached each project's vectors in
pub fn rank(
    queries: &Queries,
    corpora: &BTreeMap<String, Corpus>,
    vectors: &Path,
) -> anyhow::Result<Vec<Placed>> {
    // each project's BM25 index and each model's vectors of it
    let mut indexes = BTreeMap::new();
    let mut cached = BTreeMap::new();
    for (project, corpus) in corpora {
        indexes.insert(project.clone(), InHouse::build(&corpus.documents)?);
        for name in ModelName::ALL {
            let stem = Vectors::stem(vectors, project, name);
            cached.insert((project.clone(), name), Vectors::load(&stem)?);
        }
    }
    // each model, loaded once, to embed the queries
    let models = ModelName::ALL
        .iter()
        .map(|name| Ok((*name, name.load()?)))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let engines = Engine::all();
    let mut placed: Vec<Placed> = engines
        .iter()
        .map(|engine| Placed {
            engine: engine.label(),
            places: Vec::new(),
            tops: Vec::new(),
        })
        .collect();
    let at = |engine: Engine| engines.iter().position(|e| *e == engine).unwrap_or(0);
    for query in &queries.query {
        // BM25's ranking, deep enough to fuse
        let bm25 = indexes[&query.project].search(&query.text, DEPTH)?;
        placed[at(Engine::Bm25)].record(query, &bm25);
        for (name, model) in &models {
            // the model's ranking, then the two fused
            let vector = model.embed(std::slice::from_ref(&query.text), Role::Query)?;
            let hits = cached[&(query.project.clone(), *name)].search(&vector, DEPTH);
            placed[at(Engine::Model(*name))].record(query, &hits);
            let fused = fuse(&[&bm25, &hits], K, LIMIT);
            placed[at(Engine::Hybrid(*name))].record(query, &fused);
        }
    }
    Ok(placed)
}

/// One engine's scores over a group of queries
#[derive(Serialize, Debug, Clone)]
pub struct Score {
    /// The engine
    pub engine: String,
    /// The group: all, a set, a style or a project
    pub group: String,
    /// How many queries it holds
    pub queries: usize,
    /// The share whose answer is in the top 5
    pub recall_at_5: f64,
    /// The mean of each answer's reciprocal place in the top 10, a miss counting 0
    pub mrr_at_10: f64,
    /// How many have their answer first
    pub hits_at_1: usize,
    /// How many have their answer in the top 5
    pub hits_at_5: usize,
}

/// A group of queries the scores are broken down by
type Group = (&'static str, fn(&Query) -> bool);

/// The groups: every query, each set, each style and each project
const GROUPS: [Group; 7] = [
    ("all", |_| true),
    ("X7's 20", |q| q.set == Set::X7),
    ("X8's 40", |q| q.set == Set::X8),
    ("questions", |q| q.style == Style::Question),
    ("phrases", |q| q.style == Style::Phrase),
    ("reef", |q| q.project == "reef"),
    ("shoal", |q| q.project == "shoal"),
];

/// Each engine's scores over each group
///
/// # Arguments
///
/// * `queries` - The queries
/// * `placed` - Each engine's places
pub fn scores(queries: &Queries, placed: &[Placed]) -> Vec<Score> {
    let mut scores = Vec::new();
    for (group, keep) in GROUPS {
        for engine in placed {
            // the places of this group's queries
            let places: Vec<Option<usize>> = queries
                .query
                .iter()
                .zip(&engine.places)
                .filter(|(query, _)| keep(query))
                .map(|(_, place)| *place)
                .collect();
            let n = places.len().max(1) as f64;
            let within = |k: usize| places.iter().flatten().filter(|at| **at <= k).count();
            scores.push(Score {
                engine: engine.engine.clone(),
                group: group.to_string(),
                queries: places.len(),
                recall_at_5: within(5) as f64 / n,
                mrr_at_10: places
                    .iter()
                    .map(|place| place.map_or(0.0, |at| 1.0 / at as f64))
                    .sum::<f64>()
                    / n,
                hits_at_1: within(1),
                hits_at_5: within(5),
            });
        }
    }
    scores
}

/// The ranking as markdown: each group's scores on each engine, then each query's place
///
/// # Arguments
///
/// * `queries` - The queries
/// * `placed` - Each engine's places
/// * `scores` - Each engine's scores over each group
pub fn markdown(queries: &Queries, placed: &[Placed], scores: &[Score]) -> String {
    let mut out = String::new();
    // what it is, and how it was made
    let _ = writeln!(out, "# X8: {} queries, ranked\n", queries.query.len());
    out.push_str(
        "Each query wants one document. X7's twenty were written from answers picked by hand; \
         X8's forty from answers drawn at random (`runs/drawn.md`), before any engine ran. \
         Recall@5 is the share of a group's queries whose answer is in the engine's top 5. \
         Written by `x8-semantic rank`.\n\n",
    );
    // a table of recall@5 and one of MRR@10, a row for each engine and a column for each group
    for (title, figure) in [
        ("Recall@5", (|s: &Score| s.recall_at_5) as fn(&Score) -> f64),
        ("MRR@10", |s: &Score| s.mrr_at_10),
    ] {
        let _ = write!(out, "| {title} |");
        for (group, _) in GROUPS {
            let n = scores
                .iter()
                .find(|s| s.group == group)
                .map_or(0, |s| s.queries);
            let _ = write!(out, " {group} ({n}) |");
        }
        out.push_str("\n|---|");
        out.push_str(&"---:|".repeat(GROUPS.len()));
        out.push('\n');
        for engine in placed {
            let _ = write!(out, "| {} |", engine.engine);
            for (group, _) in GROUPS {
                let value = scores
                    .iter()
                    .find(|s| s.group == group && s.engine == engine.engine)
                    .map_or(0.0, figure);
                let _ = write!(out, " {value:.3} |");
            }
            out.push('\n');
        }
        out.push('\n');
    }
    // a row for each query: its answer's place on each engine
    out.push_str("| # | Project | Set | Style | Query | Answer |");
    for engine in placed {
        let _ = write!(out, " {} |", engine.engine);
    }
    out.push_str("\n|---|---|---|---|---|---|");
    out.push_str(&"---|".repeat(placed.len()));
    out.push('\n');
    for (i, query) in queries.query.iter().enumerate() {
        let _ = write!(
            out,
            "| {} | {} | {:?} | {:?} | {} | `{}` |",
            i + 1,
            query.project,
            query.set,
            query.style,
            query.text.replace('|', "\\|"),
            query.expect
        );
        for engine in placed {
            match engine.places[i] {
                Some(at) => {
                    let _ = write!(out, " {at} |");
                }
                None => out.push_str(" — |"),
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A query of a set and style
    ///
    /// # Arguments
    ///
    /// * `set` - Its set
    /// * `style` - Its style
    fn query(set: Set, style: Style) -> Query {
        Query {
            project: "reef".into(),
            text: String::new(),
            expect: String::new(),
            set,
            style,
        }
    }

    /// Recall@5 counts answers in the top 5, MRR@10 their reciprocal places
    #[test]
    fn recall_and_mrr_from_places() {
        // four queries: placed 1st, 5th, 6th and nowhere
        let queries = Queries {
            query: vec![
                query(Set::X7, Style::Question),
                query(Set::X7, Style::Question),
                query(Set::X8, Style::Phrase),
                query(Set::X8, Style::Phrase),
            ],
        };
        let placed = vec![Placed {
            engine: "BM25".into(),
            places: vec![Some(1), Some(5), Some(6), None],
            tops: vec![Vec::new(); 4],
        }];
        let scores = scores(&queries, &placed);
        let all = scores.iter().find(|s| s.group == "all").unwrap();
        assert_eq!(all.queries, 4);
        assert!((all.recall_at_5 - 0.5).abs() < 1e-9);
        assert!((all.mrr_at_10 - (1.0 + 0.2 + 1.0 / 6.0) / 4.0).abs() < 1e-9);
        assert_eq!((all.hits_at_1, all.hits_at_5), (1, 2));
        // and a group keeps only its own
        let x8 = scores.iter().find(|s| s.group == "X8's 40").unwrap();
        assert_eq!((x8.queries, x8.hits_at_5), (2, 0));
    }
}
