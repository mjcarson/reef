#!/usr/bin/env python3
"""Reads central/sources.toml for the image's build, and clones the checkouts it pins

reefadm clones shoal and glommio beside reef at the commits central/sources.toml pins, and
builds with the toolchains it names (crates/reefadm/src/sources.rs). The image's build does the
same through this, so an image is built from the commits a deploy would be:

    fetch-sources.py toolchain SOURCES   # the nightly the servers build on
    fetch-sources.py stable SOURCES      # the oldest stable the CLI builds on
    fetch-sources.py fetch SOURCES DEST  # shoal and glommio cloned into DEST, beside reef

Each checkout is fetched at its pinned commit alone, a shallow fetch by its sha, which also
reaches a pin its branch no longer holds once its history is rewritten. Each URL the manifest's
`[rewrite]` names is fetched from where it says instead, as git's `url.<to>.insteadOf`, which
reaches the submodules' fetches too: glommio's liburing names git.kernel.dk over git://.
"""

import subprocess
import sys
import tomllib
from pathlib import Path

# the checkouts reef's central workspace names by path, in the order they are fetched
SIBLINGS = ("shoal", "glommio")


def read(sources: Path) -> dict:
    """Reads the manifest

    Arguments:
        sources: The path to central/sources.toml
    """
    with sources.open("rb") as file:
        return tomllib.load(file)


def git(args: list, cwd: Path, rewrite: dict) -> None:
    """Runs git in a checkout, fetching each URL a rewrite names from where it says instead

    Arguments:
        args: git's arguments
        cwd: The checkout to run it in
        rewrite: Where to fetch each URL named from instead, by the URL named
    """
    # `-c url.<to>.insteadOf=<from>` for each rewrite, before the subcommand
    config = []
    for named, instead in rewrite.items():
        config += ["-c", f"url.{instead}.insteadOf={named}"]
    subprocess.run(["git", *config, *args], cwd=cwd, check=True)


def fetch(manifest: dict, dest: Path) -> None:
    """Clones each sibling into dest at its pinned commit, with its submodules where it needs them

    Arguments:
        manifest: The manifest
        dest: The directory reef's checkout sits in, which the siblings go beside
    """
    rewrite = manifest.get("rewrite", {})
    for name in SIBLINGS:
        sibling = manifest[name]
        checkout = dest / name
        checkout.mkdir(parents=True, exist_ok=True)
        # an empty repo with the sibling's URL as its origin
        git(["init", "--quiet"], checkout, rewrite)
        git(["remote", "add", "origin", sibling["url"]], checkout, rewrite)
        # its pinned commit alone, by its sha
        git(["fetch", "--quiet", "--depth", "1", "origin", sibling["rev"]], checkout, rewrite)
        git(["checkout", "--quiet", "--detach", "FETCH_HEAD"], checkout, rewrite)
        # and its submodules at the commits it pins, glommio's liburing among them
        if sibling.get("submodules", False):
            git(
                ["submodule", "update", "--quiet", "--init", "--recursive", "--depth", "1"],
                checkout,
                rewrite,
            )
        print(f"fetch-sources: {name} at {sibling['rev']}", flush=True)


def main() -> int:
    """Prints a toolchain the manifest names, or fetches the siblings it pins"""
    # the subcommand and the manifest, then the destination for a fetch
    if len(sys.argv) < 3:
        print(__doc__, file=sys.stderr)
        return 2
    command, sources = sys.argv[1], Path(sys.argv[2])
    manifest = read(sources)
    if command == "toolchain":
        print(manifest["toolchain"])
    elif command == "stable":
        print(manifest["stable_at_least"])
    elif command == "fetch" and len(sys.argv) == 4:
        fetch(manifest, Path(sys.argv[3]))
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
