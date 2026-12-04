---
name: tree-sitter-underscore
type: gotcha
description: In tree-sitter-rust a pattern's `_` is an anonymous node, so `named_children` skips it and shifts a tuple pattern's element indexes; count every child but punctuation
links:
- node:C192
- crates/reef/src/outline/rust/facts.rs
---
`let (_, pair): (u32, Store) = ..` gave `pair` index 0, the `u32`, when C192 walked the
`tuple_pattern` by `named_children` (2026-12-04): tree-sitter-rust writes `_` as a literal token,
not a named node. The same holds for a `tuple_struct_pattern` such as `State(_, x)`.

**Why:** a pattern's element types are read by position, so a dropped `_` types every name
after it as its neighbour's.

**How to apply:** walk a pattern's elements with `children`, leaving out `(`, `)`, `,` and
comments, as `facts.rs`'s `elements` does. Check any other walk that indexes children by
position the same way.
