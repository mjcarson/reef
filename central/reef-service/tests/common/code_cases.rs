//! The store suite's code cases (C186), each generic over the backend so it runs against shoal
//! and the twin: a project's blobs, commits and branches' newest commits, its edge sets and
//! commits' edges (C192), and its tests' reach (C195), kept, asked about, read back across a
//! restart, and removed with their project

use reef_api::code::{
    AddEdgeSets, CODE_VERSION, CodeEdge, CodeItem, CodeLacks, CommitEdges, EDGES_VERSION, EdgeKind,
    EdgeSet, EdgesLacks, Fingerprint,
};
use reef_api::outline::{ItemKind, Span};
use reef_api::{AddCodeBlobs, AddCodeCommit, Author, CodeBlob, CodeCommit, CodeFile};
use reef_service::code_graph::{KeptReach, REACH_VERSION, TestReach};
use reef_service::{Backend, RowKey, Unkeepable};
use std::collections::{BTreeMap, BTreeSet};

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

/// An edge set of one call, its id 64 hex digits, its first two naming its shard
///
/// # Arguments
///
/// * `first` - The id's first two digits
/// * `to` - The fn called
fn set(first: &str, to: &str) -> EdgeSet {
    EdgeSet {
        id: format!("{first}{}", "e".repeat(62)),
        edges: vec![CodeEdge {
            from: "a".to_string(),
            kind: EdgeKind::Calls,
            path: "src/b.rs".to_string(),
            to: to.to_string(),
            lines: vec![1],
        }],
    }
}

/// A project lacks the edge sets it was never sent and keeps those it was, read back across a
/// restart, and a commit's edges are kept only once the commit and every set they name are
/// (C192)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn edges_are_kept_by_set_and_commit<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let (a, b) = (id("00", 'a'), id("ff", 'b'));
    let sha = id("10", '1');
    let (one, two) = (set("00", "b"), set("ff", "c"));
    let lacks = |sets: &[&EdgeSet]| EdgesLacks {
        version: EDGES_VERSION,
        commit: sha.clone(),
        sets: sets.iter().map(|set| set.id.clone()).collect(),
    };
    // nothing sent is everything lacking
    let lacking = fx
        .store
        .edges_lacking("reef", &lacks(&[&one, &two]))
        .await?;
    assert!(!lacking.commit_known);
    assert_eq!(lacking.sets, vec![one.id.clone(), two.id.clone()]);
    // a commit's edges before the commit is kept are refused
    let edges = CommitEdges {
        version: EDGES_VERSION,
        files: BTreeMap::from([
            ("src/a.rs".to_string(), one.id.clone()),
            ("src/b.rs".to_string(), two.id.clone()),
        ]),
    };
    let refused = fx
        .store
        .add_commit_edges("reef", &sha, &edges)
        .await
        .unwrap_err();
    assert!(
        refused.downcast_ref::<Unkeepable>().is_some(),
        "{refused:#}"
    );
    // as are they once it is, while a set they name isn't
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
    let sets = AddEdgeSets {
        version: EDGES_VERSION,
        sets: vec![one.clone()],
    };
    assert_eq!(fx.store.add_edge_sets("reef", &sets).await?, 1);
    let refused = fx
        .store
        .add_commit_edges("reef", &sha, &edges)
        .await
        .unwrap_err();
    assert!(
        refused.to_string().contains("send them first"),
        "{refused:#}"
    );
    // and kept once every set is, at both ends of the shards
    let sets = AddEdgeSets {
        version: EDGES_VERSION,
        sets: vec![two.clone()],
    };
    fx.store.add_edge_sets("reef", &sets).await?;
    let added = fx.store.add_commit_edges("reef", &sha, &edges).await?;
    assert_eq!(added.files, 2);
    let lacking = fx
        .store
        .edges_lacking("reef", &lacks(&[&one, &two]))
        .await?;
    assert!(lacking.commit_known);
    assert!(lacking.sets.is_empty());
    // a file the commit lacks is refused
    let stray = CommitEdges {
        version: EDGES_VERSION,
        files: BTreeMap::from([("src/c.rs".to_string(), one.id.clone())]),
    };
    assert!(
        fx.store
            .add_commit_edges("reef", &sha, &stray)
            .await
            .is_err()
    );
    // what was kept reads back after a restart, and another resolver's version lacks it
    let fx = fx.reopen().await?;
    assert_eq!(fx.store.commit_edges("reef", &sha).await?, Some(edges));
    let read = fx
        .store
        .edge_sets("reef", &[two.id.clone(), one.id.clone()], EDGES_VERSION)
        .await?;
    assert_eq!(read.len(), 2);
    assert!(read.contains(&one) && read.contains(&two));
    let other = EdgesLacks {
        version: EDGES_VERSION + 1,
        ..lacks(&[&one])
    };
    let lacking = fx.store.edges_lacking("reef", &other).await?;
    assert!(!lacking.commit_known);
    assert_eq!(lacking.sets, vec![one.id.clone()]);
    // while an id that is no set's is refused
    let bad = EdgesLacks {
        version: EDGES_VERSION,
        commit: sha.clone(),
        sets: vec!["7a66".to_string()],
    };
    assert!(fx.store.edges_lacking("reef", &bad).await.is_err());
    Ok(())
}

/// A project's code goes with it: every shard's blobs, commits, edge sets and commits' edges,
/// and its branches' newest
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
    // with its edges (C192)
    let edge_set = set("ff", "b");
    let sets = AddEdgeSets {
        version: EDGES_VERSION,
        sets: vec![edge_set.clone()],
    };
    fx.store.add_edge_sets("reef", &sets).await?;
    let edges = CommitEdges {
        version: EDGES_VERSION,
        files: BTreeMap::from([("src/a.rs".to_string(), edge_set.id.clone())]),
    };
    fx.store.add_commit_edges("reef", &sha, &edges).await?;
    // and its tests' reach (C195)
    fx.store
        .keep_reach("reef", &sha, &reach(EDGES_VERSION, &["works"]))
        .await?;
    assert!(!fx.store.backend().code_reach_keys("reef").await?.is_empty());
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
    assert!(
        backend
            .code_edge_keys("reef", vec![0xff], None)
            .await?
            .is_empty()
    );
    assert!(
        backend
            .code_commit_edge_keys("reef", 0x42)
            .await?
            .is_empty()
    );
    assert!(backend.code_reach_keys("reef").await?.is_empty());
    Ok(())
}

/// A commit's reach of test fns in `src/lib.rs` and `tests/b.rs`, each reaching `f` a step away
/// and `S` two
///
/// # Arguments
///
/// * `edges` - The resolver's version of the edges it was walked over
/// * `tests` - The test fns' names, the first in `tests/b.rs` and the rest in `src/lib.rs`
fn reach(edges: u32, tests: &[&str]) -> KeptReach {
    let tests = tests
        .iter()
        .enumerate()
        .map(|(at, name)| TestReach {
            file: match at {
                0 => "tests/b.rs".to_string(),
                _ => "src/lib.rs".to_string(),
            },
            name: name.to_string(),
            reached: BTreeMap::from([(
                "src/lib.rs".to_string(),
                vec![("S".to_string(), 2), ("f".to_string(), 1)],
            )]),
        })
        .collect();
    KeptReach {
        version: REACH_VERSION,
        edges,
        tests,
    }
}

/// A commit's tests' reach reads back whole across a restart, in its tests' key order; one
/// written again drops the tests it no longer has; one cut short reads as none; and letting go
/// keeps only the commits named (C195)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn reach_is_kept_for_a_commit_and_let_go<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let (first, second) = (id("10", '1'), id("20", '2'));
    // none is kept before it is written
    assert_eq!(fx.store.commit_reach("reef", &first).await?, None);
    // three tests' reach, read back by file then name, across a restart
    let kept = reach(EDGES_VERSION, &["b_works", "tests::works", "tests::also"]);
    fx.store.keep_reach("reef", &first, &kept).await?;
    let fx = fx.reopen().await?;
    let read = fx.store.commit_reach("reef", &first).await?.unwrap();
    assert_eq!((read.version, read.edges), (REACH_VERSION, EDGES_VERSION));
    let names: Vec<(&str, &str)> = read
        .tests
        .iter()
        .map(|test| (test.file.as_str(), test.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("src/lib.rs", "tests::also"),
            ("src/lib.rs", "tests::works"),
            ("tests/b.rs", "b_works")
        ]
    );
    assert_eq!(read.tests[2], kept.tests[0]);
    // written again over newer edges, a test it no longer has is dropped
    let again = reach(EDGES_VERSION + 1, &["b_works", "tests::works"]);
    fx.store.keep_reach("reef", &first, &again).await?;
    let read = fx.store.commit_reach("reef", &first).await?.unwrap();
    assert_eq!(read.edges, EDGES_VERSION + 1);
    assert_eq!(read.tests.len(), 2);
    // a reach missing a test's row reads as none, as it would if cut short
    fx.store.keep_reach("reef", &second, &kept).await?;
    let row = RowKey::CodeReach {
        project: "reef".to_string(),
        key: format!("{second}\ntests/b.rs\nb_works"),
    };
    fx.store.backend().delete_rows(vec![row]).await?;
    assert_eq!(fx.store.commit_reach("reef", &second).await?, None);
    // and letting go keeps only the commits named
    let keep = BTreeSet::from([first.clone()]);
    let gone = fx.store.let_go_reach("reef", &keep).await?;
    assert_eq!(gone, BTreeSet::from([second.clone()]));
    let keys = fx.store.backend().code_reach_keys("reef").await?;
    assert_eq!(keys.len(), 3);
    assert!(keys.iter().all(|key| key.key.starts_with(&first)));
    assert!(fx.store.commit_reach("reef", &first).await?.is_some());
    // while an id that is no commit's is refused
    assert!(fx.store.keep_reach("reef", "7a66", &kept).await.is_err());
    Ok(())
}
