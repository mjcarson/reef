---
name: scratch-serve-memory
type: recipe
description: How C213 measured a scratch reef-serve's resident memory through shoal's code ingests and code searches, base build against changed, and what confounds it
links:
- node:C213
- node:C214
- node:C216
- central/reef-service/src/malloc.rs
- central/reef-service/src/bin/reef-serve.rs
- code:central/reef-service/src/semantic.rs::tune_malloc
promote: true
written:
  commit: 581cb2b688ef51709b135ad0223a76d1fd385476
  paths:
    central/reef-service/src/bin/reef-serve.rs: 0740216828e9ee074182625f4a8d293b9e1f7414
    central/reef-service/src/malloc.rs: 450409772c980a1c720cc714cda0e8d03e9a66dd
  code:
    code:central/reef-service/src/semantic.rs::tune_malloc:
      name: tune_malloc
      kind: fn
      sig: 7d68ebd8dc3d8137
      body: e4d61ed6c338618d
---
C213 (2026-12-10) compared two release builds of reef-serve, one per change, each run on its own
data. Build each with `cargo build --release -p reef-service --features embedded --bin
reef-serve` from `central/` and copy it aside under a name of its own. A release `reef` from the
root is the CLI.

**The config:** europa's settings where they bear on memory, on a port and data of its own:
- `[shoal]`: `data`, `cores = 1`, `memory = "256MiB"`.
- `[api]`: `address`, `certs`, `ca`.
- `[search]`: `semantic = true`, so `tune_malloc` runs, and `model` = the bge-small snapshot dir
  under `~/.cache/huggingface/hub`.
- `[client]`: `update = false`.

**The run:**
1. Start the server, wait for its port, then copy its `certs/ca.pem` to the config's `ca`.
2. With `REEF_CONFIG` and `REEF_CREDENTIALS` set to the run's own files, run `user add bench`
   then `login`, each with `--password-file`.
3. In a fresh `git clone --local` of shoal, run `project add shoal --repo .`, then a whole
   `code ingest`, then three commits each adding one `fn`, each ingested.
4. Read `VmRSS`, `VmSwap` and `VmHWM` from `/proc/<pid>/status` after each step.
5. Stop the server by its own pid, never by name.

**Code search:** restart the same server on its data. A code search needs a plan:
`plan new scans --branch <the clone's branch>`, or every search fails with "lists no plans".

**What confounds it:**
- **reef-serve sets up no tracing subscriber,** so no `tracing` line (a kept reach, a trim)
  reaches its log. Don't wait on one: C213 read 15 minutes after each ingest instead.
- **The first code search starts the code's embedding,** about 50 minutes for shoal's items.
  Read the memory only once the server's CPU goes idle (`/proc/<pid>/stat` fields 14+15 growing
  under 100 ticks in 10 s), or a search's figures are the embedding's.
- **A "started" read varies by 200M** with how far the model's import had got. Compare reads
  taken after the same step, not after start.

**Figures at C213** (tuned, then tuned and trimmed):
- Whole ingest: 1125M, then 765M.
- After three commits: 2420M, then 794M.
- Code embedded: 1410M, then 900M.
- A hundred searches added about 1M to either.
- C214's settled reads around one code search, its vectors already kept: shoal's index held
  148 MiB (515M, then 663M), and building it peaked at 912M.
