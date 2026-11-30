"""Records the docs' browser clips: europa's app, and shoal's plan exported as a book.

    python clips.py app          # europa's app, signed in as demo
    python clips.py book URL     # the shoal book served at URL

Frames come from Chrome's own screencast, sharper than Playwright's video, and a drawn cursor shows where
each click lands. ffmpeg turns them into an H.264 mp4 for the docs and a palette GIF for the README, both
written to docs/src/media/clips/. The app's clip signs in as shots.py does, by `REEF_DOCS_CREDENTIALS`.
"""

import base64
import shutil
import subprocess
import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

import shots

# where the clips and their frames go
HERE = Path(__file__).resolve().parent
CLIPS = HERE.parent / "src" / "media" / "clips"
WORK = HERE / "work" / "clips"
# the browser's size, which is the clip's
WIDTH = 1280
HEIGHT = 800

# a cursor drawn where the mouse is, since a headless browser draws none
CURSOR = """
addEventListener('DOMContentLoaded', () => {
    const dot = document.createElement('div');
    dot.style.cssText = 'position:fixed;left:-40px;top:-40px;width:20px;height:20px;margin:-10px 0 0 -10px;'
        + 'border-radius:50%;background:rgba(230,80,40,.5);border:2px solid #fff;'
        + 'box-shadow:0 0 0 1px rgba(0,0,0,.45);pointer-events:none;z-index:2147483647;transition:transform .1s';
    document.documentElement.appendChild(dot);
    addEventListener('mousemove', (e) => { dot.style.left = e.clientX + 'px'; dot.style.top = e.clientY + 'px'; }, true);
    addEventListener('mousedown', () => { dot.style.transform = 'scale(.6)'; }, true);
    addEventListener('mouseup', () => { dot.style.transform = ''; }, true);
});
"""


class Screencast:
    """Chrome's screencast of one page, its frames kept with the time each was painted"""

    def __init__(self, page, name):
        """Starts the screencast.

        Args:
            page: The page to record
            name: The clip's name
        """
        self.page = page
        self.dir = WORK / name
        if self.dir.exists():
            shutil.rmtree(self.dir)
        self.dir.mkdir(parents=True)
        self.frames = []
        self.cdp = page.context.new_cdp_session(page)
        self.cdp.on("Page.screencastFrame", self.frame)
        self.cdp.send(
            "Page.startScreencast",
            {"format": "jpeg", "quality": 92, "maxWidth": WIDTH, "maxHeight": HEIGHT, "everyNthFrame": 1},
        )

    def frame(self, event):
        """Keeps one painted frame and acknowledges it, so Chrome sends the next.

        Args:
            event: The screencastFrame event
        """
        path = self.dir / f"frame-{len(self.frames):05}.jpg"
        path.write_bytes(base64.b64decode(event["data"]))
        self.frames.append((event["metadata"]["timestamp"], path))
        self.cdp.send("Page.screencastFrameAck", {"sessionId": event["sessionId"]})

    def stop(self, hold=1.5):
        """Stops the screencast and writes ffmpeg's list of frames and how long each shows.

        Args:
            hold: How long the last frame shows, in seconds

        Returns:
            The list's path
        """
        self.page.wait_for_timeout(300)
        self.cdp.send("Page.stopScreencast")
        listing = self.dir / "frames.txt"
        lines = []
        for index, (time, path) in enumerate(self.frames):
            last = index == len(self.frames) - 1
            duration = hold if last else max(self.frames[index + 1][0] - time, 0.001)
            lines.append(f"file '{path}'\nduration {duration:.4f}")
        # the concat demuxer takes the last file's duration only when it is listed again
        lines.append(f"file '{self.frames[-1][1]}'")
        listing.write_text("\n".join(lines) + "\n")
        return listing


def encode(listing, name, gif_width=960, gif_fps=10):
    """Encodes a screencast's frames as an mp4 for the docs and a GIF for the README.

    Args:
        listing: ffmpeg's list of frames
        name: The clip's name
        gif_width: The GIF's width in pixels
        gif_fps: The GIF's frames a second
    """
    CLIPS.mkdir(parents=True, exist_ok=True)
    base = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i", str(listing)]
    # a constant 25 fps H.264 that every browser plays
    subprocess.run(
        [*base, "-vf", "fps=25,format=yuv420p", "-c:v", "libx264", "-preset", "slow", "-crf", "24",
         "-movflags", "+faststart", "-an", str(CLIPS / f"{name}.mp4")],
        check=True,
    )
    # a GIF with a palette made for its own frames
    palette = (
        f"fps={gif_fps},scale={gif_width}:-1:flags=lanczos,split[a][b];"
        "[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle"
    )
    subprocess.run([*base, "-vf", palette, "-loop", "0", str(CLIPS / f"{name}.gif")], check=True)
    for ext in ("mp4", "gif"):
        size = (CLIPS / f"{name}.{ext}").stat().st_size / 1e6
        print(f"wrote {CLIPS / name}.{ext} ({size:.1f} MB)", flush=True)


def glide(page, target, click=True):
    """Moves the cursor to an element's middle as a hand would, then clicks it.

    Args:
        page: The page
        target: A locator
        click: Whether to click once there
    """
    box = target.first.bounding_box()
    x = box["x"] + box["width"] / 2
    y = box["y"] + box["height"] / 2
    page.mouse.move(x, y, steps=28)
    page.wait_for_timeout(250)
    if click:
        page.mouse.down()
        page.wait_for_timeout(90)
        page.mouse.up()


def drag(page, start, end, steps=40):
    """Drags from one point to another, as a pan of the diagram.

    Args:
        page: The page
        start: Where to press, as (x, y)
        end: Where to let go, as (x, y)
        steps: How many moves the drag takes
    """
    page.mouse.move(*start, steps=20)
    page.mouse.down()
    page.mouse.move(*end, steps=steps)
    page.mouse.up()


def search(page, scope, text):
    """Types a node's id into a diagram's search and goes to it.

    Args:
        page: The page
        scope: The selector of the diagram's `.reef` element
        text: What to type
    """
    box = page.locator(scope + " .reef-search")
    glide(page, box)
    page.keyboard.type(text, delay=140)
    page.wait_for_timeout(500)
    page.keyboard.press("Enter")


def app(browser):
    """Records europa's app: the explorer, reef's plan, a node's sidebar, its changes, the timeline and the docs.

    Args:
        browser: The browser to record in
    """
    context = shots.app_context(browser, WIDTH, HEIGHT)
    context.add_init_script(CURSOR)
    page = context.new_page()
    page.goto(shots.URL + "/")
    page.wait_for_selector(".reef-app-plan-row", timeout=30000)
    page.wait_for_timeout(1500)
    cast = Screencast(page, "central-app")
    page.mouse.move(WIDTH / 2, HEIGHT - 80)
    page.wait_for_timeout(1800)
    # into reef's own plan from the explorer
    glide(page, page.get_by_role("link", name="central", exact=True))
    page.wait_for_selector(shots.PLAN_SVG + " .reef-node", timeout=30000)
    page.wait_for_timeout(2500)
    # a pan across the plan
    drag(page, (900, 600), (760, 430))
    page.wait_for_timeout(1200)
    # to C159 by the search: its group opens and its sidebar shows why and what
    search(page, shots.PLAN_VIEW, "C159")
    page.wait_for_timeout(3000)
    # down the sidebar to its criteria and the screenshot that shows one met
    side = page.locator(".reef-side").first.bounding_box()
    page.mouse.move(side["x"] + side["width"] / 2, side["y"] + side["height"] / 2, steps=20)
    for _ in range(22):
        page.mouse.wheel(0, 120)
        page.wait_for_timeout(90)
    page.wait_for_timeout(2500)
    # its changes, outlined by symbol
    glide(page, page.locator(".reef-side .reef-app-tab", has_text="Changes"))
    page.wait_for_timeout(3500)
    # the plan's timeline and its docs
    glide(page, page.locator(".reef-app-bar [data-pane=timeline]"))
    page.wait_for_timeout(3500)
    glide(page, page.locator(".reef-app-bar [data-pane=docs]"))
    page.wait_for_timeout(3000)
    glide(page, page.locator(".reef-app-bar [data-pane=graph]"))
    page.wait_for_timeout(2000)
    encode(cast.stop(), "central-app")
    context.close()


def book(browser, root):
    """Records shoal's plan as a book: the whole plan zoomed into, a group opened, a node's figures, its page.

    Args:
        browser: The browser to record in
        root: The URL the built book is served at
    """
    context = browser.new_context(viewport={"width": WIDTH, "height": HEIGHT})
    context.add_init_script("try { localStorage.setItem('mdbook-sidebar', 'hidden') } catch (e) {}")
    context.add_init_script(CURSOR)
    page = context.new_page()
    page.goto(root.rstrip("/") + "/future-work/scans/whole-plan.html")
    page.wait_for_selector(".reef .reef-node", timeout=30000)
    page.wait_for_timeout(1000)
    shots.fit(page, ".reef")
    page.wait_for_timeout(800)
    page.mouse.move(WIDTH / 2, 120)
    cast = Screencast(page, "book-viewer")
    page.wait_for_timeout(1500)
    # zoomed into the middle of the plan, a plain scroll on a full-page view
    middle = page.locator(".reef .reef-node", has=page.locator(".reef-label", has_text="M24 Scans on one node"))
    box = middle.first.bounding_box()
    page.mouse.move(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2, steps=30)
    # a step at a time until its box is at reading size
    for _ in range(60):
        box = middle.first.bounding_box()
        if box["width"] >= 150:
            break
        page.mouse.wheel(0, -40)
        page.wait_for_timeout(70)
    page.wait_for_timeout(1500)
    # a pan, then a group opened in place
    drag(page, (700, 560), (700, 380))
    page.wait_for_timeout(1000)
    group = page.locator(".reef .reef-node", has=page.locator(".reef-label", has_text="After M24, its steps"))
    glide(page, group.locator(".reef-expand"))
    page.wait_for_timeout(2500)
    # a node's sidebar, its figures and their change
    search(page, ".reef", "polled-queues")
    page.wait_for_timeout(2500)
    side = page.locator(".reef-side").first.bounding_box()
    page.mouse.move(side["x"] + side["width"] / 2, side["y"] + side["height"] / 2, steps=20)
    for _ in range(16):
        page.mouse.wheel(0, 120)
        page.wait_for_timeout(90)
    page.wait_for_timeout(2500)
    # back up the sidebar, and to its own page in the book
    for _ in range(16):
        page.mouse.wheel(0, -240)
        page.wait_for_timeout(40)
    page.wait_for_timeout(600)
    glide(page, page.locator(".reef-side").get_by_text("Open page", exact=True))
    page.wait_for_timeout(3000)
    encode(cast.stop(), "book-viewer")
    context.close()


def main():
    """Records the clip the command line names."""
    what = sys.argv[1] if len(sys.argv) > 1 else "app"
    with sync_playwright() as play:
        browser = play.chromium.launch()
        if what == "app":
            app(browser)
        elif what == "book":
            book(browser, sys.argv[2])
        else:
            raise SystemExit(__doc__)
        browser.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
