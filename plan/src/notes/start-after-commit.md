---
name: start-after-commit
type: gotcha
description: commit a node before `reef start` of the next one in the same checkout, or the post-commit hook drafts the first node's commit into the second
links:
- note:live-claude-check
---
When working several nodes in a row in one checkout, commit each node before running
`reef start` for the next. post-commit drafts into the node this worktree started last, so a
start run early takes the next commit as its own. On 2026-11-27, starting C74 before committing
C92 drafted 5 files of C92's late edits into C74 as its revision 1.

**Why:** a node's captured revisions are what the app's Changes tab and comment rounds show,
and they can't be moved to another node afterwards.

**How to apply:** for each node, run its accept, its status, `reef export plan --replace` and
the commit, then `reef start <next>`. If a start has already been run too early:
1. commit the earlier node;
2. run `reef node capture <earlier id>` by name, which diffs from that node's own start;
3. run `reef start <next> --restart`, so the next node starts from that commit, and its next
   capture writes over the stray draft.

**A plan-only commit drafts too.** The checkout stays on the last node taken here even after
it is done (`reef work` names it), so a later commit that is no node's work, such as a
plan export, is drafted into that node as a new revision. That happened to C160 with M18's
plan commit on 2026-12-01. To undo it, with a clean tree, `git switch --detach <the node's own
commit>`, then `reef node capture <id>`, which seals over the stray draft with only the node's
diff, then switch back. Better still, run `reef work` before a plan-only commit.

Related: `europa-central`, [live-claude-check](note:live-claude-check).
