# Screenshots and casts

A node can carry screenshots and asciinema casts, its *attachments*, to show what a behavior
looks like now, or that finished work does what its criteria say. A PNG or JPEG is drawn
inline; a cast, as `asciinema rec` writes it, is played in place by asciinema's player.

## Naming one

A node's markdown, its description, body, design choices and criteria's text, draws one of its
own attachments by `attach:` and its name, as an image:

```markdown
The canvas today: ![the canvas, its boxes overlapping](attach:canvas.png)

What `reef next` prints: ![reef next](attach:next.cast)
```

An image of a cast is drawn as its player. A link, `[the run](attach:next.cast)`, leads to the
file itself.

A criterion names the attachments that show it met in its `evidence`, one or a list:

```yaml
acceptance:
  - feature: A cast attached to a criterion plays in the sidebar beside it
    status: met
    test: central/reef-app/check.py::c133_a_cast_plays_beside_its_criterion
    evidence: [sidebar.png, run.cast]
```

The sidebar draws each piece of evidence under its criterion: a screenshot as a thumbnail, a
cast as its player.

## Seeing a picture whole

A click on a criterion's thumbnail, or on a picture a node's text draws, expands it in a pop-up
over the page, fitted to the window but never past its own size, with its name and a close
button under it. Escape, a click outside the picture or the button closes it, and Escape closes
only the pop-up, so the sidebar under it stays open. A thumbnail still links its file: a
middle-click or a click with Ctrl, Cmd or Shift opens it in a new tab instead. This works in the
app, in a book's viewer and on a node's own page.

## The rules

- **Kinds:** `.png`, `.jpg` or `.jpeg`, and `.cast` (asciicast version 2 or 3). The name says
  the kind, and the file's bytes must be it.
- **Names:** 1 to 100 ASCII letters, digits, `.`, `_` or `-`, starting with a letter or digit.
- **Size:** at most 8 MiB each.
- **Checked as links are:** a name a node has no attachment of is a problem, in its markdown or
  its evidence. A page has no attachments, so an `attach:` link in one is a problem too.

## In a book

A node's attachments are the files in its folder under `src/attachments/`, named by its id:

```
src/
  attachments/
    C133/
      canvas.png
      next.cast
  milestones/m15.md        # C133's file
```

The build checks that every file there is one an attachment can be, that each folder is a
node's, and that each attachment a node names is there. The node's own page draws its body's
images and casts, and the viewer's sidebar draws its description's and its evidence. A cast is
fetched, so it plays when the book is served (`mdbook serve`), not opened from `file://`.

## In central reef

Attachments are kept by the service ([Changing the plan](../central/using/changing.md)):
`reef attachment put <ID> <FILE>` attaches one, and `reef accept <ID> <N> met --attach <FILE>`
attaches one and names it as the criterion's evidence in one go. `reef export` writes them into
the book's `src/attachments/`, and `reef import` puts them back.
