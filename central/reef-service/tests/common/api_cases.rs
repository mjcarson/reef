//! The JSON API suite's cases, each generic over the backend so it runs against shoal and the
//! twin
//!
//! Each case talks to a served service through a client that knows only `reef-api`'s types and
//! the reef-model types they are built on, as the CLI will. Its plan is `reef/central`, of a
//! project registered for a fresh git repo.

use reef_api::{ActivityCounts, ActivityPage, CountBy, Edited, UserAdded, Worked};
use reef_api::{
    AddCapture, AddedPlan, AddedProject, Anchor, ApiError, CaptureShas, Captured, Change, Checked,
    Commented, EditLoop, ErrorCode, Fetched, FileDiff, FollowedThread, HistoryPage, Listing, Loop,
    LoopEdit, LoopEdited, LoopState, MarkThread, Marked, NewPlan, NewProject, NewReply, NewThread,
    NodePut, NodeWrite, PageEdit, PageEdited, PageListing, PageWrite, Pane, Place, PlanInfo,
    PlanWrite, Project, PushSecret, PutNode, Puts, QueueEdit, QueueListing, Queued, Refusal,
    ResolveThread, Resolved, Resolves, ResolvingCommit, Revision, Rewrite, Side, StalePut,
    StartWork, Started, StoredNode, StoredPage, Target, Thread, ThreadState, TrailerOutcome,
    TrailerRead, WorkRecord, paths,
};
use reef_api::{BranchFetched, Branched, DocsNamed, MoveNodes, Moved, PlanBranch, PlanDocs};
use reef_api::{MarkReview, Review, ReviewState, Reviewed, Writer};
use reef_model::{
    Book, BookFrom, BookItem, Description, Diagnostic, EntryState, Next, NodeSpec, Payload,
    PlanName, Status, WaitsOn,
};
use reef_service::Backend;
use reqwest::StatusCode;

use super::http::{Ax, Events, TESTER};
use super::sign_in_cases::{new_user, signed_in};
use super::work_cases::{added_file, start_in};
use super::{doc, git};

// the test runs' cases, run by the same suite, which the other suites sharing `common` don't use
#[allow(unused_imports)]
pub use super::test_run_cases::*;
// the plan summaries' cases, run by the same suite, which the other suites don't use either
#[allow(unused_imports)]
pub use super::summary_cases::*;
// the removals' cases over the API, run by the same suite (C79)
#[allow(unused_imports)]
pub use super::remove_cases::{
    a_plan_a_wide_loop_holds_is_left, a_removed_plan_takes_every_row_with_it,
    a_removed_project_takes_every_row_with_it,
    a_removed_remote_project_is_listed_no_more_and_its_clone_is_gone,
};

/// A piece of work that says why it is needed and what it does, needing what it names
///
/// # Arguments
///
/// * `id` - The node's id
/// * `needs` - The ids it needs
/// * `order` - Where it falls in the order its plan was written in
fn work(id: &str, needs: &[&str], order: u64) -> NodeWrite {
    NodeWrite {
        spec: NodeSpec {
            id: id.to_string(),
            title: Some(format!("{id} Some work")),
            needs: needs.iter().map(|need| need.to_string()).collect(),
            description: Some(Description {
                why: Some(format!("Without {id}, something is missing.")),
                what: Some(format!("With {id}, it is there.")),
                details: None,
            }),
            ..NodeSpec::default()
        },
        body: format!("# {id}\n\nIts body.\n"),
        order,
    }
}

/// A batch of one put
///
/// # Arguments
///
/// * `node` - The node to put
/// * `read` - The version its writer read, or `None` for a new node
fn one(node: NodeWrite, read: Option<u64>) -> Puts {
    Puts::new(vec![NodePut::new(node, read)])
}

/// A client using only reef-api's types registers a project, lists a plan in it, puts a node,
/// and lists plans and nodes back
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn client_puts_a_node_and_lists_plans<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a project of its own, for a fresh repo, registered through the API
    let repo = git::repo(&ax.dir.join("api"))?;
    let new = NewProject::dir("api", repo.clone());
    let (status, added): (_, AddedProject) = ax.client.post(paths::PROJECTS, &new).await?;
    assert_eq!(status, StatusCode::CREATED);
    // its registration names the case's own user, whose token was sent, and its listing says
    // the same
    let AddedProject::Added(project) = added else {
        panic!("a project for a fresh repo was refused: {added:?}");
    };
    let registered = project
        .registered
        .clone()
        .expect("its registration is kept");
    assert_eq!(registered.author.describe().as_deref(), Some(TESTER));
    assert_eq!(
        project,
        Project {
            registered: Some(registered),
            name: "api".to_string(),
            repo: repo.clone(),
            remote: None,
        }
    );
    // the name again, for another repo, is a conflict
    let other = NewProject::dir("api", git::repo(&ax.dir.join("other"))?);
    let (status, taken): (_, AddedProject) = ax.client.post(paths::PROJECTS, &other).await?;
    assert_eq!(
        (status, taken),
        (StatusCode::CONFLICT, AddedProject::NameTaken)
    );
    // and so is the repo again, under another name, naming the project that has it
    let again = NewProject::dir("again", repo.clone());
    let (status, taken): (_, AddedProject) = ax.client.post(paths::PROJECTS, &again).await?;
    let expected = AddedProject::RepoTaken {
        project: "api".to_string(),
    };
    assert_eq!((status, taken), (StatusCode::CONFLICT, expected));
    // both projects are listed, by name, and the repo finds its project
    let (_, projects): (_, Vec<Project>) = ax.client.get(paths::PROJECTS).await?;
    let names: Vec<&str> = projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["api", "reef"]);
    let dir = repo.to_str().expect("the repo is a utf-8 path");
    let (status, found): (_, Project) = ax.client.get(&paths::find_project(dir, &[])).await?;
    assert_eq!((status, found), (StatusCode::OK, project));
    // a plan listed in it is created once, and left as it is after that
    let plan = PlanName::new("api", "main")?;
    let request = NewPlan {
        name: "main".to_string(),
    };
    let (status, added): (_, AddedPlan) = ax.client.post(&paths::plans("api"), &request).await?;
    assert_eq!(
        (status, added),
        (StatusCode::CREATED, AddedPlan { added: true })
    );
    let (status, added): (_, AddedPlan) = ax.client.post(&paths::plans("api"), &request).await?;
    assert_eq!(
        (status, added),
        (StatusCode::OK, AddedPlan { added: false })
    );
    // the project lists that plan, at a revision to put into
    let (_, plans): (_, Vec<PlanInfo>) = ax.client.get(&paths::plans("api")).await?;
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].name, plan);
    assert_ne!(plans[0].revision, 0);
    // a node put into it is written at version 1
    let node = work("C53", &[], 0);
    let (status, checked): (_, Checked) = ax
        .client
        .post(&paths::nodes(&plan), &one(node.clone(), None))
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(checked, Checked::Applied { versions: vec![1] });
    // and reads back as it was written, at that version
    let (_, got): (_, StoredNode) = ax.client.get(&paths::node(&plan, "C53")).await?;
    assert_eq!((got.spec, got.body, got.version), (node.spec, node.body, 1));
    // the plan's listing holds it, at the revision the plan names
    let (_, listing): (_, Listing) = ax.client.get(&paths::nodes(&plan)).await?;
    let (_, info): (_, PlanInfo) = ax.client.get(&paths::plan(&plan)).await?;
    assert_eq!(listing.revision, info.revision);
    assert_eq!(listing.nodes.len(), 1);
    // the plan builds into a payload of that node, with no problems
    let (_, payload): (_, Payload) = ax.client.get(&paths::payload(&plan)).await?;
    let ids: Vec<&str> = payload.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["C53"]);
    assert_eq!(payload.nodes[0].origin.to_string(), "api/main/C53");
    let (_, problems): (_, Vec<Diagnostic>) = ax.client.get(&paths::check(&plan)).await?;
    assert!(problems.is_empty(), "{problems:?}");
    Ok(())
}

/// A put that would add a problem is 422 with check's message, and a stale one is 409 naming
/// the node and how it moved
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn refused_and_stale_puts_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    let nodes = paths::nodes(&ax.plan);
    // a node needing one that isn't there is refused, with check's message
    let (status, refused): (_, Checked) = ax
        .client
        .post(&nodes, &one(work("C11", &["X"], 0), None))
        .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let problem = Diagnostic {
        source: "reef/central/C11".to_string(),
        line: None,
        message: "needs `X`, which is not a node".to_string(),
    };
    assert_eq!(refused, Checked::Refused(vec![problem]));
    // the same node needing nothing goes in
    let (status, _): (_, Checked) = ax
        .client
        .post(&nodes, &one(work("C11", &[], 0), None))
        .await?;
    assert_eq!(status, StatusCode::OK);
    // a second put of it as new finds it there, and one over a version never read finds it moved
    for (read, refusal) in [(None, Refusal::Exists), (Some(5), Refusal::Moved)] {
        let (status, stale): (_, Checked) = ax
            .client
            .post(&nodes, &one(work("C11", &[], 0), read))
            .await?;
        assert_eq!(status, StatusCode::CONFLICT);
        let expected = StalePut {
            id: "C11".to_string(),
            refusal,
        };
        assert_eq!(stale, Checked::Stale(vec![expected]));
    }
    // and a put over the version it was read at goes in, one version on
    let (status, checked): (_, Checked) = ax
        .client
        .post(&nodes, &one(work("C11", &[], 0), Some(1)))
        .await?;
    assert_eq!(
        (status, checked),
        (StatusCode::OK, Checked::Applied { versions: vec![2] })
    );
    Ok(())
}

/// Each error a client can cause names its kind, with the status that kind takes
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn errors_say_what_is_missing<B: Backend + 'static>(ax: Ax<B>) -> anyhow::Result<()> {
    // a project that isn't registered, a plan that isn't listed, and a node that isn't there
    let unlisted = PlanName::new("reef", "missing")?;
    let cases = [
        (paths::plans("nobody"), ErrorCode::NotRegistered),
        (
            paths::payload(&PlanName::new("nobody", "central")?),
            ErrorCode::NotRegistered,
        ),
        (paths::nodes(&unlisted), ErrorCode::NotListed),
        (paths::plan(&unlisted), ErrorCode::NotListed),
        (paths::node(&ax.plan, "nope"), ErrorCode::NotFound),
        // a project name can't start with `-`
        (
            "/api/v1/projects/-bad/plans/central/nodes".to_string(),
            ErrorCode::BadName,
        ),
        // a plan is followed within its project
        (
            "/api/v1/changes?plan=central".to_string(),
            ErrorCode::BadRequest,
        ),
    ];
    for (path, code) in cases {
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(error.code, code, "{path}: {error:?}");
        assert_eq!(status.as_u16(), code.status(), "{path}");
    }
    // a directory no project's repo holds finds no project
    let lonely = git::repo(&ax.dir.join("lonely"))?;
    let lonely = lonely.to_str().expect("the repo is a utf-8 path");
    let (status, error): (_, ApiError) = ax.client.get(&paths::find_project(lonely, &[])).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotFound)
    );
    // a body that isn't JSON, and a node that lists its members inline, are bad requests
    let nodes = paths::nodes(&ax.plan);
    let (status, error) = ax.client.post_text(&nodes, "not json").await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    let mut group = work("M3", &[], 0);
    group.spec.nodes = vec![NodeSpec {
        id: "C11".to_string(),
        ..NodeSpec::default()
    }];
    let (status, error): (_, ApiError) = ax.client.post(&nodes, &one(group, None)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    assert!(
        error.message.contains("members inline"),
        "{}",
        error.message
    );
    // a repo named relative to wherever the service started is refused
    let relative = NewProject::dir("rel", "some/repo");
    let (status, error): (_, ApiError) = ax.client.post(paths::PROJECTS, &relative).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    Ok(())
}

/// A whole plan written through the API becomes the revision the plan names, and one that
/// would break it leaves the plan as it was
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn whole_plan_written_as_a_revision<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    let plan = paths::plan(&ax.plan);
    let revision = paths::revision(&ax.plan);
    // the revision the plan was listed with
    let (_, before): (_, PlanInfo) = ax.client.get(&plan).await?;
    // two nodes, one needing the other, written as a new revision
    let write = PlanWrite::from(vec![work("C11", &[], 0), work("C53", &["C11"], 1)]);
    let (status, rewrite): (_, Rewrite) = ax.client.put(&revision, &write).await?;
    assert_eq!(status, StatusCode::OK);
    let Rewrite::Applied(rewritten) = rewrite else {
        anyhow::bail!("the write was refused: {rewrite:?}");
    };
    assert_ne!(rewritten.revision, before.revision);
    // the plan now names it, and lists both nodes in it
    let (_, after): (_, PlanInfo) = ax.client.get(&plan).await?;
    assert_eq!(after.revision, rewritten.revision);
    let (_, listing): (_, Listing) = ax.client.get(&paths::nodes(&ax.plan)).await?;
    let ids: Vec<&str> = listing.nodes.iter().map(|n| n.spec.id.as_str()).collect();
    assert_eq!(ids, ["C11", "C53"]);
    // a plan that needs a node it doesn't have is refused, and the revision stays
    let broken = PlanWrite::from(vec![work("C53", &["C11"], 0)]);
    let (status, refused): (_, Rewrite) = ax.client.put(&revision, &broken).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(matches!(refused, Rewrite::Refused(_)), "{refused:?}");
    let (_, kept): (_, PlanInfo) = ax.client.get(&plan).await?;
    assert_eq!(kept.revision, rewritten.revision);
    Ok(())
}

/// A follower of one plan's change stream is sent each write to it, and none to another plan,
/// and its stream ends when the service ends the stream
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn change_stream_tells_of_each_write<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // follow reef/central alone, subscribed once the answer's head is in
    let path = paths::changes(Some("reef"), Some("central"));
    let response = ax.client.open(&path).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let kind = response.headers().get("content-type").cloned();
    assert_eq!(
        kind.as_ref().and_then(|k| k.to_str().ok()),
        Some("text/event-stream")
    );
    let mut events = Events::new(response);
    // a sibling plan listed and put into, which the follower doesn't follow
    let other = PlanName::new("reef", "other")?;
    let request = NewPlan {
        name: "other".to_string(),
    };
    let (_, _): (_, AddedPlan) = ax.client.post(&paths::plans("reef"), &request).await?;
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&other), &one(work("A", &[], 0), None))
        .await?;
    // then a put and a whole-plan write to the plan it follows
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("C11", &[], 0), None))
        .await?;
    let write = PlanWrite::from(vec![work("C11", &[], 0), work("C53", &["C11"], 1)]);
    let (_, rewrite): (_, Rewrite) = ax.client.put(&paths::revision(&ax.plan), &write).await?;
    let Rewrite::Applied(rewritten) = rewrite else {
        anyhow::bail!("the write was refused: {rewrite:?}");
    };
    // the first event is the put, named by its kind, each node at its new version
    let first = events.next().await?.expect("the stream sent the put");
    assert_eq!(first.event, "nodes-put");
    let put: Change = serde_json::from_str(&first.data)?;
    let expected = Change::NodesPut {
        plan: ax.plan.clone(),
        nodes: vec![PutNode {
            id: "C11".to_string(),
            version: 1,
        }],
        removed: Vec::new(),
    };
    assert_eq!(put, expected);
    // then the revision the write made current
    let second = events.next().await?.expect("the stream sent the write");
    assert_eq!(second.event, "plan-written");
    let written: Change = serde_json::from_str(&second.data)?;
    let expected = Change::PlanWritten {
        plan: ax.plan.clone(),
        revision: rewritten.revision,
    };
    assert_eq!(written, expected);
    // and once the service ends the stream, the follower's ends too
    ax.service.end_changes();
    assert_eq!(events.next().await?, None);
    Ok(())
}

/// A design doc, written as a node file is, whose `rows` section links within it and out of it,
/// with a section after it
const SECTIONED: &str = "---\nid: D1\n---\n# Design\n\n## Rows\n\n### Context\n\nRows are slow: see [columns](#columns) and [the other](other.md#x).\n\n## Columns\n\nColumns are fast.\n";

/// A payload's anchored doc link leads to a page holding its section where the viewer's *Read
/// here* cuts it: the heading with the anchor's id in the page's `<main>`, and what follows it up
/// to the next heading at its level
///
/// No browser drives the viewer here, so the link is followed as `docs.rs` follows it: its
/// anchor taken off, the page fetched, the section found by the anchor's id.
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn anchored_doc_link_opens_its_section<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a node linking a section of a doc in the repo
    doc(&ax.repo, "docs/design.md", SECTIONED)?;
    let mut node = work("C14", &[], 0);
    node.spec.docs = vec!["docs/design.md#rows".to_string()];
    let (status, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(node, None))
        .await?;
    assert_eq!(status, StatusCode::OK);
    // the payload links it by an absolute path under the plan's docs, titled by its heading
    let docs = paths::docs(&ax.plan);
    let (_, payload): (_, Payload) = ax.client.get(&paths::payload(&ax.plan)).await?;
    let link = &payload.nodes[0].docs[0];
    assert_eq!(link.label, "Rows");
    assert_eq!(link.href, format!("{docs}docs/design.html#rows"));
    // the page, without the anchor, is HTML that runs no script
    let (page, anchor) = link.href.split_once('#').expect("the link names a heading");
    let response = ax.client.open(page).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    };
    assert!(
        header("content-type").is_some_and(|kind| kind.starts_with("text/html")),
        "{:?}",
        header("content-type")
    );
    assert_eq!(
        header("content-security-policy").as_deref(),
        Some("script-src 'none'")
    );
    let html = response.text().await?;
    // its `<main>` holds the doc without its frontmatter, the anchor's heading in it
    let main = html
        .split_once("<main>")
        .and_then(|(_, rest)| rest.split_once("</main>"))
        .map(|(main, _)| main)
        .expect("the page has a <main>");
    assert!(!main.contains("id: D1"), "{main}");
    let heading = format!("<h2 id=\"{anchor}\">Rows</h2>");
    let (_, after) = main
        .split_once(&heading)
        .unwrap_or_else(|| panic!("no {heading} in {main}"));
    // its section runs to the next heading at its level, its own subsections in it
    let section = after.split("<h2").next().unwrap_or(after);
    assert!(
        section.contains("<h3 id=\"context\">Context</h3>"),
        "{section}"
    );
    assert!(section.contains("Rows are slow"), "{section}");
    assert!(!section.contains("Columns are fast"), "{section}");
    // and its links lead where they did from the doc, under the plan's docs
    for href in ["docs/design.html#columns", "docs/other.html#x"] {
        assert!(
            section.contains(&format!("href=\"{docs}{href}\"")),
            "{href}: {section}"
        );
    }
    // a page no doc is written to is not found, and neither is a doc of an unlisted plan
    let unlisted = PlanName::new("reef", "missing")?;
    let cases = [
        (format!("{docs}docs/gone.html"), ErrorCode::NotFound),
        (
            format!("{}docs/design.html", paths::docs(&unlisted)),
            ErrorCode::NotListed,
        ),
    ];
    for (path, code) in cases {
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(
            (status.as_u16(), error.code),
            (code.status(), code),
            "{path}"
        );
    }
    // nor is a doc beside the repo, reached by a path that climbs out or a symlink that leads out
    doc(&ax.dir, "outside.md", SECTIONED)?;
    std::os::unix::fs::symlink(ax.dir.join("outside.md"), ax.repo.join("docs/out.md"))?;
    for path in [
        format!("{docs}..%2Foutside.html"),
        format!("{docs}docs%2F..%2F..%2Foutside.html"),
        format!("{docs}docs/out.html"),
    ] {
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::NOT_FOUND, ErrorCode::NotFound),
            "{path}"
        );
    }
    Ok(())
}

/// The plan's ready work and what the rest waits on come back as `mdbook-reef next` says them
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn next_says_what_is_ready_and_what_waits<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // two pieces of work, the second needing the first
    let batch = Puts::new(vec![
        NodePut::new(work("C1", &[], 0), None),
        NodePut::new(work("C2", &["C1"], 1), None),
    ]);
    let (_, checked): (_, Checked) = ax.client.post(&paths::nodes(&ax.plan), &batch).await?;
    assert_eq!(
        checked,
        Checked::Applied {
            versions: vec![1, 1]
        }
    );
    // the first is ready, and the second waits on it
    let (status, next): (_, Next) = ax.client.get(&paths::next(&ax.plan)).await?;
    assert_eq!(status, StatusCode::OK);
    let ready: Vec<&str> = next.ready.iter().map(|ready| ready.id.as_str()).collect();
    assert_eq!(ready, ["C1"]);
    assert_eq!(next.waiting.len(), 1);
    assert_eq!(next.waiting[0].id, "C2");
    let needs = vec![WaitsOn {
        id: "C1".to_string(),
        status: Status::Todo,
        through: None,
    }];
    assert_eq!(next.waiting[0].needs, needs);
    assert_eq!(next.problems, 0);
    // a plan that isn't listed is an error naming it
    let unlisted = PlanName::new("reef", "nope")?;
    let (status, error): (_, ApiError) = ax.client.get(&paths::next(&unlisted)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    Ok(())
}

/// The queue's routes edit an entry at a time, answering what came of it with a status that
/// says which, list each entry with its state, and the project's next follows them
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn queue_routes_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // two pieces of work, the second needing the first
    let batch = Puts::new(vec![
        NodePut::new(work("C1", &[], 0), None),
        NodePut::new(work("C2", &["C1"], 1), None),
    ]);
    let (_, _): (_, Checked) = ax.client.post(&paths::nodes(&ax.plan), &batch).await?;
    let queue = paths::queue("reef");
    // the second queued is made, 200
    let add = QueueEdit::Add {
        node: ax.plan.node("C2")?,
        at: Place::Bottom,
    };
    let (status, queued): (_, Queued) = ax.client.post(&queue, &add).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(matches!(queued, Queued::Applied { queue } if queue.len() == 1));
    // a move of a node not queued is a conflict, 409, and an add of one not in its plan, 422
    let stray = QueueEdit::Move {
        node: ax.plan.node("C9")?,
        at: Place::Top,
    };
    let (status, queued): (_, Queued) = ax.client.post(&queue, &stray).await?;
    assert_eq!(
        (status, queued),
        (
            StatusCode::CONFLICT,
            Queued::NotQueued {
                node: ax.plan.node("C9")?
            }
        )
    );
    let missing = QueueEdit::Add {
        node: ax.plan.node("C9")?,
        at: Place::Top,
    };
    let (status, queued): (_, Queued) = ax.client.post(&queue, &missing).await?;
    assert_eq!(
        (status, queued),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Queued::NotInPlan {
                node: ax.plan.node("C9")?
            }
        )
    );
    // the listing names the entry's rank and that it waits on the first
    let (status, listing): (_, QueueListing) = ax.client.get(&queue).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].rank, "a0");
    let needs = vec![WaitsOn {
        id: "C1".to_string(),
        status: Status::Todo,
        through: None,
    }];
    assert_eq!(listing.entries[0].entry.state, EntryState::Waiting(needs));
    // the project's next takes the first, and says it skipped the second
    let (status, next): (_, Next) = ax.client.get(&paths::project_next("reef")).await?;
    assert_eq!(status, StatusCode::OK);
    let ready: Vec<&str> = next.ready.iter().map(|ready| ready.id.as_str()).collect();
    assert_eq!(ready, ["C1"]);
    assert_eq!(next.skipped.len(), 1);
    assert_eq!(next.skipped[0].node, ax.plan.node("C2")?);
    // and a project that isn't registered has no queue
    let (status, error): (_, ApiError) = ax.client.get(&paths::queue("nobody")).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotRegistered)
    );
    Ok(())
}

/// The page routes list, get and edit a plan's pages, each edit's outcome said by its status,
/// and a page they keep is served as a doc where the payload links it
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn page_routes_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    let pages = paths::pages(&ax.plan);
    // a page is a doc without a node's frontmatter
    let text = SECTIONED.trim_start_matches("---\nid: D1\n---\n");
    // a plan's pages start empty
    let (status, listing): (_, PageListing) = ax.client.get(&pages).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(listing.pages.is_empty(), "{listing:?}");
    // a new page is put, at version 1, and read back by its path
    let put = |text: &str, read: Option<u64>| PageEdit::Put {
        page: PageWrite::new("design/rows.md", text),
        read,
    };
    let (status, edited): (_, PageEdited) = ax.client.post(&pages, &put(text, None)).await?;
    assert_eq!(
        (status, edited),
        (StatusCode::OK, PageEdited::Applied { version: Some(1) })
    );
    let (status, page): (_, StoredPage) = ax
        .client
        .get(&paths::page(&ax.plan, "design/rows.md"))
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((page.text.as_str(), page.version), (text, 1));
    // a node links its heading, and the payload's link opens the page's section
    let mut node = work("D1", &[], 0);
    node.spec.docs = vec!["design/rows.md#rows".to_string()];
    let (status, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(node, None))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let (_, payload): (_, Payload) = ax.client.get(&paths::payload(&ax.plan)).await?;
    let href = &payload.nodes[0].docs[0].href;
    let docs = paths::docs(&ax.plan);
    assert_eq!(href, &format!("{docs}design/rows.html#rows"));
    let response = ax
        .client
        .open(href.split('#').next().unwrap_or(href))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let html = response.text().await?;
    assert!(html.contains("<h2 id=\"rows\">Rows</h2>"), "{html}");
    // a stale edit is a conflict, and one that breaks the node's link unprocessable
    let (status, edited): (_, PageEdited) = ax.client.post(&pages, &put("# Rows\n", None)).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        matches!(
            edited,
            PageEdited::Stale {
                refusal: Refusal::Exists,
                ..
            }
        ),
        "{edited:?}"
    );
    let remove = PageEdit::Remove {
        path: "design/rows.md".to_string(),
        read: 1,
    };
    let (status, edited): (_, PageEdited) = ax.client.post(&pages, &remove).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(matches!(edited, PageEdited::Refused(_)), "{edited:?}");
    // a page it doesn't keep is not found, a path no page can have is a bad request, and the
    // pages of a plan no one listed are not listed
    let unlisted = PlanName::new("reef", "missing")?;
    let cases = [
        (paths::page(&ax.plan, "gone.md"), ErrorCode::NotFound),
        (paths::pages(&unlisted), ErrorCode::NotListed),
    ];
    for (path, code) in cases {
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(
            (status.as_u16(), error.code),
            (code.status(), code),
            "{path}"
        );
    }
    let bad = PageEdit::Put {
        page: PageWrite::new("../out.md", "# Out\n"),
        read: None,
    };
    let (status, error): (_, ApiError) = ax.client.post(&pages, &bad).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    // and the listing holds the one page, at its version
    let (_, listing): (_, PageListing) = ax.client.get(&pages).await?;
    let listed: Vec<(&str, u64)> = listing
        .pages
        .iter()
        .map(|page| (page.path.as_str(), page.version))
        .collect();
    assert_eq!(listed, [("design/rows.md", 1)]);
    Ok(())
}

/// The project's page routes list, get and edit a project's own pages and read a page's
/// history, each edit's outcome said by its status, and a plan serves the project's page as its
/// own doc where it keeps none at the path (C169)
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn project_page_routes_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    use reef_api::PagesOf;
    let project = PagesOf::Project(&ax.plan.project);
    let pages = paths::pages_of(project);
    // a page is a doc without a node's frontmatter
    let text = SECTIONED.trim_start_matches("---\nid: D1\n---\n");
    // a project's pages start empty
    let (status, listing): (_, PageListing) = ax.client.get(&pages).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(listing.pages.is_empty(), "{listing:?}");
    // a new page is put, at version 1, read back by its path, and kept apart from the plan's
    let put = |text: &str, read: Option<u64>| PageEdit::Put {
        page: PageWrite::new("design/rows.md", text),
        read,
    };
    let (status, edited): (_, PageEdited) = ax.client.post(&pages, &put(text, None)).await?;
    assert_eq!(
        (status, edited),
        (StatusCode::OK, PageEdited::Applied { version: Some(1) })
    );
    let (status, page): (_, StoredPage) = ax
        .client
        .get(&paths::page_of(project, "design/rows.md"))
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((page.text.as_str(), page.version), (text, 1));
    let (_, own): (_, PageListing) = ax.client.get(&paths::pages(&ax.plan)).await?;
    assert!(own.pages.is_empty(), "{own:?}");
    // a node of the plan links its heading, and the plan serves the page as its doc
    let mut node = work("D1", &[], 0);
    node.spec.docs = vec!["design/rows.md#rows".to_string()];
    let (status, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(node, None))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let docs = paths::docs(&ax.plan);
    let response = ax.client.open(&format!("{docs}design/rows.html")).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let html = response.text().await?;
    assert!(html.contains("<h2 id=\"rows\">Rows</h2>"), "{html}");
    // a stale edit is a conflict, and one that breaks the plan's node's link unprocessable
    let (status, edited): (_, PageEdited) = ax.client.post(&pages, &put("# Rows\n", None)).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        matches!(
            edited,
            PageEdited::Stale {
                refusal: Refusal::Exists,
                ..
            }
        ),
        "{edited:?}"
    );
    let remove = PageEdit::Remove {
        path: "design/rows.md".to_string(),
        read: 1,
    };
    let (status, edited): (_, PageEdited) = ax.client.post(&pages, &remove).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(matches!(edited, PageEdited::Refused(_)), "{edited:?}");
    // its history holds the put
    let history = paths::history_page(&paths::page_history_of(project, "design/rows.md"), None);
    let (status, told): (_, HistoryPage) = ax.client.get(&history).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(told.edits.len(), 1);
    // a page it doesn't keep is not found, and a project no one registered keeps none
    let nowhere = PagesOf::Project("nowhere");
    let cases = [
        (paths::page_of(project, "gone.md"), ErrorCode::NotFound),
        (paths::pages_of(nowhere), ErrorCode::NotRegistered),
    ];
    for (path, code) in cases {
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(
            (status.as_u16(), error.code),
            (code.status(), code),
            "{path}"
        );
    }
    // and a path no page can have is a bad request
    let bad = PageEdit::Put {
        page: PageWrite::new("../out.md", "# Out\n"),
        read: None,
    };
    let (status, error): (_, ApiError) = ax.client.post(&pages, &bad).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    Ok(())
}

/// The note routes list, get and edit a plan's notes and read a note's history, each edit's
/// outcome said by its status (C167)
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn note_routes_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    use reef_api::{NoteEdit, NoteEdited, NoteListing, StoredNote};
    use reef_model::NoteSpec;
    let notes = paths::notes(&ax.plan);
    // a plan's notes start empty
    let (status, listing): (_, NoteListing) = ax.client.get(&notes).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(listing.notes.is_empty(), "{listing:?}");
    // a new note is put, at version 1, and read back by its name
    let note = |links: &[&str]| NoteSpec {
        name: "a-trap".to_string(),
        note_type: "gotcha".to_string(),
        description: "A trap".to_string(),
        links: links.iter().map(|link| link.to_string()).collect(),
        body: "It bites.\n".to_string(),
        ..NoteSpec::default()
    };
    let put = |note, read| NoteEdit::Put { note, read };
    let (status, edited): (_, NoteEdited) = ax.client.post(&notes, &put(note(&[]), None)).await?;
    assert_eq!(
        (status, edited),
        (StatusCode::OK, NoteEdited::Applied { version: Some(1) })
    );
    let (status, stored): (_, StoredNote) = ax.client.get(&paths::note(&ax.plan, "a-trap")).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((stored.note, stored.version), (note(&[]), 1));
    // a stale edit is a conflict, and one linking a node the plan lacks unprocessable
    let (status, edited): (_, NoteEdited) = ax.client.post(&notes, &put(note(&[]), None)).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        matches!(
            edited,
            NoteEdited::Stale {
                refusal: Refusal::Exists,
                ..
            }
        ),
        "{edited:?}"
    );
    let (status, edited): (_, NoteEdited) = ax
        .client
        .post(&notes, &put(note(&["node:Z9"]), Some(1)))
        .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let NoteEdited::Refused(problems) = edited else {
        panic!("a link to a missing node was kept: {edited:?}");
    };
    assert_eq!(
        problems[0].to_string(),
        "note `a-trap`: the link `node:Z9` names `Z9`, which is not a node"
    );
    // a name that isn't kebab-case is a bad name
    let mut shouted = note(&[]);
    shouted.name = "A_Trap".to_string();
    let (status, error): (_, ApiError) = ax.client.post(&notes, &put(shouted, None)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadName)
    );
    // a note it doesn't keep is not found, and the notes of a plan no one listed not listed
    let unlisted = PlanName::new("reef", "missing")?;
    let cases = [
        (paths::note(&ax.plan, "gone"), ErrorCode::NotFound),
        (paths::notes(&unlisted), ErrorCode::NotListed),
    ];
    for (path, code) in cases {
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(
            (status.as_u16(), error.code),
            (code.status(), code),
            "{path}"
        );
    }
    // its removal over the version read is kept, and its history tells both, newest first
    let remove = NoteEdit::Remove {
        name: "a-trap".to_string(),
        read: 1,
    };
    let (status, edited): (_, NoteEdited) = ax.client.post(&notes, &remove).await?;
    assert_eq!(
        (status, edited),
        (StatusCode::OK, NoteEdited::Applied { version: None })
    );
    let (status, history): (_, HistoryPage) = ax
        .client
        .get(&paths::note_history(&ax.plan, "a-trap"))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let told: Vec<String> = history
        .edits
        .iter()
        .map(|logged| logged.describe())
        .collect();
    assert_eq!(told, ["removed", "added"]);
    // the project's notes answer the same way (C168): a put, a read, a stale put, and one whose
    // link to a note names none of the project's
    use reef_api::{NoteScope, NotesOf};
    let project = NotesOf::Project(&ax.plan.project);
    let wide = paths::notes_of(project);
    let (status, edited): (_, NoteEdited) = ax.client.post(&wide, &put(note(&[]), None)).await?;
    assert_eq!(
        (status, edited),
        (StatusCode::OK, NoteEdited::Applied { version: Some(1) })
    );
    let (status, stored): (_, StoredNote) =
        ax.client.get(&paths::note_of(project, "a-trap")).await?;
    assert_eq!(
        (status, stored.version, stored.scope),
        (StatusCode::OK, 1, NoteScope::Project)
    );
    let (status, _): (_, NoteEdited) = ax.client.post(&wide, &put(note(&[]), None)).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, edited): (_, NoteEdited) = ax
        .client
        .post(&wide, &put(note(&["node:Z9", "note:gone"]), Some(1)))
        .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{edited:?}");
    // and the plan reads it as its project's
    let (_, listing): (_, NoteListing) = ax.client.get(&notes).await?;
    let read: Vec<(&str, NoteScope)> = listing
        .notes
        .iter()
        .map(|stored| (stored.note.name.as_str(), stored.scope))
        .collect();
    assert_eq!(read, [("a-trap", NoteScope::Project)]);
    let (status, history): (_, HistoryPage) = ax
        .client
        .get(&paths::note_history_of(project, "a-trap"))
        .await?;
    assert_eq!((status, history.edits.len()), (StatusCode::OK, 1));
    // a note it doesn't keep is not found, and a project no one registered not registered
    let cases = [
        (paths::note_of(project, "gone"), ErrorCode::NotFound),
        (
            paths::notes_of(NotesOf::Project("missing")),
            ErrorCode::NotRegistered,
        ),
    ];
    for (path, code) in cases {
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(
            (status.as_u16(), error.code),
            (code.status(), code),
            "{path}"
        );
    }
    Ok(())
}

/// The smallest PNG a browser draws: one transparent pixel
pub const PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

/// A cast of a terminal saying hello, as `asciinema rec` writes one
pub const HELLO_CAST: &[u8] =
    b"{\"version\": 2, \"width\": 40, \"height\": 6}\n[0.2, \"o\", \"hello from a cast\\r\\n\"]\n";

/// Puts bytes as one of a node's attachments, and reads the answer's status and body
///
/// # Arguments
///
/// * `ax` - The served service and its plan
/// * `id` - The node's id
/// * `name` - The attachment's name
/// * `bytes` - Its bytes
async fn put_attachment<B: Backend + 'static>(
    ax: &Ax<B>,
    id: &str,
    name: &str,
    bytes: &[u8],
) -> anyhow::Result<(StatusCode, serde_json::Value)> {
    let path = paths::attachment(&ax.plan, id, name);
    let request = ax
        .client
        .request(reqwest::Method::PUT, &path)
        .body(bytes.to_vec());
    let response = ax.client.raw(request).await?;
    let status = response.status();
    Ok((status, response.json().await?))
}

/// A batch of note edits sent by `PATCH` to a plan's notes, or a project's, is judged as one:
/// notes linking each other land together, a stale batch is a conflict, one adding a problem
/// unprocessable, and one naming a note twice a bad request (C176)
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn note_batches_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    use reef_api::{NoteEdit, NoteEdits, NoteListing, NotesEdited, NotesOf};
    use reef_model::NoteSpec;
    use reqwest::Method;
    // a note linking others, put as new
    let note = |name: &str, links: &[&str]| NoteSpec {
        name: name.to_string(),
        note_type: "recipe".to_string(),
        description: format!("How {name} runs"),
        links: links.iter().map(|link| format!("note:{link}")).collect(),
        ..NoteSpec::default()
    };
    let batch = |notes: Vec<NoteSpec>| NoteEdits {
        edits: notes
            .into_iter()
            .map(|note| NoteEdit::Put { note, read: None })
            .collect(),
    };
    for of in [NotesOf::Plan(&ax.plan), NotesOf::Project(&ax.plan.project)] {
        let notes = paths::notes_of(of);
        // two notes linking each other land together, each at version 1
        let both = batch(vec![note("a-run", &["b-run"]), note("b-run", &["a-run"])]);
        let (status, edited): (_, NotesEdited) =
            ax.client.send(Method::PATCH, &notes, Some(&both)).await?;
        let versions = [
            ("a-run".to_string(), Some(1)),
            ("b-run".to_string(), Some(1)),
        ];
        assert_eq!(
            (status, edited),
            (
                StatusCode::OK,
                NotesEdited::Applied {
                    versions: versions.into()
                }
            ),
            "{of}"
        );
        // the same batch again is stale, the first note naming why
        let (status, edited): (_, NotesEdited) =
            ax.client.send(Method::PATCH, &notes, Some(&both)).await?;
        assert_eq!(status, StatusCode::CONFLICT, "{of}");
        assert_eq!(
            edited,
            NotesEdited::Stale {
                name: "a-run".to_string(),
                refusal: Refusal::Exists
            }
        );
        // one linking a note there is none of is unprocessable, and writes none of the batch
        let dangling = batch(vec![note("c-run", &[]), note("d-run", &["gone"])]);
        let (status, edited): (_, NotesEdited) = ax
            .client
            .send(Method::PATCH, &notes, Some(&dangling))
            .await?;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{of}");
        let NotesEdited::Refused(problems) = edited else {
            panic!("a link to a missing note was kept: {edited:?}");
        };
        assert!(problems[0].to_string().contains("`gone`"), "{problems:?}");
        // and one naming a note twice is a bad request
        let twice = batch(vec![note("e-run", &[]), note("e-run", &[])]);
        let (status, error): (_, ApiError) =
            ax.client.send(Method::PATCH, &notes, Some(&twice)).await?;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{of}: {error:?}");
        assert!(error.message.contains("twice"), "{error:?}");
    }
    // so the plan reads its own pair, hiding the project's of the same names, and nothing else
    let (_, listing): (_, NoteListing) = ax.client.get(&paths::notes(&ax.plan)).await?;
    let names: Vec<&str> = listing.notes.iter().map(|n| n.note.name.as_str()).collect();
    assert_eq!(names, ["a-run", "b-run"]);
    Ok(())
}

/// An attachment put through the API reads back byte for byte, as its kind, beside its node's
/// listing and its plan's, and one past the cap, of another kind than its name says, of a name
/// no attachment can have or on a node the plan lacks is refused; a node's text can name only
/// one it has, and one it names can't be removed (C133)
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn attachment_routes_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a node to attach to
    let (status, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("C1", &[], 0), None))
        .await?;
    assert_eq!(status, StatusCode::OK);
    // a screenshot and a cast are each put, as new
    let (status, attached) = put_attachment(&ax, "C1", "shot.png", PIXEL_PNG).await?;
    assert_eq!(status, StatusCode::CREATED, "{attached}");
    assert_eq!(attached["replaced"], false);
    assert_eq!(attached["attachment"]["size"], PIXEL_PNG.len());
    let (status, _) = put_attachment(&ax, "C1", "run.cast", HELLO_CAST).await?;
    assert_eq!(status, StatusCode::CREATED);
    // each reads back byte for byte, as its kind, named by its hash, never sniffed
    let shot = paths::attachment(&ax.plan, "C1", "shot.png");
    let response = ax
        .client
        .raw(ax.client.request(reqwest::Method::GET, &shot))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let header = |response: &reqwest::Response, name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    assert_eq!(header(&response, "content-type"), "image/png");
    assert_eq!(header(&response, "x-content-type-options"), "nosniff");
    let etag = header(&response, "etag");
    assert_eq!(
        etag,
        format!(
            "\"{}\"",
            attached["attachment"]["sha256"]
                .as_str()
                .unwrap_or_default()
        )
    );
    assert_eq!(response.bytes().await?.as_ref(), PIXEL_PNG);
    let cast = paths::attachment(&ax.plan, "C1", "run.cast");
    let response = ax
        .client
        .raw(ax.client.request(reqwest::Method::GET, &cast))
        .await?;
    assert_eq!(header(&response, "content-type"), "application/x-asciicast");
    assert_eq!(response.bytes().await?.as_ref(), HELLO_CAST);
    // a browser that has the screenshot already is told so
    let asked = ax
        .client
        .request(reqwest::Method::GET, &shot)
        .header("if-none-match", &etag);
    let response = ax.client.raw(asked).await?;
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    // one exactly at the cap is kept whole, and replaces the one of its name
    let mut big = PIXEL_PNG.to_vec();
    big.resize(reef_api::ATTACHMENT_MAX, 7);
    let (status, attached) = put_attachment(&ax, "C1", "shot.png", &big).await?;
    assert_eq!(
        (status, &attached["replaced"]),
        (StatusCode::OK, &serde_json::json!(true))
    );
    let response = ax
        .client
        .raw(ax.client.request(reqwest::Method::GET, &shot))
        .await?;
    assert!(
        response.bytes().await?.as_ref() == big.as_slice(),
        "the cap's bytes read back"
    );
    // and one past it is refused, as are bytes of another kind, a bad name and a missing node
    big.push(0);
    let refusals = [
        ("C1", "shot.png", big.as_slice(), ErrorCode::TooLarge),
        ("C1", "shot.cast", PIXEL_PNG, ErrorCode::Unsupported),
        ("C1", "a shot.png", PIXEL_PNG, ErrorCode::BadName),
        ("C9", "shot.png", PIXEL_PNG, ErrorCode::NotFound),
    ];
    for (id, name, bytes, code) in refusals {
        let (status, error) = put_attachment(&ax, id, name, bytes).await?;
        assert_eq!(status.as_u16(), code.status(), "{name}: {error}");
        let error: ApiError = serde_json::from_value(error)?;
        assert_eq!(error.code, code, "{name}: {}", error.message);
    }
    // the node's listing and its plan's name both, by name
    let (_, listing): (_, reef_api::AttachmentListing) = ax
        .client
        .get(&paths::node_attachments(&ax.plan, "C1"))
        .await?;
    let names: Vec<&str> = listing
        .attachments
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(names, ["run.cast", "shot.png"]);
    let (_, listing): (_, reef_api::AttachmentListing) =
        ax.client.get(&paths::plan_attachments(&ax.plan)).await?;
    assert_eq!(listing.attachments.len(), 2);
    // the node's text names one it has, but not one it lacks
    let mut named = work("C1", &[], 0);
    named.body = "# C1\n\nNow: ![the canvas](attach:shot.png)\n".to_string();
    let (status, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(named.clone(), Some(1)))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let mut missing = named.clone();
    missing.body.push_str("\nThen: ![gone](attach:gone.png)\n");
    let (status, refused): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(missing, Some(2)))
        .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused:?}");
    // so the one it names can't be removed, while the other can, once
    let removing = |name: &str| {
        ax.client.request(
            reqwest::Method::DELETE,
            &paths::attachment(&ax.plan, "C1", name),
        )
    };
    let response = ax.client.raw(removing("shot.png")).await?;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let response = ax.client.raw(removing("run.cast")).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let response = ax
        .client
        .raw(ax.client.request(reqwest::Method::GET, &cast))
        .await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let response = ax.client.raw(removing("run.cast")).await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    Ok(())
}

/// A whole-plan write carrying more than axum's default body of 2 MiB, as a book's pages do, is
/// taken
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn whole_plan_write_over_two_mebibytes_is_taken<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // three pages of a mebibyte each, beside a node
    let big = format!("# Big\n\n{}\n", "x".repeat(1 << 20));
    let write = PlanWrite {
        nodes: vec![work("C1", &[], 0)],
        pages: Some(
            ["a.md", "b.md", "c.md"]
                .into_iter()
                .map(|path| PageWrite::new(path, big.as_str()))
                .collect(),
        ),
        notes: None,
    };
    let (status, rewrite): (_, Rewrite) = ax.client.put(&paths::revision(&ax.plan), &write).await?;
    assert_eq!(status, StatusCode::OK, "{rewrite:?}");
    // every page kept whole
    let (_, listing): (_, PageListing) = ax.client.get(&paths::pages(&ax.plan)).await?;
    assert_eq!(listing.pages.len(), 3);
    assert!(listing.pages.iter().all(|page| page.text == big));
    Ok(())
}

/// The work routes start a node, read its record, keep a capture as a revision and serve it a
/// file at a time, each outcome said by its status, and each record and revision written is a
/// change to the node's plan
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn work_routes_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a node to start, and the plan's changes followed
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("C30", &[], 0), None))
        .await?;
    let response = ax
        .client
        .open(&paths::changes(Some("reef"), Some("central")))
        .await?;
    let mut events = Events::new(response);
    let node = ax.plan.node("C30")?;
    // nothing started, so no records, and a node's is not found
    let (status, records): (_, Vec<WorkRecord>) = ax.client.get(&paths::work("reef")).await?;
    assert_eq!((status, records), (StatusCode::OK, Vec::new()));
    let (status, error): (_, ApiError) = ax.client.get(&paths::node_work(&node)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotFound)
    );
    // a start is recorded, 200, and reads back from both routes
    let start = StartWork {
        start: start_in(&ax.repo, "C30", 'a'),
        replaces: None,
    };
    let (status, started): (_, Started) = ax.client.post(&paths::node_work(&node), &start).await?;
    assert_eq!(status, StatusCode::OK);
    let Started::Recorded { record, .. } = started else {
        anyhow::bail!("the start wasn't recorded: {started:?}");
    };
    let (_, read): (_, WorkRecord) = ax.client.get(&paths::node_work(&node)).await?;
    assert_eq!(read, record);
    let (_, records): (_, Vec<WorkRecord>) = ax.client.get(&paths::work("reef")).await?;
    assert_eq!(records, [record.clone()]);
    // the same start again is stale, 409, and one of a node not in the plan, 422
    let (status, again): (_, Started) = ax.client.post(&paths::node_work(&node), &start).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        again,
        Started::Stale {
            record: Some(record.clone())
        }
    );
    let stray = ax.plan.node("C99")?;
    let (status, missing): (_, Started) = ax.client.post(&paths::node_work(&stray), &start).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        missing,
        Started::NotInPlan {
            node: stray.clone()
        }
    );
    // a capture of its start is kept as revision 1, 200, one of another start is a conflict,
    // 409, and one of a node never started, 422
    let shas = CaptureShas {
        head: "d".repeat(40),
        tree: "e".repeat(40),
        merge_base: None,
        base: record.start.start_tree.clone(),
    };
    let file = added_file("src/a file.rs", "fn main() {}\n");
    let add = AddCapture {
        pinned: record.start.pinned.clone(),
        shas: shas.clone(),
        conflicts: Vec::new(),
        files: vec![file.clone()],
        resolves: Vec::new(),
        draft: false,
        commits: Vec::new(),
    };
    let (status, added): (_, Captured) = ax.client.post(&paths::captures(&node), &add).await?;
    assert_eq!(status, StatusCode::OK);
    let Captured::Added {
        record: captured,
        revision,
        ..
    } = added
    else {
        anyhow::bail!("the capture wasn't added: {added:?}");
    };
    assert_eq!(captured.captures.len(), 1);
    assert_eq!(captured.captures[0].shas, shas);
    assert_eq!(captured.captures[0].revision, Some(1));
    assert_eq!((revision.revision, revision.files.len()), (1, 1));
    // the revision reads back listed, by its number, and its file by its path
    let (status, listed): (_, Vec<Revision>) = ax.client.get(&paths::revisions(&node)).await?;
    assert_eq!((status, listed), (StatusCode::OK, vec![revision.clone()]));
    let (_, one): (_, Revision) = ax.client.get(&paths::node_revision(&node, 1)).await?;
    assert_eq!(one, revision);
    let path = paths::revision_file(&node, 1, "src/a file.rs");
    let (status, read): (_, FileDiff) = ax.client.get(&path).await?;
    assert_eq!((status, read), (StatusCode::OK, file));
    // a revision it doesn't have, or a file its revision doesn't list, is not found
    for path in [
        paths::node_revision(&node, 2),
        paths::revision_file(&node, 1, "src/other.rs"),
        paths::revision_file(&node, 2, "src/a file.rs"),
    ] {
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::NOT_FOUND, ErrorCode::NotFound),
            "{path}"
        );
    }
    // the same capture again is unchanged, 200, and adds its SHAs naming revision 1
    let (status, again): (_, Captured) = ax.client.post(&paths::captures(&node), &add).await?;
    assert_eq!(status, StatusCode::OK);
    let Captured::Unchanged {
        record: captured,
        revision: same,
        ..
    } = again
    else {
        anyhow::bail!("the same capture wasn't unchanged: {again:?}");
    };
    assert_eq!(same, revision);
    assert_eq!(captured.captures.len(), 2);
    assert_eq!(captured.captures[1].revision, Some(1));
    let other = AddCapture {
        pinned: "f".repeat(40),
        shas: shas.clone(),
        conflicts: Vec::new(),
        files: Vec::new(),
        resolves: Vec::new(),
        draft: false,
        commits: Vec::new(),
    };
    let (status, late): (_, Captured) = ax.client.post(&paths::captures(&node), &other).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        late,
        Captured::Restarted {
            record: captured.clone()
        }
    );
    let (status, none): (_, Captured) = ax.client.post(&paths::captures(&stray), &add).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(none, Captured::NotStarted { node: stray });
    // a start naming a relative worktree is a bad request, and an unregistered project's
    // records, or a plan not listed, are said as such
    let relative = StartWork {
        start: start_in(std::path::Path::new("reef"), "C30", 'b'),
        replaces: Some(captured.version),
    };
    let (status, error): (_, ApiError) =
        ax.client.post(&paths::node_work(&node), &relative).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    let (status, error): (_, ApiError) = ax.client.get(&paths::work("nobody")).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotRegistered)
    );
    let unlisted = PlanName::new("reef", "unlisted")?.node("C30")?;
    let (status, error): (_, ApiError) = ax.client.get(&paths::node_work(&unlisted)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    // and the plan's followers were told of the start, the revision and each capture's SHAs
    let recorded = |version| Change::WorkRecorded {
        node: node.clone(),
        version,
    };
    let expected = [
        recorded(1),
        Change::RevisionCaptured {
            node: node.clone(),
            revision: 1,
        },
        recorded(2),
        recorded(3),
    ];
    for expected in expected {
        let event = events.next().await?.expect("the stream sent the write");
        assert_eq!(event.event, expected.kind());
        let change: Change = serde_json::from_str(&event.data)?;
        assert_eq!(change, expected);
    }
    Ok(())
}

/// The comment routes start threads on a node and its lines, reply in them and mark them, each
/// outcome with its status, serve a node's and a plan's threads rendered, and tell the plan's
/// followers of each comment and mark
///
/// # Arguments
///
/// * `ax` - The served service and a client of it
pub async fn comment_routes_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a node started and captured once, and the plan's changes followed from then on
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("C34", &[], 0), None))
        .await?;
    let node = ax.plan.node("C34")?;
    let start = StartWork {
        start: start_in(&ax.repo, "C34", 'a'),
        replaces: None,
    };
    let (_, started): (_, Started) = ax.client.post(&paths::node_work(&node), &start).await?;
    let Started::Recorded { record, .. } = started else {
        anyhow::bail!("the start wasn't recorded: {started:?}");
    };
    let add = AddCapture {
        pinned: record.start.pinned.clone(),
        shas: CaptureShas {
            head: "d".repeat(40),
            tree: "e".repeat(40),
            merge_base: None,
            base: record.start.start_tree.clone(),
        },
        conflicts: Vec::new(),
        files: vec![added_file("src/a.rs", "one\ntwo\n")],
        resolves: Vec::new(),
        draft: false,
        commits: Vec::new(),
    };
    let (status, _): (_, Captured) = ax.client.post(&paths::captures(&node), &add).await?;
    assert_eq!(status, StatusCode::OK);
    let response = ax
        .client
        .open(&paths::changes(Some("reef"), Some("central")))
        .await?;
    let mut events = Events::new(response);
    // no thread yet, on the plan or the node
    let (status, threads): (_, Vec<Thread>) =
        ax.client.get(&paths::plan_comments(&ax.plan)).await?;
    assert_eq!((status, threads), (StatusCode::OK, Vec::new()));
    // a thread on a line of revision 1 is kept, 200, its comment rendered with raw HTML escaped
    let line = Target::Line(Anchor {
        revision: 1,
        path: "src/a.rs".to_string(),
        side: Side::New,
        line: 2,
    });
    let new = NewThread {
        target: line.clone(),
        body: "Why **two** <b>here</b>?".to_string(),
        by: Writer::User,
        review: false,
    };
    let (status, added): (_, Commented) =
        ax.client.post(&paths::node_comments(&node), &new).await?;
    assert_eq!(status, StatusCode::OK);
    let Commented::Added { thread, comment } = added else {
        anyhow::bail!("the thread wasn't kept: {added:?}");
    };
    assert_eq!(
        (thread.number, comment, thread.target.clone()),
        (1, 1, line)
    );
    assert_eq!(
        thread.comments[0].html,
        "<p>Why <strong>two</strong> &lt;b&gt;here&lt;/b&gt;?</p>\n"
    );
    // a general thread, and a reply in the first, each 200
    let general = NewThread {
        target: Target::Node,
        body: "Looks good".to_string(),
        by: Writer::User,
        review: false,
    };
    let (status, _): (_, Commented) = ax
        .client
        .post(&paths::node_comments(&node), &general)
        .await?;
    assert_eq!(status, StatusCode::OK);
    let reply = NewReply {
        body: "Because.".to_string(),
        by: Writer::User,
        review: false,
    };
    let (status, replied): (_, Commented) =
        ax.client.post(&paths::replies(&ax.plan, 1), &reply).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(
        matches!(replied, Commented::Added { comment: 3, .. }),
        "{replied:?}"
    );
    // the plan's threads and the node's are both, and one thread reads by its number
    let (_, threads): (_, Vec<Thread>) = ax.client.get(&paths::plan_comments(&ax.plan)).await?;
    let numbers: Vec<u32> = threads.iter().map(|thread| thread.number).collect();
    assert_eq!(numbers, [1, 2]);
    assert_eq!(threads[0].comments.len(), 2);
    assert_eq!(threads[0].comments[1].html, "<p>Because.</p>\n");
    let (_, on_node): (_, Vec<Thread>) = ax.client.get(&paths::node_comments(&node)).await?;
    assert_eq!(on_node, threads);
    let (status, one): (_, Thread) = ax.client.get(&paths::thread(&ax.plan, 1)).await?;
    assert_eq!((status, &one), (StatusCode::OK, &threads[0]));
    // resolved over its version, 200, then stale over the same version, 409
    let mark = MarkThread {
        state: ThreadState::Resolved,
        read: 1,
    };
    let (status, marked): (_, Marked) = ax
        .client
        .put(&paths::thread_state(&ax.plan, 1), &mark)
        .await?;
    assert_eq!(status, StatusCode::OK);
    let Marked::Marked { thread: resolved } = marked else {
        anyhow::bail!("the mark was refused: {marked:?}");
    };
    assert_eq!(
        (resolved.state, resolved.version),
        (ThreadState::Resolved, 2)
    );
    assert!(!resolved.comments[0].html.is_empty());
    let (status, stale): (_, Marked) = ax
        .client
        .put(&paths::thread_state(&ax.plan, 1), &mark)
        .await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(matches!(stale, Marked::Stale { .. }), "{stale:?}");
    // a line its revisions don't hold, a node not in the plan, a reply or a mark in no thread,
    // each 422, and nothing written
    let off = NewThread {
        target: Target::Line(Anchor {
            revision: 1,
            path: "src/a.rs".to_string(),
            side: Side::New,
            line: 3,
        }),
        body: "Here?".to_string(),
        by: Writer::User,
        review: false,
    };
    let (status, refused): (_, Commented) =
        ax.client.post(&paths::node_comments(&node), &off).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused, Commented::NoLine { target: off.target });
    let stray = ax.plan.node("C99")?;
    let (status, refused): (_, Commented) = ax
        .client
        .post(&paths::node_comments(&stray), &general)
        .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused, Commented::NotInPlan { node: stray });
    let (status, refused): (_, Commented) =
        ax.client.post(&paths::replies(&ax.plan, 3), &reply).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused, Commented::NoThread { thread: 3 });
    let (status, refused): (_, Marked) = ax
        .client
        .put(&paths::thread_state(&ax.plan, 9), &mark)
        .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused, Marked::NoThread { thread: 9 });
    // an empty body is a bad request, a thread not there is not found, and a plan not listed
    // is said as such
    let empty = NewReply {
        body: " ".to_string(),
        by: Writer::User,
        review: false,
    };
    let (status, error): (_, ApiError) =
        ax.client.post(&paths::replies(&ax.plan, 1), &empty).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    let (status, error): (_, ApiError) = ax.client.get(&paths::thread(&ax.plan, 3)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotFound)
    );
    let unlisted = PlanName::new("reef", "unlisted")?;
    let (status, error): (_, ApiError) = ax.client.get(&paths::plan_comments(&unlisted)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    let (_, threads): (_, Vec<Thread>) = ax.client.get(&paths::plan_comments(&ax.plan)).await?;
    assert_eq!(threads.len(), 2);
    // and the plan's followers were told of each comment kept, and the one mark
    let added = |thread, comment| Change::CommentAdded {
        node: node.clone(),
        thread,
        comment,
    };
    let expected = [
        added(1, 1),
        added(2, 2),
        added(1, 3),
        Change::ThreadMarked {
            node: node.clone(),
            thread: 1,
            state: ThreadState::Resolved,
            version: 2,
        },
    ];
    for expected in expected {
        let event = events.next().await?.expect("the stream sent the write");
        assert_eq!(event.event, expected.kind());
        let change: Change = serde_json::from_str(&event.data)?;
        assert_eq!(change, expected);
    }
    Ok(())
}

/// A capture that moves or loses commented lines follows their threads before it is told, and
/// the stream says which threads it wrote; a capture that moves none says nothing of threads
///
/// # Arguments
///
/// * `ax` - The served service and a client of it
pub async fn a_capture_announces_the_threads_it_followed<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // C36 started, and captured once with a file of two lines
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("C36", &[], 0), None))
        .await?;
    let node = ax.plan.node("C36")?;
    let start = StartWork {
        start: start_in(&ax.repo, "C36", 'a'),
        replaces: None,
    };
    let (_, started): (_, Started) = ax.client.post(&paths::node_work(&node), &start).await?;
    let Started::Recorded { record, .. } = started else {
        anyhow::bail!("the start wasn't recorded: {started:?}");
    };
    // a capture of a tree, holding `src/a.rs` as it is in a blob of the same letter
    let capture = |tree: char, text: &str| AddCapture {
        pinned: record.start.pinned.clone(),
        shas: CaptureShas {
            head: "d".repeat(40),
            tree: tree.to_string().repeat(40),
            merge_base: None,
            base: record.start.start_tree.clone(),
        },
        conflicts: Vec::new(),
        files: vec![FileDiff {
            new_id: Some(tree.to_string().repeat(40)),
            ..added_file("src/a.rs", text)
        }],
        resolves: Vec::new(),
        commits: Vec::new(),
        draft: false,
    };
    let (status, _): (_, Captured) = ax
        .client
        .post(&paths::captures(&node), &capture('1', "one\ntwo\n"))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let response = ax
        .client
        .open(&paths::changes(Some("reef"), Some("central")))
        .await?;
    let mut events = Events::new(response);
    // a thread on each line, and one on the node
    let on_line = |line| NewThread {
        target: Target::Line(Anchor {
            revision: 1,
            path: "src/a.rs".to_string(),
            side: Side::New,
            line,
        }),
        body: format!("Line {line}?"),
        by: Writer::User,
        review: false,
    };
    let general = NewThread {
        target: Target::Node,
        body: "Overall?".to_string(),
        by: Writer::User,
        review: false,
    };
    for new in [on_line(2), on_line(1), general] {
        let (status, _): (_, Commented) =
            ax.client.post(&paths::node_comments(&node), &new).await?;
        assert_eq!(status, StatusCode::OK);
    }
    // the next capture deletes `two` and adds a line above `one`
    let (status, captured): (_, Captured) = ax
        .client
        .post(&paths::captures(&node), &capture('2', "zero\none\n"))
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert!(matches!(captured, Captured::Added { .. }), "{captured:?}");
    // so the thread on `two` is outdated, the one on `one` moved down, and the general one alone
    let (_, threads): (_, Vec<Thread>) = ax.client.get(&paths::node_comments(&node)).await?;
    assert_eq!(threads[0].outdated, Some(2));
    assert!(threads[0].followed.is_empty());
    let moved = Anchor {
        revision: 2,
        path: "src/a.rs".to_string(),
        side: Side::New,
        line: 2,
    };
    assert_eq!(threads[1].followed, [moved]);
    assert_eq!((threads[1].outdated, threads[1].version), (None, 2));
    assert_eq!((threads[2].followed.len(), threads[2].version), (0, 1));
    // the same tree again keeps nothing new and moves no thread
    let (status, again): (_, Captured) = ax
        .client
        .post(&paths::captures(&node), &capture('2', "zero\none\n"))
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert!(matches!(again, Captured::Unchanged { .. }), "{again:?}");
    // and the stream told of the comments, the revision, then the threads it followed
    let added = |thread| Change::CommentAdded {
        node: node.clone(),
        thread,
        comment: thread,
    };
    let recorded = |version| Change::WorkRecorded {
        node: node.clone(),
        version,
    };
    let expected = [
        added(1),
        added(2),
        added(3),
        Change::RevisionCaptured {
            node: node.clone(),
            revision: 2,
        },
        recorded(3),
        Change::ThreadsFollowed {
            node: node.clone(),
            revision: 2,
            threads: vec![
                FollowedThread {
                    thread: 1,
                    version: 2,
                    outdated: true,
                },
                FollowedThread {
                    thread: 2,
                    version: 2,
                    outdated: false,
                },
            ],
        },
        recorded(4),
    ];
    for expected in expected {
        let event = events.next().await?.expect("the stream sent the write");
        assert_eq!(event.event, expected.kind());
        let change: Change = serde_json::from_str(&event.data)?;
        assert_eq!(change, expected);
    }
    Ok(())
}

/// A capture resolves the threads its trailers name and says what came of each, a thread is
/// resolved by hand at its resolution route, and each thread written is told to the stream
///
/// # Arguments
///
/// * `ax` - The served service and a client of it
pub async fn resolves_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // C37 started and captured once, with two general threads on it
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("C37", &[], 0), None))
        .await?;
    let node = ax.plan.node("C37")?;
    let start = StartWork {
        start: start_in(&ax.repo, "C37", 'a'),
        replaces: None,
    };
    let (_, started): (_, Started) = ax.client.post(&paths::node_work(&node), &start).await?;
    let Started::Recorded { record, .. } = started else {
        anyhow::bail!("the start wasn't recorded: {started:?}");
    };
    let capture = |tree: char, resolves: Vec<Resolves>| AddCapture {
        pinned: record.start.pinned.clone(),
        shas: CaptureShas {
            head: "d".repeat(40),
            tree: tree.to_string().repeat(40),
            merge_base: None,
            base: record.start.start_tree.clone(),
        },
        conflicts: Vec::new(),
        files: vec![FileDiff {
            new_id: Some(tree.to_string().repeat(40)),
            ..added_file("src/a.rs", "one\n")
        }],
        resolves,
        commits: Vec::new(),
        draft: false,
    };
    let (status, _): (_, Captured) = ax
        .client
        .post(&paths::captures(&node), &capture('e', Vec::new()))
        .await?;
    assert_eq!(status, StatusCode::OK);
    for body in ["Take the lock first", "And the docs?"] {
        let new = NewThread {
            target: Target::Node,
            body: body.to_string(),
            by: Writer::User,
            review: false,
        };
        let (status, _): (_, Commented) =
            ax.client.post(&paths::node_comments(&node), &new).await?;
        assert_eq!(status, StatusCode::OK);
    }
    let response = ax
        .client
        .open(&paths::changes(Some("reef"), Some("central")))
        .await?;
    let mut events = Events::new(response);
    // a capture whose commit names thread 1 and one no comment has resolves the first, 200
    let commit = ResolvingCommit {
        commit: "f".repeat(40),
        summary: "Take the lock first".to_string(),
        author: "dev@example.invalid".to_string(),
        authored: 100,
    };
    let named = |thread| Resolves {
        thread,
        commit: commit.clone(),
    };
    let (status, captured): (_, Captured) = ax
        .client
        .post(
            &paths::captures(&node),
            &capture('g', vec![named(1), named(7)]),
        )
        .await?;
    assert_eq!(status, StatusCode::OK);
    let Captured::Added {
        revision, trailers, ..
    } = captured
    else {
        anyhow::bail!("the capture wasn't added: {captured:?}");
    };
    let read = |thread, outcome| TrailerRead {
        thread,
        commit: commit.commit.clone(),
        outcome,
    };
    assert_eq!(
        trailers,
        [
            read(1, TrailerOutcome::Resolved),
            read(7, TrailerOutcome::NoThread)
        ]
    );
    // the thread is resolved, the capture's revision linked with its commit
    let (_, one): (_, Thread) = ax.client.get(&paths::thread(&ax.plan, 1)).await?;
    assert_eq!((one.state, one.version), (ThreadState::Resolved, 2));
    let linked = one.resolved_by().expect("the thread was linked");
    assert_eq!((&linked.node, linked.revision), (&node, revision.revision));
    assert_eq!(linked.commit.as_ref(), Some(&commit));
    // the same capture again is unchanged, and its trailer, read again, writes nothing
    let (status, again): (_, Captured) = ax
        .client
        .post(&paths::captures(&node), &capture('g', vec![named(1)]))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let Captured::Unchanged { trailers, .. } = again else {
        anyhow::bail!("the same capture wasn't unchanged: {again:?}");
    };
    assert_eq!(trailers, [read(1, TrailerOutcome::Seen)]);
    // thread 2 resolved by hand: a revision the node lacks is 422, one it has is 200
    let resolve = |revision, read| ResolveThread {
        node: node.clone(),
        revision,
        read,
    };
    let path = paths::thread_resolution(&ax.plan, 2);
    let (status, refused): (_, Resolved) = ax.client.post(&path, &resolve(9, 1)).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused,
        Resolved::NoRevision {
            node: node.clone(),
            revision: 9
        }
    );
    let (status, resolved): (_, Resolved) = ax.client.post(&path, &resolve(1, 1)).await?;
    assert_eq!(status, StatusCode::OK);
    let Resolved::Resolved { thread: two } = resolved else {
        anyhow::bail!("the resolve was refused: {resolved:?}");
    };
    assert_eq!((two.state, two.version), (ThreadState::Resolved, 2));
    assert_eq!(two.resolutions[0].commit, None);
    assert!(!two.comments[0].html.is_empty());
    // over the same version again it is stale, 409, and a thread not there is 422
    let (status, stale): (_, Resolved) = ax.client.post(&path, &resolve(1, 1)).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(matches!(stale, Resolved::Stale { .. }), "{stale:?}");
    let missing = paths::thread_resolution(&ax.plan, 9);
    let (status, refused): (_, Resolved) = ax.client.post(&missing, &resolve(1, 1)).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused, Resolved::NoThread { thread: 9 });
    // a revision of another project's node answers none of this one's threads
    let elsewhere = ResolveThread {
        node: "other/central/C37".parse()?,
        revision: 1,
        read: 2,
    };
    let (status, refused): (_, Resolved) = ax.client.post(&path, &elsewhere).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        matches!(refused, Resolved::NoRevision { .. }),
        "{refused:?}"
    );
    // and the stream heard the capture, then each thread resolved, as it now stands
    let marked = |thread| Change::ThreadMarked {
        node: node.clone(),
        thread,
        state: ThreadState::Resolved,
        version: 2,
    };
    let expected = [
        Change::RevisionCaptured {
            node: node.clone(),
            revision: 2,
        },
        Change::WorkRecorded {
            node: node.clone(),
            version: 3,
        },
        marked(1),
        Change::WorkRecorded {
            node: node.clone(),
            version: 4,
        },
        marked(2),
    ];
    for expected in expected {
        let event = events.next().await?.expect("the stream sent the write");
        assert_eq!(event.event, expected.kind());
        let change: Change = serde_json::from_str(&event.data)?;
        assert_eq!(change, expected);
    }
    Ok(())
}

/// Each loop route answers with its status: a start, a hold, a hand to a session and a stop are
/// 200, a busy pane and a node another loop holds are 409, a pane with no loop and a node not in
/// its plan are 422, an unregistered project or an unlisted plan is 404, and each loop written
/// is told to its project's followers
///
/// # Arguments
///
/// * `ax` - The served service and a client of it
pub async fn loop_routes_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // C39 in the plan, the project's changes followed, and no loop yet
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("C39", &[], 0), None))
        .await?;
    let response = ax.client.open(&paths::changes(Some("reef"), None)).await?;
    let mut events = Events::new(response);
    let (status, loops): (_, Vec<Loop>) = ax.client.get(paths::LOOPS).await?;
    assert_eq!((status, loops), (StatusCode::OK, Vec::new()));
    // an edit of a pane's loop
    let edit = |pid, edit| EditLoop {
        pane: Pane::Claude { pid },
        edit,
    };
    let start = |project: &str, plan: Option<&str>| LoopEdit::Start {
        project: project.to_string(),
        plan: plan.map(str::to_string),
        session: Some("s1".to_string()),
        width: None,
        opens: None,
        pid: None,
    };
    // started in a pane, 200, then busy for another plan, 409
    let (status, started): (_, LoopEdited) = ax
        .client
        .post(paths::LOOPS, &edit(1, start("reef", Some("central"))))
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert!(matches!(started, LoopEdited::Started { .. }), "{started:?}");
    let (status, busy): (_, LoopEdited) = ax
        .client
        .post(paths::LOOPS, &edit(1, start("reef", None)))
        .await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(matches!(busy, LoopEdited::Busy { .. }), "{busy:?}");
    // a project not registered, or a plan it doesn't list, is not found
    for (project, plan, code) in [
        ("nope", None, ErrorCode::NotRegistered),
        ("reef", Some("unlisted"), ErrorCode::NotListed),
    ] {
        let (status, error): (_, ApiError) = ax
            .client
            .post(paths::LOOPS, &edit(2, start(project, plan)))
            .await?;
        assert_eq!((status, error.code), (StatusCode::NOT_FOUND, code));
    }
    // C39 held by the first pane, 200, then refused to a second, 409, naming the first
    let node = ax.plan.node("C39")?;
    let hold = |node: &reef_model::NodeName| LoopEdit::Hold {
        node: Some(node.clone()),
        members: Vec::new(),
    };
    let (status, held): (_, LoopEdited) =
        ax.client.post(paths::LOOPS, &edit(1, hold(&node))).await?;
    assert_eq!(status, StatusCode::OK);
    let LoopEdited::Edited { r#loop: holding } = held else {
        anyhow::bail!("the hold wasn't written: {held:?}");
    };
    assert_eq!(holding.node.as_ref(), Some(&node));
    let (status, _): (_, LoopEdited) = ax
        .client
        .post(paths::LOOPS, &edit(2, start("reef", None)))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let (status, refused): (_, LoopEdited) =
        ax.client.post(paths::LOOPS, &edit(2, hold(&node))).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        refused,
        LoopEdited::Held {
            node: node.clone(),
            by: holding.clone()
        }
    );
    // a node its plan lacks, or a pane with no loop, is 422
    let stray = ax.plan.node("C99")?;
    let (status, refused): (_, LoopEdited) =
        ax.client.post(paths::LOOPS, &edit(2, hold(&stray))).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused, LoopEdited::NotInPlan { node: stray });
    let (status, refused): (_, LoopEdited) = ax
        .client
        .post(paths::LOOPS, &edit(3, LoopEdit::Pause))
        .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused,
        LoopEdited::NoLoop {
            pane: Pane::Claude { pid: 3 }
        }
    );
    // the first handed to a clear's new session keeps its node, 200
    let session = LoopEdit::Session {
        session: "s2".to_string(),
        pid: None,
    };
    let (status, handed): (_, LoopEdited) = ax.client.post(paths::LOOPS, &edit(1, session)).await?;
    assert_eq!(status, StatusCode::OK);
    let LoopEdited::Edited { r#loop: handed } = handed else {
        anyhow::bail!("the session wasn't handed the loop: {handed:?}");
    };
    assert_eq!(handed.session.as_deref(), Some("s2"));
    assert_eq!(handed.node.as_ref(), Some(&node));
    assert_eq!(handed.state, LoopState::Running);
    // the project's loops are both, by pane, and an unregistered project's are not found
    let (status, loops): (_, Vec<Loop>) = ax.client.get(&paths::project_loops("reef")).await?;
    assert_eq!(status, StatusCode::OK);
    let panes: Vec<String> = loops
        .iter()
        .map(|feeding| feeding.pane.to_string())
        .collect();
    assert_eq!(panes, ["claude:1", "claude:2"]);
    let (status, error): (_, ApiError) = ax.client.get(&paths::project_loops("nope")).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotRegistered)
    );
    // the second stopped, 200, as it was
    let (status, stopped): (_, LoopEdited) = ax
        .client
        .post(paths::LOOPS, &edit(2, LoopEdit::Stop))
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert!(matches!(stopped, LoopEdited::Stopped { .. }), "{stopped:?}");
    // and the project's followers heard of each loop written, and of nothing refused
    let changed = |pid| Change::LoopChanged {
        project: "reef".to_string(),
        pane: Pane::Claude { pid },
    };
    for expected in [changed(1), changed(1), changed(2), changed(1), changed(2)] {
        let event = events.next().await?.expect("the stream sent the write");
        assert_eq!(event.event, expected.kind());
        let change: Change = serde_json::from_str(&event.data)?;
        assert_eq!(change, expected);
    }
    Ok(())
}

/// The thread routes leave a comment pending in a review out unless asked for it, a node's
/// review is served at its review route, and submitting it answers 200, told to the stream,
/// while a stale mark answers 409 and one on a node with no open review 422
///
/// # Arguments
///
/// * `ax` - The served service and a client of it
pub async fn reviews_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // C73 in the plan, with a thread written in a review, which starts it
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("C73", &[], 0), None))
        .await?;
    let node = ax.plan.node("C73")?;
    let response = ax
        .client
        .open(&paths::changes(Some("reef"), Some("central")))
        .await?;
    let mut events = Events::new(response);
    let new = NewThread {
        target: Target::Node,
        body: "Later".to_string(),
        by: Writer::User,
        review: true,
    };
    let (status, commented): (_, Commented) =
        ax.client.post(&paths::node_comments(&node), &new).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(
        matches!(&commented, Commented::Added { thread, comment: 2 } if thread.pending),
        "{commented:?}"
    );
    // left out of the plan's, the node's and the thread's routes unless asked for
    let pending = |path: String| format!("{path}?{}", paths::PENDING_QUERY);
    let (_, plain): (_, Vec<Thread>) = ax.client.get(&paths::plan_comments(&ax.plan)).await?;
    assert!(plain.is_empty());
    let (_, plain): (_, Vec<Thread>) = ax.client.get(&paths::node_comments(&node)).await?;
    assert!(plain.is_empty());
    let (status, _): (_, ApiError) = ax.client.get(&paths::thread(&ax.plan, 2)).await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, asked): (_, Vec<Thread>) = ax
        .client
        .get(&pending(paths::plan_comments(&ax.plan)))
        .await?;
    assert_eq!(asked.len(), 1);
    assert!(asked[0].pending);
    let (status, one): (_, Thread) = ax.client.get(&pending(paths::thread(&ax.plan, 2))).await?;
    assert_eq!((status, one.number), (StatusCode::OK, 2));
    // the node's review, and a mark of it refused while pending, 422
    let (status, review): (_, Option<Review>) = ax.client.get(&paths::node_review(&node)).await?;
    let review = review.expect("a review is open");
    assert_eq!(
        (status, review.number, review.comments),
        (StatusCode::OK, 1, 1)
    );
    let early = MarkThread {
        state: ThreadState::Resolved,
        read: one.version,
    };
    let (status, marked): (_, Marked) = ax
        .client
        .put(&paths::thread_state(&ax.plan, 2), &early)
        .await?;
    assert_eq!(
        (status, marked),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Marked::Pending { thread: 2 }
        )
    );
    // submitted over a stale version, 409, then over its own, 200
    let mark = |read| MarkReview {
        state: ReviewState::Submitted,
        read,
    };
    let (status, stale): (_, Reviewed) = ax
        .client
        .put(&paths::node_review(&node), &mark(review.version + 1))
        .await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(matches!(stale, Reviewed::Stale { .. }), "{stale:?}");
    let (status, submitted): (_, Reviewed) = ax
        .client
        .put(&paths::node_review(&node), &mark(review.version))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let Reviewed::Marked { review: submitted } = submitted else {
        anyhow::bail!("the review wasn't submitted: {submitted:?}");
    };
    // published, so every route serves it, and the node has no review open, 422 to a mark
    let (_, plain): (_, Vec<Thread>) = ax.client.get(&paths::plan_comments(&ax.plan)).await?;
    assert_eq!((plain.len(), plain[0].pending), (1, false));
    let (_, none): (_, Option<Review>) = ax.client.get(&paths::node_review(&node)).await?;
    assert!(none.is_none());
    let (status, missing): (_, Reviewed) = ax
        .client
        .put(&paths::node_review(&node), &mark(submitted.version))
        .await?;
    assert_eq!(
        (status, missing),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Reviewed::NoReview { node: node.clone() }
        )
    );
    // and the stream heard of the comment, then of the review submitted
    let expected = [
        Change::CommentAdded {
            node: node.clone(),
            thread: 2,
            comment: 2,
        },
        Change::ReviewMarked {
            node: node.clone(),
            review: 1,
            state: ReviewState::Submitted,
            version: submitted.version,
        },
    ];
    for expected in expected {
        let event = events.next().await?.expect("the stream sent the write");
        assert_eq!(event.event, expected.kind());
        let change: Change = serde_json::from_str(&event.data)?;
        assert_eq!(change, expected);
    }
    Ok(())
}

/// A remote project's docs are its clone's at the commit last fetched: a doc pushed after it is
/// unseen until a fetch, which tells each follower of the project's plans
///
/// # Arguments
///
/// * `ax` - The served service
pub async fn a_pushed_doc_change_appears_after_a_fetch<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a repo published to a bare remote, its design doc with one section
    let before = "# Design\n\n## Old\n\nThe old words.\n";
    let (bare, checkout) = git::published(&ax.dir.join("up"), &[("docs/design.md", before)])?;
    let url = format!("file://{}", bare.display());
    // registered by its URL: its branch the remote's default, its commit the one pushed
    let new = NewProject::remote("up", url.clone(), None);
    let (status, added): (_, AddedProject) = ax.client.post(paths::PROJECTS, &new).await?;
    assert_eq!(status, StatusCode::CREATED, "{added:?}");
    let AddedProject::Added(project) = added else {
        anyhow::bail!("registering a remote project: {added:?}");
    };
    let remote = project.remote.expect("a remote project names its remote");
    let pushed = git::run(&checkout, &["rev-parse", "HEAD"])?;
    assert_eq!(
        (
            remote.url.as_str(),
            remote.branch.as_str(),
            remote.commit.as_str()
        ),
        (url.as_str(), "main", pushed.as_str())
    );
    // a plan of it, and a node linking the doc's section
    let plan = PlanName::new("up", "main")?;
    let request = NewPlan {
        name: "main".to_string(),
    };
    let (_, _): (_, AddedPlan) = ax.client.post(&paths::plans("up"), &request).await?;
    let mut node = work("A", &[], 0);
    node.spec.docs = vec!["docs/design.md#old".to_string()];
    let (status, checked): (_, Checked) = ax
        .client
        .post(&paths::nodes(&plan), &one(node, None))
        .await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    // its page shows the old words, and a section only a later commit has can't be linked
    let page = format!("{}docs/design.html", paths::docs(&plan));
    let html = ax.client.open(&page).await?.text().await?;
    assert!(html.contains("The old words"), "{html}");
    let mut later = work("B", &[], 1);
    later.spec.docs = vec!["docs/design.md#new".to_string()];
    let (status, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&plan), &one(later.clone(), None))
        .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // a change pushed is unseen until a fetch
    let after = "# Design\n\n## Old\n\nThe new words.\n\n## New\n\nA section of its own.\n";
    git::write(&checkout, "docs/design.md", after)?;
    git::run(&checkout, &["commit", "-qam", "revised"])?;
    let tip = git::push(&checkout)?;
    let html = ax.client.open(&page).await?.text().await?;
    assert!(html.contains("The old words"), "{html}");
    // fetched with a follower of the plan listening
    let response = ax
        .client
        .open(&paths::changes(Some("up"), Some("main")))
        .await?;
    let mut events = Events::new(response);
    let (status, fetched): (_, Fetched) = ax.client.post(&paths::fetch("up"), &()).await?;
    let moved = Fetched::Moved {
        from: pushed,
        to: tip.clone(),
        branches: Vec::new(),
    };
    assert_eq!((status, fetched), (StatusCode::OK, moved));
    // the follower hears its project's docs moved
    let event = events.next().await?.expect("the stream sent the fetch");
    assert_eq!(event.event, "project-fetched");
    let change: Change = serde_json::from_str(&event.data)?;
    let expected = Change::ProjectFetched {
        project: "up".to_string(),
        commit: tip.clone(),
        branch: Some("main".to_string()),
        plans: Some(vec!["main".to_string()]),
    };
    assert_eq!(change, expected);
    // the page shows the new words, the new section can be linked, and the project names its tip
    let html = ax.client.open(&page).await?.text().await?;
    assert!(html.contains("The new words"), "{html}");
    assert!(!html.contains("The old words"), "{html}");
    let (status, checked): (_, Checked) = ax
        .client
        .post(&paths::nodes(&plan), &one(later, None))
        .await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    let (_, projects): (_, Vec<Project>) = ax.client.get(paths::PROJECTS).await?;
    let up = projects
        .into_iter()
        .find(|project| project.name == "up")
        .expect("the remote project is listed");
    assert_eq!(up.remote.map(|remote| remote.commit), Some(tip.clone()));
    // and fetching again finds its branch where it was
    let (status, again): (_, Fetched) = ax.client.post(&paths::fetch("up"), &()).await?;
    assert_eq!(
        (status, again),
        (
            StatusCode::OK,
            Fetched::Unchanged {
                commit: tip,
                branches: Vec::new()
            }
        )
    );
    Ok(())
}

/// The hex of a body's HMAC-SHA256 under a secret, as a forge signs a push with it
///
/// # Arguments
///
/// * `secret` - The push secret
/// * `body` - The delivery's body
pub fn push_signature(secret: &str, body: &[u8]) -> String {
    // the tag ring makes, two hex digits a byte
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, secret.as_bytes());
    let tag = ring::hmac::sign(&key, body);
    tag.as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Sends a delivery to a project's push webhook as a forge does, with no token, and reads its
/// status and its answer as JSON
///
/// # Arguments
///
/// * `ax` - The served service
/// * `project` - The project the delivery's path names
/// * `header` - The header it is signed in, and its value, or `None` for an unsigned one
/// * `body` - Its body
pub async fn deliver<B: Backend + 'static>(
    ax: &Ax<B>,
    project: &str,
    header: Option<(&str, String)>,
    body: &[u8],
) -> anyhow::Result<(StatusCode, serde_json::Value)> {
    // a forge's post, its body JSON, sending no token and no origin
    let forge = ax.client.unsigned();
    let mut request = forge
        .request(reqwest::Method::POST, &paths::push(project))
        .header("content-type", "application/json")
        .header("x-github-event", "push")
        .body(body.to_vec());
    if let Some((name, value)) = header {
        request = request.header(name, value);
    }
    let response = forge.raw(request).await?;
    let status = response.status();
    let text = response.text().await?;
    let answer = serde_json::from_str(&text)
        .map_err(|error| anyhow::anyhow!("{status} from a push isn't JSON ({error}): {text}"))?;
    Ok((status, answer))
}

/// The commit a remote project's registered branch was last fetched at, as its listing says
///
/// # Arguments
///
/// * `ax` - The served service
/// * `project` - The project's name
async fn fetched_at<B: Backend + 'static>(ax: &Ax<B>, project: &str) -> anyhow::Result<String> {
    // the project as listed, and the commit its remote names
    let (_, projects): (_, Vec<Project>) = ax.client.get(paths::PROJECTS).await?;
    projects
        .into_iter()
        .find(|listed| listed.name == project)
        .and_then(|listed| listed.remote)
        .map(|remote| remote.commit)
        .ok_or_else(|| anyhow::anyhow!("`{project}` is listed with no remote"))
}

/// A webhook signed with the project's secret fetches it, and one signed otherwise is refused:
/// a delivery with no signature, a wrong one, one for another body, one for a project that isn't
/// there or is local, and one after the secret was replaced or removed are each the same 401,
/// and fetch nothing, while GitHub's signature and GitLab's token each fetch the push (C78)
///
/// # Arguments
///
/// * `ax` - The served service
pub async fn a_push_signed_with_the_projects_secret_fetches_it<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a repo published to a bare remote, registered by its URL
    let before = "# Design\n\n## Old\n\nThe old words.\n";
    let (bare, checkout) = git::published(&ax.dir.join("up"), &[("docs/design.md", before)])?;
    let url = format!("file://{}", bare.display());
    let new = NewProject::remote("up", url, None);
    let (status, added): (_, AddedProject) = ax.client.post(paths::PROJECTS, &new).await?;
    assert_eq!(status, StatusCode::CREATED, "{added:?}");
    let pushed = git::run(&checkout, &["rev-parse", "HEAD"])?;
    // with no secret yet, a delivery is refused as any unsigned one is
    let body = br#"{"ref":"refs/heads/main"}"#.to_vec();
    let github = |secret: &str, body: &[u8]| {
        Some((
            "x-hub-signature-256",
            format!("sha256={}", push_signature(secret, body)),
        ))
    };
    let (status, _) = deliver(&ax, "up", github("guess", &body), &body).await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // a secret made for it, shown once, beside the path its forge posts to
    let (status, made): (_, PushSecret) = ax
        .client
        .send::<(), _>(reqwest::Method::PUT, &paths::push_secret("up"), None)
        .await?;
    assert_eq!(status, StatusCode::OK, "{made:?}");
    let PushSecret::Made {
        secret,
        path,
        replaced,
    } = made
    else {
        anyhow::bail!("making a push secret: {made:?}");
    };
    assert_eq!(
        (path.as_str(), replaced),
        (paths::push("up").as_str(), false)
    );
    // nor does any listing show it
    let (_, listed): (_, serde_json::Value) = ax.client.get(paths::PROJECTS).await?;
    assert!(!listed.to_string().contains(&secret), "{listed}");
    // a change pushed
    let after = "# Design\n\n## Old\n\nThe new words.\n";
    git::write(&checkout, "docs/design.md", after)?;
    git::run(&checkout, &["commit", "-qam", "revised"])?;
    let tip = git::push(&checkout)?;
    // every delivery its secret didn't sign is one 401, whatever the project, and fetches nothing
    let refused = [
        ("up", None),
        ("up", github("another secret", &body)),
        ("up", github(&secret, b"another body")),
        (
            "up",
            Some(("x-hub-signature-256", push_signature(&secret, &body))),
        ),
        ("up", Some(("x-gitlab-token", "another secret".to_string()))),
        ("nowhere", github(&secret, &body)),
        (ax.plan.project.as_str(), github(&secret, &body)),
    ];
    let mut messages = std::collections::BTreeSet::new();
    for (project, header) in refused {
        let shown = format!("{project} {header:?}");
        let (status, answer) = deliver(&ax, project, header, &body).await?;
        let error: ApiError = serde_json::from_value(answer)?;
        assert_eq!(
            (status, error.code),
            (StatusCode::UNAUTHORIZED, ErrorCode::Unauthorized),
            "{shown}: {}",
            error.message
        );
        messages.insert(error.message.replace(project, "<project>"));
    }
    assert_eq!(
        messages.len(),
        1,
        "the refusals tell projects apart: {messages:?}"
    );
    assert_eq!(fetched_at(&ax, "up").await?, pushed);
    // GitHub's signature of it fetches the push
    let (status, answer) = deliver(&ax, "up", github(&secret, &body), &body).await?;
    let moved = Fetched::Moved {
        from: pushed,
        to: tip.clone(),
        branches: Vec::new(),
    };
    assert_eq!(
        (status, serde_json::from_value(answer)?),
        (StatusCode::OK, moved)
    );
    assert_eq!(fetched_at(&ax, "up").await?, tip);
    // and so does GitLab's token, for the next push
    git::write(&checkout, "docs/design.md", before)?;
    git::run(&checkout, &["commit", "-qam", "reverted"])?;
    let next = git::push(&checkout)?;
    let gitlab = Some(("x-gitlab-token", secret.clone()));
    let (status, answer) = deliver(&ax, "up", gitlab.clone(), b"{}").await?;
    let moved = Fetched::Moved {
        from: tip,
        to: next.clone(),
        branches: Vec::new(),
    };
    assert_eq!(
        (status, serde_json::from_value(answer)?),
        (StatusCode::OK, moved)
    );
    // a secret made again replaces it, so the old one signs nothing
    let (status, made): (_, PushSecret) = ax
        .client
        .send::<(), _>(reqwest::Method::PUT, &paths::push_secret("up"), None)
        .await?;
    let PushSecret::Made {
        secret: renewed,
        replaced,
        ..
    } = made
    else {
        anyhow::bail!("making a push secret again: {made:?}");
    };
    assert_eq!((status, replaced), (StatusCode::OK, true));
    assert_ne!(renewed, secret);
    let (status, _) = deliver(&ax, "up", gitlab, b"{}").await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, answer) = deliver(&ax, "up", github(&renewed, &body), &body).await?;
    let unchanged = Fetched::Unchanged {
        commit: next,
        branches: Vec::new(),
    };
    assert_eq!(
        (status, serde_json::from_value(answer)?),
        (StatusCode::OK, unchanged)
    );
    // removed, nothing signs a delivery, and removing it again says there was none
    for was_set in [true, false] {
        let (status, removed): (_, PushSecret) = ax
            .client
            .send::<(), _>(reqwest::Method::DELETE, &paths::push_secret("up"), None)
            .await?;
        assert_eq!(
            (status, removed),
            (StatusCode::OK, PushSecret::Removed { was_set })
        );
    }
    let (status, _) = deliver(&ax, "up", github(&renewed, &body), &body).await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // a local project has no webhook, and a project that isn't there no secret
    let local = paths::push_secret(&ax.plan.project);
    let (status, answer): (_, PushSecret) = ax
        .client
        .send::<(), _>(reqwest::Method::PUT, &local, None)
        .await?;
    assert_eq!(
        (status, answer),
        (StatusCode::UNPROCESSABLE_ENTITY, PushSecret::Local)
    );
    let (status, error): (_, ApiError) = ax
        .client
        .send::<(), _>(reqwest::Method::PUT, &paths::push_secret("nowhere"), None)
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotRegistered)
    );
    Ok(())
}

/// Registering a remote project answers with its status: a bad URL or request is refused, a
/// remote that can't be fetched is its failure and leaves no clone, a repo or name taken is a
/// conflict, and a clone of its repo finds it by its remotes
///
/// # Arguments
///
/// * `ax` - The served service
pub async fn remote_registrations_answer_with_their_status<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a repo published to a bare remote
    let (bare, checkout) = git::published(&ax.dir.join("up"), &[("README.md", "# Up\n")])?;
    let url = format!("file://{}", bare.display());
    let clones = ax.dir.join("clones");
    let count = |dir: &std::path::Path| std::fs::read_dir(dir).map(|dir| dir.count()).unwrap_or(0);
    // a URL that leaks a secret, runs a command or is relative, a bad branch, or a request
    // naming both a repo and a remote or neither, is a bad request
    let mut both = NewProject::dir("both", ax.repo.clone());
    both.remote = NewProject::remote("both", url.clone(), None).remote;
    let neither = NewProject {
        name: "neither".to_string(),
        repo: None,
        remote: None,
    };
    let bad = [
        NewProject::remote("leak", "https://ada:hunter2@example.com/up.git", None),
        NewProject::remote("token", "https://ghp_token@example.com/up.git", None),
        NewProject::remote("ext", "ext::sh -c touch% /tmp/pwned", None),
        NewProject::remote("rel", "../up.git", None),
        NewProject::remote("branch", url.clone(), Some("-x".to_string())),
        both,
        neither,
    ];
    for new in bad {
        let (status, error): (_, ApiError) = ax.client.post(paths::PROJECTS, &new).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::BAD_REQUEST, ErrorCode::BadRequest),
            "{}: {}",
            new.name,
            error.message
        );
        assert!(
            !error.message.contains("hunter2") && !error.message.contains("ghp_token"),
            "{}",
            error.message
        );
    }
    // a remote that can't be reached, or a branch it doesn't have, is the remote's failure
    let nowhere = format!("file://{}", ax.dir.join("nowhere.git").display());
    let unfetched = [
        NewProject::remote("gone", nowhere, None),
        NewProject::remote("nobranch", url.clone(), Some("nope".to_string())),
    ];
    for new in unfetched {
        let (status, error): (_, ApiError) = ax.client.post(paths::PROJECTS, &new).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::BAD_GATEWAY, ErrorCode::FetchFailed),
            "{}: {}",
            new.name,
            error.message
        );
    }
    // and leaves no clone behind
    assert_eq!(count(&clones), 0, "a failed registration left a clone");
    // registered once, the same repo by another spelling is taken, and so is its name
    let new = NewProject::remote("up", url.clone(), None);
    let (status, added): (_, AddedProject) = ax.client.post(paths::PROJECTS, &new).await?;
    assert_eq!(status, StatusCode::CREATED, "{added:?}");
    let spelled = format!("{}/", bare.display());
    let again = NewProject::remote("again", spelled, None);
    let (status, taken): (_, AddedProject) = ax.client.post(paths::PROJECTS, &again).await?;
    let expected = AddedProject::RepoTaken {
        project: "up".to_string(),
    };
    assert_eq!((status, taken), (StatusCode::CONFLICT, expected));
    let (other, _) = git::published(&ax.dir.join("other"), &[("README.md", "# Other\n")])?;
    let renamed = NewProject::remote("up", format!("file://{}", other.display()), None);
    let (status, taken): (_, AddedProject) = ax.client.post(paths::PROJECTS, &renamed).await?;
    assert_eq!(
        (status, taken),
        (StatusCode::CONFLICT, AddedProject::NameTaken)
    );
    // only the one registered keeps a clone
    assert_eq!(count(&clones), 1, "a refused registration left a clone");
    // a local project has nothing to fetch, and a project that isn't registered isn't found
    let (status, local): (_, Fetched) = ax.client.post(&paths::fetch("reef"), &()).await?;
    assert_eq!(
        (status, local),
        (StatusCode::UNPROCESSABLE_ENTITY, Fetched::Local)
    );
    let (status, error): (_, ApiError) = ax.client.post(&paths::fetch("missing"), &()).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotRegistered)
    );
    // a clone of its repo finds it, by any spelling of its remote, from a directory on the
    // service's host or from one that isn't
    let here = checkout.to_str().expect("the checkout is a utf-8 path");
    let remotes = [bare.display().to_string()];
    let (status, found): (_, Project) = ax.client.get(&paths::find_project(here, &remotes)).await?;
    assert_eq!((status, found.name.as_str()), (StatusCode::OK, "up"));
    let bare_name = url
        .strip_suffix(".git")
        .expect("the remote is a `.git` repo");
    let elsewhere = [
        format!("{bare_name}/"),
        "https://example.com/other".to_string(),
    ];
    let (status, found): (_, Project) = ax
        .client
        .get(&paths::find_project("/on/another/host", &elsewhere[..1]))
        .await?;
    assert_eq!((status, found.name.as_str()), (StatusCode::OK, "up"));
    // and a remote no project was registered by finds none, where a relative dir is refused
    let (status, error): (_, ApiError) = ax
        .client
        .get(&paths::find_project("/on/another/host", &elsewhere[1..]))
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotFound)
    );
    let (status, error): (_, ApiError) = ax
        .client
        .get(&paths::find_project("some/dir", &remotes))
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    Ok(())
}

/// A history route pages by the cursor its page names, and refuses a cursor no page named, or a
/// limit that isn't a number, as a bad request
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn a_bad_cursor_is_refused<B: Backend + 'static>(ax: Ax<B>) -> anyhow::Result<()> {
    // C1 added and edited twice, so its history is three edits
    let nodes = paths::nodes(&ax.plan);
    let mut c1 = work("C1", &[], 0);
    for read in [None, Some(1), Some(2)] {
        c1.body = format!("# C1\n\nAs of {read:?}.\n");
        let (status, _): (_, Checked) = ax.client.post(&nodes, &one(c1.clone(), read)).await?;
        assert_eq!(status, StatusCode::OK);
    }
    // two a page, the newest first, then the one left, past the first page's cursor
    let node = ax.plan.node("C1")?;
    let history = paths::node_history(&node);
    let (status, first): (_, HistoryPage) = ax.client.get(&format!("{history}?limit=2")).await?;
    assert_eq!(status, StatusCode::OK);
    let versions = |page: &HistoryPage| -> Vec<Option<u64>> {
        page.edits.iter().map(|logged| logged.version).collect()
    };
    assert_eq!(versions(&first), vec![Some(3), Some(2)]);
    let older = first.older.clone().expect("an older edit is kept");
    let next = format!("{}&limit=2", paths::history_page(&history, Some(&older)));
    let (status, last): (_, HistoryPage) = ax.client.get(&next).await?;
    assert_eq!(
        (status, versions(&last), last.older),
        (StatusCode::OK, vec![Some(1)], None)
    );
    // a cursor no page named is refused on each history's route, saying where one comes from
    let routes = [
        history.clone(),
        paths::page_history(&ax.plan, "design/a.md"),
        paths::queue_history(&ax.plan.project),
    ];
    for route in &routes {
        for bad in ["nope", "00000000000000000001", "1.2", &format!("{older}0")] {
            let path = paths::history_page(route, Some(bad));
            let (status, error): (_, ApiError) = ax.client.get(&path).await?;
            assert_eq!(
                (status, error.code),
                (StatusCode::BAD_REQUEST, ErrorCode::BadRequest),
                "{path}"
            );
            assert!(
                error.message.contains("no history's cursor"),
                "{}",
                error.message
            );
        }
        // and so is a limit that isn't a number
        let (status, error): (_, ApiError) = ax.client.get(&format!("{route}?limit=many")).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::BAD_REQUEST, ErrorCode::BadRequest),
            "{route}"
        );
    }
    Ok(())
}

/// A plan's activity is served a page of writes at a time, newest first, each with what it
/// changed of each node, past a cursor a page named and no further than its limit, and a cursor
/// no page named or a plan not listed is refused
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn a_plans_activity_is_served<B: Backend + 'static>(ax: Ax<B>) -> anyhow::Result<()> {
    // a plan never written answers no write
    let activity = paths::plan_activity(&ax.plan);
    let (status, empty): (_, ActivityPage) = ax.client.get(&activity).await?;
    assert_eq!((status, empty), (StatusCode::OK, ActivityPage::default()));
    // C1 and C2 added in one write, then C1 edited twice
    let nodes = paths::nodes(&ax.plan);
    let both = Puts::new(vec![
        NodePut::new(work("C1", &[], 0), None),
        NodePut::new(work("C2", &[], 1), None),
    ]);
    let (status, _): (_, Checked) = ax.client.post(&nodes, &both).await?;
    assert_eq!(status, StatusCode::OK);
    let mut c1 = work("C1", &[], 0);
    for read in [1, 2] {
        c1.body = format!("# C1\n\nAs of {read}.\n");
        let (status, _): (_, Checked) =
            ax.client.post(&nodes, &one(c1.clone(), Some(read))).await?;
        assert_eq!(status, StatusCode::OK);
    }
    // two a page, the newest first, each naming the node and the version it left
    let (status, first): (_, ActivityPage) = ax.client.get(&format!("{activity}?limit=2")).await?;
    assert_eq!(status, StatusCode::OK);
    let told = |page: &ActivityPage| -> Vec<Vec<(String, Option<u64>)>> {
        page.writes
            .iter()
            .map(|wrote| {
                wrote
                    .nodes
                    .iter()
                    .map(|touched| (touched.name.clone(), touched.version))
                    .collect()
            })
            .collect()
    };
    let c1_at = |version| vec![("C1".to_string(), Some(version))];
    assert_eq!(told(&first), vec![c1_at(3), c1_at(2)]);
    assert_eq!(first.writes[0].nodes[0].edits, vec![Edited::Body]);
    // then, past its cursor, the write that added both, naming no cursor
    let older = first.older.clone().expect("an older write is kept");
    let next = format!("{}&limit=2", paths::history_page(&activity, Some(&older)));
    let (status, last): (_, ActivityPage) = ax.client.get(&next).await?;
    assert_eq!(status, StatusCode::OK);
    let added = vec![("C1".to_string(), Some(1)), ("C2".to_string(), Some(1))];
    assert_eq!((told(&last), last.older), (vec![added], None));
    // a cursor no page named is refused, saying where one comes from
    let path = paths::history_page(&activity, Some("nope"));
    let (status, error): (_, ApiError) = ax.client.get(&path).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    assert!(
        error.message.contains("no history's cursor"),
        "{}",
        error.message
    );
    // and so is a plan that isn't listed
    let unlisted = PlanName::new("reef", "missing")?;
    let (status, error): (_, ApiError) = ax.client.get(&paths::plan_activity(&unlisted)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    Ok(())
}

/// A plan's activity counts are served a cell a day, or a cell an hour, in the time zone asked,
/// each counting the node changes of the writes its span holds, and a zone, a window or a plan
/// that can't be counted is refused
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn a_plans_activity_counts_are_served<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a day and an hour, in milliseconds
    const DAY: u64 = 24 * 60 * 60 * 1000;
    const HOUR: u64 = 60 * 60 * 1000;
    // a plan never written counts nothing over 53 weeks from a Sunday, in UTC
    let counts = paths::plan_activity_counts(&ax.plan);
    let (status, empty): (_, ActivityCounts) = ax.client.get(&counts).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((empty.by, empty.tz.as_str()), (CountBy::Day, "UTC"));
    assert!(
        (365..=371).contains(&empty.cells.len()),
        "{}",
        empty.cells.len()
    );
    assert_eq!(empty.cells[0].weekday, 0);
    assert!(empty.cells.iter().all(|cell| cell.count == 0));
    // C1 and C2 added in one write, then C1 edited twice: four node changes
    let nodes = paths::nodes(&ax.plan);
    let both = Puts::new(vec![
        NodePut::new(work("C1", &[], 0), None),
        NodePut::new(work("C2", &[], 1), None),
    ]);
    let (status, _): (_, Checked) = ax.client.post(&nodes, &both).await?;
    assert_eq!(status, StatusCode::OK);
    let mut c1 = work("C1", &[], 0);
    for read in [1, 2] {
        c1.body = format!("# C1\n\nAs of {read}.\n");
        let (status, _): (_, Checked) =
            ax.client.post(&nodes, &one(c1.clone(), Some(read))).await?;
        assert_eq!(status, StatusCode::OK);
    }
    // when each write was made, and how many nodes it changed
    let (_, activity): (_, ActivityPage) = ax.client.get(&paths::plan_activity(&ax.plan)).await?;
    let writes: Vec<(u64, u64)> = activity
        .writes
        .iter()
        .map(|wrote| (wrote.at, wrote.nodes.len() as u64))
        .collect();
    assert_eq!(writes.iter().map(|(_, n)| n).sum::<u64>(), 4);
    // in UTC and in Kolkata, half an hour off any whole hour, by day and by hour
    for (tz, offset) in [("UTC", 0), ("Asia/Kolkata", 5 * HOUR + 30 * 60 * 1000)] {
        for (by, unit) in [(CountBy::Day, DAY), (CountBy::Hour, HOUR)] {
            let path = format!("{counts}?by={}&tz={tz}", by.as_str());
            let (status, answer): (_, ActivityCounts) = ax.client.get(&path).await?;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!((answer.by, answer.tz.as_str()), (by, tz), "{path}");
            let cells = &answer.cells;
            // each cell starts on the zone's own day or hour, where the one before it ends,
            // the last on today's last
            assert!(
                cells.iter().all(|cell| (cell.start + offset) % unit == 0),
                "{path}"
            );
            assert!(
                cells.windows(2).all(|pair| pair[0].end == pair[1].start),
                "{path}"
            );
            let last = cells.last().expect("a last cell");
            assert_eq!(last.day, answer.to, "{path}");
            let per_day = (DAY / unit) as usize;
            let today = &cells[cells.len() - per_day];
            assert!(today.start <= answer.now && answer.now < last.end, "{path}");
            // each write counted in the cell its local day or hour is, and nowhere else
            let first = (cells[0].start + offset) / unit;
            let mut expected = vec![0; cells.len()];
            for (at, count) in &writes {
                let index = ((at + offset) / unit - first) as usize;
                expected[index] += count;
            }
            let counted: Vec<u64> = cells.iter().map(|cell| cell.count).collect();
            assert_eq!(counted, expected, "{path}");
            // and a window of today alone, named by its day, holds today's cells
            let today = format!("{path}&from={}&to={}", answer.to, answer.to);
            let (status, alone): (_, ActivityCounts) = ax.client.get(&today).await?;
            assert_eq!(status, StatusCode::OK, "{today}");
            let tail = &cells[cells.len() - alone.cells.len()..];
            assert_eq!(alone.cells, tail, "{today}");
        }
    }
    // a zone reef doesn't know and a window past its cap are refused, saying why
    for (query, says) in [
        ("tz=Mars/Olympus", "no time zone"),
        ("by=hour&from=2026-01-01&to=2026-12-31", "at most"),
        ("from=2026-02-01&to=2026-01-01", "before its first"),
    ] {
        let path = format!("{counts}?{query}");
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::BAD_REQUEST, ErrorCode::BadRequest),
            "{path}"
        );
        assert!(error.message.contains(says), "{}", error.message);
    }
    // and so is a plan that isn't listed
    let unlisted = PlanName::new("reef", "missing")?;
    let path = paths::plan_activity_counts(&unlisted);
    let (status, error): (_, ApiError) = ax.client.get(&path).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    Ok(())
}

/// The ids of a [`Worked`]'s added and done nodes, each as the plan lists them
///
/// # Arguments
///
/// * `worked` - What the route answered
fn worked_ids(worked: &Worked) -> (Vec<&str>, Vec<&str>) {
    let added = worked.added.iter().map(String::as_str).collect();
    let done = worked.done.iter().map(String::as_str).collect();
    (added, done)
}

/// A plan's nodes a user added, and those they took to done, within a span of days are served
/// from its writes: a write Claude made for the user is theirs, a node set back since isn't
/// done, and a span is read in the zone it is named in (C183)
///
/// # Arguments
///
/// * `ax` - The served service, signed in as its tester
pub async fn a_plans_worked_nodes_are_served<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // ada, a user beside the tester, writing through Claude
    let (status, added): (_, UserAdded) = ax
        .client
        .post(paths::USERS, &new_user("ada", false))
        .await?;
    assert_eq!(status, StatusCode::CREATED, "{added:?}");
    let ada = signed_in(&ax, "ada").await?.as_claude();
    // the tester adds C1 and C2
    let nodes = paths::nodes(&ax.plan);
    let both = Puts::new(vec![
        NodePut::new(work("C1", &[], 0), None),
        NodePut::new(work("C2", &[], 1), None),
    ]);
    let (status, _): (_, Checked) = ax.client.post(&nodes, &both).await?;
    assert_eq!(status, StatusCode::OK);
    // Claude, for ada, adds C3 and takes C1 to done
    let (status, _): (_, Checked) = ada.post(&nodes, &one(work("C3", &[], 2), None)).await?;
    assert_eq!(status, StatusCode::OK);
    let with = |id: &str, order: u64, status: Option<Status>| {
        let mut node = work(id, &[], order);
        node.spec.status = status;
        node
    };
    let c1_done = one(with("C1", 0, Some(Status::Done)), Some(1));
    let (status, _): (_, Checked) = ada.post(&nodes, &c1_done).await?;
    assert_eq!(status, StatusCode::OK);
    // the tester takes C2 to done, then sets it back
    for (status, read) in [(Some(Status::Done), 1), (None, 2)] {
        let c2 = one(with("C2", 1, status), Some(read));
        let (answer, _): (_, Checked) = ax.client.post(&nodes, &c2).await?;
        assert_eq!(answer, StatusCode::OK);
    }
    // today and yesterday in UTC, as the server's counts name them
    let (_, counts): (_, ActivityCounts) = ax
        .client
        .get(&paths::plan_activity_counts(&ax.plan))
        .await?;
    let today = counts.to.clone();
    let yesterday = counts.cells[counts.cells.len() - 2].day.clone();
    // and today fourteen hours ahead, which is tomorrow in UTC for ten hours of each day
    let ahead = format!(
        "{}?tz=Pacific/Kiritimati",
        paths::plan_activity_counts(&ax.plan)
    );
    let (_, counts): (_, ActivityCounts) = ax.client.get(&ahead).await?;
    let kiritimati = counts.to;
    // each user's, everyone's, and a day's, alone or with a user's
    let worked = paths::plan_activity_nodes(&ax.plan);
    for (query, added, done) in [
        ("user=ada".to_string(), vec!["C3"], vec!["C1"]),
        (format!("user={TESTER}"), vec!["C1", "C2"], vec![]),
        ("user=cy".to_string(), vec![], vec![]),
        (String::new(), vec!["C1", "C2", "C3"], vec!["C1"]),
        (
            format!("from={today}&to={today}"),
            vec!["C1", "C2", "C3"],
            vec!["C1"],
        ),
        (format!("from={yesterday}&to={yesterday}"), vec![], vec![]),
        (format!("user=ada&from={today}"), vec!["C3"], vec!["C1"]),
        (format!("user=ada&to={yesterday}"), vec![], vec![]),
        (
            format!("user=ada&tz=Pacific/Kiritimati&from={kiritimati}&to={kiritimati}"),
            vec!["C3"],
            vec!["C1"],
        ),
    ] {
        let path = format!("{worked}?{query}");
        let (status, answer): (_, Worked) = ax.client.get(&path).await?;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(worked_ids(&answer), (added, done), "{path}");
    }
    // a zone reef doesn't know, a day that isn't one and a span backwards are refused
    for (query, says) in [
        ("tz=Mars/Olympus", "no time zone"),
        ("from=2026-13-01", "isn't a day"),
        ("from=2026-02-01&to=2026-01-01", "before its first"),
    ] {
        let path = format!("{worked}?{query}");
        let (status, error): (_, ApiError) = ax.client.get(&path).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::BAD_REQUEST, ErrorCode::BadRequest),
            "{path}"
        );
        assert!(error.message.contains(says), "{}", error.message);
    }
    // and so is a plan that isn't listed
    let unlisted = PlanName::new("reef", "missing")?;
    let path = paths::plan_activity_nodes(&unlisted);
    let (status, error): (_, ApiError) = ax.client.get(&path).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    Ok(())
}

/// A node that links one doc, saying why and what
///
/// # Arguments
///
/// * `id` - The node's id
/// * `doc` - The doc it links, from the repo's root
fn linking(id: &str, doc: &str) -> NodeWrite {
    let mut node = work(id, &[], 0);
    node.spec.docs = vec![doc.to_string()];
    node
}

/// Sets the branch a plan follows through the route, answering its status and outcome
///
/// # Arguments
///
/// * `ax` - The served service
/// * `plan` - The plan's full name
/// * `branch` - The branch to follow, or `None` for its project's own
async fn follow<B: Backend + 'static>(
    ax: &Ax<B>,
    plan: &PlanName,
    branch: Option<&str>,
) -> anyhow::Result<(StatusCode, Branched)> {
    let request = PlanBranch {
        branch: branch.map(str::to_string),
    };
    ax.client.put(&paths::plan_branch(plan), &request).await
}

/// Two plans of one remote project follow two branches: each links a doc only its own branch
/// holds, a push to one branch moves only the plan that follows it once fetched, and only that
/// plan's followers hear of the fetch
///
/// # Arguments
///
/// * `ax` - The served service
pub async fn two_plans_follow_two_branches_of_one_remote<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a repo published to a bare remote, `main` holding one doc, and `b2` another in its place
    let main_doc = "# Main\n\n## Only main\n\nMain's words.\n";
    let (bare, checkout) = git::published(&ax.dir.join("two"), &[("docs/main.md", main_doc)])?;
    let main_tip = git::run(&checkout, &["rev-parse", "HEAD"])?;
    git::run(&checkout, &["checkout", "-q", "-b", "b2"])?;
    git::run(&checkout, &["rm", "-q", "docs/main.md"])?;
    let b2_doc = "# B2\n\n## Only b2\n\nB2's words.\n";
    git::write(&checkout, "docs/b2.md", b2_doc)?;
    git::run(&checkout, &["add", "docs/b2.md"])?;
    git::run(&checkout, &["commit", "-q", "-m", "b2's doc"])?;
    let b2_first = git::run(&checkout, &["rev-parse", "HEAD"])?;
    git::run(&checkout, &["push", "-q", "origin", "b2"])?;
    // registered by its URL, its default branch `main`, with two plans, `p2` following `b2`
    let url = format!("file://{}", bare.display());
    let new = NewProject::remote("two", url, None);
    let (status, added): (_, AddedProject) = ax.client.post(paths::PROJECTS, &new).await?;
    assert_eq!(status, StatusCode::CREATED, "{added:?}");
    for name in ["p1", "p2"] {
        let (_, _): (_, AddedPlan) = ax
            .client
            .post(&paths::plans("two"), &NewPlan::new(name))
            .await?;
    }
    let p1 = PlanName::new("two", "p1")?;
    let p2 = PlanName::new("two", "p2")?;
    let (status, branched) = follow(&ax, &p2, Some("b2")).await?;
    assert_eq!(status, StatusCode::OK, "{branched:?}");
    let Branched::Applied { plan, changed, .. } = branched else {
        anyhow::bail!("following `b2`: {branched:?}");
    };
    assert!(changed);
    assert_eq!(plan.branch.as_deref(), Some("b2"));
    // each plan's listing names what it follows, and the remote where `b2` was fetched
    let (_, plans): (_, Vec<PlanInfo>) = ax.client.get(&paths::plans("two")).await?;
    let follows: Vec<(&str, Option<&str>)> = plans
        .iter()
        .map(|info| (info.name.plan.as_str(), info.branch.as_deref()))
        .collect();
    assert_eq!(follows, vec![("p1", None), ("p2", Some("b2"))]);
    let (_, projects): (_, Vec<Project>) = ax.client.get(paths::PROJECTS).await?;
    let remote = projects
        .into_iter()
        .find(|project| project.name == "two")
        .and_then(|project| project.remote)
        .expect("the remote project names its remote");
    assert_eq!(remote.commit_of(Some("b2")), Some(b2_first.as_str()));
    assert_eq!(remote.commit_of(None), Some(main_tip.as_str()));
    // each plan links the doc only its own branch holds, and refuses the other's
    let puts = [
        (&p1, "A", "docs/main.md#only-main", StatusCode::OK),
        (
            &p1,
            "B",
            "docs/b2.md#only-b2",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (&p2, "B", "docs/b2.md#only-b2", StatusCode::OK),
        (
            &p2,
            "A",
            "docs/main.md#only-main",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ];
    for (plan, id, doc, expected) in puts {
        let (status, checked): (_, Checked) = ax
            .client
            .post(&paths::nodes(plan), &one(linking(id, doc), None))
            .await?;
        assert_eq!(status, expected, "{plan} linking {doc}: {checked:?}");
    }
    // and each plan's doc page is its own branch's
    let html = ax
        .client
        .open(&format!("{}docs/b2.html", paths::docs(&p2)))
        .await?
        .text()
        .await?;
    assert!(html.contains("B2's words"), "{html}");
    let response = ax
        .client
        .open(&format!("{}docs/b2.html", paths::docs(&p1)))
        .await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    // a follower of each plan
    let mut p1_events = Events::new(
        ax.client
            .open(&paths::changes(Some("two"), Some("p1")))
            .await?,
    );
    let mut p2_events = Events::new(
        ax.client
            .open(&paths::changes(Some("two"), Some("p2")))
            .await?,
    );
    // a push to `b2` alone is unseen until a fetch, which moves `b2` and leaves `main`
    let later = "# B2\n\n## Only b2\n\nB2's words.\n\n## Later\n\nPushed after.\n";
    let b2_tip = git::commit(&checkout, "docs/b2.md", later, "later")?;
    git::run(&checkout, &["push", "-q", "origin", "b2"])?;
    let (status, fetched): (_, Fetched) = ax.client.post(&paths::fetch("two"), &()).await?;
    let expected = Fetched::Unchanged {
        commit: main_tip.clone(),
        branches: vec![BranchFetched::Moved {
            branch: "b2".to_string(),
            from: Some(b2_first),
            to: b2_tip.clone(),
        }],
    };
    assert_eq!((status, fetched), (StatusCode::OK, expected));
    // only `p2`'s follower hears of it, naming the branch and the plan that follows it
    let event = p2_events.next().await?.expect("the stream sent the fetch");
    assert_eq!(event.event, "project-fetched");
    let change: Change = serde_json::from_str(&event.data)?;
    let expected = Change::ProjectFetched {
        project: "two".to_string(),
        commit: b2_tip,
        branch: Some("b2".to_string()),
        plans: Some(vec!["p2".to_string()]),
    };
    assert_eq!(change, expected);
    // `p1`'s next change is its own put, the fetch never sent to it
    let (status, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&p1), &one(work("C", &[], 1), None))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let event = p1_events.next().await?.expect("the stream sent the put");
    assert_eq!(event.event, "nodes-put");
    // and `p2` links the section pushed since
    let (status, checked): (_, Checked) = ax
        .client
        .post(
            &paths::nodes(&p2),
            &one(linking("D", "docs/b2.md#later"), None),
        )
        .await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    Ok(())
}

/// A local project's plan that follows a branch reads that branch's tip while another is
/// checked out, and a worktree's files as they stand once one has the branch checked out
///
/// # Arguments
///
/// * `ax` - The served service, its project `reef` a local repo
pub async fn a_local_plan_reads_its_branch_where_it_is_checked_out_or_at_its_tip<
    B: Backend + 'static,
>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // the project's repo: its checked-out branch holds one doc, and `b2` another in its place
    let repo = ax.repo.clone();
    let here = "# Here\n\n## Only here\n\nHere's words.\n";
    git::write(&repo, "docs/here.md", here)?;
    git::run(&repo, &["add", "docs/here.md"])?;
    git::run(&repo, &["commit", "-q", "-m", "here"])?;
    git::run(&repo, &["checkout", "-q", "-b", "b2"])?;
    git::run(&repo, &["rm", "-q", "docs/here.md"])?;
    git::write(&repo, "docs/b2.md", "# B2\n\n## Only b2\n\nB2's words.\n")?;
    git::run(&repo, &["add", "docs/b2.md"])?;
    git::run(&repo, &["commit", "-q", "-m", "b2"])?;
    git::run(&repo, &["checkout", "-q", "-"])?;
    // a plan that follows `b2`, which no worktree has checked out
    let (_, _): (_, AddedPlan) = ax
        .client
        .post(&paths::plans("reef"), &NewPlan::new("side"))
        .await?;
    let side = PlanName::new("reef", "side")?;
    let (status, branched) = follow(&ax, &side, Some("b2")).await?;
    assert_eq!(status, StatusCode::OK, "{branched:?}");
    // it links `b2`'s doc, at its tip, and not the working tree's, which `central` reads
    let puts = [
        (&side, "A", "docs/b2.md#only-b2", StatusCode::OK),
        (
            &side,
            "B",
            "docs/here.md#only-here",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (&ax.plan, "B", "docs/here.md#only-here", StatusCode::OK),
        (
            &ax.plan,
            "A",
            "docs/b2.md#only-b2",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ];
    for (plan, id, doc, expected) in puts {
        let (status, checked): (_, Checked) = ax
            .client
            .post(&paths::nodes(plan), &one(linking(id, doc), None))
            .await?;
        assert_eq!(status, expected, "{plan} linking {doc}: {checked:?}");
    }
    // once a linked worktree has `b2` checked out, its files are read as they stand
    let linked = ax.dir.join("b2-linked");
    let linked_path = linked.to_str().expect("a utf-8 path");
    git::run(&repo, &["worktree", "add", "-q", linked_path, "b2"])?;
    git::write(
        &linked,
        "docs/draft.md",
        "# Draft\n\n## Not yet committed\n\nWords.\n",
    )?;
    let (status, checked): (_, Checked) = ax
        .client
        .post(
            &paths::nodes(&side),
            &one(linking("C", "docs/draft.md#not-yet-committed"), None),
        )
        .await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    Ok(())
}

/// A branch change that would break a plan's links is refused and changes nothing, as is a
/// branch the repo hasn't, a name git can't keep, and a plan that isn't listed
///
/// # Arguments
///
/// * `ax` - The served service, its project `reef` a local repo
pub async fn a_branch_change_that_breaks_a_link_is_refused<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // the working tree holds a doc that branch `old`, made before it, lacks
    let repo = ax.repo.clone();
    git::run(&repo, &["branch", "old"])?;
    let current = git::run(&repo, &["branch", "--show-current"])?;
    git::write(&repo, "docs/here.md", "# Here\n\n## Only here\n\nWords.\n")?;
    git::run(&repo, &["add", "docs/here.md"])?;
    git::run(&repo, &["commit", "-q", "-m", "here"])?;
    // `central` links it
    let (status, checked): (_, Checked) = ax
        .client
        .post(
            &paths::nodes(&ax.plan),
            &one(linking("A", "docs/here.md#only-here"), None),
        )
        .await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    // so it can't follow `old`, which says why, and it follows what it did
    let (status, branched) = follow(&ax, &ax.plan, Some("old")).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let Branched::Refused(problems) = branched else {
        anyhow::bail!("following `old`: {branched:?}");
    };
    assert!(
        problems
            .iter()
            .any(|problem| problem.to_string().contains("docs/here.md")),
        "{problems:?}"
    );
    let (_, info): (_, PlanInfo) = ax.client.get(&paths::plan(&ax.plan)).await?;
    assert_eq!(info.branch, None);
    // a branch the repo hasn't is no branch, and a name git can't keep is a bad request
    let (status, branched) = follow(&ax, &ax.plan, Some("nope")).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        matches!(&branched, Branched::NoBranch { branch, .. } if branch == "nope"),
        "{branched:?}"
    );
    let request = PlanBranch {
        branch: Some("-x".to_string()),
    };
    let (status, error): (_, ApiError) = ax
        .client
        .put(&paths::plan_branch(&ax.plan), &request)
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    // and a plan that isn't listed says so
    let ghost = PlanName::new("reef", "ghost")?;
    let (status, error): (_, ApiError) = ax
        .client
        .put(&paths::plan_branch(&ghost), &PlanBranch { branch: None })
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    // following the branch the working tree has checked out reads the working tree, so it holds
    let (status, branched) = follow(&ax, &ax.plan, Some(&current)).await?;
    assert_eq!(status, StatusCode::OK, "{branched:?}");
    assert!(
        matches!(&branched, Branched::Applied { changed: true, .. }),
        "{branched:?}"
    );
    // and setting it again changes nothing
    let (status, branched) = follow(&ax, &ax.plan, Some(&current)).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(
        matches!(&branched, Branched::Applied { changed: false, .. }),
        "{branched:?}"
    );
    Ok(())
}

/// Each plan's queue keeps its own entries and history: its routes list its entries alone and
/// the edits of its own, the project's spans both, a node beside another plan's entry is a bad
/// request, and a queue's change reaches its own plan's followers alone
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn each_plans_queue_keeps_its_own_history<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // `central` holding A and B, and `other` beside it holding X
    let other = PlanName::new("reef", "other")?;
    let (_, _): (_, AddedPlan) = ax
        .client
        .post(&paths::plans("reef"), &NewPlan::new("other"))
        .await?;
    for (plan, id) in [(&ax.plan, "A"), (&ax.plan, "B"), (&other, "X")] {
        let (status, _): (_, Checked) = ax
            .client
            .post(&paths::nodes(plan), &one(work(id, &[], 0), None))
            .await?;
        assert_eq!(status, StatusCode::OK);
    }
    // a follower of `central`, then an entry queued in each plan
    let mut events = Events::new(
        ax.client
            .open(&paths::changes(Some("reef"), Some("central")))
            .await?,
    );
    for node in [other.node("X")?, ax.plan.node("A")?] {
        let edit = QueueEdit::Add {
            node,
            at: Place::Bottom,
        };
        let (status, _): (_, Queued) = ax.client.post(&paths::queue("reef"), &edit).await?;
        assert_eq!(status, StatusCode::OK);
    }
    // `central`'s follower hears its own queue's change, and not `other`'s before it
    let event = events
        .next()
        .await?
        .expect("the stream sent the queue's change");
    assert_eq!(event.event, "queue-changed");
    let change: Change = serde_json::from_str(&event.data)?;
    assert_eq!(
        change,
        Change::QueueChanged {
            project: "reef".to_string(),
            plan: Some(ax.plan.clone()),
        }
    );
    // each plan's queue lists its own entry alone, and the project's both
    let names = |listing: &QueueListing| -> Vec<String> {
        listing
            .entries
            .iter()
            .map(|listed| listed.entry.node.to_string())
            .collect()
    };
    let (_, central): (_, QueueListing) = ax.client.get(&paths::plan_queue(&ax.plan)).await?;
    assert_eq!(names(&central), ["reef/central/A"]);
    assert_eq!(central.plans, std::slice::from_ref(&ax.plan));
    let (_, theirs): (_, QueueListing) = ax.client.get(&paths::plan_queue(&other)).await?;
    assert_eq!(names(&theirs), ["reef/other/X"]);
    let (_, all): (_, QueueListing) = ax.client.get(&paths::queue("reef")).await?;
    assert_eq!(names(&all), ["reef/other/X", "reef/central/A"]);
    // and so does each plan's history, while the project's spans both
    let edits = |page: &HistoryPage| page.edits.len();
    let (_, mine): (_, HistoryPage) = ax.client.get(&paths::plan_queue_history(&ax.plan)).await?;
    assert_eq!(edits(&mine), 1, "{mine:?}");
    let (_, theirs): (_, HistoryPage) = ax.client.get(&paths::plan_queue_history(&other)).await?;
    assert_eq!(edits(&theirs), 1, "{theirs:?}");
    let (_, project): (_, HistoryPage) = ax.client.get(&paths::queue_history("reef")).await?;
    assert_eq!(edits(&project), 2, "{project:?}");
    // a node placed beside another plan's entry is a bad request
    let beside = QueueEdit::Add {
        node: ax.plan.node("B")?,
        at: Place::Before(other.node("X")?),
    };
    let (status, error): (_, ApiError) = ax.client.post(&paths::queue("reef"), &beside).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest),
        "{}",
        error.message
    );
    // and a plan that isn't listed has no queue
    let ghost = PlanName::new("reef", "ghost")?;
    let (status, error): (_, ApiError) = ax.client.get(&paths::plan_queue(&ghost)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    Ok(())
}

/// Names a plan's docs through the book's route, answering its status and outcome
///
/// # Arguments
///
/// * `ax` - The served service
/// * `plan` - The plan's full name
/// * `docs` - The folder or summary to name, or `None` for none
async fn name_docs<B: Backend + 'static>(
    ax: &Ax<B>,
    plan: &PlanName,
    docs: Option<&str>,
) -> anyhow::Result<(StatusCode, DocsNamed)> {
    // build the request naming these docs, or none
    let request = PlanDocs {
        docs: docs.map(str::to_string),
    };
    // put it to the plan's book route and return the status and outcome it answers
    ax.client.put(&paths::book(plan), &request).await
}

/// Each chapter of a book as `title (path) -> page`, in order, depth first, a part as its title
///
/// # Arguments
///
/// * `book` - The book
fn chapters_of(book: &Book) -> Vec<String> {
    /// Adds each item's line
    ///
    /// # Arguments
    ///
    /// * `items` - The items
    /// * `out` - Where each line is added
    fn walk(items: &[BookItem], out: &mut Vec<String>) {
        // add a line for each item in the order the book lists them
        for item in items {
            match item {
                BookItem::Chapter(chapter) => {
                    // add the chapter's title, doc and page, using `-` for any it lacks
                    out.push(format!(
                        "{} ({}) -> {}",
                        chapter.title,
                        chapter.path.as_deref().unwrap_or("-"),
                        chapter.page.as_deref().unwrap_or("-")
                    ));
                    // then add the chapters nested under it
                    walk(&chapter.items, out);
                }
                // add a part as its title and a separator as a rule
                BookItem::Part { title } => out.push(format!("# {title}")),
                BookItem::Separator => out.push("---".to_string()),
            }
        }
    }
    // walk the book's items from the top and return every line found
    let mut out = Vec::new();
    walk(&book.items, &mut out);
    out
}

/// The book route answers a plan's docs as its tree of chapters: the repo's files with a page
/// lying over one and a page of its own beside them, each titled by its heading and with the
/// page it is served as, which opens as HTML; naming docs that aren't there is refused, and an
/// unlisted plan has no book (C122)
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn the_book_answers_a_plans_chapters<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // write a folder of docs with a section in it to the repo
    doc(
        &ax.repo,
        "docs/README.md",
        "# The docs\n\nWhat they are for.\n",
    )?;
    doc(&ax.repo, "docs/a.md", "# Repo A\n")?;
    doc(&ax.repo, "docs/b.md", "# Bee\n")?;
    doc(&ax.repo, "docs/guide/index.md", "# The guide\n")?;
    // put one page over a repo file and one beside them
    let pages = paths::pages(&ax.plan);
    for (path, text) in [("docs/a.md", "# Page A\n"), ("docs/c.md", "# Sea\n")] {
        // build the page's put without a version, since it is new
        let put = PageEdit::Put {
            page: PageWrite::new(path, text),
            read: None,
        };
        // post it and make sure the page is kept
        let (status, edited): (_, PageEdited) = ax.client.post(&pages, &put).await?;
        assert_eq!(status, StatusCode::OK, "{path}: {edited:?}");
    }
    // open the plan's change stream before naming its docs so the change is seen
    let mut events = Events::new(
        ax.client
            .open(&format!("{}?project=reef&plan=central", paths::CHANGES))
            .await?,
    );
    // name the folder as the plan's docs
    let (status, named) = name_docs(&ax, &ax.plan, Some("docs/")).await?;
    assert_eq!(status, StatusCode::OK, "{named:?}");
    // make sure it was applied and the answer names the folder without its trailing `/`
    let DocsNamed::Applied { plan, changed } = named else {
        anyhow::bail!("naming `docs/`: {named:?}");
    };
    assert!(changed);
    assert_eq!(plan.docs.as_deref(), Some("docs"));
    // make sure the plan's listing names the folder too
    let (_, info): (_, PlanInfo) = ax.client.get(&paths::plan(&ax.plan)).await?;
    assert_eq!(info.docs.as_deref(), Some("docs"));
    // make sure the change stream tells of the docs named
    let event = events.next().await?.expect("a change for the docs named");
    assert_eq!(event.event, "plan-docs-named");
    let change: Change = serde_json::from_str(&event.data)?;
    assert_eq!(
        change,
        Change::PlanDocsNamed {
            plan: ax.plan.clone(),
            docs: Some("docs".to_string()),
        }
    );
    // read the plan's book and make sure it was read from the folder
    let (status, book): (_, Book) = ax.client.get(&paths::book(&ax.plan)).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        book.from,
        BookFrom::Folder {
            path: "docs".to_string()
        }
    );
    // make sure each chapter is titled by its doc's heading, with the page laid over the file
    let served = paths::docs(&ax.plan);
    let want: Vec<String> = [
        ("The docs", "docs/README.md", "docs/index.html"),
        ("Page A", "docs/a.md", "docs/a.html"),
        ("Bee", "docs/b.md", "docs/b.html"),
        ("Sea", "docs/c.md", "docs/c.html"),
        ("The guide", "docs/guide/index.md", "docs/guide/index.html"),
    ]
    .into_iter()
    .map(|(title, path, page)| format!("{title} ({path}) -> {served}{page}"))
    .collect();
    assert_eq!(chapters_of(&book), want);
    // open each chapter's page and make sure it is served as HTML
    for chapter in book.chapters() {
        // get the page this chapter is served as
        let page = chapter
            .page
            .as_deref()
            .expect("every chapter here has a page");
        // open it and make sure it is there
        let response = ax.client.open(page).await?;
        assert_eq!(response.status(), StatusCode::OK, "{page}");
        // make sure its HTML holds the chapter's title, so the page's words win over the file's
        let html = response.text().await?;
        assert!(html.contains(&chapter.title), "{page}: {html}");
    }
    // try to name a folder that isn't there, which is refused
    let (status, named) = name_docs(&ax, &ax.plan, Some("gone")).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let DocsNamed::Refused(problems) = named else {
        anyhow::bail!("naming `gone`: {named:?}");
    };
    // make sure the refusal lists the missing folder as its only problem
    let said: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(said, ["the plan's docs: `gone/` isn't there"]);
    // make sure the plan still names the folder it named before
    let (_, info): (_, PlanInfo) = ax.client.get(&paths::plan(&ax.plan)).await?;
    assert_eq!(info.docs.as_deref(), Some("docs"));
    // make sure a plan that isn't listed has no book to read
    let ghost = PlanName::new("reef", "ghost")?;
    let (status, error): (_, ApiError) = ax.client.get(&paths::book(&ghost)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    // make sure it has no docs to name either
    let (status, error): (_, ApiError) = ax
        .client
        .put(&paths::book(&ghost), &PlanDocs { docs: None })
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotListed)
    );
    Ok(())
}

/// A plan that names no docs answers its root node, its first ungrouped node in written order,
/// then its pages by path under `Pages`, each with the page it is served as (C122)
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn a_plan_naming_no_docs_answers_its_root_and_pages<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // build a titled group, a member written before it, and ungrouped work written after it
    let mut group = work("G", &[], 1);
    group.spec.title = Some("G The plan".to_string());
    let mut member = work("C1", &[], 0);
    member.spec.group = Some("G".to_string());
    let after = work("R", &[], 2);
    // put all three in one batch and make sure it is kept
    let puts = Puts::new(
        [member, group, after]
            .into_iter()
            .map(|node| NodePut::new(node, None))
            .collect(),
    );
    let (status, checked): (_, Checked) = ax.client.post(&paths::nodes(&ax.plan), &puts).await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    // put two pages, one with no heading to title it
    let pages = paths::pages(&ax.plan);
    for (path, text) in [
        ("plan.md", "Words, no heading.\n"),
        ("design/app.md", "# The app\n"),
    ] {
        // build the page's put without a version, since it is new
        let put = PageEdit::Put {
            page: PageWrite::new(path, text),
            read: None,
        };
        // post it and make sure the page is kept
        let (status, _): (_, PageEdited) = ax.client.post(&pages, &put).await?;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
    // read the book of the plan, which names no docs
    let (status, book): (_, Book) = ax.client.get(&paths::book(&ax.plan)).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(book.from, BookFrom::Plan);
    // make sure it lists the root node with no page, then each page by path under `Pages`
    let served = paths::docs(&ax.plan);
    assert_eq!(
        chapters_of(&book),
        [
            "G The plan (-) -> -".to_string(),
            "# Pages".to_string(),
            format!("The app (design/app.md) -> {served}design/app.html"),
            format!("plan (plan.md) -> {served}plan.html"),
        ]
    );
    // make sure the first chapter is the group, since it is the first ungrouped node written
    let BookItem::Chapter(root) = &book.items[0] else {
        anyhow::bail!("the book opens with {:?}", book.items[0]);
    };
    assert_eq!(root.node.as_deref(), Some("G"));
    // open each chapter that has a page and make sure it is served
    for page in book
        .chapters()
        .iter()
        .filter_map(|chapter| chapter.page.as_deref())
    {
        let response = ax.client.open(page).await?;
        assert_eq!(response.status(), StatusCode::OK, "{page}");
    }
    // name the design folder and make sure the book is now read from it alone
    let (status, _) = name_docs(&ax, &ax.plan, Some("design")).await?;
    assert_eq!(status, StatusCode::OK);
    let (_, named): (_, Book) = ax.client.get(&paths::book(&ax.plan)).await?;
    assert_eq!(
        chapters_of(&named),
        [format!(
            "The app (design/app.md) -> {served}design/app.html"
        )]
    );
    // clear the plan's docs and make sure the answer says it names none
    let (status, cleared) = name_docs(&ax, &ax.plan, None).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(
        matches!(&cleared, DocsNamed::Applied { plan, changed: true } if plan.docs.is_none()),
        "{cleared:?}"
    );
    // make sure the book is the same one it answered before any docs were named
    let (_, again): (_, Book) = ax.client.get(&paths::book(&ax.plan)).await?;
    assert_eq!(again, book);
    Ok(())
}

/// A project's branches are listed, a local repo's as it keeps them and a remote's as it lists
/// them now, and an unregistered project's are refused
///
/// # Arguments
///
/// * `ax` - The served service, its project `reef` a local repo
pub async fn a_projects_branches_are_listed<B: Backend + 'static>(ax: Ax<B>) -> anyhow::Result<()> {
    // the local repo's branch it was made on, and two beside it
    let first = git::run(&ax.repo, &["branch", "--show-current"])?;
    git::run(&ax.repo, &["branch", "b2"])?;
    git::run(&ax.repo, &["branch", "b3"])?;
    let (status, mut local): (_, Vec<String>) = ax.client.get(&paths::branches("reef")).await?;
    assert_eq!(status, StatusCode::OK);
    local.sort();
    let mut expected = vec!["b2".to_string(), "b3".to_string(), first];
    expected.sort();
    assert_eq!(local, expected);
    // a remote's, which its clone keeps only some of, as the remote lists them
    let (bare, checkout) = git::published(&ax.dir.join("up"), &[("README.md", "# Up\n")])?;
    git::run(&checkout, &["push", "-q", "origin", "HEAD:refs/heads/dev"])?;
    let url = format!("file://{}", bare.display());
    let (status, _): (_, AddedProject) = ax
        .client
        .post(paths::PROJECTS, &NewProject::remote("up", url, None))
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    let (status, mut remote): (_, Vec<String>) = ax.client.get(&paths::branches("up")).await?;
    assert_eq!(status, StatusCode::OK);
    remote.sort();
    assert_eq!(remote, ["dev", "main"]);
    // and a project that isn't registered has none
    let (status, error): (_, ApiError) = ax.client.get(&paths::branches("ghost")).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotRegistered)
    );
    Ok(())
}

/// Moves nodes of the case's plan to another of its project, through the route
///
/// # Arguments
///
/// * `ax` - The served service
/// * `ids` - The nodes to move
/// * `to` - The plan to move them to
/// * `group` - The group there a node joins whose own stays behind
async fn move_to<B: Backend + 'static>(
    ax: &Ax<B>,
    ids: &[&str],
    to: &str,
    group: Option<&str>,
) -> anyhow::Result<(StatusCode, Moved)> {
    let request = MoveNodes {
        ids: ids.iter().map(|id| id.to_string()).collect(),
        to: to.to_string(),
        group: group.map(str::to_string),
    };
    ax.client.post(&paths::move_nodes(&ax.plan), &request).await
}

/// A node moved to another plan takes everything of its with it: its spec, its work record, its
/// revisions and their files, its threads numbered anew after the other plan's, their replies,
/// its decisions, its history and its queue entry, all of it read under its new name and none
/// under its old
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn a_moved_node_takes_everything_with_it<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // `side`, whose X has a thread already, so a moved thread is numbered after it
    let side = PlanName::new("reef", "side")?;
    let (_, _): (_, AddedPlan) = ax
        .client
        .post(&paths::plans("reef"), &NewPlan::new("side"))
        .await?;
    let (status, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&side), &one(work("X", &[], 0), None))
        .await?;
    assert_eq!(status, StatusCode::OK);
    let general = NewThread {
        target: Target::Node,
        body: "On X.".to_string(),
        by: Writer::User,
        review: false,
    };
    let (status, _): (_, Commented) = ax
        .client
        .post(&paths::node_comments(&side.node("X")?), &general)
        .await?;
    assert_eq!(status, StatusCode::OK);
    // C1 of `central`, started, captured once, with a thread on its line and one on it replied
    // to, a decision and a queue entry
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("C1", &[], 0), None))
        .await?;
    let node = ax.plan.node("C1")?;
    let start = StartWork {
        start: start_in(&ax.repo, "C1", 'a'),
        replaces: None,
    };
    let (_, started): (_, Started) = ax.client.post(&paths::node_work(&node), &start).await?;
    let Started::Recorded { record, .. } = started else {
        anyhow::bail!("the start wasn't recorded: {started:?}");
    };
    let add = AddCapture {
        pinned: record.start.pinned.clone(),
        shas: CaptureShas {
            head: "d".repeat(40),
            tree: "e".repeat(40),
            merge_base: None,
            base: record.start.start_tree.clone(),
        },
        conflicts: Vec::new(),
        files: vec![added_file("src/a.rs", "one\ntwo\n")],
        resolves: Vec::new(),
        draft: false,
        commits: Vec::new(),
    };
    let (status, _): (_, Captured) = ax.client.post(&paths::captures(&node), &add).await?;
    assert_eq!(status, StatusCode::OK);
    let on_line = NewThread {
        target: Target::Line(Anchor {
            revision: 1,
            path: "src/a.rs".to_string(),
            side: Side::New,
            line: 2,
        }),
        body: "Why two?".to_string(),
        by: Writer::User,
        review: false,
    };
    let (status, _): (_, Commented) = ax
        .client
        .post(&paths::node_comments(&node), &on_line)
        .await?;
    assert_eq!(status, StatusCode::OK);
    let on_node = NewThread {
        target: Target::Node,
        body: "Looks right.".to_string(),
        by: Writer::User,
        review: false,
    };
    let (_, commented): (_, Commented) = ax
        .client
        .post(&paths::node_comments(&node), &on_node)
        .await?;
    let Commented::Added { comment, .. } = commented else {
        anyhow::bail!("the thread wasn't kept: {commented:?}");
    };
    let reply = NewReply {
        body: "Agreed.".to_string(),
        by: Writer::User,
        review: false,
    };
    let (status, _): (_, Commented) = ax
        .client
        .post(&paths::replies(&ax.plan, comment), &reply)
        .await?;
    assert_eq!(status, StatusCode::OK);
    let decided = reef_api::Decided {
        call: "call-1".to_string(),
        session: "s1".to_string(),
        via: reef_api::Via::Terminal,
        asked_at: 1_000,
        answered_at: None,
        kind: reef_api::DecisionKind::Plan {
            plan: "# Plan".to_string(),
            html: String::new(),
        },
        outcome: None,
        author: reef_api::Author::default(),
    };
    let record_decisions = reef_api::RecordDecisions {
        decisions: vec![decided],
    };
    let (status, _): (_, reef_api::DecisionsRecorded) = ax
        .client
        .post(&paths::node_decisions(&node), &record_decisions)
        .await?;
    assert_eq!(status, StatusCode::OK);
    let queue = QueueEdit::Add {
        node: node.clone(),
        at: Place::Bottom,
    };
    let (_, _): (_, Queued) = ax.client.post(&paths::queue("reef"), &queue).await?;
    // moved to `side`, its threads numbered after X's
    let (status, moved) = move_to(&ax, &["C1"], "side", None).await?;
    assert_eq!(status, StatusCode::OK, "{moved:?}");
    let Moved::Applied { nodes, threads, .. } = moved else {
        anyhow::bail!("the move wasn't applied: {moved:?}");
    };
    assert_eq!(nodes, ["C1"]);
    let renumbered: Vec<(u32, u32)> = threads.iter().map(|t| (t.from, t.to)).collect();
    assert_eq!(renumbered, [(1, 2), (2, 3)]);
    // gone from `central`, everything of its under `side`'s name
    let moved_node = side.node("C1")?;
    let (status, _): (_, ApiError) = ax.client.get(&paths::node(&ax.plan, "C1")).await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, stored): (_, StoredNode) = ax.client.get(&paths::node(&side, "C1")).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stored.spec.id, "C1");
    let (status, work): (_, WorkRecord) = ax.client.get(&paths::node_work(&moved_node)).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(work.start.start, record.start.start);
    assert_eq!(work.node, moved_node);
    let (_, revisions): (_, Vec<Revision>) = ax.client.get(&paths::revisions(&moved_node)).await?;
    assert_eq!(revisions.len(), 1);
    let (_, file): (_, FileDiff) = ax
        .client
        .get(&paths::revision_file(&moved_node, 1, "src/a.rs"))
        .await?;
    assert_eq!(file.new_path.as_deref(), Some("src/a.rs"));
    let (_, left): (_, Vec<Revision>) = ax.client.get(&paths::revisions(&node)).await?;
    assert!(left.is_empty(), "{left:?}");
    // its threads, under their new numbers, the reply with its thread, the line's anchor kept
    let (_, moved_threads): (_, Vec<Thread>) =
        ax.client.get(&paths::node_comments(&moved_node)).await?;
    let shapes: Vec<(u32, usize, bool)> = moved_threads
        .iter()
        .map(|thread| {
            (
                thread.number,
                thread.comments.len(),
                matches!(thread.target, Target::Line(_)),
            )
        })
        .collect();
    assert_eq!(shapes, [(2, 1, true), (3, 2, false)]);
    let (_, left): (_, Vec<Thread>) = ax.client.get(&paths::plan_comments(&ax.plan)).await?;
    assert!(left.is_empty(), "{left:?}");
    // its decision, its history with both plans' moves, and its queue entry
    let (_, decisions): (_, Vec<reef_api::Decision>) =
        ax.client.get(&paths::node_decisions(&moved_node)).await?;
    assert_eq!(decisions.len(), 1);
    let (_, history): (_, HistoryPage) = ax.client.get(&paths::node_history(&moved_node)).await?;
    let told: Vec<String> = history
        .edits
        .iter()
        .map(|logged| logged.describe())
        .collect();
    assert!(
        told.iter()
            .any(|said| said == "moved from plan `central` to `side`"),
        "{told:?}"
    );
    assert!(told.iter().any(|said| said == "added"), "{told:?}");
    let (_, theirs): (_, QueueListing) = ax.client.get(&paths::plan_queue(&side)).await?;
    let queued: Vec<String> = theirs
        .entries
        .iter()
        .map(|listed| listed.entry.node.to_string())
        .collect();
    assert_eq!(queued, ["reef/side/C1"]);
    let (_, ours): (_, QueueListing) = ax.client.get(&paths::plan_queue(&ax.plan)).await?;
    assert!(ours.entries.is_empty(), "{:?}", ours.entries);
    Ok(())
}

/// A move that would leave a need across the plans is refused, the whole subtree moved at once
/// is taken, a group moves with its members, and a node whose group stays behind joins the
/// group named
///
/// # Arguments
///
/// * `ax` - The served service and its plan
pub async fn a_subtree_moves_whole_and_groups_with_their_members<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // `central`: A, B needing A, C needing B, and group G holding M1 and M2
    let side = PlanName::new("reef", "side")?;
    let (_, _): (_, AddedPlan) = ax
        .client
        .post(&paths::plans("reef"), &NewPlan::new("side"))
        .await?;
    // G says why and what, so it is work of its own once its members are gone
    let group = work("G", &[], 3);
    let mut members = Vec::new();
    for (i, id) in ["M1", "M2"].iter().enumerate() {
        let mut member = work(id, &[], 4 + i as u64);
        member.spec.group = Some("G".to_string());
        members.push(member);
    }
    let mut puts = vec![
        work("A", &[], 0),
        work("B", &["A"], 1),
        work("C", &["B"], 2),
        group,
    ];
    puts.extend(members);
    let batch = Puts::new(
        puts.into_iter()
            .map(|node| NodePut::new(node, None))
            .collect(),
    );
    let (status, checked): (_, Checked) = ax.client.post(&paths::nodes(&ax.plan), &batch).await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    // `side` has a group of its own, H
    let mut holder = work("H", &[], 0);
    holder.spec.description = None;
    let mut inside = work("H1", &[], 1);
    inside.spec.group = Some("H".to_string());
    let batch = Puts::new(vec![NodePut::new(holder, None), NodePut::new(inside, None)]);
    let (status, checked): (_, Checked) = ax.client.post(&paths::nodes(&side), &batch).await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    // B alone is refused: C, left behind, needs it, and it needs A, left behind too
    let (status, moved) = move_to(&ax, &["B"], "side", None).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{moved:?}");
    let Moved::Refused(problems) = moved else {
        anyhow::bail!("moving B alone was taken: {moved:?}");
    };
    let said: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        said.iter().any(|line| line.contains("reef/central/C")),
        "{said:?}"
    );
    assert!(
        said.iter().any(|line| line.contains("reef/side/B")),
        "{said:?}"
    );
    // the whole subtree at once is taken
    let (status, moved) = move_to(&ax, &["A", "B", "C"], "side", None).await?;
    assert_eq!(status, StatusCode::OK, "{moved:?}");
    // a group moves with its members, named by the group alone
    let (status, moved) = move_to(&ax, &["G"], "side", None).await?;
    assert_eq!(status, StatusCode::OK, "{moved:?}");
    let Moved::Applied {
        nodes, regrouped, ..
    } = moved
    else {
        anyhow::bail!("moving G wasn't applied: {moved:?}");
    };
    assert_eq!(nodes, ["G", "M1", "M2"]);
    assert!(regrouped.is_empty(), "{regrouped:?}");
    // a member moved alone, its own group staying behind, joins no group with none named
    let (status, moved): (_, Moved) = ax
        .client
        .post(
            &paths::move_nodes(&side),
            &MoveNodes {
                ids: vec!["M2".to_string()],
                to: "central".to_string(),
                group: None,
            },
        )
        .await?;
    assert_eq!(status, StatusCode::OK, "{moved:?}");
    let Moved::Applied { regrouped, .. } = moved else {
        anyhow::bail!("moving M2 back wasn't applied: {moved:?}");
    };
    assert_eq!(regrouped, ["M2"]);
    let (_, stored): (_, StoredNode) = ax.client.get(&paths::node(&ax.plan, "M2")).await?;
    assert_eq!(stored.spec.group, None);
    // and joins the group named where one is
    let (status, moved): (_, Moved) = ax
        .client
        .post(
            &paths::move_nodes(&side),
            &MoveNodes {
                ids: vec!["M1".to_string()],
                to: "central".to_string(),
                group: Some("M2".to_string()),
            },
        )
        .await?;
    assert_eq!(status, StatusCode::OK, "{moved:?}");
    let Moved::Applied { regrouped, .. } = moved else {
        anyhow::bail!("moving M1 wasn't applied: {moved:?}");
    };
    assert_eq!(regrouped, ["M1"]);
    let (_, stored): (_, StoredNode) = ax.client.get(&paths::node(&ax.plan, "M1")).await?;
    assert_eq!(stored.spec.group.as_deref(), Some("M2"));
    // and each plan holds what moved to it
    let (_, listing): (_, Listing) = ax.client.get(&paths::nodes(&side)).await?;
    let mut ids: Vec<String> = listing
        .nodes
        .iter()
        .map(|node| node.spec.id.clone())
        .collect();
    ids.sort();
    assert_eq!(ids, ["A", "B", "C", "G", "H", "H1"]);
    let (_, listing): (_, Listing) = ax.client.get(&paths::nodes(&ax.plan)).await?;
    let mut ids: Vec<String> = listing
        .nodes
        .iter()
        .map(|node| node.spec.id.clone())
        .collect();
    ids.sort();
    assert_eq!(ids, ["M1", "M2"]);
    // a node the other plan has by its id is taken, and one not in the plan isn't there
    let (_, _): (_, Checked) = ax
        .client
        .post(&paths::nodes(&ax.plan), &one(work("A", &[], 0), None))
        .await?;
    let (status, moved) = move_to(&ax, &["A"], "side", None).await?;
    assert_eq!(
        (status, &moved),
        (
            StatusCode::CONFLICT,
            &Moved::Taken {
                ids: vec!["A".to_string()]
            }
        )
    );
    let (status, moved) = move_to(&ax, &["Z"], "side", None).await?;
    assert_eq!(
        (status, &moved),
        (
            StatusCode::NOT_FOUND,
            &Moved::NotInPlan {
                ids: vec!["Z".to_string()]
            }
        )
    );
    Ok(())
}

/// The token a private remote's forge takes in the token cases (C159)
const FORGE_TOKEN: &str = "glpat-hunter2-forge";

/// A remote project registered with a token through the JSON API, returning the project
///
/// # Arguments
///
/// * `ax` - The served service
/// * `name` - The project's name
/// * `url` - The forge's URL for its repo
/// * `token` - The token
async fn registered_with<B: Backend + 'static>(
    ax: &Ax<B>,
    name: &str,
    url: &str,
    token: &str,
) -> anyhow::Result<Project> {
    // its URL and its token, its branch the remote's default
    let new = NewProject::remote(name, url, None).token(reef_api::NewToken::new(token, None));
    let (status, added): (_, AddedProject) = ax.client.post(paths::PROJECTS, &new).await?;
    match added {
        AddedProject::Added(project) if status == StatusCode::CREATED => Ok(project),
        other => anyhow::bail!("registering `{name}` with a token: {status} {other:?}"),
    }
}

/// A private remote is refused without its token, registered and fetched with it, rotated, and
/// refused again once its token is removed (C159)
///
/// # Arguments
///
/// * `ax` - The served service
pub async fn a_private_remote_is_registered_and_fetched_with_its_token<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    use reef_api::{NewToken, TokenSet};
    // a repo published to a bare remote, served by a forge that takes one token
    let before = "# Design\n\n## Old\n\nThe old words.\n";
    let (bare, checkout) = git::published(&ax.dir.join("up"), &[("docs/design.md", before)])?;
    let forge = super::forge::Forge::serve(&bare, FORGE_TOKEN).await?;
    // without it, the remote refuses the service's git, and nothing is registered
    let bare_new = NewProject::remote("up", forge.url.clone(), None);
    let (status, error): (_, ApiError) = ax.client.post(paths::PROJECTS, &bare_new).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_GATEWAY, ErrorCode::FetchFailed),
        "{}",
        error.message
    );
    // with it, it is cloned, its token shown by who set it and never what it is
    let project = registered_with(&ax, "up", &forge.url, FORGE_TOKEN).await?;
    let remote = project.remote.expect("a remote project names its remote");
    let shown = remote.token.expect("its token is shown as set");
    assert_eq!(shown.user, "x-access-token");
    assert_eq!(shown.set_by.user.as_deref(), Some(TESTER));
    let pushed = git::run(&checkout, &["rev-parse", "HEAD"])?;
    assert_eq!(remote.commit, pushed);
    // its branches are listed with it too
    let (status, branches): (_, Vec<String>) = ax.client.get(&paths::branches("up")).await?;
    assert_eq!(
        (status, branches),
        (StatusCode::OK, vec!["main".to_string()])
    );
    // a pushed doc appears after a fetch, which sends it
    let plan = PlanName::new("up", "main")?;
    let request = NewPlan {
        name: "main".to_string(),
    };
    let (_, _): (_, AddedPlan) = ax.client.post(&paths::plans("up"), &request).await?;
    git::write(
        &checkout,
        "docs/design.md",
        "# Design\n\n## Old\n\nThe new words.\n",
    )?;
    git::run(&checkout, &["commit", "-qam", "revised"])?;
    let tip = git::push(&checkout)?;
    let (status, fetched): (_, Fetched) = ax.client.post(&paths::fetch("up"), &()).await?;
    let moved = Fetched::Moved {
        from: pushed,
        to: tip.clone(),
        branches: Vec::new(),
    };
    assert_eq!((status, fetched), (StatusCode::OK, moved));
    let page = format!("{}docs/design.html", paths::docs(&plan));
    let html = ax.client.open(&page).await?.text().await?;
    assert!(html.contains("The new words"), "{html}");
    // the forge rotates its token, so the old one fetches nothing
    forge.rotate("glpat-rotated");
    let (status, error): (_, ApiError) = ax.client.post(&paths::fetch("up"), &()).await?;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{}", error.message);
    // the new one, sent as a deploy token's user, replaces it and fetches again
    let token = paths::project_token("up");
    let rotated = NewToken::new("glpat-rotated", Some("deploy-bot".to_string()));
    let (status, set): (_, TokenSet) = ax.client.put(&token, &rotated).await?;
    assert_eq!(
        (status, set),
        (StatusCode::OK, TokenSet::Set { replaced: true })
    );
    let (status, fetched): (_, Fetched) = ax.client.post(&paths::fetch("up"), &()).await?;
    assert_eq!(status, StatusCode::OK, "{fetched:?}");
    assert_eq!(forge.users().last().map(String::as_str), Some("deploy-bot"));
    assert!(forge.users().iter().any(|user| user == "x-access-token"));
    // removed, the fetch is the service's own account's again, which the forge refuses
    let (status, removed): (_, TokenSet) = ax
        .client
        .send::<(), _>(reqwest::Method::DELETE, &token, None)
        .await?;
    assert_eq!(
        (status, removed),
        (StatusCode::OK, TokenSet::Removed { was_set: true })
    );
    let (status, error): (_, ApiError) = ax.client.post(&paths::fetch("up"), &()).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_GATEWAY, ErrorCode::FetchFailed),
        "{}",
        error.message
    );
    // and removing it again finds none
    let (status, removed): (_, TokenSet) = ax
        .client
        .send::<(), _>(reqwest::Method::DELETE, &token, None)
        .await?;
    assert_eq!(
        (status, removed),
        (StatusCode::OK, TokenSet::Removed { was_set: false })
    );
    Ok(())
}

/// A token's text, or anything it is encoded as, appears in no listing, find-project answer,
/// change event, error body or the remote's row as the store keeps it (C159)
///
/// # Arguments
///
/// * `ax` - The served service
pub async fn a_token_is_never_shown<B: Backend + 'static>(ax: Ax<B>) -> anyhow::Result<()> {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD as BASE64;
    // the token, and the forms git and a careless log might write it in
    let forms = [
        FORGE_TOKEN.to_string(),
        BASE64.encode(format!("x-access-token:{FORGE_TOKEN}")),
        FORGE_TOKEN
            .bytes()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>(),
    ];
    let unseen = |text: &str, said: &str| {
        for form in &forms {
            assert!(
                !text.contains(form.as_str()),
                "{said} shows the token: {text}"
            );
        }
    };
    // a forge's repo, registered with its token while every change is followed
    let (bare, _) = git::published(&ax.dir.join("up"), &[("README.md", "# Up\n")])?;
    let forge = super::forge::Forge::serve(&bare, FORGE_TOKEN).await?;
    let mut events = Events::new(ax.client.open(&paths::changes(None, None)).await?);
    // the registration's own answer
    let new = NewProject::remote("up", forge.url.clone(), None)
        .token(reef_api::NewToken::new(FORGE_TOKEN, None));
    let response = ax
        .client
        .raw(
            ax.client
                .request(reqwest::Method::POST, paths::PROJECTS)
                .json(&new),
        )
        .await?;
    assert_eq!(response.status(), StatusCode::CREATED);
    unseen(&response.text().await?, "the registration's answer");
    // the change it made
    let event = events.next().await?.expect("the registration was told");
    assert_eq!(event.event, "project-added");
    unseen(&event.data, "the change stream");
    // every listing of it, and the project found by its URL
    let listed = ax.client.open(paths::PROJECTS).await?.text().await?;
    assert!(listed.contains("x-access-token"), "{listed}");
    unseen(&listed, "the project listing");
    let found = paths::find_project("/nowhere", std::slice::from_ref(&forge.url));
    let found = ax.client.open(&found).await?.text().await?;
    assert!(found.contains("\"up\""), "{found}");
    unseen(&found, "find-project");
    // the shown token holds who and when alone
    let value: serde_json::Value = serde_json::from_str(&listed)?;
    let shown = value
        .as_array()
        .and_then(|projects| projects.iter().find(|project| project["name"] == "up"))
        .map(|project| project["remote"]["token"].clone())
        .expect("the project is listed with its token");
    let mut keys: Vec<&str> = shown
        .as_object()
        .expect("a token is shown as an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(keys, ["set_at", "set_by", "user"]);
    // an error once the forge takes it no more, a fetch's and a set's
    forge.rotate("glpat-other");
    for response in [
        ax.client
            .raw(
                ax.client
                    .request(reqwest::Method::POST, &paths::fetch("up")),
            )
            .await?,
        ax.client
            .raw(
                ax.client
                    .request(reqwest::Method::PUT, &paths::project_token("up"))
                    .json(&reef_api::NewToken::new(FORGE_TOKEN, None)),
            )
            .await?,
    ] {
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        unseen(&response.text().await?, "a failed fetch");
    }
    // and the remote's row, as the store keeps it, holds it only sealed
    let remotes = ax.service.store().remotes().await?;
    let kept = &remotes.get("up").expect("its remote is kept").kept;
    let record = serde_json::to_string(kept)?;
    assert!(record.contains("\"sealed\""), "{record}");
    unseen(&record, "the remote's row");
    unseen(&format!("{kept:?}"), "the remote's Debug");
    Ok(())
}

/// A token that doesn't reach its repo is refused with git's message and kept nowhere, one for
/// a remote it can't be sent to is refused before git runs, and a local project takes none
/// (C159)
///
/// # Arguments
///
/// * `ax` - The served service
pub async fn a_token_that_doesnt_reach_its_repo_is_refused<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    use reef_api::{NewToken, TokenSet};
    let clones = ax.dir.join("clones");
    let count = |dir: &std::path::Path| std::fs::read_dir(dir).map(|dir| dir.count()).unwrap_or(0);
    // a forge's repo, which takes one token
    let (bare, _) = git::published(&ax.dir.join("up"), &[("README.md", "# Up\n")])?;
    let forge = super::forge::Forge::serve(&bare, FORGE_TOKEN).await?;
    // a wrong token registers nothing, says what git said, and leaves no clone
    let wrong = NewProject::remote("up", forge.url.clone(), None)
        .token(NewToken::new("glpat-wrong-guess", None));
    let (status, error): (_, ApiError) = ax.client.post(paths::PROJECTS, &wrong).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_GATEWAY, ErrorCode::FetchFailed),
        "{}",
        error.message
    );
    assert!(error.message.contains(&forge.url), "{}", error.message);
    assert!(!error.message.contains("wrong-guess"), "{}", error.message);
    assert_eq!(count(&clones), 0, "a refused registration left a clone");
    // a token for a remote that takes none, or over plain http to another host, is refused
    // before anything reaches the network
    for url in [
        "ssh://git@forge.invalid/up.git",
        "git@forge.invalid:up.git",
        "git://forge.invalid/up.git",
        "http://forge.invalid/up.git",
        &format!("file://{}", bare.display()),
    ] {
        let new = NewProject::remote("other", url, None).token(NewToken::new(FORGE_TOKEN, None));
        let (status, error): (_, ApiError) = ax.client.post(paths::PROJECTS, &new).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::BAD_REQUEST, ErrorCode::BadRequest),
            "{url}: {}",
            error.message
        );
        assert!(error.message.contains("https"), "{url}: {}", error.message);
    }
    // nor is an empty token, or a username basic auth can't carry
    for token in [
        NewToken::new("  ", None),
        NewToken::new("t", Some("a:b".to_string())),
    ] {
        let new = NewProject::remote("other", forge.url.clone(), None).token(token);
        let (status, _): (_, ApiError) = ax.client.post(paths::PROJECTS, &new).await?;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    // registered with the right one, a wrong one put over it is refused and the right one kept
    registered_with(&ax, "up", &forge.url, FORGE_TOKEN).await?;
    let token = paths::project_token("up");
    let (status, error): (_, ApiError) = ax
        .client
        .put(&token, &NewToken::new("glpat-wrong-guess", None))
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_GATEWAY, ErrorCode::FetchFailed),
        "{}",
        error.message
    );
    assert!(error.message.contains("doesn't reach"), "{}", error.message);
    assert!(!error.message.contains("wrong-guess"), "{}", error.message);
    let (status, fetched): (_, Fetched) = ax.client.post(&paths::fetch("up"), &()).await?;
    assert_eq!(status, StatusCode::OK, "{fetched:?}");
    // a file remote registered without one takes none later either
    let (other, _) = git::published(&ax.dir.join("file"), &[("README.md", "# File\n")])?;
    let new = NewProject::remote("file", format!("file://{}", other.display()), None);
    let (status, _): (_, AddedProject) = ax.client.post(paths::PROJECTS, &new).await?;
    assert_eq!(status, StatusCode::CREATED);
    let (status, error): (_, ApiError) = ax
        .client
        .put(
            &paths::project_token("file"),
            &NewToken::new(FORGE_TOKEN, None),
        )
        .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{}", error.message);
    // a local project is never fetched, and a project that isn't there isn't found
    let (status, local): (_, TokenSet) = ax
        .client
        .put(
            &paths::project_token("reef"),
            &NewToken::new(FORGE_TOKEN, None),
        )
        .await?;
    assert_eq!(
        (status, local),
        (StatusCode::UNPROCESSABLE_ENTITY, TokenSet::Local)
    );
    let (status, error): (_, ApiError) = ax
        .client
        .put(
            &paths::project_token("nope"),
            &NewToken::new(FORGE_TOKEN, None),
        )
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotRegistered)
    );
    Ok(())
}
