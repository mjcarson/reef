"""Checks the docs' links and media: every relative link, image, cast and video in README.md and docs/src
resolves, every heading anchor they name exists, and in the built book each image loads, each cast plays,
each video loads and no page logs an error.

    ~/.venvs/reef/bin/python docs/record/check.py [--static]

`--static` checks the links alone, without building or opening the book.
"""

import functools
import http.server
import re
import subprocess
import sys
import threading
from pathlib import Path
from urllib.parse import unquote

# the repo, its README and its docs
ROOT = Path(__file__).resolve().parents[2]
DOCS = ROOT / "docs"
SRC = DOCS / "src"
# a port no other check or server here uses
PORT = 12176

# a markdown link or image, and the HTML attributes that name a file
LINK = re.compile(r"!?\[(?:[^\]\[]|\[[^\]]*\])*\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)")
ATTR = re.compile(r"""\b(?:src|poster|srcset|href)="([^"]+)\"""")
# what a page is checked for in the browser
MEDIA = re.compile(r"\.(png|jpe?g|gif|cast|mp4)\b")


def fenceless(text):
    """Drops a markdown file's fenced code blocks.

    Args:
        text: The file's text

    Returns:
        Its text with each fenced block blanked
    """
    # fences of three or more backticks, matched by their own length
    return re.sub(r"(?ms)^(`{3,})[^\n]*\n.*?^\1\s*$", "", text)


def prose(text):
    """Drops a markdown file's code, fenced and inline, so examples in it aren't checked as links.

    Args:
        text: The file's text

    Returns:
        Its text with each code block and span blanked
    """
    return re.sub(r"`[^`\n]*`", "", fenceless(text))


def slug(heading):
    """Makes a heading's anchor as mdbook does: alphanumerics, `-` and `_` kept, whitespace as `-`.

    Args:
        heading: The heading's text, its markup included

    Returns:
        Its anchor
    """
    # a link's text kept, code and emphasis marks dropped
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading).replace("`", "").replace("*", "")
    return "".join(
        "-" if char.isspace() else char.lower() for char in text.strip() if char.isalnum() or char in "-_" or char.isspace()
    )


@functools.cache
def anchors(path):
    """Lists the heading anchors a markdown file has.

    Args:
        path: The file

    Returns:
        Its anchors, as a set
    """
    text = fenceless(path.read_text())
    return {slug(line.lstrip("#")) for line in text.splitlines() if re.match(r"#{1,6} ", line)}


def targets(path):
    """Lists the relative targets a markdown file links or embeds.

    Args:
        path: The file

    Returns:
        Each target as written, with its line
    """
    found = []
    for number, line in enumerate(prose(path.read_text()).splitlines(), 1):
        for match in [*LINK.finditer(line), *ATTR.finditer(line)]:
            target = match.group(1)
            # other sites, mail, and reef's own link schemes
            if re.match(r"^[a-z][a-z0-9+.-]*:", target):
                continue
            found.append((number, target))
    return found


def check_static():
    """Checks every relative link, image, cast and video in the README and the docs.

    Returns:
        Each problem, as text
    """
    problems = []
    files = [ROOT / "README.md", *sorted(SRC.rglob("*.md"))]
    for path in files:
        for number, target in targets(path):
            file, _, anchor = target.partition("#")
            dest = path if not file else (path.parent / unquote(file)).resolve()
            where = f"{path.relative_to(ROOT)}:{number}"
            if not dest.exists():
                problems.append(f"{where}: {target} is not there")
                continue
            if anchor and dest.suffix == ".md" and anchor not in anchors(dest):
                problems.append(f"{where}: {target} names no heading of {dest.relative_to(ROOT)}")
    # every page SUMMARY.md lists, and every page listed
    summary = (SRC / "SUMMARY.md").read_text()
    listed = {(SRC / link).resolve() for link in re.findall(r"\]\(([^)]+\.md)\)", summary)}
    for page in SRC.rglob("*.md"):
        if page.name != "SUMMARY.md" and page.resolve() not in listed:
            problems.append(f"{page.relative_to(ROOT)} is in no chapter of SUMMARY.md")
    return problems


def media_pages():
    """Lists the docs' pages that show media, as the paths of their built pages.

    Returns:
        Each page's path from the book's root, as .html
    """
    pages = []
    for path in sorted(SRC.rglob("*.md")):
        if any(MEDIA.search(target) for _, target in targets(path)):
            pages.append(path.relative_to(SRC).with_suffix(".html").as_posix())
    return pages


def check_live():
    """Builds the book, serves it, and checks each page's media in Chromium.

    Returns:
        Each problem, as text
    """
    from playwright.sync_api import sync_playwright

    subprocess.run(["mdbook", "build", str(DOCS)], check=True, capture_output=True)
    handler = functools.partial(QuietHandler, directory=str(DOCS / "book"))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    problems = []
    try:
        with sync_playwright() as play:
            browser = play.chromium.launch()
            page = browser.new_page(viewport={"width": 1280, "height": 900})
            errors = []
            page.on("pageerror", lambda error: errors.append(str(error)[:200]))
            page.on("console", lambda msg: errors.append(msg.text[:200]) if console_error(msg) else None)
            for path in media_pages():
                errors.clear()
                page.goto(f"http://127.0.0.1:{PORT}/{path}")
                page.wait_for_load_state("networkidle")
                problems += check_page(page, path)
                problems += [f"{path}: logged {error}" for error in errors]
                print(f"checked {path}", flush=True)
            browser.close()
    finally:
        server.shutdown()
    return problems


def check_page(page, path):
    """Checks one built page's images, casts and videos.

    Args:
        page: The browser's page, on it
        path: Its path, for the problems' text

    Returns:
        Each problem, as text
    """
    problems = []
    # every image drawn, the casts' among them gone to players
    broken = page.evaluate(
        "() => [...document.querySelectorAll('.content img')]"
        ".filter(img => !img.complete || img.naturalWidth === 0).map(img => img.getAttribute('src'))"
    )
    problems += [f"{path}: image {src} doesn't load" for src in broken]
    # every cast a player, and each plays its first text
    casts = page.locator(".content .docs-cast")
    for index in range(casts.count()):
        cast = casts.nth(index)
        try:
            cast.locator(".ap-wrapper").wait_for(timeout=10000)
            cast.scroll_into_view_if_needed()
            cast.locator(".ap-wrapper").click()
            page.wait_for_function(
                "(el) => el.querySelector('.ap-term')?.textContent.trim().length > 0",
                arg=cast.element_handle(), timeout=15000,
            )
        except Exception as error:
            problems.append(f"{path}: cast {index + 1} ({cast.get_attribute('title')}) doesn't play: {str(error)[:120]}")
    # every video loaded far enough to show a frame
    videos = page.locator(".content video")
    for index in range(videos.count()):
        video = videos.nth(index)
        try:
            page.wait_for_function("(v) => v.readyState >= 2", arg=video.element_handle(), timeout=15000)
        except Exception:
            problems.append(f"{path}: video {video.get_attribute('src')} doesn't load")
    return problems


def console_error(msg):
    """Says whether a console message is an error of the docs' own.

    mdbook's own script listens for `unload`, which Chromium reports as a policy violation on
    every page, so that one is left out.

    Args:
        msg: The console message

    Returns:
        Whether it is an error to report
    """
    return msg.type == "error" and "unload is not allowed" not in msg.text


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    """Serves the built book without logging each request"""

    def log_message(self, *args):
        """Logs nothing."""


def main():
    """Runs the checks the command line asks for, and fails if any finds a problem."""
    problems = check_static()
    print(f"static: {len(problems)} problem(s)", flush=True)
    if "--static" not in sys.argv:
        problems += check_live()
    for problem in problems:
        print(f"problem: {problem}")
    print(f"--- {'failed: ' + str(len(problems)) if problems else 'failed: none'}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
