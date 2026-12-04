//! A section's code in the app (C191): the items a page's sections or a note tie, each opened
//! from the code central reef keeps, and one tie confirmed at the commit its reader was shown
//!
//! - **A chapter knows its place.** A chapter of a plan's book is a page the plan keeps, else
//!   one its project keeps, else a repo doc, as the chapter itself is read; and a note's page is
//!   the nearest note of its name the reader reads. Each keeps its ties where the store does:
//!   the page's or doc's sections' rows, or the note's `written`.
//! - **Read from the store alone.** An item's source is cut from its blob at the newest commit
//!   ingested where its section is judged, and a flagged one's diff runs from the item at its
//!   stamp's commit to the item today, the item it moved to, or nothing once it went. No repo is
//!   read.
//! - **One tie confirmed alone.** A confirm stamps the tie's link resolved at the commit the
//!   reader was shown, which must still be the newest, and keeps that commit as the tie's own,
//!   so its section's or note's other ties stand as they were judged.

use reef_api::code::{CodeItem, resolve};
use reef_api::diff::{line_hunks, shift};
use reef_api::{
    CodeFile, NoteEdit, NoteEdited, NoteScope, PagesOf, StoredNote, StoredTies, TieConfirmed,
    TieHome, TiedSource, check_page_path,
};
use reef_model::PlanName;
use reef_model::code::{CodeLink, SectionCode, Tie, TieChange, TiedItem};
use reef_render::markdown::heading_spans;
use reef_render::notes::NOTES_DIR;
use reef_render::{doc_body, paths};
use std::collections::HashMap;
use tracing::instrument;

use super::judging::TiesAt;
use super::notes::WideOf;
use super::users::Asker;
use super::{Service, is_note_page};
use crate::backend::Backend;
use crate::store::NoCode;

/// Where a chapter of a plan's book keeps its ties
#[derive(Debug, Clone)]
enum Place {
    /// A page's or a repo doc's sections
    Sections {
        /// Whether the page is its project's own rather than the plan's
        project_page: bool,
        /// Whether it is a page the service keeps or a file of the repo
        home: TieHome,
        /// The page's or the doc's path
        path: String,
    },
    /// The nearest note of a name the reader reads
    Note(Box<StoredNote>),
}

/// One tie as its place keeps it: its stamp, the commit it was stamped at, how it was judged,
/// and where it is judged
struct Stamped<'a> {
    /// Its stamp
    tie: Tie,
    /// The commit it was stamped at: its own where it was confirmed alone, else its place's
    commit: String,
    /// How its item changed since, if it did
    change: Option<TieChange>,
    /// Where it is judged
    at: TiesAt<'a>,
}

/// An item found at an ingested commit: its file, the item and its source
struct Found {
    /// The file it is in
    file: CodeFile,
    /// The item
    item: CodeItem,
    /// Its lines, as its file holds them
    source: String,
}

/// The text of a short commit id, as a reader is told one
///
/// # Arguments
///
/// * `sha` - The commit's full id
fn short(sha: &str) -> &str {
    &sha[..sha.len().min(12)]
}

/// An item's source highlighted by its file's language, or escaped as written where none
/// highlights it
///
/// # Arguments
///
/// * `file` - The item's file, whose extension names its language
/// * `source` - Its source
pub(super) fn highlighted(file: &str, source: &str) -> String {
    // the file's extension names its syntax, as a fence's language would
    let language = std::path::Path::new(file)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    reef_render::highlight::code_block(language, source).unwrap_or_else(|| {
        format!(
            "<pre><code class=\"reef-plain\">{}</code></pre>\n",
            paths::escape(source)
        )
    })
}

impl<B: Backend> Service<B> {
    /// Where a chapter of a plan's book keeps its ties, or `None` for a note's page of a name
    /// the reader reads no note of
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `path` - The chapter's path from the root of the plan's docs
    /// * `user` - Who reads it, whose own notes have pages too, or `None` for no one signed in
    async fn tie_place(
        &self,
        plan: &PlanName,
        path: &str,
        user: Option<&str>,
    ) -> anyhow::Result<Option<Place>> {
        let path = paths::join("", path);
        // a note's page is the nearest note of its name
        if is_note_page(&path) {
            let name = path
                .strip_prefix(NOTES_DIR)
                .and_then(|rest| rest.strip_prefix('/'))
                .and_then(|file| file.strip_suffix(".md"))
                .unwrap_or_default();
            let note = self.store.note_under(plan, name, user).await?;
            return Ok(note.map(|note| Place::Note(Box::new(note))));
        }
        // else the plan's page, its project's, or the repo's doc, as the chapter is read
        if check_page_path(&path).is_ok() {
            if self.store.page(plan, &path).await?.is_some() {
                return Ok(Some(Place::Sections {
                    project_page: false,
                    home: TieHome::Page,
                    path,
                }));
            }
            if self
                .store
                .project_page(&plan.project, &path)
                .await?
                .is_some()
            {
                return Ok(Some(Place::Sections {
                    project_page: true,
                    home: TieHome::Page,
                    path,
                }));
            }
        }
        Ok(Some(Place::Sections {
            project_page: false,
            home: TieHome::Repo,
            path,
        }))
    }

    /// The judged sections a page or a repo doc keeps, in no set order
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `project_page` - Whether the page is its project's own
    /// * `home` - Where the page or doc is
    /// * `path` - Its path
    async fn place_sections(
        &self,
        plan: &PlanName,
        project_page: bool,
        home: TieHome,
        path: &str,
    ) -> anyhow::Result<Vec<StoredTies>> {
        // a project's own page is judged at its own branch, as its sections are listed
        let of = match project_page {
            true => PagesOf::Project(&plan.project),
            false => PagesOf::Plan(plan),
        };
        let mut sections = self.ties(of, Some(path)).await?;
        sections.retain(|section| section.home == home && section.path == path);
        Ok(sections)
    }

    /// A note judged, its ties flagged where their items changed since it was written
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan whose newest ingested commit it is judged at
    /// * `note` - The note
    async fn judged_note(&self, plan: &PlanName, note: StoredNote) -> StoredNote {
        let mut notes = [note];
        self.flag_note_ties(TiesAt::Plan(plan), &mut notes).await;
        let [note] = notes;
        note
    }

    /// The code a chapter of a plan's book ties: each tied section's items in page order, or a
    /// note's under the anchor `""`, each flagged where its item changed since it was stamped
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `path` - The chapter's path from the root of the plan's docs
    /// * `text` - The chapter's doc as read, frontmatter and all, whose headings title its
    ///   sections
    /// * `user` - Who reads it, or `None` for no one signed in
    #[instrument(name = "Service::chapter_code", skip_all, err(Debug))]
    pub(super) async fn chapter_code(
        &self,
        plan: &PlanName,
        path: &str,
        text: &str,
        user: Option<&str>,
    ) -> anyhow::Result<Vec<SectionCode>> {
        let Some(place) = self.tie_place(plan, path, user).await? else {
            return Ok(Vec::new());
        };
        match place {
            // a note's ties, under its name
            Place::Note(note) => {
                let note = self.judged_note(plan, *note).await;
                let Some(written) = &note.note.written else {
                    return Ok(Vec::new());
                };
                if written.code.is_empty() {
                    return Ok(Vec::new());
                }
                let items = written
                    .code
                    .iter()
                    .map(|(link, tie)| TiedItem::new(link, tie, &note.flagged))
                    .collect();
                Ok(vec![SectionCode {
                    anchor: String::new(),
                    title: note.note.name.clone(),
                    items,
                }])
            }
            // a page's or a doc's sections, in the order its headings come
            Place::Sections {
                project_page,
                home,
                path,
            } => {
                let sections = self.place_sections(plan, project_page, home, &path).await?;
                if sections.is_empty() {
                    return Ok(Vec::new());
                }
                let headings: HashMap<String, (usize, String)> = heading_spans(doc_body(text))
                    .into_iter()
                    .enumerate()
                    .map(|(index, heading)| (heading.id, (index + 1, heading.text)))
                    .collect();
                let mut code: Vec<(usize, SectionCode)> = sections
                    .into_iter()
                    .filter_map(|section| {
                        // the lead before the first heading comes first, and a section whose
                        // heading is gone is never judged, so it is left out
                        let (order, title) = match section.anchor.as_str() {
                            "" => (0, String::new()),
                            anchor => headings.get(anchor).cloned()?,
                        };
                        let items = section
                            .ties
                            .iter()
                            .map(|(link, tie)| TiedItem::new(link, tie, &section.flagged))
                            .collect();
                        Some((
                            order,
                            SectionCode {
                                anchor: section.anchor,
                                title,
                                items,
                            },
                        ))
                    })
                    .collect();
                code.sort_by_key(|(order, _)| *order);
                Ok(code.into_iter().map(|(_, section)| section).collect())
            }
        }
    }

    /// One tie of a place, as it was stamped and judged, or `None` where the place holds none
    /// of that link
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `place` - Where the tie is kept
    /// * `anchor` - Its section's anchor, `""` for a note's
    /// * `link` - Its link as written
    async fn stamped<'a>(
        &self,
        plan: &'a PlanName,
        place: Place,
        anchor: &str,
        link: &str,
    ) -> anyhow::Result<Option<Stamped<'a>>> {
        let stamped = match place {
            Place::Sections {
                project_page,
                home,
                path,
            } => {
                let sections = self.place_sections(plan, project_page, home, &path).await?;
                let Some(section) = sections
                    .into_iter()
                    .find(|section| section.anchor == anchor)
                else {
                    return Ok(None);
                };
                let Some(tie) = section.ties.get(link).cloned() else {
                    return Ok(None);
                };
                let at = match project_page {
                    true => TiesAt::Project(&plan.project),
                    false => TiesAt::Plan(plan),
                };
                let change = section
                    .flagged
                    .iter()
                    .find(|flag| flag.link == link)
                    .map(|flag| flag.change.clone());
                Stamped {
                    commit: tie.commit.clone().unwrap_or(section.commit),
                    tie,
                    change,
                    at,
                }
            }
            Place::Note(note) => {
                let note = self.judged_note(plan, *note).await;
                let Some(written) = note.note.written else {
                    return Ok(None);
                };
                let Some(tie) = written.code.get(link).cloned() else {
                    return Ok(None);
                };
                let change = note
                    .flagged
                    .iter()
                    .find(|flag| flag.link == link)
                    .map(|flag| flag.change.clone());
                Stamped {
                    commit: tie.commit.clone().unwrap_or(written.commit),
                    tie,
                    change,
                    at: TiesAt::Plan(plan),
                }
            }
        };
        Ok(Some(stamped))
    }

    /// An item of a file at an ingested commit, found by its name in the file, or by a link
    /// resolved there, or `None` where the commit isn't ingested, holds no such file or item, or
    /// keeps its file's text unread
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's full id
    /// * `path` - The file's path from the repo's root
    /// * `find` - Finds the item among the file's items
    async fn found_at(
        &self,
        project: &str,
        sha: &str,
        path: &str,
        find: impl Fn(&[CodeItem]) -> Option<CodeItem>,
    ) -> anyhow::Result<Option<Found>> {
        // the commit, the file it holds at the path, and that file's blob
        let Some(commit) = self.store.code_commit(project, sha).await? else {
            return Ok(None);
        };
        let Some(file) = commit
            .commit
            .files
            .iter()
            .find(|file| file.path == path)
            .cloned()
        else {
            return Ok(None);
        };
        let Some(blob) = self
            .store
            .code_blob(project, &file.blob, commit.commit.version)
            .await?
        else {
            return Ok(None);
        };
        // the item, cut out of the file's text
        let (Some(text), Some(item)) = (blob.text.as_deref(), find(&blob.items)) else {
            return Ok(None);
        };
        let source = item.source(text);
        Ok(Some(Found { file, item, source }))
    }

    /// One tied item opened from the code central reef keeps: its source at the newest commit
    /// ingested where its section is judged, highlighted, and a flagged one's diff since its
    /// stamp, or `None` where the chapter's section or note holds no such tie
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `path` - The chapter's path from the root of the plan's docs
    /// * `anchor` - The section's anchor, `""` for a note's
    /// * `link` - The tie's link as written
    /// * `user` - Who reads it, or `None` for no one signed in
    #[instrument(name = "Service::tied_source", skip_all, err(Debug))]
    pub async fn tied_source(
        &self,
        plan: &PlanName,
        path: &str,
        anchor: &str,
        link: &str,
        user: Option<&str>,
    ) -> anyhow::Result<Option<TiedSource>> {
        // the tie, as stamped and judged where its chapter keeps it
        let Some(place) = self.tie_place(plan, path, user).await? else {
            return Ok(None);
        };
        let Some(stamped) = self.stamped(plan, place, anchor, link).await? else {
            return Ok(None);
        };
        let parsed = CodeLink::parse(link)?;
        let project = stamped.at.project();
        let Some(head) = self.judged_head(stamped.at).await? else {
            return Err(NoCode(format!(
                "no commit of project `{project}` is ingested where `{link}` is judged"
            ))
            .into());
        };
        let sha = head.commit.commit.sha.clone();
        // the item today: the one it moved to, else the one of its stamp's name in its file
        let by_name = |items: &[CodeItem]| {
            items
                .iter()
                .find(|item| item.name == stamped.tie.name)
                .cloned()
        };
        let today = match &stamped.change {
            Some(TieChange::Moved { to }) => {
                let to = CodeLink::parse(to)?;
                self.found_at(project, &sha, &to.path, |items| {
                    resolve(items, &to).ok().cloned()
                })
                .await?
            }
            _ => self.found_at(project, &sha, &parsed.path, by_name).await?,
        };
        // a flagged one's diff, from the item its stamp's commit held to the item today
        let diff = match &stamped.change {
            Some(_) => {
                let then = self
                    .found_at(project, &stamped.commit, &parsed.path, by_name)
                    .await?;
                let before = then.as_ref().map_or("", |found| found.source.as_str());
                let after = today.as_ref().map_or("", |found| found.source.as_str());
                let mut hunks = line_hunks(before.as_bytes(), after.as_bytes())?;
                let from =
                    |found: &Option<Found>| found.as_ref().map_or(1, |found| found.item.span.start);
                shift(&mut hunks, from(&then), from(&today));
                Some(hunks)
            }
            None => None,
        };
        // its source highlighted off the async threads, since its syntax may be read first
        let shown = today.map(|found| {
            let path = found.item.path(&found.file.module);
            (found.file.path, path, found.item.span, found.source)
        });
        let (file, path, span, html) = match shown {
            Some((file, path, span, source)) => {
                let at = file.clone();
                let html = tokio::task::spawn_blocking(move || highlighted(&at, &source)).await?;
                (file, path, Some(span), Some(html))
            }
            None => (parsed.path.clone(), stamped.tie.name.clone(), None, None),
        };
        Ok(Some(TiedSource {
            commit: sha,
            stamped: stamped.commit,
            file,
            path,
            span,
            html,
            change: stamped.change,
            diff,
        }))
    }

    /// Stamps one tie of a chapter's section or note again, at the commit its reader was shown,
    /// keeping that commit as the tie's own and its section's or note's other ties as they were
    ///
    /// Refused where the commit is no longer the newest ingested where the tie is judged, since
    /// the reader confirmed code that has moved on since, where the tie's link names no item at
    /// it, which wants the link edited instead, and where the section or note holds no such tie.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `path` - The chapter's path from the root of the plan's docs
    /// * `anchor` - The section's anchor, `""` for a note's
    /// * `link` - The tie's link as written
    /// * `commit` - The newest ingested commit the reader was shown its item at
    /// * `asker` - Who confirms it, whose own notes they are
    #[instrument(name = "Service::confirm_tie", skip_all, err(Debug))]
    pub async fn confirm_tie(
        &self,
        plan: &PlanName,
        path: &str,
        anchor: &str,
        link: &str,
        commit: &str,
        asker: Asker<'_>,
    ) -> anyhow::Result<TieConfirmed> {
        let refused = |why: String| Ok(TieConfirmed::Refused(why));
        let user = asker.user.map(|user| user.name.as_str());
        // the tie, as stamped where its chapter keeps it
        let Some(place) = self.tie_place(plan, path, user).await? else {
            return refused(format!("no note has a page at `{path}`"));
        };
        let Some(stamped) = self.stamped(plan, place.clone(), anchor, link).await? else {
            return refused(format!("`{path}#{anchor}` holds no tie `{link}`"));
        };
        // what the reader was shown is still the newest code
        let project = stamped.at.project();
        let head = self
            .judged_head(stamped.at)
            .await?
            .map(|head| head.commit.commit.sha);
        if head.as_deref() != Some(commit) {
            let now = head.as_deref().map_or("none", short);
            return Ok(TieConfirmed::Stale(format!(
                "the code moved on from {} to {now} since `{link}` was shown, so read it again",
                short(commit)
            )));
        }
        // its link resolved there, as a checkout's confirm resolves it
        let parsed = CodeLink::parse(link)?;
        let found = self
            .found_at(project, commit, &parsed.path, |items| {
                resolve(items, &parsed).ok().cloned()
            })
            .await?;
        let Some(found) = found else {
            return refused(format!(
                "`{link}` names no item at {}: edit its section to name the item's new place",
                short(commit)
            ));
        };
        let tie = Tie {
            commit: Some(commit.to_string()),
            ..Tie::from(&found.item)
        };
        let author = asker.author();
        match place {
            // a section's row, its other ties, commit and text kept
            Place::Sections {
                project_page, home, ..
            } => {
                let plan_part = match project_page {
                    true => "",
                    false => plan.plan.as_str(),
                };
                let held = self
                    .store
                    .confirm_tie(
                        &plan.project,
                        plan_part,
                        home,
                        &paths::join("", path),
                        anchor,
                        link,
                        tie,
                        author,
                    )
                    .await?;
                match held {
                    true => Ok(TieConfirmed::Confirmed),
                    false => refused(format!("`{path}#{anchor}` holds no tie `{link}`")),
                }
            }
            // a note put again as it was read, its tie stamped anew, in the scope it is kept in
            Place::Note(stored) => {
                let StoredNote {
                    mut note,
                    version,
                    scope,
                    ..
                } = *stored;
                let Some(written) = note.written.as_mut() else {
                    return refused(format!("note `{}` keeps no stamp", note.name));
                };
                written.code.insert(link.to_string(), tie);
                let edit = NoteEdit::Put {
                    note,
                    read: Some(version),
                };
                let edited = match scope {
                    NoteScope::Plan => self.edit_note(plan, edit, &author).await?,
                    NoteScope::Project => {
                        self.edit_wide_note(WideOf::Project(&plan.project), edit, asker)
                            .await?
                    }
                    NoteScope::Mine => self.edit_wide_note(WideOf::Mine, edit, asker).await?,
                };
                Ok(match edited {
                    NoteEdited::Applied { .. } => TieConfirmed::Confirmed,
                    NoteEdited::Stale { name, .. } => TieConfirmed::Stale(format!(
                        "note `{name}` changed since it was read, so read it again"
                    )),
                    NoteEdited::Refused(problems) => TieConfirmed::Refused(
                        problems
                            .iter()
                            .map(|problem| problem.message.as_str())
                            .collect::<Vec<_>>()
                            .join("; "),
                    ),
                })
            }
        }
    }
}
