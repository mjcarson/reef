"""Tidies a raw asciicast v2 recording for the docs: hides scratch paths, caps pauses, and plays builds short.

    python squeeze.py RAW.cast OUT.cast [--gap 1.5] [--replace OLD=NEW]... [--fast START..END=SECONDS]...

A fast span starts at the first output matching START and ends at the next matching END. Its events are
merged into frames and spread evenly over SECONDS, so a long build plays in a few seconds while every byte
it wrote still reaches the terminal, in order.
"""

import argparse
import json
import re
import sys
from pathlib import Path

# how many frames a second a fast span is drawn at
FAST_FPS = 15
# a terminal's colour and cursor sequences
ESCAPE = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")


def read_cast(path):
    """Reads an asciicast v2 file into its header and its events.

    Args:
        path: The cast's path

    Returns:
        The header as a dict and the events as a list of [time, code, data] lists
    """
    # the first line is the header, the rest one event each
    lines = Path(path).read_text().splitlines()
    header = json.loads(lines[0])
    if header.get("version") != 2:
        raise SystemExit(f"{path}: not an asciicast v2 file")
    events = [json.loads(line) for line in lines[1:] if line.strip()]
    return header, events


def write_cast(path, header, events):
    """Writes a header and events as an asciicast v2 file.

    Args:
        path: Where to write it
        header: The cast's header
        events: Its [time, code, data] events, times in seconds from the start
    """
    # one JSON document a line, times rounded to the microsecond
    out = [json.dumps(header)]
    out.extend(json.dumps([round(time, 6), code, data]) for time, code, data in events)
    Path(path).write_text("\n".join(out) + "\n")


def replace(events, pairs):
    """Replaces text in every output event, such as a scratch HOME with the path a reader would have.

    Args:
        events: The cast's events
        pairs: (old, new) pairs, applied in order

    Returns:
        The events with each output's text replaced
    """
    # only output events carry text a reader sees
    for event in events:
        if event[1] == "o":
            for old, new in pairs:
                event[2] = event[2].replace(old, new)
    return events


def find(events, pattern, start):
    """Finds the first output event at or after an index whose text, joined to what follows, matches a pattern.

    Args:
        events: The cast's events
        pattern: A compiled regex
        start: The index to look from

    Returns:
        The index of the event the match starts in, or None
    """
    # join the outputs, their colours dropped, remembering where each event's text starts
    offsets = []
    text = []
    length = 0
    for index in range(start, len(events)):
        if events[index][1] == "o":
            plain = ESCAPE.sub("", events[index][2])
            offsets.append((length, index))
            text.append(plain)
            length += len(plain)
    joined = "".join(text)
    found = pattern.search(joined)
    if not found:
        return None
    # the last event that starts at or before the match
    hit = None
    for offset, index in offsets:
        if offset > found.start():
            break
        hit = index
    return hit


def gaps(events):
    """Turns events' absolute times into the gap before each.

    Args:
        events: The cast's events

    Returns:
        The gap before each event, in seconds
    """
    # the first event's gap is its own time
    out = []
    last = 0.0
    for time, _, _ in events:
        out.append(max(time - last, 0.0))
        last = time
    return out


def squeeze(events, gap, spans):
    """Caps pauses and plays each fast span over the seconds given for it.

    Args:
        events: The cast's events
        gap: The longest pause kept, in seconds
        spans: (start, end, seconds) triples: compiled regexes and a duration

    Returns:
        The retimed events
    """
    # find each span's first and last event, in order
    ranges = []
    cursor = 0
    for start, end, seconds in spans:
        first = find(events, start, cursor)
        if first is None:
            raise SystemExit(f"no output matches the fast span's start {start.pattern!r}")
        last = find(events, end, first + 1)
        if last is None:
            raise SystemExit(f"no output matches the fast span's end {end.pattern!r}")
        ranges.append((first, last, seconds))
        cursor = last + 1
    before = gaps(events)
    out = []
    time = 0.0
    index = 0
    for first, last, seconds in ranges:
        # the events before the span keep their gaps, capped
        while index < first:
            time += min(before[index], gap)
            out.append([time, events[index][1], events[index][2]])
            index += 1
        # the span's outputs merged into frames spread evenly over its seconds
        time += min(before[index], gap)
        frames = max(int(seconds * FAST_FPS), 1)
        span = events[first:last]
        per = max(len(span) // frames, 1)
        step = seconds / max((len(span) + per - 1) // per, 1)
        for chunk in range(0, len(span), per):
            data = "".join(event[2] for event in span[chunk:chunk + per] if event[1] == "o")
            if data:
                out.append([time, "o", data])
            time += step
        index = last
    # the events after the last span keep their gaps, capped
    while index < len(events):
        time += min(before[index], gap)
        out.append([time, events[index][1], events[index][2]])
        index += 1
    return out


def parse_fast(text):
    """Parses a fast span given as START..END=SECONDS.

    Args:
        text: The span as given on the command line

    Returns:
        The (start, end, seconds) triple, its regexes compiled
    """
    # the seconds after the last '=', the patterns either side of '..'
    spec, _, seconds = text.rpartition("=")
    start, _, end = spec.partition("..")
    return re.compile(start), re.compile(end), float(seconds)


def tidy(raw, out, gap=1.5, pairs=(), spans=()):
    """Reads a raw cast, hides its paths, caps its pauses, plays its spans fast and writes it.

    Args:
        raw: The raw cast's path
        out: Where to write the tidied cast
        gap: The longest pause kept, in seconds
        pairs: (old, new) text replacements
        spans: (start, end, seconds) fast spans
    """
    header, events = read_cast(raw)
    # drop what the recording host's environment and paths said, and the cap now baked in
    for key in ("env", "command", "idle_time_limit"):
        header.pop(key, None)
    events = replace(events, pairs)
    events = squeeze(trim_tail(events), gap, list(spans))
    write_cast(out, header, events)


def trim_tail(events):
    """Drops what the shell printed as it was hung up, after its last prompt.

    Args:
        events: The cast's events

    Returns:
        The events up to the last that shows more than a hangup's notice
    """
    # the shell's exit status, then outputs that are only escape sequences, whitespace or the notice
    while events:
        if events[-1][1] == "o":
            plain = ESCAPE.sub("", events[-1][2]).strip()
            if plain not in ("", "Hangup", "exit"):
                break
        elif events[-1][1] != "x":
            break
        events = events[:-1]
    return events


def main():
    """Tidies one cast as the command line says."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("raw")
    parser.add_argument("out")
    parser.add_argument("--gap", type=float, default=1.5)
    parser.add_argument("--replace", action="append", default=[])
    parser.add_argument("--fast", action="append", default=[])
    args = parser.parse_args()
    # OLD=NEW pairs, split at the first '='
    pairs = [tuple(pair.split("=", 1)) for pair in args.replace]
    tidy(args.raw, args.out, args.gap, pairs, [parse_fast(span) for span in args.fast])
    return 0


if __name__ == "__main__":
    sys.exit(main())
