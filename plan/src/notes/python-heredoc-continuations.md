---
name: python-heredoc-continuations
type: gotcha
description: A python3 heredoc that edits Rust with a plain ''' string drops each `\` at a line's end, so Rust's string continuations vanish and the text gains runs of spaces; use r''' strings
links:
- node:C190
- crates/reef/src/task.rs
promote: true
---
C190 edited `crates/reef/src/task.rs` with a `python3 - <<'EOF'` script whose replacement text
was a plain `'''…'''` string. In Python, a backslash before a newline inside such a string is a
line continuation, so every `\` that ended a line of a Rust `format!` string was dropped with its
newline. The Rust still compiled, but the step's text gained runs of spaces where the lines
joined, and only a test comparing the exact text caught it.

**How to apply:** write any Python replacement that holds Rust source as a raw string
(`r'''…'''`), or use the Edit tool for multi-line Rust strings. After such an edit, grep the
diff for a string literal holding six or more spaces in a row
(`git diff -U0 | grep '^+' | grep -E '"[^"]*\S {6,}\S'`).
