---
name: rustfmt-scope
type: gotcha
description: never `cargo fmt` in either workspace (central's follows path deps into crates/ and xtask); rustfmt only touched leaf files, never lib.rs or a test root with `mod common;` (use nightly skip_children)
---
reef's root workspace (crates/mdbook-reef, reef-model, reef-render, ...) has many files rustfmt would rewrite, so `cargo fmt` at the root would touch code unrelated to a change. Run `rustfmt --edition 2024 <files>` on only the files written or changed, and only on leaf modules: rustfmt also formats every out-of-line module a file declares, so passing `lib.rs` rewrote seven unrelated reef-model files (found on C22, 2026-11-22). Format a `lib.rs` or `mod.rs` edit by hand. The `central/` workspace was rustfmt-clean on 2026-11-20, but by 2026-11-23 (C41) `cargo fmt` there rewrote untouched `reef-service/tests/common/work_cases.rs` (~line 579), so revert any file it touches that the change didn't.

**Never `cargo fmt --all` in central (C51, 2026-11-24):** it follows central's path deps into the root workspace and rewrote ~35 untouched files under `crates/` (mdbook-reef, reef-model, reef-render, reef-draw, reef-layout, reef-view) plus `xtask/src/main.rs`. Auto mode then blocked `git checkout -- xtask/src/main.rs`, so that stray edit had to be left out of the commit and handed to the user. Run `rustfmt --edition 2024` on the touched leaf files instead (skip_children for test roots).

Integration-test roots count as mod files too: `central/reef-service/tests/hooks.rs`, `mcp.rs`, `cli.rs`, `store.rs` and `api.rs` each declare `mod common;`, so plain rustfmt on one reformats `tests/common/*` (it rewrote `work_cases.rs` ~line 593 again on C43). Format such a root with `rustfmt +nightly --edition 2024 --unstable-features --config skip_children=true <file>`, which leaves its children alone (2026-11-23).

**Simplest safe form (C92–C96, 2026-11-27): format through stdin.** `rustfmt --edition 2024 --emit stdout < f > tmp && cp tmp f` formats one file alone, never its modules, so it works on `lib.rs`, `mod.rs` and test roots too. First check the file was clean at HEAD: `git show HEAD:f | rustfmt --edition 2024 --emit stdout | diff -q - <(git show HEAD:f)`. Then formatting can only touch the change's lines. Two gotchas: `rustfmt --check` reading stdin prints a diff but exits 0, so compare the output rather than trusting the exit code; and in zsh an unquoted `$FILES` isn't split, so loop with `while read f; do …; done < list`.

**Why:** a whole-workspace format would bury the real change in unrelated diffs.
**How to apply:** format per leaf file in both workspaces, or run `cargo fmt` in central and `git checkout --` any file it touched outside the change; always check `git status` afterwards.
