//! The service suite's cases, each generic over the backend so it runs against shoal and the twin
//!
//! Each case's plan is `reef/central`, of a project registered for a fresh git repo whose working
//! tree holds the plan's docs.

use reef_api::PutPage;
use reef_api::{Attach, Author, Pane, SessionState};
use reef_api::{BinaryState, EndedTest, Eta, RunState, TestOutcome};
use reef_api::{Change, PutNode, paths};
use reef_model::{Diagnostic, Graph, NodeSpec, PlanName, nodes_from_records};
use reef_model::{EntryState, Status, WaitsOn};
use reef_render::{Layered, MemSource, ROOT, Renderer, RepoSource, Sections};
use reef_service::service::{IDLE_SESSION_KEPT_FOR, IDLE_SESSIONS_KEPT, NoSession};
use reef_service::{
    AddedProject, Asker, Backend, Checked, NodePut, NodeRemove, NodeWrite, NotListed,
    NotRegistered, PageEdit, PageEdited, PageWrite, Place, Puts, QueueEdit, Queued, Refusal,
    RevisionKey, Rewrite, StalePut,
};
use std::time::Duration;

use super::{DESIGN, Reopen, Sx, an_admin, doc, git, group, member, now_ms, test_run_cases, work};

// the knowledge index's cases over the service, run by the same suite (C170)
#[allow(unused_imports)]
pub use super::knowledge_cases::{
    a_grep_is_scoped_as_a_search, a_put_is_found_by_meaning_once_embedded,
    a_search_is_scoped_as_a_read, an_unused_code_index_is_let_go, code_vectors_outlive_a_restart,
    removals_drop_their_documents, the_index_is_built_from_the_store_after_a_start,
    the_model_is_kept_in_the_store, vectors_outlive_a_restart, writes_are_searched_with_no_rebuild,
};

// promotion's cases over the service, run by the same suite (C174)
#[allow(unused_imports)]
pub use super::promotion_cases::{
    a_merge_lists_the_rest_for_review_once, a_merge_promotes_flagged_notes_and_pages,
    a_note_is_promoted_by_hand, a_note_taken_out_and_added_again_is_new,
    following_the_projects_branch_by_name_merges, forks_update_the_project_unless_it_moved,
    promoted_work_outlives_its_plan,
};

// a removal's case over the service, run by the same suite (C79)
#[allow(unused_imports)]
pub use super::remove_cases::{
    a_plan_removal_killed_partway_is_finished_again, a_removal_killed_partway_is_finished_again,
};

/// A problem at a node's name, as check gives a stored node's
///
/// # Arguments
///
/// * `id` - The node's id in `reef/central`
/// * `message` - What the problem is
fn problem(id: &str, message: &str) -> Diagnostic {
    Diagnostic {
        source: format!("reef/central/{id}"),
        line: None,
        message: message.to_string(),
    }
}

/// Puts of new nodes, each expecting no node of its id
///
/// # Arguments
///
/// * `nodes` - The nodes to put
fn new(nodes: Vec<NodeWrite>) -> Vec<NodePut> {
    nodes
        .into_iter()
        .map(|node| NodePut::new(node, None))
        .collect()
}

/// A node that needs what it names
///
/// # Arguments
///
/// * `node` - The node
/// * `needs` - The ids it needs
fn needing(mut node: NodeWrite, needs: &[&str]) -> NodeWrite {
    node.spec.needs = needs.iter().map(|need| need.to_string()).collect();
    node
}

/// A node that links to docs and writes no description, so its why and what come from them
///
/// # Arguments
///
/// * `node` - The node
/// * `docs` - Its doc links, from the repo's root
fn linking(mut node: NodeWrite, docs: &[&str]) -> NodeWrite {
    node.spec.docs = docs.iter().map(|link| link.to_string()).collect();
    node.spec.description = None;
    node
}

/// The ids a plan lists, in written order
///
/// # Arguments
///
/// * `sx` - The service and its plan
async fn ids<B: Backend>(sx: &Sx<B>) -> anyhow::Result<Vec<String>> {
    let listing = sx.service.list(&sx.plan).await?;
    Ok(listing.nodes.into_iter().map(|node| node.spec.id).collect())
}

/// A batch with one bad put is refused with that put's problem, and none of it is written
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn refused_batch_writes_none_of_it<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a good node, and one needing a node that isn't there
    let batch = new(vec![work("A", 0), needing(work("B", 1), &["nope"])]);
    let answer = sx.service.put(&sx.plan, batch, &reef_api::NOBODY).await?;
    // only the bad node's problem refuses it
    let expected = vec![problem("B", "needs `nope`, which is not a node")];
    assert_eq!(answer, Checked::Refused(expected));
    // and the good node wasn't written either
    assert!(ids(&sx).await?.is_empty());
    Ok(())
}

/// A plan that already has a problem takes puts that add none, and refuses one that adds one
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn fix_gets_through_on_a_broken_plan<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a node whose why and what come from a doc in the working tree
    doc(&sx.repo, "docs/a.md", DESIGN)?;
    let linked = linking(work("A", 0), &["docs/a.md#rows"]);
    let answer = sx
        .service
        .put(&sx.plan, new(vec![linked]), &reef_api::NOBODY)
        .await?;
    assert_eq!(answer, Checked::Applied { versions: vec![1] });
    // the doc's removal breaks the plan: the link, and the why and the what it gave
    std::fs::remove_file(sx.repo.join("docs/a.md"))?;
    let broken = sx.service.check(&sx.plan).await?;
    assert_eq!(broken.len(), 3, "{broken:?}");
    assert!(
        broken
            .iter()
            .all(|problem| problem.source == "reef/central/A"),
        "{broken:?}"
    );
    // a put that adds nothing broken gets through anyway
    let answer = sx
        .service
        .put(&sx.plan, new(vec![work("B", 1)]), &reef_api::NOBODY)
        .await?;
    assert_eq!(answer, Checked::Applied { versions: vec![1] });
    // one that adds a problem is refused with its own problem alone, not A's
    let bad = new(vec![needing(work("C", 2), &["nope"])]);
    let answer = sx.service.put(&sx.plan, bad, &reef_api::NOBODY).await?;
    let expected = vec![problem("C", "needs `nope`, which is not a node")];
    assert_eq!(answer, Checked::Refused(expected));
    // and the fix gets through, leaving the plan whole
    let fix = vec![NodePut::new(work("A", 0), Some(1))];
    let answer = sx.service.put(&sx.plan, fix, &reef_api::NOBODY).await?;
    assert_eq!(answer, Checked::Applied { versions: vec![2] });
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    Ok(())
}

/// A put that gives work its what alone gets through, since the why it still lacks was a
/// problem already, worded the same
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn half_brief_fix_gets_through<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a plan holding work that says neither why nor what, written as an import would be
    let mut bare = work("A", 0);
    bare.spec.description = None;
    sx.service
        .store()
        .write_plan(&sx.plan, vec![bare].into())
        .await?;
    let broken = sx.service.check(&sx.plan).await?;
    assert_eq!(broken.len(), 2, "{broken:?}");
    // a put that writes its what alone adds no problem, so it gets through
    let mut half = work("A", 0);
    if let Some(description) = &mut half.spec.description {
        description.why = None;
    }
    let answer = sx
        .service
        .put(
            &sx.plan,
            vec![NodePut::new(half, Some(1))],
            &reef_api::NOBODY,
        )
        .await?;
    assert_eq!(answer, Checked::Applied { versions: vec![2] });
    // and the why's problem is left as it was, word for word
    assert_eq!(sx.service.check(&sx.plan).await?, broken[..1]);
    Ok(())
}

/// A group goes in with its members as one batch, where neither goes in alone
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn batch_adds_a_group_with_its_members<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a group alone is a piece of work that says neither why nor what, a problem for each
    let alone = sx
        .service
        .put(&sx.plan, new(vec![group("G", 0)]), &reef_api::NOBODY)
        .await?;
    let Checked::Refused(problems) = alone else {
        panic!("a group with no members was written: {alone:?}");
    };
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0]
            .to_string()
            .starts_with("reef/central/G: `G` does not say why it is needed: "),
        "{problems:?}"
    );
    assert!(
        problems[1]
            .to_string()
            .starts_with("reef/central/G: `G` does not say what finishing it will do: "),
        "{problems:?}"
    );
    // a member alone names a group that isn't a node
    let alone = sx
        .service
        .put(&sx.plan, new(vec![member("m1", "G", 1)]), &reef_api::NOBODY)
        .await?;
    let expected = vec![problem("m1", "group `G` is not a node")];
    assert_eq!(alone, Checked::Refused(expected));
    // together they go in, each at version 1
    let batch = new(vec![
        group("G", 0),
        member("m1", "G", 1),
        member("m2", "G", 2),
    ]);
    let answer = sx.service.put(&sx.plan, batch, &reef_api::NOBODY).await?;
    assert_eq!(
        answer,
        Checked::Applied {
            versions: vec![1, 1, 1]
        }
    );
    // in written order, and with nothing wrong
    assert_eq!(ids(&sx).await?, ["G", "m1", "m2"]);
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    Ok(())
}

/// A link to a doc or heading the working tree lacks is refused, and one it has is taken from
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn missing_doc_is_refused_and_present_doc_accepted<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    // a node whose why and what come from a doc the working tree has
    doc(&sx.repo, "docs/design.md", DESIGN)?;
    let linked = linking(work("A", 0), &["docs/design.md#rows"]);
    let answer = sx
        .service
        .put(&sx.plan, new(vec![linked]), &reef_api::NOBODY)
        .await?;
    assert_eq!(answer, Checked::Applied { versions: vec![1] });
    // its brief form is taken from the linked section
    let payload = sx.service.payload(&sx.plan).await?;
    let a = &payload.nodes[0];
    assert_eq!(a.why_from.as_deref(), Some("Context"));
    assert_eq!(a.what_from.as_deref(), Some("What it does"));
    // a link to a doc that isn't there is refused with check's message
    let gone = linking(work("B", 1), &["docs/gone.md"]);
    let mut gone_written = gone.clone();
    gone_written.spec.description = work("B", 1).spec.description;
    let answer = sx
        .service
        .put(&sx.plan, new(vec![gone_written]), &reef_api::NOBODY)
        .await?;
    let expected = vec![problem(
        "B",
        "doc `docs/gone.md` not found (looked for docs/gone.md)",
    )];
    assert_eq!(answer, Checked::Refused(expected));
    // and so is a link to a heading the doc doesn't have
    let mut nope = work("C", 2);
    nope.spec.docs = vec!["docs/design.md#nope".to_string()];
    let answer = sx
        .service
        .put(&sx.plan, new(vec![nope]), &reef_api::NOBODY)
        .await?;
    let expected = vec![problem(
        "C",
        "doc `docs/design.md#nope`: docs/design.md has no heading with the id `nope`",
    )];
    assert_eq!(answer, Checked::Refused(expected));
    // with only the node that links what is there written
    assert_eq!(ids(&sx).await?, ["A"]);
    Ok(())
}

/// A link that leaves the repo is refused, though the file it names is there
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn link_leaving_the_repo_is_refused<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a doc beside the repo, which a link from the repo's root can climb out to
    doc(&sx.dir, "outside.md", DESIGN)?;
    let out = linking(work("A", 0), &["../outside.md#rows"]);
    // refused with check's message, as a link that leaves the repo, and not briefed from it
    let answer = sx
        .service
        .put(&sx.plan, new(vec![out]), &reef_api::NOBODY)
        .await?;
    let Checked::Refused(problems) = answer else {
        panic!("a link that leaves the repo was written: {answer:?}");
    };
    assert_eq!(
        problems[0],
        problem("A", "doc `../outside.md#rows` leaves the repo")
    );
    assert!(
        problems[1]
            .message
            .contains("does not say why it is needed"),
        "{problems:?}"
    );
    assert!(ids(&sx).await?.is_empty());
    Ok(())
}

/// A batch with a stale put is refused as stale before it is checked, and writes nothing
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn stale_put_in_a_batch_writes_nothing<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a node at version 1
    sx.service
        .put(&sx.plan, new(vec![work("A", 0)]), &reef_api::NOBODY)
        .await?;
    // a fresh node beside an edit of it from a version it never had, which would break the plan
    let batch = vec![
        NodePut::new(work("B", 1), None),
        NodePut::new(needing(work("A", 0), &["nope"]), Some(7)),
    ];
    let answer = sx.service.put(&sx.plan, batch, &reef_api::NOBODY).await?;
    let moved = StalePut {
        id: "A".to_string(),
        refusal: Refusal::Moved,
    };
    assert_eq!(answer, Checked::Stale(vec![moved]));
    // a new node over one that exists, and an edit of one that doesn't, are stale too
    let batch = vec![
        NodePut::new(work("A", 0), None),
        NodePut::new(work("Z", 2), Some(1)),
    ];
    let answer = sx.service.put(&sx.plan, batch, &reef_api::NOBODY).await?;
    let stale = vec![
        StalePut {
            id: "A".to_string(),
            refusal: Refusal::Exists,
        },
        StalePut {
            id: "Z".to_string(),
            refusal: Refusal::Missing,
        },
    ];
    assert_eq!(answer, Checked::Stale(stale));
    // and neither batch wrote its fresh node
    assert_eq!(ids(&sx).await?, ["A"]);
    Ok(())
}

/// A batch the store can't keep is an error: a node put twice, or members listed inline
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn batch_it_cant_keep_is_an_error<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // one node put twice in one batch
    let twice = new(vec![work("A", 0), work("A", 1)]);
    let error = sx
        .service
        .put(&sx.plan, twice, &reef_api::NOBODY)
        .await
        .expect_err("a node put twice was written");
    assert!(format!("{error:#}").contains("put twice"), "{error:#}");
    // a group with its members inline, rather than each a node of its own
    let mut inline = group("G", 0);
    inline.spec.nodes = vec![NodeSpec {
        id: "m".to_string(),
        ..NodeSpec::default()
    }];
    let error = sx
        .service
        .put(&sx.plan, new(vec![inline]), &reef_api::NOBODY)
        .await
        .expect_err("inline members were written");
    assert!(format!("{error:#}").contains("inline"), "{error:#}");
    // and nothing was written
    assert!(ids(&sx).await?.is_empty());
    Ok(())
}

/// Removals are judged with their batch: a node another needs can't go alone, nor a group
/// without its members, a stale removal writes nothing, and the batch's change names each node
/// removed
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn removes_are_checked_with_the_batch<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a group of two, and work that needs one of them
    let batch = new(vec![
        group("G", 0),
        member("m1", "G", 1),
        member("m2", "G", 2),
        needing(work("W", 3), &["m1"]),
    ]);
    let applied = sx.service.put(&sx.plan, batch, &reef_api::NOBODY).await?;
    assert_eq!(
        applied,
        Checked::Applied {
            versions: vec![1, 1, 1, 1]
        }
    );
    let mut changes = sx.service.changes();
    // a node another needs can't be removed alone
    let needed = Puts::removing(vec![NodeRemove::new("m1", 1)]);
    let refused = sx
        .service
        .batch(&sx.plan, needed, &reef_api::NOBODY)
        .await?;
    let expected = vec![problem("W", "needs `m1`, which is not a node")];
    assert_eq!(refused, Checked::Refused(expected));
    // nor a group without its members
    let alone = Puts::removing(vec![NodeRemove::new("G", 1)]);
    let refused = sx.service.batch(&sx.plan, alone, &reef_api::NOBODY).await?;
    let expected = vec![
        problem("m1", "group `G` is not a node"),
        problem("m2", "group `G` is not a node"),
    ];
    assert_eq!(refused, Checked::Refused(expected));
    // a removal of a node that has moved on is stale, and so is one of a node that isn't there
    let stale = Puts::removing(vec![NodeRemove::new("m2", 7), NodeRemove::new("nope", 1)]);
    let refused = sx.service.batch(&sx.plan, stale, &reef_api::NOBODY).await?;
    let expected = vec![
        StalePut {
            id: "m2".to_string(),
            refusal: Refusal::Moved,
        },
        StalePut {
            id: "nope".to_string(),
            refusal: Refusal::Missing,
        },
    ];
    assert_eq!(refused, Checked::Stale(expected));
    // a node put and removed in one batch is one the store can't keep
    let both = Puts {
        puts: new(vec![work("X", 4)]),
        removes: vec![NodeRemove::new("X", 1)],
    };
    let error = sx
        .service
        .batch(&sx.plan, both, &reef_api::NOBODY)
        .await
        .expect_err("a node put and removed was written");
    assert!(
        format!("{error:#}").contains("put and removed in one batch"),
        "{error:#}"
    );
    // nothing refused was removed, and nothing was sent
    assert_eq!(ids(&sx).await?, ["G", "m1", "m2", "W"]);
    assert!(changes.try_recv().is_err());
    // the need moved off in the same batch as the group and its members go
    let together = Puts {
        puts: vec![NodePut::new(work("W", 3), Some(1))],
        removes: vec![
            NodeRemove::new("G", 1),
            NodeRemove::new("m1", 1),
            NodeRemove::new("m2", 1),
        ],
    };
    let applied = sx
        .service
        .batch(&sx.plan, together, &reef_api::NOBODY)
        .await?;
    assert_eq!(applied, Checked::Applied { versions: vec![2] });
    assert_eq!(ids(&sx).await?, ["W"]);
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    // and its one change names the node written and each node removed
    let expected = Change::NodesPut {
        plan: sx.plan.clone(),
        nodes: vec![PutNode {
            id: "W".to_string(),
            version: 2,
        }],
        removed: vec!["G".to_string(), "m1".to_string(), "m2".to_string()],
    };
    assert_eq!(changes.try_recv()?, expected);
    Ok(())
}

/// Two puts that each leave the plan whole, but together make a cycle, can't both get in
///
/// The first is held mid-write, under the plan's lock. The second waits for the lock, then is
/// judged against the plan the first left, rather than the one it read.
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn concurrent_puts_that_together_cycle_one_is_refused<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    // two nodes at version 1, each fine needing the other alone
    let batch = new(vec![work("Y", 0), work("Z", 1)]);
    sx.service.put(&sx.plan, batch, &reef_api::NOBODY).await?;
    let first = vec![NodePut::new(needing(work("Y", 0), &["Z"]), Some(1))];
    let second = vec![NodePut::new(needing(work("Z", 1), &["Y"]), Some(1))];
    // the first put stops once it is judged, just before its write
    let pause = sx.faults.pause_next_node_write();
    let write = sx.service.put(&sx.plan, first, &reef_api::NOBODY);
    let racer = async {
        pause.reached.notified().await;
        // the second waits on the plan's lock, rather than being judged beside the first
        let put = sx.service.put(&sx.plan, second, &reef_api::NOBODY);
        tokio::pin!(put);
        let waited = tokio::time::timeout(Duration::from_millis(200), &mut put)
            .await
            .is_err();
        // let the first write, and the second be judged after it
        pause.resume.notify_one();
        (waited, put.await)
    };
    let (written, (waited, put)) = tokio::join!(write, racer);
    assert_eq!(written?, Checked::Applied { versions: vec![2] });
    assert!(waited, "the second put didn't wait for the first");
    // the second would close a cycle, so it is refused
    let Checked::Refused(problems) = put? else {
        panic!("both halves of a cycle were written");
    };
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].message.starts_with("dependency cycle"),
        "{problems:?}"
    );
    // the plan is whole, and Z wasn't written
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    let z = sx.service.get(&sx.plan, "Z").await?.expect("Z was put");
    assert_eq!(z.version, 1);
    Ok(())
}

/// A put that waits on a whole-plan write is judged against the plan that write leaves
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn put_during_checked_import_is_judged_against_it<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    // a node a put will need, which a whole-plan write drops
    sx.service
        .put(&sx.plan, new(vec![work("Y", 0)]), &reef_api::NOBODY)
        .await?;
    let pause = sx.faults.pause_next_flip();
    let write = sx
        .service
        .write_plan(&sx.plan, vec![work("W", 0)].into(), &reef_api::NOBODY);
    let racer = async {
        pause.reached.notified().await;
        // the put waits on the plan's lock while the write holds it
        let put = sx.service.put(
            &sx.plan,
            new(vec![needing(work("X", 1), &["Y"])]),
            &reef_api::NOBODY,
        );
        tokio::pin!(put);
        let waited = tokio::time::timeout(Duration::from_millis(200), &mut put)
            .await
            .is_err();
        // let the write flip, and the put be judged after it
        pause.resume.notify_one();
        (waited, put.await)
    };
    let (written, (waited, put)) = tokio::join!(write, racer);
    assert!(
        matches!(written?, Rewrite::Applied(_)),
        "the whole-plan write was refused"
    );
    assert!(waited, "the put didn't wait for the write");
    // the node it needs is gone, so it is refused
    let expected = vec![problem("X", "needs `Y`, which is not a node")];
    assert_eq!(put?, Checked::Refused(expected));
    assert_eq!(ids(&sx).await?, ["W"]);
    Ok(())
}

/// A whole-plan write that would add a problem is refused before it reserves a revision
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn checked_import_refuses_a_broken_plan<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // the plan's row as it stands
    let row = sx.service.store().backend().plan(&sx.plan).await?;
    // an import into the empty plan with one broken node is refused with its problem
    let broken = vec![work("A", 0), needing(work("B", 1), &["nope"])];
    let answer = sx
        .service
        .write_plan(&sx.plan, broken.into(), &reef_api::NOBODY)
        .await?;
    let expected = vec![problem("B", "needs `nope`, which is not a node")];
    assert_eq!(answer, Rewrite::Refused(expected));
    // leaving the plan's row as it was: no revision reserved, none made current
    assert_eq!(sx.service.store().backend().plan(&sx.plan).await?, row);
    assert!(ids(&sx).await?.is_empty());
    // and a whole import goes in
    let whole = vec![work("A", 0), needing(work("B", 1), &["A"])];
    let answer = sx
        .service
        .write_plan(&sx.plan, whole.into(), &reef_api::NOBODY)
        .await?;
    assert!(matches!(answer, Rewrite::Applied(_)), "{answer:?}");
    assert_eq!(ids(&sx).await?, ["A", "B"]);
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    Ok(())
}

/// A plan's payload is what `Graph::build` and the renderer make of its stored nodes
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn payload_equals_graph_build_of_stored_nodes<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    // a group, two members, one taking its why and what from a doc, one from a page of the
    // plan's, and a node after them
    doc(&sx.repo, "docs/design.md", DESIGN)?;
    put_page(&sx, "pages/rows.md", DESIGN, None).await?;
    let mut c11 = linking(member("C11", "M3", 1), &["docs/design.md#rows"]);
    c11.body = "# C11\n\nSee [the rows](docs/design.md#rows).\n".to_string();
    let written = vec![
        group("M3", 0),
        c11,
        needing(
            linking(member("C53", "M3", 2), &["pages/rows.md#rows"]),
            &["C11"],
        ),
        needing(work("C14", 3), &["C53"]),
    ];
    let answer = sx
        .service
        .put(&sx.plan, new(written.clone()), &reef_api::NOBODY)
        .await?;
    assert_eq!(
        answer,
        Checked::Applied {
            versions: vec![1, 1, 1, 1]
        }
    );
    // the stored nodes read back as they were written
    let listing = sx.service.list(&sx.plan).await?;
    let specs: Vec<NodeSpec> = listing.nodes.iter().map(|node| node.spec.clone()).collect();
    let expected: Vec<NodeSpec> = written.iter().map(|node| node.spec.clone()).collect();
    assert_eq!(specs, expected);
    // the oracle: the graph their records build, briefed from the plan's pages over the working
    // tree and rendered
    let records = listing.records(&sx.plan)?;
    let (mut graph, mut problems) = Graph::build(nodes_from_records(records));
    let pages: MemSource = sx
        .service
        .pages(&sx.plan)
        .await?
        .pages
        .into_iter()
        .map(|page| (page.path, page.text))
        .collect();
    let renderer = Renderer::new(
        Layered::new(pages, RepoSource::new(&sx.repo)),
        Sections::default(),
    );
    problems.extend(renderer.prepare(&mut graph));
    assert_eq!(problems, Vec::<Diagnostic>::new());
    let oracle = renderer.payload(&graph, |_| None);
    // the service's payload is that, field for field, its links under the plan's docs
    let docs = paths::docs(&sx.plan);
    let oracle = serde_json::to_string(&oracle)?.replace(ROOT, &docs);
    let payload = sx.service.payload(&sx.plan).await?;
    assert_eq!(
        serde_json::to_value(&payload)?,
        serde_json::from_str::<serde_json::Value>(&oracle)?
    );
    // in written order, each member under its group
    let ids: Vec<&str> = payload.nodes.iter().map(|node| node.id.as_str()).collect();
    assert_eq!(ids, ["M3", "C11", "C53", "C14"]);
    let c11 = &payload.nodes[1];
    assert_eq!(c11.parent.as_deref(), Some("M3"));
    // named in its plan, its brief form taken from the doc, and its links resolved
    assert_eq!(c11.origin.to_string(), "reef/central/C11");
    assert_eq!(c11.why_from.as_deref(), Some("Context"));
    let page = format!("{docs}docs/design.html#rows");
    assert_eq!(c11.docs[0].href, page);
    assert!(
        c11.html.contains(&format!("href=\"{page}\"")),
        "{}",
        c11.html
    );
    assert!(!c11.html.contains(ROOT), "{}", c11.html);
    Ok(())
}

/// A put to a plan no one listed, or of a project no one registered, is an error that says so
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn put_to_unlisted_plan_is_an_error<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a plan of the registered project that no one listed
    let unlisted = PlanName::new("reef", "unlisted")?;
    let error = sx
        .service
        .put(&unlisted, new(vec![work("A", 0)]), &reef_api::NOBODY)
        .await
        .expect_err("a put to an unlisted plan was written");
    let not_listed = error
        .downcast_ref::<NotListed>()
        .expect("the error is NotListed");
    assert_eq!(not_listed.0, unlisted);
    // and a plan of a project no one registered, whether put to, checked or built
    let unknown = PlanName::new("nobody", "central")?;
    for error in [
        sx.service
            .put(&unknown, new(vec![work("A", 0)]), &reef_api::NOBODY)
            .await
            .expect_err("a put to an unknown project was written"),
        sx.service
            .check(&unknown)
            .await
            .expect_err("an unknown project's plan was checked"),
        sx.service
            .payload(&unknown)
            .await
            .expect_err("an unknown project's plan was built"),
    ] {
        let not_registered = error
            .downcast_ref::<NotRegistered>()
            .expect("the error is NotRegistered");
        assert_eq!(not_registered.0, "nobody");
    }
    Ok(())
}

/// A single put's write refused by the backend is an error, as another process having written
/// the plan would make it
///
/// One write lands whole, so it is written in place, only over the version its writer read.
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn node_write_refused_in_place_is_an_error<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // the write is refused, as another process having written would refuse it
    sx.faults.refuse_node_writes_after(0);
    let error = sx
        .service
        .put(&sx.plan, new(vec![work("A", 0)]), &reef_api::NOBODY)
        .await
        .expect_err("a refused write was answered as written");
    // it names the node and says another process wrote the plan
    let message = format!("{error:#}");
    assert!(message.contains("node `A`"), "{message}");
    assert!(message.contains("another process"), "{message}");
    assert!(ids(&sx).await?.is_empty());
    Ok(())
}

/// A batch killed partway leaves the plan as it was, and the next write prunes what it left
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn killed_batch_leaves_the_plan_as_it_was<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a plan of two nodes, then a batch that changes one, adds one and removes the other
    sx.service
        .put(
            &sx.plan,
            new(vec![work("A", 0), work("B", 1)]),
            &reef_api::NOBODY,
        )
        .await?;
    let before = sx.service.list(&sx.plan).await?;
    let mut changed = work("A", 0);
    changed.spec.title = Some("A Changed".to_string());
    let batch = Puts {
        puts: vec![
            NodePut::new(changed, Some(1)),
            NodePut::new(work("C", 2), None),
        ],
        removes: vec![NodeRemove::new("B", 1)],
    };
    // killed after one of its rows is written
    sx.faults.fail_rows_after(1);
    let error = sx
        .service
        .batch(&sx.plan, batch, &reef_api::NOBODY)
        .await
        .expect_err("the killed batch was answered as written");
    assert!(format!("{error:#}").contains("killed"), "{error:#}");
    // none of it shows: every node as it was, at the version it was
    assert_eq!(sx.service.list(&sx.plan).await?, before);
    // what it wrote is named pending, and the next write prunes it
    let backend = sx.service.store().backend();
    let row = backend.plan(&sx.plan).await?.expect("the plan is listed");
    assert_ne!(row.pending, 0);
    let dead = RevisionKey::new(&sx.plan, row.pending);
    assert_eq!(backend.nodes(&dead, None).await?.len(), 1);
    let answer = sx
        .service
        .put(&sx.plan, new(vec![work("D", 3)]), &reef_api::NOBODY)
        .await?;
    assert_eq!(answer, Checked::Applied { versions: vec![1] });
    assert!(backend.nodes(&dead, None).await?.is_empty());
    let row = backend.plan(&sx.plan).await?.expect("the plan is listed");
    assert_eq!((row.pending, row.retired), (0, 0));
    assert_eq!(ids(&sx).await?, ["A", "B", "D"]);
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    Ok(())
}

/// A batch of several nodes moves only their versions on, so an edit read before it of a node
/// it doesn't touch still gets in after it
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn untouched_nodes_keep_their_versions_through_a_batch<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    // three nodes, and an edit of the last read at its version now
    sx.service
        .put(
            &sx.plan,
            new(vec![work("A", 0), work("B", 1), work("C", 2)]),
            &reef_api::NOBODY,
        )
        .await?;
    let read = sx.service.get(&sx.plan, "C").await?.expect("C was put");
    assert_eq!(read.version, 1);
    // a batch elsewhere: A changed, D added and B removed, as one revision
    let revision = sx.service.list(&sx.plan).await?.revision;
    let batch = Puts {
        puts: vec![
            NodePut::new(work("A", 0), Some(1)),
            NodePut::new(work("D", 3), None),
        ],
        removes: vec![NodeRemove::new("B", 1)],
    };
    let answer = sx.service.batch(&sx.plan, batch, &reef_api::NOBODY).await?;
    assert_eq!(
        answer,
        Checked::Applied {
            versions: vec![2, 1]
        }
    );
    // it landed as a revision of its own, which C is in at the version it was read at
    let listing = sx.service.list(&sx.plan).await?;
    assert_ne!(listing.revision, revision);
    let versions: Vec<(&str, u64)> = listing
        .nodes
        .iter()
        .map(|node| (node.spec.id.as_str(), node.version))
        .collect();
    assert_eq!(versions, [("A", 2), ("C", 1), ("D", 1)]);
    // so the edit of C read before the batch gets in after it
    let mut edit = NodeWrite::from(read);
    edit.spec.title = Some("C Edited".to_string());
    let answer = sx
        .service
        .put(
            &sx.plan,
            vec![NodePut::new(edit, Some(1))],
            &reef_api::NOBODY,
        )
        .await?;
    assert_eq!(answer, Checked::Applied { versions: vec![2] });
    Ok(())
}

/// Queues a node at the bottom of project `reef`'s queue
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `plan` - The node's plan
/// * `id` - The node's id
async fn queue_last<B: Backend>(sx: &Sx<B>, plan: &PlanName, id: &str) -> anyhow::Result<Queued> {
    let edit = QueueEdit::Add {
        node: plan.node(id)?,
        at: Place::Bottom,
    };
    sx.service.edit_queue("reef", edit, &reef_api::NOBODY).await
}

/// next takes the queue's ready entries first across a project's plans, then each plan's ready
/// work in plan order, and narrowed to one plan, that plan's entries alone
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn next_follows_the_queue_across_plans<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // two plans, each with work of its own
    let other = PlanName::new("reef", "other")?;
    sx.service.add_plan(&other, &reef_api::NOBODY).await?;
    sx.service
        .put(
            &sx.plan,
            new(vec![work("A", 0), work("B", 1)]),
            &reef_api::NOBODY,
        )
        .await?;
    sx.service
        .put(&other, new(vec![work("X", 0)]), &reef_api::NOBODY)
        .await?;
    // X then B queued
    queue_last(&sx, &other, "X").await?;
    queue_last(&sx, &sx.plan, "B").await?;
    // across the plans, the queue's first, then each plan's in plan order, plan by plan
    let next = sx.service.project_next("reef").await?;
    let ready: Vec<(String, bool)> = next
        .ready
        .iter()
        .map(|r| (format!("{}/{}", r.plan.as_ref().unwrap(), r.id), r.queued))
        .collect();
    let expected = [
        ("reef/other/X".to_string(), true),
        ("reef/central/B".to_string(), true),
        ("reef/central/A".to_string(), false),
    ];
    assert_eq!(ready, expected);
    assert_eq!(next.plans, [sx.plan.clone(), other.clone()]);
    // narrowed to one plan, the other's entries are left out
    let central = sx.service.next(&sx.plan).await?;
    let ready: Vec<(&str, bool)> = central
        .ready
        .iter()
        .map(|r| (r.id.as_str(), r.queued))
        .collect();
    assert_eq!(ready, [("B", true), ("A", false)]);
    assert_eq!(central.plans, std::slice::from_ref(&sx.plan));
    Ok(())
}

/// The queue's listing says what each entry is now: ready, waiting on its needs, done, a
/// group's ready members, or missing once its node is gone
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn queue_lists_each_entry_with_its_state<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // work, work needing it, work done, a group of one, and work about to go
    let mut done = work("D", 2);
    done.spec.status = Some(Status::Done);
    let nodes = vec![
        work("A", 0),
        needing(work("B", 1), &["A"]),
        done,
        group("G", 3),
        member("m1", "G", 4),
        work("E", 5),
    ];
    sx.service
        .put(&sx.plan, new(nodes), &reef_api::NOBODY)
        .await?;
    for id in ["B", "A", "D", "G", "E"] {
        queue_last(&sx, &sx.plan, id).await?;
    }
    // E goes from its plan, and stays queued
    let gone = Puts::removing(vec![NodeRemove::new("E", 1)]);
    assert!(matches!(
        sx.service.batch(&sx.plan, gone, &reef_api::NOBODY).await?,
        Checked::Applied { .. }
    ));
    // each entry's state, in the queue's order, under ranks that sort it
    let listing = sx.service.queue("reef").await?;
    assert_eq!(listing.plans, std::slice::from_ref(&sx.plan));
    let states: Vec<(&str, &EntryState)> = listing
        .entries
        .iter()
        .map(|listed| (listed.entry.node.id.as_str(), &listed.entry.state))
        .collect();
    let needs = vec![WaitsOn {
        id: "A".to_string(),
        status: Status::Todo,
        through: None,
    }];
    assert_eq!(
        states,
        [
            ("B", &EntryState::Waiting(needs)),
            ("A", &EntryState::Ready(vec!["A".to_string()])),
            ("D", &EntryState::Done),
            ("G", &EntryState::Ready(vec!["m1".to_string()])),
            ("E", &EntryState::Missing),
        ]
    );
    let ranks: Vec<&str> = listing.entries.iter().map(|l| l.rank.as_str()).collect();
    assert!(ranks.windows(2).all(|w| w[0] < w[1]), "{ranks:?}");
    // a missing entry can still be taken off
    let off = QueueEdit::Remove {
        node: sx.plan.node("E")?,
    };
    assert!(matches!(
        sx.service
            .edit_queue("reef", off, &reef_api::NOBODY)
            .await?,
        Queued::Applied { .. }
    ));
    // while a node not in its plan isn't queued, and an unlisted plan or unknown project is an
    // error
    let nope = sx.plan.node("nope")?;
    assert_eq!(
        queue_last(&sx, &sx.plan, "nope").await?,
        Queued::NotInPlan { node: nope }
    );
    let unlisted = PlanName::new("reef", "unlisted")?;
    let error = queue_last(&sx, &unlisted, "A").await.unwrap_err();
    assert!(error.downcast_ref::<NotListed>().is_some(), "{error:#}");
    let error = sx.service.queue("nobody").await.unwrap_err();
    assert!(error.downcast_ref::<NotRegistered>().is_some(), "{error:#}");
    Ok(())
}

/// A queue edit made is a change to its project, and one refused is none
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn queue_edit_is_a_change_and_a_refusal_none<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    sx.service
        .put(&sx.plan, new(vec![work("A", 0)]), &reef_api::NOBODY)
        .await?;
    let mut changes = sx.service.changes();
    // an entry added tells the stream its plan's queue changed
    queue_last(&sx, &sx.plan, "A").await?;
    let expected = Change::QueueChanged {
        project: "reef".to_string(),
        plan: Some(sx.plan.clone()),
    };
    assert_eq!(changes.try_recv()?, expected);
    // a move of a node not queued, and an add of one not in its plan, tell it nothing
    let stray = QueueEdit::Move {
        node: sx.plan.node("X")?,
        at: Place::Top,
    };
    assert!(matches!(
        sx.service
            .edit_queue("reef", stray, &reef_api::NOBODY)
            .await?,
        Queued::NotQueued { .. }
    ));
    queue_last(&sx, &sx.plan, "nope").await?;
    assert!(changes.try_recv().is_err());
    Ok(())
}

/// One queue edit adding several nodes is one change to the stream, however many it adds, and
/// one naming a node not in its plan writes none of them and tells the stream nothing
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn adding_several_nodes_is_one_change<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    sx.service
        .put(
            &sx.plan,
            new(vec![work("A", 0), work("B", 0), work("C", 0)]),
            &reef_api::NOBODY,
        )
        .await?;
    let mut changes = sx.service.changes();
    // A and C at the bottom, then B and C at the top, in their order
    let add_all = |ids: &[&str], at: Place| -> anyhow::Result<QueueEdit> {
        let nodes = ids
            .iter()
            .map(|id| sx.plan.node(*id))
            .collect::<Result<_, _>>()?;
        Ok(QueueEdit::AddAll { nodes, at })
    };
    let expected = Change::QueueChanged {
        project: "reef".to_string(),
        plan: Some(sx.plan.clone()),
    };
    for (ids, at) in [
        (&["A", "C"][..], Place::Bottom),
        (&["B", "C"][..], Place::Top),
    ] {
        let edit = add_all(ids, at)?;
        let queued = sx
            .service
            .edit_queue("reef", edit, &reef_api::NOBODY)
            .await?;
        assert!(matches!(queued, Queued::Applied { .. }), "{queued:?}");
        // each edit told once, not once a node
        assert_eq!(changes.try_recv()?, expected);
        assert!(changes.try_recv().is_err());
    }
    let order = |listing: reef_api::QueueListing| -> Vec<String> {
        listing
            .entries
            .into_iter()
            .map(|listed| listed.entry.node.id)
            .collect()
    };
    let before = order(sx.service.queue("reef").await?);
    assert_eq!(before, ["B", "C", "A"]);
    // A, then one not in its plan: neither is written, and the stream hears nothing
    let edit = add_all(&["A", "nope"], Place::Top)?;
    assert_eq!(
        sx.service
            .edit_queue("reef", edit, &reef_api::NOBODY)
            .await?,
        Queued::NotInPlan {
            node: sx.plan.node("nope")?
        }
    );
    assert_eq!(order(sx.service.queue("reef").await?), before);
    assert!(changes.try_recv().is_err());
    Ok(())
}

/// Puts a page into a plan, at the version its writer read, failing unless it is written
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `path` - The page's path
/// * `text` - Its markdown
/// * `read` - The version its writer read, or `None` for a new page
async fn put_page<B: Backend>(
    sx: &Sx<B>,
    path: &str,
    text: &str,
    read: Option<u64>,
) -> anyhow::Result<u64> {
    let edit = PageEdit::Put {
        page: PageWrite::new(path, text),
        read,
    };
    match sx
        .service
        .edit_page(&sx.plan, edit, &reef_api::NOBODY)
        .await?
    {
        PageEdited::Applied {
            version: Some(version),
        } => Ok(version),
        other => anyhow::bail!("the page wasn't put: {other:?}"),
    }
}

/// A page with a why and a what of its own under its `Rows` heading
const PAGE: &str = "# The page\n\n## Rows\n\n### Context\n\nPages are kept.\n\n### What it does\n\nPages go with the plan.\n";

/// A note, as a check judges it: a gotcha linking what it is given
///
/// # Arguments
///
/// * `name` - The note's name
/// * `links` - What it links
fn noting(name: &str, links: &[&str]) -> reef_model::NoteSpec {
    reef_model::NoteSpec {
        name: name.to_string(),
        note_type: "gotcha".to_string(),
        description: format!("What {name} says"),
        links: links.iter().map(|link| link.to_string()).collect(),
        ..reef_model::NoteSpec::default()
    }
}

/// Edits a note through the service, as nobody
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `edit` - The note to put or take out
async fn edit_note<B: Backend>(
    sx: &Sx<B>,
    edit: reef_api::NoteEdit,
) -> anyhow::Result<reef_api::NoteEdited> {
    sx.service
        .edit_note(&sx.plan, edit, &reef_api::NOBODY)
        .await
}

/// The problems of an edit the check refused, or a panic naming what came of it
///
/// # Arguments
///
/// * `edited` - What came of the edit
fn refused(edited: reef_api::NoteEdited) -> Vec<String> {
    match edited {
        reef_api::NoteEdited::Refused(problems) => {
            problems.iter().map(ToString::to_string).collect()
        }
        edited => panic!("the edit wasn't refused: {edited:?}"),
    }
}

/// A note's links are checked against the plan, and so is every write that would leave one
/// leading nowhere: taking out the page or the heading a note links, or the node, and taking out
/// a note a node's text links (C167)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn notes_are_checked_against_the_plan<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    use reef_api::{NoteEdit, NoteEdited};
    // a page with a heading, and a node
    put_page(&sx, "design.md", PAGE, None).await?;
    sx.service
        .put(&sx.plan, new(vec![work("A", 0)]), &reef_api::NOBODY)
        .await?;
    let mut changes = sx.service.changes();
    // a note linking the node, the heading and a note the plan lacks is refused, writing nothing
    let links = [
        "node:A",
        "design.md#rows",
        "note:b-run",
        "src/never-checked.rs",
    ];
    let put = |note, read| NoteEdit::Put { note, read };
    let answer = edit_note(&sx, put(noting("a-trap", &links), None)).await?;
    assert_eq!(
        refused(answer),
        ["note `a-trap`: the link `note:b-run` names `b-run`, which is not a note"]
    );
    assert!(
        sx.service
            .note(&sx.plan, "a-trap", Asker::default())
            .await?
            .is_none()
    );
    // and so are an unknown type and a link to a missing node, page and heading
    let mut typed = noting("c-typed", &["node:Z", "gone.md", "design.md#cols"]);
    typed.note_type = "tip".to_string();
    let answer = edit_note(&sx, put(typed, None)).await?;
    assert_eq!(
        refused(answer),
        [
            "note `c-typed`: its type `tip` is not one of gotcha, recipe, finding, decision, reference, feedback",
            "note `c-typed`: the link `node:Z` names `Z`, which is not a node",
            "note `c-typed`: doc `gone.md` not found (looked for gone.md)",
            "note `c-typed`: doc `design.md#cols`: design.md has no heading with the id `cols`",
        ]
    );
    // with the note it links put first, it is kept, and the change stream hears of it
    let answer = edit_note(&sx, put(noting("b-run", &[]), None)).await?;
    assert_eq!(answer, NoteEdited::Applied { version: Some(1) });
    let answer = edit_note(&sx, put(noting("a-trap", &links), None)).await?;
    assert_eq!(answer, NoteEdited::Applied { version: Some(1) });
    let heard = tokio::time::timeout(Duration::from_secs(5), changes.recv()).await??;
    assert_eq!(
        heard,
        Change::NotesChanged {
            plan: sx.plan.clone(),
            name: Some("b-run".to_string())
        }
    );
    // taking out the page it links is refused, as for a node's doc link
    let remove = PageEdit::Remove {
        path: "design.md".to_string(),
        read: 1,
    };
    let answer = sx
        .service
        .edit_page(&sx.plan, remove, &reef_api::NOBODY)
        .await?;
    let PageEdited::Refused(problems) = answer else {
        panic!("a page a note links was taken out: {answer:?}");
    };
    let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        problems,
        ["note `a-trap`: doc `design.md#rows` not found (looked for design.md)"]
    );
    // and so is dropping the heading it links
    let headless = PageEdit::Put {
        page: PageWrite::new("design.md", "# The page\n\nNo rows.\n"),
        read: Some(1),
    };
    let answer = sx
        .service
        .edit_page(&sx.plan, headless, &reef_api::NOBODY)
        .await?;
    let PageEdited::Refused(problems) = answer else {
        panic!("a heading a note links was dropped: {answer:?}");
    };
    assert_eq!(
        problems[0].to_string(),
        "note `a-trap`: doc `design.md#rows`: design.md has no heading with the id `rows`"
    );
    // and removing the node it links
    let gone = Puts::removing(vec![NodeRemove::new("A", 1)]);
    let answer = sx.service.batch(&sx.plan, gone, &reef_api::NOBODY).await?;
    let Checked::Refused(problems) = answer else {
        panic!("a node a note links was removed: {answer:?}");
    };
    assert_eq!(
        problems[0].to_string(),
        "note `a-trap`: the link `node:A` names `A`, which is not a node"
    );
    // a node's body that links a note keeps it in, and one that links a missing note is refused
    let mut linker = work("B", 1);
    linker.body = "See [the trap](note:a-trap).\n".to_string();
    sx.service
        .put(&sx.plan, new(vec![linker.clone()]), &reef_api::NOBODY)
        .await?;
    linker.body = "See [nothing](note:z-none).\n".to_string();
    let answer = sx
        .service
        .put(
            &sx.plan,
            vec![NodePut::new(linker, Some(1))],
            &reef_api::NOBODY,
        )
        .await?;
    assert_eq!(
        answer,
        Checked::Refused(vec![problem(
            "B",
            "the link `note:z-none` names `z-none`, which is not a note"
        )])
    );
    let remove = NoteEdit::Remove {
        name: "a-trap".to_string(),
        read: 1,
    };
    let answer = edit_note(&sx, remove).await?;
    assert_eq!(
        refused(answer),
        ["reef/central/B: the link `note:a-trap` names `a-trap`, which is not a note"]
    );
    // as does a page that links one, and a page at the path a note exports to is refused
    let answer = sx
        .service
        .edit_page(
            &sx.plan,
            PageEdit::Put {
                page: PageWrite::new("notes/b-run.md", "# B\n\nSee [it](note:b-run).\n"),
                read: None,
            },
            &reef_api::NOBODY,
        )
        .await?;
    let PageEdited::Refused(problems) = answer else {
        panic!("a page at a note's path was put: {answer:?}");
    };
    assert_eq!(
        problems[0].to_string(),
        "note `b-run`: the page `notes/b-run.md` is where it is exported, so one of them must move"
    );
    // and the plan's check lists none of them, since nothing that adds one was written
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::new());
    Ok(())
}

/// A project's notes are read by every plan's checks, so a plan's node, page or note may link
/// one, and taking out one any plan links is refused, naming the plan, until the link goes or
/// the plan keeps a note of that name; a project's or a user's own note judges only its links to
/// notes, within its scope, and a plan's text never links a user's own (C168)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn wide_notes_are_judged_from_every_plan<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    use reef_api::{NoteEdit, NoteEdited};
    use reef_service::WideOf;
    let project = WideOf::Project(&sx.plan.project);
    let nobody = Asker::default();
    let put = |note, read| NoteEdit::Put { note, read };
    // the project's note, which every plan reads
    let mut changes = sx.service.changes();
    let shared = noting("shared", &[]);
    let answer = sx
        .service
        .edit_wide_note(project, put(shared.clone(), None), nobody)
        .await?;
    assert_eq!(answer, NoteEdited::Applied { version: Some(1) });
    // which the change stream tells the project's plan of
    let heard = tokio::time::timeout(Duration::from_secs(5), changes.recv()).await??;
    assert_eq!(
        heard,
        Change::NotesChanged {
            plan: sx.plan.clone(),
            name: Some("shared".to_string())
        }
    );
    // a plan's note, a page and another plan's node each link it
    let answer = edit_note(&sx, put(noting("linking", &["note:shared"]), None)).await?;
    assert_eq!(answer, NoteEdited::Applied { version: Some(1) });
    put_page(
        &sx,
        "design.md",
        "# Design\n\nSee [it](note:shared).\n",
        None,
    )
    .await?;
    let side = PlanName::new(sx.plan.project.as_str(), "side")?;
    sx.service.add_plan(&side, &reef_api::NOBODY).await?;
    let mut linker = work("C1", 0);
    linker.body = "See [the note](note:shared).\n".to_string();
    sx.service
        .put(&side, new(vec![linker.clone()]), &reef_api::NOBODY)
        .await?;
    // and neither plan's check finds a problem
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::new());
    assert_eq!(sx.service.check(&side).await?, Vec::new());
    // so taking it out is refused, with each plan's problems, each naming its plan
    let remove = NoteEdit::Remove {
        name: "shared".to_string(),
        read: 1,
    };
    let answer = sx
        .service
        .edit_wide_note(project, remove.clone(), nobody)
        .await?;
    assert_eq!(
        refused(answer),
        [
            "reef/central: note `linking`: the link `note:shared` names `shared`, which is not a note",
            "reef/central: page `design.md`: the link `note:shared` names `shared`, which is not a note",
            "reef/side/C1: the link `note:shared` names `shared`, which is not a note",
        ]
    );
    let kept = sx.service.wide_note(project, "shared", nobody).await?;
    assert!(kept.is_some());
    // until the plan keeps a note of its name and the other plan's link goes
    let answer = edit_note(&sx, put(noting("shared", &[]), None)).await?;
    assert_eq!(answer, NoteEdited::Applied { version: Some(1) });
    linker.body = String::new();
    sx.service
        .put(
            &side,
            vec![NodePut::new(linker, Some(1))],
            &reef_api::NOBODY,
        )
        .await?;
    let answer = sx.service.edit_wide_note(project, remove, nobody).await?;
    assert_eq!(answer, NoteEdited::Applied { version: None });
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::new());
    // a project's note judges its links to notes within the project, and no other link
    let wide = noting("wide", &["node:Z9", "gone.md", "note:nobody"]);
    let answer = sx
        .service
        .edit_wide_note(project, put(wide, None), nobody)
        .await?;
    assert_eq!(
        refused(answer),
        ["note `wide`: the link `note:nobody` names `nobody`, which is not a note of the project"]
    );
    // a user's own notes are theirs alone, kept only once they signed in
    let mine = noting("my-way", &[]);
    let unsigned = sx
        .service
        .edit_wide_note(WideOf::Mine, put(mine.clone(), None), nobody)
        .await;
    let error = unsigned.expect_err("no one signed in keeps notes of their own");
    assert!(error.is::<reef_service::NotSignedIn>(), "{error:#}");
    let ada = an_admin(&sx.service).await?;
    let asker = Asker {
        user: Some(&ada),
        ..Asker::default()
    };
    let answer = sx
        .service
        .edit_wide_note(WideOf::Mine, put(mine, None), asker)
        .await?;
    assert_eq!(answer, NoteEdited::Applied { version: Some(1) });
    let linking = noting("my-link", &["note:my-way", "note:linking"]);
    let answer = sx
        .service
        .edit_wide_note(WideOf::Mine, put(linking, None), asker)
        .await?;
    assert_eq!(
        refused(answer),
        ["note `my-link`: the link `note:linking` names `linking`, which is not a note of yours"]
    );
    // and no plan's text links one, since every reader's check must judge it the same
    let answer = edit_note(&sx, put(noting("to-mine", &["note:my-way"]), None)).await?;
    assert_eq!(
        refused(answer),
        ["note `to-mine`: the link `note:my-way` names `my-way`, which is not a note"]
    );
    // while she reads hers under the plan, and no one else does
    let listed = sx.service.notes(&sx.plan, asker).await?;
    let names: Vec<&str> = listed
        .iter()
        .map(|stored| stored.note.name.as_str())
        .collect();
    assert_eq!(names, ["linking", "my-way", "shared"]);
    let listed = sx.service.notes(&sx.plan, nobody).await?;
    let names: Vec<&str> = listed
        .iter()
        .map(|stored| stored.note.name.as_str())
        .collect();
    assert_eq!(names, ["linking", "shared"]);
    Ok(())
}

/// A doc link naming a plan's page is checked, briefed and served from the page, which hides
/// the repo's file at its path
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn plan_pages_are_docs_over_the_repo<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // the repo's doc, and a page of the plan's at the same path, and one the repo hasn't
    doc(&sx.repo, "docs/design.md", DESIGN)?;
    put_page(&sx, "docs/design.md", PAGE, None).await?;
    put_page(&sx, "plan/only.md", PAGE, None).await?;
    // nodes linking each are checked against the pages, and written
    let a = linking(work("A", 0), &["docs/design.md#rows"]);
    let b = linking(work("B", 1), &["plan/only.md#rows"]);
    let answer = sx
        .service
        .put(&sx.plan, new(vec![a, b]), &reef_api::NOBODY)
        .await?;
    assert_eq!(
        answer,
        Checked::Applied {
            versions: vec![1, 1]
        }
    );
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    // each briefed from its page, the page hiding the repo's doc
    let payload = sx.service.payload(&sx.plan).await?;
    for node in &payload.nodes {
        let why = &node.why;
        assert!(why.contains("Pages are kept."), "{}: {why}", node.id);
        assert_eq!(node.why_from.as_deref(), Some("Context"));
    }
    // their links lead to the pages, served from the plan
    let docs = paths::docs(&sx.plan);
    assert_eq!(
        payload.nodes[1].docs[0].href,
        format!("{docs}plan/only.html#rows")
    );
    let page = sx
        .service
        .doc_page(&sx.plan, "docs/design.html", None)
        .await?
        .expect("the page is served");
    assert!(page.contains("Pages are kept."), "{page}");
    assert!(!page.contains("Rows are slow."), "{page}");
    let only = sx
        .service
        .doc_page(&sx.plan, "plan/only.html", None)
        .await?;
    assert!(only.is_some_and(|page| page.contains("<h2 id=\"rows\">")));
    // a heading the page lacks is refused, though the repo's doc has it
    let mut nope = work("C", 2);
    nope.spec.docs = vec!["docs/design.md#design-choices".to_string()];
    let answer = sx
        .service
        .put(&sx.plan, new(vec![nope]), &reef_api::NOBODY)
        .await?;
    let expected = vec![problem(
        "C",
        "doc `docs/design.md#design-choices`: docs/design.md has no heading with the id \
         `design-choices`",
    )];
    assert_eq!(answer, Checked::Refused(expected));
    Ok(())
}

/// A node of a kind, as a put writes it
///
/// # Arguments
///
/// * `node` - The node
/// * `kind` - Its kind's key
fn kinded(mut node: NodeWrite, kind: &str) -> NodeWrite {
    node.spec.kind = reef_model::NodeKind::parse(kind);
    node
}

/// The titles and paths of a book's items in order, a part as `# Title`
///
/// # Arguments
///
/// * `book` - The book
fn outline(book: &reef_model::Book) -> Vec<String> {
    book.items
        .iter()
        .map(|item| match item {
            reef_model::BookItem::Chapter(chapter) => {
                format!(
                    "{} {}",
                    chapter.title,
                    chapter.path.as_deref().unwrap_or("-")
                )
            }
            reef_model::BookItem::Part { title } => format!("# {title}"),
            reef_model::BookItem::Separator => "---".to_string(),
        })
        .collect()
}

/// A chapter's runs of HTML, joined
///
/// # Arguments
///
/// * `text` - The chapter's text
fn html_of(text: &reef_model::ChapterText) -> String {
    text.runs
        .iter()
        .map(|run| match run {
            reef_model::Run::Html { html } => html.clone(),
            other => format!("{other:?}"),
        })
        .collect()
}

/// A plan's book ends with its registers, one chapter for each kind its nodes have, each drawn
/// from the plan as it stands; a page at a register's path replaces it, listed with the
/// registers once, and a summary the plan names may list one itself (C148)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_plans_book_ends_with_its_registers<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a generic root, a feature done and one open, and an issue
    let mut shipped = kinded(work("C2", 1), "feature");
    shipped.spec.status = Some(Status::Done);
    let nodes = vec![
        work("R", 0),
        shipped,
        kinded(work("C4", 2), "feature"),
        kinded(work("C7", 3), "issue"),
    ];
    let answer = sx
        .service
        .put(&sx.plan, new(nodes), &reef_api::NOBODY)
        .await?;
    assert!(matches!(answer, Checked::Applied { .. }), "{answer:?}");
    // the book is the root, then a part of the registers, the features' before the issues'
    let book = sx.service.read(&sx.plan, None).await?;
    let expected = [
        "R Some work -",
        "# Registers",
        "Features registers/feature.md",
        "Issues registers/issue.md",
    ];
    assert_eq!(outline(&book), expected);
    // each served as a page of the plan's docs
    let docs = paths::docs(&sx.plan);
    let features = &book.chapters()[1];
    assert_eq!(features.page, Some(format!("{docs}registers/feature.html")));
    let page = sx
        .service
        .doc_page(&sx.plan, "registers/feature.html", None)
        .await?;
    assert!(page.is_some_and(|page| page.contains("<h1 id=\"features\">Features</h1>")));
    // its chapter draws the features from the plan, the done one by its what, the open by its why
    let text = sx
        .service
        .chapter(&sx.plan, "registers/feature.md", None)
        .await?;
    let text = text.expect("a register's chapter with no doc at its path");
    assert_eq!(text.title, "Features");
    let html = html_of(&text);
    let at = |s: &str| html.find(s).unwrap_or_else(|| panic!("{s} in {html}"));
    let planned = at(r#"<h2 id="planned">"#);
    assert!(at(r#"data-goto="C2""#) < planned, "{html}");
    assert!(at(r#"data-goto="C4""#) > planned, "{html}");
    assert!(html.contains("With C2, it is there."), "{html}");
    assert!(html.contains("Without C4, something is missing."), "{html}");
    assert!(!html.contains("C7"), "{html}");
    // the open one set done moves to the done list when the chapter is read again
    let mut done = kinded(work("C4", 2), "feature");
    done.spec.status = Some(Status::Done);
    let puts = vec![NodePut::new(done, Some(1))];
    let answer = sx.service.put(&sx.plan, puts, &reef_api::NOBODY).await?;
    assert!(matches!(answer, Checked::Applied { .. }), "{answer:?}");
    let text = sx
        .service
        .chapter(&sx.plan, "registers/feature.md", None)
        .await?;
    let html = html_of(&text.expect("the chapter again"));
    let planned = html.find(r#"<h2 id="planned">"#).expect("an open heading");
    assert!(html.find(r#"data-goto="C4""#) < Some(planned), "{html}");
    // a page at the features' path replaces their chapter, and is listed with the registers
    put_page(&sx, "registers/feature.md", "# Shipped\n\nBy hand.\n", None).await?;
    let book = sx.service.read(&sx.plan, None).await?;
    let expected = [
        "R Some work -",
        "# Registers",
        "Shipped registers/feature.md",
        "Issues registers/issue.md",
    ];
    assert_eq!(outline(&book), expected);
    let text = sx
        .service
        .chapter(&sx.plan, "registers/feature.md", None)
        .await?;
    let text = text.expect("the page's chapter");
    assert_eq!(text.title, "Shipped");
    assert!(html_of(&text).contains("By hand."), "{text:?}");
    // a summary may list a register itself, which the part then leaves out, and check passes
    put_page(
        &sx,
        "book/SUMMARY.md",
        "# Summary\n\n- [Issues](../registers/issue.md)\n",
        None,
    )
    .await?;
    let asker = Asker {
        local: true,
        ..Asker::default()
    };
    let named = sx
        .service
        .set_plan_docs(&sx.plan, Some("book/SUMMARY.md".to_string()), &asker)
        .await?;
    assert!(
        matches!(named, reef_api::DocsNamed::Applied { .. }),
        "{named:?}"
    );
    let book = sx.service.read(&sx.plan, None).await?;
    let titles: Vec<String> = outline(&book);
    assert_eq!(
        titles,
        [
            "Issues registers/issue.md",
            "# Registers",
            "Shipped registers/feature.md"
        ]
    );
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    Ok(())
}

/// A plan's book ends with its notes after its registers: those of the plan, its project and
/// its reader, the nearest of each name, a section for each type in the reference's order and a
/// page for each note, drawn from its keys, its links leading where they mean; another user's own
/// notes are never among them (C173)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_plans_book_ends_with_its_notes<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    use reef_api::{NoteEdit, NoteEdited};
    use reef_service::WideOf;
    let put = |note, read| NoteEdit::Put { note, read };
    let nobody = Asker::default();
    // a root, and a feature for a register before the notes
    let nodes = vec![work("R", 0), kinded(work("C2", 1), "feature")];
    let answer = sx
        .service
        .put(&sx.plan, new(nodes), &reef_api::NOBODY)
        .await?;
    assert!(matches!(answer, Checked::Applied { .. }), "{answer:?}");
    // the project's recipe, and its trap, which the plan's own trap hides
    let mut run = noting("shared-run", &[]);
    run.note_type = "recipe".to_string();
    let project = WideOf::Project(&sx.plan.project);
    for note in [run, noting("plan-trap", &[])] {
        let answer = sx
            .service
            .edit_wide_note(project, put(note, None), nobody)
            .await?;
        assert_eq!(answer, NoteEdited::Applied { version: Some(1) });
    }
    let mut trap = noting("plan-trap", &["node:R", "note:shared-run", "src/lib.rs"]);
    trap.body = "Read [the recipe](note:shared-run) first.\n".to_string();
    let answer = edit_note(&sx, put(trap, None)).await?;
    assert_eq!(answer, NoteEdited::Applied { version: Some(1) });
    // ada's own feedback, and eve's, which ada never reads
    let ada = an_admin(&sx.service).await?;
    let as_ada = Asker {
        user: Some(&ada),
        ..Asker::default()
    };
    let eve = reef_api::NewUser {
        name: "eve".to_string(),
        password: "correct horse battery".to_string(),
        admin: false,
    };
    let reef_api::UserAdded::Added(eve) = sx.service.add_user(eve, as_ada).await? else {
        anyhow::bail!("eve wasn't added");
    };
    let as_eve = Asker {
        user: Some(&eve),
        ..Asker::default()
    };
    for (name, asker) in [("my-way", as_ada), ("eve-way", as_eve)] {
        let mut way = noting(name, &[]);
        way.note_type = "feedback".to_string();
        let answer = sx
            .service
            .edit_wide_note(WideOf::Mine, put(way, None), asker)
            .await?;
        assert_eq!(answer, NoteEdited::Applied { version: Some(1) });
    }
    // read as ada, the book ends with the registers, then a section a type, each note in it
    let book = sx.service.read(&sx.plan, Some("ada")).await?;
    let expected = [
        "R Some work -",
        "# Registers",
        "Features registers/feature.md",
        "# Notes",
        "Gotchas -",
        "Recipes -",
        "Feedback -",
    ];
    assert_eq!(outline(&book), expected);
    let notes: Vec<(&str, Option<&str>)> = book.chapters()[2..]
        .iter()
        .map(|chapter| (chapter.title.as_str(), chapter.path.as_deref()))
        .collect();
    assert_eq!(
        notes,
        [
            ("Gotchas", None),
            ("plan-trap", Some("notes/plan-trap.md")),
            ("Recipes", None),
            ("shared-run", Some("notes/shared-run.md")),
            ("Feedback", None),
            ("my-way", Some("notes/my-way.md")),
        ]
    );
    // each note served as a page of the plan's docs
    let docs = paths::docs(&sx.plan);
    assert_eq!(
        book.chapters()[3].page,
        Some(format!("{docs}notes/plan-trap.html"))
    );
    // read as nobody, the book lists no one's own notes
    let book = sx.service.read(&sx.plan, None).await?;
    assert_eq!(outline(&book)[..6], expected[..6]);
    assert_eq!(outline(&book).len(), 6);
    // the plan's trap is its own, its links leading to the node and the project's recipe
    let text = sx
        .service
        .chapter(&sx.plan, "notes/plan-trap.md", Some("ada"))
        .await?;
    let text = text.expect("the plan's note's page");
    assert_eq!(text.title, "plan-trap");
    let html = html_of(&text);
    assert!(
        html.contains(r#"<span class="reef-note-type note-gotcha">gotcha</span>"#),
        "{html}"
    );
    assert!(!html.contains("reef-note-scope"), "{html}");
    assert!(html.contains("What plan-trap says"), "{html}");
    assert!(html.contains(r#"data-goto="R""#), "{html}");
    let recipe = format!(r#"href="{docs}notes/shared-run.html" data-note="shared-run""#);
    assert!(html.contains(&recipe), "{html}");
    assert!(html.contains("<code>src/lib.rs</code>"), "{html}");
    // the project's recipe says it is the project's, and ada's own way hers
    let text = sx
        .service
        .chapter(&sx.plan, "notes/shared-run.md", None)
        .await?;
    let html = html_of(&text.expect("the project's note's page"));
    assert!(
        html.contains(r#"<span class="reef-note-scope">project</span>"#),
        "{html}"
    );
    let text = sx
        .service
        .chapter(&sx.plan, "notes/my-way.md", Some("ada"))
        .await?;
    let html = html_of(&text.expect("ada's own note's page"));
    assert!(
        html.contains(r#"<span class="reef-note-scope">mine</span>"#),
        "{html}"
    );
    // which nobody else reads, as eve's is never ada's
    let page = sx
        .service
        .chapter(&sx.plan, "notes/my-way.md", None)
        .await?;
    assert!(page.is_none(), "{page:?}");
    let page = sx
        .service
        .chapter(&sx.plan, "notes/eve-way.md", Some("ada"))
        .await?;
    assert!(page.is_none(), "{page:?}");
    // and the page the plan's docs serve for a note is its page too
    let page = sx
        .service
        .doc_page(&sx.plan, "notes/shared-run.html", None)
        .await?;
    let page = page.expect("the recipe's served page");
    assert!(page.contains(r#"<h1 id="shared-run">"#), "{page}");
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    Ok(())
}

/// A page edit is refused only if it adds a problem, a stale one as stale, and an applied one
/// is a change while a refused one is none
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn page_edits_are_checked<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a node briefed from a page's section
    put_page(&sx, "design.md", PAGE, None).await?;
    let linked = linking(work("A", 0), &["design.md#rows"]);
    sx.service
        .put(&sx.plan, new(vec![linked]), &reef_api::NOBODY)
        .await?;
    let mut changes = sx.service.changes();
    // taking the page out leaves the link nowhere to lead
    let remove = PageEdit::Remove {
        path: "design.md".to_string(),
        read: 1,
    };
    let answer = sx
        .service
        .edit_page(&sx.plan, remove.clone(), &reef_api::NOBODY)
        .await?;
    let PageEdited::Refused(problems) = answer else {
        panic!("a linked page was taken out: {answer:?}");
    };
    assert_eq!(
        problems[0],
        problem("A", "doc `design.md#rows` not found (looked for design.md)")
    );
    // dropping its heading does too, and so does dropping the section the node's why is from
    let headless = PageEdit::Put {
        page: PageWrite::new("design.md", "# The page\n\nNo rows.\n"),
        read: Some(1),
    };
    let answer = sx
        .service
        .edit_page(&sx.plan, headless, &reef_api::NOBODY)
        .await?;
    let PageEdited::Refused(problems) = answer else {
        panic!("a linked heading was dropped: {answer:?}");
    };
    assert_eq!(
        problems[0],
        problem(
            "A",
            "doc `design.md#rows`: design.md has no heading with the id `rows`"
        )
    );
    let whyless = PageEdit::Put {
        page: PageWrite::new(
            "design.md",
            "# The page\n\n## Rows\n\n### What it does\n\nKept.\n",
        ),
        read: Some(1),
    };
    let answer = sx
        .service
        .edit_page(&sx.plan, whyless, &reef_api::NOBODY)
        .await?;
    let PageEdited::Refused(problems) = answer else {
        panic!("a page the node's why is from lost it: {answer:?}");
    };
    assert!(
        problems[0]
            .message
            .contains("does not say why it is needed"),
        "{problems:?}"
    );
    // a stale edit is refused as stale, before it is judged
    let stale = PageEdit::Put {
        page: PageWrite::new("design.md", PAGE),
        read: Some(9),
    };
    let answer = sx
        .service
        .edit_page(&sx.plan, stale, &reef_api::NOBODY)
        .await?;
    assert_eq!(
        answer,
        PageEdited::Stale {
            path: "design.md".to_string(),
            refusal: Refusal::Moved
        }
    );
    // none of them wrote anything, or told the stream
    let page = sx
        .service
        .page(&sx.plan, "design.md")
        .await?
        .expect("the page stands");
    assert_eq!((page.text.as_str(), page.version), (PAGE, 1));
    assert!(changes.try_recv().is_err());
    // an edit that keeps what the node needs gets through, and is a change
    let more = format!("{PAGE}\nMore.\n");
    assert_eq!(put_page(&sx, "design.md", &more, Some(1)).await?, 2);
    let expected = Change::PagesPut {
        plan: sx.plan.clone(),
        pages: vec![PutPage {
            path: "design.md".to_string(),
            version: 2,
        }],
        removed: Vec::new(),
    };
    assert_eq!(changes.try_recv()?, expected);
    // and once nothing links it, it comes out, which is a change too
    let gone = Puts::removing(vec![NodeRemove::new("A", 1)]);
    sx.service.batch(&sx.plan, gone, &reef_api::NOBODY).await?;
    let _ = changes.try_recv()?;
    let remove = PageEdit::Remove {
        path: "design.md".to_string(),
        read: 2,
    };
    let answer = sx
        .service
        .edit_page(&sx.plan, remove, &reef_api::NOBODY)
        .await?;
    assert_eq!(answer, PageEdited::Applied { version: None });
    let expected = Change::PagesPut {
        plan: sx.plan.clone(),
        pages: Vec::new(),
        removed: vec!["design.md".to_string()],
    };
    assert_eq!(changes.try_recv()?, expected);
    Ok(())
}

/// Each plan of a project reads its own pages, in check and in next across the project
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn each_plan_reads_its_own_pages<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // two plans, each with a page at the same path under a heading of its own
    let other = PlanName::new("reef", "other")?;
    sx.service.add_plan(&other, &reef_api::NOBODY).await?;
    put_page(&sx, "design.md", PAGE, None).await?;
    let columns = PAGE.replace("## Rows", "## Columns");
    let edit = PageEdit::Put {
        page: PageWrite::new("design.md", columns),
        read: None,
    };
    sx.service
        .edit_page(&other, edit, &reef_api::NOBODY)
        .await?;
    // each plan's node links its own page's heading
    sx.service
        .put(
            &sx.plan,
            new(vec![linking(work("A", 0), &["design.md#rows"])]),
            &reef_api::NOBODY,
        )
        .await?;
    let answer = sx
        .service
        .put(
            &other,
            new(vec![linking(work("B", 0), &["design.md#columns"])]),
            &reef_api::NOBODY,
        )
        .await?;
    assert_eq!(answer, Checked::Applied { versions: vec![1] });
    // and not the other plan's
    let answer = sx
        .service
        .put(
            &other,
            new(vec![linking(work("C", 1), &["design.md#rows"])]),
            &reef_api::NOBODY,
        )
        .await?;
    assert!(matches!(answer, Checked::Refused(_)), "{answer:?}");
    // so each checks clean, and next across the project finds no problem in either
    assert_eq!(sx.service.check(&other).await?, Vec::<Diagnostic>::new());
    let next = sx.service.project_next("reef").await?;
    assert_eq!(next.problems, 0, "{next:?}");
    assert_eq!(next.ready.len(), 2, "{next:?}");
    Ok(())
}

/// The first user is added only from the service's own host, and is an admin; after that, only
/// an admin adds one
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn the_first_user_needs_this_host<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    use reef_api::{NewUser, UserAdded};
    use reef_service::{NotAllowed, NotSignedIn};
    let new = |name: &str| NewUser {
        name: name.to_string(),
        password: "correct horse battery".to_string(),
        admin: false,
    };
    // from another host, nobody adds the first user
    let remote = Asker {
        user: None,
        local: false,
        ..Default::default()
    };
    let refused = sx
        .service
        .add_user(new("ada"), remote)
        .await
        .expect_err("added from afar");
    assert!(
        refused.downcast_ref::<NotAllowed>().is_some(),
        "{refused:#}"
    );
    assert!(sx.service.store().users().await?.is_empty());
    // from this host, the first is an admin
    let local = Asker {
        user: None,
        local: true,
        ..Default::default()
    };
    let UserAdded::Added(ada) = sx.service.add_user(new("ada"), local).await? else {
        anyhow::bail!("ada wasn't added from this host");
    };
    assert!(ada.admin);
    // and then this host alone adds nobody, but its admin does
    let refused = sx
        .service
        .add_user(new("eve"), local)
        .await
        .expect_err("added by nobody");
    assert!(
        refused.downcast_ref::<NotSignedIn>().is_some(),
        "{refused:#}"
    );
    let by_ada = Asker {
        user: Some(&ada),
        local: false,
        ..Default::default()
    };
    let added = sx.service.add_user(new("bob"), by_ada).await?;
    assert!(
        matches!(&added, UserAdded::Added(bob) if !bob.admin),
        "{added:?}"
    );
    Ok(())
}

/// A service given an interval fetches every remote project on it, so a pushed doc is read
/// without anyone asking for a fetch
///
/// # Arguments
///
/// * `sx` - The service, its project and plan
pub async fn remotes_are_fetched_on_their_interval<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a service that fetches every remote project often
    let service = sx.service.fetching_every(Some(Duration::from_millis(100)));
    // its admin, as only an admin registers a path on its host
    let admin = an_admin(&service).await?;
    let asker = Asker {
        user: Some(&admin),
        ..Asker::default()
    };
    // and a remote project of a published repo, with a plan
    let before = "# Design\n\nThe old words.\n";
    let (bare, checkout) = git::published(&sx.dir.join("up"), &[("docs/design.md", before)])?;
    let url = format!("file://{}", bare.display());
    let added = service
        .add_remote_project("up", &url, None, None, asker)
        .await?;
    assert!(matches!(added, AddedProject::Added(_)), "{added:?}");
    let plan = PlanName::new("up", "main")?;
    assert!(service.add_plan(&plan, &reef_api::NOBODY).await?);
    // a change pushed, and no fetch asked for
    git::write(&checkout, "docs/design.md", "# Design\n\nThe new words.\n")?;
    git::run(&checkout, &["commit", "-qam", "revised"])?;
    let tip = git::push(&checkout)?;
    let page = service.doc_page(&plan, "docs/design.html", None).await?;
    assert!(page.is_some_and(|page| page.contains("The old words")));
    // read once the service has followed its remotes for a while
    let seen = async {
        loop {
            let page = service.doc_page(&plan, "docs/design.html", None).await?;
            if page.is_some_and(|page| page.contains("The new words")) {
                return anyhow::Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        () = service.follow_remotes() => anyhow::bail!("following the remotes stopped"),
        seen = tokio::time::timeout(Duration::from_secs(30), seen) => seen??,
    }
    // and the project names the commit it fetched
    let up = service
        .projects()
        .await?
        .into_iter()
        .find(|project| project.name == "up")
        .expect("the remote project is listed");
    assert_eq!(up.remote.map(|remote| remote.commit), Some(tip));
    Ok(())
}

/// A service given hosts to clone from refuses a remote that names another, however its URL
/// is written, and still takes a path on its own host, which has none
///
/// # Arguments
///
/// * `sx` - The service, its project and plan
pub async fn remotes_come_from_the_hosts_listed<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    use reef_service::remote::BadRemote;
    // a service that clones from one host alone, named in another case
    let service = sx.service.cloning_from(vec!["Git.Example".to_string()]);
    // a remote on any other host is refused before anything is fetched, naming the key
    for url in [
        "https://elsewhere.example/up.git",
        "ssh://git@ELSEWHERE.example/up.git",
        "git@elsewhere.example:up.git",
        "git://git.example.elsewhere.example/up.git",
    ] {
        let refused = service
            .add_remote_project("up", url, None, None, Asker::default())
            .await
            .expect_err(url);
        let bad = refused
            .downcast_ref::<BadRemote>()
            .unwrap_or_else(|| panic!("{url}: {refused}"));
        assert!(bad.0.contains("`remotes.hosts`"), "{url}: {bad}");
        assert!(bad.0.contains("git.example"), "{url}: {bad}");
    }
    // a path on this host names no host, so the list leaves it be, for its admin to register
    let admin = an_admin(&service).await?;
    let asker = Asker {
        user: Some(&admin),
        ..Asker::default()
    };
    let (bare, _) = git::published(&sx.dir.join("up"), &[("README.md", "# Up\n")])?;
    let url = format!("file://{}", bare.display());
    let added = service
        .add_remote_project("up", &url, None, None, asker)
        .await?;
    assert!(matches!(added, AddedProject::Added(_)), "{added:?}");
    Ok(())
}

/// A finished run's summary outlives a restart, and its ETA history with it: the node keeps the
/// run that ended on it, the project each command's last finished run, which a later run of the
/// command is estimated from, and the node each test's last result, which a criterion naming
/// the test finds
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_finished_runs_summary_outlives_a_restart<B: Reopen>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    // a node for runs to be on
    let answer = sx
        .service
        .put(&sx.plan, new(vec![work("T1", 0)]), &reef_api::NOBODY)
        .await?;
    assert!(matches!(answer, Checked::Applied { .. }), "{answer:?}");
    let node = sx.plan.node("T1")?;
    let author = reef_api::Author::default();
    // a run on the node ends failed, its tests told as they ended
    let open = test_run_cases::opened("r-kept", Some("central"), Some("T1"));
    sx.service.open_test_run(open, &author).await?;
    let mut done = test_run_cases::halfway();
    done.elapsed_ms = 2_000;
    done.state = RunState::Failed;
    done.binaries[1] = test_run_cases::binary(
        "tests/scan.rs",
        BinaryState::Done,
        4,
        [4, 0, 0],
        (Some(900), Some(1_900)),
    );
    done.ended = vec![
        ended(0, "tests::passes", TestOutcome::Passed),
        ended(0, "tests::fails", TestOutcome::Failed),
        ended(1, "scans_a_file", TestOutcome::Passed),
    ];
    sx.service.report_test_run("r-kept", done).await?;
    // and a run of another command on no node passes
    let mut loose = test_run_cases::opened("r-loose", None, None);
    loose.command = ["cargo", "test", "-p", "other"].map(String::from).to_vec();
    loose.state = RunState::Passed;
    loose.elapsed_ms = 500;
    sx.service.open_test_run(loose.clone(), &author).await?;
    // restarted, with nothing held in memory
    let sx = sx.reopen().await?;
    // the node's run reads back as it ended, its failure named and its output left out
    let runs = sx.service.node_test_runs(&node).await?;
    let ids: Vec<&str> = runs.iter().map(|run| run.id.as_str()).collect();
    assert_eq!(ids, ["r-kept"]);
    let kept = &runs[0];
    assert_eq!((kept.state, kept.elapsed_ms), (RunState::Failed, 2_000));
    assert_eq!((kept.done(), kept.binaries.len()), (7, 2));
    let failures: Vec<(&str, bool)> = kept
        .failures
        .iter()
        .map(|failure| (failure.test.as_str(), failure.output.is_empty()))
        .collect();
    assert_eq!(failures, [("tests::fails", true)]);
    // each command's last finished run outlived it, and the project lists them
    let last = sx
        .service
        .last_test_run("reef", &test_run_cases::command())
        .await;
    assert_eq!(last.map(|run| run.id), Some("r-kept".to_string()));
    let last = sx.service.last_test_run("reef", &loose.command).await;
    assert_eq!(last.map(|run| run.id), Some("r-loose".to_string()));
    let listed = sx.service.project_test_runs("reef").await?;
    let mut ids: Vec<&str> = listed.iter().map(|run| run.id.as_str()).collect();
    ids.sort();
    assert_eq!(ids, ["r-kept", "r-loose"]);
    // so the command's next run is estimated from it, not roughly from its rate
    let next = test_run_cases::opened("r-next", Some("central"), Some("T1"));
    sx.service.open_test_run(next, &author).await?;
    let run = sx
        .service
        .report_test_run("r-next", test_run_cases::halfway())
        .await?;
    let timed = Eta {
        ends_ms: 1_900,
        rough: false,
    };
    assert_eq!(run.eta, Some(timed));
    // and the node's tests' results are still found by the criteria naming them
    let tests = [
        "crates/reef/src/lib.rs::tests::fails".to_string(),
        "crates/reef/tests/scan.rs::scans_a_file; crates/reef/src/lib.rs::tests::passes"
            .to_string(),
        "crates/reef/src/lib.rs::tests::never_ran".to_string(),
    ];
    let found = sx.service.criterion_results(&node, &tests).await?;
    let outcomes: Vec<(&str, Vec<(&str, TestOutcome)>)> = found
        .iter()
        .map(|(value, results)| {
            let results = results
                .iter()
                .map(|result| (result.test.as_str(), result.outcome))
                .collect();
            (value.as_str(), results)
        })
        .collect();
    assert_eq!(
        outcomes,
        [
            (
                tests[0].as_str(),
                vec![("tests::fails", TestOutcome::Failed)]
            ),
            (
                tests[1].as_str(),
                vec![
                    ("scans_a_file", TestOutcome::Passed),
                    ("tests::passes", TestOutcome::Passed)
                ]
            ),
        ]
    );
    let result = &found[&tests[0]][0];
    assert_eq!(
        (
            result.package.as_str(),
            result.target.as_str(),
            result.run.as_str()
        ),
        ("reef", "unittests src/lib.rs", "r-kept")
    );
    Ok(())
}

/// A test that ended, as a run's report tells it
///
/// # Arguments
///
/// * `binary` - Its binary's place among the run's
/// * `test` - Its name
/// * `outcome` - How it ended
fn ended(binary: usize, test: &str, outcome: TestOutcome) -> EndedTest {
    EndedTest {
        binary,
        test: test.to_string(),
        outcome,
    }
}

/// A token sealed under a key the service no longer has fails the fetch, saying to set it again,
/// as does one whose row was changed; set again, it fetches; and a service with no key takes
/// no token at all (C159)
///
/// # Arguments
///
/// * `sx` - The service, its project and plan
pub async fn a_token_sealed_under_another_key_says_to_set_it_again<B: Reopen>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    use reef_api::NewToken;
    use reef_service::remote::{BadRemote, FetchFailed};
    // a private repo on a forge
    let (bare, _) = git::published(&sx.dir.join("up"), &[("README.md", "# Up\n")])?;
    let forge = super::forge::Forge::serve(&bare, "glpat-up").await?;
    let token = NewToken::new("glpat-up", None);
    // a service with no key refuses a token before anything is fetched
    let unsealed = Sx {
        service: sx.service.sealing_with(None),
        ..sx
    };
    let admin = an_admin(&unsealed.service).await?;
    let asker = Asker {
        user: Some(&admin),
        ..Asker::default()
    };
    let refused = unsealed
        .service
        .add_remote_project("up", &forge.url, None, Some(&token), asker)
        .await
        .expect_err("a service with no key took a token");
    let bad = refused
        .downcast_ref::<BadRemote>()
        .unwrap_or_else(|| panic!("{refused:#}"));
    assert!(bad.0.contains("`remotes.token_key`"), "{bad}");
    assert!(forge.users().is_empty(), "the forge was asked anyway");
    // one with the case's key registers it, and fetches it
    let sx = Sx {
        service: unsealed
            .service
            .sealing_with(Some(super::token_key(&unsealed.dir))),
        ..unsealed
    };
    let added = sx
        .service
        .add_remote_project("up", &forge.url, None, Some(&token), asker)
        .await?;
    assert!(matches!(added, AddedProject::Added(_)), "{added:?}");
    sx.service.fetch("up").await?;
    let old = super::token_key(&sx.dir).id().to_string();
    // restarted with the key lost, a new one is made, and the fetch says to set the token again
    std::fs::remove_file(sx.dir.join("token.key"))?;
    let sx = sx.reopen().await?;
    let new = super::token_key(&sx.dir).id().to_string();
    assert_ne!(new, old);
    let failed = sx
        .service
        .fetch("up")
        .await
        .expect_err("a token sealed under a lost key was opened");
    let said = failed
        .downcast_ref::<FetchFailed>()
        .unwrap_or_else(|| panic!("{failed:#}"))
        .to_string();
    assert!(
        said.contains(&format!(
            "sealed under key {old}, which this service doesn't have"
        )),
        "{said}"
    );
    assert!(said.contains("`reef project token`"), "{said}");
    // the admin's user, as the restarted service reads it, sets it again, and it fetches
    let admin = sx
        .service
        .store()
        .users()
        .await?
        .into_iter()
        .map(|stored| stored.user)
        .find(|user| user.name == admin.name)
        .expect("the admin outlives the restart");
    let asker = Asker {
        user: Some(&admin),
        ..Asker::default()
    };
    sx.service.set_token("up", &token, asker).await?;
    sx.service.fetch("up").await?;
    // a row whose sealed bytes were changed under the same key doesn't open, and says so
    let read = sx
        .service
        .store()
        .remotes()
        .await?
        .remove("up")
        .expect("its remote is kept");
    let mut sealed = read.kept.token.clone().expect("its token is kept");
    assert_eq!(sealed.key, new);
    let (kept, last) = sealed.sealed.split_at(sealed.sealed.len() - 2);
    let flipped = if last == "00" { "01" } else { "00" };
    sealed.sealed = format!("{kept}{flipped}");
    sx.service.store().set_token(&read, Some(sealed)).await?;
    let failed = sx
        .service
        .fetch("up")
        .await
        .expect_err("a changed token was opened");
    let said = format!("{failed:#}");
    assert!(
        said.contains(&format!("doesn't open under key {new}")),
        "{said}"
    );
    assert!(said.contains("`reef project token`"), "{said}");
    Ok(())
}

/// A project's page with a why and a what of its own under its `Rows` heading (C169)
const PROJECT_PAGE: &str = "# The project's page\n\n## Rows\n\n### Context\n\nProject pages are shared.\n\n### What it does\n\nEvery plan reads them.\n";

/// Writes or takes out one of the project's own pages, judged from every plan of it (C169)
///
/// # Arguments
///
/// * `sx` - The service and its plan, whose project the page is the project's
/// * `edit` - The page to write or take out, with the version its writer read
async fn edit_project_page<B: Backend>(sx: &Sx<B>, edit: PageEdit) -> anyhow::Result<PageEdited> {
    sx.service
        .edit_project_page(&sx.plan.project, edit, &reef_api::NOBODY)
        .await
}

/// Puts one of the project's own pages, failing unless it is written (C169)
///
/// # Arguments
///
/// * `sx` - The service and its plan, whose project the page is the project's
/// * `path` - The page's path
/// * `text` - Its markdown
/// * `read` - The version its writer read, or `None` for a new page
async fn put_project_page<B: Backend>(
    sx: &Sx<B>,
    path: &str,
    text: &str,
    read: Option<u64>,
) -> anyhow::Result<u64> {
    let edit = PageEdit::Put {
        page: PageWrite::new(path, text),
        read,
    };
    match edit_project_page(sx, edit).await? {
        PageEdited::Applied {
            version: Some(version),
        } => Ok(version),
        other => anyhow::bail!("the project's page wasn't put: {other:?}"),
    }
}

/// The problems a refused page edit gives, as check prints them
///
/// # Arguments
///
/// * `edited` - What came of the edit
fn page_refused(edited: PageEdited) -> Vec<String> {
    match edited {
        PageEdited::Refused(problems) => problems.iter().map(ToString::to_string).collect(),
        other => panic!("the edit wasn't refused: {other:?}"),
    }
}

/// A plan reads its own pages over its project's, over its repo's files: a plan's page hides
/// the project's at its path in that plan alone, and the project's hides the repo's file in
/// every plan (C169)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn project_pages_lie_between_a_plans_pages_and_the_repo<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    let side = PlanName::new(sx.plan.project.as_str(), "side")?;
    sx.service.add_plan(&side, &reef_api::NOBODY).await?;
    // the repo's doc, the project's page at its path, and one the repo hasn't
    doc(&sx.repo, "docs/design.md", DESIGN)?;
    put_project_page(&sx, "docs/design.md", PROJECT_PAGE, None).await?;
    put_project_page(&sx, "design/k.md", PROJECT_PAGE, None).await?;
    // and the plan's own page at the second's path, which the side plan hasn't
    put_page(&sx, "design/k.md", PAGE, None).await?;
    // the project's page hides the repo's doc under every plan
    for plan in [&sx.plan, &side] {
        let page = sx
            .service
            .doc_page(plan, "docs/design.html", None)
            .await?
            .expect("the project's page is served");
        assert!(page.contains("Project pages are shared."), "{plan}: {page}");
        assert!(!page.contains("Rows are slow."), "{plan}: {page}");
        let text = sx.service.chapter(plan, "docs/design.md", None).await?;
        let text = text.expect("the project's page's chapter");
        assert!(
            html_of(&text).contains("Project pages are shared."),
            "{text:?}"
        );
    }
    // while the plan's own page hides the project's in that plan alone
    let own = sx.service.doc_page(&sx.plan, "design/k.html", None).await?;
    let own = own.expect("the plan's page is served");
    assert!(own.contains("Pages are kept."), "{own}");
    assert!(!own.contains("Project pages are shared."), "{own}");
    let theirs = sx.service.doc_page(&side, "design/k.html", None).await?;
    let theirs = theirs.expect("the project's page is served");
    assert!(theirs.contains("Project pages are shared."), "{theirs}");
    // and a node is briefed from the page its plan sees at the path
    let a = linking(work("A", 0), &["design/k.md#rows", "docs/design.md#rows"]);
    sx.service
        .put(&sx.plan, new(vec![a.clone()]), &reef_api::NOBODY)
        .await?;
    sx.service
        .put(&side, new(vec![a]), &reef_api::NOBODY)
        .await?;
    let payload = sx.service.payload(&sx.plan).await?;
    assert!(
        payload.nodes[0].why.contains("Pages are kept."),
        "{payload:?}"
    );
    let payload = sx.service.payload(&side).await?;
    let why = &payload.nodes[0].why;
    assert!(why.contains("Project pages are shared."), "{why}");
    // and neither plan's check finds a problem, nor do the project's pages count as their own
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    assert_eq!(sx.service.check(&side).await?, Vec::<Diagnostic>::new());
    let own: Vec<String> = sx
        .service
        .pages(&side)
        .await?
        .pages
        .into_iter()
        .map(|page| page.path)
        .collect();
    assert!(own.is_empty(), "{own:?}");
    let project = sx.service.project_pages(&sx.plan.project).await?;
    assert_eq!(project.len(), 2);
    Ok(())
}

/// A project's page edit is judged from every plan of the project: a node's doc link to it, or
/// to a heading of it, passes check, and taking either out is refused with each plan's
/// problems, unless the plan's own page hides it; an applied edit is a change to every plan
/// (C169)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn project_pages_are_checked_from_every_plan<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    let side = PlanName::new(sx.plan.project.as_str(), "side")?;
    sx.service.add_plan(&side, &reef_api::NOBODY).await?;
    // the project's page, which a put tells each plan of
    let mut changes = sx.service.changes();
    put_project_page(&sx, "design/k.md", PROJECT_PAGE, None).await?;
    for plan in [&sx.plan, &side] {
        let heard = tokio::time::timeout(Duration::from_secs(5), changes.recv()).await??;
        assert_eq!(
            heard,
            Change::PagesPut {
                plan: plan.clone(),
                pages: vec![PutPage {
                    path: "design/k.md".to_string(),
                    version: 1
                }],
                removed: Vec::new(),
            }
        );
    }
    // a node of the plan links a heading of it, which check passes
    let a = linking(work("A", 0), &["design/k.md#rows"]);
    let answer = sx
        .service
        .put(&sx.plan, new(vec![a]), &reef_api::NOBODY)
        .await?;
    assert_eq!(answer, Checked::Applied { versions: vec![1] });
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    // while the side plan's own page hides it, and its node links a heading of its own page
    put_page_in(
        &sx,
        &side,
        "design/k.md",
        "# Side\n\n## Cols\n\n### Context\n\nIts own.\n\n### What it does\n\nKept apart.\n",
    )
    .await?;
    let b = linking(work("B", 0), &["design/k.md#cols"]);
    let answer = sx
        .service
        .put(&side, new(vec![b]), &reef_api::NOBODY)
        .await?;
    assert_eq!(answer, Checked::Applied { versions: vec![1] });
    // so taking out the heading is refused, with the plan's problem alone, naming its node
    let headless = PageEdit::Put {
        page: PageWrite::new("design/k.md", "# The project's page\n\nNo rows.\n"),
        read: Some(1),
    };
    let refused = page_refused(edit_project_page(&sx, headless).await?);
    assert_eq!(
        refused[0],
        "reef/central/A: doc `design/k.md#rows`: design/k.md has no heading with the id `rows`"
    );
    // the rest the brief it took from that heading, all of them the plan's node's
    assert!(
        refused
            .iter()
            .all(|problem| problem.starts_with("reef/central/A: ")),
        "{refused:?}"
    );
    // and so is taking out the page, which leaves the side plan's own as it was
    let remove = PageEdit::Remove {
        path: "design/k.md".to_string(),
        read: 1,
    };
    let refused = page_refused(edit_project_page(&sx, remove.clone()).await?);
    assert!(
        refused[0].starts_with("reef/central/A: doc `design/k.md#rows`"),
        "{refused:?}"
    );
    assert!(
        refused
            .iter()
            .all(|problem| problem.starts_with("reef/central/A: ")),
        "{refused:?}"
    );
    let kept = sx
        .service
        .project_page(&sx.plan.project, "design/k.md")
        .await?;
    assert_eq!(kept.map(|page| page.version), Some(1));
    // an edit keeping the heading lands
    let kept_rows = format!("{PROJECT_PAGE}\nMore.\n");
    assert_eq!(
        put_project_page(&sx, "design/k.md", &kept_rows, Some(1)).await?,
        2
    );
    // and once the plan's node is gone, the page can go, its edit told to every plan
    let gone = Puts {
        puts: Vec::new(),
        removes: vec![NodeRemove::new("A", 1)],
    };
    let answer = sx.service.batch(&sx.plan, gone, &reef_api::NOBODY).await?;
    assert!(matches!(answer, Checked::Applied { .. }), "{answer:?}");
    let mut changes = sx.service.changes();
    let remove = PageEdit::Remove {
        path: "design/k.md".to_string(),
        read: 2,
    };
    let answer = edit_project_page(&sx, remove).await?;
    assert_eq!(answer, PageEdited::Applied { version: None });
    for plan in [&sx.plan, &side] {
        let heard = tokio::time::timeout(Duration::from_secs(5), changes.recv()).await??;
        assert_eq!(
            heard,
            Change::PagesPut {
                plan: plan.clone(),
                pages: Vec::new(),
                removed: vec!["design/k.md".to_string()],
            }
        );
    }
    assert_eq!(sx.service.check(&side).await?, Vec::<Diagnostic>::new());
    // while a project not registered keeps none
    assert!(sx.service.project_pages("nowhere").await.is_err());
    Ok(())
}

/// Puts a page into a plan other than the case's own, failing unless it is written
///
/// # Arguments
///
/// * `sx` - The service
/// * `plan` - The plan to put it in
/// * `path` - The page's path
/// * `text` - Its markdown
async fn put_page_in<B: Backend>(
    sx: &Sx<B>,
    plan: &PlanName,
    path: &str,
    text: &str,
) -> anyhow::Result<()> {
    let edit = PageEdit::Put {
        page: PageWrite::new(path, text),
        read: None,
    };
    match sx.service.edit_page(plan, edit, &reef_api::NOBODY).await? {
        PageEdited::Applied { .. } => Ok(()),
        other => anyhow::bail!("the page wasn't put: {other:?}"),
    }
}

/// A plan's book shows a project's page wherever the summary it names lists it, its chapter
/// read from the project's page, and taking the page out is refused while the summary lists it
/// (C169)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_plans_book_shows_the_project_pages_its_summary_lists<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    // the project's page, and the plan's summary listing it beside a page of the plan's own
    put_project_page(&sx, "design/k.md", PROJECT_PAGE, None).await?;
    put_page(&sx, "design/own.md", PAGE, None).await?;
    let summary = "# Summary\n\n- [Own](../design/own.md)\n- [Knowledge](../design/k.md)\n";
    put_page(&sx, "book/SUMMARY.md", summary, None).await?;
    let asker = Asker {
        local: true,
        ..Asker::default()
    };
    let named = sx
        .service
        .set_plan_docs(&sx.plan, Some("book/SUMMARY.md".to_string()), &asker)
        .await?;
    assert!(
        matches!(named, reef_api::DocsNamed::Applied { .. }),
        "{named:?}"
    );
    // the book lists it where the summary does, and its chapter reads the project's page
    let book = sx.service.read(&sx.plan, None).await?;
    assert_eq!(
        outline(&book),
        ["Own design/own.md", "Knowledge design/k.md"]
    );
    let text = sx.service.chapter(&sx.plan, "design/k.md", None).await?;
    let text = text.expect("the project's page's chapter");
    assert_eq!(text.title, "The project's page");
    assert!(
        html_of(&text).contains("Project pages are shared."),
        "{text:?}"
    );
    assert_eq!(sx.service.check(&sx.plan).await?, Vec::<Diagnostic>::new());
    // so the page can't be taken out while the summary lists it
    let remove = PageEdit::Remove {
        path: "design/k.md".to_string(),
        read: 1,
    };
    let refused = page_refused(edit_project_page(&sx, remove).await?);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].starts_with("reef/central: "), "{refused:?}");
    assert!(refused[0].contains("design/k.md"), "{refused:?}");
    // while a plan naming no docs lists its own pages alone, though it reads the project's
    let side = PlanName::new(sx.plan.project.as_str(), "side")?;
    sx.service.add_plan(&side, &reef_api::NOBODY).await?;
    let book = sx.service.read(&side, None).await?;
    assert!(
        !outline(&book)
            .iter()
            .any(|item| item.contains("design/k.md")),
        "{book:?}"
    );
    assert!(
        sx.service
            .chapter(&side, "design/k.md", None)
            .await?
            .is_some()
    );
    Ok(())
}

/// A terminal's session attaching on a Claude Code process's pane of its own
///
/// # Arguments
///
/// * `project` - The project it takes nodes from
/// * `id` - Its own id
/// * `pid` - The Claude Code process its pane is
fn terminal(project: &str, id: &str, pid: u32) -> Attach {
    Attach {
        id: Some(id.to_string()),
        pane: Pane::Claude { pid },
        project: project.to_string(),
        plan: None,
        host: "box".to_string(),
        cwd: "/src/reef".into(),
        state: SessionState::Working,
        entries: Vec::new(),
        prompts: Vec::new(),
        claude: Some(id.to_string()),
    }
}

/// A session whose runner let go is kept to read until its project has more such sessions than
/// the bound, or it is unheard from for a day, and reading one let go answers that it is gone
/// (C214)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn idle_sessions_are_let_go_past_their_bound<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    let project = &sx.plan.project;
    let author = Author::default();
    // one session still live, then two more than the bound, each let go of by its runner
    sx.service
        .attach_session(terminal(project, "live", 1), &author)
        .await?;
    let detached = IDLE_SESSIONS_KEPT + 2;
    for nth in 0..detached {
        let id = format!("done-{nth:02}");
        let pid = 100 + u32::try_from(nth)?;
        sx.service
            .attach_session(terminal(project, &id, pid), &author)
            .await?;
        sx.service.detach_session(&id, &author).await?;
    }
    assert_eq!(
        sx.service.project_sessions(project).await?.len(),
        detached + 1
    );
    // the two heard from longest ago let go, and the live one kept
    let now = now_ms();
    let mut gone = sx.service.let_go_unused(now).sessions;
    gone.sort();
    let ids = |names: &[&str]| -> Vec<(String, String)> {
        names
            .iter()
            .map(|name| (project.clone(), name.to_string()))
            .collect()
    };
    assert_eq!(gone, ids(&["done-00", "done-01"]));
    assert!(sx.service.let_go_unused(now).is_empty());
    // one let go is gone to a reader, and one kept is still read
    let read = sx.service.session_transcript("done-00", 0).await;
    let error = read.expect_err("a session let go isn't read");
    assert!(error.downcast_ref::<NoSession>().is_some(), "{error:#}");
    sx.service.session_transcript("done-02", 0).await?;
    let kept = sx.service.project_sessions(project).await?;
    assert_eq!(kept.len(), IDLE_SESSIONS_KEPT + 1);
    assert!(kept.iter().any(|session| session.id == "live"));
    // a day on, every one goes, the live one too, since its runner has gone quiet
    let kept_for = u64::try_from(IDLE_SESSION_KEPT_FOR.as_millis())?;
    let gone = sx.service.let_go_unused(now + kept_for + 120_000).sessions;
    assert_eq!(gone.len(), IDLE_SESSIONS_KEPT + 1);
    assert!(sx.service.project_sessions(project).await?.is_empty());
    Ok(())
}
