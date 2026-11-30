# Writing nodes

```markdown
---
id: m23                        # unique across the book; the only required key
kind: milestone                # what kind of work it is: Milestone 23; see below
title: The walk rebuilt        # default: its kind's name, the file's first heading, then the id
status: done                   # todo | in-progress | done | blocked   (default: todo)
optional: true                 # drawn dashed
group: scans                   # the group this belongs to (alias: parent)
needs: [m22, w1]               # solid arrows from each; naming a group needs all of it
helps: [o171]                  # dashed arrows: helps, does not gate
docs: [milestones.md#m23-the-walk-rebuilt-for-load, ../../features/f125.md]
collapsed: false               # a group that starts open (groups start collapsed)
description:                   # why it is needed and what finishing it will do; see below
  why: A scan's archive reads wait on each other, one page at a time.
  what: A page's archive reads go out together, in disk order.
  details: Longer markdown, shown below them.
decisions:                     # the sidebar's design choices (alias: design; default: from the docs)
  - Runs cut in disk order, issued in the merge's order.
acceptance:                    # how it will be known to be done (alias: criteria); see below
  - unit: An empty key list answers at once
performance:                   # how the work changed what was measured (alias: perf); see below
  metrics:
    - { name: "inserts a second", better: higher, before: 3523, after: [6837, 6783, 6915] }
nodes:                         # members with no file of their own
  - id: i346
    kind: issue                # Issue 346, named by its title
    title: Paced reads go to their device together
    status: done
    needs: [f125]
    body: Markdown for the sidebar.
---
# The walk rebuilt

The body is what the sidebar shows. If this file is in SUMMARY.md, the sidebar also links to it.
```

- Any markdown file under `src` whose frontmatter has an `id` is a node. To look in only some
  directories, set `[preprocessor.reef] roots = ["plans"]`.
- Keys reef does not know, such as an Obsidian `tags:` list, are ignored.
- Links in a body and in `docs` are relative to the file, just like ordinary markdown links. A doc
  link's label is the heading it points to.
- reef strips YAML frontmatter from every chapter, since mdbook would otherwise render it as text.

## A node's kind

`kind` says what kind of work a node is. Six kinds are numbered and named, and four are not:

| Kind | For | Numbered |
|------|-----|----------|
| `feature` | Something the plan delivers: a capability its users or callers get | yes |
| `issue` | A bug or known issue, found and then fixed (also read as `bug` or `fix`) | yes |
| `optimization` | Making something faster or cheaper without changing what it does | yes |
| `spike` | An investigation that answers what the plan can't decide without it | yes |
| `question` | A question the plan decides | yes |
| `milestone` | A body of work delivered together, most often a group | yes |
| `refactor` | Changing how the code is laid out, not what it does | no |
| `docs` | Writing or fixing documentation | no |
| `chore` | Upkeep: builds, dependencies, tooling | no |
| `generic` | Work that names no kind. It is the default, so leave `kind` out | no |

```yaml
kind: feature                  # short: Feature 125 for id F125, named by the title
kind: { issue: 346, name: Paced reads go out together }   # long: the number, the name, or both
```

- **The short form takes both from the node.** The number is the id's first run of digits (F125
  is Feature 125, X4 Spike 4), so nothing is renumbered. The name is the title, with a leading
  id dropped, so `F125 Archive reads in runs` is named `Archive reads in runs`.
- **The long form gives either.** A number gives an id with no digits one of its own. A name is
  the node's title when it writes no `title`. A kind whose number and name are the defaults is
  written back in the short form.
- **A numbered node's title is its name alone**, since its kind carries the number. An
  unnumbered or generic node keeps its title as written.
- **It is checked.** A kind reef can't read, a numbered kind whose id has no digits and writes
  no number, and two nodes of one kind with the same number are each a problem. A feature and an
  issue may share a number.
- **Text lists name a node by its tag**, then its name: `mdbook-reef next`, `reef next`,
  `reef queue ls` and the diagram's search list `Feature 125 Archive reads in runs`, and the
  search finds a node by its tag.
- **The diagram draws it as a badge**, as GitLab draws a scoped label: the kind's name filled in
  its colour beside its number on a tint of it (**Feature | 125**), or the name alone for an
  unnumbered kind (**Refactor**). It is first in a box's row of pills, between an open group's
  arrow and its title, and before the id in the sidebar's head. A generic node has none. Each
  kind has a colour of its own, the same in every theme, its text readable on light and dark.
- **The toolbar's chips mute the rest.** The toolbar holds a chip for each kind the plan's nodes
  have, in its colour, and **Generic** when any node names none. Switching one off fades that
  kind's boxes and every arrow between two faded ones, so the other kinds stand out. Nothing
  moves, and a faded node can still be clicked, opened and searched. The choice holds for every
  view in the book and is remembered in the browser.
