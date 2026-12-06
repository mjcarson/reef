# The JSON API

`api::router(service)` is a plain axum 0.8 router, the version Dioxus 0.7.10 resolves, so reef-app
can mount it beside its server functions. It takes an `Arc<Service<B>>`, or the `&'static Service`
that `Service::shared` opens. Every route is one service call, and every body and answer is a
`reef-api` type; `reef_api::paths` has every path, and builders that percent-encode ids.

| Route | Answer |
|---|---|
| `GET /api/v1/projects` | every `Project`, each with its `registered`: when, and by whom, where its history says |
| `POST /api/v1/projects` `NewProject` | `AddedProject`: 201, 409 if the name or repo is taken, or 502 if its `remote` can't be fetched |
| `DELETE /api/v1/projects/{project}` | `ProjectRemoved`: 200 with its plans, how many nodes they had, its URL and the clone deleted, 404 if no project has the name, 401 or 403 unless an admin asks (C79) |
| `GET /api/v1/find-project?dir=&remote=` | the `Project` a directory belongs to, or one of its checkout's remotes was registered by, or 404 |
| `POST /api/v1/projects/{project}/fetch` | `Fetched`: 200 whether its branches moved or not, each other branch a plan follows saying what came of its own fetch, 422 for a local project, or 502 if its registered branch can't be fetched |
| `GET /api/v1/projects/{project}/branches` | the branches its repo has: a remote's as `git ls-remote --heads` lists them now, a local repo's as it keeps them |
| `GET /api/v1/projects/{project}/plans` | every `PlanInfo`, each with its `registered`, as a project |
| `POST /api/v1/projects/{project}/plans` `NewPlan` | `AddedPlan`: 201, or 200 if it was listed |
| `GET /api/v1/projects/{project}/plan-summaries` | every `PlanSummary`, in its listing's order: the plan's `PlanInfo`, the commit its docs are read at, its nodes by status with its groups left out, its last update, its nodes done in the last 24 hours, each node in progress with who started its work, its live sessions and runs, its state (`testing`, `sessions` or `no-sessions`) and whether it is `active` |
| `GET …/plans/{plan}` | its `PlanInfo`, naming the revision readers load and the branch it follows |
| `DELETE …/plans/{plan}` | `PlanRemoved`: 200 with how many nodes it had, 404 if its project lists no plan of the name, 409 if a loop over every plan of the project holds one of its nodes, naming its pane and the node, 401 or 403 unless an admin asks (C164) |
| `PUT …/plans/{plan}/branch` `PlanBranch` | `Branched`: 200 if it follows the branch now, its `promotion` saying what a change onto the project's own branch promoted and listed (C174), or 422 if the repo has no such branch or the plan's links would break there |
| `GET …/plans/{plan}/nodes` | its `Listing` |
| `POST …/plans/{plan}/nodes` `Puts` | `Checked`: 200, 409 if stale, 422 if it would add a problem |
| `GET …/plans/{plan}/nodes/{id}` | the `StoredNode` |
| `POST …/plans/{plan}/move` `MoveNodes` | `Moved`: 200 if they moved to the plan named, everything of theirs with them, 404 if one isn't in the plan, 409 if the other plan has its id or a loop holds it, 422 if either plan would gain a problem |
| `GET …/plans/{plan}/nodes/{id}/history?older=&limit=` | a `HistoryPage` of the node's `Logged` edits, newest first, a node removed included |
| `PUT …/plans/{plan}/revision` `PlanWrite` | `Rewrite`: 200, or 422 if it would add a problem |
| `GET …/plans/{plan}/payload` | the viewer's `Payload` |
| `GET …/plans/{plan}/check` | its problems, as check prints them |
| `GET …/plans/{plan}/docs/{*path}` | a doc as its HTML page (`docs/design.html` for `docs/design.md`), the plan's page or the repo's file, or 404 |
| `GET …/plans/{plan}/book` | its docs as a `Book`: what it was read from (`folder`, `summary` or `plan`), a summary's title, and its items, each a `chapter` with its title, doc, node, served `page`, mdbook number and own items, a `part` or a `separator`; or 404 if the plan isn't listed |
| `PUT …/plans/{plan}/book` `PlanDocs` | `DocsNamed`: 200 if it reads those docs now, 422 if they aren't there or would add a problem, or 404 if the plan isn't listed |
| `GET …/plans/{plan}/pages` | its own pages: a `PageListing` |
| `POST …/plans/{plan}/pages` `PageEdit` | `PageEdited`: 200, 409 if stale, 422 if it would add a problem; a `fork` of a project's page, or a `flag` to promote one of the plan's, too (C174) |
| `GET …/plans/{plan}/pages/{*path}` | the `StoredPage`, or 404 |
| `GET …/plans/{plan}/page-history/{*path}?older=&limit=` | a `HistoryPage` of the page's `Logged` edits, newest first |
| `GET …/plans/{plan}/notes` | the notes it reads: a `NoteListing` of each `StoredNote` by name, its own, its project's and the caller's own, the nearest of each name, each with its `scope` (C167, C168) |
| `POST …/plans/{plan}/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, 400 for a name that isn't kebab-case; a `fork` of a project's note too, stale if the project's moved on from the version it names (C174) |
| `PATCH …/plans/{plan}/notes` `NoteEdits` | `NotesEdited`, a batch judged against the whole plan as one change, so notes linking each other land together: 200 with each note's version, 409 if any is stale, 422 if it would add a problem, 400 for a note named twice or a name that isn't kebab-case (C176) |
| `GET …/plans/{plan}/notes/{name}` | the nearest `StoredNote` of the name it reads, or 404 |
| `GET …/plans/{plan}/notes/{name}/history?older=&limit=` | a `HistoryPage` of its own note's `Logged` edits, newest first |
| `GET /api/v1/projects/{project}/notes` | its own notes, which every plan of it reads: a `NoteListing` (C168) |
| `POST /api/v1/projects/{project}/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, as taking out one any plan links does, 400 for a name that isn't kebab-case |
| `PATCH /api/v1/projects/{project}/notes` `NoteEdits` | `NotesEdited`, a batch judged within the project's notes as one change: 200, 409 if any is stale, 422 if it would add a problem, 400 for a note named twice (C176) |
| `GET /api/v1/projects/{project}/notes/{name}` | the `StoredNote`, or 404 |
| `GET /api/v1/projects/{project}/notes/{name}/history?older=&limit=` | a `HistoryPage` of the note's edits, newest first |
| `GET …/plans/{plan}/promotions?all=` | what its merge left to promote or leave: a `PromotionListing` of each `PromotionItem`, its open ones unless `all=true`, in link order, with its kind, how it stood against the project's (`ListedAs`), why a flagged one was held, its state, its title and who decided it (C174) |
| `POST …/plans/{plan}/promotions` `Promote` | `Promoted`: 200 if promoted to the project or left, 404 if the plan has no such item or it can't be left, 422 if the project's copy would add a problem |
| `GET /api/v1/projects/{project}/registers` | the features and issues its plans promoted: a `RegisterListing` of each `RegisterEntry`, by plan and node (C174) |
| `GET …/plans/{plan}/search?q=&scope=&kind=&type=&status=&limit=` | the plan's knowledge, its project's and the caller's own notes, the nearest of each name, ranked by BM25 fused with meaning once the project's documents are embedded (C178): a `SearchHits` of each `SearchHit`, best first, with its link, title, scope, plan and `Snippet`; 400 for a search that can't be run as asked, 404 for a plan that isn't listed (C171) |
| `GET /api/v1/projects/{project}/search?q=&scope=&kind=&type=&status=&limit=` | the same over every plan of the project, beside the project's and the caller's own notes |
| `GET …/plans/{plan}/grep?pattern=&ignore_case=&fixed_strings=&word_regexp=&context=&scope=&kind=&type=&status=&limit=` | each line of the plan's knowledge, its project's and the caller's own notes, the nearest of each name, that a pattern matches, as ripgrep matches: a `GrepMatches` of each `GrepDocument` in grep's order, with its link, kind, scope, plan and `GrepLine`s (a match's `marks`, or context), and how many lines `matched` in all; 400 for a pattern regex can't read, saying where, or a grep that can't be run as asked, 404 for a plan that isn't listed (C172) |
| `GET /api/v1/projects/{project}/grep?pattern=&ignore_case=&fixed_strings=&word_regexp=&context=&scope=&kind=&type=&status=&limit=` | the same over every plan of the project, beside the project's and the caller's own notes |
| `GET /api/v1/projects/{project}/pages` | its own pages, which every plan of it reads under its own: a `PageListing` at revision 0 (C169) |
| `POST /api/v1/projects/{project}/pages` `PageEdit` | `PageEdited`: 200, 409 if stale, 422 if it would add a problem to the project or any plan of it |
| `GET /api/v1/projects/{project}/pages/{*path}` | the `StoredPage`, or 404 |
| `GET /api/v1/projects/{project}/page-history/{*path}?older=&limit=` | a `HistoryPage` of the page's edits, newest first |
| `GET …/plans/{plan}/activity?older=&limit=` | an `ActivityPage` of the plan's writes, newest first, 200 at a time: each a `Wrote` of when, who, and a `Touched` for each node and page it wrote, saying what it changed of it |
| `GET …/plans/{plan}/activity/counts?by=&tz=&from=&to=` | `ActivityCounts` of the plan's node changes, an `ActivityCell` a day (`by=day`, the default) or an hour (`by=hour`) of a window of days in an IANA time zone (`tz`, UTC by default), each with its span; `from` and `to` are local `YYYY-MM-DD`, by default the 53 weeks from a Sunday, or the 28 days, ending today; 400 for a zone reef doesn't know, a day that isn't one, or a window backwards or past 1,100 days by day or 100 by hour |
| `GET …/plans/{plan}/activity/nodes?user=&tz=&from=&to=` | `Worked`: the ids of the nodes a user's writes (`user`, a write Claude made for them included; everyone's if left out) added that the plan still has, and of those they took to done that are done now, each in the plan's order, within a span of local `YYYY-MM-DD` days in an IANA time zone (`tz`, UTC by default), either end left open; an entry kept before C183, which names no added nodes, is joined with its edits; 400 for a zone reef doesn't know, a day that isn't one, or a span backwards (C183) |
| `GET …/plans/{plan}/attachments` | every `Attachment` of its nodes, by node in written order, then by name: an `AttachmentListing` |
| `GET …/plans/{plan}/attachments/{id}` | the node's `AttachmentListing` |
| `GET …/plans/{plan}/attachments/{id}/{name}` | its bytes as their kind, `ETag` its SHA-256, 304 if `If-None-Match` names it, or 404 |
| `PUT …/plans/{plan}/attachments/{id}/{name}` the bytes | `Attached`: 201, 200 if it replaced one, 400 for a bad name, 404 if the plan has no such node, 413 past 8 MiB, 415 if its bytes aren't the kind its name says |
| `DELETE …/plans/{plan}/attachments/{id}/{name}` | `Detached`: 200, 404 if there is none, 422 if its node's text or evidence names it |
| `GET /api/v1/projects/{project}/queue/history?older=&limit=` | a `HistoryPage` of its queue's `Logged` edits, every plan's, newest first |
| `GET …/plans/{plan}/queue` | the plan's own `QueueListing`: its entries alone, in their order |
| `GET …/plans/{plan}/queue/history?older=&limit=` | a `HistoryPage` of the plan's queue's `Logged` edits, newest first |
| `GET /api/v1/projects/{project}/work` | every `WorkRecord` of its nodes, by node |
| `GET …/plans/{plan}/work/{id}` | the node's `WorkRecord`, or 404 if it wasn't started |
| `POST …/plans/{plan}/work/{id}` `StartWork` | `Started`: 200, 409 if stale, 422 if the node is not in its plan |
| `POST …/plans/{plan}/work/{id}/captures` `AddCapture` | `Captured`: 200 if kept or unchanged, the node's threads followed to its latest revision and its trailers' threads resolved, 409 if started again since, 422 if not started |
| `GET …/plans/{plan}/work/{id}/revisions` | every `Revision` of the node, oldest first, its files without their hunks |
| `GET …/plans/{plan}/work/{id}/revisions/{n}` | the `Revision`, or 404 |
| `GET …/plans/{plan}/work/{id}/revisions/{n}/files/{*path}` | the `FileDiff`, its hunks and lines, or 404 if the revision doesn't list it |
| `GET …/plans/{plan}/comments` | every `Thread` of the plan, by number, its comments rendered, a line's with where it was `followed` and the revision it went `outdated` in |
| `GET …/plans/{plan}/nodes/{id}/comments` | every `Thread` on the node, by number |
| `POST …/plans/{plan}/nodes/{id}/comments` `NewThread` | `Commented`: 200, 422 if the node is not in its plan or the line not in its revisions |
| `GET …/plans/{plan}/comments/{n}` | the `Thread`, or 404 |
| `POST …/plans/{plan}/comments/{n}/replies` `NewReply` | `Commented`: 200, or 422 if no thread starts at `n` |
| `PUT …/plans/{plan}/comments/{n}/state` `MarkThread` | `Marked`: 200, 409 if stale, 422 if no thread starts at `n` |
| `POST …/plans/{plan}/comments/{n}/resolution` `ResolveThread` | `Resolved`: 200, 409 if stale, 422 if no thread starts at `n` or the project has no such revision |
| `GET /api/v1/loops` | every `Loop`, by pane |
| `POST /api/v1/loops` `EditLoop` | `LoopEdited`: 200 if written, 409 if the pane's loop feeds another project or plan or another loop holds the node, 422 if the pane has no loop or the node isn't the loop's or in its plan |
| `GET /api/v1/projects/{project}/loops` | every `Loop` feeding the project, by pane, each naming who started it and changed it last |
| `GET /api/v1/projects/{project}/loops/history?older=&limit=` | a `HistoryPage` of the acts on its loops and sessions, newest first |
| `POST /api/v1/test-runs` `OpenRun` | the `TestRun` opened, 400 for an id a path can't hold or a node with no plan or not in it, 404 if the project or plan isn't there |
| `GET /api/v1/test-runs/{run}` | the `TestRun`, each failure with its output, or 404 |
| `POST /api/v1/test-runs/{run}` `RunReport` | the `TestRun` as reported, or 404 if the service doesn't hold it, so its client opens it again |
| `GET /api/v1/projects/{project}/test-runs` | every `TestRun` it keeps, newest first, each failure's output left out |
| `POST /api/v1/projects/{project}/code/lacks` `CodeLacks` | `CodeLacking`: the blobs named it keeps no items for at the walker's version, and whether it keeps the commit; 400 for an id that is no git object's (C186) |
| `POST /api/v1/projects/{project}/code/blobs` `AddCodeBlobs` | `CodeBlobsAdded` once the blobs are kept; 400 for an id that is no git object's or a text over 2 MiB |
| `POST /api/v1/projects/{project}/code/commits` `AddCodeCommit` | `CodeCommitAdded` once the commit is kept and made its branch's newest; 400 while it names a blob not kept |
| `GET /api/v1/projects/{project}/code/commits/{commit}` | the `StoredCommit`, or `null` if it isn't ingested |
| `GET /api/v1/projects/{project}/code/commits/{commit}/items?path=` | `CodeFileItems`: one file's items; 404 if the commit or the file isn't kept |
| `GET /api/v1/projects/{project}/code/commits/{commit}/source?path=&name=` | `CodeSource`: an item's source, found by its name or its plain name, or its whole file's; 404 if none is kept, 400 for a name that finds several |
| `POST /api/v1/projects/{project}/code/edges/lacks` `EdgesLacks` | `EdgesLacking`: the edge sets named it doesn't keep at the resolver's version, and whether it keeps the commit's edges; 400 for an id that is no commit's or set's (C192) |
| `POST /api/v1/projects/{project}/code/edges` `AddEdgeSets` | `EdgeSetsAdded` once the sets are kept; 400 for an id that is no set's |
| `PUT /api/v1/projects/{project}/code/commits/{commit}/edges` `CommitEdges` | `CommitEdgesAdded` once each file's set is kept as the commit's; 400 while the commit isn't kept, it names a file the commit lacks, or a set not kept |
| `GET /api/v1/projects/{project}/code/commits/{commit}/edges?path=&name=` | `ItemEdges`: an item's edges out and in, each with the other end's file, name, crate path and lines, or its file's module's with no `name`; 404 if the commit, the file, the item or the commit's edges aren't kept, 400 for a name that finds several |
| `PUT /api/v1/projects/{project}/code/commits/{commit}/coverage` `CoverageMap` | `CoverageKept` once the map `reef test --map` made is kept, the map its branch kept before let go of (C196); 400 for an id that is no git object's or a test naming an item past the map's |
| `GET /api/v1/projects/{project}/code/commits/{commit}/coverage` | the `KeptCoverage`, or `null` if none is kept whole |
| `POST /api/v1/projects/{project}/code/commits/{commit}/reaching` `ReachingQuery` | `TestsReaching`: every test fn of the commit, and those that reach any item asked about by its tests' reach, a test fn asked about reaching itself; `null` if the commit isn't ingested (C197) |
| `POST /api/v1/projects/{project}/code/maps` `MapsQuery` | `CodeMaps`: the reach and the coverage map that stand for a commit, its own where it has them, else the first of its branches' newest, as `reef test --affected` reads them (C197) |
| `GET /api/v1/projects/{project}/plans/{plan}/code` | the `CodeHead` of the branch the plan follows, or `null` if nothing is ingested on it |
| `POST /api/v1/projects/{project}/plans/{plan}/ties` `TiesPut` | `TiesStamped` once one of the plan's pages' or repo docs' sections' ties are kept: a section whose text print is unchanged keeps its stamp unless `confirm` names its anchor (C188), any other sent is stamped anew, a stored one not sent is dropped; 404 for a page the plan doesn't keep, 400 for a commit id, a path or anchors no checkout sends, or a confirmed anchor not sent (C187) |
| `GET /api/v1/projects/{project}/plans/{plan}/ties?path=` | every `StoredTies` of the plan's pages and repo docs, or of one page's or doc's, in home, path and anchor order, each tie whose item changed, went or moved since its stamp in its `flagged`, judged at the plan's newest ingested commit (C188) |
| `POST /api/v1/projects/{project}/ties` `TiesPut` | `TiesStamped` once one of the project's own pages' sections' ties are kept; 404 for a page it doesn't keep, 400 for a repo doc, whose ties are a plan's |
| `GET /api/v1/projects/{project}/ties?path=` | every `StoredTies` of the project's own pages, or of one, flagged at the newest commit ingested on the project's own branch (C188) |
| `GET /api/v1/changes?project=&plan=` | server-sent events, one a `Change` |
| `POST /api/v1/tokens` `SignIn` | `IssuedToken`: 201, 401 if no user has that name and password, the same words for either, or 429 with `Retry-After` if too many failed lately |
| `GET /api/v1/tokens?user=` | every `TokenInfo` of the caller's, the one it sent marked `current`, or of the user an admin names; 401 or 403 otherwise |
| `DELETE /api/v1/tokens/current` | `SignedOut`: the token the caller sent revoked, or 401 if it sent none |
| `DELETE /api/v1/tokens/{id}` | `SignedOut`: the token revoked, or 404 unless it is the caller's, or any to an admin |
| `GET /api/v1/me` | `Me`: the user the caller's token signs in, and whether sign-in is required |
| `GET /api/v1/users` | every `User` to an admin, each naming who added them, none while there are none, 401 or 403 to anyone else |
| `GET /api/v1/notes` | the caller's own notes, which they read under every plan: a `NoteListing`; 401 unless signed in (C168) |
| `POST /api/v1/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, 400 for a name that isn't kebab-case, 401 unless signed in |
| `PATCH /api/v1/notes` `NoteEdits` | `NotesEdited`, a batch of the caller's own: 200, 409 if any is stale, 422 if it would add a problem, 400 for a note named twice, 401 unless signed in (C176) |
| `GET /api/v1/notes/{name}` | the caller's own `StoredNote`, or 404; 401 unless signed in |
| `GET /api/v1/notes/{name}/history?older=&limit=` | a `HistoryPage` of the note's edits, newest first; 401 unless signed in |
| `GET /api/v1/user-history?older=&limit=` | a `HistoryPage` of the acts on users, newest first, to an admin, 401 or 403 to anyone else; it isn't under `/users`, where a user named `history` would lose a route |
| `POST /api/v1/users` `NewUser` | `UserAdded`: 201, 409 if the name is taken, 401 or 403 unless an admin asks, or the first user is added from the service's own host |
| `DELETE /api/v1/users/{name}` | `UserRemoved`: 200 with how many tokens were revoked, 404 if no user has the name, 409 if they are the last admin, 401 or 403 unless an admin asks |
| `PUT /api/v1/users/{name}/password` `PasswordChange` | `PasswordChanged`: 200, the caller's own with its `current`, or another's by an admin, which revokes their tokens; 403 if `current` doesn't match, 404 if no user has the name, 429 if too many failed lately |
| `GET /api/v1/preferences` | the caller's own `Preferences`: every one they set, their own and each override for a project or a plan, and in `everyone` every one an admin set for everyone working a project or a plan, with who set it; 401 unless signed in |
| `PUT /api/v1/preferences` `SetPreference` | the caller's `Preferences` once one is set, or cleared with no `value`; with `everyone`, one for everyone working the project or plan, which only an admin sets (403 to anyone else) and never for everything (400); 400 for a key reef doesn't know or a value it doesn't take, 404 if the project isn't registered or the plan isn't listed, 401 unless signed in. Nobody names another user, so nobody sets another's |
| `GET /api/v1/client` | the `Build` of the `reef` the service hands its users, to anyone, or 404 if it hands them none |
| `GET /api/v1/client/reef` | that `reef`'s bytes, to anyone, as `application/octet-stream` with `content-disposition: attachment; filename="reef"`, or 404 |
| `GET /sign-in?next=` | the browser's sign-in page, plain HTML that runs no script |
| `POST /sign-in` (a form) | the sign-in cookie set and 303 to `next`, a path of this origin, or the form again with a 401, or a 429 if too many failed lately |
| `POST /sign-out` | the cookie's token revoked, the cookie cleared, and 303 to `/sign-in` |

- **A refusal is an answer**, its outcome the body whatever the status, such as
  ``{"refused":[{"source":"reef/central/C11","line":null,"message":"needs `X`, which is not a node"}]}``.
- **An error is an `ApiError`**, `{"code":…,"message":…}`: `not-registered`, `not-listed` and
  `not-found` are 404, `bad-name` and `bad-request` 400, `unauthorized` 401, `forbidden` 403,
  `too-many-tries` 429, with `retry_after` in seconds, `internal` 500, and `fetch-failed` 502, a
  remote git couldn't fetch. A `repo` a client sends
  must be an absolute directory on the service's host. A `dir` must be absolute, and is matched
  against local projects only if the service's host has it, so a checkout on another host finds
  its project by its `remote`s alone.
- **A history is read a page at a time.** A `HistoryPage` holds at most 200 edits, newest first,
  and `older`, a cursor, when older ones are kept. `?older=` hands the cursor back for the next
  page, which starts past the last's last edit, and `?limit=` asks for fewer a page. A cursor no
  page named is `bad-request`.
- **A whole plan or a page is a big body.** `PUT …/revision`, `POST …/pages` and each
  `POST …/notes` or `PATCH …/notes` take up to 48 MiB, past axum's default of 2 MiB, which the example book's pages alone exceed.
- **An attachment is its bytes** (C133). Its `PUT` sends the file itself, at most 8 MiB, and its
  `GET` answers them with `Cache-Control: no-cache`, `X-Content-Type-Options: nosniff` and a
  policy that runs nothing. A payload names each attachment it draws under
  `…/plans/{plan}/attachments/`, so a sidebar's image or player loads it from there.
- **The change stream** sends each change as an event named by its kind (`project-added`,
  `project-removed`, `project-fetched`, `plan-added`, `plan-removed`, `plan-branched`, `plan-docs-named`, `nodes-put`, `pages-put`, `plan-written`,
  `queue-changed`, `work-recorded`, `attachments-changed`, `notes-changed`, `own-notes-changed`, `promotions-changed`, `registers-changed`, `test-run-changed`), its data the change as JSON. A plan's `promotions-changed` says its merge listed items, or one was promoted or left, and a project's register entry kept is a `registers-changed` to each of its plans (C174). A project's note's edit is a
  `notes-changed` to each of its plans. A user's own note's edit is an `own-notes-changed`
  naming them, which `Change::user` returns, and the route sends it only to a stream opened as
  that user, whatever project or plan it follows, since the stream is otherwise shared and
  would name it to everyone (C173). It is live only: a client reads
  what it needs, then follows. One that falls behind by more than 256 changes is sent `missed`,
  with how many, and should read again. `plan` narrows it within a `project`, and a project's
  own changes reach it only if they concern that plan: a `project-fetched` names the branch that
  moved and the plans that follow it, and reaches only those, and a `queue-changed` names the
  plan whose queue it edited. One from an older service names no
  plans, and reaches every plan, as a `project-removed` does. A `plan-removed` is the plan's own
  change, so it reaches that plan's followers and the project's.
- **One layer signs callers in.** `api::serve` wraps the router in `auth::guard`, as reef-app
  wraps its whole router. It reads a token from `Authorization: Bearer`, else the `reef_sign_in`
  cookie, and hands each route its `Caller`. Everything but signing in, saying who is calling,
  the users' routes, the client's and the app's static files needs a user, on loopback too: a
  page a browser opens is sent to `/sign-in?next=…`, and anything else is answered 401 with
  `WWW-Authenticate: Bearer`. A change stream opened with a token ends once the token signs
  nobody in: revoked, expired, or its user removed or given a new password by an admin.
- **Every answer names the client it hands out.** While the service has a `reef` to hand its
  users (`served::Served`), every answer the router gives carries `reef-client: <commit>
  <committed>`, the build's commit and that commit's time in seconds since the epoch, so a
  client sees a newer build on whatever it calls next. The service finds it once, as it opens:
  `[client] reef`, else `bin/reef` two directories up from its own binary, which is a reefadm
  release's. It asks the binary `version --json` with a 10 s timeout, and serves it only if it
  is stamped. Its two routes answer without a token, so a machine fetches `reef` before it can
  sign in.
- **Every write names its author,** from its `Caller`: the user the token or cookie signs in, and
  Claude, for them, if the request sends `reef-writer: claude`, as reef's MCP server does. A
  body's own word on who wrote it is never taken, but a comment's `by: claude`, which older
  clients send, still marks it Claude's. A write sent with no token names nobody.
- **A write from a page of another origin is refused,** 403, with sign-in on or off, as Go's
  `CrossOriginProtection` judges it (`origin::judge`): a `Sec-Fetch-Site` other than
  `same-origin` or `none`, or without one, an `Origin` that isn't the scheme, host and port the
  request was sent to. A request with neither, as the CLI, the MCP server and the hooks send,
  goes on, and so does every read.
- **The first user comes from the service's own host**, over loopback, and is an admin; after
  that only an admin adds users, whether sign-in is required or not, so users can be added before
  it is turned on.
- **HTTPS on localhost, and beside it for other hosts.** `Listeners::bind` makes or reads back
  reef's own certificate (`tls::own`), listens over HTTPS on a loopback address alone
  (`tls::bind_local`), and adds a listener on any address where `[api.tls]` names one
  (`tls::bind`), refused off loopback unless sign-in is required. A plain-HTTP request on
  either is answered with a redirect to `https://`. `api::serve_router` serves one router on
  both, and each request knows its `Peer`: where it came from, and whether over TLS. Only a
  proxy on this host that speaks nothing else, as `dx serve`'s, is served plain
  (`Listeners::beside_plain`).

`reef-serve` serves it alone, until reef-app mounts it. It listens before it opens shoal, so a
taken port, an address that isn't local or a certificate that can't be read stops it first. It
says where reef's own CA is, to trust, and
on SIGINT or SIGTERM it ends the change stream, waits for open requests and closes the service.

```sh
cargo +nightly run --release -p reef-service --features embedded --bin reef-serve   # in-process
cargo +stable run -p reef-service --bin reef-serve -- --conf reef.toml               # external node
```

`examples/payload_bench.rs` times the example book's 202-node payload, built in process and fetched
over loopback.
