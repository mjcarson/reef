---
name: ingest-timing
type: recipe
description: How C186, C192 and C204 timed `reef code ingest` (code-ingest-ms, code-ingest-whole-ms) against a scratch reef-serve, the scratch serve's CA gotcha, and a same-sitting before
links:
- node:C186
- node:C192
- node:C204
- note:live-claude-check
- docs/src/central/deploy/config.md
---
The figures behind `code-ingest-ms` and `code-ingest-whole-ms` come from one sitting against a
release `reef-serve` built with `embedded` (`cargo build --release -p reef-service --features
embedded --bin reef-serve`, from `central/`) and a release `reef`, each ingest timed from the
process's start to its answer.

- **The scratch serve:** a `reef.toml` with `[shoal] data` under `central/target/tmp/<dir>`
  (never tmpfs), `cores = 1`, `[api] address` on a port of its own (12199 on C192), `[api] certs`
  and `ca` in the same dir, `[search] semantic = false` so no model is fetched, and `[client]
  update = false`. Run `reef-serve --conf <it>` in the background, stop it by its own task or pid,
  never `pkill reef-serve`.
- **Its CA isn't written to `[api] ca`:** the serve makes `certs/ca.pem` and the CLI refuses the
  config until it is copied to the `ca` path. Then `reef user add <name> --password-file <f>`
  and `reef login --user <name> --password-file <f>`, with `REEF_CONFIG` and
  `REEF_CREDENTIALS` pointing into the scratch dir.
- **Whole:** three `git clone --no-hardlinks` of the repo, each `checkout -B main 7a66983`, a
  fresh `reef project add perf-<n> --repo .` each, then time `reef code ingest`.
- **A commit:** ten commits in one clone already ingested, each appending a fn to one file that
  exists at 7a66983 (`crates/reef/src/code.rs` doesn't), `cli.rs` and `api.rs` among them, each
  timed. A rerun after an aborted one sends nothing for blobs it already sent: reset the clone
  and count what each line says was sent.
- **The ten files C204 used**, each at 7a66983, so a later run compares like with like:
  `crates/reef/src/cli.rs`, `central/reef-service/src/api.rs`, `crates/reef/src/outline/rust.rs`,
  `crates/reef/src/client.rs`, `crates/reef-model/src/lib.rs`, `crates/reef-api/src/lib.rs`,
  `central/reef-service/src/store.rs`, `crates/reef/src/git.rs`, `crates/reef-render/src/book.rs`,
  `central/reef-service/src/service.rs`. C192's ten aren't recorded.
- **A same-sitting before** (C204): `git stash push`, `cargo build --release -p reef`, copy
  `target/release/reef` aside as `reef-base`, `git stash pop`, rebuild. An older client's walker
  version is accepted by a newer serve, but its blobs aren't kept at that version, so give each
  binary a fresh clone and project, ingest it whole first untimed, then time the ten commits.
  One commit's ingest spreads 70 to 175 ms by file (how many references it resolves again), and
  two runs of one build over the same ten differed by 6 ms in the median, so a change smaller
  than that can't be told from noise.
- Report each as `[median, lo, hi]`.
