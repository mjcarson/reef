# The feed loop

## Context

Today the user tells Claude which node to start, and the skill finds ready work by grepping
frontmatter. With the plan in reef, reef can keep a session fed. It hands Claude the next node by
the user's order and waits while Claude plans it and the user answers its questions and approves
the plan. Then Claude implements the node, marks it done, resolves any open comments, and takes
the next.

## The terminal loop

The loop runs in the user's own interactive Claude Code session, so questions and approvals stay
where they are today:

1. **next_task** (an MCP tool) claims the next node, records its start and marks it in progress,
   and returns its why, what, acceptance, docs, needs and open comment threads, with the steps
   that finish it. A done node whose comments want an answer comes first, taken again for a
   round of them ([C43](code-and-comments.md#comments-in-the-loop)).
2. **The session is in plan mode** as next_task hands the node out, since reef's hooks put it
   there, whatever Claude would choose ([C134](../milestones/m8.md)), and Claude plans the node.
3. **The user answers Claude's questions** (AskUserQuestion) and **approves the plan**
   (ExitPlanMode), in the terminal.
4. **Claude implements the node**, sets its status and criteria, and commits. A hook captures
   the node's changes as soon as it is marked done, before anything can squash them
   ([C56](../milestones/m7.md)).
5. **The Stop hook** (`reef hook stop`) clears the context and starts the next node once the
   node is done ([C61](../milestones/m8.md)). While Claude waits on the user, the hook lets it
   stop. After a paused node's end, `! reef start` moves on the same way
   ([C71](../milestones/m8.md)). With nothing queued, it waits for a node to be queued, typing nothing
   ([C135](../milestones/m8.md)). Each session is named for the node its loop holds for it
   ([C137](../milestones/m8.md)).

### Design choices

- **The terminal first.** Answering questions and approving plans in the app comes later, and
  is optional ([M9](../milestones/m9.md)).
- **Each node starts with a cleared context.** The context is cleared after each node, or after
  a group of parallel nodes in worktrees ([C60](../milestones/m8.md)), so a node never carries
  the last one's.
- **reef never owns a session.** It doesn't wrap Claude's terminal or hold its input. It types
  only into the pane a session already runs in, and only from a hook of that session or its
  group, or from a `! reef start` or `! reef take` typed in it. The one session it starts is a
  group's member, in a pane of its own beside the loop's, for a loop the user started wider than
  one node ([C60](../milestones/m8.md)).
- **Cleared by typing into the pane.** No hook output, tool or command clears an interactive
  session. Once a node is done and another is next, the Stop hook lets Claude stop and starts an
  injector in the background, `reef hook clear` ([C61](../milestones/m8.md)). The injector waits
  until the session is idle, then types `/clear` and the kickoff into the session's own zellij
  or tmux pane, found from the hook's `ZELLIJ_SESSION_NAME` and `ZELLIJ_PANE_ID`, or `TMUX`'s
  socket and `TMUX_PANE`.
  - **Idle as `claude agents --json` says,** for the interactive session of the Claude Code
    process `CLAUDE_PID` names. That process keeps its pid across a clear, and lists the clear's
    new session within 0.25 s, so the injector waits on the new session before the kickoff.
  - **It types only while the loop is between nodes:** running, holding the node whose end it
    acted on, its Claude Code process running the session it waits on. Otherwise it quits.
  - **It holds the next node first** ([C137](../milestones/m8.md)). Every node's end hands the injector
    the waiting order below, whose first look, once the session is idle, holds a queued node or
    a round next before `/clear`. So the kickoff's prompt names the session for the node
    next_task hands out. A wider loop's round or group is left to next_task, as the waiter
    leaves them.
  - **In its own process group,** with nothing piped back to Claude Code, and what it did
    appended to `$XDG_STATE_HOME/reef/clear.log`.
  - **A start between nodes hands off as Stop does** ([C71](../milestones/m8.md)). Stop acts on a node's
    end once, so after a paused loop's node, or once the injector stepped aside, `! reef
    start` starts the same injector in zellij or tmux, handed the session and process from
    `CLAUDE_CODE_SESSION_ID` and `CLAUDE_PID`. Elsewhere it says `/clear`, then `next`. A start
    naming a pane with `--pane` types nothing, since that pane's session isn't known.
  - **It waits out the start's own turn.** Claude Code answers a `!` command with a turn of its
    own, busy from the command's Enter to the reply's end. The injector starts inside that turn,
    so it waits it out as it waits out the turn that ended a node.
  - **It tells its waits apart** ([C155](../milestones/m8.md)): a turn running, as the footer's `esc to
    interrupt` says; background work alone, the session busy with an empty box and a footer
    counting it, as `1 shell` or `1 shell, 1 monitor`; a draft; and a screen with no box. Each
    change of what it waits on goes to `clear.log`.
  - **Background work is waited on, never cleared over.** A background shell or monitor still
    running keeps `claude agents --json` reading the session busy, however idle its box looks,
    and its notification would start a turn in the cleared session. So the injector waits for it
    to end, with no time limit, looking every two seconds once it has waited half a minute, and
    Stop asks Claude to stop it first.
- **A draft is never typed over.** The injector reads the pane's input box with its colours,
  through zellij's `dump-screen --ansi` or tmux's `capture-pane -e`: the last `❯` line right
  under a rule, up to the rule that closes it. It waits while the box holds anything that isn't
  faint, since Claude Code draws its own placeholder and suggested prompt faint. A pane showing
  no box, such as a dialog's or a shell's, is never typed into.
  - **Enter only on its own line.** After typing, it reads the box back, and presses Enter only
    if the box holds what it typed, so a key the user pressed meanwhile never sends their line.
  - **It steps aside** once a turn starts that it didn't type, such as the user sending their
    draft, or after ten minutes on a turn, a draft or a screen with no box, saying which. The
    loop keeps why ([C155](../milestones/m8.md)), from where it stood when the injector was handed it, so
    `reef loop ls` and the sessions panel say it, until a start, a new session, a hold or a
    node's end acted on carries on from it. The user's own `/clear` and `next`, or `! reef
    start`, then start the next node.
- **Without a multiplexer, the user types `/clear` and `next`.** The Stop hook's message says
  which node is next. SessionStart(clear) holds a queued node or a round next for the session,
  as the waiter would, and names it to Claude, so one word after the clear starts it, and that
  word's prompt names the session for it ([C137](../milestones/m8.md)). A wider loop's round or group is
  named as next and left to next_task. A clear mid-node, a plan approval's, is told nothing, and
  keeps its node's name.
- **next_task starts the node,** before plan mode, since plan mode stops writes. It records the
  start in the session's checkout as `reef take --here` does, so the node's changes are captured
  as its own, and marks it in progress ([C40](../milestones/m8.md)). A call before the node is done hands
  out the same node, and a pane with no loop is refused, since starting a loop is the user's to
  do.
- **Plan mode for every node** ([C134](../milestones/m8.md)). Asking Claude to plan isn't enough: Sonnet
  at low effort skipped plan mode on trivial nodes ([C45](#what-c45-found),
  [C46](#what-c46-and-c47-found)). So reef's hooks put the session in plan mode, and hold the
  node's writes back until its plan goes up for approval. `reef claude install` writes both.
  A user who prefers auto mode ([C136](../milestones/m8.md)) has each node they take put in auto mode
  instead, with nothing held back ([A user's preferences](architecture.md#a-users-preferences)).
  - **The mode is set as next_task is called.** A PermissionRequest hook that allows a call may
    set the session's mode, the one hook output that can. So PreToolUse on next_task answers
    `ask` while the call would hand out a node with no plan put up yet, and outside plan mode.
    PermissionRequest then allows it with `setMode: plan`. next_task runs, and the next step
    begins in plan mode, its full reminder and all. This works in zellij, tmux and neither, and
    a `! reef start` or `! reef take` gets it through next_task too.
  - **The plan put up is marked on the loop.** PreToolUse on ExitPlanMode, in plan mode, marks
    the plan for the session's node: the loop's own node, or the member its pane joined. A
    rejected plan stays in plan mode, which holds writes back itself. An approval, with or
    without a clear, leaves plan mode, and the mark lets the work through, so an approval's clear
    is never put in plan mode again. Every hold empties the marks, a round's included, so each
    node and each round is planned afresh. A member let go of loses its mark.
  - **A node's writes wait for its plan.** Until the mark, outside plan mode, PreToolUse refuses
    Bash, Edit, Write, MultiEdit, NotebookEdit and reef's tools that write, for a node the loop
    handed out and hasn't ended. Its reason tells Claude to enter plan mode, plan the node and
    exit plan mode for approval. A node held but not handed out yet, as the waiter holds one,
    holds nothing back, nor do reads, next_task, or a loop between nodes.
  - **It fails open.** A mode Claude Code doesn't name, a service that doesn't answer, or one
    too old to keep marks, whose loops carry none, holds nothing back. Both hooks' commands end
    `|| true`, since Claude Code takes a PreToolUse or PermissionRequest that exits 2, as an
    older `reef` does on a subcommand it doesn't know, as a refusal.
- **The hook acts once per finished node.** It records the node whose end it acted on, and never
  acts on it again. `stop_hook_active` stays true across a whole chain, so it can't be the
  guard.
- **A node's end waits for its background work once** ([C155](../milestones/m8.md)). When the node is done
  and its end not acted on yet, and the session's transcript shows a background shell or monitor
  started and not ended, Stop blocks the turn's end, naming each task, and tells Claude to stop
  it with TaskStop or wait for it. A task ends by a notification with a status, a TaskStop of
  it, or a monitor's timeout, and a monitor's events end nothing. It blocks only then, since
  Claude Code shows a block as a problem, and once: `stop_hook_active` is true on the turn a
  block continues, so that turn's Stop acts on the end, whatever still runs.
- **One loop per pane** ([C39](../milestones/m8.md)). A clear gives the session a new id, so a loop
  follows its pane. Each session that starts in a pane takes its loop, a clear's included,
  through the SessionStart hook (`reef hook session-start`). Two loops never take the same
  node.
  - **The pane is the multiplexer's, else the Claude Code process.** A zellij pane is named by
    `ZELLIJ_SESSION_NAME` and `ZELLIJ_PANE_ID`, and a tmux pane by `TMUX`'s socket and
    `TMUX_PANE`. Without either, the pane is `CLAUDE_PID`, the Claude Code process, which a
    clear keeps. Claude Code 2.1.327 passes it to its Bash commands and to its SessionStart and
    Stop hooks, beside `CLAUDE_CODE_SESSION_ID`, the session's current id.
  - **The MCP server finds its pane the same way, else by its parent.** It inherits its pane's
    multiplexer variables, but Claude Code 2.1.330 hands an MCP server `CLAUDE_CODE_SESSION_ID`
    and not `CLAUDE_PID`. It starts the server itself, so the server's parent is the Claude Code
    process `CLAUDE_PID` names to Bash.
  - **Run in the session's own pane.** `reef start`, typed as `! reef start`, finds its pane
    and its session from Claude Code's variables, or `--pane` names one.
  - **A loop keeps** its project, the one plan it narrows to if any, its session, the node it
    holds, the node whose end it acted on, and the nodes of its group whose plans were put up
    for approval ([C134](../milestones/m8.md)). `reef loop pause` lets it finish its node, `reef
    start` sets it running again, moving on when it is between nodes, `reef stop` ends it and
    lets go of its node, and `reef loop ls` lists the project's.
  - **Kept by central reef**, all loops in one partition, so whether another loop holds a node
    is one read under one lock.
- **Sessions at once work in their own worktrees**, which reef makes, so two nodes' changes never
  mix on one branch ([X3](code-and-comments.md#nodes-worked-on-at-once-x3)). A loop works a
  group of nodes at once that way ([Groups of nodes at once](#groups-of-nodes-at-once)).
- **Pausing stops the loop after the current node**, never in the middle of one.
- **Comments before new work.** A round of a done node's comments is taken before any new node
  or group, held alone in the loop's own session, and planned like a node. Its fix is squashed
  into the node's commit unless a remote holds it
  ([Comments in the loop](code-and-comments.md#comments-in-the-loop)).
- **A plan's approval offers a clear.** `reef claude install` turns on
  `showClearContextOnPlanAccept`, so the approval dialog's first option drops the node's
  planning, 8k to 9k in X4's runs, and the node is implemented from the plan alone
  ([C42](../milestones/m8.md)). The user still picks it at each approval, and a setting they turned off
  stays off.
- **The plan carries the steps that finish the node** ([C44](../milestones/m8.md)). next_task hands every
  node out with them, its criteria, its status and a commit of everything it changed, and asks
  for the plan to end with them, as a round's plan carries its own. An approval's clear leaves
  the plan alone, and a seal takes only what is tracked, so a plan that never says to commit
  leaves the node sealed without its new files.
- **Five commands drive it** ([C135](../milestones/m8.md)), each typed in the session with a `!`:
  `reef start` starts the pane's loop, attaches the session to central reef and asks for its
  first node at once; `reef take <node>` works a node next, by its id or its full name; `reef
  stop` stops the loop, letting go of its node; `reef attach` and `reef detach` show the session
  in the app and stop showing it. `reef loop start`, `stop`, `take`, `attach` and `detach` are
  their older names, `attach` now `reef join`. `reef start <ID>`, which recorded a node's start,
  is `reef take <ID> --here`, which the skill runs where next_task can't.
  - **A new loop's first node is asked for at once.** A start of a loop holding no node hands
    the injector a waiting order with no `/clear`, since the session worked no node: it waits out
    the start's own turn, holds the queue's first ready node and types the kickoff. Elsewhere a
    start typed in the session holds that node for it and says `next`, so that prompt names the
    session for it ([C137](../milestones/m8.md)).
  - **A take** in a pane with no loop starts one holding the node alone, paused, so it stops
    once the node is done. A loop holding none, or between nodes, running or paused, holds it at
    once and asks for it, clearing first if it worked a node. A loop mid-node, or one whose last
    group's members are its to merge, has it queued at the top. Outside Claude Code, or with
    `--here`, it records the node's start in this checkout alone, since reef can't tell a user's
    `!` from Claude's own Bash, which would start a loop.
- **The queue alone** ([C135](../milestones/m8.md)). A loop takes only the user's queue's ready work, in
  its order, with rounds of a done node's comments before it, and never goes on to ready work no
  one queued. `reef next` still lists plan order after the queue.
- **Then it waits, typing nothing** ([C135](../milestones/m8.md)). A node's end, or a start holding no
  node, hands the injector a waiting order in zellij or tmux (`reef hook clear --wait`). A node
  queued ready already is held at its first look, and since C137 every node's end goes this way,
  so the next node is held before anything is typed. With nothing queued ready it waits. It runs
  outside Claude, in the injector's own process, so no turn starts, nothing in Claude polls and
  no token is spent until a node is queued.
  - **Every ten seconds** it asks central reef what next_task would take, only while the session
    is idle with nothing typed, and every half second until it first sees the session idle.
  - **It holds the node before it types**: a queued node, or a round of a done node's comments,
    for a loop one node wide, so a node another loop took first never starts a turn, and the
    kickoff names the session for it ([C137](../milestones/m8.md)). A round or a group for a wider loop is
    left to next_task, which starts those itself and asks for the last group's branches to be
    merged.
  - **It steps aside for the user** once the session is busy after it was seen idle, or its
    transcript holds a prompt or a reply made since then, which catches a turn between two looks.
    A record is told by its timestamp, since Claude Code writes a turn's last records only once
    its Stop hooks have run, and rewrites the file to keep its metadata at its end. A draft holds
    it, as it holds the injector. After it steps aside, `! reef start` waits again.
  - **It ends** once the loop is paused, stopped or holds another node, the session is cleared,
    a session it saw attached is detached, Claude Code exits, or a newer waiter for the same
    Claude Code process takes over its lock, `$XDG_STATE_HOME/reef/wait/<CLAUDE_PID>`. It has no
    time limit, and never outlives its Claude Code process.
  - **Without a multiplexer**, the node's end says to queue one, then say `next`.
- **Each session named for its node** ([C137](../milestones/m8.md)). The box's top rule, the `/resume`
  picker and the terminal's title say which node a session works.
  - **Through hooks alone.** Claude Code 2.1.332 takes a session's name from a UserPromptSubmit
    hook's `sessionTitle`, and from a SessionStart hook's only for a session started, resumed or
    forked, never one a clear started, a plan approval's included. No other hook names it, and a
    plan approval's prompt runs no UserPromptSubmit, so nothing can name a session after
    next_task returns until the user types. `/rename` runs even mid-turn, but keys typed as a
    plan's or a question's dialog opens would answer it, so reef types none. A name outlives a
    clear.
  - **The node its loop holds for it**, the loop's own or the member its pane joined, named at
    every session start and every prompt, so a name given with `/rename` lasts until the next
    prompt. Two loops never hold one node, so the name is never another loop's.
  - **Held before it is asked for.** The injector and the waiter hold a queued node, or a round
    of a done node's comments, before they type, a clear between nodes holds one itself, and a
    start with no multiplexer holds its first, so the prompt that asks for it names it. A round
    held is told by its node's status, done, and the hold of a node whose end the loop acted on
    leaves the round's end to act on. A wider loop's round, or its own first node, is taken by
    next_task itself, which merges the last group's members first and opens the next group's
    panes, so it is named at the next prompt the user types. A member is named as its session
    starts.
  - **Its title as its plan has it**, with `(comments)` after a round's, and the plan's name
    before it for a loop that takes from several plans, as `central: C137 …`.
  - **A pane working no node is named nothing**, and a loop between nodes leaves its name as it
    is, so a session worked outside a loop keeps its own.
  - **It fails open.** `reef claude install` writes the UserPromptSubmit hook ending `|| true`,
    since Claude Code takes its exiting 2, as an older `reef`'s does, as a refusal of every
    prompt, and a service that doesn't answer names nothing.

### What X4 found

Tried in `spikes/x4-loop`: a stub reef MCP server, built with rmcp 3.11, and stub hooks fed
eight nodes in three sessions of Claude Code 2.1.329, running Opus 5.5 in auto mode. One session
ran inside zellij and two in plain tmux. A stand-in user answered and approved through tmux.

- **Claude takes the loop's steps unprompted.** In all eight nodes it called next_task, then
  EnterPlanMode, asked with AskUserQuestion, and called ExitPlanMode. Answers and approvals
  worked in the terminal, in zellij and in tmux.
- **Plan mode lets read-only MCP tools through, and not writes.**
  - Tools marked `readOnlyHint` ran without a prompt, every time.
  - A write tool asked for permission even though the allow list names it, or Claude held it
    back on its own.
  - Refusing the prompt interrupts the turn, and no Stop hook runs, so the loop waits on the
    user.
  - After approval, in auto mode, writes ran without a prompt.
- **`stop_hook_active` stays true across a whole chain.** After a block, tool calls, an answer
  and a plan approval, it was still true at the next node's end. Only a typed prompt or a clear
  resets it. A hook that lets Claude stop whenever the flag is true would end the loop after two
  nodes.
- **A block reads as an error.** The terminal shows *Stop hook reported a problem* with the
  reason. A `systemMessage` on a stop that is let through shows as *Stop says: …*.
- **Typing into the pane clears the context.**
  - zellij: `zellij --session S action write-chars --pane-id P`, then `write 13`. tmux:
    `tmux send-keys -t P`.
  - `claude agents --json` reported the session idle 0.1 s after the Stop, and `/clear` went in
    0.5 s after it.
  - The next node started at 44.1k to 44.2k, a fresh session's context, against 49.1k to 57.2k
    without the clear.
- **`initialUserMessage` doesn't start a turn after an interactive `/clear`.**
  - SessionStart(clear)'s `additionalContext` reaches Claude: a bare "next" started the next
    node.
  - Its `initialUserMessage` started nothing within 8 s, so the injector types the kickoff
    itself. With that wait, a Stop takes 13 s to 15 s to reach the next node's next_task.
- **A clear gives the session a new id.**
  - SessionEnd (`reason: clear`) is followed at once by SessionStart (`source: clear`), with a
    new `session_id` and transcript.
  - A plan approval's clear does the same.
- **Plan approval's clear clears the planning, not the last node.**
  - With `showClearContextOnPlanAccept`, the dialog's first option is *Yes, clear context and
    use auto mode*.
  - After it, the node is implemented with only the plan and SessionStart's
    `additionalContext`. It ended 8k to 9k lower than the same node without the clear.
  - The next node's planning still carries the last node.
- **Setting a repo up:**
  - The trust dialog lists the local allow rules and the hooks, and defaults to *No, exit*.
  - `enabledMcpjsonServers` in `.claude/settings.local.json` skipped the MCP server's prompt.
- **A node adds 7.5k to 21.7k of context**, with a median of 12.8k. A fresh session starts at
  44.0k.
- **Everything a Claude session starts inherits its pane's variables,** this session's hooks
  included. An injector started with another session's environment types into that session.
  The spike's test sessions scrub their environment for this reason.

### What C61 found

Tried with Claude Code 2.1.330, running Sonnet 5.5, on a scratch reef-serve. One loop ran in
zellij, one in plain tmux and one with neither, each on a private tmux server with a scrubbed
environment. A stand-in user approved through tmux.

- **Typing into the pane clears between nodes, in both.** In zellij and in tmux, a node's end
  cleared the session and started the next node's next_task with nothing typed. The new
  session's first turn ran at 44.4k, a fresh session's context. It began with SessionStart's
  context naming the node, then `/clear`, then the kickoff.
- **Claude Code draws its own text in the box faint** (SGR 2): the placeholder (`Try "…"`), and
  the suggested prompt that appears a second or two after a turn ends. A plain read of the
  screen takes either for a draft.
- **A named session's top rule holds its name,** as `──── write-a-txt-file ─`, so a rule is
  dashes end to end around any label.
- **A draft held the injector until it was gone.** A draft typed while a node ran was still in
  the box, untouched, after the node's end. Erased, the injector cleared and kicked off within
  3 s. Sent instead, the injector stepped aside.
- **Without a multiplexer, `/clear` and `next` started the next node** through SessionStart's
  context.

### What C71 found

Tried with Claude Code 2.1.330, running Sonnet 5.5 at low effort, on a scratch reef-serve. One
loop ran in zellij, one in plain tmux and one with neither, each on a private tmux server with a
scrubbed environment.

- **A `!` command is one busy turn.** `claude agents --json`, polled every 0.12 s, showed the
  session busy from the command's Enter until Claude had answered its output, with no idle look
  between. `! sleep 2` was busy for 2.9 s and `! true` for 0.8 s.
- **A start between nodes cleared and moved on, in both.** In zellij and in tmux, `! reef loop
  start` after a paused node's end had Claude answer the start in a line, then cleared the
  session and took the next node with nothing more typed. Each new session's first turn ran at
  44.4k, a fresh session's, against 51.6k to 52.5k at the old session's end.
- **So did one after the injector stepped aside.** A draft left in the box held Stop's
  injector, and sending it made the injector step aside. `! reef loop start` then cleared and
  moved on the same way.
- **Without a multiplexer, the start said `/clear`, then `next`,** and those two started the
  next node at 44.4k.

### What C44 found

Tried twice with Claude Code 2.1.330, running Sonnet 5.5 at low effort, on a scratch reef-serve.
Each time one loop ran in zellij, on a private tmux server with a scrubbed environment, in a repo
`reef claude install` set up. A stand-in script answered each question and approved each plan
with its first option, *Yes, clear context and use auto mode*. Nodes A, B and C were queued C, A,
B, and A and B each left a choice to the user. The stand-in commented on C while C's plan was up.
While A's question was up, it started a review of A, paused the loop from outside and submitted
the review. The second run came after next_task handed each node out with its finishing steps.

- **The queue's order, each node from a cleared context.** Both runs took C, C's round, A, A's
  round and B, in one pane. Each session a clear between nodes started took its node at 44.5k,
  a fresh session's context. Each approval's clear started its implementing session at 33.3k to
  33.7k.
- **Questions and approvals in the terminal.** Planning A and B asked which greeting and which
  colour with AskUserQuestion, and every plan was approved from its dialog.
- **A comment left mid-node came back before the next node.** C's Stop named its open comments
  next. The cleared session took C again as a round, and its commit's `Reef-Resolves` trailer
  resolved the thread at post-commit. In the second run, the fix was a fixup squashed into C's
  commit.
- **A review stayed hidden until it was submitted.** While it was pending, `reef comment ls`
  listed no thread. Submitted mid-node, it came back as A's round once A was done. In the first
  run the round committed A's file with the trailer. In the second, Claude found nothing to
  change and resolved the thread with a reply, keeping no empty revision.
- **Pausing stopped the loop after the current node.** Paused while A was planned, A's end said
  the loop was paused. For 40 s nothing was typed, no session started, and the loop stayed
  between nodes. `! reef loop start` then cleared the session and took A's round.
- **The approval's clear dropped the commit.**
  - In the first run, C's and A's plans ended at marking the node done. Their implementing
    sessions held only the plan, and never committed.
  - Each was sealed with no files, since a seal takes only what is tracked. The round's restart
    then took the untracked file into its start, so `gamma.txt`'s first line was in none of C's
    revisions.
  - B's plan named a commit, and B's revision held its file. Each round's plan carried the steps
    next_task printed for it, commit and all, and committed.
- **So every node is handed out with the steps that finish it,** and a restart takes untracked
  files as a seal does ([Capturing a node's changes](code-and-comments.md#capturing-a-nodes-changes)).
  In the second run every plan ended with the commit, every node was committed in its first
  pass, and each node's revisions held only its own file.

### What C135 found

Tried with Claude Code 2.1.332, running Sonnet 5.5 at low effort, against the service's
in-memory twin. Each loop ran on a private tmux server with a scrubbed environment: one in plain
tmux, one in zellij inside tmux, one with neither, and two left waiting an hour. A stand-in
script approved each plan with its clear, and made the user's moves.

- **`! reef start` alone set reef working.** With two nodes queued, the start attached the
  session, the waiter held the first node and typed the kickoff once Claude had answered the
  start, and Stop's injector cleared and took the second, with nothing typed. Without a
  multiplexer the start said `next`, and each end said to queue one, then say `next`.
- **A node queued while it waited was taken in about five seconds,** 5.1 s in tmux and in zellij,
  and N4 held 4.0 s after the draft above it was erased.
- **The wait spent nothing.** Two loops each waited an hour on an empty queue, one on this
  build and one on its first, before the transcript fix. Each session's transcript held the
  same 3 prompts and replies, and the same context (33,164 and 33,171 tokens), at the hour's
  end as at its start, with one waiter process throughout. A node queued then was held 4.1 s
  and 5.1 s later.
- **It never got in the user's way.** A draft left in the box held it for 30 s, untouched. A
  prompt of the user's made it step aside, and a node queued then waited for `! reef start`. A
  pause, a detach and a stop from outside each ended it within its ten-second look, and `/exit`
  within 4 s, with no injector left.
- **`! reef take` worked a node next.** By its full name while the loop waited, it held the node
  and cleared first. By its id in a pane with no loop, it worked that node alone and left the
  loop paused.
- **A transcript isn't append-only.** The first waiters stepped aside ten seconds in with no
  turn of the user's. Claude Code rewrites the file to keep its metadata at its end, so a tail
  read by offset misread it, and it writes a turn's last records only once its Stop hooks have
  run, after the session reads as idle. A turn is told by its records' timestamps instead.

### What C134 found

Tried with Claude Code 2.1.332, running Sonnet 5.5 at low effort, against the service's in-memory
twin. Each loop ran on a private tmux server with a scrubbed environment, in a scratch repo
`reef claude install` set up: one in plain tmux, one in zellij inside tmux, and one with neither.
A stand-in script typed `! reef start`, approved each plan with *Yes, clear context and use auto
mode*, and, with neither, typed `/clear` and `next` when told. Each loop worked two trivial nodes,
each writing a one-line file.

- **A hook can set the mode.** A first probe, two shell hooks on a stub MCP tool allowed by an
  allow rule, showed it in auto mode and in default mode. PreToolUse's `ask` reached the
  PermissionRequest hook, which allowed the call with no dialog. The tool's result was followed
  by plan mode's full reminder, and Claude wrote its plan and called ExitPlanMode.
- **Every node was planned in plan mode, in all three.** In tmux, in zellij and with neither,
  each next_task was asked for, allowed by PermissionRequest, and followed by plan mode's full
  reminder, with nothing typed after `! reef start` in tmux and zellij. Claude never called
  EnterPlanMode itself. The status line read plan mode 2.8 s to 3.6 s after `! reef start`'s
  Enter, the start's own turn and the waiter's kickoff included, and within 1 s of the user's
  `next` with neither. Each node's plan came up for approval 6 s to 9 s after that.
- **An approval's clear went straight to the work.** Each implementing session wrote, accepted,
  marked its node done and committed, with nothing refused, and the next node's next_task, after
  the injector's clear, was put in plan mode again. A last `next` with nothing queued left the
  session in auto mode.
- **The gate holds when the mode isn't set.** In a repo with no PermissionRequest hook, told to
  write the node's file without planning, Claude's Write was refused with the gate's reason. It
  then entered plan mode itself, planned, and wrote the file once the plan was approved.
- **An older `reef` exits 2 on a hook it doesn't know,** which Claude Code takes from
  PreToolUse as a refusal of every tool the hook matches, so the two new hooks' commands end
  `|| true`.

### What C137 found

Tried with Claude Code 2.1.332, running Sonnet 5.5 at low effort, against the service's in-memory
twin. Each loop ran on a private tmux server with a scrubbed environment, in a scratch repo `reef
claude install` set up, with N1 and N2 queued, N2's title 99 characters long. Loops ran in plain
tmux, in zellij inside tmux, with neither, and two wide in tmux. A stand-in script approved each
plan with its first option, typed `/clear` and `next` when told, and commented on N1 while N2
was worked, for a round.

- **A queued node was named at its kickoff, in tmux and zellij.** `! reef start` named the
  session `N1 Write n1.txt` 3 s after its Enter, while N1 was still to do, and N1's end named it
  for N2 before N2 was taken, with nothing typed. The box's top rule and the terminal's title,
  `✳ N1 Write n1.txt` (in zellij `z1 | ✳ N1 Write n1.txt`), both followed. The 99-character title
  showed whole in a 220-column rule and in `/resume`.
- **Without a multiplexer, `next` named it.** The start said `` `b1/docs/N1` is first, held for
  this session: say `next` to take it ``, and `next` named the session. After `/clear, then say
  next`, the user's `/clear` held N2 but left N1's name: Claude Code 2.1.332 drops a SessionStart
  hook's `sessionTitle` for a session a clear started, keeping it only for one started, resumed or
  forked. `next`'s UserPromptSubmit named it N2 before next_task took it.
- **A round kept the last node's name until rounds were held.** In the first run the round of
  N1, taken by next_task itself, kept N2's name through its planning and its work. Its plan
  approval's clear printed `N1 Write n1.txt (comments)`, which Claude Code dropped as a clear's,
  and the approval's "Implement the following plan" ran no UserPromptSubmit. Once the waiter and
  a clear between nodes held rounds too, the round was named `N1 Write n1.txt (comments)` at its
  kickoff in tmux, while N1 was still done, and at the user's `next` with neither.
- **A member was named as its session started.** In a loop two wide, N2's pane was named for N2
  3 s after it opened. The lead's own node, taken by next_task with the group, got no name from
  reef, and Claude Code titled it `write-n1-txt-file` itself after the approval. The lead's
  next_task also showed a permission dialog, with no PermissionRequest decision after PreToolUse's
  ask ([C154](../milestones/m8.md)).
- **A session outside a loop kept its own name.** `/rename my own name` held across a prompt and
  a `/clear`, and the loop's kickoff replaced it with N1's. `/resume` listed each session by its
  name: `my own name`, then N1's and N2's.
- **A name outlives a clear.** Each cleared session's transcript began with the last one's
  `custom-title`, so between nodes a session shows its last node until the next is named.
  Claude Code's own titles never replaced one reef gave.

### What C155 found

Tried with Claude Code 2.1.332. A probe first ran Haiku 5.5 on a private tmux server with a
scrubbed environment, in tmux and in zellij inside tmux, each with a Stop hook that copied the
transcript as Stop saw it. Then three loops ran Sonnet 5.5 at low effort against the service's
in-memory twin, in scratch repos `reef claude install` set up, each with N1 and N2 queued and
N1 asking for a background `sleep` started beside its file. A stand-in script approved each plan
with its first option.

- **Background work keeps a session busy, and the footer says so.** With a background `sleep`
  and a monitor running after the turn ended, `claude agents --json` read the session `busy`,
  its box empty and its footer `⏵⏵ auto mode on · 1 shell, 1 monitor · ← 1 agent · ↓ to
  manage`, with no `esc to interrupt`, in tmux and zellij alike. A turn's footer says `esc to
  interrupt`, an idle one neither.
- **A monitor's events each start a turn.** A monitor printing every 7 s had the footer read `1
  monitor · esc to interrupt` for a second or two each time, and its transcript a
  `<task-notification>` with no `<status>` as a prompt. A shell's end is a notification with
  `<status>completed</status>`, and starts a turn too.
- **A TaskStop leaves no notification.** Stopping the shell, and later the monitor, left nothing
  queued after it, and the session idle once its turn ended.
- **Stop reads a turn's tool calls.** Each copy Stop's hook took held the turn's background
  starts, its TaskStops and their results. Only the turn's last reply was missing, written after
  the hooks ran.
- **A node's end held open, then moved on, in tmux and zellij.** Told to leave the sleep for
  reef's Stop hook to deal with, Sonnet ended N1's turn with it running. Stop blocked, naming
  the shell `b5l0ztecm` (Start long background check), and Claude Code put the reason to Claude
  as Stop hook feedback. Claude stopped it with TaskStop, and the next Stop handed off. N2's
  kickoff came 1.2 s later, 5.1 s after the block in tmux and 5.4 s in zellij, against the ten
  minutes C141's loop waited.
- **Background work left running was waited on, not cleared over.** Told never to stop the
  sleep, Claude answered the block by leaving it running and ending the turn. That Stop handed
  off at once, as a turn a block continues. The waiter logged `waiting on background work (1
  shell)` for the 30 s the sleep had left. Its notification's turn ended, and N2's kickoff came 2 s
  later.

## Groups of nodes at once

Ready nodes never need each other, so a loop can work several side by side. Each still needs an
interactive session of its own, since a subagent can't plan or ask.

### Design choices

- **As wide as the user starts it.** `! reef start --width N` has a loop take up to N queued
  ready nodes at once, in the queue's order, held as one under the loops' lock so no other loop
  takes any of them. A width of one is the loop as it was.
- **The loop's session works the first.** It works it in its own checkout, as a loop one wide
  does. Each other node of the group is a *member*, worked by a session of its own.
- **Each member in its own worktree:** `.claude/worktrees/<id>` on `reef/<id>`.
  - It is made from the loop's checkout's HEAD, based on the loop's branch, with the node started
    there.
  - reef's WorktreeCreate hook makes it in place of Claude Code's own, so `claude -w <id>` gets it
    in one step. A name that is no node gets a plain worktree on `worktree-<name>`, as Claude Code
    would make it.
  - `/.claude/worktrees/` goes in the repo's `info/exclude`, so the loop's own checkout never
    takes a member's worktree in as an embedded repo.
  - WorktreeRemove takes a last draft, then removes the worktree, never forced, keeping its
    branch.
- **A member's session comes three ways.**
  - In zellij or tmux, next_task opens a pane for each member as it takes the group, with
    zellij's `new-pane` or tmux's `split-window`. The pane runs `claude -w <id>`, with the
    member's kickoff as its first prompt and every `CLAUDE*` variable unset. `--no-open` leaves
    the members to the other two ways.
  - The user runs `claude -w <id>` from the loop's checkout.
  - `! reef join [NODE]` in a Claude session already open makes the member's worktree,
    starts its node there, and tells Claude to enter the worktree with EnterWorktree.
- **A pane joins its member.**
  - WorktreeCreate and `attach` join the session's pane to its member, and the loop's row keeps
    which pane works which member.
  - So next_task there hands out that node, and SessionStart names it.
  - A pane works one member at a time, and a pane running a loop of its own works none.
- **The group ends once, when all of it is done.**
  - Each node's Stop seals its own worktree's node as before, and says what the group still
    waits on. A member's session can be closed then.
  - The Stop that finds the whole group done acts on its end, recorded as the loop's own
    node's.
  - That Stop clears the loop's pane with the session and Claude Code process the loop keeps,
    whichever pane it ran in.
- **Merged before the next group.**
  - next_task takes no new group while a member's branch isn't in the loop's checkout's HEAD.
    It names the `git merge` to run for each, and Claude runs them.
  - A branch gone, as a squash and a delete leave it, counts as merged.
  - git's post-commit drafts nothing for a merge commit, so a merge concluded by `git commit`
    never shows up as the loop's done node's next revision.
- **A member can be let go of** (C72). A member that never gets a session, or is blocked,
  keeps its group waiting, and only a stop of the whole loop let go of it before.
  - `reef loop release <NODE>`, from any terminal, finds the loop holding the member by its id or
    its full name. It
    has that loop let go of it under the loops' lock (`LoopEdit::Release`), which keeps the rest
    of the group, and the loops' history keeps the release.
  - The group waits on it no more, and no loop holds it, so any loop may take it again, the one
    that let go of it included. Its branch is never asked to be merged before the next group.
  - It keeps its status, its start, its worktree and its branch. So a loop that takes it again
    as a member works it in that worktree again, and a blocked one waits until it is unblocked.
  - A loop's own node is no member: its own session works it, and `reef stop` lets go of it.
    A member done already is refused too, since its group waits on it no more and its branch is
    merged before the next group.
  - Where the rest of the group is done, no Stop is left to find it so. The release acts on the
    group's end itself, as the last Stop would: it records the end as the loop's own node's, and
    clears the loop's pane with the session and Claude Code process the loop keeps.

### What C60 found

Tried with Claude Code 2.1.330, running Sonnet 5.5 at low effort, on a scratch reef-serve. A loop
two wide ran in plain tmux on three tiny nodes, and another in zellij on four. Each ran on a
private tmux server with a scrubbed environment, and a stand-in script approved each plan.

- **Two nodes were worked at once, in their own worktrees, in both multiplexers.**
  - next_task took A for the loop and opened B's pane straight away, with tmux's `split-window`
    or zellij's `new-pane`.
  - B's `claude -w B` ran reef's WorktreeCreate, which made `.claude/worktrees/B` on `reef/B` and
    joined the pane. Its kickoff took B without a word from the user.
  - In tmux, both plans were approved 2 s apart, and both nodes were done 12 s after the take.
- **The group ended once, and only then was the loop's pane cleared.**
  - In zellij, A was done first. Its Stop cleared nothing, and B's Stop, the last, ended the
    group and cleared the loop's pane.
  - In the second group, C's Stop said the group waited on D. D's Stop said it was the last and
    that nothing else was ready.
- **The next group waited on the merge.**
  - The cleared session's next_task named `git merge reef/B`. Claude ran it, and the next call
    took C, 4 s after the clear.
  - In zellij the merge was a merge commit.
- **Each node's changes were its own.** Every node's sealed revision held only its own file,
  B's and D's taken in their worktrees.
- **`! reef loop attach` worked in an open session.**
  - Claude entered D's worktree with EnterWorktree, unprompted, then took D with next_task.
  - Its commit, its post-commit draft and its Stop's seal all ran in the worktree.
  - Claude Code then kept the session's transcript under the worktree's path.
- **A member's session asked nothing.** A `claude -w` session showed no trust dialog for a repo
  trusted already. The committed `.claude/settings.json`'s allow rules and
  `enabledMcpjsonServers` ran its tools with no prompt.
- **A session may leave a node uncommitted.**
  - In tmux, the loop's session, told only by the skill to commit, marked A and C done and left
    their files untracked. C's seal held no files, as a seal leaves untracked files out.
  - B's session committed.
  - In zellij, whose repo's CLAUDE.md said to commit, every node was committed.
- **A `claude -w` with no multiplexer wasn't tried.** If WorktreeCreate finds no pane there,
  next_task joins the session by its worktree.

## The MCP tools

Plan mode blocks Bash, so while Claude plans it can't run the CLI.

### Design choices

- **`reef mcp` serves the same operations as the CLI** over stdio: get, put, status, accept,
  check and next, and later next_task, the queue and comments. rmcp's `#[tool_router]` serves
  them, as in X4's stub. Each tool runs its command's own function, so its text is what the
  command prints, and the working directory Claude Code starts it in picks the project.
- **Read-only tools are marked `readOnlyHint`**, so plan mode runs them without a prompt. Plan
  mode asks for every other tool, or Claude holds it back, even when the allow list names it
  ([X4](#what-x4-found)). So every tool Claude needs while planning only reads, and next_task,
  which claims, is called before plan mode.
- **Puts take a node's YAML**, the same keys as frontmatter, and a breaking put returns check's
  messages.
- **A failed write is a tool error, not a protocol error.** A stale or refused write, or a
  service that isn't running, comes back as the tool's result marked `isError`, carrying the
  message. Claude Code shows a protocol error opaquely, so Claude couldn't read what to fix.
- **No removal tool.** Nothing in the loop removes a node, and `reef node rm` stays on the
  terminal, where the user runs it.

## The user's order

### Design choices

- **Readiness stays derived.** A node is ready when everything it and its groups need is done.
  The user's order never makes a waiting node ready.
- **The queue decides among ready nodes.** next takes the first ready entry in the queue. A
  queued group stands for its members, in plan order. The app queues a group as its members
  instead, each not done an entry of its own ([C131](../milestones/m15.md)), Queue last leaving those
  queued already where they are ([C217](../milestones/m15.md)); `reef queue add` of a group still queues
  the group.
- **A waiting entry says why.** An entry queued ahead of its needs is skipped, and both
  `reef queue ls` and next_task name the needs it waits on. Queuing a node from the app whose
  needs aren't done or queued ahead of it offers to queue them ahead of it, in plan order
  ([C132](../milestones/m15.md)).
- **When the queue runs out**, next falls back to ready work in plan order, but a loop stops
  there and waits for a node to be queued ([C135](../milestones/m8.md)).
- **Done and missing entries stay until taken off.** next passes over an entry that is done or
  started without a word, and lists one that is blocked, or whose node or plan is gone, with the
  waiting ones it skipped ([C22](../milestones/m5.md)).
- **The report says when the queue ordered it.** next's report reads as it always has until the
  queue puts something first or passes something over, and names nodes in full only across
  several plans.
- **Per project, spanning its plans**, with `--plan` to narrow a loop to one. Narrowed, next
  leaves the queue's entries of other plans out, and prints one plan's report as before.
- **The terminal first, then the app.** `reef queue` sets the order ([C24](../milestones/m5.md)),
  and the app's queue panel follows ([C25](../milestones/m5.md)).

## The skill

### Design choices

- **The same rules, through reef.** Draw new work as a node before starting it; mark it done and
  its criteria met in the change that finishes it; record benchmark figures; run check after each
  edit. The central skill does all of this through reef's MCP tools and CLI, not by editing
  files.
- **The mdbook skill stays** for the static mode, under the same name and in the same place,
  `.claude/skills/reef` at the repo's root, so a repo holds one or the other. `reef skill`
  writes the central one over it ([C38](../milestones/m8.md)), and `mdbook-reef skill` the
  static one back.
- **Tools first, the CLI where there are none.** While planning, the read-only tools read the
  plan. The writes wait for the plan's approval. A session without reef's MCP server does the
  same through the CLI, which alone also puts a node's body and a page, and records a start.
- **Shipped in the binary.** The skill's text is built into `reef`, so the skill a repo gets
  names the tools and commands of the reef that wrote it. A test fails when the MCP server has
  a tool the skill doesn't name, or when the skill names a tool, a command or a flag reef doesn't
  have. A new tool such as next_task is written into the skill in the change that adds it.
- **One command sets up a repo** ([C42](../milestones/m8.md)). `reef claude install [DIR]` writes all of
  it, and needs no config or service, as `reef skill` doesn't.
  - **Committed, so every worktree checks them out:** `.mcp.json` runs `reef mcp` as the server
    `reef`. `.claude/settings.json` runs `reef hook …` on SessionStart, Stop, SessionEnd,
    PostToolUse after `mcp__reef__status`, WorktreeCreate and WorktreeRemove. A group's member is
    checked out from HEAD, so these, and the skill, reach its session once committed.
  - **Local, since trust is the user's:** `.claude/settings.local.json` holds
    `enabledMcpjsonServers`, the `mcp__reef` allow rule and `showClearContextOnPlanAccept`, and
    `/.claude/settings.local.json` goes in `info/exclude`. WorktreeCreate copies the file into
    each worktree it makes, where git ignores it there, since a copy git didn't ignore would be
    captured as the node's change.
  - **git's hooks where git runs them:** post-commit and post-rewrite, in the directory
    `git rev-parse --git-path hooks` names, `core.hooksPath`'s if set, else the common dir's. Each
    is a marked block running `reef hook …` with its standard input closed and `|| true`. A shell
    script there already keeps its lines, the block going just after its shebang so an `exec`
    can't skip it. Anything else is left as it is, and the line to add is printed.
  - **Running it again changes nothing.** reef's entries are found however their command names
    reef or its config, so one edited by hand stays. Every file is read and merged before any is
    written, and only a file that changes is written. serde_json keeps no key order, so a merged
    file's keys come out sorted.

### What C42 found

Tried with Claude Code 2.1.330, running Sonnet 5.5 at low effort, on a scratch reef-serve. A
scratch repo, its committed `.claude/settings.json` already setting the model, was set up by
`reef claude install` alone. Then a loop two wide ran on two tiny nodes in plain tmux, on a
private tmux server with a scrubbed environment.

- **Trusting the folder was the only prompt before each node.**
  - The trust dialog listed the `mcp__reef` rule from the local settings, the hooks in
    `.claude/settings.json`, and `.mcp.json`.
  - No MCP server's approval followed. The loop's session ran in manual mode, so the allow rule
    alone let next_task through, which writes.
  - The member's `claude -w B` session, in the account's default auto mode, asked nothing either.
    A's plan was up for approval 7 s after `next`, and B's 8 s after its pane opened.
- **The member's worktree had the local settings.** WorktreeCreate copied
  `.claude/settings.local.json` into `.claude/worktrees/B`, which stayed clean, and B's sealed
  revision held only its own file.
- **Approval's clear worked in the loop.** The dialog's first option was *Yes, clear context and
  use auto mode*. Both sessions implemented their node from the plan alone under a new session
  id, committed, and marked it done, and the loop followed its session.
- **The repo's own settings stayed.** The model and effort keys sat beside reef's hooks, and a
  second run changed nothing.
- **Claude Code puts `**/.claude/settings.local.json` in the user's own git ignore file**, so on
  most machines the local settings are ignored before install excludes them.
- **A member's Stop after its group ended shows nothing.** A's Stop, the loop's own, found B done
  already and ended the group. B's Stop then sealed B, but, with no loop end to act on, it
  printed its seal line as plain text, which Claude Code keeps out of the terminal.

## Later, the loop in the app

Optional, once the terminal loop works. A runner the user starts on their own machine runs the
session headless there, and central reef relays its transcript, its questions and its plans to
the app, and the app's answers back ([M9](../milestones/m9.md)).

### Design choices

- **The server never runs Claude.** A server that spawned sessions would run code for anyone who
  reached it. The user starts a runner, `reef loop run`, in their repo's checkout. It attaches
  to central reef and spawns Claude itself, client side, and central reef only relays.
- **`claude -p` over stream-json, driven from Rust** ([X5](#what-x5-found)). The runner spawns
  `claude -p --input-format stream-json --output-format stream-json --verbose
  --permission-prompt-tool stdio`.
  - Every prompt the session would show a user arrives as a `control_request`, and waits for the
    runner's `control_response`.
  - The Agent SDKs drive this same protocol over the same CLI, so a sidecar would add a runtime
    and change nothing.
- **A runner is a pane of its own,** `reef:<id>`, which the runner names to each session in
  `REEF_PANE`, the first thing a pane is found from. The session's MCP server and hooks find the
  runner's loop by it, as a terminal session's find its multiplexer's pane. The runner scrubs
  `ZELLIJ_*`, `TMUX*` and `CLAUDE_*` from what it hands Claude.
- **A fresh process a node, rather than a clear.** Once the Stop hook has acted on a node's end,
  which it does before the turn's `result`, the runner closes the session's stdin and starts the
  next node in a new process, with the terminal loop's kickoff. Nothing is typed.
- **The runner follows its loop.** At each turn's end, and whenever central reef wakes it, it
  reads its loop:
  - Between nodes and running: it starts the next node in a new process.
  - Paused with its node done: it ends the process and waits.
  - Stopped: it ends the process, and stays attached for the next start.
  - Mid-node with the turn ended: it waits for the user's reply from the app, sent to the same
    process as its next message.
  - Holding nothing: it waits. It starts a node only on a start, never at a turn's end, so a
    plan with nothing ready can't spin it.
  - Holding a node with no process, after its own restart: it starts one, and next_task hands
    the same node back.
- **One node at a time.** A loop wider than one is refused on a runner's pane, since a group's
  members would each need a session of their own.
- **Every prompt goes to the app.** A question shows with its options, a plan to approve or to
  reject with feedback, and anything else, such as a write tool plan mode stops, to allow or deny.
  The runner answers only prompts it raised, each once.
- **Relayed through central reef, in memory.** No table keeps a session: Claude Code keeps its
  whole transcript on disk.
  - The runner attaches, which names its session and pane, and appends each entry of the
    transcript as it comes, a raised prompt among them. Each change is a `session-changed` on
    the project's stream.
  - The app's starts, pauses and stops change the runner's loop, and wake the runner. Its
    answers and replies are orders queued for the runner. The runner long-polls for orders
    after the last it read, so a reconnect misses none, and each poll says it is alive.
  - A runner unheard from for a minute reads as gone. One whose service restarted attaches again
    with its pane, and sends the transcript it holds.
- **Plans and choices kept with their nodes** ([C75](../milestones/m9.md)). Every plan a session asked
  approval for, its verdict and its feedback, and every question with its choices and the
  answer picked, are kept in central reef on the node they were made on, from terminal sessions
  and a runner's alike.
  - **Read from the session's transcript,** which Claude Code writes the same way wherever the
    session runs: each ExitPlanMode and AskUserQuestion call, then its result. Stop reads it at
    each turn's end, and SessionEnd at the session's.
  - **Kept by the call that asked,** so reading again keeps nothing twice, and an answer read
    later fills its question in. Each node's are numbered in the order first kept.
  - **On the node the session's last next_task named.** One asked before any is placed by Stop
    on the node the session is on, its pane's loop's or its checkout's. SessionEnd places only
    what its transcript names, since by then the loop may hold the next node.
  - **Where it was answered:** in the app for a runner's session, in the terminal for any other.
    A terminal's feedback is what follows Claude Code's *the user said:*, and a runner's its
    message as sent.
  - **An approval that clears is read from the new session.** Approving with *clear context*
    ends the planning session's ExitPlanMode as a refusal with no words, and its last lines may
    not be written when SessionEnd runs. The new session's first message carries the plan, as
    `planContent`, beside a record naming the planning call, so its Stop keeps that call
    approved, and an approval stands against any later read.
  - **Only decisions, in shoal.** A row a decision, partitioned by node. Transcripts stay in
    memory and on disk, as Claude Code keeps them.
- **A terminal's own session attaches as itself** ([C84](../milestones/m8.md)). Typed in a Claude Code
  session, `reef attach`, or `reef start`, sees `CLAUDE_CODE_SESSION_ID` and `CLAUDE_PID` outside
  a runner's pane. It attaches that session, on its terminal's pane under an id of its own, and
  returns. Nothing is spawned but a follower, and nothing changes in the terminal.
  - **A follower streams the transcript on disk.** It reads the file Claude Code writes, each
    complete line once, as the hooks read decisions: questions and plans as asked and answered,
    nothing raised as a prompt. It reports through the runner's own relay, one report at a time,
    so each entry arrives once and in order, and long-polls for orders to stay live.
  - **Its terminal answers it.** The app shows its row and transcript with no buttons, cards or
    reply box, and refuses every act on it as `in-terminal`. Answering from the app as well
    would be a node of its own.
  - **An inbox for each Claude Code process.** The attach writes who follows it, SessionStart
    each session the process starts, so a `/clear` is followed into its new file, and `! reef
    detach` asks the follower to let go. The follower also ends once the process is gone,
    or once another session attaches on its pane, which shows one.
- **Answering is approving.** Whoever can answer a session's prompts can let its tools run on the
  runner's machine, so sign-in ([C48](../milestones/m10.md)) guards these routes as it guards every other,
  once reef's config requires it, and refuses a write from a page of another origin. The
  service serves plain HTTP on loopback alone, and other hosts over TLS only with sign-in
  required ([C51](../milestones/m10.md)).

### What X5 found

Tried in `spikes/x5-headless`: a stub host, in Rust, drove `claude -p` over stream-json in X4's
scratch repo, its stub MCP server and hooks wired in through the repo's own `.mcp.json` and
`.claude/settings.json`. Claude Code 2.1.330 ran Sonnet 5.5 at low effort. The stub answered
each question with its first option, rejected each node's first plan with feedback, approved
the next, and allowed anything else.

- **Questions and plans wait for the host.** Each comes as a `control_request`, `subtype`
  `can_use_tool`, with the tool's name, its input and a `request_id`. The session waits until a
  `control_response` names that id.
  - A question is answered by allowing it, its input given back with `answers` added: each
    question's text, and the label picked. Claude reads `"<question>"="<label>"`.
  - A plan is approved by allowing ExitPlanMode, and rejected by denying it with a message.
    Given *say which test covers the new function*, Claude edited its plan and called ExitPlanMode
    again, the test named, both times it was tried.
- **A question can wait minutes.** One was answered 200 s after it was asked, and the session
  carried on from it at once.
- **Prompts can come at once.** A write tool plan mode asked for, and a question, came within
  0.1 s, each with its own id, and were answered apart.
- **The repo's own setup runs.** Its `.mcp.json` server connected, and every hook ran:
  SessionStart (`startup`), UserPromptSubmit, PreToolUse, PostToolUse, PermissionRequest, Stop
  and SessionEnd. No handshake was needed before the first message.
- **Plan mode as in the terminal.** EnterPlanMode needed no answer, every write tool was asked
  for while planning, and an approval put the mode back to what it was, `default` or `auto`.
  Headless starts in `default` unless `--permission-mode` says otherwise.
- **Stop runs before the `result`.** Its `systemMessage` comes first, so by the turn's `result`
  the Stop hook has acted on the node's end.
- **A second message carries on.** Written after the `result`, it started a turn of the same
  session. Closing stdin ended it, SessionEnd and all, within 0.4 s.
- **Each node cost $0.15 to $0.17**, planned, rejected once, approved and done in 27 s when
  answered at once.

### What C45 found

Tried with Claude Code 2.1.330, running Sonnet 5.5 at low effort, against reef-app built by dx on
scratch data, in a scratch repo `reef claude install` set up. `reef loop run` ran in the repo with
a scrubbed environment, and a Playwright driver started its loop from the sessions panel and
allowed each card as it showed.

- **Started from the app, a session a node.** The runner attached idle, and *Start a loop* had L1
  taken in a session within a second. Once L1 was done and committed, Stop's message said the
  runner starts L2 in a fresh session, and a second Claude Code session took it.
- **The transcript came live.** The panel went from 0 to 65 entries with no reload, each call,
  output and prompt as it came, and the canvas drew each node done.
- **Every prompt was a card.** Headless in `default` mode, Bash and Write asked, and so did L2's
  plan. Each was allowed from its card, and the session carried on. L1 cost $0.12.
- **Claude may skip plan mode on a trivial node.** L1's session found it too small to plan, and
  asked for nothing but Bash.
- **Several plans confuse the tools.** In a project with two plans, status and accept refused a
  bare id, and Claude tried `live/allow` before `allow` ([C74](../milestones/m8.md)).

### What C46 and C47 found

Tried as C45 was, on the same scratch serve and repo: real Claude Code 2.1.330 with Sonnet 5.5 at
low effort, a runner's loop started from the sessions panel, and a Playwright driver answering
each card as it showed. Each node left a choice to the user. The driver picked a question's first
option, rejected each node's first plan with feedback, and approved the next.

- **Questions answered in the app.** On two nodes, Claude asked which greeting and which colour
  as soon as it took the node. Each card showed the question with its choices, the first was
  picked, and Claude carried on from it: *red, the colour you picked*. Each node was done and
  committed for $0.11 to $0.12.
- **Sonnet at low effort skipped plan mode** on all of them, going straight from the answer to the
  work, so no plan came to approve. A runner started with `--permission-mode plan` starts each
  session in plan mode, so every node's plan comes to the app before anything is written. There
  next_task asks too, since plan mode asks for every write tool.
- **A rejected plan came back revised.** Rejected with *write the welcome in capital letters
  instead, and say so in the plan*, the plan came back 5 s later saying the file holds `HI`, *as
  the user asked*. Approved, `welcome.txt` held `HI`, committed, for $0.15.
- **A rejection a plan already meets comes back unchanged.** Rejected with *say which file the
  change touches*, which its first step already did, Claude asked again with the same plan word
  for word. The card now says when a plan is unchanged from the one asked before it.
- **Nothing ready, nothing started.** After each pass's last node, the runner's session ended,
  saying nothing else was ready, where before C47 the runner would have started a fresh session,
  found nothing to take, and started another.

### What C75 found

Tried with Claude Code 2.1.330 and Sonnet 5.5 at low effort, on C45's scratch serve and repo,
`reef claude install` run again to add SessionEnd. Two terminal sessions ran a loop on a node
each in a private tmux pane. In each, the question was answered in Claude Code's own dialog, the
first plan was rejected with *write it in capital letters instead, and say so in the plan*, and
the revision was approved with *Yes, clear context*. C47's runner session was read again by its
own SessionEnd.

- **Terminal and runner sessions keep the same decisions.** The terminal node kept its
  question with *Cheers* picked, its rejected plan with the feedback as typed, and its approved
  revision, each answered in the terminal. The runner's node kept the same three, answered in
  the app.
- **An approval that clears looks like a refusal.** In the planning session's transcript,
  *Yes, clear context* ends ExitPlanMode as `User rejected tool use`, with the words a refusal
  without feedback has. And SessionEnd ran before those last lines were written, so the first
  run kept the question and the rejection but not the approval. The clear's new session
  begins with the plan as `planContent`, and a `data-flow-records` line naming the planning
  call, from which the second run kept it approved.
- **A question the user escapes is kept unanswered.** An interrupted session's question was kept
  as not answered, with no words.
- **They outlast the service.** Read back after the server restarted, over the data directory
  an older binary wrote, with no fresh data directory, since the table was only added.

### What C84 found

Tried with Claude Code 2.1.332 and Sonnet 5.5 at low effort, in a private tmux pane in a scratch
repo `reef claude install` set up, against the service's in-memory twin. The session was used
as without reef: a question answered in its dialog, a plan rejected with *write the greeting in
capital letters instead, and say so in the plan*, its revision approved, then `/clear`, a
detach, an attach again and `/exit`.

- **Attached at once, nothing nested.** `! reef loop run` returned with the session's id, and
  `pgrep` showed no `claude -p`, only the follower.
- **A `!` command finds `reef` on the user's own `PATH`.** Claude Code runs it through the
  user's shell startup, which put `~/.cargo/bin` first. So the first try ran the installed
  `reef`, from before C84, which attached a runner and nested its session, as on 2026-11-25. The
  `reef` installed there has to be the one that attaches the session.
- **Answered in the terminal, shown as history.** The transcript grew from 3 to 21 entries as
  Claude worked: *Hi* picked, the first plan rejected with the feedback as typed, the revision
  approved, each plan rendered by the service. `prompts` stayed empty throughout.
- **A question shows once it is answered.** While Claude Code's dialog was open, the transcript
  on disk held the message that asked for it but not the call. Claude Code writes an
  AskUserQuestion call with its answer, so the app shows the question once the terminal has
  answered it.
- **A clear is followed.** `/clear` wrote `moved` to the inbox, and the entries carried on in the
  new session. Its `session` entry first named the old session's last mode, `plan`, so the
  follower now notes the new session at its file's first lines, which name its own, `auto`.
- **It ends with the session.** `! reef loop detach` read `detached` at once, and after attaching
  again, `/exit` read `detached` 0.6 s later.
- **The sandbox doesn't stand in the way.** With `sandbox.enabled` in the repo's settings,
  `! reef loop run` attached, and the follower reported as before.
