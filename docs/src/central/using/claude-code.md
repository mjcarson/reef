# With Claude Code

Once a repo is set up with `reef claude install`
([how](../projects/claude.md)), Claude Code in it has reef's
tools and skill:

- **Tools:** `mcp__reef__next`, `get`, `history`, `check` and `comments` only read, so plan mode
  runs them without asking. `history` is `reef node log`: who made each edit of a node, and what
  it changed. `put`, `status`, `accept`, `attach`, `reply`, `resolve` and `next_task` write,
  with your token; a reply or a resolve is marked as Claude's. `attach` attaches a screenshot or
  a cast from the repo to a node, for its text to draw, and `accept`'s `attach` attaches one as
  the evidence a criterion is met, such as a browser check's screenshot
  ([Screenshots and casts](../../book/attachments.md)).
- **The tools pick a plan as the CLI does:** the one a tool names, else the one the session's
  loop is held to, else the one the checkout's branch follows, else the plan of the node its
  worktree is on. So a session in a checkout of one plan's branch needs no `plan`.
- **The skill** tells Claude to draw new work as a node before starting it, and to mark it done,
  with its criteria, in the change that finishes it.
- **A terminal loop** feeds a session one node at a time. Type `! reef loop start` in the
  session. With zellij or tmux, reef clears the session and starts the next node itself.
  `--width 2` works two ready nodes at once, the second in a worktree and session of its own.
  With no `--plan`, a new loop is held to the plan its checkout picks, by its branch or the
  node its worktree is on, and takes from every plan where nothing picks one; a pane's loop
  kept already resumes as it was.
  `reef loop pause`, `reef loop stop` and `reef loop ls` manage it, and `reef loop log` says who
  started, paused, stopped or handed off each loop, and what each took and let go of. A member
  that never gets a session, or is blocked, keeps its group waiting: `reef loop release <ID>`
  lets go of it, so the group ends without it and any loop may take it again.
- **A headless loop** runs on your machine and is driven from the app:

  ```sh
  reef loop run                                # wait for the app to start it
  reef loop run --start --plan launch          # or start now, on one plan
  reef loop run --permission-mode plan -- --model sonnet
  ```

  Each node gets a fresh `claude -p` session in your checkout. The server only relays: it holds
  the transcript and the prompts waiting on you, and the app's sessions panel answers them.
  Ctrl-C ends it and lets go of its node.
- **The session you are in, shown in the app:** type `! reef loop run` in it. Nothing new is
  spawned and nothing changes in the terminal. The command attaches the session to central reef
  and returns at once, and a follower in the background streams its transcript to the app's
  sessions panel as it works, with its loop's node if one runs. Every prompt, question and plan
  is still answered in the terminal; the app shows them as history and can't answer them.

  ```sh
  ! reef loop run        # attach this session; typed again, it says it's attached already
  ! reef loop detach     # let go of it; the app shows it ended
  ```

  A `/clear` keeps it attached, followed into the new session. Exiting Claude Code ends it, and
  the app shows it ended within a second. `--start`, `--claude`, `--permission-mode` and
  arguments after `--` are a runner's, so they're refused here: run `reef loop run` outside
  Claude Code for a headless loop. A `!` command runs through your shell's own startup files, so
  the `reef` first on that shell's `PATH` is the one that attaches: an older one there starts a
  headless runner instead.
