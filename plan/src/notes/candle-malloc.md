---
name: candle-malloc
type: gotcha
description: candle on the CPU under glibc's malloc spends ~38% of its time faulting pages in; tune mallopt (32 MiB mmap threshold, kept heap, one arena) for the model's process, not for tokenizing
links:
- node:X8
- node:C178
- design/knowledge.md#what-x8-found
- spikes/x8-semantic/src/main.rs
- spikes/x8-semantic/examples/batch.rs
promote: true
---
candle allocates every op's output tensor anew. glibc maps any request past its mmap threshold
on its own and unmaps it when freed, so the next op faults every page in again. On X8
(2026-12-02), bge-small-en-v1.5 on candle 0.11 spent 38% of its time in the kernel: 75 million
minor faults over 128 windows of 510 tokens, at about 11 of 32 cores. Batch size (1 to 32) barely
mattered.

`mallopt` before anything allocates much fixed most of it: `M_MMAP_THRESHOLD` 32 MiB,
`M_TRIM_THRESHOLD` `i32::MAX`, `M_TOP_PAD` 256 MiB and `M_ARENA_MAX` 1. Faults fell to 126
thousand, and bge-small ran 1.7 times faster at 4 windows a pass (`tune_malloc` in
`spikes/x8-semantic/src/main.rs`). perf and strace aren't permitted on this host, but
`/proc/<pid>/stat`'s minflt field shows the faults.

One arena slows a multi-threaded tokenizer's `encode_batch` about tenfold: reef's corpus took
1.45 s to cut into windows where it took 0.15 s. So tune only the process, or the phase, that
runs the model.

**Why:** without it, candle's CPU embedding is half page faults, and figures taken that way
overstate a model's cost.
**How to apply:** set it in any process that runs candle on the CPU (reef-serve's for C178),
and check minflt before and after. ONNX Runtime, or another allocator such as mimalloc, may
avoid it, but neither was tried.
