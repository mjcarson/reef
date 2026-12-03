---
name: central-head-check
type: gotcha
description: a worktree of reef outside ~/projects can't build central (shoal is `../../shoal`, and its deps don't resolve from elsewhere); to see whether a test fails at HEAD, stash the change in place instead
links:
- node:C186
- node:C201
- note:clippy-baseline
- central/Cargo.toml
---
central's workspace reaches shoal by a relative path dep, so a `git worktree add` of reef in the scratchpad fails to load shoal's manifest, and with a symlink to shoal beside it cargo then says `no matching package named glommio`. On C186 (2026-12-03) that cost two background builds before the in-place check worked.

**Why:** a test that fails after a change needs showing whether it failed before, and the only checkout central builds from is this one.

**How to apply:** `git stash push --include-untracked -m "<why>" -- crates central` (pathspecs, so `.claude/settings.json` and other unrelated edits stay), run the one test from `central/`, then `git stash pop` and check `git status`. Only the changed crates rebuild. C201's two CLI book tests were shown failing at 7a66983 this way. Related: [clippy-baseline](note:clippy-baseline).
