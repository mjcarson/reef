//! Promotion: what a plan learned becomes its project's when its branch merges (C174)
//!
//! - **Triggered by a branch change onto the project's own branch**: one that leaves the plan
//!   following no branch, or the branch a remote project was registered by, or a local project's
//!   main worktree has checked out. A change onto any other branch promotes nothing.
//! - **Flagged items go at once.** Each note and page flagged `promote` is copied to the project
//!   where the project has none of its name, or the plan's is a fork of the project's that the
//!   project hasn't changed since. Each promoted copy's history names the plan, the node and the
//!   commit it came from.
//! - **The rest are listed for review, first.** The plan's other notes and pages, its done
//!   features and its issues are listed before anything is promoted, written only where an item
//!   has no review yet, so a decided item is never listed again and a merge killed partway leaves
//!   its flagged items open on the list rather than lost. A flagged item that is new where the
//!   project has one of its name, a fork the project changed since, or one whose write is refused
//!   is held there with why.
//! - **Decided an item at a time**, by `reef promote`, the app, or `reef note promote` by hand at
//!   any time. Promoting a note or a page writes it over the project's, the history of the
//!   project's keeping the one it replaced, and a feature or an issue becomes a register entry
//!   that outlives the plan.

use reef_api::{
    Author, Change, Edited, ItemOf, ListedAs, NoteEdit, NoteEdited, PageEdit, PageEdited,
    PageWrite, Project, Promote, Promoted, Promotion, PromotionItem, PromotionKind, PromotionState,
    PutPage, ReviewAct, StoredNote,
};
use reef_model::{Graph, NodeKind, NoteLink, PlanName, RegisterEntry, Status};
use reef_render::{doc_body, page_title};
use std::collections::{BTreeMap, BTreeSet};
use tracing::instrument;

use super::knowledge::Touched;
use super::{Service, added_at};
use crate::backend::Backend;
use crate::store::{ItemReview, ItemSpec, NotListed, Proposal, StoredPage, Wide};
use crate::tree;

/// The milliseconds since the Unix epoch
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or_default()
}

/// How a plan's note or page stands against the project's of its name, or `None` where the two
/// say the same, so there is nothing to promote
///
/// # Arguments
///
/// * `base` - The project's version the plan's was forked from or last promoted to, if any
/// * `theirs` - The project's version of its name, if the project has one
/// * `same` - Whether the plan's says what the project's says
fn standing(base: Option<u64>, theirs: Option<u64>, same: bool) -> Option<ListedAs> {
    match theirs {
        // nothing of its name in the project yet
        None => Some(ListedAs::New),
        // the project's says the same already
        Some(_) if same => None,
        // a fork of the project's as it stands, or of a version since changed
        Some(theirs) => match base {
            Some(base) if base == theirs => Some(ListedAs::Update),
            Some(_) => Some(ListedAs::Conflict),
            None => Some(ListedAs::Taken),
        },
    }
}

/// A note as its project keeps it: the plan's copy, not flagged, since the project's is promoted
/// to and never from
///
/// # Arguments
///
/// * `note` - The plan's note
fn project_copy(note: &StoredNote) -> reef_model::NoteSpec {
    let mut copy = note.note.clone();
    copy.promote = false;
    copy
}

/// Whether a plan's note says what the project's of its name says, whatever each was written
/// against, so a copy that differs only by its stamp isn't listed to promote (C177)
///
/// # Arguments
///
/// * `theirs` - The project's note
/// * `note` - The plan's note
fn says_same(theirs: &StoredNote, note: &StoredNote) -> bool {
    // each as the project would keep it, less what it was written against
    let unstamped = |note: &StoredNote| reef_model::NoteSpec {
        written: None,
        ..project_copy(note)
    };
    unstamped(theirs) == unstamped(note)
}

/// The node a note came from: the first node its links name, if any
///
/// # Arguments
///
/// * `note` - The note
fn note_node(note: &reef_model::NoteSpec) -> Option<String> {
    note.links.iter().find_map(|link| match NoteLink::of(link) {
        NoteLink::Node { id, .. } => Some(id.to_string()),
        _ => None,
    })
}

/// The node a page came from: the first, in plan order, whose docs name it
///
/// # Arguments
///
/// * `graph` - The plan
/// * `path` - The page's path
fn page_node(graph: &Graph, path: &str) -> Option<String> {
    graph.whole_order().into_iter().find_map(|i| {
        let node = graph.node(i);
        let names = node
            .docs_raw
            .iter()
            .any(|doc| doc.split('#').next() == Some(path));
        names.then(|| node.id.clone())
    })
}

/// What a plan's merge reads: its own notes and pages, what its promotion keeps of them, its
/// project's notes and pages, and the plan as built
struct Standing {
    /// The plan's own notes, by name
    notes: BTreeMap<String, StoredNote>,
    /// The plan's own pages, by path
    pages: BTreeMap<String, StoredPage>,
    /// What its promotion keeps of each item, by key
    items: BTreeMap<String, ItemSpec>,
    /// The project's notes, by name
    project_notes: BTreeMap<String, StoredNote>,
    /// The project's pages, by path
    project_pages: BTreeMap<String, StoredPage>,
    /// The plan as built, its nodes' kinds resolved and their whys and whats rendered
    graph: Graph,
}

impl Standing {
    /// The item a key names, its kind, how it stands against the project's, and whether it is
    /// flagged to promote, or `None` for one with nothing to promote or none in the plan
    ///
    /// # Arguments
    ///
    /// * `key` - The item's key
    fn judge(&self, key: &str) -> Option<(PromotionKind, ListedAs, bool)> {
        let spec = self.items.get(key).cloned().unwrap_or_default();
        match ItemOf::parse(key)? {
            ItemOf::Note(name) => {
                let note = self.notes.get(name)?;
                let theirs = self.project_notes.get(name);
                let same = theirs.is_some_and(|theirs| says_same(theirs, note));
                let listed = standing(spec.base, theirs.map(|theirs| theirs.version), same)?;
                Some((PromotionKind::Note, listed, note.note.promote))
            }
            ItemOf::Page(path) => {
                let page = self.pages.get(path)?;
                let theirs = self.project_pages.get(path);
                let same = theirs.is_some_and(|theirs| theirs.text == page.text);
                let listed = standing(spec.base, theirs.map(|theirs| theirs.version), same)?;
                Some((PromotionKind::Page, listed, spec.promote))
            }
            ItemOf::Node(id) => {
                let i = self.graph.index_of(id)?;
                let kind = work_kind(&self.graph, i)?;
                Some((kind, ListedAs::Work, false))
            }
        }
    }

    /// The key of every item a merge of the plan lists: each note and page, each done feature
    /// and each issue, in key order
    fn keys(&self) -> Vec<String> {
        let mut keys: BTreeSet<String> = BTreeSet::new();
        keys.extend(self.notes.keys().map(|name| ItemOf::Note(name).link()));
        // a page that lists a book's chapters is its structure, not knowledge
        keys.extend(
            self.pages
                .keys()
                .filter(|path| !path.ends_with("SUMMARY.md"))
                .cloned(),
        );
        for i in self.graph.whole_order() {
            if work_kind(&self.graph, i).is_some() {
                keys.insert(ItemOf::Node(&self.graph.node(i).id).link());
            }
        }
        keys.into_iter().collect()
    }

    /// What an item is, as a listing names it: a note's description, a page's title, or a
    /// node's kind, number and name, or `None` for one the plan has no more
    ///
    /// # Arguments
    ///
    /// * `key` - The item's key
    fn title(&self, key: &str) -> Option<String> {
        match ItemOf::parse(key)? {
            ItemOf::Note(name) => self
                .notes
                .get(name)
                .map(|note| note.note.description.clone()),
            ItemOf::Page(path) => self
                .pages
                .get(path)
                .map(|page| page_title(doc_body(&page.text), path)),
            ItemOf::Node(id) => self.graph.index_of(id).map(|i| {
                let node = self.graph.node(i);
                node.kind.listed(&node.title)
            }),
        }
    }
}

/// The kind of register entry a node would be kept as, or `None` for one that isn't a done
/// feature or an issue
///
/// # Arguments
///
/// * `graph` - The plan
/// * `i` - The node
fn work_kind(graph: &Graph, i: usize) -> Option<PromotionKind> {
    match &graph.node(i).kind {
        NodeKind::Feature(_) if graph.status(i) == Status::Done => Some(PromotionKind::Feature),
        NodeKind::Issue(_) => Some(PromotionKind::Issue),
        _ => None,
    }
}

/// A refusal's problems as one line a listing shows
///
/// # Arguments
///
/// * `promoted` - What came of promoting it
fn held_for(promoted: &Promoted) -> String {
    match promoted {
        Promoted::Refused(problems) => problems
            .iter()
            .map(|problem| problem.to_string())
            .collect::<Vec<_>>()
            .join("; "),
        Promoted::Unknown { reason, .. } => reason.clone(),
        Promoted::Applied { .. } | Promoted::Left { .. } => String::new(),
    }
}

impl<B: Backend> Service<B> {
    /// Whether a branch is its project's own, so a plan moved onto it has merged (C174)
    ///
    /// # Arguments
    ///
    /// * `project` - The plan's project
    /// * `branch` - The branch the plan follows now, or `None` for its project's own
    pub(super) async fn is_own_branch(
        &self,
        project: &Project,
        branch: Option<&str>,
    ) -> anyhow::Result<bool> {
        let Some(branch) = branch else {
            return Ok(true);
        };
        match &project.remote {
            // a remote project's is the branch it was registered by
            Some(remote) => Ok(remote.branch == branch),
            // a local project's is its working tree's, read off the async threads
            None => {
                let repo = project.repo.clone();
                let (head, _) = tokio::task::spawn_blocking(move || tree::head_of(&repo)).await??;
                Ok(head.as_deref() == Some(branch))
            }
        }
    }

    /// The commit a plan's docs are read at now, if the project knows one
    ///
    /// # Arguments
    ///
    /// * `project` - The plan's project
    /// * `branch` - The branch the plan follows, or `None` for its project's own
    async fn docs_commit(&self, project: &Project, branch: Option<&str>) -> Option<String> {
        match &project.remote {
            // a remote project's branch where it was last fetched
            Some(remote) => remote.commit_of(branch).map(str::to_string),
            // a local project's working tree's HEAD, or its branch's tip
            None => {
                let repo = project.repo.clone();
                let branch = branch.map(str::to_string);
                let read = tokio::task::spawn_blocking(move || match branch {
                    Some(branch) => tree::tip_of(&repo, &branch).map(Some),
                    None => tree::head_of(&repo).map(|(_, commit)| commit),
                })
                .await;
                read.ok().and_then(Result::ok).flatten()
            }
        }
    }

    /// The branch a listed plan follows, or `None` for its project's own
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    async fn followed(&self, plan: &PlanName) -> anyhow::Result<Option<String>> {
        let info = self
            .store
            .plans(&plan.project)
            .await?
            .into_iter()
            .find(|info| info.name == *plan)
            .ok_or_else(|| NotListed(plan.clone()))?;
        Ok(info.branch)
    }

    /// Reads what a plan's promotion judges: its own notes and pages and what it keeps of them,
    /// its project's, and the plan as built
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    async fn standing(&self, plan: &PlanName) -> anyhow::Result<Standing> {
        let notes = self.store.notes(plan).await?;
        let pages = self.store.pages(plan).await?.pages;
        let items = self.store.items(plan).await?;
        let project_notes = self.store.wide_notes(Wide::Project(&plan.project)).await?;
        let project_pages = self.store.project_pages(&plan.project).await?;
        let graph = self.built(plan).await?;
        Ok(Standing {
            notes: notes
                .into_iter()
                .map(|note| (note.note.name.clone(), note))
                .collect(),
            pages: pages
                .into_iter()
                .map(|page| (page.path.clone(), page))
                .collect(),
            items,
            project_notes: project_notes
                .into_iter()
                .map(|note| (note.note.name.clone(), note))
                .collect(),
            project_pages: project_pages
                .into_iter()
                .map(|page| (page.path.clone(), page))
                .collect(),
            graph,
        })
    }

    /// Promotes what a plan flagged once its branch change landed it on its project's own
    /// branch, and lists the rest for review (C174)
    ///
    /// Every item with something to promote and no review yet is listed first, so a decided item
    /// is never listed again, and a promotion killed partway leaves its flagged items open. Then
    /// each flagged note, those that link each other landing together, and each flagged page,
    /// new to the project or a fork it hasn't changed since, is written to the project. A flagged
    /// item that can't be is held on the list with why.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `author` - Who changed its branch
    #[instrument(name = "Service::promote_merged", skip_all, err(Debug))]
    pub(super) async fn promote_merged(
        &self,
        plan: &PlanName,
        author: &Author,
    ) -> anyhow::Result<Promotion> {
        // the plan as it stands, and the commit its docs are read at now
        let project = self.project_named(&plan.project).await?;
        let branch = self.followed(plan).await?;
        let commit = self.docs_commit(&project, branch.as_deref()).await;
        let standing = self.standing(plan).await?;
        // 1. each item with something to promote, as it stands against the project's, and each
        // the project says the same as already, whose base moves to the project's
        let now = now_ms();
        let mut listed = BTreeMap::new();
        let mut same = BTreeMap::new();
        for key in standing.keys() {
            match standing.judge(&key) {
                Some(judged) => {
                    listed.insert(key, judged);
                }
                None => {
                    if let Some(version) = self.project_version(&standing, &key) {
                        same.insert(key, version);
                    }
                }
            }
        }
        // 2. listed first, those with no review yet alone, and told to the plan's history
        let fresh: Vec<String> = listed
            .keys()
            .filter(|key| {
                standing
                    .items
                    .get(*key)
                    .is_none_or(|spec| spec.review.is_none())
            })
            .cloned()
            .collect();
        let told: Vec<Edited> = fresh
            .iter()
            .map(|key| Edited::Review {
                item: key.clone(),
                act: ReviewAct::Listed,
            })
            .collect();
        let keys: Vec<String> = fresh.iter().chain(same.keys()).cloned().collect();
        self.store
            .edit_items(
                plan,
                &keys,
                |key, spec| {
                    if let Some(version) = same.get(key) {
                        spec.base = Some(*version);
                    } else if spec.review.is_none()
                        && let Some((kind, as_, _)) = listed.get(key)
                    {
                        spec.review = Some(ItemReview {
                            kind: *kind,
                            listed: *as_,
                            held: None,
                            state: PromotionState::Open,
                            commit: commit.clone(),
                            listed_at: now,
                            decided_by: None,
                            decided_at: None,
                        });
                    }
                },
                author,
                told,
            )
            .await?;
        // 3. the flagged items still open, a note or a page new to the project or a fork of it
        // as it stands going at once, and the rest held
        let items = self.store.items(plan).await?;
        let open = |key: &str| {
            items
                .get(key)
                .and_then(|spec| spec.review.as_ref())
                .is_some_and(|review| review.state == PromotionState::Open)
        };
        let mut notes = Vec::new();
        let mut pages = Vec::new();
        let mut held: Vec<(String, String)> = Vec::new();
        for (key, (kind, as_, flagged)) in &listed {
            if !flagged || !open(key) {
                continue;
            }
            match (kind, as_) {
                (PromotionKind::Note, ListedAs::New | ListedAs::Update) => notes.push(key.clone()),
                (PromotionKind::Page, ListedAs::New | ListedAs::Update) => pages.push(key.clone()),
                _ => held.push((key.clone(), as_.as_str().to_string())),
            }
        }
        let mut promoted = Vec::new();
        // notes first, since a page's links to notes name the project's, each round promoting
        // what it can, until a round promotes none, so notes that link each other land together
        let mut why: BTreeMap<String, String> = BTreeMap::new();
        loop {
            let mut landed = false;
            let mut left = Vec::new();
            for key in std::mem::take(&mut notes) {
                let outcome = self.promote_item(plan, &key, author).await?;
                match &outcome {
                    Promoted::Applied { .. } => {
                        promoted.push(key);
                        landed = true;
                    }
                    _ => {
                        why.insert(key.clone(), held_for(&outcome));
                        left.push(key);
                    }
                }
            }
            notes = left;
            if !landed || notes.is_empty() {
                break;
            }
        }
        held.extend(
            notes
                .into_iter()
                .map(|key| (key.clone(), why.remove(&key).unwrap_or_default())),
        );
        // then pages, each judged against every plan
        for key in pages {
            let outcome = self.promote_item(plan, &key, author).await?;
            match &outcome {
                Promoted::Applied { .. } => promoted.push(key),
                _ => held.push((key, held_for(&outcome))),
            }
        }
        // 4. each held item says why on the list, and the plan's history that it was held
        let held_keys: Vec<String> = held.iter().map(|(key, _)| key.clone()).collect();
        let reasons: BTreeMap<String, String> = held.into_iter().collect();
        let told = held_keys
            .iter()
            .map(|key| Edited::Review {
                item: key.clone(),
                act: ReviewAct::Held,
            })
            .collect();
        let after = self
            .store
            .edit_items(
                plan,
                &held_keys,
                |key, spec| {
                    if let Some(review) = spec.review.as_mut() {
                        review.held = reasons.get(key).cloned();
                    }
                },
                author,
                told,
            )
            .await?;
        // 5. told to whoever follows the plan's list
        if !fresh.is_empty() || !promoted.is_empty() {
            self.publish(Change::PromotionsChanged { plan: plan.clone() });
        }
        let held = held_keys
            .iter()
            .filter_map(|key| {
                let spec = after.get(key)?;
                let review = spec.review.as_ref()?;
                Some(listing_of(key, review, standing.title(key)))
            })
            .collect();
        Ok(Promotion {
            promoted,
            held,
            listed: fresh.len(),
        })
    }

    /// The project's version of a note or page a plan's says the same as, if the project has one
    ///
    /// # Arguments
    ///
    /// * `standing` - What the merge read
    /// * `key` - The item's key
    fn project_version(&self, standing: &Standing, key: &str) -> Option<u64> {
        match ItemOf::parse(key)? {
            ItemOf::Note(name) => standing.project_notes.get(name).map(|note| note.version),
            ItemOf::Page(path) => standing.project_pages.get(path).map(|page| page.version),
            ItemOf::Node(_) => None,
        }
    }

    /// Lists what a plan's merge left to promote or leave: the open items, or every item ever
    /// listed, in key order (C174)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `all` - Whether to list the items promoted or left too
    #[instrument(name = "Service::promotions", skip_all, err(Debug))]
    pub async fn promotions(
        &self,
        plan: &PlanName,
        all: bool,
    ) -> anyhow::Result<Vec<PromotionItem>> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        let items = self.store.items(plan).await?;
        // only a plan with something listed is built, to title what it lists
        let listed: Vec<(&String, &ItemReview)> = items
            .iter()
            .filter_map(|(key, spec)| Some((key, spec.review.as_ref()?)))
            .filter(|(_, review)| all || review.state == PromotionState::Open)
            .collect();
        if listed.is_empty() {
            return Ok(Vec::new());
        }
        let standing = self.standing(plan).await?;
        Ok(listed
            .into_iter()
            .map(|(key, review)| listing_of(key, review, standing.title(key)))
            .collect())
    }

    /// Reads a page of a plan's own history, newest first: the branches it followed, the docs it
    /// named, and what its merges listed, held, promoted and left (C174)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - Which page to read
    #[instrument(name = "Service::plan_history", skip_all, err(Debug))]
    pub async fn plan_history(
        &self,
        plan: &PlanName,
        query: &reef_api::HistoryQuery,
    ) -> anyhow::Result<reef_api::HistoryPage> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.plan_history(plan, query).await
    }

    /// Lists a project's register entries: the features and issues its plans promoted (C174)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Service::registers", skip_all, err(Debug))]
    pub async fn registers(&self, project: &str) -> anyhow::Result<Vec<RegisterEntry>> {
        self.store.register_entries(project).await
    }

    /// Promotes one of a plan's notes, pages, done features or issues to its project, or leaves
    /// one its merge listed, and marks it decided on the plan's list (C174)
    ///
    /// Any note, page, done feature or issue of the plan can be promoted by hand at any time,
    /// listed or not, so one promoted before its plan merges is never listed. A note or a page is
    /// written over the project's of its name, whose history keeps the one it replaced, and a
    /// feature or an issue is kept as a register entry. Only an item its merge listed and no one
    /// decided yet can be left.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `request` - The item, and whether to leave it
    /// * `author` - Who decides it, from the caller's token
    #[instrument(name = "Service::promote", skip_all, err(Debug))]
    pub async fn promote(
        &self,
        plan: &PlanName,
        request: Promote,
        author: &Author,
    ) -> anyhow::Result<Promoted> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        let item = request.item.clone();
        let Some(of) = ItemOf::parse(&item) else {
            return Ok(Promoted::Unknown {
                reason: format!(
                    "`{item}` names no note, page or node: name a note as `note:<name>`, a node \
                     as `node:<ID>` or a page by its path"
                ),
                item,
            });
        };
        let key = of.link();
        // leaving it marks it decided alone
        if request.leave {
            let items = self.store.items(plan).await?;
            let state = items
                .get(&key)
                .and_then(|spec| spec.review.as_ref())
                .map(|review| review.state);
            let reason = match state {
                Some(PromotionState::Open) => None,
                Some(state) => Some(format!("`{key}` was {} already", state.as_str())),
                None => Some(format!("`{key}` isn't listed for review")),
            };
            if let Some(reason) = reason {
                return Ok(Promoted::Unknown { item: key, reason });
            }
            self.decide(plan, &key, PromotionState::Left, None, author)
                .await?;
            self.publish(Change::PromotionsChanged { plan: plan.clone() });
            return Ok(Promoted::Left { item: key });
        }
        // promoting it writes it to the project, then marks it decided
        let outcome = self.promote_item(plan, &key, author).await?;
        if let Promoted::Applied { .. } = outcome {
            self.publish(Change::PromotionsChanged { plan: plan.clone() });
        }
        Ok(outcome)
    }

    /// Promotes one of a plan's items to its project and marks it promoted on the plan's list,
    /// listing it as decided if it wasn't listed
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `key` - The item's key
    /// * `author` - Who promotes it
    async fn promote_item(
        &self,
        plan: &PlanName,
        key: &str,
        author: &Author,
    ) -> anyhow::Result<Promoted> {
        let standing = self.standing(plan).await?;
        let project = self.project_named(&plan.project).await?;
        let branch = self.followed(plan).await?;
        let commit = self.docs_commit(&project, branch.as_deref()).await;
        let unknown = |reason: String| Promoted::Unknown {
            item: key.to_string(),
            reason,
        };
        let Some(of) = ItemOf::parse(key) else {
            return Ok(unknown(format!("`{key}` names no note, page or node")));
        };
        // how it stands, for the list, if it wasn't listed
        let judged = standing.judge(key);
        let outcome = match of {
            ItemOf::Note(name) => {
                let Some(note) = standing.notes.get(name) else {
                    return Ok(unknown(format!("the plan has no note `{name}`")));
                };
                let theirs = standing.project_notes.get(name).map(|note| note.version);
                let promoted = Edited::Promoted {
                    plan: plan.plan.clone(),
                    node: note_node(&note.note),
                    commit: commit.clone(),
                };
                let edit = NoteEdit::Put {
                    note: project_copy(note),
                    read: theirs,
                };
                let edited = self
                    .write_project_note(&project, edit, author, promoted)
                    .await?;
                match edited {
                    NoteEdited::Applied { version } => Promoted::Applied {
                        item: key.to_string(),
                        kind: PromotionKind::Note,
                        version,
                        replaced: theirs.is_some(),
                    },
                    NoteEdited::Refused(problems) => Promoted::Refused(problems),
                    NoteEdited::Stale { refusal, .. } => unknown(format!(
                        "the project's note `{name}` changed meanwhile ({refusal}): promote it \
                         again"
                    )),
                }
            }
            ItemOf::Page(path) => {
                let Some(page) = standing.pages.get(path) else {
                    return Ok(unknown(format!("the plan has no page `{path}`")));
                };
                let theirs = standing.project_pages.get(path).map(|page| page.version);
                let promoted = Edited::Promoted {
                    plan: plan.plan.clone(),
                    node: page_node(&standing.graph, path),
                    commit: commit.clone(),
                };
                let edit = PageEdit::Put {
                    page: PageWrite::new(page.path.clone(), page.text.clone()),
                    read: theirs,
                };
                let edited = self
                    .write_project_page(&project, edit, author, promoted)
                    .await?;
                match edited {
                    PageEdited::Applied { version } => Promoted::Applied {
                        item: key.to_string(),
                        kind: PromotionKind::Page,
                        version,
                        replaced: theirs.is_some(),
                    },
                    PageEdited::Refused(problems) => Promoted::Refused(problems),
                    PageEdited::Stale { refusal, .. } => unknown(format!(
                        "the project's page `{path}` changed meanwhile ({refusal}): promote it \
                         again"
                    )),
                }
            }
            ItemOf::Node(id) => {
                let graph = &standing.graph;
                let Some(i) = graph.index_of(id) else {
                    return Ok(unknown(format!("the plan has no node `{id}`")));
                };
                let Some(kind) = work_kind(graph, i) else {
                    return Ok(unknown(format!(
                        "`{id}` is neither a done feature nor an issue, so no register keeps it"
                    )));
                };
                let node = graph.node(i);
                let done = graph.status(i) == Status::Done;
                let entry = RegisterEntry {
                    kind: kind.as_str().to_string(),
                    number: node.kind.number(),
                    name: node.kind.name().unwrap_or(&node.title).to_string(),
                    done,
                    text: match done {
                        true => node.what.clone(),
                        false => node.why.clone(),
                    },
                    plan: plan.plan.clone(),
                    node: node.id.clone(),
                    commit: commit.clone(),
                    promoted_at: now_ms(),
                    by: author.user.clone(),
                };
                let replaced = self
                    .store
                    .keep_register_entry(&plan.project, &entry, author)
                    .await?;
                // every plan's registers list it, so each reads them again
                for info in self.store.plans(&plan.project).await? {
                    self.publish(Change::RegistersChanged { plan: info.name });
                }
                Promoted::Applied {
                    item: key.to_string(),
                    kind,
                    version: None,
                    replaced,
                }
            }
        };
        // a promotion is marked decided, a note's or a page's base moving to the project's new
        // version, so a later edit of the plan's is an update of it
        if let Promoted::Applied { version, kind, .. } = &outcome {
            let listed = judged.map(|(_, as_, _)| as_).unwrap_or(ListedAs::Work);
            let fallback = ItemReview {
                kind: *kind,
                listed,
                held: None,
                state: PromotionState::Open,
                commit: commit.clone(),
                listed_at: now_ms(),
                decided_by: None,
                decided_at: None,
            };
            self.decide(
                plan,
                key,
                PromotionState::Promoted,
                Some((*version, fallback)),
                author,
            )
            .await?;
        }
        Ok(outcome)
    }

    /// Marks an item of a plan's list promoted or left, by whom and when
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `key` - The item's key
    /// * `state` - Promoted or left
    /// * `promoted` - For a promotion, the project's new version of a note or a page, and the
    ///   review to list it under if it wasn't listed
    /// * `author` - Who decided it
    async fn decide(
        &self,
        plan: &PlanName,
        key: &str,
        state: PromotionState,
        promoted: Option<(Option<u64>, ItemReview)>,
        author: &Author,
    ) -> anyhow::Result<()> {
        let act = match state {
            PromotionState::Left => ReviewAct::Left,
            _ => ReviewAct::Promoted,
        };
        let told = vec![Edited::Review {
            item: key.to_string(),
            act,
        }];
        let now = now_ms();
        let keys = [key.to_string()];
        self.store
            .edit_items(
                plan,
                &keys,
                |_, spec| {
                    // a promotion moves a note's or a page's base, and lists one never listed
                    if let Some((version, fallback)) = &promoted {
                        if let Some(version) = version {
                            spec.base = Some(*version);
                        }
                        if spec.review.is_none() {
                            spec.review = Some(fallback.clone());
                        }
                    }
                    if let Some(review) = spec.review.as_mut() {
                        review.state = state;
                        review.held = None;
                        review.decided_by = Some(author.clone());
                        review.decided_at = Some(now);
                    }
                },
                author,
                told,
            )
            .await?;
        Ok(())
    }

    /// Writes one of a project's notes as promoted from a plan, judged as a project's note's
    /// edit is, then brings the project's index up to date and tells each plan
    ///
    /// # Arguments
    ///
    /// * `project` - The project
    /// * `edit` - The note to put, over the project's version read
    /// * `author` - Who promotes it
    /// * `promoted` - Where it came from, kept in its history
    async fn write_project_note(
        &self,
        project: &Project,
        edit: NoteEdit,
        author: &Author,
        promoted: Edited,
    ) -> anyhow::Result<NoteEdited> {
        let name = edit.name().to_string();
        let registered = project.clone();
        let sections = self.sections.clone();
        let judge =
            move |proposal: Proposal| added_at(registered.clone(), sections.clone(), proposal);
        let wide = Wide::Project(&project.name);
        let edited = self
            .store
            .edit_wide_note_from(wide, edit, author, judge, Some(promoted))
            .await?;
        if let NoteEdited::Applied { .. } = &edited {
            self.touched(Touched::ProjectNote {
                project: &project.name,
                name: &name,
            })
            .await;
            for plan in self.store.plans(&project.name).await? {
                self.publish(Change::NotesChanged {
                    plan: plan.name,
                    name: Some(name.clone()),
                });
            }
        }
        Ok(edited)
    }

    /// Writes one of a project's pages as promoted from a plan, judged against every plan as a
    /// project's page's edit is, then brings the project's index up to date and tells each plan
    ///
    /// # Arguments
    ///
    /// * `project` - The project
    /// * `edit` - The page to put, over the project's version read
    /// * `author` - Who promotes it
    /// * `promoted` - Where it came from, kept in its history
    async fn write_project_page(
        &self,
        project: &Project,
        edit: PageEdit,
        author: &Author,
        promoted: Edited,
    ) -> anyhow::Result<PageEdited> {
        let path = edit.path().to_string();
        let registered = project.clone();
        let sections = self.sections.clone();
        let judge =
            move |proposal: Proposal| added_at(registered.clone(), sections.clone(), proposal);
        let edited = self
            .store
            .edit_project_page_from(&project.name, edit, author, judge, Some(promoted))
            .await?;
        if let PageEdited::Applied {
            version: Some(version),
        } = &edited
        {
            self.touched(Touched::ProjectPage {
                project: &project.name,
                path: &path,
            })
            .await;
            for plan in self.store.plans(&project.name).await? {
                self.publish(Change::PagesPut {
                    plan: plan.name,
                    pages: vec![PutPage {
                        path: path.clone(),
                        version: *version,
                    }],
                    removed: Vec::new(),
                });
            }
        }
        Ok(edited)
    }
}

/// A listed item as a listing shows it
///
/// # Arguments
///
/// * `key` - The item's key
/// * `review` - Its review
/// * `title` - What it is, or `None` for one the plan has no more
fn listing_of(key: &str, review: &ItemReview, title: Option<String>) -> PromotionItem {
    PromotionItem {
        item: key.to_string(),
        kind: review.kind,
        listed: review.listed,
        held: review.held.clone(),
        state: review.state,
        gone: title.is_none(),
        title: title.unwrap_or_default(),
        commit: review.commit.clone(),
        listed_at: review.listed_at,
        decided_by: review.decided_by.clone(),
        decided_at: review.decided_at,
    }
}

#[cfg(test)]
mod tests {
    use super::standing;
    use reef_api::ListedAs;

    /// A plan's note or page is new where the project has none, the same where it says what the
    /// project's says, an update where it forked the project's as it stands, a conflict where the
    /// project's moved since, and taken where it forked nothing
    #[test]
    fn an_item_stands_against_the_projects() {
        assert_eq!(standing(None, None, false), Some(ListedAs::New));
        assert_eq!(standing(Some(2), Some(2), true), None);
        assert_eq!(standing(Some(2), Some(2), false), Some(ListedAs::Update));
        assert_eq!(standing(Some(1), Some(2), false), Some(ListedAs::Conflict));
        assert_eq!(standing(None, Some(2), false), Some(ListedAs::Taken));
    }
}
