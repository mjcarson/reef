//! The service's attachments: the screenshots and casts kept with a plan's nodes (C133)
//!
//! - **Kept on a node of a listed plan.** A put names a node its plan has now, else it is refused
//!   as not found. A read or a removal names any node, so what a removed node left can still be
//!   read and taken out.
//! - **Each put or removal is a change**, [`Change::AttachmentsChanged`], to the node's plan, so a
//!   sidebar and its History tab read it again.

use reef_api::{Attached, Attachment, Author, Change, Detached};
use reef_model::{NodeName, PlanName};
use tracing::instrument;

use super::Service;
use crate::backend::Backend;

impl<B: Backend> Service<B> {
    /// Lists a node's attachments, by name
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    #[instrument(name = "Service::attachments", skip_all, err(Debug))]
    pub async fn attachments(&self, node: &NodeName) -> anyhow::Result<Vec<Attachment>> {
        self.store.attachments(node).await
    }

    /// Lists every attachment of a plan's nodes, by node in written order, then by name
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Service::plan_attachments", skip_all, err(Debug))]
    pub async fn plan_attachments(&self, plan: &PlanName) -> anyhow::Result<Vec<Attachment>> {
        self.store.plan_attachments(plan).await
    }

    /// Reads one of a node's attachments with its bytes, or `None` if it has none of that name
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `name` - The attachment's name
    #[instrument(name = "Service::attachment", skip(self), err(Debug))]
    pub async fn attachment(
        &self,
        node: &NodeName,
        name: &str,
    ) -> anyhow::Result<Option<(Attachment, Vec<u8>)>> {
        self.store.attachment(node, name).await
    }

    /// Attaches bytes to a node under a name, and tells the change stream
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `name` - The attachment's name
    /// * `bytes` - Its bytes
    /// * `author` - Who attaches it, from the caller's token
    #[instrument(
        name = "Service::put_attachment",
        skip(self, bytes, author),
        err(Debug)
    )]
    pub async fn put_attachment(
        &self,
        node: &NodeName,
        name: &str,
        bytes: &[u8],
        author: &Author,
    ) -> anyhow::Result<Attached> {
        let attached = self.store.put_attachment(node, name, bytes, author).await?;
        // the node's plan hears of it
        self.publish(Change::AttachmentsChanged {
            node: node.clone(),
            name: name.to_string(),
        });
        Ok(attached)
    }

    /// Removes one of a node's attachments, unless its node names it, and tells the change
    /// stream if it was removed
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `name` - The attachment's name
    /// * `author` - Who removes it, from the caller's token
    #[instrument(name = "Service::remove_attachment", skip(self, author), err(Debug))]
    pub async fn remove_attachment(
        &self,
        node: &NodeName,
        name: &str,
        author: &Author,
    ) -> anyhow::Result<Detached> {
        let detached = self.store.remove_attachment(node, name, author).await?;
        // the node's plan hears of a removal, never of a refusal
        if detached == Detached::Removed {
            self.publish(Change::AttachmentsChanged {
                node: node.clone(),
                name: name.to_string(),
            });
        }
        Ok(detached)
    }
}
