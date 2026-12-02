# Importing a book

A plan already kept as an mdbook-reef book comes in whole, its nodes and its pages:

```sh
reef import docs --plan launch     # the book's directory, which holds its book.toml
```

- **It must be a reef book:** its `book.toml` has a `[preprocessor.reef]` table, which
  `mdbook-reef install` adds.
- **The book is checked first,** and a book with any problem imports nothing.
- **A plan that doesn't exist yet** is made by the import, so `plan new` isn't needed.
- **A plan that has nodes** is replaced only with `--replace`, which drops every node and page
  the book doesn't have.
- **The book's other markdown becomes the plan's pages,** at their paths from the book's `src`.
  The book can go once it is imported.
- **Its notes come in with its nodes:** each note's file in `src/notes/`, as `reef export` writes
  it, is one of the plan's notes, in place of those the plan had, and not a page
  ([Notes](../using/notes.md)). A project's note an export wrote, still as the project keeps it,
  is left out, since the plan reads the project's anyway, and one edited in the book becomes the
  plan's own.
- **Its attachments come in after its nodes:** each file in `src/attachments/<ID>/` is put on
  its node, and each the plan's nodes had that the book doesn't is removed
  ([Screenshots and casts](../../book/attachments.md)).
- **A mermaid flowchart** becomes a book first: `mdbook-reef import plan.md --out
  docs/src/plan --root launch` writes its boxes as node files in a book
  ([Commands](../../book/commands.md)), and `reef import` takes it from there.
