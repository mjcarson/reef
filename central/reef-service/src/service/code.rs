//! The service's code (C186): what the CLI's ingest sends of each commit, and reads of it, from
//! the store alone
//!
//! - **The service parses nothing and clones nothing.** Each blob's items come from the CLI that
//!   read them in its own checkout, so a project registered by its URL and a local one keep the
//!   same, and every read is answered with no repo.
//! - **A plan reads the newest commit ingested on the branch it follows:** the one its branch
//!   row names, else its project's own, the branch a remote project was registered by or a local
//!   project's working tree's.
//! - **A name finds its item exactly, else by its plain name,** so `Rust::items` finds
//!   `<Rust as Grammar>::items` where no other item of the file has that plain name, and one that
//!   finds several is refused, naming them.
//! - **A walker newer than the service's is refused** (C204): the service would keep its items
//!   without what that walker adds, such as a fn's signature, under the newer version, so the
//!   service upgraded later would never be sent them again.

use reef_api::code::{CODE_TEXT_MAX, CODE_VERSION, CodeLacking, CodeLacks, named};
use reef_api::{
    AddCodeBlobs, AddCodeCommit, Author, CodeBlob, CodeBlobsAdded, CodeCommitAdded, CodeFile,
    CodeFileItems, CodeHead, CodeSource, Project, StoredCommit,
};
use reef_model::PlanName;
use tracing::instrument;

use super::Service;
use crate::backend::Backend;
use crate::store::{NoCode, Unkeepable};
use crate::tree;

/// Refuses code a walker newer than this service's found, whose items it would keep without
/// what that walker adds (C204)
///
/// # Arguments
///
/// * `version` - The walker's version
fn known_version(version: u32) -> anyhow::Result<()> {
    if version > CODE_VERSION {
        return Err(Unkeepable(format!(
            "this code was read by walker version {version}, newer than this service's \
             {CODE_VERSION}: upgrade reef-serve before ingesting with this reef"
        ))
        .into());
    }
    Ok(())
}

impl<B: Backend> Service<B> {
    /// Which of a commit's blobs a project's code lacks items for, and whether it keeps the
    /// commit already
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `lacks` - The walker's version, the commit and its blobs
    #[instrument(name = "Service::code_lacks", skip_all, err(Debug))]
    pub async fn code_lacks(
        &self,
        project: &str,
        lacks: &CodeLacks,
    ) -> anyhow::Result<CodeLacking> {
        // refused if the project isn't registered, or the walker is newer than this service's
        self.project_named(project).await?;
        known_version(lacks.version)?;
        self.store.code_lacking(project, lacks).await
    }

    /// Keeps blobs of a project's code, each with its text and items
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `add` - The walker's version and the blobs
    #[instrument(name = "Service::add_code_blobs", skip_all, err(Debug))]
    pub async fn add_code_blobs(
        &self,
        project: &str,
        add: &AddCodeBlobs,
    ) -> anyhow::Result<CodeBlobsAdded> {
        // refused if the project isn't registered, or the walker is newer than this service's
        self.project_named(project).await?;
        known_version(add.version)?;
        // a text past what a blob keeps is refused, as the ingest never sends one
        if let Some(blob) = add.blobs.iter().find(|blob| {
            blob.text
                .as_ref()
                .is_some_and(|text| text.len() > CODE_TEXT_MAX)
        }) {
            return Err(Unkeepable(format!(
                "blob {} holds more than {CODE_TEXT_MAX} bytes of text: send it as too large",
                blob.id
            ))
            .into());
        }
        let kept = self.store.add_code_blobs(project, add).await?;
        Ok(CodeBlobsAdded { kept })
    }

    /// Keeps a commit of a project's code once every blob it names is kept, making it its
    /// branch's newest
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `add` - The commit's code and its branch
    /// * `author` - Who ingested it, from the caller's token
    #[instrument(name = "Service::add_code_commit", skip_all, err(Debug))]
    pub async fn add_code_commit(
        &self,
        project: &str,
        add: AddCodeCommit,
        author: &Author,
    ) -> anyhow::Result<CodeCommitAdded> {
        // refused if the project isn't registered, or the walker is newer than this service's
        self.project_named(project).await?;
        known_version(add.commit.version)?;
        let added = self
            .store
            .add_code_commit(project, add, author.clone())
            .await?;
        // a branch whose code is searched is moved to its new head, apart (C206)
        if let Some(head) = &added.head {
            self.code_moved(project, &head.branch);
        }
        Ok(added)
    }

    /// One ingested commit of a project's code, or `None` if it isn't ingested
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's full id
    #[instrument(name = "Service::code_commit", skip_all, err(Debug))]
    pub async fn code_commit(
        &self,
        project: &str,
        sha: &str,
    ) -> anyhow::Result<Option<StoredCommit>> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        self.store.code_commit(project, sha).await
    }

    /// The newest commit ingested on the branch a plan follows, or `None` if none is
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Service::plan_code", skip_all, err(Debug))]
    pub async fn plan_code(&self, plan: &PlanName) -> anyhow::Result<Option<CodeHead>> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        let project = self.project_named(&plan.project).await?;
        // the branch its row names, else its project's own
        let branch = match self.store.plan_branch(plan).await? {
            Some(branch) => Some(branch),
            None => self.own_branch(&project).await?,
        };
        match branch {
            Some(branch) => self.store.code_head(&plan.project, &branch).await,
            // a local project's working tree on a detached HEAD follows no branch
            None => Ok(None),
        }
    }

    /// A project's own branch: the one a remote project was registered by, else the one a
    /// local project's working tree has checked out, or `None` on a detached HEAD
    ///
    /// # Arguments
    ///
    /// * `project` - The project
    pub(super) async fn own_branch(&self, project: &Project) -> anyhow::Result<Option<String>> {
        match &project.remote {
            // a remote project's is the branch it was registered by
            Some(remote) => Ok(Some(remote.branch.clone())),
            // a local project's is its working tree's, read off the async threads
            None => {
                let repo = project.repo.clone();
                let read = tokio::task::spawn_blocking(move || tree::head_of(&repo)).await?;
                let (branch, _) = read.map_err(|error| {
                    anyhow::anyhow!(
                        "plan of project `{}` follows its project's own branch, which its repo \
                         at {} names, and that can't be read ({error:#}): name a branch with \
                         `reef plan branch`",
                        project.name,
                        project.repo.display()
                    )
                })?;
                Ok(branch)
            }
        }
    }

    /// One file of an ingested commit, and its blob as kept
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's full id
    /// * `path` - The file's path from the repo's root
    async fn code_file(
        &self,
        project: &str,
        sha: &str,
        path: &str,
    ) -> anyhow::Result<(CodeFile, CodeBlob)> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        // the commit, the file it holds at the path, and that file's blob
        let commit = self.store.code_commit(project, sha).await?.ok_or_else(|| {
            NoCode(format!(
                "commit {sha} isn't ingested in project `{project}`"
            ))
        })?;
        let file = commit
            .commit
            .files
            .iter()
            .find(|file| file.path == path)
            .cloned()
            .ok_or_else(|| NoCode(format!("commit {sha} has no file `{path}` a grammar reads")))?;
        let blob = self
            .store
            .code_blob(project, &file.blob, commit.commit.version)
            .await?
            .ok_or_else(|| NoCode(format!("blob {} of `{path}` isn't kept", file.blob)))?;
        Ok((file, blob))
    }

    /// One file's items at an ingested commit
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's full id
    /// * `path` - The file's path from the repo's root
    #[instrument(name = "Service::code_items", skip_all, err(Debug))]
    pub async fn code_items(
        &self,
        project: &str,
        sha: &str,
        path: &str,
    ) -> anyhow::Result<CodeFileItems> {
        let (file, blob) = self.code_file(project, sha, path).await?;
        Ok(CodeFileItems {
            commit: sha.to_string(),
            file,
            items: blob.items,
            unread: blob.unread,
        })
    }

    /// One item's source at an ingested commit, or a whole file's
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's full id
    /// * `path` - The file's path from the repo's root
    /// * `name` - The item's name in the file, or its plain name, or `None` for the whole file
    #[instrument(name = "Service::code_source", skip_all, err(Debug))]
    pub async fn code_source(
        &self,
        project: &str,
        sha: &str,
        path: &str,
        name: Option<&str>,
    ) -> anyhow::Result<CodeSource> {
        let (file, blob) = self.code_file(project, sha, path).await?;
        // a file too large or not UTF-8 keeps no text to show
        let Some(text) = blob.text else {
            let why = blob.unread.map_or("unread", |unread| unread.label());
            return Err(NoCode(format!("`{path}` at {sha} keeps no text: it is {why}")).into());
        };
        // the whole file, or the one item the name finds
        let Some(name) = name else {
            return Ok(CodeSource {
                commit: sha.to_string(),
                path: file.module.clone(),
                file,
                item: None,
                text,
            });
        };
        let item = match named(&blob.items, name).as_slice() {
            [item] => (*item).clone(),
            [] => {
                return Err(NoCode(format!("`{path}` at {sha} has no item named `{name}`")).into());
            }
            several => {
                let names: Vec<&str> = several.iter().map(|item| item.name.as_str()).collect();
                return Err(Unkeepable(format!(
                    "`{name}` names {} items of `{path}`: name one of {}",
                    names.len(),
                    names.join(", ")
                ))
                .into());
            }
        };
        Ok(CodeSource {
            commit: sha.to_string(),
            path: item.path(&file.module),
            text: item.source(&text),
            file,
            item: Some(item),
        })
    }
}
