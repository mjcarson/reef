//! Ties judged against the code (C188): each `code:` tie of a note or a page's section judged
//! against its item at the newest commit ingested on a plan's branch, or on its project's own,
//! from the store alone, by [`crate::tied`]'s rules
//!
//! - **Reached by the commits' parents.** A stamp is judged only once its commit is the newest
//!   commit or one of its ancestors among those ingested, found by a walk back over each
//!   commit's parents. A commit never ingested, such as a rebase's pick, ends the walk on its
//!   line, so a stamp whose commit a rebase rewrote isn't judged until it is stamped again.
//! - **Kept in memory.** A commit's parents never change once it is kept, so each is read once
//!   per process; and the places of the newest commit's items, read only when a tie's item is
//!   gone, are kept until a newer commit is judged.
//! - **A read never fails on it.** Code that can't be read flags nothing, saying why in the log.

use reef_api::{CodeBlob, CodeHead, StoredCommit, StoredNote, StoredTies};
use reef_model::PlanName;
use reef_model::code::{CodeLink, FlaggedTie, Tie, TieChange};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use tracing::{instrument, warn};

use super::Service;
use crate::backend::Backend;
use crate::tied::{Found, Places, judge_tie, settled};

/// The most commits a walk back from the newest commit reads, looking for those ties were
/// stamped at, so a history of any length answers a read in bounded time
const WALK_MAX: usize = 200_000;

/// Whose newest ingested commit ties are judged at
#[derive(Debug, Clone, Copy)]
pub(crate) enum TiesAt<'a> {
    /// A plan's: the newest commit ingested on the branch it follows
    Plan(&'a PlanName),
    /// A project's: the newest commit ingested on its own branch, for what is read apart from
    /// any plan
    Project(&'a str),
}

impl TiesAt<'_> {
    /// The project whose code is read
    pub(super) fn project(&self) -> &str {
        match self {
            TiesAt::Plan(plan) => &plan.project,
            TiesAt::Project(project) => project,
        }
    }
}

/// Each ingested commit's parents, by the commit's id
type Parents = HashMap<String, Arc<[String]>>;

/// What judging ties keeps in memory between reads
#[derive(Debug, Default)]
pub(crate) struct CodeCache {
    /// Each project's ingested commits' parents, which never change once the commit is kept
    parents: Mutex<HashMap<String, Parents>>,
    /// Each project's newest commit whose items' places were read, and those places
    places: Mutex<HashMap<String, (String, Arc<Places>)>>,
}

impl CodeCache {
    /// The parents of an ingested commit, if they were read already
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    fn parents(&self, project: &str, sha: &str) -> Option<Arc<[String]>> {
        let parents = self.parents.lock().unwrap_or_else(PoisonError::into_inner);
        parents.get(project)?.get(sha).cloned()
    }

    /// Keeps an ingested commit's parents, returning them
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `of` - Its parents' ids
    fn remember(&self, project: &str, sha: &str, of: &[String]) -> Arc<[String]> {
        let kept: Arc<[String]> = Arc::from(of);
        let mut parents = self.parents.lock().unwrap_or_else(PoisonError::into_inner);
        parents
            .entry(project.to_string())
            .or_default()
            .insert(sha.to_string(), kept.clone());
        kept
    }

    /// The places of a commit's items, if they were read for it last
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `head` - The commit's id
    fn places(&self, project: &str, head: &str) -> Option<Arc<Places>> {
        let places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        match places.get(project) {
            Some((kept, places)) if kept == head => Some(places.clone()),
            _ => None,
        }
    }

    /// Keeps the places of a commit's items, over those of any other commit of its project
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `head` - The commit's id
    /// * `read` - Its items' places
    fn keep_places(&self, project: &str, head: &str, read: Arc<Places>) {
        let mut places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        places.insert(project.to_string(), (head.to_string(), read));
    }
}

/// What an ingested commit holds at a file's path
#[derive(Debug, Clone)]
enum Held {
    /// No file a grammar reads
    NoFile,
    /// The file's blob, as kept
    Blob(Arc<CodeBlob>),
}

impl Held {
    /// What it holds of the item a tie's stamp names
    ///
    /// # Arguments
    ///
    /// * `name` - The item's name in its file, as the stamp resolved it
    fn found(&self, name: &str) -> Found<'_> {
        match self {
            Held::NoFile => Found::Absent,
            // a file kept unread holds items no one knows
            Held::Blob(blob) if blob.unread.is_some() => Found::Unknown,
            Held::Blob(blob) => blob
                .items
                .iter()
                .find(|item| item.name == name)
                .map_or(Found::Absent, Found::Item),
        }
    }
}

/// The commits and files that one judging has read, so each is read once
#[derive(Debug, Default)]
struct Reads {
    /// Each commit read, by its id, or `None` for one not ingested
    commits: HashMap<String, Option<Arc<StoredCommit>>>,
    /// What each commit holds at each path, by the commit's id and the path
    held: HashMap<(String, String), Held>,
}

/// One tie whose item isn't as stamped at the newest commit, waiting on whether its stamp's
/// commit is reached
#[derive(Debug)]
struct Unsettled<'s> {
    /// The index of the note or section it is one of
    index: usize,
    /// Its link as written
    written: &'s str,
    /// Its link, read
    link: CodeLink,
    /// What it was stamped with
    stamp: &'s Tie,
    /// The commit it was stamped at
    commit: &'s str,
}

impl<B: Backend> Service<B> {
    /// The newest commit ingested where ties are judged, or `None` where none is
    ///
    /// # Arguments
    ///
    /// * `at` - Whose newest commit
    pub(super) async fn judged_head(&self, at: TiesAt<'_>) -> anyhow::Result<Option<CodeHead>> {
        match at {
            // the branch a plan follows
            TiesAt::Plan(plan) => self.plan_code(plan).await,
            // a project's own, which a local project's detached HEAD hasn't
            TiesAt::Project(project) => {
                let project = self.project_named(project).await?;
                match self.own_branch(&project).await? {
                    Some(branch) => self.store.code_head(&project.name, &branch).await,
                    None => Ok(None),
                }
            }
        }
    }

    /// What an ingested commit holds at a path, read once per judging, or `None` where the
    /// commit isn't ingested
    ///
    /// # Arguments
    ///
    /// * `reads` - What this judging has read
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `path` - The file's path from the repo's root
    async fn held(
        &self,
        reads: &mut Reads,
        project: &str,
        sha: &str,
        path: &str,
    ) -> anyhow::Result<Option<Held>> {
        // read already
        let key = (sha.to_string(), path.to_string());
        if let Some(held) = reads.held.get(&key) {
            return Ok(Some(held.clone()));
        }
        // the commit, read once, and the file it holds at the path
        let commit = match reads.commits.get(sha) {
            Some(commit) => commit.clone(),
            None => {
                let commit = self.store.code_commit(project, sha).await?.map(Arc::new);
                reads.commits.insert(sha.to_string(), commit.clone());
                commit
            }
        };
        let Some(commit) = commit else {
            return Ok(None);
        };
        let file = commit.commit.files.iter().find(|file| file.path == path);
        let held = match file {
            Some(file) => {
                match self
                    .store
                    .code_blob(project, &file.blob, commit.commit.version)
                    .await?
                {
                    Some(blob) => Held::Blob(Arc::new(blob)),
                    // a kept commit's blobs are kept before it, so this is never read
                    None => Held::NoFile,
                }
            }
            None => Held::NoFile,
        };
        reads.held.insert(key, held.clone());
        Ok(Some(held))
    }

    /// Which of the commits ties were stamped at the newest commit has reached: itself, or one
    /// of its ancestors among the commits ingested
    ///
    /// The walk back stops once each is found, or after [`WALK_MAX`] commits, past which any not
    /// found is judged not reached. A commit not ingested ends the walk on its line.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `head` - The newest commit's id
    /// * `parents` - The newest commit's parents
    /// * `wanted` - The commits the ties were stamped at
    #[instrument(name = "Service::reached", skip_all, err(Debug))]
    async fn reached(
        &self,
        project: &str,
        head: &str,
        parents: &[String],
        mut wanted: HashSet<String>,
    ) -> anyhow::Result<HashSet<String>> {
        let mut reached = HashSet::new();
        // the newest commit's parents are known without a read
        self.code_cache.remember(project, head, parents);
        let mut queue = VecDeque::from([head.to_string()]);
        let mut seen = HashSet::from([head.to_string()]);
        while let Some(sha) = queue.pop_front() {
            // its parents, read once per process, and nothing past a commit not ingested
            let parents = match self.code_cache.parents(project, &sha) {
                Some(parents) => parents,
                None => match self.store.code_commit(project, &sha).await? {
                    Some(stored) => self
                        .code_cache
                        .remember(project, &sha, &stored.commit.parents),
                    None => continue,
                },
            };
            // an ingested commit a tie was stamped at is reached
            if wanted.remove(&sha) {
                reached.insert(sha);
                if wanted.is_empty() {
                    break;
                }
            }
            // then its parents, each once, up to the walk's bound
            for parent in parents.iter() {
                if seen.len() < WALK_MAX && seen.insert(parent.clone()) {
                    queue.push_back(parent.clone());
                }
            }
        }
        Ok(reached)
    }

    /// The places of the newest commit's items, read whole the first time a tie's item is gone
    /// at it
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `head` - The newest commit
    #[instrument(name = "Service::places", skip_all, err(Debug))]
    async fn places(&self, project: &str, head: &CodeHead) -> anyhow::Result<Arc<Places>> {
        let commit = &head.commit.commit;
        // read already for this commit
        if let Some(places) = self.code_cache.places(project, &commit.sha) {
            return Ok(places);
        }
        // else each of its files' items, by its path
        let blobs: Vec<String> = commit.files.iter().map(|file| file.blob.clone()).collect();
        let kept: HashMap<String, CodeBlob> = self
            .store
            .code_blobs(project, &blobs, commit.version)
            .await?
            .into_iter()
            .map(|blob| (blob.id.clone(), blob))
            .collect();
        let files = commit
            .files
            .iter()
            .filter_map(|file| {
                // a blob two paths share is read once, each path given its items
                let items = match kept.get(&file.blob) {
                    Some(blob) => blob.items.clone(),
                    None => return None,
                };
                Some((file.path.clone(), items))
            })
            .collect();
        let places = Arc::new(Places::new(files));
        self.code_cache
            .keep_places(project, &commit.sha, places.clone());
        Ok(places)
    }

    /// Each tie of each stamp whose item changed, went or moved since it was stamped, judged at
    /// the newest commit ingested where it is read, in the order the stamps are given
    ///
    /// # Arguments
    ///
    /// * `at` - Whose newest commit the ties are judged at
    /// * `stamps` - Each note's or section's commit and ties
    #[instrument(name = "Service::judge_ties", skip_all, err(Debug))]
    async fn judge_ties(
        &self,
        at: TiesAt<'_>,
        stamps: &[(&str, &BTreeMap<String, Tie>)],
    ) -> anyhow::Result<Vec<Vec<FlaggedTie>>> {
        // none flagged until judged, and nothing judged with no tie or no code
        let mut flags = vec![Vec::new(); stamps.len()];
        if stamps.iter().all(|(_, ties)| ties.is_empty()) {
            return Ok(flags);
        }
        let Some(head) = self.judged_head(at).await? else {
            return Ok(flags);
        };
        let project = at.project();
        let sha = head.commit.commit.sha.as_str();
        // each tie whose item at the newest commit isn't as stamped, unless its file is unread
        let mut reads = Reads::default();
        reads
            .commits
            .insert(sha.to_string(), Some(Arc::new(head.commit.clone())));
        let mut unsettled = Vec::new();
        for (index, (commit, ties)) in stamps.iter().enumerate() {
            for (written, stamp) in ties.iter() {
                let Ok(link) = CodeLink::parse(written) else {
                    continue;
                };
                let Some(now) = self.held(&mut reads, project, sha, &link.path).await? else {
                    return Ok(flags);
                };
                if settled(&link, stamp, now.found(&stamp.name)) {
                    continue;
                }
                // a tie confirmed alone was stamped at its own commit, else at its stamp's (C191)
                let commit = stamp.commit.as_deref().unwrap_or(commit);
                unsettled.push(Unsettled {
                    index,
                    written,
                    link,
                    stamp,
                    commit,
                });
            }
        }
        if unsettled.is_empty() {
            return Ok(flags);
        }
        // the commits they were stamped at that the newest has reached
        let wanted = unsettled.iter().map(|tie| tie.commit.to_string()).collect();
        let reached = self
            .reached(project, sha, &head.commit.commit.parents, wanted)
            .await?;
        for tie in unsettled {
            // judged only once reached, against what its stamp's commit held too
            if !reached.contains(tie.commit) {
                continue;
            }
            let (Some(now), Some(then)) = (
                self.held(&mut reads, project, sha, &tie.link.path).await?,
                self.held(&mut reads, project, tie.commit, &tie.link.path)
                    .await?,
            ) else {
                continue;
            };
            let found = (now.found(&tie.stamp.name), then.found(&tie.stamp.name));
            let Some(change) = judge_tie(&tie.link, tie.stamp, found.0, Some(found.1)) else {
                continue;
            };
            // a gone item looked for elsewhere
            let change = match change {
                TieChange::Gone => match self
                    .places(project, &head)
                    .await?
                    .moved_to(&tie.link, tie.stamp)
                {
                    Some(to) => TieChange::Moved { to: to.to_string() },
                    None => TieChange::Gone,
                },
                change => change,
            };
            flags[tie.index].push(FlaggedTie {
                link: tie.written.to_string(),
                change,
            });
        }
        Ok(flags)
    }

    /// Flags each note's ties whose items changed, went or moved since it was written, judged at
    /// the newest commit ingested where it is read, or flags none where that can't be read
    ///
    /// # Arguments
    ///
    /// * `at` - Whose newest commit the notes are judged at
    /// * `notes` - The notes, each given what it is judged to have
    #[instrument(name = "Service::flag_note_ties", skip_all)]
    pub(crate) async fn flag_note_ties(&self, at: TiesAt<'_>, notes: &mut [StoredNote]) {
        // each stamped note's commit and ties, and nothing to judge with none
        let empty = BTreeMap::new();
        let stamps: Vec<(&str, &BTreeMap<String, Tie>)> = notes
            .iter()
            .map(|stored| match &stored.note.written {
                Some(written) => (written.commit.as_str(), &written.code),
                None => ("", &empty),
            })
            .collect();
        match self.judge_ties(at, &stamps).await {
            Ok(flags) => {
                for (stored, flagged) in notes.iter_mut().zip(flags) {
                    stored.flagged = flagged;
                }
            }
            Err(error) => {
                warn!(error = %error, "the notes' code can't be read to judge their ties")
            }
        }
    }

    /// Flags each section's ties whose items changed, went or moved since it was stamped, judged
    /// at the newest commit ingested where it is read, or flags none where that can't be read
    ///
    /// # Arguments
    ///
    /// * `at` - Whose newest commit the sections are judged at
    /// * `sections` - The sections, each given what it is judged to have
    #[instrument(name = "Service::flag_sections", skip_all)]
    pub(crate) async fn flag_sections(&self, at: TiesAt<'_>, sections: &mut [StoredTies]) {
        let stamps: Vec<(&str, &BTreeMap<String, Tie>)> = sections
            .iter()
            .map(|section| (section.commit.as_str(), &section.ties))
            .collect();
        match self.judge_ties(at, &stamps).await {
            Ok(flags) => {
                for (section, flagged) in sections.iter_mut().zip(flags) {
                    section.flagged = flagged;
                }
            }
            Err(error) => {
                warn!(error = %error, "the sections' code can't be read to judge their ties")
            }
        }
    }
}
