# Notes

A note is one fact that a session or a person wants the next one to know, kept in reef rather
than on one machine. It might be a trap and how to get round it, how to run or check something,
what trying something found, a choice made outside any page, a pointer to an outside resource,
or how you want work done. It is kept with its plan, with its project for every plan of it, or
for you alone ([Scopes](#scopes)).

```sh
reef note ls                         # every note the plan reads under its type, each with its description
reef note ls --type recipe           # only one type's
reef note ls --scope project         # only the project's
reef note get rustfmt-scope          # a note as a file, after a `# version:` line
reef note put scope.md               # checked against the whole plan; refused if stale or if it breaks it
reef note put way.md --scope mine    # one of your own, which you read under every plan
reef note rm rustfmt-scope           # taken out, unless a node's, a page's or a note's text links it
reef note log rustfmt-scope          # who made each edit of it, what it changed and when
reef note confirm schema-pins        # it still holds: stamped again at this checkout's commit
```

A note is a file: its keys as frontmatter, then its body in markdown.

```markdown
---
name: rustfmt-scope
type: gotcha
description: Never cargo fmt in either workspace
links:
- node:C167
- note:clippy-baseline
- design/knowledge.md#notes
- central/reef-service/src/schema.rs
promote: true
---
Format each touched file through stdin, after checking it was clean at HEAD.
```

- **`name`** is kebab-case, at most 64 characters, and unique in its scope. Markdown links the
  note by it, as `[the scope](note:rustfmt-scope)`, the way it links a node as `node:<ID>`.
- **`type`** is one of `gotcha`, `recipe`, `finding`, `decision`, `reference` or `feedback`.
- **`description`** is one line, which a listing shows.
- **`links`** name what the note bears on: a node as `node:<ID>`, another note as `note:<name>`, a
  page as its path ending `.md`, with an optional `#heading`, and anything else as a path in the
  repo.
- **`promote`** marks a note to be promoted to the project when its plan's branch merges. It is
  `false` unless written ([Promotion](promotion.md)). `reef note promote <name>` promotes one
  note by hand at any time, and a project's note `get` printed, put back with `--scope plan`, is
  the plan's fork of it, flagged ([Forks](promotion.md#forks)).
- **`written`** is kept by reef, never by you. It names what a note linking a repo path was
  written against, so reef can tell when that path changes
  ([Notes that may be stale](#notes-that-may-be-stale)).

`reef note put` also takes YAML on its own, with the body as a `body` key. `reef note put` with no
file, or with `-`, reads standard input.

## Scopes

A note is kept in one of three scopes, which `--scope` names:

- **`plan`**, the default: the plan's own. It goes when the plan is removed.
- **`project`**: every plan of the project reads it, so what one branch learned reaches the
  rest. Removing a plan leaves it, and removing the project takes it.
- **`mine`**: yours alone, which you read under every plan of every project, and no one else
  reads, lists or finds. It needs you signed in, and goes when your user is removed.

```sh
reef note ls                            # the plan's, the project's and yours; a wider one says which
reef note ls --scope mine               # yours alone
reef note put trap.md --scope project   # kept for every plan
reef note rm trap --scope project       # taken out of the project, unless a plan links it
reef note log trap --scope project      # the project's note's history
```

- **The nearest scope wins a name.** A plan's note hides the project's note of the same name, and
  the project's hides yours. `ls` and `get` without `--scope` read every note the plan reads,
  the nearest of each name, and `ls` marks a wider one `(project)` or `(mine)`.
- **A wider note says where it lives.** `get` prints `# scope: project` or `# scope: mine` after
  the version, and `put` without `--scope` puts the note back there. A flag that says otherwise
  is refused, but for `--scope plan` over a project's note, which forks it into the plan
  ([Forks](promotion.md#forks)). `put`, `rm` and `log` without either take the plan's own.
- **A plan's text may link the project's notes, never yours.** A node, a page or a plan's note
  may link a project's note as `note:<name>`, so taking out one any plan links is refused, with
  each plan's problem, until the link goes or the plan keeps a note of that name. Your own notes
  aren't linkable from a plan, since everyone reads it.
- **A wider note's own links are judged within its scope.** A project's note's `note:` links must
  name another of the project's, and yours another of yours. Its links to nodes and pages are
  kept as written and never judged, as a link to a file is, since the note outlives every plan.

## Every write is checked

A note is checked against the whole plan, as a node is ([Changing the plan](changing.md)):

- **A put that adds a problem writes nothing** and prints check's messages. Each of these is a
  problem:
  - a link to a node, page, heading or note the plan doesn't have;
  - an unknown type;
  - a description longer than one line;
  - a name another note in the write has.

  A link to a path in the repo is never a problem, since a note can outlive the file it names.
  One whose path changed since it was written is flagged instead
  ([Notes that may be stale](#notes-that-may-be-stale)).
- **A write elsewhere that would break a note's link is refused too.** That covers taking out a
  page or a heading a note links, or removing a node it links. A note that a node's or a page's
  text links can't be taken out.
- **A put names the version it read.** `get` prints it as the frontmatter's first line, which
  `put` reads back. A note without that line is new, so a put of one whose name is taken is
  refused as stale, and so is a put over a version since changed. Each edit is kept in the note's
  history and in the plan's log.

## Notes that may be stale

A note naming a file can outlive what it says about it. So each put of a note that links a path
in the repo is stamped from the checkout it runs in, with two things:

- the commit the checkout is at;
- each linked path as its worktree has it, uncommitted edits included, which is what the note's
  writer read.

```yaml
written:
  commit: 33988542355d50b9e47c99d4d98c9a00cb0d525c
  paths:
    central/reef-service/src/schema.rs: 8f0c1e5b0d0c2b6a4f3c2d1e0f9a8b7c6d5e4f3a
```

reef judges each path at the commit the plan is read at: a remote project's last fetch of its
branch, a local branch's tip, or a working tree's HEAD. Once that commit has the note's own in
its history, a path that holds something other than what the writer read has **changed**, and
one with nothing at it has **gone**. Such a note may be stale, and says so:

```text
$ reef note ls
gotcha
  schema-pins: reef's schema id is pinned in three tests (stale: central/reef-service/src/schema.rs changed)
$ reef note get schema-pins
---
# version: 3
# stale: central/reef-service/src/schema.rs changed since 3398854
name: schema-pins
...
$ reef check
error: note `schema-pins`: links `central/reef-service/src/schema.rs`, changed since the note was written at 3398854: check it still holds, then `reef note confirm schema-pins` or put it again
```

A search hit says so too, as do the notes next_task hands a node, the index each session starts
with, the note's page and a node's Notes in the app.

- **Nothing is flagged until the plan has the work.** A note put beside uncommitted edits to its
  own paths isn't flagged when those edits land in the next commit, nor while its writer's
  commits aren't pushed and fetched yet.
- **Read it, then clear it.** If the note still holds, `reef note confirm <name>` puts it back
  as it stands, stamped at this checkout's commit. If it doesn't, put it again as it should now
  read, which stamps it too. Either is kept in the note's history.
- **Only repo paths are judged.** A note linking none keeps no stamp and is never flagged. A path
  from the root or a home folder, or one with `..`, is never judged. A note written before
  stamps were kept, or from outside a git repo, isn't judged until it is put again.
- **A flag never refuses a write.** Only `reef check` lists stale notes as problems.
- **Code it ties is judged too.** A `code:` link names an item of Rust rather than a file, and
  its stamp keeps the item's fingerprints, so it is flagged only when what it watches of the
  item changes, never for another edit of its file. It is judged from the code central reef
  keeps, at the newest commit ingested on the plan's branch, and listed beside the paths:
  `(stale: src/lib.rs::f changed, code:src/lib.rs::g moved to code:src/b.rs::g)`
  ([Flags](code.md#flags)). `reef note confirm` and a put clear it the same way.

## In the app

A plan's docs end with a **Notes** part, after its registers: a section for each type, and a
page for each note the plan reads, its own, its project's and yours. A note's page shows its
name, its type, whose it is, its description, its body and the links it names. A note that may
be stale is marked so, naming each path and each tie that changed since it was written, and so
is its line in a node's panel. A node's panel
lists the notes whose `links` name it, and a `note:<name>` link in a node's or a page's text
opens the note's page. Each follows a note put or taken out anywhere, with no reload
([The app](app.md)).

## In a book

`reef export` writes each of the plan's own notes to `src/notes/<name>.md`, its keys as
frontmatter and its body after. Beside them it writes each of the project's notes that the
plan's nodes, pages or notes link, or that such a note links in turn. Each is marked with a
`# scope: project` comment in its frontmatter, so every `note:` link in the book has a note to
open. Your own notes are never exported, since no plan's text links one.

The files are listed in no summary, but mdbook-reef draws each note as a page, under a
**Notes** part it adds after the summary's chapters, a section for each type. A `note:<name>`
link in a page or a node's file leads to that page, as the app's does, and grep on a checkout
finds the files too.

`reef import` reads those files back as the plan's notes, in the same write as its nodes and
pages, so notes that link each other, or link the nodes the import adds, land together
([Keeping an export in git](../projects/export.md)). A project's note still as the project
keeps it is left out, since the plan reads the project's anyway. One edited in the book becomes
the plan's own.

## In the loop

A loop's sessions are handed the notes as they work, so what one session learned reaches the
next that needs it ([With Claude Code](claude-code.md)):

- **next_task hands each node the notes that bear on it.** A note bears on a node when one of its
  `links` names the node (`node:C12`, at any heading), a page the node's `docs` name (the whole
  page, or the same heading), or a repo path the node's text names whole, a directory naming the
  files under it. Those come first, by name. Then come up to five more that a search for the
  node's title and why finds, best first, its commonest English words left out so a shared "the"
  finds nothing. Each is listed by its name, type, wider scope and description.
- **Each session starts with the index.** SessionStart adds every note the session's plan reads
  to its context, a line each by type and name, within about 6,000 characters, saying how many
  more there are where they don't all fit. The plan is the one the pane's loop is held to, else
  the one the checkout picks, and where none is picked, the project's notes and yours.
- **Each node's finishing steps ask what it taught.** Before the commit, Claude puts any trap,
  recipe or finding a later session would want as a note, linking the node and the pages and
  paths it bears on, with `promote: true` where it holds beyond the plan.

What goes where, as reef's skill tells Claude:

- **Project knowledge is a note in reef:** what any session in any checkout would want, kept
  where every machine and user of the project reads it.
- **Per-machine facts stay in Claude Code's memory:** this machine's paths, ports, tunnels,
  disk, installed binaries and where its credentials live, which other machines would read as
  true.
- **Work found is a node,** never a note.

## Memories brought in

Claude Code keeps what it learns about a repo as auto-memory: a folder of markdown files, one fact
each, at `~/.claude/projects/<repo>/memory`, on one machine for one user. `reef note import`
brings such a folder in as notes, so every session and user of the project reads it (C176):

```text
reef note import ~/.claude/projects/<repo>/memory            # list what it would put
reef note import ~/.claude/projects/<repo>/memory --apply    # put it, as one batch
reef note import <DIR> schema-pins rustfmt-scope --apply     # bring in these alone
```

- **A memory's keys become a note's.** Its `name`, made kebab-case, its `description`, as one
  line, its `metadata.type`, or the top-level `type` older memories wrote, and the `[[name]]`
  links in its body. Claude Code's other keys, such as `originSessionId`, are left out.
- **Claude's types become notes' types.** `user` and `feedback` become `feedback`, `reference`
  stays `reference` and `project` becomes `finding`. A memory typed with one of a note's own
  types, such as `gotcha`, keeps it. One of any other type is skipped, saying why.
- **A link leads somewhere or is dropped.** A `[[name]]` naming a memory brought in, or a note the
  scope's links may name, becomes a `note:<name>` link, and a `[name](note:name)` link in the
  body that leads to its page in the book. One naming neither, such as a memory left on the
  machine, becomes plain text, and the listing says so, since a link to a missing note is a
  problem.
- **It lists first.** Without `--apply` it changes nothing. It lists each memory as `new`,
  `update`, over the note of its name at the version read, or `same`, then the links it drops
  and the files it skips or passes over, such as Claude Code's own `MEMORY.md` index.
- **`--apply` puts them as one batch,** judged as one change, so memories that link each other
  land together, which putting them one at a time can't do. A batch that is stale, or that
  would add a problem, writes nothing, and says why. Running it again puts only what changed,
  and finishes a batch cut off partway.
- **Into the plan's own notes,** or where `--scope project` or `--scope mine` says.
- **Then trim the memory.** Once a memory is a note, take it out of Claude Code's memory, so the
  two can't drift apart. What holds only on that machine stays there: its paths, ports, tunnels,
  disk, the binaries installed on it, where its credentials live.

## From Claude Code

`mcp__reef__notes` reads the notes the plan reads and only reads, so plan mode runs it without
asking. With no `name` it lists the notes, with `name` it reads one note, and with `log` it reads
that note's history. `mcp__reef__note` puts a note from its `text`, takes one out with
`remove`, or says one still holds with `confirm`, stamped at the checkout Claude Code runs in. Each takes `scope` as `--scope` does. Both print what `reef note` does
([With Claude Code](claude-code.md)).
