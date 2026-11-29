//! A worktree written as one tree through gix, as `git add` and `git write-tree` would write it on
//! a copy of its index
//!
//! gix 0.90 has no call that stages a worktree, so a snapshot is built from its pieces:
//!
//! - **What changed** is gix's status of the index against the worktree, with each untracked
//!   file no ignore file names listed on its own, and no nested repo walked into.
//! - **Each file taken** goes through gix's filter pipeline as `git add` runs it: `core.autocrlf`,
//!   `eol`, `ident`, a driver's `clean` and a long-running `process`, git-lfs's included. A
//!   symlink is its target. Its mode is the one `git add` gives it.
//! - **A sparse checkout** keeps what `git add` keeps: no path its patterns leave out is added
//!   or updated, an untracked one included, as git's `path_in_sparse_checkout` decides.
//! - **A gitlink** is its repo's HEAD, as `git add` records one, whether `.gitmodules` names it
//!   or not. A nested repo whose HEAD isn't born yet is left out, where `git add` would fail.
//! - **The tree** is every index entry no change names, then every file taken, written through
//!   gix's tree editor, which writes no object the store holds already.
//!
//! The index is read, never written, so the user's own staging is left as it was.

use anyhow::Context;
use gix::bstr::{BStr, BString, ByteSlice};
use gix::index::entry::{Flags, Mode, Stage};
use gix::objs::tree::EntryKind;
use gix::status::index_worktree::Item;
use gix::status::plumbing::index_as_worktree::{Change as Status, EntryStatus};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

/// Which untracked files a snapshot takes
pub(super) enum Untracked<'repo> {
    /// Every one no ignore file names, as `git add -A` takes them: a start's
    All,
    /// Only those a tree holds already, which is what a seal keeps of them
    HeldBy(gix::Tree<'repo>),
}

impl Untracked<'_> {
    /// Whether an untracked path is taken
    ///
    /// # Arguments
    ///
    /// * `path` - The path, from the worktree's root
    fn takes(&self, path: &BStr) -> anyhow::Result<bool> {
        match self {
            // a start takes them all
            Untracked::All => Ok(true),
            // a seal takes one only where the tree it starts from has it
            Untracked::HeldBy(tree) => {
                let path = gix::path::from_bstr(path)?;
                Ok(tree.lookup_entry_by_path(&path)?.is_some())
            }
        }
    }
}

/// What a snapshot does with a path its status names
enum Change {
    /// It goes in as the worktree has it, given the mode its index entry had, if it had one
    Take(Option<Mode>),
    /// It is left out
    Drop,
}

/// Writes a worktree as one tree, as `git add` of every tracked file and of the untracked files
/// taken, then `git write-tree`, would on a copy of its index, returning the tree's id
///
/// # Arguments
///
/// * `repo` - The repo, opened from the worktree
/// * `root` - The worktree's root
/// * `untracked` - Which untracked files it takes
pub(super) fn write(
    repo: &gix::Repository,
    root: &Path,
    untracked: Untracked<'_>,
) -> anyhow::Result<String> {
    // the worktree's own index, copied, its entries all to be checked against the worktree since
    // reef never asks a filesystem monitor what changed
    let mut index: gix::index::File = (**repo.index_or_empty()?).clone();
    for entry in index.entries_mut() {
        entry.flags.remove(Flags::FSMONITOR_VALID | Flags::UPTODATE);
    }
    // every way the worktree differs from the index, and every untracked file the snapshot takes,
    // within the sparse checkout if there is one
    let sparse = Sparse::read(repo)?;
    let changes = changes(repo, &index, &untracked, sparse.as_ref())
        .with_context(|| format!("reading the status of {}", root.display()))?;
    // the filters `git add` runs, which read the worktree's attributes
    let (mut filters, _) = repo.filter_pipeline(None)?;
    let fs = repo.filesystem_options()?;
    let mut taker = Taker {
        repo,
        root,
        index: &index,
        filters: &mut filters,
        fs,
        buf: Vec::new(),
    };
    // every index entry no change names, as it is, from an empty tree
    let mut editor = repo.empty_tree().edit()?;
    for entry in index.entries() {
        // a conflict is resolved by its worktree file, and an intent to add is no entry until added
        if entry.stage() != Stage::Unconflicted || entry.flags.contains(Flags::INTENT_TO_ADD) {
            continue;
        }
        let path = entry.path(&index);
        if changes.contains_key(path) {
            continue;
        }
        let (kind, id) = taker.kept(entry, path)?;
        // a sparse index's directory entry ends in a slash, which a tree's name has no room for
        let path = path.strip_suffix(b"/").map_or(path, |path| path.as_bstr());
        editor.upsert(path, kind, id)?;
    }
    // then every path taken from the worktree, a dropped one left out
    for (path, change) in &changes {
        let Change::Take(prior) = change else {
            continue;
        };
        if let Some((kind, id)) = taker
            .taken(path.as_bstr(), *prior)
            .with_context(|| format!("adding {path} in {}", root.display()))?
        {
            editor.upsert(path, kind, id)?;
        }
    }
    // the trees written, each one the store already has skipped
    Ok(editor.write()?.detach().to_string())
}

/// What a snapshot does with each path the worktree's status names, sorted by path
///
/// # Arguments
///
/// * `repo` - The repo, opened from the worktree
/// * `index` - The copy of its index
/// * `untracked` - Which untracked files it takes
/// * `sparse` - The sparse checkout outside which nothing is added or updated, if there is one
fn changes(
    repo: &gix::Repository,
    index: &gix::index::File,
    untracked: &Untracked<'_>,
    sparse: Option<&Sparse>,
) -> anyhow::Result<BTreeMap<BString, Change>> {
    // the index against the worktree alone, each untracked file listed on its own, ignored ones
    // left out, no nested repo walked into, and no rename or submodule looked for
    let status = repo
        .status(gix::progress::Discard)?
        .index(gix::worktree::IndexPersistedOrInMemory::InMemory(
            index.clone(),
        ))
        .untracked_files(gix::status::UntrackedFiles::Files)
        .index_worktree_rewrites(None)
        .index_worktree_submodules(None)
        .dirwalk_options(|options| {
            options
                .emit_ignored(None)
                .emit_empty_directories(false)
                .recurse_repositories(false)
        })
        .into_index_worktree_iter(Vec::<BString>::new())?;
    // whether a path is in the sparse checkout, which every path is where there is none
    let case = match repo.filesystem_options()?.ignore_case {
        true => gix::glob::pattern::Case::Fold,
        false => gix::glob::pattern::Case::Sensitive,
    };
    let within = |path: &BStr| sparse.is_none_or(|sparse| sparse.holds(path, case));
    let mut changes = BTreeMap::new();
    for item in status {
        match item? {
            // a tracked file is taken as the worktree has it, unless it is gone
            Item::Modification {
                entry,
                rela_path,
                status,
                ..
            } => {
                let change = match status {
                    EntryStatus::Change(Status::Removed) => Change::Drop,
                    EntryStatus::Change(Status::Modification { .. } | Status::Type { .. })
                    | EntryStatus::IntentToAdd => Change::Take(Some(entry.mode)),
                    // a conflict has no stage 0 to keep, so its worktree file resolves it
                    EntryStatus::Conflict { .. } => Change::Take(None),
                    // a submodule's status is never asked for, and a stat is no change
                    EntryStatus::Change(Status::SubmoduleModification(_))
                    | EntryStatus::NeedsUpdate(_) => continue,
                };
                // `git add` leaves a tracked path outside the sparse checkout as it is
                if within(rela_path.as_bstr()) {
                    changes.insert(rela_path, change);
                }
            }
            // an untracked file, or a nested repo, that the snapshot takes
            Item::DirectoryContents { entry, .. } => {
                let file = matches!(
                    entry.disk_kind,
                    Some(
                        gix::dir::entry::Kind::File
                            | gix::dir::entry::Kind::Symlink
                            | gix::dir::entry::Kind::Repository
                    )
                );
                if entry.status == gix::dir::entry::Status::Untracked
                    && file
                    && entry.property.is_none()
                    && within(entry.rela_path.as_bstr())
                    && untracked.takes(entry.rela_path.as_bstr())?
                {
                    changes.insert(entry.rela_path, Change::Take(None));
                }
            }
            // renames are never tracked, so none can be found
            Item::Rewrite { .. } => anyhow::bail!("a rename was found with rewrites turned off"),
        }
    }
    Ok(changes)
}

/// The patterns a sparse checkout keeps, outside which `git add` adds and updates nothing
struct Sparse {
    /// Each pattern of the worktree's `info/sparse-checkout`, in the order written
    patterns: Vec<gix::glob::Pattern>,
}

impl Sparse {
    /// The worktree's sparse checkout, or `None` where `core.sparseCheckout` isn't set
    ///
    /// A cone's patterns are read as any others are, which decides each path as git's cone does.
    ///
    /// # Arguments
    ///
    /// * `repo` - The repo, opened from the worktree
    fn read(repo: &gix::Repository) -> anyhow::Result<Option<Sparse>> {
        // only a worktree that says it is sparse is
        let sparse = repo
            .config_snapshot()
            .boolean("core.sparseCheckout")
            .unwrap_or(false);
        if !sparse {
            return Ok(None);
        }
        // the worktree's own patterns, kept in its own git dir, of which none means no path
        let file = repo.git_dir().join("info").join("sparse-checkout");
        let text = match std::fs::read(&file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error).with_context(|| format!("reading {}", file.display())),
        };
        let patterns = gix::ignore::parse(&text, false)
            .map(|(pattern, _, _)| pattern)
            .collect();
        Ok(Some(Sparse { patterns }))
    }

    /// Whether a path is in the sparse checkout, as git's `path_in_sparse_checkout` decides: by
    /// the last pattern that matches it, else by the last that matches the nearest directory
    /// above it one matches, else not
    ///
    /// # Arguments
    ///
    /// * `path` - The path, from the worktree's root
    /// * `case` - Whether names are matched whatever their case
    fn holds(&self, path: &BStr, case: gix::glob::pattern::Case) -> bool {
        // the path itself as a file, then each directory above it
        let mut prefix = path;
        let mut is_dir = false;
        loop {
            let slash = prefix.rfind_byte(b'/');
            let basename = slash.map(|at| at + 1);
            let matched = self.patterns.iter().rev().find(|pattern| {
                pattern.matches_repo_relative_path(
                    prefix,
                    basename,
                    Some(is_dir),
                    case,
                    gix::glob::wildmatch::Mode::NO_MATCH_SLASH_LITERAL,
                )
            });
            // the last pattern matching says, and a negated one says it is left out
            if let Some(pattern) = matched {
                return !pattern.is_negative();
            }
            // otherwise the directory above it says, and nothing above the root
            match slash {
                Some(at) => {
                    prefix = prefix[..at].as_bstr();
                    is_dir = true;
                }
                None => return false,
            }
        }
    }
}

/// Reads entries from the worktree as `git add` would add them
struct Taker<'a, 'repo> {
    /// The repo, opened from the worktree
    repo: &'repo gix::Repository,
    /// The worktree's root
    root: &'a Path,
    /// The copy of its index, which the filters read for what a file held before
    index: &'a gix::index::File,
    /// The filters `git add` runs
    filters: &'a mut gix::filter::Pipeline<'repo>,
    /// Whether the worktree keeps symlinks and the executable bit, as `core.symlinks` and
    /// `core.fileMode` say
    fs: gix::fs::Capabilities,
    /// A buffer each file is read into
    buf: Vec<u8>,
}

impl Taker<'_, '_> {
    /// An index entry no change names, as `git add` leaves it: as it is, or a gitlink at the
    /// HEAD its repo has moved to
    ///
    /// # Arguments
    ///
    /// * `entry` - The entry
    /// * `path` - Its path, from the worktree's root
    fn kept(
        &self,
        entry: &gix::index::Entry,
        path: &BStr,
    ) -> anyhow::Result<(EntryKind, gix::ObjectId)> {
        // a gitlink checked out is at its repo's HEAD, unless the entry says to look no further
        let looked = !entry
            .flags
            .intersects(Flags::SKIP_WORKTREE | Flags::ASSUME_VALID);
        if entry.mode.is_submodule() && looked {
            let dir = self.root.join(gix::path::from_bstr(path)?);
            let id = head_of(&dir).unwrap_or(entry.id);
            return Ok((EntryKind::Commit, id));
        }
        // a sparse index's directory is a tree, and anything else is what its mode says
        let kind = match entry.mode.is_sparse() {
            true => EntryKind::Tree,
            false => entry
                .mode
                .to_tree_entry_mode()
                .ok_or_else(|| anyhow::anyhow!("{path} has mode {:o}", entry.mode.bits()))?
                .kind(),
        };
        Ok((kind, entry.id))
    }

    /// A path as the worktree has it, written to the store as `git add` would write it, or
    /// `None` where nothing is there to add
    ///
    /// # Arguments
    ///
    /// * `path` - The path, from the worktree's root
    /// * `prior` - The mode its index entry had, if it had one
    fn taken(
        &mut self,
        path: &BStr,
        prior: Option<Mode>,
    ) -> anyhow::Result<Option<(EntryKind, gix::ObjectId)>> {
        // what is there, not following a link
        let relative = gix::path::from_bstr(path)?;
        let full = self.root.join(&relative);
        let meta = match std::fs::symlink_metadata(&full) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).with_context(|| format!("reading {}", full.display())),
        };
        // a link is its target, as written, never filtered
        if meta.is_symlink() {
            let target = std::fs::read_link(&full)?;
            let target = gix::path::os_str_into_bstr(target.as_os_str())?;
            let id = self.repo.write_blob(target.as_bytes())?.detach();
            return Ok(Some((EntryKind::Link, id)));
        }
        // a directory is a nested repo, recorded at its HEAD if it has one
        if meta.is_dir() {
            return Ok(head_of(&full).map(|id| (EntryKind::Commit, id)));
        }
        // a pipe, a socket or a device can't be added
        if !meta.is_file() {
            return Ok(None);
        }
        // a file through the filters `git add` runs, then written as a blob
        let file = std::fs::File::open(&full)?;
        self.buf.clear();
        match self.filters.convert_to_git(file, &relative, self.index)? {
            gix::filter::plumbing::pipeline::convert::ToGitOutcome::Unchanged(mut file) => {
                file.read_to_end(&mut self.buf)?;
            }
            gix::filter::plumbing::pipeline::convert::ToGitOutcome::Process(mut stream) => {
                stream.read_to_end(&mut self.buf)?;
            }
            gix::filter::plumbing::pipeline::convert::ToGitOutcome::Buffer(converted) => {
                self.buf.extend_from_slice(converted);
            }
        }
        let id = self.repo.write_blob(&self.buf)?.detach();
        Ok(Some((file_kind(executable(&meta), prior, &self.fs), id)))
    }
}

/// The kind `git add` gives a regular file, by the rules of its `ce_mode_from_stat`
///
/// # Arguments
///
/// * `executable` - Whether its owner may execute it
/// * `prior` - The mode its index entry had, if it had one
/// * `fs` - Whether the worktree keeps symlinks and the executable bit
fn file_kind(executable: bool, prior: Option<Mode>, fs: &gix::fs::Capabilities) -> EntryKind {
    // a link checked out as a file, where the worktree keeps no links, stays a link
    if !fs.symlink && prior == Some(Mode::SYMLINK) {
        return EntryKind::Link;
    }
    // where the executable bit isn't kept, a file keeps the mode it had, and a new one is plain
    if !fs.executable_bit {
        return match prior {
            Some(Mode::FILE_EXECUTABLE) => EntryKind::BlobExecutable,
            _ => EntryKind::Blob,
        };
    }
    // otherwise the owner's executable bit says which
    match executable {
        true => EntryKind::BlobExecutable,
        false => EntryKind::Blob,
    }
}

/// Whether a file's owner may execute it, as git reads `S_IXUSR`
///
/// # Arguments
///
/// * `meta` - The file's metadata
#[cfg(unix)]
fn executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o100 != 0
}

/// Whether a file's owner may execute it, which no filesystem without unix's modes says
///
/// # Arguments
///
/// * `_meta` - The file's metadata
#[cfg(not(unix))]
fn executable(_meta: &std::fs::Metadata) -> bool {
    false
}

/// The commit a nested repo's HEAD is at, or `None` if the directory isn't a repo or its HEAD
/// isn't born
///
/// # Arguments
///
/// * `dir` - The directory, which is opened as a repo itself and never searched above
fn head_of(dir: &Path) -> Option<gix::ObjectId> {
    // opened as it is, reading none of the user's config, since only its HEAD is wanted
    let nested = gix::open_opts(dir, gix::open::Options::isolated()).ok()?;
    nested.head_id().ok().map(|id| id.detach())
}
