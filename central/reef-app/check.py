"""Drives reef-app in headless Chromium, over plans put through the `reef` CLI.

Each step checks one of M4's to M11's criteria, or how the app shows a node's work, in the browser, printing `ok` or `FAILED` and what
it saw; the script exits 1 if any failed. Every server speaks HTTPS, with reef's own certificate made
under its directory's `certs`, so nothing touches the user's own, and every browser context takes
that certificate unchecked. Every server asks its callers to sign in, so the first has a user of the
check's own, `check`, whose login the check's CLI keeps in a credentials file of its own and whose
token its own calls and its browser's cookie carry. C48's sign-in runs last, on a server of its own,
its first user added there (127.0.0.1:12191, its data under the same directory's `sign-in`), then C51's, on another
that serves other hosts beside it (127.0.0.1:12192 and 12193, under `origin`), with a page of
another origin served from 127.0.0.1:12194, then C85's eight tabs, on a third (127.0.0.1:12197 and
12198, under `tabs`), then C77's account page, on a fourth (127.0.0.1:12196, under `account`),
then C50's authors (127.0.0.1:12199, under `authors`), C89's (127.0.0.1:12189, under `acts`),
C136's preferences (127.0.0.1:12195, under `preferences`) and C183's nodes lit by who and when
(127.0.0.1:12187, under `worked`).

It runs everything itself: it builds the CLI, writes a config of its own (the app on
127.0.0.1:12190, shoal's data under central/target/tmp/reef-app-check), registers a scratch repo,
starts the server dx built, and stops the server's whole process group at the end, since an
orphaned server keeps shoal's data directory locked.

Build the app first, from central/reef-app, with no `RUSTFLAGS` exported:

    env -u RUSTFLAGS dx build @server --platform server --features embedded

then, with Playwright installed:

    python check.py [screenshot dir] [--release] [--only=c33,c35,c36,c50,c56,c73]

`--release` runs the server `dx build ... --release` built instead, which the timings in the
plan's figures are taken on. `--only` runs the checks whose names start with one of those given.
"""

import base64
import contextlib
import functools
import http.server
import json
import os
import re
import shutil
import signal
import ssl
import subprocess
import sys
import threading
import tomllib
import time
import urllib.error
import urllib.request
from pathlib import Path

from playwright.sync_api import TimeoutError as PlaywrightTimeout
from playwright.sync_api import sync_playwright

# reef's checkout, the app's crate, and where dx put the server it built
APP = Path(__file__).resolve().parent
REEF = APP.parent.parent
FLAGS = [arg for arg in sys.argv[1:] if arg.startswith("--")]
ARGS = [arg for arg in sys.argv[1:] if not arg.startswith("--")]
RELEASE = "--release" in FLAGS
ONLY = [name for flag in FLAGS if flag.startswith("--only=") for name in flag[len("--only="):].split(",")]
SERVER = REEF / f"central/target/dx/reef-app/{'release' if RELEASE else 'debug'}/web/server"
# where the check keeps its config, repo and shoal's data: under target, never a tmpfs /tmp
WORK = REEF / "central/target/tmp/reef-app-check"
ADDRESS = "127.0.0.1:12190"
URL = f"https://{ADDRESS}"
SHOTS = Path(ARGS[0]) if ARGS else WORK
# the check's own user on its first server, the first user there, and where the CLI keeps its login
ADMIN = "check"
CREDENTIALS = WORK / "credentials.toml"
# the checks that failed, and everything the page logged
failed = []
logs = []
# the mdbook build of the plan C54 draws, which reef-view draws, for C55 to compare against
BOOK = {}
# C48's server, which asks every caller to sign in, its own config, repo and data, and the
# password its user signs in with
SIGN_IN_WORK = WORK / "sign-in"
SIGN_IN_URL = "https://127.0.0.1:12191"
PASSWORD = "correct horse battery"
# C51's server, over plain HTTP and TLS, and the page of another origin that posts to it
ORIGIN_WORK = WORK / "origin"
ORIGIN_URL = "https://127.0.0.1:12192"
ORIGIN_TLS = "https://127.0.0.1:12193"
ELSEWHERE = "https://127.0.0.1:12194"
# C77's server, whose users and tokens the account page manages
ACCOUNT_WORK = WORK / "account"
ACCOUNT_URL = "https://127.0.0.1:12196"
# C85's server, its loopback port for its runner and other hosts' for the browser's tabs
TABS_WORK = WORK / "tabs"
TABS_URL = "https://127.0.0.1:12197"
TABS_TLS = "https://127.0.0.1:12198"
# C50's server, where two users each write and the app says who did what
ACTS_WORK = WORK / "acts"
ACTS_URL = "https://127.0.0.1:12189"
AUTHOR_WORK = WORK / "authors"
AUTHOR_URL = "https://127.0.0.1:12199"
# C136's server, where a user sets their preferences and overrides them for a project and a plan
PREFS_WORK = WORK / "preferences"
# C183's server, which ada and bob write to, for the nodes each added and took to done
WORKED_WORK = WORK / "worked"
WORKED_URL = "https://127.0.0.1:12187"
PREFS_URL = "https://127.0.0.1:12195"


# the check's own calls take each server's certificate unchecked, as its browser contexts do: the
# CLI's and the service's suites are what check that reef's own CA is trusted
UNCHECKED = ssl.create_default_context()
UNCHECKED.check_hostname = False
UNCHECKED.verify_mode = ssl.CERT_NONE


def address_of(url):
    """The host and port a server's root names, for `[api] address`."""
    return url.split("://", 1)[1]


def api_section(url, work):
    """A config's `[api]`: the server's loopback address, and its own certificates kept in its work directory;
    then its `[remotes]`, whose token key is kept there too, so no server here makes or reads the user's own (C159)."""
    return (f'[api]\naddress = "{address_of(url)}"\ncerts = "{work / "certs"}"\n\n'
            f'[remotes]\ntoken_key = "{work / "token.key"}"\n\n')


def check(label, ok, seen):
    """Prints whether a check held and what it saw, and remembers it if it didn't."""
    print(f"{'ok' if ok else 'FAILED'} {label}: {seen}")
    if not ok:
        failed.append(label)


def run(*args, cwd=None):
    """Runs a command, failing loudly if it fails, and returns what it printed."""
    done = subprocess.run(args, cwd=cwd, capture_output=True, text=True)
    if done.returncode != 0:
        raise RuntimeError(f"{' '.join(map(str, args))}: {done.stderr or done.stdout}")
    return done.stdout


def reef(*args, cwd=None):
    """Runs the reef CLI against the check's own config, signed in as the check's own user."""
    return run(REEF / "target/debug/reef", "--conf", WORK / "reef.toml", "--credentials", CREDENTIALS, *args,
               cwd=cwd or WORK / "repo")


def signed_in():
    """Adds the check's own user as its first server's first, an admin, from this host, and signs them in."""
    password = WORK / "password"
    password.write_text(PASSWORD + "\n")
    reef("user", "add", ADMIN, "--password-file", str(password))
    reef("login", "--user", ADMIN, "--password-file", str(password))


def token():
    """The token the check's own user signs in with, as its login keeps it."""
    kept = tomllib.loads(CREDENTIALS.read_text())
    return kept["servers"][URL]["token"]


def authed(url, data=None, method=None, headers=None):
    """A request to the check's first server, carrying its own user's token, as reef's own clients send one."""
    headers = dict(headers or {}, authorization=f"Bearer {token()}")
    return urllib.request.Request(url, data=data, method=method, headers=headers)


def signed(context):
    """A browser context signed in as the check's own user, its cookie carrying their token."""
    context.add_cookies([{"name": "reef_sign_in", "value": token(), "url": URL}])
    return context


def put(plan, yaml):
    """Puts a node's YAML in a plan of the check's project."""
    path = WORK / f"put-{plan}-{time.monotonic_ns()}.yaml"
    path.write_text(yaml)
    return reef("node", "put", str(path), "--plan", plan)


def git(*args):
    """Runs git in the check's repo as its own author, with no one's config."""
    run("git", "-C", WORK / "repo", "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
        "-c", "init.defaultBranch=main", *args)


def setup():
    """A fresh repo and config, and the CLI built."""
    if WORK.exists():
        shutil.rmtree(WORK)
    (WORK / "repo").mkdir(parents=True)
    git("init", "-q")
    git("commit", "-q", "--allow-empty", "-m", "start")
    (WORK / "reef.toml").write_text(
        f'{api_section(URL, WORK)}[shoal]\ndata = "{WORK / "shoal"}"\ncores = 1\n'
    )
    run("cargo", "build", "-q", "-p", "reef", cwd=REEF)
    run("cargo", "build", "-q", "--release", "-p", "mdbook-reef", cwd=REEF)


def start(conf=None, url=URL, log_path=None):
    """Starts the built server in a process group of its own, and waits for its JSON API.

    It waits on `/api/v1/me`, which answers a caller who hasn't signed in.
    """
    if not SERVER.exists():
        sys.exit(f"no server at {SERVER}: build it with dx first (see this script's docs)")
    conf = conf or WORK / "reef.toml"
    log_path = log_path or WORK / "server.log"
    env = dict(os.environ, REEF_CONFIG=str(conf))
    env.pop("RUSTFLAGS", None)
    log = open(log_path, "w")
    server = subprocess.Popen([SERVER], cwd=SERVER.parent, env=env, stdout=log, stderr=subprocess.STDOUT,
                              start_new_session=True)
    # shoal starts in the process, so the first answer takes a moment
    for _ in range(120):
        try:
            with urllib.request.urlopen(f"{url}/api/v1/me", timeout=1, context=UNCHECKED) as answer:
                if answer.status == 200:
                    return server
        except OSError:
            time.sleep(0.5)
    stop(server)
    sys.exit(f"the server never answered; see {log_path}")


def stop(server):
    """Stops the server's whole process group, as a terminal's ctrl-c would, once."""
    # a server stopped already has no group left to stop
    if server.poll() is not None:
        return
    try:
        os.killpg(server.pid, signal.SIGINT)
        server.wait(timeout=15)
    except (ProcessLookupError, subprocess.TimeoutExpired):
        os.killpg(server.pid, signal.SIGKILL)


def node_yaml(node_id, title, extra=""):
    """A node's YAML that says why and what, with anything else it needs after."""
    return f'id: {node_id}\ntitle: "{title}"\ndescription:\n  why: "{title} is missing."\n  what: "{title} exists."\n{extra}'


# a plan that shows most of what a box can: a group, needs, a status, an optional node,
# acceptance criteria and a performance figure, with why and what inline so it reads the same
# from a book's files and from the store
DRAWS = """id: G1
title: "G1 The work"
description:
  why: "The work is not grouped."
  what: "The work is grouped."
nodes:
  - id: W1
    title: "W1 Lay the ground"
    status: done
    description:
      why: "There is no ground."
      what: "There is ground."
    acceptance:
      - unit: The ground holds
        status: met
  - id: W2
    title: "W2 Build on it"
    needs: [W1]
    description:
      why: "Nothing stands."
      what: "Something stands."
    acceptance:
      - feature: It stands
      - kind: performance
        text: It stands in at most 10 ms
        metric: stand-ms
        at-most: 10
    performance:
      metrics:
        - name: Standing, ms
          key: stand-ms
          before: 12
          after: 8
  - id: W3
    title: "W3 Look after it"
    optional: true
    needs: [W2]
    description:
      why: "It decays."
      what: "It lasts."
"""
LATER = node_yaml("L1", "L1 After the work", "needs: [G1]\n")


def boxes(page):
    """Every box and group the diagram draws, as its classes (in any order) and its text, sorted."""
    return page.evaluate(
        "() => [...document.querySelectorAll('.reef-viewport .reef-node, .reef-viewport .reef-group')]"
        ".map(e => [e.getAttribute('class').split(' ').sort().join(' '), e.textContent]).sort()"
    )


def wait_drawn(page):
    """Waits for the viewer to be mounted and to hold boxes."""
    page.wait_for_selector(".reef.reef-mounted .reef-node", timeout=20000)


def book_of(nodes, name="book"):
    """Builds a scratch mdbook whose plan is the given node files, in the work directory's folder of that name,
    returning its plan's page."""
    book = WORK / name
    (book / "src").mkdir(parents=True)
    mdbook_reef = REEF / "target/release/mdbook-reef"
    (book / "book.toml").write_text(
        f'[book]\ntitle = "draws"\nsrc = "src"\n\n[preprocessor.reef]\ncommand = "{mdbook_reef}"\n\n'
        '[output.html]\nadditional-js = ["reef.js"]\nadditional-css = ["reef.css"]\n'
    )
    for asset in ["reef.js", "reef.css"]:
        shutil.copy(REEF / "crates/mdbook-reef/assets" / asset, book / asset)
    summary = ["# Summary", ""]
    for name, (title, yaml, body) in nodes.items():
        (book / "src" / f"{name}.md").write_text(f"---\n{yaml}---\n# {title}\n{body}")
        summary.append(f"- [{title}]({name}.md)")
    (book / "src/SUMMARY.md").write_text("\n".join(summary) + "\n")
    run("mdbook", "build", cwd=book)
    return book / "book" / f"{next(iter(nodes))}.html"


def c54_draws_as_in_mdbook(page):
    """C54: a plan put through the CLI draws as the same nodes do in mdbook."""
    reef("plan", "new", "draws")
    put("draws", DRAWS)
    put("draws", LATER)
    html = book_of({
        "work": ("The work", DRAWS, '\n```reef\nlayout = "page"\n```\n'),
        "later": ("Later", LATER, ""),
    })
    # the book's page, with every group open
    page.goto(f"file://{html}")
    wait_drawn(page)
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    in_book = (page.get_attribute(".reef", "data-boxes"), boxes(page))
    BOOK["work"] = html
    # the app's, the same way
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    in_app = (page.get_attribute(".reef", "data-boxes"), boxes(page))
    page.screenshot(path=str(SHOTS / "reef-app-draws.png"))
    check("C54 a plan put through the CLI draws as it does in mdbook", in_book == in_app and len(in_app[1]) == 5,
          {"boxes in the book": in_book[0], "in the app": in_app[0],
           "differ": [b for b in in_book[1] if b not in in_app[1]] + [a for a in in_app[1] if a not in in_book[1]]})


def c54_selecting_opens_the_panel(page):
    """C54: clicking a node in the diagram opens it in the sidebar, and letting it go closes it."""
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    page.locator(".reef-viewport .reef-node", has_text="W2 Build on it").click()
    page.wait_for_selector(".reef-side", timeout=5000)
    shown = (page.inner_text(".reef-side .reef-id"), page.inner_text(".reef-side h2"))
    page.screenshot(path=str(SHOTS / "reef-app-panel.png"))
    page.click(".reef-side [data-act=close]")
    page.wait_for_timeout(300)
    closed = page.locator(".reef-side").count() == 0
    check("C54 selecting a node opens it in the node panel", shown == ("W2", "W2 Build on it") and closed,
          {"sidebar": shown, "closed": closed})


def c54_one_viewer_listens(page):
    """C58 in the app: leaving a plan for the picker and coming back leaves one canvas drawing."""
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.evaluate("() => { window.__old = document.querySelector('.reef'); window.__kept = 'same page';"
                  " window.__oldDraws = window.__old.getAttribute('data-draws'); }")
    page.click("text=← Plans")
    page.wait_for_selector(".reef-app-plans a")
    page.click(".reef-app-plans a:text-is('draws')")
    wait_drawn(page)
    page.wait_for_timeout(300)
    # a filter change lays the live canvas out again, which counts it in `data-draws`: the criteria filter's chips
    # are the sidebar's since C147
    search_select(page, PLAN_VIEW, "W2")
    page.wait_for_selector(".reef-side .reef-acc-chip")
    page.wait_for_timeout(300)
    before = page.get_attribute(".reef", "data-draws")
    chip = page.locator(".reef-side .reef-acc-chip").first
    chip.click()
    page.wait_for_timeout(500)
    drew = page.evaluate("() => [window.__old.getAttribute('data-draws') !== window.__oldDraws,"
                         " document.querySelector('.reef').getAttribute('data-draws'),"
                         " window.__old.isConnected, window.__kept]")
    chip.click()
    page.wait_for_timeout(300)
    page.click(".reef-side .reef-close")
    check("C54 a plan left and opened again leaves one viewer listening",
          drew[0] is False and drew[1] != before and drew[2] is False and drew[3] == "same page",
          {"left view drew": drew[0], "new view's layouts": [before, drew[1]], "left element in the page": drew[2],
           "no reload": drew[3]})


def seen(page, field=".reef-search", results=".reef-results a"):
    """What C55 compares in a view: search, sidebar, chart hover and a group collapsed from its head. A book's view
    searches in its toolbar, and the app's plan page in its bar's one field, whose pop-over lists the graph's nodes
    (C182)."""
    wait_drawn(page)
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    out = {}
    # a search for W2, taken with Enter, selects it and opens its sidebar
    page.fill(field, "W2")
    page.wait_for_timeout(200)
    out["results"] = page.eval_on_selector_all(results, "as => as.map(a => a.textContent)")
    page.press(field, "Enter")
    page.wait_for_selector(".reef-side .reef-id", timeout=5000)
    page.wait_for_timeout(300)
    out["searched"] = (page.inner_text(".reef-side .reef-id"), page.get_attribute(".reef", "data-boxes"), boxes(page))
    # its sidebar: the sections, the criteria, and the charts as drawn, whatever node index they name
    out["sections"] = page.eval_on_selector_all(".reef-side .reef-sec > summary h3", "hs => hs.map(h => h.textContent)")
    out["criteria"] = page.eval_on_selector_all(".reef-side .reef-acc-item", "is => is.map(i => i.textContent)")
    out["charts"] = page.evaluate(
        "() => [...document.querySelectorAll('.reef-side svg.reef-perf-chart')]"
        ".map(s => s.outerHTML.replace(/ data-node=\"[0-9]+\"/, ''))"
    )
    # a hover over the first chart's middle shows the same tooltip
    chart = page.locator(".reef-side svg.reef-perf-chart").first
    chart.scroll_into_view_if_needed()
    chart.hover()
    page.wait_for_timeout(200)
    out["tip"] = page.evaluate("() => { const t = document.querySelector('.reef-tip:not([hidden])'); return t && t.textContent; }")
    page.mouse.move(5, 5)
    # G1's head, clicked, closes it, and the boxes are the same
    page.click(".reef-side [data-act=close]")
    page.wait_for_timeout(200)
    page.locator(".reef-viewport .reef-group .reef-head", has_text="G1 The work").first.click()
    page.wait_for_timeout(300)
    out["collapsed"] = (page.get_attribute(".reef", "data-boxes"), boxes(page))
    return out


def c55_matches_the_viewer(page):
    """C55: the canvas searches, collapses groups and draws charts as reef-view does in mdbook."""
    page.goto(f"file://{BOOK['work']}")
    in_book = seen(page)
    page.goto(URL + "/plans/check/draws")
    in_app = seen(page, APP_SEARCH, ".reef-app-search-nodes a")
    page.screenshot(path=str(SHOTS / "reef-app-collapsed.png"))
    for what in ["results", "searched", "sections", "criteria", "charts", "tip", "collapsed"]:
        same = in_book[what] == in_app[what] and in_app[what] not in (None, [], "")
        check(f"C55 {what} match the mounted viewer", same,
              {"book": str(in_book[what])[:300], "app": str(in_app[what])[:300]} if not same else str(in_app[what])[:120])
    # the pills' and arrows' tooltips are SVG titles, which a browser shows
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    spaces = page.eval_on_selector_all(".reef-viewport title", "ts => [...new Set(ts.map(t => t.namespaceURI))]")
    check("C55 the boxes' tooltips are SVG titles", spaces == ["http://www.w3.org/2000/svg"], spaces)


def c55_answers_the_pointer(page):
    """C55: the canvas pans, zooms, opens a group on a double-click and keeps its sidebar's width."""
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.click("button[data-act=collapse]")
    page.wait_for_timeout(300)
    seen = {}
    transform = lambda: page.get_attribute(".reef-viewport", "transform")
    box = page.locator(".reef-svg").bounding_box()
    x, y = box["x"] + 60, box["y"] + 60
    # a wheel zooms, since the view fills the page, and a drag on nothing pans and selects nothing
    first = transform()
    page.mouse.move(x, y)
    page.mouse.wheel(0, -200)
    page.wait_for_timeout(150)
    seen["wheel zooms"] = transform() != first
    zoomed = transform()
    page.mouse.down()
    page.mouse.move(x + 60, y + 40, steps=6)
    page.mouse.up()
    page.wait_for_timeout(150)
    seen["drag pans"] = transform() != zoomed and page.locator(".reef-side").count() == 0
    # a double-click on the collapsed group's head opens it: past its toggle, and left of where the
    # sidebar its first click opens comes in, which reaches over the right of the centred plan
    page.keyboard.press("0")
    group = page.locator(".reef-viewport .reef-node.collapsed", has_text="G1 The work").bounding_box()
    page.mouse.dblclick(group["x"] + 60, group["y"] + 12)
    page.wait_for_timeout(300)
    seen["double-click opens"] = page.get_attribute(".reef", "data-boxes") == "5"
    # every arrow's head is a marker the page has
    seen["arrowheads"] = page.evaluate(
        "() => [...document.querySelectorAll('.reef-edge')].every(e => document.querySelector(e.getAttribute('marker-end').slice(4, -1)))")
    # the sidebar's edge, dragged, keeps its width over a reload
    page.locator(".reef-viewport .reef-node", has_text="W2 Build on it").click()
    page.wait_for_selector(".reef-side")
    grip = page.locator(".reef-side-grip").bounding_box()
    page.mouse.move(grip["x"] + 4, grip["y"] + 200)
    page.mouse.down()
    page.mouse.move(grip["x"] - 100, grip["y"] + 200, steps=5)
    page.mouse.up()
    page.wait_for_timeout(150)
    dragged = round(page.locator(".reef-side").bounding_box()["width"])
    page.reload()
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="W2 Build on it").click()
    page.wait_for_selector(".reef-side")
    seen["width kept"] = [dragged, round(page.locator(".reef-side").bounding_box()["width"])]
    page.evaluate("() => localStorage.removeItem('reef:side-w:page')")
    check("C55 the canvas answers the pointer", all(v is True for k, v in seen.items() if k != "width kept")
          and seen["width kept"][0] == seen["width kept"][1], seen)


def c129_hotkeys_stay_out_of_text_boxes(page):
    """C129: the keys typed in the sidebar's comment box go into it, Escape there keeps the node
    and its draft, and with the focus on the canvas its keys do what they did. Runs on C54's plan."""
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    transform = lambda: page.get_attribute(".reef-viewport", "transform")
    full = lambda: page.evaluate("() => document.fullscreenElement !== null")
    focused = lambda: page.evaluate(
        "() => [document.activeElement.tagName.toLowerCase(), document.activeElement.className]")
    page.locator(".reef-viewport .reef-node", has_text="W2 Build on it").click()
    page.wait_for_selector(".reef-side")
    page.click(".reef-side .reef-app-tab:text-is('Comments')")
    box = ".reef-app-comments > .reef-app-composer textarea"
    page.click(box)
    # every key the canvas answers, typed in the box, goes into it and moves nothing
    before = transform()
    page.keyboard.type("f+=-_0/")
    page.wait_for_timeout(300)
    typed = {"value": page.input_value(box), "moved": transform() != before, "full screen": full(),
             "focus": focused()[0]}
    check("C129 keys typed in a comment box go into it, and the canvas stays put",
          typed == {"value": "f+=-_0/", "moved": False, "full screen": False, "focus": "textarea"}, typed)
    # Escape there leaves the node selected and its draft in the box
    page.keyboard.press("Escape")
    page.wait_for_timeout(150)
    escaped = {"sidebar": page.locator(".reef-side").count(), "value": page.input_value(box)}
    check("C129 Escape in a comment box keeps the node selected and its draft",
          escaped == {"sidebar": 1, "value": "f+=-_0/"}, escaped)
    # no draft is left for later checks
    page.fill(box, "")
    # with the focus on the canvas and in no field, its keys do what they did
    page.focus(".reef-app-graph")
    seen = {}
    first = transform()
    page.keyboard.press("+")
    page.wait_for_timeout(150)
    seen["+ zooms in"] = transform() != first
    zoomed = transform()
    page.keyboard.press("-")
    page.wait_for_timeout(150)
    seen["- zooms out"] = transform() != zoomed
    page.keyboard.press("+")
    page.wait_for_timeout(150)
    zoomed = transform()
    page.keyboard.press("0")
    page.wait_for_timeout(150)
    seen["0 fits"] = transform() != zoomed
    page.keyboard.press("/")
    page.wait_for_timeout(150)
    seen["/ searches"] = focused()[1] == "reef-app-search-field"
    # Escape in the search box hands the focus back to the canvas
    page.keyboard.press("Escape")
    page.wait_for_timeout(150)
    seen["back on the canvas"] = "reef-app-graph" in focused()[1]
    page.keyboard.press("f")
    page.wait_for_timeout(300)
    seen["f goes full screen"] = full()
    page.keyboard.press("f")
    page.wait_for_timeout(300)
    seen["f again leaves it"] = not full()
    page.keyboard.press("Escape")
    page.wait_for_timeout(150)
    seen["Escape closes the sidebar"] = page.locator(".reef-side").count() == 0
    check("C129 with the focus on the canvas its keys do what they did", all(seen.values()), seen)


def c15_a_put_shows_live(page):
    """C15: a status set from the CLI shows up without a reload, keeping the groups and selection."""
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    page.locator(".reef-viewport .reef-node", has_text="W2 Build on it").click()
    page.wait_for_selector(".reef-side", timeout=5000)
    page.evaluate("() => { window.__kept = 'same page'; }")
    badges = "() => [...document.querySelectorAll('.reef-side .reef-badge')].map(b => b.textContent)"
    before = (page.get_attribute(".reef", "data-boxes"), page.evaluate(badges))
    # Claude, or anyone, sets the status from the terminal
    reef("status", "W2", "done", "--plan", "draws")
    page.wait_for_function("() => [...document.querySelectorAll('.reef-side .reef-badge')]"
                           ".some(b => b.textContent === 'done')", timeout=10000)
    after = (page.get_attribute(".reef", "data-boxes"), page.evaluate(badges))
    kept = page.evaluate("() => window.__kept")
    panel = page.inner_text(".reef-side .reef-id") if page.locator(".reef-side").count() else None
    check("C15 a CLI put shows up without a reload", kept == "same page" and before[0] == after[0]
          and "done" in after[1] and panel == "W2",
          {"before": before, "after": after, "no reload": kept, "panel": panel})


def c20_a_stale_save_shows_the_newer(page):
    """C20: the panel saves a node's YAML, and a save after another writer's shows the newer version."""
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    page.locator(".reef-viewport .reef-node", has_text="W3 Look after it").click()
    page.click(".reef-side .reef-app-tab:text-is('Edit')")
    page.wait_for_function("() => (document.querySelector('.reef-app-yaml') || {}).value?.includes('id: W3')",
                           timeout=10000)
    # a plain edit saves, and the diagram redraws with it
    yaml = page.input_value(".reef-app-yaml")
    page.fill(".reef-app-yaml", yaml.replace("W3 Look after it", "W3 Look after it well"))
    page.click(".reef-app-save")
    page.wait_for_selector(".reef-app-saved", timeout=10000)
    page.wait_for_function("() => document.querySelector('.reef-viewport').textContent.includes('Look after it well')",
                           timeout=10000)
    page.wait_for_timeout(1000)
    redrawn = "Look after it well" in page.evaluate("() => document.querySelector('.reef-viewport').textContent")
    # an edit made while another writer moves the node on
    page.fill(".reef-app-yaml", page.input_value(".reef-app-yaml").replace("It lasts.", "It lasts for years."))
    reef("status", "W3", "done", "--plan", "draws")
    page.wait_for_timeout(1500)
    kept = "It lasts for years." in page.input_value(".reef-app-yaml")
    page.click(".reef-app-save")
    page.wait_for_selector(".reef-app-stale", timeout=10000)
    newer = page.inner_text(".reef-app-newer")
    page.screenshot(path=str(SHOTS / "reef-app-stale.png"))
    # starting again from the newer version
    page.click(".reef-app-take")
    page.wait_for_timeout(300)
    taken = page.input_value(".reef-app-yaml")
    check("C20 a stale save shows the newer version",
          redrawn and kept and "status: done" in newer and "status: done" in taken
          and page.locator(".reef-app-stale").count() == 0,
          {"saved and redrawn": redrawn, "draft kept through the change": kept, "newer shown": newer[:120],
           "newer taken": "status: done" in taken})


# a page kept with a plan, under a heading a node links
PAGE = "# The design\n\n## Rows\n\nRows live with the plan.\n\n## Columns\n\nColumns are elsewhere.\n"


def page_text(page):
    """The text of the sidebar's open doc sections."""
    return page.evaluate("() => [...document.querySelectorAll('.reef-side .reef-doc-text')]"
                         ".map(d => d.textContent).join(' | ')")


def c28_a_linked_page_shows_in_the_sidebar(page):
    """C28: a node's doc link to a page kept with the plan, with no file in the repo behind it,
    shows the page's section in the sidebar."""
    # a plan with a page put from the terminal, and a node linking its heading
    reef("plan", "new", "pages")
    source = WORK / "rows.md"
    source.write_text(PAGE)
    reef("page", "put", "design/rows.md", str(source), "--plan", "pages")
    put("pages", node_yaml("P1", "P1 Linked to a page", "docs: [design/rows.md#rows]\n"))
    in_repo = (WORK / "repo/design/rows.md").exists()
    page.goto(URL + "/plans/check/pages")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="P1 Linked to a page").click()
    page.wait_for_selector(".reef-side", timeout=5000)
    try:
        page.wait_for_function("() => [...document.querySelectorAll('.reef-side .reef-doc-text')]"
                               ".some(d => d.textContent.includes('Rows live with the plan.'))", timeout=10000)
    except Exception:
        pass
    text = page_text(page)
    page.screenshot(path=str(SHOTS / "reef-app-page.png"))
    check("C28 a linked plan page shows in the sidebar",
          "Rows live with the plan." in text and "Columns are elsewhere." not in text and not in_repo,
          {"sidebar": text, "file in the repo": in_repo})


def c28_an_edited_page_shows_live(page):
    """C28: a page edited from the terminal shows in the sidebar that has it open, without a
    reload."""
    page.evaluate("() => { window.__kept = 'same page'; }")
    # the page got, changed and put back from the terminal, at the version it was got at
    got = reef("page", "get", "design/rows.md", "--plan", "pages")
    edited = WORK / "rows-edited.md"
    edited.write_text(got.replace("Rows live with the plan.", "Rows moved with the plan."))
    reef("page", "put", "design/rows.md", str(edited), "--plan", "pages")
    try:
        page.wait_for_function("() => [...document.querySelectorAll('.reef-side .reef-doc-text')]"
                               ".some(d => d.textContent.includes('Rows moved with the plan.'))", timeout=10000)
    except Exception:
        pass
    text = page_text(page)
    kept = page.evaluate("() => window.__kept")
    check("C28 a page edited from the terminal shows in the open sidebar without a reload",
          "Rows moved with the plan." in text and kept == "same page",
          {"sidebar": text, "no reload": kept})


def sidebar_title(page):
    """The title of the node the sidebar shows, or None with no sidebar open."""
    return page.evaluate("() => document.querySelector('.reef-side h2')?.textContent ?? null")


def c68_a_node_link_opens_its_node(page):
    """C68: a page's link naming a node, as import makes a link into a node's file, opens that
    node in the sidebar when it is clicked in another node's doc section."""
    # a node, a page naming it, and a node whose doc link reads that page's section
    put("pages", node_yaml("P2", "P2 Named by a page"))
    source = WORK / "named.md"
    source.write_text("# Named\n\n## Rows\n\nSee [the work it names](node:P2).\n")
    reef("page", "put", "design/named.md", str(source), "--plan", "pages")
    put("pages", node_yaml("P3", "P3 Reads the naming page", "docs: [design/named.md#rows]\n"))
    page.goto(URL + "/plans/check/pages")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="P3 Reads the naming page").click()
    link = ".reef-side .reef-doc-text a[data-goto=P2]"
    try:
        page.wait_for_selector(link, timeout=10000)
    except Exception:
        pass
    shown = page.locator(link).count() == 1
    before = sidebar_title(page)
    # clicked, the sidebar shows the node it names, with nothing loaded in the page's place
    if shown:
        page.click(link)
        try:
            page.wait_for_function("() => document.querySelector('.reef-side h2')?.textContent === 'P2 Named by a page'",
                                   timeout=5000)
        except Exception:
            pass
    after = sidebar_title(page)
    page.screenshot(path=str(SHOTS / "reef-app-node-link.png"))
    check("C68 a page's link naming a node opens that node in the sidebar",
          shown and before == "P3 Reads the naming page" and after == "P2 Named by a page"
          and page.url.endswith("/plans/check/pages"),
          {"link shown": shown, "before": before, "after": after, "url": page.url})


def c69_a_body_put_shows_in_the_sidebar(page):
    """C69: a node's body put from the terminal as a node file shows in the sidebar that has the
    node open, without a reload."""
    page.evaluate("() => { window.__kept = 'same page'; }")
    # the node got as markdown, given a body, and put back at the version it was got at
    got = reef("node", "get", "P2", "--md", "--plan", "pages")
    edited = WORK / "p2.md"
    edited.write_text(got + "# P2\n\nThe body, put from the terminal.\n")
    reef("node", "put", str(edited), "--plan", "pages")
    try:
        page.wait_for_function("() => document.querySelector('.reef-side .reef-body')?.textContent"
                               ".includes('The body, put from the terminal.')", timeout=10000)
    except Exception:
        pass
    body = page.evaluate("() => document.querySelector('.reef-side .reef-body')?.textContent ?? null")
    kept = page.evaluate("() => window.__kept")
    check("C69 a body put from the terminal shows in the open sidebar",
          body is not None and "The body, put from the terminal." in body and kept == "same page",
          {"body": body, "no reload": kept})


def diff_mode(page, mode):
    """Picks how the open Changes tab draws its files, `semantic` or `classic`, by its toggle; the
    browser keeps the pick for every later check on the page."""
    toggle = f'.reef-app-mode-pick[data-mode="{mode}"]'
    page.wait_for_selector(toggle, timeout=10000)
    page.click(toggle)
    page.wait_for_selector(f'{toggle}[aria-pressed="true"]', timeout=10000)


def rows_of(page, path):
    """Each line of an open file's diff as drawn: its class, its two numbers, and its sign and text."""
    return page.evaluate(
        """(path) => [...document.querySelectorAll(`.reef-app-diff[data-path="${path}"] tr.reef-app-line`)]
            .map(tr => [tr.className.replace('reef-app-line ', ''), ...[...tr.cells].map(td => td.textContent)])""",
        path)


# opens a file of the Changes tab and waits for every line of its diff to be drawn and painted,
# answering how long that took, and the longest task the main thread ran meanwhile
OPEN_TIMED = """async ([path, lines]) => {
    const longest = { ms: 0 };
    const observer = new PerformanceObserver(list => {
        for (const entry of list.getEntries()) longest.ms = Math.max(longest.ms, entry.duration);
    });
    try { observer.observe({ type: 'longtask' }); } catch (e) {}
    const head = document.querySelector(`.reef-app-file-head[data-path="${path}"]`);
    const started = performance.now();
    head.click();
    await new Promise(resolve => {
        const tick = () => document.querySelector(`.reef-app-diff[data-path="${path}"]`)
            ? resolve() : requestAnimationFrame(tick);
        requestAnimationFrame(tick);
    });
    // a frame after the rows are in, so they are painted
    await new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
    const ms = performance.now() - started;
    observer.disconnect();
    const drawn = document.querySelectorAll(`.reef-app-diff[data-path="${path}"] tr.reef-app-line`).length;
    return { ms, drawn, longest: longest.ms, wanted: lines };
}"""


def c33_changes_in_the_sidebar(page):
    """C33: the Changes tab lists a node's revisions and files, draws an opened file's diff as it was
    captured, shows a capture without a reload, and opens a large file without freezing the app."""
    repo = WORK / "repo"
    # a file the base holds, then a plan of its own, so the other checks' plans are as they were
    (repo / "src").mkdir(exist_ok=True)
    (repo / "src" / "keep.rs").write_text("a\nb\nc\n")
    git("add", "-A")
    git("commit", "-q", "-m", "keep")
    reef("plan", "new", "changes")
    put("changes", node_yaml("K1", "K1 Change the code"))
    # K1 started, then an edit, a new file and X2's commit's Cargo.lock, all captured
    reef("start", "K1", "--plan", "changes")
    (repo / "src" / "keep.rs").write_text("a\nB\nc\n")
    (repo / "src" / "small.rs").write_text('fn main() {\n    println!("<hi> & bye");\n}')
    lock = run("git", "-C", REEF, "show", "31155d8:spikes/x2-rows/Cargo.lock")
    (repo / "Cargo.lock").write_text(lock)
    git("add", "-A")
    reef("node", "capture")
    page.goto(URL + "/plans/check/changes")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="K1 Change the code").click()
    page.click(".reef-side .reef-app-tab:text-is('Changes')")
    diff_mode(page, "classic")
    page.wait_for_selector(".reef-app-file-head", timeout=10000)
    seen = {}
    seen["files"] = page.eval_on_selector_all(
        ".reef-app-file-head",
        "heads => heads.map(h => [h.dataset.path, h.querySelector('.reef-app-status').textContent,"
        " h.querySelector('.reef-app-file-counts').textContent])")
    seen["revisions"] = page.eval_on_selector_all(".reef-app-revision option", "os => os.map(o => o.value)")
    # the edited file and the new one draw as git numbers their lines
    for path in ["src/keep.rs", "src/small.rs"]:
        page.click(f'.reef-app-file-head[data-path="{path}"]')
        page.wait_for_selector(f'.reef-app-diff[data-path="{path}"] tr.reef-app-line', timeout=10000)
        seen[path] = rows_of(page, path)
    seen["no newline"] = page.locator('.reef-app-diff[data-path="src/small.rs"] .reef-app-eof').count()
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-changes.png"))
    page.emulate_media(color_scheme="dark")
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-changes-dark.png"))
    page.emulate_media(color_scheme="light")
    wanted_files = [["Cargo.lock", "A", f"+{lock.count(chr(10))} −0"], ["src/keep.rs", "M", "+1 −1"],
                    ["src/small.rs", "A", "+3 −0"]]
    wanted_keep = [["context", "1", "1", " a"], ["removed", "2", "", "-b"], ["added", "", "2", "+B"],
                   ["context", "3", "3", " c"]]
    wanted_small = [["added", "", "1", "+fn main() {"], ["added", "", "2", '+    println!("<hi> & bye");'],
                    ["added", "", "3", "+}"]]
    check("C33 the Changes tab lists revisions and files, and draws a file's diff as captured",
          seen["files"] == wanted_files and seen["revisions"] == ["1"] and seen["src/keep.rs"] == wanted_keep
          and seen["src/small.rs"] == wanted_small and seen["no newline"] == 1, seen)
    # a capture from the terminal shows up in the open tab, the file still open
    page.evaluate("() => { window.__kept = 'same page'; }")
    (repo / "src" / "small.rs").write_text('fn main() {\n    println!("<hi> & bye");\n}\n// more\n')
    git("add", "-A")
    reef("node", "capture")
    try:
        page.wait_for_function("() => document.querySelectorAll('.reef-app-revision option').length === 2",
                               timeout=10000)
        page.wait_for_function("() => document.querySelector('.reef-app-diff[data-path=\"src/small.rs\"]')"
                               "?.dataset.revision === '2'", timeout=10000)
    except Exception:
        pass
    live = {
        "revisions": page.eval_on_selector_all(".reef-app-revision option", "os => os.map(o => o.value)"),
        "picked": page.eval_on_selector(".reef-app-revision", "s => s.value"),
        "open file's revision": page.get_attribute('.reef-app-diff[data-path="src/small.rs"]', "data-revision"),
        "no reload": page.evaluate("() => window.__kept"),
    }
    check("C33 a capture shows in an open Changes tab without a reload",
          live == {"revisions": ["2", "1"], "picked": "2", "open file's revision": "2", "no reload": "same page"},
          live)
    # the large file, opened again and again, each time from its click to its rows painted
    lines = lock.count("\n")
    page.click('.reef-app-file-head[data-path="src/keep.rs"]')
    page.click('.reef-app-file-head[data-path="src/small.rs"]')
    rounds = []
    for k in range(13):
        timed = page.evaluate(OPEN_TIMED, ["Cargo.lock", lines])
        if k >= 3:
            rounds.append(timed)
        page.click('.reef-app-file-head[data-path="Cargo.lock"]')
        page.wait_for_function("() => !document.querySelector('.reef-app-diff[data-path=\"Cargo.lock\"]')",
                               timeout=10000)
    times = sorted(r["ms"] for r in rounds)
    figures = {"panel-diff-ms": [round(times[len(times) // 2], 1), round(times[0], 1), round(times[-1], 1)],
               "longest task ms": max(r["longest"] for r in rounds),
               "lines drawn": sorted({r["drawn"] for r in rounds}), "lines": lines,
               "build": "release" if RELEASE else "debug"}
    # the figures are the plan's only from a release build
    in_time = figures["panel-diff-ms"][0] <= 200 if RELEASE else True
    check("C33 a large diff opens without freezing the app", figures["lines drawn"] == [lines] and in_time,
          figures)


def c56_drafts_in_the_sidebar(page):
    """C56: a node's draft says so in the Changes tab and takes no comment, an open file of it is
    drawn again each time a hook rewrites it, and once Stop seals it, it is a revision like any."""
    repo = WORK / "repo"
    reef("plan", "new", "drafts")
    put("drafts", node_yaml("D1", "D1 Draft the code"))
    reef("start", "D1", "--plan", "drafts")
    # a commit, which git's post-commit drafts
    (repo / "src").mkdir(exist_ok=True)
    (repo / "src" / "draft.rs").write_text("one\n")
    git("add", "-A")
    git("commit", "-q", "-m", "D1 one")
    reef("hook", "post-commit")
    page.goto(URL + "/plans/check/drafts")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="D1 Draft the code").click()
    page.click(".reef-side .reef-app-tab:text-is('Changes')")
    diff_mode(page, "classic")
    page.wait_for_selector('.reef-app-file-head[data-path="src/draft.rs"]', timeout=10000)
    page.click('.reef-app-file-head[data-path="src/draft.rs"]')
    page.wait_for_selector('.reef-app-diff[data-path="src/draft.rs"] tr.reef-app-line', timeout=10000)
    shown = page.evaluate("""() => ({
        option: document.querySelector('.reef-app-revision option')?.textContent ?? null,
        tag: document.querySelector('.reef-app-revision-sum .reef-app-tag.draft')?.textContent ?? null,
        commenting: !!document.querySelector('.reef-app-diff.commenting'),
        note: [...document.querySelectorAll('.reef-app-diff-note')].map(p => p.textContent),
    })""")
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-draft.png"))
    check("C56 a draft says so in the Changes tab, and its lines take no comment",
          shown["option"] is not None and "draft" in shown["option"] and shown["tag"] == "draft"
          and not shown["commenting"] and "Comments open once this draft is sealed." in shown["note"],
          shown)
    # a second commit rewrites the draft under its number, and the open file is drawn again
    page.evaluate("() => { window.__kept = 'same page'; }")
    (repo / "src" / "draft.rs").write_text("one\ntwo\n")
    git("commit", "-q", "-a", "-m", "D1 two")
    reef("hook", "post-commit")
    try:
        page.wait_for_function("() => document.querySelectorAll("
                               "'.reef-app-diff[data-path=\"src/draft.rs\"] tr.reef-app-line').length === 2",
                               timeout=10000)
    except Exception:
        pass
    redrawn = {
        "revisions": page.eval_on_selector_all(".reef-app-revision option", "os => os.map(o => o.value)"),
        "rows": rows_of(page, "src/draft.rs"),
        "no reload": page.evaluate("() => window.__kept"),
    }
    check("C56 a draft rewritten by a hook is drawn again in the open tab, under its number",
          redrawn == {"revisions": ["1"], "rows": [["added", "", "1", "+one"], ["added", "", "2", "+two"]],
                      "no reload": "same page"},
          redrawn)
    # D1 done, and the turn's end seals it, which opens its lines to comments
    reef("status", "D1", "done", "--plan", "drafts")
    stop = json.dumps({"cwd": str(repo), "hook_event_name": "Stop", "stop_hook_active": False})
    sealed_out = subprocess.run([REEF / "target/debug/reef", "--conf", WORK / "reef.toml", "--credentials",
                                 CREDENTIALS, "hook", "stop"], cwd=repo, input=stop, capture_output=True, text=True)
    try:
        page.wait_for_function("() => !document.querySelector('.reef-app-revision-sum .reef-app-tag.draft')"
                               " && !!document.querySelector('.reef-app-diff.commenting')", timeout=10000)
    except Exception:
        pass
    sealed = page.evaluate("""() => ({
        option: document.querySelector('.reef-app-revision option')?.textContent ?? null,
        tag: !!document.querySelector('.reef-app-revision-sum .reef-app-tag.draft'),
        commenting: !!document.querySelector('.reef-app-diff.commenting'),
    })""")
    sealed["stop"] = sealed_out.stdout.strip()
    check("C56 once Stop seals the draft, it is a revision whose lines take comments",
          sealed["stop"] == "reef: sealed `D1` as revision 1, 1 file +2 -0" and "draft" not in (sealed["option"] or "draft")
          and not sealed["tag"] and sealed["commenting"],
          sealed)


# the Rust file C101 edits: a struct, its impl and a loose fn, then the edit that adds an import,
# a field and a method, changes the method there was, removes the fn and adds a struct
SCALER = """use std::fmt;

pub struct Scaler {
    count: u32,
}

impl Scaler {
    pub fn run(&self) -> u32 {
        self.count
    }
}

fn gone() {}
"""
SCALER_EDITED = """use std::fmt;
use std::io;

pub struct Scaler {
    count: u32,
    rate: u32,
}

impl Scaler {
    pub fn run(&self) -> u32 {
        self.count * self.rate
    }

    pub fn stop(&self) {}
}

struct Fresh;
"""


def outline_of(page, path):
    """An outlined file's groups as drawn: each one's key, change and head's text, and the label of
    each item drawn in it, if it is open."""
    return page.evaluate(
        """(path) => [...document.querySelectorAll(`.reef-app-ofile[data-path="${path}"] .reef-app-group`)]
            .map(g => [g.dataset.key, g.dataset.change, g.querySelector('.reef-app-group-head').textContent,
                       [...g.querySelectorAll('.reef-app-member')].map(m => m.dataset.item)])""",
        path)


def c101_semantic_changes(page):
    """C101: the Changes tab opens in the semantic view, a Rust file's changes grouped by its struct
    with its methods and by loose item, each tagged, other files drawn as before; a group opens to
    its own lines, which take comments, and Show in diff opens the group of its line; and the toggle
    at the tab's top right draws the classic view, kept across nodes and reloads. In a browser
    context of its own, since the checks before it picked the classic view."""
    repo = WORK / "repo"
    (repo / "src").mkdir(exist_ok=True)
    (repo / "src" / "scaler.rs").write_text(SCALER)
    (repo / "notes.md").write_text("# Notes\n")
    git("add", "-A")
    git("commit", "-q", "-m", "scaler")
    reef("plan", "new", "semantic")
    put("semantic", node_yaml("S1", "S1 Change the scaler"))
    put("semantic", node_yaml("S2", "S2 Something else"))
    reef("start", "S1", "--plan", "semantic")
    (repo / "src" / "scaler.rs").write_text(SCALER_EDITED)
    (repo / "notes.md").write_text("# Notes\n\nMore.\n")
    git("add", "-A")
    reef("node", "capture")
    # a browser that has picked nothing yet
    context = signed(page.context.browser.new_context(viewport={"width": 1400, "height": 900},
                                                      ignore_https_errors=True))
    fresh = context.new_page()
    fresh.on("console", lambda m: "/_dioxus" in m.text or logs.append(f"console.{m.type}: {m.text}"))
    fresh.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))

    def changes_of(node):
        """Selects a node of the plan, the sidebar closed first so it hides no box, and opens its
        Changes tab."""
        if fresh.locator(".reef-side").count():
            fresh.click(".reef-side .reef-close")
            fresh.wait_for_selector(".reef-side", state="detached", timeout=10000)
        fresh.locator(".reef-viewport .reef-node", has_text=node).click()
        fresh.click(".reef-side .reef-app-tab:text-is('Changes')")

    try:
        fresh.goto(URL + "/plans/check/semantic")
        wait_drawn(fresh)
        changes_of("S1 Change the scaler")
        fresh.wait_for_selector('.reef-app-ofile[data-path="src/scaler.rs"] .reef-app-group', timeout=10000)
        listed = {
            "mode": fresh.evaluate("() => document.querySelector('.reef-app-mode-pick[data-mode][aria-pressed=\"true\"]')?.dataset.mode"),
            "groups": outline_of(fresh, "src/scaler.rs"),
            "plain files": fresh.eval_on_selector_all(".reef-app-file-head", "hs => hs.map(h => h.dataset.path)"),
        }
        check("C101 the Changes tab opens semantic, a Rust file's changes grouped by struct and loose item, and tagged",
              listed == {"mode": "semantic",
                         "groups": [["owner:Scaler", "changed", "structScalerchanged+4 −1", []],
                                    ["item:fn:gone:0", "removed", "fngoneremoved+0 −1", []],
                                    ["owner:Fresh", "new", "structFreshnew+1 −0", []],
                                    ["other", "changed", "Other lines+1 −0", []]],
                         "plain files": ["notes.md"]},
              listed)
        # the struct's group opens to its definition and methods, each with its own lines
        fresh.click('.reef-app-group[data-key="owner:Scaler"] .reef-app-group-head')
        stop = '.reef-app-member[data-item="fn stop"] tr.reef-app-line[data-side="new"][data-line="14"]'
        fresh.wait_for_selector(stop, timeout=10000)
        opened = fresh.evaluate("""() => [...document.querySelectorAll('.reef-app-group[data-key="owner:Scaler"] .reef-app-member')]
            .map(m => [m.dataset.item, m.querySelector('.reef-app-tag')?.textContent,
                       [...m.querySelectorAll('tr.reef-app-line')].map(tr => tr.querySelector('.reef-app-code').textContent)])""")
        fresh.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-semantic.png"))
        fresh.emulate_media(color_scheme="dark")
        fresh.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-semantic-dark.png"))
        fresh.emulate_media(color_scheme="light")
        # a click on `stop`'s line numbers starts a thread there, shown under it
        fresh.click(f"{stop} td.reef-app-ln >> nth=1")
        fresh.fill(".reef-app-compose-row textarea", "Why stop?")
        fresh.click(".reef-app-compose-row .reef-app-send")
        fresh.wait_for_selector(f"{stop} + tr.reef-app-thread-row", timeout=10000)
        threaded = fresh.evaluate(f"""() => document.querySelector('{stop}').nextElementSibling
            .querySelector('.reef-app-comment-body').textContent.trim()""")
        check("C101 a group opens to each member's own lines, which take a comment",
              opened == [["definition", "changed", [" pub struct Scaler {", "     count: u32,", "+    rate: u32,", " }"]],
                         ["fn run", "changed", ["     pub fn run(&self) -> u32 {", "-        self.count",
                                                "+        self.count * self.rate", "     }"]],
                         ["fn stop", "new", ["+", "+    pub fn stop(&self) {}"]]]
              and threaded == "Why stop?",
              {"members": opened, "thread": threaded})
        # closed, then Show in diff from the Comments tab opens it again at the line
        fresh.click('.reef-app-group[data-key="owner:Scaler"] .reef-app-group-head')
        fresh.wait_for_selector(".reef-app-group-body", state="detached", timeout=10000)
        fresh.click(".reef-side .reef-app-tab:nth-child(3)")
        fresh.click(".reef-app-line-thread .reef-app-show-line")
        fresh.wait_for_selector(".reef-app-line.focus", timeout=10000)
        focused = fresh.evaluate("""() => { const l = document.querySelector('.reef-app-line.focus');
            return [l.closest('.reef-app-group')?.dataset.key, l.closest('.reef-app-member')?.dataset.item, l.dataset.line]; }""")
        check("C101 Show in diff opens the group that holds the line", focused == ["owner:Scaler", "fn stop", "14"], focused)
        # the toggle draws the classic view, kept across another node and a reload
        diff_mode(fresh, "classic")
        fresh.wait_for_selector('.reef-app-file-head[data-path="src/scaler.rs"]', timeout=10000)
        classic = {"outlined": fresh.locator(".reef-app-ofile").count(),
                   "files": fresh.eval_on_selector_all(".reef-app-file-head", "hs => hs.map(h => h.dataset.path)")}
        changes_of("S2 Something else")
        changes_of("S1 Change the scaler")
        fresh.wait_for_selector('.reef-app-file-head[data-path="src/scaler.rs"]', timeout=10000)
        classic["after another node"] = fresh.evaluate(
            "() => document.querySelector('.reef-app-mode-pick[data-mode][aria-pressed=\"true\"]')?.dataset.mode")
        fresh.reload()
        wait_drawn(fresh)
        changes_of("S1 Change the scaler")
        fresh.wait_for_selector('.reef-app-file-head[data-path="src/scaler.rs"]', timeout=10000)
        classic["after a reload"] = fresh.evaluate(
            "() => document.querySelector('.reef-app-mode-pick[data-mode][aria-pressed=\"true\"]')?.dataset.mode")
        classic["outlined after"] = fresh.locator(".reef-app-ofile").count()
        # and back to the semantic view
        diff_mode(fresh, "semantic")
        fresh.wait_for_selector('.reef-app-ofile[data-path="src/scaler.rs"]', timeout=10000)
        classic["back"] = fresh.locator(".reef-app-ofile").count()
        check("C101 the toggle switches to the classic view and back, kept across nodes and reloads",
              classic == {"outlined": 0, "files": ["notes.md", "src/scaler.rs"], "after another node": "classic",
                          "after a reload": "classic", "outlined after": 0, "back": 1},
              classic)
    finally:
        context.close()


def open_counts(page):
    """How many open threads the Comments tab and the toolbar each say there are."""
    return page.evaluate("""() => [
        document.querySelector('.reef-side .reef-app-tab:nth-child(3) .reef-app-count')?.textContent ?? null,
        document.querySelector('.reef-app-open-comments .reef-app-count')?.textContent ?? null,
    ]""")


def wait_counts(page, counts):
    """Waits for the tab and the toolbar to say `counts` open threads, then answers what they say."""
    try:
        page.wait_for_function(f"""() => [
            document.querySelector('.reef-side .reef-app-tab:nth-child(3) .reef-app-count')?.textContent,
            document.querySelector('.reef-app-open-comments .reef-app-count')?.textContent,
        ].join() === '{counts},{counts}'""", timeout=10000)
    except Exception:
        pass
    return open_counts(page)


def c35_comment_threads_in_the_diff(page):
    """C35: a line clicked in the diff starts a thread shown under it, the node takes a general
    comment in its Comments tab, a reply shows in its thread, a resolve takes it off the open count,
    and the toolbar lists and counts what is open. Runs after C33, on its plan."""
    page.goto(URL + "/plans/check/changes")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="K1 Change the code").click()
    page.click(".reef-side .reef-app-tab:text-is('Changes')")
    diff_mode(page, "classic")
    page.wait_for_selector('.reef-app-file-head[data-path="src/keep.rs"]', timeout=10000)
    seen = {"before": wait_counts(page, 0)}
    # a click on the added line's numbers opens a box under it, which keeps a thread on it
    page.click('.reef-app-file-head[data-path="src/keep.rs"]')
    line = '.reef-app-diff[data-path="src/keep.rs"] tr.reef-app-line[data-side="new"][data-line="2"]'
    page.wait_for_selector(line, timeout=10000)
    page.click(f"{line} td.reef-app-ln >> nth=1")
    page.fill(".reef-app-compose-row textarea", "**hi** <b>x</b>")
    page.click(".reef-app-compose-row .reef-app-send")
    page.wait_for_selector(".reef-app-thread-row .reef-app-thread", timeout=10000)
    seen["under its line"] = page.evaluate(f"""() => {{
        const row = document.querySelector('{line}').nextElementSibling;
        const body = row?.querySelector('.reef-app-comment-body');
        return [row?.className, body?.querySelector('strong')?.textContent, body?.textContent.trim(),
                body?.querySelectorAll('b').length];
    }}""")
    seen["after a line comment"] = wait_counts(page, 1)
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-thread-inline.png"))
    check("C35 clicking a diff line starts a comment, and its thread shows under the line",
          seen["under its line"] == ["reef-app-thread-row", "hi", "hi <b>x</b>", 0], seen)
    # a general comment from the Comments tab
    page.click(".reef-side .reef-app-tab:nth-child(3)")
    page.fill(".reef-app-comments > .reef-app-composer textarea", "Looks good *overall*.")
    page.click(".reef-app-comments > .reef-app-composer .reef-app-send")
    page.wait_for_function("() => [...document.querySelectorAll('.reef-app-comments .reef-app-thread')]"
                           ".some(t => t.textContent.includes('Looks good overall.'))", timeout=10000)
    general = page.evaluate("""() => [...document.querySelectorAll('.reef-app-comments > .reef-app-thread')]
        .map(t => t.querySelector('.reef-app-comment-body').innerHTML.trim())""")
    seen["after a general comment"] = wait_counts(page, 2)
    check("C35 a general comment on the node shows in its Comments tab",
          general == ["<p>Looks good <em>overall</em>.</p>"], {"general threads": general})
    check("C35 a new comment bumps the open count, in the Comments tab and in the toolbar",
          seen["before"] == ["0", "0"] and seen["after a line comment"] == ["1", "1"]
          and seen["after a general comment"] == ["2", "2"], seen)
    # a reply in the line's thread, then the thread resolved
    thread = ".reef-app-line-thread .reef-app-thread"
    page.click(f"{thread} .reef-app-reply-open")
    page.fill(f"{thread} .reef-app-composer textarea", "Because.")
    page.click(f"{thread} .reef-app-composer .reef-app-send")
    page.wait_for_function(f"() => document.querySelectorAll('{thread} .reef-app-comment').length === 2",
                           timeout=10000)
    replies = page.eval_on_selector_all(f"{thread} .reef-app-comment-body", "bs => bs.map(b => b.textContent.trim())")
    page.click(f"{thread} [data-act=resolve]")
    page.wait_for_selector(".reef-app-line-thread .reef-app-thread.resolved", timeout=10000)
    resolved = wait_counts(page, 1)
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-comments.png"))
    page.emulate_media(color_scheme="dark")
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-comments-dark.png"))
    page.emulate_media(color_scheme="light")
    check("C35 a reply shows in its thread, and resolving it takes it off the open count",
          replies == ["hi <b>x</b>", "Because."] and resolved == ["1", "1"],
          {"thread": replies, "open after the resolve": resolved})
    # a comment another writer makes shows in the toolbar without a reload
    page.evaluate("() => { window.__kept = 'same page'; }")
    request = authed(
        f"{URL}/api/v1/projects/check/plans/changes/nodes/K1/comments",
        data=json.dumps({"target": {"on": "node"}, "body": "From the terminal"}).encode(),
        headers={"content-type": "application/json"}, method="POST")
    with urllib.request.urlopen(request, timeout=5, context=UNCHECKED) as answer:
        answer.read()
    live = {"counts": wait_counts(page, 2), "no reload": page.evaluate("() => window.__kept")}
    # the toolbar's list goes to a thread: the sidebar closed, then the entry clicked
    page.click(".reef-side .reef-close")
    page.click("[data-act=comments]")
    entries = page.eval_on_selector_all(".reef-app-open-list a", "as => as.map(a => a.textContent)")
    page.screenshot(path=str(SHOTS / "reef-app-open-list.png"))
    page.click(".reef-app-open-list a >> nth=0")
    page.wait_for_selector(".reef-side .reef-app-comments", timeout=10000)
    went = page.evaluate("""() => [document.querySelector('.reef-side .reef-id')?.textContent,
        document.querySelector('.reef-side .reef-app-tab.on')?.textContent]""")
    # and Show in diff opens the line's file at the line
    page.click(".reef-app-line-thread .reef-app-show-line")
    page.wait_for_selector(".reef-app-line.focus", timeout=10000)
    shown = page.evaluate("""() => { const l = document.querySelector('.reef-app-line.focus');
        return [l.closest('.reef-app-diff').dataset.path, l.dataset.side, l.dataset.line]; }""")
    check("C35 the toolbar lists the open threads, each going to its node, and a thread shows its line",
          live == {"counts": ["2", "2"], "no reload": "same page"} and len(entries) == 2
          and "K1" in entries[0] and went[0] == "K1" and went[1].startswith("Comments")
          and shown == ["src/keep.rs", "new", "2"],
          {"live": live, "entries": entries, "went to": went, "shown in diff": shown})


def c73_a_review_holds_comments_until_submitted(page):
    """C73: Start a review keeps a comment pending, tagged so and unresolvable, off the open
    counts and out of the JSON API's threads unless asked for, and the Comments tab's review bar
    submits it, publishing it at once. Runs after C33, on its plan."""
    page.goto(URL + "/plans/check/changes")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="K1 Change the code").click()
    page.click(".reef-side .reef-app-tab:nth-child(3)")
    page.wait_for_selector(".reef-app-comments > .reef-app-composer", timeout=10000)
    before = open_counts(page)
    composer = ".reef-app-comments > .reef-app-composer"
    buttons = page.eval_on_selector_all(f"{composer} .reef-app-actions button", "bs => bs.map(b => b.textContent)")
    # a general comment written in a review, which starts one
    page.fill(f"{composer} textarea", "Held for *later*.")
    page.click(f"{composer} [data-act=review]")
    page.wait_for_selector(".reef-app-review-bar", timeout=10000)
    # the bar shows at once, and the thread once the change stream has the list read again
    try:
        page.wait_for_function("() => [...document.querySelectorAll('.reef-app-comments .reef-app-thread')]"
                               ".some(t => t.textContent.includes('Held for later.'))", timeout=10000)
    except PlaywrightTimeout:
        pass
    pending = page.evaluate("""() => {
        const t = [...document.querySelectorAll('.reef-app-comments .reef-app-thread')]
            .find(t => t.textContent.includes('Held for later.'));
        return [t?.classList.contains('pending'), t?.querySelector('.reef-app-pending')?.textContent,
                t?.querySelector('.reef-app-mark') === null,
                document.querySelector('.reef-app-review-sum')?.textContent];
    }""")
    after = open_counts(page)
    in_review = page.eval_on_selector_all(f"{composer} .reef-app-actions button", "bs => bs.map(b => b.textContent)")
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-review.png"))

    # the JSON API leaves it out unless asked for it
    def bodies(query):
        path = f"{URL}/api/v1/projects/check/plans/changes/nodes/K1/comments{query}"
        with urllib.request.urlopen(authed(path), timeout=5, context=UNCHECKED) as answer:
            threads = json.loads(answer.read())
        return [c["body"] for t in threads for c in t["comments"] if "later" in c["body"]]

    hidden = {"plain": bodies(""), "asked": bodies("?pending=true")}
    check("C73 Start a review keeps a comment pending, tagged so, unresolvable and off the open counts",
          buttons == ["Comment", "Start a review"] and pending == [True, "pending", True, "Review · 1 pending"]
          and after == before and in_review == ["Comment now", "Add to review"],
          {"buttons": buttons, "pending": pending, "counts": [before, after], "in review": in_review})
    check("C73 the JSON API leaves a pending comment out unless asked for it",
          hidden == {"plain": [], "asked": ["Held for *later*."]}, hidden)
    # submitted, it is published at once and counted
    page.click(".reef-app-review-bar [data-act=submit]")
    page.wait_for_selector(".reef-app-review-bar", state="detached", timeout=10000)
    count = str(int(before[0] or "0") + 1)
    submitted = {
        "counts": wait_counts(page, count),
        "pending": page.evaluate("() => document.querySelectorAll('.reef-app-comments .reef-app-thread.pending').length"),
        "api": bodies(""),
    }
    check("C73 submitting the review publishes its comment at once",
          submitted == {"counts": [count, count], "pending": 0, "api": ["Held for *later*."]}, submitted)


def c36_comments_follow_the_code(page):
    """C36: a capture that moves a commented line shows its thread at the line's new place, resolved
    or not, one that deletes a commented line shows its thread as outdated, and an older revision
    still shows each thread where its line was then. Runs after C35, on its plan."""
    repo = WORK / "repo"
    page.goto(URL + "/plans/check/changes")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="K1 Change the code").click()
    page.click(".reef-side .reef-app-tab:text-is('Changes')")
    diff_mode(page, "classic")
    page.wait_for_selector('.reef-app-file-head[data-path="src/keep.rs"]', timeout=10000)
    # a thread on the line revision 2 added to small.rs, from another writer
    line = {"on": "line", "revision": 2, "path": "src/small.rs", "side": "new", "line": 4}
    request = authed(
        f"{URL}/api/v1/projects/check/plans/changes/nodes/K1/comments",
        data=json.dumps({"target": line, "body": "Why more?"}).encode(),
        headers={"content-type": "application/json"}, method="POST")
    with urllib.request.urlopen(request, timeout=5, context=UNCHECKED) as answer:
        answer.read()
    # revision 3 adds a line above keep.rs's `B`, C35's resolved thread's line, and drops small.rs's last
    (repo / "src" / "keep.rs").write_text("a\nz\nB\nc\n")
    (repo / "src" / "small.rs").write_text('fn main() {\n    println!("<hi> & bye");\n}\n')
    git("add", "-A")
    reef("node", "capture")
    seen = {}
    try:
        page.wait_for_function("() => document.querySelector('.reef-app-revision')?.value === '3'", timeout=10000)
    except Exception:
        pass
    seen["picked"] = page.eval_on_selector(".reef-app-revision", "s => s.value")
    # in revision 3, the thread is under `B` where it is now, and small.rs has none
    moved = '.reef-app-diff[data-path="src/keep.rs"] tr.reef-app-line[data-side="new"][data-line="3"]'
    page.click('.reef-app-file-head[data-path="src/keep.rs"]')
    page.click('.reef-app-file-head[data-path="src/small.rs"]')
    page.wait_for_selector(f"{moved} + tr.reef-app-thread-row", timeout=10000)
    page.wait_for_selector('.reef-app-diff[data-path="src/small.rs"][data-revision="3"] tr.reef-app-line',
                           timeout=10000)
    under = """line => { const l = document.querySelector(line), row = l?.nextElementSibling;
        return [l?.querySelector('.reef-app-code').textContent,
                row?.classList.contains('reef-app-thread-row') ? row.querySelector('.reef-app-comment-body').textContent.trim() : null,
                [...(row?.querySelector('.reef-app-thread')?.classList ?? [])].filter(c => c !== 'reef-app-thread')]; }"""
    seen["r3 keep.rs:3"] = page.evaluate(under, moved)
    seen["r3 threads on small.rs"] = page.locator('.reef-app-diff[data-path="src/small.rs"] .reef-app-thread-row').count()
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-followed.png"))
    # the Comments tab names each where its line is now, and says which is outdated
    page.click(".reef-side .reef-app-tab:nth-child(3)")
    page.wait_for_selector(".reef-app-line-thread .reef-app-outdated", timeout=10000)
    seen["places"] = page.eval_on_selector_all(
        ".reef-app-line-thread",
        "ts => ts.map(t => [t.querySelector('code').textContent, !!t.querySelector('.reef-app-outdated')])")
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-outdated.png"))
    page.emulate_media(color_scheme="dark")
    page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-outdated-dark.png"))
    page.emulate_media(color_scheme="light")
    # revision 2 picked again still shows each thread where its line was then
    page.click(".reef-side .reef-app-tab:text-is('Changes')")
    diff_mode(page, "classic")
    page.wait_for_selector(".reef-app-revision", timeout=10000)
    page.select_option(".reef-app-revision", "2")
    try:
        page.wait_for_function("() => [...document.querySelectorAll('.reef-app-diff')].every(d => d.dataset.revision === '2')"
                               " && document.querySelectorAll('.reef-app-thread-row').length === 2", timeout=10000)
    except Exception:
        pass
    seen["r2 keep.rs:2"] = page.evaluate(
        under, '.reef-app-diff[data-path="src/keep.rs"] tr.reef-app-line[data-side="new"][data-line="2"]')
    seen["r2 small.rs:4"] = page.evaluate(
        under, '.reef-app-diff[data-path="src/small.rs"] tr.reef-app-line[data-side="new"][data-line="4"]')
    check("C36 a thread shows at its line in each revision it followed, and an outdated one says so",
          seen == {"picked": "3", "r3 keep.rs:3": ["+B", "hi <b>x</b>", ["resolved"]], "r3 threads on small.rs": 0,
                   "places": [["r2 · src/small.rs:4 · outdated in r3", True], ["r3 · src/keep.rs:3", False]],
                   "r2 keep.rs:2": ["+B", "hi <b>x</b>", ["resolved"]],
                   "r2 small.rs:4": ["+// more", "Why more?", ["open", "outdated"]]},
          seen)


def queue_order():
    """The check's queue as `reef queue ls` lists it: each entry's name, in order."""
    return [line.split()[1] for line in reef("queue", "ls").splitlines() if line[:1].isdigit()]


def queue_ranks():
    """Each entry of the check's queue with its rank, as the JSON API lists them."""
    with urllib.request.urlopen(authed(f"{URL}/api/v1/projects/check/queue"), timeout=5,
                                context=UNCHECKED) as answer:
        listing = json.load(answer)
    return [(listed["entry"]["node"], listed["rank"]) for listed in listing["entries"]]


def panel_order(page):
    """The queue panel's entries, in order, as their names."""
    return page.eval_on_selector_all(".reef-app-queue-entry", "es => es.map(e => e.dataset.node)")


def first_entry_is(page, node):
    """Waits for the queue panel's first entry to be a node."""
    page.wait_for_function(
        "node => document.querySelector('.reef-app-queue-entry')?.dataset.node === node", arg=node, timeout=10000)


def c25_a_drag_writes_one_row(page):
    """C25: the last entry dragged above the first writes that entry's row alone, and the CLI agrees."""
    # three entries of the plan's own queue, queued from the terminal
    for node in ["check/draws/W2", "check/draws/W3", "check/draws/L1"]:
        reef("queue", "add", node)
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.wait_for_function("() => document.querySelectorAll('.reef-app-queue-entry').length === 3", timeout=10000)
    page.evaluate("() => { window.__kept = 'same page'; }")
    before = queue_ranks()
    shown = panel_order(page)
    # the last entry's grip, dragged above the first entry's middle
    grip = page.locator(".reef-app-queue-grip").nth(2).bounding_box()
    first = page.locator(".reef-app-queue-entry").first.bounding_box()
    x = grip["x"] + grip["width"] / 2
    page.mouse.move(x, grip["y"] + grip["height"] / 2)
    page.mouse.down()
    page.mouse.move(x, first["y"] + 2, steps=8)
    marked = page.locator(".reef-app-queue-entry.drop-before").count() == 1
    page.screenshot(path=str(SHOTS / "reef-app-queue-drag.png"))
    page.mouse.up()
    first_entry_is(page, "check/draws/L1")
    after = queue_ranks()
    moved = [node for node, rank in after if (node, rank) not in before]
    listed, panel = queue_order(), panel_order(page)
    page.screenshot(path=str(SHOTS / "reef-app-queue.png"))
    check("C25 a drag writes one row, and reef queue ls agrees",
          shown == [node for node, _ in before] and marked and moved == ["check/draws/L1"]
          and len(after) == len(before) and listed == panel and panel[0] == "check/draws/L1"
          and page.evaluate("() => window.__kept") == "same page",
          {"before": before, "after": after, "rows moved": moved, "drop marked": marked, "ls": listed,
           "panel": panel})


def c25_keys_and_the_sidebar_queue(page):
    """C25: an entry moves by its arrow key, and the sidebar takes the selected node off and queues it first."""
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.wait_for_selector(".reef-app-queue-entry")
    seen = {}
    # the first entry moved down a place from the keyboard
    start = panel_order(page)
    page.locator(".reef-app-queue-entry").first.focus()
    page.keyboard.press("ArrowDown")
    first_entry_is(page, start[1])
    seen["arrow down"] = (panel_order(page), queue_order())
    # L1 selected in the diagram, then taken off from its sidebar
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    page.locator(".reef-viewport .reef-node", has_text="L1 After the work").click()
    page.wait_for_selector(".reef-side [data-act=unqueue]", timeout=5000)
    page.click(".reef-side [data-act=unqueue]")
    page.wait_for_function(
        "() => ![...document.querySelectorAll('.reef-app-queue-entry')].some(e => e.dataset.node === 'check/draws/L1')",
        timeout=10000)
    page.wait_for_timeout(200)
    seen["taken off"] = (panel_order(page), queue_order(), page.locator(".reef-side [data-act=unqueue]").count())
    # and queued first again
    page.click(".reef-side [data-act=queue-top]")
    first_entry_is(page, "check/draws/L1")
    seen["queued first"] = (panel_order(page), queue_order())
    page.screenshot(path=str(SHOTS / "reef-app-queue-side.png"))
    rest = [node for node in start if node != "check/draws/L1"]
    check("C25 an entry moves by its keys, and the sidebar queues and takes off",
          seen["arrow down"] == ([start[1], start[0], start[2]],) * 2
          and seen["taken off"] == (rest, rest, 0)
          and seen["queued first"] == (["check/draws/L1", *rest],) * 2,
          seen)


def menu_on(page, locator):
    """Right-clicks a box or a group's head, and waits for its node's menu."""
    locator.click(button="right")
    page.wait_for_selector(".reef-app-menu", timeout=5000)
    return page.get_attribute(".reef-app-menu", "data-node")


def menu_gone(page):
    """Waits for the node menu to close."""
    page.wait_for_function("() => !document.querySelector('.reef-app-menu')", timeout=10000)


def last_entry_is(page, node):
    """Waits for the queue panel's last entry to be a node."""
    page.wait_for_function(
        "node => [...document.querySelectorAll('.reef-app-queue-entry')].at(-1)?.dataset.node === node",
        arg=node, timeout=10000)


def c100_the_node_menu(page):
    """C100: a right-click on a box opens its node's menu in place of the browser's, which queues it, takes it
    off, sets its status, opens its sidebar at a tab and copies its id, and closes on Escape or a press outside."""
    page.context.grant_permissions(["clipboard-read", "clipboard-write"], origin=URL)
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.wait_for_selector(".reef-app-queue-entry")
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    # whether the page kept the browser's own menu from each right-click
    page.evaluate("() => document.addEventListener('contextmenu', e => { window.__prevented = e.defaultPrevented; })")
    node = lambda title: page.locator(".reef-viewport .reef-node", has_text=title)
    acts = lambda: page.eval_on_selector_all(".reef-app-menu [data-act]", "bs => bs.map(b => b.dataset.act)")
    seen = {}
    start = panel_order(page)
    # W1, not queued, is queued last from its menu
    seen["W1 menu"] = (menu_on(page, node("W1 Lay the ground")), page.evaluate("() => window.__prevented"),
                       "menu-unqueue" in acts(), "menu-status" in acts())
    page.screenshot(path=str(SHOTS / "reef-app-node-menu.png"))
    page.click(".reef-app-menu [data-act=menu-queue-bottom]")
    last_entry_is(page, "check/draws/W1")
    menu_gone(page)
    seen["queued last"] = (panel_order(page), queue_order())
    # queued now, it is moved first, then taken off
    menu_on(page, node("W1 Lay the ground"))
    seen["queued W1 offers off"] = "menu-unqueue" in acts()
    page.click(".reef-app-menu [data-act=menu-queue-top]")
    first_entry_is(page, "check/draws/W1")
    seen["queued first"] = (panel_order(page), queue_order())
    menu_on(page, node("W1 Lay the ground"))
    page.click(".reef-app-menu [data-act=menu-unqueue]")
    page.wait_for_function(
        "() => ![...document.querySelectorAll('.reef-app-queue-entry')].some(e => e.dataset.node === 'check/draws/W1')",
        timeout=10000)
    seen["taken off"] = (panel_order(page), queue_order())
    # a group's menu queues it, sets no status, and Escape closes it
    head = page.locator(".reef-viewport .reef-group .reef-head", has_text="G1 The work").first
    seen["G1 menu"] = (menu_on(page, head), "menu-queue-top" in acts(), "menu-status" in acts())
    page.keyboard.press("Escape")
    menu_gone(page)
    # a press outside the menu, even on another box, closes it and selects nothing: on W2's left end, clear of the
    # menu opened beside L1 above it, which a queued box's badge (C138) moves a few pixels
    menu_on(page, node("L1 After the work"))
    w2 = node("W2 Build on it").locator(".reef-box").bounding_box()
    page.mouse.click(w2["x"] + 12, w2["y"] + w2["height"] / 2)
    menu_gone(page)
    page.wait_for_timeout(300)
    seen["pressed outside"] = page.locator(".reef-side").count()
    # L1's status set from its menu, then back to do
    menu_on(page, node("L1 After the work"))
    seen["L1 to do marked"] = page.get_attribute(".reef-app-menu [data-status=todo]", "class")
    page.click(".reef-app-menu [data-act=menu-status][data-status=blocked]")
    menu_gone(page)
    page.wait_for_function(
        "() => [...document.querySelectorAll('.reef-viewport .reef-node')]"
        ".some(e => e.textContent.includes('L1 After the work') && e.classList.contains('s-blocked'))",
        timeout=10000)
    seen["blocked"] = "status: blocked" in reef("node", "get", "L1", "--plan", "draws")
    menu_on(page, node("L1 After the work"))
    seen["L1 blocked marked"] = page.get_attribute(".reef-app-menu [data-status=blocked]", "class")
    page.click(".reef-app-menu [data-act=menu-status][data-status=todo]")
    menu_gone(page)
    page.wait_for_function(
        "() => [...document.querySelectorAll('.reef-viewport .reef-node')]"
        ".some(e => e.textContent.includes('L1 After the work') && !e.classList.contains('s-blocked'))",
        timeout=10000)
    seen["to do again"] = "status:" not in reef("node", "get", "L1", "--plan", "draws")
    # W2's sidebar opened at its Comments tab
    menu_on(page, node("W2 Build on it"))
    page.click(".reef-app-menu [data-act=menu-tab][data-tab=comments]")
    page.wait_for_selector(".reef-side", timeout=5000)
    menu_gone(page)
    seen["tab"] = (page.inner_text(".reef-side .reef-id"), page.inner_text(".reef-side .reef-app-tab.on"))
    # and L1's id copied
    menu_on(page, node("L1 After the work"))
    page.click(".reef-app-menu [data-act=menu-copy]")
    menu_gone(page)
    seen["copied"] = page.evaluate("() => navigator.clipboard.readText()")
    check("C100 the node menu queues, takes off, sets a status, opens a tab and copies the id",
          seen["W1 menu"] == ("W1", True, False, True)
          and seen["queued last"] == ([*start, "check/draws/W1"],) * 2
          and seen["queued W1 offers off"]
          and seen["queued first"] == (["check/draws/W1", *start],) * 2
          and seen["taken off"] == (start, start)
          and seen["G1 menu"] == ("G1", True, False)
          and seen["pressed outside"] == 0
          and "on" in seen["L1 to do marked"].split() and seen["blocked"]
          and "on" in seen["L1 blocked marked"].split() and seen["to do again"]
          and seen["tab"][0] == "W2" and seen["tab"][1].startswith("Comments")
          and seen["copied"] == "L1",
          seen)



def go_to_plan(page, name):
    """Goes to another plan of the shown plan's project from the bar's switcher: by its tab where the row has it,
    else from the menu the tabs the row has no room for fold into (C165)."""
    switch = ".reef-app-plan-switch"
    # the row folds its tabs once the page's script has measured it
    page.wait_for_selector(f"{switch}[data-measured=true]", timeout=20000)
    tabs = page.eval_on_selector_all(f"{switch} a.reef-app-plan-tab",
                                     "tabs => tabs.map(t => [t.firstChild.textContent, t.classList.contains('folded')])")
    if dict(tabs).get(name):
        page.click(f"{switch} .reef-app-plan-more")
        page.wait_for_selector(".reef-app-plan-menu a.reef-app-menu-item")
        items = page.eval_on_selector_all(".reef-app-plan-menu a.reef-app-menu-item",
                                          "items => items.map(i => i.firstChild.textContent)")
        page.click(f".reef-app-plan-menu a.reef-app-menu-item >> nth={items.index(name)}")
    else:
        row = [tab for tab, folded in tabs if not folded]
        page.click(f"{switch} a.reef-app-plan-tab:not(.folded) >> nth={row.index(name)}")


def plan_tabs(page):
    """The plan page's switcher: each tab's plan, the branch it shows, and whether it is the one shown."""
    return page.eval_on_selector_all(
        ".reef-app-plan-switch .reef-app-plan-tab",
        "tabs => tabs.map(t => [t.firstChild.textContent, t.querySelector('.reef-app-branch')?.textContent,"
        " t.classList.contains('on')])")


def c96_plans_side_by_side(page):
    """C96: the picker and the plan page's switcher show each plan's branch, the switcher moves between plans,
    and each plan's page shows its own queue alone."""
    # a plan following `b2` beside the check's others, a node of it queued
    git("branch", "b2")
    reef("plan", "new", "side", "--branch", "b2")
    put("side", node_yaml("S1", "S1 The side's first"))
    reef("queue", "add", "check/side/S1")
    seen = {}
    # the picker names what each plan follows
    page.goto(URL + "/")
    page.wait_for_selector(".reef-app-plans a:text-is('side')")
    seen["picker"] = page.eval_on_selector_all(
        ".reef-app-plans li", "items => items.map(li => [li.querySelector('a').textContent,"
        " li.querySelector('.reef-app-branch')?.textContent])")
    # the plan page's switcher lists the project's plans, the one shown marked
    page.goto(URL + "/plans/check/draws")
    wait_drawn(page)
    page.wait_for_selector(".reef-app-plan-switch .reef-app-plan-tab.on")
    page.wait_for_selector(".reef-app-queue-entry")
    seen["draws tabs"] = plan_tabs(page)
    seen["draws queue"] = panel_order(page)
    page.screenshot(path=str(SHOTS / "reef-app-plan-switch.png"))
    # moving to `side` shows its page, its tab marked, and its own queue alone
    go_to_plan(page, "side")
    page.wait_for_url(URL + "/plans/check/side")
    page.wait_for_function(
        "() => document.querySelector('.reef-app-plan-switch .on')?.firstChild.textContent === 'side'",
        timeout=10000)
    page.wait_for_function(
        "() => [...document.querySelectorAll('.reef-app-queue-entry')].map(e => e.dataset.node).join() === 'check/side/S1'",
        timeout=10000)
    seen["side name"] = page.inner_text(".reef-app-plan-name")
    seen["side queue"] = panel_order(page)
    page.screenshot(path=str(SHOTS / "reef-app-plan-side.png"))
    picker = dict(seen["picker"])
    tabs = {name: (branch, on) for name, branch, on in seen["draws tabs"]}
    check("C96 the app moves between a project's plans, each showing its branch and its own queue",
          picker.get("side") == "b2" and picker.get("draws") == "working tree"
          and tabs.get("draws") == ("working tree", True) and tabs.get("side") == ("b2", False)
          and "check/side/S1" not in seen["draws queue"] and len(seen["draws queue"]) > 0
          and seen["side name"] == "check/side" and seen["side queue"] == ["check/side/S1"],
          seen)


def c180_the_bar_follows_a_branch_moved_by_the_cli(page):
    """C180: the plan page's bar has no branch picker, its switch naming the branch each plan follows, and a
    plan moved with `reef plan branch` shows its new branch in an open page's bar, live."""
    # `b3` beside `side`'s `b2` (C96 listed `side`)
    git("branch", "b3")
    seen = {}
    page.goto(URL + "/plans/check/side")
    wait_drawn(page)
    page.wait_for_selector(".reef-app-plan-switch .reef-app-plan-tab.on")
    # nothing in the bar picks a branch, and its switch names each plan's
    seen["pickers"] = page.eval_on_selector_all(".reef-app-bar select, .reef-app-branch-pick", "found => found.length")
    seen["before"] = {name: branch for name, branch, _ in plan_tabs(page)}
    # the plan moved by the CLI, its tab naming `b3` with no reload, as the mark left on the page shows
    page.evaluate("() => { window.reefC180 = true; }")
    reef("plan", "branch", "side", "b3")
    page.wait_for_function(
        "() => document.querySelector('.reef-app-plan-switch .on .reef-app-branch')?.textContent === 'b3'",
        timeout=10000)
    seen["kept"] = page.evaluate("() => window.reefC180 === true")
    seen["after"] = {name: branch for name, branch, _ in plan_tabs(page)}
    seen["ls"] = [line for line in reef("plan", "ls").splitlines() if line.startswith("check/side")]
    page.locator(".reef-app-bar").screenshot(path=str(SHOTS / "reef-app-bar-branch.png"))
    check("C180 the plan bar has no branch picker, and its switch names the branch each plan follows",
          seen["pickers"] == 0 and seen["before"].get("side") == "b2"
          and seen["before"].get("draws") == "working tree",
          seen)
    check("C180 a plan moved with `reef plan branch` shows its new branch in an open page's bar, live",
          seen["kept"] and seen["after"].get("side") == "b3" and len(seen["ls"]) == 1
          and "follows `b3`" in seen["ls"][0],
          seen)


def c96_a_fetch_reloads_only_its_branchs_plan(page):
    """C96: a fetch that moves one branch reloads the page of the plan that follows it, and not its sibling's."""
    # a remote repo with `main` and `b2`, registered by its URL, with a plan following each
    remote = WORK / "branches"
    if remote.exists():
        shutil.rmtree(remote)
    bare, work = remote / "remote.git", remote / "work"
    run("git", "init", "-q", "--bare", "-b", "main", bare)
    run("git", "clone", "-q", bare, work)

    def wgit(*args):
        """Runs git in the remote's work clone as the check's own author."""
        return run("git", "-C", work, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid", *args)

    wgit("checkout", "-q", "-b", "main")
    (work / "README.md").write_text("# Branches\n")
    wgit("add", ".")
    wgit("commit", "-q", "-m", "main")
    wgit("push", "-q", "origin", "main")
    wgit("checkout", "-q", "-b", "b2")
    wgit("push", "-q", "origin", "b2")
    reef("project", "add", "branches", "--url", f"file://{bare}")
    for plan, branch in [("p1", None), ("p2", "b2")]:
        reef("plan", "new", plan, "--project", "branches", *(["--branch", branch] if branch else []))
        path = WORK / f"put-branches-{plan}.yaml"
        path.write_text(node_yaml("A1", f"A1 The first of {plan}"))
        reef("node", "put", str(path), "--project", "branches", "--plan", plan)
    # a tab on each plan's page, in a context of their own, each counting the payloads it reads
    reads = {"p1": 0, "p2": 0}
    tabs = {}
    context = signed(page.context.browser.new_context(ignore_https_errors=True))
    for plan in reads:
        tab = context.new_page()
        tab.on("request", lambda request, plan=plan: request.url.find("/app/payload") >= 0
               and request.url.find(f"plan={plan}") >= 0 and reads.__setitem__(plan, reads[plan] + 1))
        tab.goto(URL + f"/plans/branches/{plan}")
        wait_drawn(tab)
        tabs[plan] = tab
    tabs["p1"].wait_for_timeout(1000)
    before = dict(reads)
    # a push to `b2`, then a fetch, moves `b2` alone
    (work / "README.md").write_text("# Branches\n\nMoved.\n")
    wgit("commit", "-q", "-am", "b2 moved")
    wgit("push", "-q", "origin", "b2")
    fetched = reef("project", "fetch", "--project", "branches")
    # p2's page reads its payload again, and p1's never does
    deadline = time.monotonic() + 10
    while reads["p2"] == before["p2"] and time.monotonic() < deadline:
        tabs["p2"].wait_for_timeout(200)
    tabs["p1"].wait_for_timeout(1500)
    after = dict(reads)
    context.close()
    check("C96 a fetch reloads only the plan whose branch moved",
          after["p2"] > before["p2"] and after["p1"] == before["p1"] and "`b2` moved" in fetched,
          {"before": before, "after": after, "fetched": fetched})

# Claude Code as `reef loop run` runs it, played over stream-json for the session checks: on the
# loop's kickoff it takes the node with reef's own `loop take`, asks what the play asks and waits
# for the answer, marks the node done and runs reef's own Stop hook, then ends its turn
STUB = r'''#!/usr/bin/env python3
import json, os, subprocess, sys
REEF, PLAY = sys.argv[1], sys.argv[2]
SESSION = f"stub-{os.getpid()}"

def say(value):
    print(json.dumps(value), flush=True)

def text(words):
    say({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": words}]}})

def lines():
    for line in sys.stdin:
        try:
            yield json.loads(line)
        except ValueError:
            pass

INPUT = lines()

def ask(rid, tool, given):
    say({"type": "control_request", "request_id": rid,
         "request": {"subtype": "can_use_tool", "tool_name": tool, "input": given}})
    for line in INPUT:
        if line.get("type") == "control_response" and line["response"]["request_id"] == rid:
            return line["response"]["response"]
    sys.exit(0)

def reef(*args, stdin=None):
    return subprocess.run([REEF, *args], input=stdin, capture_output=True, text=True).stdout

def play(node):
    if PLAY == "permission":
        answer = ask(f"perm-{node}", "Bash", {"command": f"echo {node}"})
        text("Claude heard: " + ("allowed" if answer["behavior"] == "allow" else "denied: " + answer.get("message", "")))
    elif PLAY == "question":
        question = f"Which greeting for {node}?"
        answer = ask(f"ask-{node}", "AskUserQuestion", {"questions": [{
            "question": question, "header": "Greeting", "multiSelect": False,
            "options": [{"label": "Hello", "description": "The usual"}, {"label": "Hi", "description": "Shorter"}]}]})
        text("You picked " + answer.get("updatedInput", {}).get("answers", {}).get(question, "nothing") + ".")
    elif PLAY == "plan":
        plan, n = f"# Plan for {node}\n\nWrite the greeting.", 1
        while True:
            answer = ask(f"plan-{node}-{n}", "ExitPlanMode", {"plan": plan})
            if answer["behavior"] == "allow":
                text(f"Plan {n} was approved.")
                break
            n += 1
            plan = f"# Plan for {node}, revised\n\nWrite the greeting.\n\n{answer.get('message', '')}"

for message in INPUT:
    if message.get("type") != "user":
        continue
    said = message["message"]["content"][0]["text"]
    say({"type": "system", "subtype": "init", "session_id": SESSION, "permissionMode": "default"})
    if said.startswith("Take the next node"):
        taken = reef("loop", "take")
        say({"type": "assistant", "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "t1", "name": "mcp__reef__next_task", "input": {}}]}})
        say({"type": "user", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "t1", "content": taken}]}})
        name = next((line.split("`")[1] for line in taken.splitlines() if line.startswith("Took `")), None)
        if name:
            _, plan, node = name.split("/")
            play(node)
            reef("status", node, "done", "--plan", plan)
            stopped = reef("hook", "stop", stdin=json.dumps({"session_id": SESSION, "cwd": os.getcwd()}))
            try:
                message = json.loads(stopped)["systemMessage"]
                say({"type": "system", "subtype": "informational", "content": "Stop says: " + message})
            except ValueError:
                pass
        else:
            text("Nothing is ready to take.")
    else:
        text("You said: " + said)
    say({"type": "result", "subtype": "success", "num_turns": 3, "total_cost_usd": 0.01, "duration_ms": 5})
'''


def runner(plan, play, conf=None, repo=None, credentials=None):
    """Starts `reef loop run` in the check's repo, or another, narrowed to a plan, with Claude played by the
    stub, in a process group of its own. It is given the credentials file a login wrote, the check's own
    unless another is named, which the stub's own reef finds through `REEF_CREDENTIALS`."""
    stub = WORK / "claude-stub.py"
    stub.write_text(STUB)
    stub.chmod(0o755)
    claude = WORK / f"claude-{play}.sh"
    claude.write_text(f"#!/bin/sh\nexec python3 -I '{stub}' '{REEF / 'target/debug/reef'}' '{play}'\n")
    claude.chmod(0o755)
    env = dict(os.environ)
    for name in list(env):
        if name.startswith(("CLAUDE", "ZELLIJ", "TMUX")) or name == "REEF_PANE":
            env.pop(name)
    credentials = credentials or CREDENTIALS
    env["REEF_CREDENTIALS"] = str(credentials)
    env.pop("REEF_TOKEN", None)
    log = open(WORK / f"runner-{plan}.log", "w")
    return subprocess.Popen([REEF / "target/debug/reef", "--conf", conf or WORK / "reef.toml", "--credentials",
                             credentials, "loop", "run", "--plan", plan, "--claude", claude],
                            cwd=repo or WORK / "repo", env=env, stdout=log, stderr=subprocess.STDOUT,
                            start_new_session=True)


def stop_runner(process):
    """Stops a runner as Ctrl-C would, which lets go of its loop and detaches it."""
    try:
        os.killpg(process.pid, signal.SIGINT)
        process.wait(timeout=20)
    except (ProcessLookupError, subprocess.TimeoutExpired):
        os.killpg(process.pid, signal.SIGKILL)


def open_sessions(page, plan):
    """Opens a plan's page with its sessions panel, once a runner has attached."""
    page.goto(URL + f"/plans/check/{plan}")
    wait_drawn(page)
    page.click(".reef-app-sessions-toggle")
    page.wait_for_selector(".reef-app-runner[data-session] button[data-act=start]", timeout=20000)


def entries(page, kind=""):
    """How many entries of a kind the open transcript shows."""
    return page.locator(f".reef-app-transcript .reef-app-entry{'.' + kind if kind else ''}").count()


def c45_a_loop_started_from_the_app_streams_its_transcript(page):
    """C45: a runner attaches, the app starts its loop, and each session's transcript and prompt
    show live: a prompt allowed, the node done, and the next node taken in a fresh session."""
    reef("plan", "new", "runs")
    put("runs", node_yaml("R1", "R1 The first run"))
    put("runs", node_yaml("R2", "R2 The second run"))
    # a loop takes only the queue (C135)
    reef("queue", "add", "check/runs/R1")
    reef("queue", "add", "check/runs/R2")
    process = runner("runs", "permission")
    try:
        open_sessions(page, "runs")
        page.evaluate("() => { window.__kept = 'same page'; }")
        idle = page.inner_text(".reef-app-runner .reef-app-session-state")
        page.click(".reef-app-runner button[data-act=start]")
        # R1 taken, its tool waiting in a card, and counted in the bar
        page.wait_for_selector(".reef-app-prompt[data-prompt=perm-R1]", timeout=20000)
        # the bar counts from its own read of the sessions, which may come after the transcript's
        try:
            page.wait_for_function("() => document.querySelector('.reef-app-sessions-toggle').innerText"
                                   ".includes('1 waiting')", timeout=10000)
        except Exception:
            pass
        waiting = page.inner_text(".reef-app-sessions-toggle")
        before = entries(page)
        page.screenshot(path=str(SHOTS / "reef-app-session-prompt.png"))
        page.click(".reef-app-prompt[data-prompt=perm-R1] button[data-act=allow]")
        # R2 taken in a fresh session, its own prompt waiting, with no reload
        page.wait_for_selector(".reef-app-prompt[data-prompt=perm-R2]", timeout=20000)
        page.wait_for_function("() => document.querySelectorAll('.reef-app-entry.session').length === 2",
                               timeout=10000)
        after = entries(page)
        said = page.inner_text(".reef-app-transcript")
        page.screenshot(path=str(SHOTS / "reef-app-session.png"))
        # stopped from the app, letting go of R2
        page.click(".reef-app-runner button[data-act=stop]")
        page.wait_for_function("() => !document.querySelector('.reef-app-prompt')", timeout=10000)
        # the runner's row follows its own read of the loops, which may come after the transcript's
        try:
            page.wait_for_function("() => document.querySelector('.reef-app-runner-loop').innerText"
                                   " === 'No loop started'", timeout=10000)
        except Exception:
            pass
        stopped = page.inner_text(".reef-app-runner-loop")
        check("C45 a loop started from the app shows its transcript live",
              idle == "idle" and "1 waiting" in waiting and after > before
              and "Answered: allowed" in said and "Claude heard: allowed" in said and "`check/runs/R1` is done" in said
              and "status: done" in reef("node", "get", "R1", "--plan", "runs")
              and stopped == "No loop started" and page.evaluate("() => window.__kept") == "same page",
              {"idle": idle, "bar": waiting, "entries": [before, after], "stopped": stopped,
               "said": said[-600:]})
    finally:
        stop_runner(process)


def c46_a_question_is_answered_in_the_app(page):
    """C46: a session's question shows with its choices, a pick is sent once each question has one,
    and the session carries on with it; an answer in the user's own words goes the same way."""
    reef("plan", "new", "asks")
    put("asks", node_yaml("Q1", "Q1 The first question"))
    put("asks", node_yaml("Q2", "Q2 The second question"))
    # a loop takes only the queue (C135)
    reef("queue", "add", "check/asks/Q1")
    reef("queue", "add", "check/asks/Q2")
    process = runner("asks", "question")
    try:
        open_sessions(page, "asks")
        page.click(".reef-app-runner.picked button[data-act=start]")
        card = ".reef-app-question[data-prompt=ask-Q1]"
        page.wait_for_selector(card, timeout=20000)
        choices = page.locator(f"{card} [data-choice]").evaluate_all("els => els.map(e => e.dataset.choice)")
        legend = page.inner_text(f"{card} legend")
        waits = page.is_disabled(f"{card} button[data-act=answer]")
        page.screenshot(path=str(SHOTS / "reef-app-question.png"))
        # a pick, then the answer
        page.click(f"{card} [data-choice=Hi]")
        ready = page.is_enabled(f"{card} button[data-act=answer]")
        page.click(f"{card} button[data-act=answer]")
        page.wait_for_function("() => document.querySelector('.reef-app-transcript').innerText"
                               ".includes('You picked Hi.')", timeout=20000)
        # Q2's question, answered in the user's own words
        card = ".reef-app-question[data-prompt=ask-Q2]"
        page.wait_for_selector(card, timeout=20000)
        page.fill(f"{card} .reef-app-own", "Howdy")
        page.click(f"{card} button[data-act=answer]")
        page.wait_for_function("() => document.querySelector('.reef-app-transcript').innerText"
                               ".includes('You picked Howdy.')", timeout=20000)
        said = page.inner_text(".reef-app-transcript")
        check("C46 a question is answered in the app, and the session carries on",
              choices == ["Hello", "Hi"] and "Greeting" in legend and "Which greeting for Q1?" in legend
              and waits and ready and "status: done" in reef("node", "get", "Q1", "--plan", "asks")
              and "Answered: Which greeting for Q1? → Hi" in said,
              {"choices": choices, "legend": legend, "answer waits for a pick": waits, "then ready": ready,
               "said": said[-500:]})
    finally:
        stop_runner(process)


def c47_a_rejected_plan_comes_back_revised(page):
    """C47: a session's plan shows rendered, a rejection waits for feedback, the plan comes back
    revised from it, and an approval carries the session on to the node's end."""
    reef("plan", "new", "plans")
    put("plans", node_yaml("P1", "P1 The planned one"))
    # a loop takes only the queue (C135)
    reef("queue", "add", "check/plans/P1")
    process = runner("plans", "plan")
    try:
        open_sessions(page, "plans")
        page.click(".reef-app-runner.picked button[data-act=start]")
        card = ".reef-app-plan-card[data-prompt=plan-P1-1]"
        page.wait_for_selector(card, timeout=20000)
        heading = page.inner_text(f"{card} .reef-app-plan-body h1")
        waits = page.is_disabled(f"{card} button[data-act=reject]")
        page.fill(f"{card} textarea", "Name the test that covers it.")
        page.screenshot(path=str(SHOTS / "reef-app-plan.png"))
        page.click(f"{card} button[data-act=reject]")
        # the plan again, revised from the feedback
        card = ".reef-app-plan-card[data-prompt=plan-P1-2]"
        page.wait_for_selector(card, timeout=20000)
        revised = page.inner_text(f"{card} .reef-app-plan-body")
        page.click(f"{card} button[data-act=approve]")
        page.wait_for_function("() => document.querySelector('.reef-app-transcript').innerText"
                               ".includes('Plan 2 was approved.')", timeout=20000)
        page.wait_for_function("() => document.querySelector('.reef-app-runner.picked .reef-app-session-state')"
                               ".innerText === 'idle'", timeout=20000)
        kept = page.locator(".reef-app-entry.asked details").count()
        said = page.inner_text(".reef-app-transcript")
        check("C47 a rejected plan comes back revised, and an approved one carries on",
              heading == "Plan for P1" and waits and "revised" in revised
              and "Name the test that covers it." in revised and kept == 2
              and "Answered: rejected: Name the test that covers it." in said
              and "Answered: approved" in said and "nothing else is ready to take" in said
              and "status: done" in reef("node", "get", "P1", "--plan", "plans"),
              {"heading": heading, "reject waits for feedback": waits, "revised": revised, "plans kept": kept,
               "said": said[-500:]})
    finally:
        stop_runner(process)


def api(method, path, body=None):
    """Calls the JSON API as reef's own clients do, returning its status and its answer."""
    data = None if body is None else json.dumps(body).encode()
    request = authed(f"{URL}{path}", data=data, method=method, headers={"content-type": "application/json"})
    try:
        with urllib.request.urlopen(request, timeout=10, context=UNCHECKED) as answer:
            return answer.status, json.load(answer)
    except urllib.error.HTTPError as error:
        return error.code, json.load(error)


def c84_an_attached_session_streams_its_transcript(page):
    """C84: a terminal's own Claude Code session, attached through the API as `! reef loop run`
    attaches it, shows beside the runners with its pane and its loop's node, its transcript
    growing as its follower reports in steps, with no reload, and no buttons, prompt cards or
    reply box, since its terminal answers it; once detached it shows ended."""
    reef("plan", "new", "terminal")
    put("terminal", node_yaml("T1", "T1 Worked in a terminal"))
    # a loop takes only the queue (C135)
    reef("queue", "add", "check/terminal/T1")
    pane = "claude:4242"
    # the terminal's loop, holding T1, as `! reef loop start` and next_task leave it
    reef("loop", "start", "--pane", pane, "--plan", "terminal", "--no-open")
    reef("loop", "take", "--pane", pane)
    session = "c84-check"
    attach = {"id": session, "pane": {"kind": "claude", "pid": 4242}, "project": "check", "plan": "terminal",
              "host": "check-host", "cwd": str(WORK / "repo"), "state": "working", "claude": "s1"}
    attached, _ = api("POST", "/api/v1/sessions", attach)
    row = f".reef-app-runner.attached[data-session={session}]"
    try:
        page.goto(URL + "/plans/check/terminal")
        wait_drawn(page)
        page.evaluate("() => { window.__kept = 'same page'; }")
        page.click(".reef-app-sessions-toggle")
        page.wait_for_selector(row, timeout=20000)
        page.click(row)
        shown = page.inner_text(row)
        # entries reported in steps, each shown as it comes
        question = {"question": "Which greeting?", "header": "Greeting", "multiSelect": False,
                    "options": [{"label": "Hello"}, {"label": "Hi"}]}
        steps = [
            [{"at": 1, "kind": "user", "text": "Add a greeting"}],
            [{"at": 2, "kind": "text", "text": "step one"},
             {"at": 3, "kind": "asked", "prompt": {"id": "toolu_q1", "kind": "question", "questions": [question]}}],
            [{"at": 4, "kind": "answered", "prompt": "toolu_q1",
              "answer": {"answer": "answers", "answers": {"Which greeting?": "Hi"}}},
             {"at": 5, "kind": "text", "text": "step two"}],
        ]
        counts = []
        for k, entries_now in enumerate(steps):
            api("POST", f"/api/v1/sessions/{session}", {"entries": entries_now, "state": "working", "claude": "s1"})
            total = sum(len(step) for step in steps[:k + 1])
            page.wait_for_function(
                f"() => document.querySelectorAll('.reef-app-transcript .reef-app-entry').length === {total}",
                timeout=10000)
            counts.append(entries(page))
        said = page.inner_text(".reef-app-transcript")
        summary = page.inner_text(".reef-app-session-sum")
        acts = page.locator(f"{row} button").count()
        cards = page.locator(".reef-app-prompt").count() + page.locator(".reef-app-reply").count()
        # the app's act is refused, since its terminal answers it
        refused, acted = api("POST", f"/api/v1/sessions/{session}/orders", {"act": "start"})
        page.screenshot(path=str(SHOTS / "reef-app-attached-session.png"))
        # detached, it shows ended
        api("DELETE", f"/api/v1/sessions/{session}")
        page.wait_for_selector(f".reef-app-ended {row}", state="attached", timeout=10000)
        check("C84 an attached session's transcript shows live, to read",
              attached == 200 and "On T1" in shown and "Claude Code process 4242" in shown
              and counts == [1, 3, 5] and "Asked:" in said and "Which greeting? → Hi" in said
              and "Terminal session on" in summary and "answered in its terminal" in summary
              and acts == 0 and cards == 0 and refused == 409 and "in-terminal" in acted
              and page.evaluate("() => window.__kept") == "same page",
              {"row": shown, "counts": counts, "summary": summary, "buttons": acts, "cards": cards,
               "refused": refused, "said": said[-400:]})
    finally:
        reef("loop", "stop", "--pane", pane)


def explorer_rows(page, project):
    """The front page's plans of a project, in the order it lists them: each one's plan, state of work, whether it is
    active, branch, who listed it, its facts, and who works on what."""
    return page.eval_on_selector_all(
        f".reef-app-project[data-project='{project}'] .reef-app-plan-row",
        """rows => rows.map(r => {
            const text = sel => r.querySelector(sel)?.textContent ?? null;
            const all = sel => [...r.querySelectorAll(sel)].map(e => e.textContent);
            return {plan: r.dataset.plan, state: r.dataset.state, active: r.classList.contains('active'),
                    said: text('.reef-app-plan-state'), branch: text('.reef-app-branch'), listed: text('.reef-app-listed'),
                    done: text('.reef-app-plan-done'), today: text('.reef-app-done-today'),
                    today_ids: r.querySelector('.reef-app-done-today')?.title ?? null,
                    updated: text('.reef-app-updated'), exact: r.querySelector('.reef-app-updated')?.title ?? null,
                    workers: all('.reef-app-worker'), sessions: all('.reef-app-live-session'),
                    runs: all('.reef-app-live-run')};
        })""")


def explorer_row(page, plan):
    """The front page's row for one of the check project's plans, or None if it lists none."""
    return next((row for row in explorer_rows(page, "check") if row["plan"] == f"check/{plan}"), None)


def shows(page, selector, text):
    """Waits until an element the selector finds says exactly the text, returning whether one did within 10 s."""
    try:
        page.wait_for_function(
            "([sel, text]) => [...document.querySelectorAll(sel)].some(e => e.textContent === text)",
            arg=[selector, text], timeout=10000)
        return True
    except PlaywrightTimeout:
        return False


def quietly(*steps):
    """Runs each cleanup step, going on past one that fails, as one undoing a step that never ran does."""
    for step in steps:
        try:
            step()
        except Exception as error:  # noqa: BLE001 - a cleanup's failure is only reported
            print(f"cleanup: {error}")


def c121_the_front_page_sums_up_each_plan(page):
    """C121: the front page counts each project's plans and its active ones, lists the active first and the rest by their
    last update, and shows each plan's branch, who listed it, its state of work, its nodes done and those done in the last
    24 hours, its last update and who works on what, as the summary route answers them."""
    # a plan of two nodes, with nothing going on in it
    reef("plan", "new", "explore")
    put("explore", node_yaml("E1", "E1 The first to explore"))
    put("explore", node_yaml("E2", "E2 The second to explore"))
    page.goto(URL + "/")
    page.wait_for_selector(".reef-app-plan-row[data-plan='check/explore']")
    head = page.inner_text(".reef-app-project[data-project='check'] .reef-app-plan-count")
    rows = explorer_rows(page, "check")
    explore = explorer_row(page, "explore")
    page.screenshot(path=str(SHOTS / "reef-app-explorer.png"), full_page=True)
    # the summary route's answer, ordered as the page says it orders: active first, then the newest update, then by name
    status, summaries = api("GET", "/api/v1/projects/check/plan-summaries")
    active = [summary for summary in summaries if summary["active"]]
    expected = sorted(summaries, key=lambda summary: (
        not summary["active"], -summary["updated"]["at"] if "updated" in summary else float("inf"),
        summary["plan"]["name"]))
    order = [row["plan"] for row in rows]
    states = {row["plan"]: (row["state"], row["active"]) for row in rows}
    check("C121 each project counts its plans and its active ones, the active listed first",
          status == 200 and head == f"{len(summaries)} plans · {len(active)} active" and len(active) > 0
          and order == [summary["plan"]["name"] for summary in expected]
          and all(states[summary["plan"]["name"]] == (summary["state"], summary["active"]) for summary in summaries),
          {"head": head, "order": order, "expected": [summary["plan"]["name"] for summary in expected]})
    check("C121 each plan shows its branch, who listed it, its state, its nodes done today and its last update",
          explore is not None and explore["branch"] == "working tree" and explore["listed"] == "listed by check"
          and explore["state"] == "no-sessions" and explore["said"] == "no sessions" and not explore["active"]
          and explore["done"] == "0 of 2 done" and explore["today"] == "0 done in the last 24 hours"
          and explore["updated"] == "updated just now by check" and (explore["exact"] or "").endswith(" UTC")
          and explore["workers"] == explore["sessions"] == explore["runs"] == [],
          explore)


def c121_the_front_page_follows_one_stream(page):
    """C121: a node starting and going done, a session attaching and a test run starting each change the front page
    without a reload, over one change stream that names no project."""
    # a tab of its own, counting the change streams it opens
    context = signed(page.context.browser.new_context(ignore_https_errors=True))
    tab = context.new_page()
    streams, reads = [], []
    tab.on("request", lambda request: "/api/v1/changes" in request.url and streams.append(request.url))
    tab.on("response", lambda answer: "/app/plan-summaries" in answer.url and reads.append(answer.status))
    row = ".reef-app-plan-row[data-plan='check/explore']"
    head = ".reef-app-project[data-project='check'] .reef-app-plan-count"
    pane, session, run_id = "claude:4343", "c121-check", "c121-run"
    seen, waits = {}, {}
    try:
        tab.goto(URL + "/")
        tab.wait_for_selector(row)
        tab.evaluate("() => { window.__kept = 'same page'; }")
        seen["head before"] = tab.inner_text(head)
        # E1 started: the plan turns active, among the active ones, naming E1 and who started it
        reef("start", "E1", "--plan", "explore")
        waits["started"] = shows(tab, f"{row} .reef-app-worker", "E1 check")
        seen["head after"] = tab.inner_text(head)
        rows = explorer_rows(tab, "check")
        place = [r["plan"] for r in rows].index("check/explore")
        seen["among the active"] = all(r["active"] for r in rows[:place + 1])
        seen["started"] = explorer_row(tab, "explore")
        # E1 done: it counts one done in the last 24 hours, naming it on hover
        reef("status", "E1", "done", "--plan", "explore")
        waits["done"] = shows(tab, f"{row} .reef-app-done-today", "1 done in the last 24 hours")
        seen["done"] = explorer_row(tab, "explore")
        # a terminal's loop holding E2, and its session attached: sessions, naming whose and on what;
        # a loop takes only the queue (C135)
        reef("queue", "add", "check/explore/E2")
        reef("loop", "start", "--pane", pane, "--plan", "explore", "--no-open")
        reef("loop", "take", "--pane", pane)
        attach = {"id": session, "pane": {"kind": "claude", "pid": 4343}, "project": "check", "plan": "explore",
                  "host": "check-host", "cwd": str(WORK / "repo"), "state": "working", "claude": "s1"}
        attached, _ = api("POST", "/api/v1/sessions", attach)
        waits["sessions"] = shows(tab, f"{row} .reef-app-live-session", "check on E2")
        seen["sessions"] = explorer_row(tab, "explore")
        # a test run on E2, building: testing
        opened = {"id": run_id, "project": "check", "plan": "explore", "node": "E2", "host": "check-host",
                  "cwd": str(WORK / "repo"), "command": ["cargo", "test"], "state": "building"}
        ran, _ = api("POST", "/api/v1/test-runs", opened)
        waits["testing"] = shows(tab, f"{row} .reef-app-live-run", "check on E2, building")
        seen["testing"] = explorer_row(tab, "explore")
        tab.screenshot(path=str(SHOTS / "reef-app-explorer-live.png"), full_page=True)
        seen["kept"] = tab.evaluate("() => window.__kept")
        seen["streams"] = list(streams)
        seen["waits"] = waits
        seen["summary reads"] = list(reads)
        started, done, live, testing = seen["started"], seen["done"], seen["sessions"], seen["testing"]
        before = int(seen["head before"].split(" · ")[1].split()[0])
        after = int(seen["head after"].split(" · ")[1].split()[0])
        check("C121 a node done, a session attached and a run started change the page live, over one stream",
              started["active"] and "E1 check" in started["workers"] and after == before + 1
              and seen["among the active"]
              and done["today"] == "1 done in the last 24 hours" and done["today_ids"] == "E1"
              and done["done"] == "1 of 2 done"
              and attached == 200 and live["state"] == "sessions" and live["said"] == "sessions"
              and live["sessions"] == ["check on E2"] and "E2 check" in live["workers"]
              and ran in (200, 201) and testing["state"] == "testing" and testing["said"] == "testing"
              and testing["runs"] == ["check on E2, building"]
              and seen["kept"] == "same page" and len(streams) == 1 and "project=" not in streams[0]
              and all(waits.values()),
              seen)
    finally:
        # the run passed, the session detached and the loop stopped, so nothing stays live, each step that ran
        quietly(lambda: api("POST", f"/api/v1/test-runs/{run_id}", {"elapsed_ms": 1000, "state": "passed"}),
                lambda: api("DELETE", f"/api/v1/sessions/{session}"),
                lambda: reef("loop", "stop", "--pane", pane),
                context.close)


def keep_decisions(plan, node, decisions):
    """Keeps a node's decisions through the JSON API, as reef's hooks do."""
    body = json.dumps({"decisions": decisions}).encode()
    url = f"{URL}/api/v1/projects/check/plans/{plan}/nodes/{node}/decisions"
    request = authed(url, data=body, headers={"content-type": "application/json"})
    with urllib.request.urlopen(request, timeout=10, context=UNCHECKED) as answer:
        return json.load(answer)


# the C123 checks' book: a plan whose docs are a folder of its pages, an intro, a chapter holding
# a view of the plan and links, and a section with a page of its own and a child, each long
# enough that a heading's anchor scrolls
FILLER = "".join(f"Line {n} of the filler, which pushes what follows below the window.\n\n" for n in range(40))
BOOK_PAGES = {
    "book/README.md": "# The book\n\nWhere it starts. Read [the views](views.md#a-view).\n",
    "book/views.md": "# Views\n\nAbove the view.\n\n```reef\nfocus = \"BK\"\nexpand = \"all\"\nheight = \"360px\"\n```\n\n"
                     + FILLER + "## A view\n\nBelow it, see [BK1](node:BK1) and [the deep part](part/b.md#deep).\n\n" + FILLER,
    "book/part/README.md": "# Part one\n\nThe section's own page.\n",
    "book/part/b.md": "# Part one's child\n\n" + FILLER + "## Deep\n\nDeep text.\n\n" + FILLER,
}
# whether the C123 checks' plan has been made, by the run's first check that needs it
BOOK_MADE = []
BOOK_GROUP = """id: BK
title: "BK The book's work"
description:
  why: "The book's work is not grouped."
  what: "The book's work is grouped."
nodes:
  - id: BK1
    title: "BK1 The first of the book"
    description:
      why: "The book has no first node."
      what: "The book has a first node."
  - id: BK2
    title: "BK2 The second of the book"
    needs: [BK1]
    description:
      why: "The book has no second node."
      what: "The book has a second node."
"""


def book_plan():
    """The C123 checks' plan, `book`, made once: its group of two and its docs, a folder of pages."""
    if BOOK_MADE:
        return
    reef("plan", "new", "book")
    put("book", BOOK_GROUP)
    for path, text in BOOK_PAGES.items():
        source = WORK / ("book-" + path.replace("/", "-"))
        source.write_text(text)
        reef("page", "put", path, str(source), "--plan", "book")
    reef("plan", "docs", "book", "book")
    BOOK_MADE.append("book")


def docs_state(page):
    """What the docs view shows: the open chapter's heading, the bar's marked chapter, every chapter the bar lists, and
    the previous and next links' titles."""
    return page.evaluate("""() => {
        const text = (el) => el ? el.textContent.trim() : null;
        return {
            heading: text(document.querySelector('.reef-app-book-main h1')),
            active: text(document.querySelector('.reef-app-book-bar a.active')),
            listed: [...document.querySelectorAll('.reef-app-book-bar .reef-app-chapter-line')].map(text),
            prev: text(document.querySelector('.reef-app-book-prev .reef-app-book-near')),
            next: text(document.querySelector('.reef-app-book-next .reef-app-book-near')),
        };
    }""")


def wait_heading(page, heading, timeout=10000):
    """Waits for the docs view to show a chapter whose first heading is the one given."""
    try:
        page.wait_for_function("(h) => document.querySelector('.reef-app-book-main h1')?.textContent.trim() === h",
                               arg=heading, timeout=timeout)
    except Exception:
        pass


def heading_top(page, anchor):
    """How far a heading sits below the top of the docs view's column, in pixels, or None with no such heading."""
    return page.evaluate("""(id) => {
        const column = document.querySelector('.reef-app-book-page');
        const heading = column && column.querySelector(`[id="${id}"]`);
        return heading ? heading.getBoundingClientRect().top - column.getBoundingClientRect().top : null;
    }""", anchor)


def c123_the_chapter_bar_folds_and_pages_on(page):
    """C123: the docs view's chapter bar folds its sections and marks the open chapter, and a chapter's previous and
    next move through the book in order."""
    book_plan()
    page.goto(URL + "/plans/check/book/docs")
    wait_heading(page, "The book")
    first = docs_state(page)
    page.screenshot(path=str(SHOTS / "reef-app-docs.png"))
    page.emulate_media(color_scheme="dark")
    page.screenshot(path=str(SHOTS / "reef-app-docs-dark.png"))
    page.emulate_media(color_scheme="light")
    # the section not holding the open chapter starts folded, and its toggle unfolds and folds it
    section = page.locator(".reef-app-chapter", has_text="Part one").first
    child = ".reef-app-book-bar a:has-text(\"Part one's child\")"
    folded = page.locator(child).count()
    section.locator(".reef-app-fold").first.click()
    page.wait_for_timeout(200)
    unfolded = page.locator(child).count()
    section.locator(".reef-app-fold").first.click()
    page.wait_for_timeout(200)
    refolded = page.locator(child).count()
    # next walks the book in order, each chapter marked as it opens, and prev walks back
    walked = [(first["heading"], first["active"])]
    for _ in range(3):
        before = docs_state(page)["heading"]
        page.click(".reef-app-book-next")
        try:
            page.wait_for_function("(h) => document.querySelector('.reef-app-book-main h1')?.textContent.trim() !== h",
                                   arg=before, timeout=10000)
        except Exception:
            pass
        state = docs_state(page)
        walked.append((state["heading"], state["active"]))
    last = docs_state(page)
    page.click(".reef-app-book-prev")
    wait_heading(page, "Part one")
    back = docs_state(page)
    titles = ["The book", "Views", "Part one", "Part one's child"]
    check("C123 the chapter bar folds a section and marks the open chapter",
          first["heading"] == "The book" and first["active"] is not None and "The book" in first["active"]
          and folded == 0 and unfolded == 1 and refolded == 0,
          {"first": first, "child shown folded, unfolded, folded again": (folded, unfolded, refolded)})
    check("C123 a chapter's previous and next move through the book in order",
          [heading for heading, _ in walked] == titles
          and all(active is not None and heading in active for heading, active in walked)
          and first["prev"] is None and first["next"] == "Views"
          and last["next"] is None and last["prev"] == "Part one" and back["heading"] == "Part one"
          and page.url.endswith("/plans/check/book/docs/book/part/README.md"),
          {"walked": walked, "last": last, "back": back, "url": page.url})


def c123_a_fence_draws_live(page):
    """C123: a reef fence in a chapter draws as a live view of the plan: its group's boxes, and a node put into the group
    from the terminal, without a reload."""
    book_plan()
    page.goto(URL + "/plans/check/book/docs/book/views.md")
    wait_heading(page, "Views")
    fence = ".reef-app-book-main .reef-app-fence .reef.reef-mounted"
    try:
        page.wait_for_selector(fence + " .reef-node", timeout=20000)
    except Exception:
        pass
    page.evaluate("() => { window.__kept = 'same page'; }")
    boxes = lambda: page.evaluate(f"() => [...document.querySelectorAll('{fence} .reef-viewport .reef-node')]"
                                  ".map(n => n.textContent)")
    before = boxes()
    height = page.evaluate(f"() => document.querySelector('{fence}')?.getBoundingClientRect().height ?? null")
    # a node put into the view's group shows in it
    put("book", """id: BK3
title: "BK3 The third of the book"
group: BK
description:
  why: "The book has no third node."
  what: "The book has a third node."
""")
    try:
        page.wait_for_function(f"() => [...document.querySelectorAll('{fence} .reef-viewport .reef-node')]"
                               ".some(n => n.textContent.includes('BK3'))", timeout=10000)
    except Exception:
        pass
    after = boxes()
    kept = page.evaluate("() => window.__kept")
    page.screenshot(path=str(SHOTS / "reef-app-docs-fence.png"))
    check("C123 a reef fence in a chapter draws as a live view of the plan",
          any("BK1" in box for box in before) and any("BK2" in box for box in before)
          and not any("BK3" in box for box in before) and any("BK3" in box for box in after)
          and height is not None and abs(height - 360) <= 4 and kept == "same page",
          {"before": before, "after": after, "height": height, "no reload": kept})


def c123_links_stay_in_the_docs(page):
    """C123: a link to another chapter opens it in the docs view at the heading its anchor names, without a reload, and
    a node: link opens that node on the plan's page."""
    book_plan()
    page.goto(URL + "/plans/check/book/docs")
    wait_heading(page, "The book")
    page.evaluate("() => { window.__kept = 'same page'; }")
    # a chapter's link opens it here, scrolled to the heading
    page.click(".reef-app-book-main a:has-text('the views')")
    wait_heading(page, "Views")
    page.wait_for_timeout(500)
    views_url = page.url
    top = heading_top(page, "a-view")
    kept = page.evaluate("() => window.__kept")
    # and so does one to a heading of a chapter in a section
    page.click(".reef-app-book-main a:has-text('the deep part')")
    wait_heading(page, "Part one's child")
    page.wait_for_timeout(500)
    deep_url = page.url
    deep_top = heading_top(page, "deep")
    deep_kept = page.evaluate("() => window.__kept")
    # back in the browser's history, the views chapter shows again
    page.go_back()
    wait_heading(page, "Views")
    back = docs_state(page)["heading"]
    # a link naming a node opens the plan's page with that node shown
    page.click(".reef-app-book-main .reef-app-run a[data-goto=BK1]")
    try:
        page.wait_for_function("() => document.querySelector('.reef-side h2')?.textContent === 'BK1 The first of the book'",
                               timeout=20000)
    except Exception:
        pass
    shown = sidebar_title(page)
    node_url = page.url
    check("C123 a link to another chapter opens it in the view at its heading",
          views_url.endswith("/plans/check/book/docs/book/views.md#a-view") and top is not None and -4 <= top < 80
          and kept == "same page"
          and deep_url.endswith("/plans/check/book/docs/book/part/b.md#deep") and deep_top is not None
          and -4 <= deep_top < 80 and deep_kept == "same page" and back == "Views",
          {"views": (views_url, top, kept), "deep": (deep_url, deep_top, deep_kept), "back": back})
    check("C123 a node: link in the docs opens that node",
          shown == "BK1 The first of the book" and node_url.endswith("/plans/check/book#BK1"),
          {"sidebar": shown, "url": node_url})


def c123_a_chapter_has_its_route_and_follows_edits(page):
    """C123: a chapter opens at its own route, a page edit draws the chapter bar and the open chapter again, and so does
    a fetch of the plan's branch, each without a reload."""
    book_plan()
    page.goto(URL + "/plans/check/book/docs/book/part/b.md")
    wait_heading(page, "Part one's child")
    opened = docs_state(page)
    page.evaluate("() => { window.__kept = 'same page'; }")
    # the page edited from the terminal, retitled, shows in the bar and the chapter
    got = reef("page", "get", "book/part/b.md", "--plan", "book")
    source = WORK / "book-part-b-edited.md"
    source.write_text(got.replace("# Part one's child", "# Part one's last child").replace("Deep text.", "Deeper text."))
    reef("page", "put", "book/part/b.md", str(source), "--plan", "book")
    wait_heading(page, "Part one's last child")
    try:
        page.wait_for_function("() => document.querySelector('.reef-app-book-bar a.active')?.textContent"
                               ".includes(\"Part one's last child\")", timeout=10000)
    except Exception:
        pass
    edited = docs_state(page)
    text = page.inner_text(".reef-app-book-main")
    kept = page.evaluate("() => window.__kept")
    check("C123 a chapter opens at its route, and a page edit draws the bar and the chapter again",
          opened["heading"] == "Part one's child" and opened["active"] is not None and "Part one's child" in opened["active"]
          and edited["heading"] == "Part one's last child" and "Part one's last child" in (edited["active"] or "")
          and "Deeper text." in text and kept == "same page",
          {"opened": opened, "edited": edited, "no reload": kept})
    # a remote project whose plan's docs are its repo's folder, fetched to a new commit
    remote = WORK / "booked"
    if remote.exists():
        shutil.rmtree(remote)
    bare, work = remote / "remote.git", remote / "work"
    run("git", "init", "-q", "--bare", "-b", "main", bare)
    run("git", "clone", "-q", bare, work)

    def wgit(*args):
        """Runs git in the remote's work clone as the check's own author."""
        return run("git", "-C", work, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid", *args)

    wgit("checkout", "-q", "-b", "main")
    (work / "docs").mkdir()
    (work / "docs/README.md").write_text("# Fetched\n\nFetched once.\n")
    wgit("add", ".")
    wgit("commit", "-q", "-m", "docs")
    wgit("push", "-q", "origin", "main")
    reef("project", "add", "booked", "--url", f"file://{bare}")
    reef("plan", "new", "p", "--project", "booked")
    path = WORK / "put-booked-p.yaml"
    path.write_text(node_yaml("A1", "A1 The first of booked"))
    reef("node", "put", str(path), "--project", "booked", "--plan", "p")
    reef("plan", "docs", "p", "docs", "--project", "booked")
    page.goto(URL + "/plans/booked/p/docs/docs/README.md")
    try:
        page.wait_for_function("() => document.querySelector('.reef-app-book-main')?.textContent.includes('Fetched once.')",
                               timeout=10000)
    except Exception:
        pass
    first = page.inner_text(".reef-app-book-main")
    page.evaluate("() => { window.__kept = 'same page'; }")
    (work / "docs/README.md").write_text("# Fetched\n\nFetched twice.\n")
    wgit("commit", "-q", "-am", "docs again")
    wgit("push", "-q", "origin", "main")
    fetched = reef("project", "fetch", "--project", "booked")
    try:
        page.wait_for_function("() => document.querySelector('.reef-app-book-main')?.textContent.includes('Fetched twice.')",
                               timeout=10000)
    except Exception:
        pass
    again = page.inner_text(".reef-app-book-main")
    kept = page.evaluate("() => window.__kept")
    check("C123 a fetch of the plan's branch draws the open chapter again",
          "Fetched once." in first and "Fetched twice." in again and kept == "same page",
          {"first": first[:80], "again": again[:80], "fetched": fetched, "no reload": kept})


# the plan page's own canvas and its diagram, past any view a chapter of its docs draws
PLAN_VIEW = ".reef-app-stage > .reef.reef-page"
# the plan page's one search field, in its bar (C182)
APP_SEARCH = ".reef-app-bar .reef-app-search-field"
PLAN_SVG = PLAN_VIEW + " > .reef-stage > .reef-svg"
# each pane of the plan's page that can show its docs
PANE_DOCS = {"main": ".reef-app-docs-main", "side": ".reef-app-side-docs"}
# the plan page's corner button, which moves what its main area shows to the sidebar (C181)
TO_SIDE = PLAN_VIEW + " > .reef-stage > .reef-app-to-side"
# the plan page's diagram while its sidebar holds it (C181)
SIDE_SVG = PLAN_VIEW + " > .reef-stage .reef-app-side-graph > .reef-app-side-board > .reef-svg"
# what each pane of the plan's page shows, as a function of the plan view's selector (C181): the main area's view, and
# the view the sidebar holds, `node` for a node's tabs alone, or null for no sidebar
PANES_SHOWN = """(view) => {
    const stage = document.querySelector(view + ' > .reef-stage');
    const has = (s) => !!stage?.querySelector(s);
    const main = has(':scope > .reef-svg') ? 'graph' : has(':scope > .reef-app-docs-main') ? 'docs'
        : has(':scope > .reef-app-activity-main') ? 'timeline' : has(':scope > .reef-app-code-main') ? 'code' : null;
    const side = has('.reef-app-side-graph') ? 'graph' : has('.reef-app-side-docs') ? 'docs'
        : has('.reef-app-side-timeline') ? 'timeline' : has('.reef-app-side-code') ? 'code'
        : has('.reef-side') ? 'node' : null;
    return {main, side};
}"""


def to_side(page):
    """Presses the plan page's corner button, moving what its main area shows to the sidebar (C181)."""
    page.click(TO_SIDE)


def docs_to_side(page):
    """Shows the plan's docs in the sidebar beside its graph, as the bar's Docs in sidebar did before C181: the docs in
    the main area, moved to the sidebar at the chapter they had, then the graph back in the main area."""
    page.click(".reef-app-bar [data-pane=docs]")
    page.wait_for_selector(PANE_DOCS["main"], timeout=10000)
    to_side(page)
    page.wait_for_selector(PANE_DOCS["side"], timeout=10000)
    page.click(".reef-app-bar [data-pane=graph]")
    wait_plan_drawn(page)


def close_side(page):
    """Closes the plan page's sidebar by its ×, letting go of the view it holds and of the node selected."""
    page.locator(PLAN_VIEW + " > .reef-stage .reef-side .reef-close").first.click()
    page.wait_for_timeout(200)


def panes_state(page):
    """What the plan page's panes show (C181): the main area's view, the view the sidebar holds, the bar's switches,
    those pressed and the one the sidebar holds, and the view the corner button would move."""
    return page.evaluate(f"""([view]) => {{
        const shown = ({PANES_SHOWN})(view);
        const bar = [...document.querySelectorAll('.reef-app-bar [data-pane]')];
        return {{
            main: shown.main,
            side: shown.side,
            buttons: bar.map(b => b.dataset.pane),
            pressed: bar.filter(b => b.getAttribute('aria-pressed') === 'true').map(b => b.dataset.pane),
            held: bar.filter(b => b.dataset.held === 'true').map(b => b.dataset.pane),
            corner: document.querySelector(view + ' > .reef-stage > .reef-app-to-side')?.dataset.view ?? null,
        }};
    }}""", [PLAN_VIEW])


def wait_panes(page, main, side, timeout=10000):
    """Waits for the plan page's main area to show one view and its sidebar to hold another, or None for none (C181)."""
    try:
        page.wait_for_function(f"""([view, main, side]) => {{
            const shown = ({PANES_SHOWN})(view);
            return shown.main === main && shown.side === side;
        }}""", arg=[PLAN_VIEW, main, side], timeout=timeout)
    except Exception:
        pass


def pane_heading(page, pane):
    """The first heading of the chapter a pane of the plan's page shows, `main` or `side`, or None."""
    return page.evaluate("(s) => document.querySelector(s)?.textContent.trim() ?? null",
                         PANE_DOCS[pane] + " .reef-app-book-main h1")


def wait_pane_heading(page, pane, heading, timeout=10000):
    """Waits for a pane of the plan's page to show a chapter whose first heading is the one given."""
    try:
        page.wait_for_function("([s, h]) => document.querySelector(s)?.textContent.trim() === h",
                               arg=[PANE_DOCS[pane] + " .reef-app-book-main h1", heading], timeout=timeout)
    except Exception:
        pass


def plan_state(page):
    """What the plan's page shows: its diagram's camera and boxes, whether its toolbar shows, each pane's chapter, the
    sidebar's node, the node selected on the diagram, each switch pressed, and the bar's switch the sidebar holds."""
    return page.evaluate("""([view, svg, main, side]) => {
        const one = (s) => document.querySelector(s);
        const text = (el) => el ? el.textContent.trim() : null;
        return {
            camera: one(svg + ' > .reef-viewport')?.getAttribute('transform') ?? null,
            boxes: [...document.querySelectorAll(svg + ' .reef-node, ' + svg + ' .reef-group')]
                .map(e => [e.getAttribute('class').split(' ').sort().join(' '), e.textContent]).sort(),
            toolbar: !!one(view + ' > .reef-toolbar'),
            main: text(one(main + ' .reef-app-book-main h1')),
            side: text(one(side + ' .reef-app-book-main h1')),
            node: text(one('.reef-side .reef-id')),
            selected: text(one(svg + ' .reef-node.sel')),
            pressed: Object.fromEntries([...document.querySelectorAll('[data-pane]')]
                .map(b => [(b.closest('.reef-side') ? 'side ' : 'bar ') + b.dataset.pane,
                           b.getAttribute('aria-pressed') + (b.disabled ? ' disabled' : '')])),
            held: document.querySelector('.reef-app-bar [data-held=true]')?.dataset.pane ?? null,
        };
    }""", [PLAN_VIEW, PLAN_SVG, PANE_DOCS["main"], PANE_DOCS["side"]])


def wait_plan_drawn(page):
    """Waits for the plan page's own diagram to hold boxes."""
    page.wait_for_selector(PLAN_SVG + " .reef-node", timeout=20000)


def c124_the_main_area_flips_to_the_docs_and_back(page):
    """C124: the plan page's main area switches to its docs, with no toolbar or diagram, and back to the graph, its camera
    and open groups as they were."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_drawn(page)
    wait_plan_drawn(page)
    # a camera and open groups of the reader's own: the group closed, then zoomed and panned
    page.click(PLAN_VIEW + " button[data-act=collapse]")
    page.wait_for_timeout(300)
    box = page.locator(PLAN_SVG).bounding_box()
    page.mouse.move(box["x"] + 80, box["y"] + 80)
    page.mouse.wheel(0, -200)
    page.mouse.down()
    page.mouse.move(box["x"] + 130, box["y"] + 110, steps=6)
    page.mouse.up()
    page.wait_for_timeout(300)
    before = plan_state(page)
    # Docs shows the book in the diagram's place, with no toolbar
    page.click(".reef-app-bar [data-pane=docs]")
    wait_pane_heading(page, "main", "The book")
    docs = plan_state(page)
    page.screenshot(path=str(SHOTS / "reef-app-docs-main.png"))
    # and Graph brings the diagram back as it was left
    page.click(".reef-app-bar [data-pane=graph]")
    wait_plan_drawn(page)
    page.wait_for_timeout(300)
    after = plan_state(page)
    check("C124 the main area shows the docs in the graph's place",
          docs["main"] == "The book" and docs["camera"] is None and not docs["toolbar"]
          and docs["pressed"].get("bar docs") == "true" and docs["pressed"].get("bar graph") == "false",
          docs)
    check("C124 back on the graph, its camera and open groups are as they were",
          after["camera"] == before["camera"] and after["boxes"] == before["boxes"] and after["toolbar"]
          and after["main"] is None and any("collapsed" in c for c, _ in after["boxes"]),
          {"before": (before["camera"], before["boxes"]), "after": (after["camera"], after["boxes"])})


def c124_the_sidebar_shows_the_docs(page):
    """C124: the sidebar shows the plan's docs with no node selected, and with one, and switches back to the node's
    tabs, while a node picked on the graph shows its tabs."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_plan_drawn(page)
    # with nothing selected, the docs moved to the sidebar beside the graph, with no node to switch to (C181)
    docs_to_side(page)
    wait_pane_heading(page, "side", "The book")
    bare = plan_state(page)
    page.screenshot(path=str(SHOTS / "reef-app-docs-side.png"))
    page.emulate_media(color_scheme="dark")
    page.screenshot(path=str(SHOTS / "reef-app-docs-side-dark.png"))
    page.emulate_media(color_scheme="light")
    # every group open, which fits the plan beside the sidebar, a box picked shows its node's tabs
    page.click(PLAN_VIEW + " button[data-act=expand]")
    page.wait_for_timeout(300)
    page.locator(PLAN_SVG + " .reef-node", has_text="BK1 The first of the book").click()
    page.wait_for_selector(".reef-side .reef-id", timeout=5000)
    picked = plan_state(page)
    # the sidebar's switch shows the docs with the node still selected, and goes back to its tabs
    page.click(".reef-side [data-pane=docs]")
    wait_pane_heading(page, "side", "The book")
    beside = plan_state(page)
    page.click(".reef-side [data-pane=node]")
    page.wait_for_selector(".reef-side .reef-id", timeout=5000)
    back = plan_state(page)
    # and with the docs there again, another box picked on the graph shows its tabs
    page.click(".reef-side [data-pane=docs]")
    wait_pane_heading(page, "side", "The book")
    page.locator(PLAN_SVG + " .reef-node", has_text="BK2 The second of the book").click()
    try:
        page.wait_for_function("() => document.querySelector('.reef-side .reef-id')?.textContent === 'BK2'",
                               timeout=5000)
    except Exception:
        pass
    flipped = plan_state(page)
    page.click(".reef-side .reef-close")
    page.wait_for_timeout(200)
    closed = plan_state(page)
    check("C124 the sidebar shows the docs with no node selected",
          bare["side"] == "The book" and bare["node"] is None and bare["selected"] is None
          and bare["pressed"].get("side node") == "false disabled" and bare["held"] == "docs",
          bare)
    check("C124 the sidebar shows the docs with a node selected, and switches back to its tabs",
          picked["node"] == "BK1" and picked["side"] is None and picked["pressed"].get("side docs") == "false"
          and picked["held"] == "docs"
          and beside["side"] == "The book" and beside["node"] is None and "BK1" in (beside["selected"] or "")
          and beside["pressed"].get("side node") == "false" and back["node"] == "BK1" and back["side"] is None,
          {"picked": picked, "beside": beside, "back": back})
    check("C124 a node picked on the graph shows its tabs in place of the docs, and the sidebar closes",
          flipped["node"] == "BK2" and flipped["side"] is None and closed["node"] is None and closed["side"] is None
          and not any(k.startswith("side ") for k in closed["pressed"]),
          {"flipped": flipped, "closed": closed})


def c124_a_node_link_opens_it_in_the_sidebar(page):
    """C124: a node: link in the docs in either pane opens the node in the sidebar, and selects it on the graph where
    the graph shows."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_plan_drawn(page)
    # the docs in the main area, a chapter's link opens its chapter there, on the plan's own route
    page.click(".reef-app-bar [data-pane=docs]")
    wait_pane_heading(page, "main", "The book")
    page.click(PANE_DOCS["main"] + " .reef-app-book-main a:has-text('the views')")
    wait_pane_heading(page, "main", "Views")
    views_url = page.url
    # a link naming a node opens it in the sidebar, the docs staying in the main area
    page.click(PANE_DOCS["main"] + " .reef-app-run a[data-goto=BK1]")
    page.wait_for_selector(".reef-side .reef-id", timeout=5000)
    page.wait_for_timeout(300)
    in_main = plan_state(page)
    page.screenshot(path=str(SHOTS / "reef-app-docs-main-node.png"))
    page.emulate_media(color_scheme="dark")
    page.screenshot(path=str(SHOTS / "reef-app-docs-main-node-dark.png"))
    page.emulate_media(color_scheme="light")
    # the graph back, with nothing selected, and the docs moved to the sidebar, at the chapter they had (C181)
    page.click(".reef-side .reef-close")
    docs_to_side(page)
    wait_pane_heading(page, "side", "Views")
    # there the link selects the node on the graph and shows its tabs
    page.click(PANE_DOCS["side"] + " .reef-app-run a[data-goto=BK1]")
    try:
        page.wait_for_function("() => document.querySelector('.reef-side .reef-id')?.textContent === 'BK1'",
                               timeout=5000)
    except Exception:
        pass
    in_side = plan_state(page)
    page.click(".reef-side .reef-close")
    check("C124 a node: link in the main area's docs opens it in the sidebar, the docs staying",
          views_url.endswith("/plans/check/book") and in_main["node"] == "BK1" and in_main["main"] == "Views"
          and in_main["camera"] is None,
          {"url": views_url, "state": in_main})
    check("C124 a node: link in the sidebar's docs selects it on the graph and shows its tabs",
          in_side["node"] == "BK1" and in_side["side"] is None and "BK1" in (in_side["selected"] or ""),
          in_side)


def c124_the_panes_are_kept_across_reloads(page):
    """C124: each pane's choice and open chapter are kept across reloads, per plan, and the docs' own page's Graph link
    opens the graph. Since C181 the docs show in one pane at a time, so each pane's chapter is taken in turn."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_plan_drawn(page)
    # the views chapter in the main area, from its bar, whatever chapter an earlier check left open there
    page.click(".reef-app-bar [data-pane=docs]")
    page.wait_for_selector(PANE_DOCS["main"] + " .reef-app-book-bar a", timeout=10000)
    page.locator(PANE_DOCS["main"] + " .reef-app-book-bar a", has_text="Views").first.click()
    wait_pane_heading(page, "main", "Views")
    main_url = page.url
    in_main = plan_state(page)
    # a reload shows it again
    page.reload()
    wait_pane_heading(page, "main", "Views")
    main_reloaded = plan_state(page)
    # the docs moved to the sidebar beside the graph, and the section's own page opened there from its folded bar
    to_side(page)
    page.wait_for_selector(PANE_DOCS["side"], timeout=10000)
    page.click(".reef-app-bar [data-pane=graph]")
    wait_plan_drawn(page)
    toggle = PANE_DOCS["side"] + " .reef-app-book-toggle"
    page.wait_for_selector(toggle, timeout=10000)
    folded = page.get_attribute(toggle, "aria-expanded")
    page.click(toggle)
    page.locator(PANE_DOCS["side"] + " .reef-app-book-bar a", has_text="Part one").first.click()
    wait_pane_heading(page, "side", "Part one")
    refolded = page.get_attribute(toggle, "aria-expanded")
    side_url = page.url
    in_side = plan_state(page)
    # the sidebar's bar closed again, as the checks after expect it (C179)
    page.click(toggle)
    # a reload shows the graph and the docs beside it again
    page.reload()
    wait_plan_drawn(page)
    wait_pane_heading(page, "side", "Part one")
    side_reloaded = plan_state(page)
    # another plan of the project, switched to, opens as its own were kept, on its graph
    go_to_plan(page, "first")
    page.wait_for_selector(PLAN_SVG + " .reef-node", timeout=20000)
    page.wait_for_timeout(500)
    other = plan_state(page)
    # and the plan switched back to has its own again
    go_to_plan(page, "book")
    wait_plan_drawn(page)
    wait_pane_heading(page, "side", "Part one")
    again = plan_state(page)
    # the docs picked in the bar come back to the main area, the graph going to the sidebar
    page.click(".reef-app-bar [data-pane=docs]")
    wait_pane_heading(page, "main", "Part one")
    # and the docs' own page's Graph link opens the plan's page on its graph, the docs beside it
    page.goto(URL + "/plans/check/book/docs")
    wait_docs_heading(page, "The book")
    page.click(".reef-app-bar .reef-app-pane-link:has-text('Graph')")
    wait_plan_drawn(page)
    wait_pane_heading(page, "side", "Part one")
    graphed = plan_state(page)
    # the plan left with nothing in the sidebar, for the checks after
    close_side(page)
    left = plan_state(page)
    check("C124 a chapter opened in either pane stays on the plan's page, the sidebar's bar staying as it was left",
          main_url.endswith("/plans/check/book") and side_url.endswith("/plans/check/book")
          and in_main["main"] == "Views" and in_side["side"] == "Part one" and folded == "false" and refolded == "true",
          {"urls": [main_url, side_url], "main": in_main, "side": in_side, "expanded": (folded, refolded)})
    check("C124 each pane's choice and chapter are kept across a reload",
          main_reloaded["main"] == "Views" and main_reloaded["camera"] is None
          and main_reloaded["pressed"].get("bar docs") == "true"
          and side_reloaded["side"] == "Part one" and side_reloaded["camera"] is not None
          and side_reloaded["pressed"].get("bar graph") == "true" and side_reloaded["held"] == "docs",
          {"main": main_reloaded, "side": side_reloaded})
    check("C124 the panes are kept per plan",
          other["camera"] is not None and other["main"] is None and other["side"] is None
          and again["side"] == "Part one" and again["camera"] is not None,
          {"other": other, "again": again})
    check("C124 the docs' own Graph link opens the plan's graph",
          graphed["camera"] is not None and graphed["main"] is None and graphed["side"] == "Part one"
          and left["side"] is None,
          {"graphed": graphed, "left": left})


def book_bar(page, pane):
    """A docs pane's chapter bar on the plan's page (C179): what its toggle says, whether the bar shows, and as
    [x, y, w, h] the bar's chapters, the pane's page, the pane, the stage and the floating panel, each None if not
    drawn."""
    return page.evaluate("""([pane, stage]) => {
        const box = (el) => {
            if (!el) return null;
            const r = el.getBoundingClientRect();
            return [Math.round(r.x), Math.round(r.y), Math.round(r.width), Math.round(r.height)];
        };
        const root = document.querySelector(pane);
        const bar = root?.querySelector('.reef-app-book-bar');
        return {
            expanded: root?.querySelector('.reef-app-book-toggle')?.getAttribute('aria-expanded') ?? null,
            shown: bar ? getComputedStyle(bar).visibility === 'visible' : null,
            bar: box(bar?.querySelector('.reef-app-book-bar-in')),
            page: box(root?.querySelector('.reef-app-book-page')),
            pane: box(root),
            stage: box(document.querySelector(stage)),
            float: box(document.querySelector('.reef-float')),
        };
    }""", [PANE_DOCS[pane], PLAN_VIEW + " > .reef-stage"])


# the plan page's own sidebar edge, not a fence's in its docs
PLAN_GRIP = PLAN_VIEW + " > .reef-stage > .reef-side-grip"


def bar_out(seen):
    """Whether a sidebar's chapter bar shows to the sidebar's left, over the graph: its right edge on the sidebar's
    left edge, as tall as the sidebar."""
    bar, pane = seen["bar"], seen["pane"]
    return (seen["shown"] is True and bar is not None and pane is not None
            and abs(bar[0] + bar[2] - pane[0]) <= 2 and bar[2] >= 290 and abs(bar[3] - pane[3]) <= 2)


def bar_inside(seen):
    """Whether a sidebar's chapter bar shows within the sidebar, beside its page."""
    bar, page, pane = seen["bar"], seen["page"], seen["pane"]
    return (seen["shown"] is True and bar is not None and pane is not None and page is not None
            and bar[0] >= pane[0] and bar[0] + bar[2] <= pane[0] + pane[2] and page[0] >= bar[0] + bar[2] - 2)


def wait_slid(page):
    """Waits out the chapter bar's slide, 0.3 s."""
    page.wait_for_timeout(450)


def c179_the_toggle_slides_the_bar(page):
    """C179: a toggle at the docs' top left slides the chapter bar out from the left and back: in the main area, where
    it starts open beside the page, and in the sidebar, where it starts closed and opens over the graph at the
    sidebar's default width."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_plan_drawn(page)
    seen = {}
    # the main area's docs, the bar open beside the page, the toggle at the page's top left
    page.click(".reef-app-bar [data-pane=docs]")
    page.wait_for_selector(PANE_DOCS["main"] + " .reef-app-book-main h1", timeout=10000)
    page.wait_for_selector(PANE_DOCS["main"] + " .reef-app-book-bar a", timeout=10000)
    seen["main open"] = book_bar(page, "main")
    toggle = page.locator(PANE_DOCS["main"] + " .reef-app-book-toggle").bounding_box()
    seen["toggle"] = [round(toggle["x"]), round(toggle["y"])]
    page.screenshot(path=str(SHOTS / "reef-app-c179-main-open.png"))
    # the toggle slides it away, the page taking its width
    page.click(PANE_DOCS["main"] + " .reef-app-book-toggle")
    wait_slid(page)
    seen["main closed"] = book_bar(page, "main")
    page.screenshot(path=str(SHOTS / "reef-app-c179-main-closed.png"))
    # and back, part way across while it slides
    page.click(PANE_DOCS["main"] + " .reef-app-book-toggle")
    page.wait_for_timeout(120)
    seen["main sliding"] = book_bar(page, "main")
    wait_slid(page)
    seen["main again"] = book_bar(page, "main")
    # the docs moved to the sidebar (C181), the graph back beside them, the bar closed, then opened by its own toggle
    # over the graph
    to_side(page)
    page.wait_for_selector(PANE_DOCS["side"] + " .reef-app-book-main h1", timeout=10000)
    page.wait_for_selector(PANE_DOCS["side"] + " .reef-app-book-bar a", state="attached", timeout=10000)
    page.click(".reef-app-bar [data-pane=graph]")
    wait_plan_drawn(page)
    seen["side closed"] = book_bar(page, "side")
    page.click(PANE_DOCS["side"] + " .reef-app-book-toggle")
    wait_slid(page)
    seen["side open"] = book_bar(page, "side")
    page.screenshot(path=str(SHOTS / "reef-app-c179-side-out.png"))
    page.emulate_media(color_scheme="dark")
    page.screenshot(path=str(SHOTS / "reef-app-c179-side-out-dark.png"))
    page.emulate_media(color_scheme="light")
    # a chapter picked from it opens in the sidebar, the bar staying open
    page.locator(PANE_DOCS["side"] + " .reef-app-book-bar a", has_text="Views").first.click()
    wait_pane_heading(page, "side", "Views")
    seen["side picked"] = book_bar(page, "side")
    # and its toggle slides it back behind the sidebar
    page.click(PANE_DOCS["side"] + " .reef-app-book-toggle")
    wait_slid(page)
    seen["side shut"] = book_bar(page, "side")
    # the plan left with no docs in the sidebar
    close_side(page)
    open_, closed, sliding, again = (seen["main open"], seen["main closed"], seen["main sliding"],
                                     seen["main again"])
    main_ok = (open_["expanded"] == "true" and open_["shown"] is True and open_["bar"][0] == open_["pane"][0]
               and open_["bar"][2] >= 290 and open_["page"][0] >= open_["bar"][0] + open_["bar"][2] - 2
               and closed["expanded"] == "false" and closed["shown"] is False
               and closed["page"][0] == closed["pane"][0] and closed["page"][2] == closed["pane"][2]
               and 0 <= seen["toggle"][0] - open_["page"][0] <= 16 and 0 <= seen["toggle"][1] - open_["pane"][1] <= 10
               and again == open_)
    slid = (sliding["page"] is not None
            and closed["page"][0] + 5 < sliding["page"][0] < open_["page"][0] - 5)
    side_closed, side_open = seen["side closed"], seen["side open"]
    side_ok = (side_closed["expanded"] == "false" and side_closed["shown"] is False
               and side_open["expanded"] == "true" and bar_out(side_open)
               and side_open["bar"][0] >= side_open["stage"][0]
               and seen["side picked"]["expanded"] == "true" and bar_out(seen["side picked"])
               and seen["side shut"]["expanded"] == "false" and seen["side shut"]["shown"] is False)
    check("C179 the main area's toggle slides its chapter bar away and back, the page taking its width",
          main_ok and slid, {k: v for k, v in seen.items() if k.startswith("main") or k == "toggle"})
    check("C179 the sidebar's toggle slides its chapter bar out over the graph and back, open as chapters are picked",
          side_ok, {k: v for k, v in seen.items() if k.startswith("side")})


def c179_the_bar_moves_with_the_sidebar(page):
    """C179: the sidebar's chapter bar opens within the sidebar while the bar is at most half its width, and to its
    left over the graph past that, moving between the two as the sidebar is resized, kept inside the stage when docked
    and inside the window when floating."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    page.evaluate("(key) => localStorage.removeItem(key)", FLOAT_KEY)
    page.reload()
    wait_plan_drawn(page)
    seen = {}
    # the sidebar's docs, the bar opened over the graph at the default width
    docs_to_side(page)
    page.wait_for_selector(PANE_DOCS["side"] + " .reef-app-book-main h1", timeout=10000)
    page.click(PANE_DOCS["side"] + " .reef-app-book-toggle")
    wait_slid(page)
    seen["out"] = book_bar(page, "side")
    # the sidebar's edge dragged out past twice the bar's width brings the bar inside it
    drag_by(page, PLAN_GRIP, -240, 0)
    page.wait_for_timeout(200)
    seen["wide"] = book_bar(page, "side")
    page.screenshot(path=str(SHOTS / "reef-app-c179-side-inside.png"))
    # and dragged back in, the bar goes out over the graph again
    drag_by(page, PLAN_GRIP, 300, 0)
    page.wait_for_timeout(200)
    seen["narrow"] = book_bar(page, "side")
    # a stage with no room for it to the sidebar's left keeps it inside the stage, over the sidebar's own edge
    page.set_viewport_size({"width": 800, "height": 900})
    page.wait_for_timeout(300)
    drag_by(page, PLAN_GRIP, to=(240, 450))
    page.wait_for_timeout(300)
    seen["cramped"] = book_bar(page, "side")
    page.screenshot(path=str(SHOTS / "reef-app-c179-side-cramped.png"))
    # where it covers the sidebar's edge, the toggle stays above it, so it still closes
    page.click(PANE_DOCS["side"] + " .reef-app-book-toggle")
    wait_slid(page)
    seen["cramped shut"] = book_bar(page, "side")
    page.click(PANE_DOCS["side"] + " .reef-app-book-toggle")
    page.set_viewport_size({"width": 1400, "height": 900})
    page.evaluate("() => localStorage.removeItem('reef:side-w:page')")
    page.reload()
    wait_plan_drawn(page)
    page.wait_for_selector(PANE_DOCS["side"] + " .reef-app-book-main h1", timeout=10000)
    page.wait_for_timeout(300)
    # floated where it was docked, its bar opens to its left still
    page.click(PANE_DOCS["side"] + " [data-act=detach]")
    page.wait_for_selector(FLOAT, timeout=5000)
    page.wait_for_timeout(200)
    seen["floating"] = book_bar(page, "side")
    # and moved to the window's left edge, the bar stops at the window's edge, over the panel's own
    drag_by(page, FLOAT_HEAD, to=(1, 450))
    page.wait_for_timeout(200)
    seen["floating left"] = book_bar(page, "side")
    page.screenshot(path=str(SHOTS / "reef-app-c179-float-left.png"))
    # its toggle still closes it there
    page.click(PANE_DOCS["side"] + " .reef-app-book-toggle")
    wait_slid(page)
    seen["floating shut"] = book_bar(page, "side")
    # docked again and the docs out of the sidebar, as the checks after expect
    page.click(PANE_DOCS["side"] + " [data-act=dock]")
    close_side(page)
    out, wide, narrow, cramped = seen["out"], seen["wide"], seen["narrow"], seen["cramped"]
    floating, left = seen["floating"], seen["floating left"]
    moves = (bar_out(out) and out["pane"][2] < 600 and wide["pane"][2] >= 600 and bar_inside(wide)
             and narrow["pane"][2] < 600 and bar_out(narrow))
    kept_in = (cramped["shown"] is True and cramped["pane"][2] < 600 and cramped["bar"] is not None
               and abs(cramped["bar"][0] - cramped["stage"][0]) <= 2 and cramped["bar"][2] >= 290
               and cramped["bar"][0] + cramped["bar"][2] > cramped["pane"][0])
    floats = (floating["float"] is not None and bar_out(floating) and left["float"] is not None
              and left["float"][0] == 0 and left["shown"] is True and left["bar"] is not None
              and 0 <= left["bar"][0] <= 2 and left["bar"][2] >= 290)
    check("C179 the sidebar's chapter bar opens within it past twice its width, and over the graph short of that, "
          "as the sidebar is resized", moves, {"out": out, "wide": wide, "narrow": narrow})
    shut = (seen["cramped shut"]["expanded"] == "false" and seen["cramped shut"]["shown"] is False
            and seen["floating shut"]["expanded"] == "false" and seen["floating shut"]["shown"] is False)
    check("C179 the sidebar's chapter bar stays inside the stage docked and inside the window floating, its toggle "
          "above it", kept_in and floats and shut,
          {"cramped": cramped, "floating": floating, "floating left": left,
           "shut": [seen["cramped shut"], seen["floating shut"]]})


def c179_the_bars_are_kept_across_reloads(page):
    """C179: each pane's chapter bar, open or closed, is kept across reloads, per plan, and the docs' own page's bar is
    the main area's. Since C181 the docs show in one pane at a time, so each pane's bar is set in turn."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_plan_drawn(page)
    # the main area's bar closed
    page.click(".reef-app-bar [data-pane=docs]")
    page.wait_for_selector(PANE_DOCS["main"] + " .reef-app-book-main h1", timeout=10000)
    page.click(PANE_DOCS["main"] + " .reef-app-book-toggle")
    wait_slid(page)
    left = {"main": book_bar(page, "main")}
    # and the sidebar's opened, the docs moved there beside the graph
    to_side(page)
    page.wait_for_selector(PANE_DOCS["side"] + " .reef-app-book-main h1", timeout=10000)
    page.click(".reef-app-bar [data-pane=graph]")
    wait_plan_drawn(page)
    page.click(PANE_DOCS["side"] + " .reef-app-book-toggle")
    wait_slid(page)
    left["side"] = book_bar(page, "side")
    # a reload shows the sidebar's as it was left, with no slide
    page.reload()
    page.wait_for_selector(PANE_DOCS["side"] + " .reef-app-book-main h1", timeout=10000)
    page.wait_for_timeout(300)
    reloaded = {"side": book_bar(page, "side")}
    # and the docs picked back into the main area show its bar as it was left
    page.click(".reef-app-bar [data-pane=docs]")
    page.wait_for_selector(PANE_DOCS["main"] + " .reef-app-book-main h1", timeout=10000)
    page.wait_for_timeout(300)
    reloaded["main"] = book_bar(page, "main")
    # the docs' own page has the main area's bar
    page.goto(URL + "/plans/check/book/docs")
    wait_docs_heading(page, "The book")
    page.wait_for_timeout(300)
    own = page.evaluate("""() => [document.querySelector('.reef-app-book-toggle')?.getAttribute('aria-expanded'),
        getComputedStyle(document.querySelector('.reef-app-book-bar')).visibility]""")
    # another plan of the project has the bars as a plan's page first opens them
    page.goto(URL + "/plans/check/first")
    wait_plan_drawn(page)
    page.click(".reef-app-bar [data-pane=docs]")
    page.wait_for_selector(PANE_DOCS["main"] + " .reef-app-book-toggle", timeout=10000)
    other = {"main": book_bar(page, "main")}
    to_side(page)
    page.wait_for_selector(PANE_DOCS["side"] + " .reef-app-book-toggle", timeout=10000)
    other["side"] = book_bar(page, "side")
    close_side(page)
    page.click(".reef-app-bar [data-pane=graph]")
    # the book's bars set back as they first open, and its panes on the graph with nothing in the sidebar
    page.goto(URL + "/plans/check/book")
    page.wait_for_selector(PANE_DOCS["main"] + " .reef-app-book-toggle", timeout=10000)
    page.wait_for_timeout(300)
    page.click(PANE_DOCS["main"] + " .reef-app-book-toggle")
    to_side(page)
    page.wait_for_selector(PANE_DOCS["side"] + " .reef-app-book-toggle", timeout=10000)
    page.click(PANE_DOCS["side"] + " .reef-app-book-toggle")
    close_side(page)
    page.click(".reef-app-bar [data-pane=graph]")
    page.wait_for_timeout(200)
    ok_left = (left["main"]["expanded"] == "false" and left["main"]["shown"] is False
               and left["side"]["expanded"] == "true" and left["side"]["shown"] is True)
    ok_reloaded = (reloaded["main"]["expanded"] == "false" and reloaded["main"]["shown"] is False
                   and reloaded["side"]["expanded"] == "true" and bar_out(reloaded["side"]))
    ok_other = (other["main"]["expanded"] == "true" and other["main"]["shown"] is True
                and other["side"]["expanded"] == "false" and other["side"]["shown"] is False)
    check("C179 each pane's chapter bar is kept across a reload, the docs' own page's with the main area's",
          ok_left and ok_reloaded and own == ["false", "hidden"], {"left": left, "reloaded": reloaded, "own": own})
    check("C179 the chapter bars are kept per plan", ok_other, other)


def side_graph(page):
    """The plan page's diagram in the sidebar (C181): its camera and its scale, its boxes, the node selected on it, the
    node whose tabs show below it, and as [x, y, w, h] the diagram and those tabs."""
    seen = page.evaluate("""([svg]) => {
        const one = (s) => document.querySelector(s);
        const box = (el) => {
            if (!el) return null;
            const r = el.getBoundingClientRect();
            return [Math.round(r.x), Math.round(r.y), Math.round(r.width), Math.round(r.height)];
        };
        return {
            camera: one(svg + ' > .reef-viewport')?.getAttribute('transform') ?? null,
            boxes: [...document.querySelectorAll(svg + ' .reef-node, ' + svg + ' .reef-group')]
                .map(e => [e.getAttribute('class').split(' ').sort().join(' '), e.textContent]).sort(),
            selected: one(svg + ' .reef-node.sel')?.textContent.trim() ?? null,
            node: one('.reef-app-side-graph > .reef-side .reef-id')?.textContent ?? null,
            board: box(one(svg)),
            tabs: box(one('.reef-app-side-graph > .reef-side')),
        };
    }""", [SIDE_SVG])
    seen["scale"] = camera_scale(seen["camera"])
    return seen


def camera_scale(camera):
    """The scale of a diagram's camera, from its viewport's transform, or None for none."""
    found = re.search(r"scale\(([0-9.]+)\)", camera or "")
    return float(found.group(1)) if found else None


def c181_the_bar_has_no_docs_in_sidebar(page):
    """C181: the plan bar's switch holds Graph, Docs, Timeline and, since C194, Code, with no Docs in sidebar
    button."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_plan_drawn(page)
    seen = panes_state(page)
    labels = page.eval_on_selector_all(".reef-app-bar button", "bs => bs.map(b => b.textContent.trim())")
    check("C181 the plan bar has no Docs in sidebar button, its switch Graph, Docs, Timeline and Code (C194) alone",
          seen["buttons"] == ["graph", "docs", "timeline", "code"] and "Docs in sidebar" not in labels
          and not page.query_selector(".reef-app-bar [data-pane=side-docs]"),
          {"seen": seen, "labels": labels})


def c181_the_corner_button_moves_each_view(page):
    """C181: the main area's corner button moves the graph, the docs, the timeline or, since C194, the code to the
    sidebar, the main area then showing the next of them, wrapping round, the docs taking their chapter; and picking in
    the bar the view the sidebar holds swaps the two."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_plan_drawn(page)
    seen = {"start": panes_state(page)}
    # the views chapter in the main area's docs, for the docs to take with them, then the graph back
    page.click(".reef-app-bar [data-pane=docs]")
    page.wait_for_selector(PANE_DOCS["main"] + " .reef-app-book-bar a", timeout=10000)
    page.locator(PANE_DOCS["main"] + " .reef-app-book-bar a", has_text="Views").first.click()
    wait_pane_heading(page, "main", "Views")
    page.click(".reef-app-bar [data-pane=graph]")
    wait_plan_drawn(page)
    # the graph to the sidebar shows the docs
    to_side(page)
    wait_panes(page, "docs", "graph")
    page.wait_for_selector(SIDE_SVG + " .reef-node", timeout=10000)
    wait_pane_heading(page, "main", "Views")
    page.wait_for_timeout(300)
    seen["graph moved"] = panes_state(page)
    page.screenshot(path=str(SHOTS / "reef-app-c181-graph-side.png"))
    page.emulate_media(color_scheme="dark")
    page.screenshot(path=str(SHOTS / "reef-app-c181-graph-side-dark.png"))
    page.emulate_media(color_scheme="light")
    # the docs to the sidebar show the timeline, the docs at the chapter they had
    to_side(page)
    wait_panes(page, "timeline", "docs")
    wait_pane_heading(page, "side", "Views")
    page.wait_for_selector(".reef-app-activity-main .reef-app-write", timeout=10000)
    seen["docs moved"] = panes_state(page)
    seen["docs moved"]["chapter"] = pane_heading(page, "side")
    page.screenshot(path=str(SHOTS / "reef-app-c181-docs-side.png"))
    # the timeline to the sidebar shows the code (C194)
    to_side(page)
    wait_panes(page, "code", "timeline")
    page.wait_for_selector(".reef-app-side-timeline .reef-app-write", timeout=10000)
    seen["timeline moved"] = panes_state(page)
    page.screenshot(path=str(SHOTS / "reef-app-c181-timeline-side.png"))
    page.emulate_media(color_scheme="dark")
    page.screenshot(path=str(SHOTS / "reef-app-c181-timeline-side-dark.png"))
    page.emulate_media(color_scheme="light")
    # and the code to the sidebar shows the graph, wrapping round
    to_side(page)
    wait_panes(page, "graph", "code")
    wait_plan_drawn(page)
    page.wait_for_timeout(300)
    seen["code moved"] = panes_state(page)
    # the graph back in the main area has what was in the middle of the sidebar in the middle of the part the
    # sidebar leaves free
    seen["code moved"]["middle"] = page.evaluate("""([svg]) => {
        const group = document.querySelector(svg + ' .reef-group, ' + svg + ' .reef-node')?.getBoundingClientRect();
        const stage = document.querySelector(svg).getBoundingClientRect();
        const side = document.querySelector('.reef-app-side-code')?.getBoundingClientRect();
        return group && side ? [Math.round(group.x + group.width / 2), Math.round((stage.x + side.x) / 2)] : null;
    }""", [PLAN_SVG])
    page.screenshot(path=str(SHOTS / "reef-app-c181-code-side.png"))
    # the code picked in the bar swaps with the graph, and the graph picked swaps them back
    page.click(".reef-app-bar [data-pane=code]")
    wait_panes(page, "code", "graph")
    seen["swapped"] = panes_state(page)
    page.click(".reef-app-bar [data-pane=graph]")
    wait_panes(page, "graph", "code")
    seen["back"] = panes_state(page)
    # the docs, picked while the sidebar holds the code, leave it be
    page.click(".reef-app-bar [data-pane=docs]")
    wait_panes(page, "docs", "code")
    seen["beside"] = panes_state(page)
    # the sidebar closed and the graph back, for the checks after
    close_side(page)
    page.click(".reef-app-bar [data-pane=graph]")
    wait_panes(page, "graph", None)
    seen["closed"] = panes_state(page)
    start, graph, docs = seen["start"], seen["graph moved"], seen["docs moved"]
    timeline, code = seen["timeline moved"], seen["code moved"]
    check("C181 the corner button moves the graph to the sidebar, and the main area shows the docs",
          start["main"] == "graph" and start["side"] is None and start["corner"] == "graph"
          and graph["main"] == "docs" and graph["side"] == "graph" and graph["pressed"] == ["docs"]
          and graph["held"] == ["graph"] and graph["corner"] == "docs",
          {"start": start, "graph moved": graph})
    check("C181 the corner button moves the docs to the sidebar at their chapter, and the main area shows the timeline",
          docs["main"] == "timeline" and docs["side"] == "docs" and docs["chapter"] == "Views"
          and docs["pressed"] == ["timeline"] and docs["held"] == ["docs"] and docs["corner"] == "timeline",
          docs)
    check("C181 the corner button moves the timeline to the sidebar, and the main area shows the code (C194)",
          timeline["main"] == "code" and timeline["side"] == "timeline" and timeline["pressed"] == ["code"]
          and timeline["held"] == ["timeline"] and timeline["corner"] == "code",
          timeline)
    check("C181 the corner button moves the code to the sidebar, and the main area shows the graph, wrapping round "
          "(C194)",
          code["main"] == "graph" and code["side"] == "code" and code["pressed"] == ["graph"]
          and code["held"] == ["code"] and code["corner"] == "graph"
          and code["middle"] is not None and abs(code["middle"][0] - code["middle"][1]) <= 40,
          code)
    check("C181 picking in the bar the view the sidebar holds swaps the two, and another view leaves the sidebar be",
          seen["swapped"]["main"] == "code" and seen["swapped"]["side"] == "graph"
          and seen["swapped"]["held"] == ["graph"] and seen["back"]["main"] == "graph"
          and seen["back"]["side"] == "code" and seen["beside"]["main"] == "docs"
          and seen["beside"]["side"] == "code" and seen["closed"]["side"] is None,
          {k: seen[k] for k in ["swapped", "back", "beside", "closed"]})


def c181_the_graph_in_the_sidebar_pans_zooms_and_selects(page):
    """C181: the graph in the sidebar keeps the camera's scale and the open groups it had, pans, zooms and selects as it
    does in the main area, shows the node selected's tabs below it, and goes back to the main area as it was."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_plan_drawn(page)
    # every group open on the main area's graph
    page.click(PLAN_VIEW + " button[data-act=expand]")
    page.wait_for_timeout(300)
    before = plan_state(page)
    # the graph moved to the sidebar, its groups as they were
    to_side(page)
    wait_panes(page, "docs", "graph")
    page.wait_for_selector(SIDE_SVG + " .reef-node", timeout=10000)
    page.wait_for_timeout(300)
    seen = {"moved": side_graph(page)}
    # the wheel over it zooms, about the pointer
    board = page.locator(SIDE_SVG).bounding_box()
    middle = (board["x"] + board["width"] / 2, board["y"] + board["height"] / 2)
    page.mouse.move(*middle)
    page.mouse.wheel(0, -200)
    page.wait_for_timeout(300)
    seen["wheeled"] = side_graph(page)
    # a drag on its background pans
    page.mouse.move(board["x"] + 12, board["y"] + board["height"] - 12)
    page.mouse.down()
    page.mouse.move(board["x"] + 72, board["y"] + board["height"] - 52, steps=6)
    page.mouse.up()
    page.wait_for_timeout(300)
    seen["dragged"] = side_graph(page)
    # its head's Fit fits it, and + zooms in
    page.click(".reef-app-side-graph [data-act=side-fit]")
    page.wait_for_timeout(300)
    seen["fitted"] = side_graph(page)
    page.click(".reef-app-side-graph [data-act=side-in]")
    page.wait_for_timeout(300)
    seen["zoomed in"] = side_graph(page)
    page.click(".reef-app-side-graph [data-act=side-fit]")
    page.wait_for_timeout(300)
    # a box clicked selects it, its tabs below the graph
    page.locator(SIDE_SVG + " .reef-node", has_text="BK1 The first of the book").click()
    try:
        page.wait_for_function(
            "() => document.querySelector('.reef-app-side-graph > .reef-side .reef-id')?.textContent === 'BK1'",
            timeout=5000)
    except Exception:
        pass
    page.wait_for_timeout(300)
    seen["picked"] = side_graph(page)
    page.screenshot(path=str(SHOTS / "reef-app-c181-graph-split.png"))
    page.emulate_media(color_scheme="dark")
    page.screenshot(path=str(SHOTS / "reef-app-c181-graph-split-dark.png"))
    page.emulate_media(color_scheme="light")
    # Escape closes the node's tabs, the graph staying, and again the sidebar
    page.keyboard.press("Escape")
    page.wait_for_timeout(300)
    seen["escaped"] = {**side_graph(page), **panes_state(page)}
    # another box picked, its tabs' × closes them alone
    page.locator(SIDE_SVG + " .reef-node", has_text="BK2 The second of the book").click()
    page.wait_for_selector(".reef-app-side-graph > .reef-side .reef-id", timeout=5000)
    page.click(".reef-app-side-graph > .reef-side .reef-close")
    page.wait_for_timeout(300)
    seen["unpicked"] = {**side_graph(page), **panes_state(page)}
    # the scale it was left at, then the graph picked back into the main area, the docs going to the sidebar
    page.click(".reef-app-side-graph [data-act=side-in]")
    page.wait_for_timeout(300)
    left = side_graph(page)
    page.click(".reef-app-bar [data-pane=graph]")
    wait_panes(page, "graph", "docs")
    wait_plan_drawn(page)
    page.wait_for_timeout(300)
    back = plan_state(page)
    # and the sidebar closed by Escape, with no node selected, for the checks after
    page.locator(PLAN_SVG).click(position={"x": 8, "y": 8})
    page.keyboard.press("Escape")
    wait_panes(page, "graph", None)
    closed = panes_state(page)
    moved = seen["moved"]
    check("C181 the graph moved to the sidebar keeps its open groups and its camera's scale",
          moved["boxes"] == before["boxes"] and moved["scale"] == camera_scale(before["camera"])
          and moved["board"] is not None and moved["tabs"] is None,
          {"before": (before["camera"], len(before["boxes"])), "moved": moved})
    check("C181 the graph in the sidebar zooms by the wheel and its buttons, and pans by a drag",
          (seen["wheeled"]["scale"] or 0) > (moved["scale"] or 0)
          and seen["dragged"]["camera"] != seen["wheeled"]["camera"] and seen["dragged"]["scale"] == seen["wheeled"]["scale"]
          and seen["fitted"]["camera"] != seen["dragged"]["camera"]
          and (seen["zoomed in"]["scale"] or 0) > (seen["fitted"]["scale"] or 0),
          {k: seen[k]["camera"] for k in ["moved", "wheeled", "dragged", "fitted", "zoomed in"]})
    picked, escaped, unpicked = seen["picked"], seen["escaped"], seen["unpicked"]
    split = (picked["board"] is not None and picked["tabs"] is not None
             and picked["board"][1] + picked["board"][3] <= picked["tabs"][1] + 2)
    check("C181 a box picked on the graph in the sidebar selects it, its tabs below the graph",
          picked["node"] == "BK1" and "BK1" in (picked["selected"] or "") and split,
          picked)
    check("C181 Escape or the node's × closes its tabs, the graph staying in the sidebar",
          escaped["node"] is None and escaped["selected"] is None and escaped["side"] == "graph"
          and escaped["tabs"] is None and unpicked["node"] is None and unpicked["side"] == "graph",
          {"escaped": escaped, "unpicked": unpicked})
    check("C181 the graph picked back into the main area has its open groups and scale, and Escape closes the sidebar",
          back["boxes"] == before["boxes"] and camera_scale(back["camera"]) == left["scale"] and back["toolbar"]
          and back["side"] is not None and closed["side"] is None,
          {"left": left["camera"], "back": back["camera"], "closed": closed})


def c181_the_sidebar_is_kept_across_reloads(page):
    """C181: the view the sidebar holds, the graph, the docs, the timeline or, since C194, the code, is kept per plan
    across a reload."""
    book_plan()
    page.goto(URL + "/plans/check/book")
    wait_plan_drawn(page)
    seen = {}
    # the graph in the sidebar, then a reload
    to_side(page)
    wait_panes(page, "docs", "graph")
    page.reload()
    wait_panes(page, "docs", "graph")
    page.wait_for_selector(SIDE_SVG + " .reef-node", timeout=20000)
    seen["graph"] = panes_state(page)
    # the docs in the sidebar
    to_side(page)
    wait_panes(page, "timeline", "docs")
    page.reload()
    wait_panes(page, "timeline", "docs")
    page.wait_for_selector(PANE_DOCS["side"] + " .reef-app-book-main h1", timeout=20000)
    seen["docs"] = panes_state(page)
    # the timeline in the sidebar
    to_side(page)
    wait_panes(page, "code", "timeline")
    page.reload()
    wait_panes(page, "code", "timeline")
    page.wait_for_selector(".reef-app-side-timeline .reef-app-write", timeout=20000)
    seen["timeline"] = panes_state(page)
    # and the code in the sidebar (C194)
    to_side(page)
    wait_panes(page, "graph", "code")
    page.reload()
    wait_panes(page, "graph", "code")
    page.wait_for_selector(".reef-app-side-code .reef-app-code", timeout=20000)
    seen["code"] = panes_state(page)
    # another plan of the project keeps its own, nothing in its sidebar
    go_to_plan(page, "first")
    page.wait_for_selector(PLAN_SVG + " .reef-node", timeout=20000)
    page.wait_for_timeout(500)
    seen["other"] = panes_state(page)
    # and the book switched back to has its code in the sidebar again
    go_to_plan(page, "book")
    wait_panes(page, "graph", "code")
    seen["again"] = panes_state(page)
    # the sidebar closed, for the checks after
    close_side(page)
    wait_panes(page, "graph", None)
    check("C181 the view the sidebar holds is kept across a reload: the graph, the docs, the timeline and the code",
          (seen["graph"]["main"], seen["graph"]["side"]) == ("docs", "graph")
          and (seen["docs"]["main"], seen["docs"]["side"]) == ("timeline", "docs")
          and (seen["timeline"]["main"], seen["timeline"]["side"]) == ("code", "timeline")
          and seen["timeline"]["held"] == ["timeline"]
          and (seen["code"]["main"], seen["code"]["side"]) == ("graph", "code") and seen["code"]["held"] == ["code"],
          {k: seen[k] for k in ["graph", "docs", "timeline", "code"]})
    check("C181 what the sidebar holds is kept per plan",
          (seen["other"]["main"], seen["other"]["side"]) == ("graph", None)
          and (seen["again"]["main"], seen["again"]["side"]) == ("graph", "code"),
          {k: seen[k] for k in ["other", "again"]})


# the C141 checks' plan, made once: two nodes put, one set done, then a page put, each a write of its own
CHANGELOG = {}
# each write the plan's timeline shows, newest first: when, relative and exact, who, its tag, and each node and page
TIMELINE_WRITES = """() => [...document.querySelectorAll('.reef-app-activity-main .reef-app-write')].map(w => {
    const text = (el) => el ? el.textContent.trim() : null;
    const when = w.querySelector('.reef-app-write-when');
    return {
        at: Number(w.dataset.at),
        when: text(when),
        exact: when ? when.title : null,
        who: text(w.querySelector('.reef-app-author')),
        whole: !!w.querySelector('.reef-app-whole-plan'),
        nodes: [...w.querySelectorAll('.reef-app-write-node')].map(n => ({
            id: n.dataset.node,
            opens: n.querySelector('.reef-app-write-id')?.tagName === 'BUTTON',
            version: text(n.querySelector('.reef-app-write-version')),
            title: text(n.querySelector('.reef-app-write-title')),
            done: !!n.querySelector('.reef-badge.s-done'),
            what: text(n.querySelector('.reef-app-write-what')),
        })),
        pages: [...w.querySelectorAll('.reef-app-write-page')].map(p => ({
            path: p.dataset.page,
            what: text(p.querySelector('.reef-app-write-what')),
        })),
    };
})"""


def changelog_plan():
    """The C141 checks' plan, `changelog`, made once: L1 and L2 put, L1 set done, then a page put, from the CLI."""
    if CHANGELOG:
        return
    reef("plan", "new", "changelog")
    put("changelog", node_yaml("L1", "L1 The first change"))
    put("changelog", node_yaml("L2", "L2 The second change"))
    reef("status", "L1", "done", "--plan", "changelog")
    source = WORK / "changelog-log.md"
    source.write_text("# The log\n\nWhat changed, and when.\n")
    reef("page", "put", "notes/log.md", str(source), "--plan", "changelog")
    CHANGELOG["made"] = True


def timeline_writes(page):
    """Each write the plan's timeline shows, newest first."""
    return page.evaluate(TIMELINE_WRITES)


def wait_writes(page, count, timeout=10000):
    """Waits for the plan's timeline to show a number of writes."""
    try:
        page.wait_for_function(
            "(n) => document.querySelectorAll('.reef-app-activity-main .reef-app-write').length === n",
            arg=count, timeout=timeout)
    except Exception:
        pass


def open_timeline(page, plan):
    """Opens a plan of the check's project and shows its timeline, whatever its main area was kept showing."""
    page.goto(URL + f"/plans/check/{plan}")
    # the page live: its graph drawn, or its timeline as the browser kept it
    page.wait_for_selector(f".reef-app-activity-main .reef-app-write, {PLAN_SVG} .reef-node", timeout=20000)
    page.click(".reef-app-bar [data-pane=timeline]")
    page.wait_for_selector(".reef-app-activity-main .reef-app-write", timeout=10000)


def c141_the_timeline_shows_the_plans_writes(page):
    """C141: the plan bar's Timeline switch shows the plan's writes newest first, each with when, who and what it
    changed of each node and page, a node taken to done badged, and is kept across a reload."""
    changelog_plan()
    page.goto(URL + "/plans/check/changelog")
    wait_plan_drawn(page)
    # Timeline shows the plan's four writes in the graph's place
    page.click(".reef-app-bar [data-pane=timeline]")
    wait_writes(page, 4)
    shown = timeline_writes(page)
    pressed = page.get_attribute(".reef-app-bar [data-pane=timeline]", "aria-pressed")
    graph = page.locator(PLAN_SVG).count()
    page.screenshot(path=str(SHOTS / "reef-app-plan-timeline.png"))
    page.emulate_media(color_scheme="dark")
    page.screenshot(path=str(SHOTS / "reef-app-plan-timeline-dark.png"))
    page.emulate_media(color_scheme="light")
    # a reload opens the plan on its timeline again
    page.reload()
    wait_writes(page, 4)
    reloaded = timeline_writes(page)
    pressed_again = page.get_attribute(".reef-app-bar [data-pane=timeline]", "aria-pressed")
    # newest first: the page put, L1 set done, then L2's and L1's additions, each by the check's user
    told = [([(n["id"], n["what"], n["done"]) for n in w["nodes"]], [p["path"] for p in w["pages"]]) for w in shown]
    first = shown[1]["nodes"][0] if len(shown) > 1 and shown[1]["nodes"] else {}
    check("C141 the Timeline switch shows the plan's writes newest first, each with when, who and what it changed",
          len(shown) == 4 and pressed == "true" and graph == 0
          and told[0] == ([], ["notes/log.md"])
          and told[1][0][0][0] == "L1" and told[1][0][0][1].endswith("→ done") and told[1][0][0][2]
          and told[2] == ([("L2", "added", False)], []) and told[3] == ([("L1", "added", False)], [])
          and first.get("title") == "L1 The first change" and first.get("opens") and first.get("version") == "v2"
          and all(w["who"] == ADMIN and not w["whole"] for w in shown)
          and all(w["when"] == "just now" or w["when"].endswith(" ago") for w in shown)
          and all((w["exact"] or "").endswith(" UTC") for w in shown)
          and all(a["at"] >= b["at"] for a, b in zip(shown, shown[1:])),
          {"pressed": pressed, "graph": graph, "told": told, "first": first,
           "when": [(w["when"], w["exact"], w["who"]) for w in shown]})
    check("C141 the timeline is kept across a reload",
          pressed_again == "true" and [w["at"] for w in reloaded] == [w["at"] for w in shown],
          {"pressed": pressed_again, "ats": [w["at"] for w in reloaded]})


def c141_a_write_from_the_terminal_shows_live(page):
    """C141: a node changed from the terminal shows at the top of an open timeline, with no reload."""
    changelog_plan()
    open_timeline(page, "changelog")
    before = timeline_writes(page)
    page.evaluate("() => { window.__kept = 'same page'; }")
    # L2 set in progress from the CLI lands on top, the writes before it still shown beneath
    reef("status", "L2", "in-progress", "--plan", "changelog")
    wait_writes(page, len(before) + 1)
    after = timeline_writes(page)
    top = after[0]["nodes"][0] if after and after[0]["nodes"] else {}
    page.screenshot(path=str(SHOTS / "reef-app-plan-timeline-live.png"))
    check("C141 a node changed from the terminal shows at the top of the open timeline without a reload",
          len(after) == len(before) + 1 and top.get("id") == "L2" and "→ in-progress" in (top.get("what") or "")
          and after[0]["who"] == ADMIN and [w["at"] for w in after[1:]] == [w["at"] for w in before]
          and page.evaluate("() => window.__kept") == "same page",
          {"before": len(before), "after": len(after), "top": top})


def c141_a_node_id_selects_it_on_the_graph(page):
    """C141: a node's id on the timeline selects it on the graph with its sidebar open, the timeline staying, and a
    page's path opens it in the sidebar's docs beside the timeline."""
    changelog_plan()
    open_timeline(page, "changelog")
    count = len(timeline_writes(page))
    # L1's id, on the write that set it done, opens its tabs in the sidebar beside the timeline
    page.locator(".reef-app-activity-main .reef-app-write-node[data-node=L1] button.reef-app-write-id").first.click()
    try:
        page.wait_for_function("() => document.querySelector('.reef-side .reef-id')?.textContent === 'L1'",
                               timeout=5000)
    except Exception:
        pass
    beside = {"node": page.evaluate("() => document.querySelector('.reef-side .reef-id')?.textContent ?? null"),
              "writes": len(timeline_writes(page)),
              "pressed": page.get_attribute(".reef-app-bar [data-pane=timeline]", "aria-pressed")}
    page.screenshot(path=str(SHOTS / "reef-app-plan-timeline-node.png"))
    # and the graph, brought back, shows it selected
    page.click(".reef-app-bar [data-pane=graph]")
    wait_plan_drawn(page)
    page.wait_for_timeout(300)
    graphed = plan_state(page)
    # back on the timeline, a page's path opens it in the sidebar's docs, the timeline staying
    page.click(".reef-app-bar [data-pane=timeline]")
    page.wait_for_selector(".reef-app-activity-main .reef-app-write", timeout=10000)
    page.locator(".reef-app-activity-main .reef-app-write-page[data-page='notes/log.md'] button.reef-app-write-path"
                 ).first.click()
    wait_pane_heading(page, "side", "The log")
    docs = {"side": pane_heading(page, "side"), "writes": len(timeline_writes(page))}
    # the sidebar closed, for the checks after
    page.click(".reef-side .reef-close")
    check("C141 a node's id on the timeline opens its sidebar, the timeline staying",
          beside["node"] == "L1" and beside["writes"] == count and beside["pressed"] == "true", beside)
    check("C141 the node a timeline's id opened is selected on the graph",
          graphed["node"] == "L1" and "L1" in (graphed["selected"] or ""),
          {"node": graphed["node"], "selected": graphed["selected"]})
    check("C141 a page's path on the timeline opens it in the sidebar's docs beside it",
          docs["side"] == "The log" and docs["writes"] == count, docs)


def c141_older_changes_page_back(page):
    """C141: the timeline shows the plan's newest 200 writes, and Older changes the 200 before them, with no gap or
    repeat, a new write still landing on top."""
    reef("plan", "new", "longlog")
    put("longlog", node_yaml("W1", "W1 Written often"))
    nodes = "/api/v1/projects/check/plans/longlog/nodes"
    _, node = api("GET", f"{nodes}/W1")

    def edit(n, read):
        """Puts W1 with another body over the version read, through the JSON API."""
        body = {"node": {"spec": node["spec"], "body": f"# W1\n\nEdit {n}.\n", "order": node["order"]},
                "read": read}
        status, answer = api("POST", nodes, {"puts": [body]})
        if status != 200:
            raise RuntimeError(f"edit {n} of W1: {status} {answer}")

    def versions():
        """The version each write the timeline shows left W1 at, newest first."""
        return [w["nodes"][0]["version"] if w["nodes"] else None for w in timeline_writes(page)]

    # 204 edits of its body, so its plan holds 205 writes
    for n in range(204):
        edit(n, node["version"] + n)
    open_timeline(page, "longlog")
    page.wait_for_selector(".reef-app-activity-older", timeout=10000)
    page.evaluate("() => { window.__kept = 'same page'; }")
    first = versions()
    # the older five, on asking, W1's addition last and no more to ask for
    page.click(".reef-app-activity-older")
    wait_writes(page, 205)
    older = versions()
    more = page.locator(".reef-app-activity-older").count()
    oldest = timeline_writes(page)[-1]["nodes"][0]["what"]
    # a new edit lands on top, above the older ones still shown
    edit(204, node["version"] + 204)
    wait_writes(page, 206)
    after = versions()
    page.screenshot(path=str(SHOTS / "reef-app-plan-timeline-older.png"))
    expected = [f"v{v}" for v in range(node["version"] + 204, node["version"] - 1, -1)]
    check("C141 Older changes reads the 200 writes before, with no gap or repeat",
          len(first) == 200 and older[:200] == first and older == expected and more == 0 and oldest == "added"
          and after[0] == f"v{node['version'] + 205}" and after[1:] == older
          and page.evaluate("() => window.__kept") == "same page",
          {"first": (len(first), first[:2], first[-2:]), "on asking": (len(older), older[-2:]), "older button": more,
           "oldest": oldest, "after an edit": (len(after), after[:2])})


# the C142 checks' plan, made once
CALENDAR = {}
# the calendar as drawn: what each cell spans, its zone, its cells and the shades its legend shows
CALENDAR_STATE = """() => {
    const cal = document.querySelector('.reef-app-activity-main .reef-app-calendar');
    if (!cal) return null;
    const place = (el, prop) => Number(getComputedStyle(el)[prop].split(' ')[0]);
    return {
        by: cal.dataset.by,
        tz: cal.dataset.tz,
        browser: Intl.DateTimeFormat().resolvedOptions().timeZone,
        total: cal.querySelector('.reef-app-calendar-total')?.textContent.trim() ?? null,
        months: [...cal.querySelectorAll('.reef-app-calendar-col')].map(l => l.textContent.trim()),
        rows: [...cal.querySelectorAll('.reef-app-calendar-row')].map(l => l.textContent.trim()),
        cells: [...cal.querySelectorAll('.reef-app-cell')].map(c => ({
            day: c.dataset.day,
            hour: c.dataset.hour === undefined ? null : Number(c.dataset.hour),
            count: Number(c.dataset.count),
            step: Number(c.dataset.step),
            col: place(c, 'gridColumnStart'),
            row: place(c, 'gridRowStart'),
            title: c.title,
            pressed: c.getAttribute('aria-pressed') === 'true',
            colour: getComputedStyle(c).backgroundColor,
        })),
        shades: [...cal.querySelectorAll('.reef-app-cell-key')].map(k => getComputedStyle(k).backgroundColor),
        pressed: document.querySelector('.reef-app-calendar-by [aria-pressed=true]')?.dataset.by ?? null,
    };
}"""
# the browser's own day, and hour, of a time in milliseconds
LOCAL_DAY = """(at) => {
    const d = new Date(at);
    const pad = (n) => String(n).padStart(2, '0');
    return {day: `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`, hour: d.getHours()};
}"""


def calendar_plan():
    """The C142 checks' plan, `calendar`, made once: K1 and K2 put, K1 set done, then a page put, from the CLI, so
    today counts three node changes over four writes."""
    if CALENDAR:
        return
    reef("plan", "new", "calendar")
    put("calendar", node_yaml("K1", "K1 Count the days"))
    put("calendar", node_yaml("K2", "K2 Count the hours"))
    reef("status", "K1", "done", "--plan", "calendar")
    source = WORK / "calendar-notes.md"
    source.write_text("# Notes\n\nA page counts no node.\n")
    reef("page", "put", "notes/calendar.md", str(source), "--plan", "calendar")
    CALENDAR["made"] = True


def calendar_state(page):
    """The calendar as the plan's timeline draws it, or None while it isn't drawn."""
    return page.evaluate(CALENDAR_STATE)


def show_calendar_by(page, by):
    """Switches the open timeline's calendar to a cell a day or an hour, and waits for it to draw so."""
    page.click(f".reef-app-calendar-by [data-by={by}]")
    page.wait_for_selector(f".reef-app-activity-main .reef-app-calendar[data-by={by}] .reef-app-cell", timeout=10000)


def wait_heading(page, text, timeout=10000):
    """Waits for the timeline's heading over its writes to read a text."""
    try:
        page.wait_for_function(
            "(t) => document.querySelector('.reef-app-changes-title')?.textContent.trim() === t",
            arg=text, timeout=timeout)
    except Exception:
        pass


def changes_heading(page):
    """What the timeline's heading over its writes reads."""
    return page.evaluate("() => document.querySelector('.reef-app-changes-title')?.textContent.trim() ?? null")


def c142_the_calendar_draws_the_last_year(page):
    """C142: the timeline opens on a calendar of the last 53 weeks, a cell a day, today's shaded by its three node
    changes and saying so on hover, the rest empty, counted in the browser's zone, its shades apart in both
    themes."""
    calendar_plan()
    open_timeline(page, "calendar")
    show_calendar_by(page, "day")
    shown = calendar_state(page)
    today = page.evaluate(LOCAL_DAY, int(time.time() * 1000))["day"]
    cells = shown["cells"]
    last = cells[-1] if cells else {}
    rest = cells[:-1]
    light = shown["shades"]
    page.screenshot(path=str(SHOTS / "reef-app-calendar.png"))
    page.emulate_media(color_scheme="dark")
    page.wait_for_timeout(200)
    dark = calendar_state(page)["shades"]
    page.screenshot(path=str(SHOTS / "reef-app-calendar-dark.png"))
    page.emulate_media(color_scheme="light")
    cols = sorted({c["col"] for c in cells})
    rows = sorted({c["row"] for c in cells})
    # a browser fourteen hours ahead of UTC counts in its own zone, the writes on its own day
    writes = timeline_writes(page)
    ahead = signed(page.context.browser.new_context(viewport={"width": 1400, "height": 900},
                                                    ignore_https_errors=True, timezone_id="Pacific/Kiritimati"))
    far = ahead.new_page()
    open_timeline(far, "calendar")
    show_calendar_by(far, "day")
    kiritimati = calendar_state(far)
    their_days = sorted({far.evaluate(LOCAL_DAY, w["at"])["day"] for w in writes if w["nodes"]})
    their_today = far.evaluate(LOCAL_DAY, int(time.time() * 1000))["day"]
    ahead.close()
    counted_there = sorted({c["day"] for c in kiritimati["cells"] if c["count"]})
    check("C142 a browser in another zone counts in its own, its writes on its own day",
          kiritimati["tz"] == "Pacific/Kiritimati" and counted_there == their_days
          and kiritimati["cells"][-1]["day"] == their_today
          and sum(c["count"] for c in kiritimati["cells"]) == 3,
          {"tz": kiritimati["tz"], "counted": counted_there, "their days": their_days,
           "last": kiritimati["cells"][-1]["day"], "their today": their_today})
    check("C142 the timeline's calendar draws the last year a cell a day, in the browser's zone",
          shown["by"] == "day" and shown["pressed"] == "day" and shown["tz"] == shown["browser"]
          and 365 <= len(cells) <= 371 and len(cols) == 53 and len(rows) == 7
          and cells[0]["row"] == rows[0] and last.get("day") == today
          and len(shown["months"]) >= 11 and shown["rows"] == ["Mon", "Wed", "Fri"],
          {"by": shown["by"], "tz": (shown["tz"], shown["browser"]), "cells": len(cells), "cols": len(cols),
           "rows": len(rows), "last": last.get("day"), "today": today, "months": shown["months"],
           "row labels": shown["rows"]})
    check("C142 today's cell is shaded by its node changes and says them on hover, the rest empty",
          last.get("count") == 3 and last.get("step", 0) >= 1
          and (last.get("title") or "").startswith("3 node changes on ")
          and today[:4] in (last.get("title") or "")
          and all(c["count"] == 0 and c["step"] == 0 for c in rest)
          and all(c["title"].startswith("No node changes on ") for c in rest)
          and shown["total"] == "3 node changes in the last year"
          and last.get("colour") != rest[0]["colour"],
          {"today": {k: last.get(k) for k in ("count", "step", "title", "colour")},
           "rest": sorted({(c["count"], c["step"]) for c in rest}), "total": shown["total"]})
    check("C142 the empty cell and the five shades from blue to bright green differ in both themes",
          len(light) == 6 and len(set(light)) == 6 and len(dark) == 6 and len(set(dark)) == 6 and light != dark,
          {"light": light, "dark": dark})


def c142_the_hours_toggle_is_kept(page):
    """C142: Hours redraws the calendar a cell an hour over the last 28 days, each write's node changes in its
    local hour, and the choice is kept across a reload."""
    calendar_plan()
    open_timeline(page, "calendar")
    show_calendar_by(page, "hour")
    shown = calendar_state(page)
    writes = timeline_writes(page)
    # each write's node changes, counted in the browser's own hour of it
    expected = {}
    for wrote in writes:
        local = page.evaluate(LOCAL_DAY, wrote["at"])
        key = (local["day"], local["hour"])
        expected[key] = expected.get(key, 0) + len(wrote["nodes"])
    expected = {key: n for key, n in expected.items() if n}
    counted = {(c["day"], c["hour"]): c["count"] for c in shown["cells"] if c["count"]}
    cols = {c["col"] for c in shown["cells"]}
    rows = {c["row"] for c in shown["cells"]}
    hover = next((c["title"] for c in shown["cells"] if c["count"]), "")
    page.screenshot(path=str(SHOTS / "reef-app-calendar-hours.png"))
    # a reload opens the timeline on its calendar by hour again
    page.reload()
    page.wait_for_selector(".reef-app-activity-main .reef-app-calendar[data-by=hour] .reef-app-cell", timeout=20000)
    reloaded = calendar_state(page)
    # and the next check starts by day
    show_calendar_by(page, "day")
    check("C142 Hours redraws the calendar a cell an hour over the last 28 days, each write in its hour",
          shown["by"] == "hour" and shown["pressed"] == "hour" and len(shown["cells"]) == 28 * 24
          and len(cols) == 28 and len(rows) == 24 and counted == expected and sum(counted.values()) == 3
          and ":00–" in hover and shown["rows"] == ["00:00", "06:00", "12:00", "18:00"]
          and shown["total"] == "3 node changes in the last 28 days",
          {"by": shown["by"], "cells": len(shown["cells"]), "cols": len(cols), "rows": len(rows),
           "counted": counted, "expected": expected, "hover": hover, "total": shown["total"]})
    check("C142 the calendar's Hours is kept across a reload",
          reloaded is not None and reloaded["by"] == "hour" and reloaded["pressed"] == "hour"
          and len(reloaded["cells"]) == 28 * 24,
          {"by": reloaded and reloaded["by"], "pressed": reloaded and reloaded["pressed"],
           "cells": reloaded and len(reloaded["cells"])})


def c142_pressing_a_cell_filters_the_timeline(page):
    """C142: pressing a cell shows only that day's or hour's writes below, an empty day's none, and pressing it
    again shows them all."""
    calendar_plan()
    open_timeline(page, "calendar")
    show_calendar_by(page, "day")
    wait_writes(page, 4)
    every = timeline_writes(page)
    today = page.evaluate(LOCAL_DAY, int(time.time() * 1000))["day"]
    cells = calendar_state(page)["cells"]
    yesterday = cells[-2]["day"]
    label = cells[-1]["title"].split(" on ", 1)[1]
    # today pressed shows its writes, the page's among them, under a heading naming the day
    page.click(f".reef-app-calendar .reef-app-cell[data-day='{today}']")
    wait_heading(page, f"Changes on {label}")
    on_today = {"heading": changes_heading(page), "writes": len(timeline_writes(page)),
                "pressed": [c["day"] for c in calendar_state(page)["cells"] if c["pressed"]],
                "all": page.locator(".reef-app-activity-all").count()}
    page.screenshot(path=str(SHOTS / "reef-app-calendar-picked.png"))
    # an empty day pressed shows none, saying so
    page.click(f".reef-app-calendar .reef-app-cell[data-day='{yesterday}']")
    page.wait_for_selector(".reef-app-activity-main .reef-app-history-none", timeout=10000)
    empty = {"heading": changes_heading(page), "writes": len(timeline_writes(page)),
             "said": page.evaluate("() => document.querySelector('.reef-app-history-none')?.textContent.trim()")}
    # and pressed again, every write
    page.click(f".reef-app-calendar .reef-app-cell[data-day='{yesterday}']")
    wait_heading(page, "Changes")
    wait_writes(page, len(every))
    again = {"heading": changes_heading(page), "writes": len(timeline_writes(page)),
             "pressed": [c["day"] for c in calendar_state(page)["cells"] if c["pressed"]]}
    # by hour, the newest write's hour shows only the writes in it
    show_calendar_by(page, "hour")
    newest = page.evaluate(LOCAL_DAY, every[0]["at"])
    in_hour = [w for w in every if page.evaluate(LOCAL_DAY, w["at"]) == newest]
    page.click(f".reef-app-calendar .reef-app-cell[data-day='{newest['day']}'][data-hour='{newest['hour']}']")
    wait_heading(page, f"Changes on {label}, {newest['hour']:02}:00–{newest['hour'] + 1:02}:00")
    wait_writes(page, len(in_hour))
    hour = {"heading": changes_heading(page), "ats": [w["at"] for w in timeline_writes(page)]}
    # and All changes lets go of it
    page.click(".reef-app-activity-all")
    wait_heading(page, "Changes")
    wait_writes(page, len(every))
    released = {"heading": changes_heading(page), "writes": len(timeline_writes(page))}
    show_calendar_by(page, "day")
    check("C142 pressing today's cell shows only its writes, under a heading naming the day",
          on_today["heading"] == f"Changes on {label}" and on_today["writes"] == len(every) == 4
          and on_today["pressed"] == [today] and on_today["all"] == 1,
          on_today)
    check("C142 pressing an empty day shows none of the plan's writes, saying so",
          empty["writes"] == 0 and empty["heading"].startswith("Changes on ")
          and (empty["said"] or "").startswith("No change to the plan on "),
          empty)
    check("C142 pressing the picked cell again shows every write",
          again["heading"] == "Changes" and again["writes"] == len(every) and again["pressed"] == [],
          again)
    check("C142 pressing an hour shows only that hour's writes, and All changes every write",
          hour["ats"] == [w["at"] for w in in_hour] and hour["heading"].startswith(f"Changes on {label}, ")
          and released == {"heading": "Changes", "writes": len(every)},
          {"hour": hour, "expected": [w["at"] for w in in_hour], "released": released})


# the C125 checks' plan, made once, the floating panel, its head, and the key the browser keeps it under
FLOATS_MADE = []
FLOAT = ".reef-float"
FLOAT_HEAD = FLOAT + " > .reef-float-head"
FLOAT_KEY = "reef:side-float:page"


def floats_plan():
    """The C125 checks' plan, `floats`, made once: three nodes, each needing the one before."""
    if FLOATS_MADE:
        return
    reef("plan", "new", "floats")
    put("floats", node_yaml("F1", "F1 Float the sidebar"))
    put("floats", node_yaml("F2", "F2 Move it", "needs: [F1]\n"))
    put("floats", node_yaml("F3", "F3 Dock it", "needs: [F2]\n"))
    FLOATS_MADE.append("floats")


def box_of(page, selector):
    """An element's box, [x, y, width, height] in whole pixels, or None with no such element shown."""
    found = page.locator(selector)
    if found.count() == 0:
        return None
    b = found.first.bounding_box()
    return None if b is None else [round(b["x"]), round(b["y"]), round(b["width"]), round(b["height"])]


def close_to(a, b, slack=1):
    """Whether two boxes, or two lists of numbers, match to within a pixel or so."""
    return (a is not None and b is not None and len(a) == len(b)
            and all(abs(x - y) <= slack for x, y in zip(a, b)))


def open_floats(page, place=None, title="F2 Move it"):
    """Opens the floats plan's page with a node's sidebar open, docked, or floating at a place the browser kept."""
    floats_plan()
    page.goto(URL + "/plans/check/floats")
    page.evaluate("([key, place]) => place ? localStorage.setItem(key, JSON.stringify(place))"
                  " : localStorage.removeItem(key)", [FLOAT_KEY, place])
    page.reload()
    wait_plan_drawn(page)
    page.locator(PLAN_SVG + " .reef-node", has_text=title).click()
    page.wait_for_selector(".reef-side .reef-id", timeout=5000)
    page.wait_for_timeout(150)


def drag_by(page, selector, dx=0, dy=0, to=None, hold=None):
    """Drags an element from its middle by a distance, or to a point, and lets go, after calling `hold` while it is
    still held, returning what `hold` returned."""
    b = page.locator(selector).bounding_box()
    x, y = b["x"] + b["width"] / 2, b["y"] + b["height"] / 2
    end = to or (x + dx, y + dy)
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(end[0], end[1], steps=8)
    # what is shown while it is held settles first, as the dock's zone widens
    page.wait_for_timeout(300 if hold else 100)
    held = hold() if hold else None
    page.mouse.up()
    page.wait_for_timeout(150)
    return held


def drawn_middle(page):
    """The middle of the plan's drawing across, in client pixels, once the view is fitted."""
    page.focus(PLAN_VIEW)
    page.keyboard.press("0")
    page.wait_for_timeout(200)
    drawn = page.locator(PLAN_SVG + " > .reef-viewport").bounding_box()
    return drawn["x"] + drawn["width"] / 2


def has_side(page):
    """Whether the plan's view says a docked sidebar takes the stage's right."""
    return page.evaluate("(s) => document.querySelector(s).classList.contains('reef-has-side')", PLAN_VIEW)


def c125_detach_floats_where_it_was(page):
    """C125: Detach floats the sidebar where it was docked, keeping its tabs' state, its docked edge gone, and the
    graph, fitted again, takes the width it freed."""
    open_floats(page)
    seen = {}
    # fitted beside the docked sidebar, the plan centres in the part of the stage it leaves free
    docked = box_of(page, ".reef-side")
    before = drawn_middle(page)
    # a draft in the editor, once it has read the node, which floating the sidebar, and docking it, keep, in the
    # same sidebar, drawn once
    page.click(".reef-side .reef-app-tab:text-is('Edit')")
    page.wait_for_function("() => document.querySelector('.reef-side .reef-app-yaml')?.value.includes('id: F2')",
                           timeout=5000)
    draft = page.input_value(".reef-side .reef-app-yaml") + "\n# kept while it floats\n"
    page.fill(".reef-side .reef-app-yaml", draft)
    page.evaluate("() => { document.querySelector('.reef-side').dataset.c125 = 'drawn once'; }")
    same = "() => document.querySelector('.reef-side')?.dataset.c125 === 'drawn once'"
    page.click(".reef-side [data-act=detach]")
    page.wait_for_selector(FLOAT, timeout=5000)
    page.wait_for_timeout(150)
    seen["where it was"] = [docked, box_of(page, FLOAT)]
    seen["draft floating"] = page.input_value(".reef-side .reef-app-yaml") == draft and page.evaluate(same)
    seen["edge gone"] = not page.locator(".reef-side-grip").is_visible() and not has_side(page)
    # fitted again, the plan centres in the whole stage: half the docked width further right
    after = drawn_middle(page)
    seen["middle moved, half the docked width"] = [round(after - before), round(docked[2] / 2)]
    page.click(".reef-side [data-act=dock]")
    page.wait_for_selector(FLOAT, state="detached", timeout=5000)
    seen["draft docked"] = page.input_value(".reef-side .reef-app-yaml") == draft and page.evaluate(same)
    # floated over the graph, shorter and to its left, as the screenshots show it
    page.click(".reef-side .reef-app-tab:text-is('Details')")
    page.click(".reef-side [data-act=detach]")
    page.wait_for_selector(FLOAT, timeout=5000)
    drag_by(page, f"{FLOAT} > .reef-float-grip[data-grip=s]", 0, -300)
    drag_by(page, FLOAT_HEAD, -560, 60)
    page.screenshot(path=str(SHOTS / "reef-app-float.png"))
    page.emulate_media(color_scheme="dark")
    page.screenshot(path=str(SHOTS / "reef-app-float-dark.png"))
    page.emulate_media(color_scheme="light")
    page.click(".reef-side [data-act=dock]")
    check("C125 Detach floats the sidebar where it was, and the graph takes the width it freed",
          close_to(*seen["where it was"]) and seen["draft floating"] and seen["draft docked"] and seen["edge gone"]
          and close_to(*[[v] for v in seen["middle moved, half the docked width"]], slack=2), seen)


def c125_the_panel_moves_and_resizes(page):
    """C125: the floating panel moves by its head and resizes from each edge and corner, each moving only its own
    sides, no smaller than its least size and inside the window, which a window resize brings it back into."""
    open_floats(page, place={"x": 360, "y": 160, "w": 520, "h": 520})
    seen = {"opened": box_of(page, FLOAT)}
    # its head moves all of it
    drag_by(page, FLOAT_HEAD, -120, 60)
    seen["moved"] = box_of(page, FLOAT)
    moves = seen["moved"] == [240, 220, 520, 520] if seen["moved"] else False
    # each edge and corner, dragged out by 40, moves its own sides out by 40, and back in again
    sides_held = {"n": "t", "s": "b", "e": "r", "w": "l", "ne": "tr", "nw": "tl", "se": "br", "sw": "bl"}
    wrong = {}
    for grip, held in sides_held.items():
        for way in [1, -1]:
            dx = (-40 if "l" in held else 40 if "r" in held else 0) * way
            dy = (-40 if "t" in held else 40 if "b" in held else 0) * way
            x, y, w, h = box_of(page, FLOAT)
            want = [x + (dx if "l" in held else 0), y + (dy if "t" in held else 0),
                    w + (-dx if "l" in held else dx if "r" in held else 0),
                    h + (-dy if "t" in held else dy if "b" in held else 0)]
            drag_by(page, f"{FLOAT} > .reef-float-grip[data-grip={grip}]", dx, dy)
            got = box_of(page, FLOAT)
            if not close_to(got, want):
                wrong[f"{grip} {'out' if way > 0 else 'in'}"] = [want, got]
    seen["edges and corners wrong"] = wrong
    # shrunk far past its least size from a corner, it stops there, its other corner staying
    x, y, w, h = box_of(page, FLOAT)
    drag_by(page, f"{FLOAT} > .reef-float-grip[data-grip=se]", -2000, -2000)
    seen["least"] = [[x, y, 240, 160], box_of(page, FLOAT)]
    # dragged past the window's edges, it stops at them: its head to the bottom left, its top up, its right edge
    # to the right
    drag_by(page, FLOAT_HEAD, to=(1, 899))
    seen["bottom left"] = box_of(page, FLOAT)
    drag_by(page, f"{FLOAT} > .reef-float-grip[data-grip=n]", to=(100, 1))
    drag_by(page, f"{FLOAT} > .reef-float-grip[data-grip=e]", to=(1399, 400))
    seen["to the edges"] = box_of(page, FLOAT)
    inside = (seen["bottom left"] and seen["bottom left"][0] == 0
              and seen["bottom left"][1] + seen["bottom left"][3] == 900
              and seen["to the edges"] == [0, 0, 1400, 900])
    # a smaller window brings it back inside, no smaller than its least size
    drag_by(page, f"{FLOAT} > .reef-float-grip[data-grip=sw]", to=(700, 500))
    page.set_viewport_size({"width": 1000, "height": 640})
    page.wait_for_timeout(300)
    seen["window shrunk"] = box_of(page, FLOAT)
    page.set_viewport_size({"width": 1400, "height": 900})
    page.wait_for_timeout(300)
    shrunk = seen["window shrunk"]
    back = (shrunk is not None and shrunk[0] >= 0 and shrunk[1] >= 0 and shrunk[0] + shrunk[2] <= 1000
            and shrunk[1] + shrunk[3] <= 640 and shrunk[2] >= 240 and shrunk[3] >= 160)
    page.click(".reef-side [data-act=dock]")
    check("C125 the floating panel moves by its head and resizes from each edge and corner, inside the window",
          close_to(seen["opened"], [360, 160, 520, 520]) and moves and not wrong and close_to(*seen["least"])
          and inside and back, seen)


def c125_dock_and_drop_dock(page):
    """C125: Dock, or the panel's head dropped on the stage's right edge, which lights as it nears it, docks the
    sidebar at the width it last had docked."""
    open_floats(page)
    seen = {}
    # a docked width of its own, dragged by the docked sidebar's edge
    grip = page.locator(".reef-side-grip").bounding_box()
    page.mouse.move(grip["x"] + 4, grip["y"] + 200)
    page.mouse.down()
    page.mouse.move(grip["x"] - 90, grip["y"] + 200, steps=5)
    page.mouse.up()
    page.wait_for_timeout(150)
    docked = box_of(page, ".reef-side")
    # floated, moved and widened, then docked by its button, at that width
    page.click(".reef-side [data-act=detach]")
    page.wait_for_selector(FLOAT, timeout=5000)
    drag_by(page, FLOAT_HEAD, -300, 40)
    drag_by(page, f"{FLOAT} > .reef-float-grip[data-grip=w]", -120, 0)
    seen["floating"] = box_of(page, FLOAT)
    page.click(".reef-side [data-act=dock]")
    page.wait_for_timeout(150)
    seen["docked by its button"] = [docked, box_of(page, ".reef-side"), page.locator(FLOAT).count()]
    # floated again, its head dragged short of the right edge shows the zone unlit, and onto it lit
    page.click(".reef-side [data-act=detach]")
    page.wait_for_selector(FLOAT, timeout=5000)
    drag_by(page, FLOAT_HEAD, -300, 40)
    stage = box_of(page, PLAN_VIEW + " > .reef-stage")
    zone = lambda: [page.locator(".reef-dock-zone").count(), page.locator(".reef-dock-zone.on").count(),
                    box_of(page, ".reef-dock-zone.on")]
    head = page.locator(FLOAT_HEAD).bounding_box()
    seen["short of the edge"] = drag_by(page, FLOAT_HEAD, to=(stage[0] + stage[2] - 200, head["y"] + 9), hold=zone)
    seen["still floating"] = page.locator(FLOAT).count()
    seen["on the edge"] = drag_by(page, FLOAT_HEAD, to=(stage[0] + stage[2] - 12, head["y"] + 9), hold=zone)
    seen["dropped"] = [box_of(page, ".reef-side"), page.locator(FLOAT).count(), page.locator(".reef-dock-zone").count()]
    page.evaluate("() => localStorage.removeItem('reef:side-w:page')")
    lit = seen["on the edge"]
    check("C125 Dock, or a drop on the right edge, docks the sidebar at its last docked width",
          seen["floating"] is not None and seen["floating"][2] != docked[2]
          and close_to(seen["docked by its button"][0], seen["docked by its button"][1])
          and seen["docked by its button"][2] == 0
          and seen["short of the edge"][:2] == [1, 0] and seen["still floating"] == 1
          and lit[:2] == [1, 1] and lit[2] is not None and abs(lit[2][2] - docked[2]) <= 1
          and close_to(seen["dropped"][0], docked) and seen["dropped"][1:] == [0, 0], seen)


def c125_kept_across_reloads_and_keys(page):
    """C125: docked or floating, and the panel's place and size, are kept across reloads, and its grips move and
    resize it from the keyboard."""
    open_floats(page)
    seen = {}
    # floated and moved, it floats there again after a reload
    page.click(".reef-side [data-act=detach]")
    page.wait_for_selector(FLOAT, timeout=5000)
    drag_by(page, FLOAT_HEAD, -380, 80)
    drag_by(page, f"{FLOAT} > .reef-float-grip[data-grip=s]", 0, -120)
    placed = box_of(page, FLOAT)
    page.reload()
    wait_plan_drawn(page)
    page.locator(PLAN_SVG + " .reef-node", has_text="F1 Float the sidebar").click()
    page.wait_for_selector(FLOAT, timeout=5000)
    seen["floating kept"] = [placed, box_of(page, FLOAT)]
    # its grips are separators, its edges named across or upright, and its head moves it, all from the keyboard
    seen["roles"] = page.evaluate("""(f) => [...document.querySelectorAll(f + ' > [data-grip]')].map(g =>
        [g.dataset.grip, g.getAttribute('role'), g.getAttribute('aria-orientation'), g.tabIndex])""", FLOAT)
    x, y, w, h = box_of(page, FLOAT)
    page.focus(FLOAT_HEAD)
    page.keyboard.press("ArrowLeft")
    page.keyboard.press("ArrowUp")
    seen["head keys"] = [[x - 32, y - 32, w, h], box_of(page, FLOAT)]
    page.focus(f"{FLOAT} > .reef-float-grip[data-grip=e]")
    page.keyboard.press("ArrowRight")
    page.keyboard.press("ArrowDown")
    seen["right edge keys"] = [[x - 32, y - 32, w + 32, h], box_of(page, FLOAT)]
    page.focus(f"{FLOAT} > .reef-float-grip[data-grip=sw]")
    page.keyboard.press("ArrowLeft")
    page.keyboard.press("ArrowDown")
    stepped = box_of(page, FLOAT)
    seen["corner keys"] = [[x - 64, y - 32, w + 64, h + 32], stepped]
    # what the keys did is kept too
    page.reload()
    wait_plan_drawn(page)
    page.locator(PLAN_SVG + " .reef-node", has_text="F1 Float the sidebar").click()
    page.wait_for_selector(FLOAT, timeout=5000)
    seen["keys kept"] = [stepped, box_of(page, FLOAT)]
    # docked, it opens docked after a reload
    page.click(".reef-side [data-act=dock]")
    page.reload()
    wait_plan_drawn(page)
    page.locator(PLAN_SVG + " .reef-node", has_text="F1 Float the sidebar").click()
    page.wait_for_selector(".reef-side .reef-id", timeout=5000)
    page.wait_for_timeout(150)
    seen["docked kept"] = [page.locator(FLOAT).count(), page.locator(".reef-side [data-act=detach]").count(),
                           has_side(page)]
    roles = {grip: rest for grip, *rest in seen["roles"]}
    check("C125 docked or floating, and the panel's place and size, are kept across reloads",
          close_to(*seen["floating kept"]) and close_to(*seen["keys kept"]) and seen["docked kept"] == [0, 1, True],
          seen)
    check("C125 the panel's grips move and resize it from the keyboard",
          roles.get("head") == [None, None, 0] and roles.get("e") == ["separator", "vertical", 0]
          and roles.get("n") == ["separator", "horizontal", 0] and roles.get("se") == ["separator", None, 0]
          and len(roles) == 9 and close_to(*seen["head keys"]) and close_to(*seen["right edge keys"])
          and close_to(*seen["corner keys"]), seen)


# the C126 check's plan's docs: a block in each of two languages a syntax knows, one in a language none does, and one
# naming none
CODE_PAGE = ("# Code\n\n```rust\nfn main() {\n    let s = \"text\"; // a note\n    if s.is_empty() { return; }\n}\n```\n\n"
             "```toml\n[api]\naddress = \"127.0.0.1\" # here\nport = 80\n```\n\n"
             "```nonesuch\nplain words\n```\n\n```\nno language\n```\n")
# and its node, whose body holds a rust block
CODE_NODE = """---
id: CD1
title: "CD1 Code in its body"
description:
  why: "The plan has no code in a body."
  what: "The plan has code in a body."
---

```rust
pub fn run() -> u32 { 42 }
```
"""


def code_colors(page, scope):
    """Each code block under a selector: its classes, how many highlighted spans it holds, its plain text's colour and
    its background, and the colour of its first keyword, storage, string and comment spans with each one's contrast
    against the background, as WCAG measures it."""
    return page.evaluate("""(scope) => {
        const lum = (rgb) => {
            const [r, g, b] = rgb.match(/[\\d.]+/g).slice(0, 3).map(Number).map(v => {
                v /= 255;
                return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
            });
            return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const contrast = (a, b) => {
            const [hi, lo] = [lum(a), lum(b)].sort((p, q) => q - p);
            return Math.round((hi + 0.05) / (lo + 0.05) * 100) / 100;
        };
        const back = (el) => {
            for (let e = el; e; e = e.parentElement) {
                const c = getComputedStyle(e).backgroundColor;
                if (c && c !== 'transparent' && c !== 'rgba(0, 0, 0, 0)') return c;
            }
            return 'rgb(255, 255, 255)';
        };
        return [...document.querySelectorAll(scope + ' pre > code')].map(code => {
            const bg = back(code.parentElement);
            const plain = getComputedStyle(code).color;
            const kinds = {};
            for (const kind of ['keyword', 'storage', 'string', 'comment']) {
                const span = code.querySelector('.hl-' + kind + ':not(.hl-operator)');
                if (span) {
                    const c = getComputedStyle(span).color;
                    kinds[kind] = [c, contrast(c, bg)];
                }
            }
            return { classes: code.className, spans: code.querySelectorAll('[class^="hl-"]').length, plain, bg, kinds };
        });
    }""", scope)


def code_reads(blocks):
    """Whether a page's code blocks read as C126 asks: the rust block highlighted, its keyword, string and comment each
    a colour of its own, and those and its storage apart from the plain text and at least 4.5 times as bright or dark
    as its background; the toml block highlighted; and the blocks in no language or one none knows left plain."""
    if len(blocks) != 4:
        return False
    rust, toml, unknown, bare = blocks
    colours = [rust["kinds"].get(k, [None, 0]) for k in ["keyword", "storage", "string", "comment"]]
    return ("reef-hl" in rust["classes"] and rust["spans"] > 0
            and all(c is not None and c != rust["plain"] and ratio >= 4.5 for c, ratio in colours)
            and len({colours[0][0], colours[2][0], colours[3][0]}) == 3
            and "reef-hl" in toml["classes"] and toml["spans"] > 0
            and unknown["spans"] == 0 and "reef-hl" not in unknown["classes"]
            and bare["spans"] == 0 and "reef-hl" not in bare["classes"])


def c126_code_reads_in_light_and_dark(page):
    """C126: a fenced block with a language a syntax knows is highlighted in the docs view, each kind of span a colour
    of its own that reads against its block in the light theme and the dark, and a block in no language, or one none
    knows, is left plain; the sidebar's docs and a node's body are highlighted too."""
    # a plan of its own, with its docs and a node whose body holds code
    reef("plan", "new", "code")
    node = WORK / "code-cd1.md"
    node.write_text(CODE_NODE)
    reef("node", "put", str(node), "--plan", "code")
    source = WORK / "code-README.md"
    source.write_text(CODE_PAGE)
    reef("page", "put", "code/README.md", str(source), "--plan", "code")
    reef("plan", "docs", "code", "code")
    # the docs view, in either theme
    page.goto(URL + "/plans/check/code/docs")
    wait_heading(page, "Code")
    page.wait_for_selector(".reef-app-book-main pre > code.reef-hl", timeout=10000)
    light = code_colors(page, ".reef-app-book-main")
    page.screenshot(path=str(SHOTS / "reef-app-code.png"))
    page.emulate_media(color_scheme="dark")
    page.wait_for_timeout(200)
    dark = code_colors(page, ".reef-app-book-main")
    page.screenshot(path=str(SHOTS / "reef-app-code-dark.png"))
    page.emulate_media(color_scheme="light")
    check("C126 a fenced block is highlighted by its language and reads in the light theme", code_reads(light), light)
    check("C126 and in the dark theme", code_reads(dark), dark)
    # the docs in the plan page's sidebar, and the node's body in its own
    page.goto(URL + "/plans/check/code")
    wait_plan_drawn(page)
    docs_to_side(page)
    try:
        page.wait_for_selector(".reef-app-side-docs pre > code.reef-hl", timeout=10000)
    except Exception:
        pass
    side = code_colors(page, ".reef-app-side-docs")
    close_side(page)
    page.locator(PLAN_SVG + " .reef-node", has_text="CD1 Code in its body").click()
    try:
        page.wait_for_selector(".reef-side .reef-body pre > code.reef-hl", timeout=10000)
    except Exception:
        pass
    body = code_colors(page, ".reef-side .reef-body")
    page.click(".reef-side .reef-close")
    check("C126 the sidebar's docs and a node's body are highlighted",
          code_reads(side) and len(body) == 1 and "reef-hl" in body[0]["classes"]
          and body[0]["kinds"].get("storage", [None, 0])[1] >= 4.5,
          {"side": side, "body": body})


# a cast of a terminal saying hello, as `asciinema rec` writes one, whose text a played player draws
HELLO_CAST = (
    '{"version": 2, "width": 40, "height": 6}\n'
    '[0.3, "o", "hello from a cast\\r\\n"]\n'
    '[0.6, "o", "and its second line\\r\\n"]\n'
)

# the port the exported book is served on, plainly, apart from every server's
BOOK_PORT = 12188


def shots_plan(page):
    """The `shots` plan, made once: S1, whose description draws a screenshot of the app and whose body draws it again,
    and S2, whose criterion is shown met by a cast, each attached through the CLI, beside a page that draws the plan."""
    if "shots" in reef("plan", "ls"):
        return
    reef("plan", "new", "shots")
    # a screenshot of the app as it is now, and a cast, as files of the repo
    page.goto(URL + "/")
    page.wait_for_timeout(300)
    shot = WORK / "repo" / "canvas.png"
    page.screenshot(path=str(shot))
    (WORK / "repo" / "hello.cast").write_text(HELLO_CAST)
    # the nodes, then their attachments, then S1 drawing its screenshot, which it has by then
    put("shots", node_yaml("S1", "S1 Shown as it is"))
    put("shots", node_yaml("S2", "S2 Shown met", "acceptance:\n  - feature: It plays\n"))
    reef("attachment", "put", "S1", "canvas.png", "--plan", "shots")
    drawn = node_yaml("S1", "S1 Shown as it is").replace(
        'what: "S1 Shown as it is exists."', 'what: "It looks like this: ![the canvas](attach:canvas.png)"')
    node = WORK / "shots-s1.md"
    node.write_text("---\n# version: 1\n" + drawn + "---\n# S1 Shown as it is\n\nIts body: ![again](attach:canvas.png)\n")
    reef("node", "put", str(node), "--plan", "shots")
    reef("accept", "S2", "1", "met", "--test", "check.py::c133", "--attach", "hello.cast", "--plan", "shots")
    # a page that draws the whole plan, for the exported book's viewer
    plan_page = WORK / "shots-plan.md"
    plan_page.write_text("# The plan\n\n```reef\n```\n")
    reef("page", "put", "plan.md", str(plan_page), "--plan", "shots")


def image_loaded(page, selector):
    """Whether the first image a selector matches has loaded, and how wide it is."""
    return page.evaluate(f"""() => {{
        const img = document.querySelector({json.dumps(selector)});
        return img ? {{ loaded: img.complete && img.naturalWidth > 0, width: img.naturalWidth, src: img.getAttribute('src') }} : null;
    }}""")


def played(page, scope):
    """Starts the first cast player under a scope, and waits for the cast's text to be drawn in its terminal."""
    page.wait_for_selector(f"{scope} .ap-wrapper", timeout=15000)
    page.click(f"{scope} .ap-wrapper")
    try:
        page.wait_for_function(
            f"() => document.querySelector({json.dumps(scope + ' .ap-term')})?.textContent.includes('hello from a cast')",
            timeout=10000)
    except PlaywrightTimeout:
        pass
    return page.evaluate(f"() => document.querySelector({json.dumps(scope + ' .ap-term')})?.textContent ?? null")


def c133_a_screenshot_shows_in_the_description(page):
    """C133: a screenshot attached to a node and drawn by its description shows in its sidebar, and again in its
    body, both loaded from the server."""
    shots_plan(page)
    page.goto(URL + "/plans/check/shots")
    wait_plan_drawn(page)
    page.locator(PLAN_SVG + " .reef-node", has_text="S1 Shown as it is").click()
    page.wait_for_selector(".reef-side .reef-ww img", timeout=10000)
    try:
        page.wait_for_function(
            "() => { const i = document.querySelector('.reef-side .reef-ww img'); return i && i.complete && i.naturalWidth > 0; }",
            timeout=10000)
    except PlaywrightTimeout:
        pass
    described = image_loaded(page, ".reef-side .reef-ww img")
    body = image_loaded(page, ".reef-side .reef-body img")
    page.screenshot(path=str(SHOTS / "reef-app-c133-screenshot.png"))
    page.click(".reef-side .reef-close")
    check("C133 a screenshot attached to a node's description shows in its sidebar",
          bool(described and described["loaded"] and body and body["loaded"]
               and "/attachments/S1/canvas.png" in described["src"]),
          {"description": described, "body": body})


def c133_a_cast_plays_beside_its_criterion(page):
    """C133: a cast `reef accept --attach` named as a criterion's evidence plays in the sidebar beside that criterion."""
    shots_plan(page)
    page.goto(URL + "/plans/check/shots")
    wait_plan_drawn(page)
    page.locator(PLAN_SVG + " .reef-node", has_text="S2 Shown met").click()
    scope = ".reef-side .reef-acc-item .reef-evidence"
    text = played(page, scope)
    page.wait_for_timeout(300)
    page.screenshot(path=str(SHOTS / "reef-app-c133-cast.png"))
    met = page.evaluate("() => !!document.querySelector('.reef-side .reef-acc-item.reef-acc-met .reef-evidence .ap-wrapper')")
    page.click(".reef-side .reef-close")
    check("C133 a cast attached to a criterion plays in the sidebar beside that criterion",
          met and text is not None and "hello from a cast" in text, {"beside its met criterion": met, "terminal": text})


def exported_book(plan, name):
    """Exports one of the server's plans into a book of the check's repo, with the repo's own mdbook-reef as its
    preprocessor and its viewer, and builds it, returning the book's folder."""
    book = WORK / "repo" / name
    if book.exists():
        shutil.rmtree(book)
    reef("export", name, "--plan", plan)
    # the repo's own mdbook-reef, as the book's preprocessor and its viewer
    mdbook_reef = REEF / "target/release/mdbook-reef"
    run(mdbook_reef, "install", str(book), "--no-skill")
    toml = book / "book.toml"
    toml.write_text(toml.read_text().replace("[preprocessor.reef]\n", f'[preprocessor.reef]\ncommand = "{mdbook_reef}"\n', 1))
    run("mdbook", "build", str(book))
    return book


@contextlib.contextmanager
def served(book):
    """Serves a built book plainly, as a book's pages are, on its own port, yielding the URL of its root."""
    handler = functools.partial(QuietPages, directory=str(book / "book"))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", BOOK_PORT), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        yield f"http://127.0.0.1:{BOOK_PORT}"
    finally:
        server.shutdown()
        server.server_close()


def node_page(book, node_id):
    """The path, from a built book's root, of the page mdbook drew a node's file on."""
    node = next(p for p in (book / "src").rglob("*.md") if f"\nid: {node_id}\n" in "\n" + p.read_text())
    return str(node.relative_to(book / "src")).removesuffix(".md") + ".html"


def c133_an_exported_book_shows_them(page):
    """C133: `reef export` writes the plan's attachments into its book, and the built book shows them: the
    screenshot in its viewer's sidebar and in the node's own page, and the cast played beside its criterion."""
    shots_plan(page)
    book = exported_book("shots", "shots-book")
    written = sorted(str(p.relative_to(book / "src")) for p in (book / "src/attachments").rglob("*") if p.is_file())
    # served plainly, as a book's pages are
    with served(book) as root:
        reader = page.context.new_page()
        try:
            reader.goto(root + "/plan.html")
            reader.wait_for_selector(".reef .reef-svg .reef-node", timeout=20000)
            reader.locator(".reef .reef-svg .reef-node", has_text="S1 Shown as it is").click()
            reader.wait_for_selector(".reef-side .reef-ww img", timeout=10000)
            try:
                reader.wait_for_function(
                    "() => { const i = document.querySelector('.reef-side .reef-ww img'); return i && i.complete && i.naturalWidth > 0; }",
                    timeout=10000)
            except PlaywrightTimeout:
                pass
            described = image_loaded(reader, ".reef-side .reef-ww img")
            # the sidebar closed, since it may cover the next box
            reader.click(".reef-side .reef-close")
            reader.locator(".reef .reef-svg .reef-node", has_text="S2 Shown met").click()
            text = played(reader, ".reef-side .reef-acc-item .reef-evidence")
            reader.screenshot(path=str(SHOTS / "reef-app-c133-book.png"))
            # and the node's own page, which mdbook drew its body on
            reader.goto(f"{root}/{node_page(book, 'S1')}")
            reader.wait_for_selector("main img", timeout=10000)
            try:
                reader.wait_for_function("() => { const i = document.querySelector('main img'); return i && i.complete && i.naturalWidth > 0; }",
                                         timeout=10000)
            except PlaywrightTimeout:
                pass
            body = image_loaded(reader, "main img")
        finally:
            reader.close()
    check("C133 `reef export` writes a node's attachments into the book, which shows them",
          written == ["attachments/S1/canvas.png", "attachments/S2/hello.cast"]
          and bool(described and described["loaded"]) and bool(body and body["loaded"])
          and text is not None and "hello from a cast" in text,
          {"written": written, "sidebar": described, "page": body, "terminal": text})


def zoomed_plan(page):
    """The `zoomed` plan, made once: Z1, whose description draws a screenshot as big as the window and whose body
    draws it again, and whose criterion is shown met by a small screenshot, each attached through the CLI, beside a
    page that draws the plan (C166)."""
    if "zoomed" in reef("plan", "ls"):
        return
    reef("plan", "new", "zoomed")
    # a screenshot as big as the window, which the pop-up fits to it, and a small one it shows at its own size
    page.goto(URL + "/")
    page.wait_for_timeout(300)
    page.screenshot(path=str(WORK / "repo" / "window.png"))
    page.screenshot(path=str(WORK / "repo" / "small.png"), clip={"x": 300, "y": 40, "width": 360, "height": 200})
    # the node, then its picture, then its description and body drawing it, which it has by then
    yaml = node_yaml("Z1", "Z1 Shown large", "acceptance:\n  - feature: It expands\n")
    put("zoomed", yaml)
    reef("attachment", "put", "Z1", "window.png", "--plan", "zoomed")
    drawn = yaml.replace('what: "Z1 Shown large exists."', 'what: "It looks like this: ![the window](attach:window.png)"')
    node = WORK / "zoomed-z1.md"
    node.write_text("---\n# version: 1\n" + drawn + "---\n# Z1 Shown large\n\nIts body: ![again](attach:window.png)\n")
    reef("node", "put", str(node), "--plan", "zoomed")
    # the small one as its criterion's evidence
    reef("accept", "Z1", "1", "met", "--test", "check.py::c166", "--attach", "small.png", "--plan", "zoomed")
    # a page that draws the whole plan, for the exported book's viewer
    plan_page = WORK / "zoomed-plan.md"
    plan_page.write_text("# The plan\n\n```reef\n```\n")
    reef("page", "put", "plan.md", str(plan_page), "--plan", "zoomed")


def zoom_open(page, selector):
    """Clicks a picture plainly, and says what the pop-up it opens shows once its picture loads: its sizes against
    the picture's own and the window's, its name, and what has the focus. None if no pop-up opens."""
    page.click(selector)
    try:
        page.wait_for_function(
            "() => { const i = document.querySelector('.reef-zoom .reef-zoom-img'); return i && i.complete && i.naturalWidth > 0; }",
            timeout=10000)
    except PlaywrightTimeout:
        pass
    return page.evaluate("""() => {
        const pop = document.querySelector('.reef-zoom');
        if (!pop) return null;
        const img = pop.querySelector('.reef-zoom-img');
        const r = img.getBoundingClientRect();
        return {
            loaded: img.complete && img.naturalWidth > 0,
            natural: [img.naturalWidth, img.naturalHeight],
            shown: [Math.round(r.width), Math.round(r.height)],
            inside: r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight,
            name: pop.querySelector('.reef-zoom-name')?.textContent ?? null,
            focus: document.activeElement?.className ?? null,
        };
    }""")


def zoom_fits(seen, shrunk):
    """Whether an open pop-up showed its picture loaded and inside the window, never past its own size: smaller
    than it, or at it, as `shrunk` says."""
    if not seen or not seen["loaded"] or not seen["inside"] or seen["focus"] != "reef-zoom-close":
        return False
    (width, height), (own_width, own_height) = seen["shown"], seen["natural"]
    if shrunk:
        return width < own_width and height < own_height
    return abs(width - own_width) <= 1 and abs(height - own_height) <= 1


def zoom_closed(page):
    """Waits for the pop-up to close, then says whether it did and which node the sidebar under it still shows."""
    try:
        page.wait_for_selector(".reef-zoom", state="detached", timeout=5000)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(200)
    return page.evaluate("""() => {
        const side = [...document.querySelectorAll('.reef-side')].find(s => !s.hidden && s.getClientRects().length > 0);
        return { closed: !document.querySelector('.reef-zoom'), side: side?.querySelector('.reef-id')?.textContent ?? null };
    }""")


def c166_a_criterions_picture_expands_in_a_pop_up(page):
    """C166: in the app, a plain click on a criterion's screenshot expands it in a pop-up over the same tab, at its
    own size, and Escape, a click outside it and its close button each close it, leaving the sidebar open; a
    modified click still opens the file in a new tab."""
    zoomed_plan(page)
    page.goto(URL + "/plans/check/zoomed")
    wait_plan_drawn(page)
    page.locator(PLAN_SVG + " .reef-node", has_text="Z1 Shown large").click()
    thumb = ".reef-side .reef-acc-item .reef-evidence-shot"
    page.wait_for_selector(thumb, timeout=10000)
    marked = page.evaluate(f"""() => {{
        const a = document.querySelector({json.dumps(thumb)});
        return {{ zoom: a.hasAttribute('data-reef-zoom'), href: a.getAttribute('href'), target: a.getAttribute('target') }};
    }}""")
    # a plain click expands it over the same tab
    url, tabs = page.url, len(page.context.pages)
    opened = zoom_open(page, thumb)
    page.screenshot(path=str(SHOTS / "reef-app-c166-zoom.png"))
    same_tab = page.url == url and len(page.context.pages) == tabs
    # Escape closes it, and only it
    page.keyboard.press("Escape")
    escaped = zoom_closed(page)
    # a click outside the picture closes it
    zoom_open(page, thumb)
    page.mouse.click(5, 5)
    outside = zoom_closed(page)
    # and so does its close button
    zoom_open(page, thumb)
    page.click(".reef-zoom .reef-zoom-close")
    button = zoom_closed(page)
    # a modified click opens the file in a new tab, as a link does, with no pop-up
    try:
        with page.context.expect_page(timeout=10000) as tab:
            page.click(thumb, modifiers=["Control"])
        tab.value.wait_for_load_state()
        new_tab = tab.value.url
        tab.value.close()
    except PlaywrightTimeout:
        new_tab = None
    popped = page.evaluate("() => !!document.querySelector('.reef-zoom')")
    page.click(".reef-side .reef-close")
    closes = all(seen["closed"] and seen["side"] == "Z1" for seen in [escaped, outside, button])
    check("C166 a criterion's screenshot expands in a pop-up over the same tab, which Escape, a click outside it or "
          "its button closes, leaving the sidebar open",
          marked["zoom"] and marked["target"] == "_blank" and "/attachments/Z1/small.png" in (marked["href"] or "")
          and zoom_fits(opened, shrunk=False) and opened["name"] == "small.png" and same_tab and closes
          and new_tab is not None and new_tab.endswith("/attachments/Z1/small.png") and not popped,
          {"thumbnail": marked, "opened": opened, "same tab": same_tab, "after Escape": escaped,
           "after a click outside": outside, "after its button": button, "Ctrl-click's tab": new_tab,
           "a pop-up after it": popped})


def c166_a_picture_in_text_expands_in_the_app_and_a_book(page):
    """C166: a picture a node's text draws expands in the pop-up too, fitted to the window: in the app's sidebar, and
    in an exported book's viewer, beside its criterion's screenshot, and on the node's own page, Escape leaving the
    viewer's sidebar open."""
    zoomed_plan(page)
    page.goto(URL + "/plans/check/zoomed")
    wait_plan_drawn(page)
    page.locator(PLAN_SVG + " .reef-node", has_text="Z1 Shown large").click()
    picture = ".reef-side .reef-ww img[data-reef-zoom]"
    page.wait_for_selector(picture, timeout=10000)
    in_app = zoom_open(page, picture)
    page.keyboard.press("Escape")
    app_closed = zoom_closed(page)
    page.click(".reef-side .reef-close")
    # the plan exported as a book, served plainly
    book = exported_book("zoomed", "zoomed-book")
    with served(book) as root:
        reader = page.context.new_page()
        try:
            reader.goto(root + "/plan.html")
            reader.wait_for_selector(".reef .reef-svg .reef-node", timeout=20000)
            reader.locator(".reef .reef-svg .reef-node", has_text="Z1 Shown large").click()
            reader.wait_for_selector(picture, timeout=10000)
            # its viewer's sidebar: the picture in its description, then its criterion's
            in_viewer = zoom_open(reader, picture)
            reader.screenshot(path=str(SHOTS / "reef-app-c166-book.png"))
            reader.keyboard.press("Escape")
            viewer_closed = zoom_closed(reader)
            evidence = zoom_open(reader, ".reef-side .reef-acc-item .reef-evidence-shot")
            reader.keyboard.press("Escape")
            evidence_closed = zoom_closed(reader)
            # and the node's own page, which mdbook drew its body on
            reader.goto(f"{root}/{node_page(book, 'Z1')}")
            reader.wait_for_selector("main img[data-reef-zoom]", timeout=10000)
            on_page = zoom_open(reader, "main img[data-reef-zoom]")
            reader.keyboard.press("Escape")
            page_closed = zoom_closed(reader)
        finally:
            reader.close()
    check("C166 a picture in a node's text expands the same way, in the app and in an exported book's viewer",
          zoom_fits(in_app, shrunk=True) and app_closed["closed"] and app_closed["side"] == "Z1"
          and zoom_fits(in_viewer, shrunk=True) and viewer_closed["closed"] and viewer_closed["side"] == "Z1"
          and zoom_fits(evidence, shrunk=False) and evidence_closed["closed"] and evidence_closed["side"] == "Z1"
          and zoom_fits(on_page, shrunk=True) and on_page["name"] == "window.png" and page_closed["closed"],
          {"app": in_app, "app after Escape": app_closed, "viewer": in_viewer, "viewer after Escape": viewer_closed,
           "viewer's evidence": evidence, "after Escape": evidence_closed, "node's page": on_page,
           "page after Escape": page_closed})

# C169's project page, the plan's own page beside it, and the summary the plan names, which lists both
C169_KNOWLEDGE = """# The project's knowledge

## Rows

### Context

Every plan of the project reads this page.

### What it does

It outlives the plan that wrote it.
"""
C169_OWN = "# The plan's own\n\nKept by `shared` alone.\n"
C169_SUMMARY = "# Summary\n\n- [The plan's own](own.md)\n- [Knowledge](knowledge.md)\n"


def c169_page_put(path, text, *flags):
    """Puts a page of C169's plan, `shared`, from a file of its own, or the project's with `--scope project`."""
    source = WORK / ("c169-" + path.replace("/", "-"))
    source.write_text(text)
    return reef("page", "put", path, str(source), "--plan", "shared", *flags)


def c169_a_project_page_shows_where_a_summary_lists_it(page):
    """C169: a project's own page shows in a plan's Docs pane where the summary the plan names lists it, read from the
    project, which the plan keeps no copy of, and an edit of it from the terminal shows without a reload; an export of
    the plan writes it into the book, which mdbook builds."""
    # the project's page, and the plan's own page and summary listing it, which the plan names as its docs
    reef("plan", "new", "shared")
    c169_page_put("c169/knowledge.md", C169_KNOWLEDGE, "--scope", "project")
    c169_page_put("c169/own.md", C169_OWN)
    c169_page_put("c169/SUMMARY.md", C169_SUMMARY)
    reef("plan", "docs", "shared", "c169/SUMMARY.md")
    # and a node briefed from a heading of the project's page
    put("shared", 'id: SH1\ntitle: "SH1 Read from the project"\ndocs: [c169/knowledge.md#rows]\n')
    own = reef("page", "ls", "--plan", "shared", "--scope", "plan")
    seen = reef("page", "ls", "--plan", "shared")
    # the Docs pane lists it where the summary does, and opens it as its chapter
    page.goto(URL + "/plans/check/shared/docs/c169/knowledge.md")
    wait_heading(page, "The project's knowledge")
    state = docs_state(page)
    text = lambda: page.evaluate("() => document.querySelector('.reef-app-book-main')?.textContent ?? ''")
    shown = text()
    page.screenshot(path=str(SHOTS / "reef-app-c169-docs.png"))
    # an edit of the project's page from the terminal, put back where it was got, shows without a reload
    page.evaluate("() => { window.__kept = 'same page'; }")
    got = reef("page", "get", "c169/knowledge.md", "--plan", "shared")
    edited = WORK / "c169-edited.md"
    edited.write_text(got + "\nEdited for every plan.\n")
    put_back = reef("page", "put", "c169/knowledge.md", str(edited), "--plan", "shared")
    try:
        page.wait_for_function("() => document.querySelector('.reef-app-book-main')?.textContent"
                               ".includes('Edited for every plan.')", timeout=10000)
    except Exception:
        pass
    followed = text()
    kept = page.evaluate("() => window.__kept")
    page.screenshot(path=str(SHOTS / "reef-app-c169-edited.png"))
    # the bar's chapters, without the numbers mdbook gives them
    listed = [line.split(". ", 1)[-1] for line in state["listed"]]
    seen_edit = "Edited for every plan." in followed
    check("C169 a project's page shows in a plan's Docs pane where its summary lists it, and follows an edit",
          "The project's knowledge" in (state["heading"] or "")
          and listed == ["The plan's own", "Knowledge"]
          and state["active"] is not None and "Knowledge" in state["active"]
          and "Every plan of the project reads this page." in shown
          and own.splitlines() == ["c169/SUMMARY.md (version 1)", "c169/own.md (version 1)"]
          and "c169/knowledge.md (version 1, project)" in seen.splitlines()
          and put_back.strip() == "put page `c169/knowledge.md` at version 2 of the project"
          and seen_edit and kept == "same page",
          {"state": state, "plan's own": own, "plan sees": seen, "put back": put_back, "edit shown": seen_edit,
           "no reload": kept})
    # exported, the book holds the project's page its summary lists, which mdbook builds as a page
    book = exported_book("shared", "shared-book")
    written = book / "src/c169/knowledge.md"
    built = book / "book/c169/knowledge.html"
    html = built.read_text() if built.exists() else ""
    text = written.read_text() if written.is_file() else ""
    titled = any(title in html for title in ("The project's knowledge", "The project&#39;s knowledge",
                                              "The project&#x27;s knowledge", "The project’s knowledge"))
    check("C169 an export writes the project's page the plan's summary lists, and mdbook builds it",
          "Edited for every plan." in text and "Every plan of the project reads this page." in html and titled,
          {"written": text, "built": built.is_file(), "titled": titled,
           "read in the built page": "Every plan of the project reads this page." in html})


# C173's plan, `noted`: a root whose body links the plan's trap, a node the trap links, and a page linking the
# project's recipe; the trap links the node and the recipe, and the check's user keeps a way of their own
NOTED_ROOT = """---
id: N1
title: "N1 The noted root"
description:
  why: "The noted root is missing."
  what: "The noted root exists."
---
# N1 The noted root

Read [the trap](note:n-trap) before you start.
"""
NOTED_PAGE = "# Noted design\n\nRun it as [the recipe](note:n-run) says.\n"
NOTED_TRAP = """---
name: n-trap
type: gotcha
description: Never format the noted workspace
links:
- node:N2
- note:n-run
---
Format each file alone, as [the recipe](note:n-run) says.
"""
NOTED_RUN = "---\nname: n-run\ntype: recipe\ndescription: How to run the noted checks\n---\nRun them one by one.\n"
NOTED_WAY = "---\nname: n-way\ntype: feedback\ndescription: Plan the noted work first\n---\nPlan, then build.\n"
NOTED_MADE = []


def wait_docs_heading(page, heading, timeout=10000):
    """Waits for the docs view to show a chapter whose first heading is the one given, as the first `wait_heading`
    did before the timeline's took its name."""
    try:
        page.wait_for_function("(h) => document.querySelector('.reef-app-book-main h1')?.textContent.trim() === h",
                               arg=heading, timeout=timeout)
    except PlaywrightTimeout:
        pass


def note_put(text, *flags, plan="noted"):
    """Puts a note of a plan from a file of its own, or its project's or the check's user's with `--scope`."""
    source = WORK / f"note-{time.monotonic_ns()}.md"
    source.write_text(text)
    return reef("note", "put", str(source), "--plan", plan, *flags)


def noted_plan():
    """C173's plan, `noted`, made once: its nodes, its page, and a note of each scope."""
    if NOTED_MADE:
        return
    reef("plan", "new", "noted")
    # each put after what it links: the node and the recipe, then the trap, then what links it
    put("noted", node_yaml("N2", "N2 Formatting"))
    note_put(NOTED_RUN, "--scope", "project")
    note_put(NOTED_TRAP)
    page = WORK / "noted-page.md"
    page.write_text(NOTED_PAGE)
    reef("page", "put", "design/noted.md", str(page), "--plan", "noted")
    root = WORK / "noted-root.md"
    root.write_text(NOTED_ROOT)
    reef("node", "put", str(root), "--plan", "noted")
    note_put(NOTED_WAY, "--scope", "mine")
    NOTED_MADE.append("noted")


def notes_bar(page, root=".reef-app-book-bar"):
    """The chapter bar's part titles and chapter lines, in order, without the numbers mdbook gives them."""
    return page.evaluate("""(root) => [...document.querySelectorAll(root + ' .reef-app-part, ' + root
        + ' .reef-app-chapter-line')].map((el) => el.textContent.trim().replace(/^[0-9.]+ /, '').replace(/❱$/, '').trim())""",
                         root)


def c173_the_notes_part_lists_every_scope_and_follows_writes(page):
    """C173: a plan's Docs pane ends with a Notes part after its registers, a section for each type holding its notes,
    the plan's, its project's and the reader's own, each drawn as its page with its type and scope, in the light theme
    and the dark; a note put from the terminal, of the project or the reader's own, shows without a reload."""
    noted_plan()
    page.goto(URL + "/plans/check/noted/docs/notes/n-trap.md")
    wait_docs_heading(page, "n-trap")
    listed = notes_bar(page)
    shown = page.evaluate("() => document.querySelector('.reef-app-book-main')?.textContent ?? ''")
    badges = page.evaluate("() => [...document.querySelectorAll('.reef-app-book-main .reef-note-keys span')]"
                           ".map((s) => s.textContent.trim())")
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(".reef-app-book").screenshot(path=str(SHOTS / f"reef-app-notes-{theme}.png"))
    page.emulate_media(color_scheme="light")
    at = lambda title: listed.index(title) if title in listed else -1
    check("C173 the Docs pane ends with a Notes part, a section a type, listing the plan's, the project's and the "
          "reader's own notes, the open one drawn as its page",
          "Notes" in listed and at("Notes") < at("Gotchas") < at("n-trap") < at("Recipes") < at("Feedback")
          and "Never format the noted workspace" in shown and "Format each file alone" in shown
          and badges == ["gotcha"],
          {"bar": listed, "badges": badges, "page": shown[:300]})
    # the project's recipe and the reader's own way open as theirs
    page.goto(URL + "/plans/check/noted/docs/notes/n-run.md")
    wait_docs_heading(page, "n-run")
    run_badges = page.evaluate("() => [...document.querySelectorAll('.reef-app-book-main .reef-note-keys span')]"
                               ".map((s) => s.textContent.trim())")
    page.goto(URL + "/plans/check/noted/docs/notes/n-way.md")
    wait_docs_heading(page, "n-way")
    way_badges = page.evaluate("() => [...document.querySelectorAll('.reef-app-book-main .reef-note-keys span')]"
                               ".map((s) => s.textContent.trim())")
    check("C173 a project's note and the reader's own say whose they are",
          run_badges == ["recipe", "project"] and way_badges == ["feedback", "mine"],
          {"recipe": run_badges, "way": way_badges})
    # a project's note and one of the reader's own, put from the terminal, show with no reload
    page.evaluate("() => { window.__kept = 'same page'; }")
    note_put("---\nname: n-found\ntype: finding\ndescription: What the noted run found\n---\nIt found it.\n",
             "--scope", "project")
    note_put("---\nname: n-pointer\ntype: reference\ndescription: Where the noted logs are\n---\nIn the logs.\n",
             "--scope", "mine")
    try:
        page.wait_for_function("() => { const bar = document.querySelector('.reef-app-book-bar')?.textContent ?? '';"
                               " return bar.includes('Findings') && bar.includes('References'); }", timeout=10000)
    except PlaywrightTimeout:
        pass
    followed = notes_bar(page)
    kept = page.evaluate("() => window.__kept")
    page.locator(".reef-app-book").screenshot(path=str(SHOTS / "reef-app-notes-followed.png"))
    check("C173 a note put from the terminal, the project's or the reader's own, shows in the Notes part without a "
          "reload",
          "Findings" in followed and "References" in followed and kept == "same page",
          {"bar": followed, "no reload": kept})


# C191's project, `coded`: a repo of its own holding a small crate, its code ingested, and its plan `tied`'s page and
# note tying the crate's items
CODED_LIB = """pub mod more;

/// Adds one
pub fn f(x: u32) -> u32 {
    x + 1
}

pub enum E {
    A,
    B,
}
"""
CODED_PAGE = ("# Calls\n\nHow the crate is called.\n\n## Variants\n\n[E::A](code:src/lib.rs::E::A) is the first.\n\n"
              "## Calling f\n\nCall [f](code:src/lib.rs::f) with a number, as [k](code:src/more.rs::k?body) does.\n")
CODED_NOTE = ("---\nname: calling-f\ntype: finding\ndescription: How f is called\nlinks:\n- code:src/lib.rs::f\n---\n"
              "With a number.\n")
CODED_REPO = WORK / "coded"
CODED_MADE = []


def coded(*args):
    """Runs the reef CLI from C191's repo, in its project's plan `tied` where a command takes one."""
    return reef(*args, cwd=CODED_REPO)


def coded_git(*args):
    """Runs git in C191's repo as the check's own author, returning what it printed."""
    return run("git", "-C", CODED_REPO, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
               "-c", "init.defaultBranch=main", *args).strip()


def coded_land(files, message):
    """Writes files into C191's repo, commits them and ingests the commit's code, returning the commit."""
    for path, text in files.items():
        (CODED_REPO / path).parent.mkdir(parents=True, exist_ok=True)
        (CODED_REPO / path).write_text(text)
    coded_git("add", "-A")
    coded_git("commit", "-q", "-m", message)
    coded("code", "ingest")
    return coded_git("rev-parse", "HEAD")


def coded_plan():
    """C191's project and plan, made once: the crate committed and ingested, then the page and the note tying it."""
    if CODED_MADE:
        return CODED_MADE[0]
    if CODED_REPO.exists():
        shutil.rmtree(CODED_REPO)
    CODED_REPO.mkdir(parents=True)
    coded_git("init", "-q")
    coded_git("commit", "-q", "--allow-empty", "-m", "start")
    coded("project", "add", "coded", "--repo", str(CODED_REPO))
    coded("plan", "new", "tied")
    first = coded_land({"Cargo.toml": '[package]\nname = "coded"\n', "src/lib.rs": CODED_LIB,
                        "src/more.rs": "pub fn k() {}\n"}, "a crate")
    page = WORK / "coded-page.md"
    page.write_text(CODED_PAGE)
    coded("page", "put", "design/calls.md", str(page), "--plan", "tied")
    note = WORK / "coded-note.md"
    note.write_text(CODED_NOTE)
    coded("note", "put", str(note), "--plan", "tied")
    CODED_MADE.append(first)
    return first


CODED_DOCS = "/plans/coded/tied/docs/"
CODE_SIDE = ".reef-app-book .reef-app-code-side"


def code_marks(page):
    """Each tied heading's mark in the docs' page: its section's anchor, whether it is flagged, and its text."""
    return page.evaluate("() => [...document.querySelectorAll('.reef-app-book-main .reef-code-mark')].map((m) =>"
                         " [m.dataset.code, m.classList.contains('flagged'), m.textContent.trim()])")


def code_items(page, root=CODE_SIDE):
    """Each tied item listed under a root: its link, whether it is flagged, and its head's text."""
    return page.evaluate("(r) => [...document.querySelectorAll(r + ' .reef-app-tied-item')].map((i) =>"
                         " [i.dataset.link, i.classList.contains('flagged'),"
                         " i.querySelector('.reef-app-tied-head').textContent.trim()])", root)


def open_code_item(page, link, root=CODE_SIDE):
    """Opens a listed tied item, and waits for its source or its diff to be read."""
    item = f'{root} .reef-app-tied-item[data-link="{link}"]'
    page.click(f"{item} .reef-app-tied-head")
    try:
        page.wait_for_selector(f"{item} .reef-app-tied-source, {item} .reef-app-tied-change", timeout=10000)
    except PlaywrightTimeout:
        pass
    return item


def c191_tied_items_open_highlighted(page):
    """C191: a page's tied sections are marked beside their headings, a mark opens the section's code in a panel at the
    docs pane's right edge listing its items, and an item opens its source from central reef, highlighted, in the light
    theme and the dark; Escape closes the panel; a note's page lists its tied items below it, which open the same way."""
    first = coded_plan()
    page.goto(URL + CODED_DOCS + "design/calls.md")
    wait_docs_heading(page, "Calls")
    try:
        page.wait_for_selector(".reef-app-book-main .reef-code-mark", timeout=10000)
    except PlaywrightTimeout:
        pass
    marks = code_marks(page)
    # the section's mark opens its code beside the page, listing each item it ties
    page.click('.reef-app-book-main .reef-code-mark[data-code="calling-f"]')
    try:
        page.wait_for_selector(CODE_SIDE, timeout=10000)
    except PlaywrightTimeout:
        pass
    title = page.evaluate("(s) => document.querySelector(s + ' .reef-app-code-title')?.textContent ?? ''", CODE_SIDE)
    items = code_items(page)
    # and an item its source, as ingested, highlighted
    item = open_code_item(page, "code:src/lib.rs::f")
    source = page.evaluate("(i) => document.querySelector(i + ' .reef-app-tied-source')?.textContent ?? ''", item)
    spans = page.evaluate("(i) => document.querySelectorAll(i + ' .reef-app-tied-source .reef-hl [class^=hl-]')"
                          ".length", item)
    at = page.evaluate("(i) => document.querySelector(i + ' .reef-app-tied-at')?.textContent ?? ''", item)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(".reef-app-book").screenshot(path=str(SHOTS / f"reef-app-code-{theme}.png"))
    page.emulate_media(color_scheme="light")
    check("C191 a page's tied sections are marked beside their headings, a mark opens its section's code listing its "
          "items, and an item opens its source from central reef, highlighted",
          [mark[0] for mark in marks] == ["variants", "calling-f"] and not any(mark[1] for mark in marks)
          and title == "Calling f"
          and [i[0] for i in items] == ["code:src/lib.rs::f", "code:src/more.rs::k?body"]
          and not any(i[1] for i in items)
          and "pub fn f(x: u32) -> u32 {" in source and spans > 3 and first[:12] in at,
          {"marks": marks, "title": title, "items": items, "source": source[:80], "spans": spans, "at": at})
    # Escape closes the panel, the page staying
    page.focus(f"{item} .reef-app-tied-head")
    page.keyboard.press("Escape")
    try:
        page.wait_for_selector(CODE_SIDE, state="detached", timeout=5000)
        closed = True
    except PlaywrightTimeout:
        closed = False
    still = page.evaluate("() => document.querySelector('.reef-app-book-main h1')?.textContent.trim()")
    check("C191 Escape closes the section's code, the page staying", closed and still == "Calls",
          {"closed": closed, "heading": still})
    # a note's page lists its tied items below it, each opening its source
    page.goto(URL + CODED_DOCS + "notes/calling-f.md")
    wait_docs_heading(page, "calling-f")
    note_code = ".reef-app-book-main .reef-app-note-code"
    try:
        page.wait_for_selector(f"{note_code} .reef-app-tied-item", timeout=10000)
    except PlaywrightTimeout:
        pass
    noted = code_items(page, note_code)
    item = open_code_item(page, "code:src/lib.rs::f", note_code)
    noted_source = page.evaluate("(i) => document.querySelector(i + ' .reef-app-tied-source')?.textContent ?? ''",
                                 item)
    marks = code_marks(page)
    page.locator(".reef-app-book").screenshot(path=str(SHOTS / "reef-app-code-note.png"))
    check("C191 a note's page lists its tied items below it, each opening its source, and marks no heading",
          [i[0] for i in noted] == ["code:src/lib.rs::f"] and "x + 1" in noted_source and marks == [],
          {"items": noted, "source": noted_source[:80], "marks": marks})


def c191_a_flagged_item_shows_its_diff_and_confirms(page):
    """C191: once a tied item's signature changes, its section's mark and its row are flagged, the item opens its diff
    since its stamp with its file's line numbers, in the light theme and the dark, and Confirm stamps it again at the
    commit shown, clearing its flag and its section's with no reload, as `reef link ls` then says."""
    coded_plan()
    second = coded_land({"src/lib.rs": CODED_LIB.replace("pub fn f(x: u32)", "pub fn f(x: u64)")}, "a wider f")
    page.goto(URL + CODED_DOCS + "design/calls.md")
    wait_docs_heading(page, "Calls")
    try:
        page.wait_for_selector('.reef-app-book-main .reef-code-mark.flagged', timeout=10000)
    except PlaywrightTimeout:
        pass
    marks = code_marks(page)
    page.click('.reef-app-book-main .reef-code-mark[data-code="calling-f"]')
    try:
        page.wait_for_selector(CODE_SIDE, timeout=10000)
    except PlaywrightTimeout:
        pass
    items = code_items(page)
    item = open_code_item(page, "code:src/lib.rs::f")
    rows = page.evaluate("(i) => [...document.querySelectorAll(i + ' .reef-app-tied-change tr.reef-app-line')]"
                         ".filter((r) => !r.classList.contains('context'))"
                         ".map((r) => [...r.children].map((c) => c.textContent))", item)
    since = page.evaluate("(i) => document.querySelector(i + ' .reef-app-tied-since')?.textContent ?? ''", item)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(".reef-app-book").screenshot(path=str(SHOTS / f"reef-app-code-flagged-{theme}.png"))
    page.emulate_media(color_scheme="light")
    check("C191 a changed item flags its section's mark and its row, and opens its diff since its stamp, numbered as "
          "its file's lines",
          ["calling-f", True] == marks[1][:2] and marks[0][1] is False
          and items[0][1] is True and "changed" in items[0][2]
          and rows == [["4", "", "-pub fn f(x: u32) -> u32 {"], ["", "4", "+pub fn f(x: u64) -> u32 {"]]
          and "since its stamp at" in since,
          {"marks": marks, "items": items, "rows": rows, "since": since})
    # Confirm stamps it again at the commit shown, its flag and its section's gone with no reload
    page.evaluate("() => { window.__kept = 'same page'; }")
    page.click(f"{item} .reef-app-confirm")
    try:
        page.wait_for_selector(f'{CODE_SIDE} .reef-app-tied-item[data-link="code:src/lib.rs::f"]:not(.flagged)',
                               timeout=10000)
        page.wait_for_selector('.reef-app-book-main .reef-code-mark[data-code="calling-f"]:not(.flagged)',
                               timeout=10000)
        page.wait_for_selector(f"{item} .reef-app-tied-source", timeout=10000)
        page.wait_for_selector(f"{item} .reef-app-tied-change", state="detached", timeout=10000)
    except PlaywrightTimeout:
        pass
    after = code_items(page)
    marks = code_marks(page)
    kept = page.evaluate("() => window.__kept")
    page.locator(".reef-app-book").screenshot(path=str(SHOTS / "reef-app-code-confirmed.png"))
    listed = coded("link", "ls", "design/calls.md", "--plan", "tied")
    f_line = next((line for line in listed.splitlines() if line.startswith("  code:src/lib.rs::f ")), "")
    check("C191 Confirm stamps the item again at the commit shown, clearing its flag and its section's with no reload",
          not any(i[1] for i in after) and not any(mark[1] for mark in marks) and kept == "same page"
          and f_line.endswith(f"  at {second[:12]}"),
          {"items": after, "marks": marks, "no reload": kept, "ls": f_line})


# C194's project, `graphed`: a repo of its own holding a crate with a test module, a second module and an integration
# test, its code ingested, its plan `graph`'s page and note tying the crate's items, then a commit that widens `f`, so
# the page's tie to it is flagged
GRAPHED_LIB = """pub mod more;

/// Adds one
pub fn f(x: u32) -> u32 {
    x + 1
}

/// Adds one to seven
pub fn h() -> u32 {
    f(more::k())
}

pub struct S {
    pub n: u32,
}

impl S {
    pub fn new() -> S {
        S { n: h() }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn h_is_eight() {
        assert_eq!(super::h(), 8);
    }
}
"""
GRAPHED_PAGE = ("# Calls\n\n## Calling f\n\nCall [f](code:src/lib.rs::f) with a number.\n\n"
                "## Seven\n\n[k](code:src/more.rs::k) is seven.\n")
GRAPHED_NOTE = ("---\nname: eight\ntype: finding\ndescription: h is eight\nlinks:\n- code:src/lib.rs::h\n---\n"
                "Always.\n")
GRAPHED_REPO = WORK / "graphed"
GRAPHED_MADE = []
GRAPHED = "/plans/graphed/graph"
# the plan page's code graph in the main area, and its board (C194)
CODE_MAIN = PLAN_VIEW + " > .reef-stage > .reef-app-code-main"
CODE_SVG = CODE_MAIN + " .reef-app-code > .reef-svg"
# and in the sidebar
SIDE_CODE = PLAN_VIEW + " > .reef-stage .reef-app-side-code"
SIDE_CODE_SVG = SIDE_CODE + " .reef-app-code > .reef-svg"


def graphed(*args):
    """Runs the reef CLI from C194's repo, in its project's plan `graph` where a command takes one."""
    return reef(*args, cwd=GRAPHED_REPO)


def graphed_git(*args):
    """Runs git in C194's repo as the check's own author, returning what it printed."""
    return run("git", "-C", GRAPHED_REPO, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
               "-c", "init.defaultBranch=main", *args).strip()


def graphed_land(files, message):
    """Writes files into C194's repo, commits them and ingests the commit's code, returning the commit."""
    for path, text in files.items():
        (GRAPHED_REPO / path).parent.mkdir(parents=True, exist_ok=True)
        (GRAPHED_REPO / path).write_text(text)
    graphed_git("add", "-A")
    graphed_git("commit", "-q", "-m", message)
    graphed("code", "ingest")
    return graphed_git("rev-parse", "HEAD")


def graphed_plan():
    """C194's project and plan, made once: the crate committed and ingested, the page and the note tying it, then `f`
    widened and ingested; returns the newest commit."""
    if GRAPHED_MADE:
        return GRAPHED_MADE[0]
    if GRAPHED_REPO.exists():
        shutil.rmtree(GRAPHED_REPO)
    GRAPHED_REPO.mkdir(parents=True)
    graphed_git("init", "-q")
    graphed_git("commit", "-q", "--allow-empty", "-m", "start")
    graphed("project", "add", "graphed", "--repo", str(GRAPHED_REPO))
    graphed("plan", "new", "graph")
    graphed_land({"Cargo.toml": '[package]\nname = "graphed"\n', "src/lib.rs": GRAPHED_LIB,
                  "src/more.rs": "pub fn k() -> u32 {\n    7\n}\n",
                  "tests/calls.rs": "#[test]\nfn new_holds_eight() {\n    assert_eq!(graphed::S::new().n, 8);\n}\n"},
                 "a crate")
    page = WORK / "graphed-page.md"
    page.write_text(GRAPHED_PAGE)
    graphed("page", "put", "design/calls.md", str(page), "--plan", "graph")
    note = WORK / "graphed-note.md"
    note.write_text(GRAPHED_NOTE)
    graphed("note", "put", str(note), "--plan", "graph")
    head = graphed_land({"src/lib.rs": GRAPHED_LIB.replace("pub fn f(x: u32) -> u32 {", "pub fn f(x: u64) -> u64 {")},
                        "f widened")
    GRAPHED_MADE.append(head)
    return head


def code_shown(page, svg=CODE_SVG):
    """What a code graph shows: each box drawn with its text and classes, each box's pills, how many arrows, and how many
    crates and modules its answer has open."""
    return page.evaluate("""(svg) => {
        const board = document.querySelector(svg)?.closest('.reef-app-code');
        const boxes = [...document.querySelectorAll(svg + ' .reef-node, ' + svg + ' .reef-group')].map((b) => [
            [...b.querySelectorAll(':scope > text tspan, :scope > .reef-label tspan, :scope > g > text tspan')]
                .map((t) => t.textContent).join(' ') || b.querySelector('text')?.textContent || '',
            b.getAttribute('class')]);
        const pills = [...document.querySelectorAll(svg + ' .reef-node')].map((b) => [
            b.querySelector('tspan')?.textContent ?? '',
            [...b.querySelectorAll('.reef-code-pill')].map((p) => p.getAttribute('class').split(' ')[1] + ':'
                + p.querySelector('text').textContent)]);
        return {boxes, pills, arrows: document.querySelectorAll(svg + ' .reef-edge').length,
                open: board?.dataset.open ?? null, laid: board?.dataset.layoutMs ?? null,
                count: board?.dataset.boxes ?? null};
    }""", svg)


def code_classes(shown, label):
    """The classes of a code graph's box or frame whose text, past a frame's chevron, starts with a label."""
    return next((c for (t, c) in shown["boxes"] if t.lstrip("▾▸ ").split(" ")[0] == label), "")


def code_frames(shown, kind):
    """The labels of a code graph's open frames of a kind, `crate`, `mod` or an item's."""
    return sorted(t.lstrip("▾▸ ").split(" ")[0] for (t, c) in shown["boxes"]
                  if c.startswith("reef-group") and f"kind-{kind}" in c.split(" "))


def code_nodes(shown, kind):
    """The labels of a code graph's boxes of a kind, drawn closed or as items."""
    return sorted(t.split(" ")[0] for (t, c) in shown["boxes"]
                  if c.startswith("reef-node") and f"kind-{kind}" in c.split(" "))


def wait_code_open(page, frames, svg=CODE_SVG, timeout=15000):
    """Waits for a code graph to draw an answer with as many crates and modules open as asked, and those frames, by label
    and kind, drawn open."""
    try:
        page.wait_for_function("""([svg, frames]) => {
            const board = document.querySelector(svg)?.closest('.reef-app-code');
            if (!board || !document.querySelector(svg + ' .reef-node')) return false;
            const open = [...document.querySelectorAll(svg + ' .reef-group')].map((g) =>
                [g.querySelector(':scope > g > text')?.textContent.replace(/^[▾▸ ]+/, '').trim() ?? '',
                 [...g.classList].find((c) => c.startsWith('kind-'))]);
            return frames.every(([label, kind]) => open.some(([l, k]) => l === label && k === 'kind-' + kind));
        }""", arg=[svg, frames], timeout=timeout)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)


def wait_code_closed(page, kind, label, svg=CODE_SVG, timeout=15000):
    """Waits for a code graph to draw a crate or a module of a label as a closed box."""
    try:
        page.wait_for_function("""([svg, kind, label]) => [...document.querySelectorAll(svg + ' .reef-node.kind-' + kind)]
            .some((b) => b.querySelector('tspan')?.textContent === label)""", arg=[svg, kind, label], timeout=timeout)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)


def wait_code_selected(page, label, svg=CODE_SVG, timeout=15000):
    """Waits for a code graph's selected box to be the one of a label."""
    try:
        page.wait_for_function("([svg, label]) => document.querySelector(svg + ' .reef-node.sel tspan')?.textContent"
                               " === label", arg=[svg, label], timeout=timeout)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)


def code_box(page, label, svg=CODE_SVG):
    """A code graph's box whose first line is a label, as a locator."""
    return page.locator(svg + " .reef-node").filter(
        has=page.locator("tspan", has_text=re.compile("^" + re.escape(label) + "$"))).first


def code_head(page, kind, label, svg=CODE_SVG):
    """The head of a code graph's open frame of a kind and a label, as a locator, which closes it."""
    return page.locator(svg + " .reef-group.kind-" + kind).filter(
        has=page.locator("g.reef-head tspan", has_text=re.compile("^" + re.escape(label) + "$"))
    ).first.locator(":scope > g.reef-head")


def screen_box(page, locator):
    """Where a locator's element sits on screen, rounded: its left, top, width and height."""
    b = locator.bounding_box()
    return [round(b["x"], 1), round(b["y"], 1), round(b["width"], 1), round(b["height"], 1)] if b else None


def show_code(page):
    """Picks Code in the plan bar until the code graph shows in the main area, since a click before the page is live
    does nothing."""
    page.wait_for_selector(".reef-app-bar [data-pane=code]", timeout=20000)
    for _ in range(40):
        if page.query_selector(CODE_MAIN):
            return
        page.click(".reef-app-bar [data-pane=code]")
        page.wait_for_timeout(250)
    page.wait_for_selector(CODE_MAIN, timeout=10000)


# the key the browser keeps C194's code graph under
GRAPHED_KEPT = "reef-app-code:graphed/graph"


def open_graphed_code(page, crates=(), modules=()):
    """Opens C194's plan on its code graph, in the main area, with the crates and modules given open and nothing else:
    every crate closed where none is given."""
    graphed_plan()
    page.goto(URL + GRAPHED)
    page.evaluate("([key, kept]) => localStorage.setItem(key, JSON.stringify(kept))",
                  [GRAPHED_KEPT, {"open": {"crates": list(crates), "modules": list(modules)}}])
    page.goto(URL + GRAPHED)
    show_code(page)
    try:
        page.wait_for_function("(n) => document.querySelector('.reef-app-code')?.dataset.open === n",
                               arg=str(len(crates) + len(modules)), timeout=15000)
    except PlaywrightTimeout:
        pass
    wait_code_closed(page, "crate", "calls")


def c194_items_are_badged_and_open(page):
    """C194: a module's items are badged by the ties naming them, a flagged one marked, and a test as a test; a click
    opens an item's source, its sections and the tests that reach it in its panel, in the light theme and the dark; a
    section opens in the docs beside the graph, and a test opens its module in place with it selected (C203)."""
    open_graphed_code(page, ["crate:#graphed"], ["mod:#graphed"])
    wait_code_open(page, [["graphed", "crate"], ["graphed", "mod"], ["S", "struct"]])
    level = code_shown(page)
    pills = dict((label, kinds) for label, kinds in level["pills"])
    f_class = code_classes(level, "f")
    # `f` opened in its panel
    code_box(page, "f").click()
    item = CODE_MAIN + ' .reef-app-code-item[data-item="src/lib.rs::f"]'
    try:
        page.wait_for_selector(item + " .reef-app-tied-source", timeout=15000)
    except PlaywrightTimeout:
        pass
    panel = page.evaluate("""(item) => {
        const el = document.querySelector(item);
        const rows = (part) => [...(el?.querySelectorAll(`[data-part=${part}] .reef-app-code-row`) ?? [])];
        return {
            title: el?.querySelector('.reef-app-code-title')?.textContent ?? null,
            source: el?.querySelector('.reef-app-tied-source')?.textContent ?? '',
            highlighted: !!el?.querySelector('.reef-app-tied-source .reef-hl'),
            sections: rows('sections').map((r) => [r.querySelector('.reef-app-code-name').textContent,
                                                   r.classList.contains('flagged'), r.dataset.page]),
            tests: rows('tests').map((r) => r.dataset.test),
            edges: [...(el?.querySelectorAll('[data-edges]') ?? [])].map((e) => e.dataset.edges),
        };
    }""", item)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(CODE_MAIN).screenshot(path=str(SHOTS / f"reef-app-c194-item-{theme}.png"))
    page.emulate_media(color_scheme="light")
    # its section opens in the docs beside the graph
    page.click(item + " [data-part=sections] .reef-app-code-open")
    wait_pane_heading(page, "side", "Calls")
    docs = {"panes": panes_state(page), "heading": pane_heading(page, "side")}
    page.screenshot(path=str(SHOTS / "reef-app-c194-section-docs.png"))
    close_side(page)
    # and a test opens its module in place with it selected
    page.click(item + ' [data-part=tests] .reef-app-code-row[data-test="graphed::tests::h_is_eight"] button')
    wait_code_selected(page, "h_is_eight")
    try:
        page.wait_for_selector(CODE_MAIN + ' .reef-app-code-item[data-item="src/lib.rs::tests::h_is_eight"]',
                               timeout=10000)
    except PlaywrightTimeout:
        pass
    shown = code_shown(page)
    opened = {"modules": code_frames(shown, "mod"),
              "selected": page.evaluate("(s) => document.querySelector(s + ' .reef-node.sel tspan')?.textContent",
                                        CODE_SVG),
              "item": page.evaluate("(s) => document.querySelector(s + ' .reef-app-code-item')?.dataset.item",
                                    CODE_MAIN)}
    # Escape lets go of it
    page.locator(CODE_MAIN).press("Escape")
    page.wait_for_timeout(300)
    opened["after escape"] = page.query_selector(CODE_MAIN + " .reef-app-code-item") is None
    check("C194 a module's items are badged by their ties, a flagged one marked, and a test as a test",
          "k-tied:ties 1" in pills.get("f", []) and "k-flagged:⚑ 1" in pills.get("f", [])
          and "flagged" in f_class and "k-tied:ties 1" in pills.get("h", [])
          and not any("k-flagged" in p for p in pills.get("h", [])),
          {"pills": pills, "f": f_class})
    check("C194 a click opens an item's source highlighted, its sections, flagged ones marked, and the tests reaching it",
          panel["title"] == "graphed::f" and "pub fn f(x: u64) -> u64 {" in panel["source"] and panel["highlighted"]
          and panel["sections"] == [["Calling f", True, "design/calls.md"]]
          and panel["tests"] == ["graphed::tests::h_is_eight", "calls::new_holds_eight"]
          and "called by" in panel["edges"],
          panel)
    check("C194 an item's section opens in the docs beside the graph",
          docs["heading"] == "Calls" and docs["panes"]["main"] == "code" and docs["panes"]["side"] == "docs",
          docs)
    check("C194 a test in the panel opens its module in place with it selected, a test, and Escape lets go of it",
          opened["modules"] == ["graphed", "tests"] and opened["selected"] == "h_is_eight"
          and "k-test:test" in dict(shown["pills"]).get("h_is_eight", [])
          and opened["item"] == "src/lib.rs::tests::h_is_eight" and opened["after escape"],
          opened)


def c194_code_moves_to_the_sidebar(page):
    """C194: the code graph moves to the sidebar by the corner button as the other views do, the graph showing in the
    main area, an item selected there splitting the sidebar with its panel below, and the bar's Code swaps it back, as
    open as it was."""
    open_graphed_code(page)
    to_side(page)
    wait_panes(page, "graph", "code")
    wait_code_closed(page, "crate", "graphed", svg=SIDE_CODE_SVG)
    moved = panes_state(page)
    moved["shown"] = code_shown(page, SIDE_CODE_SVG)
    # a crate, then a module, opened there, then an item picked
    code_box(page, "graphed", SIDE_CODE_SVG).click()
    wait_code_open(page, [["graphed", "crate"]], svg=SIDE_CODE_SVG)
    code_box(page, "graphed", SIDE_CODE_SVG).click()
    wait_code_open(page, [["graphed", "mod"], ["S", "struct"]], svg=SIDE_CODE_SVG)
    page.locator(SIDE_CODE + " [data-act=code-fit]").click()
    page.wait_for_timeout(300)
    code_box(page, "h", SIDE_CODE_SVG).click()
    try:
        page.wait_for_selector(SIDE_CODE + ".split > .reef-app-code-item .reef-app-tied-source", timeout=15000)
    except PlaywrightTimeout:
        pass
    split = page.evaluate("(s) => [!!document.querySelector(s + '.split'),"
                          " document.querySelector(s + ' > .reef-app-code-item')?.dataset.item ?? null]", SIDE_CODE)
    page.screenshot(path=str(SHOTS / "reef-app-c194-side.png"))
    # the bar's Code swaps it back, as open as it was, with its item
    page.click(".reef-app-bar [data-pane=code]")
    wait_panes(page, "code", "graph")
    wait_code_open(page, [["graphed", "crate"], ["graphed", "mod"]])
    back = panes_state(page)
    shown = code_shown(page)
    back["crates"], back["modules"] = code_frames(shown, "crate"), code_frames(shown, "mod")
    back["item"] = page.evaluate("(s) => document.querySelector(s + ' .reef-app-code-item')?.dataset.item", CODE_MAIN)
    # the sidebar closed and the graph back, for the checks after
    close_side(page)
    page.click(".reef-app-bar [data-pane=graph]")
    wait_panes(page, "graph", None)
    check("C194 the corner button moves the code graph to the sidebar, the graph showing in the main area",
          moved["main"] == "graph" and moved["side"] == "code" and moved["held"] == ["code"]
          and code_nodes(moved["shown"], "crate") == ["calls", "graphed"],
          moved)
    check("C194 an item picked on the code graph in the sidebar splits it, its panel below",
          split == [True, "src/lib.rs::h"], split)
    check("C194 the bar's Code swaps it back to the main area as open as it was, with its item",
          back["main"] == "code" and back["side"] == "graph" and back["crates"] == ["graphed"]
          and back["modules"] == ["graphed"] and back["item"] == "src/lib.rs::h",
          back)


def c203_crates_and_modules_open_in_place(page):
    """C203: the code graph draws every crate closed; a click opens a crate in place to its modules, kept where it was on
    screen, and a module to its items, the rest of the graph as it was, in the light theme and the dark; a click on an
    open one's head closes it, the graph back as it was."""
    open_graphed_code(page)
    closed = code_shown(page)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(CODE_MAIN).screenshot(path=str(SHOTS / f"reef-app-c203-closed-{theme}.png"))
    page.emulate_media(color_scheme="light")
    # the lib opens in place, its box's corner where it was
    before = screen_box(page, code_box(page, "graphed"))
    code_box(page, "graphed").click()
    wait_code_open(page, [["graphed", "crate"]])
    crate = code_shown(page)
    after = screen_box(page, page.locator(CODE_SVG + " .reef-group.kind-crate").first)
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c203-crate.png"))
    # and its root module to its items
    code_box(page, "graphed").click()
    wait_code_open(page, [["graphed", "crate"], ["graphed", "mod"], ["S", "struct"]])
    module = code_shown(page)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(CODE_MAIN).screenshot(path=str(SHOTS / f"reef-app-c203-module-{theme}.png"))
    page.emulate_media(color_scheme="light")
    # a click on the module's head closes it, then on the crate's
    code_head(page, "mod", "graphed").click()
    wait_code_closed(page, "mod", "graphed")
    module_closed = code_shown(page)
    code_head(page, "crate", "graphed").click()
    wait_code_closed(page, "crate", "graphed")
    crate_closed = code_shown(page)
    kept = page.evaluate("(key) => JSON.parse(localStorage.getItem(key) ?? 'null')", GRAPHED_KEPT)
    boxes = lambda shown: sorted(shown["boxes"])
    check("C203 the code graph draws every crate closed at first, with the arrow between them",
          code_nodes(closed, "crate") == ["calls", "graphed"] and code_frames(closed, "crate") == []
          and closed["arrows"] == 1 and closed["open"] == "0" and "ghost" not in str(closed["boxes"]),
          closed)
    check("C203 a click opens a crate in place to its modules, the other crate as it was, kept where it was on screen",
          code_frames(crate, "crate") == ["graphed"] and code_nodes(crate, "mod") == ["graphed", "more", "tests"]
          and code_nodes(crate, "crate") == ["calls"] and crate["open"] == "1"
          and before is not None and after is not None
          and abs(before[0] - after[0]) <= 2 and abs(before[1] - after[1]) <= 2,
          {"shown": crate, "before": before, "after": after})
    check("C203 a click opens a module in place to its items, its type holding its members, the rest as it was",
          code_frames(module, "mod") == ["graphed"] and "kind-struct" in code_classes(module, "S")
          and "kind-field" in code_classes(module, "n") and "kind-fn" in code_classes(module, "new")
          and code_nodes(module, "mod") == ["more", "tests"] and code_nodes(module, "crate") == ["calls"]
          and module["arrows"] >= 5 and module["laid"] is not None and module["open"] == "2"
          and "ghost" not in str(module["boxes"]),
          module)
    check("C203 a second click closes the module, then the crate, the graph back as it was",
          boxes(module_closed) == boxes(crate) and boxes(crate_closed) == boxes(closed)
          and crate_closed["arrows"] == closed["arrows"]
          and kept is not None and kept.get("open") == {"crates": [], "modules": []},
          {"module closed": module_closed, "crate closed": crate_closed, "kept": kept})


def code_centred(page, label, svg=CODE_SVG):
    """How far a code graph's box of a label sits from its board's middle, across and down, in pixels."""
    return page.evaluate("""([svg, label]) => {
        const board = document.querySelector(svg)?.getBoundingClientRect();
        const box = [...document.querySelectorAll(svg + ' .reef-node')]
            .find((b) => b.querySelector('tspan')?.textContent === label)?.querySelector('rect')?.getBoundingClientRect();
        if (!board || !box) return null;
        return [Math.round(box.x + box.width / 2 - (board.x + board.width / 2)),
                Math.round(box.y + box.height / 2 - (board.y + board.height / 2))];
    }""", [svg, label])


def c203_going_to_an_item_opens_its_way(page):
    """C203: Find opens the crate and module of the item it finds, selected and centred; a test in its panel opens its
    module in place, selected, and an edge's other end opens its module, each closing nothing."""
    open_graphed_code(page)
    # Find, with every crate closed
    search = CODE_MAIN + " .reef-app-code-search"
    page.fill(search, "f")
    page.press(search, "Enter")
    wait_code_selected(page, "f")
    page.mouse.move(2, 2)
    page.wait_for_timeout(300)
    shown = code_shown(page)
    found = {"crates": code_frames(shown, "crate"), "modules": code_frames(shown, "mod"),
             "item": page.evaluate("(s) => document.querySelector(s + ' .reef-app-code-item')?.dataset.item", CODE_MAIN),
             "centred": code_centred(page, "f"), "search": page.input_value(search)}
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c203-found.png"))
    # a test in its panel opens the tests module, nothing closing
    item = CODE_MAIN + ' .reef-app-code-item[data-item="src/lib.rs::f"]'
    try:
        page.wait_for_selector(item + " [data-part=tests] .reef-app-code-row", timeout=15000)
    except PlaywrightTimeout:
        pass
    page.click(item + ' [data-part=tests] .reef-app-code-row[data-test="graphed::tests::h_is_eight"] button')
    wait_code_selected(page, "h_is_eight")
    page.mouse.move(2, 2)
    shown = code_shown(page)
    tested = {"crates": code_frames(shown, "crate"), "modules": code_frames(shown, "mod"),
              "f": "kind-fn" in code_classes(shown, "f"), "centred": code_centred(page, "h_is_eight")}
    # and the test's edge to `h`, then `h`'s to `k` in the closed `more`, open their way
    test_item = CODE_MAIN + ' .reef-app-code-item[data-item="src/lib.rs::tests::h_is_eight"]'
    try:
        page.wait_for_selector(test_item + " [data-edges] .reef-app-code-open", timeout=15000)
    except PlaywrightTimeout:
        pass
    page.locator(test_item + " [data-edges=calls] .reef-app-code-open").filter(has_text="graphed::h").first.click()
    wait_code_selected(page, "h")
    h_item = CODE_MAIN + ' .reef-app-code-item[data-item="src/lib.rs::h"]'
    try:
        page.wait_for_selector(h_item + " [data-edges] .reef-app-code-open", timeout=15000)
    except PlaywrightTimeout:
        pass
    page.locator(h_item + " [data-edges=calls] .reef-app-code-open").filter(has_text="graphed::more::k").first.click()
    wait_code_selected(page, "k")
    page.mouse.move(2, 2)
    page.wait_for_timeout(300)
    shown = code_shown(page)
    edged = {"crates": code_frames(shown, "crate"), "modules": code_frames(shown, "mod"),
             "item": page.evaluate("(s) => document.querySelector(s + ' .reef-app-code-item')?.dataset.item", CODE_MAIN),
             "centred": code_centred(page, "k")}
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c203-edge.png"))
    near = lambda at: at is not None and abs(at[0]) <= 8 and abs(at[1]) <= 8
    check("C203 Find opens the crate and module of the item it finds, selected and centred",
          found["crates"] == ["graphed"] and found["modules"] == ["graphed"] and found["item"] == "src/lib.rs::f"
          and near(found["centred"]) and found["search"] == "",
          found)
    check("C203 a test in the panel opens its module in place, selected and centred, nothing closing",
          tested["crates"] == ["graphed"] and tested["modules"] == ["graphed", "tests"] and tested["f"]
          and near(tested["centred"]),
          tested)
    check("C203 an edge's other end opens its module in place, selected and centred, nothing closing",
          edged["crates"] == ["graphed"] and edged["modules"] == ["graphed", "more", "tests"]
          and edged["item"] == "src/more.rs::k" and near(edged["centred"]),
          edged)


def c203_a_selection_lights_its_arrows(page):
    """C203: a selected item's arrows and the boxes at their ends are drawn full and the rest faded, in the light theme
    and the dark, and letting go of it draws everything full again."""
    open_graphed_code(page, ["crate:#graphed"], ["mod:#graphed"])
    wait_code_open(page, [["graphed", "crate"], ["graphed", "mod"], ["S", "struct"]])
    code_box(page, "h").click()
    wait_code_selected(page, "h")
    # the pointer off the board, so its hover lights nothing
    page.mouse.move(2, 2)
    page.wait_for_timeout(400)
    look = """(svg) => {
        const el = document.querySelector(svg);
        const op = (e) => Number(getComputedStyle(e).opacity);
        const label = (b) => b.querySelector('tspan')?.textContent ?? '';
        return {
            picked: el?.classList.contains('reef-picked') ?? false,
            boxes: Object.fromEntries([...el.querySelectorAll('.reef-node')].map((b) => [label(b), op(b)])),
            frames: Object.fromEntries([...el.querySelectorAll('.reef-group')].map((g) =>
                [g.querySelector(':scope > g > text')?.textContent.replace(/^[▾▸ ]+/, '').trim(),
                 op(g.querySelector(':scope > .reef-frame'))])),
            edges: [...el.querySelectorAll('.reef-edge')].map((e) => [e.classList.contains('hl'), op(e)]),
        };
    }"""
    lit = page.evaluate(look, CODE_SVG)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(CODE_MAIN).screenshot(path=str(SHOTS / f"reef-app-c203-picked-{theme}.png"))
    page.emulate_media(color_scheme="light")
    # Escape lets go of it, and nothing is faded
    page.locator(CODE_MAIN).press("Escape")
    page.wait_for_timeout(400)
    unlit = page.evaluate(look, CODE_SVG)
    full = lambda o: o > 0.99
    boxes, edges = lit["boxes"], lit["edges"]
    check("C203 a selected item's arrows and the boxes at their ends are drawn full, the rest faded",
          lit["picked"] and all(full(boxes.get(b, 0)) for b in ["h", "f", "new", "more", "tests"])
          and boxes.get("calls") == 0.2 and boxes.get("n") == 0.2
          and any(hl for hl, _ in edges) and all(full(o) for hl, o in edges if hl)
          and all(o < 0.2 for hl, o in edges if not hl) and full(lit["frames"].get("S", 0))
          and full(lit["frames"].get("graphed", 0)),
          lit)
    check("C203 letting go of the selection draws the whole graph full again",
          not unlit["picked"] and all(full(o) for o in unlit["boxes"].values())
          and all(full(o) for _, o in unlit["edges"]),
          unlit)


# C203's timing: this repo at HEAD, cloned into the check's work and ingested as project `reefself`, plan `self`
SELF_REPO = WORK / "reefself"
SELF = "/plans/reefself/self"
# how many times the graph is laid out for its figure
LAYOUT_ROUNDS = 10


SELF_MADE = []


def self_ingested(page):
    """This repo cloned at HEAD and ingested as project `reefself` once, then its three largest modules by items read,
    returning what the code graph keeps to open them in their crates, those modules, the commit's sizes, and how long
    the ingest took (C203, C205)."""
    if SELF_MADE:
        return SELF_MADE[0]
    if SELF_REPO.exists():
        shutil.rmtree(SELF_REPO)
    run("git", "clone", "-q", "--local", str(REEF), str(SELF_REPO))
    reef("project", "add", "reefself", "--repo", str(SELF_REPO), cwd=SELF_REPO)
    reef("plan", "new", "self", cwd=SELF_REPO)
    started = time.monotonic()
    reef("code", "ingest", cwd=SELF_REPO)
    ingested = time.monotonic() - started
    print(f"C203 ingested this repo in {ingested:.1f} s")
    page.goto(URL + SELF)
    page.wait_for_selector(".reef-app-bar [data-pane=code]", timeout=20000)
    # every crate open, read as the app reads it, and the three modules with the most items
    largest = page.evaluate("""async () => {
        const read = async (ids) => {
            const answer = await fetch('/app/code-graph', {method: 'POST', headers: {'content-type': 'application/json'},
                body: JSON.stringify({project: 'reefself', plan: 'self', open: ids.join('\\n'), code: false})});
            return answer.json();
        };
        const crates = await read([]);
        const all = await read(crates.nodes.map((node) => node.id));
        const modules = all.nodes.filter((node) => node.kind === 'module');
        modules.sort((a, b) => b.items - a.items);
        const top = modules.slice(0, 3).map((m) => ({id: m.id, path: m.path, items: m.items, crate: all.nodes[m.parent].id}));
        return {top, crates: crates.nodes.length, modules: modules.length,
                items: crates.nodes.reduce((sum, krate) => sum + krate.items, 0)};
    }""")
    top = largest["top"]
    crates = sorted({m["crate"] for m in top})
    kept = {"open": {"crates": crates, "modules": [m["id"] for m in top]}}
    # the answer laid out, saved for `examples/code_layout.rs` to time natively
    answer = page.evaluate("""async (ids) => {
        const answer = await fetch('/app/code-graph', {method: 'POST', headers: {'content-type': 'application/json'},
            body: JSON.stringify({project: 'reefself', plan: 'self', open: ids.join('\\n'), code: false})});
        return answer.text();
    }""", crates + [m["id"] for m in top])
    (WORK / "c203-open.json").write_text(answer)
    SELF_MADE.append((kept, top, largest, ingested))
    return SELF_MADE[0]


def timed_openings(page, kept, label):
    """Opens `reefself`'s code graph afresh LAYOUT_ROUNDS times with what the browser keeps set to `kept`, reading each
    layout's `data-layout-ms` once its answer has every crate and module kept open; returns the figures, sorted, and
    the boxes, arrows, signature rows and lines of code the last one drew (C203, C205, C209)."""
    key = "reef-app-code:reefself/self"
    opened = str(len(kept["open"]["crates"]) + len(kept["open"]["modules"]))
    figures, drawn = [], None
    for _ in range(LAYOUT_ROUNDS):
        # the modules kept open in their crates, and the page opened afresh on them
        page.evaluate("([key, kept]) => localStorage.setItem(key, JSON.stringify(kept))", [key, kept])
        page.goto(URL + SELF)
        show_code(page)
        try:
            page.wait_for_function("(n) => { const b = document.querySelector('.reef-app-code');"
                                   " return b?.dataset.open === n && b?.dataset.layoutMs !== undefined; }",
                                   arg=opened, timeout=60000)
        except PlaywrightTimeout:
            pass
        laid = page.evaluate("(s) => { const b = document.querySelector(s)?.closest('.reef-app-code');"
                             " return b ? [b.dataset.layoutMs, b.dataset.boxes, b.dataset.open,"
                             " document.querySelectorAll(s + ' .reef-edge').length,"
                             " document.querySelectorAll(s + ' .reef-rows .reef-row').length,"
                             " document.querySelectorAll(s + ' .reef-code-line').length] : null; }", CODE_SVG)
        if laid and laid[0] is not None and laid[2] == opened:
            figures.append(float(laid[0]))
            drawn = [int(laid[1]), laid[3], laid[4], laid[5]]
        print(f"{label} laid out: {laid}")
    figures.sort()
    return figures, drawn


def spread(figures):
    """Sorted figures' median, lowest and highest, or None for none."""
    return [figures[len(figures) // 2], figures[0], figures[-1]] if figures else None


def c203_the_largest_modules_open_lay_out(page):
    """C203: this repo's crates, with its three largest modules by their items open in their crates, lay out in the
    code graph, timed as the plan's layout is (`data-layout-ms`) over ten openings, within 100 ms in a release build
    (code-graph-open-ms)."""
    kept, top, largest, ingested = self_ingested(page)
    figures, boxes = timed_openings(page, kept, f"C203 {[m['path'] for m in top]}")
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c203-largest.png"))
    median = figures[len(figures) // 2] if figures else None
    timing = {"code-graph-open-ms": spread(figures),
              "modules": top, "boxes, arrows": boxes[:2] if boxes else None, "rounds": len(figures),
              "ingest-s": round(ingested, 1),
              "crates": largest["crates"], "all modules": largest["modules"], "items": largest["items"],
              "build": "release" if RELEASE else "debug"}
    print("C203 timing:", json.dumps(timing))
    in_time = median is not None and median <= 100 if RELEASE else median is not None
    check("C203 this repo's crates with its three largest modules open lay out in the code graph"
          + (" within 100 ms" if RELEASE else " (timed in a release build alone)"),
          in_time and len(figures) == LAYOUT_ROUNDS, timing)


def code_hits(page):
    """What the Code view's search lists: each row's id, whether a name or a search found it, its kind, its path, and its
    snippet's text and marked words."""
    return page.evaluate("""(main) => [...document.querySelectorAll(main + ' .reef-app-code-hits .reef-app-code-hit')]
        .map((r) => ({id: r.dataset.id, by: r.dataset.found,
                      kind: r.querySelector('.reef-app-code-hit-kind')?.textContent ?? null,
                      path: r.querySelector('.reef-app-code-hit-path')?.textContent ?? null,
                      snippet: r.querySelector('.reef-app-code-hit-snippet')?.textContent ?? null,
                      marks: [...r.querySelectorAll('.reef-app-code-hit-snippet mark')].map((m) => m.textContent)}))""",
                         CODE_MAIN)


def c206_code_search_lists_and_opens(page):
    """C206: the Code view's search lists an item by a word of its doc comment, after the names, with its kind, its path
    and its snippet, the word marked; a click opens it in place, selected and centred; Escape clears the field; and a
    query sharing no word with an item lists it first once its branch's code is embedded."""
    open_graphed_code(page)
    search = CODE_MAIN + " .reef-app-code-search"
    placeholder = page.get_attribute(search, "placeholder")
    # "seven", which only `h`'s doc comment says
    page.fill(search, "seven")
    try:
        page.wait_for_selector(CODE_MAIN + ' .reef-app-code-hit[data-id="src/lib.rs::h"]', timeout=15000)
    except PlaywrightTimeout:
        pass
    listed = code_hits(page)
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c206-listed.png"))
    # a click on it opens it in place, selected and centred, the field cleared and the list closed
    page.click(CODE_MAIN + ' .reef-app-code-hit[data-id="src/lib.rs::h"] button')
    wait_code_selected(page, "h")
    page.mouse.move(2, 2)
    page.wait_for_timeout(300)
    opened = {"item": page.evaluate("(s) => document.querySelector(s + ' .reef-app-code-item')?.dataset.item", CODE_MAIN),
              "centred": code_centred(page, "h"), "search": page.input_value(search), "hits": len(code_hits(page))}
    # Escape clears what was typed, and the list with it
    page.fill(search, "seven")
    try:
        page.wait_for_selector(CODE_MAIN + " .reef-app-code-hit", timeout=15000)
    except PlaywrightTimeout:
        pass
    page.press(search, "Escape")
    page.wait_for_timeout(400)
    escaped = {"search": page.input_value(search), "hits": len(code_hits(page))}
    # a word no item holds, asked again until the branch's code is embedded behind knowledge: bge-small puts `S::new`
    # first for it, where BM25 finds nothing
    meaning = []
    for _ in range(90):
        page.fill(search, "")
        page.fill(search, "constructor")
        page.wait_for_timeout(700)
        meaning = code_hits(page)
        if meaning[:1] and meaning[0]["id"] == "src/lib.rs::S::new":
            break
        page.wait_for_timeout(1000)
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c206-meaning.png"))
    page.press(search, "Escape")
    h = next((hit for hit in listed if hit["id"] == "src/lib.rs::h"), {})
    near = lambda at: at is not None and abs(at[0]) <= 8 and abs(at[1]) <= 8
    check("C206 the Code view's search lists an item by a word of its doc comment, with its kind, path and snippet",
          placeholder == "Find code by name, words or meaning" and listed[:1] == [h] and h.get("by") == "search"
          and h.get("kind") == "fn" and h.get("path") == "graphed::h" and "seven" in (h.get("snippet") or "")
          and h.get("marks") == ["seven"],
          {"placeholder": placeholder, "listed": listed})
    check("C206 a hit clicked opens in place, selected and centred, and the list closes",
          opened["item"] == "src/lib.rs::h" and near(opened["centred"]) and opened["search"] == ""
          and opened["hits"] == 0,
          opened)
    check("C206 Escape clears the Code view's search field and its list",
          escaped == {"search": "", "hits": 0}, escaped)
    check("C206 a word no item holds lists the item it means first once its code is embedded",
          [hit["id"] for hit in meaning[:1]] == ["src/lib.rs::S::new"] and meaning[0]["by"] == "search",
          [(hit["id"], hit["by"]) for hit in meaning])


DRAINED_REPO = WORK / "drained"
DRAINED_MADE = []
# a debug build's model embeds about half a window a second, a release build's some twenty, so either drains over a
# couple of minutes, long enough to be sampled many times
DRAINED_FILES = 9 if RELEASE else 3
DRAINED_FNS = 100 if RELEASE else 20
DRAIN_WORDS = ["ledger", "orchard", "kumquat", "harbor", "lantern", "meadow", "copper", "tundra"]


def embed_panel(key):
    """The selector of one of the embedding page's panels, by its key (C207)."""
    return f'.reef-app-embedding-panel[data-panel="{key}"]'


def drained_module(m):
    """One module of C207's crate: fns that are each a text of their own, so none lends another its vectors, each long
    enough to take the model a while, and every twenty-fifth long enough to cut into two windows."""
    parts = []
    for n in range(DRAINED_FNS):
        k = m * DRAINED_FNS + n
        lines = 40 if n % 25 == 0 else 4
        doc = "".join(f"/// The {DRAIN_WORDS[(k + j) % 8]} tally {j} of batch {k} is weighed against the "
                      f"{DRAIN_WORDS[(k * 3 + j) % 8]} before it is folded in\n" for j in range(lines))
        body = "".join(f"    let step_{j} = xs.iter().map(|x| x * {k + j + 1} + {j}).sum::<u64>();\n" for j in range(6))
        total = " + ".join(f"step_{j}" for j in range(6))
        parts.append(f"{doc}pub fn fold_{k}(xs: &[u64]) -> u64 {{\n{body}    {total}\n}}\n")
    return "\n".join(parts)


def drained(*args):
    """Runs the reef CLI from C207's repo, in its project's plan `drain` where a command takes one."""
    return reef(*args, cwd=DRAINED_REPO)


def drained_plan():
    """C207's project and plan, made once: a node put and searched, so its documents are indexed, then a crate of many
    fns committed, its code ingested and searched, so its branch's index is built and queued to embed."""
    if DRAINED_MADE:
        return
    if DRAINED_REPO.exists():
        shutil.rmtree(DRAINED_REPO)
    DRAINED_REPO.mkdir(parents=True)
    git = lambda *args: run("git", "-C", DRAINED_REPO, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
                            "-c", "init.defaultBranch=main", *args)
    git("init", "-q")
    git("commit", "-q", "--allow-empty", "-m", "start")
    drained("project", "add", "drained", "--repo", str(DRAINED_REPO))
    drained("plan", "new", "drain")
    node = WORK / "drained-node.yaml"
    node.write_text(node_yaml("D1", "D1 Drain the queue"))
    drained("node", "put", str(node), "--plan", "drain")
    drained("search", "drain")
    (DRAINED_REPO / "src").mkdir()
    (DRAINED_REPO / "Cargo.toml").write_text('[package]\nname = "drained"\n')
    (DRAINED_REPO / "src/lib.rs").write_text("".join(f"pub mod m{m};\n" for m in range(DRAINED_FILES)))
    for m in range(DRAINED_FILES):
        (DRAINED_REPO / f"src/m{m}.rs").write_text(drained_module(m))
    git("add", "-A")
    git("commit", "-q", "-m", "a crate of many fns")
    drained("code", "ingest")
    drained("search", "fold", "--in", "code")
    DRAINED_MADE.append(True)


def embedding_tiles(page):
    """The embedding page's tiles as their attributes say them, and the time left as its tile reads (C207)."""
    return page.evaluate("""() => {
        const tile = (key) => document.querySelector(`.reef-app-embedding-tile[data-tile=${key}]`);
        if (!tile('waiting')) return null;
        return {windows: +tile('waiting').dataset.windows, documents: +tile('waiting').dataset.documents,
                rate: +tile('rate').dataset.rate, left: tile('left').dataset.left,
                left_text: tile('left').querySelector('.reef-app-embedding-tile-value').textContent};
    }""")


def embedding_legend(page, key):
    """Each legend item of one of the embedding page's panels: its label and whether it is hidden (C207)."""
    return page.eval_on_selector_all(embed_panel(key) + " .reef-perf-legend-item",
                                     """items => items.map(i => [i.querySelector('.reef-perf-legend').textContent,
                                                                 i.classList.contains('off')])""")


def embedding_ticks(page, key):
    """The time ticks one of the embedding page's panels labels (C207)."""
    return page.eval_on_selector_all(
        embed_panel(key) + " svg text.reef-perf-axis-text[text-anchor=middle]", "ts => ts.map(t => t.textContent)")


def pick_embedding_project(page, name):
    """Picks a project on the embedding page, again until the page holds the pick and its charts show that project
    alone, as a pick before hydration does nothing (C207)."""
    for _ in range(60):
        page.select_option(".reef-app-embedding-project", name)
        page.wait_for_timeout(700)
        picked = page.get_attribute(".reef-app-embedding-bar", "data-project") == name
        labels = [label for label, _ in embedding_legend(page, "windows")]
        if picked and labels and all(label.startswith(f"{name} · ") for label in labels):
            return True
    return False


def c207_embedding_progress_falls_live(page):
    """C207: the front page links the embedding page, which, left open while a repo's code embeds, shows its queue's
    depth falling, its rate and the time left, read again every few seconds, until nothing waits."""
    drained_plan()
    seen = {}
    readings = []
    try:
        # the front page's link opens it
        page.goto(URL + "/")
        page.wait_for_selector(".reef-app-picker-head [data-act=embedding]", timeout=20000)
        page.click(".reef-app-picker-head [data-act=embedding]")
        page.wait_for_selector(".reef-app-embedding-tiles", timeout=20000)
        seen["opened"] = page.url.removeprefix(URL)
        seen["picked"] = pick_embedding_project(page, "drained")
        # then read without reloading, as it reads itself again, until nothing waits
        began = time.monotonic()
        shot = False
        while time.monotonic() - began < 360:
            tiles = embedding_tiles(page)
            if tiles and (not readings or {k: v for k, v in readings[-1].items() if k != "at"} != tiles):
                readings.append(dict(tiles, at=round(time.monotonic() - began, 1)))
            draining = tiles and tiles["windows"] > 0 and tiles["rate"] > 0 and tiles["left"].isdigit()
            fallen = [r["windows"] for r in readings if r["windows"] > 0]
            if draining and not shot and len(set(fallen)) >= 3:
                page.screenshot(path=str(SHOTS / "reef-app-c207-draining.png"), full_page=True)
                shot = True
            if tiles and tiles["windows"] == 0 and any(r["windows"] > 0 for r in readings):
                break
            page.wait_for_timeout(1000)
        seen["url after"] = page.url.removeprefix(URL)
        seen["legend"] = embedding_legend(page, "windows")
        page.screenshot(path=str(SHOTS / "reef-app-c207-drained.png"), full_page=True)
        page.emulate_media(color_scheme="dark")
        page.screenshot(path=str(SHOTS / "reef-app-c207-dark.png"), full_page=True)
        page.emulate_media(color_scheme="light")
    except Exception as error:
        seen["error"] = repr(error)
    seen["readings"] = readings
    waiting = [r["windows"] for r in readings if r["windows"] > 0]
    # a first sample may estimate some windows, so only the run as a whole must fall
    falling = len(set(waiting)) >= 2 and waiting[-1] < waiting[0]
    check("C207 the front page's Embedding link opens the embedding page",
          "error" not in seen and seen.get("opened") == "/embedding", seen.get("opened"))
    check("C207 while a repo's code embeds, the page left open shows its queue's depth falling, its rate and the "
          "time left, read again live",
          "error" not in seen and seen.get("picked") and falling and seen.get("url after") == "/embedding"
          and any(r["rate"] > 0 and r["windows"] > 0 for r in readings)
          and any(r["left"].isdigit() and r["windows"] > 0 and r["left_text"] not in ("Done", "—") for r in readings)
          and any(label == "drained · code" for label, _ in seen.get("legend", [])),
          seen)
    check("C207 once nothing waits the page says the queue is done",
          bool(readings) and readings[-1]["windows"] == 0 and readings[-1]["left"] == "done"
          and readings[-1]["left_text"] == "Done",
          readings[-1:])


def c207_charts_hover_hide_and_zoom(page):
    """C207: each of the embedding page's charts names every shown series' figure under the pointer, hides a series by
    its legend, and a drag across one zooms every panel to the times it covered, which Reset undoes; each range from
    15 minutes to 24 hours is picked and drawn."""
    drained_plan()
    seen = {}
    panels = ["windows", "documents", "rate", "batch"]
    try:
        page.goto(URL + "/embedding")
        pick_embedding_project(page, "drained")
        plot = embed_panel("windows") + " rect.reef-perf-plot"
        page.wait_for_selector(plot, timeout=20000)
        box = page.locator(plot).bounding_box()
        y = box["y"] + box["height"] / 2

        def tip_rows():
            """The tooltip's rows: each series' name and figure."""
            return page.eval_on_selector_all(".reef-app-embedding-tip .reef-tip-row", """rows => rows.map(r =>
                [r.querySelector('.reef-tip-name').textContent, r.querySelector('.reef-tip-val').textContent])""")

        def hover_at(fraction):
            """Moves the pointer over the plot until the tooltip shows, answering its rows and the crosshairs drawn."""
            for _ in range(40):
                page.mouse.move(box["x"] + 2, box["y"] - 20)
                page.mouse.move(box["x"] + box["width"] * fraction, y, steps=3)
                try:
                    page.wait_for_selector(".reef-app-embedding-tip", timeout=500)
                    break
                except PlaywrightTimeout:
                    pass
            return tip_rows(), page.locator(embed_panel("windows") + " .reef-perf-overlay .reef-perf-cross").count()

        # the pointer over the plot: a crosshair, and every series the legend shows named with its figure
        legend = embedding_legend(page, "windows")
        rows, crosses = hover_at(0.5)
        page.screenshot(path=str(SHOTS / "reef-app-c207-hover.png"), full_page=True)
        seen["hover"] = {"legend": legend, "rows": rows, "crosses": crosses,
                         "picked": page.eval_on_selector(".reef-app-embedding-project", "s => s.value"),
                         "head": page.text_content(".reef-app-embedding-tip .reef-tip-head")}
        # a click on the first legend item shows it alone, its line alone drawn, the tooltip naming it alone
        page.click(embed_panel("windows") + ' .reef-perf-legend-item[data-series="0"]')
        page.wait_for_timeout(400)
        alone = embedding_legend(page, "windows")
        lines = page.locator(embed_panel("windows") + " path.reef-series-line").evaluate_all(
            "ps => [...new Set(ps.map(p => p.dataset.series))]")
        rows_alone, _ = hover_at(0.5)
        others = embedding_legend(page, "documents")
        seen["legend"] = {"alone": alone, "lines": lines, "rows": rows_alone, "other panel": others}
        # and again shows them all
        page.click(embed_panel("windows") + ' .reef-perf-legend-item[data-series="0"]')
        page.wait_for_timeout(400)
        seen["legend"]["again"] = embedding_legend(page, "windows")
        # a drag across the newest minutes, where the drain is, zooms every panel, read again for its times
        before = embedding_ticks(page, "windows")
        page.mouse.move(box["x"] + box["width"] * 0.8, y)
        page.mouse.down()
        page.mouse.move(box["x"] + box["width"] * 0.99, y, steps=8)
        page.mouse.up()
        page.wait_for_selector(".reef-app-embedding-zoomed", timeout=10000)
        page.wait_for_function("() => document.querySelectorAll('[data-chart-act=reset]').length === 4", timeout=10000)
        page.wait_for_timeout(1500)
        page.screenshot(path=str(SHOTS / "reef-app-c207-zoomed.png"), full_page=True)
        seen["zoom"] = {"said": page.text_content(".reef-app-embedding-zoomed"), "before": before,
                        "after": embedding_ticks(page, "windows"),
                        "resets": page.locator("[data-chart-act=reset]").count(),
                        "pressed": page.locator(".reef-app-embedding-span.on").count()}
        # Reset on a chart goes back to the range picked
        page.click(embed_panel("rate") + " [data-chart-act=reset]")
        page.wait_for_selector(".reef-app-embedding-zoomed", state="detached", timeout=10000)
        seen["zoom"]["reset"] = {"resets": page.locator("[data-chart-act=reset]").count(),
                                 "pressed": page.locator(".reef-app-embedding-span.on").get_attribute("data-span")}
        # each range picked is pressed and drawn, its ticks spaced to suit it
        seen["ranges"] = {}
        for minutes in [60, 180, 360, 720, 1440, 15]:
            page.click(f'.reef-app-embedding-span[data-span="{minutes}"]')
            page.wait_for_selector(f'.reef-app-embedding-span.on[data-span="{minutes}"]', timeout=10000)
            page.wait_for_timeout(1200)
            seen["ranges"][minutes] = {panel: embedding_ticks(page, panel) for panel in ["windows"]}
            if minutes == 1440:
                page.screenshot(path=str(SHOTS / "reef-app-c207-day.png"), full_page=True)
        seen["panels"] = [page.locator(embed_panel(panel) + " svg.reef-perf-chart").count() for panel in panels]
    except Exception as error:
        seen["error"] = repr(error)
    hover = seen.get("hover", {})
    shown = [label for label, off in hover.get("legend", []) if not off]
    check("C207 the pointer over a chart draws a crosshair and names every shown series' figure at its time",
          "error" not in seen and len(shown) >= 2 and [name for name, _ in hover.get("rows", [])] == shown
          and hover.get("picked") == "drained"
          and all(value for _, value in hover.get("rows", [])) and hover.get("crosses") == 1
          and (hover.get("head") or "").endswith(" UTC"),
          hover)
    legend = seen.get("legend", {})
    check("C207 a legend click shows its series alone, hiding the rest in that chart alone, and again shows them all",
          "error" not in seen and [off for _, off in legend.get("alone", [])][:1] == [False]
          and all(off for _, off in legend.get("alone", [])[1:]) and legend.get("lines") == ["0"]
          and len(legend.get("rows", [])) == 1 and not any(off for _, off in legend.get("other panel", []))
          and not any(off for _, off in legend.get("again", [])),
          legend)
    zoom = seen.get("zoom", {})
    check("C207 a drag across a chart zooms every panel to its times, and Reset goes back to the range picked",
          "error" not in seen and (zoom.get("said") or "").startswith("Zoomed to") and zoom.get("resets") == 4
          and zoom.get("pressed") == 0 and zoom.get("after") != zoom.get("before")
          and zoom.get("reset", {}) == {"resets": 0, "pressed": "15"},
          zoom)
    ranges = seen.get("ranges", {})
    check("C207 each range from 15 minutes to 24 hours is picked and drawn with its own ticks",
          "error" not in seen and len(ranges) == 6
          and all(2 <= len(r["windows"]) <= 7 for r in ranges.values())
          and len({tuple(r["windows"]) for r in ranges.values()}) == 6 and seen.get("panels") == [1, 1, 1, 1],
          {"ranges": ranges, "panels": seen.get("panels")})


def c205_signatures_drawn_lay_out(page):
    """C205: this repo's crates, with its three largest modules open in their crates, lay out within 100 ms in a release
    build with each fn's signature drawn under its pills, timed as C203 times them, beside the same with signatures
    hidden, ten openings each (code-graph-open-ms)."""
    kept, top, largest, _ = self_ingested(page)
    hidden, bare = timed_openings(page, {**kept, "hide_signatures": True}, "C205 signatures hidden")
    drawn, signed = timed_openings(page, {**kept, "hide_signatures": False}, "C205 signatures drawn")
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c205-largest.png"))
    timing = {"hidden": spread(hidden), "drawn": spread(drawn),
              "boxes, arrows, rows hidden": bare, "boxes, arrows, rows drawn": signed,
              "rounds": [len(hidden), len(drawn)], "modules": [m["path"] for m in top],
              "items": largest["items"], "build": "release" if RELEASE else "debug"}
    print("C205 timing:", json.dumps(timing))
    median = drawn[len(drawn) // 2] if drawn else None
    in_time = median is not None and median <= 100 if RELEASE else median is not None
    check("C205 this repo's crates with its three largest modules open lay out with signatures drawn"
          + (" within 100 ms" if RELEASE else " (timed in a release build alone)"),
          in_time and len(drawn) == LAYOUT_ROUNDS and len(hidden) == LAYOUT_ROUNDS
          and bool(signed) and signed[2] > 0 and bool(bare) and bare[2] == 0,
          timing)


# C205's project, `signed`: a repo of its own holding a crate whose fns are async, const, unsafe, plain with a type too
# long for its box, and a method of a struct, its code ingested, in its plan `sig`
SIGNED_LIB = """/// Fetches a page
pub async fn fetch(url: &str, tries: u32) -> Result<Vec<u8>, String> {
    let _ = (url, tries);
    Ok(Vec::new())
}

/// A width known while compiling
pub const fn width() -> usize {
    3
}

/// Reads a byte through a pointer
///
/// # Safety
///
/// The pointer must be valid.
pub unsafe fn raw(p: *const u8) -> u8 {
    unsafe { *p }
}

/// Clears a map and counts what came with it
pub fn merge(mut into: std::collections::HashMap<String, std::collections::BTreeMap<u64, Vec<(String, Option<u32>)>>>, from: Vec<u64>) -> usize {
    into.clear();
    from.len()
}

pub struct S {
    pub n: u8,
}

impl S {
    pub fn get(&self, at: usize) -> Option<u8> {
        (at == 0).then_some(self.n)
    }
}
"""
SIGNED_LONG = ("mut into: std::collections::HashMap<String, std::collections::BTreeMap<u64, "
               "Vec<(String, Option<u32>)>>>")
SIGNED_REPO = WORK / "signed"
SIGNED_MADE = []
SIGNED = "/plans/signed/sig"
SIGNED_KEPT = "reef-app-code:signed/sig"


def signed_plan():
    """C205's project and plan, made once: the crate committed and its code ingested."""
    if SIGNED_MADE:
        return
    if SIGNED_REPO.exists():
        shutil.rmtree(SIGNED_REPO)
    SIGNED_REPO.mkdir(parents=True)
    git = lambda *args: run("git", "-C", SIGNED_REPO, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
                            "-c", "init.defaultBranch=main", *args)
    git("init", "-q")
    git("commit", "-q", "--allow-empty", "-m", "start")
    reef("project", "add", "signed", "--repo", str(SIGNED_REPO), cwd=SIGNED_REPO)
    reef("plan", "new", "sig", cwd=SIGNED_REPO)
    (SIGNED_REPO / "src").mkdir()
    (SIGNED_REPO / "Cargo.toml").write_text('[package]\nname = "signed"\n')
    (SIGNED_REPO / "src/lib.rs").write_text(SIGNED_LIB)
    git("add", "-A")
    git("commit", "-q", "-m", "a crate")
    reef("code", "ingest", cwd=SIGNED_REPO)
    SIGNED_MADE.append(True)


def signed_boxes(page):
    """Each fn's box on C205's code graph, by its label: each row's whole text from its tooltip and its text as drawn,
    its pills, and its height."""
    return page.evaluate("""(svg) => Object.fromEntries([...document.querySelectorAll(svg + ' .reef-node')].map((b) => [
        b.querySelector('.reef-label tspan')?.textContent ?? '',
        {rows: [...b.querySelectorAll('.reef-rows .reef-row')].map((r) => [r.querySelector('title')?.textContent ?? '',
                [...r.querySelectorAll('tspan')].map((t) => t.textContent).join('')]),
         pills: [...b.querySelectorAll('.reef-code-pill text')].map((t) => t.textContent),
         h: parseFloat(b.querySelector('.reef-box')?.getAttribute('height') ?? '0')}]))""", CODE_SVG)


def signatures_toggle(page, pressed):
    """Clicks the code graph's Signatures toggle until it reads pressed or not as asked, since a click before the page
    is live does nothing, then waits for the rows to show or go."""
    toggle = CODE_MAIN + " .reef-app-code-bar [data-act=code-signatures]"
    for _ in range(40):
        if page.get_attribute(toggle, "aria-pressed") == str(pressed).lower():
            break
        page.click(toggle)
        page.wait_for_timeout(250)
    try:
        page.wait_for_function("([svg, shown]) => !!document.querySelector(svg + ' .reef-rows') === shown",
                               arg=[CODE_SVG, pressed], timeout=10000)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)


def c205_fn_boxes_list_their_signatures(page):
    """C205: each fn's box lists its params' names and types and its return type under its pills, a type too long for
    its box cut with an ellipsis and shown whole on hover; an async, const or unsafe fn is marked by a pill, and an
    async fn's panel heading says so; the bar's Signatures toggle hides every row, which stays so across a reload,
    and shows them again."""
    signed_plan()
    page.goto(URL + SIGNED)
    page.evaluate("([key, kept]) => localStorage.setItem(key, JSON.stringify(kept))",
                  [SIGNED_KEPT, {"open": {"crates": ["crate:#signed"], "modules": ["mod:#signed"]}}])
    page.goto(URL + SIGNED)
    show_code(page)
    wait_code_open(page, [["signed", "crate"], ["signed", "mod"], ["S", "struct"]])
    boxes = signed_boxes(page)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(CODE_MAIN).screenshot(path=str(SHOTS / f"reef-app-c205-signatures-{theme}.png"))
    page.emulate_media(color_scheme="light")
    wholes = lambda label: [whole for whole, _ in boxes.get(label, {}).get("rows", [])]
    merged = boxes.get("merge", {}).get("rows", [])
    # the async fn opened in its panel, its heading marked
    code_box(page, "fetch").click()
    item = CODE_MAIN + ' .reef-app-code-item[data-item="src/lib.rs::fetch"]'
    try:
        page.wait_for_selector(item + " .reef-app-code-head .reef-app-code-mark", timeout=15000)
    except PlaywrightTimeout:
        pass
    heading = page.evaluate("""(item) => [...document.querySelectorAll(item + ' .reef-app-code-head .reef-app-code-mark')]
        .map((m) => m.textContent)""", item)
    page.locator(item).screenshot(path=str(SHOTS / "reef-app-c205-async-panel.png"))
    page.locator(CODE_MAIN).press("Escape")
    page.wait_for_timeout(300)
    # the toggle hides every row, across a reload, and shows them again
    signatures_toggle(page, False)
    hidden = signed_boxes(page)
    page.goto(URL + SIGNED)
    show_code(page)
    wait_code_open(page, [["signed", "crate"], ["signed", "mod"], ["S", "struct"]])
    reloaded = {"boxes": signed_boxes(page),
                "pressed": page.get_attribute(CODE_MAIN + " [data-act=code-signatures]", "aria-pressed"),
                "kept": page.evaluate("(key) => JSON.parse(localStorage.getItem(key) ?? '{}').hide_signatures ?? null",
                                      SIGNED_KEPT)}
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c205-hidden.png"))
    signatures_toggle(page, True)
    shown = signed_boxes(page)
    check("C205 each fn's box lists its params' names and types and its return type under its pills",
          wholes("fetch") == ["url: &str", "tries: u32", "→ Result<Vec<u8>, String>"]
          and wholes("width") == ["→ usize"] and wholes("raw") == ["p: *const u8", "→ u8"]
          and wholes("get") == ["&self", "at: usize", "→ Option<u8>"]
          and [drawn for _, drawn in boxes.get("fetch", {}).get("rows", [])] == wholes("fetch"),
          boxes)
    check("C205 a type too long for its box is cut with an ellipsis and shown whole on hover",
          [whole for whole, _ in merged] == [SIGNED_LONG, "from: Vec<u64>", "→ usize"]
          and merged[0][1].endswith("…") and len(merged[0][1]) < len(SIGNED_LONG)
          and SIGNED_LONG.startswith(merged[0][1][:-1]),
          merged)
    check("C205 an async, const or unsafe fn is marked by a pill, and an async fn's panel heading says so",
          boxes.get("fetch", {}).get("pills", [])[:1] == ["async"]
          and boxes.get("width", {}).get("pills", [])[:1] == ["const"]
          and boxes.get("raw", {}).get("pills", [])[:1] == ["unsafe"]
          and not any(p in ("async", "const", "unsafe") for p in boxes.get("merge", {}).get("pills", []))
          and heading == ["async"],
          {"pills": {label: b["pills"] for label, b in boxes.items()}, "heading": heading})
    check("C205 the Signatures toggle hides every row, shorter boxes, across a reload, and shows them again",
          all(not b["rows"] for b in hidden.values())
          and hidden.get("fetch", {}).get("h", 0) < boxes.get("fetch", {}).get("h", 0)
          and all(not b["rows"] for b in reloaded["boxes"].values())
          and reloaded["pressed"] == "false" and reloaded["kept"] is True
          and wholes("fetch") == [whole for whole, _ in shown.get("fetch", {}).get("rows", [])],
          {"hidden": hidden, "reloaded": reloaded, "shown": shown})


# C209's project, `inlined`: a repo of its own holding a crate whose `start`, after three lines of doc comments, calls
# `helper` on its lines 5 and 6 and `other` on line 7, and whose `other` is declared under an attribute, in its plan
# `inl`
INLINED_LIB = """/// Starts it
///
/// Two calls to `helper`, then one to `other`
pub fn start() -> u32 {
    let a = helper(1);
    let b = helper(2);
    a + other(b)
}

/// Helps it
pub fn helper(n: u32) -> u32 {
    n + 1
}

/// Doubles it, "twice"
#[inline]
pub fn other(n: u32) -> u32 {
    n * 2
}
"""
INLINED_REPO = WORK / "inlined"
INLINED_MADE = []
INLINED = "/plans/inlined/inl"
INLINED_KEPT = "reef-app-code:inlined/inl"


def inlined_plan():
    """C209's project and plan, made once: the crate committed and its code ingested."""
    if INLINED_MADE:
        return
    if INLINED_REPO.exists():
        shutil.rmtree(INLINED_REPO)
    INLINED_REPO.mkdir(parents=True)
    git = lambda *args: run("git", "-C", INLINED_REPO, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
                            "-c", "init.defaultBranch=main", *args)
    git("init", "-q")
    git("commit", "-q", "--allow-empty", "-m", "start")
    reef("project", "add", "inlined", "--repo", str(INLINED_REPO), cwd=INLINED_REPO)
    reef("plan", "new", "inl", cwd=INLINED_REPO)
    (INLINED_REPO / "src").mkdir()
    (INLINED_REPO / "Cargo.toml").write_text('[package]\nname = "inlined"\n')
    (INLINED_REPO / "src/lib.rs").write_text(INLINED_LIB)
    git("add", "-A")
    git("commit", "-q", "-m", "a crate")
    reef("code", "ingest", cwd=INLINED_REPO)
    INLINED_MADE.append(True)


def inline_toggle(page, pressed):
    """Clicks the code graph's Code toggle until it reads pressed or not as asked, since a click before the page is
    live does nothing, then waits for fns' code to show or go (C209)."""
    toggle = CODE_MAIN + " .reef-app-code-bar [data-act=code-inline]"
    for _ in range(40):
        if page.get_attribute(toggle, "aria-pressed") == str(pressed).lower():
            break
        page.click(toggle)
        page.wait_for_timeout(250)
    try:
        page.wait_for_function("([svg, shown]) => !!document.querySelector(svg + ' .reef-code') === shown",
                               arg=[CODE_SVG, pressed], timeout=15000)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)


def inlined_drawn(page):
    """What C209's code graph draws: each fn's box by its label, where it is, its size and each line of its code, its
    number, the line its text gives and the middle of its line, its runs' classes and texts, and each arrow, its two
    boxes by their labels, the line it says it leaves from, and its first and last points."""
    return page.evaluate(r"""(svg) => {
        const boxes = {};
        const labels = {};
        for (const b of document.querySelectorAll(svg + ' .reef-node')) {
            const label = b.querySelector('.reef-label tspan')?.textContent ?? '';
            labels[b.dataset.item] = label;
            const at = (b.getAttribute('transform') ?? '').match(/translate\(([-\d.]+),([-\d.]+)\)/);
            const rect = b.querySelector('.reef-box');
            const lines = [...b.querySelectorAll('.reef-code-line')].map((t) => ({
                line: t.dataset.line, y: parseFloat(t.getAttribute('y')),
                runs: [...t.querySelectorAll('tspan')].map((s) => [s.getAttribute('class'), s.textContent])}));
            const numbers = [...b.querySelectorAll('.reef-code-no')].map((t) => t.textContent);
            boxes[label] = {x: at ? parseFloat(at[1]) : null, y: at ? parseFloat(at[2]) : null,
                            w: parseFloat(rect?.getAttribute('width') ?? '0'),
                            h: parseFloat(rect?.getAttribute('height') ?? '0'),
                            numbers, lines, rows: b.querySelectorAll('.reef-rows .reef-row').length};
        }
        const arrows = [...document.querySelectorAll(svg + ' path.reef-edge')].map((p) => {
            const points = [...(p.getAttribute('d') ?? '').matchAll(/(-?[\d.]+),(-?[\d.]+)/g)]
                .map((m) => [parseFloat(m[1]), parseFloat(m[2])]);
            return {from: labels[p.dataset.from], to: labels[p.dataset.to], line: p.dataset.line ?? null,
                    first: points[0], last: points[points.length - 1]};
        });
        return {boxes, arrows};
    }""", CODE_SVG)


def c209_code_inlined_draws_each_call_from_its_line(page):
    """C209: with the bar's Code pressed, each fn's box draws its source under its pills, highlighted, each line numbered
    as its file numbers it, in the light theme and the dark; each call's arrow leaves its box's side level with the
    line of the call, two calls on two lines drawing two arrows, and enters its callee's side level with the line
    declaring it; the choice stays across a reload, and unpressed the boxes list their signatures again."""
    inlined_plan()
    page.goto(URL + INLINED)
    page.evaluate("([key, kept]) => localStorage.setItem(key, JSON.stringify(kept))",
                  [INLINED_KEPT, {"open": {"crates": ["crate:#inlined"], "modules": ["mod:#inlined"]}}])
    page.goto(URL + INLINED)
    show_code(page)
    wait_code_open(page, [["inlined", "crate"], ["inlined", "mod"]])
    before = inlined_drawn(page)
    inline_toggle(page, True)
    drawn = inlined_drawn(page)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(CODE_MAIN).screenshot(path=str(SHOTS / f"reef-app-c209-code-{theme}.png"))
    page.emulate_media(color_scheme="light")
    boxes, arrows = drawn["boxes"], drawn["arrows"]
    start, helper, other = (boxes.get(name, {}) for name in ("start", "helper", "other"))
    texts = lambda box: ["".join(text for _, text in line["runs"]) for line in box.get("lines", [])]
    classed = lambda box, at: box.get("lines", [{}] * (at + 1))[at].get("runs", []) if len(box.get("lines", [])) > at else []
    # each line's middle on screen, in the board's own units, by the number its file gives it
    middle = lambda box, number: next((box["y"] + line["y"] - 3.5 for line in box.get("lines", [])
                                       if line["line"] == str(number)), None)
    on_side = lambda box, x: abs(x - box["x"]) < 0.6 or abs(x - (box["x"] + box["w"])) < 0.6
    calls = lambda to: sorted((a for a in arrows if a["from"] == "start" and a["to"] == to),
                              key=lambda a: a["line"] or "")
    to_helper, to_other = calls("helper"), calls("other")
    left = lambda arrow, box, number: (arrow.get("first") and on_side(box, arrow["first"][0])
                                       and abs(arrow["first"][1] - middle(box, number)) < 0.6)
    entered = lambda arrow, box, number: (arrow.get("last") and on_side(box, arrow["last"][0])
                                          and abs(arrow["last"][1] - middle(box, number)) < 0.6)
    check("C209 with code inlined, each fn's box draws its source, highlighted and numbered as its file",
          start.get("numbers") == [str(n) for n in range(1, 9)]
          and helper.get("numbers") == [str(n) for n in range(10, 14)]
          and other.get("numbers") == [str(n) for n in range(15, 20)]
          and texts(start)[:1] == ["/// Starts it"] and texts(start)[3] == "pub fn start() -> u32 {"
          and texts(start)[4] == "    let a = helper(1);"
          and ["k-comment", "/// Starts it"] in classed(start, 0)
          and ["k-keyword", "fn"] in classed(start, 3) and ["k-title", "start"] in classed(start, 3)
          and classed(other, 0) == [["k-comment", '/// Doubles it, "twice"']]
          and all(box.get("rows") == 0 for box in (start, helper, other))
          and start.get("h", 0) > before["boxes"].get("start", {}).get("h", 0),
          {"start": start, "helper": helper, "other": other})
    check("C209 each call's arrow leaves its box from the line of the call, two calls on two lines drawing two arrows,"
          " and enters its callee at its signature",
          [a["line"] for a in to_helper] == ["5", "6"] and [a["line"] for a in to_other] == ["7"]
          and all(left(a, start, int(a["line"])) for a in to_helper + to_other)
          and to_helper[0]["first"][1] != to_helper[1]["first"][1]
          and all(entered(a, helper, 11) for a in to_helper) and all(entered(a, other, 17) for a in to_other),
          {"arrows": arrows, "before": before["arrows"]})
    # the choice stays across a reload, and unpressed the boxes list their signatures again
    page.goto(URL + INLINED)
    show_code(page)
    wait_code_open(page, [["inlined", "crate"], ["inlined", "mod"]])
    try:
        page.wait_for_selector(CODE_SVG + " .reef-code", timeout=15000)
    except PlaywrightTimeout:
        pass
    reloaded = {"pressed": page.get_attribute(CODE_MAIN + " [data-act=code-inline]", "aria-pressed"),
                "kept": page.evaluate("(key) => JSON.parse(localStorage.getItem(key) ?? '{}').inline_code ?? null",
                                      INLINED_KEPT),
                "numbers": inlined_drawn(page)["boxes"].get("start", {}).get("numbers")}
    inline_toggle(page, False)
    after = inlined_drawn(page)
    check("C209 the Code toggle stays pressed across a reload, and unpressed draws signatures and box-to-box arrows again",
          reloaded["pressed"] == "true" and reloaded["kept"] is True and reloaded["numbers"] == start.get("numbers")
          and all(not b["lines"] for b in after["boxes"].values())
          and after["boxes"].get("start", {}).get("rows", 0) > 0
          and all(a["line"] is None for a in after["arrows"])
          and len([a for a in after["arrows"] if a["from"] == "start" and a["to"] == "helper"]) == 1,
          {"reloaded": reloaded, "after": after})


VALUED_LIB = """pub fn store(conf: &Conf) -> Conf {
    check(conf);
    conf.clone()
}
pub fn check(c: &Conf) {}
#[derive(Clone)]
pub struct Conf;
"""
VALUED_MAIN = """use lib::{store, Conf};
fn main() {
    let conf = Conf;
    run(&conf);
}
fn run(conf: &Conf) {
    let kept = store(conf);
    show(&kept);
}
fn show(c: &Conf) {}
"""
VALUED_REPO = WORK / "valued"
VALUED_MADE = []
VALUED = "/plans/valued/val"
VALUED_KEPT = "reef-app-code:valued/val"
VALUED_RUN = "app/src/main.rs::run"


def valued_plan():
    """C210's project and plan, made once: a binary passing a value into a library crate, which gives it back, committed
    and its code ingested."""
    if VALUED_MADE:
        return
    if VALUED_REPO.exists():
        shutil.rmtree(VALUED_REPO)
    VALUED_REPO.mkdir(parents=True)
    git = lambda *args: run("git", "-C", VALUED_REPO, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
                            "-c", "init.defaultBranch=main", *args)
    git("init", "-q")
    git("commit", "-q", "--allow-empty", "-m", "start")
    reef("project", "add", "valued", "--repo", str(VALUED_REPO), cwd=VALUED_REPO)
    reef("plan", "new", "val", cwd=VALUED_REPO)
    files = {"Cargo.toml": '[workspace]\nmembers = ["app", "lib"]\n',
             "lib/Cargo.toml": '[package]\nname = "lib"\n', "lib/src/lib.rs": VALUED_LIB,
             "app/Cargo.toml": '[package]\nname = "app"\n\n[dependencies]\nlib = { path = "../lib" }\n',
             "app/src/main.rs": VALUED_MAIN}
    for path, text in files.items():
        (VALUED_REPO / path).parent.mkdir(parents=True, exist_ok=True)
        (VALUED_REPO / path).write_text(text)
    git("add", "-A")
    git("commit", "-q", "-m", "two crates")
    reef("code", "ingest", cwd=VALUED_REPO)
    VALUED_MADE.append(True)


def value_drawn(page):
    """What a value's graph draws (C210): each arrow's label with its two boxes by their labels, and each box's lit lines
    and lit bands, by the numbers its file gives them."""
    return page.evaluate(r"""(svg) => {
        const labels = {};
        const lit = {};
        for (const b of document.querySelectorAll(svg + ' .reef-node')) {
            const label = b.querySelector('.reef-label tspan')?.textContent ?? '';
            labels[b.dataset.item] = label;
            lit[label] = {lines: [...b.querySelectorAll('.reef-code-line.lit')].map((t) => Number(t.dataset.line)),
                          bands: [...b.querySelectorAll('rect.reef-code-lit')].map((r) => Number(r.dataset.line))};
        }
        const arrows = [...document.querySelectorAll(svg + ' text.reef-edge-label')].map((t) => {
            const path = document.querySelector(svg + ` path.reef-edge[data-edge="${t.dataset.edge}"]`);
            return [labels[path?.dataset.from], labels[path?.dataset.to], t.textContent];
        }).sort();
        const board = document.querySelector(svg)?.closest('.reef-app-code');
        return {arrows, lit, value: board?.dataset.value ?? null, calls: board?.dataset.calls ?? null};
    }""", CODE_SVG)


def c210_a_value_followed_through_its_calls(page):
    """C210: a fn's panel lists its params and lets, and a click on one draws every fn the value is passed to across
    crates, each arrow named by the param it becomes, and back where a fn gives it back into a let, in the light theme
    and the dark; with code inlined, each line that reads the value is lit."""
    valued_plan()
    page.goto(URL + VALUED)
    page.evaluate("([key, kept]) => localStorage.setItem(key, JSON.stringify(kept))",
                  [VALUED_KEPT, {"open": {"crates": ["crate:app#app", "crate:lib#lib"],
                                          "modules": ["mod:app#app", "mod:lib#lib"]}}])
    page.goto(URL + VALUED)
    show_code(page)
    wait_code_open(page, [["app", "crate"], ["lib", "crate"]])
    # `run` selected, its panel's Values lists its param and its let
    code_box(page, "run").locator("tspan").first.click()
    value = CODE_MAIN + " .reef-app-code-item [data-part=values]"
    try:
        page.wait_for_selector(value + " [data-act=value-from]", timeout=15000)
    except PlaywrightTimeout:
        pass
    offered = page.evaluate("(s) => [...document.querySelectorAll(s + ' li[data-value]')].map((l) => l.dataset.value)",
                            value)
    page.click(value + " li[data-value=conf] [data-act=value-from]")
    try:
        page.wait_for_function("""(svg) => { const b = document.querySelector(svg)?.closest('.reef-app-code');
            return b?.dataset.value === 'conf' && document.querySelectorAll(svg + ' text.reef-edge-label').length >= 4; }""",
                               arg=CODE_SVG, timeout=20000)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)
    chain = value_drawn(page)
    shown = code_shown(page)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(CODE_MAIN).screenshot(path=str(SHOTS / f"reef-app-c210-value-{theme}.png"))
    page.emulate_media(color_scheme="light")
    # with code inlined, each line reading it lit
    inline_toggle(page, True)
    try:
        page.wait_for_selector(CODE_SVG + " .reef-code-line.lit", timeout=15000)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)
    inlined = value_drawn(page)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(CODE_MAIN).screenshot(path=str(SHOTS / f"reef-app-c210-lit-{theme}.png"))
    page.emulate_media(color_scheme="light")
    inline_toggle(page, False)
    check("C210 picking a param draws its chain across crates, each arrow named by the param the value becomes",
          offered == ["conf", "kept"] and chain["value"] == "conf" and chain["calls"] == VALUED_RUN
          and chain["arrows"] == [["run", "show", "c"], ["run", "store", "conf"], ["store", "check", "c"],
                                  ["store", "run", "\u21a9 kept"]]
          and code_nodes(shown, "fn") == ["check", "run", "show", "store"]
          and code_frames(shown, "crate") == ["app", "lib"],
          {"offered": offered, "chain": chain, "fns": code_nodes(shown, "fn"),
           "crates": code_frames(shown, "crate")})
    check("C210 with code inlined, each line that reads the value is lit",
          inlined["lit"].get("run") == {"lines": [7, 8], "bands": [7, 8]}
          and inlined["lit"].get("store") == {"lines": [2, 3], "bands": [2, 3]}
          and inlined["lit"].get("check") == {"lines": [], "bands": []}
          and all(not box["lines"] for box in chain["lit"].values()),
          {"inlined": inlined["lit"], "before": chain["lit"]})


def c209_the_largest_module_inlined_lays_out(page):
    """C209: this repo's largest module by its items, open in its crate with each fn's code inlined, lays out within
    100 ms in a release build, timed as C203 times the graph, beside the same with code hidden, ten openings each
    (code-inline-layout-ms); how long the service takes to answer it with code, five reads; and, reported alone, how
    long C205's three largest modules take to lay out with their code inlined."""
    kept, top, largest, _ = self_ingested(page)
    module = top[0]
    opened = {"open": {"crates": [module["crate"]], "modules": [module["id"]]}}
    hidden, bare = timed_openings(page, {**opened, "inline_code": False}, "C209 code hidden")
    inlined, drawn = timed_openings(page, {**opened, "inline_code": True}, "C209 code inlined")
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c209-largest.png"))
    # and, to say how it grows, C205's three largest modules open with their code inlined
    three, heavy = timed_openings(page, {**kept, "inline_code": True}, "C209 three modules inlined")
    # the answer with code, timed as read and saved for `examples/code_layout.rs` to time natively
    ids = [module["crate"], module["id"]]
    answered = page.evaluate("""async (ids) => {
        const asked = {method: 'POST', headers: {'content-type': 'application/json'},
            body: JSON.stringify({project: 'reefself', plan: 'self', open: ids.join('\\n'), code: true})};
        const times = [];
        let text = '';
        for (let round = 0; round < 5; round++) {
            const started = performance.now();
            text = await (await fetch('/app/code-graph', asked)).text();
            times.push(performance.now() - started);
        }
        times.sort((a, b) => a - b);
        return {times, text};
    }""", ids)
    (WORK / "c209-inline.json").write_text(answered["text"])
    times = answered["times"]
    timing = {"hidden": spread(hidden), "inlined": spread(inlined),
              "boxes, arrows, rows, lines hidden": bare, "boxes, arrows, rows, lines inlined": drawn,
              "rounds": [len(hidden), len(inlined)], "module": module["path"], "items": module["items"],
              "three inlined": spread(three), "boxes, arrows, rows, lines three": heavy,
              "three": [m["path"] for m in top],
              "answer-ms": [round(times[len(times) // 2], 1), round(times[0], 1), round(times[-1], 1)],
              "answer-bytes": len(answered["text"]), "build": "release" if RELEASE else "debug"}
    print("C209 timing:", json.dumps(timing))
    median = inlined[len(inlined) // 2] if inlined else None
    in_time = median is not None and median <= 100 if RELEASE else median is not None
    check("C209 this repo's largest module, its fns' code inlined, lays out"
          + (" within 100 ms" if RELEASE else " (timed in a release build alone)"),
          in_time and len(inlined) == LAYOUT_ROUNDS and len(hidden) == LAYOUT_ROUNDS
          and bool(drawn) and drawn[3] > 0 and bool(bare) and bare[3] == 0
          and drawn[1] > bare[1],
          timing)


# C208: the calls graph of C194's `S::new`, the most calls deep a calls graph walks, and the key the timing keeps it
# under
GRAPHED_NEW = "src/lib.rs::S::new"
CALLS_DEPTH_MAX = 8


def calls_drawn(page, start, depth, fns, timeout=15000):
    """Waits for the code graph to draw the calls of a start at a depth, with at least the fns given drawn, and returns
    what it shows (C208)."""
    try:
        page.wait_for_function("""([svg, start, depth, fns]) => {
            const board = document.querySelector(svg)?.closest('.reef-app-code');
            if (board?.dataset.calls !== start || board?.dataset.depth !== String(depth)) return false;
            const drawn = [...document.querySelectorAll(svg + ' .reef-node.kind-fn')]
                .map((b) => b.querySelector('tspan')?.textContent);
            return fns.every((f) => drawn.includes(f));
        }""", arg=[CODE_SVG, start, depth, fns], timeout=timeout)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)
    return code_shown(page)


def wait_fn_gone(page, label, timeout=15000):
    """Waits for the code graph to draw no fn's box of a label (C208)."""
    try:
        page.wait_for_function("""([svg, label]) => ![...document.querySelectorAll(svg + ' .reef-node.kind-fn')]
            .some((b) => b.querySelector('tspan')?.textContent === label)""", arg=[CODE_SVG, label], timeout=timeout)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)


def c208_calls_from_a_fn_open_in_place(page):
    """C208: a right-click on a fn's box draws every fn it reaches by its calls to the depth picked, each once, in its
    crate and module, the start at the top, in the light theme and the dark; a fn past the depth counts its calls, which
    its pill draws in place, keeping it where it was, and a right-click on it folds them again; a fn's panel's Calls
    starts from it, and × goes back to the whole graph as it was."""
    open_graphed_code(page, crates=["crate:#graphed"], modules=["mod:#graphed"])
    wait_code_open(page, [["graphed", "crate"], ["graphed", "mod"], ["S", "struct"]])
    whole = code_shown(page)
    # a right-click on `new` draws its calls three deep
    code_box(page, "new").click(button="right")
    three = calls_drawn(page, GRAPHED_NEW, 3, ["S::new", "h", "f", "k"])
    tops = {label: (screen_box(page, code_box(page, label)) or [0, 0])[1] for label in ["S::new", "h", "f", "k"]}
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(CODE_MAIN).screenshot(path=str(SHOTS / f"reef-app-c208-calls-{theme}.png"))
    page.emulate_media(color_scheme="light")
    # a call deep, `h` counts the two fns it calls past the depth
    page.select_option(CODE_MAIN + " [data-act=calls-depth]", "1")
    one = calls_drawn(page, GRAPHED_NEW, 1, ["S::new", "h"])
    wait_fn_gone(page, "f")
    one = code_shown(page)
    h_pills = next((pills for (label, pills) in one["pills"] if label == "h"), [])
    before = screen_box(page, code_box(page, "h"))
    # its pill draws them in place, `h` kept where it was, and what is opened kept for the plan
    code_box(page, "h").locator(".reef-code-pill.k-calls").click()
    opened = calls_drawn(page, GRAPHED_NEW, 1, ["S::new", "h", "f", "k"])
    after = screen_box(page, code_box(page, "h"))
    kept_open = page.evaluate("(key) => JSON.parse(localStorage.getItem(key) ?? '{}').calls?.open ?? null",
                              GRAPHED_KEPT)
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c208-opened.png"))
    # a right-click on `h` folds them again
    code_box(page, "h").click(button="right")
    wait_fn_gone(page, "f")
    folded = code_shown(page)
    # `h` selected by its name, past its pill, and its panel's Calls starts from it at the depth picked
    code_box(page, "h").locator("tspan").first.click()
    calls_from = CODE_MAIN + " .reef-app-code-item [data-act=calls-from]"
    try:
        page.wait_for_selector(calls_from, timeout=15000)
    except PlaywrightTimeout:
        pass
    page.click(calls_from)
    from_h = calls_drawn(page, "src/lib.rs::h", 1, ["h", "f", "k"])
    wait_fn_gone(page, "S::new")
    from_h = code_shown(page)
    # and × goes back to the whole graph as it was
    page.click(CODE_MAIN + " [data-act=calls-close]")
    try:
        page.wait_for_function("(svg) => { const b = document.querySelector(svg)?.closest('.reef-app-code');"
                               " return b && b.dataset.calls === undefined && !!document.querySelector(svg + ' .reef-node'); }",
                               arg=CODE_SVG, timeout=15000)
    except PlaywrightTimeout:
        pass
    wait_code_open(page, [["graphed", "crate"], ["graphed", "mod"], ["S", "struct"]])
    back = code_shown(page)
    fns = lambda shown: [t for (t, c) in shown["boxes"] if "kind-fn" in c.split(" ")]
    check("C208 a right-click on a fn's box draws every fn it calls to the depth picked, each once, in its crate and "
          "module, the start at the top",
          code_nodes(three, "fn") == ["S::new", "f", "h", "k"] and len(fns(three)) == 4
          and code_frames(three, "crate") == ["graphed"] and code_frames(three, "mod") == ["graphed", "more"]
          and "start" in code_classes(three, "S::new").split(" ")
          and tops["S::new"] < min(tops["h"], tops["f"], tops["k"])
          and code_nodes(one, "fn") == ["S::new", "h"],
          {"three": three, "tops": tops, "one": code_nodes(one, "fn")})
    check("C208 a fn past the depth counts its calls, which its pill draws in place, keeping it where it was, and a "
          "right-click folds them again",
          "k-calls:+2 calls" in h_pills and code_nodes(opened, "fn") == ["S::new", "f", "h", "k"]
          and before is not None and after is not None
          and abs(before[0] - after[0]) <= 2 and abs(before[1] - after[1]) <= 2
          and kept_open == ["src/lib.rs::h"] and code_nodes(folded, "fn") == ["S::new", "h"],
          {"h pills": h_pills, "opened": code_nodes(opened, "fn"), "before": before, "after": after,
           "kept": kept_open, "folded": code_nodes(folded, "fn")})
    check("C208 a fn's panel's Calls starts from it, and × goes back to the whole graph as it was",
          code_nodes(from_h, "fn") == ["f", "h", "k"] and "start" in code_classes(from_h, "h").split(" ")
          and code_nodes(back, "fn") == code_nodes(whole, "fn")
          and code_frames(back, "mod") == code_frames(whole, "mod"),
          {"from h": code_nodes(from_h, "fn"), "back": code_nodes(back, "fn"), "whole": code_nodes(whole, "fn")})


def app_post(path, args):
    """One of the app's own calls made as the check's own user, its arguments a JSON body as the app's POSTs carry
    them, its answer's text (C208, C211)."""
    request = authed(f"{URL}{path}", data=json.dumps(args).encode(), method="POST",
                     headers={"content-type": "application/json"})
    with urllib.request.urlopen(request, timeout=120, context=UNCHECKED) as answer:
        return answer.read().decode()


def self_graph(ids):
    """`reefself`'s code graph with the crates and modules given open, read as the app reads it, its code left out."""
    return json.loads(app_post("/app/code-graph", {"project": "reefself", "plan": "self", "open": "\n".join(ids),
                                                   "code": False}))


def widest_fn():
    """The fn of `reefself` whose calls reach the most fns, CALLS_DEPTH_MAX deep with no maybe calls, walked over the
    code graph with every crate and module open as the service walks it: a solid arrow between two fns is a call, and
    a dashed one from a fn to a trait's own fn an impl's, which the trait's fn steps to; with how many it reaches, of
    how many fns (C208)."""
    crates = [node["id"] for node in self_graph([])["nodes"]]
    modules = [node["id"] for node in self_graph(crates)["nodes"] if node["kind"] == "module"]
    graph = self_graph(crates + modules)
    nodes = graph["nodes"]
    is_fn = [node["kind"] == {"item": "fn"} for node in nodes]
    in_trait = [node.get("parent") is not None and nodes[node["parent"]]["kind"] == {"item": "trait"} for node in nodes]
    # each fn's calls, and a trait's own fn's steps to each impl's
    out = {at: [] for at, fn in enumerate(is_fn) if fn}
    for arrow in graph["arrows"]:
        start, end = arrow["from"], arrow["to"]
        if not (is_fn[start] and is_fn[end]):
            continue
        if arrow["calls"]:
            out[start].append(end)
        elif in_trait[end]:
            out[end].append(start)
    # each fn walked out to the depth, the one reaching the most kept
    best, reached = None, -1
    for start in out:
        seen, frontier = {start}, [start]
        for _ in range(CALLS_DEPTH_MAX):
            frontier = [end for at in frontier for end in out[at] if end not in seen and not seen.add(end)]
            if not frontier:
                break
        if len(seen) - 1 > reached:
            best, reached = start, len(seen) - 1
    return {"id": nodes[best]["id"], "path": nodes[best]["path"], "reached": reached, "fns": len(out),
            "modules": len(modules)}


def timed_calls(page, asked, label):
    """Opens `reefself`'s code graph afresh LAYOUT_ROUNDS times on a fn's calls kept, reading each layout's
    `data-layout-ms` once its start's calls are drawn; returns the figures, sorted, and the boxes, arrows, fns reached
    and folded the last drew (C208)."""
    key = "reef-app-code:reefself/self"
    figures, drawn = [], None
    for _ in range(LAYOUT_ROUNDS):
        # the calls kept, and the page opened afresh on them
        page.evaluate("([key, kept]) => localStorage.setItem(key, JSON.stringify(kept))", [key, {"calls": asked}])
        page.goto(URL + SELF)
        show_code(page)
        try:
            page.wait_for_function("(start) => { const b = document.querySelector('.reef-app-code');"
                                   " return b?.dataset.calls === start && b?.dataset.layoutMs !== undefined; }",
                                   arg=asked["from"], timeout=60000)
        except PlaywrightTimeout:
            pass
        laid = page.evaluate("(s) => { const b = document.querySelector(s)?.closest('.reef-app-code');"
                             " return b ? [b.dataset.layoutMs, b.dataset.boxes, b.dataset.calls,"
                             " document.querySelectorAll(s + ' .reef-edge').length, b.dataset.reached,"
                             " b.dataset.folded] : null; }", CODE_SVG)
        if laid and laid[0] is not None and laid[2] == asked["from"]:
            figures.append(float(laid[0]))
            drawn = [int(laid[1]), laid[3], laid[4], laid[5]]
        print(f"{label} laid out: {laid}")
    figures.sort()
    return figures, drawn


def c208_the_widest_calls_lay_out(page):
    """C208: the calls of this repo's fn reaching the most fns, the most calls deep a calls graph walks, lay out within
    100 ms in a release build, timed as C203 times the graph, over ten openings (code-calls-layout-ms)."""
    self_ingested(page)
    widest = widest_fn()
    asked = {"from": widest["id"], "depth": CALLS_DEPTH_MAX, "maybe": False, "open": []}
    # the answer timed, saved for `examples/code_layout.rs` to time natively
    answer = app_post("/app/code-calls", {"project": "reefself", "plan": "self", "from": widest["id"], "value": None,
                                          "depth": CALLS_DEPTH_MAX, "maybe": False, "open": "", "code": False})
    (WORK / "c208-widest.json").write_text(answer)
    served = json.loads(answer).get("calls") or {}
    figures, drawn = timed_calls(page, asked, f"C208 {widest['path']}")
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c208-widest.png"))
    median = figures[len(figures) // 2] if figures else None
    timing = {"code-calls-layout-ms": spread(figures), "fn": widest["path"], "reached": served.get("reached"),
              "folded": served.get("folded"), "walked by the check": widest["reached"], "fns": widest["fns"],
              "modules": widest["modules"], "boxes, arrows": drawn[:2] if drawn else None, "rounds": len(figures),
              "build": "release" if RELEASE else "debug"}
    print("C208 timing:", json.dumps(timing))
    in_time = median is not None and median <= 100 if RELEASE else median is not None
    check("C208 the calls of this repo's fn reaching the most fns lay out"
          + (" within 100 ms" if RELEASE else " (timed in a release build alone)"),
          in_time and len(figures) == LAYOUT_ROUNDS and (served.get("reached") or 0) > 0, timing)


# how many modules C211's kept open set holds: as ids, some 43 KB, far past HTTP/2's 16 KB of headers
C211_MODULES = 800


def c211_a_large_open_set_shows_over_http2(page):
    """C211: a plan whose kept open set holds 800 modules, more than an HTTP/2 server takes in a query's 16 KB of
    headers, shows its Code view in a browser over HTTP/2, the code graph read with the set in its POST's body, while
    a query that long is still refused with 431."""
    self_ingested(page)
    # every module of this repo, padded to 800 with ids the commit lacks, which the answer leaves out
    crates = [node["id"] for node in self_graph([])["nodes"]]
    modules = [node["id"] for node in self_graph(crates)["nodes"] if node["kind"] == "module"]
    held = modules[:C211_MODULES] + [f"mod:crates/c211#c211::m{n}" for n in range(C211_MODULES - len(modules))]
    shown = min(len(modules), C211_MODULES)
    # the set kept with every crate closed, so the drawing stays small
    page.goto(URL + SELF)
    page.evaluate("([key, kept]) => localStorage.setItem(key, JSON.stringify(kept))",
                  ["reef-app-code:reefself/self", {"open": {"crates": [], "modules": held}}])
    # the code graph's reads recorded as the page makes them: each one's status and the size of its body
    reads = []

    def record(response):
        if response.url.endswith("/app/code-graph"):
            reads.append({"status": response.status, "body": len(response.request.post_data_buffer or b"")})
    page.on("response", record)
    # the page opened afresh on the set, its Code view shown
    page.goto(URL + SELF)
    show_code(page)
    try:
        page.wait_for_function("(n) => document.querySelector('.reef-app-code')?.dataset.open === n",
                               arg=str(shown), timeout=60000)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)
    page.remove_listener("response", record)
    page.locator(CODE_MAIN).screenshot(path=str(SHOTS / "reef-app-c211-open-800.png"))
    # what the view drew, the protocol its reads went over, and a query as long as the set refused, as it still is
    state = page.evaluate("""async () => {
        const board = document.querySelector('.reef-app-code');
        const protocols = performance.getEntriesByType('resource')
            .filter((entry) => entry.name.endsWith('/app/code-graph')).map((entry) => entry.nextHopProtocol);
        const long = await fetch(`/app/code-find?project=reefself&plan=self&text=${'x'.repeat(20000)}`);
        return {open: board?.dataset.open ?? null, boxes: board?.dataset.boxes ?? null,
                said: board?.querySelector('.reef-app-over')?.textContent ?? null, protocols, query: long.status};
    }""")
    largest = max((read["body"] for read in reads), default=0)
    seen = {"reads": reads, "largest body": largest, "held": len(held), "modules": len(modules), **state}
    check("C211 a code graph read whose open set is past 16 KB answers in a browser over HTTP/2",
          largest > 16384 and bool(reads) and all(read["status"] == 200 for read in reads)
          and bool(state["protocols"]) and all(protocol == "h2" for protocol in state["protocols"])
          and state["query"] == 431, seen)
    check("C211 a plan whose kept open set holds 800 modules shows its Code view",
          len(held) == C211_MODULES and state["open"] == str(shown) and state["said"] is None
          and int(state["boxes"] or 0) >= len(crates), seen)


def c173_a_nodes_sidebar_lists_its_notes(page):
    """C173: a node's Details tab lists the notes whose links name it, by type, name and description, in the light
    theme and the dark, follows a note put from the terminal, and a note's name opens its page in the sidebar's
    docs."""
    noted_plan()
    page.goto(URL + "/plans/check/noted")
    wait_drawn(page)
    search_select(page, PLAN_VIEW, "N2")
    notes = ".reef-side .reef-app-node-notes .reef-app-note-name"
    try:
        page.wait_for_selector(notes, timeout=10000)
    except PlaywrightTimeout:
        pass
    listed = page.evaluate("(s) => [...document.querySelectorAll(s)].map((a) => a.textContent.trim())", notes)
    said = page.evaluate("() => document.querySelector('.reef-side .reef-app-node-notes')?.textContent ?? ''")
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(".reef-side").screenshot(path=str(SHOTS / f"reef-app-node-notes-{theme}.png"))
    page.emulate_media(color_scheme="light")
    check("C173 a node's sidebar lists the notes that link it",
          listed == ["n-trap"] and "gotcha" in said and "Never format the noted workspace" in said,
          {"listed": listed, "said": said})
    # another note linking it, put from the terminal, joins the list
    note_put("---\nname: n-also\ntype: decision\ndescription: Why N2 formats alone\nlinks:\n- node:N2\n---\n"
             "Chosen so.\n")
    try:
        page.wait_for_function("(s) => document.querySelectorAll(s).length === 2", arg=notes, timeout=10000)
    except PlaywrightTimeout:
        pass
    followed = page.evaluate("(s) => [...document.querySelectorAll(s)].map((a) => a.textContent.trim())", notes)
    # and a name opens the note's page in the sidebar's docs
    page.click(notes + "[data-note='n-trap']")
    wait_pane_heading(page, "side", "n-trap")
    opened = pane_heading(page, "side")
    check("C173 a note put that links a node joins its sidebar's list, and a name opens its note",
          followed == ["n-also", "n-trap"] and opened == "n-trap", {"listed": followed, "side": opened})


def c173_a_note_link_opens_its_note(page):
    """C173: a `note:` link opens the note it names: in a node's body in the sidebar, in the sidebar's docs, and in a
    page in the Docs pane, as its chapter there, at its own route."""
    noted_plan()
    page.goto(URL + "/plans/check/noted")
    wait_drawn(page)
    search_select(page, PLAN_VIEW, "N1")
    link = ".reef-side .reef-body a[data-note='n-trap']"
    try:
        page.wait_for_selector(link, timeout=10000)
    except PlaywrightTimeout:
        pass
    page.click(link)
    wait_pane_heading(page, "side", "n-trap")
    from_body = pane_heading(page, "side")
    page.screenshot(path=str(SHOTS / "reef-app-note-link-sidebar.png"))
    # a page's link to the project's recipe opens it as the Docs pane's chapter
    page.goto(URL + "/plans/check/noted/docs/design/noted.md")
    wait_docs_heading(page, "Noted design")
    page.click(".reef-app-book-main a[data-note='n-run']")
    wait_docs_heading(page, "n-run")
    from_page = docs_state(page)["heading"]
    route = page.url
    page.locator(".reef-app-book").screenshot(path=str(SHOTS / "reef-app-note-link-docs.png"))
    check("C173 a note link in a node's body and in a page opens the note it names",
          from_body == "n-trap" and from_page == "n-run" and route.endswith("/plans/check/noted/docs/notes/n-run.md"),
          {"from the body": from_body, "from the page": from_page, "route": route})


def c173_an_exported_book_opens_note_links(page):
    """C173: an exported book holds the plan's notes and the project's its text links, never the reader's own, and
    mdbook-reef draws each as a page under a Notes part, so a page's `note:` link and a node's open the note, in
    mdbook's light theme and its coal."""
    noted_plan()
    book = exported_book("noted", "noted-book")
    src = book / "src/notes"
    written = sorted(p.name for p in src.glob("*.md"))
    run_file = (src / "n-run.md").read_text() if (src / "n-run.md").exists() else ""
    # a page's link to the project's recipe opens its page
    page.goto(f"file://{book / 'book/design/noted.html'}")
    page.click("main a:text-is('the recipe')")
    page.wait_for_load_state()
    from_page = page.url
    run_heading = page.evaluate("() => document.querySelector('main h1')?.textContent.trim() ?? null")
    run_badges = page.evaluate("() => [...document.querySelectorAll('main .reef-note-keys span')]"
                               ".map((s) => s.textContent.trim())")
    # a node's body's link opens the plan's trap, whose page leads on to the recipe
    page.goto(f"file://{book / 'book' / node_page(book, 'N1')}")
    page.click("main a:text-is('the trap')")
    page.wait_for_load_state()
    from_node = page.url
    trap = page.evaluate("() => document.querySelector('main')?.textContent ?? ''")
    chapters = page.inner_text("#mdbook-sidebar, .sidebar, nav")
    for theme in ["light", "coal"]:
        page.evaluate(f"() => localStorage.setItem('mdbook-theme', '{theme}')")
        page.reload()
        page.wait_for_selector("main h1", timeout=10000)
        page.locator("main").screenshot(path=str(SHOTS / f"reef-book-note-{theme}.png"))
    quietly(lambda: page.evaluate("() => localStorage.removeItem('mdbook-theme')"))
    check("C173 an exported book holds the plan's notes and the project's it links, and its `note:` links open them",
          written == ["n-also.md", "n-run.md", "n-trap.md"] and run_file.startswith("---\n# scope: project\n")
          and from_page.endswith("/book/notes/n-run.html") and run_heading == "n-run"
          and run_badges == ["recipe", "project"] and from_node.endswith("/book/notes/n-trap.html")
          and "Never format the noted workspace" in trap and "Notes" in chapters and "Gotchas" in chapters,
          {"written": written, "recipe's page": from_page, "heading": run_heading, "badges": run_badges,
           "trap's page": from_node, "sidebar": chapters[-200:]})


def search_hits(page):
    """The search pop-over's hits, each its link and kind, or its grep's documents' links."""
    return page.evaluate("""() => [...document.querySelectorAll('.reef-app-search-pop [data-link]')]
        .map((li) => [li.getAttribute('data-link'), li.getAttribute('data-kind')])""")


def search_for(page, text):
    """Types a search into the plan bar's field, and waits for its pop-over to show what it found."""
    page.fill(".reef-app-search-field", text)
    try:
        page.wait_for_function("() => { const body = document.querySelector('.reef-app-search-pop .reef-app-search-body');"
                               " return body && !body.textContent.includes('Searching…'); }", timeout=10000)
    except PlaywrightTimeout:
        pass
    page.wait_for_timeout(300)


def c173_search_hits_open_and_follow_writes(page):
    """C173: the plan bar's search ranks the project's knowledge in a pop-over, in the light theme and the dark; a
    node's hit selects it, a page's opens it in the sidebar's docs and a note's opens its page; it follows a note put
    from the terminal; and its Grep mode shows each matching line."""
    noted_plan()
    page.goto(URL + "/plans/check/noted")
    wait_drawn(page)
    search_for(page, "noted")
    hits = search_hits(page)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.screenshot(path=str(SHOTS / f"reef-app-search-{theme}.png"))
    page.emulate_media(color_scheme="light")
    links = [link for link, _ in hits]
    check("C173 the bar's search ranks the plan's nodes, pages and notes",
          "node:N1" in links and "note:n-trap" in links and any(link.startswith("design/noted.md") for link in links),
          {"hits": hits})
    # a node's hit selects it and closes the pop-over
    page.click(".reef-app-search-pop [data-link='node:N1'] button")
    try:
        page.wait_for_function("() => document.querySelector('.reef-side .reef-id')?.textContent.trim() === 'N1'",
                               timeout=10000)
    except PlaywrightTimeout:
        pass
    node = page.evaluate("() => document.querySelector('.reef-side .reef-id')?.textContent.trim() ?? null")
    closed = page.query_selector(".reef-app-search-pop") is None
    # a page's opens it in the sidebar's docs
    page.click(".reef-app-search-field")
    section_hit = ".reef-app-search-pop [data-kind='section'][data-link^='design/noted.md']"
    page.wait_for_selector(section_hit, timeout=10000)
    page.click(section_hit + " button")
    wait_pane_heading(page, "side", "Noted design")
    section = pane_heading(page, "side")
    # and a note's opens its page there
    page.click(".reef-app-search-field")
    page.wait_for_selector(".reef-app-search-pop [data-link='note:n-trap']", timeout=10000)
    page.click(".reef-app-search-pop [data-link='note:n-trap'] button")
    wait_pane_heading(page, "side", "n-trap")
    note = pane_heading(page, "side")
    check("C173 a search hit opens its node, its page section or its note",
          node == "N1" and closed and section == "Noted design" and note == "n-trap",
          {"node": node, "closed": closed, "section": section, "note": note})
    # a note put from the terminal is found with no reload
    page.evaluate("() => { window.__kept = 'same page'; }")
    search_for(page, "zebrafish")
    before = search_hits(page)
    note_put("---\nname: n-zebra\ntype: finding\ndescription: The zebrafish run\n---\nZebrafish swim.\n")
    try:
        page.wait_for_selector(".reef-app-search-pop [data-link='note:n-zebra']", timeout=10000)
    except PlaywrightTimeout:
        pass
    after = search_hits(page)
    kept = page.evaluate("() => window.__kept")
    # Grep matches each line, its match marked
    page.click(".reef-app-search-pop [data-mode='grep']")
    search_for(page, "Zebrafish swim")
    lines = page.evaluate("""() => [...document.querySelectorAll('.reef-app-search-pop .reef-app-grep-line.matched')]
        .map((l) => [l.querySelector('.reef-app-grep-num')?.textContent, l.querySelector('mark')?.textContent])""")
    grepped = search_hits(page)
    page.screenshot(path=str(SHOTS / "reef-app-search-grep.png"))
    page.click(".reef-app-search-pop [data-mode='ranked']")
    page.press(".reef-app-search-field", "Escape")
    check("C173 the search follows a note put from the terminal, and Grep shows its matching line",
          # a search by meaning is never empty (C178), so the note is only missing before it is put
          ["note:n-zebra", "note"] not in before and ["note:n-zebra", "note"] in after and kept == "same page"
          and ["note:n-zebra", None] in grepped and any(mark == "Zebrafish swim" for _, mark in lines),
          {"before": before, "after": after, "no reload": kept, "grep": grepped, "lines": lines})


# C182's plan, `found`: a done feature and an issue to do about rows, a page section and a gotcha about them, and a
# node that isn't
FOUND_PAGE = "# Found design\n\n## Rows\n\nRows are written in one batch.\n"
FOUND_NOTE = "---\nname: f-rows\ntype: gotcha\ndescription: Rows need a flush\n---\nFlush the rows before reading them.\n"


def found_plan():
    """C182's plan, `found`: its nodes of two kinds and statuses, its page and its note."""
    reef("plan", "new", "found")
    put("found", node_yaml("F1", "Rows in one write", "kind: feature\nstatus: done\n"))
    put("found", node_yaml("F2", "Rows lost on restart", "kind: issue\n"))
    put("found", node_yaml("F3", "F3 Other work"))
    page = WORK / "found-page.md"
    page.write_text(FOUND_PAGE)
    reef("page", "put", "design/found.md", str(page), "--plan", "found")
    note_put(FOUND_NOTE, plan="found")


def search_state(page):
    """What the plan bar's search shows: its pills, its text, what it offers, the graph's nodes the pop-over lists and
    its hits, each its link and kind."""
    return page.evaluate("""() => ({
        pills: [...document.querySelectorAll('.reef-app-search-box .reef-app-search-token')]
            .map((t) => t.getAttribute('data-key') + ':' + t.getAttribute('data-value')),
        text: document.querySelector('.reef-app-search-field')?.value ?? null,
        offers: [...document.querySelectorAll('.reef-app-search-offers [data-offer]')].map((o) => o.getAttribute('data-offer')),
        nodes: [...document.querySelectorAll('.reef-app-search-nodes a[data-goto]')].map((a) => a.getAttribute('data-goto')),
        hits: [...document.querySelectorAll('.reef-app-search-pop [data-link]')]
            .map((li) => [li.getAttribute('data-link'), li.getAttribute('data-kind')]),
    })""")


def c182_one_search_field(page):
    """C182: the plan page has one search field, in its bar, which `/` focuses from the graph and from the docs, and
    its canvas's toolbar has none; one search lists the graph's nodes first, then the plan's nodes, docs' sections and
    notes, and Enter goes to its first node on the graph; filters typed in the field as tokens narrow the hits, each
    key offered as it is typed and then its values, and a pill is taken out by its × or by Backspace in an empty
    field, as GitLab's are, in the light theme and the dark."""
    found_plan()
    page.goto(URL + "/plans/check/found")
    wait_drawn(page)
    focused = lambda: page.evaluate("() => document.activeElement.className")
    # one field, in the bar, and none in the canvas's toolbar
    fields = (page.locator(".reef-app-bar .reef-app-search-field").count(),
              page.locator(PLAN_VIEW + " .reef-toolbar .reef-search").count())
    # `/` from the graph focuses it, and Escape hands the focus back
    page.focus(PLAN_VIEW)
    page.keyboard.press("/")
    page.wait_for_timeout(150)
    from_graph = focused()
    page.keyboard.press("Escape")
    page.wait_for_timeout(150)
    back = focused()
    # and from the docs' text in the main area, the graph shown again after
    page.click(".reef-app-bar [data-pane=docs]")
    page.wait_for_selector(PANE_DOCS["main"] + " .reef-app-book-main", timeout=10000)
    page.click(PANE_DOCS["main"] + " .reef-app-book-main")
    page.keyboard.press("/")
    page.wait_for_timeout(150)
    from_docs = focused()
    page.click(".reef-app-bar [data-pane=graph]")
    wait_drawn(page)
    check("C182 the plan page has one search field, in its bar, which / focuses; its canvas's toolbar has none",
          fields == (1, 0) and "reef-app-search-field" in from_graph and "reef-app-graph" in back
          and "reef-app-search-field" in from_docs,
          {"fields in the bar, in the toolbar": fields, "/ from the graph": from_graph, "Escape": back,
           "/ from the docs": from_docs})
    # one search finds the graph's nodes first, then nodes, sections and notes; the index may still be catching up
    search_for(page, "rows")
    for _ in range(20):
        state = search_state(page)
        links = [link for link, _ in state["hits"]]
        if "note:f-rows" in links and any(link.startswith("design/found.md") for link in links):
            break
        search_for(page, "rows ")
        search_for(page, "rows")
    searched = search_state(page)
    links = [link for link, _ in searched["hits"]]
    # Enter goes to the first node on the graph, and closes the pop-over
    page.press(APP_SEARCH, "Escape")
    page.click(APP_SEARCH)
    page.press(APP_SEARCH, "Enter")
    try:
        page.wait_for_function("() => document.querySelector('.reef-side .reef-id')?.textContent.trim() === 'F1'",
                               timeout=10000)
    except PlaywrightTimeout:
        pass
    entered = page.evaluate("() => document.querySelector('.reef-side .reef-id')?.textContent.trim() ?? null")
    closed = page.query_selector(".reef-app-search-pop") is None
    check("C182 one search finds the graph's nodes, then the plan's nodes, docs' sections and notes, and Enter goes "
          "to its first node",
          searched["nodes"] == ["F1", "F2"] and "node:F1" in links and "node:F2" in links and "note:f-rows" in links
          and any(link.startswith("design/found.md") for link in links) and entered == "F1" and closed,
          {"graph's nodes": searched["nodes"], "hits": searched["hits"], "Enter selected": entered, "closed": closed})
    close_side(page)
    page.wait_for_timeout(300)
    # a key is offered as it is typed, and then its values; a value picked is a pill
    seen = {}
    page.fill(APP_SEARCH, "")
    page.click(APP_SEARCH)
    page.wait_for_timeout(200)
    seen["empty offers"] = search_state(page)["offers"]
    page.type(APP_SEARCH, "k")
    seen["k offers"] = search_state(page)["offers"]
    page.click(".reef-app-search-offers [data-offer='kind:']")
    page.wait_for_timeout(100)
    picked_key = search_state(page)
    seen["kind: text"], seen["kind: offers"] = picked_key["text"], picked_key["offers"]
    page.click(".reef-app-search-offers [data-offer='kind:feature']")
    page.wait_for_timeout(100)
    seen["pills"] = search_state(page)["pills"]
    # the pill narrows the hits to features, the graph's too
    search_for(page, "rows")
    kept = search_state(page)
    seen["feature's nodes"], seen["feature's hits"] = kept["nodes"], kept["hits"]
    # a token typed and ended by a space is a pill too
    page.type(APP_SEARCH, " status:done ")
    page.wait_for_timeout(300)
    typed = search_state(page)
    seen["typed pills"], seen["typed text"] = typed["pills"], typed["text"]
    seen["typed nodes"], seen["typed offers"] = typed["nodes"], typed["offers"]
    # the field with its pills, the keys still offered, and the pop-over, in each theme
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.screenshot(path=str(SHOTS / f"reef-app-search-one-{theme}.png"))
    page.emulate_media(color_scheme="light")
    # a word begun is offered the keys it starts that aren't used yet
    page.type(APP_SEARCH, "s")
    page.wait_for_timeout(300)
    seen["s offers"] = search_state(page)["offers"]
    page.press(APP_SEARCH, "Backspace")
    # a pill's × takes it out
    page.click(".reef-app-search-token[data-key=status] .reef-app-search-untoken")
    page.wait_for_timeout(200)
    seen["after ×"] = search_state(page)["pills"]
    # Backspace in an empty field takes the last pill back as text to edit
    page.fill(APP_SEARCH, "")
    page.press(APP_SEARCH, "Backspace")
    page.wait_for_timeout(200)
    taken = search_state(page)
    seen["after Backspace"] = (taken["pills"], taken["text"])
    # in:notes keeps the notes alone, and lists no node of the graph
    page.fill(APP_SEARCH, "rows in:notes ")
    search_for(page, "rows ")
    notes = search_state(page)
    seen["in:notes pills"], seen["in:notes nodes"], seen["in:notes hits"] = notes["pills"], notes["nodes"], notes["hits"]
    page.press(APP_SEARCH, "Escape")
    check("C182 filters typed in the field narrow the hits; typing offers each key and its values, and a pill is taken "
          "out by its × or Backspace",
          "kind:" in seen["empty offers"] and seen["k offers"] == ["kind:"] and seen["kind: text"] == "kind:"
          and "kind:feature" in seen["kind: offers"] and "kind:issue" in seen["kind: offers"]
          and seen["pills"] == ["kind:feature"] and seen["feature's nodes"] == ["F1"]
          and seen["feature's hits"] == [["node:F1", "node"]]
          and seen["typed pills"] == ["kind:feature", "status:done"] and seen["typed text"] == "rows "
          and seen["typed nodes"] == ["F1"]
          and seen["typed offers"] == ["in:", "type:", "scope:", "plan:", "CreatedBy:", "CreatedWhen:", "CompletedBy:",
                                       "CompletedWhen:"]
          and seen["s offers"] == ["scope:"]
          and seen["after ×"] == ["kind:feature"] and seen["after Backspace"] == ([], "kind:feature")
          and seen["in:notes pills"] == ["in:notes"] and seen["in:notes nodes"] == []
          and seen["in:notes hits"] and all(kind == "note" for _, kind in seen["in:notes hits"]),
          seen)


# what the plan page's bar measures: whether its controls sit in one row, its height, its Sessions button's and Sign
# out's, whether the button's count and waiting count sit on one line (C165), and whether the shown plan's tab dropped
# its branch (C199)
BAR_MEASURE = """() => {
    const bar = document.querySelector('.reef-app-bar');
    const box = el => el && el.getBoundingClientRect();
    const middle = r => r && (r.top + r.bottom) / 2;
    const kids = [...bar.children].map(box).filter(r => r.width > 0 && r.height > 0);
    const toggle = document.querySelector('.reef-app-sessions-toggle');
    const range = document.createRange();
    range.selectNodeContents(toggle.firstChild);
    const label = range.getBoundingClientRect();
    const count = box(toggle.querySelector('.reef-app-count'));
    const waiting = box(toggle.querySelector('.reef-app-waiting'));
    return {
        oneRow: kids.every(a => kids.every(b => a.top < b.bottom && b.top < a.bottom)),
        height: Math.round(box(bar).height),
        scrolls: bar.scrollWidth > bar.clientWidth,
        over: bar.scrollWidth - bar.clientWidth,
        widths: [...bar.children].map(k => [k.className.split(' ').pop(), Math.round(box(k).width)]),
        sessions: Math.round(box(toggle).height),
        user: Math.round(box(document.querySelector('.reef-app-user-toggle')).height),
        waiting: toggle.querySelector('.reef-app-waiting')?.textContent ?? null,
        oneLine: waiting !== null && Math.abs(middle(label) - middle(count)) < 4
            && Math.abs(middle(label) - middle(waiting)) < 4,
        bare: document.querySelector('.reef-app-plan-switch .reef-app-plan-tab.on.bare') !== null,
    };
}"""


# the plan page's switcher: the tabs in its row, those folded into its menu, and whether the shown one is in the
# row and inside the window (C165)
SWITCH_MEASURE = """() => {
    const tabs = [...document.querySelectorAll('.reef-app-plan-switch .reef-app-plan-tab')];
    const name = t => t.firstChild.textContent;
    const on = document.querySelector('.reef-app-plan-switch .reef-app-plan-tab.on');
    const r = on?.getBoundingClientRect();
    return {
        all: tabs.map(name),
        row: tabs.filter(t => !t.classList.contains('folded')).map(name),
        shown: on ? name(on) : null,
        shownVisible: !!on && !on.classList.contains('folded') && getComputedStyle(on).visibility === 'visible'
            && r.left >= 0 && r.right <= window.innerWidth && r.width > 0,
    };
}"""


def open_measured(page, url):
    """Opens a plan's page and waits for it to draw and its switcher to fold its tabs to fit."""
    page.goto(url)
    wait_drawn(page)
    page.wait_for_selector(".reef-app-plan-switch[data-measured=true]", timeout=20000)
    page.wait_for_timeout(300)


def c174_the_review_panel_promotes_and_leaves(page):
    """C174: a merged plan's bar shows Review with how many items its merge left, its panel lists each by its link, what
    it is and why it was listed, in the light theme and the dark, the bar one row with it; Promote keeps a feature in
    the project's registers and Leave keeps a note in the plan, each row going with no reload, as does one the terminal
    promotes; and another plan's features register lists the promoted feature under From merged plans."""
    # a plan of its own on a branch of the repo, with a done feature, an open issue, a page, a note and a flagged note
    git("branch", "reviewing")
    reef("plan", "new", "reviewed", "--branch", "reviewing")
    put("reviewed", node_yaml("R1", "R1 Reviews", "kind: feature\nstatus: done\n"))
    put("reviewed", node_yaml("R2", "R2 A slow listing", "kind: issue\n"))
    page_file = WORK / "reviewed-page.md"
    page_file.write_text("# The review design\n\nHow a merge is reviewed.\n")
    reef("page", "put", "design/reviewed.md", str(page_file), "--plan", "reviewed")
    note_put("---\nname: r-tip\ntype: recipe\ndescription: How to review a merge\n---\nOpen Review.\n",
             plan="reviewed")
    note_put("---\nname: r-flag\ntype: gotcha\ndescription: Flagged, so promoted at once\npromote: true\n---\n"
             "It goes.\n", plan="reviewed")
    # merged back onto the project's own branch: the flagged note promoted, four listed
    merged = reef("plan", "branch", "reviewed", "--clear")
    seen = {"merged": merged}
    toggle = ".reef-app-review-toggle"
    row = lambda item: f".reef-app-review li[data-item='{item}']"
    try:
        page.goto(URL + "/plans/check/reviewed")
        wait_drawn(page)
        page.wait_for_selector(toggle, timeout=20000)
        seen["button"] = page.inner_text(f"{toggle} .reef-app-count")
        seen["bar"] = page.evaluate(BAR_MEASURE)
        page.screenshot(path=str(SHOTS / "reef-app-review-bar.png"), clip={"x": 0, "y": 0, "width": 1400, "height": 120})
        # its panel, which opens once the page's script runs
        for _ in range(40):
            page.click(toggle)
            if page.query_selector(".reef-app-review"):
                break
            time.sleep(0.25)
        page.wait_for_selector(row("node:R1"), timeout=10000)
        seen["items"] = page.eval_on_selector_all(".reef-app-review li[data-item]",
                                                  "items => items.map(i => i.dataset.item)")
        seen["kinds"] = page.eval_on_selector_all(".reef-app-review .reef-app-review-kind",
                                                  "items => items.map(i => i.textContent.trim())")
        for theme in ["light", "dark"]:
            page.emulate_media(color_scheme=theme)
            page.wait_for_timeout(200)
            page.locator(".reef-app-review").screenshot(path=str(SHOTS / f"reef-app-review-{theme}.png"))
        page.emulate_media(color_scheme="light")
        page.evaluate("() => { window.__kept = 'same page'; }")
        # Promote keeps the feature in the registers, Leave keeps the note in the plan, each row going
        page.click(f"{row('node:R1')} button[data-act=promote]")
        page.wait_for_selector(row("node:R1"), state="detached", timeout=10000)
        page.click(f"{row('note:r-tip')} button[data-act=leave]")
        page.wait_for_selector(row("note:r-tip"), state="detached", timeout=10000)
        # and the issue promoted from the terminal goes too, with no reload
        reef("promote", "node:R2", "--plan", "reviewed")
        page.wait_for_selector(row("node:R2"), state="detached", timeout=10000)
        seen["left"] = page.eval_on_selector_all(".reef-app-review li[data-item]",
                                                 "items => items.map(i => i.dataset.item)")
        seen["kept"] = page.evaluate("() => window.__kept")
        page.locator(".reef-app-review").screenshot(path=str(SHOTS / "reef-app-review-decided.png"))
        seen["listed"] = reef("promote", "ls", "--all", "--plan", "reviewed")
        seen["registers"] = reef("register", "ls")
        # another plan's features register lists the promoted feature, from where it came
        noted_plan()
        page.goto(URL + "/plans/check/noted/docs/registers/feature.md")
        wait_docs_heading(page, "Features")
        page.wait_for_function("() => (document.querySelector('.reef-app-book-main')?.textContent ?? '')"
                               ".includes('From merged plans')", timeout=10000)
        seen["register"] = page.evaluate("() => document.querySelector('.reef-app-book-main')?.textContent ?? ''")
        page.locator(".reef-app-book-main").screenshot(path=str(SHOTS / "reef-app-review-register.png"))
    except Exception as error:
        seen["error"] = str(error).splitlines()[0]
    check("C174 a merged plan's bar shows Review counting what its merge left, its panel listing each item by its link, "
          "what it is and why, the bar one row with it",
          "promoted note:r-flag to the project" in merged and seen.get("button") == "4"
          and seen.get("items") == ["design/reviewed.md", "node:R1", "node:R2", "note:r-tip"]
          and seen.get("kinds", [None])[0] == "page, new" and seen.get("bar", {}).get("oneRow") is True,
          {key: seen.get(key) for key in ["merged", "button", "items", "kinds", "error"]}
          | {"one row": seen.get("bar", {}).get("oneRow")})
    check("C174 Promote keeps a feature in the project's registers and Leave keeps a note in the plan, each row going "
          "with no reload, as one the terminal promotes does",
          seen.get("left") == ["design/reviewed.md"] and seen.get("kept") == "same page"
          and "note:r-tip" in seen.get("listed", "") and "(left by" in seen.get("listed", "")
          and "feature 1  Reviews  (from reviewed/R1, done)" in seen.get("registers", ""),
          {key: seen.get(key) for key in ["left", "kept", "listed", "registers", "error"]})
    check("C174 another plan's features register lists the promoted feature under From merged plans",
          "From merged plans" in seen.get("register", "") and "reviewed/R1" in seen.get("register", ""),
          {"register": seen.get("register", "")[-400:], "error": seen.get("error")})


# the menu under the bar's name (C184)
USER_MENU = ".reef-app-user-menu"

# the menu under the bar's name, while it is open: its head and items, whether it sits under the name, its right edge at
# the name's, inside the window, and whether the name is its bar's last control, at the bar's right (C184)
USER_MENU_MEASURE = """() => {
    const menu = document.querySelector('.reef-app-user-menu');
    const toggle = document.querySelector('.reef-app-user-toggle');
    const m = menu.getBoundingClientRect();
    const t = toggle.getBoundingClientRect();
    const bar = toggle.closest('header');
    const rights = [...bar.children].map(c => c.getBoundingClientRect()).filter(r => r.width > 0).map(r => r.right);
    return {
        head: menu.querySelector('.reef-app-menu-head').textContent,
        items: [...menu.querySelectorAll('.reef-app-menu-item')].map(i => i.textContent.trim()),
        focused: document.activeElement?.textContent.trim() ?? null,
        under: m.top >= t.bottom - 1 && m.top <= t.bottom + 8 && Math.abs(m.right - t.right) <= 2,
        inside: m.left >= 0 && m.right <= window.innerWidth && m.bottom <= window.innerHeight,
        last: t.right >= Math.max(...rights) - 1,
    };
}"""

# the middle of a link a press outside the menu could follow, were it to reach it: a bar's ← Plans, or the front page's
# first plan
OUTSIDE_LINK = """() => {
    const a = document.querySelector('header a[href="/"], .reef-app-projects a');
    const r = a.getBoundingClientRect();
    return [r.left + r.width / 2, r.top + r.height / 2, a.getAttribute('href')];
}"""


def open_user_menu(page):
    """Opens the menu under the bar's name, pressing the name again until the page's script has run and opened it
    (C184)."""
    toggle = ".reef-app-user-toggle"
    page.wait_for_selector(toggle, timeout=20000)
    for _ in range(40):
        if page.get_attribute(toggle, "aria-expanded") == "true":
            break
        page.click(toggle)
        time.sleep(0.25)
    page.wait_for_selector(USER_MENU, timeout=10000)


def sign_out(page):
    """Signs the page's browser out from the menu under the bar's name (C184)."""
    open_user_menu(page)
    page.click(USER_MENU + " [data-act=sign-out]")


def c184_a_menu_under_the_users_name(page):
    """C184: the user's name, the last control of every page's bar, opens a menu under it of Account, Preferences and
    Sign out, inside the window, its first item focused; Escape closes it, handing the focus back to the name, as does a
    press outside, which follows no link under it. Preferences opens a page of its own listing each preference, and
    the account page no longer does."""
    pages = {
        "explorer": (URL + "/", ".reef-app-projects"),
        "plan": (URL + "/plans/check/first", ".reef.reef-mounted .reef-node"),
        "docs": (URL + "/plans/check/first/docs", ".reef-app-stage"),
        "account": (URL + "/account", ".reef-app-account table"),
        "preferences": (URL + "/preferences", ".reef-app-preferences table"),
    }
    seen = {}
    try:
        for name, (url, ready) in pages.items():
            page.goto(url)
            page.wait_for_selector(ready, timeout=20000)
            # opened, under the name at the bar's right
            open_user_menu(page)
            at = page.evaluate(USER_MENU_MEASURE)
            if name == "plan":
                page.screenshot(path=str(SHOTS / "reef-app-user-menu.png"))
            # Escape closes it, handing the focus back to the name
            page.keyboard.press("Escape")
            page.wait_for_selector(USER_MENU, state="detached", timeout=5000)
            at["escape"] = page.evaluate(
                "() => document.activeElement?.classList.contains('reef-app-user-toggle') ?? false")
            # and a press on a link outside it closes it, the link not followed
            open_user_menu(page)
            x, y, href = page.evaluate(OUTSIDE_LINK)
            before = page.url
            page.mouse.click(x, y)
            page.wait_for_selector(USER_MENU, state="detached", timeout=5000)
            time.sleep(0.5)
            at["outside"] = (href, page.url == before)
            seen[name] = at
        # Preferences in the menu opens its page, each key reef knows listed, its overrides and those for everyone
        page.goto(URL + "/plans/check/first")
        wait_drawn(page)
        open_user_menu(page)
        page.click(USER_MENU + " [data-act=preferences]")
        page.wait_for_selector('.reef-app-preferences tr[data-key="mode"]', timeout=20000)
        seen["preferences page"] = {
            "url": page.url.removeprefix(URL),
            "heading": page.inner_text("h1"),
            "parts": page.eval_on_selector_all(".reef-app-preferences h2, .reef-app-preferences h3",
                                               "hs => hs.map(h => h.textContent)"),
        }
        page.locator("main").screenshot(path=str(SHOTS / "reef-app-preferences-page.png"))
        # and Account in it opens the account page, which no longer lists them
        open_user_menu(page)
        page.click(USER_MENU + " [data-act=account]")
        page.wait_for_selector(".reef-app-account table", timeout=20000)
        seen["account page"] = {
            "url": page.url.removeprefix(URL),
            "parts": page.eval_on_selector_all(".reef-app-account-part h2", "hs => hs.map(h => h.textContent)"),
            "preferences": page.query_selector(".reef-app-preferences") is not None,
        }
    except Exception as error:
        seen["error"] = repr(error)

    def menu_ok(name):
        """Whether a page's menu listed its three items under the name at its bar's right, and closed as it should."""
        at = seen.get(name, {})
        return (at.get("items") == ["Account", "Preferences", "Embedding", "Sign out"] and at.get("head") == f"Signed in as {ADMIN}"
                and at.get("focused") == "Account" and at.get("under") and at.get("inside") and at.get("last")
                and at.get("escape") and (at.get("outside") or [None, False])[1])

    check("C184 the user's name opens a menu of Account, Preferences, Embedding (C207) and Sign out in every page's "
          "bar, which Escape or "
          "a press outside closes",
          "error" not in seen and all(menu_ok(name) for name in pages), seen)
    prefs = seen.get("preferences page", {})
    account = seen.get("account page", {})
    check("C184 Preferences opens a page of its own listing each preference, and the account page no longer does",
          "error" not in seen and prefs.get("url") == "/preferences" and prefs.get("heading") == "Preferences"
          and prefs.get("parts") == ["Your preferences", "Overrides", "For everyone"]
          and account.get("url") == "/account" and not account.get("preferences")
          and "Your preferences" not in account.get("parts", []),
          {"preferences page": prefs, "account page": account})


def c165_the_bar_stays_one_row_with_many_plans(page):
    """C165: with a dozen plans, the plan page's bar is one row at 1280 and 900 px, as tall as a lone plan's, every
    plan reachable from it with the shown one always in its row, and the Sessions button's label, count and waiting
    count on one line at the height of the bar's other controls."""
    # ten more plans in the check's project, a dozen at least with `first` and `second`, each of one node
    for n in range(1, 11):
        plan = f"many{n:02}"
        reef("plan", "new", plan)
        put(plan, node_yaml("M1", f"M1 The first of {plan}"))
    # a project of one plan beside it, whose bar the check's is measured against
    repo = WORK / "lone"
    if repo.exists():
        shutil.rmtree(repo)
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "init.defaultBranch=main", "init", "-q")
    run("git", "-C", repo, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
        "commit", "-q", "--allow-empty", "-m", "start")
    reef("project", "add", "lone", "--repo", str(repo))
    reef("plan", "new", "solo", "--project", "lone")
    lone = WORK / "put-lone-solo.yaml"
    lone.write_text(node_yaml("L1", "L1 The lone plan's node"))
    reef("node", "put", str(lone), "--project", "lone", "--plan", "solo")
    # every plan of the check's project, as the CLI lists them
    listed = sorted(line.split()[0].split("/", 1)[1] for line in reef("plan", "ls").splitlines()
                    if line.startswith("check/"))
    # a runner whose Claude waits on a permission, so the Sessions button counts one waiting
    reef("queue", "add", "check/many01/M1")
    process = runner("many01", "permission")
    seen = {"plans": len(listed)}
    try:
        open_sessions(page, "many01")
        page.click(".reef-app-runner button[data-act=start]")
        page.wait_for_selector(".reef-app-prompt[data-prompt=perm-M1]", timeout=20000)
        page.wait_for_function("() => document.querySelector('.reef-app-sessions-toggle').innerText"
                               ".includes('1 waiting')", timeout=10000)
        page.click(".reef-app-sessions-toggle")
        page.wait_for_selector(".reef-app-sessions", state="detached", timeout=5000)
        # the last plan the switcher lists, which would fold first, shown
        last = page.evaluate(SWITCH_MEASURE)["all"][-1]
        seen["last"] = last
        for width in [1280, 900]:
            page.set_viewport_size({"width": width, "height": 900})
            # the lone plan's bar, then the dozen's, at this width
            open_measured(page, URL + "/plans/lone/solo")
            alone = page.evaluate(BAR_MEASURE)
            open_measured(page, URL + f"/plans/check/{last}")
            page.wait_for_function("() => document.querySelector('.reef-app-sessions-toggle').innerText"
                                   ".includes('1 waiting')", timeout=10000)
            many = page.evaluate(BAR_MEASURE)
            switch = page.evaluate(SWITCH_MEASURE)
            page.screenshot(path=str(SHOTS / f"reef-app-c165-{width}.png"),
                            clip={"x": 0, "y": 0, "width": width, "height": 220})
            # the menu holds every plan the row doesn't
            page.click(".reef-app-plan-switch .reef-app-plan-more")
            page.wait_for_selector(".reef-app-plan-menu a.reef-app-menu-item")
            menu = page.eval_on_selector_all(".reef-app-plan-menu a.reef-app-menu-item",
                                             "items => items.map(i => i.firstChild.textContent)")
            if width == 900:
                page.screenshot(path=str(SHOTS / "reef-app-c165-menu.png"),
                                clip={"x": 0, "y": 0, "width": width, "height": 520})
            # and a plan picked from it is shown, its tab in the row
            picked = menu[0]
            page.click(".reef-app-plan-menu a.reef-app-menu-item >> nth=0")
            page.wait_for_url(URL + f"/plans/check/{picked}", timeout=10000)
            page.wait_for_function(
                "name => document.querySelector('.reef-app-plan-switch .reef-app-plan-tab.on')?.firstChild"
                ".textContent === name", arg=picked, timeout=10000)
            page.wait_for_timeout(300)
            moved = page.evaluate(SWITCH_MEASURE)
            seen[width] = {"alone": alone, "many": many, "row": switch["row"], "menu": menu,
                           "shown": switch["shown"], "shown visible": switch["shownVisible"],
                           "picked": picked, "picked shown": moved["shown"],
                           "picked visible": moved["shownVisible"]}
    except Exception as error:
        seen["error"] = str(error).splitlines()[0]
    finally:
        page.set_viewport_size({"width": 1400, "height": 900})
        stop_runner(process)

    def one_row(width):
        """Whether the dozen plans' bar was one row at a width, as tall as the lone plan's, scrolling only where the lone
        plan's does, so a scrollbar adds the same to both."""
        at = seen.get(width, {})
        alone, many = at.get("alone", {}), at.get("many", {})
        return (many.get("oneRow") and alone.get("oneRow") and many.get("height") == alone.get("height")
                and many.get("scrolls") == alone.get("scrolls") and many.get("height", 99) <= 60)

    def reachable(width):
        """Whether every plan was in the row or its menu at a width, the shown one in the row, and a pick shown."""
        at = seen.get(width, {})
        return (sorted(at.get("row", []) + at.get("menu", [])) == listed and len(at.get("menu", [])) > 0
                and at.get("shown") == seen.get("last") and at.get("shown") in at.get("row", [])
                and at.get("shown visible") and at.get("picked shown") == at.get("picked")
                and at.get("picked visible"))

    def sessions_fit(width):
        """Whether the Sessions button was on one line at a width, at the height of the user's name (C184)."""
        many = seen.get(width, {}).get("many", {})
        return (many.get("waiting") == "1 waiting" and many.get("oneLine")
                and abs(many.get("sessions", 0) - many.get("user", 99)) <= 1)

    check("C165 a dozen plans' bar is one row at 1280 and 900 px, as tall as a lone plan's",
          "error" not in seen and len(listed) >= 12 and one_row(1280) and one_row(900), seen)
    check("C165 every plan is reachable from the bar, the one shown always in its row",
          "error" not in seen and reachable(1280) and reachable(900), seen)
    check("C165 the Sessions button keeps its label, count and waiting count on one line, at its controls' height",
          "error" not in seen and sessions_fit(1280) and sessions_fit(900), seen)
    # the shown plan's tab drops its branch only once the bar's name and search have given all they can (C199)
    check("C199 the shown plan's tab drops its branch only in a crowded bar: the dozen plans' at 1280 px and a lone "
          "plan's at 900 px keep theirs",
          "error" not in seen and seen.get(1280, {}).get("many", {}).get("bare") is False
          and seen.get(900, {}).get("alone", {}).get("bare") is False, seen)


def c76_a_nodes_decisions_show_in_its_sidebar(page):
    """C76: a node's Decisions tab shows each question with the choice picked, each plan with its
    verdict and feedback, the last approved one open, and a new decision appears live."""
    reef("plan", "new", "decide")
    put("decide", node_yaml("D1", "D1 Decided on"))
    question = {"question": "Which greeting?", "header": "Greeting", "multiSelect": False,
                "options": [{"label": "Hello", "description": "The usual"}, {"label": "Hi", "description": "Shorter"}]}
    keep_decisions("decide", "D1", [
        {"call": "q1", "session": "s1", "via": "terminal", "asked_at": 1795400000000, "answered_at": 1795400005000,
         "kind": "question", "questions": [question],
         "outcome": {"outcome": "answered", "answers": {"Which greeting?": "Hi"}}},
        {"call": "p1", "session": "s1", "via": "terminal", "asked_at": 1795400010000, "answered_at": 1795400020000,
         "kind": "plan", "plan": "# Plan\n\nWrite it.",
         "outcome": {"outcome": "rejected", "feedback": "In capitals, please."}},
        {"call": "p2", "session": "s1", "via": "app", "asked_at": 1795400030000, "answered_at": 1795400040000,
         "kind": "plan", "plan": "# Plan, revised\n\nWrite it in capitals.", "outcome": {"outcome": "approved"}},
    ])
    page.goto(URL + "/plans/check/decide")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="D1 Decided on").click()
    page.wait_for_selector(".reef-side", timeout=5000)
    page.click("button[data-tab=decisions]")
    page.wait_for_selector(".reef-app-decision[data-decision='3']", timeout=10000)
    page.evaluate("() => { window.__kept = 'same page'; }")
    cards = page.locator(".reef-app-decision").evaluate_all(
        "els => els.map(e => [e.dataset.decision, e.querySelector('.reef-app-verdict').innerText])")
    picked = page.locator(".reef-app-decision-choices li.picked").evaluate_all("els => els.map(e => e.dataset.choice)")
    feedback = page.inner_text(".reef-app-decision.rejected .reef-app-feedback")
    opened = page.locator(".reef-app-decision-plan[open]").evaluate_all(
        "els => els.map(e => e.closest('.reef-app-decision').dataset.decision)")
    heading = page.inner_text(".reef-app-decision[data-decision='3'] .reef-app-plan-body h1")
    where = page.inner_text(".reef-app-decision[data-decision='3'] .reef-app-decision-when")
    page.screenshot(path=str(SHOTS / "reef-app-decisions.png"))
    # a question answered in the user's own words, kept while the tab is open
    keep_decisions("decide", "D1", [
        {"call": "q2", "session": "s2", "via": "terminal", "asked_at": 1795400050000, "answered_at": 1795400055000,
         "kind": "question", "questions": [question],
         "outcome": {"outcome": "answered", "answers": {"Which greeting?": "Howdy"}}},
    ])
    page.wait_for_selector(".reef-app-decision[data-decision='4']", timeout=10000)
    own = page.inner_text(".reef-app-decision[data-decision='4'] .reef-app-own-answer")
    check("C76 a node's decisions show in its sidebar, a new one live",
          cards == [["1", "Answered"], ["2", "Rejected"], ["3", "Approved"]] and picked == ["Hi"]
          and feedback == "In capitals, please." and opened == ["3"] and heading == "Plan, revised"
          and where.startswith("in reef's app") and own.endswith("Howdy")
          and page.evaluate("() => window.__kept") == "same page",
          {"cards": cards, "picked": picked, "feedback": feedback, "open": opened, "heading": heading,
           "where": where, "own words": own})


def c88_history_pages_back(page):
    """C88: a node's History tab shows its newest 200 edits, the older ones on asking, and keeps
    them shown as a new edit appears live."""
    reef("plan", "new", "paging")
    put("paging", node_yaml("H1", "H1 Edited often"))
    nodes = "/api/v1/projects/check/plans/paging/nodes"
    _, node = api("GET", f"{nodes}/H1")

    def edit(n, read):
        """Puts H1 with another body over the version read, through the JSON API."""
        body = {"node": {"spec": node["spec"], "body": f"# H1\n\nEdit {n}.\n", "order": node["order"]},
                "read": read}
        status, answer = api("POST", nodes, {"puts": [body]})
        if status != 200:
            raise RuntimeError(f"edit {n} of H1: {status} {answer}")

    # 204 edits of its body, so its history holds 205
    for n in range(204):
        edit(n, node["version"] + n)
    page.goto(URL + "/plans/check/paging")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="H1 Edited often").click()
    page.wait_for_selector(".reef-side", timeout=5000)
    page.click("button[data-tab=history]")
    page.wait_for_selector(".reef-app-history-older", timeout=10000)
    page.evaluate("() => { window.__kept = 'same page'; }")

    def shown():
        """How many edits the tab shows."""
        return page.locator(".reef-app-history-entry").count()

    def wait_shown(count):
        """Waits for the tab to show a number of edits, saying whether it did."""
        try:
            page.wait_for_function(
                f"() => document.querySelectorAll('.reef-app-history-entry').length === {count}", timeout=10000)
            return True
        except Exception:
            return False

    first = shown()
    # the older five, on asking, C1's addition last and no more to ask for
    page.click(".reef-app-history-older")
    wait_shown(205)
    older = shown()
    more = page.locator(".reef-app-history-older").count()
    oldest = page.locator(".reef-app-history-entry .reef-app-history-what").last.inner_text()
    # a new edit shows live, above the older ones still shown
    edit(204, node["version"] + 204)
    wait_shown(206)
    after = shown()
    newest = page.locator(".reef-app-history-entry .reef-app-history-version").first.inner_text()
    page.screenshot(path=str(SHOTS / "reef-app-history-older.png"))
    check("C88 the History tab shows older edits on asking, and keeps them as a new one shows live",
          first == 200 and older == 205 and more == 0 and oldest == "added" and after == 206
          and newest == f"v{node['version'] + 205}" and page.evaluate("() => window.__kept") == "same page",
          {"first": first, "on asking": older, "older button": more, "oldest": oldest, "after an edit": after,
           "newest": newest})


def c90_the_timeline_says_what_happened(page):
    """C90: a node's Timeline tab shows its edits, its start, its capture and its comment newest
    first, a comment and a start again show live, and a capture's line opens it in Changes."""
    repo = WORK / "repo"
    reef("plan", "new", "timeline")
    put("timeline", node_yaml("T1", "T1 Watched closely"))
    # T1 started, a file captured, then a comment on it through the JSON API
    reef("start", "T1", "--plan", "timeline")
    (repo / "timeline.txt").write_text("one\ntwo\n")
    git("add", "timeline.txt")
    reef("node", "capture")
    comments = "/api/v1/projects/check/plans/timeline/nodes/T1/comments"
    api("POST", comments, {"target": {"on": "node"}, "body": "Why this way?"})
    page.goto(URL + "/plans/check/timeline")
    wait_drawn(page)
    page.locator(".reef-viewport .reef-node", has_text="T1 Watched closely").click()
    page.wait_for_selector(".reef-side", timeout=5000)
    page.click("button[data-tab=timeline]")
    page.wait_for_selector(".reef-app-timeline-entry", timeout=10000)
    page.evaluate("() => { window.__kept = 'same page'; }")

    def kinds():
        """Each line's kind, newest first."""
        return page.locator(".reef-app-timeline-entry").evaluate_all("els => els.map(e => e.dataset.kind)")

    def wait_for(count, kind):
        """Waits for the tab to show a number of lines, the newest of a kind."""
        try:
            page.wait_for_function(
                "([count, kind]) => { const lines = document.querySelectorAll('.reef-app-timeline-entry');"
                " return lines.length === count && lines[0].dataset.kind === kind; }",
                arg=[count, kind], timeout=10000)
        except Exception:
            pass

    first = kinds()
    whats = page.locator(".reef-app-timeline-what").evaluate_all("els => els.map(e => e.innerText)")
    # another comment shows live, newest
    api("POST", comments, {"target": {"on": "node"}, "body": "And this?"})
    wait_for(len(first) + 1, "comment")
    commented = kinds()
    # and so does a start again
    reef("start", "T1", "--plan", "timeline", "--restart")
    wait_for(len(commented) + 1, "start")
    restarted = kinds()
    again = page.locator(".reef-app-timeline-what").first.inner_text()
    page.screenshot(path=str(SHOTS / "reef-app-timeline.png"))
    # a capture's line opens the Changes tab at its revision
    page.locator(".reef-app-timeline-entry[data-kind=capture] .reef-app-timeline-open").first.click()
    try:
        page.wait_for_selector(".reef-app-tab.on:text-is('Changes')", timeout=5000)
        page.wait_for_selector(".reef-app-revision", timeout=10000)
        picked = page.eval_on_selector(".reef-app-revision", "s => s.value")
    except Exception as error:
        picked = f"none: {error}".splitlines()[0]
    check("C90 the Timeline tab shows what happened newest first, a comment and a start live, and opens a capture",
          first == ["comment", "capture", "edit", "start", "edit"]
          and whats[0] == "commented in thread #1: Why this way?" and whats[2] == "status unset → in-progress"
          and (whats[1].startswith("drafted revision 1: 1 file +2 −0")
               or whats[1].startswith("captured revision 1: 1 file +2 −0"))
          and commented[0] == "comment" and len(commented) == len(first) + 1
          and restarted[0] == "start" and again.startswith("started again")
          and picked == "1" and page.evaluate("() => window.__kept") == "same page",
          {"first": first, "lines": whats, "after a comment": commented, "after a start again": restarted,
           "newest": again, "picked": picked})


# a plan whose group holds a member done, a group of its own, and a member after that group, for
# C131 to queue as its members
MEMBERS = """id: Q1
title: "Q1 The members"
description:
  why: "The members are loose."
  what: "The members are gathered."
nodes:
  - id: Q1A
    title: "Q1A Done already"
    status: done
    description:
      why: "It was missing."
      what: "It is there."
  - id: Q1B
    title: "Q1B After the inner group"
    needs: [Q2]
    description:
      why: "It waits."
      what: "It follows."
  - id: Q2
    title: "Q2 The inner group"
    description:
      why: "The inner work is loose."
      what: "The inner work is gathered."
    nodes:
      - id: Q2A
        title: "Q2A Inside first"
        description:
          why: "It is missing."
          what: "It is there."
      - id: Q2B
        title: "Q2B Inside second"
        description:
          why: "It is missing."
          what: "It is there."
  - id: Q1C
    title: "Q1C Last of all"
    description:
      why: "It is missing."
      what: "It is there."
"""


def run_binary(target, total, passed, failed=0, state="running", started=100, ended=None):
    """One test binary of a run, as `reef test` reports it."""
    binary = {"package": "c105", "target": target, "total": total, "guessed": False, "passed": passed,
              "failed": failed, "ignored": 0, "state": state, "started_ms": started}
    if ended is not None:
        binary["ended_ms"] = ended
    return binary


def run_report(run_id, elapsed, state, binaries, failures=()):
    """Reports a test run as `reef test` does, returning the status it was answered with."""
    status, _ = api("POST", f"/api/v1/test-runs/{run_id}",
                    {"elapsed_ms": elapsed, "state": state, "binaries": binaries, "failures": list(failures)})
    return status


def run_opened(run_id, node, command):
    """Opens a test run building on one of the tested plan's nodes, or on none, returning its status."""
    opened = {"id": run_id, "project": "check", "host": "check-host", "cwd": str(WORK / "repo"),
              "command": command, "state": "building"}
    if node:
        opened.update({"plan": "tested", "node": node})
    status, _ = api("POST", "/api/v1/test-runs", opened)
    return status


def box_bar(page):
    """The live run's bar on the plan's boxes: its classes, its tooltip, how full it is and its box's title."""
    return page.evaluate(
        "(svg) => { const bar = document.querySelector(svg + ' .reef-run'); if (!bar) return null;"
        " const width = (part) => +bar.querySelector(part).getAttribute('width');"
        " return {cls: bar.getAttribute('class'), title: bar.querySelector('title')?.textContent,"
        " share: width('.reef-run-bar') / width('.reef-run-bg'),"
        " box: bar.closest('.reef-node').querySelector('.reef-label').textContent}; }", PLAN_SVG)


def c105_a_box_shows_its_runs_progress(page):
    """C105: a node's box shows its test run's progress while it runs, live: a bar pulsing while it builds, filled as
    its tests end and marked once one fails, saying how far it has got and when it should end on hover, and gone once
    the run ends."""
    reef("plan", "new", "tested")
    put("tested", node_yaml("R1", "R1 Tested as it goes"))
    put("tested", node_yaml("R2", "R2 Tested after", "needs: [R1]\n"))
    run_id, command = "c105-box", ["cargo", "test", "-p", "c105"]
    seen, waits = {}, {}
    bar = PLAN_SVG + " .reef-run"
    try:
        page.goto(URL + "/plans/check/tested")
        wait_drawn(page)
        page.evaluate("() => { window.__kept = 'same page'; }")
        seen["before"] = box_bar(page)
        # building on R1: the bar shows, empty, saying so
        seen["opened"] = run_opened(run_id, "R1", command)
        waits["building"] = shows(page, bar + " title", "Tests building: cargo test -p c105")
        seen["building"] = box_bar(page)
        # a quarter of its tests ended, the command's first run, so its estimate is by its rate
        seen["quarter report"] = run_report(run_id, 2000, "running", [run_binary("unittests src/lib.rs", 4, 1)])
        waits["quarter"] = shows(page, bar + " title",
                                 "Tests running: 1 of 4 done, 3 left · ends in about 5 s, by its rate so far")
        seen["quarter"] = box_bar(page)
        # three of four ended, one failed: fuller, and marked
        seen["failing report"] = run_report(
            run_id, 4000, "running", [run_binary("unittests src/lib.rs", 4, 2, 1)],
            [{"binary": 0, "test": "tests::it_fails", "output": "thread 'tests::it_fails' panicked at src/lib.rs:4:9"}])
        waits["failing"] = shows(page, bar + " title",
                                 "Tests running: 3 of 4 done, 1 left, 1 failed · ends in about 1 s, by its rate so far")
        seen["failing"] = box_bar(page)
        # a shot of the box, with some of the plan around it
        place = page.locator(PLAN_SVG + " .reef-node:has(.reef-run)").bounding_box()
        if place:
            page.screenshot(path=str(SHOTS / "reef-app-run-box.png"),
                            clip={"x": max(place["x"] - 40, 0), "y": max(place["y"] - 40, 0),
                                  "width": place["width"] + 80, "height": place["height"] + 80})
        # the run ended, its API tests run last: its bar goes, and the Tests tab's next run is estimated from it
        seen["ended report"] = run_report(run_id, 5000, "failed", [
            run_binary("unittests src/lib.rs", 4, 3, 1, state="done", ended=4900),
            run_binary("tests/api.rs", 3, 3, state="done", started=4900, ended=4950)])
        try:
            page.wait_for_function("(sel) => !document.querySelector(sel)", arg=bar, timeout=10000)
            waits["gone"] = True
        except PlaywrightTimeout:
            waits["gone"] = False
        seen["after"] = box_bar(page)
        seen["kept"] = page.evaluate("() => window.__kept")
        seen["waits"] = waits
        building, quarter, failing = seen["building"] or {}, seen["quarter"] or {}, seen["failing"] or {}
        check("C105 a node's box shows its run's progress while it runs",
              seen["before"] is None and seen["opened"] in (200, 201)
              and building.get("cls") == "reef-run s-building" and building.get("share") == 0
              and building.get("box") == "R1 Tested as it goes"
              and quarter.get("cls") == "reef-run s-running" and abs(quarter.get("share", 0) - 0.25) < 0.01
              and failing.get("cls") == "reef-run s-running failing" and abs(failing.get("share", 0) - 0.75) < 0.01
              and seen["after"] is None and seen["kept"] == "same page" and all(waits.values()),
              seen)
    finally:
        # the run stopped, should a step before its end have failed
        if seen.get("ended report") != 200:
            quietly(lambda: api("POST", f"/api/v1/test-runs/{run_id}", {"elapsed_ms": 6000, "state": "stopped"}))


def run_tab(page):
    """What the Tests tab shows of its run: its id, state, counts, timing, each binary's row and each failure."""
    return page.evaluate(
        "() => { const run = document.querySelector('.reef-side .reef-app-run'); if (!run) return null;"
        " const text = (sel) => run.querySelector(sel)?.textContent ?? null;"
        " return {id: run.dataset.run, state: text('.reef-app-run-state'), counts: text('.reef-app-run-counts'),"
        " timing: text('.reef-app-run-timing'),"
        " rows: [...run.querySelectorAll('tr[data-binary]')].map(tr => [tr.className,"
        "   ...[...tr.querySelectorAll('td')].map(td => td.textContent)]),"
        " failures: [...run.querySelectorAll('.reef-app-run-failure')].map(f => [f.querySelector('summary').textContent,"
        "   f.querySelector('.reef-app-run-output')?.textContent ?? null]),"
        " others: [...document.querySelectorAll('.reef-side .reef-app-run-pick')].map(b => b.dataset.run)}; }")


def c105_the_tests_tab_follows_its_run(page):
    """C105: a node's Tests tab shows its newest run as it goes, live and with no reload: how many tests are done and
    left, when it should end, by the command's last run, each binary, and each failure with its output; and the node's
    other runs, to pick."""
    run_id, command = "c105-tab", ["cargo", "test", "-p", "c105"]
    seen, waits = {}, {}
    run = ".reef-side .reef-app-run"
    try:
        page.goto(URL + "/plans/check/tested")
        wait_drawn(page)
        page.evaluate("() => { window.__kept = 'same page'; }")
        page.locator(".reef-viewport .reef-node", has_text="R1 Tested as it goes").click()
        page.wait_for_selector(".reef-side", timeout=5000)
        page.click("button[data-tab=tests]")
        # the box check's run, ended, is R1's newest so far
        waits["ended"] = shows(page, run + " .reef-app-run-timing", "Took 5.0 s")
        seen["ended"] = run_tab(page)
        # a new run on R1 building: the tab follows the newest, and lists the other
        seen["opened"] = run_opened(run_id, "R1", command)
        waits["building"] = shows(page, run + " .reef-app-run-state", "building")
        seen["building"] = run_tab(page)
        # its unit tests running, its API tests waiting, estimated from the box check's run of the same command
        seen["running report"] = run_report(run_id, 2100, "running", [
            run_binary("unittests src/lib.rs", 4, 1), run_binary("tests/api.rs", 3, 0, state="waiting", started=None)])
        waits["running"] = shows(page, run + " .reef-app-run-counts", "1 of 7 done, 6 left")
        seen["running"] = run_tab(page)
        # the unit tests done, one failed and its output told, the API tests running
        failure = {"binary": 0, "test": "tests::it_fails",
                   "output": "thread 'tests::it_fails' panicked at src/lib.rs:4:9:\nassertion `left == right` failed"}
        seen["failing report"] = run_report(run_id, 4100, "running", [
            run_binary("unittests src/lib.rs", 4, 3, 1, state="done", ended=4000),
            run_binary("tests/api.rs", 3, 1, started=4000)], [failure])
        waits["failing"] = shows(page, run + " .reef-app-run-counts", "5 of 7 done, 2 left, 1 failed")
        try:
            page.wait_for_function(
                "() => document.querySelector('.reef-side .reef-app-run-output')?.textContent.includes('src/lib.rs:4:9')",
                timeout=10000)
            waits["output"] = True
        except PlaywrightTimeout:
            waits["output"] = False
        seen["failing"] = run_tab(page)
        page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-tests-tab.png"))
        page.emulate_media(color_scheme="dark")
        page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-tests-tab-dark.png"))
        page.emulate_media(color_scheme="light")
        # it ends failed: how long it took, and no estimate
        seen["ended report"] = run_report(run_id, 6000, "failed", [
            run_binary("unittests src/lib.rs", 4, 3, 1, state="done", ended=4000),
            run_binary("tests/api.rs", 3, 3, started=4000, state="done", ended=5900)])
        waits["took"] = shows(page, run + " .reef-app-run-timing", "Took 6.0 s")
        # and the other run picked shows in its place
        page.click(".reef-side .reef-app-run-pick[data-run=c105-box]")
        try:
            page.wait_for_function(
                "() => document.querySelector('.reef-side .reef-app-run')?.dataset.run === 'c105-box'", timeout=5000)
            waits["picked"] = True
        except PlaywrightTimeout:
            waits["picked"] = False
        seen["kept"] = page.evaluate("() => window.__kept")
        seen["waits"] = waits
        ended, building = seen["ended"] or {}, seen["building"] or {}
        running, failing = seen["running"] or {}, seen["failing"] or {}
        check("C105 the Tests tab shows done, left, the ETA, each binary and each failure with its output, live",
              ended.get("id") == "c105-box" and ended.get("state") == "failed"
              and building.get("id") == run_id and building.get("others") == ["c105-box"]
              and (running.get("timing") or "").startswith("2.1 s so far, ends in about ")
              and "by its rate" not in (running.get("timing") or "")
              and running.get("rows") == [["s-running", "c105 unittests src/lib.rs", "running", "1 of 4", "2.0 s so far"],
                                          ["s-waiting", "c105 tests/api.rs", "waiting", "0 of 3", ""]]
              and failing.get("rows") == [["s-done failing", "c105 unittests src/lib.rs", "done", "4 of 4, 1 failed",
                                           "3.9 s"],
                                          ["s-running", "c105 tests/api.rs", "running", "1 of 3", "0.1 s so far"]]
              and len(failing.get("failures") or []) == 1
              and failing["failures"][0][0] == "tests::it_fails in c105 unittests src/lib.rs"
              and "assertion `left == right` failed" in (failing["failures"][0][1] or "")
              and seen["kept"] == "same page" and all(waits.values()),
              seen)
    finally:
        # the run stopped, should a step before its end have failed
        if seen.get("ended report") != 200:
            quietly(lambda: api("POST", f"/api/v1/test-runs/{run_id}", {"elapsed_ms": 7000, "state": "stopped"}))


def c108_binary(target, total, passed, failed=0, ended=900):
    """One of a C108 run's binaries, done, as `reef test` reports it."""
    return {"package": "c108", "target": target, "total": total, "guessed": False, "passed": passed,
            "failed": failed, "ignored": 0, "state": "done", "started_ms": 100, "ended_ms": ended}


def c108_run(run_id, elapsed, state, binaries, ended, failures=()):
    """Opens a C108 run on K1 building, then reports it ended with the tests it says ended, returning both statuses."""
    opened = {"id": run_id, "project": "check", "plan": "kept", "node": "K1", "host": "check-host",
              "cwd": str(WORK / "repo"), "command": ["cargo", "test", "-p", "c108"], "state": "building"}
    status, _ = api("POST", "/api/v1/test-runs", opened)
    reported, _ = api("POST", f"/api/v1/test-runs/{run_id}",
                      {"elapsed_ms": elapsed, "state": state, "binaries": binaries, "failures": list(failures),
                       "ended": [{"binary": b, "test": t, "outcome": o} for b, t, o in ended]})
    return status, reported


def c108_the_timeline_and_criteria_show_finished_runs(page):
    """C108: a node's test runs that ended are kept with it, and show on its Timeline live, each opening its run in
    the Tests tab; and each criterion naming a test that ran says how that test last ended on the node, the worst of
    several standing, and opens the run that found it, while one whose test never ran says nothing."""
    reef("plan", "new", "kept")
    put("kept", node_yaml("K1", "K1 Kept runs",
                          "acceptance:\n"
                          "- unit: It adds\n  test: crates/c108/src/lib.rs::tests::adds\n"
                          "- unit: It serves and fails\n"
                          "  test: crates/c108/src/lib.rs::tests::fails; crates/c108/tests/api.rs::serves\n"
                          "- unit: It never ran\n  test: crates/c108/src/lib.rs::tests::never\n"))
    seen, waits = {}, {}
    side = ".reef-side"
    try:
        page.goto(URL + "/plans/check/kept")
        wait_drawn(page)
        page.evaluate("() => { window.__kept = 'same page'; }")
        page.locator(".reef-viewport .reef-node", has_text="K1 Kept runs").click()
        page.wait_for_selector(side, timeout=5000)
        page.click("button[data-tab=timeline]")
        page.wait_for_selector(".reef-app-timeline-entry", timeout=10000)
        seen["tests before"] = page.locator(".reef-app-timeline-entry[data-kind=test]").count()
        # a first run passes, its unit and API tests told as they ended
        seen["first"] = c108_run("c108-first", 1000, "passed",
                                 [c108_binary("unittests src/lib.rs", 1, 1), c108_binary("tests/api.rs", 1, 1)],
                                 [(0, "tests::adds", "passed"), (1, "serves", "passed")])
        waits["first"] = shows(page, ".reef-app-timeline-entry[data-kind=test] .reef-app-timeline-what",
                               "tests passed: 2 of 2 in 1.0 s · cargo test -p c108")
        # then a second fails, running only the unit test that fails
        failure = {"binary": 0, "test": "tests::fails", "output": "thread 'tests::fails' panicked at src/lib.rs:9:5"}
        seen["second"] = c108_run("c108-second", 2000, "failed", [c108_binary("unittests src/lib.rs", 1, 0, 1)],
                                  [(0, "tests::fails", "failed")], [failure])
        waits["second"] = shows(page, ".reef-app-timeline-entry[data-kind=test] .reef-app-timeline-what",
                                "tests failed: 1 of 1 in 2.0 s · cargo test -p c108")
        try:
            page.wait_for_function(
                "() => document.querySelectorAll('.reef-app-timeline-entry[data-kind=test]').length === 2", timeout=10000)
        except PlaywrightTimeout:
            pass
        seen["timeline"] = page.locator(".reef-app-timeline-entry[data-kind=test]").evaluate_all(
            "els => els.map(e => [e.className, e.querySelector('.reef-app-timeline-what').textContent])")
        page.locator(side).screenshot(path=str(SHOTS / "reef-app-c108-timeline.png"))
        page.emulate_media(color_scheme="dark")
        page.locator(side).screenshot(path=str(SHOTS / "reef-app-c108-timeline-dark.png"))
        page.emulate_media(color_scheme="light")
        # the older run's line opens the Tests tab at it, though the newer is the node's newest
        page.locator(".reef-app-timeline-entry[data-kind=test].s-passed .reef-app-timeline-open").click()
        try:
            page.wait_for_function(
                "() => document.querySelector('.reef-side .reef-app-run')?.dataset.run === 'c108-first'", timeout=5000)
            waits["timeline opens"] = True
        except PlaywrightTimeout:
            waits["timeline opens"] = False
        seen["picked from the timeline"] = run_tab(page)
        # the criteria say how their tests last ended
        page.click(".reef-side .reef-app-tab:text-is('Details')")
        try:
            page.wait_for_function("() => document.querySelectorAll('.reef-side .reef-acc-test').length === 2",
                                   timeout=10000)
            waits["criteria"] = True
        except PlaywrightTimeout:
            waits["criteria"] = False
        seen["criteria"] = page.locator(".reef-side .reef-acc-item").evaluate_all(
            "els => els.map(e => { const t = e.querySelector('.reef-acc-test');"
            " return t && [t.className, t.dataset.run, t.textContent]; })")
        acceptance = page.locator(".reef-side .reef-acc")
        acceptance.screenshot(path=str(SHOTS / "reef-app-c108-criteria.png"))
        page.emulate_media(color_scheme="dark")
        acceptance.screenshot(path=str(SHOTS / "reef-app-c108-criteria-dark.png"))
        page.emulate_media(color_scheme="light")
        # and the failed criterion's result opens the run that failed it
        page.click(".reef-side .reef-acc-test.t-failed")
        try:
            page.wait_for_function(
                "() => document.querySelector('.reef-side .reef-app-run')?.dataset.run === 'c108-second'",
                timeout=5000)
            waits["criterion opens"] = True
        except PlaywrightTimeout:
            waits["criterion opens"] = False
        seen["picked from a criterion"] = run_tab(page)
        seen["kept"] = page.evaluate("() => window.__kept")
        seen["waits"] = waits
        criteria = seen["criteria"] or [None, None, None]
        first, second = criteria[0] or [None] * 3, criteria[1] or [None] * 3
        check("C108 the Timeline shows each finished run, and a criterion naming a test shows its last result",
              seen["tests before"] == 0 and seen["first"] == (200, 200) and seen["second"] == (200, 200)
              and seen["timeline"] == [
                  ["reef-app-timeline-entry test s-failed", "tests failed: 1 of 1 in 2.0 s · cargo test -p c108"],
                  ["reef-app-timeline-entry test s-passed", "tests passed: 2 of 2 in 1.0 s · cargo test -p c108"]]
              and (seen["picked from the timeline"] or {}).get("id") == "c108-first"
              and len(criteria) == 3 and criteria[2] is None
              and first[0] == "reef-acc-test t-passed" and first[1] == "c108-first"
              and (first[2] or "").startswith("✓ last run passed · ")
              and second[0] == "reef-acc-test t-failed" and second[1] == "c108-second"
              and (second[2] or "").startswith("✗ last run failed · 2 tests · ")
              and (seen["picked from a criterion"] or {}).get("id") == "c108-second"
              and seen["kept"] == "same page" and all(waits.values()),
              seen)
    finally:
        # each run stopped, should a step before its end have failed
        for run_id, step in (("c108-first", "first"), ("c108-second", "second")):
            if seen.get(step) != (200, 200):
                quietly(lambda run_id=run_id: api("POST", f"/api/v1/test-runs/{run_id}",
                                                  {"elapsed_ms": 9000, "state": "stopped"}))


def c105_a_run_on_no_node_shows_with_the_sessions(page):
    """C105: a test run on no node shows in the sessions panel, live: its host, command and state, how far it has got
    and when it should end, and once it ends, folded away under the runs that ended; no box draws it."""
    run_id, command = "c105-none", ["cargo", "test", "-p", "c105-none"]
    row = f".reef-app-sessions .reef-app-test-run[data-run={run_id}]"
    seen, waits = {}, {}
    try:
        page.goto(URL + "/plans/check/tested")
        wait_drawn(page)
        page.evaluate("() => { window.__kept = 'same page'; }")
        page.click(".reef-app-sessions-toggle")
        page.wait_for_selector(".reef-app-sessions", timeout=5000)
        # a run on no node, building, then halfway
        seen["opened"] = run_opened(run_id, None, command)
        page.wait_for_selector(row, timeout=10000)
        seen["building"] = page.inner_text(row)
        seen["running report"] = run_report(run_id, 3000, "running", [run_binary("unittests src/lib.rs", 5, 2)])
        waits["running"] = shows(page, row + " .reef-app-run-counts",
                                 "2 of 5 done, 3 left · ends in about 4 s, by its rate so far")
        seen["running"] = page.inner_text(row)
        seen["live"] = page.evaluate(f"() => !document.querySelector('{row}').closest('.reef-app-ended')")
        seen["boxes"] = box_bar(page)
        page.locator(".reef-app-sessions").screenshot(path=str(SHOTS / "reef-app-sessions-test-run.png"))
        # it passed: folded away under the runs that ended
        seen["ended report"] = run_report(
            run_id, 4000, "passed", [run_binary("unittests src/lib.rs", 5, 5, state="done", ended=3900)])
        try:
            page.wait_for_selector(f".reef-app-runs-ended .reef-app-test-run[data-run={run_id}]", state="attached",
                                   timeout=10000)
            waits["ended"] = True
        except PlaywrightTimeout:
            waits["ended"] = False
        seen["ended"] = page.evaluate(f"() => document.querySelector('{row}')?.textContent")
        seen["kept"] = page.evaluate("() => window.__kept")
        seen["waits"] = waits
        check("C105 a run on no node is shown with its project's sessions",
              seen["opened"] in (200, 201) and "check-host" in seen["building"] and "building" in seen["building"]
              and "cargo test -p c105-none" in seen["building"] and "Started by check" in seen["building"]
              and "running" in seen["running"] and seen["live"] and seen["boxes"] is None
              and "passed" in (seen["ended"] or "") and "took 4.0 s" in (seen["ended"] or "")
              and seen["kept"] == "same page" and all(waits.values()),
              seen)
    finally:
        # the run stopped, should a step before its end have failed, and the panel closed
        if seen.get("ended report") != 200:
            quietly(lambda: api("POST", f"/api/v1/test-runs/{run_id}", {"elapsed_ms": 5000, "state": "stopped"}))
        quietly(lambda: page.click(".reef-app-sessions .reef-app-queue-off"))


def c131_a_group_is_queued_as_its_members(page):
    """C131: Queue first and Queue last on a group queue each of its members that isn't done, a group within
    it as its own members, in plan order at the end picked, a member queued already moved rather than queued
    twice, from the node menu and the sidebar alike, and `reef queue ls` agrees."""
    reef("plan", "new", "members")
    put("members", MEMBERS)
    put("members", node_yaml("N1", "N1 On its own"))
    reef("queue", "add", "check/members/N1")
    full = lambda *ids: [f"check/members/{i}" for i in ids]
    # the project's queue as `reef queue ls --all` lists it, whichever plan the checkout picks, this plan's
    # entries alone
    listed = lambda: [line.split()[1] for line in reef("queue", "ls", "--all").splitlines()
                      if line[:1].isdigit() and line.split()[1].startswith("check/members/")]
    page.goto(URL + "/plans/check/members")
    wait_drawn(page)
    page.wait_for_selector(".reef-app-queue-entry")
    page.click("button[data-act=expand]")
    page.wait_for_timeout(300)
    head = lambda title: page.locator(".reef-viewport .reef-group .reef-head", has_text=title).first
    order_is = lambda nodes: page.wait_for_function(
        "nodes => JSON.stringify([...document.querySelectorAll('.reef-app-queue-entry')].map(e => e.dataset.node))"
        " === JSON.stringify(nodes)", arg=nodes, timeout=10000)
    seen = {}
    # Q1 queued last from its menu: its members not done, Q2's as its own, after N1
    menu_on(page, head("Q1 The members"))
    seen["menu titles"] = (page.get_attribute(".reef-app-menu [data-act=menu-queue-bottom]", "title"),
                           page.locator(".reef-app-menu [data-act=menu-unqueue]").count())
    page.click(".reef-app-menu [data-act=menu-queue-bottom]")
    last = full("N1", "Q2A", "Q2B", "Q1B", "Q1C")
    order_is(last)
    menu_gone(page)
    seen["queued last"] = (panel_order(page), listed())
    # Q2 queued first from its sidebar: its own members alone move, and no Off the queue for a group not
    # queued itself (Queue last would leave them where they are, since C217)
    menu_on(page, head("Q2 The inner group"))
    page.click(".reef-app-menu [data-act=menu-tab][data-tab=details]")
    page.wait_for_selector(".reef-side [data-act=queue-top]", timeout=5000)
    seen["sidebar off"] = page.locator(".reef-side [data-act=unqueue]").count()
    page.click(".reef-side [data-act=queue-top]")
    inner = full("Q2A", "Q2B", "N1", "Q1B", "Q1C")
    order_is(inner)
    seen["inner first"] = (panel_order(page), listed())
    page.screenshot(path=str(SHOTS / "reef-app-queue-members.png"))
    page.click(".reef-side .reef-close")
    # Q1 queued first from its menu: the members move to the top, each once, and N1 is left last
    menu_on(page, head("Q1 The members"))
    page.click(".reef-app-menu [data-act=menu-queue-top]")
    first = full("Q2A", "Q2B", "Q1B", "Q1C", "N1")
    order_is(first)
    menu_gone(page)
    seen["queued first"] = (panel_order(page), listed())
    # its entries taken off again, so no later check sees them
    reef("queue", "rm", *first)
    check("C131 a group is queued as its members, in plan order at the end picked, from its menu and sidebar",
          seen["menu titles"][0].startswith("Put each of its members not done and not queued last")
          and seen["menu titles"][1] == 0
          and seen["queued last"] == (last, last)
          and seen["sidebar off"] == 0 and seen["inner first"] == (inner, inner)
          and seen["queued first"] == (first, first),
          seen)


# a plan whose nodes wait on needs in turn, a done one, and a group with a done member, for C132
NEEDS = [
    node_yaml("R2", "R2 Done already", "status: done\n"),
    node_yaml("R0", "R0 Beside it", "needs: [R2]\n"),
    node_yaml("R1", "R1 The ground"),
    node_yaml("R3", "R3 On the ground", "needs: [R1, R2]\n"),
    """id: RG
title: "RG The walls"
description:
  why: "The walls are loose."
  what: "The walls stand."
nodes:
  - id: RG1
    title: "RG1 A wall"
    needs: [R3]
    description:
      why: "It is missing."
      what: "It is there."
  - id: RG2
    title: "RG2 Done already"
    status: done
    description:
      why: "It was missing."
      what: "It is there."
""",
    node_yaml("R4", "R4 The roof", "needs: [RG]\n"),
]


def c132_a_nodes_needs_are_queued_with_it(page):
    """C132: queuing a node whose needs aren't done or queued ahead of it asks whether to queue them, naming each in
    plan order. Yes queues each ahead of it, and `reef next` takes the first; no queues it alone; cancel queues nothing;
    and a node whose needs are all done is queued without asking, from the node menu and the sidebar alike."""
    reef("plan", "new", "needs")
    for yaml in NEEDS:
        put("needs", yaml)
    full = lambda *ids: [f"check/needs/{i}" for i in ids]
    # the plan's entries in the project's queue, as `reef queue ls --all` lists them
    listed = lambda: [line.split()[1] for line in reef("queue", "ls", "--all").splitlines()
                      if line[:1].isdigit() and line.split()[1].startswith("check/needs/")]
    page.goto(URL + "/plans/check/needs")
    wait_drawn(page)
    # the queue read, and empty, before anything is queued
    page.wait_for_selector(".reef-app-queue-empty")
    page.click(PLAN_VIEW + " button[data-act=expand]")
    page.wait_for_timeout(300)
    box = lambda title: page.locator(PLAN_VIEW + " .reef-viewport .reef-node", has_text=title).first
    order_is = lambda nodes: page.wait_for_function(
        "nodes => JSON.stringify([...document.querySelectorAll('.reef-app-queue-entry')].map(e => e.dataset.node))"
        " === JSON.stringify(nodes)", arg=nodes, timeout=10000)
    question = ".reef-app-question"
    asked = lambda: page.eval_on_selector_all(question + " .reef-app-question-needs li",
                                              "ls => ls.map(l => l.dataset.node)")
    answered = lambda: page.wait_for_function("() => !document.querySelector('.reef-app-question')", timeout=10000)
    seen = {}
    # R4 queued last from its menu asks about R1, R3 and RG1, in plan order, and the question outlives the menu
    menu_on(page, box("R4 The roof"))
    page.click(".reef-app-menu [data-act=menu-queue-bottom]")
    page.wait_for_selector(question, timeout=5000)
    menu_gone(page)
    seen["asked"] = (page.get_attribute(question, "data-node"), asked(),
                     page.inner_text(question + " .reef-app-question-head"),
                     page.evaluate("() => document.activeElement?.dataset.act"))
    page.screenshot(path=str(SHOTS / "reef-app-queue-needs.png"))
    # cancelling queues nothing
    page.click(question + " [data-act=queue-cancel]")
    answered()
    page.wait_for_timeout(500)
    seen["cancelled"] = (panel_order(page), listed())
    # asked again, yes queues them ahead of it in plan order, and next takes the first of them
    menu_on(page, box("R4 The roof"))
    page.click(".reef-app-menu [data-act=menu-queue-bottom]")
    page.wait_for_selector(question, timeout=5000)
    page.click(question + " [data-act=queue-with-needs]")
    answered()
    yes = full("R1", "R3", "RG1", "R4")
    order_is(yes)
    seen["yes"] = (panel_order(page), listed())
    report = reef("next", "--plan", "needs").splitlines()
    seen["next"] = next((report[k + 1].split()[0] for k, line in enumerate(report)
                         if line.startswith("Ready to start") and k + 1 < len(report)), None)
    # R0's need is done, so its sidebar queues it last without asking
    menu_on(page, box("R0 Beside it"))
    page.click(".reef-app-menu [data-act=menu-tab][data-tab=details]")
    page.wait_for_selector(".reef-side [data-act=queue-bottom]", timeout=5000)
    page.click(".reef-side [data-act=queue-bottom]")
    without = full("R1", "R3", "RG1", "R4", "R0")
    order_is(without)
    seen["without asking"] = (page.locator(question).count(), panel_order(page), listed())
    page.click(".reef-side .reef-close")
    # queued first, its needs would sit after it, so it asks again, and no puts it alone at the top
    menu_on(page, box("R4 The roof"))
    page.click(".reef-app-menu [data-act=menu-queue-top]")
    page.wait_for_selector(question, timeout=5000)
    seen["asked at the top"] = asked()
    page.click(question + " [data-act=queue-alone]")
    answered()
    alone = full("R4", "R1", "R3", "RG1", "R0")
    order_is(alone)
    seen["no"] = (panel_order(page), listed())
    # its sidebar asks alike: queued first again, yes moves its needs ahead of it
    menu_on(page, box("R4 The roof"))
    page.click(".reef-app-menu [data-act=menu-tab][data-tab=details]")
    page.wait_for_selector(".reef-side [data-act=queue-top]", timeout=5000)
    page.click(".reef-side [data-act=queue-top]")
    page.wait_for_selector(question, timeout=5000)
    seen["sidebar asked"] = asked()
    page.click(question + " [data-act=queue-with-needs]")
    answered()
    moved = full("R1", "R3", "RG1", "R4", "R0")
    order_is(moved)
    seen["sidebar yes"] = (panel_order(page), listed())
    page.click(".reef-side .reef-close")
    # its entries taken off again, so no later check sees them
    reef("queue", "rm", *moved)
    needs = full("R1", "R3", "RG1")
    check("C132 queuing a node asks about its needs not done or queued ahead of it, yes queues them ahead in plan order,"
          " no queues it alone, and one whose needs are done is queued without asking",
          seen["asked"] == ("R4", needs, "Queue R4's needs too?", "queue-with-needs")
          and seen["cancelled"] == ([], []) and seen["yes"] == (yes, yes) and seen["next"] == "R1"
          and seen["without asking"] == (0, without, without)
          and seen["asked at the top"] == needs and seen["no"] == (alone, alone)
          and seen["sidebar asked"] == needs and seen["sidebar yes"] == (moved, moved),
          seen)


# a milestone of four members not done and one done, and a node beside it, for C217
LASTS = [
    """id: LM1
title: "The last ones"
kind: milestone
description:
  why: "The last ones are loose."
  what: "The last ones are gathered."
nodes:
  - id: LA
    title: "LA First of them"
    description:
      why: "It is missing."
      what: "It is there."
  - id: LB
    title: "LB Placed early"
    description:
      why: "It is missing."
      what: "It is there."
  - id: LC
    title: "LC Third of them"
    description:
      why: "It is missing."
      what: "It is there."
  - id: LD
    title: "LD Fourth of them"
    description:
      why: "It is missing."
      what: "It is there."
  - id: LE
    title: "LE Done already"
    status: done
    description:
      why: "It was missing."
      what: "It is there."
""",
    node_yaml("LN", "LN Beside it"),
]


def c217_queue_last_leaves_queued_members_in_place(page):
    """C217: Queue last on a milestone adds only its members not done and not queued yet, at the end in plan order,
    leaving each queued already where it was; with all of them queued it greys out and says so, changing nothing;
    and Queue first still moves every member not done to the top in plan order, none queued twice."""
    reef("plan", "new", "lasts")
    for yaml in LASTS:
        put("lasts", yaml)
    full = lambda *ids: [f"check/lasts/{i}" for i in ids]
    # LB placed early, before LN
    for node in full("LB", "LN"):
        reef("queue", "add", node)
    # the plan's entries in the project's queue, as `reef queue ls --all` lists them
    listed = lambda: [line.split()[1] for line in reef("queue", "ls", "--all").splitlines()
                      if line[:1].isdigit() and line.split()[1].startswith("check/lasts/")]
    page.goto(URL + "/plans/check/lasts")
    wait_drawn(page)
    page.wait_for_selector(".reef-app-queue-entry")
    page.click(PLAN_VIEW + " button[data-act=expand]")
    page.wait_for_timeout(300)
    head = page.locator(PLAN_VIEW + " .reef-viewport .reef-group .reef-head", has_text="The last ones").first
    order_is = lambda nodes: page.wait_for_function(
        "nodes => JSON.stringify([...document.querySelectorAll('.reef-app-queue-entry')].map(e => e.dataset.node))"
        " === JSON.stringify(nodes)", arg=nodes, timeout=10000)
    # what a Queue last button is: whether it is greyed out, and its title
    button = lambda selector: (page.is_disabled(selector), page.get_attribute(selector, "title"))
    seen = {}
    # queued last from its menu: LB stays where it was, and the rest follow LN in plan order, LE left out
    menu_on(page, head)
    seen["title before"] = page.get_attribute(".reef-app-menu [data-act=menu-queue-bottom]", "title")
    page.click(".reef-app-menu [data-act=menu-queue-bottom]")
    last = full("LB", "LN", "LA", "LC", "LD")
    order_is(last)
    menu_gone(page)
    seen["queued last"] = (panel_order(page), listed())
    page.screenshot(path=str(SHOTS / "reef-app-queue-last-in-place.png"))
    # with every member not done queued, its menu greys Queue last out and says why, and a press changes nothing
    menu_on(page, head)
    seen["menu all queued"] = button(".reef-app-menu [data-act=menu-queue-bottom]")
    page.click(".reef-app-menu [data-act=menu-queue-bottom]", force=True)
    page.wait_for_timeout(500)
    seen["pressed anyway"] = (panel_order(page), listed())
    # and so does its sidebar
    page.click(".reef-app-menu [data-act=menu-tab][data-tab=details]")
    page.wait_for_selector(".reef-side [data-act=queue-bottom]", timeout=5000)
    seen["sidebar all queued"] = button(".reef-side [data-act=queue-bottom]")
    # LA and LC taken off, Queue first from the sidebar moves every member not done to the top in plan order,
    # LB and LD among them, each once
    reef("queue", "rm", *full("LA", "LC"))
    order_is(full("LB", "LN", "LD"))
    page.click(".reef-side [data-act=queue-top]")
    first = full("LA", "LB", "LC", "LD", "LN")
    order_is(first)
    seen["queued first"] = (panel_order(page), listed())
    page.click(".reef-side .reef-close")
    # its entries taken off again, so no later check sees them
    reef("queue", "rm", *first)
    all_queued = (True, "Every member not done is queued already")
    check("C217 Queue last on a milestone leaves its queued members in place and adds the rest at the end, greys out"
          " once all are queued, and Queue first moves them all to the top",
          (seen["title before"] or "").startswith("Put each of its members not done and not queued last")
          and seen["queued last"] == (last, last)
          and seen["menu all queued"] == all_queued and seen["pressed anyway"] == (last, last)
          and seen["sidebar all queued"] == all_queued
          and seen["queued first"] == (first, first),
          seen)


# a plan of three loose nodes and a group of two, for C138 to queue and badge
BADGES = [
    node_yaml("B1", "B1 First loose"),
    node_yaml("B2", "B2 Second loose"),
    node_yaml("B3", "B3 Third loose"),
    """id: BG
title: "BG The pair"
description:
  why: "The pair is loose."
  what: "The pair is gathered."
nodes:
  - id: BG1
    title: "BG1 One of the pair"
    description:
      why: "It is missing."
      what: "It is there."
  - id: BG2
    title: "BG2 The other of the pair"
    description:
      why: "It is missing."
      what: "It is there."
""",
]


def scoped_badges(page, scope):
    """Each of a scope's badges on the plan's canvas (C158), by the title of the box or frame it is on: whether it is on
    a box or a frame, its value and its tooltip, and its scope's text, empty for a compact one, and its classes."""
    return page.evaluate(
        "([svg, scope]) => Object.fromEntries([...document.querySelectorAll(svg + ` .reef-scoped[data-badge=${scope}]`)]"
        ".map(badge => {"
        " const on = badge.parentElement, frame = on.classList.contains('reef-group');"
        " const label = frame ? on.querySelector('.reef-group-title').textContent.replace('\u25be', '').trim()"
        " : on.querySelector('.reef-label').textContent;"
        " return [label, [frame ? 'frame' : 'box', badge.querySelector('.reef-scoped-value').textContent,"
        " badge.querySelector('title').textContent, badge.querySelector('.reef-scoped-scope')?.textContent ?? '',"
        " badge.getAttribute('class')]]; }))", [PLAN_SVG, scope])


def queued_badges(page):
    """Each queued node's badge on the plan's canvas, by the title of the box or frame it is on: whether it is on a box
    or a frame, its value and its tooltip."""
    return {label: found[:3] for label, found in scoped_badges(page, "queue").items()}


def badges_become(page, places):
    """Waits up to 10 s for the plan's badges to be the places given, by their boxes' titles, returning whether they
    were."""
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if {label: number for label, (_, number, _) in queued_badges(page).items()} == places:
            return True
        page.wait_for_timeout(100)
    return False


def c138_a_queued_nodes_box_shows_its_place(page):
    """C138: each queued node's box shows a badge with its place in the plan's queue and no other box does; queuing,
    moving or taking off a node, from the panel, the node menu or `reef queue`, moves its badge with no reload; and a
    group queued whole shows its badge on its box collapsed and on its frame's head open."""
    reef("plan", "new", "badges")
    for yaml in BADGES:
        put("badges", yaml)
    full = lambda node: f"check/badges/{node}"
    titles = {"B1": "B1 First loose", "B2": "B2 Second loose", "B3": "B3 Third loose", "BG": "BG The pair"}
    # the badges expected, by node, as their boxes' titles and values, the first of the work not done saying next
    places = lambda **nodes: {titles[node]: "next" if place == 1 else str(place) for node, place in nodes.items()}
    box = lambda title: page.locator(PLAN_SVG + " .reef-node", has_text=title)
    seen, waits = {}, {}
    try:
        page.goto(URL + "/plans/check/badges")
        wait_drawn(page)
        page.evaluate("() => { window.__kept = 'same page'; }")
        seen["none queued"] = queued_badges(page)
        # B1 then B2 queued from the terminal
        reef("queue", "add", full("B1"))
        reef("queue", "add", full("B2"))
        waits["terminal add"] = badges_become(page, places(B1=1, B2=2))
        seen["queued"] = queued_badges(page)
        # the panel's first entry moved down a place by its key
        page.wait_for_selector(".reef-app-queue-entry")
        page.locator(".reef-app-queue-entry").first.focus()
        page.keyboard.press("ArrowDown")
        waits["panel move"] = badges_become(page, places(B2=1, B1=2))
        # B3 queued first from its menu
        menu_on(page, box("B3 Third loose"))
        page.click(".reef-app-menu [data-act=menu-queue-top]")
        menu_gone(page)
        waits["menu first"] = badges_become(page, places(B3=1, B2=2, B1=3))
        # B1 taken off from its menu, then B2 from the terminal
        menu_on(page, box("B1 First loose"))
        page.click(".reef-app-menu [data-act=menu-unqueue]")
        menu_gone(page)
        waits["menu off"] = badges_become(page, places(B3=1, B2=2))
        reef("queue", "rm", full("B2"))
        waits["terminal off"] = badges_become(page, places(B3=1))
        # the group queued whole from the terminal is badged on its box while collapsed
        reef("queue", "add", full("BG"))
        waits["group collapsed"] = badges_become(page, places(B3=1, BG=2))
        seen["group collapsed"] = queued_badges(page)
        # and on its frame's head once open, and neither of its members is
        page.click("button[data-act=expand]")
        page.wait_for_timeout(300)
        waits["group open"] = badges_become(page, places(B3=1, BG=2))
        seen["group open"] = queued_badges(page)
        page.screenshot(path=str(SHOTS / "reef-app-queue-badges.png"))
        seen["kept"] = page.evaluate("() => window.__kept")
        seen["waits"] = waits
        check("C138 a queued node's box shows its place in the queue, and follows it from the panel, menu and terminal",
              seen["none queued"] == {}
              and seen["queued"] == {"B1 First loose": ["box", "next", "The loop takes it next"],
                                     "B2 Second loose": ["box", "2", "2nd of the queue's work not done"]}
              and seen["group collapsed"].get("BG The pair") == ["box", "2", "2nd of the queue's work not done"]
              and seen["group open"].get("BG The pair") == ["frame", "2", "2nd of the queue's work not done"]
              and seen["kept"] == "same page" and all(waits.values()),
              seen)
    finally:
        # its entries taken off again, so no later check sees them, past any not queued
        def unqueue():
            listed = reef("queue", "ls", "--all").split()
            held = [full(node) for node in titles if full(node) in listed]
            if held:
                reef("queue", "rm", *held)
        quietly(unqueue)


# C144's plan: a group whose second member is queued hidden while it is collapsed, a node of its
# own, and docs of one page
SHOWS = [
    """id: SG
title: "SG The shown pair"
description:
  why: "The pair is loose."
  what: "The pair is gathered."
nodes:
  - id: SG1
    title: "SG1 The first shown"
    description:
      why: "It is missing."
      what: "It is there."
  - id: SG2
    title: "SG2 The second shown"
    description:
      why: "It is missing."
      what: "It is there."
""",
    node_yaml("S1", "S1 Shown alone"),
]


def wait_side_node(page, node, timeout=5000):
    """Waits for the sidebar to show a node's tabs, by its id, returning the id it shows then, or None."""
    try:
        page.wait_for_function("(id) => document.querySelector('.reef-side .reef-id')?.textContent === id",
                               arg=node, timeout=timeout)
    except Exception:
        pass
    return side_node(page)


def side_node(page):
    """The id of the node whose tabs the sidebar shows, or None."""
    return page.evaluate("() => document.querySelector('.reef-side .reef-id')?.textContent ?? null")


# a plan of loose nodes for C158 to start, queue and comment on: S2 waits on S3, which is queued, S5 on S6, which
# isn't, and S7 is blocked; each need is put before what needs it
SCOPED = [
    node_yaml("S1", "S1 Worked first"),
    node_yaml("S3", "S3 Ready third"),
    node_yaml("S2", "S2 Waits on the third", "needs: [S3]\n"),
    node_yaml("S4", "S4 Left for last"),
    node_yaml("S6", "S6 Never queued"),
    node_yaml("S5", "S5 Waits on one not queued", "needs: [S6]\n"),
    node_yaml("S7", "S7 Stuck", "status: blocked\n"),
]


def badges_say(page, scope, said):
    """Waits up to 10 s for a scope's badges to say what is given, by their boxes' titles, returning whether they did."""
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if {label: found[1] for label, found in scoped_badges(page, scope).items()} == said:
            return True
        page.wait_for_timeout(100)
    return False


def c158_scoped_badges(page):
    """C158: a box's queue badge is a scoped label saying active for a node started, next for the first the loop takes
    after it, and the rest's places in the order the loop takes them, one waiting on a queued need counted after it, one
    waiting on a need not queued saying waiting and a blocked one blocked, neither counted; a node's comments badge
    counts its threads waiting on Claude, whole where its box has room and compact where it hasn't, and a reply from
    Claude turns it into a questions badge of another colour, each live."""
    reef("plan", "new", "scoped")
    for yaml in SCOPED:
        put("scoped", yaml)
    full = lambda node: f"check/scoped/{node}"
    titles = {"S1": "S1 Worked first", "S2": "S2 Waits on the third", "S3": "S3 Ready third", "S4": "S4 Left for last",
              "S5": "S5 Waits on one not queued", "S7": "S7 Stuck"}
    said = lambda **nodes: {titles[node]: value for node, value in nodes.items()}
    seen, waits = {}, {}
    try:
        page.goto(URL + "/plans/check/scoped")
        wait_drawn(page)
        page.evaluate("() => { window.__kept = 'same page'; }")
        # queued in order: S2 waits on S3 behind it, so S3 goes first; S5 waits on S6, never queued, and S7 is blocked
        for node in ["S1", "S2", "S3", "S4", "S5", "S7"]:
            reef("queue", "add", full(node))
        waits["queued"] = badges_say(page, "queue", said(S1="next", S2="3", S3="2", S4="4", S5="waiting",
                                                         S7="blocked"))
        # S1 started: it is active, S3 next, then S2 once S3 is done, and S4
        reef("start", "S1", "--plan", "scoped")
        waits["started"] = badges_say(page, "queue", said(S1="active", S2="3", S3="next", S4="4", S5="waiting",
                                                          S7="blocked"))
        seen["queue"] = scoped_badges(page, "queue")
        # a thread on S2, whose box has room for both its badges whole, and one on S4, whose box hasn't, wait on Claude
        thread = lambda node, body: api("POST", f"/api/v1/projects/check/plans/scoped/nodes/{node}/comments",
                                        {"target": {"on": "node"}, "body": body})
        seen["thread"], _ = thread("S2", "Why wait?")
        status, made = thread("S4", "Why last?")
        seen["thread"] = [seen["thread"], status]
        waits["comment"] = badges_say(page, "comments", said(S2="1", S4="1"))
        seen["comments"] = scoped_badges(page, "comments")
        # and Claude's reply leaves it waiting on the user, as a question
        number = made["added"]["thread"]["number"]
        replies = f"/api/v1/projects/check/plans/scoped/comments/{number}/replies"
        seen["reply"] = api("POST", replies, {"body": "Should it go first?", "by": "claude"})[0]
        waits["question"] = badges_say(page, "questions", said(S4="1"))
        waits["no comments"] = badges_say(page, "comments", said(S2="1"))
        seen["questions"] = scoped_badges(page, "questions")
        # the badges' two colours, their scope's fill and their value half's
        seen["fills"] = page.evaluate(
            "(svg) => Object.fromEntries([...document.querySelectorAll(svg + ' .reef-scoped')].map(b => {"
            " const half = b.querySelector('.reef-scoped-half');"
            " return [b.dataset.badge + ' ' + b.dataset.value, [getComputedStyle(b.querySelector('.reef-scoped-key')).fill,"
            " half ? getComputedStyle(half).fill : null]]; }))", PLAN_SVG)
        page.screenshot(path=str(SHOTS / "reef-app-scoped-badges.png"))
        seen["kept"] = page.evaluate("() => window.__kept")
        seen["waits"] = waits
        fills = seen["fills"]
        # each whole badge's fill differs from its value half's, and the queue's states, the comments and the questions
        # differ in colour
        two_tone = all(key != half for key, half in fills.values() if half is not None)
        names = ["queue active", "queue next", "queue 3", "queue waiting", "queue blocked", "comments 1", "questions 1"]
        keys = [fills.get(name, [None])[0] for name in names]
        check("C158 the queue badge says active, next or a place, and the comments badge turns into a question on "
              "Claude's reply, as two-tone scoped labels",
              seen["queue"] == {"S1 Worked first": ["box", "active", "Being worked on now", "queue",
                                                    "reef-scoped k-queue s-active"],
                                "S2 Waits on the third": ["box", "3", "3rd of the queue's work not done", "queue",
                                                          "reef-scoped k-queue s-place"],
                                "S3 Ready third": ["box", "next", "The loop takes it next", "queue",
                                                   "reef-scoped k-queue s-next"],
                                "S4 Left for last": ["box", "4", "4th of the queue's work not done", "queue",
                                                     "reef-scoped k-queue s-place"],
                                "S5 Waits on one not queued": ["box", "waiting", "Waits on a need the queue doesn't hold",
                                                               "queue", "reef-scoped k-queue s-waiting"],
                                "S7 Stuck": ["box", "blocked", "Blocked, so the loop passes it over", "queue",
                                             "reef-scoped k-queue s-blocked"]}
              and seen["thread"] == [200, 200] and seen["reply"] == 200
              and seen["comments"] == {"S2 Waits on the third": ["box", "1", "1 comment thread waits on Claude",
                                                                 "comments", "reef-scoped k-comments s-count"],
                                       "S4 Left for last": ["box", "1", "1 comment thread waits on Claude", "",
                                                            "reef-scoped k-comments s-count compact"]}
              and seen["questions"] == {"S4 Left for last": ["box", "1", "1 thread waits on your answer to Claude",
                                                             "", "reef-scoped k-questions s-count compact"]}
              and two_tone and None not in keys and len(set(keys)) == len(keys)
              and seen["kept"] == "same page" and all(waits.values()),
              seen)
    finally:
        # its entries taken off again, so no later check sees them, past any not queued
        def unqueue():
            listed = reef("queue", "ls", "--all").split()
            held = [full(node) for node in titles if full(node) in listed]
            if held:
                reef("queue", "rm", *held)
        quietly(unqueue)


def c144_a_queue_entrys_click_shows_its_node(page):
    """C144: a click on a queue entry, or Enter on a focused one, selects its node on the canvas, opening the collapsed
    group hiding it and panning to it, with its tabs in the sidebar; a press on its grip, a drag of it and its ×
    select nothing; and with the docs in the main area it is only selected, the docs staying, while with the docs in
    the sidebar its tabs take their place."""
    reef("plan", "new", "shows")
    for yaml in SHOWS:
        put("shows", yaml)
    source = WORK / "shows-README.md"
    source.write_text("# The shown book\n\nWhere it starts.\n")
    reef("page", "put", "shows/README.md", str(source), "--plan", "shows")
    reef("plan", "docs", "shows", "shows")
    full = lambda node: f"check/shows/{node}"
    entry = lambda node: f".reef-app-queue-entry[data-node='{full(node)}']"
    seen = {}
    try:
        # SG2, hidden in its collapsed group, then S1, queued from the terminal
        reef("queue", "add", full("SG2"))
        reef("queue", "add", full("S1"))
        page.goto(URL + "/plans/check/shows")
        wait_plan_drawn(page)
        page.wait_for_selector(entry("S1"), timeout=10000)
        page.evaluate("() => { window.__kept = 'same page'; }")
        before = plan_state(page)
        seen["before"] = {"camera": before["camera"],
                          "SG2 drawn": any("SG2 The second shown" in text for _, text in before["boxes"])}
        # a click on SG2's entry opens its group, selects it, pans to it and shows its tabs
        page.click(entry("SG2") + " .reef-app-queue-title")
        wait_side_node(page, "SG2")
        page.wait_for_timeout(400)
        clicked = plan_state(page)
        where = page.evaluate("""([svg, title]) => {
            const box = [...document.querySelectorAll(svg + ' .reef-node')].find(e => e.textContent.includes(title));
            const side = document.querySelector('.reef-side');
            if (!box || !side) return null;
            const b = box.getBoundingClientRect(), s = document.querySelector(svg).getBoundingClientRect();
            const free = side.getBoundingClientRect().left;
            const x = b.left + b.width / 2, y = b.top + b.height / 2;
            return {inside: x > s.left && x < free && y > s.top && y < s.bottom,
                    off_middle: Math.round(Math.abs(x - (s.left + free) / 2))};
        }""", [PLAN_SVG, "SG2 The second shown"])
        seen["clicked"] = {"node": clicked["node"], "selected": clicked["selected"], "where": where,
                           "SG2 drawn": any("SG2 The second shown" in text for _, text in clicked["boxes"]),
                           "panned": clicked["camera"] != before["camera"]}
        page.screenshot(path=str(SHOTS / "reef-app-queue-shows.png"))
        page.click(".reef-side .reef-close")
        page.wait_for_timeout(200)
        # Enter on S1's entry, focused, does the same
        page.locator(entry("S1")).focus()
        page.keyboard.press("Enter")
        quiet = {"enter": wait_side_node(page, "S1"), "enter selected": plan_state(page)["selected"]}
        page.click(".reef-side .reef-close")
        page.wait_for_timeout(200)
        # a press on S1's grip that never moves shows nothing
        page.click(entry("S1") + " .reef-app-queue-grip")
        page.wait_for_timeout(400)
        quiet["grip"] = side_node(page)
        # nor does a drag of it above SG2
        grip = page.locator(entry("S1") + " .reef-app-queue-grip").bounding_box()
        top = page.locator(entry("SG2")).bounding_box()
        x = grip["x"] + grip["width"] / 2
        page.mouse.move(x, grip["y"] + grip["height"] / 2)
        page.mouse.down()
        page.mouse.move(x, top["y"] + 2, steps=8)
        page.mouse.up()
        first_entry_is(page, full("S1"))
        page.wait_for_timeout(400)
        quiet["drag"] = side_node(page)
        quiet["dragged"] = panel_order(page)
        # nor does its ×, which takes it off
        page.click(entry("S1") + " .reef-app-queue-off")
        page.wait_for_function("(node) => !document.querySelector(`.reef-app-queue-entry[data-node='${node}']`)",
                               arg=full("S1"), timeout=10000)
        page.wait_for_timeout(400)
        quiet["off"] = side_node(page)
        quiet["off selected"] = plan_state(page)["selected"]
        quiet["left"] = panel_order(page)
        # the docs in the main area: SG2's entry clicked opens its tabs, the docs staying in the diagram's place
        page.click(".reef-app-bar [data-pane=docs]")
        wait_pane_heading(page, "main", "The shown book")
        page.click(entry("SG2") + " .reef-app-queue-title")
        wait_side_node(page, "SG2")
        page.wait_for_timeout(300)
        in_main = plan_state(page)
        page.screenshot(path=str(SHOTS / "reef-app-queue-shows-docs.png"))
        page.click(".reef-side .reef-close")
        # the graph back, and the docs in the sidebar: SG2's entry clicked shows its tabs in their place
        docs_to_side(page)
        wait_pane_heading(page, "side", "The shown book")
        docs_side = pane_heading(page, "side")
        page.click(entry("SG2") + " .reef-app-queue-title")
        wait_side_node(page, "SG2")
        page.wait_for_timeout(300)
        in_side = plan_state(page)
        page.click(".reef-side .reef-close")
        kept = page.evaluate("() => window.__kept")
        check("C144 a queue entry's click selects its node, opening its group and panning to it, with its tabs",
              seen["before"]["SG2 drawn"] is False and seen["clicked"]["node"] == "SG2"
              and "SG2" in (seen["clicked"]["selected"] or "") and seen["clicked"]["SG2 drawn"]
              and seen["clicked"]["panned"] and (where or {}).get("inside") is True and kept == "same page",
              seen)
        check("C144 Enter on an entry selects its node, and its grip, a drag or its × selects nothing",
              quiet["enter"] == "S1" and "S1" in (quiet["enter selected"] or "") and quiet["grip"] is None
              and quiet["drag"] is None and quiet["dragged"] == [full("S1"), full("SG2")]
              and quiet["off"] is None and quiet["off selected"] is None and quiet["left"] == [full("SG2")],
              quiet)
        check("C144 with the docs in the main area an entry's click only selects its node, and in the sidebar its "
              "tabs take their place",
              in_main["node"] == "SG2" and in_main["main"] == "The shown book" and in_main["camera"] is None
              and not in_main["toolbar"] and docs_side == "The shown book" and in_side["node"] == "SG2"
              and in_side["side"] is None and "SG2" in (in_side["selected"] or ""),
              {"in main": {k: in_main[k] for k in ["node", "main", "camera", "toolbar"]}, "docs side": docs_side,
               "in side": {k: in_side[k] for k in ["node", "side", "selected"]}})
    finally:
        # its entries taken off again, so no later check sees them, past any not queued
        def unqueue():
            listed = reef("queue", "ls", "--all").split()
            held = [full(node) for node in ["SG2", "S1"] if full(node) in listed]
            if held:
                reef("queue", "rm", *held)
        quietly(unqueue)


# C139's plan: a node for each state a queue entry shows but missing, once each is set, H3 waiting on H2
HIDING = [
    node_yaml("H1", "H1 Done already"),
    node_yaml("H2", "H2 Ready to go"),
    node_yaml("H3", "H3 Waits on H2", "needs: [H2]\n"),
    node_yaml("H4", "H4 Under way"),
    node_yaml("H5", "H5 Stuck"),
]


def queue_panel(page):
    """The queue panel as C139 reads it: each entry's name, place and state, in order, whether its Hide done switch
    is on, and what its head says it hides, if anything."""
    return page.evaluate("""() => ({
        entries: [...document.querySelectorAll('.reef-app-queue-entry')].map(e =>
            [e.dataset.node, e.querySelector('.reef-app-queue-place')?.textContent, e.dataset.state]),
        hiding: document.querySelector('.reef-app-queue [data-act=hide-done]')?.getAttribute('aria-checked') ?? null,
        hidden: document.querySelector('.reef-app-queue-hidden')?.textContent ?? null,
    })""")


def panel_becomes(page, nodes, timeout=10000):
    """Waits for the queue panel's entries to be these nodes, in order, returning whether they became them."""
    try:
        page.wait_for_function(
            "nodes => JSON.stringify([...document.querySelectorAll('.reef-app-queue-entry')].map(e => e.dataset.node))"
            " === JSON.stringify(nodes)", arg=nodes, timeout=timeout)
        return True
    except Exception:
        return False


def state_badges(page):
    """Each queue entry's state badge (C139), by its entry's state: its fill and its text's colour as RGBA bytes,
    painted on a canvas so any CSS colour reads alike, the contrast between them as WCAG measures it, whether its fill
    is opaque, its corner radius and its text."""
    return page.evaluate("""() => {
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 1;
        const ctx = canvas.getContext('2d', { willReadFrequently: true });
        const rgba = (colour) => {
            ctx.clearRect(0, 0, 1, 1);
            ctx.fillStyle = '#000';
            ctx.fillStyle = colour;
            ctx.fillRect(0, 0, 1, 1);
            return [...ctx.getImageData(0, 0, 1, 1).data];
        };
        const lum = (rgb) => rgb.slice(0, 3).map(v => {
            v /= 255;
            return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
        }).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
        const contrast = (a, b) => {
            const [hi, lo] = [lum(a), lum(b)].sort((p, q) => q - p);
            return Math.round((hi + 0.05) / (lo + 0.05) * 100) / 100;
        };
        return Object.fromEntries([...document.querySelectorAll('.reef-app-queue-entry')].map(entry => {
            const badge = entry.querySelector('.reef-app-queue-state');
            const style = getComputedStyle(badge);
            const fill = rgba(style.backgroundColor), text = rgba(style.color);
            return [entry.dataset.state, { fill: fill.join(','), text: text.join(','), contrast: contrast(fill, text),
                                          opaque: fill[3] === 255, radius: style.borderRadius,
                                          label: badge.textContent }];
        }));
    }""")


def badges_read(badges):
    """Whether a theme's state badges read as C139 asks: one for each state shown, each an opaque pill of a colour of
    its own, its text at least 4.5 times as bright or dark as its fill."""
    states = {"ready", "done", "waiting", "in-progress", "blocked"}
    return (set(badges) == states and len({b["fill"] for b in badges.values()}) == len(states)
            and all(b["opaque"] and b["contrast"] >= 4.5 and b["radius"] not in ("", "0px")
                    for b in badges.values()))


def c139_hide_done_and_state_badges(page):
    """C139: the queue panel's Hide done switch leaves done entries out and says how many it hides, each entry shown
    keeping its place in the whole queue and a key moving it over hidden ones, and is kept across a reload; an entry
    set done while it is on leaves the list with no reload and comes back when set back; and each entry's state is a
    badge filled with its state's colour, readable in the light and dark themes."""
    reef("plan", "new", "hiding")
    for yaml in HIDING:
        put("hiding", yaml)
    full = lambda node: f"check/hiding/{node}"
    names = lambda *ids: [full(i) for i in ids]
    # the plan's entries in the project's queue, as `reef queue ls --all` lists them
    listed = lambda: [line.split()[1] for line in reef("queue", "ls", "--all").splitlines()
                      if line[:1].isdigit() and line.split()[1].startswith("check/hiding/")]
    entry = lambda node, place, state: [full(node), place, state]
    seen, waits = {}, {}
    try:
        # queued from the terminal, then each set to the state it shows but ready and waiting
        for node in ["H2", "H1", "H3", "H4", "H5"]:
            reef("queue", "add", full(node))
        reef("status", "H1", "done", "--plan", "hiding")
        reef("status", "H4", "in-progress", "--plan", "hiding")
        reef("status", "H5", "blocked", "--plan", "hiding")
        page.goto(URL + "/plans/check/hiding")
        wait_drawn(page)
        waits["all shown"] = panel_becomes(page, names("H2", "H1", "H3", "H4", "H5"))
        seen["off"] = queue_panel(page)
        # each state's badge, in the light theme and the dark
        light = state_badges(page)
        page.locator(".reef-app-queue").screenshot(path=str(SHOTS / "reef-app-queue-states.png"))
        page.emulate_media(color_scheme="dark")
        page.wait_for_timeout(200)
        dark = state_badges(page)
        page.locator(".reef-app-queue").screenshot(path=str(SHOTS / "reef-app-queue-states-dark.png"))
        page.emulate_media(color_scheme="light")
        # Hide done switched on leaves H1 out, the rest at their places in the whole queue, H1 still queued
        page.click(".reef-app-queue [data-act=hide-done]")
        waits["hidden"] = panel_becomes(page, names("H2", "H3", "H4", "H5"))
        seen["on"] = queue_panel(page)
        seen["still queued"] = listed()
        # ArrowDown on H2 steps over the hidden H1, landing just after H3
        page.locator(f".reef-app-queue-entry[data-node='{full('H2')}']").focus()
        page.keyboard.press("ArrowDown")
        waits["key move"] = panel_becomes(page, names("H3", "H2", "H4", "H5"))
        seen["moved"] = {"panel": queue_panel(page), "ls": listed()}
        page.screenshot(path=str(SHOTS / "reef-app-queue-hide-done.png"))
        # kept across a reload
        page.reload()
        wait_drawn(page)
        waits["reloaded"] = panel_becomes(page, names("H3", "H2", "H4", "H5"))
        seen["reloaded"] = queue_panel(page)
        # H2 set done from the terminal leaves the list with no reload, and comes back once set back
        page.evaluate("() => { window.__kept = 'same page'; }")
        reef("status", "H2", "done", "--plan", "hiding")
        waits["gone done"] = panel_becomes(page, names("H3", "H4", "H5"))
        seen["gone done"] = queue_panel(page)
        reef("status", "H2", "todo", "--plan", "hiding")
        waits["back"] = panel_becomes(page, names("H3", "H2", "H4", "H5"))
        seen["back"] = queue_panel(page)
        seen["kept"] = page.evaluate("() => window.__kept")
        # and switched off, every entry shows again
        page.click(".reef-app-queue [data-act=hide-done]")
        waits["off again"] = panel_becomes(page, names("H1", "H3", "H2", "H4", "H5"))
        seen["off again"] = queue_panel(page)
        seen["waits"] = waits
        check("C139 Hide done leaves done entries out at their places, says how many, moves over them by key, and "
              "is kept across a reload",
              seen["off"] == {"entries": [entry("H2", "1.", "ready"), entry("H1", "2.", "done"),
                                          entry("H3", "3.", "waiting"), entry("H4", "4.", "in-progress"),
                                          entry("H5", "5.", "blocked")], "hiding": "false", "hidden": None}
              and seen["on"] == {"entries": [entry("H2", "1.", "ready"), entry("H3", "3.", "waiting"),
                                             entry("H4", "4.", "in-progress"), entry("H5", "5.", "blocked")],
                                 "hiding": "true", "hidden": "1 done hidden"}
              and seen["still queued"] == names("H2", "H1", "H3", "H4", "H5")
              and seen["moved"]["ls"] == names("H1", "H3", "H2", "H4", "H5")
              and [e[1] for e in seen["moved"]["panel"]["entries"]] == ["2.", "3.", "4.", "5."]
              and seen["reloaded"]["hiding"] == "true" and seen["reloaded"]["hidden"] == "1 done hidden"
              and seen["off again"]["hiding"] == "false" and seen["off again"]["hidden"] is None
              and len(seen["off again"]["entries"]) == 5
              and all(waits[k] for k in ["all shown", "hidden", "key move", "reloaded", "off again"]),
              {k: seen[k] for k in ["off", "on", "still queued", "moved", "reloaded", "off again"]} | {"waits": waits})
        check("C139 an entry set done while Hide done is on leaves the list with no reload, and comes back when set back",
              seen["gone done"] == {"entries": [entry("H3", "2.", "ready"), entry("H4", "4.", "in-progress"),
                                                entry("H5", "5.", "blocked")], "hiding": "true",
                                    "hidden": "2 done hidden"}
              and seen["back"] == {"entries": [entry("H3", "2.", "waiting"), entry("H2", "3.", "ready"),
                                               entry("H4", "4.", "in-progress"), entry("H5", "5.", "blocked")],
                                   "hiding": "true", "hidden": "1 done hidden"}
              and seen["kept"] == "same page" and waits["gone done"] and waits["back"],
              {k: seen[k] for k in ["gone done", "back", "kept"]})
        check("C139 each entry's state is a badge filled with its state's colour, readable in the light and dark themes",
              badges_read(light) and badges_read(dark) and light["ready"]["fill"] != dark["ready"]["fill"],
              {"light": light, "dark": dark})
    finally:
        # the switch put back off, and its entries taken off again, so no later check sees them
        def unqueue():
            queued = reef("queue", "ls", "--all").split()
            held = [node for node in names("H1", "H2", "H3", "H4", "H5") if node in queued]
            if held:
                reef("queue", "rm", *held)
        quietly(lambda: page.evaluate("() => localStorage.removeItem('reef:queue-hide-done')"), unqueue)


# C146's plan: a group open around a node of every kind, a generic node, a milestone collapsed and one open, so
# a kind's badge shows on a box, a collapsed group's box and an open group's frame
KINDED = """id: KS
kind: { milestone: 1 }
title: "Every kind"
collapsed: false
description:
  why: "Kinds are not drawn."
  what: "Kinds are drawn."
nodes:
  - { id: F1, kind: feature, title: "A feature", status: done, description: { why: "w", what: "w" } }
  - { id: I2, kind: issue, title: "An issue", needs: [F1], description: { why: "w", what: "w" } }
  - { id: O3, kind: optimization, title: "An optimization", needs: [F1], description: { why: "w", what: "w" } }
  - { id: X4, kind: spike, title: "A spike", description: { why: "w", what: "w" } }
  - { id: Q5, kind: question, title: "A question", needs: [X4], description: { why: "w", what: "w" } }
  - { id: R6, kind: refactor, title: "R6 A refactor", needs: [X4], description: { why: "w", what: "w" } }
  - { id: D7, kind: docs, title: "D7 Some docs", needs: [I2], description: { why: "w", what: "w" } }
  - { id: H8, kind: chore, title: "H8 A chore", needs: [O3], description: { why: "w", what: "w" } }
  - { id: G9, title: "G9 Generic work", needs: [Q5], description: { why: "w", what: "w" } }
  - id: M10
    kind: milestone
    title: "A milestone collapsed"
    needs: [R6]
    description: { why: "w", what: "w" }
    nodes:
      - { id: F11, kind: feature, title: "Inside it", description: { why: "w", what: "w" } }
  - id: M12
    kind: milestone
    title: "A milestone open"
    collapsed: false
    needs: [D7]
    description: { why: "w", what: "w" }
    nodes:
      - { id: F13, kind: feature, title: "Its member", description: { why: "w", what: "w" } }
      - { id: I14, kind: issue, title: "Its fix", needs: [F13], description: { why: "w", what: "w" } }
"""

# The badges C146's plan draws, by where each is and its tooltip
KINDED_BADGES = sorted([
    ["frame", "Milestone 1"], ["frame", "Milestone 12"], ["group", "Milestone 10"],
    ["box", "Feature 1"], ["box", "Issue 2"], ["box", "Optimization 3"], ["box", "Spike 4"], ["box", "Question 5"],
    ["box", "Refactor"], ["box", "Docs"], ["box", "Chore"], ["box", "Feature 13"], ["box", "Issue 14"],
])


def kind_badges(page, root):
    """Each kind's badge under a root (C146): where it is (a box, a collapsed group's box, an open group's frame, or
    the sidebar's head), its tooltip, its kind's class, and the contrast of its name's text on its fill and of its
    number's text on its tint as WCAG measures it, each painted on a canvas so any CSS colour reads alike."""
    return page.evaluate("""([root]) => {
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 1;
        const ctx = canvas.getContext('2d', { willReadFrequently: true });
        const rgba = (colour) => {
            ctx.clearRect(0, 0, 1, 1);
            ctx.fillStyle = '#000';
            ctx.fillStyle = colour;
            ctx.fillRect(0, 0, 1, 1);
            return [...ctx.getImageData(0, 0, 1, 1).data];
        };
        const lum = (rgb) => rgb.slice(0, 3).map(v => {
            v /= 255;
            return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
        }).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
        const contrast = (a, b) => {
            const [hi, lo] = [lum(a), lum(b)].sort((p, q) => q - p);
            return Math.round((hi + 0.05) / (lo + 0.05) * 100) / 100;
        };
        return [...document.querySelectorAll(root + ' .reef-kind')].map(badge => {
            const svg = badge instanceof SVGElement;
            // an SVG badge's colours are fills, an HTML badge's its backgrounds and text colours
            const paint = (sel, html) => rgba(getComputedStyle(badge.querySelector(sel))[svg ? 'fill' : html]);
            const host = svg ? badge.closest('.reef-group, .reef-node') : null;
            const on = !svg ? 'sidebar' : host.classList.contains('reef-group') ? 'frame'
                : host.classList.contains('collapsed') ? 'group' : 'box';
            const label = contrast(paint(svg ? '.reef-kind-key' : '.reef-kind-label', 'backgroundColor'),
                                   paint('.reef-kind-label', 'color'));
            const number = badge.querySelector('.reef-kind-num')
                ? contrast(paint(svg ? '.reef-kind-tint' : '.reef-kind-num', 'backgroundColor'),
                           paint('.reef-kind-num', 'color'))
                : null;
            return { on, title: svg ? badge.querySelector('title').textContent : badge.getAttribute('title'),
                     kind: [...badge.classList].find(c => c.startsWith('kind-')), label, number,
                     before_id: !svg && !!badge.nextElementSibling?.classList.contains('reef-id') };
        });
    }""", [root])


def kinds_read(badges):
    """Whether every badge reads: its name's text and any number's at least 4.5 times as bright or dark as what
    they sit on."""
    return bool(badges) and all(b["label"] >= 4.5 and (b["number"] is None or b["number"] >= 4.5) for b in badges)


def placed(badges):
    """The badges' places and tooltips, sorted, as KINDED_BADGES lists them."""
    return sorted([b["on"], b["title"]] for b in badges)


def search_select(page, view, text):
    """Selects a node by a search for it in a view, taken with Enter, which opens its sidebar wherever its box is
    drawn, even under the toolbar. The plan page's view searches in its bar's one field (C182), and a book's in its
    toolbar."""
    field = APP_SEARCH if view == PLAN_VIEW else view + " .reef-search"
    page.fill(field, text)
    page.wait_for_timeout(200)
    page.press(field, "Enter")


def c146_a_kinds_badge(page):
    """C146: a node's kind is drawn as a badge, its name filled in its colour beside its number, on its box, on a
    collapsed group's box and in an open group's frame, the same in the app and in a book, and none on a generic
    node; the sidebar's head draws it before the id; and every badge reads in the light and dark themes, in the app
    and in a book."""
    reef("plan", "new", "kinded")
    put("kinded", KINDED)
    seen = {}
    box = lambda root, title: page.locator(root + " .reef-node", has_text=title).first
    # the app's canvas and a feature's sidebar, in the light theme and the dark
    page.goto(URL + "/plans/check/kinded")
    wait_drawn(page)
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        seen[f"app {theme}"] = kind_badges(page, PLAN_SVG)
        page.locator(PLAN_VIEW).screenshot(path=str(SHOTS / f"reef-app-kinds-{theme}.png"))
        search_select(page, PLAN_VIEW, "A feature")
        page.wait_for_selector(".reef-side .reef-badges .reef-kind")
        seen[f"app sidebar {theme}"] = kind_badges(page, ".reef-side .reef-badges")
        page.locator(".reef-side").first.screenshot(path=str(SHOTS / f"reef-app-kind-sidebar-{theme}.png"))
        page.click(".reef-side .reef-close")
        page.wait_for_timeout(200)
    page.emulate_media(color_scheme="light")
    seen["app generic"] = box(PLAN_SVG, "G9 Generic work").locator(".reef-kind").count()
    # the same plan in a book, in mdbook's light theme and its coal
    html = book_of({"kinded": ("Every kind", KINDED, '\n```reef\nlayout = "page"\n```\n')}, name="kinds-book")
    for theme in ["light", "coal"]:
        page.goto(f"file://{html}")
        page.evaluate(f"() => localStorage.setItem('mdbook-theme', '{theme}')")
        page.reload()
        wait_drawn(page)
        seen[f"book {theme}"] = kind_badges(page, ".reef")
        page.locator(".reef").first.screenshot(path=str(SHOTS / f"reef-book-kinds-{theme}.png"))
        search_select(page, ".reef", "A feature")
        page.wait_for_selector(".reef-side .reef-badges .reef-kind")
        seen[f"book sidebar {theme}"] = kind_badges(page, ".reef-side .reef-badges")
        page.locator(".reef-side").first.screenshot(path=str(SHOTS / f"reef-book-kind-sidebar-{theme}.png"))
    seen["book generic"] = box(".reef", "G9 Generic work").locator(".reef-kind").count()
    quietly(lambda: page.evaluate("() => localStorage.removeItem('mdbook-theme')"))
    canvases = ["app light", "app dark", "book light", "book coal"]
    sidebars = ["app sidebar light", "app sidebar dark", "book sidebar light", "book sidebar coal"]
    check("C146 a kind's badge is on its box, a collapsed group's box and an open group's frame, the same in the "
          "app and in a book, and a generic node has none",
          all(placed(seen[k]) == KINDED_BADGES for k in canvases)
          and seen["app generic"] == 0 and seen["book generic"] == 0,
          {k: placed(seen[k]) for k in canvases} | {"generic": [seen["app generic"], seen["book generic"]]})
    check("C146 the sidebar's head draws a node's kind, its name and its number, before its id",
          all([(b["title"], b["kind"], b["number"] is not None, b["before_id"]) for b in seen[k]]
              == [("Feature 1", "kind-feature", True, True)] for k in sidebars),
          {k: seen[k] for k in sidebars})
    check("C146 every kind's badge reads in the light and dark themes, on the canvas and in the sidebar, in the app "
          "and in a book",
          all(kinds_read(seen[k]) for k in canvases + sidebars),
          {k: [(b["title"], b["label"], b["number"]) for b in seen[k]] for k in canvases + sidebars})


MUTED = """id: MG
title: "MG Muted kinds"
collapsed: false
description:
  why: "Every kind looks alike."
  what: "A kind can be muted."
nodes:
  - id: F1
    kind: feature
    title: "A feature"
    description: { why: "w", what: "w" }
    acceptance:
      - unit: It holds
      - unit: It holds again
        status: met
      - feature: It shows
  - { id: F2, kind: feature, title: "Another feature", needs: [F1], description: { why: "w", what: "w" } }
  - { id: I3, kind: issue, title: "An issue", needs: [F1], description: { why: "w", what: "w" } }
  - { id: X4, kind: spike, title: "A spike", needs: [I3], description: { why: "w", what: "w" } }
  - { id: G5, title: "G5 Generic work", needs: [X4], description: { why: "w", what: "w" } }
"""
# the kind chips MUTED draws, each with whether it is on, all on
MUTED_CHIPS = [["kind:feature", "true"], ["kind:issue", "true"], ["kind:spike", "true"], ["kind:generic", "true"]]
# a book's page with two views of the plan, which follow each other
TWO_VIEWS = '\n```reef\nexpand = "all"\n```\n\nAgain:\n\n```reef\nexpand = "all"\ndirection = "LR"\n```\n'


def muting(page, root, nth=0):
    """What a view mutes (C147): each box's and frame's opacity by its title, each arrow's by its ends' titles, its
    toolbar's kind chips and whether each is on, its root's mute classes, and how many criteria chips its toolbar
    holds."""
    return page.evaluate("""([root, nth]) => {
        const view = document.querySelectorAll(root)[nth];
        const name = (g) => (g.querySelector('.reef-label') || g.querySelector('.reef-group-title'))
            .textContent.replace('▾', '').trim();
        const items = {};
        view.querySelectorAll('.reef-viewport .reef-node, .reef-viewport .reef-group')
            .forEach(g => { items[g.dataset.item] = g; });
        const opacity = (el) => Math.round(+getComputedStyle(el).opacity * 100) / 100;
        const boxes = {};
        Object.values(items).forEach(g => { boxes[name(g)] = opacity(g); });
        const arrows = {};
        view.querySelectorAll('.reef-viewport .reef-edge').forEach(e => {
            arrows[name(items[e.dataset.from]) + ' -> ' + name(items[e.dataset.to])] = opacity(e);
        });
        return {
            boxes, arrows,
            chips: [...view.querySelectorAll('.reef-toolbar .reef-kind-chip')]
                .map(c => [c.dataset.act, c.getAttribute('aria-pressed')]),
            mutes: [...view.classList].filter(c => c.startsWith('reef-mute-')),
            criteria_chips: view.querySelectorAll('.reef-toolbar .reef-acc-chip').length,
        };
    }""", [root, nth])


def features_muted(seen):
    """Whether a view mutes the features alone: their boxes and the arrow between them faded, every other box and
    arrow whole, its root's class saying so and the feature chip off."""
    faded = {"A feature", "Another feature"}
    return (all((o < 0.5) == (b in faded) for b, o in seen["boxes"].items())
            and all((o < 0.5) == (a == "A feature -> Another feature") for a, o in seen["arrows"].items())
            and "A feature -> An issue" in seen["arrows"] and seen["mutes"] == ["reef-mute-feature"]
            and seen["chips"][0] == ["kind:feature", "false"] and seen["chips"][1:] == MUTED_CHIPS[1:])


def none_muted(seen):
    """Whether a view mutes nothing: every box and arrow whole and every chip on."""
    return (all(o == 1 for o in seen["boxes"].values()) and all(o == 1 for o in seen["arrows"].values())
            and len(seen["boxes"]) == 6 and len(seen["arrows"]) == 4 and seen["mutes"] == []
            and seen["chips"] == MUTED_CHIPS)


def criteria_shown(page, scope):
    """The kinds of criteria F1's sidebar lists, the kinds of its box's pills, and whether its unit chip is on."""
    return page.evaluate("""([scope]) => {
        const root = scope ? document.querySelectorAll(scope)[0] : document;
        const box = [...root.querySelectorAll('.reef-viewport .reef-node')]
            .find(g => g.querySelector('.reef-label').textContent.trim() === 'A feature');
        const kind = (el) => [...el.classList].find(c => c.startsWith('k-'));
        return {
            listed: [...root.querySelectorAll('.reef-side .reef-acc-item')].map(kind),
            pills: [...box.querySelectorAll('.reef-acc-pill')].map(kind),
            unit_on: root.querySelector('.reef-side .reef-acc-chip.k-unit').getAttribute('aria-pressed'),
        };
    }""", [scope])


def c147_kind_chips_mute_the_rest(page):
    """C147: the toolbar holds a chip for each kind the plan has, in the app and in a book. Switching one off mutes
    its boxes and the arrows between them with no new layout, and on brings them back. The chips' state is kept
    across a reload and every view on a book's page follows it. The criteria chips leave the toolbar, and the
    sidebar's Acceptance chips still hide and show each kind of criteria."""
    reef("plan", "new", "muted")
    put("muted", MUTED)
    seen = {}
    chip = lambda root: page.locator(root + " .reef-toolbar [data-act='kind:feature']").first
    # the app's canvas, with nothing muted yet
    page.goto(URL + "/plans/check/muted")
    wait_drawn(page)
    page.evaluate("() => localStorage.removeItem('reef:kinds')")
    page.reload()
    wait_drawn(page)
    page.wait_for_timeout(400)
    seen["app at first"] = muting(page, PLAN_VIEW)
    # the features muted, with no new layout
    draws = page.get_attribute(PLAN_VIEW, "data-draws")
    chip(PLAN_VIEW).click()
    page.wait_for_timeout(400)
    seen["app muted"] = muting(page, PLAN_VIEW)
    seen["app layouts"] = [draws, page.get_attribute(PLAN_VIEW, "data-draws")]
    page.locator(PLAN_VIEW).screenshot(path=str(SHOTS / "reef-app-kinds-muted.png"))
    # still muted after a reload, and shown again by the chip
    page.reload()
    wait_drawn(page)
    page.wait_for_timeout(400)
    seen["app reloaded"] = muting(page, PLAN_VIEW)
    chip(PLAN_VIEW).click()
    page.wait_for_timeout(400)
    seen["app shown"] = muting(page, PLAN_VIEW)
    # the sidebar's Acceptance chips hide and show a kind of criteria, in the list and on the box
    search_select(page, PLAN_VIEW, "F1")
    page.wait_for_selector(".reef-side .reef-acc-chip.k-unit")
    page.wait_for_timeout(300)
    seen["app criteria"] = [criteria_shown(page, None)]
    page.click(".reef-side .reef-acc-chip.k-unit")
    page.wait_for_timeout(400)
    seen["app criteria"].append(criteria_shown(page, None))
    page.locator(".reef-side").first.screenshot(path=str(SHOTS / "reef-app-acc-sidebar-chips.png"))
    page.click(".reef-side .reef-acc-chip.k-unit")
    page.wait_for_timeout(400)
    seen["app criteria"].append(criteria_shown(page, None))
    page.click(".reef-side .reef-close")
    # a book's page with two views, the first's chip muting in both, and nothing laid out again
    views = ".reef.reef-mounted"
    html = book_of({"muted": ("Muted kinds", MUTED, TWO_VIEWS)}, name="muted-book")
    page.goto(f"file://{html}")
    page.evaluate("() => localStorage.removeItem('reef:kinds')")
    page.reload()
    page.wait_for_function("() => document.querySelectorAll('.reef.reef-mounted .reef-node').length >= 10")
    seen["book at first"] = [muting(page, views, 0), muting(page, views, 1)]
    page.evaluate("() => document.querySelectorAll('.reef.reef-mounted').forEach(v => v.removeAttribute('data-layout-ms'))")
    page.locator(views).nth(0).locator(".reef-toolbar [data-act='kind:feature']").click()
    page.wait_for_timeout(400)
    seen["book muted"] = [muting(page, views, 0), muting(page, views, 1)]
    seen["book laid out"] = page.evaluate(
        "() => [...document.querySelectorAll('.reef.reef-mounted')].map(v => v.hasAttribute('data-layout-ms'))")
    page.locator(views).nth(1).screenshot(path=str(SHOTS / "reef-book-kinds-muted.png"))
    # kept across a reload, in both views
    page.reload()
    page.wait_for_function("() => document.querySelectorAll('.reef.reef-mounted .reef-node').length >= 10")
    page.wait_for_timeout(400)
    seen["book reloaded"] = [muting(page, views, 0), muting(page, views, 1)]
    # the second view's chip shows them again in both
    page.locator(views).nth(1).locator(".reef-toolbar [data-act='kind:feature']").click()
    page.wait_for_timeout(400)
    seen["book shown"] = [muting(page, views, 0), muting(page, views, 1)]
    # the sidebar's Acceptance chips in a book
    first = page.locator(views).nth(0)
    first.locator(".reef-search").fill("F1")
    page.wait_for_timeout(200)
    first.locator(".reef-search").press("Enter")
    first.locator(".reef-side .reef-acc-chip.k-unit").wait_for()
    seen["book criteria"] = [criteria_shown(page, views)]
    first.locator(".reef-side .reef-acc-chip.k-unit").click()
    page.wait_for_timeout(400)
    seen["book criteria"].append(criteria_shown(page, views))
    first.locator(".reef-side .reef-acc-chip.k-unit").click()
    page.wait_for_timeout(400)
    seen["book criteria"].append(criteria_shown(page, views))
    quietly(lambda: page.evaluate("() => localStorage.removeItem('reef:kinds')"))
    at_first = [seen["app at first"]] + seen["book at first"]
    check("C147 the toolbar holds a chip for each kind the plan has, and no criteria chips, in the app and in a "
          "book",
          all(s["chips"] == MUTED_CHIPS and s["criteria_chips"] == 0 for s in at_first),
          {k: [s["chips"], s["criteria_chips"]] for k, s in zip(["app", "book 1", "book 2"], at_first)})
    check("C147 a kind's chip switched off mutes its boxes and the arrows between them with no new layout, and on "
          "brings them back",
          all(none_muted(s) for s in at_first) and features_muted(seen["app muted"])
          and seen["app layouts"][0] == seen["app layouts"][1] and none_muted(seen["app shown"])
          and all(features_muted(s) for s in seen["book muted"]) and seen["book laid out"] == [False, False]
          and all(none_muted(s) for s in seen["book shown"]),
          {"app": [seen["app at first"], seen["app muted"], seen["app shown"]], "app layouts": seen["app layouts"],
           "book": seen["book muted"], "book laid out": seen["book laid out"], "book shown": seen["book shown"]})
    check("C147 the chips' state is kept across a reload, and every view on a book's page follows it",
          features_muted(seen["app reloaded"]) and all(features_muted(s) for s in seen["book muted"])
          and all(features_muted(s) for s in seen["book reloaded"]),
          {"app reloaded": seen["app reloaded"], "book muted": seen["book muted"],
           "book reloaded": seen["book reloaded"]})
    shown = {"listed": ["k-unit", "k-unit", "k-feature"], "pills": ["k-unit", "k-feature"], "unit_on": "true"}
    hidden = {"listed": ["k-feature"], "pills": ["k-feature"], "unit_on": "false"}
    check("C147 the criteria chips leave the toolbar, and the sidebar's Acceptance chips still hide and show each "
          "kind of criteria",
          all(s["criteria_chips"] == 0 for s in at_first)
          and seen["app criteria"] == [shown, hidden, shown] and seen["book criteria"] == [shown, hidden, shown],
          {"app": seen["app criteria"], "book": seen["book criteria"]})


# C148's plan: a group of three features, one done, one blocked and one waiting on it, and an issue
REGISTERED = """id: RG
title: "RG The registered work"
collapsed: false
description:
  why: "Work is not listed by kind."
  what: "Work is listed by kind."
nodes:
  - { id: C3, kind: feature, title: "Fast reads", status: done, description: { why: "Reads are slow.", what: "Reads are fast." } }
  - { id: C8, kind: feature, title: "Quiet logs", needs: [C5], description: { why: "Logs are loud.", what: "Logs are quiet." } }
  - { id: C5, kind: feature, title: "Paced writes", status: blocked, description: { why: "Writes burst.", what: "Writes are paced." } }
  - { id: C6, kind: issue, title: "A crash on start", description: { why: "It crashes on start.", what: "It starts." } }
"""
# whether C148's plan has been made, by the run's first check that needs it
REGISTERED_MADE = []


def registered_plan():
    """C148's plan, `registers`, made once."""
    if REGISTERED_MADE:
        return
    reef("plan", "new", "registers")
    put("registers", REGISTERED)
    REGISTERED_MADE.append("registers")


def register_lists(page, root):
    """A register's headings and the names each of its lists holds, in order, inside the given root, or None."""
    return page.evaluate("""(root) => {
        const register = document.querySelector(root + ' .reef-register');
        if (!register) return null;
        const heads = [...register.querySelectorAll('h2')];
        return {
            heads: heads.map((h) => h.textContent.trim()),
            lists: heads.map((h) => {
                const next = h.nextElementSibling;
                if (!next || next.tagName !== 'TABLE') return [];
                return [...next.querySelectorAll('tbody tr .reef-register-name')].map((td) => td.textContent.trim());
            }),
            numbers: [...register.querySelectorAll('tbody .reef-register-num')].map((td) => td.textContent.trim()),
            texts: [...register.querySelectorAll('tbody .reef-register-text')].map((td) => td.textContent.trim()),
            badges: [...register.querySelectorAll('tbody .reef-badge')].map((b) => b.textContent.trim()),
            links: [...register.querySelectorAll('tbody .reef-register-name a')]
                .map((a) => a.getAttribute('data-goto') || a.getAttribute('href')),
        };
    }""", root)


def c148_the_docs_end_with_the_registers(page):
    """C148: a plan's docs end with a Registers part, a chapter for each kind its nodes have, and a register's chapter
    lists the kind's nodes done then open, in number order, each with its what or its why, in the light theme and the
    dark; a node set done moves to the done list with no reload, and a name opens its node."""
    registered_plan()
    page.goto(URL + "/plans/check/registers/docs/registers/feature.md")
    wait_heading(page, "Features")
    try:
        page.wait_for_selector(".reef-app-book-main .reef-register", timeout=10000)
    except PlaywrightTimeout:
        pass
    bar = page.inner_text(".reef-app-book-bar")
    opened = docs_state(page)
    first = register_lists(page, ".reef-app-book-main")
    for theme in ["light", "dark"]:
        page.emulate_media(color_scheme=theme)
        page.wait_for_timeout(200)
        page.locator(".reef-app-book-main").screenshot(path=str(SHOTS / f"reef-app-registers-{theme}.png"))
    page.emulate_media(color_scheme="light")
    check("C148 a plan's docs end with its registers, and a register lists its kind's nodes done then open, in number "
          "order, with their whats and whys",
          "Registers" in bar and opened["listed"][-2:] == ["Features", "Issues"]
          and first is not None and first["heads"] == ["Delivered 1", "Planned 2"]
          and first["lists"] == [["Fast reads"], ["Paced writes", "Quiet logs"]]
          and first["numbers"] == ["3", "5", "8"]
          and first["texts"] == ["Reads are fast.", "Writes burst.", "Logs are loud."]
          and first["badges"] == ["done", "blocked", "to do"] and first["links"] == ["C3", "C5", "C8"],
          {"bar": bar, "listed": opened["listed"], "register": first})
    # a node set done from the terminal moves to the done list, the page as it was
    page.evaluate("() => { window.__kept = 'same page'; }")
    reef("status", "C5", "done", "--plan", "registers")
    try:
        page.wait_for_function("() => [...document.querySelectorAll('.reef-app-book-main .reef-register h2')]"
                               ".map((h) => h.textContent.trim())[0] === 'Delivered 2'", timeout=10000)
    except PlaywrightTimeout:
        pass
    moved = register_lists(page, ".reef-app-book-main")
    kept = page.evaluate("() => window.__kept")
    page.locator(".reef-app-book-main").screenshot(path=str(SHOTS / "reef-app-registers-moved.png"))
    check("C148 a node set done moves to its register's done list without a reload",
          moved is not None and moved["lists"] == [["Fast reads", "Paced writes"], ["Quiet logs"]]
          and moved["texts"][:2] == ["Reads are fast.", "Writes are paced."] and kept == "same page",
          {"register": moved, "no reload": kept})
    # a name opens its node, on the plan's page with the node shown
    page.click(".reef-app-book-main .reef-register a[data-goto='C8']")
    try:
        page.wait_for_function("() => document.querySelector('.reef-side .reef-id')?.textContent.trim() === 'C8'",
                               timeout=10000)
    except PlaywrightTimeout:
        pass
    shown = page.evaluate("() => document.querySelector('.reef-side .reef-id')?.textContent.trim() ?? null")
    check("C148 a register's name opens its node", shown == "C8", {"sidebar": shown, "url": page.url})


def c148_an_exported_book_draws_the_registers(page):
    """C148: `reef export` writes a plan's registers as pages its summary lists last, and mdbook-reef draws each in the
    built book, every name leading to its node's chapter, in mdbook's light theme and its coal."""
    registered_plan()
    repo = WORK / "repo"
    book = repo / "registers-book"
    if book.exists():
        shutil.rmtree(book)
    reef("export", "registers-book", "--plan", "registers")
    # the repo's own mdbook-reef, as the book's preprocessor and its viewer
    mdbook_reef = REEF / "target/release/mdbook-reef"
    run(mdbook_reef, "install", str(book), "--no-skill")
    toml = book / "book.toml"
    toml.write_text(toml.read_text().replace("[preprocessor.reef]\n", f'[preprocessor.reef]\ncommand = "{mdbook_reef}"\n', 1))
    run("mdbook", "build", str(book))
    summary = (book / "src/SUMMARY.md").read_text()
    seen = {}
    for theme in ["light", "coal"]:
        page.goto(f"file://{book / 'book/registers/feature.html'}")
        page.evaluate(f"() => localStorage.setItem('mdbook-theme', '{theme}')")
        page.reload()
        page.wait_for_selector("main .reef-register", timeout=10000)
        seen[theme] = register_lists(page, "main")
        page.locator("main").screenshot(path=str(SHOTS / f"reef-book-registers-{theme}.png"))
    quietly(lambda: page.evaluate("() => localStorage.removeItem('mdbook-theme')"))
    # its sidebar lists the part and its chapters
    chapters = page.inner_text("#mdbook-sidebar, .sidebar, nav")
    listed = summary.rstrip().endswith("# Registers\n\n- [Features](registers/feature.md)\n- [Issues](registers/issue.md)")
    drawn = seen["light"]
    check("C148 `reef export` writes the registers as pages its summary lists last, and the built book draws them, "
          "each name leading to its node's chapter",
          listed and "Registers" in chapters and drawn is not None and drawn == seen["coal"]
          and drawn["lists"] == [["Fast reads", "Paced writes"], ["Quiet logs"]]
          and all(link.endswith("001-rg.html") for link in drawn["links"]) and len(drawn["links"]) == 3,
          {"summary": summary[-120:], "register": drawn})

def c87_http_lands_on_https(page):
    """C87: a server that names no certificate serves reef's own, made under its `certs`, over HTTPS and HTTP/2, and
    a page asked for over http:// lands there, its path kept."""
    # asked for over plain HTTP, and sent on
    answer = page.goto(URL.replace("https://", "http://") + "/plans/check/first?from=http")
    wait_drawn(page)
    sent_from = answer.request.redirected_from
    first_hop = sent_from.response() if sent_from else None
    seen = {
        "landed": page.url,
        "first hop": (sent_from.url, first_hop.status) if sent_from and first_hop else None,
        "protocol": page.evaluate("() => performance.getEntriesByType('navigation')[0].nextHopProtocol"),
        "issuer": (answer.security_details() or {}).get("issuer"),
        "own ca": (WORK / "certs/ca.pem").is_file(),
        "said": [line for line in (WORK / "server.log").read_text().splitlines() if "reef's own certificate" in line],
    }
    check("C87 a server naming no certificate serves its own over HTTPS, and http:// lands there",
          seen["landed"] == URL + "/plans/check/first?from=http" and seen["first hop"]
          == (URL.replace("https://", "http://") + "/plans/check/first?from=http", 307)
          and seen["protocol"] == "h2" and "reef's own CA" in (seen["issuer"] or "") and seen["own ca"]
          and any("(made now)" in line for line in seen["said"]), seen)


def c13_every_plan_opens(page):
    """C13: every plan the picker lists opens its own page."""
    page.goto(URL + "/")
    page.wait_for_selector(".reef-app-plans a")
    links = page.eval_on_selector_all(".reef-app-plans a", "links => links.map(a => a.textContent)")
    opened = []
    for name in links:
        # open it from the picker, and see the page name its plan
        page.goto(URL + "/")
        page.click(f".reef-app-plans a:text-is('{name}')")
        page.wait_for_selector(".reef-app-plan-name")
        opened.append(page.inner_text(".reef-app-plan-name"))
    page.screenshot(path=str(SHOTS / "reef-app-plan.png"))
    check("C13 every plan opens from the picker", opened == [f"check/{name}" for name in links] and len(links) >= 2,
          {"listed": links, "opened": opened})


def signed_reef(*args):
    """Runs the reef CLI against C48's server, with a credentials file of the check's own."""
    return run(REEF / "target/debug/reef", "--conf", SIGN_IN_WORK / "reef.toml",
               "--credentials", SIGN_IN_WORK / "credentials.toml", *args, cwd=SIGN_IN_WORK / "repo")


def c48_a_browser_signs_in_and_reaches_its_plan(browser):
    """C48: a browser that signs in reaches its plan, and signing out sends it back to sign in."""
    # a server of its own that asks every caller to sign in, with a user, a project and a plan
    if SIGN_IN_WORK.exists():
        shutil.rmtree(SIGN_IN_WORK)
    repo = SIGN_IN_WORK / "repo"
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "init.defaultBranch=main", "init", "-q")
    (SIGN_IN_WORK / "reef.toml").write_text(
        f'{api_section(SIGN_IN_URL, SIGN_IN_WORK)}'
        f'[shoal]\ndata = "{SIGN_IN_WORK / "shoal"}"\ncores = 1\n'
    )
    server = start(SIGN_IN_WORK / "reef.toml", SIGN_IN_URL, SIGN_IN_WORK / "server.log")
    try:
        password = SIGN_IN_WORK / "password"
        password.write_text(PASSWORD + "\n")
        signed_reef("user", "add", "ada", "--password-file", password)
        signed_reef("login", "--user", "ada", "--password-file", password)
        signed_reef("project", "add", "check", "--repo", repo)
        signed_reef("plan", "new", "first")
        first = SIGN_IN_WORK / "a1.yaml"
        first.write_text(node_yaml("A1", "A1 The first"))
        signed_reef("node", "put", first)
        context = browser.new_context(viewport={"width": 1400, "height": 900}, ignore_https_errors=True)
        page = context.new_page()
        page.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
        # a plan's page sends a browser that isn't signed in to sign in, and back after
        page.goto(SIGN_IN_URL + "/plans/check/first")
        landed = page.url.removeprefix(SIGN_IN_URL)
        # a wrong password stays there, saying so
        page.fill("#name", "ada")
        page.fill("#password", "not the password")
        page.click("button[type=submit]")
        page.wait_for_selector(".problem")
        wrong = (page.url.removeprefix(SIGN_IN_URL).startswith("/sign-in"), page.inner_text(".problem"))
        page.screenshot(path=str(SHOTS / "reef-app-sign-in.png"))
        # the right one reaches the plan, signed in as ada
        page.fill("#password", PASSWORD)
        page.click("button[type=submit]")
        page.wait_for_selector(".reef-app-plan-name", timeout=20000)
        wait_drawn(page)
        reached = (page.url.removeprefix(SIGN_IN_URL), page.inner_text(".reef-app-plan-name"),
                   page.inner_text(".reef-app-user-name"))
        cookie = next(c for c in context.cookies() if c["name"] == "reef_sign_in")
        flags = {"httpOnly": cookie["httpOnly"], "sameSite": cookie["sameSite"], "secure": cookie["secure"]}
        # the change stream carries the cookie: a put from the terminal shows without a reload
        second = SIGN_IN_WORK / "a2.yaml"
        second.write_text(node_yaml("A2", "A2 The second"))
        signed_reef("node", "put", second)
        page.wait_for_function("() => document.querySelector('.reef-viewport').textContent.includes('A2 The second')",
                               timeout=10000)
        # the page's own fetches carry it, and another browser's don't
        inside = page.evaluate("() => fetch('/api/v1/projects').then(r => r.status)")
        other = browser.new_context(ignore_https_errors=True)
        stranger = other.new_page()
        # from the stylesheet, a page of this origin anyone may open, since the sign-in page's
        # policy lets no script fetch anything
        stranger.goto(SIGN_IN_URL + "/reef.css")
        outside = stranger.evaluate("() => fetch('/api/v1/projects').then(r => r.status)")
        blocked = stranger.goto(SIGN_IN_URL + "/sign-in") and stranger.evaluate(
            "() => fetch('/api/v1/me').then(() => 'fetched', () => 'blocked')")
        other.close()
        page.screenshot(path=str(SHOTS / "reef-app-signed-in.png"))
        # signing out from the menu under the name sends it back to sign in, and its old cookie signs nothing in
        kept = context.cookies()
        sign_out(page)
        page.wait_for_url("**/sign-in**")
        signed_out = page.url.removeprefix(SIGN_IN_URL)
        context.add_cookies(kept)
        page.goto(SIGN_IN_URL + "/plans/check/first")
        again = page.url.removeprefix(SIGN_IN_URL)
        context.close()
        check("C48 a browser that signs in reaches its plan, and signing out sends it back to sign in",
              landed == "/sign-in?next=%2Fplans%2Fcheck%2Ffirst" and wrong[0] and "don't match" in wrong[1]
              and reached == ("/plans/check/first", "check/first", "ada")
              and flags == {"httpOnly": True, "sameSite": "Strict", "secure": True}
              and inside == 200 and outside == 401 and blocked == "blocked" and signed_out == "/sign-in"
              and again.startswith("/sign-in?next="),
              {"landed": landed, "wrong": wrong, "reached": reached, "cookie": flags, "fetch inside": inside,
               "fetch outside": outside, "sign-in page fetches": blocked, "signed out": signed_out, "old cookie": again})
    finally:
        stop(server)


def origin_reef(*args):
    """Runs the reef CLI against C51's server, over its loopback port, with credentials of its own."""
    return run(REEF / "target/debug/reef", "--conf", ORIGIN_WORK / "reef.toml",
               "--credentials", ORIGIN_WORK / "credentials.toml", *args, cwd=ORIGIN_WORK / "repo")


class QuietPages(http.server.SimpleHTTPRequestHandler):
    """Serves the page of another origin, saying nothing of each request."""

    def log_message(self, format, *args):
        """Logs nothing, so the check's output stays its own."""


ELSEWHERE_PAGE = """<!doctype html>
<title>Another origin</title>
<form id="out" method="post" action="{url}/sign-out"><button>Sign out</button></form>
<form id="queue" method="post" action="{url}/app/queue" enctype="text/plain">
<input name='{{"project":"check","plan":"first","' value='"}}'><button>Queue</button></form>
"""


def c51_a_cross_origin_write_is_refused(browser):
    """C51: a page on another port of this host posts with the cookie and is refused, while the app's own writes
    go through, and on either port, this host's or other hosts', the app is reached with a Secure cookie."""
    # a server of its own, on its loopback port and other hosts' beside it, asking every caller to sign in, with a
    # user and a plan
    if ORIGIN_WORK.exists():
        shutil.rmtree(ORIGIN_WORK)
    repo = ORIGIN_WORK / "repo"
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "init.defaultBranch=main", "init", "-q")
    run("openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
        "-keyout", ORIGIN_WORK / "key.pem", "-out", ORIGIN_WORK / "cert.pem", "-days", "1", "-subj", "/CN=localhost",
        "-addext", "subjectAltName=DNS:localhost,IP:127.0.0.1")
    (ORIGIN_WORK / "reef.toml").write_text(
        f'{api_section(ORIGIN_URL, ORIGIN_WORK)}'
        f'[api.tls]\naddress = "{ORIGIN_TLS.removeprefix("https://")}"\n'
        f'cert = "{ORIGIN_WORK / "cert.pem"}"\nkey = "{ORIGIN_WORK / "key.pem"}"\n\n'
        f'[shoal]\ndata = "{ORIGIN_WORK / "shoal"}"\ncores = 1\n'
    )
    server = start(ORIGIN_WORK / "reef.toml", ORIGIN_URL, ORIGIN_WORK / "server.log")
    # the page of another origin, on another port of the same host and over HTTPS too, so the same site, served
    # with the certificate reef made for this host
    pages = ORIGIN_WORK / "elsewhere"
    pages.mkdir()
    (pages / "index.html").write_text(ELSEWHERE_PAGE.format(url=ORIGIN_URL))
    handler = functools.partial(QuietPages, directory=str(pages))
    elsewhere = http.server.ThreadingHTTPServer(("127.0.0.1", int(ELSEWHERE.rsplit(":", 1)[1])), handler)
    served = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    served.load_cert_chain(ORIGIN_WORK / "certs/cert.pem", ORIGIN_WORK / "certs/key.pem")
    elsewhere.socket = served.wrap_socket(elsewhere.socket, server_side=True)
    threading.Thread(target=elsewhere.serve_forever, daemon=True).start()
    try:
        password = ORIGIN_WORK / "password"
        password.write_text(PASSWORD + "\n")
        origin_reef("user", "add", "ada", "--password-file", password)
        origin_reef("login", "--user", "ada", "--password-file", password)
        origin_reef("project", "add", "check", "--repo", repo)
        origin_reef("plan", "new", "first")
        first = ORIGIN_WORK / "a1.yaml"
        first.write_text(node_yaml("A1", "A1 The first"))
        origin_reef("node", "put", first)

        def signed_in(context, root):
            """Signs a context in on a root's sign-in page, and waits for its plan to draw."""
            page = context.new_page()
            page.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
            page.goto(root + "/plans/check/first")
            page.fill("#name", "ada")
            page.fill("#password", PASSWORD)
            page.click("button[type=submit]")
            page.wait_for_selector(".reef-app-plan-name", timeout=20000)
            wait_drawn(page)
            return page

        def still_signed_in(page):
            """Whether the page's cookie still signs ada in, as the app's own call says."""
            return page.evaluate("() => fetch('/app/me').then(r => r.json()).then(me => me.user && me.user.name)")

        # over plain HTTP: signed in, then the other origin's forms post with the cookie
        context = browser.new_context(viewport={"width": 1400, "height": 900}, ignore_https_errors=True)
        page = signed_in(context, ORIGIN_URL)
        cookie = next(c for c in context.cookies() if c["name"] == "reef_sign_in")
        refused = {}
        for form in ["out", "queue"]:
            page.goto(ELSEWHERE + "/")
            with page.expect_navigation() as answer:
                page.click(f"#{form} button")
            refused[form] = (answer.value.status, "its own pages" in page.content())
        page.goto(ORIGIN_URL + "/plans/check/first")
        page.wait_for_selector(".reef-app-plan-name", timeout=20000)
        kept = still_signed_in(page)
        # the app's own page writes: a put from its own fetch, and its own Sign out
        puts = {"puts": [{"node": {"spec": {"id": "A2", "title": "A2 From the page", "description": {
            "why": "Without A2, something is missing.", "what": "With A2, it is there."}},
            "body": "# A2\n", "order": 1}, "read": None}]}
        own = page.evaluate("""(puts) => fetch('/api/v1/projects/check/plans/first/nodes', {method: 'POST',
            headers: {'content-type': 'application/json'}, body: JSON.stringify(puts)}).then(r => r.status)""", puts)
        page.screenshot(path=str(SHOTS / "reef-app-cross-origin.png"))
        sign_out(page)
        page.wait_for_url("**/sign-in**")
        signed_out = page.url.removeprefix(ORIGIN_URL)
        context.close()
        # over TLS: the app reached on its other listener, its cookie Secure
        secure = browser.new_context(viewport={"width": 1400, "height": 900}, ignore_https_errors=True)
        page = signed_in(secure, ORIGIN_TLS)
        tls_cookie = next(c for c in secure.cookies() if c["name"] == "reef_sign_in")
        tls_name = page.inner_text(".reef-app-user-name")
        page.screenshot(path=str(SHOTS / "reef-app-over-tls.png"))
        secure.close()
        check("C51 a cross-origin write is refused, and the same page's own writes go through",
              refused == {"out": (403, True), "queue": (403, True)} and kept == "ada" and own == 200
              and signed_out == "/sign-in" and cookie["secure"] and tls_cookie["secure"] and tls_name == "ada",
              {"refused": refused, "still signed in": kept, "own put": own, "signed out": signed_out,
               "loopback cookie secure": cookie["secure"], "tls cookie secure": tls_cookie["secure"],
               "over tls": tls_name})
    finally:
        elsewhere.shutdown()
        stop(server)


def tabs_reef(*args):
    """Runs the reef CLI against C85's server, over its loopback port, with credentials of its own."""
    return run(REEF / "target/debug/reef", "--conf", TABS_WORK / "reef.toml",
               "--credentials", TABS_WORK / "credentials.toml", *args, cwd=TABS_WORK / "repo")


def c85_many_tabs_over_tls_each_read_a_session(browser):
    """C85: with eight tabs of a plan's page open over TLS, where the browser speaks HTTP/2 and every tab's change
    streams share one connection, a runner's waiting question shows in a picked session's transcript and card in
    any of them, and an answer from one shows in another. Over HTTP/1.1 a browser has six connections to a host,
    which two plan pages' streams take up."""
    # a server of its own, over plain HTTP for its runner and TLS for the browser, asking every caller to sign in
    if TABS_WORK.exists():
        shutil.rmtree(TABS_WORK)
    repo = TABS_WORK / "repo"
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
        "-c", "init.defaultBranch=main", "init", "-q")
    run("git", "-C", repo, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
        "commit", "-q", "--allow-empty", "-m", "start")
    run("openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
        "-keyout", TABS_WORK / "key.pem", "-out", TABS_WORK / "cert.pem", "-days", "1", "-subj", "/CN=localhost",
        "-addext", "subjectAltName=DNS:localhost,IP:127.0.0.1")
    (TABS_WORK / "reef.toml").write_text(
        f'{api_section(TABS_URL, TABS_WORK)}'
        f'[api.tls]\naddress = "{TABS_TLS.removeprefix("https://")}"\n'
        f'cert = "{TABS_WORK / "cert.pem"}"\nkey = "{TABS_WORK / "key.pem"}"\n\n'
        f'[shoal]\ndata = "{TABS_WORK / "shoal"}"\ncores = 1\n'
    )
    server = start(TABS_WORK / "reef.toml", TABS_URL, TABS_WORK / "server.log")
    process = None
    context = browser.new_context(viewport={"width": 1400, "height": 900}, ignore_https_errors=True)
    seen = {}
    try:
        # a user, the project and a plan of one node, and a runner whose Claude asks which greeting
        password = TABS_WORK / "password"
        password.write_text(PASSWORD + "\n")
        tabs_reef("user", "add", "ada", "--password-file", password)
        tabs_reef("login", "--user", "ada", "--password-file", password)
        tabs_reef("project", "add", "check", "--repo", repo)
        tabs_reef("plan", "new", "tabs")
        node = TABS_WORK / "t1.yaml"
        node.write_text(node_yaml("T1", "T1 The greeting"))
        tabs_reef("node", "put", node, "--plan", "tabs")
        # a loop takes only the queue (C135)
        tabs_reef("queue", "add", "check/tabs/T1")
        process = runner("tabs", "question", TABS_WORK / "reef.toml", repo, TABS_WORK / "credentials.toml")
        plan = TABS_TLS + "/plans/check/tabs"
        card = ".reef-app-question[data-prompt=ask-T1]"

        def tab():
            """Opens another tab of the plan's page, and waits for its plan to draw."""
            page = context.new_page()
            page.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
            page.goto(plan)
            wait_drawn(page)
            return page

        # signed in over TLS, the loop started from the first tab, and its question waiting in a card
        first = context.new_page()
        first.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
        first.goto(plan)
        first.fill("#name", "ada")
        first.fill("#password", PASSWORD)
        first.click("button[type=submit]")
        first.wait_for_selector(".reef-app-plan-name", timeout=20000)
        wait_drawn(first)
        first.click(".reef-app-sessions-toggle")
        first.wait_for_selector(".reef-app-runner.picked button[data-act=start]", timeout=20000)
        first.click(".reef-app-runner.picked button[data-act=start]")
        first.wait_for_selector(card, timeout=20000)
        # seven more tabs of the plan's page, each holding its three change streams open
        tabs = []
        for _ in range(7):
            tabs.append(tab())
            seen["tabs drawn"] = 1 + len(tabs)
        last = tabs[-1]
        seen["protocol"] = last.evaluate("() => performance.getEntriesByType('navigation')[0].nextHopProtocol")
        # the last tab's panel shows the session's transcript and its question's card
        last.click(".reef-app-sessions-toggle")
        last.wait_for_selector(card, timeout=10000)
        last.wait_for_function("() => document.querySelectorAll('.reef-app-transcript .reef-app-entry').length > 0",
                               timeout=10000)
        seen["last tab's entries"] = entries(last)
        # the first tab reads the transcript afresh, its panel shut and opened again
        first.click(".reef-app-sessions-toggle")
        first.wait_for_selector(".reef-app-sessions", state="detached", timeout=5000)
        first.click(".reef-app-sessions-toggle")
        first.wait_for_selector(card, timeout=10000)
        first.wait_for_function("() => document.querySelectorAll('.reef-app-transcript .reef-app-entry').length > 0",
                                timeout=10000)
        seen["first tab's entries"] = entries(first)
        last.screenshot(path=str(SHOTS / "reef-app-tabs.png"))
        # answered from the last tab, and the first shows Claude carrying on with it, live
        last.click(f"{card} [data-choice=Hello]")
        last.click(f"{card} button[data-act=answer]")
        first.wait_for_function("() => document.querySelector('.reef-app-transcript').innerText"
                                ".includes('You picked Hello.')", timeout=20000)
        seen["said"] = first.inner_text(".reef-app-transcript")[-400:]
    except Exception as error:
        seen["error"] = str(error).splitlines()[0]
    finally:
        context.close()
        if process:
            stop_runner(process)
        stop(server)
    check("C85 with eight tabs open over TLS, a picked session shows its transcript and prompt in any of them",
          "error" not in seen and seen.get("protocol") == "h2" and seen["last tab's entries"] > 0
          and seen["first tab's entries"] > 0 and "You picked Hello." in seen["said"], seen)


def account_reef(who, *args, check_ok=True):
    """Runs the reef CLI against C77's server as one user, each with a credentials file of their own."""
    line = [REEF / "target/debug/reef", "--conf", ACCOUNT_WORK / "reef.toml",
            "--credentials", ACCOUNT_WORK / f"{who}.toml", *args]
    done = subprocess.run(line, cwd=ACCOUNT_WORK / "repo", capture_output=True, text=True)
    if check_ok and done.returncode != 0:
        raise RuntimeError(f"{' '.join(map(str, line))} failed: {done.stderr}")
    return done.stdout + done.stderr


def c77_the_account_page_manages_passwords_and_tokens(browser):
    """C77: the account page changes a password, revokes a token and, for an admin, sets another's password and
    removes a user, and the sign-in page says to wait after repeated wrong passwords."""
    # a server of its own that asks every caller to sign in, with ada, an admin, and bob, each logged in at a terminal
    if ACCOUNT_WORK.exists():
        shutil.rmtree(ACCOUNT_WORK)
    repo = ACCOUNT_WORK / "repo"
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "init.defaultBranch=main", "init", "-q")
    (ACCOUNT_WORK / "reef.toml").write_text(
        f'{api_section(ACCOUNT_URL, ACCOUNT_WORK)}'
        f'[shoal]\ndata = "{ACCOUNT_WORK / "shoal"}"\ncores = 1\n'
    )
    server = start(ACCOUNT_WORK / "reef.toml", ACCOUNT_URL, ACCOUNT_WORK / "server.log")
    try:
        old = ACCOUNT_WORK / "old"
        old.write_text(PASSWORD + "\n")
        new_password = "a newer horse battery"
        new = ACCOUNT_WORK / "new"
        new.write_text(new_password + "\n")
        account_reef("ada", "user", "add", "ada", "--password-file", old)
        account_reef("ada", "login", "--user", "ada", "--password-file", old, "--label", "ada's terminal")
        account_reef("ada", "user", "add", "bob", "--password-file", old)
        account_reef("bob", "login", "--user", "bob", "--password-file", old, "--label", "bob's terminal")
        terminal = next(line.split()[0] for line in account_reef("ada", "token", "ls").splitlines()
                        if "(this reef)" in line)
        # ada signs in in a browser, and comes to her account page
        context = browser.new_context(viewport={"width": 1200, "height": 900}, ignore_https_errors=True)
        page = context.new_page()
        page.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
        page.goto(ACCOUNT_URL + "/account")
        page.fill("#name", "ada")
        page.fill("#password", PASSWORD)
        page.click("button[type=submit]")
        page.wait_for_selector(".reef-app-account table", timeout=20000)
        landed = page.url.removeprefix(ACCOUNT_URL)
        # once the page's script runs, a click opens bob's password field; before it, a click does nothing
        bob_row = 'tr[data-user="bob"]'
        for _ in range(40):
            page.click(f"{bob_row} button[data-act=set-password]")
            if page.query_selector(f"{bob_row} input[type=password]"):
                break
            time.sleep(0.25)
        page.click(f"{bob_row} button[data-act=keep]")
        # her tokens: the terminal's and this browser's, which is marked and has no revoke
        rows = page.eval_on_selector_all(".reef-app-account-part:nth-of-type(2) tbody tr",
                                         "rows => rows.map(r => [r.dataset.token, r.innerText])")
        marked = [text for _, text in rows if "this browser" in text]
        # the terminal's revoked from here, and the terminal is signed in no more
        page.click(f'tr[data-token="{terminal}"] button[data-act=revoke]')
        page.wait_for_selector(f'tr[data-token="{terminal}"]', state="detached", timeout=10000)
        revoked_said = page.inner_text(".reef-app-account-said")
        terminal_after = account_reef("ada", "whoami")
        # her own password changed with her current one
        page.fill("#account-current", PASSWORD)
        page.fill("#account-new", new_password)
        page.fill("#account-again", new_password)
        page.click("button[data-act=change-password]")
        page.wait_for_function(
            "() => [...document.querySelectorAll('.reef-app-account-said')].some(p => p.textContent.includes('password is changed'))",
            timeout=10000)
        old_login = account_reef("ada", "login", "--user", "ada", "--password-file", old, check_ok=False)
        new_login = account_reef("ada", "login", "--user", "ada", "--password-file", new)
        # as an admin she sets bob's, which revokes his terminal's token
        page.click(f"{bob_row} button[data-act=set-password]")
        page.fill(f"{bob_row} input[type=password]", new_password)
        page.click(f"{bob_row} button[data-act=confirm-password]")
        page.wait_for_function(
            "() => [...document.querySelectorAll('.reef-app-account-said')].some(p => p.textContent.includes('Set the password of bob'))",
            timeout=10000)
        set_said = [text for text in page.eval_on_selector_all(".reef-app-account-said", "ps => ps.map(p => p.textContent)")
                    if "bob" in text]
        bob_after = account_reef("bob", "whoami")
        page.screenshot(path=str(SHOTS / "reef-app-account.png"))
        # and removes him, once she confirms it
        page.click(f"{bob_row} button[data-act=remove]")
        page.click(f"{bob_row} button[data-act=confirm-remove]")
        page.wait_for_selector(bob_row, state="detached", timeout=10000)
        users = account_reef("ada", "user", "ls")
        own_row = page.inner_text('tr[data-user="ada"]')
        context.close()
        # a browser that tries a wrong password over and over is told to wait, even with the right one
        stranger = browser.new_context(ignore_https_errors=True)
        guess = stranger.new_page()
        guess.goto(ACCOUNT_URL + "/sign-in")
        for _ in range(5):
            guess.fill("#name", "ada")
            guess.fill("#password", "not the password")
            guess.click("button[type=submit]")
            guess.wait_for_selector(".problem")
        guess.fill("#name", "ada")
        guess.fill("#password", new_password)
        with guess.expect_navigation() as answer:
            guess.click("button[type=submit]")
        waited = (answer.value.status, guess.inner_text(".problem"))
        guess.screenshot(path=str(SHOTS / "reef-app-sign-in-wait.png"))
        stranger.close()
        check("C77 the account page changes a password, revokes a token and, for an admin, removes a user",
              landed == "/account" and len(rows) == 2 and len(marked) == 1 and "Revoke" not in marked[0]
              and f"Revoked {terminal}" in revoked_said and terminal_after.startswith("nobody")
              and "don't match" in old_login and "logged in to" in new_login
              and any("revoking 1 token" in text for text in set_said) and bob_after.startswith("nobody")
              and users.split() == ["ada", "admin"] and "(you)" in own_row
              and waited[0] == 429 and "try again in" in waited[1],
              {"landed": landed, "tokens": rows, "revoked": revoked_said, "terminal after": terminal_after.strip(),
               "old login": old_login.strip(), "new login": new_login.strip(), "set": set_said,
               "bob after": bob_after.strip(), "users": users.strip(), "own row": own_row, "waited": waited})
    finally:
        stop(server)


def prefs_reef(*args, check_ok=True, who="ada"):
    """Runs the reef CLI against C136's server as one user, ada unless named, from its repo's checkout."""
    line = [REEF / "target/debug/reef", "--conf", PREFS_WORK / "reef.toml",
            "--credentials", PREFS_WORK / f"{who}.toml", *args]
    done = subprocess.run(line, cwd=PREFS_WORK / "repo", capture_output=True, text=True)
    if check_ok and done.returncode != 0:
        raise RuntimeError(f"{' '.join(map(str, line))} failed: {done.stderr}")
    return done.stdout + done.stderr


def said_includes(page, text):
    """Waits until one of the account or preferences page's status lines says a text."""
    page.wait_for_function(
        "text => [...document.querySelectorAll('.reef-app-account-said')].some(p => p.textContent.includes(text))",
        arg=text, timeout=10000)


def prefs_server():
    """Starts C136's server afresh, with ada, an admin, logged in at a terminal, and a project of two plans,
    answering the server to stop."""
    if PREFS_WORK.exists():
        shutil.rmtree(PREFS_WORK)
    repo = PREFS_WORK / "repo"
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "init.defaultBranch=main", "init", "-q")
    (repo / "README.md").write_text("# prefs\n")
    run("git", "-C", repo, "add", "README.md")
    run("git", "-C", repo, "-c", "user.name=check", "-c", "user.email=check@example.com", "commit", "-qm", "base")
    (PREFS_WORK / "reef.toml").write_text(
        f'{api_section(PREFS_URL, PREFS_WORK)}'
        f'[shoal]\ndata = "{PREFS_WORK / "shoal"}"\ncores = 1\n'
    )
    server = start(PREFS_WORK / "reef.toml", PREFS_URL, PREFS_WORK / "server.log")
    try:
        password = PREFS_WORK / "password"
        password.write_text(PASSWORD + "\n")
        prefs_reef("user", "add", "ada", "--password-file", password)
        prefs_reef("login", "--user", "ada", "--password-file", password)
        prefs_reef("project", "add", "prefs")
        prefs_reef("plan", "new", "main")
        prefs_reef("plan", "new", "docs")
    except BaseException:
        stop(server)
        raise
    return server


def prefs_page(browser, who):
    """Signs one of C136's server's users in in a browser of their own, on their preferences page, which C184 moved
    from the account page, answering the context and its page."""
    context = browser.new_context(viewport={"width": 1200, "height": 1000}, ignore_https_errors=True)
    page = context.new_page()
    page.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
    page.goto(PREFS_URL + "/preferences")
    page.fill("#name", who)
    page.fill("#password", PASSWORD)
    page.click("button[type=submit]")
    page.wait_for_selector(".reef-app-preferences table", timeout=20000)
    return context, page


def c136_the_account_page_sets_preferences(browser):
    """C136: the preferences page (the account page's part until C184) shows the signed-in user's preferences and
    saves a change to them, and shows each override with the project or plan it is for, setting and clearing them, as
    `reef preference ls` reads them."""
    server = prefs_server()
    try:
        before = prefs_reef("preference", "ls")
        # ada signs in in a browser, and comes to her preferences page, where every key reads its default
        context, page = prefs_page(browser, "ada")
        own = '.reef-app-preferences tr[data-key="mode"] select[data-act=prefer]'
        shown_default = page.eval_on_selector(own, "s => s.options[s.selectedIndex].textContent")
        no_overrides = page.query_selector(".reef-app-no-overrides") is not None
        # she prefers auto mode for everything: once the page's script runs, picking it saves it
        for _ in range(40):
            page.select_option(own, "auto")
            time.sleep(0.25)
            if any("is now auto for everything" in text
                   for text in page.eval_on_selector_all(".reef-app-account-said", "ps => ps.map(p => p.textContent)")):
                break
        said_includes(page, "mode is now auto for everything")
        page.wait_for_selector(".reef-app-preferences table", timeout=10000)
        picked = page.eval_on_selector(own, "s => s.value")
        own_ls = prefs_reef("preference", "ls")
        # then plan mode again for the project, and auto mode again for its docs plan
        page.select_option("select[data-act=override-place]", "project:prefs")
        page.select_option("select[data-act=override-value]", "plan")
        page.click("button[data-act=set-override]")
        page.wait_for_selector('tr[data-override="prefs"]', timeout=10000)
        page.select_option("select[data-act=override-place]", "plan:prefs/docs")
        page.select_option("select[data-act=override-value]", "auto")
        page.click("button[data-act=set-override]")
        page.wait_for_selector('tr[data-override="prefs/docs"]', timeout=10000)
        rows = page.eval_on_selector_all(".reef-app-overrides tbody tr",
                                         "rows => rows.map(r => [...r.cells].slice(0, 3).map(c => c.textContent))")
        overrides_ls = prefs_reef("preference", "ls")
        page.screenshot(path=str(SHOTS / "reef-app-preferences.png"))
        # the project's cleared from its row, leaving the plan's
        page.click('tr[data-override="prefs"] button[data-act=clear-override]')
        page.wait_for_selector('tr[data-override="prefs"]', state="detached", timeout=10000)
        said_includes(page, "Cleared mode for prefs, every plan")
        left = page.eval_on_selector_all(".reef-app-overrides tbody tr", "rows => rows.map(r => r.dataset.override)")
        cleared_ls = prefs_reef("preference", "ls")
        context.close()
        set_lines = lambda listed: [line.split()[0] for line in listed.split("set:\n", 1)[-1].splitlines()]
        check("C136 the preferences page sets your preferences, and overrides them for a project and a plan",
              "you set none" in before and "plan, the default" in shown_default and no_overrides
              and picked == "auto" and "mode  auto  (yours)" in own_ls
              and rows == [["prefs, every plan", "mode", "plan"], ["prefs/docs", "mode", "auto"]]
              and set_lines(overrides_ls) == ["everything", "prefs", "prefs/docs"]
              and left == ["prefs/docs"] and set_lines(cleared_ls) == ["everything", "prefs/docs"],
              {"before": before.strip(), "default shown": shown_default, "no overrides": no_overrides,
               "picked": picked, "own": own_ls.strip(), "rows": rows, "overrides": overrides_ls.strip(),
               "left": left, "cleared": cleared_ls.strip()})
    finally:
        stop(server)


def c151_the_account_page_sets_preferences_for_everyone(browser):
    """C151: the preferences page (the account page's part until C184) shows each preference set for everyone working
    a project or a plan with who set it, and an admin sets and clears them there; a user who isn't an admin sees them,
    with no way to change them."""
    server = prefs_server()
    try:
        # bob, who isn't an admin, logged in at a terminal too
        password = PREFS_WORK / "password"
        prefs_reef("user", "add", "bob", "--password-file", password)
        prefs_reef("login", "--user", "bob", "--password-file", password, who="bob")
        # ada, an admin, on her preferences page, where none is set for everyone yet
        adas, page = prefs_page(browser, "ada")
        none_before = page.query_selector(".reef-app-no-everyone") is not None
        # she sets plan mode for everyone working the docs plan: once the page's script runs, picking the plan
        # lets the row's button set it
        for _ in range(40):
            page.select_option("select[data-act=everyone-place]", "plan:prefs/docs")
            time.sleep(0.25)
            if page.is_enabled("button[data-act=set-everyone]"):
                break
        page.select_option("select[data-act=everyone-value]", "plan")
        page.click("button[data-act=set-everyone]")
        page.wait_for_selector('tr[data-everyone="prefs/docs"]', timeout=10000)
        said_includes(page, "mode is now plan for everyone working prefs/docs")
        rows = page.eval_on_selector_all(".reef-app-everyone tbody tr",
                                         "rows => rows.map(r => [...r.cells].slice(0, 4).map(c => c.textContent))")
        admin_clears = page.query_selector('tr[data-everyone="prefs/docs"] button[data-act=clear-everyone]') is not None
        page.locator(".reef-app-preferences").screenshot(path=str(SHOTS / "reef-app-everyone-preferences.png"))
        # bob prefers auto mode for everything at his terminal, and reads the one set for everyone with who set it
        prefs_reef("preference", "set", "mode", "auto", who="bob")
        bob_ls = prefs_reef("preference", "ls", who="bob")
        # and sees it on his own preferences page, with nothing there to set or clear it
        bobs, bob_page = prefs_page(browser, "bob")
        bob_page.wait_for_selector('tr[data-everyone="prefs/docs"]', timeout=10000)
        bob_rows = bob_page.eval_on_selector_all(
            ".reef-app-everyone tbody tr", "rows => rows.map(r => [...r.cells].slice(0, 4).map(c => c.textContent))")
        bob_controls = len(bob_page.query_selector_all(
            "button[data-act=clear-everyone], button[data-act=set-everyone], .reef-app-add-everyone"))
        bob_page.locator(".reef-app-preferences").screenshot(
            path=str(SHOTS / "reef-app-everyone-preferences-bob.png"))
        bobs.close()
        # ada clears it from its row
        page.click('tr[data-everyone="prefs/docs"] button[data-act=clear-everyone]')
        page.wait_for_selector('tr[data-everyone="prefs/docs"]', state="detached", timeout=10000)
        said_includes(page, "Cleared mode for everyone working prefs/docs")
        none_after = page.query_selector(".reef-app-no-everyone") is not None
        adas.close()
        cleared_ls = prefs_reef("preference", "ls", who="bob")
        check("C151 the preferences page shows each preference set for everyone with who set it, and an admin sets and "
              "clears them there",
              none_before and rows == [["prefs/docs", "mode", "plan", "ada"]] and admin_clears
              and "set for everyone:" in bob_ls and "by ada" in bob_ls
              and bob_rows == rows and bob_controls == 0
              and none_after and "set for everyone:" not in cleared_ls,
              {"none before": none_before, "rows": rows, "admin clears": admin_clears, "bob ls": bob_ls.strip(),
               "bob rows": bob_rows, "bob controls": bob_controls, "none after": none_after,
               "cleared ls": cleared_ls.strip()})
    finally:
        stop(server)


def author_reef(who, *args):
    """Runs the reef CLI against C50's server as one user, each with a credentials file of their own."""
    line = [REEF / "target/debug/reef", "--conf", AUTHOR_WORK / "reef.toml",
            "--credentials", AUTHOR_WORK / f"{who}.toml", *args]
    done = subprocess.run(line, cwd=AUTHOR_WORK / "repo", capture_output=True, text=True)
    if done.returncode != 0:
        raise RuntimeError(f"{' '.join(map(str, line))} failed: {done.stderr}")
    return done.stdout + done.stderr


def author_git(*args):
    """Runs git in C50's repo as its own author, with no one's config."""
    run("git", "-C", AUTHOR_WORK / "repo", "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
        "-c", "init.defaultBranch=main", *args)


def author_api(who, method, path, body=None):
    """Calls C50's JSON API with one user's token, as their terminal's reef would."""
    kept = tomllib.loads((AUTHOR_WORK / f"{who}.toml").read_text())
    token = next(iter(kept["servers"].values()))["token"]
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(f"{AUTHOR_URL}{path}", data=data, method=method,
                                     headers={"content-type": "application/json",
                                              "authorization": f"Bearer {token}"})
    with urllib.request.urlopen(request, timeout=10, context=UNCHECKED) as answer:
        return answer.status, json.load(answer)


def c50_the_app_says_who_did_what(browser):
    """C50: a comment's head names who wrote it, a thread's foot who resolved it, the Changes tab who
    captured a revision, the Decisions tab whose session asked, the History tab who made each edit
    of the node and what it changed, and a queue entry who placed it."""
    # a server of its own that asks every caller to sign in, with ada and bob each logged in at a terminal
    if AUTHOR_WORK.exists():
        shutil.rmtree(AUTHOR_WORK)
    repo = AUTHOR_WORK / "repo"
    repo.mkdir(parents=True)
    author_git("init", "-q")
    author_git("commit", "-q", "--allow-empty", "-m", "start")
    (AUTHOR_WORK / "reef.toml").write_text(
        f'{api_section(AUTHOR_URL, AUTHOR_WORK)}'
        f'[shoal]\ndata = "{AUTHOR_WORK / "shoal"}"\ncores = 1\n'
    )
    server = start(AUTHOR_WORK / "reef.toml", AUTHOR_URL, AUTHOR_WORK / "server.log")
    try:
        password = AUTHOR_WORK / "password"
        password.write_text(PASSWORD + "\n")
        author_reef("ada", "user", "add", "ada", "--password-file", password)
        author_reef("ada", "login", "--user", "ada", "--password-file", password)
        author_reef("ada", "user", "add", "bob", "--password-file", password)
        author_reef("bob", "login", "--user", "bob", "--password-file", password)
        # ada registers the project and puts A1, bob sets it in progress and queues it
        author_reef("ada", "project", "add", "authors")
        author_reef("ada", "plan", "new", "central")
        node = AUTHOR_WORK / "a1.yaml"
        node.write_text(node_yaml("A1", "A1 Who did it"))
        author_reef("ada", "node", "put", node)
        author_reef("bob", "status", "A1", "in-progress")
        author_reef("bob", "queue", "add", "A1")
        # bob starts A1 and captures a change, and ada's session asks a question about it
        author_reef("bob", "start", "A1")
        (repo / "a.txt").write_text("one\n")
        author_git("add", "a.txt")
        author_git("commit", "-q", "-m", "A change")
        author_reef("bob", "node", "capture")
        question = {"question": "Which?", "header": "Which", "multiSelect": False,
                    "options": [{"label": "This", "description": "This one"}]}
        author_api("ada", "POST", "/api/v1/projects/authors/plans/central/nodes/A1/decisions", {"decisions": [
            {"call": "q1", "session": "s1", "via": "terminal", "asked_at": 1795400000000,
             "answered_at": 1795400005000, "kind": "question", "questions": [question],
             "outcome": {"outcome": "answered", "answers": {"Which?": "This"}},
             "author": {"user": "mallory"}}]})
        # ada signs in in a browser and opens A1
        context = browser.new_context(viewport={"width": 1400, "height": 900}, ignore_https_errors=True)
        page = context.new_page()
        page.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
        page.goto(AUTHOR_URL + "/plans/authors/central")
        page.fill("#name", "ada")
        page.fill("#password", PASSWORD)
        page.click("button[type=submit]")
        wait_drawn(page)
        page.locator(".reef-viewport .reef-node", has_text="A1 Who did it").click()
        page.wait_for_selector(".reef-side", timeout=5000)
        # the queue names who placed A1
        page.wait_for_selector(".reef-app-queue-placed", timeout=10000)
        placed = page.inner_text(".reef-app-queue-placed")
        # she comments on A1, and resolves her thread
        page.click(".reef-side .reef-app-tab:nth-child(3)")
        page.fill(".reef-app-comments > .reef-app-composer textarea", "Who set this in progress?")
        page.click(".reef-app-comments > .reef-app-composer .reef-app-send")
        page.wait_for_selector(".reef-app-comments .reef-app-thread .reef-app-author", timeout=10000)
        wrote = page.inner_text(".reef-app-comments .reef-app-thread .reef-app-author")
        page.click(".reef-app-comments .reef-app-thread [data-act=resolve]")
        page.wait_for_selector(".reef-app-thread-marked", timeout=10000)
        marked = page.inner_text(".reef-app-thread-marked")
        page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-authors.png"))
        # the Changes tab names who captured the revision, and the Decisions tab whose session asked
        page.click(".reef-side .reef-app-tab:nth-child(2)")
        page.wait_for_selector(".reef-app-revision-sum .reef-app-author", timeout=10000)
        captured = page.inner_text(".reef-app-revision-sum .reef-app-author")
        page.click("button[data-tab=decisions]")
        page.wait_for_selector(".reef-app-decision-when .reef-app-author", timeout=10000)
        asked = page.inner_text(".reef-app-decision-when .reef-app-author")
        # the History tab says who made each edit and start (C90), newest first, and a new one shows
        # up live
        page.click("button[data-tab=history]")
        page.wait_for_selector(".reef-app-history-entry", timeout=10000)
        history = page.locator(".reef-app-history-entry").evaluate_all(
            "es => es.map(e => [e.querySelector('.reef-app-author')?.textContent ?? null, "
            "e.querySelector('.reef-app-history-what').textContent])")
        author_reef("bob", "status", "A1", "done")
        page.wait_for_function("() => document.querySelectorAll('.reef-app-history-entry').length === 4",
                               timeout=10000)
        newest = page.inner_text(".reef-app-history-entry:first-child")
        page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-history.png"))
        page.emulate_media(color_scheme="dark")
        page.locator(".reef-side").screenshot(path=str(SHOTS / "reef-app-history-dark.png"))
        page.emulate_media(color_scheme="light")
        context.close()
        check("C50 the app says who wrote a comment, resolved it, captured a revision, asked a decision, placed a queue "
          "entry and made each edit",
              placed == "queued by bob" and wrote == "ada" and marked == "resolved by ada"
              and captured == "bob" and asked == "ada"
              and len(history) == 3 and history[0][0] == "bob" and history[0][1].startswith("started on main at ")
              and history[1:] == [["bob", "status unset → in-progress"], ["ada", "added"]]
              and "bob" in newest and "status in-progress → done" in newest,
              {"placed": placed, "wrote": wrote, "marked": marked, "captured": captured, "asked": asked,
               "history": history, "newest": newest})
    finally:
        stop(server)


def worked_reef(who, *args):
    """Runs the reef CLI against C183's server as one user, each with a credentials file of their own."""
    line = [REEF / "target/debug/reef", "--conf", WORKED_WORK / "reef.toml",
            "--credentials", WORKED_WORK / f"{who}.toml", *args]
    done = subprocess.run(line, cwd=WORKED_WORK / "repo", capture_output=True, text=True)
    if done.returncode != 0:
        raise RuntimeError(f"{' '.join(map(str, line))} failed: {done.stderr}")
    return done.stdout + done.stderr


# the ids of the boxes the plan's canvas keeps bright while the bar's who and when filters fade the rest, read from
# their titles, or null while nothing fades (C183)
SIFTED = """() => {
    const svg = document.querySelector('%s');
    if (!svg || !svg.classList.contains('reef-sift')) return null;
    return [...svg.querySelectorAll('.reef-node.sifted')]
        .map((box) => (box.textContent.match(/\\bW\\d\\b/) || ['?'])[0]).sort();
}""" % PLAN_SVG


def sift(page, typed):
    """Takes out every pill in the bar's search field, then types filters there, each ended by a space so it becomes a
    pill."""
    while page.query_selector(".reef-app-search-box .reef-app-search-untoken"):
        page.click(".reef-app-search-box .reef-app-search-untoken")
    page.fill(APP_SEARCH, typed)


def sifted_as(page, expected):
    """Waits for the plan's canvas to light the boxes expected, or to fade nothing for `None`, and says which it
    lights, or `None`."""
    try:
        page.wait_for_function(f"(expected) => JSON.stringify(({SIFTED})()) === JSON.stringify(expected)",
                               arg=expected, timeout=10000)
    except PlaywrightTimeout:
        pass
    return page.evaluate(SIFTED)


def c183_nodes_lit_by_who_and_when(browser):
    """C183: CreatedBy: and CompletedBy: in the bar's search light the nodes a user added or took to done, and fade
    the rest; CreatedWhen: and CompletedWhen: light those added or taken to done within a span of days, alone or with
    a user's; each is offered from the plan's writers or the days around today, and taking the pills out fades
    nothing."""
    # a server of its own that asks every caller to sign in, with ada and bob each logged in at a terminal
    if WORKED_WORK.exists():
        shutil.rmtree(WORKED_WORK)
    repo = WORKED_WORK / "repo"
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "init.defaultBranch=main", "init", "-q")
    run("git", "-C", repo, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
        "commit", "-q", "--allow-empty", "-m", "start")
    (WORKED_WORK / "reef.toml").write_text(
        f'{api_section(WORKED_URL, WORKED_WORK)}'
        f'[shoal]\ndata = "{WORKED_WORK / "shoal"}"\ncores = 1\n'
    )
    server = start(WORKED_WORK / "reef.toml", WORKED_URL, WORKED_WORK / "server.log")
    try:
        password = WORKED_WORK / "password"
        password.write_text(PASSWORD + "\n")
        worked_reef("ada", "user", "add", "ada", "--password-file", password)
        worked_reef("ada", "login", "--user", "ada", "--password-file", password)
        worked_reef("ada", "user", "add", "bob", "--password-file", password)
        worked_reef("bob", "login", "--user", "bob", "--password-file", password)
        worked_reef("ada", "project", "add", "worked")
        worked_reef("ada", "plan", "new", "central")
        # ada adds W1 and W2, and bob W3; bob takes W1 to done, and ada W3
        for who, node_id, title in [("ada", "W1", "W1 Rows in one write"), ("ada", "W2", "W2 Rows lost on restart"),
                                    ("bob", "W3", "W3 Rows read back")]:
            node = WORKED_WORK / f"{node_id}.yaml"
            node.write_text(node_yaml(node_id, title))
            worked_reef(who, "node", "put", node)
        worked_reef("bob", "status", "W1", "done")
        worked_reef("ada", "status", "W3", "done")
        # ada signs in in a browser and opens the plan
        context = browser.new_context(viewport={"width": 1400, "height": 900}, ignore_https_errors=True)
        page = context.new_page()
        page.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
        page.goto(WORKED_URL + "/plans/worked/central")
        page.fill("#name", "ada")
        page.fill("#password", PASSWORD)
        page.click("button[type=submit]")
        wait_drawn(page)
        # today and yesterday by the browser's own clock, as the filters name days
        today, yesterday = page.evaluate("""() => [0, 1].map((back) => {
            const day = new Date();
            day.setDate(day.getDate() - back);
            const two = (n) => String(n).padStart(2, '0');
            return `${day.getFullYear()}-${two(day.getMonth() + 1)}-${two(day.getDate())}`;
        })""")
        seen = {"before": page.evaluate(SIFTED)}
        # a user's name is offered from those who wrote the plan, and a span from the days around today
        page.click(APP_SEARCH)
        page.fill(APP_SEARCH, "CreatedBy:")
        page.wait_for_function("() => document.querySelectorAll('.reef-app-search-offers [data-offer]').length >= 2",
                               timeout=10000)
        seen["user offers"] = sorted(search_state(page)["offers"])
        page.fill(APP_SEARCH, "CompletedWhen:")
        page.wait_for_timeout(200)
        seen["span offers"] = search_state(page)["offers"]
        # each user's filter lights what they added, or took to done
        sift(page, "CreatedBy:ada ")
        seen["ada added"] = sifted_as(page, ["W1", "W2"])
        seen["pills"] = search_state(page)["pills"]
        page.wait_for_timeout(300)
        seen["faded"] = page.evaluate(f"""() => getComputedStyle([...document.querySelectorAll('{PLAN_SVG} .reef-node')]
            .find((box) => box.textContent.includes('W3'))).opacity""")
        # the plan's canvas with ada's pill, the rest faded, in each theme
        page.press(APP_SEARCH, "Escape")
        for theme in ["light", "dark"]:
            page.emulate_media(color_scheme=theme)
            page.wait_for_timeout(300)
            page.screenshot(path=str(SHOTS / f"reef-app-lit-by-who-{theme}.png"))
        page.emulate_media(color_scheme="light")
        # the graph's own matches keep to the nodes lit
        search_for(page, "rows")
        seen["ada's matches"] = search_state(page)["nodes"]
        page.press(APP_SEARCH, "Escape")
        sift(page, "completedby:bob ")
        seen["bob finished"] = sifted_as(page, ["W1"])
        sift(page, "CompletedBy:ada ")
        seen["ada finished"] = sifted_as(page, ["W3"])
        # a span of days lights what was added, or taken to done, within it, alone or with a user's
        sift(page, f"CreatedWhen:{today} ")
        seen["added today"] = sifted_as(page, ["W1", "W2", "W3"])
        sift(page, f"CreatedWhen:{yesterday} ")
        seen["added yesterday"] = sifted_as(page, [])
        sift(page, f"CompletedWhen:{yesterday}.. ")
        seen["finished since yesterday"] = sifted_as(page, ["W1", "W3"])
        sift(page, f"CreatedBy:bob CompletedWhen:{today} ")
        seen["bob's, finished today"] = sifted_as(page, ["W3"])
        # a node taken to done from the terminal lights without a reload
        worked_reef("bob", "status", "W2", "done")
        sift(page, f"CompletedWhen:{today} ")
        seen["finished today, live"] = sifted_as(page, ["W1", "W2", "W3"])
        # and taking the pills out fades nothing
        sift(page, "")
        seen["after"] = sifted_as(page, None)
        context.close()
        check("C183 the bar's CreatedBy:, CompletedBy:, CreatedWhen: and CompletedWhen: light the nodes a user added or "
              "took to done, within a span of days, alone or together, fading the rest until taken out",
              seen["before"] is None
              and seen["user offers"] == ["CreatedBy:ada", "CreatedBy:bob"]
              and len(seen["span offers"]) == 5 and seen["span offers"][0] == f"CompletedWhen:{today}"
              and seen["span offers"][1] == f"CompletedWhen:{yesterday}"
              and seen["ada added"] == ["W1", "W2"] and seen["pills"] == ["CreatedBy:ada"]
              and float(seen["faded"]) < 0.5 and seen["ada's matches"] == ["W1", "W2"]
              and seen["bob finished"] == ["W1"] and seen["ada finished"] == ["W3"]
              and seen["added today"] == ["W1", "W2", "W3"] and seen["added yesterday"] == []
              and seen["finished since yesterday"] == ["W1", "W3"] and seen["bob's, finished today"] == ["W3"]
              and seen["finished today, live"] == ["W1", "W2", "W3"] and seen["after"] is None,
              seen)
    finally:
        stop(server)


def acts_reef(who, *args):
    """Runs the reef CLI against C89's server as one user, each with a credentials file of their own."""
    line = [REEF / "target/debug/reef", "--conf", ACTS_WORK / "reef.toml",
            "--credentials", ACTS_WORK / f"{who}.toml", *args]
    done = subprocess.run(line, cwd=ACTS_WORK / "repo", capture_output=True, text=True)
    if done.returncode != 0:
        raise RuntimeError(f"{' '.join(map(str, line))} failed: {done.stderr}")
    return done.stdout + done.stderr


def c89_every_act_names_its_author(browser):
    """C89: the account page shows who added each user and the log of acts on users, a terminal's
    loop says who started it, and the projects' page who registered each project."""
    # a server of its own that asks every caller to sign in, with ada and bob each logged in at a terminal
    if ACTS_WORK.exists():
        shutil.rmtree(ACTS_WORK)
    repo = ACTS_WORK / "repo"
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "init.defaultBranch=main", "init", "-q")
    run("git", "-C", repo, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
        "commit", "-q", "--allow-empty", "-m", "start")
    (ACTS_WORK / "reef.toml").write_text(
        f'{api_section(ACTS_URL, ACTS_WORK)}'
        f'[shoal]\ndata = "{ACTS_WORK / "shoal"}"\ncores = 1\n'
    )
    server = start(ACTS_WORK / "reef.toml", ACTS_URL, ACTS_WORK / "server.log")
    try:
        password = ACTS_WORK / "password"
        password.write_text(PASSWORD + "\n")
        acts_reef("ada", "user", "add", "ada", "--password-file", password)
        acts_reef("ada", "login", "--user", "ada", "--password-file", password)
        acts_reef("ada", "user", "add", "bob", "--password-file", password)
        acts_reef("bob", "login", "--user", "bob", "--password-file", password)
        # ada registers the project and lists its plan, and bob starts a loop in his terminal
        acts_reef("ada", "project", "add", "acts")
        acts_reef("ada", "plan", "new", "central")
        node = ACTS_WORK / "t1.yaml"
        node.write_text(node_yaml("T1", "T1 Watched"))
        acts_reef("ada", "node", "put", node)
        acts_reef("bob", "loop", "start", "--pane", "claude:4242")
        # ada signs in in a browser, and comes to her account page
        context = browser.new_context(viewport={"width": 1400, "height": 900}, ignore_https_errors=True)
        page = context.new_page()
        page.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
        page.goto(ACTS_URL + "/account")
        page.fill("#name", "ada")
        page.fill("#password", PASSWORD)
        page.click("button[type=submit]")
        page.wait_for_selector(".reef-app-admin-log", timeout=20000)
        added_by = page.eval_on_selector_all(
            ".reef-app-account tr[data-user]", "rows => rows.map(r => [r.dataset.user,"
            " r.querySelector('.reef-app-added-by').innerText])")
        log = page.locator(".reef-app-admin-log .reef-app-history-entry").evaluate_all(
            "es => es.map(e => [e.querySelector('.reef-app-author')?.textContent ?? null, "
            "e.querySelector('.reef-app-history-what').textContent])")
        page.locator(".reef-app-account").screenshot(path=str(SHOTS / "reef-app-admin-log.png"))
        # the projects' page names who registered the project
        page.goto(ACTS_URL + "/")
        page.wait_for_selector(".reef-app-project", timeout=20000)
        registered = page.inner_text(".reef-app-project .reef-app-registered")
        listed = page.inner_text(".reef-app-project .reef-app-listed")
        # the plan's sessions panel says who started bob's loop
        page.goto(ACTS_URL + "/plans/acts/central")
        wait_drawn(page)
        page.click(".reef-app-sessions-toggle")
        page.wait_for_selector(".reef-app-runner.terminal .reef-app-runner-who", timeout=20000)
        started = page.inner_text(".reef-app-runner.terminal .reef-app-runner-who")
        page.screenshot(path=str(SHOTS / "reef-app-loop-started-by.png"))
        context.close()
        check("C89 the account page shows the admin log and who added each user, and a loop who started it",
              added_by == [["ada", "—"], ["bob", "ada"]]
              and log == [["ada", "added bob"], [None, "added ada, an admin"]]
              and registered == "Registered by ada" and listed == "listed by ada"
              and started == "Loop started by bob",
              {"added by": added_by, "log": log, "registered": registered, "listed": listed,
               "started": started})
    finally:
        stop(server)


def c79_an_admin_removes_a_project_from_its_card(page):
    """C79: an admin removes a project from its card on the front page once they confirm it, Keep leaving it be, and
    the card goes as the stream says the project went; a user who isn't an admin sees no Remove."""
    # a project of its own, with a plan, registered from the terminal
    repo = WORK / "doomed"
    if repo.exists():
        shutil.rmtree(repo)
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "init.defaultBranch=main", "init", "-q")
    run("git", "-C", repo, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
        "commit", "-q", "--allow-empty", "-m", "start")
    reef("project", "add", "doomed", "--repo", str(repo))
    reef("plan", "new", "main", "--project", "doomed")
    card = ".reef-app-project[data-project='doomed']"
    page.goto(URL + "/")
    page.wait_for_selector(card)
    # once the page's script runs, Remove asks to be confirmed; before it, a click does nothing
    asked = None
    for _ in range(40):
        page.click(f"{card} button[data-act=remove-project]")
        if page.query_selector(f"{card} button[data-act=confirm-remove]"):
            asked = page.inner_text(f"{card} .reef-app-project-acts")
            break
        time.sleep(0.25)
    # Keep leaves it, Remove asks again, and Yes takes the card away
    page.click(f"{card} button[data-act=keep]")
    kept = (page.query_selector(card) is not None
            and page.query_selector(f"{card} button[data-act=remove-project]") is not None)
    page.click(f"{card} button[data-act=remove-project]")
    page.wait_for_selector(f"{card} button[data-act=confirm-remove]")
    page.screenshot(path=str(SHOTS / "reef-app-remove-project.png"))
    page.click(f"{card} button[data-act=confirm-remove]")
    gone = True
    try:
        page.wait_for_selector(card, state="detached", timeout=10000)
    except Exception:
        gone = False
    listed = [line.split()[0] for line in reef("project", "ls").splitlines() if line.strip()]
    others = page.query_selector(".reef-app-project[data-project='check']") is not None
    check("C79 an admin's Remove asks first, Keep leaves the project, and Yes removes it and takes its card away",
          asked is not None and "Remove doomed, its 1 plan and all their history" in asked and kept and gone
          and "doomed" not in listed and "check" in listed and others,
          {"asked": asked, "kept": kept, "gone": gone, "listed": listed, "others": others})
    # a user who isn't an admin, signed in in a browser of their own, sees the cards with no Remove
    password = WORK / "viewer-password"
    password.write_text(PASSWORD + "\n")
    reef("user", "add", "viewer", "--password-file", str(password))
    viewing = WORK / "viewer-credentials.toml"
    run(REEF / "target/debug/reef", "--conf", WORK / "reef.toml", "--credentials", viewing,
        "login", "--user", "viewer", "--password-file", str(password), cwd=WORK / "repo")
    viewer_token = tomllib.loads(viewing.read_text())["servers"][URL]["token"]
    context = page.context.browser.new_context(ignore_https_errors=True)
    context.add_cookies([{"name": "reef_sign_in", "value": viewer_token, "url": URL}])
    tab = context.new_page()
    try:
        tab.goto(URL + "/")
        tab.wait_for_selector(".reef-app-project[data-project='check']")
        removes = len(tab.query_selector_all("button[data-act=remove-project]"))
    finally:
        context.close()
    check("C79 a user who isn't an admin sees no Remove on any card", removes == 0, {"removes": removes})



def c164_an_admin_removes_a_plan_from_its_row(page):
    """C164: an admin removes a plan from its row in its project's card once they confirm it, Keep leaving it be; the
    row goes as the stream says the plan went, a page open on the plan goes back to the explorer, a page on another
    plan of the project drops it from its plan switch, and a user who isn't an admin sees no Remove on a plan."""
    # a project of its own, with two plans, `demo` holding a node
    repo = WORK / "pruned"
    if repo.exists():
        shutil.rmtree(repo)
    repo.mkdir(parents=True)
    run("git", "-C", repo, "-c", "init.defaultBranch=main", "init", "-q")
    run("git", "-C", repo, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid",
        "commit", "-q", "--allow-empty", "-m", "start")
    reef("project", "add", "pruned", "--repo", str(repo))
    reef("plan", "new", "main", "--project", "pruned")
    reef("plan", "new", "demo", "--project", "pruned")
    node = WORK / "pruned-d1.yml"
    node.write_text("id: D1\ntitle: D1 A demo\ndescription:\n  why: Without D1, nothing shows.\n"
                    "  what: With D1, it does.\n")
    reef("node", "put", str(node), "--project", "pruned", "--plan", "demo")
    # a page open on each plan, the one on `main` listing `demo` in its plan switch
    on_demo = page.context.new_page()
    on_main = page.context.new_page()
    tab = ".reef-app-plan-switch a[href*='/plans/pruned/demo']"
    try:
        on_demo.goto(URL + "/plans/pruned/demo")
        on_demo.wait_for_selector(".reef-app-plan-switch")
        on_main.goto(URL + "/plans/pruned/main")
        on_main.wait_for_selector(tab)
        # the front page's row for `demo`, whose Remove asks to be confirmed once its script runs
        row = ".reef-app-plan-row[data-plan='pruned/demo']"
        page.goto(URL + "/")
        page.wait_for_selector(row)
        asked = None
        for _ in range(40):
            page.click(f"{row} button[data-act=remove-plan]")
            if page.query_selector(f"{row} button[data-act=confirm-remove-plan]"):
                asked = page.inner_text(f"{row} .reef-app-plan-acts")
                break
            time.sleep(0.25)
        # Keep leaves it, Remove asks again, and Yes takes the row away
        page.click(f"{row} button[data-act=keep-plan]")
        kept = (page.query_selector(row) is not None
                and page.query_selector(f"{row} button[data-act=remove-plan]") is not None)
        page.click(f"{row} button[data-act=remove-plan]")
        page.wait_for_selector(f"{row} button[data-act=confirm-remove-plan]")
        page.screenshot(path=str(SHOTS / "reef-app-remove-plan.png"))
        page.click(f"{row} button[data-act=confirm-remove-plan]")
        gone = True
        try:
            page.wait_for_selector(row, state="detached", timeout=10000)
        except Exception:
            gone = False
        listed = reef("plan", "ls", "--project", "pruned")
        main_row = page.query_selector(".reef-app-plan-row[data-plan='pruned/main']") is not None
        check("C164 an admin's Remove on a plan's row asks first, Keep leaves it, and Yes removes it and its row",
              asked is not None and "Remove demo, its 1 node and all their history" in asked and kept and gone
              and "pruned/demo" not in listed and "pruned/main" in listed and main_row,
              {"asked": asked, "kept": kept, "gone": gone, "listed": listed, "main row": main_row})
        # the page open on `demo` went back to the explorer, and the one on `main` dropped it from its switch
        back = True
        try:
            on_demo.wait_for_url(URL + "/", timeout=10000)
        except Exception:
            back = False
        dropped = True
        try:
            on_main.wait_for_selector(tab, state="detached", timeout=10000)
        except Exception:
            dropped = False
        still = on_main.query_selector(".reef-app-plan-switch") is not None
        check("C164 a page open on the removed plan goes back to the explorer, and another plan's switch drops it",
              back and dropped and still,
              {"demo page at": on_demo.url, "dropped": dropped, "main's switch": still})
    finally:
        on_demo.close()
        on_main.close()
    # a user who isn't an admin, signed in in a browser of their own, sees the plans with no Remove
    password = WORK / "viewer-password"
    viewing = WORK / "viewer-credentials.toml"
    if not viewing.exists():
        password.write_text(PASSWORD + "\n")
        reef("user", "add", "viewer", "--password-file", str(password))
        run(REEF / "target/debug/reef", "--conf", WORK / "reef.toml", "--credentials", viewing,
            "login", "--user", "viewer", "--password-file", str(password), cwd=WORK / "repo")
    viewer_token = tomllib.loads(viewing.read_text())["servers"][URL]["token"]
    context = page.context.browser.new_context(ignore_https_errors=True)
    context.add_cookies([{"name": "reef_sign_in", "value": viewer_token, "url": URL}])
    viewer = context.new_page()
    try:
        viewer.goto(URL + "/")
        viewer.wait_for_selector(".reef-app-plan-row[data-plan='pruned/main']")
        removes = len(viewer.query_selector_all("button[data-act=remove-plan]"))
    finally:
        context.close()
    check("C164 a user who isn't an admin sees no Remove on any plan", removes == 0, {"removes": removes})

class Forge:
    """A forge for C159 that serves a bare repo over smart HTTP, `git http-backend` as CGI, to a caller whose basic auth
    carries its one token, with any username, as GitLab takes one; anyone else gets a 401 asking for basic auth."""

    def __init__(self, bare, token):
        """Serves the bare repo on a loopback port of its own, taking the token given."""
        self.root = bare.parent
        self.token = token
        forge = self

        class Handler(http.server.BaseHTTPRequestHandler):
            """One request: refused without the token, else answered by git."""

            def log_message(self, *args):
                """Logs nothing, so the check's output stays its own."""

            def answer(self):
                """Checks the token, then hands the request to `git http-backend` and its answer back."""
                # the token, sent with any username, or a request for one
                given = None
                sent = self.headers.get("Authorization", "")
                if sent.startswith("Basic "):
                    try:
                        given = base64.b64decode(sent[len("Basic "):]).decode().partition(":")[2]
                    except ValueError:
                        given = None
                if given != forge.token:
                    self.send_response(401)
                    self.send_header("WWW-Authenticate", 'Basic realm="forge"')
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                # the request as CGI's variables, every repo under the root exported
                body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
                path, _, query = self.path.partition("?")
                env = dict(os.environ, GIT_PROJECT_ROOT=str(forge.root), GIT_HTTP_EXPORT_ALL="1", PATH_INFO=path,
                           QUERY_STRING=query, REQUEST_METHOD=self.command,
                           CONTENT_TYPE=self.headers.get("Content-Type", ""), CONTENT_LENGTH=str(len(body)),
                           HTTP_CONTENT_ENCODING=self.headers.get("Content-Encoding", ""),
                           GIT_PROTOCOL=self.headers.get("Git-Protocol", ""), REMOTE_ADDR="127.0.0.1")
                done = subprocess.run(["git", "http-backend"], input=body, env=env, capture_output=True)
                # CGI's headers, a blank line, then the body
                out = done.stdout
                split = b"\r\n\r\n" if b"\r\n\r\n" in out else b"\n\n"
                head, _, rest = out.partition(split)
                status, headers = 200, []
                for line in head.decode().splitlines():
                    name, _, value = line.partition(":")
                    if name.strip().lower() == "status":
                        status = int(value.split()[0])
                    elif name.strip():
                        headers.append((name.strip(), value.strip()))
                self.send_response(status)
                for name, value in headers:
                    self.send_header(name, value)
                self.send_header("Content-Length", str(len(rest)))
                self.end_headers()
                self.wfile.write(rest)

            do_GET = answer
            do_POST = answer

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}/{bare.name}"

    def close(self):
        """Stops serving."""
        self.server.shutdown()
        self.server.server_close()


def c159_a_registrant_sets_a_projects_token_from_its_card(page):
    """C159: a remote project's registrant, who isn't an admin, and an admin see a Token control on its card, and another
    user doesn't; a wrong token shows git's refusal, a right one shows "Token set", and the project fetches with it."""
    # a private repo on a forge of its own, which takes one token
    work = WORK / "vault"
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    bare = work / "vault.git"
    run("git", "-c", "init.defaultBranch=main", "init", "-q", "--bare", bare)
    clone = work / "work"
    run("git", "-c", "init.defaultBranch=main", "init", "-q", clone)
    (clone / "README.md").write_text("# Vault\n")
    run("git", "-C", clone, "add", "README.md")
    run("git", "-C", clone, "-c", "user.name=reef", "-c", "user.email=reef@example.invalid", "commit", "-q",
        "-m", "vault")
    run("git", "-C", clone, "push", "-q", bare, "HEAD:main")
    forge = Forge(bare, "glpat-vault-first")
    contexts = []
    try:
        # tokenowner, who isn't an admin, and tokenless, who has nothing to do with it, each logged in
        password = WORK / "c159-password"
        password.write_text(PASSWORD + "\n")
        logins = {}
        for name in ["tokenowner", "tokenless"]:
            reef("user", "add", name, "--password-file", str(password))
            kept = WORK / f"{name}-credentials.toml"
            run(REEF / "target/debug/reef", "--conf", WORK / "reef.toml", "--credentials", kept,
                "login", "--user", name, "--password-file", str(password), cwd=WORK / "repo")
            logins[name] = (kept, tomllib.loads(kept.read_text())["servers"][URL]["token"])
        # tokenowner registers it with its token, from a file
        secret = work / "token.txt"
        secret.write_text("glpat-vault-first\n")
        run(REEF / "target/debug/reef", "--conf", WORK / "reef.toml", "--credentials", logins["tokenowner"][0],
            "project", "add", "vault", "--url", forge.url, "--token-file", secret, cwd=WORK / "repo")
        card = ".reef-app-project[data-project='vault']"

        def tab_of(name):
            """A browser tab of its own signed in as a user, on the front page."""
            context = page.context.browser.new_context(viewport={"width": 1400, "height": 900},
                                                       ignore_https_errors=True)
            contexts.append(context)
            context.add_cookies([{"name": "reef_sign_in", "value": logins[name][1], "url": URL}])
            tab = context.new_page()
            tab.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
            tab.goto(URL + "/")
            tab.wait_for_selector(card)
            return tab

        # the admin sees the control on the remote project, and none on the local one
        page.goto(URL + "/")
        page.wait_for_selector(card)
        admin_sees = page.query_selector(f"{card} button[data-act=edit-token]") is not None
        local_has = page.query_selector(".reef-app-project[data-project='check'] button[data-act=edit-token]")
        # another user sees none, but does see who set it
        outsider = tab_of("tokenless")
        outsider_sees = len(outsider.query_selector_all("button[data-act=edit-token]"))
        outsider_line = outsider.inner_text(f"{card} .reef-app-token")
        # the registrant opens it once the page's script runs
        owner = tab_of("tokenowner")
        shown = owner.inner_text(f"{card} .reef-app-token")
        opened = False
        for _ in range(40):
            owner.click(f"{card} button[data-act=edit-token]")
            if owner.query_selector(f"{card} [data-field=token]"):
                opened = True
                break
            time.sleep(0.25)
        # a wrong token says what git said, and leaves the one kept
        owner.fill(f"{card} [data-field=token]", "glpat-vault-wrong")
        owner.click(f"{card} button[data-act=set-token]")
        owner.wait_for_function(
            "card => document.querySelector(card + ' [data-said=token]')?.textContent.includes('failed')", arg=card,
            timeout=20000)
        refused = owner.inner_text(f"{card} [data-said=token]")
        # the forge rotates it, and the new one, sent as a deploy token's user, is set and kept
        forge.token = "glpat-vault-second"
        owner.fill(f"{card} [data-field=token]", "glpat-vault-second")
        owner.fill(f"{card} [data-field=token-user]", "vault-deploy")
        owner.click(f"{card} button[data-act=set-token]")
        owner.wait_for_function(
            "card => document.querySelector(card + ' [data-said=token]')?.textContent.includes('Token set')",
            arg=card, timeout=20000)
        said = owner.inner_text(f"{card} [data-said=token]")
        after = owner.inner_text(f"{card} .reef-app-token")
        typed = owner.input_value(f"{card} [data-field=token]")
        owner.locator(card).screenshot(path=str(SHOTS / "reef-app-project-token.png"))
        fetched = reef("project", "fetch", "--project", "vault")
        listed = reef("project", "ls")
        check("C159 the registrant and an admin see a project's Token control, and another user doesn't",
              admin_sees and local_has is None and outsider_sees == 0 and opened
              and outsider_line.startswith("Token set by tokenowner, "),
              {"admin": admin_sees, "local": local_has is not None, "outsider": outsider_sees,
               "outsider's line": outsider_line, "opened": opened})
        check("C159 a wrong token shows git's refusal, and a right one shows Token set and fetches",
              shown.startswith("Token set by tokenowner, ") and "doesn't reach" in refused
              and "wrong" not in refused and "Token set" in said and after.startswith("Token set by tokenowner, ")
              and typed == "" and "glpat" not in fetched + listed and "token set by tokenowner" in listed,
              {"shown": shown, "refused": refused, "said": said, "after": after, "typed": typed,
               "fetched": fetched.strip(), "listed": listed.strip()})
    finally:
        for context in contexts:
            context.close()
        forge.close()


def main():
    setup()
    server = start()
    try:
        # the check's own user, the server's first, signed in, since every caller signs in
        signed_in()
        # the check's project, with two plans of one node each, all through the CLI
        reef("project", "add", "check", "--repo", str(WORK / "repo"))
        for plan in ["first", "second"]:
            reef("plan", "new", plan)
            put(plan, node_yaml("A1", f"A1 The first of {plan}"))
        with sync_playwright() as p:
            browser = p.chromium.launch()
            # signed in as the check's own user, as every caller is
            context = signed(browser.new_context(viewport={"width": 1400, "height": 900}, ignore_https_errors=True))
            page = context.new_page()
            # a debug client looks for dx's hot-reload socket, which only `dx serve` answers
            page.on("console", lambda m: "/_dioxus" in m.text or logs.append(f"console.{m.type}: {m.text}"))
            page.on("pageerror", lambda e: logs.append(f"pageerror: {e}"))
            checks = [
                c87_http_lands_on_https,
                c13_every_plan_opens,
                c54_draws_as_in_mdbook,
                c54_selecting_opens_the_panel,
                c54_one_viewer_listens,
                c55_matches_the_viewer,
                c55_answers_the_pointer,
                c129_hotkeys_stay_out_of_text_boxes,
                c15_a_put_shows_live,
                c20_a_stale_save_shows_the_newer,
                c25_a_drag_writes_one_row,
                c25_keys_and_the_sidebar_queue,
                c100_the_node_menu,
                c96_plans_side_by_side,
                c96_a_fetch_reloads_only_its_branchs_plan,
                c180_the_bar_follows_a_branch_moved_by_the_cli,
                c28_a_linked_page_shows_in_the_sidebar,
                c28_an_edited_page_shows_live,
                c68_a_node_link_opens_its_node,
                c69_a_body_put_shows_in_the_sidebar,
                c33_changes_in_the_sidebar,
                c35_comment_threads_in_the_diff,
                c36_comments_follow_the_code,
                c73_a_review_holds_comments_until_submitted,
                c56_drafts_in_the_sidebar,
                c101_semantic_changes,
                c45_a_loop_started_from_the_app_streams_its_transcript,
                c46_a_question_is_answered_in_the_app,
                c47_a_rejected_plan_comes_back_revised,
                c84_an_attached_session_streams_its_transcript,
                c121_the_front_page_sums_up_each_plan,
                c121_the_front_page_follows_one_stream,
                c123_the_chapter_bar_folds_and_pages_on,
                c123_a_fence_draws_live,
                c123_links_stay_in_the_docs,
                c123_a_chapter_has_its_route_and_follows_edits,
                c124_the_main_area_flips_to_the_docs_and_back,
                c124_the_sidebar_shows_the_docs,
                c124_a_node_link_opens_it_in_the_sidebar,
                c124_the_panes_are_kept_across_reloads,
                c179_the_toggle_slides_the_bar,
                c179_the_bar_moves_with_the_sidebar,
                c179_the_bars_are_kept_across_reloads,
                c181_the_bar_has_no_docs_in_sidebar,
                c181_the_corner_button_moves_each_view,
                c181_the_graph_in_the_sidebar_pans_zooms_and_selects,
                c181_the_sidebar_is_kept_across_reloads,
                c141_the_timeline_shows_the_plans_writes,
                c141_a_write_from_the_terminal_shows_live,
                c141_a_node_id_selects_it_on_the_graph,
                c141_older_changes_page_back,
                c142_the_calendar_draws_the_last_year,
                c142_the_hours_toggle_is_kept,
                c142_pressing_a_cell_filters_the_timeline,
                c125_detach_floats_where_it_was,
                c125_the_panel_moves_and_resizes,
                c125_dock_and_drop_dock,
                c125_kept_across_reloads_and_keys,
                c126_code_reads_in_light_and_dark,
                c76_a_nodes_decisions_show_in_its_sidebar,
                c88_history_pages_back,
                c90_the_timeline_says_what_happened,
                c105_a_box_shows_its_runs_progress,
                c105_the_tests_tab_follows_its_run,
                c105_a_run_on_no_node_shows_with_the_sessions,
                c108_the_timeline_and_criteria_show_finished_runs,
                c131_a_group_is_queued_as_its_members,
                c132_a_nodes_needs_are_queued_with_it,
                c217_queue_last_leaves_queued_members_in_place,
                c138_a_queued_nodes_box_shows_its_place,
                c158_scoped_badges,
                c144_a_queue_entrys_click_shows_its_node,
                c139_hide_done_and_state_badges,
                c146_a_kinds_badge,
                c147_kind_chips_mute_the_rest,
                c148_the_docs_end_with_the_registers,
                c148_an_exported_book_draws_the_registers,
                c133_a_screenshot_shows_in_the_description,
                c133_a_cast_plays_beside_its_criterion,
                c133_an_exported_book_shows_them,
                c166_a_criterions_picture_expands_in_a_pop_up,
                c166_a_picture_in_text_expands_in_the_app_and_a_book,
                c169_a_project_page_shows_where_a_summary_lists_it,
                c173_the_notes_part_lists_every_scope_and_follows_writes,
                c173_a_nodes_sidebar_lists_its_notes,
                c173_a_note_link_opens_its_note,
                c173_an_exported_book_opens_note_links,
                c173_search_hits_open_and_follow_writes,
                c191_tied_items_open_highlighted,
                c191_a_flagged_item_shows_its_diff_and_confirms,
                c194_items_are_badged_and_open,
                c194_code_moves_to_the_sidebar,
                c203_crates_and_modules_open_in_place,
                c203_going_to_an_item_opens_its_way,
                c203_a_selection_lights_its_arrows,
                c203_the_largest_modules_open_lay_out,
                c205_signatures_drawn_lay_out,
                c205_fn_boxes_list_their_signatures,
                c206_code_search_lists_and_opens,
                c208_calls_from_a_fn_open_in_place,
                c208_the_widest_calls_lay_out,
                c209_code_inlined_draws_each_call_from_its_line,
                c209_the_largest_module_inlined_lays_out,
                c210_a_value_followed_through_its_calls,
                c211_a_large_open_set_shows_over_http2,
                c207_embedding_progress_falls_live,
                c207_charts_hover_hide_and_zoom,
                c182_one_search_field,
                c174_the_review_panel_promotes_and_leaves,
                c184_a_menu_under_the_users_name,
                c165_the_bar_stays_one_row_with_many_plans,
                c79_an_admin_removes_a_project_from_its_card,
                c164_an_admin_removes_a_plan_from_its_row,
                c159_a_registrant_sets_a_projects_token_from_its_card,
            ]
            for step in checks:
                # every check, or those `--only` names
                if not ONLY or any(step.__name__.startswith(name) for name in ONLY):
                    step(page)
            # C48's on a server of its own, once the first has let go of nothing it needs
            stop(server)
            if not ONLY or any("c48_a_browser_signs_in_and_reaches_its_plan".startswith(name) for name in ONLY):
                c48_a_browser_signs_in_and_reaches_its_plan(browser)
            if not ONLY or any("c51_a_cross_origin_write_is_refused".startswith(name) for name in ONLY):
                c51_a_cross_origin_write_is_refused(browser)
            if not ONLY or any("c85_many_tabs_over_tls_each_read_a_session".startswith(name) for name in ONLY):
                c85_many_tabs_over_tls_each_read_a_session(browser)
            if not ONLY or any("c77_the_account_page_manages_passwords_and_tokens".startswith(name) for name in ONLY):
                c77_the_account_page_manages_passwords_and_tokens(browser)
            if not ONLY or any("c50_the_app_says_who_did_what".startswith(name) for name in ONLY):
                c50_the_app_says_who_did_what(browser)
            if not ONLY or any("c89_every_act_names_its_author".startswith(name) for name in ONLY):
                c89_every_act_names_its_author(browser)
            if not ONLY or any("c136_the_account_page_sets_preferences".startswith(name) for name in ONLY):
                c136_the_account_page_sets_preferences(browser)
            if not ONLY or any("c151_the_account_page_sets_preferences_for_everyone".startswith(name) for name in ONLY):
                c151_the_account_page_sets_preferences_for_everyone(browser)
            if not ONLY or any("c183_nodes_lit_by_who_and_when".startswith(name) for name in ONLY):
                c183_nodes_lit_by_who_and_when(browser)
            browser.close()
    finally:
        stop(server)
    # anything the page logged, then what failed
    print("--- console and errors")
    for line in logs:
        print(line)
    print("--- failed:", json.dumps(failed) if failed else "none")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
