# The docs' screenshots and casts

The docs' screenshots, clips and casts are recorded against europa, the central reef that holds
reef's own plan, by scripts that can make them again. The scripts live in `docs/record/`,
outside `docs/src`, so the book doesn't copy them. What they make is in `docs/src/media/`:

| Directory | What | Made by |
|---|---|---|
| `media/casts/` | asciinema casts of the CLI, asciicast v2 | `drive.py` with `scenes.py`, tidied by `squeeze.py` |
| `media/shots/` | PNG screenshots of the app and of books | `shots.py` |
| `media/clips/` | browser recordings: an H.264 mp4 for the docs, a GIF for the README | `clips.py` |

A page shows a cast as an image whose source ends in `.cast`, as a book's node does
(`![What it shows](../media/casts/join-central.cast)`). `docs/casts.js` turns each into
asciinema's player, the same vendored 3.17.0 that mdbook-reef installs, copied beside
`book.toml` with its license. Its poster is the image's alt text, until it plays, and every
scene opens with a typed `#` comment that says what it shows. A cast is fetched, so it plays from a served book
(`mdbook serve docs`), not one opened from `file://`. A clip is a `<video>` with its screenshot
as the poster.

## Who they run as

- **The `demo` user,** a non-admin europa's admin added with `reef user add demo
  --password-file`, so no admin's token is ever on screen. Its password lives outside the repo,
  in the directory `REEF_DOCS_SECRETS` names, beside `ada-pass`, the password of the deployed
  server's first admin.
- **A scratch HOME for each scene,** under `docs/record/work/` (ignored by git), with its own
  `~/.config/reef`. Nothing of the recording host's config, tokens or environment reaches a
  scene: `RUSTFLAGS`, `CLAUDE*`, `TMUX*` and `REEF_*` are left out, and `[client] update = false`
  keeps a scene's `reef` from replacing itself mid-cast. Cargo borrows the real toolchains and
  registry, installing into the scratch `~/.cargo`.
- **Writes go to `shoal/tour`,** a plan of its own in shoal's project on europa, following
  `main`, so shoal's own plan, which follows `ScanSupport`, is never touched. reef's own plan is
  only read. Plans can't be removed, so once the recordings are made the tour plan is emptied
  with `reef node rm` and `demo` removed with `reef user rm demo`
  ([Known limits](../central/limits.md)).
- **The deploy scene's host** is a throwaway LXD container, `reef-demo`, reached through an
  `ssh` wrapper in the directory `REEF_DOCS_SSH` names, with a throwaway key. reefadm keeps its
  checkouts and per-CPU builds in the real `~/.local/share/reefadm`, so the deploy builds only
  what changed.

## Recording a cast

```sh
cd docs/record
python3 drive.py --list                         # the scenes
REEF_DOCS_SECRETS=~/secret python3 drive.py tour-central
python3 drive.py --tidy install-book            # tidy the kept raw cast again, recording nothing
python3 show.py ../src/media/casts/tour-central.cast   # read it as text, and check it for leaks
```

`drive.py` starts a private tmux server (`tmux -L reefcast`) whose pane runs the scene's shell
under `asciinema rec`. It types each command a key at a time, and types each password unseen
once its prompt shows. It knows a command finished from the status the shell's
`PROMPT_COMMAND` appends to a file outside the terminal, so nothing it waits on reaches the cast.
A command that ends with a status other than the scene expects fails the scene, printing the
pane.

`squeeze.py` then writes the cast the docs play from the raw one:
- the scratch HOME and the recording host's home replaced with `/home/demo`;
- the header's command and environment dropped;
- every pause capped at 1.5 s;
- each build between two output patterns played over a few seconds, its output merged into
  frames, so every byte still reaches the terminal in order.

`show.py` prints a cast as plain text, with its length, and names any scratch path or token it
holds. Read every new cast through it before committing it.

## Screenshots and clips

```sh
REEF_DOCS_CREDENTIALS=<demo's credentials.toml> ~/.venvs/reef/bin/python shots.py app
~/.venvs/reef/bin/python shots.py book http://127.0.0.1:12177/    # shoal's book, served
~/.venvs/reef/bin/python shots.py quick http://127.0.0.1:12178/   # install-book's launch book
REEF_DOCS_CREDENTIALS=… ~/.venvs/reef/bin/python clips.py app
~/.venvs/reef/bin/python clips.py book http://127.0.0.1:12177/
```

- **The app's** are taken signed in as `demo`, its CLI token set as the `reef_sign_in` cookie, on
  `https://europa2:11443` (`REEF_DOCS_URL` names another). A node is reached through the
  diagram's search, which opens the groups hiding it and its sidebar.
- **The book's** are of shoal's scans plan exported from europa: `reef export reef-book --plan
  scans` in a shallow clone of shoal on `ScanSupport`, `mdbook-reef install reef-book
  --no-skill`, and `mdbook build reef-book` with this checkout's `target/release/mdbook-reef`
  first on `PATH`, served with `python3 -m http.server`.
- **Clips** come from Chrome's own screencast, sharper than Playwright's video, with a cursor
  drawn where the mouse is. ffmpeg makes the mp4 at 25 fps and the GIF at 10 fps, 960 pixels
  wide, from a palette of its own frames.

## Checking them

```sh
~/.venvs/reef/bin/python docs/record/check.py
```

It checks every relative link, image, cast and video in `README.md` and `docs/src`, and every
heading anchor they name. Then it builds the book, serves it, and opens each page that shows
media in Chromium: each image must load, each cast must mount its player and play, each video
must load, and no page may log an error.

Keep the media small. A GIF stays near 4 MB, a cast under 1 MB, and the whole of
`docs/src/media` near 25 MB, since git keeps every version of each.
