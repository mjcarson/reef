# reef reference

## A node's keys

```yaml
---
id: F125                       # unique across the book; the only required key
kind: feature                  # what kind of work it is, numbered from the id: Feature 125; see below
title: Archive reads in runs   # default: its kind's name, the file's first heading, then the id
status: in-progress            # todo | in-progress | done | blocked   (default: todo)
optional: true                 # drawn dashed
group: m23steps                # the group this belongs to (alias: parent)
needs: [F124, w1]              # solid arrows from each; a group means all of it (aliases: after, requires)
helps: [O171]                  # dashed arrows: helps, does not gate
docs: [../features/page-reads-in-runs.md#design-choices]   # relative to this file (aliases: doc, links)
collapsed: false               # on a group: start open (groups start collapsed)
description:                   # why it is needed and what finishing it will do; see below
  why: A scan's archive reads wait on each other, one page at a time.
  what: A page's archive reads go out together, in disk order.
decisions:                     # the sidebar's design choices (alias: design; default: from the docs)
  - Runs cut in disk order, issued in the merge's order.
acceptance: [...]              # see below (alias: criteria)
performance: {...}             # see below (alias: perf)
nodes:                         # members with no file of their own; same keys, plus body
  - id: I346
    kind: issue                # Issue 346, named by its title
    title: Paced reads go to their device together
    status: done
    needs: [F125]
    body: Markdown for the sidebar.
---
# Archive reads in runs

The body is what the sidebar shows.
```

- A node with members (a file with `nodes:`, or nodes naming it in `group:`) is a group. Its
  status, progress (`7/9`) and readiness are derived; do not set `status` on it.
- A node's attachments are files in `src/attachments/<ID>/`: PNG or JPEG screenshots and
  asciinema casts, at most 8 MiB each. Its body and description draw one as
  `![alt](attach:<name>)`, an image inline and a cast played in place; a name its folder lacks
  is a problem.
- Quote YAML strings that contain `:`, `#`, or start with a symbol.
- Unknown keys (e.g. `tags:`) are ignored.

## kind

```yaml
kind: feature                  # its number from the id's digits (F125: Feature 125), its name from the title
kind: { issue: 346, name: Paced reads go out together }   # either given; a name with no `title` is the title
kind: refactor                 # an unnumbered kind takes no number or name
```

| Kind | For | Numbered |
|------|-----|----------|
| `feature` | Something the plan delivers: a capability its users or callers get | yes |
| `issue` (`bug`, `fix`) | A bug or known issue, found and then fixed | yes |
| `optimization` | Making something faster or cheaper without changing what it does | yes |
| `spike` | An investigation that answers what the plan can't decide without it | yes |
| `question` | A question the plan decides | yes |
| `milestone` | A body of work delivered together, most often a group | yes |
| `refactor` | Changing how the code is laid out, not what it does | no |
| `docs` (`doc`) | Writing or fixing documentation | no |
| `chore` | Upkeep: builds, dependencies, tooling | no |
| `generic` | Work that names no kind, the default: leave `kind` out | no |

- **A numbered node's title is its name alone** (`Archive reads in runs`), since its kind carries
  the number. Its name is its title with a leading id dropped (`F125 Archive reads` names it
  `Archive reads`). An unnumbered or generic node keeps its title as the book writes it.
- **The number is the id's first run of digits** (F125: 125, X4: 4). An id with none writes its
  own: `kind: { milestone: 1 }`.
- **Checked as any key is.** A kind reef can't read, a numbered kind with no number to take, and
  two nodes of one kind with the same number each fail `mdbook-reef check`. A feature and an
  issue may share a number.
- **Text lists print the tag before the name:** `mdbook-reef next` and the diagram's search list
  `Feature 125 Archive reads in runs`, and search finds a node by its tag.
- Any kind may go on a group, a milestone's most often.

## description

```yaml
description:
  why: A caller with a long key list waits for every shard before it sees any row.   # the problem or gap
  what: Callers step through named keys as pipelined gets, each key back in order.   # the outcome once done
  details: |                     # optional, markdown, shown below them
    Longer background, scope, what is left out.
description: Some text.          # a plain string is `details` alone
```

- Every node that is not a group needs a `why` and a `what`, written or taken from its first doc
  that has them: `why` from a section (or `| **Impact** |`-style table row) named Why, Context,
  Motivation, Problem, Symptom, Question, The question or Impact; `what` from What it does, What, Summary,
  Overview or The fix. A section's first paragraph or list is taken, a list as its items' bold
  leads. Never from a doc's opening paragraph. Write both anyway.
- One or two plain sentences each. `why`: what is slow, wrong, missing or unknown without the
  work. `what`: what is true or possible once it is done, not how.
- The only keys are `why`, `what` and `details`. Inline: `description: { why: ..., what: ... }`.

## acceptance

```yaml
acceptance:
  - unit: An empty key list answers at once          # <kind>: <text>, the short form
  - integration: { text: A dropped client's scan ends, test: "tests/scan.rs::dropped_client" }
  - feature: Saved positions survive a restart
    status: met                                       # todo | met | unmet (default: todo)
  - kind: performance                                 # the long form
    text: Shared syncs carry at least 6,000 inserts a second
    metric: inserts                                   # a metric's key or name: its chart is drawn here
    node: O151                                        # whose metric (default: this node's)
    at-least: 6000                                    # or at-most; checked against the metric's after median
  - perf: { text: Every metric's change, chart: change }   # a whole chart: change | pair
  - feature: A cast plays beside its criterion
    evidence: [sidebar.png, run.cast]                 # attachments that show it met
```

- Kinds: `unit` (`unit-test`), `integration` (`integration-test`, `e2e`), `performance`
  (`perf`, `bench`), `feature` (`feature-support`, `support`). Text is markdown.
- `metric` matches a metric's `key`, or its `name`, in that node's `performance`, and that
  metric must have figures; until it does, write the criterion as text only.
- `metric`, `chart`, `node`, `at-least`, `at-most` are only for `performance`. A target needs a
  `metric`; `metric` and `chart` don't go together.
- Met or not: `status` if given; otherwise a performance criterion with a target is met when
  its metric's `after` median (every `after` point, for a sweep) is within it.
- `evidence` names files of the node's `src/attachments/<ID>/`, one or a list, which the
  sidebar draws under the criterion.

## performance

```yaml
performance:
  labels: [Buffered, Shared]          # names for the two sides (default: Before, After)
  note: Medians of eight rounds.      # markdown under the table
  metrics:
    - name: rw50, inserts a second
      key: inserts                    # the same metric on other nodes, for a group's trend (default: name)
      better: higher                  # higher | lower (default: lower)
      before: [3523, 3476, 3547]      # a number, or [median, lo, hi] in that order
      after: [6837, 6783, 6915]
    - name: insert p99, ms
      unit: ms
      before: 17.2
      after: 10.2
    - name: decode by row size        # a sweep: [x, before, after]; either value may be null
      unit: µs
      x: row size (KiB)
      points: [[1, 1.2, 0.5], [64, 31, 2.4], [1024, 480, 19]]
```

Checked: every metric has figures, ranges are `[median, lo, hi]` in order, no `before` of zero.

## A view

````markdown
```reef
root = "scans"          # this group's members (default: the whole plan)
focus = "m23"           # or: this group open, its outside neighbours faded around it
direction = "LR"        # TB (default) or LR
expand = ["m23steps"]   # groups open at first; or "all" / "none"
height = "80vh"
page = "../plan.md"     # a "Full page" button linking to that chapter
layout = "page"         # fill the page; at most one per page, no height
```
````

## A register

A fence naming a kind lists the plan's nodes of that kind, its done ones then its open ones,
each by its number, its name, its status and its what (done) or its why (open): a feature's
under Delivered and Planned, an issue's under Resolved and Open. It takes no view's key.

````markdown
```reef
register = "feature"    # any kind: feature, issue, optimization, spike, question, …
```
````

`reef export` writes a book's registers at `registers/<kind>.md`, listed last in its summary.

## Commands

```sh
mdbook-reef check [book]     # the build's checks, exit 1 on problems
mdbook-reef next [book]      # ready work in plan order, then what each waiting item waits on
mdbook-reef import plan.md --out src/plans/x [--fence N] [--root id]   # mermaid flowchart -> nodes
mdbook-reef install [book]   # reef.js, reef.css, book.toml, and this skill
mdbook-reef skill [book]     # rewrite this skill from the installed mdbook-reef
```
