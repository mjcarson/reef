# The schema

| Table | Partition | Sort | Holds |
|---|---|---|---|
| `ProjectRow` | the constant `"projects"` | name | the repo's path |
| `PlanRow` | project | plan name | `current`, `pending` and `retired` revisions, the pages' `pages_current` and `pages_retired`, and a `version` |
| `NodeRow` | (project, plan, revision) | id | a `version`, status, group, written order, the spec as JSON, the body |
| `PageRow` | (project, plan, revision), or (project, the empty plan, 0) for a project's own pages (C169) | path | a `version`, and the page's markdown |
| `QueueRow` | project | rank | the plan and id of the node queued, and the `seq` it was written at |
| `WorkRow` | project | `plan/id` | a `version`, and the node's work record as JSON: its worktree, branch, base branch, start, start tree, fork and pin, who started it, and each capture's SHAs and who sent it |
| `RevisionRow` | (project, `plan/id`) | number, padded | a `version`, and the revision as JSON: its SHAs, conflicts, files without their hunks, and who sent its capture |
| `RevisionFileRow` | (project, `plan/id`, number) | path | the file's diff as JSON, its hunks and lines |
| `CommentRow` | (project, plan) | number, padded | a `version`, and the comment as JSON: its node, time, author and body, and a thread's target, trail, state, resolutions and marks, a reply's thread, or a review's state and who marked it |
| `LoopRow` | the constant `"loops"` | the pane's key | a `version`, and the loop as JSON: its project, plan, session, node, the node it acted on, the plans put up for approval, the nodes worked in auto mode, its state, when it started, who started it and changed it last, and why reef's injector last stepped aside between its nodes |
| `DecisionRow` | (project, `plan/id`) | number, padded | a `version`, and the decision as JSON: its call, session, where and when it was asked and answered, what it asked, what came of it, and whose session asked it |
| `UserRow` | the constant `"users"` | name | a `version`, and the user as JSON: their password's argon2id hash, whether they are an admin, when they were added and by whom, and every preference they set (C136), none for a row kept before |
| `TokenRow` | the constant `"tokens"` | the token's SHA-256 | a `version`, and what it signs in as JSON: its user, kind, label, and when it was issued and expires |
| `RemoteRow` | the constant `"remotes"` | the project's name | a `version`, and the remote as JSON: its URL, branch, clone's path and the commit last fetched, and each other branch a plan follows with its commit last fetched |
| `EditRow` | (project, subject: `node/<plan>/<id>`, `page/<plan>/<path>`, `note/<plan>/<name>` (the plan empty for a project's page or note, and the user's name, under the empty project, for a user's own), `plan/<plan>`, `queue`, `project` or `loops`; or the empty project's `users`, which keeps each act on a user, each project or plan removed and each preference set for everyone) | `u64::MAX` less the edit's stamp, padded, then the store's random number | the edit or act as JSON: who made it, when, the version it left and what it changed |
| `PlanBranchRow` | project | plan name | a `version`, and what the plan follows as JSON: its branch, or none for its project's own |
| `ActivityRow` | (project, plan), or a `NoteRow`'s pair for a project's or a user's own notes, a project's own pages' beside them | the write's `EditRow` key | one write to the plan's nodes, pages or notes as JSON: who made it, when, whether it wrote the whole plan, the nodes, pages and notes it touched, and the nodes it took to done |
| `PlanDocsRow` | project | plan name | a `version`, and the docs the plan names as JSON: a folder or a summary, or none for its root node and pages |
| `AttachmentRow` | (project, `plan/id`) | name | a `version`, and the attachment as JSON: its kind, size, SHA-256, the path of its object, who attached it and when |
| `TestRunRow` | (project, `plan/id`) | the run's id | a test run that ended on the node as JSON, as a listing gives it: its command, host, checkout, times, state, binaries, and each failure's name without its output (C108) |
| `TestCommandRow` | project | the command as a JSON array | the command's last finished run as JSON, as a listing gives it, which a later run of it is estimated from (C108) |
| `TestResultRow` | (project, `plan/id`) | the test's last path segment, package, target and name, tab-separated | a test's last result on the node as JSON: its package, target and name, how it ended, and the run that told it and when (C108) |
| `EveryonePreferencesRow` | project | plan name, or empty for the project's every plan | a `version`, and every preference an admin set for everyone working the project or the plan as JSON, each with who set it and when (C151) |
| `NoteRow` | (project, plan), the plan empty for the project's own notes, and the project empty and the plan the user's name for a user's own | the note's name | a `version`, and the note as JSON: its name, type, description, links, whether it is promoted, and its body (C167, C168) |
| `PromotionRow` | (project, plan), the plan empty for the project's register entries | an item's link, `note:<name>`, `node:<ID>` or a page's path, or an entry's `<plan>/<ID>` | a `version`, and as JSON an item's flag to promote a page, the project's version it was forked from or last promoted to, and its review once a merge listed it, or a register entry's kind, number, name, whether it was done, its what or why, and the plan, node and commit it came from (C174) |
| `VectorRow` | (project, scope, shard): a plan's under (project, plan), the project's under (project, `""`), a user's own under (`""`, user), each scope spread over 16 shards by its link's SHA-256 | the document's link | the model's name and revision, the hash of the text its windows were cut from, and each window's vector, 384 `f32` each (C178) |
| `CodeBlobRow` | (project, shard): the blob id's first byte, of 256 | `<blob>/<version>`, the walker's version padded to four digits | a file's blob as JSON: its text, unless too large or not UTF-8, its items, each with its name in the file, kind, owner, trait, lines and fingerprints, and why it has none if it has none; its keys alone are read through the `CodeBlobKey` projection (C186) |
| `CodeCommitRow` | (project, shard): the commit id's first byte, of 256 | the commit's id | the commit's code as JSON: its parents, the walker's version, each Rust file's path, blob and module path, and when it was ingested and by whom; its keys alone are read through the `CodeCommitKey` projection (C186) |
| `CodeBranchRow` | project | the branch | the branch's newest ingested commit as JSON, and when and by whom (C186) |
| `TieRow` | (project, plan), the plan empty for a project's own pages | `<home>\n<path>\n<anchor>`, the home `page` or `repo` | one section's stamp as JSON: the commit it was stamped at, its trimmed text's fingerprint, each tie by its link with its item's name, kind and both fingerprints, and the commit it was confirmed at alone, if it was (C191), and when and by whom (C187) |
| `CodeEdgesRow` | (project, shard): the set id's first byte, of 256 | `<id>/<version>`, the resolver's version padded to four digits | one file's edges out at a commit as JSON, sorted, its id the hex SHA-256 of them, so a set two commits share is kept once; its keys alone are read through the `CodeEdgesKey` projection (C192) |
| `CodeCommitEdgesRow` | (project, shard): the commit id's first byte, of 256 | the commit's id | the commit's edges as JSON: the resolver's version and each file's set's id by its path, kept once the commit and every set are; its keys alone are read through the `CodeCommitEdgesKey` projection (C192) |
| [`CodeReachRow`](code:central/reef-service/src/schema.rs::CodeReachRow) | project | `<sha>` for a commit's own row, `<sha>\n<file>\n<name>` for a test fn's | for the commit, the walk's and edges' versions and how many test rows it has, written last; for a test fn, the items it reaches by file with their steps; only each branch's newest commit keeps its rows; its keys alone are read through the `CodeReachKey` projection (C195) |
| [`CodeCoverageRow`](code:central/reef-service/src/schema.rs::CodeCoverageRow) | project | `<sha>` for a commit's own row, `<sha>\n<binary>\n<test>` for a test's | for the commit, how its map was made, its branch, whether its worktree was dirty, its run, when and by whom it was kept and how many test rows it has, written last; for a test, its own fn and the items it ran by file; each branch keeps its newest map; its keys alone are read through the `CodeCoverageKey` projection (C196) |

Beside the tables, two buckets, each bound to a pool the in-process pool binds itself and an
external node's `shoal.yml` must bind ([An external shoal node](../central/deploy/external-shoal.md)):

- `attachment_bytes: Bucket<Attachments>`, whose generated `AttachmentsObjectMeta` and
  `AttachmentsStripeMeta` tables hold each attachment's bytes as an object at
  `attachment/<32 hex>`, inline;
- `model_bytes: Bucket<Models>`, whose `ModelsObjectMeta` and `ModelsStripeMeta` hold the model a
  search by meaning embeds with, each of its three files cut into chunks of at most 8 MiB, each
  an object at `BAAI/bge-small-en-v1.5/<revision>/<file>/<n>`, inline, so every service over a
  cluster reads one copy (C178).

The three test-run tables come after the attachments' bucket, the preferences for everyone
after them, then the notes, the promotions, the vectors, the models' bucket, the code's three
tables, the ties' table, the edges' two, the reach's and the coverage's last, so the
fingerprints before them didn't move and a data directory written before C108, C151, C167,
C174, C178, C186, C187, C192, C195 or C196 still opens.

`schema::tests::fingerprint_is_pinned` pins it. Shoal can't migrate a table yet, so a change to a
row needs a fresh data directory, and then a new pin. A table added after every other leaves the
rest pinned as they were, so it needs only the new pin.
