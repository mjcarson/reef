//! Notes that may be stale: each repo path a note links judged at the commit its plan's docs are
//! read at, against what its writer read (C177)
//!
//! A note's writer stamps it with the commit their checkout was at and the object each repo
//! path it links named in their worktree, uncommitted edits included ([`NoteWritten`]). The
//! service judges each path at the commit the plan's docs are read at, the clone's fetched
//! commit, a local branch's tip or a working tree's HEAD:
//!
//! - **A path the writer's worktree had nothing at** is never judged, since it names nothing the
//!   note was written from.
//! - **A path holding what the writer read** is fresh, whether or not the plan has reached the
//!   commit it was written at.
//! - **A note written at a commit the plan hasn't reached** is not judged yet: its writer's work
//!   isn't pushed or fetched, so the plan's paths are older than what they read.
//! - **A path as it was at that commit** is fresh: the writer's uncommitted edits haven't landed.
//! - **Anything else changed or went** since the note was written, which flags it as one that
//!   may be stale.
//!
//! Judging reads git's objects alone, through gix, so it runs off the async threads. It never
//! runs on a write, so a stale note never refuses one.

use crate::tree::{Docs, head_of, tip_of};
use gix::ObjectId;
use reef_model::{LinkChange, NoteSpec, StaleLink};
use std::collections::HashSet;
use std::path::PathBuf;

/// The most commits a walk back from a plan's commit reads, looking for those notes were written
/// at, so a repo of any size answers a listing in bounded time
const WALK_MAX: usize = 200_000;

/// Whether a note has anything to judge: a stamp, and a repo path it links
///
/// # Arguments
///
/// * `note` - The note
pub fn judges(note: &NoteSpec) -> bool {
    note.written.is_some() && !note.repo_paths().is_empty()
}

/// Each repo path each note links that changed or went since it was written, judged at the
/// commit a plan's docs are read at, in the order the notes are given
///
/// A note never stamped, or written at a commit the plan hasn't reached, is judged to have none.
///
/// # Arguments
///
/// * `docs` - Where the plan's docs are read from, which names its repo and commit
/// * `notes` - The notes to judge
pub fn judge(docs: &Docs, notes: &[NoteSpec]) -> anyhow::Result<Vec<Vec<StaleLink>>> {
    // none flagged until judged, and nothing judged without a note to judge
    let mut judged = vec![Vec::new(); notes.len()];
    if !notes.iter().any(judges) {
        return Ok(judged);
    }
    // the repo and the commit the plan is read at, which a repo with no commit hasn't
    let Some((root, current)) = current_of(docs)? else {
        return Ok(judged);
    };
    let repo = gix::open_opts(&root, gix::open::Options::isolated()).map_err(|error| {
        anyhow::anyhow!("the repo at {} can't be read: {error}", root.display())
    })?;
    let current = ObjectId::from_hex(current.as_bytes())
        .map_err(|error| anyhow::anyhow!("`{current}` is not a commit's id: {error}"))?;
    let now = repo.find_commit(current)?.tree()?;
    // the commits notes were written at that the plan has reached
    let written: HashSet<ObjectId> = notes
        .iter()
        .filter_map(|note| note.written.as_ref())
        .filter_map(|written| ObjectId::from_hex(written.commit.as_bytes()).ok())
        .filter(|commit| repo.has_object(commit))
        .collect();
    let reached = reached(&repo, current, written)?;
    for (note, stale) in notes.iter().zip(&mut judged) {
        // a note never stamped is never judged
        let Some(written) = &note.written else {
            continue;
        };
        // the tree it was written at, if the plan has reached its commit
        let at = match ObjectId::from_hex(written.commit.as_bytes()) {
            Ok(commit) if reached.contains(&commit) => Some(repo.find_commit(commit)?.tree()?),
            _ => None,
        };
        for path in note.repo_paths() {
            // what the writer read, which the stamp names, else what its commit held
            let read = match written.paths.get(path) {
                Some(Some(object)) => Some(object_id(object)?),
                Some(None) => continue,
                None => None,
            };
            // what the plan has now, fresh if it is what the writer read
            let held = object_at(&now, path)?;
            if held.is_some() && held == read {
                continue;
            }
            // judged only once the plan has reached the commit it was written at
            let Some(at) = &at else {
                continue;
            };
            let then = object_at(at, path)?;
            // a path unstamped and missing at that commit names nothing it was written from
            if read.is_none() && then.is_none() {
                continue;
            }
            // as it was then, its writer's uncommitted edits not landed yet, is fresh
            if held == then {
                continue;
            }
            let change = match held {
                Some(_) => LinkChange::Changed,
                None => LinkChange::Gone,
            };
            stale.push(StaleLink {
                path: path.to_string(),
                change,
            });
        }
    }
    Ok(judged)
}

/// The message check gives a note for one of its paths that changed or went since it was
/// written
///
/// # Arguments
///
/// * `note` - The note
/// * `link` - The path, and how it changed
///
/// # Examples
///
/// ```
/// use reef_model::{LinkChange, NoteSpec, NoteWritten, StaleLink};
/// use reef_service::written::stale_message;
///
/// let note = NoteSpec { name: "a-trap".into(), written: Some(NoteWritten { commit: "0123456789".into(), ..NoteWritten::default() }), ..NoteSpec::default() };
/// let gone = StaleLink { path: "src/a.rs".into(), change: LinkChange::Gone };
/// assert_eq!(
///     stale_message(&note, &gone),
///     "links `src/a.rs`, gone since the note was written at 0123456: check it still holds, then \
///      `reef note confirm a-trap` or put it again"
/// );
/// ```
pub fn stale_message(note: &NoteSpec, link: &StaleLink) -> String {
    // the commit it was written at, as git shows it
    let at = note
        .written
        .as_ref()
        .map(|written| written.short())
        .unwrap_or_default();
    format!(
        "links `{}`, {} since the note was written at {at}: check it still holds, then `reef note \
         confirm {}` or put it again",
        link.path, link.change, note.name
    )
}

/// The repo a plan's docs are read from and the commit they are read at, or `None` for a repo
/// with no commit yet
///
/// # Arguments
///
/// * `docs` - Where the plan's docs are read from
fn current_of(docs: &Docs) -> anyhow::Result<Option<(PathBuf, String)>> {
    match docs {
        // a remote project's clone, at the commit last fetched of its branch
        Docs::Commit { clone, commit } => Ok(Some((clone.clone(), commit.clone()))),
        // a local branch's tip, which a worktree with it checked out has as its HEAD
        Docs::LocalBranch { repo, branch } => Ok(Some((repo.clone(), tip_of(repo, branch)?))),
        // a local project's working tree, at its HEAD
        Docs::WorkingTree(root) => {
            let (_, head) = head_of(root)?;
            Ok(head.map(|head| (root.clone(), head)))
        }
    }
}

/// Which of the commits notes were written at the current commit has reached: itself, or one of
/// its ancestors
///
/// The walk back from the current commit stops once each is found, or after [`WALK_MAX`]
/// commits, past which any not found is judged not reached.
///
/// # Arguments
///
/// * `repo` - The repo
/// * `current` - The commit the plan is read at
/// * `written` - The commits notes were written at that the repo has
fn reached(
    repo: &gix::Repository,
    current: ObjectId,
    mut written: HashSet<ObjectId>,
) -> anyhow::Result<HashSet<ObjectId>> {
    let mut reached = HashSet::new();
    // a walk only for notes written at a commit the repo has
    if written.is_empty() {
        return Ok(reached);
    }
    // each commit from the current one back, each found taken from those looked for
    for info in repo.rev_walk([current]).all()?.take(WALK_MAX) {
        let id = info?.id;
        if written.remove(&id) {
            reached.insert(id);
        }
        if written.is_empty() {
            break;
        }
    }
    Ok(reached)
}

/// The object a path names in a tree, or `None` where it has nothing at that path
///
/// # Arguments
///
/// * `tree` - The tree
/// * `path` - The path, from the tree's root
fn object_at(tree: &gix::Tree<'_>, path: &str) -> anyhow::Result<Option<ObjectId>> {
    let entry = tree.lookup_entry_by_path(path)?;
    Ok(entry.map(|entry| entry.object_id()))
}

/// An object's id as a stamp writes it
///
/// # Arguments
///
/// * `object` - The id, in hex
fn object_id(object: &str) -> anyhow::Result<ObjectId> {
    ObjectId::from_hex(object.as_bytes())
        .map_err(|error| anyhow::anyhow!("`{object}` is not an object's id: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{judge, judges};
    use crate::tree::Docs;
    use reef_model::{LinkChange, NoteSpec, StaleLink};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// A git repo of this test's own, with one commit of a file and a folder
    ///
    /// # Arguments
    ///
    /// * `name` - The test's name
    fn repo(name: &str) -> anyhow::Result<PathBuf> {
        // under the temp dir, by this process and this test, so parallel tests never meet
        let root = std::env::temp_dir().join(format!("reef-written-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("dir"))?;
        git(&root, &["init", "-q", "-b", "main"])?;
        std::fs::write(root.join("a.rs"), "fn a() {}\n")?;
        std::fs::write(root.join("b.rs"), "fn b() {}\n")?;
        std::fs::write(root.join("dir/c.rs"), "fn c() {}\n")?;
        commit(&root, "first")?;
        Ok(root)
    }

    /// Runs git in a repo, as a fixed user, failing with what it printed
    ///
    /// # Arguments
    ///
    /// * `dir` - The repo
    /// * `args` - git's arguments
    fn git(dir: &Path, args: &[&str]) -> anyhow::Result<()> {
        let mut command = Command::new("git");
        // never a repo or index the environment names
        for var in crate::repo::GIT_ENV {
            command.env_remove(var);
        }
        let out = command
            .current_dir(dir)
            .args(["-c", "user.name=reef", "-c", "user.email=reef@example.com"])
            .args(args)
            .output()?;
        anyhow::ensure!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(())
    }

    /// Commits everything in a repo's worktree
    ///
    /// # Arguments
    ///
    /// * `dir` - The repo
    /// * `message` - The commit's message
    fn commit(dir: &Path, message: &str) -> anyhow::Result<()> {
        git(dir, &["add", "-A"])?;
        git(dir, &["commit", "-q", "-m", message])
    }

    /// A note linking paths, stamped as the CLI stamps it in a checkout
    ///
    /// # Arguments
    ///
    /// * `dir` - The writer's checkout
    /// * `links` - What it links
    fn stamped(dir: &Path, links: &[&str]) -> anyhow::Result<NoteSpec> {
        let mut note = NoteSpec {
            name: "a-trap".to_string(),
            note_type: "gotcha".to_string(),
            links: links.iter().map(|link| link.to_string()).collect(),
            ..NoteSpec::default()
        };
        note.written = reef::note::stamp(dir, &note)?;
        Ok(note)
    }

    /// The paths of a note judged at a working tree's HEAD
    ///
    /// # Arguments
    ///
    /// * `dir` - The repo
    /// * `note` - The note
    fn judged(dir: &Path, note: &NoteSpec) -> anyhow::Result<Vec<StaleLink>> {
        let docs = Docs::WorkingTree(dir.to_path_buf());
        Ok(judge(&docs, std::slice::from_ref(note))?.remove(0))
    }

    /// A path changed or gone since a note was written flags it, a folder by any file under it
    #[test]
    fn changed_and_gone_paths_flag_a_note() -> anyhow::Result<()> {
        let dir = repo("changed")?;
        let note = stamped(&dir, &["a.rs", "b.rs", "./dir/", "node:C1"])?;
        assert!(judges(&note));
        // as written, nothing is flagged
        assert_eq!(judged(&dir, &note)?, []);
        // an edit, a removal and a file added under the folder, committed
        std::fs::write(dir.join("a.rs"), "fn a() { todo!() }\n")?;
        std::fs::remove_file(dir.join("b.rs"))?;
        std::fs::write(dir.join("dir/d.rs"), "fn d() {}\n")?;
        // uncommitted, the plan's HEAD is as it was
        assert_eq!(judged(&dir, &note)?, []);
        commit(&dir, "second")?;
        let change = |path: &str, change| StaleLink {
            path: path.to_string(),
            change,
        };
        assert_eq!(
            judged(&dir, &note)?,
            [
                change("a.rs", LinkChange::Changed),
                change("b.rs", LinkChange::Gone),
                change("dir", LinkChange::Changed),
            ]
        );
        // stamped again, it is fresh
        let again = stamped(&dir, &["a.rs", "b.rs", "./dir/"])?;
        assert_eq!(judged(&dir, &again)?, []);
        Ok(())
    }

    /// A note written beside uncommitted edits to its paths isn't flagged once they land
    #[test]
    fn a_writers_own_edits_landing_flag_nothing() -> anyhow::Result<()> {
        let dir = repo("own-edits")?;
        // the writer edits a.rs and adds new.rs, then writes the note before committing
        std::fs::write(dir.join("a.rs"), "fn a() { 1 }\n")?;
        std::fs::write(dir.join("new.rs"), "fn new() {}\n")?;
        let note = stamped(&dir, &["a.rs", "new.rs"])?;
        // before the commit, the plan's HEAD has the old a.rs and no new.rs: not landed yet
        assert_eq!(judged(&dir, &note)?, []);
        // once committed, both are what the writer read
        commit(&dir, "the work")?;
        assert_eq!(judged(&dir, &note)?, []);
        // and a later change to either flags it
        std::fs::write(dir.join("new.rs"), "fn new() { 2 }\n")?;
        commit(&dir, "later")?;
        assert_eq!(
            judged(&dir, &note)?,
            [StaleLink {
                path: "new.rs".to_string(),
                change: LinkChange::Changed
            }]
        );
        Ok(())
    }

    /// A note written at a commit the plan hasn't reached is judged only by what it read
    #[test]
    fn a_commit_the_plan_hasnt_reached_isnt_judged() -> anyhow::Result<()> {
        let dir = repo("unreached")?;
        // the writer's branch moves on, a.rs changed, and the note is written there
        git(&dir, &["switch", "-q", "-c", "work"])?;
        std::fs::write(dir.join("a.rs"), "fn a() { 3 }\n")?;
        commit(&dir, "work")?;
        let note = stamped(&dir, &["a.rs", "b.rs"])?;
        // the plan follows main, which hasn't reached that commit: nothing is flagged
        let docs = Docs::LocalBranch {
            repo: dir.clone(),
            branch: "main".to_string(),
        };
        assert_eq!(judge(&docs, std::slice::from_ref(&note))?, [vec![]]);
        // once main merges it, b.rs going is flagged
        git(&dir, &["switch", "-q", "main"])?;
        git(&dir, &["merge", "-q", "--ff-only", "work"])?;
        std::fs::remove_file(dir.join("b.rs"))?;
        commit(&dir, "drop b")?;
        assert_eq!(
            judge(&docs, std::slice::from_ref(&note))?,
            [vec![StaleLink {
                path: "b.rs".to_string(),
                change: LinkChange::Gone
            }]]
        );
        Ok(())
    }

    /// A path the writer's worktree had nothing at, or a note never stamped, is never judged
    #[test]
    fn what_a_note_wasnt_written_from_is_never_judged() -> anyhow::Result<()> {
        let dir = repo("unjudged")?;
        let note = stamped(&dir, &["missing.rs", "~/.cargo", "a.rs"])?;
        let unstamped = NoteSpec {
            written: None,
            ..note.clone()
        };
        assert!(!judges(&unstamped));
        // a.rs and missing.rs both change, but only a.rs was read
        std::fs::write(dir.join("a.rs"), "fn a() { 4 }\n")?;
        std::fs::write(dir.join("missing.rs"), "fn m() {}\n")?;
        commit(&dir, "second")?;
        let docs = Docs::WorkingTree(dir.clone());
        assert_eq!(
            judge(&docs, &[note, unstamped])?,
            [
                vec![StaleLink {
                    path: "a.rs".to_string(),
                    change: LinkChange::Changed
                }],
                vec![]
            ]
        );
        Ok(())
    }
}
