//! Each node's attachments: a row a name in its node's partition, and its bytes an object in the
//! attachments' bucket (C133)
//!
//! - **A row a name, in its node's partition,** keyed by project and `plan/id` as the node's
//!   revisions are, so a node's attachments are listed by reading one partition. Shoal's buckets
//!   list no prefix, so the rows are the listing, and an object is reached only through its row.
//! - **An object a write, at a path of its own.** Each put writes its bytes at a fresh path,
//!   `attachment/<32 hex>`, then the row naming it, then deletes the object the row named before.
//!   A put killed between the two leaves an object no row names, which nothing reads, and the
//!   attachment as it was. A move rewrites the rows alone, since the objects are named by them.
//! - **Writes take the plan's write lock.** A removal is judged against its node's text, which a
//!   put of the node changes under the same lock, so neither lands between the other's read and
//!   write. Reads take the plan's read lock, as every read of a plan does.
//! - **Each write is kept in its node's history**, with no version, since an attachment leaves the
//!   node's spec as it was.

use reef_api::{Attached, Attachment, AttachmentKind, Author, Detached, Edited};
use reef_model::{Diagnostic, NodeName, PlanName, check_attachment};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use tracing::instrument;

use super::work::now_ms;
use super::{Store, history};
use crate::backend::{Backend, Expect, Written};
use crate::schema::AttachmentRow;

/// What an attachment row keeps as JSON: everything of an attachment but its node, name and
/// version
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    /// What it is
    kind: AttachmentKind,
    /// How many bytes it holds
    size: u64,
    /// The SHA-256 of its bytes, in lowercase hex
    sha256: String,
    /// The path of the object its bytes are kept at
    object: String,
    /// Who attached it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    author: Author,
    /// When it was attached, in milliseconds since the epoch
    at: u64,
}

/// A node an attachment was written to that its plan doesn't have
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoNode {
    /// The node's full name
    pub node: NodeName,
}

impl fmt::Display for NoNode {
    /// Say which node the plan doesn't have
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` has no node `{}`", self.node.plan, self.node.id)
    }
}

impl std::error::Error for NoNode {}

/// An attachment asked for that its node doesn't have
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoAttachment {
    /// The node's full name
    pub node: NodeName,
    /// The attachment's name
    pub name: String,
}

impl fmt::Display for NoAttachment {
    /// Say which attachment the node doesn't have
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` has no attachment `{}`", self.node, self.name)
    }
}

impl std::error::Error for NoAttachment {}

/// The prefix every attachment's object path starts with
const OBJECT_PREFIX: &str = "attachment/";

/// The path of the object an attachment row names, for a removal of its plan or project (C79)
///
/// # Arguments
///
/// * `row` - The attachment's row
pub(super) fn object_of(row: &AttachmentRow) -> anyhow::Result<String> {
    // the record names it beside everything else of the attachment's
    let kept: Kept = serde_json::from_str(&row.record).map_err(|error| {
        anyhow::anyhow!(
            "attachment `{}` of `{}` in `{}` doesn't read as one: {error}",
            row.name,
            row.node,
            row.project
        )
    })?;
    Ok(kept.object)
}

impl<B: Backend> Store<B> {
    /// Lists one node's attachments, by name
    ///
    /// A node the plan doesn't have may still have attachments, kept from before it was removed,
    /// so its id is not checked against the plan.
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    #[instrument(name = "Store::attachments", skip_all, fields(node = %node), err(Debug))]
    pub async fn attachments(&self, node: &NodeName) -> anyhow::Result<Vec<Attachment>> {
        // never while a write of the plan is under way, and only of a plan that is listed
        let _read = self.reading(&node.plan).await;
        self.plan_row(&node.plan).await?;
        let rows = self.attachment_rows(node, None).await?;
        rows.iter().map(|row| attachment_of(node, row)).collect()
    }

    /// Lists every attachment of a plan's nodes, by node in the plan's written order, then by
    /// name
    ///
    /// Each node of the plan's current revision is read, a partition each, as export reads them.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Store::plan_attachments", skip_all, fields(plan = %plan), err(Debug))]
    pub async fn plan_attachments(&self, plan: &PlanName) -> anyhow::Result<Vec<Attachment>> {
        // the plan's nodes, in written order
        let listing = self.list(plan).await?;
        // never while a write of the plan is under way
        let _read = self.reading(plan).await;
        let mut attachments = Vec::new();
        for stored in &listing.nodes {
            // each node's partition, whole
            let node = plan.node(stored.spec.id.as_str())?;
            for row in self.attachment_rows(&node, None).await? {
                attachments.push(attachment_of(&node, &row)?);
            }
        }
        Ok(attachments)
    }

    /// Reads one of a node's attachments with its bytes, or `None` if the node has none of that
    /// name
    ///
    /// The bytes are checked against the size and SHA-256 its row keeps, so a row whose object
    /// went missing or changed is a failure rather than served as the attachment.
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `name` - The attachment's name
    #[instrument(name = "Store::attachment", skip_all, fields(node = %node, name), err(Debug))]
    pub async fn attachment(
        &self,
        node: &NodeName,
        name: &str,
    ) -> anyhow::Result<Option<(Attachment, Vec<u8>)>> {
        // never while a write of the plan is under way, and only of a plan that is listed
        let _read = self.reading(&node.plan).await;
        self.plan_row(&node.plan).await?;
        // the one row, and the object it names
        let Some(row) = self
            .attachment_rows(node, Some(name))
            .await?
            .into_iter()
            .next()
        else {
            return Ok(None);
        };
        let kept = kept_of(&row)?;
        let Some(bytes) = self.backend.get_object(&kept.object).await? else {
            anyhow::bail!("`{node}`'s attachment `{name}` names an object that isn't kept");
        };
        // which must be the bytes the row says it holds
        if bytes.len() as u64 != kept.size || hex(&Sha256::digest(&bytes)) != kept.sha256 {
            anyhow::bail!("`{node}`'s attachment `{name}` doesn't hold the bytes its row says");
        }
        Ok(Some((attachment_of(node, &row)?, bytes)))
    }

    /// Attaches bytes to a node under a name, in place of any it had of that name
    ///
    /// The name must say a kind the bytes are, and the bytes may hold no more than the cap. The
    /// node must be in the plan's current revision.
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `name` - The attachment's name
    /// * `bytes` - Its bytes
    /// * `author` - Who attaches it
    #[instrument(name = "Store::put_attachment", skip(self, bytes, author), fields(node = %node), err(Debug))]
    pub async fn put_attachment(
        &self,
        node: &NodeName,
        name: &str,
        bytes: &[u8],
        author: &Author,
    ) -> anyhow::Result<Attached> {
        // the name and the bytes agree, and fit, before anything is read or written
        let kind = check_attachment(name, bytes)?;
        // judged against the node's text under the plan's write lock
        let _write = self.writing(&node.plan).await;
        let row = self.plan_row(&node.plan).await?;
        // only a node the plan has now takes one
        if self
            .revision(&node.plan, row.current, Some(&node.id))
            .await?
            .is_empty()
        {
            return Err(NoNode { node: node.clone() }.into());
        }
        // the attachment of the name it replaces, if there is one
        let before = self
            .attachment_rows(node, Some(name))
            .await?
            .into_iter()
            .next();
        let replaced = before.as_ref().map(kept_of).transpose()?;
        // its bytes first, at a path of their own, so the attachment as it stands still reads
        let object = object_path()?;
        self.backend
            .put_object(&object, bytes, kind.content_type())
            .await?;
        // then the row naming them, over the version read
        let kept = Kept {
            kind,
            size: bytes.len() as u64,
            sha256: hex(&Sha256::digest(bytes)),
            object: object.clone(),
            author: author.clone(),
            at: now_ms(),
        };
        let (version, expect) = match &before {
            Some(before) => (before.version + 1, Expect::Version(before.version)),
            None => (1, Expect::Absent),
        };
        let written = AttachmentRow {
            project: node.plan.project.clone(),
            node: node_key(node),
            name: name.to_string(),
            version,
            record: serde_json::to_string(&kept)?,
        };
        match self
            .backend
            .write_attachment(written.clone(), expect)
            .await?
        {
            Written::Applied => {}
            // only this process writes, under the lock, so another writer got in some other way
            Written::Refused(refusal) => {
                self.drop_object(&object).await;
                anyhow::bail!("`{node}`'s attachment `{name}` moved under its write: {refusal:?}");
            }
        }
        // the bytes it replaced are named by nothing now
        if let Some(replaced) = &replaced {
            self.drop_object(&replaced.object).await;
        }
        // kept in the node's history once it has landed, under the same lock
        let pending = history::Pending {
            subject: history::node_subject(node),
            version: None,
            edits: vec![Edited::Attached {
                name: name.to_string(),
                size: kept.size,
                replaced: replaced.is_some(),
            }],
            went_done: false,
        };
        self.keep_edits(&node.plan.project, author, false, vec![pending])
            .await;
        Ok(Attached {
            attachment: attachment_of(node, &written)?,
            replaced: replaced.is_some(),
        })
    }

    /// Removes one of a node's attachments, unless its node's text or evidence names it
    ///
    /// A node the plan doesn't have names nothing, so an attachment it left is removed.
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `name` - The attachment's name
    /// * `author` - Who removes it
    #[instrument(name = "Store::remove_attachment", skip(self, author), fields(node = %node), err(Debug))]
    pub async fn remove_attachment(
        &self,
        node: &NodeName,
        name: &str,
        author: &Author,
    ) -> anyhow::Result<Detached> {
        // judged against the node's text under the plan's write lock
        let _write = self.writing(&node.plan).await;
        let row = self.plan_row(&node.plan).await?;
        // the attachment, which must be kept
        let Some(before) = self
            .attachment_rows(node, Some(name))
            .await?
            .into_iter()
            .next()
        else {
            return Err(NoAttachment {
                node: node.clone(),
                name: name.to_string(),
            }
            .into());
        };
        let kept = kept_of(&before)?;
        // refused while its node names it, which would leave a link to nothing
        let stored = self
            .revision(&node.plan, row.current, Some(&node.id))
            .await?;
        if let Some(stored) = stored.first()
            && reef_render::links::attachments_named(&stored.spec, &stored.body).contains(name)
        {
            return Ok(Detached::Refused(vec![Diagnostic {
                source: node.to_string(),
                line: None,
                message: format!(
                    "it names its attachment `{name}`, so that can't be removed: take it out of \
                     the node's text and evidence first"
                ),
            }]));
        }
        // the row over the version read, then the bytes it named
        match self.backend.delete_attachment(&before).await? {
            Written::Applied => {}
            Written::Refused(refusal) => {
                anyhow::bail!(
                    "`{node}`'s attachment `{name}` moved under its removal: {refusal:?}"
                );
            }
        }
        self.drop_object(&kept.object).await;
        // kept in the node's history once it has landed, under the same lock
        let pending = history::Pending {
            subject: history::node_subject(node),
            version: None,
            edits: vec![Edited::Detached {
                name: name.to_string(),
            }],
            went_done: false,
        };
        self.keep_edits(&node.plan.project, author, false, vec![pending])
            .await;
        Ok(Detached::Removed)
    }

    /// The attachment rows of a node's partition, or the one of a name, each checked against its
    /// full key
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `name` - The one attachment's name, or `None` for all of them
    pub(super) async fn attachment_rows(
        &self,
        node: &NodeName,
        name: Option<&str>,
    ) -> anyhow::Result<Vec<AttachmentRow>> {
        let key = node_key(node);
        let rows = self
            .backend
            .attachments(&node.plan.project, &key, name)
            .await?;
        // a partition whose key collides with another's holds the other's rows too, so only
        // this node's are kept
        Ok(rows
            .into_iter()
            .filter(|row| {
                row.project == node.plan.project
                    && row.node == key
                    && name.is_none_or(|name| row.name == name)
            })
            .collect())
    }

    /// Deletes an object no row names any more, warning rather than failing if it can't
    ///
    /// An object left behind is named by nothing and never read, so its write still stands.
    ///
    /// # Arguments
    ///
    /// * `object` - The object's path
    async fn drop_object(&self, object: &str) {
        if let Err(error) = self.backend.delete_object(object).await {
            tracing::warn!(object, error = %format!("{error:#}"), "an attachment's old bytes weren't deleted");
        }
    }
}

/// The key a node's attachments are kept under in its project's partition, `plan/id`
///
/// # Arguments
///
/// * `node` - The node's full name
pub(super) fn node_key(node: &NodeName) -> String {
    format!("{}/{}", node.plan.plan, node.id)
}

/// An attachment row's record, read
///
/// # Arguments
///
/// * `row` - The row as read
fn kept_of(row: &AttachmentRow) -> anyhow::Result<Kept> {
    serde_json::from_str(&row.record)
        .map_err(|error| anyhow::anyhow!("attachment `{}` doesn't read: {error}", row.name))
}

/// An attachment as a listing tells it, from its node and its row
///
/// # Arguments
///
/// * `node` - The node's full name
/// * `row` - The row as read
fn attachment_of(node: &NodeName, row: &AttachmentRow) -> anyhow::Result<Attachment> {
    let kept = kept_of(row)?;
    Ok(Attachment {
        node: node.id.clone(),
        name: row.name.clone(),
        kind: kept.kind,
        size: kept.size,
        sha256: kept.sha256,
        author: kept.author,
        at: kept.at,
    })
}

/// A fresh path for an attachment's object: the prefix, then 32 random hex digits
fn object_path() -> anyhow::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| anyhow::anyhow!("no randomness for an attachment's path: {error}"))?;
    Ok(format!("{OBJECT_PREFIX}{}", hex(&bytes)))
}

/// Bytes as lowercase hex
///
/// # Arguments
///
/// * `bytes` - The bytes
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
