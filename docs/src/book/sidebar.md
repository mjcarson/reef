# The sidebar

![O168's sidebar in shoal/demo's book, scrolled to its Performance section: the table, then the change bars and before and after](../media/shots/book-sidebar.png)

Clicking a box opens a sidebar. Each of its sections folds from its header (▾), and the
header stays pinned to the sidebar's top while you scroll through the section, so a long one
can be folded from anywhere in it. The sections, all open to start:

- **Description:** *Why* the work is needed and *what* finishing it will do, then any longer
  details. See [Why and what](why-and-what.md). A screenshot it draws is shown inline, and a cast
  is played in place ([Screenshots and casts](attachments.md)).
- **Acceptance:** its acceptance criteria, each with the screenshots and casts that show it met.
  See [Acceptance criteria](acceptance.md).
- **Performance:** it shows how the work changed what was measured. See
  [Performance](performance.md).
- **Documentation:** each doc link, with *Open page ↗*, and below it that section of the doc,
  which its header (▾) folds. It is fetched only when the sidebar shows it, so docs add
  nothing to the page. A book opened from `file://` cannot fetch, and says so.
- **Design choices.**
- **The rest:** members, needs, what needs it, and the node's own body.

Above the sections, the head says where the node stands (done, in progress, ready, to do or
blocked, and optional), its id, its title, and the path of groups it sits in, each a link that
shows that group. **Open page** goes to the node's own chapter when it has one, and **Show in
diagram** centres the diagram on it. `Esc` or × closes the sidebar, and its left edge drags to
widen it.
