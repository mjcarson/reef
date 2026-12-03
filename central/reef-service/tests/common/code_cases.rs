//! The store suite's code cases (C186), each generic over the backend so it runs against shoal
//! and the twin: a project's blobs, commits and branches' newest commits, kept, asked about,
//! read back across a restart, and removed with their project

use reef_api::code::{CODE_VERSION, CodeItem, CodeLacks, Fingerprint};
use reef_api::outline::{ItemKind, Span};
use reef_api::{AddCodeBlobs, AddCodeCommit, Author, CodeBlob, CodeCommit, CodeFile};
use reef_service::{Backend, Unkeepable};

use super::{Fx, Reopen};

/// A git object's id of 40 hex digits, its first two naming its shard
///
/// # Arguments
///
/// * `first` - Its first two digits
/// * `rest` - The digit the rest of it repeats
fn id(first: &str, rest: char) -> String {
    format!("{first}{}", rest.to_string().repeat(38))
}

/// A blob holding one fn
///
/// # Arguments
///
/// * `id` - The blob's id
/// * `name` - The fn's name
fn blob(id: &str, name: &str) -> CodeBlob {
    let text = format!("pub fn {name}() {{}}\n");
    CodeBlob {
        id: id.to_string(),
        items: vec![CodeItem {
            name: name.to_string(),
            kind: ItemKind::Fn,
            owner: None,
            via: None,
            span: Span { start: 1, end: 1 },
            sig: Fingerprint(1),
            body: Fingerprint(2),
        }],
        text: Some(text),
        unread: None,
    }
}

/// A commit of files, each a path and its blob, in a crate named `reef`
///
/// # Arguments
///
/// * `sha` - The commit's id
/// * `parents` - Its parents' ids
/// * `files` - Each file's path and blob
fn commit(sha: &str, parents: &[&str], files: &[(&str, &str)]) -> CodeCommit {
    CodeCommit {
        sha: sha.to_string(),
        parents: parents.iter().map(|parent| parent.to_string()).collect(),
        version: CODE_VERSION,
        files: files
            .iter()
            .map(|(path, blob)| CodeFile {
                path: path.to_string(),
                blob: blob.to_string(),
                module: "reef".to_string(),
            })
            .collect(),
    }
}

/// Asks which of some blobs the case's project lacks, at a commit
///
/// # Arguments
///
/// * `fx` - The store and its plan
/// * `sha` - The commit
/// * `blobs` - The blobs asked about
async fn lacking<B: Reopen>(
    fx: &Fx<B>,
    sha: &str,
    blobs: &[&str],
) -> anyhow::Result<(bool, Vec<String>)> {
    let lacks = CodeLacks {
        version: CODE_VERSION,
        commit: sha.to_string(),
        blobs: blobs.iter().map(|blob| blob.to_string()).collect(),
    };
    let lacking = fx.store.code_lacking("reef", &lacks).await?;
    Ok((lacking.commit_known, lacking.blobs))
}

/// A project lacks what it was never sent, and keeps what it was, read back by key alone and
/// whole across a restart; a commit is kept only once its blobs are, and makes its branch's
/// newest
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn code_is_kept_by_blob_and_commit<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let (a, b, c) = (id("00", 'a'), id("ff", 'b'), id("7a", 'c'));
    let first = id("10", '1');
    // nothing sent is everything lacking
    assert_eq!(
        lacking(&fx, &first, &[&a, &b]).await?,
        (false, vec![a.clone(), b.clone()])
    );
    // a commit naming blobs not kept is refused
    let add = AddCodeCommit {
        commit: commit(&first, &[], &[("src/a.rs", &a), ("src/b.rs", &b)]),
        branch: Some("main".to_string()),
    };
    let refused = fx
        .store
        .add_code_commit("reef", add.clone(), Author::default())
        .await
        .unwrap_err();
    assert!(
        refused.downcast_ref::<Unkeepable>().is_some(),
        "{refused:#}"
    );
    assert!(fx.store.code_commit("reef", &first).await?.is_none());
    // once its blobs are, in two shards at the ends of the range, it is kept
    let blobs = AddCodeBlobs {
        version: CODE_VERSION,
        blobs: vec![blob(&a, "a"), blob(&b, "b")],
    };
    assert_eq!(fx.store.add_code_blobs("reef", &blobs).await?, 2);
    assert_eq!(
        lacking(&fx, &first, &[&a, &b, &c]).await?,
        (false, vec![c.clone()])
    );
    let added = fx
        .store
        .add_code_commit("reef", add, Author::default())
        .await?;
    assert_eq!(
        added.head.as_ref().map(|head| head.branch.as_str()),
        Some("main")
    );
    assert_eq!(lacking(&fx, &first, &[&a]).await?, (true, Vec::new()));
    // and another walker's version lacks them all
    let other = CodeLacks {
        version: CODE_VERSION + 1,
        commit: first.clone(),
        blobs: vec![a.clone()],
    };
    let lacked = fx.store.code_lacking("reef", &other).await?;
    assert!(!lacked.commit_known);
    assert_eq!(lacked.blobs, vec![a.clone()]);
    // what was kept reads back after a restart
    let fx = fx.reopen().await?;
    let stored = fx.store.code_commit("reef", &first).await?.unwrap();
    assert_eq!(stored, added.commit);
    let kept = fx.store.code_blob("reef", &b, CODE_VERSION).await?.unwrap();
    assert_eq!(kept, blob(&b, "b"));
    assert!(
        fx.store
            .code_blob("reef", &b, CODE_VERSION + 1)
            .await?
            .is_none()
    );
    let head = fx.store.code_head("reef", "main").await?.unwrap();
    assert_eq!(head.commit.commit.sha, first);
    // a later commit on the branch is its newest, its parent kept with it
    let second = id("10", '2');
    let blobs = AddCodeBlobs {
        version: CODE_VERSION,
        blobs: vec![blob(&c, "c")],
    };
    fx.store.add_code_blobs("reef", &blobs).await?;
    let next = AddCodeCommit {
        commit: commit(&second, &[&first], &[("src/a.rs", &a), ("src/c.rs", &c)]),
        branch: Some("main".to_string()),
    };
    fx.store
        .add_code_commit("reef", next, Author::default())
        .await?;
    let head = fx.store.code_head("reef", "main").await?.unwrap();
    assert_eq!(head.commit.commit.sha, second);
    assert_eq!(head.commit.commit.parents, vec![first.clone()]);
    // while a branch nothing was ingested on has none, and an id that is no git object's is
    // refused
    assert!(fx.store.code_head("reef", "other").await?.is_none());
    assert!(lacking(&fx, "7a66", &[]).await.is_err());
    Ok(())
}

/// A project's code goes with it: every shard's blobs and commits, and its branches' newest
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn code_is_removed_with_its_project<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a commit of two blobs on a branch
    let (a, b) = (id("00", 'a'), id("ff", 'b'));
    let sha = id("42", '3');
    let blobs = AddCodeBlobs {
        version: CODE_VERSION,
        blobs: vec![blob(&a, "a"), blob(&b, "b")],
    };
    fx.store.add_code_blobs("reef", &blobs).await?;
    let add = AddCodeCommit {
        commit: commit(&sha, &[], &[("src/a.rs", &a), ("src/b.rs", &b)]),
        branch: Some("main".to_string()),
    };
    fx.store
        .add_code_commit("reef", add, Author::default())
        .await?;
    // gone with its project
    fx.store.remove_project("reef", None).await?;
    let backend = fx.store.backend();
    assert!(
        backend
            .code_blob_keys("reef", vec![0, 255], None)
            .await?
            .is_empty()
    );
    assert!(backend.code_commit_keys("reef", 0x42).await?.is_empty());
    assert!(backend.code_branches("reef", None).await?.is_empty());
    Ok(())
}
