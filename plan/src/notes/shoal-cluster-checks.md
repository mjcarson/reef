---
name: shoal-cluster-checks
type: recipe
description: C52's cluster tests are opt-in (`--include-ignored cluster::`, ~160 s); a live cluster check uses debug reef-shoal nodes with an openssl leaf, and fails over in ~10 s at shoal's default 5 s primary_failover_after
links:
- note:live-claude-check
---
The store suite's cluster half (C52, 2026-11-29) is ignored by default. Run it from `central/` with
`reef test -p reef-service --features embedded --test store -- --include-ignored cluster:: a_cluster_serves_with_a_node_down`.
All 108 took 160–170 s on this host. Each case gets a fresh three-member cluster in about a second.
The fixture's ports start at 30000 and reef-shoal's cluster test uses 31000; both are below the
ephemeral floor and above shoal's own fixture at 28000.

A live cluster check that worked:
- Three `central/target/debug/reef-shoal` nodes on ports 14100–14108, data under
  `central/target/live-*` (the scratchpad is tmpfs).
- Client TLS from an openssl CA plus a non-CA leaf with an `IP:127.0.0.1` SAN.
- A scratch `reef-serve` on 12190, its config naming `[shoal]` address/user/password_file/ca.
- The CLI driven with `REEF_CONFIG`, `REEF_CREDENTIALS` and `XDG_CONFIG_HOME` under that dir, and
  `--password-file` for `user add` and `login`.

Failover after a SIGKILL took about 10 s at shoal's default `primary_failover_after: 5s`. Set
`1s` on node 0 for a faster live check, as the tests do.

**Why:** the cluster cases don't run in a plain `reef test`, and an unseen 10 s failover window
looks like a hang.

**How to apply:** run the cluster half after any change to the client, `cluster.rs` or the store.
`cd` out of a scratch dir before removing it: Claude Code's safety check refuses an `rm -rf` of a
directory holding the shell's working directory. Related: [live-claude-check](note:live-claude-check), `disk-space`.
