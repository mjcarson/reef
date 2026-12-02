---
name: central-tests-from-central
type: gotcha
description: run central's tests from inside central/ (not --manifest-path from the root), or RUST_MIN_STACK isn't set and the_cli_manages_passwords_users_and_tokens overflows its stack
links:
- note:clippy-baseline
---
`central/.cargo/config.toml` sets `RUST_MIN_STACK = 8388608` under `[env]`, and cargo reads it only when it runs from inside `central/`. On 2026-11-29 (C70), `reef test --manifest-path central/Cargo.toml -p reef-service --test cli` from the repo root aborted with "thread 'the_cli_manages_passwords_users_and_tokens' has overflowed its stack". It failed at HEAD too, so it isn't a bug. Run from `central/` (`cd central && reef test -p reef-service ...`) and it passes.

**Why:** a stack overflow aborts the whole test binary, so every later test in it goes unrun, which looks like a regression.
**How to apply:** always `cd central` before `reef test` of reef-service, reef-shoal or reef-app. Related: [clippy-baseline](note:clippy-baseline).
