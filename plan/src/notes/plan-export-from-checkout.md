---
name: plan-export-from-checkout
type: gotcha
description: Write `plan/` with this checkout's build (`target/debug/reef export plan --replace`), not the installed reef, which is older than C187 and mangles a page's `code:` links into `../../../design/code:…`
links:
- node:C201
- node:C187
- note:skill-from-checkout-build
- design/code-ties.md
---
The export rewrites each page's links against the book, in the client. The installed `reef` in
`~/.cargo/bin` is europa's stamped release (306b94f on 2026-12-05), which is older than C187's
`code:` links. It treats `code:crates/…::Item` as a relative path and rewrites it as
`../../../design/code:crates/…::Item`. Central keeps the page as it was written, so only the
committed book is wrong. But `export_replace_writes_this_plan_back_as_it_was` round-trips the
committed `plan/` and then fails on `src/design/code-ties.md differs`. `plan/` flipped between
the two forms from commit to commit (04a5f0b, ba936c9 and c4e6ced mangled; 25005a6 and 780a72a
didn't), depending on which binary each session used (found on C201, 2026-12-05).

**How to apply:** from the repo's root, `cargo build -p reef`, then `target/debug/reef export
plan --replace`. Then check that `git diff plan/src/design` holds no `/code:` after a path. Once
europa runs a release with C187, the installed `reef` exports the same.
