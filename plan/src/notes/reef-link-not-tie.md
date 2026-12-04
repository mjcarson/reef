---
name: reef-link-not-tie
type: feedback
description: The CLI command for code ties is `reef link` (ls, confirm, changed, suggest, accept), never `reef tie`, which reads as a tie in a competition
links:
- node:C190
- crates/reef/src/cli.rs
promote: true
---
The user asked (2026-12-04, during C190) that the command group C187–C190 added be `reef link`,
not `reef tie`: "Tie makes me think of a tie in a competition."

**Why:** a command's name is what a person reads first, and `tie` suggests a draw, not a
section linked to the code it describes.

**How to apply:** name any new subcommand of this group under `reef link`, and write
`reef link …` in docs, the skill, next_task's steps and hook messages. The internal names
(`Tie`, `TieRow`, the `ties` routes, `crates/reef/src/tie.rs`) were left as they are; the prose
word "tie" for a `code:` link was not part of the ask.
