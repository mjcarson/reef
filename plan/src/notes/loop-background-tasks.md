---
name: loop-background-tasks
type: gotcha
description: End a loop node's turn with no background task running; a running shell or Monitor keeps `claude agents` busy and the injector never types /clear (C141, C155)
links:
- note:live-claude-check
- note:browser-checks
- note:start-after-commit
---
End every loop node's turn with no background task running: stop any with TaskStop first. A
background Bash (`run_in_background`) or Monitor still alive keeps `claude agents --json` reading
the session `busy` though the turn is over and the box empty. reef's injector waits on that,
steps aside after ten minutes ("waited 10 minutes on a busy session or a draft" in
`~/.local/state/reef/clear.log`), and the next node never starts.

**Why:** after C141 (2026-11-29) my disk-watch Monitor used `while pgrep -f "check.py"`, which
matches its own shell's command line, so it never ended and held the loop. A live Haiku probe on a
private tmux server confirmed it: `sleep 90` in the background read `busy` for all 90 s after the
turn ended. The user asked why reef stopped; C155 is the fix in the plan.

**How to apply:**
- Before the final message of a node, check for anything still running and TaskStop it.
- To wait on a process, use `tail --pid=<pid> -f /dev/null`. Use `pgrep -x`, never `pgrep -f`
  with a word that is also in the watcher's own command.
- To wait mid-node on a background run's log without ending the turn, use a foreground
  `timeout 590 sh -c "until grep -q '^exit ' LOG; do sleep 3; done"` (C172, 2026-12-02). Bare
  foreground `sleep` is blocked, but this ran fine. Write `echo "exit $?" >> LOG` after the
  backgrounded command so there is a line to wait for.
- To see why a hand-off failed, read `clear.log`, the transcript's `stop_hook_summary`, and
  `claude agents --json` for `CLAUDE_PID`.
- A probe session must run under `env -i`. It inherits `CLAUDE_CODE_CHILD_SESSION` otherwise,
  and `claude agents` never lists it.

Related: [live-claude-check](note:live-claude-check), [browser-checks](note:browser-checks), [start-after-commit](note:start-after-commit).
