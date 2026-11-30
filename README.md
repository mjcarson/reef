# reef

Planning graphs you can zoom, pan, collapse and click through. Write each piece of work as
markdown, Obsidian-style, and reef draws the whole plan as a directed graph. Each box says why
the work is needed and what finishing it will do, groups fold to their progress, and "ready" is
worked out from what each piece needs. It replaces the large mermaid flowcharts that planning
docs outgrow.

A plan lives in one of two places.

## On a server: central reef

[![Central reef's app on europa: a copy of shoal's scans plan zoomed into, a group opened, a node queued from its menu, a node's performance charts and a group's trend, then the plan's timeline](docs/src/media/clips/central-app.gif)](docs/src/start/join.md)

Central reef keeps a team's projects and plans in one service and checks every write against the
whole plan. The `reef` CLI, Claude Code (through reef's MCP tools) and the web app all read and
write the same nodes, live. Above is europa's app on shoal/demo, a copy of shoal's scans plan.

```sh
curl --cacert reef-ca.pem -o ~/.local/bin/reef https://your-server:12443/api/v1/client/reef
chmod +x ~/.local/bin/reef
reef login                        # after pointing ~/.config/reef/config.toml at the server
```

[Joining a central reef](docs/src/start/join.md) has the whole setup, recorded against europa.
[Deploying a central reef](docs/src/start/deploy.md) stands up a server of your own with one
command:

```sh
env -u RUSTFLAGS cargo install --locked --git https://github.com/mjcarson/reef --branch CentralizedPlanner reefadm
reefadm --host your-server deploy
```

## In an mdbook

[![shoal's scans plan, exported from europa and built as a book: zoomed into, a group opened, a node's change bars, before and after and sweep, then its page](docs/src/media/clips/book-viewer.gif)](docs/src/start/book.md)

The `mdbook-reef` preprocessor draws a plan inside a book's pages, from node files committed
with the code, and checks it every time the book builds. Nothing else needs to run. Above is
the same copy of shoal's scans plan, 366 nodes exported from europa as a book.

```sh
cargo install --locked mdbook --version 0.5.4
cargo install --locked --git https://github.com/mjcarson/reef --branch CentralizedPlanner mdbook-reef
mdbook-reef install path/to/book  # the preprocessor, the viewer and a Claude skill
```

[A plan in a book](docs/src/start/book.md) goes from there to a built book with a plan.

## The docs

reef's docs are an mdbook in [`docs`](docs/src/SUMMARY.md). Its casts play in a served book:

```sh
mdbook serve docs --open
```

- [Introduction](docs/src/introduction.md)
- [Getting started](docs/src/start/index.md): installing reef for a book, joining a central reef
  or deploying one, and a first plan on a server, each step recorded
- [Plans in a book](docs/src/book/setup.md): setting a book up, writing nodes, views, the
  sidebar and the commands
- [Central reef](docs/src/central/overview.md): deploying a server, adding projects and plans,
  using it, administering it
- [Internals](docs/src/internals/stable.md): the workspaces, the layout, and central reef's
  service, JSON API, store and schema
