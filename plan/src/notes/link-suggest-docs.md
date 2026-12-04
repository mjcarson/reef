---
name: link-suggest-docs
type: gotcha
description: '`reef link suggest` offers hundreds of ties for docs/src/internals pages (one `#` section each); drop offers for text the node didn''t write, and never accept into docs/src, whose book has no reef preprocessor'
links:
- node:C190
- node:C191
---
Found on C191 (2026-12-04). `reef link suggest` reads every changed section of each repo doc the node's diff touched. Most of `docs/src/internals/*.md` (`app.md`, `schema.md`, `store.md`) is one `#` heading over a list of bullets, so one new bullet makes the whole page "changed", and every backticked name in it is offered: about 250 offers for C191, nearly all for text older than the node.

- **Accepting one writes a `code:` link into `docs/src`.** The docs book (`docs/book.toml`) has no mdbook-reef preprocessor, so the link draws as a broken one, and `docs/record/check.py`, which checks every relative link, would fail on it. No page in `docs/src` holds a real `code:` link yet: the two in `central/using/code.md` are examples inside code spans.
- **The plan's design pages are store pages,** and those take ties as C187 designed, but their offers are also mostly for older text.
- **europa's central reef runs C176 until it is upgraded,** with no ties routes, so `reef link ls` from the checkout's build fails with a 404 naming the app's routes. Accepting can't stamp anything either.

**Why:** accepting offers blindly would rewrite unrelated docs and break the docs book's link check.
**How to apply:** at a node's finish, accept only offers in text the node wrote that name items it changed, and only in a plan page or a note. Drop offers in `docs/src`, and say so.
