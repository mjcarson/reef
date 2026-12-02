# Keeping an export in git

The service is the plan's source of truth. A book exported from it can still live in the repo,
for review in pull requests, as a copy to import from, and as a book mdbook-reef builds:

```sh
reef export plan --plan launch               # once: a new book in an empty directory
reef export plan --plan launch --replace     # after each change: only the files whose text changed
```

The directory must be in the project's repo. Commit the book with the work it describes, and
never edit it by hand, since the next export writes over it. This repo keeps its own plan this
way, in `plan/`.

The book ends with the plan's registers, a chapter at `registers/<kind>.md` for each kind its
nodes have, listed under `# Registers` after the pages ([Registers](../../book/registers.md)).
A kind gone takes its chapter with it, and a plan page at that path is written in its place.
`reef import` leaves out a register's chapter as export writes it, so the plan gets no page
for it, and keeps one written over as the page that replaces it.

A project's page the plan reads is written beside the plan's own wherever a summary of the
plan's lists it: a chapter of the book the plan names as its docs, or, with `--replace`, a line
of the book's own `SUMMARY.md`. So the book holds every chapter it lists, and export says how
many of its pages are the project's ([Project pages](pages.md#project-pages)). `reef import`
leaves out a file that is still as the project keeps it, so the plan reads the project's page
rather than a copy, and keeps one edited in the book as its own, hiding the project's.

Each note is written to `src/notes/<name>.md`, its keys as frontmatter and its body after, and
listed in no summary. mdbook-reef draws each as a page under a Notes part it adds, and grep on a
checkout finds it ([Notes](../using/notes.md#in-a-book)). The plan's own notes are written, and
so is each of its project's that the plan's nodes, pages or notes link, marked with a
`# scope: project` comment, so every `note:` link in the book opens a page. The project's other
notes and yours stay in reef, which every plan reads. `--replace` writes one whose text changed
and removes one the plan no longer has. `reef import` reads them back as the plan's notes,
never as pages, leaving out a project's note still as the project keeps it. A service older
than notes keeps none, so an export from it leaves the book's as they are, and says so.

Each node's screenshots and casts are written under `src/attachments/<ID>/`, where the book's
check and viewer find them ([Screenshots and casts](../../book/attachments.md)). `--replace`
writes one whose bytes changed and removes one the plan no longer has. A service older than
attachments keeps none, so an export from it leaves the book's as they are, and says so.
