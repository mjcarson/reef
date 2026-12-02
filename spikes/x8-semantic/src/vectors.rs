//! A corpus's window vectors, searched by brute force, a document scored by its best window
//!
//! At X8's sizes, thousands of windows of at most 768 dimensions, a flat scan of every vector is
//! a few milliseconds at most, so no approximate index is tried. A replaced document's windows
//! are marked dead and its new ones added at the end, as the in-house index tombstones a slot.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;

use x7_search::Hit;
use x7_search::docs::Document;

use crate::chunk::{Chunk, Chunker};
use crate::model::{Embedder, ModelName, Role, dot};
use crate::{mib, ms, peak_rss};

/// A dead window's owner
const DEAD: u32 = u32::MAX;

/// How many windows are embedded between progress lines
const STEP: usize = 2048;

/// What a cache's JSON keeps beside its raw vectors
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Header {
    /// The model that embedded them
    pub model: ModelName,
    /// How many dimensions each has
    pub dims: usize,
    /// Each document's link, by its index in the corpus
    pub links: Vec<String>,
    /// Each window's document, by index
    pub owners: Vec<u32>,
    /// How long cutting and embedding the whole corpus took
    pub build_ms: f64,
    /// The process's peak resident set once it had, in MiB
    pub peak_rss_mib: f64,
}

/// A corpus's window vectors
pub struct Vectors {
    /// Everything but the vectors themselves
    pub header: Header,
    /// Each window's vector, one after another
    pub data: Vec<f32>,
}

impl Vectors {
    /// Cuts every document into windows and embeds each, timed
    ///
    /// # Arguments
    ///
    /// * `name` - The model's name
    /// * `model` - The model
    /// * `chunker` - What cuts documents into windows
    /// * `docs` - The corpus's documents
    pub fn build(
        name: ModelName,
        model: &dyn Embedder,
        chunker: &Chunker,
        docs: &[Document],
    ) -> anyhow::Result<Vectors> {
        // every document's windows
        let start = Instant::now();
        let chunks = chunker.chunks(docs)?;
        eprintln!(
            "{}: {} documents cut into {} windows in {:.0} ms",
            name.slug(),
            docs.len(),
            chunks.len(),
            ms(start)
        );
        // each window embedded, a step at a time, saying how far it has got
        let mut data = Vec::with_capacity(chunks.len() * model.dims());
        for (step, part) in chunks.chunks(STEP).enumerate() {
            let texts: Vec<String> = part.iter().map(|chunk| chunk.text.clone()).collect();
            data.extend(model.embed(&texts, Role::Passage)?);
            eprintln!(
                "{}: {} of {} windows embedded, {:.1} s",
                name.slug(),
                (step * STEP + part.len()),
                chunks.len(),
                ms(start) / 1e3
            );
        }
        let build_ms = ms(start);
        Ok(Vectors {
            header: Header {
                model: name,
                dims: model.dims(),
                links: docs.iter().map(|doc| doc.link.clone()).collect(),
                owners: chunks.iter().map(|chunk| chunk.doc as u32).collect(),
                build_ms,
                peak_rss_mib: mib(peak_rss()?),
            },
            data,
        })
    }

    /// How many windows it holds, dead ones included
    pub fn windows(&self) -> usize {
        self.header.owners.len()
    }

    /// The bytes its vectors take
    pub fn bytes(&self) -> usize {
        self.data.len() * std::mem::size_of::<f32>()
    }

    /// The best documents for a query's vector, best first, each by its best window
    ///
    /// # Arguments
    ///
    /// * `query` - The query's normalised vector
    /// * `limit` - How many documents to return at most
    pub fn search(&self, query: &[f32], limit: usize) -> Vec<Hit> {
        // each document's best window
        let dims = self.header.dims;
        let mut best = vec![f32::NEG_INFINITY; self.header.links.len()];
        for (window, &owner) in self.header.owners.iter().enumerate() {
            if owner == DEAD {
                continue;
            }
            let score = dot(query, &self.data[window * dims..(window + 1) * dims]);
            let slot = &mut best[owner as usize];
            if score > *slot {
                *slot = score;
            }
        }
        top(&best, limit)
            .into_iter()
            .map(|(doc, score)| Hit {
                link: self.header.links[doc].clone(),
                score,
            })
            .collect()
    }

    /// Replaces one document's windows with new ones
    ///
    /// # Arguments
    ///
    /// * `chunks` - The document's new windows, each naming it
    /// * `vectors` - Their vectors, one after another
    pub fn replace(&mut self, chunks: &[Chunk], vectors: &[f32]) {
        // its old windows are dead
        if let Some(first) = chunks.first() {
            for owner in &mut self.header.owners {
                if *owner == first.doc as u32 {
                    *owner = DEAD;
                }
            }
        }
        // and its new ones added at the end
        self.header
            .owners
            .extend(chunks.iter().map(|chunk| chunk.doc as u32));
        self.data.extend_from_slice(vectors);
    }

    /// Where a project's vectors by a model are kept, without an extension
    ///
    /// # Arguments
    ///
    /// * `dir` - The cache's folder
    /// * `project` - The project
    /// * `name` - The model
    pub fn stem(dir: &Path, project: &str, name: ModelName) -> PathBuf {
        dir.join(format!("{project}-{}", name.slug()))
    }

    /// Writes them as `<stem>.json`, the header, and `<stem>.f32`, the raw vectors
    ///
    /// # Arguments
    ///
    /// * `stem` - Where to write them, without an extension
    pub fn save(&self, stem: &Path) -> anyhow::Result<()> {
        // the folder, the header, then every float in little-endian order
        if let Some(dir) = stem.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(
            stem.with_extension("json"),
            serde_json::to_string(&self.header)?,
        )?;
        let bytes: Vec<u8> = self.data.iter().flat_map(|x| x.to_le_bytes()).collect();
        std::fs::write(stem.with_extension("f32"), bytes)?;
        Ok(())
    }

    /// Reads what `save` wrote
    ///
    /// # Arguments
    ///
    /// * `stem` - Where they were written, without an extension
    pub fn load(stem: &Path) -> anyhow::Result<Vectors> {
        // the header, then the floats it describes
        let json = stem.with_extension("json");
        let header: Header = serde_json::from_str(
            &std::fs::read_to_string(&json).map_err(|error| {
                anyhow::anyhow!(
                    "reading {}: {error}; run `x8-semantic embed` first",
                    json.display()
                )
            })?,
        )?;
        let bytes = std::fs::read(stem.with_extension("f32"))?;
        let data: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        anyhow::ensure!(
            data.len() == header.owners.len() * header.dims,
            "{} holds {} floats for {} windows of {}",
            stem.display(),
            data.len(),
            header.owners.len(),
            header.dims
        );
        Ok(Vectors { header, data })
    }
}

/// The highest scores' indexes, best first, ties to the lower index, unscored ones left out
///
/// # Arguments
///
/// * `scores` - Each index's score, or negative infinity where it has none
/// * `limit` - How many to return at most
pub fn top(scores: &[f32], limit: usize) -> Vec<(usize, f32)> {
    // every scored index, its best `limit` picked, then sorted
    let mut scored: Vec<(usize, f32)> = scores
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, score)| score.is_finite())
        .collect();
    let order = |a: &(usize, f32), b: &(usize, f32)| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0));
    if scored.len() > limit && limit > 0 {
        scored.select_nth_unstable_by(limit - 1, order);
        scored.truncate(limit);
    }
    scored.sort_by(order);
    scored.truncate(limit);
    scored
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vectors over three documents, two dimensions each
    fn three() -> Vectors {
        // a has two windows, b one, c one
        Vectors {
            header: Header {
                model: ModelName::Potion,
                dims: 2,
                links: vec!["a".into(), "b".into(), "c".into()],
                owners: vec![0, 0, 1, 2],
                build_ms: 0.0,
                peak_rss_mib: 0.0,
            },
            data: vec![0.0, 1.0, 1.0, 0.0, 0.6, 0.8, 0.8, 0.6],
        }
    }

    /// A document scores by its best window, and the best come first
    #[test]
    fn a_document_scores_by_its_best_window() {
        // along x, a's second window is a perfect match, c next, then b
        let hits = three().search(&[1.0, 0.0], 10);
        let links: Vec<&str> = hits.iter().map(|hit| hit.link.as_str()).collect();
        assert_eq!(links, ["a", "c", "b"]);
        assert!((hits[0].score - 1.0).abs() < 1e-6);
        // and a limit keeps the best
        assert_eq!(three().search(&[1.0, 0.0], 1).len(), 1);
    }

    /// A replaced document is scored by its new windows alone
    #[test]
    fn a_replace_drops_the_old_windows() {
        // a's windows replaced by one far from x
        let mut vectors = three();
        let chunk = Chunk {
            doc: 0,
            text: "a".into(),
        };
        vectors.replace(&[chunk], &[0.0, -1.0]);
        let hits = vectors.search(&[1.0, 0.0], 10);
        let links: Vec<&str> = hits.iter().map(|hit| hit.link.as_str()).collect();
        assert_eq!(links, ["c", "b", "a"]);
    }

    /// The top scores come best first, ties to the lower index
    #[test]
    fn top_breaks_ties_by_index() {
        let scores = [0.5, f32::NEG_INFINITY, 0.9, 0.5, 0.1];
        assert_eq!(top(&scores, 3), vec![(2, 0.9), (0, 0.5), (3, 0.5)]);
        assert_eq!(top(&scores, 10).len(), 4);
    }
}
