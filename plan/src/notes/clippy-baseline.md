---
name: clippy-baseline
type: gotcha
description: central's clippy already warns ~66 times (mostly rsx useless_format in reef-app), so judge a change by per-file warning counts against a stash baseline
links:
- note:rustfmt-scope
- note:browser-checks
---
`cargo clippy -p reef-service -p reef-app --features reef-app/server --all-targets` in `central/` printed 66 warnings before C36 (2026-11-22), almost all `useless_format` from Dioxus `rsx!` string attributes in reef-app, plus shoal-derive's own. A grep that strips `-->` lines hides which file a warning is in.

**Why:** a raw warning count, or a filtered grep, can't tell a new warning from the old ones; on C36 that hid a compile error in `reef-app/tests/changes.rs` (an `--all-targets` test still using a renamed fn) until the per-file diff showed it.
In zsh an unquoted `$FILES` isn't split, so `git stash push -- $FILES` stashes nothing; write the paths to a file and use `git stash push --include-untracked --pathspec-from-file=<file>`, which also keeps a fix the baseline needs to compile out of the stash (C84, 2026-11-25).

**How to apply:** collect `grep -E '^\s+--> reef-(app|service)' | sed -E 's/:[0-9]+:[0-9]+$//' | sort | uniq -c` after the change and again under `git stash` (untracked new files stay, but aren't compiled unless declared), then `diff` them. Also run `cargo test -p reef-app --features server`, since its tests import app components by name. Related: [rustfmt-scope](note:rustfmt-scope), [browser-checks](note:browser-checks).

A bare string child like `p { class: "…", "{said}" }` in `rsx!` adds one `useless_format`; write the expression `{said}` instead, as the token line in explorer.rs does (C164, 2026-12-01).
