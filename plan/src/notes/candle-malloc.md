---
name: candle-malloc
type: gotcha
description: candle on the CPU under glibc's malloc spends ~38% of its time faulting pages in; tune mallopt (32 MiB mmap threshold, no trim, 256 MiB top pad) before any thread starts; one arena isn't needed and slows other threads
links:
- node:X8
- node:C178
- node:C213
- design/knowledge.md#what-x8-found
- spikes/x8-semantic/src/main.rs
- spikes/x8-semantic/examples/batch.rs
- central/reef-service/src/semantic.rs
- central/reef-service/src/malloc.rs
- central/reef-service/examples/semantic_bench.rs
- code:central/reef-service/src/semantic.rs::tune_malloc
promote: true
written:
  commit: b9437480ce0f201407153665ab97890bd8196140
  paths:
    central/reef-service/examples/semantic_bench.rs: 563c1985897b9d40821100fbc52a14ce09e6e7ab
    central/reef-service/src/malloc.rs: 8d61a85355ae7498657ac301615933c068c35d95
    central/reef-service/src/semantic.rs: 749dae1e03330ef056e452a09e0cb36132a1fe7a
    spikes/x8-semantic/examples/batch.rs: b46dd77f94c6e40d96cbe1019b8fedd8110f7882
    spikes/x8-semantic/src/main.rs: eba68a6df23ccc14167671d7bb1e59907215dd9a
  code:
    code:central/reef-service/src/semantic.rs::tune_malloc:
      name: tune_malloc
      kind: fn
      sig: 7d68ebd8dc3d8137
      body: e4d61ed6c338618d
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

One arena isn't needed. C178 (2026-12-03) set only the first three in reef-serve's and
reef-app's `main`, before the runtime starts (`reef_service::semantic::tune_malloc`), since one
arena would slow every tokio and shoal thread's allocations too. reef-service's
`examples/semantic_bench.rs` then embedded reef/central's 1,527 windows at 15.5 a second, a
little faster than X8's tuned spike, taking 59,577 minor faults in all: 39 a window.

**It costs a server every peak it reaches** (C213, 2026-12-10). The trim threshold and top
pad hold for every arena in the process, not just candle's, so no arena ever shrinks. Since it
went live on europa (2026-12-05), reef-serve passes 768M within 20 minutes of starting, and the
dead pages it keeps go to swap: 0.35–2.7G of it a run, where earlier runs peaked at 90–564M with
little swap. When europa2's swap filled, the server stalled under its unit's `MemoryHigh`.

**Why:** without it, candle's CPU embedding is half page faults, and figures taken that way
overstate a model's cost.
**How to apply:**
- Call `tune_malloc` in any process that runs candle on the CPU, before any thread starts, since
  mallopt isn't safe while another thread allocates.
- In a long-running process, start `malloc::keep_trimming` right after it, as both servers have
  since C213.
- A trim must keep the top pad: `malloc_trim(TOP_PAD)`, not 0. Trimmed to nothing, the main heap
  faulted again on nearly every op: 34 million faults embedding reef/central, where keeping the
  pad took 119 thousand.
- A thread arena's top is never trimmed either way, so each arena may keep up to 64 MiB.
- Check minflt before and after, as the bench prints it.
- ONNX Runtime is untried, and so is mimalloc with candle. In C213's synthetic test, mimalloc
  took 6 faults over candle-like churn where tuned glibc took 3,073. But it kept a freed 350 MB
  peak as untrimmed glibc does, until `mi_collect(true)` ran, so it would want a trimmer too.
