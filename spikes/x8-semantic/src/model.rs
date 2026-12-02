//! The embedding models X8 tries, each giving one L2-normalised vector for each text
//!
//! - `potion`: model2vec's `minishlab/potion-retrieval-32M`, a static model: a vector for each
//!   token of its vocabulary, averaged over a text's tokens. No network runs, so it is the cheap
//!   end.
//! - `bge-small` and `bge-base`: `BAAI/bge-small-en-v1.5` and `BAAI/bge-base-en-v1.5`, BERT
//!   encoders run on candle on the CPU, pooled by their `[CLS]` token as bge is trained, a query
//!   given bge's retrieval instruction.
//!
//! Weights are read from the Hugging Face cache (`~/.cache/huggingface`), downloaded there by
//! `hf-hub` the first time.

use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config};
use clap::ValueEnum;
use model2vec_rs::model::StaticModel;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokenizers::{Tokenizer, TruncationParams};

/// What a text is to a model, which bge embeds differently
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A query, searched with
    Query,
    /// A document's window, searched over
    Passage,
}

/// The instruction bge v1.5 puts before a short query searching for passages
pub const BGE_QUERY: &str = "Represent this sentence for searching relevant passages: ";

/// How many windows bge embeds in one forward pass, unless told otherwise
///
/// `examples/batch.rs` timed 1 to 32 on reef's longest windows: 4 was fastest, with glibc's
/// malloc tuned as `main` tunes it, since a batch's attention scores then mostly stay under its
/// mmap threshold.
pub const BATCH: usize = 4;

/// The models X8 tries
#[derive(ValueEnum, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum ModelName {
    /// model2vec's static potion-retrieval-32M
    Potion,
    /// bge-small-en-v1.5 on candle, 33M parameters
    BgeSmall,
    /// bge-base-en-v1.5 on candle, 109M parameters
    BgeBase,
}

impl ModelName {
    /// Every model, cheapest first
    pub const ALL: [ModelName; 3] = [ModelName::Potion, ModelName::BgeSmall, ModelName::BgeBase];

    /// Its repository on the Hugging Face hub
    pub fn repo(self) -> &'static str {
        match self {
            ModelName::Potion => "minishlab/potion-retrieval-32M",
            ModelName::BgeSmall => "BAAI/bge-small-en-v1.5",
            ModelName::BgeBase => "BAAI/bge-base-en-v1.5",
        }
    }

    /// Its short name, as file names and the figures give it
    pub fn slug(self) -> &'static str {
        match self {
            ModelName::Potion => "potion",
            ModelName::BgeSmall => "bge-small",
            ModelName::BgeBase => "bge-base",
        }
    }

    /// The files it is read from, downloaded into the cache if they aren't there yet
    pub fn files(self) -> anyhow::Result<Vec<PathBuf>> {
        // the same three for either kind of model
        let api = hf_hub::api::sync::Api::new()?;
        let repo = api.model(self.repo().to_string());
        ["config.json", "tokenizer.json", "model.safetensors"]
            .iter()
            .map(|file| Ok(repo.get(file)?))
            .collect()
    }

    /// Loads it from the cache, bge embedding [`BATCH`] windows a pass
    pub fn load(self) -> anyhow::Result<Box<dyn Embedder>> {
        self.load_batched(BATCH)
    }

    /// Loads it from the cache
    ///
    /// # Arguments
    ///
    /// * `batch` - How many windows bge embeds in one forward pass
    pub fn load_batched(self, batch: usize) -> anyhow::Result<Box<dyn Embedder>> {
        // its files, then the model they make
        let files = self.files()?;
        let disk = files
            .iter()
            .map(|file| std::fs::metadata(file).map(|meta| meta.len()))
            .sum::<std::io::Result<u64>>()?;
        match self {
            ModelName::Potion => Ok(Box::new(Potion::load(&files, disk)?)),
            ModelName::BgeSmall | ModelName::BgeBase => {
                Ok(Box::new(Bert::load(&files, disk, batch)?))
            }
        }
    }
}

/// bge's `tokenizer.json`, which every model's windows are cut by
pub fn chunk_tokenizer() -> anyhow::Result<PathBuf> {
    // bge-small and bge-base share bert-base-uncased's vocabulary
    Ok(hf_hub::api::sync::Api::new()?
        .model(ModelName::BgeSmall.repo().to_string())
        .get("tokenizer.json")?)
}

/// A model that embeds texts
pub trait Embedder {
    /// How many dimensions its vectors have
    fn dims(&self) -> usize;

    /// The bytes its files take on disk
    fn disk_bytes(&self) -> u64;

    /// Each text's L2-normalised vector, one after another in one buffer
    ///
    /// # Arguments
    ///
    /// * `texts` - The texts
    /// * `role` - Whether they are queries or windows of documents
    fn embed(&self, texts: &[String], role: Role) -> anyhow::Result<Vec<f32>>;
}

/// model2vec's static model
pub struct Potion {
    /// The model
    model: StaticModel,
    /// The bytes its files take on disk
    disk: u64,
}

impl Potion {
    /// Loads it from its files' folder
    ///
    /// # Arguments
    ///
    /// * `files` - Its config, tokenizer and weights, all in one snapshot's folder
    /// * `disk` - The bytes they take on disk
    fn load(files: &[PathBuf], disk: u64) -> anyhow::Result<Potion> {
        // model2vec reads a folder holding all three, normalising as its config says
        let folder = files[0]
            .parent()
            .ok_or_else(|| anyhow::anyhow!("{} has no folder", files[0].display()))?;
        let model = StaticModel::from_pretrained(folder, None, Some(true), None)?;
        Ok(Potion { model, disk })
    }
}

impl Embedder for Potion {
    /// How many dimensions its vectors have
    fn dims(&self) -> usize {
        self.model.dim()
    }

    /// The bytes its files take on disk
    fn disk_bytes(&self) -> u64 {
        self.disk
    }

    /// Each text's mean token vector, normalised, a query the same as a window
    ///
    /// # Arguments
    ///
    /// * `texts` - The texts
    /// * `_role` - Unused: a static model has no instruction
    fn embed(&self, texts: &[String], _role: Role) -> anyhow::Result<Vec<f32>> {
        // every token of each window, since windows are cut to fit bge already
        Ok(self.model.encode_flat_with_args(texts, None, Some(true)))
    }
}

/// A bge model on candle
pub struct Bert {
    /// The encoder
    model: BertModel,
    /// Its tokenizer, cutting at 512 tokens and padding nothing
    tokenizer: Tokenizer,
    /// Its hidden size, its vectors' dimensions
    dims: usize,
    /// The bytes its files take on disk
    disk: u64,
    /// How many windows it embeds in one forward pass
    batch: usize,
}

impl Bert {
    /// Loads it from its files
    ///
    /// # Arguments
    ///
    /// * `files` - Its config, tokenizer and weights
    /// * `disk` - The bytes they take on disk
    /// * `batch` - How many windows it embeds in one forward pass
    fn load(files: &[PathBuf], disk: u64, batch: usize) -> anyhow::Result<Bert> {
        // its config, then its weights into f32 tensors on the CPU
        let config: Config = serde_json::from_str(&std::fs::read_to_string(&files[0])?)?;
        // SAFETY: the cache's file isn't changed while the weights are read from its map
        let vb =
            unsafe { VarBuilder::from_mmaped_safetensors(&[&files[2]], DType::F32, &Device::Cpu)? };
        let model = BertModel::load(vb, &config)?;
        // its tokenizer, cut at the 512 positions it has and never padded, as batches pad
        let mut tokenizer = Tokenizer::from_file(&files[1]).map_err(anyhow::Error::msg)?;
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: config.max_position_embeddings,
                ..TruncationParams::default()
            }))
            .map_err(anyhow::Error::msg)?;
        tokenizer.with_padding(None);
        Ok(Bert {
            model,
            tokenizer,
            dims: config.hidden_size,
            disk,
            batch: batch.max(1),
        })
    }
}

impl Embedder for Bert {
    /// How many dimensions its vectors have
    fn dims(&self) -> usize {
        self.dims
    }

    /// The bytes its files take on disk
    fn disk_bytes(&self) -> u64 {
        self.disk
    }

    /// Each text's `[CLS]` vector, normalised, in batches of texts of like length
    ///
    /// # Arguments
    ///
    /// * `texts` - The texts
    /// * `role` - Whether they are queries, which bge's instruction leads
    fn embed(&self, texts: &[String], role: Role) -> anyhow::Result<Vec<f32>> {
        // a query is led by bge's instruction
        let inputs: Vec<String> = match role {
            Role::Query => texts
                .iter()
                .map(|text| format!("{BGE_QUERY}{text}"))
                .collect(),
            Role::Passage => texts.to_vec(),
        };
        let encodings = self
            .tokenizer
            .encode_batch(inputs.iter().map(String::as_str).collect::<Vec<_>>(), true)
            .map_err(anyhow::Error::msg)?;
        // batch texts of like length, so little of a batch is padding
        let mut order: Vec<usize> = (0..encodings.len()).collect();
        order.sort_by_key(|&i| encodings[i].len());
        let mut out = vec![0f32; texts.len() * self.dims];
        for batch in order.chunks(self.batch) {
            // each text's ids and mask, padded to the batch's longest
            let longest = batch.iter().map(|&i| encodings[i].len()).max().unwrap_or(1);
            let mut ids = Vec::with_capacity(batch.len() * longest);
            let mut mask = Vec::with_capacity(batch.len() * longest);
            for &i in batch {
                let own = encodings[i].get_ids();
                ids.extend_from_slice(own);
                ids.resize(ids.len() + longest - own.len(), 0);
                mask.resize(mask.len() + own.len(), 1u32);
                mask.resize(mask.len() + longest - own.len(), 0u32);
            }
            let shape = (batch.len(), longest);
            let ids = Tensor::from_vec(ids, shape, &Device::Cpu)?;
            let mask = Tensor::from_vec(mask, shape, &Device::Cpu)?;
            let types = ids.zeros_like()?;
            // the encoder's `[CLS]` vector for each, normalised
            let hidden = self.model.forward(&ids, &types, Some(&mask))?;
            let cls = hidden.i((.., 0))?;
            let norms = cls.sqr()?.sum_keepdim(1)?.sqrt()?;
            let rows: Vec<Vec<f32>> = cls.broadcast_div(&norms)?.to_vec2()?;
            // each back in its text's place
            for (&i, row) in batch.iter().zip(rows) {
                out[i * self.dims..(i + 1) * self.dims].copy_from_slice(&row);
            }
        }
        Ok(out)
    }
}

/// The cosine of two normalised vectors, their dot product
///
/// # Arguments
///
/// * `a` - One vector
/// * `b` - The other
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A paraphrase scores above an unrelated text on every model
    ///
    /// Ignored, since it downloads each model's weights the first time.
    #[test]
    #[ignore]
    fn a_paraphrase_outscores_an_unrelated_text() {
        let query = vec!["how are passwords kept".to_string()];
        let texts = vec![
            "User passwords are stored as salted argon2 hashes.".to_string(),
            "The canvas draws each group as a box around its members.".to_string(),
        ];
        for name in ModelName::ALL {
            // the query against both texts
            let model = name.load().unwrap();
            let dims = model.dims();
            let q = model.embed(&query, Role::Query).unwrap();
            let t = model.embed(&texts, Role::Passage).unwrap();
            let near = dot(&q, &t[..dims]);
            let far = dot(&q, &t[dims..]);
            assert!(near > far, "{}: {near} <= {far}", name.slug());
            // and every vector is normalised
            assert!((dot(&q, &q) - 1.0).abs() < 1e-3, "{}", name.slug());
        }
    }
}
