# Code

central reef keeps each commit's Rust code, sent from your checkout, so it can show, judge and
graph code with no repo of its own (C186). Ties from notes and pages to the items they describe
build on it.

- **Every commit is sent by git's hooks,** which `reef claude install` writes
  ([Set the repo up for Claude Code](../projects/claude.md)): post-commit on each commit, a
  merge's too, post-rewrite once a rebase ends, and post-merge after a fast-forward or a pull,
  which make no commit. A rebase's picks are skipped. Nothing is said unless it fails, and a
  failure never stops the commit or the node's capture.
- **Only what the service lacks is sent.** Each file is kept by its git blob, so a commit sends
  only the files it changed, and the first sends them all. Run it by hand where the hooks aren't
  installed:

  ```sh
  reef code ingest       # ingested 7a66983b75fe on main: 452 files, 3 sent
  ```

- **Each item is kept** with its path in its crate, such as `reef::outline::rust::Rust::items`,
  its kind, its lines, its source, its doc comments and attributes included, and two
  fingerprints, which comments, attributes and formatting never move:
  - its **signature**: a fn's all but its body, a struct's head and public fields, an enum's
    whole definition, a constant's name and type, a trait's or an impl's head and its members'
    signatures, and a module's public items';
  - its **body**: every token.

  An enum's variants and a struct's named fields are items of their own, so one can be watched
  without its siblings.
- **A plan reads the newest commit ingested on the branch it follows,** the one `reef plan
  branch` names, else its project's own:

  ```sh
  reef code ls                                    # the commit, and each file with its module
  reef code ls crates/reef/src/outline/rust.rs    # its items, lines and fingerprints
  reef code show crates/reef/src/outline/rust.rs::Rust::items
  reef code show src/lib.rs --commit HEAD~3       # a whole file, at an older commit
  ```

  An item is named as in its file: `Rust::new`, `<Rust as Grammar>::items` for a trait's
  method, which `Rust::items` finds too where no other item has that name, `Edited::Promoted`
  for a variant, `tests::works` for a fn in an inline module. Both commands read the service
  alone, so they work from anywhere, with `--project` naming the project.
- **Only Rust, for now.** A file over 1 MiB, or not UTF-8, is kept with no text, and one that
  doesn't parse with its text alone. A module mounted by `#[path]` is named where its file sits.
