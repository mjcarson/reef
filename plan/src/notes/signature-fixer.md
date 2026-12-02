---
name: signature-fixer
type: recipe
description: To thread a new argument through ~150 call sites, apply rustc's own 'provide the argument' suggestions from cargo's JSON diagnostics in a loop
links:
- note:rustfmt-scope
---
On C50 (2026-11-26) every store and service write gained an `author: &Author` argument, which
broke about 150 calls across reef-service's tests. Rather than edit by hand: run `cargo +nightly
test --no-run -p reef-service --features embedded --message-format=json`, and for each error take
the child diagnostic `provide the argument`, whose span's `suggested_replacement` is the whole
argument list with a `/* &Author */` placeholder. Fill the placeholder, apply the replacements
last-first by byte offset, and loop until no error has one (lib tests compile before integration
tests, so it takes 2-3 rounds). That handles a missing middle argument too, which a "before the
last paren" insert gets wrong.

A future held across a `.await` elsewhere (a `tokio::join!` or a pinned racer) can't borrow a
temporary `&Author::default()`; point those at a `static` (reef-api's `NOBODY`).

**Why:** hand edits over that many calls are slow and error-prone.
**How to apply:** any signature change that leaves dozens of callers to patch. The script lived in
the session's scratchpad; rewrite it from this description. Related: [rustfmt-scope](note:rustfmt-scope).
