---
name: subdir-hooks
type: finding
description: Claude Code 2.1.332 started in a repo's subdirectory runs none of the root's .claude/settings.json hooks, though it still finds .mcp.json; europa2's shoal sessions run from shoal/docs
links:
- note:live-claude-check
---
Claude Code 2.1.332 started in a subdirectory of a repo (e.g. `~/projects/claude/shoal/docs` on
europa2) doesn't run the hooks in the repo root's `.claude/settings.json`. It still spawns the
`.mcp.json` server. I tested this with a scratch repo on 2026-11-28: a SessionStart hook that
wrote a marker fired from the root but not from `docs/`.

**Why:** in a loop started there, reef's SessionStart, Stop and PostToolUse hooks never run.
A new Claude process isn't handed the pane's loop (`reef loop log` has no "handed the loop …
to session"), and the loop never moves on after a node. The MCP tools still work, so `next`
still takes the first node. The user's europa shoal pane (zellij `claude-shoal-object-store`,
pane 1) runs from `shoal/docs`.

**How to apply:** when a europa or scratch loop won't advance, check the session's `cwd` in its
transcript (`~/.claude/projects/<cwd with / as ->/`) before suspecting reef. Also remember that
a fresh `reef loop start` never takes its first node: the user says `next`.

Related: [live-claude-check](note:live-claude-check), `europa-central`.
