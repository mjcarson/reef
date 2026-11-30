"""Takes the docs' screenshots: europa's central reef in a browser, and shoal's plan exported as a book.

    python shots.py app          # europa's app, signed in as demo
    python shots.py tour         # the tour's plan alone, once its cast has made it
    python shots.py book URL     # a built book served at URL, such as shoal's scans plan
    python shots.py quick URL    # the install guide's launch book served at URL

Each shot is written to docs/src/media/shots/. The app's are taken signed in by the token in
`REEF_DOCS_CREDENTIALS`, a credentials file `reef login` wrote for demo, against `REEF_DOCS_URL`
(default https://europa2:11443).
"""

import os
import re
import sys
import tomllib
from pathlib import Path

from playwright.sync_api import sync_playwright

# where the shots go
SHOTS = Path(__file__).resolve().parent.parent / "src" / "media" / "shots"
# europa's central reef, as other hosts reach it
URL = os.environ.get("REEF_DOCS_URL", "https://europa2:11443")
# the plan page's own diagram, apart from any a docs pane draws
PLAN_VIEW = ".reef-app-stage > .reef.reef-page"
PLAN_SVG = PLAN_VIEW + " > .reef-stage > .reef-svg"


def token():
    """Reads demo's token from the credentials file reef login wrote.

    Returns:
        The token for URL
    """
    path = os.environ.get("REEF_DOCS_CREDENTIALS")
    if not path:
        raise SystemExit("set REEF_DOCS_CREDENTIALS to the credentials.toml `reef login --user demo` wrote")
    return tomllib.loads(Path(path).read_text())["servers"][URL]["token"]


def app_context(browser, width=1400, height=900, dark=False):
    """Opens a browser context signed in to the app as demo.

    Args:
        browser: The browser to open it in
        width: The viewport's width
        height: The viewport's height
        dark: Whether the page prefers a dark scheme

    Returns:
        The context
    """
    context = browser.new_context(
        ignore_https_errors=True,
        viewport={"width": width, "height": height},
        color_scheme="dark" if dark else "light",
    )
    # a CLI token works as the browser's sign-in cookie
    context.add_cookies([{"name": "reef_sign_in", "value": token(), "url": URL}])
    return context


def open_plan(page, plan):
    """Opens a plan's page and waits for its diagram.

    Args:
        page: The page to open it in
        plan: The plan as project/plan
    """
    page.goto(f"{URL}/plans/{plan}")
    page.wait_for_selector(PLAN_SVG + " .reef-node", timeout=30000)
    # layout and the live stream settle
    page.wait_for_timeout(2000)


def select(page, scope, node):
    """Selects a node through the diagram's search, which opens its groups and its sidebar.

    Args:
        page: The page
        scope: The selector of the diagram's `.reef` element
        node: The node's id
    """
    search = page.locator(scope + " .reef-search")
    search.fill(node)
    search.press("Enter")
    page.wait_for_function(
        "([scope, node]) => document.querySelector(scope + ' .reef-side .reef-id')?.textContent === node",
        arg=[scope, node], timeout=20000,
    )
    # the search box emptied again, so the shot shows the diagram as a reader leaves it
    search.fill("")
    page.wait_for_timeout(1200)


def tab(page, name):
    """Opens one of the app's sidebar tabs.

    Args:
        page: The page
        name: The tab's label, such as Changes
    """
    page.locator(".reef-side .reef-app-tab", has_text=re.compile(rf"^{name}")).first.click()
    page.wait_for_timeout(2000)


def fit(page, scope):
    """Fits the whole diagram in its view.

    Args:
        page: The page
        scope: The selector of the diagram's `.reef` element
    """
    page.locator(scope + " .reef-toolbar button[data-act=fit]").click()
    page.wait_for_timeout(800)


def shoot(target, name):
    """Saves a screenshot of a page or an element.

    Args:
        target: A page or a locator
        name: The shot's file name
    """
    SHOTS.mkdir(parents=True, exist_ok=True)
    target.screenshot(path=str(SHOTS / name))
    print(f"wrote {SHOTS / name}", flush=True)


# scrolls an element into its scrolling parent: its top under the sticky heads, or its foot at the bottom
SCROLL = """([sel, end]) => {
    const el = document.querySelector(sel);
    if (!el) return;
    el.scrollIntoView({block: end ? 'end' : 'start'});
    let box = el.parentElement;
    while (box && !(box.scrollHeight > box.clientHeight && getComputedStyle(box).overflowY !== 'visible')) {
        box = box.parentElement;
    }
    if (box) box.scrollTop += end ? 40 : -90;
}"""


def shoot_side(page, name, at=None, end=False):
    """Saves a screenshot of the open sidebar, scrolled to a section, without the legend under its foot.

    Args:
        page: The page
        name: The shot's file name
        at: A selector inside the sidebar to scroll to first, if any
        end: Whether to scroll its foot to the bottom rather than its top to the top
    """
    side = page.locator(".reef-side").first
    if at:
        page.evaluate(SCROLL, [".reef-side " + at, end])
        page.wait_for_timeout(800)
    box = side.bounding_box()
    SHOTS.mkdir(parents=True, exist_ok=True)
    clip = {"x": box["x"], "y": box["y"], "width": box["width"], "height": box["height"] - 34}
    page.screenshot(path=str(SHOTS / name), clip=clip)
    print(f"wrote {SHOTS / name}", flush=True)


def app(browser):
    """Takes the shots of europa's app.

    Args:
        browser: The browser to take them in
    """
    # the front page, every project and plan summed up
    context = app_context(browser, 1200, 470)
    page = context.new_page()
    page.goto(URL + "/")
    page.wait_for_selector(".reef-app-plan-row", timeout=30000)
    page.wait_for_timeout(1500)
    shoot(page, "app-explorer.png")
    context.close()
    # reef's own plan, its groups closed
    context = app_context(browser)
    page = context.new_page()
    open_plan(page, "reef/central")
    shoot(page, "app-plan.png")
    context.close()
    context = app_context(browser)
    page = context.new_page()
    open_plan(page, "reef/central")
    # a node's sidebar: why, what, its criteria and their evidence
    select(page, PLAN_VIEW, "C159")
    shoot(page, "app-sidebar.png")
    shoot_side(page, "app-criteria.png", at=".reef-acc-list > li:last-child", end=True)
    for label, name in (("Changes", "app-changes.png"), ("History", "app-history.png"), ("Timeline", "app-node-timeline.png")):
        tab(page, label)
        shoot_side(page, name)
    # a node's test runs
    select(page, PLAN_VIEW, "C157")
    tab(page, "Tests")
    shoot_side(page, "app-tests.png")
    page.locator(".reef-side .reef-close").first.click()
    # the plan's timeline and its docs
    page.click(".reef-app-bar [data-pane=timeline]")
    page.wait_for_selector(".reef-app-activity-main .reef-app-write", timeout=30000)
    page.wait_for_timeout(1500)
    shoot(page, "app-timeline.png")
    page.click(".reef-app-bar [data-pane=docs]")
    page.wait_for_timeout(3000)
    shoot(page, "app-docs.png")
    page.click(".reef-app-bar [data-pane=graph]")
    context.close()


def book(browser, root):
    """Takes the shots of shoal's scans plan, exported from europa and built as a book.

    Args:
        browser: The browser to take them in
        root: The URL the built book is served at
    """
    context = browser.new_context(viewport={"width": 1400, "height": 900})
    # mdbook's own sidebar closed, as its ☰ leaves it, so the plan has the page
    context.add_init_script("try { localStorage.setItem('mdbook-sidebar', 'hidden') } catch (e) {}")
    page = context.new_page()
    view = ".reef"
    # the whole plan, full width
    page.goto(root.rstrip("/") + "/future-work/scans/whole-plan.html")
    page.wait_for_selector(".reef .reef-node", timeout=30000)
    page.wait_for_timeout(1500)
    # centred on the middle of the plan at reading size, the sidebar closed again
    select(page, view, "M24")
    page.locator(".reef-side .reef-close").first.click()
    page.wait_for_timeout(1000)
    shoot(page, "book-plan.png")
    # a node with figures: its sidebar's charts and criteria
    select(page, view, "polled-queues")
    shoot(page, "book-sidebar.png")
    shoot_side(page, "book-perf.png", at=".reef-perf-body")
    page.locator(".reef-side .reef-close").first.click()
    # a node with criteria and their pills
    select(page, view, "F156")
    shoot_side(page, "book-acceptance.png", at=".reef-acc-list")
    context.close()


def quick(browser, root):
    """Takes the shot of the install guide's launch book.

    Args:
        browser: The browser to take it in
        root: The URL the built book is served at
    """
    context = browser.new_context(viewport={"width": 1200, "height": 800})
    page = context.new_page()
    page.goto(root.rstrip("/") + "/chapter_1.html")
    page.wait_for_selector(".reef .reef-node", timeout=30000)
    page.wait_for_timeout(1500)
    select(page, ".reef", "L2")
    shoot(page, "book-quickstart.png")
    context.close()


def tour(browser):
    """Takes the shot of the tour's plan, once the tour's cast has made it.

    Args:
        browser: The browser to take it in
    """
    context = app_context(browser, 1400, 760)
    page = context.new_page()
    open_plan(page, "shoal/tour")
    select(page, PLAN_VIEW, "T1")
    shoot(page, "app-tour.png")
    context.close()


def main():
    """Takes the shots the command line names."""
    what = sys.argv[1] if len(sys.argv) > 1 else "app"
    with sync_playwright() as play:
        browser = play.chromium.launch()
        if what == "app":
            app(browser)
            tour(browser)
        elif what == "tour":
            tour(browser)
        elif what == "book":
            book(browser, sys.argv[2])
        elif what == "quick":
            quick(browser, sys.argv[2])
        else:
            raise SystemExit(__doc__)
        browser.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
