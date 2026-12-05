//! jina-embeddings-v2-base-code on candle: JinaBert's qk-post-norm variant, ported from its
//! reference `modeling_bert.py` (`jinaai/jina-bert-v2-qk-post-norm`)
//!
//! candle's own `jina_bert` reads jina-embeddings-v2-base-en, whose layers differ, so it can't
//! load the code model's weights. This variant:
//! - has no position embeddings: ALiBi biases each head's attention by `-slope * |i - j|`;
//! - layer-norms the query and the key after projecting them;
//! - adds the attention's input to it twice: `LN(dense(ctx) + x)` in its output, then
//!   `LN1(x + that)` in its layer;
//! - runs a GEGLU feed-forward, `down(up * gelu(gate))`, `up` the first half of one projection,
//!   then `LN2(r + mlp)`;
//! - is pooled by the mean of its last hidden states over the real tokens.
//!
//! Its weights are stored as f16 and loaded as f32, since candle's CPU matmuls are fastest in
//! f32.

use candle_core::{D, DType, Device, Module, Tensor};
use candle_nn::{
    Embedding, LayerNorm, Linear, VarBuilder, embedding, layer_norm, linear, linear_no_bias,
};
use serde::Deserialize;

/// The keys of its `config.json` the model reads
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    /// Its vocabulary's size
    pub vocab_size: usize,
    /// Its hidden size, its vectors' dimensions
    pub hidden_size: usize,
    /// How many layers it has
    pub num_hidden_layers: usize,
    /// How many heads each layer's attention has
    pub num_attention_heads: usize,
    /// The feed-forward's width
    pub intermediate_size: usize,
    /// How many token types it embeds
    pub type_vocab_size: usize,
    /// Its layer norms' epsilon
    pub layer_norm_eps: f64,
    /// The most tokens it reads
    pub max_position_embeddings: usize,
}

/// ALiBi's slope for each head, as the reference's `_get_alibi_head_slopes` gives them
///
/// # Arguments
///
/// * `heads` - How many heads
pub fn alibi_slopes(heads: usize) -> Vec<f64> {
    // a power of two's slopes are a geometric series from 2^(-8/n)
    let power_of_2 = |n: usize| -> Vec<f64> {
        let start = 2f64.powf(-(2f64.powf(-((n as f64).log2() - 3.0))));
        (0..n).map(|i| start * start.powi(i as i32)).collect()
    };
    if heads.is_power_of_two() {
        return power_of_2(heads);
    }
    // otherwise the nearest lower power's, then every other slope of twice that many
    let closest = 1 << (usize::BITS - 1 - heads.leading_zeros());
    let mut slopes = power_of_2(closest);
    slopes.extend(
        alibi_slopes(2 * closest)
            .into_iter()
            .step_by(2)
            .take(heads - closest),
    );
    slopes
}

/// The ALiBi bias for a sequence: `-slope * |i - j|` for each head, `(1, heads, len, len)`
///
/// # Arguments
///
/// * `slopes` - Each head's slope
/// * `len` - The sequence's length
/// * `device` - Where to build it
fn alibi_bias(slopes: &[f64], len: usize, device: &Device) -> candle_core::Result<Tensor> {
    // each head's distances scaled by its slope
    let mut bias = Vec::with_capacity(slopes.len() * len * len);
    for slope in slopes {
        for i in 0..len {
            for j in 0..len {
                bias.push((-slope * (i as f64 - j as f64).abs()) as f32);
            }
        }
    }
    Tensor::from_vec(bias, (1, slopes.len(), len, len), device)
}

/// One layer's self-attention, its query and key layer-normed
struct Attention {
    /// The query's projection
    query: Linear,
    /// The key's projection
    key: Linear,
    /// The value's projection
    value: Linear,
    /// The query's layer norm
    norm_q: LayerNorm,
    /// The key's layer norm
    norm_k: LayerNorm,
    /// The output's projection
    dense: Linear,
    /// The output's layer norm, over it and the attention's input
    norm_out: LayerNorm,
    /// How many heads
    heads: usize,
    /// Each head's width
    head_dim: usize,
}

impl Attention {
    /// Loads it from a layer's `attention` weights
    ///
    /// # Arguments
    ///
    /// * `vb` - The layer's `attention` weights
    /// * `config` - The model's config
    fn load(vb: VarBuilder, config: &Config) -> candle_core::Result<Attention> {
        // `self`'s projections and norms, then `output`'s
        let hidden = config.hidden_size;
        let eps = config.layer_norm_eps;
        let own = vb.pp("self");
        let out = vb.pp("output");
        Ok(Attention {
            query: linear(hidden, hidden, own.pp("query"))?,
            key: linear(hidden, hidden, own.pp("key"))?,
            value: linear(hidden, hidden, own.pp("value"))?,
            norm_q: layer_norm(hidden, eps, own.pp("layer_norm_q"))?,
            norm_k: layer_norm(hidden, eps, own.pp("layer_norm_k"))?,
            dense: linear(hidden, hidden, out.pp("dense"))?,
            norm_out: layer_norm(hidden, eps, out.pp("LayerNorm"))?,
            heads: config.num_attention_heads,
            head_dim: hidden / config.num_attention_heads,
        })
    }

    /// Splits a `(batch, len, hidden)` tensor into heads, `(batch, heads, len, head_dim)`
    ///
    /// # Arguments
    ///
    /// * `xs` - The tensor
    fn heads(&self, xs: &Tensor) -> candle_core::Result<Tensor> {
        let (batch, len, _) = xs.dims3()?;
        xs.reshape((batch, len, self.heads, self.head_dim))?
            .transpose(1, 2)?
            .contiguous()
    }

    /// The attention's output: `LN(dense(ctx) + x)`
    ///
    /// # Arguments
    ///
    /// * `xs` - The layer's input, `(batch, len, hidden)`
    /// * `bias` - ALiBi's bias and the padding's mask, added to the scores
    fn forward(&self, xs: &Tensor, bias: &Tensor) -> candle_core::Result<Tensor> {
        // the query and key normed after their projections, the value as projected
        let q = self.heads(&self.norm_q.forward(&self.query.forward(xs)?)?)?;
        let k = self.heads(&self.norm_k.forward(&self.key.forward(xs)?)?)?;
        let v = self.heads(&self.value.forward(xs)?)?;
        // scaled scores, biased, then each position's mix of values
        let scale = (self.head_dim as f64).sqrt();
        let scores = (q.matmul(&k.t()?)? / scale)?.broadcast_add(bias)?;
        let probs = candle_nn::ops::softmax_last_dim(&scores)?;
        let ctx = probs
            .matmul(&v)?
            .transpose(1, 2)?
            .contiguous()?
            .flatten_from(D::Minus2)?;
        // projected and normed with the input added
        self.norm_out.forward(&(self.dense.forward(&ctx)? + xs)?)
    }
}

/// One encoder layer
struct Layer {
    /// Its attention
    attention: Attention,
    /// The norm over the input and the attention's output
    norm_1: LayerNorm,
    /// The up and gate projections, as one
    up_gated: Linear,
    /// The down projection
    down: Linear,
    /// The norm over the feed-forward's input and output
    norm_2: LayerNorm,
    /// The feed-forward's width
    intermediate: usize,
}

impl Layer {
    /// Loads it from `encoder.layer.N`'s weights
    ///
    /// # Arguments
    ///
    /// * `vb` - The layer's weights
    /// * `config` - The model's config
    fn load(vb: VarBuilder, config: &Config) -> candle_core::Result<Layer> {
        // its attention, its two norms and its GEGLU
        let hidden = config.hidden_size;
        let eps = config.layer_norm_eps;
        let mlp = vb.pp("mlp");
        Ok(Layer {
            attention: Attention::load(vb.pp("attention"), config)?,
            norm_1: layer_norm(hidden, eps, vb.pp("layer_norm_1"))?,
            up_gated: linear_no_bias(
                hidden,
                2 * config.intermediate_size,
                mlp.pp("up_gated_layer"),
            )?,
            down: linear(config.intermediate_size, hidden, mlp.pp("down_layer"))?,
            norm_2: layer_norm(hidden, eps, vb.pp("layer_norm_2"))?,
            intermediate: config.intermediate_size,
        })
    }

    /// The layer's output
    ///
    /// # Arguments
    ///
    /// * `xs` - Its input, `(batch, len, hidden)`
    /// * `bias` - ALiBi's bias and the padding's mask
    fn forward(&self, xs: &Tensor, bias: &Tensor) -> candle_core::Result<Tensor> {
        // the attention, its input added once more and normed
        let attended = self.attention.forward(xs, bias)?;
        let residual = self.norm_1.forward(&(xs + attended)?)?;
        // GEGLU: the first half times the GELU of the second, projected down
        let both = self.up_gated.forward(&residual)?;
        let up = both.narrow(D::Minus1, 0, self.intermediate)?;
        let gate = both.narrow(D::Minus1, self.intermediate, self.intermediate)?;
        let mlp = self.down.forward(&(up * gate.gelu_erf()?)?)?;
        self.norm_2.forward(&(residual + mlp)?)
    }
}

/// jina-embeddings-v2-base-code's encoder
pub struct JinaCode {
    /// Each token's embedding
    words: Embedding,
    /// Each token type's embedding, of which only type 0 is used
    types: Embedding,
    /// The embeddings' norm
    norm: LayerNorm,
    /// The encoder's layers
    layers: Vec<Layer>,
    /// ALiBi's slope for each head
    slopes: Vec<f64>,
}

impl JinaCode {
    /// Loads it from its weights
    ///
    /// # Arguments
    ///
    /// * `vb` - Its weights, as f32
    /// * `config` - Its config
    pub fn load(vb: VarBuilder, config: &Config) -> candle_core::Result<JinaCode> {
        // its embeddings, then each layer
        let hidden = config.hidden_size;
        let emb = vb.pp("embeddings");
        let layers = (0..config.num_hidden_layers)
            .map(|i| Layer::load(vb.pp(format!("encoder.layer.{i}")), config))
            .collect::<candle_core::Result<Vec<_>>>()?;
        Ok(JinaCode {
            words: embedding(config.vocab_size, hidden, emb.pp("word_embeddings"))?,
            types: embedding(
                config.type_vocab_size,
                hidden,
                emb.pp("token_type_embeddings"),
            )?,
            norm: layer_norm(hidden, config.layer_norm_eps, emb.pp("LayerNorm"))?,
            layers,
            slopes: alibi_slopes(config.num_attention_heads),
        })
    }

    /// Each text's mean-pooled hidden state, not yet normalised, `(batch, hidden)`
    ///
    /// # Arguments
    ///
    /// * `ids` - The token ids, `(batch, len)`, padded with 0
    /// * `mask` - 1 for each real token and 0 for padding, `(batch, len)`, as u32
    pub fn forward(&self, ids: &Tensor, mask: &Tensor) -> candle_core::Result<Tensor> {
        // each token's embedding, and type 0's, normed
        let (_, len) = ids.dims2()?;
        let types = self.types.forward(&ids.zeros_like()?)?;
        let mut xs = self.norm.forward(&(self.words.forward(ids)? + types)?)?;
        // ALiBi's bias, plus a large negative score for every padded key
        let pad = mask
            .to_dtype(DType::F32)?
            .affine(1e4, -1e4)?
            .unsqueeze(1)?
            .unsqueeze(1)?;
        let bias = alibi_bias(&self.slopes, len, ids.device())?.broadcast_add(&pad)?;
        for layer in &self.layers {
            xs = layer.forward(&xs, &bias)?;
        }
        // the mean over each text's real tokens
        let weights = mask.to_dtype(DType::F32)?.unsqueeze(2)?;
        let sums = xs.broadcast_mul(&weights)?.sum(1)?;
        let counts = weights.sum(1)?.maximum(1e-9)?;
        sums.broadcast_div(&counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Twelve heads take eight slopes from 2^-1 down, then four of sixteen's every other
    #[test]
    fn alibi_slopes_follow_the_reference() {
        let slopes = alibi_slopes(12);
        assert_eq!(slopes.len(), 12);
        assert!((slopes[0] - 0.5).abs() < 1e-12);
        assert!((slopes[7] - 0.5f64.powi(8)).abs() < 1e-12);
        let root = 2f64.powf(-0.5);
        for (i, power) in [1, 3, 5, 7].into_iter().enumerate() {
            assert!((slopes[8 + i] - root.powi(power)).abs() < 1e-12);
        }
        // and a power of two is its own series
        assert_eq!(alibi_slopes(8), slopes[..8].to_vec());
    }
}
