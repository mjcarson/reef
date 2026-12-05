---
name: jina-code-qk-post-norm
type: gotcha
description: jina-embeddings-v2-base-code is JinaBert's qk-post-norm variant, which candle's `jina_bert` can't load; X11 ported it (spikes/x11-code/src/jina.rs), matching the card's 0.7282
links:
- node:X11
- spikes/x11-code/src/jina.rs
- design/code-view.md#what-x11-found
promote: true
written:
  commit: b2cf648313216822b649d24015de85ac78f19d60
  paths:
    spikes/x11-code/src/jina.rs: 0e26bcd8a02e17c01e932729151251a794264c3e
---
`jinaai/jina-embeddings-v2-base-code` names `jinaai/jina-bert-v2-qk-post-norm` as its code, not
the `jina-bert-implementation` that candle 0.11's `jina_bert` follows. Its weights hold
`layer_norm_q`/`layer_norm_k`, `layer_norm_1`/`layer_norm_2` and
`mlp.up_gated_layer`/`mlp.down_layer`, so `jina_bert::BertModel::new` fails on a missing tensor.

The variant differs in four places:
- q and k are each layer-normed after their projection, before ALiBi's bias is added;
- the attention's output is `LN(dense(ctx) + x)`, and the layer then adds its input again,
  `LN1(x + that)`;
- its GEGLU is `up * gelu(gate)` with `up` the projection's **first** half, then
  `LN2(r + down(...))`;
- it pools by the mean, and its weights are f16 (load them as f32 on the CPU).

`spikes/x11-code/src/jina.rs` ports `modeling_bert.py` to candle in about 250 lines. Its ignored
test `jina_matches_its_model_card` gives the card's own example (`How do I access the index
while iterating over a sequence with a for loop?` against its Python answer) 0.7282, as the card
prints, and the question embedded alone as it does padded beside the answer.

On X11's 80 code queries (2026-12-05) it was the weakest of the three it judged: 0.787 recall@5
alone, against bge-small's 0.812 and CodeRankEmbed's 0.900, so it wasn't chosen.

**Why:** the model card says only that it is a JinaBert, and candle has a JinaBert, so the
mismatch shows as a missing tensor, or as a silently wrong port that still embeds.
**How to apply:** to run it, or another `jina-bert-v2-qk-post-norm` model, start from
`spikes/x11-code/src/jina.rs`, and check a port against the card's example before ranking with
it.
