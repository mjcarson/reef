# A plan in a book

This guide installs mdbook and reef's preprocessor, then makes a book with a small plan in it:
a group of three pieces of work, one done, one ready and one waiting. It checks the plan, lists
what is ready, draws it and builds the book.

![Installing mdbook and mdbook-reef, then a book with a plan, checked and built](../media/casts/install-book.cast)

## Install

```sh
cargo install --locked mdbook --version 0.5.4
cargo install --locked --git https://github.com/mjcarson/reef --branch CentralizedPlanner mdbook-reef
```

- **mdbook 0.5.4** is the version mdbook-reef is built against.
- **`mdbook-reef`** is the preprocessor and its CLI in one binary. It is pure Rust, and its
  viewer, `reef.js`, is built into it, so it needs no wasm toolchain.
- **From a checkout of reef,** `cargo install --locked --path crates/mdbook-reef` does the same.

## Set a book up

```sh
mdbook init launch --title "Launch plan" --ignore git
cd launch && git init -q
mdbook-reef install
```

`mdbook-reef install` adds the preprocessor and the viewer to `book.toml`:

```toml
[preprocessor.reef]
command = "mdbook-reef"

[output.html]
additional-js = ["asciinema-player.min.js", "reef.js"]
additional-css = ["asciinema-player.css", "reef.css"]
```

It writes those four files beside `book.toml`, and a Claude skill to `.claude/skills/reef/` at
the root of the git repo that holds the book. The skill tells coding agents how to keep the plan
in step with their work ([Setting up a book](../book/setup.md)). Pass `--no-skill` to leave it
out.

## Write the plan

A node is a markdown file under `src` whose frontmatter has an `id`. A group can list its
members inline, so small pieces of work don't need a file each. This file holds the group and
two members, one done and one waiting on the third:

```markdown
---
id: launch
title: Launch the site
nodes:
  - id: L1
    title: L1 Pick a host
    status: done
    description:
      why: The site has nowhere to run.
      what: A host is chosen and paid for.
  - id: L3
    title: L3 Announce it
    needs: [L2]
    description:
      why: Nobody knows the site is there.
      what: A post links to it.
---
# Launch the site
```

The third member has a file of its own, `src/plan/l2.md`, which names its group and what it
needs:

```markdown
---
id: L2
title: L2 Deploy the site
group: launch
needs: [L1]
description:
  why: Nobody can reach the site yet.
  what: The site answers on its own domain, over HTTPS.
acceptance:
  - feature: The home page loads on the site's domain
---
# L2 Deploy the site

The host from L1, a certificate, and the built site copied over.
```

## Check it

```sh
mdbook-reef check              # every node and view, without building; exit 1 on a problem
mdbook-reef next               # what is ready to start, then what waits and on what
```

Every piece of work says why it is needed and what finishing it will do, or the check fails. In
the recording the first `l2.md` leaves out `what`, and the check names the file, the node and
the fix:

```text
error: plan/l2.md:1: `L2` does not say what finishing it will do: write `description: { what: ... }`, or link
a doc with a section named one of What it does, What, Summary, Overview, The fix
4 nodes (1 groups), 2 arrows, 0 fences; 1 of 3 work items done, 1 ready to start; 1 problem(s)
```

`mdbook build` runs the same checks and fails on the same problems, so a book whose plan is
broken doesn't build ([Commands](../book/commands.md)).

## Draw it and build

A ```` ```reef ```` fence in any chapter draws the plan, or part of it:

````markdown
```reef
expand = "all"
height = "60vh"
```
````

```sh
mdbook build                   # the book in book/
mdbook serve --open            # or served, rebuilt as you write
```

![The launch plan drawn in its chapter, L2's sidebar open](../media/shots/book-quickstart.png)

Click a box for its sidebar: why and what, its acceptance criteria, what it needs and what
needs it. L1 is done and green, L2 is ready with its criterion still to meet, and L3 waits on
L2. Serve the book, rather than opening it from `file://`, for its casts to play
([Screenshots and casts](../book/attachments.md)).

## Next

- [Writing nodes](../book/nodes.md): every key a node takes.
- [Drawing a view](../book/views.md): focused views, full-page views and what the diagram does.
- [Acceptance criteria](../book/acceptance.md) and [Performance](../book/performance.md): what
  the sidebar shows of a node's criteria and figures.
