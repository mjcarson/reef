//! The code graph in the app (C194, C203): a plan's newest ingested commit's code with some
//! crates and modules open, its boxes badged by the ties naming them, one item opened with its
//! source, the sections and notes that tie it, the tests that reach it and its edges, and its
//! crates, modules and items found by name and path
//!
//! - **Read from the store alone.** A commit's files, their blobs and its edges are what the
//!   ingest sent, so no repo is read.
//! - **Indexed once a commit.** A commit's code is indexed whole the first time a level of it is
//!   read, its blobs read a shard at a time and its edges from the edges' own cache, and kept
//!   for the newest commit read of each project. A put of a commit's edges lets it go.
//! - **Badged as they are judged.** Each tie of the plan's pages and repo docs, of its project's
//!   pages and of the notes its reader reads names its item today, a moved one the item it moved
//!   to, and a gone one none. Ties that can't be read badge nothing, saying why in the log.
//! - **The tests that reach an item** are read from each test fn's reach (C195): kept by the
//!   ingest that made the commit a branch's newest, at this walk's and its edges' versions, or
//!   else walked as the commit is indexed ([`Index::tests_reaching`]).
//! - **Found by name, then by words and meaning** (C206): the search field lists what a name
//!   or a path names whole or starts with, then what code search finds, each as the box a click
//!   opens.
//! - **A fn's calls** (C208): every fn a fn reaches by its calls, to a depth, drawn in their
//!   crates and modules, badged as the graph's boxes are ([`Index::calls`]).

use reef_api::code::{
    CALLS_DEPTH_MAX, CALLS_MAX, CodeCalls, CodeGraph, CodeHit, CodeItem, CodeItemView, CodeKind,
    CodeLines, CodeOpen, ITEM_TESTS_MAX, ItemSection, ItemTest, StoredCommit,
};
use reef_api::{PagesOf, SEARCH_MAX};
use reef_model::PlanName;
use reef_model::code::ItemKind;
use reef_render::markdown::heading_spans;
use reef_render::notes::note_path;
use reef_render::{DocSource, Layered, doc_body};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use tracing::{instrument, warn};

use super::Service;
use super::tied_code::highlighted;
use super::users::Asker;
use crate::backend::Backend;
use crate::code_graph::inlined::code_lines;
use crate::code_graph::{Badges, Index, REACH_VERSION, Reach};
use crate::index::code::linked;
use crate::store::NoCode;

/// The fewest fns a thread highlights when a graph's code is inlined, so a small graph isn't
/// spread across threads for nothing (C209)
const INLINE_CHUNK_MIN: usize = 16;

/// What reading the code graph keeps in memory between reads: each project's newest commit
/// read, and its code indexed
#[derive(Debug, Default)]
pub(crate) struct IndexCache {
    /// Each project's last commit read, and its index
    indexes: Mutex<HashMap<String, (String, Arc<Index>)>>,
}

impl IndexCache {
    /// The index of a commit, if it was read last for its project
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    fn index(&self, project: &str, sha: &str) -> Option<Arc<Index>> {
        let indexes = self.indexes.lock().unwrap_or_else(PoisonError::into_inner);
        match indexes.get(project) {
            Some((kept, index)) if kept == sha => Some(index.clone()),
            _ => None,
        }
    }

    /// Keeps a commit's index, over that of any other commit of its project
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `index` - Its index
    fn keep(&self, project: &str, sha: &str, index: Arc<Index>) {
        let mut indexes = self.indexes.lock().unwrap_or_else(PoisonError::into_inner);
        indexes.insert(project.to_string(), (sha.to_string(), index));
    }

    /// Lets go of a project's index, as a put of a commit's edges may change it
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub(super) fn forget(&self, project: &str) {
        let mut indexes = self.indexes.lock().unwrap_or_else(PoisonError::into_inner);
        indexes.remove(project);
    }
}

/// One tie of a plan's pages, its project's or a note, the item it names today and where it is
struct Tied {
    /// The item, by its index
    item: usize,
    /// Where the tie is, and how its item changed since it was stamped
    section: ItemSection,
}

impl<B: Backend> Service<B> {
    /// A commit's code indexed: kept in memory if it was read last, else read whole from the
    /// store, with each test fn's reach kept by its ingest, or walked where none is (C195)
    ///
    /// A commit whose edges were never sent is indexed with none, its tests reaching nothing.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `commit` - The commit
    #[instrument(name = "Service::code_index", skip_all, err(Debug))]
    pub(super) async fn code_index(
        &self,
        project: &str,
        commit: &StoredCommit,
    ) -> anyhow::Result<Arc<Index>> {
        let sha = &commit.commit.sha;
        if let Some(index) = self.code_index_cache.index(project, sha) {
            return Ok(index);
        }
        // its files' blobs, each shard read once
        let files = &commit.commit.files;
        let ids: Vec<String> = files
            .iter()
            .map(|file| file.blob.clone())
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        let blobs = self
            .store
            .code_blobs(project, &ids, commit.commit.version)
            .await?
            .into_iter()
            .map(|blob| (blob.id.clone(), blob))
            .collect();
        // and its edges, none for a commit an older ingest sent none of
        let modules: HashMap<String, String> = files
            .iter()
            .map(|file| (file.path.clone(), file.module.clone()))
            .collect();
        let graph = match self.graph(project, sha, &modules).await {
            Ok(graph) => Some(graph),
            Err(error) if error.is::<NoCode>() => None,
            Err(error) => return Err(error),
        };
        let edges = graph.iter().flat_map(|graph| {
            graph.each().map(|(path, from, end)| {
                (path, from, end.kind, end.path.as_str(), end.name.as_str())
            })
        });
        // with the lines each call is written on, so a fn's arrows leave from them (C209)
        let lines = graph.iter().flat_map(|graph| {
            graph.each().map(|(path, from, end)| {
                (
                    (path, from, end.kind, end.path.as_str(), end.name.as_str()),
                    end.lines.as_slice(),
                )
            })
        });
        // and each call's site, so a value can step through its calls (C210)
        let sites = graph.iter().flat_map(|graph| {
            graph.each().map(|(path, from, end)| {
                (
                    (path, from, end.kind, end.path.as_str(), end.name.as_str()),
                    end.sites.as_slice(),
                )
            })
        });
        let index = Index::build(files, &blobs, edges)
            .with_call_lines(lines)
            .with_call_sites(sites);
        // each test fn's reach, as its ingest kept it at this walk's and these edges' versions
        let kept = match &graph {
            Some(graph) => match self.store.commit_reach(project, sha).await {
                Ok(kept) => kept
                    .filter(|kept| kept.version == REACH_VERSION && kept.edges == graph.version()),
                Err(error) => {
                    warn!(error = %error, "a commit's kept reach can't be read, so it is walked");
                    None
                }
            },
            None => None,
        };
        // else walked off the async threads
        let index = match kept {
            Some(kept) => {
                let reach = Reach::from_kept(&index, &kept);
                index.with_reach(reach)
            }
            None => {
                tokio::task::spawn_blocking(move || {
                    let reach = index.walk_reach();
                    index.with_reach(reach)
                })
                .await?
            }
        };
        let index = Arc::new(index);
        self.code_index_cache.keep(project, sha, index.clone());
        Ok(index)
    }

    /// Each tie a plan's reader reads that names an item of an index: the plan's pages' and
    /// repo docs' sections', its project's pages', and its reader's notes', each judged
    ///
    /// Ties that can't be read are left out, saying why in the log.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `index` - The commit's code, indexed
    /// * `asker` - Who reads them, whose own notes are read beside the plan's
    async fn tied_items(&self, plan: &PlanName, index: &Index, asker: Asker<'_>) -> Vec<Tied> {
        let mut tied = Vec::new();
        // the plan's sections and its project's, each judged where it is listed
        for of in [PagesOf::Plan(plan), PagesOf::Project(&plan.project)] {
            let sections = match self.ties(of, None).await {
                Ok(sections) => sections,
                Err(error) => {
                    warn!(error = %error, "a plan's tied sections can't be read for its code graph");
                    continue;
                }
            };
            for section in sections {
                for (link, tie) in &section.ties {
                    let Some((item, change)) = index.tied(link, tie, &section.flagged) else {
                        continue;
                    };
                    tied.push(Tied {
                        item,
                        section: ItemSection {
                            page: section.path.clone(),
                            anchor: section.anchor.clone(),
                            title: String::new(),
                            link: link.clone(),
                            note: false,
                            change,
                        },
                    });
                }
            }
        }
        // and the notes its reader reads, each of a name the nearest
        let notes = match self.notes(plan, asker).await {
            Ok(notes) => notes,
            Err(error) => {
                warn!(error = %error, "a plan's notes can't be read for its code graph");
                Vec::new()
            }
        };
        for note in notes {
            let Some(written) = &note.note.written else {
                continue;
            };
            for (link, tie) in &written.code {
                let Some((item, change)) = index.tied(link, tie, &note.flagged) else {
                    continue;
                };
                tied.push(Tied {
                    item,
                    section: ItemSection {
                        page: note_path(&note.note.name),
                        anchor: String::new(),
                        title: note.note.name.clone(),
                        link: link.clone(),
                        note: true,
                        change,
                    },
                });
            }
        }
        tied
    }

    /// The code graph of a plan's newest ingested commit with some crates and modules open,
    /// each box badged by the ties naming it, or `None` if no commit is ingested on the branch
    /// the plan follows (C203)
    ///
    /// A crate or a module the commit lacks, such as one a reader kept open before an ingest
    /// took it away, is left out of what the answer opens.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `open` - The crates and modules open
    /// * `code` - Whether each fn's box carries its source, to draw inlined (C209)
    /// * `asker` - Who reads it, whose own notes' ties badge it too
    #[instrument(name = "Service::code_graph", skip_all, err(Debug))]
    pub async fn code_graph(
        &self,
        plan: &PlanName,
        open: &CodeOpen,
        code: bool,
        asker: Asker<'_>,
    ) -> anyhow::Result<Option<CodeGraph>> {
        // the newest commit ingested on the plan's branch, indexed
        let Some(head) = self.plan_code(plan).await? else {
            return Ok(None);
        };
        let index = self.code_index(&plan.project, &head.commit).await?;
        // each item's ties, and how many are flagged
        let mut badges = Badges::new();
        for tied in self.tied_items(plan, &index, asker).await {
            let badge = badges.entry(tied.item).or_default();
            badge.tied += 1;
            if tied.section.change.is_some() {
                badge.flagged += 1;
            }
        }
        // and what is open, drawn
        let drawn = index.opened(open, &badges);
        let mut graph = drawn.answer(&head.commit.commit.sha, &head.branch);
        // with each fn's source, if asked
        if code {
            self.inline_code(&plan.project, &head.commit, &index, &mut graph)
                .await?;
        }
        Ok(Some(graph))
    }

    /// The calls of a fn of a plan's newest ingested commit: every fn it reaches by its calls
    /// within the depth asked, each once in its crate and module, the start first, past the cap
    /// folded, with what is opened further drawn too, each box badged by the ties naming its
    /// fns, or `None` if no commit is ingested on the branch the plan follows (C208)
    ///
    /// A start that names no item, or an item that isn't a fn, is refused, as is a depth outside
    /// 1 to [`CALLS_DEPTH_MAX`].
    ///
    /// With a value asked, it follows that param or `let` of the fn through its calls instead
    /// (C210): a value the fn doesn't bind is refused, as is a fn whose blob keeps no values.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `asked` - The fn it starts at, by its id, the value it follows if any, the depth,
    ///   whether maybe calls are followed, and the fns, modules and crates opened further
    /// * `code` - Whether each fn's box carries its source, to draw inlined (C209)
    /// * `asker` - Who reads it, whose own notes' ties badge it too
    #[instrument(name = "Service::code_calls", skip_all, err(Debug))]
    pub async fn code_calls(
        &self,
        plan: &PlanName,
        asked: &CodeCalls,
        code: bool,
        asker: Asker<'_>,
    ) -> anyhow::Result<Option<CodeGraph>> {
        // a depth past what the walk offers is refused before the store is read
        if !(1..=CALLS_DEPTH_MAX).contains(&asked.depth) {
            return Err(NoCode(format!(
                "a calls graph walks 1 to {CALLS_DEPTH_MAX} calls deep, not {}",
                asked.depth
            ))
            .into());
        }
        // the newest commit ingested on the plan's branch, indexed
        let Some(head) = self.plan_code(plan).await? else {
            return Ok(None);
        };
        let index = self.code_index(&plan.project, &head.commit).await?;
        // the fn it starts at
        let sha = &head.commit.commit.sha;
        let from = index
            .item_by_id(&asked.from)
            .ok_or_else(|| NoCode(format!("{sha} has no one item `{}`", asked.from)))?;
        let kind = index.items[from].item.kind;
        if kind != ItemKind::Fn {
            return Err(NoCode(format!(
                "`{}` is a {}, and only a fn's calls are graphed",
                asked.from,
                kind.label()
            ))
            .into());
        }
        // each item's ties, and how many are flagged
        let mut badges = Badges::new();
        for tied in self.tied_items(plan, &index, asker).await {
            let badge = badges.entry(tied.item).or_default();
            badge.tied += 1;
            if tied.section.change.is_some() {
                badge.flagged += 1;
            }
        }
        // and its calls drawn, or the value asked followed through them
        let drawn = match &asked.value {
            None => index.calls(from, asked, &badges, CALLS_MAX),
            Some(value) => {
                // what the commit's values do, built off the async threads the first time
                let built = index.clone();
                tokio::task::spawn_blocking(move || {
                    built.chains();
                })
                .await?;
                if index.chains().values_of(from).is_none() {
                    return Err(NoCode(format!(
                        "`{}`'s file keeps no values at {sha}: `reef code ingest` with a reef \
                         from C210 on sends them",
                        asked.from
                    ))
                    .into());
                }
                let start = index.binding_named(from, value).ok_or_else(|| {
                    NoCode(format!(
                        "`{}` binds no param or `let` `{value}`",
                        asked.from
                    ))
                })?;
                index.values(from, start, asked, &badges, CALLS_MAX)
            }
        };
        let mut graph = drawn.answer(sha, &head.branch);
        // with each fn's source, if asked
        if code {
            self.inline_code(&plan.project, &head.commit, &index, &mut graph)
                .await?;
        }
        Ok(Some(graph))
    }

    /// Each fn's box of a graph given its source, numbered and highlighted, read once from the
    /// blob of each file holding one, a fn whose file keeps no text left without (C209)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `commit` - The commit the graph was read at
    /// * `index` - The commit's code, indexed
    /// * `graph` - The graph, whose fns' boxes are given their source
    #[instrument(name = "Service::inline_code", skip_all, err(Debug))]
    async fn inline_code(
        &self,
        project: &str,
        commit: &StoredCommit,
        index: &Index,
        graph: &mut CodeGraph,
    ) -> anyhow::Result<()> {
        // each fn's box, and the item it is
        let fns: Vec<(usize, usize)> = graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.kind == CodeKind::Item(ItemKind::Fn))
            .filter_map(|(at, node)| {
                let item = index.find(node.file.as_deref()?, node.name.as_deref()?)?;
                Some((at, item))
            })
            .collect();
        if fns.is_empty() {
            return Ok(());
        }
        // the blob of each file holding one, each read once
        let blob_of: HashMap<&str, &str> = commit
            .commit
            .files
            .iter()
            .map(|file| (file.path.as_str(), file.blob.as_str()))
            .collect();
        let ids: Vec<String> = fns
            .iter()
            .filter_map(|&(_, item)| blob_of.get(index.items[item].file.as_str()))
            .map(|blob| blob.to_string())
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        let texts: HashMap<String, Arc<str>> = self
            .store
            .code_blobs(project, &ids, commit.commit.version)
            .await?
            .into_iter()
            .filter_map(|blob| Some((blob.id, Arc::from(blob.text?))))
            .collect();
        // each fn's lines, of those whose files keep text
        let work: Vec<(usize, String, CodeItem, Arc<str>)> = fns
            .into_iter()
            .filter_map(|(at, item)| {
                let placed = &index.items[item];
                let text = texts.get(*blob_of.get(placed.file.as_str())?)?;
                Some((at, placed.file.clone(), placed.item.clone(), text.clone()))
            })
            .collect();
        // highlighted off the async threads, shared across the cores
        let inlined = tokio::task::spawn_blocking(move || {
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
            let chunk = work.len().div_ceil(threads).max(INLINE_CHUNK_MIN);
            std::thread::scope(|scope| {
                let handles: Vec<_> = work
                    .chunks(chunk)
                    .map(|part| {
                        scope.spawn(move || {
                            part.iter()
                                .map(|(at, file, item, text)| (*at, code_lines(file, item, text)))
                                .collect::<Vec<(usize, CodeLines)>>()
                        })
                    })
                    .collect();
                // a thread that panicked fails the read, rather than leaving its fns bare
                let mut inlined = Vec::new();
                for handle in handles {
                    let part = handle
                        .join()
                        .map_err(|_| anyhow::anyhow!("highlighting a graph's code panicked"))?;
                    inlined.extend(part);
                }
                anyhow::Ok(inlined)
            })
        })
        .await??;
        // each set on its box
        for (at, code) in inlined {
            graph.nodes[at].code = Some(code);
        }
        Ok(())
    }

    /// What the Code view's search lists for some text, at most a number of them, or `None` if
    /// no commit is ingested on the branch the plan follows (C203, C206)
    ///
    /// The crates, modules and items a name or path names whole or starts with lead, as
    /// [`Index::named`] ranks them. Then the items code search finds by words and meaning
    /// follow, each with its snippet, as the box a click opens, each listed once. A code
    /// search that fails leaves the names alone, saying why in the log.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `text` - What was typed
    /// * `most` - The most it lists
    #[instrument(name = "Service::code_find", skip_all, err(Debug))]
    pub async fn code_find(
        &self,
        plan: &PlanName,
        text: &str,
        most: usize,
    ) -> anyhow::Result<Option<Vec<CodeHit>>> {
        // the newest commit ingested on the plan's branch, indexed
        let Some(head) = self.plan_code(plan).await? else {
            return Ok(None);
        };
        let index = self.code_index(&plan.project, &head.commit).await?;
        // the names first
        let mut hits: Vec<CodeHit> = index
            .named(text, most)
            .into_iter()
            .map(|found| CodeHit {
                found,
                snippet: None,
            })
            .collect();
        // then what its words and meaning find, unless nothing is left to list or no word typed
        if hits.len() >= most || !text.chars().any(char::is_alphanumeric) {
            return Ok(Some(hits));
        }
        let searched = match self
            .code_hits(&plan.project, &head, text, (2 * most).min(SEARCH_MAX))
            .await
        {
            Ok(searched) => searched,
            Err(error) => {
                warn!(error = %error, "the Code view's search lists names alone");
                return Ok(Some(hits));
            }
        };
        for hit in searched {
            // each as the box a click opens, listed once
            let Some(found) = linked(&hit.link).and_then(|(file, name)| index.target(file, name))
            else {
                continue;
            };
            if hits.iter().any(|listed| listed.found.id == found.id) {
                continue;
            }
            hits.push(CodeHit {
                found,
                snippet: Some(hit.snippet),
            });
            if hits.len() >= most {
                break;
            }
        }
        Ok(Some(hits))
    }

    /// The titles of sections of a plan's pages and repo docs, by their paths and anchors, as
    /// their headings say; one that can't be read is left out
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `paths` - The pages' and the docs' paths
    async fn section_titles(
        &self,
        plan: &PlanName,
        paths: Vec<String>,
    ) -> HashMap<(String, String), String> {
        // each page, the plan's over its project's over the repo's file, read off the async
        // threads
        let read = async {
            let (pages, repo) = self.doc_source(plan, paths.clone()).await?;
            let titles = tokio::task::spawn_blocking(move || {
                let source = Layered::new(pages, repo.source()?);
                let mut titles = HashMap::new();
                for path in paths {
                    let Some(text) = source.read(&path) else {
                        continue;
                    };
                    for heading in heading_spans(doc_body(&text)) {
                        titles.insert((path.clone(), heading.id), heading.text);
                    }
                }
                anyhow::Ok(titles)
            })
            .await??;
            anyhow::Ok(titles)
        };
        match read.await {
            Ok(titles) => titles,
            Err(error) => {
                warn!(error = %error, "a tied section's title can't be read");
                HashMap::new()
            }
        }
    }

    /// One item of an ingested commit opened in the code graph's panel: its source highlighted,
    /// the sections and notes that tie it, the tests that reach it and its edges
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan whose reader opens it, whose ties and notes are read
    /// * `sha` - The commit the graph was read at
    /// * `file` - The item's file's path from the repo's root
    /// * `name` - The item's name in the file, or its plain name
    /// * `asker` - Who reads it, whose own notes' ties are listed too
    #[instrument(name = "Service::code_item", skip_all, err(Debug))]
    pub async fn code_item(
        &self,
        plan: &PlanName,
        sha: &str,
        file: &str,
        name: &str,
        asker: Asker<'_>,
    ) -> anyhow::Result<CodeItemView> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        let project = &plan.project;
        // the commit, indexed, and the item the name finds in it
        let commit = self.store.code_commit(project, sha).await?.ok_or_else(|| {
            NoCode(format!(
                "commit {sha} isn't ingested in project `{project}`"
            ))
        })?;
        let index = self.code_index(project, &commit).await?;
        let at = index
            .find(file, name)
            .ok_or_else(|| NoCode(format!("`{file}` at {sha} has no one item named `{name}`")))?;
        let placed = &index.items[at];
        let code_file = commit
            .commit
            .files
            .iter()
            .find(|listed| listed.path == placed.file)
            .cloned()
            .ok_or_else(|| NoCode(format!("commit {sha} has no file `{file}`")))?;
        // its source, highlighted off the async threads, where its file keeps text
        let blob = self
            .store
            .code_blob(project, &code_file.blob, commit.commit.version)
            .await?;
        let html = match blob.and_then(|blob| blob.text) {
            Some(text) => {
                let source = placed.item.source(&text);
                let path = placed.file.clone();
                Some(tokio::task::spawn_blocking(move || highlighted(&path, &source)).await?)
            }
            None => None,
        };
        // the ties naming it, titled by their headings, flagged ones first
        let mut sections: Vec<ItemSection> = self
            .tied_items(plan, &index, asker)
            .await
            .into_iter()
            .filter(|tied| tied.item == at)
            .map(|tied| tied.section)
            .collect();
        let pages: Vec<String> = sections
            .iter()
            .filter(|section| !section.note)
            .map(|section| section.page.clone())
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        let titles = self.section_titles(plan, pages).await;
        for section in sections.iter_mut().filter(|section| !section.note) {
            section.title = titles
                .get(&(section.page.clone(), section.anchor.clone()))
                .cloned()
                .unwrap_or_else(|| section.page.clone());
        }
        sections.sort_by(|a, b| {
            (a.change.is_none(), &a.page, &a.anchor).cmp(&(b.change.is_none(), &b.page, &b.anchor))
        });
        // the tests that reach it, nearest first
        let reached = index.tests_reaching(at);
        let tests_found = reached.len();
        let tests = reached
            .iter()
            .take(ITEM_TESTS_MAX)
            .map(|&(test, steps)| ItemTest {
                file: index.items[test].file.clone(),
                name: index.items[test].item.name.clone(),
                path: index.path_of(test),
                krate: index.crate_of(test),
                module: index.module_of(test),
                steps,
            })
            .collect();
        // and its edges both ways, none for a commit with no edges kept
        let modules: HashMap<String, String> = commit
            .commit
            .files
            .iter()
            .map(|listed| (listed.path.clone(), listed.module.clone()))
            .collect();
        let (out, into) = match self.graph(project, sha, &modules).await {
            Ok(graph) => graph.ends(&placed.file, &placed.item.name),
            Err(error) if error.is::<NoCode>() => (Vec::new(), Vec::new()),
            Err(error) => return Err(error),
        };
        Ok(CodeItemView {
            commit: sha.to_string(),
            file: code_file,
            item: placed.item.clone(),
            path: index.path_of(at),
            krate: index.crate_of(at),
            module: index.module_of(at),
            html,
            sections,
            tests,
            tests_found,
            out,
            into,
            values: index.bindings(at),
        })
    }
}
