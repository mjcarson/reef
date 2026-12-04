//! The ties of a plan's pages' and repo docs' sections, and of a project's own pages' (C187), as
//! the writer's checkout stamped them
//!
//! - **A row a section,** in its plan's partition, a project's own pages' under the empty plan's
//!   name, sorted by its home, its page's or doc's path and its anchor, so one page's or doc's
//!   sections are one range of the partition.
//! - **One rule for both homes.** A put names one page's or doc's sections that hold ties. A sent
//!   section whose stored row has the same text fingerprint keeps its stamp, since its text is
//!   unchanged, unless the put confirms it still holds (C188); any other is written anew; and a
//!   stored section of that page and home that isn't sent is deleted, since it holds no ties any
//!   more.
//! - **One tie confirmed alone** from the app is stamped in its section's row, with the commit it
//!   was confirmed at as its own, and the section's other ties, commit and text kept (C191).
//! - **Every row read is checked against its full key**, so a partition hash collision is never
//!   another plan's ties.
//! - **Removed with what holds them.** A page's removal takes its ties, and a plan's or a
//!   project's removal takes its partitions'. A whole-plan write leaves them, and a section whose
//!   heading is gone is never judged.

use reef_api::{Author, SectionTies, StoredTies, TieHome, TiesPut, TiesStamped};
use reef_model::code::{Fingerprint, Tie};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tracing::instrument;

use super::Store;
use super::work::now_ms;
use crate::backend::{Backend, RowKey};
use crate::schema::{TieRow, tie_key, tie_range};

/// What a section's row keeps: the commit it was stamped at, its text's fingerprint, its ties,
/// and when and by whom
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct KeptTies {
    /// The commit the writer's checkout was at
    commit: String,
    /// The fingerprint of the section's text, trimmed
    text: Fingerprint,
    /// Each tie, by the link as written
    ties: BTreeMap<String, Tie>,
    /// When it was stamped, in milliseconds since the epoch
    at: u64,
    /// Who stamped it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    author: Author,
}

/// A row's section, read back from its key and its record, or `None` for a key no put writes
///
/// # Arguments
///
/// * `row` - The row
fn stored(row: &TieRow) -> anyhow::Result<Option<StoredTies>> {
    // its home, its path and its anchor, a newline apart
    let mut parts = row.key.splitn(3, '\n');
    let (Some(home), Some(path), Some(anchor)) = (parts.next(), parts.next(), parts.next()) else {
        return Ok(None);
    };
    let Some(home) = TieHome::parse(home) else {
        return Ok(None);
    };
    let kept: KeptTies = serde_json::from_str(&row.record)?;
    Ok(Some(StoredTies {
        home,
        path: path.to_string(),
        anchor: anchor.to_string(),
        commit: kept.commit,
        text: kept.text,
        ties: kept.ties,
        at: kept.at,
        author: kept.author,
        flagged: Vec::new(),
    }))
}

impl<B: Backend> Store<B> {
    /// The rows of a plan's sections' ties, or a project's own pages', or one page's or doc's,
    /// each checked against its full key
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name, or `""` for the project's own pages
    /// * `page` - The one page's or doc's home and path, if one is named
    async fn tie_rows(
        &self,
        project: &str,
        plan: &str,
        page: Option<(TieHome, &str)>,
    ) -> anyhow::Result<Vec<TieRow>> {
        // the range one page's sections sit in, or the whole partition
        let range = page.map(|(home, path)| tie_range(home.as_str(), path));
        let rows = self.backend.ties(project, plan, range).await?;
        // a row whose partition merely hashed the same is another plan's
        Ok(rows
            .into_iter()
            .filter(|row| row.project == project && row.plan == plan)
            .collect())
    }

    /// Puts one page's or doc's sections' ties: a section whose text is unchanged keeps its
    /// stamp unless the put confirms it, any other sent is stamped anew, and a stored one not
    /// sent is dropped
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name, or `""` for the project's own pages
    /// * `put` - The page's or doc's sections and their ties
    /// * `author` - Who stamped them, from the caller's token
    #[instrument(name = "Store::put_ties", skip_all, err(Debug))]
    pub async fn put_ties(
        &self,
        project: &str,
        plan: &str,
        put: TiesPut,
        author: Author,
    ) -> anyhow::Result<TiesStamped> {
        // what the page's sections hold now, by anchor
        let home = put.home.as_str();
        let rows = self
            .tie_rows(project, plan, Some((put.home, &put.path)))
            .await?;
        let mut held: BTreeMap<String, Fingerprint> = BTreeMap::new();
        for row in &rows {
            if let Some(section) = stored(row)?
                && section.home == put.home
                && section.path == put.path
            {
                held.insert(section.anchor, section.text);
            }
        }
        // each section sent, kept where its text is unchanged and it isn't confirmed, else
        // stamped anew
        let at = now_ms();
        let mut stamped = TiesStamped::default();
        let mut sent: BTreeSet<&str> = BTreeSet::new();
        let mut writes = Vec::new();
        for SectionTies { anchor, text, ties } in &put.sections {
            sent.insert(anchor);
            if held.get(anchor) == Some(text) && !put.confirm.contains(anchor) {
                stamped.kept += 1;
                continue;
            }
            let kept = KeptTies {
                commit: put.commit.clone(),
                text: *text,
                ties: ties.clone(),
                at,
                author: author.clone(),
            };
            writes.push(TieRow {
                project: project.to_string(),
                plan: plan.to_string(),
                key: tie_key(home, &put.path, anchor),
                record: serde_json::to_string(&kept)?,
            });
            stamped.stamped += 1;
        }
        self.backend.write_ties(writes).await?;
        // and each stored section not sent dropped, holding no ties any more
        let dropped: Vec<RowKey> = held
            .keys()
            .filter(|anchor| !sent.contains(anchor.as_str()))
            .map(|anchor| RowKey::Tie {
                project: project.to_string(),
                plan: plan.to_string(),
                key: tie_key(home, &put.path, anchor),
            })
            .collect();
        stamped.dropped = dropped.len();
        self.delete_all(dropped).await?;
        Ok(stamped)
    }

    /// Stamps one tie of one section again, apart from the section's other ties, whose commit
    /// and text it keeps, returning whether the section holds that tie (C191)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name, or `""` for the project's own pages
    /// * `home` - Where the section's page or doc is
    /// * `path` - The page's or doc's path
    /// * `anchor` - The section's anchor
    /// * `link` - The tie's link as written
    /// * `tie` - Its new stamp, with the commit it was stamped at
    /// * `author` - Who confirmed it, from the caller's token
    #[allow(clippy::too_many_arguments)]
    #[instrument(name = "Store::confirm_tie", skip_all, err(Debug))]
    pub async fn confirm_tie(
        &self,
        project: &str,
        plan: &str,
        home: TieHome,
        path: &str,
        anchor: &str,
        link: &str,
        tie: Tie,
        author: Author,
    ) -> anyhow::Result<bool> {
        // the section's row, as kept
        let key = tie_key(home.as_str(), path, anchor);
        let rows = self.tie_rows(project, plan, Some((home, path))).await?;
        let Some(row) = rows.into_iter().find(|row| row.key == key) else {
            return Ok(false);
        };
        let mut kept: KeptTies = serde_json::from_str(&row.record)?;
        // the one tie stamped anew, the rest of the section as it was
        let Some(stamp) = kept.ties.get_mut(link) else {
            return Ok(false);
        };
        *stamp = tie;
        kept.at = now_ms();
        kept.author = author;
        self.backend
            .write_ties(vec![TieRow {
                record: serde_json::to_string(&kept)?,
                ..row
            }])
            .await?;
        Ok(true)
    }

    /// The stamped sections of a plan's pages and repo docs, or of a project's own pages, or of
    /// one page or doc, in home, path and anchor order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name, or `""` for the project's own pages
    /// * `path` - The one page's or doc's path, if one is named, in either home
    #[instrument(name = "Store::ties", skip_all, err(Debug))]
    pub async fn ties(
        &self,
        project: &str,
        plan: &str,
        path: Option<&str>,
    ) -> anyhow::Result<Vec<StoredTies>> {
        // one path's rows are a range in each home, else the whole partition is read
        let rows = match path {
            Some(path) => {
                let mut rows = self
                    .tie_rows(project, plan, Some((TieHome::Page, path)))
                    .await?;
                rows.extend(
                    self.tie_rows(project, plan, Some((TieHome::Repo, path)))
                        .await?,
                );
                rows
            }
            None => self.tie_rows(project, plan, None).await?,
        };
        let mut found = Vec::with_capacity(rows.len());
        for row in &rows {
            if let Some(section) = stored(row)? {
                found.push(section);
            }
        }
        Ok(found)
    }

    /// Drops every section's ties of one page, as its removal does
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name, or `""` for the project's own pages
    /// * `path` - The page's path
    #[instrument(name = "Store::drop_page_ties", skip_all, err(Debug))]
    pub async fn drop_page_ties(
        &self,
        project: &str,
        plan: &str,
        path: &str,
    ) -> anyhow::Result<()> {
        let keys = self
            .tie_rows(project, plan, Some((TieHome::Page, path)))
            .await?
            .into_iter()
            .map(|row| RowKey::Tie {
                project: row.project,
                plan: row.plan,
                key: row.key,
            })
            .collect();
        self.delete_all(keys).await
    }

    /// The keys of every row of a plan's ties, or a project's own pages', which its removal
    /// deletes
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name, or `""` for the project's own pages
    pub(super) async fn tie_keys(&self, project: &str, plan: &str) -> anyhow::Result<Vec<RowKey>> {
        Ok(self
            .tie_rows(project, plan, None)
            .await?
            .into_iter()
            .map(|row| RowKey::Tie {
                project: row.project,
                plan: row.plan,
                key: row.key,
            })
            .collect())
    }
}

/// A page a put of ties names that its plan or project doesn't keep (C187)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoPage(pub String);

impl std::fmt::Display for NoPage {
    /// Says which page isn't kept, and where
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoPage {}
