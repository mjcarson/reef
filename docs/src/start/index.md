# Installing reef

reef keeps a plan in one of two places, and each installs differently. Pick the one that fits
how the plan will be worked on:

| | A plan in a book | Central reef |
|---|---|---|
| Where the plan lives | node files in an mdbook's `src`, committed with the code | a server that holds every project's plans |
| What runs | nothing: mdbook builds it | a server, `reef-app`, and the `reef` CLI beside each user |
| What it checks | every node and view, when the book builds | every write, against the whole plan, as it is made |
| Who changes it | anyone who edits the book, in a commit | the CLI, Claude Code and the web app, live |
| What you install | `mdbook` and `mdbook-reef` | `reef`, fetched from the server, and `reefadm` to deploy one |
| Start here | [A plan in a book](book.md) | [Joining a central reef](join.md), or [Deploying one](deploy.md) |

A repo keeps its plan in one or the other. The node keys, the checks and the viewer are the
same in both, and a book's plan imports into central reef and exports back out of it
([Importing a book](../central/projects/import.md)).

| A plan in a book | Central reef, in europa's app |
|---|---|
| ![shoal/demo, a copy of shoal's scans plan, exported from europa and built as a book](../media/shots/book-plan.png) | ![The same plan in central reef's app, its queue beside it](../media/shots/app-plan.png) |

## What you need

- **Rust, through [rustup](https://rustup.rs),** stable 1.98 or later. `mdbook-reef`, `reef`
  and `reefadm` all build on stable, and nothing on crates.io holds them yet, so they install
  from reef's repo with `cargo install --git`.
- **A C compiler,** such as Ubuntu's `build-essential`, for the crates that build C code.
- **git.**
- **To join a central reef,** nothing more: the server hands out its `reef`, a static binary
  for any x86-64 Linux.
- **To deploy one,** an Ubuntu 26.04 x86-64 host with systemd and sudo, and about 15 GiB free
  on the machine that builds it. reefadm installs the rest, nightly Rust and dx among it, after
  asking ([With reefadm](../central/deploy/reefadm.md)).

reef's code is on the `CentralizedPlanner` branch of
[github.com/mjcarson/reef](https://github.com/mjcarson/reef), which is why the install lines
name it.

## The guides

- **[A plan in a book](book.md):** mdbook and mdbook-reef installed, then a book with a small
  plan, checked, drawn and built.
- **[Joining a central reef](join.md):** the CLI fetched from a server, signed in, and a
  checkout set up for Claude Code.
- **[Deploying a central reef](deploy.md):** a team server from nothing on a fresh host, with
  one command.
- **[A first plan on central reef](tour.md):** a plan made, its nodes put and checked, queued,
  started and finished.

Each guide plays a recording of every command it describes, made against europa, the central
reef that holds reef's own plan.
