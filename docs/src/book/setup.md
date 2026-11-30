# Setting up a book

```sh
cargo install --locked mdbook --version 0.5.4
cargo install --locked --git https://github.com/mjcarson/reef --branch CentralizedPlanner mdbook-reef
mdbook-reef install path/to/book             # writes reef.js + reef.css, edits book.toml
```

From a checkout of reef, `cargo install --locked --path crates/mdbook-reef` installs the same.
[A plan in a book](../start/book.md) goes from these lines to a built book with a plan, each step
recorded.

`install` adds `[preprocessor.reef]` and adds `reef.js` and `reef.css` to
`output.html.additional-js` and `additional-css`. `reef.js` is a single classic script with the
wasm inlined, so the book also works when opened straight from `file://`. It writes asciinema's
player beside them too, `asciinema-player.min.js` and `asciinema-player.css`, listed first,
which plays a node's casts in place ([Screenshots and casts](attachments.md)). A cast is fetched,
so it plays from a served book, not one opened from `file://`.

`install` also writes a Claude skill, `crates/mdbook-reef/assets/skill`, to
`.claude/skills/reef/` at the root of the git repository that holds the book (skip it with
`--no-skill`). It teaches coding agents to draw new work as nodes before starting it, to mark
it done and its acceptance criteria met in the change that finishes it, to record benchmark
figures in `performance`, and to run `mdbook-reef check` after every edit. After upgrading
reef, `mdbook-reef skill [book]` refreshes it.
