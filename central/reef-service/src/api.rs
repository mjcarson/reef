//! reef's JSON API: a plain axum router over a service
//!
//! The CLI, the MCP server and the hooks call these routes, and reef-app mounts the same router
//! beside its server functions, so one port serves both and no client depends on the app's wire
//! format. Every route is a thin call to one [`Service`] operation, its body and its answer
//! `reef-api`'s types, and its path one of [`reef_api::paths`]:
//!
//! | Route | Service | Answer |
//! |---|---|---|
//! | `GET /api/v1/projects` | `projects` | every [`Project`] |
//! | `POST /api/v1/projects` | `add_project`, `add_remote_project` | [`AddedProject`]: 201, or 409 if taken, or 502 if its remote can't be fetched |
//! | `DELETE /api/v1/projects/{project}` | `remove_project` | [`ProjectRemoved`]: 200, 404 if no project has the name, and 401 or 403 unless an admin asks |
//! | `GET /api/v1/find-project?dir=&remote=` | `find_project` | the [`Project`], or 404 |
//! | `POST …/projects/{project}/fetch` | `fetch` | [`Fetched`]: 200, 422 if it is a local project, or 502 if its remote can't be fetched |
//! | `POST …/projects/{project}/push` | `pushed` | [`Fetched`]: 200 for a delivery its push secret signed, from a forge that sends no token, 401 for any other, whatever the project, or 502 if its remote can't be fetched |
//! | `PUT …/projects/{project}/push-secret` | `make_push_secret` | [`PushSecret`]: 200, 422 if it is a local project, 404 if no project has the name, 401 or 403 unless the user who registered it or an admin asks |
//! | `DELETE …/projects/{project}/push-secret` | `remove_push_secret` | [`PushSecret`]: as `PUT` answers |
//! | `PUT …/projects/{project}/token` | `set_token` | [`TokenSet`]: 200 once a [`NewToken`] reaches the repo and is kept, 422 if it is a local project, 404 if no project has the name, 401 or 403 unless the user who registered it or an admin asks, 400 for a remote a token isn't sent to, or 502 if the remote refuses it |
//! | `DELETE …/projects/{project}/token` | `remove_token` | [`TokenSet`]: as `PUT` answers |
//! | `GET …/projects/{project}/plans` | `plans` | every [`PlanInfo`] |
//! | `POST …/projects/{project}/plans` | `add_plan` | [`AddedPlan`]: 201, or 200 if listed |
//! | `GET …/projects/{project}/plan-summaries` | `plan_summaries` | every [`PlanSummary`], in its listing's order |
//! | `GET …/projects/{project}/queue` | `queue` | its [`QueueListing`] |
//! | `POST …/projects/{project}/queue` | `edit_queue` | [`Queued`]: 200, 409 if not queued, 422 if not in its plan |
//! | `GET …/projects/{project}/queue/history?older=&limit=` | `queue_history` | a page of its queue's edits, newest first: a [`HistoryPage`] |
//! | `GET …/projects/{project}/next` | `project_next` | its plans' ready work, the queue's first: [`Next`] |
//! | `GET …/projects/{project}/work` | `work` | every [`WorkRecord`] of its nodes, by node |
//! | `GET …/projects/{project}/notes` | `wide_notes` | its own notes, which every plan of it reads: a [`NoteListing`] (C168) |
//! | `POST …/projects/{project}/notes` | `edit_wide_note` | [`NoteEdited`]: 200, 409 if stale, 422 if refused, as a removal is that any plan links, 400 for a name that isn't kebab-case |
//! | `PATCH …/projects/{project}/notes` | `edit_wide_notes` | a [`NoteEdits`] batch judged as one change: [`NotesEdited`], 200, 409 if any is stale, 422 if refused, 400 for a note named twice (C176) |
//! | `GET …/projects/{project}/notes/{name}` | `wide_note` | the [`StoredNote`], or 404 |
//! | `GET …/projects/{project}/notes/{name}/history?older=&limit=` | `wide_note_history` | a page of the note's edits, newest first: a [`HistoryPage`] |
//! | `GET …/projects/{project}/search?q=&scope=&kind=&type=&status=&limit=` | `search` | every plan's knowledge, the project's and the caller's own notes, ranked by BM25: [`SearchHits`], 400 for a search that can't be run as asked (C171) |
//! | `GET …/projects/{project}/grep?pattern=&ignore_case=&fixed_strings=&word_regexp=&context=&scope=&kind=&type=&status=&limit=` | `project_grep` | every line of every plan's knowledge, the project's and the caller's own notes, that a pattern matches, as ripgrep matches: [`GrepMatches`], 400 for a pattern regex can't read or a grep that can't be run as asked (C172) |
//! | `GET …/projects/{project}/pages` | `project_pages` | its own pages, which every plan of it reads under its own: a [`PageListing`] (C169) |
//! | `POST …/projects/{project}/pages` | `edit_project_page` | [`PageEdited`]: 200, 409 if stale, 422 if refused, by the project or any plan of it |
//! | `GET …/projects/{project}/pages/{*path}` | `project_page` | the [`StoredPage`], or 404 |
//! | `GET …/projects/{project}/page-history/{*path}?older=&limit=` | `project_page_history` | a page of the page's edits, newest first: a [`HistoryPage`] |
//! | `GET …/plans/{plan}` | `plans` | its [`PlanInfo`], or 404 |
//! | `DELETE …/plans/{plan}` | `remove_plan` | [`PlanRemoved`]: 200, 404 if its project lists no plan of the name, 409 if a loop over every plan holds one of its nodes, and 401 or 403 unless an admin asks |
//! | `GET …/plans/{plan}/nodes` | `list` | its [`Listing`] |
//! | `POST …/plans/{plan}/nodes` | `put` | [`Checked`]: 200, 409 if stale, 422 if refused |
//! | `GET …/plans/{plan}/nodes/{id}` | `get` | the [`StoredNode`], or 404 |
//! | `PUT …/plans/{plan}/revision` | `write_plan` | [`Rewrite`]: 200, or 422 if refused |
//! | `GET …/plans/{plan}/payload` | `payload` | the viewer's [`Payload`] |
//! | `GET …/plans/{plan}/check` | `check` | its problems |
//! | `GET …/plans/{plan}/next` | `next` | its ready work, its queue's first, and what the rest waits on: [`Next`] |
//! | `GET …/plans/{plan}/docs/{*path}` | `doc_page` | a doc rendered as its page, or 404 |
//! | `GET …/plans/{plan}/book` | `book` | its docs as a [`Book`] of chapters, each with its served page, or 404 |
//! | `PUT …/plans/{plan}/book` | `set_plan_docs` | [`DocsNamed`]: 200, 422 if the docs aren't there or would add a problem, or 404 if the plan isn't listed |
//! | `GET …/plans/{plan}/pages` | `pages` | its own pages: [`PageListing`] |
//! | `POST …/plans/{plan}/pages` | `edit_page` | [`PageEdited`]: 200, 409 if stale, 422 if refused |
//! | `GET …/plans/{plan}/pages/{*path}` | `page` | the [`StoredPage`], or 404 |
//! | `GET …/plans/{plan}/notes` | `notes` | the notes it reads, its own, its project's and the caller's, the nearest of each name: a [`NoteListing`] |
//! | `POST …/plans/{plan}/notes` | `edit_note` | [`NoteEdited`]: 200, 409 if stale, 422 if refused, 400 for a name that isn't kebab-case |
//! | `PATCH …/plans/{plan}/notes` | `edit_notes` | a [`NoteEdits`] batch judged against the whole plan as one change: [`NotesEdited`], 200, 409 if any is stale, 422 if refused, 400 for a note named twice (C176) |
//! | `GET …/plans/{plan}/notes/{name}` | `note` | the nearest [`StoredNote`] of the name it reads, or 404 |
//! | `GET …/plans/{plan}/notes/{name}/history?older=&limit=` | `note_history` | a page of the note's edits, newest first: a [`HistoryPage`] |
//! | `GET …/plans/{plan}/promotions?all=` | `promotions` | what its merge left to promote or leave, the open items unless `all`: a [`PromotionListing`] (C174) |
//! | `POST …/plans/{plan}/promotions` | `promote` | [`Promoted`]: 200 if promoted or left, 404 if the plan has no such item or it can't be left, 422 if the project's copy would add a problem |
//! | `GET …/projects/{project}/registers` | `registers` | the features and issues its plans promoted: a [`RegisterListing`] (C174) |
//! | `GET …/plans/{plan}/search?q=&scope=&kind=&type=&status=&limit=` | `search` | the plan's knowledge, its project's and the caller's own notes, the nearest of each name, ranked by BM25: [`SearchHits`], 400 for a search that can't be run as asked (C171) |
//! | `GET …/plans/{plan}/grep?pattern=&ignore_case=&fixed_strings=&word_regexp=&context=&scope=&kind=&type=&status=&limit=` | `grep` | every line of the plan's knowledge, its project's and the caller's own notes, the nearest of each name, that a pattern matches, with its context: [`GrepMatches`], 400 for a pattern regex can't read or a grep that can't be run as asked (C172) |
//! | `GET …/plans/{plan}/attachments` | `plan_attachments` | every [`Attachment`](reef_api::Attachment) of its nodes: an [`AttachmentListing`] |
//! | `GET …/plans/{plan}/attachments/{id}` | `attachments` | the node's [`AttachmentListing`] |
//! | `GET …/plans/{plan}/attachments/{id}/{name}` | `attachment` | its bytes as their kind, 304 if its `ETag` matches, or 404 |
//! | `PUT …/plans/{plan}/attachments/{id}/{name}` | `put_attachment` | [`Attached`]: 201, 200 if it replaced one, 400 for a bad name, 404 if the plan has no such node, 413 past the cap, 415 if its bytes aren't the kind its name says |
//! | `DELETE …/plans/{plan}/attachments/{id}/{name}` | `remove_attachment` | [`Detached`]: 200, 404 if there is none, 422 if its node names it |
//! | `GET …/plans/{plan}/page-history/{*path}?older=&limit=` | `page_history` | a page of the page's edits, newest first: a [`HistoryPage`] |
//! | `GET …/plans/{plan}/activity?older=&limit=` | `plan_activity` | a page of the plan's writes, newest first, each with what it changed of each node and page: an [`ActivityPage`] |
//! | `GET …/plans/{plan}/activity/counts?by=&tz=&from=&to=` | `plan_activity_counts` | the plan's node changes by day or by hour over a window of days in a time zone: [`ActivityCounts`], or 400 for a zone, a day or a window that can't be counted |
//! | `GET …/plans/{plan}/activity/nodes?user=&tz=&from=&to=` | `plan_activity_nodes` | the plan's nodes a user added, and those they took to done that are done now, within a span of days in a time zone: [`Worked`], or 400 for a zone, a day or a span that can't be read (C183) |
//! | `GET …/plans/{plan}/work/{id}` | `work_of` | the node's [`WorkRecord`], or 404 |
//! | `POST …/plans/{plan}/work/{id}` | `start_work` | [`Started`]: 200, 409 if stale, 422 if not in its plan |
//! | `POST …/plans/{plan}/work/{id}/captures` | `add_capture` | [`Captured`]: 200 if kept or unchanged, its trailers' threads resolved, 409 if started again since, 422 if not started |
//! | `GET …/plans/{plan}/work/{id}/revisions` | `revisions` | every [`Revision`] of the node, oldest first |
//! | `GET …/plans/{plan}/work/{id}/revisions/{revision}` | `node_revision` | the [`Revision`], or 404 |
//! | `GET …/plans/{plan}/work/{id}/revisions/{revision}/files/{*path}` | `revision_file` | the [`FileDiff`] the revision lists, or 404 |
//! | `GET …/plans/{plan}/comments?pending=true` | `threads` | every [`Thread`] of the plan, by number, those pending in a review only if asked for |
//! | `GET …/plans/{plan}/nodes/{id}/comments?pending=true` | `node_threads` | every [`Thread`] on the node, by number, those pending in a review only if asked for |
//! | `POST …/plans/{plan}/nodes/{id}/comments` | `start_thread` | [`Commented`]: 200, 422 if not in its plan or on no line of its revisions |
//! | `GET …/plans/{plan}/nodes/{id}/review` | `node_review` | the node's open [`Review`], or `null` |
//! | `PUT …/plans/{plan}/nodes/{id}/review` | `mark_review` | [`Reviewed`]: 200, 409 if stale, 422 if the node has no open review |
//! | `GET …/plans/{plan}/nodes/{id}/history?older=&limit=` | `node_history` | a page of the node's edits, newest first, a node removed included: a [`HistoryPage`] |
//! | `GET …/plans/{plan}/comments/{thread}?pending=true` | `thread` | the [`Thread`], or 404, as a pending one is unless asked for |
//! | `POST …/plans/{plan}/comments/{thread}/replies` | `reply` | [`Commented`]: 200, or 422 if no thread starts there |
//! | `PUT …/plans/{plan}/comments/{thread}/state` | `mark_thread` | [`Marked`]: 200, 409 if stale, 422 if no thread starts there or it is pending in a review |
//! | `POST …/plans/{plan}/comments/{thread}/resolution` | `resolve_thread` | [`Resolved`]: 200, 409 if stale, 422 if no thread starts there, it is pending in a review, or the revision isn't stored |
//! | `GET /api/v1/loops` | `loops` | every [`Loop`], by pane |
//! | `POST /api/v1/loops` | `edit_loop` | [`LoopEdited`]: 200 if written or joined, 409 if the pane's loop is busy or another loop or pane holds the node, 422 if the pane has no loop, the node isn't the loop's, its plan's or any loop's member, or the group is wider than the loop |
//! | `GET /api/v1/projects/{project}/loops` | `project_loops` | every [`Loop`] feeding the project, by pane |
//! | `GET /api/v1/projects/{project}/loops/history?older=&limit=` | `loop_history` | a page of the acts on its loops and sessions, newest first: a [`HistoryPage`] |
//! | `POST /api/v1/test-runs` | `open_test_run` | the [`TestRun`] opened, 400 for an id a path can't hold or a node with no plan or not in it, 404 if the project or plan isn't there |
//! | `GET /api/v1/test-runs/{run}` | `test_run` | the [`TestRun`], each failure with its output, or 404 |
//! | `POST /api/v1/test-runs/{run}` | `report_test_run` | the [`TestRun`] as reported, or 404 if this service doesn't hold it, so its client opens it again |
//! | `GET /api/v1/projects/{project}/test-runs` | `project_test_runs` | every [`TestRun`] it keeps, newest first, each failure's output left out |
//! | `POST /api/v1/projects/{project}/code/lacks` | `code_lacks` | [`CodeLacking`]: which of a [`CodeLacks`]'s blobs the project keeps no items for, and whether it keeps the commit; 400 for an id that is no git object's, 404 if the project isn't registered (C186) |
//! | `POST /api/v1/projects/{project}/code/blobs` | `add_code_blobs` | [`CodeBlobsAdded`] once an [`AddCodeBlobs`]'s blobs are kept; 400 for an id that is no git object's or a text past what a blob keeps |
//! | `POST /api/v1/projects/{project}/code/commits` | `add_code_commit` | [`CodeCommitAdded`] once an [`AddCodeCommit`] is kept and made its branch's newest; 400 while it names a blob not kept |
//! | `GET /api/v1/projects/{project}/code/commits/{commit}` | `code_commit` | the [`StoredCommit`], or `null` if it isn't ingested |
//! | `GET /api/v1/projects/{project}/code/commits/{commit}/items?path=` | `code_items` | [`CodeFileItems`]: one file's items; 404 if the commit or the file isn't kept |
//! | `GET /api/v1/projects/{project}/code/commits/{commit}/source?path=&name=` | `code_source` | [`CodeSource`]: an item's source, or its whole file's; 404 if the commit, the file or the item isn't kept, 400 for a name that finds several |
//! | `GET /api/v1/projects/{project}/plans/{plan}/code` | `plan_code` | the [`CodeHead`] of the branch the plan follows, or `null` if nothing is ingested on it |
//! | `POST /api/v1/projects/{project}/code/edges/lacks` | `code_edges_lacks` | [`EdgesLacking`]: which of an [`EdgesLacks`]'s edge sets the project doesn't keep, and whether it keeps the commit's edges; 400 for an id that is no commit's or set's, 404 if the project isn't registered (C192) |
//! | `POST /api/v1/projects/{project}/code/edges` | `add_edge_sets` | [`EdgeSetsAdded`] once an [`AddEdgeSets`]'s sets are kept; 400 for an id that is no set's |
//! | `PUT /api/v1/projects/{project}/code/commits/{commit}/edges` | `put_commit_edges` | [`CommitEdgesAdded`] once a [`CommitEdges`] is kept, its tests' reach kept after it answers (C195); 400 while the commit isn't kept, it names a file the commit lacks, or a set not kept |
//! | `GET /api/v1/projects/{project}/code/commits/{commit}/edges?path=&name=` | `item_edges` | [`ItemEdges`]: an item's edges both ways, or its file's module's; 404 if the commit, the file, the item or the commit's edges aren't kept, 400 for a name that finds several |
//! | `PUT /api/v1/projects/{project}/code/commits/{commit}/coverage` | `put_commit_coverage` | [`CoverageKept`] once a [`CoverageMap`] is kept, the map its branch kept before let go of (C196); 400 for an id that is no git object's or a test naming an item past the map's |
//! | `GET /api/v1/projects/{project}/code/commits/{commit}/coverage` | `commit_coverage` | the [`KeptCoverage`], or `null` if none is kept whole |
//! | `POST /api/v1/projects/{project}/code/commits/{commit}/reaching` | `commit_reaching` | [`TestsReaching`]: the tests that reach any of a [`ReachingQuery`]'s items by reach, and every test fn of the commit, or `null` if it isn't ingested (C197) |
//! | `POST /api/v1/projects/{project}/code/maps` | `code_maps` | [`CodeMaps`]: the reach and the coverage map that stand for a [`MapsQuery`]'s commit, its own else its branches' newest (C197) |
//! | `POST /api/v1/projects/{project}/plans/{plan}/ties` | `put_plan_ties` | [`TiesStamped`] once a [`TiesPut`]'s sections of one of the plan's pages or repo docs are kept, those unchanged keeping their stamps; 404 for a page the plan doesn't keep, 400 for a commit id, a path or anchors no checkout sends (C187) |
//! | `GET /api/v1/projects/{project}/plans/{plan}/ties?path=` | `plan_ties` | every [`StoredTies`] of the plan's pages and repo docs, or of one |
//! | `POST /api/v1/projects/{project}/ties` | `put_project_ties` | [`TiesStamped`] once a [`TiesPut`]'s sections of one of the project's own pages are kept; 404 for a page it doesn't keep, 400 for a repo doc |
//! | `GET /api/v1/projects/{project}/ties?path=` | `project_ties` | every [`StoredTies`] of the project's own pages, or of one |
//! | `GET /api/v1/changes?project=&plan=` | `changes` | server-sent [`Change`]s |
//! | `POST /api/v1/tokens` | `sign_in` | [`IssuedToken`]: 201, 401 if no user has that name and password, or 429 if too many failed lately |
//! | `GET /api/v1/tokens?user=` | `tokens` | every [`TokenInfo`] of the caller's, or of the user an admin names; 401 or 403 otherwise |
//! | `DELETE /api/v1/tokens/current` | `sign_out` | [`SignedOut`]: 200, or 401 if no token was sent |
//! | `DELETE /api/v1/tokens/{id}` | `revoke_token` | [`SignedOut`]: 200, or 404 unless it is the caller's, or an admin's to revoke |
//! | `GET /api/v1/me` | `signed_in` | [`Me`]: the user the caller's token signs in, and whether sign-in is required |
//! | `GET /api/v1/users` | `users` | every [`User`] to an admin, or none while there are none; 401 or 403 otherwise |
//! | `GET /api/v1/user-history?older=&limit=` | `user_history` | a page of the acts on users, newest first, to an admin: a [`HistoryPage`]; 401 or 403 otherwise |
//! | `POST /api/v1/users` | `add_user` | [`UserAdded`]: 201, 409 if the name is taken, 401 or 403 unless an admin, or the first from this host, asks |
//! | `DELETE /api/v1/users/{name}` | `remove_user` | [`UserRemoved`]: 200, 404 if no user has the name, 409 if they are the last admin, 401 or 403 unless an admin asks |
//! | `PUT /api/v1/users/{name}/password` | `change_password` | [`PasswordChanged`]: 200, 403 if the current password doesn't match or another's is set by no admin, 404 if no user has the name, 429 if too many failed lately |
//! | `GET /api/v1/preferences` | `preferences` | the caller's own [`Preferences`], with every one set for everyone working a project or a plan; 401 unless signed in |
//! | `PUT /api/v1/preferences` | `set_preference` | the caller's [`Preferences`] once a [`SetPreference`] sets or clears one, or with `everyone` one for everyone working a project or a plan; 400 for a key reef doesn't know, a value it doesn't take or one for everyone set for everything, 404 if the project or plan isn't there, 403 for one for everyone unless an admin, 401 unless signed in |
//! | `GET /api/v1/notes` | `wide_notes` | the caller's own notes, which they read under every plan: a [`NoteListing`]; 401 unless signed in (C168) |
//! | `POST /api/v1/notes` | `edit_wide_note` | [`NoteEdited`]: 200, 409 if stale, 422 if refused, 400 for a name that isn't kebab-case, 401 unless signed in |
//! | `PATCH /api/v1/notes` | `edit_wide_notes` | a [`NoteEdits`] batch of the caller's own: [`NotesEdited`], 200, 409 if any is stale, 422 if refused, 400 for a note named twice, 401 unless signed in (C176) |
//! | `GET /api/v1/notes/{name}` | `wide_note` | the caller's own [`StoredNote`], or 404; 401 unless signed in |
//! | `GET /api/v1/notes/{name}/history?older=&limit=` | `wide_note_history` | a page of the note's edits, newest first: a [`HistoryPage`]; 401 unless signed in |
//! | `GET /api/v1/client` | `served_client` | the [`Build`] of the `reef` it hands its users, or 404 if it hands them none |
//! | `GET /api/v1/client/reef` | `served_client` | that `reef`'s bytes, as `application/octet-stream`, or 404 |
//!
//! - **Every write names its author.** Each write route takes its [`Caller`] and hands the service
//!   [`Caller::author`]: the user the token signs in, Claude's for them if the `reef-writer`
//!   header says so, and never a name a body gives.
//! - **A refusal is an answer.** A stale or refused write comes back as its outcome, with a
//!   status that says which, so a client reads one type whatever the status.
//! - **An error names its kind.** A project that isn't registered, a plan that isn't listed, a
//!   name that breaks the rule, a body that can't be read: each is an [`ApiError`] with a code
//!   and check's or the service's own message.
//! - **A doc is a page.** The payload's doc links lead under a plan's `docs/`, where each doc is
//!   served as the HTML page mdbook would write for it, so the viewer's *Read here* works as it
//!   does in a book. A page opened on its own runs no script a doc holds. A plan's own pages,
//!   read and edited as markdown under its `pages/`, are served there too, over its repo's.
//! - **A whole plan, a page or a capture is a big body.** Those three routes take up to
//!   [`WRITE_BODY_MAX`] bytes, since a plan's pages, or a node's diff, run past axum's default
//!   of 2 MiB.
//! - **An attachment is its bytes** (C133). Its put's body is the file itself, at most
//!   [`ATTACHMENT_MAX`] bytes, and its get answers them as their kind, with its SHA-256 as its
//!   `ETag`, to be checked again each time it is shown, and a policy that runs nothing.
//! - **The change stream is server-sent events,** one a change, its event named by its kind and
//!   its data the change as JSON. It is live only, and narrowed by `project` and `plan`.
//! - **Every caller signs in.** [`serve`] wraps the router in [`auth::guard`](crate::auth::guard),
//!   which hands each route its [`Caller`] and answers 401 to a caller whose token signs nobody
//!   in, on loopback too. A 401 says `WWW-Authenticate: Bearer`, and a 429 `Retry-After`. A
//!   change stream ends once its token signs nobody in.
//! - **HTTPS on localhost, and beside it for other hosts.** [`Listeners::bind`] makes or reads
//!   back reef's own certificate ([`certs`](crate::certs)) and listens over HTTPS on a loopback
//!   address alone, which this host's CLI, hooks and first admin call. Other hosts reach the API
//!   on the listener `[api.tls]` adds ([`tls::bind`](crate::tls::bind)), and [`serve_router`]
//!   serves one router on both. A plain-HTTP request on either is redirected to https, and only
//!   a proxy on this host that speaks nothing else, as `dx serve`'s, is served plain
//!   ([`Local::Plain`]).
//! - **A forge's push signs itself** (C78). A project's push webhook is the one write route that
//!   takes no token: the guard lets it through, and the service judges each delivery by the
//!   project's push secret ([`push`](crate::push)). The fetch it asks for runs as a task of its
//!   own, so a forge that hangs up first doesn't cut it off.
//! - **Writes from another origin are refused.** The guard judges every write a browser sends
//!   by where it came from ([`origin`](crate::origin)), so a page of another origin can't write
//!   through a visitor's browser, signed in or not.
//! - **Every answer names the client.** While the service hands its users a `reef`
//!   ([`served`](crate::served)), every answer the router gives carries
//!   [`paths::CLIENT_HEADER`], its commit and that commit's time, so a client sees a newer build
//!   on whatever it calls next. Its two routes answer anyone, signed in or not.

use axum::body::Bytes;
use axum::extract::{
    DefaultBodyLimit, FromRequest, FromRequestParts, Path as Segment, Query, Request, State,
};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use reef_api::code::{CodeItemsQuery, CodeSourceQuery};
use reef_api::code::{
    CodeMaps, CoverageKept, CoverageMap, KeptCoverage, MapsQuery, ReachingQuery, TestsReaching,
};
use reef_api::{ATTACHMENT_MAX, Attached, AttachmentListing, Detached};
use reef_api::{
    ActivityCounts, ActivityPage, Build, CountsQuery, DocsNamed, HistoryPage, HistoryQuery,
    MoveNodes, Moved, NewToken, OpenRun, PasswordChange, PasswordChanged, PlanDocs, PlanRemoved,
    PlanSummary, Preferences, ProjectRemoved, PushSecret, RunReport, SetPreference, TestRun,
    TokenInfo, TokenSet, UserRemoved, Worked, WorkedQuery,
};
use reef_api::{
    AddCapture, AddedPlan, AddedProject, ApiError, Attach, Branched, Captured, Change, Checked,
    Commented, Decision, DecisionsRecorded, EditLoop, ErrorCode, Fetched, FileDiff, IssuedToken,
    Listing, Loop, LoopEdited, MarkReview, MarkThread, Marked, Me, NewPlan, NewProject, NewReply,
    NewThread, NewUser, Ordered, PageEdit, PageEdited, PageListing, PlanBranch, PlanInfo,
    PlanWrite, Project, Puts, QueueEdit, QueueListing, Queued, RecordDecisions, Report,
    ResolveThread, Resolved, Review, Reviewed, Revision, Rewrite, Session, SessionAct,
    SessionActed, SignIn, SignedOut, StartWork, Started, StoredNode, StoredPage, Thread, TokenKind,
    Transcript, User, UserAdded, WRITE_BODY_MAX, WorkRecord, paths,
};
use reef_api::{
    AddCodeBlobs, AddCodeCommit, AddEdgeSets, CodeBlobsAdded, CodeCommitAdded, CodeFileItems,
    CodeHead, CodeLacking, CodeLacks, CodeSource, CommitEdges, CommitEdgesAdded, EdgeSetsAdded,
    EdgesLacking, EdgesLacks, ItemEdges, ItemEdgesQuery, StoredCommit,
};
use reef_api::{GrepMatches, GrepQuery};
use reef_api::{
    NoteEdit, NoteEdited, NoteEdits, NoteListing, NotesEdited, SearchHits, SearchQuery, StoredNote,
};
use reef_api::{PagesOf, StoredTies, TiesPut, TiesQuery, TiesStamped};
use reef_api::{Promote, Promoted, PromotionListing, RegisterListing};
use reef_model::{
    AttachmentError, Book, Diagnostic, NameError, Next, NodeName, NoteNameError, Payload, PlanName,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::convert::Infallible;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::{Stream, StreamExt};
use tracing::{Instrument, instrument};

use crate::auth::{self, Caller, Peer};
use crate::backend::Backend;
use crate::certs::Own;
use crate::conf::Conf;
use crate::push;
use crate::remote::{BadRemote, FetchFailed};
use crate::service::{
    BadSearch, NoSession, NoTestRun, NoUser, NotAllowed, NotSignedIn, Service, TooManyTries,
    Unsigned, WideOf,
};
use crate::store::{
    BadCounts, BadCursor, NoAttachment, NoCode, NoNode, NoPage, NotListed, NotRegistered,
    PROJECT_PAGES_REVISION, Pending, Unkeepable,
};
use crate::tls::{self, TlsListener};
use crate::tree::NotFetched;

/// A handle on a service that a router holds and clones into every request
///
/// The binary and the tests hold an `Arc<Service>`, and reef-app the `&'static Service` that
/// [`Service::shared`] opens once however often `dioxus::serve` reruns its setup.
pub trait Serves: Clone + Send + Sync + 'static {
    /// The backend under the service
    type Backend: Backend + 'static;

    /// The service this handle reaches
    fn service(&self) -> &Service<Self::Backend>;
}

impl<B: Backend + 'static> Serves for Arc<Service<B>> {
    /// The backend under the service
    type Backend = B;

    /// The service this handle shares
    fn service(&self) -> &Service<B> {
        self
    }
}

impl<B: Backend + 'static> Serves for &'static Service<B> {
    /// The backend under the service
    type Backend = B;

    /// The service this handle borrows for the life of the process
    fn service(&self) -> &Service<B> {
        self
    }
}

/// Builds the JSON API's router over a service
///
/// # Arguments
///
/// * `serves` - The service every route calls
///
/// # Examples
///
/// ```
/// use reef_service::{Service, api};
/// use std::sync::Arc;
///
/// let router = api::router(Arc::new(Service::memory()));
/// ```
pub fn router<S: Serves>(serves: S) -> Router {
    // the build of the client the service hands its users, which every answer names
    let named = serves
        .service()
        .served_client()
        .and_then(|served| served.build.header())
        .and_then(|header| HeaderValue::from_str(&header).ok());
    let router = Router::new()
        .route(paths::PROJECTS, get(projects::<S>).post(add_project::<S>))
        .route(paths::PROJECT, axum::routing::delete(remove_project::<S>))
        .route(paths::FIND_PROJECT, get(find_project::<S>))
        .route(paths::PROJECT_FETCH, axum::routing::post(fetch::<S>))
        .route(paths::PROJECT_PUSH, axum::routing::post(pushed::<S>))
        .route(
            paths::PUSH_SECRET,
            axum::routing::put(make_push_secret::<S>).delete(remove_push_secret::<S>),
        )
        .route(
            paths::PROJECT_TOKEN,
            axum::routing::put(set_token::<S>).delete(remove_token::<S>),
        )
        .route(paths::PLANS, get(plans::<S>).post(add_plan::<S>))
        .route(paths::PLAN_SUMMARIES, get(plan_summaries::<S>))
        .route(paths::QUEUE, get(queue::<S>).post(edit_queue::<S>))
        .route(paths::QUEUE_HISTORY, get(queue_history::<S>))
        .route(paths::PROJECT_NEXT, get(project_next::<S>))
        .route(paths::WORK, get(work::<S>))
        .route(paths::PLAN, get(plan::<S>).delete(remove_plan::<S>))
        .route(paths::BRANCHES, get(branches::<S>))
        .route(paths::PLAN_BRANCH, axum::routing::put(set_plan_branch::<S>))
        .route(paths::PLAN_QUEUE, get(plan_queue::<S>))
        .route(paths::PLAN_QUEUE_HISTORY, get(plan_queue_history::<S>))
        .route(paths::PLAN_ACTIVITY, get(plan_activity::<S>))
        .route(paths::PLAN_ACTIVITY_COUNTS, get(plan_activity_counts::<S>))
        .route(paths::PLAN_ACTIVITY_NODES, get(plan_activity_nodes::<S>))
        .route(paths::NODES, get(list::<S>).post(put::<S>))
        .route(paths::NODE, get(node::<S>))
        .route(paths::NODE_MOVE, axum::routing::post(move_nodes::<S>))
        .route(
            paths::REVISION,
            axum::routing::put(write_plan::<S>).layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::PAYLOAD, get(payload::<S>))
        .route(paths::CHECK, get(check::<S>))
        .route(paths::NEXT, get(next::<S>))
        .route(paths::DOC, get(doc::<S>))
        .route(paths::BOOK, get(book::<S>).put(set_plan_docs::<S>))
        .route(
            paths::PAGES,
            get(pages::<S>)
                .post(edit_page::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::PAGE, get(page::<S>))
        .route(paths::PAGE_HISTORY, get(page_history::<S>))
        .route(
            paths::NOTES,
            get(notes::<S>)
                .post(edit_note::<S>)
                .patch(edit_notes::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::NOTE, get(note::<S>))
        .route(paths::NOTE_HISTORY, get(note_history::<S>))
        .route(paths::PROMOTIONS, get(promotions::<S>).post(promote::<S>))
        .route(paths::REGISTERS, get(registers::<S>))
        .route(
            paths::PROJECT_NOTES,
            get(project_notes::<S>)
                .post(edit_project_note::<S>)
                .patch(edit_project_notes::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::PROJECT_NOTE, get(project_note::<S>))
        .route(paths::PROJECT_NOTE_HISTORY, get(project_note_history::<S>))
        .route(
            paths::PROJECT_PAGES,
            get(project_pages::<S>)
                .post(edit_project_page::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::PROJECT_PAGE, get(project_page::<S>))
        .route(paths::PROJECT_PAGE_HISTORY, get(project_page_history::<S>))
        .route(
            paths::MY_NOTES,
            get(my_notes::<S>)
                .post(edit_my_note::<S>)
                .patch(edit_my_notes::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::MY_NOTE, get(my_note::<S>))
        .route(paths::MY_NOTE_HISTORY, get(my_note_history::<S>))
        .route(paths::PLAN_SEARCH, get(search::<S>))
        .route(paths::PROJECT_SEARCH, get(project_search::<S>))
        .route(paths::PLAN_GREP, get(grep::<S>))
        .route(paths::PROJECT_GREP, get(project_grep::<S>))
        .route(paths::PLAN_ATTACHMENTS, get(plan_attachments::<S>))
        .route(paths::NODE_ATTACHMENTS, get(attachments::<S>))
        .route(
            paths::ATTACHMENT,
            get(attachment::<S>)
                .put(put_attachment::<S>)
                .delete(remove_attachment::<S>)
                .layer(DefaultBodyLimit::max(ATTACHMENT_MAX)),
        )
        .route(paths::NODE_WORK, get(work_of::<S>).post(start_work::<S>))
        .route(
            paths::CAPTURES,
            axum::routing::post(add_capture::<S>).layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::REVISIONS, get(revisions::<S>))
        .route(paths::NODE_REVISION, get(node_revision::<S>))
        .route(paths::REVISION_FILE, get(revision_file::<S>))
        .route(paths::PLAN_COMMENTS, get(threads::<S>))
        .route(
            paths::NODE_COMMENTS,
            get(node_threads::<S>).post(start_thread::<S>),
        )
        .route(
            paths::NODE_REVIEW,
            get(node_review::<S>).put(mark_review::<S>),
        )
        .route(paths::NODE_HISTORY, get(node_history::<S>))
        .route(
            paths::NODE_DECISIONS,
            get(node_decisions::<S>)
                .post(record_decisions::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::THREAD, get(thread::<S>))
        .route(paths::REPLIES, axum::routing::post(reply::<S>))
        .route(paths::THREAD_STATE, axum::routing::put(mark_thread::<S>))
        .route(
            paths::THREAD_RESOLUTION,
            axum::routing::post(resolve_thread::<S>),
        )
        .route(paths::LOOPS, get(loops::<S>).post(edit_loop::<S>))
        .route(paths::PROJECT_LOOPS, get(project_loops::<S>))
        .route(paths::LOOP_HISTORY, get(loop_history::<S>))
        .route(
            paths::SESSIONS,
            axum::routing::post(attach_session::<S>).layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(
            paths::SESSION,
            get(session_transcript::<S>)
                .post(report_session::<S>)
                .delete(detach_session::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(
            paths::SESSION_ORDERS,
            get(session_orders::<S>).post(act_on_session::<S>),
        )
        .route(paths::PROJECT_SESSIONS, get(project_sessions::<S>))
        .route(
            paths::TEST_RUNS,
            axum::routing::post(open_test_run::<S>).layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(
            paths::TEST_RUN,
            get(test_run::<S>)
                .post(report_test_run::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::PROJECT_TEST_RUNS, get(project_test_runs::<S>))
        .route(paths::CODE_LACKS, axum::routing::post(code_lacks::<S>))
        .route(
            paths::CODE_BLOBS,
            axum::routing::post(add_code_blobs::<S>).layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(
            paths::CODE_COMMITS,
            axum::routing::post(add_code_commit::<S>).layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::CODE_COMMIT, get(code_commit::<S>))
        .route(paths::CODE_ITEMS, get(code_items::<S>))
        .route(paths::CODE_SOURCE, get(code_source::<S>))
        .route(paths::PLAN_CODE, get(plan_code::<S>))
        .route(
            paths::CODE_EDGES_LACKS,
            axum::routing::post(code_edges_lacks::<S>),
        )
        .route(
            paths::CODE_EDGES,
            axum::routing::post(add_edge_sets::<S>).layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(
            paths::CODE_COMMIT_EDGES,
            get(item_edges::<S>)
                .put(put_commit_edges::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(
            paths::CODE_COMMIT_COVERAGE,
            get(commit_coverage::<S>)
                .put(put_commit_coverage::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(
            paths::CODE_COMMIT_REACHING,
            axum::routing::post(commit_reaching::<S>).layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::CODE_MAPS, axum::routing::post(code_maps::<S>))
        .route(
            paths::PLAN_TIES,
            get(plan_ties::<S>)
                .post(put_plan_ties::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(
            paths::PROJECT_TIES,
            get(project_ties::<S>)
                .post(put_project_ties::<S>)
                .layer(DefaultBodyLimit::max(WRITE_BODY_MAX)),
        )
        .route(paths::CHANGES, get(changes::<S>))
        .route(paths::TOKENS, get(tokens::<S>).post(issue_token::<S>))
        .route(
            paths::CURRENT_TOKEN,
            axum::routing::delete(revoke_current::<S>),
        )
        .route(paths::TOKEN, axum::routing::delete(revoke_token::<S>))
        .route(paths::ME, get(me))
        .route(paths::USERS, get(users::<S>).post(add_user::<S>))
        .route(paths::USER_HISTORY, get(user_history::<S>))
        .route(paths::USER, axum::routing::delete(remove_user::<S>))
        .route(
            paths::USER_PASSWORD,
            axum::routing::put(change_password::<S>),
        )
        .route(
            paths::PREFERENCES,
            get(preferences::<S>).put(set_preference::<S>),
        )
        .route(paths::CLIENT, get(client::<S>))
        .route(paths::CLIENT_BINARY, get(client_binary::<S>))
        .with_state(serves);
    match named {
        Some(value) => router.layer(axum::middleware::map_response(move |response: Response| {
            naming(response, value.clone())
        })),
        None => router,
    }
}

/// Names the client the service hands its users on an answer
///
/// # Arguments
///
/// * `response` - The answer
/// * `value` - The client's build, as [`Build::header`] says it
async fn naming(mut response: Response, value: HeaderValue) -> Response {
    // every answer the router gives, a refusal or an error too
    response
        .headers_mut()
        .insert(header::HeaderName::from_static(paths::CLIENT_HEADER), value);
    response
}

/// This host's listener: HTTPS on a loopback address, or plain HTTP under `dx serve` alone,
/// whose proxy speaks it to the port dx names
pub enum Local {
    /// HTTPS, serving reef's own certificate, a plain-HTTP request redirected to it
    Tls(TlsListener),
    /// Plain HTTP, for a proxy on this host that speaks nothing else
    Plain(TcpListener),
}

/// Where a server listens: HTTPS on loopback, and for other hosts beside it if reef's config
/// says
pub struct Listeners {
    /// This host's, on a loopback address
    pub local: Local,
    /// Other hosts', on the address `[api.tls]` names, if it names one
    pub tls: Option<TlsListener>,
    /// reef's own certificate, which the loopback listener serves, if it was made or read
    pub own: Option<Own>,
}

impl From<TcpListener> for Listeners {
    /// Plain HTTP alone, as under `dx serve`
    ///
    /// # Arguments
    ///
    /// * `plain` - The loopback listener
    fn from(plain: TcpListener) -> Listeners {
        Listeners {
            local: Local::Plain(plain),
            tls: None,
            own: None,
        }
    }
}

impl From<TlsListener> for Listeners {
    /// HTTPS on loopback alone
    ///
    /// # Arguments
    ///
    /// * `local` - The loopback listener
    fn from(local: TlsListener) -> Listeners {
        Listeners {
            local: Local::Tls(local),
            tls: None,
            own: None,
        }
    }
}

impl Listeners {
    /// Listens everywhere reef's config says, over HTTPS: on loopback with reef's own
    /// certificate, made if it isn't there, then for other hosts if `[api.tls]` names an address
    ///
    /// # Arguments
    ///
    /// * `conf` - reef's config, whose `api` names where to listen and what to serve
    #[instrument(name = "Listeners::bind", skip_all, err(Debug))]
    pub async fn bind(conf: &Conf) -> anyhow::Result<Listeners> {
        // reef's own certificate, then this host's listener, so a mistake in any stops the
        // server before shoal starts
        let own = tls::own(conf)?;
        let local = Local::Tls(tls::bind_local(conf, &own).await?);
        let tls = tls::bind(conf, &own).await?;
        Ok(Listeners {
            local,
            tls,
            own: Some(own),
        })
    }

    /// Listens on a plain loopback port a proxy on this host speaks to, as dx's does, and for
    /// other hosts over HTTPS if `[api.tls]` names an address
    ///
    /// # Arguments
    ///
    /// * `plain` - The loopback listener the proxy speaks to
    /// * `conf` - reef's config, whose `api.tls` names where other hosts reach it
    #[instrument(name = "Listeners::beside_plain", skip_all, err(Debug))]
    pub async fn beside_plain(plain: TcpListener, conf: &Conf) -> anyhow::Result<Listeners> {
        // reef's own certificate only if other hosts are served one
        let (tls, own) = match &conf.api.tls {
            Some(_) => {
                let own = tls::own(conf)?;
                (tls::bind(conf, &own).await?, Some(own))
            }
            None => (None, None),
        };
        Ok(Listeners {
            local: Local::Plain(plain),
            tls,
            own,
        })
    }

    /// Where reef's own CA is, for a server to say as it starts, so a browser or another host's
    /// CLI can be told to trust it, or `None` if no listener serves reef's own certificate
    pub fn trust_note(&self) -> Option<String> {
        // made this start, or kept from an earlier one
        let own = self.own.as_ref()?;
        let made = match own.made_ca {
            true => "made now",
            false => "kept",
        };
        Some(format!(
            "reef's own certificate is signed by its CA in {} ({made}): trust that file in a \
             browser, or name it as `[api] ca` on another host",
            own.ca.display()
        ))
    }

    /// The root each listener serves at, such as `https://127.0.0.1:12180`, for a server to say
    pub fn roots(&self) -> std::io::Result<Vec<String>> {
        // this host's, then other hosts' if there is a listener for them
        let mut roots = vec![match &self.local {
            Local::Tls(local) => format!("https://{}", axum::serve::Listener::local_addr(local)?),
            Local::Plain(plain) => format!("http://{}", plain.local_addr()?),
        }];
        if let Some(tls) = &self.tls {
            roots.push(format!(
                "https://{}",
                axum::serve::Listener::local_addr(tls)?
            ));
        }
        Ok(roots)
    }
}

/// Serves a router on every listener until told to stop, then waits for the requests still open
///
/// Each request knows its [`Peer`]: the address it came from, so the first user can be added
/// only from this host, and whether it came over TLS, so a cookie set for it is `Secure`. One
/// stop ends both listeners, and either one failing ends the other.
///
/// # Arguments
///
/// * `router` - The router to serve, guarded already
/// * `listeners` - Where to serve, from [`Listeners::bind`]
/// * `stop` - Resolves when the server should stop
#[instrument(name = "api::serve_router", skip_all, err(Debug))]
pub async fn serve_router(
    router: Router,
    listeners: Listeners,
    stop: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    // one stop, seen by every listener's graceful shutdown
    let (stopped, stopping) = tokio::sync::watch::channel(false);
    let told = |mut stopping: tokio::sync::watch::Receiver<bool>| async move {
        // stopped, or the stop dropped as the other listener failed
        let _ = stopping.wait_for(|stopped| *stopped).await;
    };
    // this host's listener, and other hosts' beside it, each request knowing its peer
    let local: Pin<Box<dyn Future<Output = std::io::Result<()>> + Send>> = match listeners.local {
        Local::Tls(local) => Box::pin(
            axum::serve(
                local,
                router.clone().into_make_service_with_connect_info::<Peer>(),
            )
            .with_graceful_shutdown(told(stopping.clone()))
            .into_future(),
        ),
        Local::Plain(plain) => Box::pin(
            axum::serve(
                plain,
                router.clone().into_make_service_with_connect_info::<Peer>(),
            )
            .with_graceful_shutdown(told(stopping.clone()))
            .into_future(),
        ),
    };
    let tls = listeners.tls.map(|tls| {
        axum::serve(tls, router.into_make_service_with_connect_info::<Peer>())
            .with_graceful_shutdown(told(stopping))
    });
    let serving = async move {
        match tls {
            Some(tls) => {
                tokio::try_join!(local, tls.into_future())?;
            }
            None => local.await?,
        }
        Ok::<(), std::io::Error>(())
    };
    let relay = async move {
        stop.await;
        let _ = stopped.send(true);
    };
    tokio::pin!(serving, relay);
    // a server that ends before the stop has failed; else, once told, wait for it to finish
    tokio::select! {
        served = &mut serving => return Ok(served?),
        () = &mut relay => {}
    }
    serving.await?;
    Ok(())
}

/// Serves the API on its listeners until told to stop, then waits for the requests still open
///
/// The router is wrapped in [`auth::guard`] and served by [`serve_router`]. Stopping ends the
/// service's change stream first, since a follower's stream never ends of its own accord and a
/// graceful stop waits for every open request.
///
/// # Arguments
///
/// * `listeners` - Where to serve, from [`Listeners::bind`], or one loopback listener
/// * `serves` - The service every route calls
/// * `stop` - Resolves when the server should stop
#[instrument(name = "api::serve", skip_all, err(Debug))]
pub async fn serve<S: Serves>(
    listeners: impl Into<Listeners>,
    serves: S,
    stop: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    // every route guarded
    let router = auth::guard(router(serves.clone()), serves.clone());
    // once told to stop, end the change stream so its followers' requests finish
    let stopping = async move {
        stop.await;
        serves.service().end_changes();
    };
    serve_router(router, listeners.into(), stopping).await
}

/// An error a route answers with: its code's status, and the error as the body
#[derive(Debug)]
pub struct Failure(pub ApiError);

impl Failure {
    /// A failure of a kind, saying what went wrong
    ///
    /// # Arguments
    ///
    /// * `code` - What kind of error it is
    /// * `message` - What went wrong
    fn new<T: Into<String>>(code: ErrorCode, message: T) -> Failure {
        Failure(ApiError::new(code, message))
    }
}

impl From<anyhow::Error> for Failure {
    /// Names the kind of a service's error by the error it carries
    ///
    /// # Arguments
    ///
    /// * `error` - The error the service returned
    fn from(error: anyhow::Error) -> Failure {
        // the errors a client caused, or asked about, by their types; anything else failed here
        let code = if error.downcast_ref::<NotRegistered>().is_some() {
            ErrorCode::NotRegistered
        } else if error.downcast_ref::<NotListed>().is_some() {
            ErrorCode::NotListed
        } else if error.downcast_ref::<NoSession>().is_some()
            || error.downcast_ref::<NoTestRun>().is_some()
            || error.downcast_ref::<NoUser>().is_some()
            || error.downcast_ref::<NotFetched>().is_some()
            || error.downcast_ref::<NoNode>().is_some()
            || error.downcast_ref::<NoAttachment>().is_some()
            || error.downcast_ref::<NoCode>().is_some()
            || error.downcast_ref::<NoPage>().is_some()
        {
            ErrorCode::NotFound
        } else if let Some(refused) = error.downcast_ref::<AttachmentError>() {
            // an attachment's name says what it breaks, its size or its kind
            match refused {
                AttachmentError::Name(_) => ErrorCode::BadName,
                AttachmentError::TooLarge { .. } => ErrorCode::TooLarge,
                AttachmentError::Kind { .. } => ErrorCode::Unsupported,
            }
        } else if error.downcast_ref::<NameError>().is_some()
            || error.downcast_ref::<NoteNameError>().is_some()
        {
            ErrorCode::BadName
        } else if error.downcast_ref::<Unkeepable>().is_some()
            || error.downcast_ref::<BadRemote>().is_some()
            || error.downcast_ref::<BadCursor>().is_some()
            || error.downcast_ref::<BadCounts>().is_some()
            || error.downcast_ref::<BadSearch>().is_some()
        {
            ErrorCode::BadRequest
        } else if error.downcast_ref::<FetchFailed>().is_some() {
            ErrorCode::FetchFailed
        } else if error.downcast_ref::<NotSignedIn>().is_some()
            || error.downcast_ref::<Unsigned>().is_some()
        {
            ErrorCode::Unauthorized
        } else if error.downcast_ref::<NotAllowed>().is_some() {
            ErrorCode::Forbidden
        } else if error.downcast_ref::<TooManyTries>().is_some() {
            ErrorCode::TooManyTries
        } else {
            ErrorCode::Internal
        };
        // the whole chain, so a failure says what it failed at
        let failure = ApiError::new(code, format!("{error:#}"));
        // and one that must wait says how long
        match error.downcast_ref::<TooManyTries>() {
            Some(wait) => Failure(failure.retry_after(wait.seconds())),
            None => Failure(failure),
        }
    }
}

impl From<NameError> for Failure {
    /// A name that breaks the rule names keep to
    ///
    /// # Arguments
    ///
    /// * `error` - What was refused
    fn from(error: NameError) -> Failure {
        Failure::new(ErrorCode::BadName, error.to_string())
    }
}

impl IntoResponse for Failure {
    /// Answers with the error's status and the error as JSON, and how to sign in with a 401
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.0.code.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let unauthorized = self.0.code == ErrorCode::Unauthorized;
        let retry_after = self.0.retry_after;
        let mut response = (status, Json(self.0)).into_response();
        // a caller told to wait is told how long
        if let Some(seconds) = retry_after
            && let Ok(value) = HeaderValue::from_str(&seconds.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        // a caller told to sign in is told with what
        if unauthorized {
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static("Bearer realm=\"reef\""),
            );
        }
        response
    }
}

/// A request's JSON body, refused as a `bad-request` error when it can't be read
struct Body<T>(T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Body<T> {
    /// A body that isn't JSON, or isn't the JSON the route takes
    type Rejection = Failure;

    /// Reads the body as JSON
    ///
    /// # Arguments
    ///
    /// * `request` - The request
    /// * `state` - The router's state
    async fn from_request(request: Request, state: &S) -> Result<Body<T>, Failure> {
        // axum's own reading, with its rejection said as an API error
        let Json(value) = Json::<T>::from_request(request, state)
            .await
            .map_err(|rejection| Failure::new(ErrorCode::BadRequest, rejection.body_text()))?;
        Ok(Body(value))
    }
}

/// A request's body as its bytes, one past the route's limit refused as a `too-large` error
struct Raw(Bytes);

impl<S: Send + Sync> FromRequest<S> for Raw {
    /// A body past the route's limit, or one that couldn't be read
    type Rejection = Failure;

    /// Reads the body whole
    ///
    /// # Arguments
    ///
    /// * `request` - The request
    /// * `state` - The router's state
    async fn from_request(request: Request, state: &S) -> Result<Raw, Failure> {
        // axum's own reading, under the route's limit, with its rejection said as an API error
        match Bytes::from_request(request, state).await {
            Ok(bytes) => Ok(Raw(bytes)),
            Err(rejection) if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                Err(Failure::new(
                    ErrorCode::TooLarge,
                    format!(
                        "the body is past the {} MiB an attachment may hold",
                        ATTACHMENT_MAX >> 20
                    ),
                ))
            }
            Err(rejection) => Err(Failure::new(ErrorCode::BadRequest, rejection.body_text())),
        }
    }
}

/// A route's path segments, percent-decoded, refused as a `bad-request` error when they can't be
struct Segments<T>(T);

impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for Segments<T> {
    /// Segments that can't be decoded
    type Rejection = Failure;

    /// Reads the path's segments into their fields
    ///
    /// # Arguments
    ///
    /// * `parts` - The request's head
    /// * `state` - The router's state
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Segments<T>, Failure> {
        // axum's own reading, with its rejection said as an API error
        let Segment(value) = Segment::<T>::from_request_parts(parts, state)
            .await
            .map_err(|rejection| Failure::new(ErrorCode::BadRequest, rejection.body_text()))?;
        Ok(Segments(value))
    }
}

/// A request's query, refused as a `bad-request` error when it can't be read
struct Params<T>(T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Params<T> {
    /// A query that can't be read into the route's fields
    type Rejection = Failure;

    /// Reads the query into its fields
    ///
    /// # Arguments
    ///
    /// * `parts` - The request's head
    /// * `state` - The router's state
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Params<T>, Failure> {
        // axum's own reading, with its rejection said as an API error
        let Query(value) = Query::<T>::from_request_parts(parts, state)
            .await
            .map_err(|rejection| Failure::new(ErrorCode::BadRequest, rejection.body_text()))?;
        Ok(Params(value))
    }
}

/// The segments of a route under one project
#[derive(Deserialize)]
struct ProjectSegments {
    /// The project's name
    project: String,
}

/// The segments of a route under one plan
#[derive(Deserialize)]
struct PlanSegments {
    /// The project the plan belongs to
    project: String,
    /// The plan's name within its project
    plan: String,
}

impl PlanSegments {
    /// The plan these segments name, refusing a name that breaks the rule
    fn name(self) -> Result<PlanName, Failure> {
        Ok(PlanName::new(self.project, self.plan)?)
    }
}

/// The segments of a route to one node
#[derive(Deserialize)]
struct NodeSegments {
    /// The project the node's plan belongs to
    project: String,
    /// The plan's name within its project
    plan: String,
    /// The node's id
    id: String,
}

impl NodeSegments {
    /// The node these segments name, refusing a name that breaks the rule
    fn name(self) -> Result<NodeName, Failure> {
        Ok(PlanName::new(self.project, self.plan)?.node(self.id)?)
    }
}

/// The segments of a route to one of a node's attachments
#[derive(Deserialize)]
struct AttachmentSegments {
    /// The project the node's plan belongs to
    project: String,
    /// The plan's name within its project
    plan: String,
    /// The node's id
    id: String,
    /// The attachment's name
    name: String,
}

impl AttachmentSegments {
    /// The node these segments name, refusing a name that breaks the rule, and the attachment's
    /// name
    fn name(self) -> Result<(NodeName, String), Failure> {
        Ok((
            PlanName::new(self.project, self.plan)?.node(self.id)?,
            self.name,
        ))
    }
}

/// The segments of a route to one of a node's revisions
#[derive(Deserialize)]
struct RevisionSegments {
    /// The project the node's plan belongs to
    project: String,
    /// The plan's name within its project
    plan: String,
    /// The node's id
    id: String,
    /// The revision's number
    revision: u32,
}

impl RevisionSegments {
    /// The node these segments name, refusing a name that breaks the rule
    fn name(&self) -> Result<NodeName, Failure> {
        let plan = PlanName::new(self.project.clone(), self.plan.clone())?;
        Ok(plan.node(self.id.clone())?)
    }
}

/// The segments of a route to one file of a node's revision
#[derive(Deserialize)]
struct RevisionFileSegments {
    /// The project the node's plan belongs to
    project: String,
    /// The plan's name within its project
    plan: String,
    /// The node's id
    id: String,
    /// The revision's number
    revision: u32,
    /// The path the file is shown under
    path: String,
}

/// The segments of a route to one of a plan's comment threads
#[derive(Deserialize)]
struct ThreadSegments {
    /// The project the plan belongs to
    project: String,
    /// The plan's name within its project
    plan: String,
    /// The thread's number
    thread: u32,
}

impl ThreadSegments {
    /// The plan these segments name, refusing a name that breaks the rule
    fn name(&self) -> Result<PlanName, Failure> {
        Ok(PlanName::new(self.project.clone(), self.plan.clone())?)
    }
}

/// The segments of a route to one of a plan's docs
#[derive(Deserialize)]
struct DocSegments {
    /// The project the plan belongs to
    project: String,
    /// The plan's name within its project
    plan: String,
    /// The doc's page, from the root of the plan's docs
    path: String,
}

/// The segments of a route to one of a plan's own pages
#[derive(Deserialize)]
struct PageSegments {
    /// The project the plan belongs to
    project: String,
    /// The plan's name within its project
    plan: String,
    /// The page's path
    path: String,
}

/// The segments of a route to one of a project's own pages (C169)
#[derive(Deserialize)]
struct ProjectPageSegments {
    /// The project's name
    project: String,
    /// The page's path
    path: String,
}

/// The segments of a route to one of a project's notes (C168)
#[derive(Deserialize)]
struct ProjectNoteSegments {
    /// The project's name
    project: String,
    /// The note's name
    name: String,
}

/// The segments of a route to one of the caller's own notes (C168)
#[derive(Deserialize)]
struct MyNoteSegments {
    /// The note's name
    name: String,
}

/// The segments of a route to one of a plan's notes
#[derive(Deserialize)]
struct NoteSegments {
    /// The project the plan belongs to
    project: String,
    /// The plan's name within its project
    plan: String,
    /// The note's name
    name: String,
}

/// The query of the route that finds a directory's project: one `dir`, and a `remote` for each
/// URL its checkout fetches from
#[derive(Debug, PartialEq, Eq)]
struct FindQuery {
    /// The directory, absolute, as the client's host sees it
    dir: PathBuf,
    /// The URLs its checkout fetches from, in the order to try them
    remotes: Vec<String>,
}

impl FindQuery {
    /// Reads the query from its pairs, since a key may repeat
    ///
    /// # Arguments
    ///
    /// * `pairs` - Each key and value, in the order sent
    fn read(pairs: Vec<(String, String)>) -> Result<FindQuery, Failure> {
        // one directory, and any number of remotes
        let mut dir = None;
        let mut remotes = Vec::new();
        for (key, value) in pairs {
            match key.as_str() {
                "dir" if dir.is_none() => dir = Some(PathBuf::from(value)),
                "dir" => {
                    return Err(Failure::new(
                        ErrorCode::BadRequest,
                        "name one `dir`, not several",
                    ));
                }
                "remote" => remotes.push(value),
                other => {
                    return Err(Failure::new(
                        ErrorCode::BadRequest,
                        format!("`{other}` is not a query of this route: send `dir` and `remote`"),
                    ));
                }
            }
        }
        let dir = dir.ok_or_else(|| Failure::new(ErrorCode::BadRequest, "name a `dir`"))?;
        Ok(FindQuery { dir, remotes })
    }
}

/// The segments of a route under one runner's session
#[derive(Deserialize)]
struct SessionSegments {
    /// The session's id
    session: String,
}

/// The segments of a route under one test run
#[derive(Deserialize)]
struct TestRunSegments {
    /// The run's id
    run: String,
}

/// The query a plan's promotions take (C174)
#[derive(Deserialize)]
struct PromotionsQuery {
    /// Whether to list the items promoted or left too
    #[serde(default)]
    all: bool,
}

/// The query a session's transcript takes
#[derive(Deserialize)]
struct AfterQuery {
    /// How many of its entries were read already
    #[serde(default)]
    after: u64,
}

/// The query a runner's ask for its orders takes
#[derive(Deserialize)]
struct OrdersQuery {
    /// The number of the last order it read
    #[serde(default)]
    after: u64,
    /// How long to wait for an order if none is there, in milliseconds
    #[serde(default)]
    wait: u64,
}

/// The query a thread's routes take, to serve threads and comments pending in a review too
#[derive(Deserialize)]
struct PendingQuery {
    /// Whether to serve what is pending, which is left out unless asked for
    #[serde(default)]
    pending: bool,
}

impl PendingQuery {
    /// What the store is asked for
    fn pending(&self) -> Pending {
        match self.pending {
            true => Pending::Include,
            false => Pending::Leave,
        }
    }
}

/// The query that narrows the change stream
#[derive(Deserialize)]
struct ChangesQuery {
    /// Only this project's changes
    project: Option<String>,
    /// Only this plan's, within that project
    plan: Option<String>,
}

impl ChangesQuery {
    /// Whether a follower that asked for this should be sent a change
    ///
    /// # Arguments
    ///
    /// * `change` - The change
    fn follows(&self, change: &Change) -> bool {
        // a gap in the stream concerns every follower
        let Some(project) = change.project() else {
            return true;
        };
        // a change to another project is not followed
        if self
            .project
            .as_deref()
            .is_some_and(|wanted| wanted != project)
        {
            return false;
        }
        match (&self.plan, change.plan()) {
            // the whole project is followed
            (None, _) => true,
            // or one plan of it
            (Some(wanted), Some(plan)) => &plan.plan == wanted,
            // and a project's own change is no plan's, unless it concerns that one
            (Some(wanted), None) => change.reaches(wanted),
        }
    }
}

/// Refuses a path a client sent that isn't an absolute directory on this host
///
/// The service reads repos as its host sees them, so a relative path would be read against
/// wherever the service was started.
///
/// # Arguments
///
/// * `path` - The path the client sent
/// * `field` - The field it was sent in, for the message
async fn directory(path: &Path, field: &str) -> Result<(), Failure> {
    // a relative path names nothing a client can mean
    if !path.is_absolute() {
        return Err(Failure::new(
            ErrorCode::BadRequest,
            format!("`{field}` must be absolute, and {} is not", path.display()),
        ));
    }
    // and it must be a directory here
    match tokio::fs::metadata(path).await {
        Ok(meta) if meta.is_dir() => Ok(()),
        _ => Err(Failure::new(
            ErrorCode::BadRequest,
            format!(
                "`{field}` {} is not a directory on the service's host",
                path.display()
            ),
        )),
    }
}

/// Lists every project, by name
///
/// # Arguments
///
/// * `serves` - The service
#[instrument(name = "api::projects", skip_all, err(Debug))]
async fn projects<S: Serves>(State(serves): State<S>) -> Result<Json<Vec<Project>>, Failure> {
    // every project, by name
    let projects = serves.service().projects().await?;
    Ok(Json(projects))
}

/// Registers a project for a repo on this host or by its git remote: 201 if it was, 409 if its
/// name or repo is taken, and 403 if a caller who isn't an admin names a directory or a path on
/// this host
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `new` - The project's name, and a directory in its repo or its remote
#[instrument(name = "api::add_project", skip_all, err(Debug))]
async fn add_project<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Body(new): Body<NewProject>,
) -> Result<(StatusCode, Json<AddedProject>), Failure> {
    // register it, unless its name or its repo is another project's, or its caller may not
    let service = serves.service();
    let asker = caller.asker();
    let added = match (&new.repo, &new.remote) {
        // a repo is a directory on this host, an admin's to name before anything looks at it
        (Some(repo), None) => {
            service
                .judge_on_host(asker, "register a project by a directory on its host")
                .await?;
            directory(repo, "repo").await?;
            service.add_project(&new.name, repo, asker).await?
        }
        // a remote is cloned before it is kept, with its token if it is private
        (None, Some(remote)) => {
            service
                .add_remote_project(
                    &new.name,
                    &remote.url,
                    remote.branch.as_deref(),
                    remote.token.as_ref(),
                    asker,
                )
                .await?
        }
        _ => {
            return Err(Failure::new(
                ErrorCode::BadRequest,
                "name one of a `repo` on the service's host and a git `remote`",
            ));
        }
    };
    let status = match added {
        AddedProject::Added(_) => StatusCode::CREATED,
        AddedProject::NameTaken | AddedProject::RepoTaken { .. } => StatusCode::CONFLICT,
    };
    Ok((status, Json(added)))
}

/// Finds the project a directory belongs to, a linked worktree's main repo's for one in it, or
/// the remote project one of its checkout's remotes was registered by
///
/// # Arguments
///
/// * `serves` - The service
/// * `pairs` - The query: the directory, and the URLs its checkout fetches from
#[instrument(name = "api::find_project", skip_all, err(Debug))]
async fn find_project<S: Serves>(
    State(serves): State<S>,
    Params(pairs): Params<Vec<(String, String)>>,
) -> Result<Json<Project>, Failure> {
    // a directory named from the root, on this host or the client's
    let query = FindQuery::read(pairs)?;
    if !query.dir.is_absolute() {
        return Err(Failure::new(
            ErrorCode::BadRequest,
            format!("`dir` must be absolute, and {} is not", query.dir.display()),
        ));
    }
    // the project registered for its repo or nearest ancestor here, or for one of its remotes
    let found = serves
        .service()
        .find_project(&query.dir, &query.remotes)
        .await?;
    match found {
        Some(project) => Ok(Json(project)),
        None if query.remotes.is_empty() => Err(Failure::new(
            ErrorCode::NotFound,
            format!("no project is registered for {}", query.dir.display()),
        )),
        None => Err(Failure::new(
            ErrorCode::NotFound,
            format!(
                "no project is registered for {} or its remotes, {}",
                query.dir.display(),
                query.remotes.join(", ")
            ),
        )),
    }
}

/// Removes a project with its plans and everything else it keeps, and a remote project's clone:
/// 200, 404 if no project has the name, and 401 or 403 unless an admin asks
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `segments` - The project's name
#[instrument(name = "api::remove_project", skip_all, err(Debug))]
async fn remove_project<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<(StatusCode, Json<ProjectRemoved>), Failure> {
    let removed = serves
        .service()
        .remove_project(caller.asker(), &segments.project)
        .await?;
    let status = match removed {
        ProjectRemoved::Removed(_) => StatusCode::OK,
        ProjectRemoved::NoSuchProject => StatusCode::NOT_FOUND,
    };
    Ok((status, Json(removed)))
}

/// Removes one plan of a project with everything it keeps (C164): 200, 404 if its project
/// lists no plan of the name, 409 if a loop over every plan of the project holds one of its
/// nodes, and 401 or 403 unless an admin asks
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `segments` - The plan's project and name
#[instrument(name = "api::remove_plan", skip_all, err(Debug))]
async fn remove_plan<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
) -> Result<(StatusCode, Json<PlanRemoved>), Failure> {
    let plan = segments.name()?;
    let removed = serves.service().remove_plan(caller.asker(), &plan).await?;
    let status = match removed {
        PlanRemoved::Removed(_) => StatusCode::OK,
        PlanRemoved::Held { .. } => StatusCode::CONFLICT,
        PlanRemoved::NoSuchPlan => StatusCode::NOT_FOUND,
    };
    Ok((status, Json(removed)))
}

/// Fetches a remote project's branch: 200 whether it moved or not, 422 for a local project
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::fetch", skip_all, err(Debug))]
async fn fetch<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<(StatusCode, Json<Fetched>), Failure> {
    // fetch it, if it has a remote to fetch from
    let fetched = serves.service().fetch(&segments.project).await?;
    let status = match fetched {
        Fetched::Moved { .. } | Fetched::Unchanged { .. } => StatusCode::OK,
        Fetched::Local => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(fetched)))
}

/// Fetches a remote project for a delivery to its push webhook that its push secret signed:
/// 200 whether it moved or not, 401 for any other delivery, whatever the project, or 502 if its
/// remote can't be fetched
///
/// The delivery is judged and the project fetched in a task of its own, so a forge that hangs up
/// before the fetch is done doesn't cut it off.
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
/// * `headers` - The delivery's headers, which say how it was signed
/// * `body` - The delivery's body, as it was sent
#[instrument(name = "api::pushed", skip_all, err(Debug))]
async fn pushed<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
    headers: HeaderMap,
    body: Result<Bytes, axum::extract::rejection::BytesRejection>,
) -> Result<(StatusCode, Json<Fetched>), Failure> {
    // the body whole, under the route's limit, as its signature was made over it
    let body = body.map_err(|rejection| {
        let code = match rejection.status() {
            StatusCode::PAYLOAD_TOO_LARGE => ErrorCode::TooLarge,
            _ => ErrorCode::BadRequest,
        };
        Failure::new(code, rejection.body_text())
    })?;
    // judged and fetched in a task the connection's end can't cancel, in this request's span
    let signature = push::signature(&headers);
    let project = segments.project;
    let fetching = tokio::spawn(
        async move { serves.service().pushed(&project, signature, &body).await }.in_current_span(),
    );
    let fetched = fetching.await.map_err(|error| {
        Failure::new(ErrorCode::Internal, format!("the fetch stopped: {error}"))
    })??;
    Ok((StatusCode::OK, Json(fetched)))
}

/// Makes a remote project a new push secret, replacing any made before: 200, 422 for a local
/// project, and 401 or 403 unless the user who registered it, or an admin, asks
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `segments` - The project's name
#[instrument(name = "api::make_push_secret", skip_all, err(Debug))]
async fn make_push_secret<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<(StatusCode, Json<PushSecret>), Failure> {
    // a new secret, if the caller may make one
    let made = serves
        .service()
        .make_push_secret(&segments.project, caller.asker())
        .await?;
    Ok((secret_status(&made), Json(made)))
}

/// Removes a remote project's push secret, so its webhook refuses every delivery: answered as
/// [`make_push_secret`] is
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `segments` - The project's name
#[instrument(name = "api::remove_push_secret", skip_all, err(Debug))]
async fn remove_push_secret<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<(StatusCode, Json<PushSecret>), Failure> {
    // no secret, if the caller may take it away
    let removed = serves
        .service()
        .remove_push_secret(&segments.project, caller.asker())
        .await?;
    Ok((secret_status(&removed), Json(removed)))
}

/// Sets a remote project's personal access token once it reaches the repo, replacing any set
/// before: 200, 422 for a local project, 401 or 403 unless the user who registered it, or an
/// admin, asks, 400 for a remote a token isn't sent to, and 502 if the remote refuses it
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `segments` - The project's name
/// * `token` - The token, and the username to send it as
#[instrument(name = "api::set_token", skip_all, err(Debug))]
async fn set_token<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Body(token): Body<NewToken>,
) -> Result<(StatusCode, Json<TokenSet>), Failure> {
    // kept, if the caller may set it and it reaches the repo
    let set = serves
        .service()
        .set_token(&segments.project, &token, caller.asker())
        .await?;
    Ok((token_status(&set), Json(set)))
}

/// Removes a remote project's personal access token, so it is fetched as the service's own
/// account again: answered as [`set_token`] is
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `segments` - The project's name
#[instrument(name = "api::remove_token", skip_all, err(Debug))]
async fn remove_token<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<(StatusCode, Json<TokenSet>), Failure> {
    // no token, if the caller may take it away
    let removed = serves
        .service()
        .remove_token(&segments.project, caller.asker())
        .await?;
    Ok((token_status(&removed), Json(removed)))
}

/// The status a token's route answers with: 422 for a local project, 200 otherwise
///
/// # Arguments
///
/// * `answer` - What came of setting or removing it
fn token_status(answer: &TokenSet) -> StatusCode {
    match answer {
        TokenSet::Set { .. } | TokenSet::Removed { .. } => StatusCode::OK,
        TokenSet::Local => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

/// The status a push secret's route answers with: 422 for a local project, 200 otherwise
///
/// # Arguments
///
/// * `answer` - What came of making or removing it
fn secret_status(answer: &PushSecret) -> StatusCode {
    match answer {
        PushSecret::Made { .. } | PushSecret::Removed { .. } => StatusCode::OK,
        PushSecret::Local => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

/// Lists a project's plans, by name
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::plans", skip_all, err(Debug))]
async fn plans<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<Vec<PlanInfo>>, Failure> {
    // every plan the project lists, with who listed it, refused if it isn't registered
    let plans = serves.service().plan_listing(&segments.project).await?;
    Ok(Json(plans))
}

/// Lists each of a project's plans summed up, as the plan explorer shows them
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::plan_summaries", skip_all, err(Debug))]
async fn plan_summaries<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<Vec<PlanSummary>>, Failure> {
    // every plan the project lists, summed up, refused if it isn't registered
    let summaries = serves.service().plan_summaries(&segments.project).await?;
    Ok(Json(summaries))
}

/// Lists a project's queue: each entry with its rank, and whether next takes it
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::queue", skip_all, err(Debug))]
async fn queue<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<QueueListing>, Failure> {
    // every entry in the queue's order, refused if the project isn't registered
    let listing = serves.service().queue(&segments.project).await?;
    Ok(Json(listing))
}

/// Lists a plan's own queue: its entries, in its order
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::plan_queue", skip_all, err(Debug))]
async fn plan_queue<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<QueueListing>, Failure> {
    let plan = segments.name()?;
    // the plan's entries alone, refused if it isn't listed
    let listing = serves.service().plan_queue(&plan).await?;
    Ok(Json(listing))
}

/// Edits a plan's queue, among its own entries: 200 if made, 400 if placed beside another
/// plan's entry or if it adds no node, one twice or several plans', 409 if a node named isn't
/// queued, 422 if a node added is not in its plan
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The project's name
/// * `edit` - The edit
#[instrument(name = "api::edit_queue", skip_all, err(Debug))]
async fn edit_queue<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Body(edit): Body<QueueEdit>,
) -> Result<(StatusCode, Json<Queued>), Failure> {
    // a row written for each node placed, under the queue's lock
    let queued = serves
        .service()
        .edit_queue(&segments.project, edit, &caller.author())
        .await?;
    let status = match queued {
        Queued::Applied { .. } => StatusCode::OK,
        Queued::NotQueued { .. } => StatusCode::CONFLICT,
        Queued::NotInPlan { .. } => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(queued)))
}

/// Says what work across a project's plans is ready to start, the queue's first
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::project_next", skip_all, err(Debug))]
async fn project_next<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<Next>, Failure> {
    // the queue's ready entries, then each plan's ready work, then what waits
    let next = serves.service().project_next(&segments.project).await?;
    Ok(Json(next))
}

/// Lists a plan in a project: 201 if it was added, 200 if it was listed already
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom its history names as listing it
/// * `segments` - The project's name
/// * `new` - The plan's name within it
#[instrument(name = "api::add_plan", skip_all, err(Debug))]
async fn add_plan<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Body(new): Body<NewPlan>,
) -> Result<(StatusCode, Json<AddedPlan>), Failure> {
    // a plan's full name keeps the rule names share
    let plan = PlanName::new(segments.project, new.name)?;
    // list it, leaving one already listed as it is
    let added = serves.service().add_plan(&plan, &caller.author()).await?;
    let status = match added {
        true => StatusCode::CREATED,
        false => StatusCode::OK,
    };
    Ok((status, Json(AddedPlan { added })))
}

/// Gets one plan, and the revision readers load
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::plan", skip_all, err(Debug))]
async fn plan<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<PlanInfo>, Failure> {
    let plan = segments.name()?;
    // the plan among its project's, refused if the project isn't registered
    let plans = serves.service().plans(&plan.project).await?;
    match plans.into_iter().find(|info| info.name == plan) {
        Some(info) => Ok(Json(info)),
        None => Err(anyhow::Error::from(NotListed(plan)).into()),
    }
}

/// Moves nodes of a plan to another plan of its project: 200 if they moved, 404 if one isn't in
/// the plan, 409 if the other plan has its id or a loop holds it, 422 if either plan would gain
/// a problem
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom both plans' histories name as moving them
/// * `segments` - The plan's project and name, the plan the nodes leave
/// * `request` - The nodes, the plan they join, and the group a node whose own stays behind
///   joins there
#[instrument(name = "api::move_nodes", skip_all, err(Debug))]
async fn move_nodes<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(request): Body<MoveNodes>,
) -> Result<(StatusCode, Json<Moved>), Failure> {
    let plan = segments.name()?;
    // judged on both plans, under every lock the move needs
    let asker = caller.asker();
    let moved = serves.service().move_nodes(&plan, request, &asker).await?;
    let status = match moved {
        Moved::Applied { .. } => StatusCode::OK,
        Moved::NotInPlan { .. } => StatusCode::NOT_FOUND,
        Moved::Taken { .. } | Moved::Held { .. } => StatusCode::CONFLICT,
        Moved::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(moved)))
}

/// Lists the branches a project's repo has, which its plans can follow
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::branches", skip_all, err(Debug))]
async fn branches<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<Vec<String>>, Failure> {
    // a remote's as it lists them now, a local repo's as it keeps them
    let branches = serves.service().branches(&segments.project).await?;
    Ok(Json(branches))
}

/// Sets the branch a plan follows, or drops it: 200 if it follows it now, 422 if the repo has
/// no such branch or the plan's docs there would add a problem
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the plan's history names as changing it
/// * `segments` - The plan's project and name
/// * `branch` - The branch to follow, or none for its project's own
#[instrument(name = "api::set_plan_branch", skip_all, err(Debug))]
async fn set_plan_branch<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(branch): Body<PlanBranch>,
) -> Result<(StatusCode, Json<Branched>), Failure> {
    let plan = segments.name()?;
    // checked at both branches, under the plan's write lock
    let asker = caller.asker();
    let branched = serves
        .service()
        .set_plan_branch(&plan, branch.branch, &asker)
        .await?;
    let status = match branched {
        Branched::Applied { .. } => StatusCode::OK,
        Branched::NoBranch { .. } | Branched::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(branched)))
}

/// Lists a plan's nodes, in the order the plan was written in
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::list", skip_all, err(Debug))]
async fn list<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<Listing>, Failure> {
    let plan = segments.name()?;
    // the plan's current revision, each node at the version a put of it names
    let listing = serves.service().list(&plan).await?;
    Ok(Json(listing))
}

/// Puts and removes a batch of nodes in a plan: 200 if written, 409 if stale, 422 if refused
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The plan's project and name
/// * `batch` - The nodes to write and to remove, each with the version its writer read
#[instrument(name = "api::put", skip_all, err(Debug))]
async fn put<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(batch): Body<Puts>,
) -> Result<(StatusCode, Json<Checked>), Failure> {
    let plan = segments.name()?;
    // checked against the whole plan, under its write lock
    let checked = serves
        .service()
        .batch(&plan, batch, &caller.author())
        .await?;
    let status = match checked {
        Checked::Applied { .. } => StatusCode::OK,
        Checked::Stale(_) => StatusCode::CONFLICT,
        Checked::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(checked)))
}

/// Gets one node of a plan, at the version a put of it names
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name, and the node's id
#[instrument(name = "api::node", skip_all, err(Debug))]
async fn node<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<NodeSegments>,
) -> Result<Json<StoredNode>, Failure> {
    // the node's full name keeps the rule names share
    let plan = PlanName::new(segments.project, segments.plan)?;
    let name = plan.node(segments.id.as_str())?;
    // the node as it stands, or a 404 naming it
    match serves.service().get(&plan, &segments.id).await? {
        Some(node) => Ok(Json(node)),
        None => Err(Failure::new(
            ErrorCode::NotFound,
            format!("node `{name}` is not in its plan"),
        )),
    }
}

/// Writes a whole plan as a new revision: 200 if it was made current, 422 if refused
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The plan's project and name
/// * `write` - Every node of the plan, and its pages if they change
#[instrument(name = "api::write_plan", skip_all, err(Debug))]
async fn write_plan<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(write): Body<PlanWrite>,
) -> Result<(StatusCode, Json<Rewrite>), Failure> {
    let plan = segments.name()?;
    // checked against the plan it replaces, under its write lock
    let rewrite = serves
        .service()
        .write_plan(&plan, write, &caller.author())
        .await?;
    let status = match rewrite {
        Rewrite::Applied(_) => StatusCode::OK,
        Rewrite::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(rewrite)))
}

/// Builds a plan into the viewer's payload
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::payload", skip_all, err(Debug))]
async fn payload<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<Payload>, Failure> {
    let plan = segments.name()?;
    // every node, its body rendered and its links resolved
    let payload = serves.service().payload(&plan).await?;
    Ok(Json(payload))
}

/// Finds a plan's problems, as `mdbook-reef check` finds a book's
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::check", skip_all, err(Debug))]
async fn check<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<Vec<Diagnostic>>, Failure> {
    let plan = segments.name()?;
    // check's messages, the graph's first
    let problems = serves.service().check(&plan).await?;
    Ok(Json(problems))
}

/// Says what work in a plan is ready to start, and what the rest waits on
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::next", skip_all, err(Debug))]
async fn next<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<Next>, Failure> {
    let plan = segments.name()?;
    // the plan's queued work first, then in plan order, then each piece that waits
    let next = serves.service().next(&plan).await?;
    Ok(Json(next))
}

/// Serves one of a plan's docs as the page its links lead to, or 404 if no doc is written to it
///
/// The page runs no script, so a doc's own can't act as this origin when the page is opened.
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who reads it, whose own notes have pages too
/// * `segments` - The plan's project and name, and the page's path
#[instrument(name = "api::doc", skip_all, err(Debug))]
async fn doc<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<DocSegments>,
) -> Result<Response, Failure> {
    let plan = PlanName::new(segments.project, segments.plan)?;
    // the doc rendered as its page, or a 404 naming the page
    let user = caller.user.as_ref().map(|user| user.name.as_str());
    match serves
        .service()
        .doc_page(&plan, &segments.path, user)
        .await?
    {
        Some(html) => {
            let policy = HeaderValue::from_static("script-src 'none'");
            Ok(([(header::CONTENT_SECURITY_POLICY, policy)], Html(html)).into_response())
        }
        None => Err(Failure::new(
            ErrorCode::NotFound,
            format!("no doc of `{plan}` is written to `{}`", segments.path),
        )),
    }
}

/// Reads a plan's docs as a book: the folder or summary it names, else its root node and its
/// pages, each chapter with the page its doc is served as
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who reads it, whose own notes the book lists too
/// * `segments` - The plan's project and name
#[instrument(name = "api::book", skip_all, err(Debug))]
async fn book<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<Book>, Failure> {
    // build the plan's full name from the path's segments
    let plan = segments.name()?;
    // read the plan's chapters with its pages laid over its repo's files, its notes last
    let user = caller.user.as_ref().map(|user| user.name.as_str());
    let book = serves.service().read(&plan, user).await?;
    Ok(Json(book))
}

/// Names the docs a plan reads as its book, or clears them: 200 if it reads them now, 422 if
/// they aren't there or would add a problem
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the plan's history names as changing it
/// * `segments` - The plan's project and name
/// * `docs` - The folder or summary to name, or none
#[instrument(name = "api::set_plan_docs", skip_all, err(Debug))]
async fn set_plan_docs<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(docs): Body<PlanDocs>,
) -> Result<(StatusCode, Json<DocsNamed>), Failure> {
    // build the plan's full name from the path's segments
    let plan = segments.name()?;
    // name the docs as the caller, checked against the old docs under the plan's write lock
    let asker = caller.asker();
    let named = serves
        .service()
        .set_plan_docs(&plan, docs.docs, &asker)
        .await?;
    // answer 422 when the docs were refused so a client can tell without reading the body
    let status = match named {
        DocsNamed::Applied { .. } => StatusCode::OK,
        DocsNamed::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(named)))
}

/// Lists a plan's own pages, by path
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::pages", skip_all, err(Debug))]
async fn pages<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<PageListing>, Failure> {
    let plan = segments.name()?;
    // every page as it stands, each at the version an edit of it names
    let listing = serves.service().pages(&plan).await?;
    Ok(Json(listing))
}

/// Writes or takes out one of a plan's own pages: 200 if written, 409 if stale, 422 if refused
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The plan's project and name
/// * `edit` - The page to write or take out, with the version its writer read
#[instrument(name = "api::edit_page", skip_all, err(Debug))]
async fn edit_page<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(edit): Body<PageEdit>,
) -> Result<(StatusCode, Json<PageEdited>), Failure> {
    let plan = segments.name()?;
    // checked against the whole plan, under its write lock
    let edited = serves
        .service()
        .edit_page(&plan, edit, &caller.author())
        .await?;
    let status = match edited {
        PageEdited::Applied { .. } => StatusCode::OK,
        PageEdited::Stale { .. } => StatusCode::CONFLICT,
        PageEdited::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(edited)))
}

/// Lists every attachment of a plan's nodes, by node in written order, then by name
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::plan_attachments", skip_all, err(Debug))]
async fn plan_attachments<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<AttachmentListing>, Failure> {
    let plan = segments.name()?;
    let attachments = serves.service().plan_attachments(&plan).await?;
    Ok(Json(AttachmentListing { attachments }))
}

/// Lists one node's attachments, by name
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's plan and id
#[instrument(name = "api::attachments", skip_all, err(Debug))]
async fn attachments<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<NodeSegments>,
) -> Result<Json<AttachmentListing>, Failure> {
    let node = segments.name()?;
    let attachments = serves.service().attachments(&node).await?;
    Ok(Json(AttachmentListing { attachments }))
}

/// Answers one of a node's attachments as its bytes, of their kind
///
/// Its `ETag` is its SHA-256, so a browser that shows it again asks with `If-None-Match` and is
/// answered 304 while it is unchanged. It is served to be shown, never run: `nosniff`, and a
/// policy that loads nothing of its own.
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's plan and id, and the attachment's name
/// * `headers` - The request's headers, whose `If-None-Match` may name the bytes it has
#[instrument(name = "api::attachment", skip_all, err(Debug))]
async fn attachment<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<AttachmentSegments>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let (node, name) = segments.name()?;
    // the attachment, or a 404 naming it
    let Some((attachment, bytes)) = serves.service().attachment(&node, &name).await? else {
        let missing = NoAttachment { node, name };
        return Err(Failure::new(ErrorCode::NotFound, missing.to_string()));
    };
    // its bytes, named by their hash, checked again each time they are shown
    let etag = HeaderValue::from_str(&format!("\"{}\"", attachment.sha256))
        .map_err(|error| Failure::new(ErrorCode::Internal, error.to_string()))?;
    let kept = [
        (header::ETAG, etag.clone()),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
    ];
    // a browser that has these bytes already is told so
    let matched = headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|asked| asked.as_bytes() == etag.as_bytes());
    if matched {
        return Ok((StatusCode::NOT_MODIFIED, kept).into_response());
    }
    let shown = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static(attachment.kind.content_type()),
        ),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; sandbox"),
        ),
    ];
    Ok((kept, shown, bytes).into_response())
}

/// Attaches a body's bytes to a node under a name: 201 if new, 200 if it replaced one
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The node's plan and id, and the attachment's name
/// * `body` - The attachment's bytes
#[instrument(name = "api::put_attachment", skip_all, err(Debug))]
async fn put_attachment<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<AttachmentSegments>,
    Raw(body): Raw,
) -> Result<(StatusCode, Json<Attached>), Failure> {
    let (node, name) = segments.name()?;
    let attached = serves
        .service()
        .put_attachment(&node, &name, &body, &caller.author())
        .await?;
    let status = match attached.replaced {
        true => StatusCode::OK,
        false => StatusCode::CREATED,
    };
    Ok((status, Json(attached)))
}

/// Removes one of a node's attachments: 200, or 422 if its node names it
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The node's plan and id, and the attachment's name
#[instrument(name = "api::remove_attachment", skip_all, err(Debug))]
async fn remove_attachment<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<AttachmentSegments>,
) -> Result<(StatusCode, Json<Detached>), Failure> {
    let (node, name) = segments.name()?;
    let detached = serves
        .service()
        .remove_attachment(&node, &name, &caller.author())
        .await?;
    let status = match detached {
        Detached::Removed => StatusCode::OK,
        Detached::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(detached)))
}

/// Gets one of a plan's own pages, at the version an edit of it names
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name, and the page's path
#[instrument(name = "api::page", skip_all, err(Debug))]
async fn page<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PageSegments>,
) -> Result<Json<StoredPage>, Failure> {
    let plan = PlanName::new(segments.project, segments.plan)?;
    // the page as it stands, or a 404 naming it
    match serves.service().page(&plan, &segments.path).await? {
        Some(page) => Ok(Json(page)),
        None => Err(Failure::new(
            ErrorCode::NotFound,
            format!("no page `{}` in `{plan}`", segments.path),
        )),
    }
}

/// Lists the notes a plan reads, by name: its own, its project's and the caller's own, the
/// nearest of each name (C167, C168)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes are read beside the plan's
/// * `segments` - The plan's project and name
#[instrument(name = "api::notes", skip_all, err(Debug))]
async fn notes<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<NoteListing>, Failure> {
    let plan = segments.name()?;
    // every note as it stands, each at the version an edit of it names
    let notes = serves.service().notes(&plan, caller.asker()).await?;
    Ok(Json(NoteListing { notes }))
}

/// Writes or takes out one of a plan's notes: 200 if written, 409 if stale, 422 if refused
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The plan's project and name
/// * `edit` - The note to write or take out, with the version its writer read
#[instrument(name = "api::edit_note", skip_all, err(Debug))]
async fn edit_note<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(edit): Body<NoteEdit>,
) -> Result<(StatusCode, Json<NoteEdited>), Failure> {
    let plan = segments.name()?;
    // checked against the whole plan, under its write lock
    let edited = serves
        .service()
        .edit_note(&plan, edit, &caller.author())
        .await?;
    Ok((note_edited_status(&edited), Json(edited)))
}

/// Writes and takes out a batch of a plan's notes, judged as one change: 200 if written, 409 if
/// any is stale, 422 if refused, 400 for one named twice (C176)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the writes name as their author
/// * `segments` - The plan's project and name
/// * `batch` - The notes to write or take out, each with the version its writer read
#[instrument(name = "api::edit_notes", skip_all, err(Debug))]
async fn edit_notes<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(batch): Body<NoteEdits>,
) -> Result<(StatusCode, Json<NotesEdited>), Failure> {
    let plan = segments.name()?;
    // checked against the whole plan, under its write lock, as one change
    let edited = serves
        .service()
        .edit_notes(&plan, batch.edits, &caller.author())
        .await?;
    Ok((notes_edited_status(&edited), Json(edited)))
}

/// Gets the note of a name a plan reads, the nearest of its own, its project's and the caller's
/// own, at the version an edit of it names
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes are read beside the plan's
/// * `segments` - The plan's project and name, and the note's name
#[instrument(name = "api::note", skip_all, err(Debug))]
async fn note<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<NoteSegments>,
) -> Result<Json<StoredNote>, Failure> {
    let plan = PlanName::new(segments.project, segments.plan)?;
    // the note as it stands, or a 404 naming it
    let read = serves
        .service()
        .note(&plan, &segments.name, caller.asker())
        .await?;
    match read {
        Some(note) => Ok(Json(note)),
        None => Err(Failure::new(
            ErrorCode::NotFound,
            format!("no note `{}` in `{plan}`", segments.name),
        )),
    }
}

/// Reads one of a plan's notes' history: who edited it, what the edit did and when, newest
/// first, a note taken out included
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name, and the note's name
/// * `query` - Which page of the history to read: the newest, or the one older than a cursor
#[instrument(name = "api::note_history", skip_all, err(Debug))]
async fn note_history<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<NoteSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    let plan = PlanName::new(segments.project, segments.plan)?;
    // none for a note never edited
    let history = serves
        .service()
        .note_history(&plan, &segments.name, &query)
        .await?;
    Ok(Json(history))
}

/// Searches a plan's knowledge, its project's and the caller's own notes, the nearest of each
/// name, ranked by BM25: 400 for a search that can't be run as asked (C171)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes alone may be hits
/// * `segments` - The plan's project and name
/// * `query` - The search's words, filters and limit
#[instrument(name = "api::search", skip_all, err(Debug))]
async fn search<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Params(query): Params<SearchQuery>,
) -> Result<Json<SearchHits>, Failure> {
    let plan = segments.name()?;
    // the plan's own, its project's and the caller's own, best first
    let asker = caller.asker();
    let user = asker.user.map(|user| user.name.as_str());
    let hits = serves
        .service()
        .search(&plan.project, Some(&plan.plan), &query, user)
        .await?;
    Ok(Json(SearchHits { hits }))
}

/// Searches every plan of a project's knowledge, the project's and the caller's own notes,
/// ranked by BM25: 400 for a search that can't be run as asked (C171)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes alone may be hits
/// * `segments` - The project's name
/// * `query` - The search's words, filters and limit
#[instrument(name = "api::project_search", skip_all, err(Debug))]
async fn project_search<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Params(query): Params<SearchQuery>,
) -> Result<Json<SearchHits>, Failure> {
    // every plan's, the project's and the caller's own, best first
    let asker = caller.asker();
    let user = asker.user.map(|user| user.name.as_str());
    let hits = serves
        .service()
        .search(&segments.project, None, &query, user)
        .await?;
    Ok(Json(SearchHits { hits }))
}

/// Greps a plan's knowledge, its project's and the caller's own notes, the nearest of each name,
/// line by line: 400 for a pattern regex can't read or a grep that can't be run as asked (C172)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes alone may be matched
/// * `segments` - The plan's project and name
/// * `query` - The grep's pattern, flags, filters and limit
#[instrument(name = "api::grep", skip_all, err(Debug))]
async fn grep<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Params(query): Params<GrepQuery>,
) -> Result<Json<GrepMatches>, Failure> {
    let plan = segments.name()?;
    // the plan's own, its project's and the caller's own, in grep's order
    let asker = caller.asker();
    let user = asker.user.map(|user| user.name.as_str());
    let matches = serves
        .service()
        .grep(&plan.project, Some(&plan.plan), &query, user)
        .await?;
    Ok(Json(matches))
}

/// Greps every plan of a project's knowledge, the project's and the caller's own notes, line by
/// line: 400 for a pattern regex can't read or a grep that can't be run as asked (C172)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes alone may be matched
/// * `segments` - The project's name
/// * `query` - The grep's pattern, flags, filters and limit
#[instrument(name = "api::project_grep", skip_all, err(Debug))]
async fn project_grep<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Params(query): Params<GrepQuery>,
) -> Result<Json<GrepMatches>, Failure> {
    // every plan's, the project's and the caller's own, in grep's order
    let asker = caller.asker();
    let user = asker.user.map(|user| user.name.as_str());
    let matches = serves
        .service()
        .grep(&segments.project, None, &query, user)
        .await?;
    Ok(Json(matches))
}

/// Lists a project's own notes, which every plan of it reads, by name (C168)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `segments` - The project's name
#[instrument(name = "api::project_notes", skip_all, err(Debug))]
async fn project_notes<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<NoteListing>, Failure> {
    let of = WideOf::Project(&segments.project);
    let notes = serves.service().wide_notes(of, caller.asker()).await?;
    Ok(Json(NoteListing { notes }))
}

/// Writes or takes out one of a project's notes: 200 if written, 409 if stale, 422 if refused
/// (C168)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The project's name
/// * `edit` - The note to write or take out, with the version its writer read
#[instrument(name = "api::edit_project_note", skip_all, err(Debug))]
async fn edit_project_note<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Body(edit): Body<NoteEdit>,
) -> Result<(StatusCode, Json<NoteEdited>), Failure> {
    // judged within the project's notes, and a removal against every plan of it
    let of = WideOf::Project(&segments.project);
    let edited = serves
        .service()
        .edit_wide_note(of, edit, caller.asker())
        .await?;
    Ok((note_edited_status(&edited), Json(edited)))
}

/// Writes and takes out a batch of a project's notes, judged as one change: 200 if written, 409
/// if any is stale, 422 if refused, as a removal is that any plan links, 400 for one named twice
/// (C176)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the writes name as their author
/// * `segments` - The project's name
/// * `batch` - The notes to write or take out, each with the version its writer read
#[instrument(name = "api::edit_project_notes", skip_all, err(Debug))]
async fn edit_project_notes<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Body(batch): Body<NoteEdits>,
) -> Result<(StatusCode, Json<NotesEdited>), Failure> {
    // judged within the project's notes, and removals against every plan of it
    let of = WideOf::Project(&segments.project);
    let edited = serves
        .service()
        .edit_wide_notes(of, batch.edits, caller.asker())
        .await?;
    Ok((notes_edited_status(&edited), Json(edited)))
}

/// Gets one of a project's notes, at the version an edit of it names (C168)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `segments` - The project's name, and the note's name
#[instrument(name = "api::project_note", skip_all, err(Debug))]
async fn project_note<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectNoteSegments>,
) -> Result<Json<StoredNote>, Failure> {
    let of = WideOf::Project(&segments.project);
    // the note as it stands, or a 404 naming it
    let read = serves
        .service()
        .wide_note(of, &segments.name, caller.asker())
        .await?;
    read.map(Json).ok_or_else(|| {
        Failure::new(
            ErrorCode::NotFound,
            format!(
                "no note `{}` in project `{}`",
                segments.name, segments.project
            ),
        )
    })
}

/// Reads one of a project's notes' history, newest first, a note taken out included (C168)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `segments` - The project's name, and the note's name
/// * `query` - Which page of the history to read: the newest, or the one older than a cursor
#[instrument(name = "api::project_note_history", skip_all, err(Debug))]
async fn project_note_history<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectNoteSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    let of = WideOf::Project(&segments.project);
    let history = serves
        .service()
        .wide_note_history(of, &segments.name, &query, caller.asker())
        .await?;
    Ok(Json(history))
}

/// Lists the caller's own notes, which they read under every plan, by name (C168)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes they are
#[instrument(name = "api::my_notes", skip_all, err(Debug))]
async fn my_notes<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
) -> Result<Json<NoteListing>, Failure> {
    let notes = serves
        .service()
        .wide_notes(WideOf::Mine, caller.asker())
        .await?;
    Ok(Json(NoteListing { notes }))
}

/// Writes or takes out one of the caller's own notes: 200 if written, 409 if stale, 422 if
/// refused (C168)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes they are and whom the write names as its author
/// * `edit` - The note to write or take out, with the version its writer read
#[instrument(name = "api::edit_my_note", skip_all, err(Debug))]
async fn edit_my_note<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Body(edit): Body<NoteEdit>,
) -> Result<(StatusCode, Json<NoteEdited>), Failure> {
    // judged within the caller's own notes
    let edited = serves
        .service()
        .edit_wide_note(WideOf::Mine, edit, caller.asker())
        .await?;
    Ok((note_edited_status(&edited), Json(edited)))
}

/// Writes and takes out a batch of the caller's own notes, judged as one change: 200 if written,
/// 409 if any is stale, 422 if refused, 400 for one named twice (C176)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes they are and whom the writes name as their author
/// * `batch` - The notes to write or take out, each with the version its writer read
#[instrument(name = "api::edit_my_notes", skip_all, err(Debug))]
async fn edit_my_notes<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Body(batch): Body<NoteEdits>,
) -> Result<(StatusCode, Json<NotesEdited>), Failure> {
    // judged within the caller's own notes
    let edited = serves
        .service()
        .edit_wide_notes(WideOf::Mine, batch.edits, caller.asker())
        .await?;
    Ok((notes_edited_status(&edited), Json(edited)))
}

/// Gets one of the caller's own notes, at the version an edit of it names (C168)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes they are
/// * `segments` - The note's name
#[instrument(name = "api::my_note", skip_all, err(Debug))]
async fn my_note<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<MyNoteSegments>,
) -> Result<Json<StoredNote>, Failure> {
    // the note as it stands, or a 404 naming it
    let read = serves
        .service()
        .wide_note(WideOf::Mine, &segments.name, caller.asker())
        .await?;
    read.map(Json).ok_or_else(|| {
        Failure::new(
            ErrorCode::NotFound,
            format!("no note `{}` of your own", segments.name),
        )
    })
}

/// Reads one of the caller's own notes' history, newest first, a note taken out included (C168)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose own notes they are
/// * `segments` - The note's name
/// * `query` - Which page of the history to read: the newest, or the one older than a cursor
#[instrument(name = "api::my_note_history", skip_all, err(Debug))]
async fn my_note_history<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<MyNoteSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    let history = serves
        .service()
        .wide_note_history(WideOf::Mine, &segments.name, &query, caller.asker())
        .await?;
    Ok(Json(history))
}

/// Lists what a plan's merge left to promote or leave: its open items, or every item with
/// `?all=true` (C174)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
/// * `query` - Whether to list every item
#[instrument(name = "api::promotions", skip_all, err(Debug))]
async fn promotions<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
    Params(query): Params<PromotionsQuery>,
) -> Result<Json<PromotionListing>, Failure> {
    let plan = segments.name()?;
    let items = serves.service().promotions(&plan, query.all).await?;
    Ok(Json(PromotionListing { items }))
}

/// Promotes one of a plan's items to its project, or leaves one its merge listed: 200 if
/// promoted or left, 404 if the plan has no such item or it can't be left, 422 if the project's
/// copy would add a problem (C174)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The plan's project and name
/// * `request` - The item, and whether to leave it
#[instrument(name = "api::promote", skip_all, err(Debug))]
async fn promote<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(request): Body<Promote>,
) -> Result<(StatusCode, Json<Promoted>), Failure> {
    let plan = segments.name()?;
    let promoted = serves
        .service()
        .promote(&plan, request, &caller.author())
        .await?;
    let status = match &promoted {
        Promoted::Applied { .. } | Promoted::Left { .. } => StatusCode::OK,
        Promoted::Unknown { .. } => StatusCode::NOT_FOUND,
        Promoted::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(promoted)))
}

/// Lists a project's register entries: the features and issues its plans promoted (C174)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::registers", skip_all, err(Debug))]
async fn registers<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<RegisterListing>, Failure> {
    let entries = serves.service().registers(&segments.project).await?;
    Ok(Json(RegisterListing { entries }))
}

/// The status a note's edit answers with: 200 if written, 409 if stale, 422 if refused
///
/// # Arguments
///
/// * `edited` - What came of the edit
fn note_edited_status(edited: &NoteEdited) -> StatusCode {
    match edited {
        NoteEdited::Applied { .. } => StatusCode::OK,
        NoteEdited::Stale { .. } => StatusCode::CONFLICT,
        NoteEdited::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

/// The status a batch of note edits answers with: 200 if written, 409 if stale, 422 if refused
/// (C176)
///
/// # Arguments
///
/// * `edited` - What came of the batch
fn notes_edited_status(edited: &NotesEdited) -> StatusCode {
    match edited {
        NotesEdited::Applied { .. } => StatusCode::OK,
        NotesEdited::Stale { .. } => StatusCode::CONFLICT,
        NotesEdited::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

/// Reads one of a plan's own pages' history: who edited it, what the edit did and when, newest
/// first, a page taken out included
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name, and the page's path
/// * `query` - Which page of the history to read: the newest, or the one older than a cursor
#[instrument(name = "api::page_history", skip_all, err(Debug))]
async fn page_history<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PageSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    let plan = PlanName::new(segments.project, segments.plan)?;
    // none for a page never edited
    let history = serves
        .service()
        .page_history(&plan, &segments.path, &query)
        .await?;
    Ok(Json(history))
}

/// Lists a project's own pages, which every plan of it reads under its own, by path (C169)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::project_pages", skip_all, err(Debug))]
async fn project_pages<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<PageListing>, Failure> {
    // every page as it stands, each at the version an edit of it names, at the one revision a
    // project's pages are kept at
    let pages = serves.service().project_pages(&segments.project).await?;
    Ok(Json(PageListing {
        revision: PROJECT_PAGES_REVISION,
        pages,
        // a project's pages are promoted to, never from
        promote: Vec::new(),
    }))
}

/// Writes or takes out one of a project's own pages: 200 if written, 409 if stale, 422 if
/// refused, by the project or any plan of it (C169)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The project's name
/// * `edit` - The page to write or take out, with the version its writer read
#[instrument(name = "api::edit_project_page", skip_all, err(Debug))]
async fn edit_project_page<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Body(edit): Body<PageEdit>,
) -> Result<(StatusCode, Json<PageEdited>), Failure> {
    // checked against the project and every plan of it, under each plan's write lock
    let edited = serves
        .service()
        .edit_project_page(&segments.project, edit, &caller.author())
        .await?;
    let status = match edited {
        PageEdited::Applied { .. } => StatusCode::OK,
        PageEdited::Stale { .. } => StatusCode::CONFLICT,
        PageEdited::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(edited)))
}

/// Gets one of a project's own pages, at the version an edit of it names (C169)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name, and the page's path
#[instrument(name = "api::project_page", skip_all, err(Debug))]
async fn project_page<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectPageSegments>,
) -> Result<Json<StoredPage>, Failure> {
    // the page as it stands, or a 404 naming it
    let read = serves
        .service()
        .project_page(&segments.project, &segments.path)
        .await?;
    read.map(Json).ok_or_else(|| {
        Failure::new(
            ErrorCode::NotFound,
            format!(
                "no page `{}` in project `{}`",
                segments.path, segments.project
            ),
        )
    })
}

/// Reads one of a project's own pages' history: who edited it, what the edit did and when,
/// newest first, a page taken out included (C169)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name, and the page's path
/// * `query` - Which page of the history to read: the newest, or the one older than a cursor
#[instrument(name = "api::project_page_history", skip_all, err(Debug))]
async fn project_page_history<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectPageSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    // none for a page never edited
    let history = serves
        .service()
        .project_page_history(&segments.project, &segments.path, &query)
        .await?;
    Ok(Json(history))
}

/// Reads a node's history: who made each edit, what it changed and when, newest first, a node
/// removed included
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's project, plan and id
/// * `query` - Which page of the history to read: the newest, or the one older than a cursor
#[instrument(name = "api::node_history", skip_all, err(Debug))]
async fn node_history<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<NodeSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    let node = segments.name()?;
    // none for a node never edited since histories were kept
    let history = serves.service().node_history(&node, &query).await?;
    Ok(Json(history))
}

/// Reads a project's queue's history: who queued, moved or took off each entry, and when,
/// newest first
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
/// * `query` - Which page of the history to read: the newest, or the one older than a cursor
#[instrument(name = "api::queue_history", skip_all, err(Debug))]
async fn queue_history<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    // none for a queue never edited since histories were kept
    let history = serves
        .service()
        .queue_history(&segments.project, &query)
        .await?;
    Ok(Json(history))
}

/// Reads a page of one plan's queue's history, newest first
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
/// * `query` - Which page to read, by the cursor a page ended with, and how many edits it holds
#[instrument(name = "api::plan_queue_history", skip_all, err(Debug))]
async fn plan_queue_history<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    let plan = segments.name()?;
    // none for a plan whose queue was never edited since each plan had one
    let history = serves.service().plan_queue_history(&plan, &query).await?;
    Ok(Json(history))
}

/// Reads a page of a plan's writes, newest first, each with what it changed of each of its nodes
/// and pages (C140)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
/// * `query` - Which page to read, by the cursor a page ended with, and how many writes it holds
#[instrument(name = "api::plan_activity", skip_all, err(Debug))]
async fn plan_activity<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<ActivityPage>, Failure> {
    let plan = segments.name()?;
    // none for a plan never written since its activity was kept
    let activity = serves.service().plan_activity(&plan, &query).await?;
    Ok(Json(activity))
}

/// Counts a plan's node changes by day or by hour over a window of days in a time zone (C142)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
/// * `query` - What to count by, in which zone, over which days
#[instrument(name = "api::plan_activity_counts", skip_all, err(Debug))]
async fn plan_activity_counts<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
    Params(query): Params<CountsQuery>,
) -> Result<Json<ActivityCounts>, Failure> {
    let plan = segments.name()?;
    // a cell for each day or hour of the window, nothing counted in one with no write
    let counts = serves.service().plan_activity_counts(&plan, &query).await?;
    Ok(Json(counts))
}

/// Names the nodes of a plan a user added, and those they took to done, within a span of days in
/// a time zone (C183)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
/// * `query` - Whose writes, in which zone, over which days
#[instrument(name = "api::plan_activity_nodes", skip_all, err(Debug))]
async fn plan_activity_nodes<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
    Params(query): Params<WorkedQuery>,
) -> Result<Json<Worked>, Failure> {
    let plan = segments.name()?;
    // the nodes the span's writes by the user added or finished, in the plan's order
    let worked = serves.service().plan_worked(&plan, &query).await?;
    Ok(Json(worked))
}

/// Lists the work records of a project's nodes, by node, across its plans
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::work", skip_all, err(Debug))]
async fn work<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<Vec<WorkRecord>>, Failure> {
    // every record, refused if the project isn't registered
    let records = serves.service().work(&segments.project).await?;
    Ok(Json(records))
}

/// Gets one node's work record, or a 404 if it wasn't started
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's project, plan and id
#[instrument(name = "api::work_of", skip_all, err(Debug))]
async fn work_of<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<NodeSegments>,
) -> Result<Json<WorkRecord>, Failure> {
    // the node's full name keeps the rule names share
    let node = segments.name()?;
    // its record as it stands, or a 404 naming it
    match serves.service().work_of(&node).await? {
        Some(record) => Ok(Json(record)),
        None => Err(Failure::new(
            ErrorCode::NotFound,
            format!("node `{node}` has not been started"),
        )),
    }
}

/// Records a node's start: 200 if recorded, 409 if stale, 422 if the node is not in its plan
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The node's project, plan and id
/// * `start` - What the start read, and the version of the record it replaces
#[instrument(name = "api::start_work", skip_all, err(Debug))]
async fn start_work<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<NodeSegments>,
    Body(start): Body<StartWork>,
) -> Result<(StatusCode, Json<Started>), Failure> {
    let node = segments.name()?;
    // one row written, under the project's work lock
    let started = serves
        .service()
        .start_work(&node, start, &caller.author())
        .await?;
    let status = match started {
        Started::Recorded { .. } => StatusCode::OK,
        Started::Stale { .. } => StatusCode::CONFLICT,
        Started::NotInPlan { .. } => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(started)))
}

/// Adds a capture's SHAs to its node's record: 200 if added, 409 if the node was started again
/// since, 422 if it was never started
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The node's project, plan and id
/// * `add` - The start the capture was taken from, and what it read
#[instrument(name = "api::add_capture", skip_all, err(Debug))]
async fn add_capture<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<NodeSegments>,
    Body(add): Body<AddCapture>,
) -> Result<(StatusCode, Json<Captured>), Failure> {
    let node = segments.name()?;
    // one row written, under the project's work lock
    let captured = serves
        .service()
        .add_capture(&node, add, &caller.author())
        .await?;
    let status = match captured {
        Captured::Added { .. } | Captured::Replaced { .. } | Captured::Unchanged { .. } => {
            StatusCode::OK
        }
        Captured::Restarted { .. } => StatusCode::CONFLICT,
        Captured::NotStarted { .. } => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(captured)))
}

/// Lists a node's revisions, oldest first, each with its files but not their hunks
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's project, plan and id
#[instrument(name = "api::revisions", skip_all, err(Debug))]
async fn revisions<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<NodeSegments>,
) -> Result<Json<Vec<Revision>>, Failure> {
    let node = segments.name()?;
    // every revision, none for a node never captured
    let revisions = serves.service().revisions(&node).await?;
    Ok(Json(revisions))
}

/// Gets one of a node's revisions, or a 404 if it has none of that number
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's project, plan and id, and the revision's number
#[instrument(name = "api::node_revision", skip_all, err(Debug))]
async fn node_revision<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<RevisionSegments>,
) -> Result<Json<Revision>, Failure> {
    let node = segments.name()?;
    // the revision, or a 404 naming it
    match serves
        .service()
        .node_revision(&node, segments.revision)
        .await?
    {
        Some(revision) => Ok(Json(revision)),
        None => Err(Failure::new(
            ErrorCode::NotFound,
            format!("node `{node}` has no revision {}", segments.revision),
        )),
    }
}

/// Gets one file of a node's revision, its hunks and all, or a 404 if the revision doesn't list
/// it
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's project, plan and id, the revision's number and the file's path
#[instrument(name = "api::revision_file", skip_all, err(Debug))]
async fn revision_file<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<RevisionFileSegments>,
) -> Result<Json<FileDiff>, Failure> {
    let plan = PlanName::new(segments.project, segments.plan)?;
    let node = plan.node(segments.id)?;
    let (revision, path) = (segments.revision, segments.path);
    // the file, or a 404 naming it
    match serves
        .service()
        .revision_file(&node, revision, &path)
        .await?
    {
        Some(file) => Ok(Json(file)),
        None => Err(Failure::new(
            ErrorCode::NotFound,
            format!("revision {revision} of node `{node}` has no file `{path}`"),
        )),
    }
}

/// Lists a plan's comment threads, by number, each comment rendered
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::threads", skip_all, err(Debug))]
async fn threads<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
    Params(query): Params<PendingQuery>,
) -> Result<Json<Vec<Thread>>, Failure> {
    let plan = segments.name()?;
    // every thread on every node of it, none for a plan never commented on
    let threads = serves.service().threads(&plan, query.pending()).await?;
    Ok(Json(threads))
}

/// Lists one node's comment threads, by number, each comment rendered
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's project, plan and id
#[instrument(name = "api::node_threads", skip_all, err(Debug))]
async fn node_threads<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<NodeSegments>,
    Params(query): Params<PendingQuery>,
) -> Result<Json<Vec<Thread>>, Failure> {
    let node = segments.name()?;
    // every thread on it, none for a node never commented on
    let threads = serves
        .service()
        .node_threads(&node, query.pending())
        .await?;
    Ok(Json(threads))
}

/// Lists a node's decisions, by number, each plan rendered
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's project, plan and id
#[instrument(name = "api::node_decisions", skip_all, err(Debug))]
async fn node_decisions<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<NodeSegments>,
) -> Result<Json<Vec<Decision>>, Failure> {
    let node = segments.name()?;
    // none for a node no session decided on
    let decisions = serves.service().node_decisions(&node).await?;
    Ok(Json(decisions))
}

/// Keeps a node's decisions, each by the call that asked: 200 if kept, 422 if the node isn't
/// in its plan
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The node's project, plan and id
/// * `record` - The decisions a hook read from a session's transcript
#[instrument(name = "api::record_decisions", skip_all, err(Debug))]
async fn record_decisions<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<NodeSegments>,
    Body(record): Body<RecordDecisions>,
) -> Result<(StatusCode, Json<DecisionsRecorded>), Failure> {
    let node = segments.name()?;
    // under the project's decisions' lock, told to the change stream if anything was new
    let recorded = serves
        .service()
        .record_decisions(&node, record, &caller.author())
        .await?;
    let status = match recorded {
        DecisionsRecorded::Recorded { .. } => StatusCode::OK,
        DecisionsRecorded::NotInPlan { .. } => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(recorded)))
}

/// Starts a thread on a node or one of its lines: 200 if kept, 422 if the node isn't in its
/// plan or the line isn't in its revisions
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The node's project, plan and id
/// * `new` - What the thread is on, and its first comment's body
#[instrument(name = "api::start_thread", skip_all, err(Debug))]
async fn start_thread<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<NodeSegments>,
    Body(new): Body<NewThread>,
) -> Result<(StatusCode, Json<Commented>), Failure> {
    let node = segments.name()?;
    // one row written, under the project's comment lock
    let commented = serves
        .service()
        .start_thread(&node, new, &caller.author())
        .await?;
    Ok((commented_status(&commented), Json(commented)))
}

/// Gets one comment thread of a plan, or a 404 if no thread starts at that number
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name, and the thread's number
#[instrument(name = "api::thread", skip_all, err(Debug))]
async fn thread<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ThreadSegments>,
    Params(query): Params<PendingQuery>,
) -> Result<Json<Thread>, Failure> {
    let plan = segments.name()?;
    // the thread, or a 404 naming it
    let read = serves
        .service()
        .thread(&plan, segments.thread, query.pending());
    match read.await? {
        Some(thread) => Ok(Json(thread)),
        None => Err(Failure::new(
            ErrorCode::NotFound,
            format!("`{plan}` has no comment thread {}", segments.thread),
        )),
    }
}

/// Replies in a thread: 200 if kept, 422 if no thread starts at that number
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The plan's project and name, and the thread's number
/// * `reply` - The reply's body
#[instrument(name = "api::reply", skip_all, err(Debug))]
async fn reply<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ThreadSegments>,
    Body(reply): Body<NewReply>,
) -> Result<(StatusCode, Json<Commented>), Failure> {
    let plan = segments.name()?;
    // one row written, under the project's comment lock
    let commented = serves
        .service()
        .reply(&plan, segments.thread, reply, &caller.author())
        .await?;
    Ok((commented_status(&commented), Json(commented)))
}

/// Marks a thread open or resolved: 200 if marked, 409 if stale, 422 if no thread starts at
/// that number
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The plan's project and name, and the thread's number
/// * `mark` - The state to mark it, and the version it was marked against
#[instrument(name = "api::mark_thread", skip_all, err(Debug))]
async fn mark_thread<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ThreadSegments>,
    Body(mark): Body<MarkThread>,
) -> Result<(StatusCode, Json<Marked>), Failure> {
    let plan = segments.name()?;
    // the thread's first row written again, under the project's comment lock
    let marked = serves
        .service()
        .mark_thread(&plan, segments.thread, mark, &caller.author())
        .await?;
    let status = match marked {
        Marked::Marked { .. } => StatusCode::OK,
        Marked::Stale { .. } => StatusCode::CONFLICT,
        Marked::NoThread { .. } | Marked::Pending { .. } => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(marked)))
}

/// Gets a node's open review, or `null` if it has none
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The node's project, plan and id
#[instrument(name = "api::node_review", skip_all, err(Debug))]
async fn node_review<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<NodeSegments>,
) -> Result<Json<Option<Review>>, Failure> {
    let node = segments.name()?;
    // the review still being written, if one is
    let review = serves.service().node_review(&node).await?;
    Ok(Json(review))
}

/// Submits a node's open review or discards it: 200 if marked, 409 if stale, 422 if the node
/// has no open review
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The node's project, plan and id
/// * `mark` - Whether it is submitted or discarded, and the version it was marked against
#[instrument(name = "api::mark_review", skip_all, err(Debug))]
async fn mark_review<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<NodeSegments>,
    Body(mark): Body<MarkReview>,
) -> Result<(StatusCode, Json<Reviewed>), Failure> {
    let node = segments.name()?;
    // the review's row written again, under the project's comment lock
    let reviewed = serves
        .service()
        .mark_review(&node, mark, &caller.author())
        .await?;
    let status = match reviewed {
        Reviewed::Marked { .. } => StatusCode::OK,
        Reviewed::Stale { .. } => StatusCode::CONFLICT,
        Reviewed::NoReview { .. } => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(reviewed)))
}

/// Resolves a thread by hand, a revision linked to it: 200 if resolved, 409 if stale, 422 if no
/// thread starts at that number or the revision isn't stored
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the write names as its author
/// * `segments` - The plan's project and name, and the thread's number
/// * `resolve` - The revision that answered it, and the version it was resolved against
#[instrument(name = "api::resolve_thread", skip_all, err(Debug))]
async fn resolve_thread<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ThreadSegments>,
    Body(resolve): Body<ResolveThread>,
) -> Result<(StatusCode, Json<Resolved>), Failure> {
    let plan = segments.name()?;
    // the thread's first row written again, under the project's comment lock
    let resolved = serves
        .service()
        .resolve_thread(&plan, segments.thread, resolve, &caller.author())
        .await?;
    let status = match resolved {
        Resolved::Resolved { .. } => StatusCode::OK,
        Resolved::Stale { .. } => StatusCode::CONFLICT,
        Resolved::NoThread { .. } | Resolved::NoRevision { .. } | Resolved::Pending { .. } => {
            StatusCode::UNPROCESSABLE_ENTITY
        }
    };
    Ok((status, Json(resolved)))
}

/// Lists every loop, by pane
///
/// # Arguments
///
/// * `serves` - The service
#[instrument(name = "api::loops", skip_all, err(Debug))]
async fn loops<S: Serves>(State(serves): State<S>) -> Result<Json<Vec<Loop>>, Failure> {
    // every loop of every project, none before any starts
    let loops = serves.service().loops().await?;
    Ok(Json(loops))
}

/// Lists the loops feeding one project, by pane
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::project_loops", skip_all, err(Debug))]
async fn project_loops<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<Vec<Loop>>, Failure> {
    // refused if the project isn't registered
    let loops = serves.service().project_loops(&segments.project).await?;
    Ok(Json(loops))
}

/// Reads a page of one project's loops' and sessions' history: who started, stopped or handed
/// off each loop, what each took and let go of, and who attached each session and acted on it,
/// newest first
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
/// * `query` - Which page of the history to read: the newest, or the one older than a cursor
#[instrument(name = "api::loop_history", skip_all, err(Debug))]
async fn loop_history<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    // refused if the project isn't registered
    let history = serves
        .service()
        .loop_history(&segments.project, &query)
        .await?;
    Ok(Json(history))
}

/// Changes a pane's loop: 200 if written or joined, 409 if the pane's loop is busy, another loop
/// or pane holds the node or the loop acted on the node's end already, 422 if the pane has no
/// loop, the node isn't the loop's, its plan's or any loop's member, or the group is wider than
/// the loop
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the loop and its history name as making the change
/// * `edit` - The pane, and the change to its loop
#[instrument(name = "api::edit_loop", skip_all, err(Debug))]
async fn edit_loop<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Body(edit): Body<EditLoop>,
) -> Result<(StatusCode, Json<LoopEdited>), Failure> {
    // one row written, under the loops' lock
    let edited = serves.service().edit_loop(edit, &caller.author()).await?;
    let status = match edited {
        LoopEdited::Started { .. }
        | LoopEdited::Resumed { .. }
        | LoopEdited::Edited { .. }
        | LoopEdited::Stopped { .. }
        | LoopEdited::Joined { .. } => StatusCode::OK,
        LoopEdited::Busy { .. } | LoopEdited::Held { .. } | LoopEdited::ActedAlready { .. } => {
            StatusCode::CONFLICT
        }
        LoopEdited::NoLoop { .. }
        | LoopEdited::NotInLoop { .. }
        | LoopEdited::NotInPlan { .. }
        | LoopEdited::NotMember { .. }
        | LoopEdited::NotHeld { .. }
        | LoopEdited::TooWide { .. } => StatusCode::UNPROCESSABLE_ENTITY,
    };
    Ok((status, Json(edited)))
}

/// The status a comment's outcome answers with: 200 if kept, else 422
///
/// # Arguments
///
/// * `commented` - What came of the comment
fn commented_status(commented: &Commented) -> StatusCode {
    match commented {
        Commented::Added { .. } => StatusCode::OK,
        Commented::NotInPlan { .. } | Commented::NoLine { .. } | Commented::NoThread { .. } => {
            StatusCode::UNPROCESSABLE_ENTITY
        }
    }
}

/// Attaches a runner's session, or attaches it again with what it holds
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the session names as attaching it
/// * `attach` - The runner's pane, project, host and checkout, and what it holds already
#[instrument(name = "api::attach_session", skip_all, err(Debug))]
async fn attach_session<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Body(attach): Body<Attach>,
) -> Result<Json<Session>, Failure> {
    // refused for a pane that isn't a runner's, or a project or plan that isn't there
    let session = serves
        .service()
        .attach_session(attach, &caller.author())
        .await?;
    Ok(Json(session))
}

/// A session's transcript after the entries read already, 404 if no runner attached it
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The session's id
/// * `query` - How many of its entries were read already
#[instrument(name = "api::session_transcript", skip_all, err(Debug))]
async fn session_transcript<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<SessionSegments>,
    Params(query): Params<AfterQuery>,
) -> Result<Json<Transcript>, Failure> {
    // as far back as it keeps
    let transcript = serves
        .service()
        .session_transcript(&segments.session, query.after)
        .await?;
    Ok(Json(transcript))
}

/// Takes a runner's report, 404 if this service doesn't know its session, so it attaches again
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The session's id
/// * `report` - Its entries since its last report, and where it stands now
#[instrument(name = "api::report_session", skip_all, err(Debug))]
async fn report_session<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<SessionSegments>,
    Body(report): Body<Report>,
) -> Result<Json<Session>, Failure> {
    // kept in memory, and told to the change stream
    let session = serves
        .service()
        .report_session(&segments.session, report)
        .await?;
    Ok(Json(session))
}

/// Lets go of a runner's session, as its runner does when it stops
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the session's history names as letting go of it
/// * `segments` - The session's id
#[instrument(name = "api::detach_session", skip_all, err(Debug))]
async fn detach_session<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<SessionSegments>,
) -> Result<Json<Session>, Failure> {
    // kept to read, given no more orders
    let session = serves
        .service()
        .detach_session(&segments.session, &caller.author())
        .await?;
    Ok(Json(session))
}

/// The orders for a runner after the last it read, waiting a while for one if none is there
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The session's id
/// * `query` - The last order read, and how long to wait
#[instrument(name = "api::session_orders", skip_all, err(Debug))]
async fn session_orders<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<SessionSegments>,
    Params(query): Params<OrdersQuery>,
) -> Result<Json<Vec<Ordered>>, Failure> {
    // held open until an order comes, or the wait ends with none
    let wait = std::time::Duration::from_millis(query.wait);
    let orders = serves
        .service()
        .session_orders(&segments.session, query.after, wait)
        .await?;
    Ok(Json(orders))
}

/// Does what the app asks of a runner's session: 200 if the runner was told or its loop
/// changed, 409 if no such prompt waits, Claude isn't waiting for a reply, the runner is gone, or
/// the session is a terminal's
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom an order and the session's history name as asking
/// * `segments` - The session's id
/// * `act` - What is asked of it
#[instrument(name = "api::act_on_session", skip_all, err(Debug))]
async fn act_on_session<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<SessionSegments>,
    Body(act): Body<SessionAct>,
) -> Result<(StatusCode, Json<SessionActed>), Failure> {
    // a loop changed as its pane's would be, or an order queued for the runner
    let acted = serves
        .service()
        .act_on_session(&segments.session, act, &caller.author())
        .await?;
    let status = match acted {
        SessionActed::Ordered { .. } | SessionActed::Looped { .. } => StatusCode::OK,
        SessionActed::NoPrompt { .. }
        | SessionActed::NotWaiting { .. }
        | SessionActed::Gone { .. }
        | SessionActed::InTerminal { .. } => StatusCode::CONFLICT,
    };
    Ok((status, Json(acted)))
}

/// Lists the sessions of runners taking nodes from a project
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::project_sessions", skip_all, err(Debug))]
async fn project_sessions<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<Vec<Session>>, Failure> {
    // refused if the project isn't registered
    let sessions = serves.service().project_sessions(&segments.project).await?;
    Ok(Json(sessions))
}

/// Opens a test run, or opens it again with what its client holds
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the run names as starting it
/// * `open` - The run's id, project, node, host, checkout and command, and what it holds
#[instrument(name = "api::open_test_run", skip_all, err(Debug))]
async fn open_test_run<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Body(open): Body<OpenRun>,
) -> Result<Json<TestRun>, Failure> {
    // refused for a bad id, or a project, plan or node that isn't there
    let run = serves
        .service()
        .open_test_run(open, &caller.author())
        .await?;
    Ok(Json(run))
}

/// A test run as it stands, each failure with its output, 404 if this service doesn't hold it
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The run's id
#[instrument(name = "api::test_run", skip_all, err(Debug))]
async fn test_run<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<TestRunSegments>,
) -> Result<Json<TestRun>, Failure> {
    // gone if its client went silent
    let run = serves.service().test_run(&segments.run).await?;
    Ok(Json(run))
}

/// Takes a test run's report, 404 if this service doesn't hold the run, so its client opens it
/// again
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The run's id
/// * `report` - Where the run and its binaries stand, and the failures since its last report
#[instrument(name = "api::report_test_run", skip_all, err(Debug))]
async fn report_test_run<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<TestRunSegments>,
    Body(report): Body<RunReport>,
) -> Result<Json<TestRun>, Failure> {
    // kept in memory, and told to the change stream
    let run = serves
        .service()
        .report_test_run(&segments.run, report)
        .await?;
    Ok(Json(run))
}

/// Lists a project's test runs, newest first, each failure's output left out
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
#[instrument(name = "api::project_test_runs", skip_all, err(Debug))]
async fn project_test_runs<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
) -> Result<Json<Vec<TestRun>>, Failure> {
    // refused if the project isn't registered
    let runs = serves
        .service()
        .project_test_runs(&segments.project)
        .await?;
    Ok(Json(runs))
}

/// The segments of a route under one commit of a project's code
#[derive(Deserialize)]
struct CommitSegments {
    /// The project whose code it is
    project: String,
    /// The commit's full id
    commit: String,
}

/// Which of a commit's blobs a project's code lacks items for, and whether it keeps the commit
/// (C186)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
/// * `lacks` - The walker's version, the commit and its blobs
#[instrument(name = "api::code_lacks", skip_all, err(Debug))]
async fn code_lacks<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
    Body(lacks): Body<CodeLacks>,
) -> Result<Json<CodeLacking>, Failure> {
    let lacking = serves
        .service()
        .code_lacks(&segments.project, &lacks)
        .await?;
    Ok(Json(lacking))
}

/// Keeps blobs of a project's code, each with its text and items
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
/// * `add` - The walker's version and the blobs
#[instrument(name = "api::add_code_blobs", skip_all, err(Debug))]
async fn add_code_blobs<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
    Body(add): Body<AddCodeBlobs>,
) -> Result<Json<CodeBlobsAdded>, Failure> {
    let added = serves
        .service()
        .add_code_blobs(&segments.project, &add)
        .await?;
    Ok(Json(added))
}

/// Keeps a commit of a project's code once every blob it names is kept, and makes it its
/// branch's newest
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the commit names as who ingested it
/// * `segments` - The project's name
/// * `add` - The commit's code and its branch
#[instrument(name = "api::add_code_commit", skip_all, err(Debug))]
async fn add_code_commit<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Body(add): Body<AddCodeCommit>,
) -> Result<Json<CodeCommitAdded>, Failure> {
    let added = serves
        .service()
        .add_code_commit(&segments.project, add, &caller.author())
        .await?;
    Ok(Json(added))
}

/// One ingested commit of a project's code, or `null` if it isn't ingested
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name and the commit's id
#[instrument(name = "api::code_commit", skip_all, err(Debug))]
async fn code_commit<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<CommitSegments>,
) -> Result<Json<Option<StoredCommit>>, Failure> {
    let commit = serves
        .service()
        .code_commit(&segments.project, &segments.commit)
        .await?;
    Ok(Json(commit))
}

/// One file's items at an ingested commit
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name and the commit's id
/// * `query` - The file's path
#[instrument(name = "api::code_items", skip_all, err(Debug))]
async fn code_items<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<CommitSegments>,
    Params(query): Params<CodeItemsQuery>,
) -> Result<Json<CodeFileItems>, Failure> {
    let items = serves
        .service()
        .code_items(&segments.project, &segments.commit, &query.path)
        .await?;
    Ok(Json(items))
}

/// One item's source at an ingested commit, or its whole file's
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name and the commit's id
/// * `query` - The file's path, and the item's name if one is asked for
#[instrument(name = "api::code_source", skip_all, err(Debug))]
async fn code_source<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<CommitSegments>,
    Params(query): Params<CodeSourceQuery>,
) -> Result<Json<CodeSource>, Failure> {
    let source = serves
        .service()
        .code_source(
            &segments.project,
            &segments.commit,
            &query.path,
            query.name.as_deref(),
        )
        .await?;
    Ok(Json(source))
}

/// Which of a commit's edge sets a project lacks, and whether it keeps the commit's edges (C192)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
/// * `lacks` - The resolver's version, the commit and its sets' ids
#[instrument(name = "api::code_edges_lacks", skip_all, err(Debug))]
async fn code_edges_lacks<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
    Body(lacks): Body<EdgesLacks>,
) -> Result<Json<EdgesLacking>, Failure> {
    let lacking = serves
        .service()
        .code_edges_lacks(&segments.project, &lacks)
        .await?;
    Ok(Json(lacking))
}

/// Keeps edge sets of a project's code, each one file's edges out at a commit (C192)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
/// * `add` - The resolver's version and the sets
#[instrument(name = "api::add_edge_sets", skip_all, err(Debug))]
async fn add_edge_sets<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
    Body(add): Body<AddEdgeSets>,
) -> Result<Json<EdgeSetsAdded>, Failure> {
    let added = serves
        .service()
        .add_edge_sets(&segments.project, &add)
        .await?;
    Ok(Json(added))
}

/// Keeps an ingested commit's edges, once every set they name is kept (C192), then its tests'
/// reach in a task of its own, after it answers (C195)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name and the commit's id
/// * `edges` - The resolver's version and each file's set
#[instrument(name = "api::put_commit_edges", skip_all, err(Debug))]
async fn put_commit_edges<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<CommitSegments>,
    Body(edges): Body<CommitEdges>,
) -> Result<Json<CommitEdgesAdded>, Failure> {
    let added = serves
        .service()
        .put_commit_edges(&segments.project, &segments.commit, &edges)
        .await?;
    // its tests' reach kept in a task of its own, counted pending before this answers, so the
    // ingest waits on none of it (C195)
    let pending = serves.service().reach_pending();
    let keeping = async move {
        let _pending = pending;
        // a failure is in the keep's own span, and the reach is walked again as it is read
        let _ = serves
            .service()
            .keep_reach(&segments.project, &segments.commit)
            .await;
    };
    tokio::spawn(keeping.in_current_span());
    Ok(Json(added))
}

/// Keeps a commit's coverage map, as `reef test --map` made it, letting go of the map its
/// branch kept before (C196)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the map names as who kept it
/// * `segments` - The project's name and the commit's id
/// * `map` - The map
#[instrument(name = "api::put_commit_coverage", skip_all, err(Debug))]
async fn put_commit_coverage<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<CommitSegments>,
    Body(map): Body<CoverageMap>,
) -> Result<Json<CoverageKept>, Failure> {
    let kept = serves
        .service()
        .keep_coverage(&segments.project, &segments.commit, &map, &caller.author())
        .await?;
    Ok(Json(kept))
}

/// A commit's coverage map, or `null` if none is kept (C196)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name and the commit's id
#[instrument(name = "api::commit_coverage", skip_all, err(Debug))]
async fn commit_coverage<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<CommitSegments>,
) -> Result<Json<Option<KeptCoverage>>, Failure> {
    let kept = serves
        .service()
        .commit_coverage(&segments.project, &segments.commit)
        .await?;
    Ok(Json(kept))
}

/// The tests that reach any of a set of items at an ingested commit, by its tests' reach, with
/// every test fn of the commit, or `null` if it isn't ingested (C197)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name and the commit's id
/// * `query` - The items
#[instrument(name = "api::commit_reaching", skip_all, err(Debug))]
async fn commit_reaching<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<CommitSegments>,
    Body(query): Body<ReachingQuery>,
) -> Result<Json<Option<TestsReaching>>, Failure> {
    let reaching = serves
        .service()
        .tests_reaching(&segments.project, &segments.commit, &query)
        .await?;
    Ok(Json(reaching))
}

/// The maps that stand for a commit, its own else its branches' newest, as
/// `reef test --affected` reads them (C197)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
/// * `query` - The commit and its branches
#[instrument(name = "api::code_maps", skip_all, err(Debug))]
async fn code_maps<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
    Body(query): Body<MapsQuery>,
) -> Result<Json<CodeMaps>, Failure> {
    let maps = serves
        .service()
        .code_maps(&segments.project, &query)
        .await?;
    Ok(Json(maps))
}

/// An item's edges both ways at an ingested commit, or its file's module's (C192)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name and the commit's id
/// * `query` - The item's file's path, and its name if one is asked for
#[instrument(name = "api::item_edges", skip_all, err(Debug))]
async fn item_edges<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<CommitSegments>,
    Params(query): Params<ItemEdgesQuery>,
) -> Result<Json<ItemEdges>, Failure> {
    let edges = serves
        .service()
        .item_edges(
            &segments.project,
            &segments.commit,
            &query.path,
            query.name.as_deref(),
        )
        .await?;
    Ok(Json(edges))
}

/// The newest commit ingested on the branch a plan follows, or `null` if none is
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
#[instrument(name = "api::plan_code", skip_all, err(Debug))]
async fn plan_code<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
) -> Result<Json<Option<CodeHead>>, Failure> {
    let plan = segments.name()?;
    let head = serves.service().plan_code(&plan).await?;
    Ok(Json(head))
}

/// Puts one of a plan's pages' or repo docs' sections' ties, as the writer's checkout stamped
/// them (C187)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the stamps name
/// * `segments` - The plan's project and name
/// * `put` - The page's or doc's sections and their ties
#[instrument(name = "api::put_plan_ties", skip_all, err(Debug))]
async fn put_plan_ties<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<PlanSegments>,
    Body(put): Body<TiesPut>,
) -> Result<Json<TiesStamped>, Failure> {
    let plan = segments.name()?;
    let stamped = serves
        .service()
        .put_ties(PagesOf::Plan(&plan), put, &caller.author())
        .await?;
    Ok(Json(stamped))
}

/// The stamped sections of a plan's pages and repo docs, or of one (C187)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The plan's project and name
/// * `query` - The one page's or doc's path, if one is named
#[instrument(name = "api::plan_ties", skip_all, err(Debug))]
async fn plan_ties<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<PlanSegments>,
    Params(query): Params<TiesQuery>,
) -> Result<Json<Vec<StoredTies>>, Failure> {
    let plan = segments.name()?;
    let ties = serves
        .service()
        .ties(PagesOf::Plan(&plan), query.path.as_deref())
        .await?;
    Ok(Json(ties))
}

/// Puts one of a project's own pages' sections' ties, as the writer's checkout stamped them
/// (C187)
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whom the stamps name
/// * `segments` - The project's name
/// * `put` - The page's sections and their ties
#[instrument(name = "api::put_project_ties", skip_all, err(Debug))]
async fn put_project_ties<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(segments): Segments<ProjectSegments>,
    Body(put): Body<TiesPut>,
) -> Result<Json<TiesStamped>, Failure> {
    let stamped = serves
        .service()
        .put_ties(PagesOf::Project(&segments.project), put, &caller.author())
        .await?;
    Ok(Json(stamped))
}

/// The stamped sections of a project's own pages, or of one (C187)
///
/// # Arguments
///
/// * `serves` - The service
/// * `segments` - The project's name
/// * `query` - The one page's path, if one is named
#[instrument(name = "api::project_ties", skip_all, err(Debug))]
async fn project_ties<S: Serves>(
    State(serves): State<S>,
    Segments(segments): Segments<ProjectSegments>,
    Params(query): Params<TiesQuery>,
) -> Result<Json<Vec<StoredTies>>, Failure> {
    let ties = serves
        .service()
        .ties(PagesOf::Project(&segments.project), query.path.as_deref())
        .await?;
    Ok(Json(ties))
}

/// Follows the change stream: one server-sent event a change, from now on
///
/// The follower subscribes before the answer starts, so no change made after the request is
/// missed. One that falls behind is sent a `missed` change saying how many it lost. A change for
/// one user alone, such as their own notes', is sent only to a follower signed in as them.
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, and the token the stream ends with
/// * `query` - The project, and the plan within it, to narrow the stream to
#[instrument(name = "api::changes", skip_all, err(Debug))]
async fn changes<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Params(query): Params<ChangesQuery>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Failure> {
    // a plan is named within its project
    if query.plan.is_some() && query.project.is_none() {
        return Err(Failure::new(
            ErrorCode::BadRequest,
            "`plan` narrows the change stream within a `project`: name the project too",
        ));
    }
    // subscribe now, so every change after this request is sent
    let receiver = serves.service().changes();
    // whom it follows as, whose own changes alone it hears of (C173)
    let user = caller.user.as_ref().map(|user| user.name.clone());
    let stream = BroadcastStream::new(receiver).filter_map(move |received| {
        // a follower that fell behind is told how many changes it missed
        let change = match received {
            Ok(change) => change,
            Err(BroadcastStreamRecvError::Lagged(count)) => Change::Missed { count },
        };
        // a change for one user alone is that user's to hear of
        let theirs = change
            .user()
            .is_none_or(|named| user.as_deref() == Some(named));
        // only the changes it asked for, each an event named by its kind
        (theirs && query.follows(&change)).then(|| Ok(event(&change)))
    });
    // it ends once the token it was opened with signs nobody in
    let token = caller.token;
    let ended = async move {
        match token {
            Some(token) => serves.service().signed_out(token).await,
            None => std::future::pending().await,
        }
    };
    let stream = futures_util::StreamExt::take_until(stream, Box::pin(ended));
    // a comment now and then keeps a quiet stream's connection open
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// A change as a server-sent event: named by its kind, its data the change as JSON
///
/// # Arguments
///
/// * `change` - The change
fn event(change: &Change) -> Event {
    // a change is plain data, so this can't fail; if it did, the stream says so in a comment
    match Event::default().event(change.kind()).json_data(change) {
        Ok(event) => event,
        Err(error) => Event::default().comment(format!("a change could not be sent: {error}")),
    }
}

/// Issues a token for a user's name and password: 201, or 401 if no user has that name and
/// password
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, and from where
/// * `request` - The name, the password and what the token is for
#[instrument(name = "api::issue_token", skip_all, err(Debug))]
async fn issue_token<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Body(request): Body<SignIn>,
) -> Result<(StatusCode, Json<IssuedToken>), Failure> {
    // a terminal's token, labelled as it asked, slowed by the failures from where it came
    let label = request.label.as_deref().unwrap_or("reef");
    let issued = serves
        .service()
        .sign_in(
            request.name.trim(),
            &request.password,
            TokenKind::Cli,
            label,
            caller.address,
        )
        .await?;
    // the same words for a name no user has and a wrong password
    match issued {
        Some(issued) => Ok((StatusCode::CREATED, Json(issued))),
        None => Err(Failure::new(
            ErrorCode::Unauthorized,
            "that name and password don't match a user of reef",
        )),
    }
}

/// Revokes the token the caller sent: 200, or 401 if it sent none
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, and the token it sent
#[instrument(name = "api::revoke_current", skip_all, err(Debug))]
async fn revoke_current<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
) -> Result<Json<SignedOut>, Failure> {
    // a caller that sent no token has nothing to revoke
    let Some(token) = caller.token else {
        return Err(Failure::new(
            ErrorCode::Unauthorized,
            "no token was sent, so none was revoked",
        ));
    };
    let revoked = serves.service().sign_out(&token).await?;
    Ok(Json(SignedOut { revoked }))
}

/// Says the build of the `reef` the service hands its users, to anyone, or 404 if it hands them
/// none
///
/// # Arguments
///
/// * `serves` - The service
#[instrument(name = "api::client", skip_all, err(Debug))]
async fn client<S: Serves>(State(serves): State<S>) -> Result<Json<Build>, Failure> {
    // the build it found as it opened, which a release never changes
    match serves.service().served_client() {
        Some(served) => Ok(Json(served.build.clone())),
        None => Err(no_client()),
    }
}

/// Sends the `reef` the service hands its users, to anyone, or 404 if it hands them none
///
/// # Arguments
///
/// * `serves` - The service
#[instrument(name = "api::client_binary", skip_all, err(Debug))]
async fn client_binary<S: Serves>(State(serves): State<S>) -> Result<Response, Failure> {
    let Some(served) = serves.service().served_client() else {
        return Err(no_client());
    };
    // the whole file, which is a release's and so never changes under it
    let bytes = tokio::fs::read(&served.path).await.map_err(|error| {
        Failure::new(
            ErrorCode::Internal,
            format!("reading the client at {}: {error}", served.path.display()),
        )
    })?;
    // and only the file that said its build, never one put there since
    if bytes.len() as u64 != served.size {
        return Err(Failure::new(
            ErrorCode::Internal,
            format!(
                "the client at {} changed since this server started: restart it",
                served.path.display()
            ),
        ));
    }
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        ),
        (header::CONTENT_LENGTH, HeaderValue::from(bytes.len())),
        (
            header::CONTENT_DISPOSITION,
            HeaderValue::from_static("attachment; filename=\"reef\""),
        ),
    ];
    Ok((headers, bytes).into_response())
}

/// The failure a client route answers with when the service hands its users no `reef`
fn no_client() -> Failure {
    Failure::new(
        ErrorCode::NotFound,
        "this server hands its users no `reef`: its release has no stamped client, and \
         `[client] reef` names none",
    )
}

/// Says who the service takes the caller for, and that it asks every caller to sign in
///
/// # Arguments
///
/// * `caller` - Who is calling
#[instrument(name = "api::me", skip_all, err(Debug))]
async fn me(caller: Caller) -> Result<Json<Me>, Failure> {
    // the user the caller's token signs in, as the guard found, on a server that always asks
    Ok(Json(Me {
        user: caller.user,
        required: true,
    }))
}

/// Lists every user, by name, to an admin: none while there are none, and 401 or 403 otherwise
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
#[instrument(name = "api::users", skip_all, err(Debug))]
async fn users<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
) -> Result<Json<Vec<User>>, Failure> {
    // judged by who is calling, from where
    let asker = caller.asker();
    Ok(Json(serves.service().users(asker).await?))
}

/// Reads a page of the log of acts on reef's users, newest first: 401 or 403 unless an admin
/// asks
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, from where
/// * `query` - Which page of the log to read: the newest, or the one older than a cursor
#[instrument(name = "api::user_history", skip_all, err(Debug))]
async fn user_history<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Params(query): Params<HistoryQuery>,
) -> Result<Json<HistoryPage>, Failure> {
    // judged by who is calling, as listing the users is
    let asker = caller.asker();
    Ok(Json(serves.service().user_history(asker, &query).await?))
}

/// Adds a user: 201, 409 if the name is taken, and 401 or 403 unless an admin asks, or the
/// first user is added from the service's own host
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `new` - The new user, with their password
#[instrument(name = "api::add_user", skip_all, err(Debug))]
async fn add_user<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Body(new): Body<NewUser>,
) -> Result<(StatusCode, Json<UserAdded>), Failure> {
    // judged by who is calling, from where
    let asker = caller.asker();
    let added = serves.service().add_user(new, asker).await?;
    let status = match added {
        UserAdded::Added(_) => StatusCode::CREATED,
        UserAdded::NameTaken => StatusCode::CONFLICT,
    };
    Ok((status, Json(added)))
}

/// A token's path segments
#[derive(Debug, Deserialize)]
struct TokenSegments {
    /// The token's id, as a listing shows it
    id: String,
}

/// A user's path segments
#[derive(Debug, Deserialize)]
struct UserSegments {
    /// The user's name
    name: String,
}

/// The `user` query of a listing of tokens: whose, if not the caller's own
#[derive(Debug, Default, Deserialize)]
struct TokensQuery {
    /// The user whose tokens to list
    #[serde(default)]
    user: Option<String>,
}

/// Lists the caller's tokens, or the ones of the user an admin names, the one sent marked
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, and the token it sent
/// * `query` - Whose tokens, if not the caller's
#[instrument(name = "api::tokens", skip_all, err(Debug))]
async fn tokens<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Params(query): Params<TokensQuery>,
) -> Result<Json<Vec<TokenInfo>>, Failure> {
    let asker = caller.asker();
    let listed = serves
        .service()
        .tokens(asker, query.user.as_deref())
        .await?;
    Ok(Json(listed))
}

/// Revokes a token by its id: 200, or 404 unless it is the caller's, or any to an admin
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `id` - The token's id, as a listing shows it
#[instrument(name = "api::revoke_token", skip_all, err(Debug))]
async fn revoke_token<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(TokenSegments { id }): Segments<TokenSegments>,
) -> Result<Json<SignedOut>, Failure> {
    // one the caller may not see is answered as one that isn't there
    let revoked = serves.service().revoke_token(caller.asker(), &id).await?;
    match revoked {
        true => Ok(Json(SignedOut { revoked })),
        false => Err(Failure::new(
            ErrorCode::NotFound,
            format!("no token of yours has the id `{id}`: `reef token ls` lists them"),
        )),
    }
}

/// Removes a user and their tokens: 200, 404 if no user has the name, 409 if they are the last
/// admin, and 401 or 403 unless an admin asks
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling
/// * `name` - The user's name
#[instrument(name = "api::remove_user", skip_all, err(Debug))]
async fn remove_user<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(UserSegments { name }): Segments<UserSegments>,
) -> Result<(StatusCode, Json<UserRemoved>), Failure> {
    let removed = serves.service().remove_user(caller.asker(), &name).await?;
    let status = match removed {
        UserRemoved::Removed { .. } => StatusCode::OK,
        UserRemoved::NoSuchUser => StatusCode::NOT_FOUND,
        UserRemoved::LastAdmin => StatusCode::CONFLICT,
    };
    Ok((status, Json(removed)))
}

/// Changes a user's password: the caller's own with their current one, or another's by an
/// admin, which revokes that user's tokens
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, and from where
/// * `name` - The user whose password it is
/// * `change` - The current password, for the caller's own, and the new one
#[instrument(name = "api::change_password", skip_all, err(Debug))]
async fn change_password<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Segments(UserSegments { name }): Segments<UserSegments>,
    Body(change): Body<PasswordChange>,
) -> Result<Json<PasswordChanged>, Failure> {
    let changed = serves
        .service()
        .change_password(caller.asker(), &name, change)
        .await?;
    Ok(Json(changed))
}

/// Lists every preference the caller set, their own and each override, and every one set for
/// everyone working a project or a plan
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose preferences they are
#[instrument(name = "api::preferences", skip_all, err(Debug))]
async fn preferences<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
) -> Result<Json<Preferences>, Failure> {
    let preferences = serves.service().preferences(caller.asker()).await?;
    Ok(Json(preferences))
}

/// Sets one of the caller's preferences, or clears it, or as an admin one for everyone working a
/// project or a plan
///
/// # Arguments
///
/// * `serves` - The service
/// * `caller` - Who is calling, whose preference it is
/// * `set` - The key, its value or none to clear it, and where it is set
#[instrument(name = "api::set_preference", skip_all, err(Debug))]
async fn set_preference<S: Serves>(
    State(serves): State<S>,
    caller: Caller,
    Body(set): Body<SetPreference>,
) -> Result<Json<Preferences>, Failure> {
    let preferences = serves.service().set_preference(caller.asker(), set).await?;
    Ok(Json(preferences))
}

#[cfg(test)]
mod tests {
    use super::{ChangesQuery, Failure, FindQuery, Query};
    use crate::remote::{BadRemote, FetchFailed};
    use crate::store::{BadCursor, NotListed, NotRegistered, Unkeepable};
    use reef_api::{Change, ErrorCode, Project};
    use reef_model::PlanName;

    /// The change stream narrowed to a project, or to one of its plans
    ///
    /// # Arguments
    ///
    /// * `project` - The project followed, if one is
    /// * `plan` - The plan followed within it, if one is
    fn query(project: Option<&str>, plan: Option<&str>) -> ChangesQuery {
        ChangesQuery {
            project: project.map(str::to_string),
            plan: plan.map(str::to_string),
        }
    }

    /// A follower is sent only the changes it asked for, and every gap
    #[test]
    fn follows_only_what_was_asked_for() {
        // a change to each of two plans, a project's own change, and a gap
        let central = Change::PlanAdded {
            plan: PlanName::new("reef", "central").unwrap(),
        };
        let other = Change::PlanAdded {
            plan: PlanName::new("reef", "other").unwrap(),
        };
        let project = Change::ProjectAdded {
            project: Project {
                registered: None,
                name: "reef".to_string(),
                repo: "/src/reef".into(),
                remote: None,
            },
        };
        let gap = Change::Missed { count: 2 };
        let fetched = Change::ProjectFetched {
            project: "reef".to_string(),
            commit: "0123456".to_string(),
            branch: None,
            plans: None,
        };
        let queue = Change::QueueChanged {
            project: "reef".to_string(),
            plan: None,
        };
        // every change, unnarrowed
        let all = query(None, None);
        assert!(
            [&central, &other, &project, &queue, &gap]
                .iter()
                .all(|c| all.follows(c))
        );
        // a project's changes, its queue's among them, and none of another's
        assert!(query(Some("reef"), None).follows(&project));
        assert!(query(Some("reef"), None).follows(&queue));
        assert!(!query(Some("shoal"), None).follows(&central));
        assert!(!query(Some("shoal"), None).follows(&queue));
        // one plan's, and not its sibling's or its project's own, a queue's change naming no plan
        // being the project's
        let one = query(Some("reef"), Some("central"));
        assert!(one.follows(&central));
        assert!(!one.follows(&other));
        assert!(!one.follows(&project));
        assert!(!one.follows(&queue));
        // a plan's own queue's change reaches that plan's followers, and not its sibling's
        let central_queue = Change::QueueChanged {
            project: "reef".to_string(),
            plan: Some(PlanName::new("reef", "central").unwrap()),
        };
        let other_queue = Change::QueueChanged {
            project: "reef".to_string(),
            plan: Some(PlanName::new("reef", "other").unwrap()),
        };
        assert!(one.follows(&central_queue));
        assert!(!one.follows(&other_queue));
        assert!(query(Some("reef"), None).follows(&other_queue));
        // a fetch from a service that names no plans moves every plan's docs, so it reaches
        // each plan's
        assert!(one.follows(&fetched));
        assert!(!query(Some("shoal"), Some("central")).follows(&fetched));
        // a project's removal reaches everyone following it or a plan of it, and nobody else
        let removed = Change::ProjectRemoved {
            project: "reef".to_string(),
        };
        assert!(all.follows(&removed));
        assert!(query(Some("reef"), None).follows(&removed));
        assert!(one.follows(&removed));
        assert!(!query(Some("shoal"), Some("central")).follows(&removed));
        // a plan's removal reaches its project's followers and its own, and not its sibling's
        let plan_removed = Change::PlanRemoved {
            plan: PlanName::new("reef", "central").unwrap(),
        };
        assert!(all.follows(&plan_removed));
        assert!(query(Some("reef"), None).follows(&plan_removed));
        assert!(one.follows(&plan_removed));
        assert!(!query(Some("reef"), Some("other")).follows(&plan_removed));
        assert!(!query(Some("shoal"), None).follows(&plan_removed));
        // and a gap reaches everyone
        assert!(one.follows(&gap));
    }

    /// A fetch that names the plans following its branch reaches only those plans' followers,
    /// and its project's
    #[test]
    fn a_fetch_reaches_only_the_plans_that_follow_its_branch() {
        // `dev` moved, which `app` follows and `central` doesn't
        let fetched = Change::ProjectFetched {
            project: "reef".to_string(),
            commit: "0123456".to_string(),
            branch: Some("dev".to_string()),
            plans: Some(vec!["app".to_string()]),
        };
        assert!(query(Some("reef"), Some("app")).follows(&fetched));
        assert!(!query(Some("reef"), Some("central")).follows(&fetched));
        // the project's own followers hear of every fetch of it
        assert!(query(Some("reef"), None).follows(&fetched));
        assert!(!query(Some("shoal"), None).follows(&fetched));
        // and a plan's branch changing is that plan's
        let branched = Change::PlanBranched {
            plan: PlanName::new("reef", "app").unwrap(),
            branch: Some("dev".to_string()),
        };
        assert!(query(Some("reef"), Some("app")).follows(&branched));
        assert!(!query(Some("reef"), Some("central")).follows(&branched));
    }

    /// The query that finds a project takes one directory and any number of remotes, in order
    #[test]
    fn find_query_takes_one_dir_and_any_remotes() {
        // a query's pairs as the route's extractor reads them, a key repeated
        let pairs = |query: &str| {
            let uri: axum::http::Uri = format!("/api/v1/find-project?{query}").parse().unwrap();
            Query::<Vec<(String, String)>>::try_from_uri(&uri)
                .expect("the pairs read")
                .0
        };
        let read = FindQuery::read(pairs(
            "dir=%2Fsrc%2Fr&remote=git%40h%3Ao%2Fr&remote=https%3A%2F%2Fh%2Fo%2Fr",
        ))
        .expect("the query reads");
        assert_eq!(read.dir, std::path::Path::new("/src/r"));
        assert_eq!(read.remotes, ["git@h:o/r", "https://h/o/r"]);
        // a directory alone, as a client before remotes sends it
        assert!(
            FindQuery::read(pairs("dir=%2Fsrc"))
                .unwrap()
                .remotes
                .is_empty()
        );
        // no directory, two of them, or a key the route doesn't know is refused
        for bad in ["remote=x", "dir=%2Fa&dir=%2Fb", "dir=%2Fa&remotes=x"] {
            let error = FindQuery::read(pairs(bad)).expect_err(bad);
            assert_eq!(error.0.code, ErrorCode::BadRequest, "{bad}");
        }
    }

    /// Each of the service's errors a client caused is named by its kind, and the rest are
    /// internal
    #[test]
    fn errors_are_named_by_their_type() {
        // the errors the service raises by type
        let plan = PlanName::new("reef", "central").unwrap();
        let cases = [
            (
                anyhow::Error::from(NotRegistered("x".to_string())),
                ErrorCode::NotRegistered,
            ),
            (anyhow::Error::from(NotListed(plan)), ErrorCode::NotListed),
            (
                anyhow::Error::from(PlanName::new("", "a").unwrap_err()),
                ErrorCode::BadName,
            ),
            (
                anyhow::Error::from(Unkeepable("no".to_string())),
                ErrorCode::BadRequest,
            ),
            (
                anyhow::Error::from(BadCursor("no".to_string())),
                ErrorCode::BadRequest,
            ),
            (
                anyhow::Error::from(BadRemote("no".to_string())),
                ErrorCode::BadRequest,
            ),
            (
                anyhow::Error::from(FetchFailed("unreachable".to_string())),
                ErrorCode::FetchFailed,
            ),
            (anyhow::anyhow!("shoal fell over"), ErrorCode::Internal),
        ];
        for (error, code) in cases {
            assert_eq!(Failure::from(error).0.code, code);
        }
        // and a context on top still finds the error under it
        let wrapped = anyhow::Error::from(NotRegistered("x".to_string())).context("listing");
        assert_eq!(Failure::from(wrapped).0.code, ErrorCode::NotRegistered);
    }
}
