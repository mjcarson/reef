"""Records the docs' asciinema casts: each scene's shell runs under asciinema in a private tmux server's pane,
and its commands are typed into it a key at a time, as a person would.

    python drive.py SCENE...        # record the scenes named, from scenes.py
    python drive.py --tidy SCENE... # tidy their kept raw casts again, recording nothing
    python drive.py --list          # list them

Each scene's raw cast and scratch HOME are kept under docs/record/work/<scene>/, and its tidied cast is
written to docs/src/media/casts/<scene>.cast. The driver knows a command has finished from a status line
the shell's PROMPT_COMMAND appends to a file outside the terminal, so nothing it waits on reaches the cast.
"""

import os
import random
import re
import shlex
import shutil
import signal
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

import squeeze

# where this kit lives, and where its work and casts go
HERE = Path(__file__).resolve().parent
WORK = HERE / "work"
CASTS = HERE.parent / "src" / "media" / "casts"
# the private tmux server every scene's pane runs in
SOCKET = "reefcast"
# a password prompt, as reef and reefadm ask, and the second a new password takes
PASSWORD = re.compile(r"(password[^\n]*|the same again: ?)$", re.IGNORECASE)


@dataclass
class Step:
    """One thing typed into a scene's shell"""

    # the text typed, lines joined by newlines, each followed by Enter
    text: str
    # how long it may take to finish, in seconds
    timeout: float = 60.0
    # the exit status it should end with, or None for any
    status: int | None = 0
    # the seconds between keys, or None for a person's pace
    pace: float | None = None
    # passwords typed at the prompts it asks, in order, each read when it is typed
    passwords: list[callable] = field(default_factory=list)
    # the seconds to wait once it finishes, so a reader can read its output
    linger: float = 1.2


@dataclass
class Scene:
    """A cast: a shell's setup, the steps typed into it, and how its recording is tidied"""

    # the cast's name, which is its file's stem
    name: str
    # what it shows, as the cast's title
    title: str
    # the steps typed, in order
    steps: list[Step]
    # the environment the shell runs in, given its scratch HOME
    env: callable
    # makes the scratch HOME ready before recording, given its path
    setup: callable = None
    # (old, new) text replaced in the cast, given its scratch HOME
    replace: callable = None
    # (start, end, seconds) spans played fast, as squeeze.parse_fast takes them
    fast: list[str] = field(default_factory=list)
    # the terminal's size
    cols: int = 110
    rows: int = 30


def tmux(*args, check=True, env=None):
    """Runs a tmux command against the private server.

    Args:
        args: The command's arguments
        check: Whether a failure raises
        env: The environment a new server starts with

    Returns:
        What it printed
    """
    # -f /dev/null keeps the user's tmux config out of the casts
    done = subprocess.run(
        ["tmux", "-L", SOCKET, "-f", "/dev/null", *args],
        capture_output=True, text=True, check=check, env=env,
    )
    return done.stdout


class Pane:
    """A scene's shell, running under asciinema in its own tmux pane"""

    def __init__(self, scene, home, raw):
        """Starts the scene's shell under asciinema, recording to a raw cast.

        Args:
            scene: The scene to record
            home: Its scratch HOME
            raw: Where asciinema writes the raw cast
        """
        self.scene = scene
        self.home = home
        self.status = home.parent / "status"
        self.pid = home.parent / "pid"
        self.status.write_text("")
        rc = home.parent / "rc.bash"
        rc.write_text(RC.format(status=self.status, pid=self.pid))
        # the scene's own environment, and asciinema found where it is installed
        env = scene.env(home)
        env["DRIVE_RC"] = str(rc)
        asciinema = shutil.which("asciinema") or str(Path.home() / ".cargo/bin/asciinema")
        command = shlex.join([
            asciinema, "rec", "-q", "--overwrite", "-f", "asciicast-v2",
            "--window-size", f"{scene.cols}x{scene.rows}", "-t", scene.title,
            "-c", f"bash --noprofile --rcfile {shlex.quote(str(rc))} -i", str(raw),
        ])
        tmux("kill-server", check=False)
        tmux(
            "new-session", "-d", "-s", "cast", "-x", str(scene.cols), "-y", str(scene.rows), command,
            env=env,
        )
        # wait for the first prompt
        self.wait(1, 30)

    def keys(self, text, pace):
        """Types text a key at a time.

        Args:
            text: What to type
            pace: The seconds between keys, or None for a person's pace
        """
        for key in text:
            # a lone ';' would end tmux's command
            literal = "\\;" if key == ";" else key
            tmux("send-keys", "-t", "cast", "-l", "--", literal)
            time.sleep(pace if pace is not None else random.uniform(0.03, 0.08))

    def enter(self):
        """Presses Enter."""
        tmux("send-keys", "-t", "cast", "Enter")

    def screen(self, history=0):
        """Reads what the pane shows now.

        Args:
            history: How many lines of scrollback to read above it

        Returns:
            The pane's text
        """
        return tmux("capture-pane", "-p", "-S", str(-history), "-t", "cast", check=False)

    def prompts(self):
        """Counts the password prompts the pane and its recent scrollback show.

        Returns:
            How many lines are a password prompt
        """
        lines = self.screen(history=400).splitlines()
        return sum(1 for line in lines if PASSWORD.search(line.rstrip()))

    def statuses(self):
        """Reads the exit statuses the shell has recorded, one a prompt.

        Returns:
            Each prompt's status, oldest first
        """
        return [line for line in self.status.read_text().splitlines() if line.strip()]

    def wait(self, count, timeout):
        """Waits for the shell to have shown a number of prompts.

        Args:
            count: How many prompts it must have shown
            timeout: How long to wait, in seconds

        Returns:
            The last prompt's exit status
        """
        deadline = time.monotonic() + timeout
        while len(self.statuses()) < count:
            if time.monotonic() > deadline:
                raise SystemExit(f"{self.scene.name}: no prompt after {timeout}s; the pane shows:\n{self.screen()}")
            time.sleep(0.1)
        return int(self.statuses()[-1])

    def prompted(self, seen, timeout):
        """Waits for a new password prompt on the pane's last line, so a password is never typed with echo on.

        Args:
            seen: How many prompts the pane showed before this one
            timeout: How long to wait, in seconds
        """
        deadline = time.monotonic() + timeout
        while True:
            lines = [line for line in self.screen().splitlines() if line.strip()]
            if lines and PASSWORD.search(lines[-1].rstrip()) and self.prompts() > seen:
                return
            if time.monotonic() > deadline:
                raise SystemExit(f"{self.scene.name}: no password prompt; the pane shows:\n{self.screen()}")
            time.sleep(0.1)

    def run(self, step):
        """Types one step, answers its prompts and waits for it to finish.

        Args:
            step: The step to type
        """
        count = len(self.statuses()) + 1
        seen = self.prompts()
        lines = step.text.split("\n")
        for index, line in enumerate(lines):
            self.keys(line, step.pace)
            # a beat before Enter on the last line, as a person checks what they typed
            if index == len(lines) - 1:
                time.sleep(0.35)
            self.enter()
        # each password typed unseen at its prompt
        for password in step.passwords:
            self.prompted(seen, step.timeout)
            seen += 1
            time.sleep(0.6)
            self.keys(password(), 0.01)
            self.enter()
        status = self.wait(count, step.timeout)
        # a comment leaves the last command's status as it was
        comment = step.text.startswith("#")
        if step.status is not None and not comment and status != step.status:
            raise SystemExit(
                f"{self.scene.name}: `{lines[0]}` ended {status}, not {step.status}; the pane shows:\n{self.screen()}"
            )
        time.sleep(step.linger)

    def stop(self):
        """Ends the shell, and with it the recording, without typing anything more."""
        # a hung-up shell exits without printing
        pid = int(self.pid.read_text().strip())
        os.kill(pid, signal.SIGHUP)
        # asciinema ends once its shell does, and the session with it
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            alive = subprocess.run(
                ["tmux", "-L", SOCKET, "-f", "/dev/null", "has-session", "-t", "cast"], capture_output=True,
            )
            if alive.returncode != 0:
                break
            time.sleep(0.2)
        tmux("kill-server", check=False)


# the shell's rc: a plain prompt, no history, each prompt's status written outside the terminal
RC = r"""
unset TMUX TMUX_PANE
HISTFILE=/dev/null
echo $$ > '{pid}'
PS1='\[\e[32m\]demo\[\e[0m\]:\[\e[34m\]\w\[\e[0m\]\$ '
PROMPT_COMMAND='echo $? >> "{status}"'
cd "$HOME"
[ -f "$HOME/.scene.bash" ] && . "$HOME/.scene.bash"
clear
"""


def record(scene):
    """Records one scene and writes its tidied cast.

    Args:
        scene: The scene to record

    Returns:
        The tidied cast's path
    """
    # a fresh scratch HOME for each recording
    work = WORK / scene.name
    if work.exists():
        shutil.rmtree(work)
    home = work / "home"
    home.mkdir(parents=True)
    (work / "tmp").mkdir()
    if scene.setup:
        scene.setup(home)
    raw = work / "raw.cast"
    pane = Pane(scene, home, raw)
    try:
        # a beat on the first prompt before typing
        time.sleep(1.0)
        for step in scene.steps:
            pane.run(step)
        time.sleep(1.5)
    finally:
        pane.stop()
    return tidy(scene)


def tidy(scene):
    """Writes a scene's tidied cast from the raw one its last recording kept.

    Args:
        scene: The scene whose cast to tidy

    Returns:
        The tidied cast's path
    """
    # its paths hidden and its builds played fast
    home = WORK / scene.name / "home"
    CASTS.mkdir(parents=True, exist_ok=True)
    out = CASTS / f"{scene.name}.cast"
    pairs = scene.replace(home) if scene.replace else []
    spans = [squeeze.parse_fast(span) for span in scene.fast]
    squeeze.tidy(WORK / scene.name / "raw.cast", out, 1.5, pairs, spans)
    return out


def main():
    """Records the scenes named on the command line."""
    import scenes

    names = sys.argv[1:]
    if not names or names == ["--list"]:
        for scene in scenes.SCENES.values():
            print(f"{scene.name:16} {scene.title}")
        return 0
    # --tidy tidies the raw casts already kept, recording nothing
    only_tidy = "--tidy" in names
    for name in [name for name in names if name != "--tidy"]:
        scene = scenes.SCENES[name]
        if only_tidy:
            print(f"tidied {tidy(scene)}", flush=True)
            continue
        print(f"recording {name} ...", flush=True)
        print(f"  wrote {record(scene)}", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
