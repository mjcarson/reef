# Pages

```sh
reef page put design/checkout.md checkout.md   # the page's path, then the markdown to put
reef page ls
reef page get design/checkout.md               # its first line is `<!-- version: N -->`
reef page rm design/checkout.md                # refused while a node's doc link names it
```

A page is checked as a node write is: taking out a page, or a heading, that a node links to is
refused. A node links a page by its path, as it would a file of the repo.

A page may be a `SUMMARY.md` under a folder, such as `docs/SUMMARY.md`, which orders that folder
when a plan reads it as its docs ([A plan's docs](plans.md#a-plans-docs)). Only the root's
`SUMMARY.md` is refused, since an export writes its own there, and a nested one exported into a
book imports back. Taking out a chapter that the plan's summary lists, or the summary itself, is
refused, as taking out a page a node links to is.

## Project pages

A plan's pages are its own, so once its branch merges, the design it wrote would be out of reach
for every later plan. A project keeps pages of its own too, which every plan of it reads,
`--scope project` naming them:

```sh
reef page put design/knowledge.md knowledge.md --scope project   # kept for every plan
reef page ls                                    # the plan's, then the project's, marked `project`
reef page ls --scope project                    # the project's alone
reef page get design/knowledge.md               # the plan's, else the project's
reef page rm design/knowledge.md --scope project
reef page log design/knowledge.md --scope project
```

- **A plan's pages lie over its project's, which lie over the repo's files.** A plan's page hides
  the project's at its path in that plan alone, and the project's hides the repo's file in every
  plan. A node's doc link, a summary's chapter and the Docs pane all read the page the plan sees.
- **A project's page says where it lives.** `get` prints `<!-- scope: project -->` after the
  version line, and `put` without `--scope` puts the page back there. A flag that says otherwise
  is refused, but for `--scope plan`, which forks the project's page into the plan
  ([Promoted from a plan](#promoted-from-a-plan)). `put`, `rm` and `log` without either take the plan's own, and a removal of a page
  only the project keeps says so.
- **Every plan of the project judges an edit.** Taking out a project's page, or a heading of it,
  that any plan's node, page, note or summary links is refused with that plan's problems, unless
  the plan's own page at the path hides it. Removing a plan leaves the project's pages; removing
  the project takes them.
- **A project's page judges only its links to notes,** which must name the project's notes, so
  taking out one it links is refused too. Its links to nodes and pages are kept as written, since
  it outlives every plan, as a project's note does ([Scopes](../using/notes.md#scopes)).

## Promoted from a plan

A plan's page can be flagged to promote to its project when its plan merges, by
`reef page put --promote`, and `--no-promote` clears it ([Promotion](../using/promotion.md)).
`reef page ls` marks a flagged page `promote`.

A project's page that `get` printed, put back with `--scope plan`, is the plan's fork of it. The
fork is flagged to promote, and its plan's merge writes it back over the project's, if the
project's is still at the version the fork was read at. Otherwise the merge holds it for review
([Forks](../using/promotion.md#forks)).

```sh
reef page put design/x.md x.md --promote       # flagged
reef page get design/x.md > x.md               # the project's, `<!-- scope: project -->`
reef page put design/x.md x.md --scope plan    # the plan's fork of it, flagged
```
