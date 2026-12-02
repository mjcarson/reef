# X8: the answers drawn

Drawn by `x8-semantic draw --seed 8` from X7's corpora: 20 documents of each project, as many of each kind as divide them evenly, of at least 200 characters, none an X7 query wants. Each query is written from its document before any engine runs; a document no agent would ask for is replaced by its kind's next spare.

## reef

| Kind | # | Link | Title | Chars |
|---|---:|---|---|---:|
| Node | 1 | `node:C164` | C164 Removing a plan | 2626 |
| Node | 2 | `node:C120` | C120 Each plan summed up | 2801 |
| Node | 3 | `node:C10` | C10 Shoal's config made safe | 877 |
| Node | 4 | `node:C57` | C57 Shoal in-process or external | 1227 |
| Node | spare 1 | `node:C135` | C135 Five commands to drive reef | 8934 |
| Node | spare 2 | `node:C22` | C22 next follows the user's order | 1349 |
| Node | spare 3 | `node:M8` | M8 Claude fed from the terminal | 497 |
| Section | 1 | `design/architecture.md#shoal-in-the-build` | Shoal in the build | 1079 |
| Section | 2 | `design/store.md#context` | Context | 1289 |
| Section | 3 | `design/code-and-comments.md#open-questions` | Open questions | 206 |
| Section | 4 | `design/feed-loop.md#what-c84-found` | What C84 found | 2107 |
| Section | spare 1 | `design/feed-loop.md#what-c60-found` | What C60 found | 2496 |
| Section | spare 2 | `design/store.md#comments` | Comments | 230 |
| Section | spare 3 | `design/feed-loop.md#what-c44-found` | What C44 found | 3012 |
| Choice | 1 | `design/app.md#design-choices-15:1` | A third choice for the main area | 309 |
| Choice | 2 | `design/app.md#design-choices-13:4` | Who is working on what | 305 |
| Choice | 3 | `design/architecture.md#design-choices-3:3` | Puts come in batches, checked as one change | 430 |
| Choice | 4 | `design/feed-loop.md#design-choices-1:7` | Merged before the next group | 488 |
| Choice | spare 1 | `design/feed-loop.md#design-choices-3:7` | Per project, spanning its plans | 242 |
| Choice | spare 2 | `design/architecture.md#design-choices-9:2` | It takes the same YAML as frontmatter | 232 |
| Choice | spare 3 | `design/architecture.md#design-choices-7:5` | A history is best-effort | 230 |
| Decision | 1 | `node:C157#decision-8` | GitHub can't play asciinema casts inside a README, and the repo (github.com/mjcarson/reef) is public. How should the README's two demo clips be embedded? Central reef has a web app as well as the CLI, and a book renders as a page. What should each of the two README demo clips show? Some tutorials change a plan: putting a node, setting status, accepting a criterion, queueing, logging in, registering a project. On europa, what should those recordings write to? For the central reef install guide, how far should the recorded install go? | 3925 |
| Decision | 2 | `node:C128#decision-2` | C128 Sign-in always required | 15923 |
| Decision | 3 | `node:C120#decision-2` | C120 Each plan summed up | 9450 |
| Decision | 4 | `node:C79#decision-1` | C79 removes a project through `DELETE /api/v1/projects/{name}` and `reef project rm NAME`. Should the app get a way to do it too? Removing a project deletes all its plans, history and comments, and can't be undone. How should `reef project rm` confirm? The project's own history goes with it, so who removed it has to be kept somewhere else. Where? | 2441 |
| Decision | spare 1 | `node:C160#decision-3` | M18: A project's knowledge, kept and searched | 18466 |
| Decision | spare 2 | `node:C124#decision-2` | C124 Either pane shows the docs | 10985 |
| Decision | spare 3 | `node:C137#decision-1` | Claude Code 2.1.332 only lets SessionStart and UserPromptSubmit hooks set a session's title, and no prompt comes after next_task. So a session can be named for its node at the kickoff only if the loop already holds the node by then. I can arrange that for single queued nodes: Stop's injector would hold the node before `/clear`, as C135's waiter already does, and SessionStart(clear) would hold it when there's no multiplexer. Rounds and a wide loop's own first node are taken by next_task itself, though. How should those be named? If a user renames a loop's session with /rename, what should reef do with that name? What should the name say beyond the node's title (e.g. `C137 A loop's session named for its node`)? | 3804 |
| Note | 1 | `note:clippy-baseline` | clippy-baseline | 1576 |
| Note | 2 | `note:browser-checks` | browser-checks | 9694 |
| Note | 3 | `note:shoal-cluster-checks` | shoal-cluster-checks | 1760 |
| Note | 4 | `note:signature-fixer` | signature-fixer | 1290 |
| Note | spare 1 | `note:schema-pins` | schema-pins | 1219 |
| Note | spare 2 | `note:disk-space` | disk-space | 3145 |
| Note | spare 3 | `note:docker-image-checks` | docker-image-checks | 1253 |

## shoal

| Kind | # | Link | Title | Chars |
|---|---:|---|---|---:|
| Node | 1 | `node:O148` | O148 A shed stream's wait doubled | 342 |
| Node | 2 | `node:m27-exit-again` | m27-exit-again M27's exit again, on its fixes | 1948 |
| Node | 3 | `node:I456` | I456 Item 456: a disk's first apply batch after cheap applies runs many bounds long | 443 |
| Node | 4 | `node:O197` | O197 An ordered page of whole rows walks each partition alone | 1134 |
| Node | 5 | `node:I347` | I347 Item 347: encode steps bounded by rows | 346 |
| Node | spare 1 | `node:I365` | I365 Item 365: a projection still needs its partition key | 1323 |
| Node | spare 2 | `node:I428` | I428 Item 428: a slim capture keeps every member's scan figures | 370 |
| Node | spare 3 | `node:I359` | I359 Item 359: the cell's own climb, not the scan's | 374 |
| Section | 1 | `features/bench-paced-stream.md#limitations` | Limitations | 984 |
| Section | 2 | `appendix/resolved/volatile-majority-loss.md#tests` | Tests | 1073 |
| Section | 3 | `future-work/volumes/contract.md#how-it-would-be-measured` | How it would be measured | 230 |
| Section | 4 | `features/sort-key-ranges.md#related` | Related | 878 |
| Section | 5 | `object-storage/stripe-row-costs.md#3-the-cold-commit` | 3. The cold commit | 356 |
| Section | spare 1 | `cluster-testing/performance.md#memory-in-round-16-what-a-row-is-charged` | Memory in round 16: what a row is charged | 796 |
| Section | spare 2 | `features/order-index-storage.md#tests` | Tests | 5153 |
| Section | spare 3 | `appendix/known-issues.md#suggested-triage-order` | Suggested triage order | 3708 |
| Choice | 1 | `features/declared-order.md#design-choices:2` | `order` written on every order field | 250 |
| Choice | 2 | `features/inventory-wizard.md#design-choices:6` | Groups are named by a draft identity, not by name | 311 |
| Choice | 3 | `features/client-cancel.md#design-choices:7` | An optional peer capability, not wire version 8 | 389 |
| Choice | 4 | `features/scrub-and-repair.md#design-choices:11` | A stripe whose copies disagree stops | 571 |
| Choice | 5 | `features/stats-tui.md#design-choices:8` | Space is a leader key, as in shoalctl | 327 |
| Choice | spare 1 | `features/tmdb-dataset-deployment.md#design-choices:2` | The schema is the library, not an `include!` | 389 |
| Choice | spare 2 | `features/inventory-wizard.md#design-choices:4` | The paths are used as given | 244 |
| Choice | spare 3 | `features/store-reads-in-place.md#design-choices:3` | The run spans what needs the file | 329 |
| Decision | 1 | `node:I366#decision-1` | Item 366 adds one test to shoal-proto and changes comments. How should it be verified and counted? (For #365 you chose no workspace run.) The new test pins the object answer's 80-byte head at each field's offset. Should the same test also pin the operation's 56-byte head at every field? Today only its length and two bytes are checked. | 1759 |
| Decision | 2 | `node:I375#decision-1` | Item 375's timing will run on europa. If the shard turns out to be on its cpu in kernel code that its page faults don't explain, may I run `sudo bpftrace` there, attached only to the test's pid, to get kernel stacks? Should a page's merge and wave-reader polls past 100 µs be counted as a new always-on figure in the walk class figures and NodeStats? Both clocks are already read on every poll, so it costs one compare. | 1805 |
| Decision | 3 | `node:O163#decision-2` | O163: a partition the scan budget cannot hold is refused before it is encoded or read | 8098 |
| Decision | 4 | `node:O178#decision-1` | The project CLAUDE.md is 353,854 chars against Claude Code's 40,000 warning, 221k of it the Build Commands log. Where should the verbatim backup of the old file go? The detail cut from CLAUDE.md (every targeted test and lab command, the full architecture invariants, the benchmark workload kinds, the full plan rules) would move verbatim into reference files that sessions read on demand, with CLAUDE.md pointing at them. Where should they live? This checkout is on reef node O178 (in progress, still unplanned), so a commit now would likely be captured as one of O178's revisions. How should the CLAUDE.md change be committed? | 3125 |
| Decision | 5 | `node:O165#decision-2` | O165: a get's load validates a partition's pieces in the loader's task, a step between each | 10976 |
| Decision | spare 1 | `node:O178#decision-2` | Shrink the project CLAUDE.md under 40k chars, then finish O178, then commit each alone | 11746 |
| Decision | spare 2 | `node:O168#decision-1` | O168 changes the shared fold (`walk_pieces`) so it lets each base record go once it has read past it. Three callers use that fold: a whole partition with fragments, a split partition with fragments, and a resident overlay folded over its archive. The overlay case is item 377's overlay half. Should the overlay path's draws (and O163's projection of them) change too, or only the two fragments paths? O168's Benchmark row names X19's E2 re-run with fragments. X19's harness is a spike branch that was never merged. How should the before and after be measured? | 2899 |
| Decision | spare 3 | `node:O172#decision-2` | O172: a split partition under an overlay or fragments reads only its window | 13309 |

