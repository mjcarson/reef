# The app

Open the server's root in a browser and sign in. The sign-in lasts 30 days on that browser.

<video src="../../media/clips/central-app.mp4" controls muted loop playsinline poster="../../media/shots/app-plan.png"></video>

*europa's app in dark mode, signed in as `demo`, on shoal/demo, a copy of shoal's scans plan
made for demos: the plan zoomed into, a group opened, O183 queued first from its menu, O168's
performance charts, M27's steps' trend, then the plan's timeline.*

- **The front page** lists every project, who registered it, how many plans it has and how many
  are active, then its plans: the active ones first, then the rest by their last update. A plan is
  active while a node of it is in progress, a session on it is live, or a test run on it builds
  or runs. Each plan shows:
  - the branch it follows and the commit last fetched of it, or "working tree" for a local
    project's plan that follows none, and who listed it;
  - its state of work: *testing* while a test run builds or runs, else *sessions* while a session
    is live, else *no sessions*;
  - how many of its nodes are done, how many went done in the last 24 hours (hover for which),
    and when it was last updated and by whom;
  - who is working on what: each node in progress with who started it, each live session with
    whose it is and its loop's node, and each test run with who started it and how it stands.

  It changes as the work does, with no reload, over one change stream for the whole page. Times
  are relative; hover over one for the exact time.

  ![europa's front page: reef and shoal, each plan's progress, what is in progress and the live sessions](../../media/shots/app-explorer.png)
- **A plan's page** draws the plan, and follows changes live. Its bar lists the project's plans,
  each with the branch it follows, to move between them. A plan is made for one branch, so the
  bar doesn't change it: `reef plan branch` moves a plan, and an open page's bar names its new
  branch as it moves. The bar stays one row however many plans there are: the tabs it has no
  room for fold into a **+N** menu beside them, the shown plan's always in the row. A narrow
  window's bar shows **← Plans** as its arrow alone, and once it is crowded the shown plan's tab
  drops its branch (hover over the tab to read it); one narrower still scrolls the bar sideways
  rather than wrap it. Your name ends every page's bar: click it
  for a menu of **Account**, for your password and tokens, **Preferences**, for how reef works
  for you ([Your preferences](preferences.md)), and **Sign out**. Escape or a click outside closes
  it.
  The queue beside it is the plan's own, and a fetch
  reloads it only when the branch it follows moved. Click an entry of the queue, or press Enter
  on one, to show its node: a collapsed group hiding it opens, the graph pans to it, and its
  panel opens. With the docs in the graph's place, only its panel opens. Each entry's state is
  a badge in its colour on the graph: ready, waiting, in progress, blocked or done. Switch on
  **Hide done** in the queue's head to leave the done entries out as they go done. The head
  says how many it hides, the rest keep their numbers in the whole queue, and the browser
  remembers the switch. Click a box to open its panel:

  ![shoal/demo's page: the plan's bar, its queue, and O168's panel open beside the graph at its Performance section](../../media/shots/app-sidebar.png)

  - its YAML, which you can edit and save, checked as a put is;
  - **Changes**: the node's captured revisions and their diffs. Each Rust file's changes are
    grouped by what they change: a struct, enum or trait with its definition and the methods
    of its impl blocks, then its loose functions, then its other lines, such as its imports,
    each tagged **new**, **changed** or **removed** with its counts. Click a group to see its
    lines. **Classic**, at the tab's top right, draws every file as git does instead, and the
    browser keeps the pick. Other files, Rust that doesn't parse, and revisions captured before
    reef outlined files show their plain diff;
  - **Comments**: its threads; click a diff line's number to start one there;
  - **Decisions**: every plan its Claude sessions asked approval for, and every question they
    asked, with what was answered;
  - **History**: who made each edit of the node, what it changed and when, newest first, 200
    at a time: **Older edits** shows the next 200. Each start is there too.
  - **Timeline**: everything that happened to the node, newest first, in one list: its edits,
    each start, each capture, each comment, thread mark and resolution, and each test run that
    ended, passed, failed or stopped, with its counts, how long it took and its command. A
    capture's line opens it in **Changes**, a comment's opens **Comments**, and a run's opens it
    in **Tests**. A comment pending in a review isn't there until the review is submitted.
  - **Tests**: the node's newest test run, from `reef test` in its checkout, as it goes: how
    many tests are done and left, how many failed, when it should end, each test binary with
    its counts and time, and each failure with what it printed. **Other runs on this node**
    picks an earlier one. A run that ended is kept with its node, so it is still listed after
    the service restarts, its failures named but what they printed no longer kept.

  | Changes, outlined by symbol | Tests, the node's newest run |
  |---|---|
  | ![C159's Changes tab: its revision, each file, and each Rust file's structs and functions tagged new or changed](../../media/shots/app-changes.png) | ![C157's Tests tab: a passed run, how many tests and how long, and each binary](../../media/shots/app-tests.png) |
  | **History**, each edit of the node | **Timeline**, everything that happened to it |
  | ![C159's History tab: each version, who made it and what it changed](../../media/shots/app-history.png) | ![C159's Timeline tab: its edits, start, captures and test runs in one list](../../media/shots/app-node-timeline.png) |

  A criterion whose `test:` names a Rust test, such as `crates/reef/src/task.rs::tests::steps`,
  says under it how that test last ended in a run on the node's checkout: **✓ last run
  passed**, **✗ last run failed** or **– last run ignored**, how many of the tests it names ran
  if more than one, and when. If any of them failed, it reads failed. Click it to open that run
  in **Tests**; hover for each test and its run. A run with `-q` names no test as it runs, so
  its tests are told as each binary ends, from the tests it listed beforehand, its failures and
  its counts.

  The panel's Details tab draws a node's Performance section as a book's sidebar does: its
  table, change bars, before and after bars and sweeps, and on a group each metric its members
  share, followed across them ([Performance](../../book/performance.md)).

  Under its documentation, the Details tab lists the **Notes** whose `links` name the node, each
  with its type, its name and its description. A wider note also says whose it is. The list
  follows notes put from anywhere, and a name opens the note in the docs beside it.

  | Change bars and before and after, O168 | A group's trend, M27's steps |
  |---|---|
  | ![O168's Performance section: its table, its change bars, then each metric before and after](../../media/shots/app-perf.png) | ![m27steps' trend: each metric two of its members measure, followed across them in plan order](../../media/shots/app-trend.png) |

  While a run on a node builds or runs, a thin bar along the foot of its box shows how far its
  tests have got, red once one fails, and says how far and when it should end on hover. It
  goes once the run ends, and a run whose `reef test` stopped reporting goes a minute later.

  Each comment says who wrote it, "Claude, for ada" where Claude wrote it with ada's login, and
  each thread who marked it last. A revision says who captured it, a decision whose session
  asked it, and a queue entry who placed it.

  Right-click a box, or a group, for its menu: **Queue first** and **Queue last** put it at
  either end of the plan's queue, or move it there, and **Off the queue** takes a queued node
  off. A group is queued as its members: each that isn't done, a group inside it as its own,
  in plan order, so you can move or take off each on its own. **Queue first** moves them all
  to the top, those queued already among them, but **Queue last** adds only those not queued
  yet and leaves the rest where you put them; once every member is queued it greys out and
  says so. `reef queue add` of a group
  still queues the group, which stands for its members. If what you queue waits on needs that
  aren't done or queued ahead of it, the app first asks whether to queue them too, naming
  each: **Queue them too** puts them ahead of it in plan order, so next takes them first,
  **Just** it queues it alone, and **Cancel** queues nothing. At the top nothing is ahead of
  it, so a need queued further down is offered and moved up. **Status** sets a node's to do, in progress, blocked or done, as `reef status` does; a
  group has none, since its status is its members'. **Open** shows the node's panel at any of
  its tabs, and **Copy id** copies its id. Escape, or a click anywhere outside it, closes the
  menu.

  Each queued node's box carries a badge at its top right, drawn like a GitLab scoped label,
  saying how near its work is, in the order the loop takes the queue: **queue | active** while
  it is in progress, **queue | next** for the first it takes after that, and **queue | 3** for
  the third. A node that waits on needs is counted once the entries before it in that order
  finish them, so one queued ahead of its need comes after it. One that waits on a need the
  queue doesn't hold says **queue | waiting**, and a blocked one **queue | blocked**, and
  neither is counted. Done entries show nothing. Hover for it in words. A group queued whole carries it on its
  box, or on its frame's head while it is open, and a group queued as its members badges each
  of them. The badges move as the queue does, from the panel, a menu or `reef queue`, and as a
  node starts, with no reload.

  A node's kind is a badge too, first in the row under its box's title, or before an open
  group's title: its name filled in its colour beside its number (**Feature | 146**), or the
  name alone for an unnumbered kind, and nothing for a generic node. The panel's head shows it
  before the node's id. It is drawn as a book draws it. The toolbar holds a chip for each kind
  the plan has: switch one off to fade that kind's boxes and the arrows between them, so the
  rest stand out, with nothing moved. The choice is kept in the browser, every canvas on the
  page follows it, and the kinds of acceptance criteria are filtered from the panel's
  Acceptance chips.

  Beside it, a box counts its open comment threads: **comments | 2** for threads waiting on
  Claude's answer, and **questions | 1**, in orange, for threads where Claude replied last and
  waits on you. A collapsed group's box counts its members' threads too. Where a box is too
  narrow for its badges side by side, the comment badges shrink to their coloured count; hover
  for the label.

  The button beside the panel's × detaches it, to float over the page where it was, and the
  graph takes the width it freed. Drag its head to move it, and an edge or a corner to resize
  it, no smaller than 240 by 160 pixels and inside the window. The same button docks it again,
  at the width it had docked, and so does dropping it by its head on the right edge, which
  lights as you near it. With its head or one of its edges focused, the arrow keys move or
  resize it. The browser keeps whether it floats, and where, over a reload.
- **A plan's docs**, read as a book: the docs it names with `reef plan docs`, or else its
  root node then its pages. **Graph** and **Docs** in the plan's bar show the docs in the
  graph's place and back, the graph as you left it. With the docs in the sidebar, the sidebar's
  switch turns from them to the selected node's tabs and back, and a node picked on the graph
  shows its tabs there. A link naming a node, in either pane, opens it in the sidebar, and
  selects it on the graph if the graph shows. Each pane keeps what it shows and its chapter for
  the plan, over a reload. The
  docs also have a page of their own, at `/plans/{project}/{plan}/docs/{path}`, which a
  Ctrl-click on a chapter's link opens.
- **Any view beside another**: the button at the main area's top right moves what it shows,
  the graph, the docs, the timeline or the code, to the sidebar, and the main area turns to the
  next of them: the docs after the graph, the timeline after the docs, the code after the
  timeline, and the graph after the code. The bar marks the view the sidebar holds with a dotted line, and picking it there
  swaps the two; the sidebar's × closes it. The docs keep their chapter as they move. The graph
  in the sidebar pans, zooms and selects as it does in the main area, with zoom and **Fit** in
  its head, and a node selected shows its tabs below it, where the node's × or Escape closes
  them, the graph staying. The sidebar keeps what it holds for the plan, over a reload. A note,
  a search hit or a timeline's page opens in the docs beside what shows.

  The chapter bar on the left lists the chapters as mdbook does. The ☰ at the page's top left
  slides it out and back, in the main area and in the sidebar alike, and each pane keeps it open
  or closed for the plan, over a reload: the main area's starts open and the sidebar's closed. In
  the main area it opens beside the page. In the sidebar it opens beside the page too while the
  sidebar is at least twice its width, and past that it slides out from the sidebar's left edge,
  over the graph, moving between the two as you resize the sidebar. It stays inside the stage,
  or the window for a floating sidebar, covering the sidebar's own edge where there is no room,
  with the ☰ still above it. A section folds and unfolds with its ❱, and the one holding the open
  chapter starts unfolded. The chapter shows in mdbook's column, with links to the chapters
  before and after it. A ```` ```reef ```` fence draws as a live view of the plan, as on the
  plan's page. The docs end with the plan's [registers](../../book/registers.md#a-plans-registers),
  a chapter for each kind its nodes have, which follow the plan as a view does. A link to another chapter opens it in the same pane, at the heading its anchor
  names.

  After the registers comes a **Notes** part, listing every note the plan reads: its own, its
  project's and your own ([Notes](notes.md)). Each type has a section, and each note a page.
  The page shows the note's name, its type, whose it is, its description, its body and the links
  it names. A note put or taken out anywhere shows with no reload, even one of your own, which no
  one else's browser hears of. A `note:<name>` link in a page or a node's text opens that note's
  page: in a pane of the docs as its chapter, and from the panel beside the graph in the docs
  beside it. On the docs' own page the browser's back button goes back, and a link naming a node
  opens the plan's page with that node shown. A page edited, or a fetch that moves the plan's
  branch, shows with no reload. **Graph** there goes back to the plan's graph.

  ![shoal/demo's docs in the graph's place: its chapters on the left, the scans plan's page open](../../media/shots/app-docs.png)

  A section tied to code ([Code](code.md#in-the-app)) has a mark in its heading: how many items
  it ties, and a ⚑ with how many are flagged. Click it for the section's code, in a panel at the
  pane's right edge: each item with its kind and file, a flagged one saying how it changed. Click
  an item for its source as central reef keeps it, highlighted. A flagged one shows its diff
  since its section was stamped first, and **Confirm**, on one that changed, says the section
  still holds for it alone. A note's page lists its tied items the same way, under **Code**
  below its text. Escape or the panel's × closes it.
- **The bar's search** is the plan page's one search. `/` focuses it from anywhere on the page
  but a text box. It looks through the plan's graph and through what the project knows, as
  [`reef search` and `reef grep`](search.md) do: its nodes, its pages' sections, their design
  choices, the plans and questions sessions asked approval for, and its notes.

  ![The bar's search with a kind:feature pill, the keys offered for a word begun, and its hits](../../media/shots/app-search.png)

  - Typing in it opens the hits over the page, under the bar. **On the graph** comes first: the
    plan's own nodes whose id or title holds the words, as a book's view finds them. **Enter**
    goes to the first of them on the graph. Below it, each hit shows its link, its title and a
    few words of its text, the words it matched marked.
  - **Grep** matches each line against the pattern instead, with `-i`, `-F`, `-w` and the lines
    of context either side, and marks each match.
  - **Filters are typed in the field**, as GitLab's are, each as `key:value`:

    | Filter | Keeps |
    |---|---|
    | `kind:` | nodes of a kind, such as `kind:feature` |
    | `status:` | nodes whose written status is `todo`, `in-progress`, `done` or `blocked` |
    | `type:` | notes of a type, such as `type:gotcha` |
    | `scope:` | the plan's own, the project's, or your own: `plan`, `project` or `mine` |
    | `in:` | one kind of document: `nodes`, `docs`, `notes` or `decisions` |
    | `plan:all` | every plan of the project, each plan's hit led by its plan |

    With nothing typed, the field offers each key. Typing offers the keys the word starts, and
    once it names one with a `:`, that key's values. The arrows pick one out, and Enter, Tab or a
    click picks it. A value picked, or a filter typed and ended by a space, becomes a pill in the
    field. Each key holds one value, so a new pill of a key takes the old one's place. A pill's
    **×** takes it out, and Backspace in an empty field takes the last pill back into the field
    to edit.
  - **Who and when light the graph.** Four more filters light the nodes on the graph a user
    added or took to done, and when, and fade the rest until their pills are taken out. They
    don't narrow the hits, but the pop-over's nodes on the graph keep to those lit.

    | Filter | Lights the nodes |
    |---|---|
    | `CreatedBy:` | a user added, such as `CreatedBy:ada` |
    | `CreatedWhen:` | added within a span of days |
    | `CompletedBy:` | a user took to done, and done now |
    | `CompletedWhen:` | taken to done within a span of days, and done now |

    A span is one day, `2026-11-28`, or two either side of `..`, either left open:
    `2026-11-28..2026-12-03`, `2026-11-28..` or `..2026-11-30`, in your browser's time zone.
    Typing a `…When:` key offers today, yesterday, the last 7 and 30 days and the month so far,
    and a `…By:` key the users who wrote the plan. A write Claude made for you is yours. Filters
    typed together all hold: `CreatedBy:ada CompletedWhen:2026-12-03` lights what ada added that
    went done today. The nodes lit follow the plan's writes, so one taken to done from the
    terminal lights at once.
  - **A hit opens what it names.** A node is shown on the graph with its panel open, and a
    session's decision opens at its node's Decisions tab. A page's section or design choice, and
    a note, open in the docs beside whatever else shows. Another plan's hit
    opens that plan's page, or its docs.
  - **It follows writes.** A node, page, note or decision written anywhere in the project
    searches again, with no reload. Escape, or a click outside it, closes it, and typing again
    opens it.
- **A merged plan's review**: once a plan merges onto its project's own branch, its bar shows
  **Review**, with how many items the merge left to promote or leave
  ([Promotion](promotion.md)). It shows only while any are left.
  - It opens a panel beside the graph, listing each item by its link, what it is, how it stands
    against the project's of its name, and its title, and why a flagged one was held.
  - **Promote** copies a note or a page to the project, or keeps a feature or an issue in the
    project's registers, which every plan's register chapters list under **From merged plans**.
    **Leave** keeps an item in the plan alone.
  - An item's link opens it: a node on the graph, a note or a page in the docs beside it.
  - An item decided anywhere, the terminal included, goes from the list with no reload.
- **A plan's timeline**: **Timeline** in the plan's bar shows every write to the plan in the
  graph's place, newest first, as `reef plan log` prints them. Each says when, with the exact
  time on hover, who made it, and whether it wrote the whole plan at once, as an import does,
  then each node it changed, with its id, the version it left, its title and what it changed,
  a **done** badge where it took the node to done, and each page it edited. A node's id opens
  it in the sidebar, selected on the graph for when you go back to it, and a page's path opens
  it in the docs beside the timeline, in whichever pane it isn't. A node the plan no longer has is
  named by its id alone. It shows the newest 200 writes, and **Older changes** shows 200 more.
  It reaches back to the plan's oldest kept edit: reef-serve tells the writes from before C119
  from the nodes' and pages' histories as it starts, each naming only the nodes and pages the
  plan still has.
  A write from anywhere, the terminal, Claude or another tab, shows at the top with no reload,
  and the browser keeps the plan on its timeline over a reload.

  ![reef/central's timeline: the activity calendar, then each write, newest first](../../media/shots/app-timeline.png)
- **A plan's code graph**: **Code** in the plan's bar draws the code of the plan's branch, as
  its newest ingested commit holds it, as one graph whose crates and modules open in place
  (C203). Every crate is drawn closed at first. A click on a crate opens it to its modules, and
  a click on a module to its items, keeping the box clicked where it was on screen; a click on an
  open crate's or module's head closes it, and nothing else changes. An edge between two items is
  drawn between the nearest boxes shown that hold them, one arrow for every edge between its
  ends, drawn thicker the more it stands for and saying how many on hover. A type holds its
  variants, fields and methods, and its head folds it. Calls are drawn solid, uses and implements
  dashed. Each box says how many sections and notes tie it, or tie the items it holds, with a
  flag for those whose item changed since they were stamped; a test fn says so too. A click on
  an item selects it: its arrows and the boxes at their ends are drawn full and the rest faded,
  so a flow reads across modules, and its panel opens: its source highlighted, the sections and
  notes that tie it, each opening in the docs beside the graph, the tests that reach it through
  calls, maybe calls and fns passed as values, nearest first, and its edges both ways. A test or
  an edge's other end opens its crate and module, closing nothing, and selects it there.
  **Find a crate, module or item** searches every crate, module and item of the commit by name
  and path, and Enter goes to the best hit the same way. A right-click on a fn's box, or
  **Calls** in its panel, draws every fn it reaches by its calls in the graph's place, to a depth
  picked, each in its crate and module, the fn at the top, those past 250 folded and counted;
  a fn's `+N calls` pill draws its calls past the depth in place, and × goes back (C208,
  [Code](code.md#the-code-graph)). **Code** in its bar draws each fn's source in its box,
  highlighted and numbered as its file, each call's arrow leaving from the line it is written
  on and entering the fn it calls at the line declaring it (C209). The code graph moves to the
  sidebar as the other views do, its panel below it there, and the browser keeps what is open,
  the camera and the item selected for the plan over a reload. With no code ingested on the
  branch, it says that `reef code ingest` sends it.
- **A plan's activity calendar** sits atop its timeline: a cell a day over the last 53 weeks,
  as GitHub's contribution graph draws them, or with **Hours** a cell an hour of each day over
  the last 28 days, so when in the day work happens shows. Each cell is shaded by how many
  nodes the writes in it changed, in your browser's time zone: empty for none, then five shades
  from blue to bright green, the brightest kept for a day far busier than the rest, such as an
  import's. Hovering a cell says its count and its day or hour; pressing it shows only its
  writes below, and pressing it again, or **All changes**, all of them. The browser keeps Days
  or Hours for every plan.
- **The sessions panel**, from the bar, shows each session attached to central reef, live:
  - the headless sessions `reef loop run` started, whose loops it starts, pauses and stops and
    whose questions and plans it answers;
  - a Claude Code session of your own, attached with `! reef start` or `! reef attach` typed in
    it, which it shows with its loop's node and its transcript, to read: no buttons, since you
    answer it in its terminal. `! reef detach` there, or the session's end, shows it ended.

  Each row says who attached its session, who started its loop, and who changed the loop last,
  where that was someone else. Beneath, **Test runs** lists each run on no node, `reef test` in
  a checkout no node was started in: its host, its command, how far it has got and when it
  should end, and who started it, those that ended folded away under **Ended runs**. [With Claude Code](claude-code.md) says how to attach each.
- **Your name in the bar** opens your account: your password, your tokens and your preferences,
  and, for an admin, every user, who added each, and the log of acts on users. Each preference
  is picked for everything you work, and each override is listed with the project or plan it is
  for, cleared from there, and added from the row beneath, as `reef preference` sets them
  ([Your preferences](preferences.md)). **For everyone** lists each one an admin set for
  everyone working a project or a plan, with who set it, and an admin clears one from its row
  and adds another from the row beneath.
