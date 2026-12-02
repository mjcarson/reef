---
name: tmux-waits
type: recipe
description: Waiting on a private tmux pane in live checks — a marker the typed line can't match, and a wait for the new command's own output before sending keys
links:
- note:live-claude-check
---
When polling a tmux pane (`capture-pane -p | grep -q ...`) for a command to finish, the typed
command line itself is on screen, so `echo EXIT=$?` matches at once. Split the marker in the
typed text (`echo "DO""NE=$?"`, grep `^DONE=`). And `send-keys "clear; cmd"` returns before
`clear` runs: a wait for text the previous run left on screen matches early, so a C-c sent then
hits the shell, not the command (C107 misread this as reef dying by SIGINT).

**Why:** both cost a wrong conclusion in C107's Ctrl-C check before they were found.
**How to apply:** send `clear` on its own and pause, then the command; wait for a line only
the new run prints. Related: [live-claude-check](note:live-claude-check).
