//! The store suite's code cases (C186), each generic over the backend so it runs against shoal
//! and the twin: a project's blobs, commits and branches' newest commits, its edge sets and
//! commits' edges (C192), its tests' reach (C195) and its coverage maps (C196), kept, asked
//! about, read back across a restart, and removed with their project

use reef_api::code::{
    AddEdgeSets, CODE_TEXT_MAX, CODE_VERSION, COVERAGE_VERSION, CodeEdge, CodeItem, CodeLacks,
    CommitEdges, CoverageMap, CoveredItem, EDGES_VERSION, EdgeKind, EdgeSet, EdgesLacks,
    Fingerprint, TestCoverage,
};
use reef_api::outline::{ItemKind, Span};
use reef_api::values::{CodeValues, Form, ValueCall, ValueFn, ValueLocal, ValueRead};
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
            signature: None,
        }],
        text: Some(text),
        unread: None,
        values: None,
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

/// A blob of nearly the most text a blob keeps, past the 1 MiB kept before C210, is kept with
/// its items and its values, and read back whole across a restart (C210)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_blob_near_the_most_text_is_kept_with_its_values<B: Reopen>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    // a fn reading its param, then comments up to nearly the most text kept
    let head = "pub fn keep(x: u32) {\n    take(x);\n}\n";
    let mut text = head.to_string();
    while text.len() + 64 < CODE_TEXT_MAX {
        text.push_str("// a line of a fixture as long as shoal's cluster_fixture.rs is\n");
    }
    assert!(text.len() > 1 << 20);
    let read = ValueRead {
        local: 0,
        line: 2,
        form: Form::Plain,
        via: None,
    };
    let values = CodeValues {
        locals: vec![ValueLocal {
            name: "x".to_string(),
            line: 1,
            func: 0,
        }],
        fns: vec![ValueFn {
            item: Some(0),
            home: 0,
            params: vec![vec![0]],
            returns: Vec::new(),
        }],
        calls: vec![ValueCall {
            line: 2,
            col: 4,
            args: vec![vec![read]],
            ..ValueCall::default()
        }],
        binders: Vec::new(),
    };
    let big = id("3c", 'd');
    let kept = CodeBlob {
        text: Some(text),
        values: Some(values),
        ..blob(&big, "keep")
    };
    let blobs = AddCodeBlobs {
        version: CODE_VERSION,
        blobs: vec![kept.clone()],
    };
    assert_eq!(fx.store.add_code_blobs("reef", &blobs).await?, 1);
    // read back whole, and again across a restart
    let read_back = fx
        .store
        .code_blobs("reef", std::slice::from_ref(&big), CODE_VERSION)
        .await?;
    assert_eq!(read_back, vec![kept.clone()]);
    let fx = fx.reopen().await?;
    let read_back = fx
        .store
        .code_blobs("reef", std::slice::from_ref(&big), CODE_VERSION)
        .await?;
    assert_eq!(read_back, vec![kept]);
    Ok(())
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
            sites: vec![(1, 4)],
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
    // and a coverage map (C196)
    fx.store
        .keep_coverage(
            "reef",
            &sha,
            &coverage(Some("main"), &["adds"]),
            1,
            &Author::default(),
        )
        .await?;
    assert!(
        !fx.store
            .backend()
            .code_coverage_keys("reef")
            .await?
            .is_empty()
    );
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
    assert!(backend.code_coverage_keys("reef").await?.is_empty());
    Ok(())
}

/// A coverage map made on a branch, its tests in `fixture`, each running `add` and its own fn,
/// the first `tests::sums` also `<Money as Add>::add`
///
/// # Arguments
///
/// * `branch` - The branch it was made on, if any
/// * `tests` - The tests' names, each `tests::<name>` in `src/lib.rs`
fn coverage(branch: Option<&str>, tests: &[&str]) -> CoverageMap {
    // the items: `add`, the operator's impl, then each test's own fn
    let item = |name: &str| CoveredItem {
        file: "src/lib.rs".to_string(),
        name: name.to_string(),
    };
    let mut items = vec![item("add"), item("<Money as Add>::add")];
    let mut covered = Vec::new();
    for (at, test) in tests.iter().enumerate() {
        items.push(item(&format!("tests::{test}")));
        let own = (items.len() - 1) as u32;
        let ran = match at {
            0 => vec![0, 1, own],
            _ => vec![0, own],
        };
        covered.push(TestCoverage {
            binary: "fixture".to_string(),
            test: format!("tests::{test}"),
            test_fn: Some(own),
            ran,
        });
    }
    CoverageMap {
        version: COVERAGE_VERSION,
        branch: branch.map(str::to_string),
        dirty: false,
        run: Some("r-1".to_string()),
        items,
        tests: covered,
    }
}

/// The items a kept map's test ran, by name, sorted, and its own fn's name
///
/// # Arguments
///
/// * `map` - The map
/// * `test` - The test's name
fn ran_of(map: &CoverageMap, test: &str) -> (Option<String>, Vec<String>) {
    let found = map
        .tests
        .iter()
        .find(|found| found.test == test)
        .unwrap_or_else(|| panic!("no {test} in {map:#?}"));
    let (own, ran) = map.items_of(found);
    let mut ran: Vec<String> = ran.into_iter().map(|item| item.name.clone()).collect();
    ran.sort();
    (own.map(|item| item.name.clone()), ran)
}

/// A commit's coverage map reads back whole across a restart, with when and by whom it was
/// kept; one kept again drops the tests it no longer has; one cut short reads as none; and
/// keeping one lets go of the maps its branch kept before, but no other branch's (C196)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn coverage_is_kept_for_a_commit_and_let_go<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let (first, second, third) = (id("10", '1'), id("20", '2'), id("30", '3'));
    let author = Author::default();
    // none is kept before it is written
    assert_eq!(fx.store.commit_coverage("reef", &first).await?, None);
    // two tests' map on main, read back across a restart
    let map = coverage(Some("main"), &["sums", "adds"]);
    let kept = fx
        .store
        .keep_coverage("reef", &first, &map, 7, &author)
        .await?;
    assert_eq!(
        (kept.commit.as_str(), kept.tests, kept.items),
        (first.as_str(), 2, 4)
    );
    let fx = fx.reopen().await?;
    let read = fx.store.commit_coverage("reef", &first).await?.unwrap();
    assert_eq!((read.commit.as_str(), read.at), (first.as_str(), 7));
    assert_eq!(read.map.branch.as_deref(), Some("main"));
    assert_eq!(read.map.run.as_deref(), Some("r-1"));
    assert_eq!(read.map.version, COVERAGE_VERSION);
    let tests: Vec<&str> = read
        .map
        .tests
        .iter()
        .map(|test| test.test.as_str())
        .collect();
    assert_eq!(tests, ["tests::adds", "tests::sums"]);
    assert_eq!(
        ran_of(&read.map, "tests::sums"),
        (
            Some("tests::sums".to_string()),
            vec![
                "<Money as Add>::add".to_string(),
                "add".to_string(),
                "tests::sums".to_string()
            ]
        )
    );
    assert_eq!(
        ran_of(&read.map, "tests::adds").1,
        ["add".to_string(), "tests::adds".to_string()]
    );
    // kept again with a test fewer, marked dirty, the test it no longer has is dropped
    let again = CoverageMap {
        dirty: true,
        ..coverage(Some("main"), &["sums"])
    };
    fx.store
        .keep_coverage("reef", &first, &again, 8, &author)
        .await?;
    let read = fx.store.commit_coverage("reef", &first).await?.unwrap();
    assert!(read.map.dirty);
    assert_eq!(read.map.tests.len(), 1);
    // a map missing a test's row reads as none, as it would if cut short
    fx.store
        .keep_coverage(
            "reef",
            &second,
            &coverage(Some("other"), &["sums", "adds"]),
            9,
            &author,
        )
        .await?;
    let row = RowKey::CodeCoverage {
        project: "reef".to_string(),
        key: format!("{second}\nfixture\ntests::adds"),
    };
    fx.store.backend().delete_rows(vec![row]).await?;
    assert_eq!(fx.store.commit_coverage("reef", &second).await?, None);
    // a newer map on main lets go of main's, but not the other branch's
    fx.store
        .keep_coverage(
            "reef",
            &third,
            &coverage(Some("main"), &["adds"]),
            10,
            &author,
        )
        .await?;
    assert_eq!(fx.store.commit_coverage("reef", &first).await?, None);
    assert!(fx.store.commit_coverage("reef", &third).await?.is_some());
    let keys = fx.store.backend().code_coverage_keys("reef").await?;
    assert!(
        keys.iter().all(|key| !key.key.starts_with(&first)),
        "{keys:?}"
    );
    assert!(
        keys.iter().any(|key| key.key.starts_with(&second)),
        "{keys:?}"
    );
    // and a map of a detached HEAD lets go of only the other detached ones
    let detached = id("40", '4');
    fx.store
        .keep_coverage("reef", &detached, &coverage(None, &["adds"]), 11, &author)
        .await?;
    let gone = fx
        .store
        .let_go_coverage("reef", &id("50", '5'), None)
        .await?;
    assert_eq!(gone, BTreeSet::from([detached]));
    assert!(fx.store.commit_coverage("reef", &third).await?.is_some());
    // while an id that is no commit's is refused
    let refused = fx
        .store
        .keep_coverage("reef", "7a66", &map, 12, &author)
        .await;
    assert!(refused.is_err());
    Ok(())
}

/// Each map a project keeps is listed by its own row: its commit, branch, whether it was dirty
/// and how many tests it holds, a detached HEAD's with no branch, one cut short left out, and
/// none once its branch keeps another (C197)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_branchs_newest_coverage_is_found<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let (first, second, third) = (id("10", '1'), id("20", '2'), id("30", '3'));
    let author = Author::default();
    // none listed before any is kept
    assert!(fx.store.coverage_heads("reef").await?.is_empty());
    // a map on main, a dirty one on another branch, and a detached HEAD's
    fx.store
        .keep_coverage(
            "reef",
            &first,
            &coverage(Some("main"), &["sums", "adds"]),
            7,
            &author,
        )
        .await?;
    let dirty = CoverageMap {
        dirty: true,
        ..coverage(Some("other"), &["sums"])
    };
    fx.store
        .keep_coverage("reef", &second, &dirty, 8, &author)
        .await?;
    fx.store
        .keep_coverage("reef", &third, &coverage(None, &["adds"]), 9, &author)
        .await?;
    // each listed by its own row, across a restart
    let fx = fx.reopen().await?;
    let mut heads = fx.store.coverage_heads("reef").await?;
    heads.sort_by(|a, b| a.commit.cmp(&b.commit));
    let listed: Vec<(&str, Option<&str>, bool, u64, usize)> = heads
        .iter()
        .map(|head| {
            (
                head.commit.as_str(),
                head.branch.as_deref(),
                head.dirty,
                head.at,
                head.tests,
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (first.as_str(), Some("main"), false, 7, 2),
            (second.as_str(), Some("other"), true, 8, 1),
            (third.as_str(), None, false, 9, 1),
        ]
    );
    // a newer map on main stands in for main's, which is no longer listed
    let fourth = id("40", '4');
    fx.store
        .keep_coverage(
            "reef",
            &fourth,
            &coverage(Some("main"), &["adds"]),
            10,
            &author,
        )
        .await?;
    let commits: BTreeSet<String> = fx
        .store
        .coverage_heads("reef")
        .await?
        .into_iter()
        .map(|head| head.commit)
        .collect();
    assert_eq!(commits, BTreeSet::from([second, third, fourth]));
    // and another project's are none of this one's
    assert!(fx.store.coverage_heads("other").await?.is_empty());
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
