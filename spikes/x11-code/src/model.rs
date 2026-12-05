//! The models X11 tries, each an X8 [`Embedder`]: one L2-normalised vector for each text
//!
//! - `bge-small`: `BAAI/bge-small-en-v1.5`, which reef-serve loads for knowledge search already,
//!   run as X8 ran it: pooled by its `[CLS]` token, a query led by bge's instruction.
//! - `coderank`: `nomic-ai/CodeRankEmbed`, a NomicBert encoder of 137M parameters trained for
//!   code retrieval, run by candle's `nomic_bert`: pooled by its `[CLS]` token, a query led by
//!   its task's prefix.
//! - `jina-code`: `jinaai/jina-embeddings-v2-base-code`, a JinaBert encoder of 161M parameters
//!   trained on code and its docs, run by [`crate::jina`]: mean-pooled, a query as it is.
//!
//! Weights are read from the Hugging Face cache (`~/.cache/huggingface`), downloaded there by
//! `hf-hub` the first time.

use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::nomic_bert::{self, NomicBertModel};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokenizers::{Tokenizer, TruncationParams};

use x8_semantic::model::{Embedder, Role};

use crate::jina::{self, JinaCode};

/// The prefix CodeRankEmbed's queries must carry
pub const CODERANK_QUERY: &str = "Represent this query for searching relevant code: ";

/// The most tokens a window is read to by a model that reads more than bge, well past any
/// window, which bge's 510 wordpieces bound
const LONG: usize = 2048;

/// The models X11 tries
#[derive(ValueEnum, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum ModelName {
    /// bge-small-en-v1.5, 33M parameters, which knowledge search runs
    BgeSmall,
    /// CodeRankEmbed, 137M parameters, trained for code retrieval
    Coderank,
    /// jina-embeddings-v2-base-code, 161M parameters, trained on code
    JinaCode,
}

impl ModelName {
    /// Every model, the one reef runs already first
    pub const ALL: [ModelName; 3] = [
        ModelName::BgeSmall,
        ModelName::Coderank,
        ModelName::JinaCode,
    ];

    /// Its repository on the Hugging Face hub
    pub fn repo(self) -> &'static str {
        match self {
            ModelName::BgeSmall => "BAAI/bge-small-en-v1.5",
            ModelName::Coderank => "nomic-ai/CodeRankEmbed",
            ModelName::JinaCode => "jinaai/jina-embeddings-v2-base-code",
        }
    }

    /// Its short name, as file names and the figures give it
    pub fn slug(self) -> &'static str {
        match self {
            ModelName::BgeSmall => "bge-small",
            ModelName::Coderank => "coderank",
            ModelName::JinaCode => "jina-code",
        }
    }

    /// Its config, tokenizer and weights, downloaded into the cache if they aren't there yet
    pub fn files(self) -> anyhow::Result<Vec<PathBuf>> {
        // the same three for every model
        let api = hf_hub::api::sync::Api::new()?;
        let repo = api.model(self.repo().to_string());
        ["config.json", "tokenizer.json", "model.safetensors"]
            .iter()
            .map(|file| Ok(repo.get(file)?))
            .collect()
    }

    /// The bytes its files take on disk
    pub fn disk_bytes(self) -> anyhow::Result<u64> {
        Ok(self
            .files()?
            .iter()
            .map(|file| std::fs::metadata(file).map(|meta| meta.len()))
            .sum::<std::io::Result<u64>>()?)
    }

    /// Loads it from the cache
    ///
    /// # Arguments
    ///
    /// * `batch` - How many windows it embeds in one forward pass
    pub fn load(self, batch: usize) -> anyhow::Result<Box<dyn Embedder>> {
        // bge-small as X8 runs it, the others by their own encoders
        if self == ModelName::BgeSmall {
            return x8_semantic::model::ModelName::BgeSmall.load_batched(batch);
        }
        let files = self.files()?;
        let disk = self.disk_bytes()?;
        let tokenizer = tokenizer(&files[1])?;
        // SAFETY: the cache's file isn't changed while the weights are read from its map
        let vb =
            unsafe { VarBuilder::from_mmaped_safetensors(&[&files[2]], DType::F32, &Device::Cpu)? };
        let text = std::fs::read_to_string(&files[0])?;
        let encoder = match self {
            ModelName::Coderank => {
                let config: nomic_bert::Config = serde_json::from_str(&text)?;
                let dims = config.n_embd;
                (Encoder::Nomic(NomicBertModel::load(vb, &config)?), dims)
            }
            _ => {
                let config: jina::Config = serde_json::from_str(&text)?;
                let dims = config.hidden_size;
                (Encoder::Jina(JinaCode::load(vb, &config)?), dims)
            }
        };
        Ok(Box::new(Coded {
            encoder: encoder.0,
            tokenizer,
            dims: encoder.1,
            disk,
            batch: batch.max(1),
        }))
    }
}

/// A model's tokenizer, cut at [`LONG`] tokens and padding nothing, as batches pad
///
/// # Arguments
///
/// * `path` - Its `tokenizer.json`
fn tokenizer(path: &std::path::Path) -> anyhow::Result<Tokenizer> {
    // read it, then cut it rather than overrun the model, and pad by hand
    let mut tokenizer = Tokenizer::from_file(path).map_err(anyhow::Error::msg)?;
    tokenizer
        .with_truncation(Some(TruncationParams {
            max_length: LONG,
            ..TruncationParams::default()
        }))
        .map_err(anyhow::Error::msg)?;
    tokenizer.with_padding(None);
    Ok(tokenizer)
}

/// The encoder a code model runs
enum Encoder {
    /// CodeRankEmbed, by candle's NomicBert, pooled by `[CLS]`
    Nomic(NomicBertModel),
    /// jina-embeddings-v2-base-code, mean-pooled
    Jina(JinaCode),
}

/// A code model on candle
pub struct Coded {
    /// Its encoder
    encoder: Encoder,
    /// Its tokenizer
    tokenizer: Tokenizer,
    /// Its hidden size, its vectors' dimensions
    dims: usize,
    /// The bytes its files take on disk
    disk: u64,
    /// How many windows it embeds in one forward pass
    batch: usize,
}

impl Coded {
    /// One batch's pooled vectors, not yet normalised, `(batch, dims)`
    ///
    /// # Arguments
    ///
    /// * `ids` - The token ids, `(batch, len)`, padded with 0
    /// * `mask` - 1 for each real token and 0 for padding, `(batch, len)`
    fn pooled(&self, ids: &Tensor, mask: &Tensor) -> anyhow::Result<Tensor> {
        match &self.encoder {
            Encoder::Nomic(model) => {
                // the encoder's `[CLS]` vector
                let hidden = model.forward(ids, None, Some(mask))?;
                Ok(hidden.i((.., 0))?)
            }
            Encoder::Jina(model) => Ok(model.forward(ids, mask)?),
        }
    }
}

impl Embedder for Coded {
    /// How many dimensions its vectors have
    fn dims(&self) -> usize {
        self.dims
    }

    /// The bytes its files take on disk
    fn disk_bytes(&self) -> u64 {
        self.disk
    }

    /// Each text's pooled vector, normalised, in batches of texts of like length
    ///
    /// # Arguments
    ///
    /// * `texts` - The texts
    /// * `role` - Whether they are queries, which CodeRankEmbed's prefix leads
    fn embed(&self, texts: &[String], role: Role) -> anyhow::Result<Vec<f32>> {
        // a CodeRankEmbed query is led by its prefix; jina's queries are as they are
        let inputs: Vec<String> = match (&self.encoder, role) {
            (Encoder::Nomic(_), Role::Query) => texts
                .iter()
                .map(|text| format!("{CODERANK_QUERY}{text}"))
                .collect(),
            _ => texts.to_vec(),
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
            // each pooled vector, normalised
            let pooled = self.pooled(&ids, &mask)?;
            let norms = pooled.sqr()?.sum_keepdim(1)?.sqrt()?;
            let rows: Vec<Vec<f32>> = pooled.broadcast_div(&norms)?.to_vec2()?;
            // each back in its text's place
            for (&i, row) in batch.iter().zip(rows) {
                out[i * self.dims..(i + 1) * self.dims].copy_from_slice(&row);
            }
        }
        Ok(out)
    }
}

/// bge's `tokenizer.json`, which every model's windows are cut by
pub fn chunk_tokenizer() -> anyhow::Result<PathBuf> {
    x8_semantic::model::chunk_tokenizer()
}

#[cfg(test)]
mod tests {
    use super::*;
    use x8_semantic::model::dot;

    /// A query scores its code above unrelated code on every model, and every vector is
    /// normalised
    ///
    /// Ignored, since it downloads each model's weights the first time.
    #[test]
    #[ignore]
    fn a_query_outscores_unrelated_code() {
        let query = vec!["calculate the n-th factorial".to_string()];
        let texts = vec![
            "fn fact(n: u64) -> u64 {\n    if n == 0 { 1 } else { n * fact(n - 1) }\n}".to_string(),
            "fn open(path: &Path) -> io::Result<File> {\n    File::open(path)\n}".to_string(),
        ];
        for name in ModelName::ALL {
            // the query against both texts
            let model = name.load(4).unwrap();
            let dims = model.dims();
            let q = model.embed(&query, Role::Query).unwrap();
            let t = model.embed(&texts, Role::Passage).unwrap();
            let near = dot(&q, &t[..dims]);
            let far = dot(&q, &t[dims..]);
            assert!(near > far, "{}: {near} <= {far}", name.slug());
            assert!((dot(&q, &q) - 1.0).abs() < 1e-3, "{}", name.slug());
        }
    }

    /// jina's port gives the similarity its model card prints for its own example, 0.7282
    ///
    /// Ignored, since it downloads the model's weights the first time.
    #[test]
    #[ignore]
    fn jina_matches_its_model_card() {
        let model = ModelName::JinaCode.load(4).unwrap();
        let texts = vec![
            "How do I access the index while iterating over a sequence with a for loop?"
                .to_string(),
            "# Use the built-in enumerator\nfor idx, x in enumerate(xs):\n    print(idx, x)"
                .to_string(),
        ];
        // each embedded alone, then together, padding the shorter
        let dims = model.dims();
        let both = model.embed(&texts, Role::Passage).unwrap();
        let cos = dot(&both[..dims], &both[dims..]);
        eprintln!("jina-code: the card's example scores {cos:.4}");
        assert!((cos - 0.7282).abs() < 2e-3, "{cos}");
        let alone = model.embed(&texts[..1], Role::Passage).unwrap();
        assert!((dot(&alone, &both[..dims]) - 1.0).abs() < 1e-4);
    }
}
