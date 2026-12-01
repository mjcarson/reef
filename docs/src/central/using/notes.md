# Notes

A note is one fact that a session or a person wants the next one to know, kept with the plan
rather than on one machine. It might be a trap and how to get round it, how to run or check
something, what trying something found, a choice made outside any page, a pointer to an outside
resource, or how you want work done.

```sh
reef note ls                         # the plan's notes under their types, each with its description
reef note ls --type recipe           # only one type's
reef note get rustfmt-scope          # a note as a file, after a `# version:` line
reef note put scope.md               # checked against the whole plan; refused if stale or if it breaks it
reef note rm rustfmt-scope           # taken out, unless a node's or a page's text links it
reef note log rustfmt-scope          # who made each edit of it, what it changed and when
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

- **`name`** is kebab-case, at most 64 characters, and unique in the plan. Markdown links the note
  by it, as `[the scope](note:rustfmt-scope)`, the way it links a node as `node:<ID>`.
- **`type`** is one of `gotcha`, `recipe`, `finding`, `decision`, `reference` or `feedback`.
- **`description`** is one line, which a listing shows.
- **`links`** name what the note bears on: a node as `node:<ID>`, another note as `note:<name>`, a
  page as its path ending `.md`, with an optional `#heading`, and anything else as a path in the
  repo.
- **`promote`** marks a note to be promoted to the project when its plan's branch merges. It is
  `false` unless written.

`reef note put` also takes YAML on its own, with the body as a `body` key. `reef note put` with no
file, or with `-`, reads standard input.

## Every write is checked

A note is checked against the whole plan, as a node is ([Changing the plan](changing.md)):

- **A put that adds a problem writes nothing** and prints check's messages. Each of these is a
  problem:
  - a link to a node, page, heading or note the plan doesn't have;
  - an unknown type;
  - a description longer than one line;
  - a name another note in the write has.

  A link to a path in the repo is never checked, since a note can outlive the file it names.
- **A write elsewhere that would break a note's link is refused too.** That covers taking out a
  page or a heading a note links, or removing a node it links. A note that a node's or a page's
  text links can't be taken out.
- **A put names the version it read.** `get` prints it as the frontmatter's first line, which
  `put` reads back. A note without that line is new, so a put of one whose name is taken is
  refused as stale, and so is a put over a version since changed. Each edit is kept in the note's
  history and in the plan's log.

## In a book

`reef export` writes each note to `src/notes/<name>.md`, its keys as frontmatter and its body
after. The file is listed in no summary, so mdbook leaves it alone, but grep on a checkout
finds it. `reef import` reads those files back as the plan's notes, in the same write as its nodes
and pages, so notes that link each other, or link the nodes the import adds, land together
([Keeping an export in git](../projects/export.md)).

## From Claude Code

`mcp__reef__notes` reads the plan's notes and only reads, so plan mode runs it without asking.
With no `name` it lists the notes, with `name` it reads one note, and with `log` it reads that
note's history. `mcp__reef__note` puts a note from its `text`, or takes one out with `remove`.
Both print what `reef note` does ([With Claude Code](claude-code.md)).
