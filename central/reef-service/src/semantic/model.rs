//! bge-small-en-v1.5 on candle on the CPU, as X8's spike ran it (C178)
//!
//! A BERT encoder of 33M parameters giving 384 dimensions, pooled by its `[CLS]` token as bge is
//! trained, each vector L2-normalised so a dot product is a cosine. A query is led by bge's
//! retrieval instruction, and a document's window is not. It is built from its three files'
//! bytes ([`Weights`]), which the service reads from shoal, so no host keeps them as files.

use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config};
use tokenizers::{Tokenizer, TruncationParams};
use tracing::instrument;

use super::Embedder;
use super::weights::{MODEL, Weights};
use super::windows::{self, cut, lead, lead_opens, opening_tokens};
use crate::index::Document;

/// The instruction bge v1.5 puts before a short query searching for passages
pub const BGE_QUERY: &str = "Represent this sentence for searching relevant passages: ";

/// How many windows it embeds in one forward pass
///
/// X8's spike timed 1 to 32 on reef's longest windows: all were within 25% of each other, and 4
/// was fastest with glibc's malloc tuned, since a batch's attention scores then mostly stay under
/// its mmap threshold.
pub const BATCH: usize = 4;

/// bge-small-en-v1.5, loaded on the CPU
pub struct Bge {
    /// The encoder
    model: BertModel,
    /// Its tokenizer, cutting at the 512 positions it has and padding nothing, as batches pad
    tokenizer: Tokenizer,
    /// Its tokenizer again, counting every token, which a document is cut into windows by
    cutter: Tokenizer,
    /// Its hidden size, its vectors' dimensions
    dims: usize,
}

impl Bge {
    /// Loads it from its three files' bytes, checked already
    ///
    /// # Arguments
    ///
    /// * `weights` - Its config, tokenizer and weights
    #[instrument(name = "Bge::load", skip_all, err(Debug))]
    pub fn load(weights: Weights) -> anyhow::Result<Bge> {
        // its config, then its weights into f32 tensors on the CPU, the bytes dropped after
        let config: Config = serde_json::from_slice(&weights.config)?;
        let vb = VarBuilder::from_buffered_safetensors(weights.model, DType::F32, &Device::Cpu)?;
        let model = BertModel::load(vb, &config)?;
        // its tokenizer twice: one cut at its positions, one counting every token
        let mut tokenizer =
            Tokenizer::from_bytes(&weights.tokenizer).map_err(anyhow::Error::msg)?;
        tokenizer.with_padding(None);
        let mut cutter = tokenizer.clone();
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: config.max_position_embeddings,
                ..TruncationParams::default()
            }))
            .map_err(anyhow::Error::msg)?;
        cutter.with_truncation(None).map_err(anyhow::Error::msg)?;
        Ok(Bge {
            model,
            tokenizer,
            cutter,
            dims: config.hidden_size,
        })
    }

    /// Each text's `[CLS]` vector, normalised, in batches of texts of like length
    ///
    /// # Arguments
    ///
    /// * `texts` - The texts, each a window or a query already led by its instruction
    fn embed(&self, texts: &[String]) -> anyhow::Result<Vec<f32>> {
        // each text's wordpieces, with bge's `[CLS]` and `[SEP]`
        let encodings = match texts {
            [one] => vec![
                self.tokenizer
                    .encode(one.as_str(), true)
                    .map_err(anyhow::Error::msg)?,
            ],
            _ => self
                .tokenizer
                .encode_batch(texts.iter().map(String::as_str).collect::<Vec<_>>(), true)
                .map_err(anyhow::Error::msg)?,
        };
        // batch texts of like length, so little of a batch is padding
        let mut order: Vec<usize> = (0..encodings.len()).collect();
        order.sort_by_key(|&i| encodings[i].len());
        let mut out = vec![0f32; texts.len() * self.dims];
        for batch in order.chunks(BATCH) {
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

impl Embedder for Bge {
    /// The model's name and revision
    fn model(&self) -> &str {
        MODEL
    }

    /// How many dimensions its vectors have
    fn dims(&self) -> usize {
        self.dims
    }

    /// A document's windows of at most 510 wordpieces, each after the first led by its title,
    /// or an item's by its path and head (C206)
    ///
    /// # Arguments
    ///
    /// * `doc` - The document to cut
    fn windows(&self, doc: &Document) -> anyhow::Result<Vec<String>> {
        // its text's wordpieces, without `[CLS]` and `[SEP]`, by their byte ranges
        let text = windows::text(doc);
        let encoding = self
            .cutter
            .encode(text.as_str(), false)
            .map_err(anyhow::Error::msg)?;
        // its lead's: a title's are its text's first, and an item's path and head counted alone
        let lead = lead(doc);
        let lead_tokens = match lead_opens(doc) {
            true => opening_tokens(&lead, encoding.get_offsets()),
            false => self
                .cutter
                .encode(lead.as_str(), false)
                .map_err(anyhow::Error::msg)?
                .len(),
        };
        Ok(cut(&text, &lead, lead_tokens, encoding.get_offsets()))
    }

    /// Each window's vector, one after another
    ///
    /// # Arguments
    ///
    /// * `windows` - The windows to embed
    fn passages(&self, windows: &[String]) -> anyhow::Result<Vec<f32>> {
        // a window is embedded as it is, with no instruction
        self.embed(windows)
    }

    /// A query's vector, the query led by bge's instruction
    ///
    /// # Arguments
    ///
    /// * `text` - The query's words
    fn query(&self, text: &str) -> anyhow::Result<Vec<f32>> {
        // led by the instruction bge was trained to search passages with
        self.embed(&[format!("{BGE_QUERY}{text}")])
    }
}

#[cfg(test)]
mod tests {
    use super::Bge;
    use crate::index::documents::{Document, Facets, Kind, Scope, Source};
    use crate::semantic::weights::Weights;
    use crate::semantic::{Embedder, dot};

    /// A note's document, whose title is its name
    ///
    /// # Arguments
    ///
    /// * `name` - Its name
    /// * `body` - Its body
    fn note(name: &str, body: &str) -> Document {
        Document {
            scope: Scope::Project,
            source: Source::Note(name.to_string()),
            link: format!("note:{name}"),
            kind: Kind::Note,
            title: name.to_string(),
            description: String::new(),
            body: body.to_string(),
            facets: Facets::default(),
        }
    }

    /// A query scores its paraphrase above an unrelated text, its vector is normalised, and a
    /// long document is cut into windows that each fit the model
    ///
    /// It reads bge-small's files from the Hugging Face cache, as X8's spike left them, so it
    /// runs only when asked: `reef test -p reef-service -- --include-ignored semantic`.
    #[test]
    #[ignore = "reads bge-small-en-v1.5 from the Hugging Face cache"]
    fn semantic_bge_finds_a_paraphrase() {
        // the model from the cache's snapshot, checked as shoal's copy is
        let weights = Weights::from_dir(&Weights::hugging_face_cache().unwrap()).unwrap();
        let bge = Bge::load(weights).unwrap();
        assert_eq!(bge.dims(), 384);
        // the query, its paraphrase and an unrelated text
        let query = bge.query("how are passwords kept").unwrap();
        let near = bge
            .passages(&["User passwords are stored as salted argon2 hashes.".to_string()])
            .unwrap();
        let far = bge
            .passages(&["The canvas draws each group as a box around its members.".to_string()])
            .unwrap();
        assert!((dot(&query, &query) - 1.0).abs() < 1e-3);
        assert!(dot(&query, &near) > dot(&query, &far));
        // a long note is cut into windows the tokenizer reads within bge's 512 positions
        let body: Vec<String> = (0..1500).map(|i| format!("word{i}")).collect();
        let windows = bge.windows(&note("long", &body.join(" "))).unwrap();
        assert!(windows.len() > 1);
        assert!(windows[1].starts_with("long\n"));
        for window in &windows {
            let pieces = bge.cutter.encode(window.as_str(), true).unwrap().len();
            assert!(pieces <= 512 + 2, "a window of {pieces} wordpieces");
        }
    }
}
