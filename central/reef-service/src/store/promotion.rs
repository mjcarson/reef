//! What a plan's promotion keeps of its items, and the register entries a project keeps once its
//! plans promote them (C174)
//!
//! - **A row an item, in its plan's partition, keyed by its link**: `note:<name>`, `node:<ID>`
//!   or a page's path. It keeps a page's flag to promote it when its plan merges, since a page's
//!   row has no field for one, the version of the project's note or page the plan's was forked
//!   from or last promoted to, and the item's review once a merge listed it. An item with none of
//!   these keeps no row.
//! - **Written under the plan's write lock**, over the version read, so two edits of a plan's
//!   items never cross. Taking a note or a page out drops its row under the same lock, so one of
//!   that name added later is new, with no fork and no review.
//! - **A project's register entries under the empty plan's name**, keyed `<plan>/<ID>`, written
//!   under the projects' lock. A plan's removal leaves them, and its project's removal takes
//!   them.
//! - **Kept in history**: a page's flag in the page's own, a review's listing and each decision
//!   in the plan's own, `plan/<plan>`, and a register entry in its node's own.

use reef_api::{Author, Edited, ListedAs, PageEdited, PromotionKind, PromotionState, Refusal};
use reef_model::{NodeName, PlanName, RegisterEntry};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tracing::instrument;

use super::{NotRegistered, Store, history};
use crate::backend::{Backend, Expect, Written};
use crate::schema::{EVERY_PLAN, PromotionRow};

/// A plan's item's review, once its merge listed it (C174)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemReview {
    /// What the item is
    pub kind: PromotionKind,
    /// How it stood against the project's when it was listed
    pub listed: ListedAs,
    /// Why a flagged item wasn't promoted at once, if it was flagged and wasn't
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
    /// Where it stands
    pub state: PromotionState,
    /// The commit the plan's docs were read at when it was listed, if it knew one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// When it was listed, in milliseconds since the Unix epoch
    #[serde(default)]
    pub listed_at: u64,
    /// Who promoted or left it, once one did
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<Author>,
    /// When it was promoted or left, in milliseconds since the Unix epoch
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<u64>,
}

/// What a plan's promotion keeps of one of its items, as its row's JSON (C174)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemSpec {
    /// Whether a page is flagged to promote when its plan merges; a note keeps its own flag
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub promote: bool,
    /// The version of the project's note or page the plan's was forked from or last promoted to
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<u64>,
    /// The item's review, once a merge listed it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ItemReview>,
}

impl ItemSpec {
    /// Whether it keeps nothing, so its row can go
    fn is_empty(&self) -> bool {
        *self == ItemSpec::default()
    }
}

/// What an item's row keeps, read from its JSON
///
/// # Arguments
///
/// * `row` - The item's row
fn item_of(row: &PromotionRow) -> anyhow::Result<ItemSpec> {
    serde_json::from_str(&row.spec).map_err(|error| {
        anyhow::anyhow!(
            "item `{}` of `{}/{}` doesn't read: {error}",
            row.key,
            row.project,
            row.plan
        )
    })
}

/// Whether an item's row flags it to promote, as a page's does
///
/// # Arguments
///
/// * `row` - The item's row
pub(super) fn item_flagged(row: &PromotionRow) -> anyhow::Result<bool> {
    Ok(item_of(row)?.promote)
}

/// A register entry, read from its row's JSON
///
/// # Arguments
///
/// * `row` - The entry's row
fn entry_of(row: &PromotionRow) -> anyhow::Result<RegisterEntry> {
    serde_json::from_str(&row.spec).map_err(|error| {
        anyhow::anyhow!(
            "register entry `{}` of project `{}` doesn't read: {error}",
            row.key,
            row.project
        )
    })
}

impl<B: Backend> Store<B> {
    /// The promotion rows of a plan's partition, or of a project's register entries, or the one
    /// of a key, each checked against its full key
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within it, or [`EVERY_PLAN`] for the project's entries
    /// * `key` - The one row's key, or `None` for all of them
    pub(super) async fn promotion_rows(
        &self,
        project: &str,
        plan: &str,
        key: Option<&str>,
    ) -> anyhow::Result<Vec<PromotionRow>> {
        let rows = self.backend.promotions(project, plan, key).await?;
        // a partition whose key collides with another's holds the other's rows too, so only
        // this one's are kept
        Ok(rows
            .into_iter()
            .filter(|row| {
                row.project == project && row.plan == plan && key.is_none_or(|key| row.key == key)
            })
            .collect())
    }

    /// Reads what a plan's promotion keeps of its items, by key
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Store::items", skip_all, fields(plan = %plan), err(Debug))]
    pub async fn items(&self, plan: &PlanName) -> anyhow::Result<BTreeMap<String, ItemSpec>> {
        // never while a write of the plan is under way, and only of a plan that is listed
        let _read = self.reading(plan).await;
        self.plan_row(plan).await?;
        let rows = self.promotion_rows(&plan.project, &plan.plan, None).await?;
        rows.iter()
            .map(|row| Ok((row.key.clone(), item_of(row)?)))
            .collect()
    }

    /// Edits what a plan's promotion keeps of some of its items, under the plan's write lock, and
    /// keeps the edit in the plan's own history
    ///
    /// Each key is handed to `edit` with what its row keeps, or nothing for an item with no row.
    /// An item `edit` leaves as it was is not written, and one it leaves keeping nothing loses its
    /// row. The plan's history keeps `told` under `plan/<plan>`, if it tells anything.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `keys` - The items' keys
    /// * `edit` - Edits one item's spec in place
    /// * `author` - Who edits them
    /// * `told` - What the plan's history keeps of the edit
    #[instrument(name = "Store::edit_items", skip_all, fields(plan = %plan), err(Debug))]
    pub async fn edit_items<F>(
        &self,
        plan: &PlanName,
        keys: &[String],
        mut edit: F,
        author: &Author,
        told: Vec<Edited>,
    ) -> anyhow::Result<BTreeMap<String, ItemSpec>>
    where
        F: FnMut(&str, &mut ItemSpec) + Send,
    {
        // one write to this plan at a time, and only of a plan that is listed
        let _write = self.writing(plan).await;
        self.plan_row(plan).await?;
        // what each item keeps now
        let rows = self.promotion_rows(&plan.project, &plan.plan, None).await?;
        let mut stored: BTreeMap<String, PromotionRow> =
            rows.into_iter().map(|row| (row.key.clone(), row)).collect();
        let mut after = BTreeMap::new();
        for key in keys {
            // each item edited in place, and written only if that changed it
            let row = stored.remove(key);
            let before = row.as_ref().map(item_of).transpose()?.unwrap_or_default();
            let mut spec = before.clone();
            edit(key, &mut spec);
            if spec != before {
                self.land_item(plan, key, row, &spec).await?;
            }
            after.insert(key.clone(), spec);
        }
        // and the plan's history told of it
        if !told.is_empty() {
            let pending = history::Pending {
                subject: history::plan_subject(plan),
                version: None,
                edits: told,
                went_done: false,
            };
            self.keep_edits(&plan.project, author, false, vec![pending])
                .await;
        }
        Ok(after)
    }

    /// Writes one item's spec over its row, one version on, or deletes the row once it keeps
    /// nothing
    ///
    /// The caller holds the plan's write lock and read the row, so a write refused here was made
    /// by another process.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `key` - The item's key
    /// * `row` - The item's row as read, if it had one
    /// * `spec` - What it keeps now
    pub(super) async fn land_item(
        &self,
        plan: &PlanName,
        key: &str,
        row: Option<PromotionRow>,
        spec: &ItemSpec,
    ) -> anyhow::Result<()> {
        let written = match (row, spec.is_empty()) {
            // an item that keeps nothing has no row, so one it had is deleted
            (None, true) => return Ok(()),
            (Some(row), true) => self.backend.delete_promotion(&row).await?,
            // one that keeps something is written over the version read, or as new
            (row, false) => {
                let (version, expect) = match &row {
                    Some(row) => (row.version + 1, Expect::Version(row.version)),
                    None => (1, Expect::Absent),
                };
                let new = PromotionRow {
                    project: plan.project.clone(),
                    plan: plan.plan.clone(),
                    key: key.to_string(),
                    version,
                    spec: serde_json::to_string(spec)?,
                };
                self.backend.write_promotion(new, expect).await?
            }
        };
        if let Written::Refused(refusal) = written {
            anyhow::bail!(
                "item `{key}` of plan `{plan}` changed under this write ({refusal}): another \
                 process wrote it"
            );
        }
        Ok(())
    }

    /// Drops what a plan's promotion keeps of an item, as taking its note or page out does, so
    /// one of its name added later is new
    ///
    /// The caller holds the plan's write lock.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `key` - The item's key
    pub(super) async fn drop_item(&self, plan: &PlanName, key: &str) -> anyhow::Result<()> {
        let rows = self
            .promotion_rows(&plan.project, &plan.plan, Some(key))
            .await?;
        for row in rows {
            let written = self.backend.delete_promotion(&row).await?;
            if let Written::Refused(refusal) = written {
                anyhow::bail!(
                    "item `{key}` of plan `{plan}` changed under its removal ({refusal}): another \
                     process wrote it"
                );
            }
        }
        Ok(())
    }

    /// Records that a plan's own note or page was forked from its project's at a version, flagged
    /// to promote, under the plan's write lock the fork was written under
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `key` - The item's key
    /// * `from` - The version of the project's note or page it was forked from
    /// * `flag` - Whether to flag it in its row, as a page is, since a note keeps its own flag
    pub(super) async fn keep_fork(
        &self,
        plan: &PlanName,
        key: &str,
        from: u64,
        flag: bool,
    ) -> anyhow::Result<()> {
        // a new item, so whatever its row kept goes, its review with it
        let row = self
            .promotion_rows(&plan.project, &plan.plan, Some(key))
            .await?
            .into_iter()
            .next();
        let spec = ItemSpec {
            promote: flag,
            base: Some(from),
            review: None,
        };
        self.land_item(plan, key, row, &spec).await
    }

    /// Flags one of a plan's own pages to promote when the plan merges, or clears its flag,
    /// leaving its text as it is (C174)
    ///
    /// A page the plan hasn't is [`PageEdited::Stale`]. The flag is kept in the page's history,
    /// unless it was set as it was.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `path` - The page's path
    /// * `promote` - Whether to promote it
    /// * `author` - Who flags it
    #[instrument(name = "Store::flag_page", skip_all, fields(plan = %plan, path), err(Debug))]
    pub async fn flag_page(
        &self,
        plan: &PlanName,
        path: &str,
        promote: bool,
        author: &Author,
    ) -> anyhow::Result<PageEdited> {
        // one write to this plan at a time, so the page found is the one flagged
        let _write = self.writing(plan).await;
        let row = self.plan_row(plan).await?;
        let pages = self
            .page_revision(plan, row.pages_current, Some(path))
            .await?;
        let Some(page) = pages.into_iter().next() else {
            return Ok(PageEdited::Stale {
                path: path.to_string(),
                refusal: Refusal::Missing,
            });
        };
        // the flag set in its row, unless it is set so already
        let stored = self
            .promotion_rows(&plan.project, &plan.plan, Some(path))
            .await?
            .into_iter()
            .next();
        let mut spec = stored
            .as_ref()
            .map(item_of)
            .transpose()?
            .unwrap_or_default();
        if spec.promote != promote {
            spec.promote = promote;
            self.land_item(plan, path, stored, &spec).await?;
            // and kept in the page's history, as a note's flag is
            let pending = history::Pending {
                subject: history::page_subject(plan, path),
                version: Some(page.version),
                edits: vec![Edited::Keys {
                    keys: vec!["promote".to_string()],
                }],
                went_done: false,
            };
            self.keep_edits(&plan.project, author, false, vec![pending])
                .await;
        }
        Ok(PageEdited::Applied {
            version: Some(page.version),
        })
    }

    /// Lists a project's register entries, in key order: the features and issues its plans
    /// promoted (C174)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Store::register_entries", skip_all, err(Debug))]
    pub async fn register_entries(&self, project: &str) -> anyhow::Result<Vec<RegisterEntry>> {
        // only of a project that is registered
        if self.project(project).await?.is_none() {
            return Err(NotRegistered(project.to_string()).into());
        }
        let rows = self.promotion_rows(project, EVERY_PLAN, None).await?;
        rows.iter().map(entry_of).collect()
    }

    /// Keeps a feature or an issue as one of its project's register entries, over any its plan
    /// promoted before, and tells its node's history it was promoted (C174)
    ///
    /// The entry is written under the projects' lock, so two promotions of it never cross.
    /// Returns whether it replaced one.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `entry` - The entry
    /// * `author` - Who promotes it
    #[instrument(name = "Store::keep_register_entry", skip_all, err(Debug))]
    pub async fn keep_register_entry(
        &self,
        project: &str,
        entry: &RegisterEntry,
        author: &Author,
    ) -> anyhow::Result<bool> {
        // one edit of the project's entries at a time, of a project that is registered
        let _registering = self.projects.lock().await;
        if self.project(project).await?.is_none() {
            return Err(NotRegistered(project.to_string()).into());
        }
        // written over the one kept before, or as new
        let key = entry.key();
        let stored = self
            .promotion_rows(project, EVERY_PLAN, Some(&key))
            .await?
            .into_iter()
            .next();
        let (version, expect) = match &stored {
            Some(row) => (row.version + 1, Expect::Version(row.version)),
            None => (1, Expect::Absent),
        };
        let row = PromotionRow {
            project: project.to_string(),
            plan: EVERY_PLAN.to_string(),
            key: key.clone(),
            version,
            spec: serde_json::to_string(entry)?,
        };
        if let Written::Refused(refusal) = self.backend.write_promotion(row, expect).await? {
            anyhow::bail!(
                "register entry `{key}` of project `{project}` changed under this write \
                 ({refusal}): another process wrote it"
            );
        }
        // and the node's own history told where it went
        let plan = PlanName::new(project, &entry.plan)?;
        let node = NodeName::new(plan, entry.node.clone())?;
        let pending = history::Pending {
            subject: history::node_subject(&node),
            version: None,
            edits: vec![Edited::Promoted {
                plan: entry.plan.clone(),
                node: Some(entry.node.clone()),
                commit: entry.commit.clone(),
            }],
            went_done: false,
        };
        self.keep_edits(project, author, false, vec![pending]).await;
        Ok(stored.is_some())
    }
}
