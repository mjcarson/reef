//! Every query's answers placed by every engine: BM25, each model alone, and each model fused
//! with BM25
//!
//! A query may name several items that answer it, any of which serves an agent, so a query is
//! found at 5 where any of its answers is in an engine's top 5, as X8 counted one answer. Recall
//! at 5 is the share of queries found at 5, and MRR@10 the mean of the reciprocal place of each
//! query's first answer in the top 10, a miss counting 0. Against BM25, the queries an engine
//! moves into or out of the top 5 are counted, with an exact two-sided sign test.

use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use x7_search::{Hit, LIMIT};
use x8_semantic::model::Role;

use crate::DEPTH;
use crate::bm25::Words;
use crate::corpus::Corpus;
use crate::fuse::{K, fuse};
use crate::model::ModelName;
use crate::queries::{Queries, Query, Style};
use crate::vectors::Vectors;

/// One way of searching
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// X7's in-house BM25 over items' words, names split
    Bm25,
    /// A model's vectors alone
    Model(ModelName),
    /// BM25 and a model's vectors, fused
    Hybrid(ModelName),
}

impl Engine {
    /// Every engine over some models: BM25, each model, then each model's hybrid
    ///
    /// # Arguments
    ///
    /// * `models` - The models
    pub fn all(models: &[ModelName]) -> Vec<Engine> {
        let mut engines = vec![Engine::Bm25];
        engines.extend(models.iter().copied().map(Engine::Model));
        engines.extend(models.iter().copied().map(Engine::Hybrid));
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

/// Where one engine placed each query's answers
#[derive(Serialize, Debug, Clone)]
pub struct Placed {
    /// The engine
    pub engine: String,
    /// Each query's first answer's place in its top 10, from 1, or `None` where none is there
    pub places: Vec<Option<usize>>,
    /// Each query's top five links, for reading what outranked a miss
    pub tops: Vec<Vec<String>>,
}

impl Placed {
    /// Records where a query's first answer fell in a ranking
    ///
    /// # Arguments
    ///
    /// * `query` - The query
    /// * `hits` - The engine's hits for it, best first
    fn record(&mut self, query: &Query, hits: &[Hit]) {
        // the first answer's place in the top 10, and the top five
        self.places.push(place(query, hits));
        self.tops
            .push(hits.iter().take(5).map(|hit| hit.link.clone()).collect());
    }
}

/// The place of a query's first answer among a ranking's top 10, from 1
///
/// # Arguments
///
/// * `query` - The query
/// * `hits` - The ranking, best first
pub fn place(query: &Query, hits: &[Hit]) -> Option<usize> {
    hits.iter()
        .take(LIMIT)
        .position(|hit| query.expect.contains(&hit.link))
        .map(|at| at + 1)
}

/// Ranks every query on every engine, each over its own project's items
///
/// # Arguments
///
/// * `queries` - The queries
/// * `corpora` - Each project's items, by project
/// * `vectors` - The folder `embed` cached each project's vectors in
/// * `models` - The models to rank with
pub fn rank(
    queries: &Queries,
    corpora: &BTreeMap<String, Corpus>,
    vectors: &Path,
    models: &[ModelName],
) -> anyhow::Result<Vec<Placed>> {
    // each project's words and each model's vectors of it, read at the same commit
    let mut words = BTreeMap::new();
    let mut cached = BTreeMap::new();
    for (project, corpus) in corpora {
        words.insert(project.clone(), Words::build(&corpus.items)?);
        for name in models {
            let loaded = Vectors::load(&Vectors::stem(vectors, project, *name))?;
            anyhow::ensure!(
                loaded.header.commit == corpus.commit
                    && loaded.header.links.len() == corpus.items.len(),
                "{project}'s {} vectors aren't of its corpus; embed it again",
                name.slug()
            );
            cached.insert((project.clone(), *name), loaded);
        }
    }
    // each model, loaded once, to embed the queries
    let loaded = models
        .iter()
        .map(|name| Ok((*name, name.load(1)?)))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let engines = Engine::all(models);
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
        let lexical = words[&query.project].search(&query.text, DEPTH)?;
        placed[at(Engine::Bm25)].record(query, &lexical);
        for (name, model) in &loaded {
            // the model's ranking, then the two fused
            let vector = model.embed(std::slice::from_ref(&query.text), Role::Query)?;
            let semantic = cached[&(query.project.clone(), *name)].search(&vector, DEPTH);
            placed[at(Engine::Model(*name))].record(query, &semantic);
            let fused = fuse(&[&lexical, &semantic], K, LIMIT);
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
    /// The group: all, a project, a style, or a project's style
    pub group: String,
    /// How many queries it holds
    pub queries: usize,
    /// The share found at 5
    pub recall_at_5: f64,
    /// The mean of each first answer's reciprocal place in the top 10, a miss counting 0
    pub mrr_at_10: f64,
    /// How many have an answer first
    pub hits_at_1: usize,
    /// How many have an answer in the top 5
    pub hits_at_5: usize,
    /// Queries it finds at 5 that BM25 doesn't
    pub gains: usize,
    /// Queries BM25 finds at 5 that it doesn't
    pub losses: usize,
    /// The exact two-sided sign test's p over the gains and losses
    pub p: f64,
}

/// A group of queries the scores are broken down by
type Group = (&'static str, fn(&Query) -> bool);

/// The groups: every query, each project, each style, and each project's styles
pub const GROUPS: [Group; 9] = [
    ("all", |_| true),
    ("reef", |q| q.project == "reef"),
    ("shoal", |q| q.project == "shoal"),
    ("doc", |q| q.style == Style::Doc),
    ("body", |q| q.style == Style::Body),
    ("reef doc", |q| q.project == "reef" && q.style == Style::Doc),
    ("reef body", |q| {
        q.project == "reef" && q.style == Style::Body
    }),
    ("shoal doc", |q| {
        q.project == "shoal" && q.style == Style::Doc
    }),
    ("shoal body", |q| {
        q.project == "shoal" && q.style == Style::Body
    }),
];

/// The exact two-sided sign test's p for some gains and losses: twice the chance of a split
/// at least as lopsided under a fair coin, at most 1
///
/// # Arguments
///
/// * `gains` - How many moved one way
/// * `losses` - How many moved the other
pub fn sign_test(gains: usize, losses: usize) -> f64 {
    // the binomial tail at or beyond the smaller side, over n fair flips
    let n = gains + losses;
    if n == 0 {
        return 1.0;
    }
    let low = gains.min(losses);
    let mut choose = 1.0f64;
    let mut tail = 0.0f64;
    for k in 0..=low {
        if k > 0 {
            choose = choose * (n - k + 1) as f64 / k as f64;
        }
        tail += choose;
    }
    (2.0 * tail / 2f64.powi(n as i32)).min(1.0)
}

/// Each engine's scores over each group
///
/// # Arguments
///
/// * `queries` - The queries
/// * `placed` - Each engine's places, BM25's first
pub fn scores(queries: &Queries, placed: &[Placed]) -> Vec<Score> {
    let mut scores = Vec::new();
    let found = |place: &Option<usize>| place.is_some_and(|at| at <= 5);
    for (group, keep) in GROUPS {
        // the group's queries, by index
        let members: Vec<usize> = (0..queries.query.len())
            .filter(|&i| keep(&queries.query[i]))
            .collect();
        for engine in placed {
            let n = members.len().max(1) as f64;
            let within = |k: usize| {
                members
                    .iter()
                    .filter(|&&i| engine.places[i].is_some_and(|at| at <= k))
                    .count()
            };
            // against BM25's top 5, query by query
            let gains = members
                .iter()
                .filter(|&&i| found(&engine.places[i]) && !found(&placed[0].places[i]))
                .count();
            let losses = members
                .iter()
                .filter(|&&i| !found(&engine.places[i]) && found(&placed[0].places[i]))
                .count();
            scores.push(Score {
                engine: engine.engine.clone(),
                group: group.to_string(),
                queries: members.len(),
                recall_at_5: within(5) as f64 / n,
                mrr_at_10: members
                    .iter()
                    .map(|&i| engine.places[i].map_or(0.0, |at| 1.0 / at as f64))
                    .sum::<f64>()
                    / n,
                hits_at_1: within(1),
                hits_at_5: within(5),
                gains,
                losses,
                p: sign_test(gains, losses),
            });
        }
    }
    scores
}

/// The ranking as markdown: each group's scores on each engine, the moves against BM25, then
/// each query's place
///
/// # Arguments
///
/// * `queries` - The queries
/// * `placed` - Each engine's places
/// * `scores` - Each engine's scores over each group
pub fn markdown(queries: &Queries, placed: &[Placed], scores: &[Score]) -> String {
    let mut out = String::new();
    // what it is, and how it was made
    let _ = writeln!(out, "# X11: {} queries, ranked\n", queries.query.len());
    out.push_str(
        "Each query names every item that answers it, written from items drawn at random \
         (`runs/drawn.md`) before any engine ran. A query is found at 5 where any of its answers \
         is in the engine's top 5; recall@5 is the share of a group's queries found at 5, and \
         MRR@10 the mean reciprocal place of each query's first answer. Written by \
         `x11-code rank`.\n\n",
    );
    let score = |group: &str, engine: &str| {
        scores
            .iter()
            .find(|s| s.group == group && s.engine == engine)
    };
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
                let value = score(group, &engine.engine).map_or(0.0, figure);
                let _ = write!(out, " {value:.3} |");
            }
            out.push('\n');
        }
        out.push('\n');
    }
    // the moves into and out of BM25's top 5, over every query
    out.push_str("Against BM25's top 5, over every query:\n\n");
    out.push_str("| Engine | Gains | Losses | p |\n|---|---:|---:|---:|\n");
    for engine in placed.iter().skip(1) {
        if let Some(s) = score("all", &engine.engine) {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {:.4} |",
                engine.engine, s.gains, s.losses, s.p
            );
        }
    }
    out.push('\n');
    // a row for each query: its first answer's place on each engine
    out.push_str("| # | Project | Style | Query | Answers |");
    for engine in placed {
        let _ = write!(out, " {} |", engine.engine);
    }
    out.push_str("\n|---|---|---|---|---|");
    out.push_str(&"---|".repeat(placed.len()));
    out.push('\n');
    for (i, query) in queries.query.iter().enumerate() {
        let answers: Vec<String> = query
            .expect
            .iter()
            .map(|link| format!("`{link}`"))
            .collect();
        let _ = write!(
            out,
            "| {} | {} | {:?} | {} | {} |",
            i + 1,
            query.project,
            query.style,
            query.text.replace('|', "\\|"),
            answers.join("<br>").replace('|', "\\|")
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

    /// A query of a project and style, answered by `a` or `b`
    ///
    /// # Arguments
    ///
    /// * `project` - Its project
    /// * `style` - Its style
    fn query(project: &str, style: Style) -> Query {
        Query {
            project: project.into(),
            style,
            text: String::new(),
            drawn: "a".into(),
            expect: vec!["a".into(), "b".into()],
        }
    }

    /// Hits by link
    ///
    /// # Arguments
    ///
    /// * `links` - The links, best first
    fn hits(links: &[&str]) -> Vec<Hit> {
        links
            .iter()
            .map(|link| Hit {
                link: link.to_string(),
                score: 0.0,
            })
            .collect()
    }

    /// Any answer places a query, the first one found counting
    #[test]
    fn any_answer_places_a_query() {
        let q = query("reef", Style::Doc);
        assert_eq!(place(&q, &hits(&["x", "b", "a"])), Some(2));
        assert_eq!(place(&q, &hits(&["x", "y"])), None);
        let eleven: Vec<String> = (0..10).map(|i| format!("z{i}")).collect();
        let mut far: Vec<&str> = eleven.iter().map(String::as_str).collect();
        far.push("a");
        assert_eq!(place(&q, &hits(&far)), None);
    }

    /// Recall@5 counts queries found at 5, MRR@10 their reciprocal places, and moves are
    /// counted against BM25
    #[test]
    fn recall_mrr_and_moves() {
        // four queries: two of each project
        let queries = Queries {
            query: vec![
                query("reef", Style::Doc),
                query("reef", Style::Body),
                query("shoal", Style::Doc),
                query("shoal", Style::Body),
            ],
        };
        let placed = vec![
            Placed {
                engine: "BM25".into(),
                places: vec![Some(1), Some(5), Some(6), None],
                tops: vec![Vec::new(); 4],
            },
            Placed {
                engine: "m".into(),
                places: vec![Some(2), None, Some(3), Some(4)],
                tops: vec![Vec::new(); 4],
            },
        ];
        let scores = scores(&queries, &placed);
        let bm25 = scores
            .iter()
            .find(|s| s.group == "all" && s.engine == "BM25")
            .unwrap();
        assert!((bm25.recall_at_5 - 0.5).abs() < 1e-9);
        assert!((bm25.mrr_at_10 - (1.0 + 0.2 + 1.0 / 6.0) / 4.0).abs() < 1e-9);
        let m = scores
            .iter()
            .find(|s| s.group == "all" && s.engine == "m")
            .unwrap();
        assert_eq!((m.hits_at_5, m.gains, m.losses), (3, 2, 1));
        let shoal = scores
            .iter()
            .find(|s| s.group == "shoal" && s.engine == "m")
            .unwrap();
        assert_eq!((shoal.queries, shoal.gains, shoal.losses), (2, 2, 0));
    }

    /// The sign test matches the binomial's exact tails
    #[test]
    fn the_sign_test_is_exact() {
        assert!((sign_test(12, 0) - 2.0 / 4096.0).abs() < 1e-12);
        assert!((sign_test(15, 4) - 0.019_212).abs() < 1e-5);
        assert_eq!(sign_test(0, 0), 1.0);
        assert_eq!(sign_test(3, 3), 1.0);
    }
}
