"""Prints a cast's text as its terminal last showed each line, for reading one over without a player.

    python show.py CAST
"""

import json
import re
import sys
from pathlib import Path


def main():
    """Prints the cast named on the command line as plain text, with its length and size."""
    path = Path(sys.argv[1])
    lines = path.read_text().splitlines()
    events = [json.loads(line) for line in lines[1:]]
    text = "".join(event[2] for event in events if event[1] == "o")
    # colours and cursor moves dropped, carriage returns resolved to the line's last state
    plain = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", text)
    out = []
    for line in plain.split("\n"):
        out.append(line.rstrip("\r").split("\r")[-1])
    print("\n".join(out))
    print(f"--- {len(events)} events, {events[-1][0]:.1f} s, {path.stat().st_size / 1e3:.0f} kB")
    for leak in ("claude-1000", "/home/mcarson", "token = "):
        if leak in text:
            print(f"--- LEAK: {leak!r} appears")
    return 0


if __name__ == "__main__":
    sys.exit(main())
