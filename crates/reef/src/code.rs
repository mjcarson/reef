//! reef's commands for a commit's code (C186): the ingest that sends a checkout's HEAD to central
//! reef, which git's hooks run on every commit, and reads of what it keeps
//!
//! ```text
//! reef code ingest                      # this checkout's HEAD, sending what the service lacks
//! reef code ls [FILE] [--commit REV]    # the plan's newest commit's files, or one file's items
//! reef code show FILE[::NAME] [--commit REV]   # an item's source, or a whole file's
//! ```
//!
//! - **Read from the local checkout alone,** as a capture is: the commit's tree, its blobs and
//!   its manifests, through gix. The service never clones or parses a repo.
//! - **Only what the service lacks is sent.** The commit's blobs are asked about first, and only
//!   those it lacks are read, parsed and sent, in batches of at most
//!   [`CODE_BATCH_BYTES`](reef_api::code::CODE_BATCH_BYTES) of text. The commit goes last, so the
//!   service never keeps a commit whose blobs it lacks.
//! - **The commit becomes its branch's newest.** A commit made on a branch is sent with it, so a
//!   plan that follows that branch reads it. One on a detached HEAD is kept, but no branch's.
//! - **A file a grammar can't read is still kept**, as unread: too large, not UTF-8, or not
//!   parsing, so it is never sent again.
//! - **Reads ask the service alone.** `ls` and `show` read the plan's newest commit, or the one
//!   named, from what the service keeps, so they work with no repo at all.

use reef_api::code::{CODE_BATCH_BYTES, CODE_TEXT_MAX, CODE_VERSION, Unread};
use reef_api::{AddCodeBlobs, AddCodeCommit, CodeBlob, CodeCommit, CodeFile, CodeLacks};
use reef_model::PlanName;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

use crate::cli::Pick;
use crate::client::Client;
use crate::git::Checkout;
use crate::outline::{self, Grammar};
use crate::update::short;

/// What an ingest sent
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ingested {
    /// The commit ingested
    pub commit: String,
    /// The branch it was made on, if it was on one
    pub branch: Option<String>,
    /// How many of its files a grammar reads
    pub files: usize,
    /// How many of their blobs were sent, the rest kept already
    pub sent: usize,
}

impl std::fmt::Display for Ingested {
    /// Says what was ingested: the commit, its branch, its files and how many were sent
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let on = match &self.branch {
            Some(branch) => format!("on {branch}"),
            None => "on a detached HEAD".to_string(),
        };
        write!(
            f,
            "ingested {} {on}: {} files, {} sent",
            short(&self.commit),
            self.files,
            self.sent
        )
    }
}

/// `reef code ingest`: sends this checkout's HEAD to the picked project's code
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in the checkout to ingest
/// * `pick` - The project named, if one was
/// * `out` - Where to say what was sent
pub async fn ingest_here<W: Write>(
    client: &Client,
    cwd: &Path,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the checkout, and the project whose repo it is part of
    let (checkout, project) = crate::start::checkout_in(client, cwd, pick, "ingest").await?;
    match ingest(client, &checkout, &project.name).await? {
        Some(ingested) => writeln!(out, "{ingested}")?,
        None => writeln!(
            out,
            "nothing to ingest: {} has no commit yet",
            checkout.root().display()
        )?,
    }
    Ok(())
}

/// Sends a checkout's HEAD to the code of the project whose repo it is part of, as git's hooks
/// do, or nothing outside every project
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The checkout to ingest
pub async fn ingest_checkout(
    client: &Client,
    checkout: &Checkout,
) -> anyhow::Result<Option<Ingested>> {
    // a checkout no project holds has no code to keep
    let Some(project) = client.find_project(checkout.root()).await? else {
        return Ok(None);
    };
    ingest(client, checkout, &project.name).await
}

/// Sends a checkout's HEAD to a project's code: the blobs it lacks, then the commit
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The checkout to ingest
/// * `project` - The project's name
pub async fn ingest(
    client: &Client,
    checkout: &Checkout,
    project: &str,
) -> anyhow::Result<Option<Ingested>> {
    // a repo with no commit yet has no code
    let Some(head) = checkout.head()? else {
        return Ok(None);
    };
    let branch = checkout.branch()?;
    // the commit's files a grammar reads, each with its module
    let commit = read_commit(checkout, &head)?;
    let blobs: BTreeSet<&str> = commit.files.iter().map(|file| file.blob.as_str()).collect();
    // ask what the service lacks of them
    let lacks = CodeLacks {
        version: CODE_VERSION,
        commit: head.clone(),
        blobs: blobs.iter().map(|blob| blob.to_string()).collect(),
    };
    let lacking = client.code_lacks(project, &lacks).await?;
    // read, parse and send only those, a batch at a time, by the grammar of a path that has it
    let grammars: BTreeMap<&str, &'static (dyn Grammar + Sync)> = commit
        .files
        .iter()
        .filter_map(|file| Some((file.blob.as_str(), outline::grammar_for(&file.path)?)))
        .collect();
    let mut sent = 0;
    let mut batch: Vec<CodeBlob> = Vec::new();
    let mut bytes = 0;
    for blob in lacking
        .blobs
        .iter()
        .filter(|blob| blobs.contains(blob.as_str()))
    {
        let Some(grammar) = grammars.get(blob.as_str()) else {
            continue;
        };
        let read = read_blob(checkout, *grammar, blob)?;
        bytes += read.text.as_ref().map_or(0, String::len);
        batch.push(read);
        sent += 1;
        // a full batch goes now, so no request outgrows the route's limit
        if bytes >= CODE_BATCH_BYTES {
            send_blobs(client, project, std::mem::take(&mut batch)).await?;
            bytes = 0;
        }
    }
    if !batch.is_empty() {
        send_blobs(client, project, batch).await?;
    }
    // then the commit, which makes it its branch's newest
    let files = commit.files.len();
    let add = AddCodeCommit {
        commit,
        branch: branch.clone(),
    };
    client.add_code_commit(project, &add).await?;
    Ok(Some(Ingested {
        commit: head,
        branch,
        files,
        sent,
    }))
}

/// Sends one batch of blobs
///
/// # Arguments
///
/// * `client` - The service's client
/// * `project` - The project's name
/// * `blobs` - The blobs
async fn send_blobs(client: &Client, project: &str, blobs: Vec<CodeBlob>) -> anyhow::Result<()> {
    let add = AddCodeBlobs {
        version: CODE_VERSION,
        blobs,
    };
    client.add_code_blobs(project, &add).await?;
    Ok(())
}

/// A commit's code: its parents, and each of its files a grammar reads with the module it names
///
/// # Arguments
///
/// * `checkout` - The checkout the commit is in
/// * `head` - The commit's full id
pub fn read_commit(checkout: &Checkout, head: &str) -> anyhow::Result<CodeCommit> {
    // every file of the commit, by path, and those a grammar reads with their modules
    let files: BTreeMap<String, String> = checkout.files_at(head)?.into_iter().collect();
    Ok(CodeCommit {
        sha: head.to_string(),
        parents: checkout.parents(head)?,
        version: CODE_VERSION,
        files: code_files(checkout, &files),
    })
}

/// Each file of a tree a grammar reads, in path order, with the module it names, as an ingest
/// sends them and a tie's suggestions index them (C190)
///
/// # Arguments
///
/// * `checkout` - The checkout the tree's blobs are in
/// * `files` - Every file of the tree, its blob by its path
pub fn code_files(checkout: &Checkout, files: &BTreeMap<String, String>) -> Vec<CodeFile> {
    // each grammar names its files' modules, reading what it needs from the tree
    let paths: Vec<String> = files.keys().cloned().collect();
    let mut read = |path: &str| files.get(path).and_then(|blob| checkout.blob(blob).ok());
    let mut modules: BTreeMap<String, String> = BTreeMap::new();
    for grammar in outline::grammars() {
        modules.extend(grammar.modules(&paths, &mut read));
    }
    // and the files a grammar reads, in path order
    files
        .iter()
        .filter(|(path, _)| outline::grammar_for(path).is_some())
        .map(|(path, blob)| CodeFile {
            path: path.clone(),
            blob: blob.clone(),
            module: modules.get(path).cloned().unwrap_or_default(),
        })
        .collect()
}

/// A blob read and parsed: its text and items, or why it has none
///
/// # Arguments
///
/// * `checkout` - The checkout the blob is in
/// * `grammar` - The grammar that reads it
/// * `blob` - The blob's full id
pub fn read_blob(
    checkout: &Checkout,
    grammar: &dyn Grammar,
    blob: &str,
) -> anyhow::Result<CodeBlob> {
    // a blob too large, or not UTF-8, keeps no text
    let bytes = checkout.blob(blob)?;
    let unread = |unread: Unread, text: Option<String>| CodeBlob {
        id: blob.to_string(),
        text,
        items: Vec::new(),
        unread: Some(unread),
    };
    if bytes.len() > CODE_TEXT_MAX {
        return Ok(unread(Unread::TooLarge, None));
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(unread(Unread::NotUtf8, None));
    };
    // and one that doesn't parse keeps its text alone
    match grammar.code(&text) {
        Some(items) => Ok(CodeBlob {
            id: blob.to_string(),
            text: Some(text),
            items,
            unread: None,
        }),
        None => Ok(unread(Unread::Unparsed, Some(text))),
    }
}

/// The commit a `--commit` names: a revision this checkout resolves, else the id as given
///
/// # Arguments
///
/// * `cwd` - The working directory, in a checkout or not
/// * `rev` - The revision named
fn commit_named(cwd: &Path, rev: &str) -> String {
    Checkout::open(cwd)
        .ok()
        .and_then(|checkout| checkout.commit(rev).ok().flatten())
        .unwrap_or_else(|| rev.to_string())
}

/// A file's path from its repo's root: as given, unless the working directory is in a checkout
/// that holds it by a path relative to the directory
///
/// # Arguments
///
/// * `cwd` - The working directory
/// * `file` - The file named
fn repo_path(cwd: &Path, file: &str) -> String {
    // a path the checkout holds from here, its root stripped
    if let Ok(checkout) = Checkout::open(cwd)
        && let Ok(found) = cwd.join(file).canonicalize()
        && let Ok(below) = found.strip_prefix(checkout.root())
        && let Some(below) = below.to_str()
    {
        return below.to_string();
    }
    file.to_string()
}

/// The commit a read is of, with its project: the one named, else the newest ingested on the
/// branch the plan follows
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `plan` - The plan whose branch is read
/// * `commit` - The commit named, if one was
async fn read_at(
    client: &Client,
    cwd: &Path,
    plan: &PlanName,
    commit: Option<&str>,
) -> anyhow::Result<(String, Option<String>)> {
    // a commit named is read as it is
    if let Some(rev) = commit {
        return Ok((commit_named(cwd, rev), None));
    }
    // else the plan's branch's newest
    match client.plan_code(plan).await? {
        Some(head) => Ok((head.commit.commit.sha, Some(head.branch))),
        None => anyhow::bail!(
            "no commit is ingested on the branch plan `{plan}` follows yet: `reef code ingest` in \
             a checkout of it sends its HEAD"
        ),
    }
}

/// `reef code ls`: the files of the plan's newest ingested commit, or of the one named, or one
/// file's items there
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `plan` - The plan whose branch is read
/// * `file` - The file whose items to list, if one is named
/// * `commit` - The commit to read, if one is named
/// * `out` - Where to print them
pub async fn ls<W: Write>(
    client: &Client,
    cwd: &Path,
    plan: &PlanName,
    file: Option<&str>,
    commit: Option<&str>,
    out: &mut W,
) -> anyhow::Result<()> {
    let (sha, branch) = read_at(client, cwd, plan, commit).await?;
    match file {
        // a file's items, each by its kind, its crate path, its lines and its fingerprints
        Some(file) => {
            let path = repo_path(cwd, file);
            let found = client.code_items(&plan.project, &sha, &path).await?;
            if let Some(unread) = found.unread {
                writeln!(
                    out,
                    "{path} at {} has no items: {}",
                    short(&sha),
                    unread.label()
                )?;
            }
            for item in &found.items {
                writeln!(
                    out,
                    "{:<8} {}  {}-{}  sig {} body {}",
                    item.kind.label(),
                    item.path(&found.file.module),
                    item.span.start,
                    item.span.end,
                    item.sig,
                    item.body
                )?;
            }
        }
        // else the commit and its files, each with the module it names
        None => {
            let Some(stored) = client.code_commit(&plan.project, &sha).await? else {
                anyhow::bail!(
                    "commit {} isn't ingested in project `{}`",
                    short(&sha),
                    plan.project
                );
            };
            match branch {
                Some(branch) => writeln!(out, "commit {} on {branch}", short(&sha))?,
                None => writeln!(out, "commit {}", short(&sha))?,
            }
            for file in &stored.commit.files {
                writeln!(out, "{}  {}", file.path, file.module)?;
            }
        }
    }
    Ok(())
}

/// `reef code show`: an item's source at the plan's newest ingested commit, or at the one named,
/// or a whole file's
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `plan` - The plan whose branch is read
/// * `named` - The item, as `FILE::NAME`, or a file alone
/// * `commit` - The commit to read, if one is named
/// * `out` - Where to print its source
pub async fn show<W: Write>(
    client: &Client,
    cwd: &Path,
    plan: &PlanName,
    named: &str,
    commit: Option<&str>,
    out: &mut W,
) -> anyhow::Result<()> {
    let (sha, _) = read_at(client, cwd, plan, commit).await?;
    // a file's path holds no `::`, so the first one starts the item's name
    let (file, name) = match named.split_once("::") {
        Some((file, name)) => (file, Some(name)),
        None => (named, None),
    };
    let path = repo_path(cwd, file);
    let source = client.code_source(&plan.project, &sha, &path, name).await?;
    write!(out, "{}", source.text)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Ingested;

    /// An ingest says its commit, its branch, its files and what it sent
    #[test]
    fn an_ingest_says_what_it_sent() {
        let ingested = Ingested {
            commit: "7a66983b75fe2a2a7764f284eb174ce9772e406d".to_string(),
            branch: Some("main".to_string()),
            files: 452,
            sent: 3,
        };
        assert_eq!(
            ingested.to_string(),
            "ingested 7a66983b75fe on main: 452 files, 3 sent"
        );
        let detached = Ingested {
            branch: None,
            ..ingested
        };
        assert!(detached.to_string().contains("on a detached HEAD"));
    }
}
