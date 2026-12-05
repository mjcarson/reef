//! A corpus's window vectors, searched by brute force, an item scored by its best window
//!
//! As X8's, keyed by X11's models: a flat scan of every window's vector, cached to
//! `vectors/<project>-<model>.{json,f32}` once a whole corpus is embedded, with how long that
//! took and the process's peak resident set by its end.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;

use x7_search::Hit;
use x8_semantic::model::{Embedder, Role, dot};
use x8_semantic::vectors::top;
use x8_semantic::{mib, ms, peak_rss};

use crate::chunk::{Chunk, Chunker};
use crate::corpus::Item;
use crate::model::ModelName;

/// How many windows are embedded between progress lines
const STEP: usize = 1024;

/// What a cache's JSON keeps beside its raw vectors
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Header {
    /// The model that embedded them
    pub model: ModelName,
    /// The commit the corpus was read at
    pub commit: String,
    /// How many dimensions each has
    pub dims: usize,
    /// Each item's link, by its index in the corpus
    pub links: Vec<String>,
    /// Each window's item, by index
    pub owners: Vec<u32>,
    /// How long cutting the corpus into windows took
    pub cut_ms: f64,
    /// How long embedding every window took, after they were cut
    pub embed_ms: f64,
    /// How many threads the process could run on
    pub threads: usize,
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
    /// Cuts every item into windows and embeds each, timed
    ///
    /// # Arguments
    ///
    /// * `name` - The model's name
    /// * `model` - The model
    /// * `chunker` - What cuts items into windows
    /// * `commit` - The commit the items were read at
    /// * `items` - The corpus's items
    pub fn build(
        name: ModelName,
        model: &dyn Embedder,
        chunker: &Chunker,
        commit: &str,
        items: &[Item],
    ) -> anyhow::Result<Vectors> {
        // every item's windows
        let start = Instant::now();
        let chunks = chunker.chunks(items)?;
        let cut_ms = ms(start);
        eprintln!(
            "{}: {} items cut into {} windows in {:.0} ms",
            name.slug(),
            items.len(),
            chunks.len(),
            cut_ms
        );
        // each window embedded, a step at a time, saying how far it has got
        let start = Instant::now();
        let mut data = Vec::with_capacity(chunks.len() * model.dims());
        for (step, part) in chunks.chunks(STEP).enumerate() {
            let texts: Vec<String> = part.iter().map(|chunk| chunk.text.clone()).collect();
            data.extend(model.embed(&texts, Role::Passage)?);
            let done = step * STEP + part.len();
            let secs = ms(start) / 1e3;
            eprintln!(
                "{}: {done} of {} windows embedded, {secs:.0} s, {:.1} a second",
                name.slug(),
                chunks.len(),
                done as f64 / secs
            );
        }
        let embed_ms = ms(start);
        Ok(Vectors {
            header: Header {
                model: name,
                commit: commit.to_string(),
                dims: model.dims(),
                links: items.iter().map(|item| item.link.clone()).collect(),
                owners: chunks.iter().map(|chunk| chunk.item as u32).collect(),
                cut_ms,
                embed_ms,
                threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
                peak_rss_mib: mib(peak_rss()?),
            },
            data,
        })
    }

    /// How many windows it holds
    pub fn windows(&self) -> usize {
        self.header.owners.len()
    }

    /// The bytes its vectors take
    pub fn bytes(&self) -> usize {
        self.data.len() * std::mem::size_of::<f32>()
    }

    /// The best items for a query's vector, best first, each by its best window
    ///
    /// # Arguments
    ///
    /// * `query` - The query's normalised vector
    /// * `limit` - How many items to return at most
    pub fn search(&self, query: &[f32], limit: usize) -> Vec<Hit> {
        // each item's best window
        let dims = self.header.dims;
        let mut best = vec![f32::NEG_INFINITY; self.header.links.len()];
        for (window, &owner) in self.header.owners.iter().enumerate() {
            let score = dot(query, &self.data[window * dims..(window + 1) * dims]);
            let slot = &mut best[owner as usize];
            if score > *slot {
                *slot = score;
            }
        }
        top(&best, limit)
            .into_iter()
            .map(|(item, score)| Hit {
                link: self.header.links[item].clone(),
                score,
            })
            .collect()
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
        let header: Header =
            serde_json::from_str(&std::fs::read_to_string(&json).map_err(|error| {
                anyhow::anyhow!(
                    "reading {}: {error}; run `x11-code embed` first",
                    json.display()
                )
            })?)?;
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

/// The windows of a fixed sample of items, drawn at random by a seed, up to a count
///
/// # Arguments
///
/// * `chunks` - Every window of a corpus
/// * `count` - How many windows the sample holds
/// * `seed` - The draw's seed
pub fn sample(chunks: &[Chunk], count: usize, seed: u64) -> Vec<Chunk> {
    // the windows shuffled by the seed, the first `count` kept
    let mut order: Vec<usize> = (0..chunks.len()).collect();
    x8_semantic::draw::SplitMix::new(seed).shuffle(&mut order);
    order
        .into_iter()
        .take(count)
        .map(|i| chunks[i].clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An item scores by its best window, and the best come first
    #[test]
    fn an_item_scores_by_its_best_window() {
        // a has two windows, b one, c one
        let vectors = Vectors {
            header: Header {
                model: ModelName::BgeSmall,
                commit: String::new(),
                dims: 2,
                links: vec!["a".into(), "b".into(), "c".into()],
                owners: vec![0, 0, 1, 2],
                cut_ms: 0.0,
                embed_ms: 0.0,
                threads: 1,
                peak_rss_mib: 0.0,
            },
            data: vec![0.0, 1.0, 1.0, 0.0, 0.6, 0.8, 0.8, 0.6],
        };
        // along x, a's second window is a perfect match, c next, then b
        let hits = vectors.search(&[1.0, 0.0], 10);
        let links: Vec<&str> = hits.iter().map(|hit| hit.link.as_str()).collect();
        assert_eq!(links, ["a", "c", "b"]);
        assert_eq!(vectors.search(&[1.0, 0.0], 1).len(), 1);
    }

    /// A sample is the same for a seed, and holds what it was asked for
    #[test]
    fn a_sample_is_seeded() {
        let chunks: Vec<Chunk> = (0..100)
            .map(|i| Chunk {
                item: i,
                text: format!("w{i}"),
            })
            .collect();
        let one = sample(&chunks, 10, 11);
        assert_eq!(one.len(), 10);
        assert_eq!(one, sample(&chunks, 10, 11));
        assert_ne!(one, sample(&chunks, 10, 12));
    }
}
