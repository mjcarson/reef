# Promotion

A plan's notes, design pages and finished work are its own. Once its branch merges, they stay
in a plan that later plans don't read, and removing the plan takes them with it. Promotion copies
what a plan learned to its project, where every plan reads it and it outlives the plan.

```sh
reef plan branch app --merged          # onto the project's own branch: promotes what is flagged
reef promote ls --plan app             # what the merge left to promote or leave
reef promote note:a-trap --plan app    # promote one item to the project
reef promote design/x.md --leave       # leave one in the plan, listed no more
reef note promote a-trap               # promote one note by hand, at any time
reef register ls                       # the features and issues the project's plans promoted
```

## What a merge does

A plan merges when a branch change lands it on its project's own branch. That branch is the one a
remote project was registered by, or the one a local project's main worktree has checked out.
`reef plan branch <plan> --merged`, `--clear`, or naming that branch all count. A change onto any
other branch promotes nothing.

1. **The merge lists every item first.** That covers the plan's notes and pages, its done features
   and its issues, open or resolved. An item already listed, promoted or left by hand is never
   listed again. An item saying just what the project's of its name says has nothing to promote,
   so it isn't listed.
2. **Each flagged item then goes at once.** A note or a page flagged `promote` is copied to the
   project if the project has none of its name. It also goes if it is a fork of the project's that
   the project hasn't changed since ([Forks](#forks)).
3. **A flagged item that can't go is held on the list, saying why:**
   - the project has another of its name;
   - the project's changed since it was forked;
   - the project's copy would add a problem, such as a note linking a plan note the project
     hasn't.

`reef plan branch` says what came of it:

```text
`up/app`'s branch was merged into `main`
`up/app` follows `main` at 4c1e9a0
promoted note:a-trap to the project
promoted design/x.md to the project
held note:p-two for review: the project's changed since this was forked
listed 6 for review: `reef promote ls --plan app`
```

## Flagging what to promote

- **A note** is flagged by its `promote` key ([Notes](notes.md)).
- **A page** is flagged beside its text, by `reef page put --promote`, and `--no-promote` clears it.
  `reef page ls` marks a flagged page `promote`. A page's flag isn't exported.

```sh
reef page put design/x.md x.md --promote
reef page ls                            # design/x.md (version 1, promote)
```

## Reviewing the rest

`reef promote ls` lists each open item by its link, `note:<name>`, `node:<ID>` or a page's path.
Each line says what the item is, how it stands against the project's of its name, and its title.
`--all` lists the decided items too, each saying what came of it and by whom.

```text
design/y.md  page, new: Y
node:C1      feature: Feature 1 Rows
node:C2      issue: Issue 2 A slow listing
note:b-tip   note, new: How to run the rows
```

- **`reef promote <ITEM>`** promotes an item.
  - A note or a page is written over the project's of its name, whose history keeps the one it
    replaced.
  - A done feature or an issue is kept as one of the project's register entries
    ([Registers](../../book/registers.md#promoted-entries)).
  - The item's history names the plan, the node and the commit it came from:

    ```text
    promoted from plan `app` (C12) at 4c1e9a0
    ```

    The node is a note's first `node:` link, or the first node whose docs name the page.
- **`reef promote <ITEM> --leave`** leaves an item in the plan, listed no more. Only an item still
  open can be left.
- **By hand at any time.** Any of a plan's notes, pages, done features or issues can be promoted
  whether or not its plan has merged. `reef note promote <name>` promotes one note.
  - An item promoted before its plan merges is decided already, so the merge doesn't list it.
  - A plan's own history keeps each item listed, held, promoted or left.
- **In the app**, a merged plan's bar shows **Review** while anything is left
  ([The app](app.md)).

## Forks

A plan may want to change a note or a page its project keeps. `get` prints the project's copy with
its version and a `scope: project` line. Put back with `--scope plan`, it becomes the plan's own
fork of it, flagged to promote:

```sh
reef note get a-trap > a-trap.md        # `# version: 3` and `# scope: project`
reef note put a-trap.md --scope plan    # forked note `a-trap` from the project's version 3, …
reef page get design/x.md > x.md
reef page put design/x.md x.md --scope plan
```

- **The fork keeps the project's version it was read at.** A fork of a version the project has
  moved on from is refused as stale.
- **A merge decides how the fork goes:**
  - a fork of the project's copy as it stands writes over it;
  - a fork of a copy the project has since changed is held as a conflict;
  - a fork left as it was has nothing to promote.
- **A promoted copy is a fork too.** A note or page promoted from a plan keeps the project's new
  version, so the plan's later edits of it are updates of the project's.
- **A plan note of a name the project already uses is new, not a fork,** so a merge holds it,
  saying the project has another of its name. The same goes for a page at a path the project
  already uses. Promoting it by hand replaces the project's. Taking a forked note or page out
  forgets the fork, so one added again at its name is new.
