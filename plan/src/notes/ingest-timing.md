---
name: ingest-timing
type: recipe
description: How C186 and C192 timed `reef code ingest` (code-ingest-ms, code-ingest-whole-ms) against a scratch reef-serve, and the scratch serve's CA gotcha
links:
- node:C186
- node:C192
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
- Report each as `[median, lo, hi]`, C186's figures as the before.
