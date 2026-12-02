---
name: schema-pins
type: gotcha
description: reef's schema id is pinned in three tests, not one; a new table needs all three moved, and reef-service's test run stops at the first unless --no-fail-fast
links:
- note:central-tests-from-central
---
Adding a table to `central/reef-service/src/schema.rs` (C151, 2026-12-01, `EveryonePreferencesRow`) moves the schema's `SCHEMA_ID` and adds one `TABLES` fingerprint there (`schema::tests::fingerprint_is_pinned` prints both). The same id and table count are also pinned in:

- `central/reef-service/src/bin/reef-serve.rs::tests::version_prints_the_schema_and_each_table` (id, `tables.len()`, and the plain form's line count, one less)
- `crates/reefadm/src/schema.rs::tests::this_commits_pin_reads` (id, the last table's name, `tables.len()`)

A table added after every other leaves the other fingerprints as they were, which reefadm's upgrade reads as "added", so europa needs no fresh data directory.

**Why:** the reef-serve bin test failed first in `reef test -p reef-service -p reef-app`, and cargo stopped there, so no integration suite ran until a second, `--no-fail-fast`, run.
**How to apply:** grep the old id across the repo after re-pinning, and pass `--no-fail-fast` to multi-target `reef test` runs. Related: [central-tests-from-central](note:central-tests-from-central).
