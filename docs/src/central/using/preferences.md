# Your preferences

```sh
reef preference ls                              # each preference here, and where it comes from
reef preference set mode auto                   # work every node you take in auto mode
reef preference set mode plan --project         # but plan this checkout's project's nodes
reef preference set mode auto --plan docs       # except its `docs` plan's
reef preference clear mode --plan docs          # back to the project's
```

Preferences change how reef works for you alone. Each one is a key and a value, with a
default, so a key you never set leaves reef working as it does for everyone. Only you read or set
yours, with your own token, from the CLI or the app's account page.

- **`mode` picks how the loop works each node you take.** `plan`, the default, has Claude plan
  the node in plan mode and wait for you to approve the plan before anything is written. `auto`
  has it work the node in auto mode, with no plan to approve: reef's hooks put the session in
  auto mode as next_task hands the node out, and hold none of its writes back.
- **Set for everything, or again for a project or a plan.** With no flag, `set` sets your own,
  for everything you work. `--project` sets it again for a project, and `--plan` for one plan,
  the one named or, bare, the one the working directory's checkout picks, as every other command
  picks them. `--plan` takes a plan of the checkout's project by its name, or another's as
  `project/plan`.
- **The most specific wins.** A node's plan's override holds, else its project's, else your own,
  else the default. `clear` takes one away, so the next one out holds, and says which.
- **A change takes effect at the next node.** reef reads your preferences as the loop takes each
  node, and the node keeps that mode until it is done, a plan begun in plan mode finishing in
  it. A change made while a node is worked waits for the next one.
- **Whose preferences:** the user whose session takes the node. next_task, `reef take` and the
  loop's waiter all run as the session's own `reef`, so a loop someone else started works your
  nodes your way. A group's members take the mode of the session that took the group.
- **Only keys reef knows.** A key it doesn't know, or a value its key doesn't take, is refused
  with what it takes, so a typo never silently does nothing. An override for a project that
  isn't registered, or a plan its project doesn't list, is refused too.
- **Each change is logged,** with who made it, in the users' log an admin reads (`reef user
  log`).
- **A headless loop** (`reef loop run`) with no `--permission-mode` starts a session for a node
  worked in auto mode in auto mode. `--permission-mode` names the mode every session starts in
  instead, though reef's hooks still put each in its node's mode as next_task hands it out.

`reef preference ls` lists, for the plan the checkout picks, each key's value and where it came
from, then every preference you set:

```text
for reef/central:
  mode  auto  (set for reef/central)
set:
  everything    mode = plan  set 2026-11-29 03:12:05 +0000
  reef/central  mode = auto  set 2026-11-29 03:14:40 +0000
```
