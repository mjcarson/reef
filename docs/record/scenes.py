"""The docs' casts, as scenes drive.py records: each one's shell, its setup and the commands typed into it.

Every scene runs as `demo` in a scratch HOME, signed in to europa's central reef where it needs one. What
they need from outside the repo comes from the environment:

- `REEF_DOCS_SECRETS`: a private directory holding `demo-pass` (the demo user's password) and
  `ada-pass` (the deployed server's first admin's), never committed
- `REEF_DOCS_CA`: europa's CA certificate (default `~/.config/reef/europa-ca.pem`)
- `REEF_DOCS_SSH`: a directory whose `ssh` reaches the throwaway `reef-demo` host, put first on the
  deploy scene's PATH
"""

import os
import shutil
import subprocess
from pathlib import Path

from drive import Scene, Step

# the user these scenes run as, and the real HOME whose toolchains and caches they borrow
REAL_HOME = Path.home()
# europa's central reef, as other hosts reach it
EUROPA = "https://europa2:11443"
# where reef and its plans' repos are fetched from
REEF_GIT = "https://github.com/mjcarson/reef"
SHOAL_GIT = "https://github.com/mjcarson/shoal"


def secret(name):
    """Reads a password from the private secrets directory.

    Args:
        name: The secret's file name

    Returns:
        Its first line
    """
    secrets = Path(os.environ.get("REEF_DOCS_SECRETS", ""))
    if not secrets.is_dir():
        raise SystemExit("set REEF_DOCS_SECRETS to the directory holding demo-pass and ada-pass")
    return (secrets / name).read_text().splitlines()[0]


def europa_ca():
    """Finds europa's CA certificate.

    Returns:
        Its path
    """
    return Path(os.environ.get("REEF_DOCS_CA", REAL_HOME / ".config/reef/europa-ca.pem"))


def base_env(home, path):
    """Builds the plain environment every scene's shell starts from.

    Args:
        home: The scene's scratch HOME
        path: The directories its PATH lists, in order

    Returns:
        The environment as a dict
    """
    # nothing of the recording host's own session: no RUSTFLAGS, CLAUDE*, ZELLIJ*, TMUX* or REEF_*
    return {
        "HOME": str(home),
        "PATH": ":".join(str(entry) for entry in path),
        "TERM": "xterm-256color",
        "LANG": "C.UTF-8",
        "USER": "demo",
        "LOGNAME": "demo",
        "SHELL": "/bin/bash",
        "TMPDIR": str(home.parent / "tmp"),
    }


def cargo_env(home, path):
    """Builds an environment with cargo, installing into the scratch HOME's ~/.cargo.

    The real toolchains and registry cache are borrowed, so only the crates themselves are built.

    Args:
        home: The scene's scratch HOME
        path: The directories its PATH lists ahead of the toolchain's

    Returns:
        The environment as a dict
    """
    # cargo, rustc and rustup alone from the real ~/.cargo/bin, through links of the same names
    tools = home.parent / "tools"
    tools.mkdir(exist_ok=True)
    for tool in ("cargo", "rustc", "rustup"):
        link = tools / tool
        if not link.exists():
            link.symlink_to(REAL_HOME / ".cargo/bin" / tool)
    env = base_env(home, [home / ".cargo/bin", *path, tools, "/usr/bin", "/bin"])
    env["CARGO_HOME"] = str(REAL_HOME / ".cargo")
    env["RUSTUP_HOME"] = str(REAL_HOME / ".rustup")
    env["CARGO_INSTALL_ROOT"] = str(home / ".cargo")
    return env


def hidden(home):
    """The paths a scene's output may show that a reader's machine wouldn't have.

    Args:
        home: The scene's scratch HOME

    Returns:
        (old, new) replacements, the scratch HOME first
    """
    return [(str(home), "/home/demo"), (str(REAL_HOME), "/home/demo")]


def gitconfig(home):
    """Writes a git identity and default branch, so git asks and hints nothing.

    Args:
        home: The scene's scratch HOME
    """
    (home / ".gitconfig").write_text(
        "[user]\n\tname = demo\n\temail = demo@example.com\n[init]\n\tdefaultBranch = main\n"
        "[advice]\n\tdetachedHead = false\n"
    )


def signed_in(home, url=EUROPA):
    """Points reef at europa and signs it in as demo, out of sight of the cast.

    Args:
        home: The scene's scratch HOME
        url: The server to sign in to
    """
    # the config and CA a joined user has, and the client never replacing itself mid-cast
    conf = home / ".config/reef"
    conf.mkdir(parents=True, exist_ok=True)
    shutil.copy(europa_ca(), conf / "europa-ca.pem")
    (conf / "config.toml").write_text(
        f'[api]\nurl = "{url}"\nca = "{conf / "europa-ca.pem"}"\n\n[client]\nupdate = false\n'
    )
    env = base_env(home, [REAL_HOME / ".cargo/bin", "/usr/bin", "/bin"])
    # the secrets file itself, since `--password-file -` reads no stdin yet (C114)
    secret("demo-pass")
    password = Path(os.environ["REEF_DOCS_SECRETS"]) / "demo-pass"
    subprocess.run(
        ["reef", "login", "--user", "demo", "--password-file", str(password), "--label", "docs casts"],
        text=True, env=env, check=True, capture_output=True,
    )


def clone(home, url, name, branch=None):
    """Clones a repo shallowly into the scratch HOME.

    Args:
        home: The scene's scratch HOME
        url: The repo's URL
        name: The directory to clone into
        branch: The branch to check out, else the default
    """
    args = ["git", "clone", "-q", "--depth", "1"]
    if branch:
        args += ["--branch", branch]
    subprocess.run([*args, url, str(home / name)], check=True, env=base_env(home, ["/usr/bin", "/bin"]))


def path_with_reef(home):
    """Puts the installed reef on the scene's PATH, as a joined user has it.

    Args:
        home: The scene's scratch HOME

    Returns:
        The PATH's directories
    """
    # a link to the real reef, the one europa hands out, in the scratch ~/.local/bin
    local = home / ".local/bin"
    local.mkdir(parents=True, exist_ok=True)
    if not (local / "reef").exists():
        (local / "reef").symlink_to(REAL_HOME / ".cargo/bin/reef")
    return [local, "/usr/bin", "/bin"]


# a book's plan: a group with two members inline, and a third in its own file
LAUNCH = """cat > src/plan/launch.md <<'EOF'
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
EOF"""

# the third member, saying why but not what
L2_HALF = """cat > src/plan/l2.md <<'EOF'
---
id: L2
title: L2 Deploy the site
group: launch
needs: [L1]
description:
  why: Nobody can reach the site yet.
---
# L2 Deploy the site
EOF"""

# the third member again, whole
L2_WHOLE = """cat > src/plan/l2.md <<'EOF'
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
EOF"""

# a fence drawing the whole plan, every group open
FENCE = """cat >> src/chapter_1.md <<'EOF'

```reef
expand = "all"
height = "60vh"
```
EOF"""


def install_book():
    """The book install guide's cast: mdbook and mdbook-reef from nothing to a built book with a plan."""
    return Scene(
        name="install-book",
        title="Installing reef for a book",
        env=lambda home: cargo_env(home, []),
        setup=gitconfig,
        replace=hidden,
        fast=[
            r"Updating crates\.io index..Installed package `mdbook v=4",
            r"Updating git repository..Installed package `mdbook-reef=3",
        ],
        steps=[
            Step("# Install mdbook, then reef's preprocessor from its GitHub repo"),
            Step("cargo install --locked mdbook --version 0.5.4", timeout=1200),
            Step(
                f"cargo install --locked --git {REEF_GIT} --branch CentralizedPlanner mdbook-reef",
                timeout=1800,
            ),
            Step("# Start a book, and set it up for reef"),
            Step('mdbook init launch --title "Launch plan" --ignore git'),
            Step("cd launch && git init -q"),
            Step("mdbook-reef install"),
            Step("cat book.toml", linger=3),
            Step("# A node is a markdown file whose frontmatter has an id"),
            Step("mkdir src/plan"),
            Step(LAUNCH, pace=0.012),
            Step(L2_HALF, pace=0.012),
            Step("mdbook-reef check", status=1, linger=3),
            Step("# check wants every piece of work to say why it's needed and what it will do"),
            Step(L2_WHOLE, pace=0.012),
            Step("mdbook-reef check", linger=2),
            Step("mdbook-reef next", linger=2.5),
            Step("# Draw the plan in a chapter, then build the book"),
            Step(FENCE, pace=0.02),
            Step("mdbook build", linger=2),
            Step("# mdbook serve --open shows it in a browser", linger=2),
        ],
    )


# a joined user's config, its CA from $HOME
CONFIG = """cat > ~/.config/reef/config.toml <<EOF
[api]
url = "https://europa2:11443"
ca = "$HOME/.config/reef/europa-ca.pem"
EOF"""


def join_setup(home):
    """Leaves europa's CA where a user saves what their admin sends.

    Args:
        home: The scene's scratch HOME
    """
    gitconfig(home)
    downloads = home / "Downloads"
    downloads.mkdir()
    shutil.copy(europa_ca(), downloads / "europa-ca.pem")


def join_central():
    """The joining guide's cast: reef's CLI fetched from europa, signed in and a checkout set up."""
    return Scene(
        name="join-central",
        title="Joining a central reef",
        env=lambda home: base_env(home, [home / ".local/bin", "/usr/bin", "/bin"]),
        setup=join_setup,
        replace=hidden,
        steps=[
            Step("# Fetch reef's CLI from the server, trusting the CA your admin sent"),
            Step("mkdir -p ~/.local/bin ~/.config/reef && cp ~/Downloads/europa-ca.pem ~/.config/reef/"),
            Step(
                "curl --cacert ~/.config/reef/europa-ca.pem -o ~/.local/bin/reef"
                " https://europa2:11443/api/v1/client/reef",
                timeout=300,
            ),
            Step("chmod +x ~/.local/bin/reef && reef version"),
            Step("# Point it at the server, and sign in"),
            Step(CONFIG, pace=0.02),
            Step("reef login --user demo", passwords=[lambda: secret("demo-pass")]),
            Step("reef whoami"),
            Step("# Clone a project's repo: reef finds the project from its remotes"),
            Step(f"git clone -q --depth 1 {SHOAL_GIT} && cd shoal", timeout=300),
            Step("reef project show"),
            Step("reef plan ls --long", linger=3),
            Step("reef next | head -12", linger=3),
            Step("# Set the checkout up for Claude Code: reef's MCP tools, its hooks and the skill"),
            Step("reef claude install", linger=2.5),
            Step("git status --short", linger=2),
        ],
    )


def tour_setup(home):
    """Signs demo in and clones shoal on main, where the tour's plan will follow.

    Args:
        home: The scene's scratch HOME
    """
    gitconfig(home)
    signed_in(home)
    clone(home, SHOAL_GIT, "shoal")
    (home / ".scene.bash").write_text("cd ~/shoal\n")


# the tour's group and its two members
TOUR = """cat > ~/tour.yaml <<'EOF'
id: docs
title: Docs for the scan API
nodes:
  - id: T1
    title: T1 The scan API's reference
    description:
      why: The scan API has no reference page.
      what: Each scan call has a page with its arguments and errors.
    acceptance:
      - feature: Every public scan call has a reference page
  - id: T2
    title: T2 A scan tutorial
    needs: [T1]
    description:
      why: A new user has no worked example of a scan.
      what: A tutorial takes a scan from its first call to its last page.
EOF"""

# a third member, needing a node the plan doesn't have
T3 = """cat > ~/t3.yaml <<'EOF'
id: T3
title: T3 The tutorial linked from the README
group: docs
needs: [T9]
description:
  why: The README doesn't point at the tutorial.
  what: The README links the tutorial in its first screen.
EOF"""


def tour_central():
    """The tutorial's cast: a plan made on europa, nodes put, checked, queued, taken and finished."""
    return Scene(
        name="tour-central",
        title="A first plan on central reef",
        env=lambda home: base_env(home, path_with_reef(home)),
        setup=tour_setup,
        replace=hidden,
        steps=[
            Step("# A plan of its own in shoal's project, following the main branch"),
            Step("reef plan new tour --branch main"),
            Step("reef plan ls"),
            Step("# Nodes are YAML: a group with two members, one needing the other"),
            Step(TOUR, pace=0.012),
            Step("reef node put ~/tour.yaml"),
            Step("# Every write is checked against the whole plan, and a bad one writes nothing"),
            Step(T3, pace=0.015),
            Step("reef node put ~/t3.yaml", status=None, linger=3),
            Step("sed -i 's/T9/T2/' ~/t3.yaml && reef node put ~/t3.yaml"),
            Step("reef check"),
            Step("reef next", linger=2.5),
            Step("# Queue T2 first, then start T1 in this checkout"),
            Step("reef queue add T2 --top"),
            Step("reef queue ls"),
            Step("reef take T1 --here", linger=2.5),
            Step("# Finished: its criterion met, then the node done"),
            Step('reef accept T1 1 met --test "by hand: each call\'s page read through"'),
            Step("reef status T1 done"),
            Step("reef next", linger=2.5),
            Step("reef node log T1", linger=3),
        ],
    )


def finding_setup(home):
    """Signs demo in and clones reef, whose own plan the scene reads.

    Args:
        home: The scene's scratch HOME
    """
    gitconfig(home)
    signed_in(home)
    clone(home, REEF_GIT, "reef", branch="CentralizedPlanner")
    (home / ".scene.bash").write_text("cd ~/reef\n")


def finding_work():
    """The finding-work cast: reef's own plan on europa read, with nothing written."""
    return Scene(
        name="finding-work",
        title="Finding work on reef's own plan",
        env=lambda home: base_env(home, path_with_reef(home)),
        setup=finding_setup,
        replace=hidden,
        steps=[
            Step("# In a checkout of reef: its own plan, reef/central, on europa"),
            Step("reef project show"),
            Step("reef plan ls --long", linger=2.5),
            Step("reef next", linger=4),
            Step("reef queue ls | head -14", linger=2.5),
            Step("reef node get C159 | head -24", linger=4),
            Step("reef check", linger=2),
        ],
    )


def deploy_env(home):
    """Builds the deploy scene's environment: cargo, dx and a way to reach the throwaway host.

    reefadm's checkouts and per-CPU builds are kept in the real ~/.local/share/reefadm, so a deploy
    builds only what changed.

    Args:
        home: The scene's scratch HOME

    Returns:
        The environment as a dict
    """
    ssh = Path(os.environ.get("REEF_DOCS_SSH", ""))
    if not (ssh / "ssh").exists():
        raise SystemExit("set REEF_DOCS_SSH to a directory whose ssh reaches the reef-demo host")
    env = cargo_env(home, [ssh, REAL_HOME / ".cargo/bin"])
    env["XDG_DATA_HOME"] = str(REAL_HOME / ".local/share")
    return env


def deploy_central():
    """The deploying guide's cast: reefadm installed and a team server deployed on a fresh host."""
    return Scene(
        name="deploy-central",
        title="Deploying a central reef",
        env=deploy_env,
        setup=gitconfig,
        replace=hidden,
        fast=[
            r"Updating git repository..Installed package `reefadm=4",
            r"building reef [0-9a-f]+ with shoal..Server build completed=10",
        ],
        steps=[
            Step("# Install reefadm, built for any x86-64 CPU"),
            Step(
                f"env -u RUSTFLAGS cargo install --locked --git {REEF_GIT} --branch CentralizedPlanner reefadm",
                timeout=1800,
            ),
            Step("# Deploy a team server on reef-demo, a fresh Ubuntu 26.04 host ssh reaches"),
            Step(
                "reefadm --host reef-demo --yes deploy --first-admin ada",
                timeout=3600,
                passwords=[lambda: secret("ada-pass")] * 2,
                linger=4,
            ),
            Step("reefadm --host reef-demo status", linger=4),
            Step("# On the server, the first admin is signed in already"),
            Step("ssh reef-demo 'REEF_CONFIG=/etc/reef/config.toml reef whoami'", linger=3),
        ],
    )


def reefadm_status():
    """The admin pages' cast: europa's own server looked over by reefadm status, with nothing changed."""
    return Scene(
        name="reefadm-status",
        title="reefadm status on europa",
        env=lambda home: base_env(home, [WORK_TOOLS, "/usr/bin", "/bin"]),
        replace=hidden,
        steps=[
            Step("# How europa's central reef is doing, from an admin's machine"),
            Step("reefadm --host europa2 status", timeout=120, linger=5),
        ],
    )


# where the reefadm the deploy scene installed is found by later scenes
WORK_TOOLS = Path(__file__).resolve().parent / "work" / "deploy-central" / "home" / ".cargo" / "bin"

# every scene, by name
SCENES = {
    scene.name: scene
    for scene in (install_book(), join_central(), tour_central(), finding_work(), deploy_central(), reefadm_status())
}
