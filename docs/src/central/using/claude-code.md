# With Claude Code

Once a repo is set up with `reef claude install`
([how](../projects/claude.md)), Claude Code in it has reef's
tools and skill:

- **Tools:** `mcp__reef__next`, `get`, `history`, `check`, `comments`, `notes`, `search` and
  `grep` only read, so plan mode runs them without asking. `history` is `reef node log`: who made each edit
  of a node, and what it changed. `notes` lists the notes the plan reads, its own, its project's
  and yours, or reads one or its history, and `scope` narrows it to one of them
  ([Notes](notes.md)). `search` is `reef search`: the project's knowledge ranked by BM25 and by meaning, each
  hit led by its link, and `grep` is `reef grep`: the same matched line by line, as ripgrep does
  ([Searching](search.md#grep)). `put`, `status`, `accept`, `attach`, `note`, `reply`, `resolve` and
  `next_task` write, with your token; a reply or a resolve is marked as Claude's. `attach` attaches a screenshot or
  a cast from the repo to a node, for its text to draw, and `accept`'s `attach` attaches one as
  the evidence a criterion is met, such as a browser check's screenshot
  ([Screenshots and casts](../../book/attachments.md)).
- **The tools pick a plan as the CLI does:** the one a tool names, else the one the session's
  loop is held to, else the one the checkout's branch follows, else the plan of the node its
  worktree is on. So a session in a checkout of one plan's branch needs no `plan`.
- **The skill** tells Claude to draw new work as a node before starting it, and to mark it done,
  with its criteria, in the change that finishes it.
- **Five commands drive reef from a session**, each typed in it with a `!`:

  ```sh
  ! reef start          # start this pane's loop on your queue, take its first node, attach the session
  ! reef take C124      # work C124 next, by its id or its name (reef/central/C124)
  ! reef stop           # stop the loop, letting go of its node
  ! reef attach         # show this session in the app without a loop
  ! reef detach         # stop showing it
  ```

- **`! reef start` sets reef working.** It starts the pane's loop, attaches the session to
  central reef, and asks for the queue's first node at once. The loop then works your queue one
  node at a time, each in a fresh context: with zellij or tmux, reef clears the session and asks
  for the next node itself. Elsewhere you type `/clear` and `next`. A loop takes only your queue
  (`reef queue add`, or the app), in its order, and never goes on to ready work you didn't queue.
  `--width 2` works two queued nodes at once, the second in a worktree and session of its own.
  With no `--plan`, a new loop is held to the plan its checkout picks, by its branch or the node
  its worktree is on, and takes from every plan where nothing picks one; a pane's loop kept
  already resumes as it was.
- **Once the queue is empty, the loop waits.** With zellij or tmux, a waiter in the background
  asks central reef every ten seconds whether a node was queued, and takes it, clearing the
  session first if it worked a node. It types nothing, starts no turn and spends no tokens until
  then. It never types over a draft, and it steps aside once you start a turn of your own, so a
  session you are working in is never cleared: `! reef start` waits again. It ends once the loop
  is paused or stopped, the session is detached, or Claude Code exits. Without a multiplexer,
  the node's end says to queue one, and your `next` takes it.
- **A node ends with no background work left running.** A background shell or monitor still
  running after a turn keeps Claude Code busy, its footer counting `1 shell` or `1 monitor`, so
  reef can't clear the session. When one runs as a node's turn ends, reef holds the turn open
  once, naming each, and Claude stops them or waits for them; the next turn's end moves on. If
  background work still runs, reef waits for it to end rather than clearing over it. Where reef
  stepped aside instead, after ten minutes on a turn or a draft, or for a turn of your own,
  `reef loop ls` and the app's sessions panel say why: `/clear` and `next`, or `! reef start`,
  carry on.
- **A node ends with the docs that tie its code in step** (C189). next_task's finishing steps
  have Claude run `reef link changed` and edit or confirm each note, page section and repo doc
  section whose `code:` tie watches an item the node changed. If any is left as its turn ends,
  reef holds the turn open once, naming each with what clears it, beside any background work;
  the next turn's end moves on, and what is left stays flagged for you
  ([At commit](code.md#at-commit)).
- **A node ends with its new text tied to the code it names** (C190). Once its notes and doc
  edits are written, the finishing steps have Claude run `reef link suggest` and accept each
  offered tie whose section describes the item, leaving the rest
  ([Suggested](code.md#suggested)).
- **Every node the loop takes is planned in plan mode,** whatever Claude would choose. As
  next_task hands a node out, reef's hooks put the session in plan mode, with nothing typed, so
  Claude plans it and asks you to approve the plan before anything is written. Until the plan is
  up for approval, a write for the node outside plan mode is refused, Bash and edits included,
  and Claude is told to plan first. An approval that clears the context goes on to the work
  without planning again. A round of a done node's comments is planned the same way. Claude
  Code's permission dialog can flash up for a moment as next_task is called, until reef's hook
  answers it; answer it in that moment and the switch is left to Claude, which next_task's reply
  still tells to enter plan mode.
- **Each session is named for its node.** The box's top rule, `/resume` and the terminal's title
  show the title of the node the loop holds for the session, such as `C137 A loop's session named
  for its node`, with `(comments)` after a round's, and the plan's name first where the loop takes
  from several plans. reef names it at each prompt, so a name you give with `/rename` lasts
  until your next one. reef holds the node, or a round, before it asks for it, so the session is
  named as it asks; without a multiplexer, your `next` names it. A wide loop's own node and its
  rounds are taken by next_task itself, so they are named at the next prompt you type, and each
  member as its session starts. A session that isn't working a loop's node keeps its own name.
- **Unless you prefer auto mode.** `reef preference set mode auto`, for everything or for a
  project or a plan ([Your preferences](preferences.md)), has each node you take worked in auto
  mode instead: the hooks put the session in auto mode as next_task hands it out, next_task asks
  for no plan, and nothing waits for one. A change takes effect at the next node.
- **Each node comes with what reef knows about it.** next_task's reply lists the notes that
  bear on the node, those that link it, a page its docs name, or a repo path its text names,
  then up to five more that a search for its title and why finds, each by name and description,
  before the steps that finish it ([Notes in the loop](notes.md#in-the-loop)). Those steps ask
  Claude to put what the node taught as a note before the commit, marked `promote: true` where
  it holds beyond the plan.
- **Each session starts with the notes' index.** As Claude Code loads its own `MEMORY.md`,
  reef's SessionStart hook adds every note the session's plan reads, its own, its project's and
  yours, a line each, within about 6,000 characters, so Claude knows what exists before it
  searches. Where the checkout picks no plan, it lists the project's and yours.
- **`! reef take <node>` works one node next.** In a pane with no loop it starts one holding that
  node alone, which stops once the node is done; `! reef start` then goes on to the queue.
  Between nodes it takes the node at once, and mid-node it puts the node at the top of the
  queue, so it comes next. Outside Claude Code, or with `--here`, `reef take <ID>` only records
  the node's start in this checkout, as the skill has Claude do when you ask for a node by hand.
- **Managing loops:** `reef loop pause` lets a loop finish its node and stop, `reef loop ls`
  lists the project's loops, and `reef loop log` says who started, paused, stopped or handed off
  each loop, and what each took and let go of. A member that never gets a session, or is
  blocked, keeps its group waiting: `reef loop release <node>` lets go of it, so the group ends
  without it and any loop may take it again. `! reef join <node>` works a group's member in a
  session you have open. `reef loop start`, `stop`, `take`, `attach` and `detach` are the older
  names of `start`, `stop`, `take`, `join` and `detach`, and still work.
- **A headless loop** runs on your machine and is driven from the app:

  ```sh
  reef loop run                                # wait for the app to start it
  reef loop run --start --plan launch          # or start now, on one plan
  reef loop run --permission-mode plan -- --model sonnet
  ```

  Each node gets a fresh `claude -p` session in your checkout. The server only relays: it holds
  the transcript and the prompts waiting on you, and the app's sessions panel answers them.
  Ctrl-C ends it and lets go of its node. With no `--permission-mode`, a session for a node you
  prefer worked in auto mode starts in auto mode, and any other as Claude Code starts one.
- **The session you are in, shown in the app:** `! reef start` attaches it, or type
  `! reef attach` in it to show it without a loop. Nothing new is spawned and nothing changes in
  the terminal. The command attaches the session to central reef and returns at once, and a
  follower in the background streams its transcript to the app's sessions panel as it works,
  with its loop's node if one runs. Every prompt, question and plan is still answered in the
  terminal; the app shows them as history and can't answer them.

  ```sh
  ! reef attach          # attach this session; typed again, it says it's attached already
  ! reef detach          # let go of it; the app shows it ended
  ```

  A `/clear` keeps it attached, followed into the new session. Exiting Claude Code ends it, and
  the app shows it ended within a second. `reef loop run` typed in a session attaches it too, as
  it did before; outside Claude Code it runs a headless loop. A `!` command runs through your
  shell's own startup files, so the `reef` first on that shell's `PATH` is the one that runs:
  an older one there knows none of these commands.
