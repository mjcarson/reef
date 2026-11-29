//! Removing a project with its plans and everything else it keeps, and a remote project's clone
//! with it (C79)

use reef_api::{
    AddCapture, AddedPlan, AddedProject, BinaryState, Branched, CaptureShas, Captured, Checked,
    Commented, DocsNamed, EditLoop, Edited, EndedTest, HistoryPage, LoopEdit, LoopEdited, NewPlan,
    NewProject, NewReply, NewThread, NodePut, NodeRemove, PageEdit, PageEdited, PageWrite, Pane,
    Place, PlanBranch, PlanDocs, Preferences, ProjectRemoved, Puts, QueueEdit, Queued, RunReport,
    RunState, Scope, SetPreference, StartWork, Started, Target, TestOutcome, TestRun, Writer,
    paths,
};
use reef_model::{NodeName, PlanName};
use reef_service::{Backend, RevisionKey};
use reqwest::{Method, StatusCode};

use super::api_cases::PIXEL_PNG;
use super::http::{Ax, TESTER};
use super::test_run_cases::{binary, opened};
use super::work_cases::{added_file, start_in};
use super::{Sx, an_admin, git, work};

/// Puts one new node into a plan through the API, answering its version
///
/// # Arguments
///
/// * `ax` - The served service
/// * `plan` - The plan's full name
/// * `id` - The node's id
async fn put<B: Backend + 'static>(ax: &Ax<B>, plan: &PlanName, id: &str) -> anyhow::Result<u64> {
    let puts = Puts::new(vec![NodePut::new(work(id, 0), None)]);
    let (status, checked): (_, Checked) = ax.client.post(&paths::nodes(plan), &puts).await?;
    match (status, checked) {
        (StatusCode::OK, Checked::Applied { versions }) => Ok(versions[0]),
        (status, checked) => anyhow::bail!("putting {id} answered {status}: {checked:?}"),
    }
}

/// Removes one node, at the version it was put at, from a plan through the API
///
/// # Arguments
///
/// * `ax` - The served service
/// * `plan` - The plan's full name
/// * `id` - The node's id
/// * `version` - The version it was put at
async fn take_out<B: Backend + 'static>(
    ax: &Ax<B>,
    plan: &PlanName,
    id: &str,
    version: u64,
) -> anyhow::Result<()> {
    let puts = Puts::removing(vec![NodeRemove::new(id, version)]);
    let (status, checked): (_, Checked) = ax.client.post(&paths::nodes(plan), &puts).await?;
    anyhow::ensure!(status == StatusCode::OK, "removing {id}: {checked:?}");
    Ok(())
}

/// Starts a node of the case's own plan through the API, answering the pin and the tree its start
/// recorded
///
/// # Arguments
///
/// * `ax` - The served service
/// * `node` - The node's full name
/// * `sha` - The hex digit its start's commits are made of
async fn start<B: Backend + 'static>(
    ax: &Ax<B>,
    node: &NodeName,
    sha: char,
) -> anyhow::Result<(String, String)> {
    let start = StartWork {
        start: start_in(&ax.repo, &node.id, sha),
        replaces: None,
    };
    let (_, started): (_, Started) = ax.client.post(&paths::node_work(node), &start).await?;
    let Started::Recorded { record, .. } = started else {
        anyhow::bail!("{node}'s start wasn't recorded: {started:?}");
    };
    Ok((record.start.pinned, record.start.start_tree))
}

/// Starts a thread on a node and replies in it through the API
///
/// # Arguments
///
/// * `ax` - The served service
/// * `node` - The node's full name
async fn thread<B: Backend + 'static>(ax: &Ax<B>, node: &NodeName) -> anyhow::Result<()> {
    let on_node = NewThread {
        target: Target::Node,
        body: "Looks right.".to_string(),
        by: Writer::User,
        review: false,
    };
    let (_, commented): (_, Commented) = ax
        .client
        .post(&paths::node_comments(node), &on_node)
        .await?;
    let Commented::Added { comment, .. } = commented else {
        anyhow::bail!("the thread on {node} wasn't kept: {commented:?}");
    };
    let reply = NewReply {
        body: "Agreed.".to_string(),
        by: Writer::User,
        review: false,
    };
    let (status, _): (_, Commented) = ax
        .client
        .post(&paths::replies(&node.plan, comment), &reply)
        .await?;
    anyhow::ensure!(status == StatusCode::OK, "replying on {node}: {status}");
    Ok(())
}

/// Attaches a screenshot to a node through the API, answering the path of the object its row
/// names
///
/// # Arguments
///
/// * `ax` - The served service
/// * `node` - The node's full name
async fn attach<B: Backend + 'static>(ax: &Ax<B>, node: &NodeName) -> anyhow::Result<String> {
    let path = paths::attachment(&node.plan, &node.id, "shot.png");
    let request = ax
        .client
        .request(Method::PUT, &path)
        .body(PIXEL_PNG.to_vec());
    let response = ax.client.raw(request).await?;
    anyhow::ensure!(
        response.status() == StatusCode::CREATED,
        "attaching to {node}: {}",
        response.status()
    );
    // the object its row names, read straight from the row
    let key = format!("{}/{}", node.plan.plan, node.id);
    let rows = ax
        .service
        .store()
        .backend()
        .attachments(&node.plan.project, &key, None)
        .await?;
    let row = rows.first().expect("its row was written");
    let record: serde_json::Value = serde_json::from_str(&row.record)?;
    Ok(record["object"]
        .as_str()
        .expect("its row names its object")
        .to_string())
}

/// Ends a test run on a node through the API, one test passing in it
///
/// # Arguments
///
/// * `ax` - The served service
/// * `node` - The node's full name
async fn tested<B: Backend + 'static>(ax: &Ax<B>, node: &NodeName) -> anyhow::Result<()> {
    let open = opened("r-1", Some(&node.plan.plan), Some(&node.id));
    let (status, _): (_, TestRun) = ax.client.post(paths::TEST_RUNS, &open).await?;
    anyhow::ensure!(status == StatusCode::OK, "opening a run: {status}");
    let done = binary(
        "unittests src/lib.rs",
        BinaryState::Done,
        1,
        [1, 0, 0],
        (Some(10), Some(20)),
    );
    let report = RunReport {
        elapsed_ms: 30,
        state: RunState::Passed,
        binaries: vec![done],
        failures: Vec::new(),
        ended: vec![EndedTest {
            binary: 0,
            test: "tests::passes".to_string(),
            outcome: TestOutcome::Passed,
        }],
    };
    let (status, _): (_, TestRun) = ax.client.post(&paths::test_run("r-1"), &report).await?;
    anyhow::ensure!(status == StatusCode::OK, "ending a run: {status}");
    Ok(())
}

/// Sets one of the case's user's preferences through the API
///
/// # Arguments
///
/// * `ax` - The served service
/// * `value` - The `mode` it is set to
/// * `scope` - Where it is set
async fn prefer<B: Backend + 'static>(ax: &Ax<B>, value: &str, scope: Scope) -> anyhow::Result<()> {
    let set = SetPreference {
        key: "mode".to_string(),
        value: Some(value.to_string()),
        scope,
    };
    let (status, _): (_, Preferences) = ax.client.put(paths::PREFERENCES, &set).await?;
    anyhow::ensure!(status == StatusCode::OK, "setting a preference: {status}");
    Ok(())
}

/// Removes a project through the API, answering its status and outcome
///
/// # Arguments
///
/// * `ax` - The served service
/// * `name` - The project's name
async fn remove<B: Backend + 'static>(
    ax: &Ax<B>,
    name: &str,
) -> anyhow::Result<(StatusCode, ProjectRemoved)> {
    let request = ax.client.request(Method::DELETE, &paths::project(name));
    let response = ax.client.raw(request).await?;
    let status = response.status();
    Ok((status, response.json().await?))
}

/// Every row a project keeps goes with it, in every table and the attachments' bucket: its
/// plans, their nodes and pages at every revision, its queue, work records, revisions and their
/// files, comments, decisions, attachments, test runs, results and commands, branches, docs,
/// histories, activity, loops and every user's overrides for it, those of nodes removed from
/// their plans included. Another project's stay, and so does the user's own preference
///
/// # Arguments
///
/// * `ax` - The served service, its project `reef` a local repo with the plan `central`
pub async fn a_removed_project_takes_every_row_with_it<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    let central = ax.plan.clone();
    // a second plan, with a node and a thread on it
    let side = PlanName::new("reef", "side")?;
    let (_, _): (_, AddedPlan) = ax
        .client
        .post(&paths::plans("reef"), &NewPlan::new("side"))
        .await?;
    put(&ax, &side, "X").await?;
    thread(&ax, &side.node("X")?).await?;
    // and another project, which keeps everything of its own
    let other = git::repo(&ax.dir.join("keep"))?;
    let (status, _): (_, AddedProject) = ax
        .client
        .post(paths::PROJECTS, &NewProject::dir("keep", other))
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    let kept = PlanName::new("keep", "main")?;
    let (_, _): (_, AddedPlan) = ax
        .client
        .post(&paths::plans("keep"), &NewPlan::new("main"))
        .await?;
    put(&ax, &kept, "K1").await?;
    // C1 started and captured, a thread on it replied to, a decision, a queue entry, an
    // attachment and a test run that ended
    put(&ax, &central, "C1").await?;
    let c1 = central.node("C1")?;
    let (pinned, base) = start(&ax, &c1, 'a').await?;
    let add = AddCapture {
        pinned,
        shas: CaptureShas {
            head: "d".repeat(40),
            tree: "e".repeat(40),
            merge_base: None,
            base,
        },
        conflicts: Vec::new(),
        files: vec![added_file("src/a.rs", "one\ntwo\n")],
        resolves: Vec::new(),
        draft: false,
        commits: Vec::new(),
    };
    let (status, captured): (_, Captured) = ax.client.post(&paths::captures(&c1), &add).await?;
    assert_eq!(status, StatusCode::OK, "{captured:?}");
    thread(&ax, &c1).await?;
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
    let decisions = reef_api::RecordDecisions {
        decisions: vec![decided],
    };
    let (status, _): (_, reef_api::DecisionsRecorded) = ax
        .client
        .post(&paths::node_decisions(&c1), &decisions)
        .await?;
    assert_eq!(status, StatusCode::OK);
    let queue = QueueEdit::Add {
        node: c1.clone(),
        at: Place::Bottom,
    };
    let (_, _): (_, Queued) = ax.client.post(&paths::queue("reef"), &queue).await?;
    let mut objects = vec![attach(&ax, &c1).await?];
    tested(&ax, &c1).await?;
    // C2 started and attached, then taken out of the plan, which keeps its work and attachment
    let version = put(&ax, &central, "C2").await?;
    let c2 = central.node("C2")?;
    start(&ax, &c2, 'b').await?;
    objects.push(attach(&ax, &c2).await?);
    take_out(&ax, &central, "C2", version).await?;
    // C3 put and taken out with nothing else, named by its history and its plan's activity alone
    let version = put(&ax, &central, "C3").await?;
    take_out(&ax, &central, "C3", version).await?;
    // a branch followed, whose tree holds the docs' folder, a page in it, the folder named
    git::write(&ax.repo, "docs/README.md", "# Docs\n")?;
    git::run(&ax.repo, &["add", "docs/README.md"])?;
    git::run(&ax.repo, &["commit", "-q", "-m", "docs"])?;
    git::run(&ax.repo, &["branch", "old"])?;
    let follow = PlanBranch {
        branch: Some("old".to_string()),
    };
    let (status, branched): (_, Branched) = ax
        .client
        .put(&paths::plan_branch(&central), &follow)
        .await?;
    assert_eq!(status, StatusCode::OK, "{branched:?}");
    let page = PageEdit::Put {
        page: PageWrite::new("docs/intro.md", "# Intro\n"),
        read: None,
    };
    let (status, edited): (_, PageEdited) = ax.client.post(&paths::pages(&central), &page).await?;
    assert_eq!(status, StatusCode::OK, "{edited:?}");
    let docs = PlanDocs {
        docs: Some("docs/".to_string()),
    };
    let (status, named): (_, DocsNamed) = ax.client.put(&paths::book(&central), &docs).await?;
    assert_eq!(status, StatusCode::OK, "{named:?}");
    // a loop taking from it, and the user's overrides for it and its plan beside their own and
    // another project's
    let loop_start = EditLoop {
        pane: Pane::Claude { pid: 7 },
        edit: LoopEdit::Start {
            project: "reef".to_string(),
            plan: Some("central".to_string()),
            session: Some("s1".to_string()),
            width: None,
            opens: None,
            pid: None,
        },
    };
    let (status, started): (_, LoopEdited) = ax.client.post(paths::LOOPS, &loop_start).await?;
    assert_eq!(status, StatusCode::OK, "{started:?}");
    prefer(&ax, "auto", Scope::Own).await?;
    let reef = Scope::Project {
        project: "reef".to_string(),
    };
    prefer(&ax, "plan", reef).await?;
    prefer(&ax, "auto", Scope::plan(&central)).await?;
    let keep = Scope::Project {
        project: "keep".to_string(),
    };
    prefer(&ax, "plan", keep.clone()).await?;
    // every revision each plan's row names, read before the rows go
    let backend = ax.service.store().backend();
    let mut revisions = Vec::new();
    for plan in [&central, &side] {
        let row = backend.plan(plan).await?.expect("the plan is listed");
        for revision in [row.current, row.pending, row.retired, row.pages_current] {
            if revision != 0 {
                revisions.push(RevisionKey::new(plan, revision));
            }
        }
    }
    assert!(
        !backend
            .edits("reef", "node/central/C3", None, 10)
            .await?
            .is_empty()
    );
    // removed, its two plans and the two nodes they have now are said to have gone
    let (status, removed) = remove(&ax, "reef").await?;
    assert_eq!(status, StatusCode::OK, "{removed:?}");
    let ProjectRemoved::Removed(removed) = removed else {
        anyhow::bail!("reef wasn't removed: {removed:?}");
    };
    assert_eq!(removed.plans, ["central", "side"]);
    assert_eq!(
        (removed.nodes, removed.remote, removed.clone),
        (2, None, None)
    );
    // nothing of it is listed, at any revision
    let projects: Vec<String> = backend
        .projects()
        .await?
        .into_iter()
        .map(|row| row.name)
        .collect();
    assert_eq!(projects, ["keep"]);
    assert!(backend.plans("reef").await?.is_empty());
    for key in &revisions {
        assert!(backend.nodes(key, None).await?.is_empty(), "{key:?}");
        assert!(backend.pages(key, None).await?.is_empty(), "{key:?}");
    }
    // nor its queue, work records, commands' runs, branches or docs
    assert!(backend.queue("reef").await?.is_empty());
    assert!(backend.work("reef", None).await?.is_empty());
    assert!(backend.test_commands("reef").await?.is_empty());
    assert!(backend.plan_branches("reef").await?.is_empty());
    assert!(backend.plan_docs("reef").await?.is_empty());
    // nor any node's own rows, of the nodes it has and those taken out
    for node in ["central/C1", "central/C2", "central/C3", "side/X"] {
        assert!(
            backend.revisions("reef", node, None).await?.is_empty(),
            "{node}"
        );
        assert!(backend.decisions("reef", node).await?.is_empty(), "{node}");
        assert!(
            backend.attachments("reef", node, None).await?.is_empty(),
            "{node}"
        );
        assert!(backend.test_runs("reef", node).await?.is_empty(), "{node}");
        assert!(
            backend.test_results("reef", node, None).await?.is_empty(),
            "{node}"
        );
    }
    assert!(
        backend
            .revision_files("reef", "central/C1", 1, None)
            .await?
            .is_empty()
    );
    for object in &objects {
        assert_eq!(backend.get_object(object).await?, None, "{object}");
    }
    // nor its comments, its plans' activity, or any of its histories
    for plan in [&central, &side] {
        assert!(backend.comments("reef", &plan.plan, None).await?.is_empty());
        assert!(backend.activity(plan, None, 10).await?.is_empty(), "{plan}");
    }
    let subjects = [
        "node/central/C1",
        "node/central/C2",
        "node/central/C3",
        "node/side/X",
        "page/central/docs/intro.md",
        "plan/central",
        "plan/side",
        "queue/central",
        "queue",
        "project",
        "loops",
    ];
    for subject in subjects {
        let edits = backend.edits("reef", subject, None, 10).await?;
        assert!(edits.is_empty(), "{subject}: {edits:?}");
    }
    // its loop is stopped, and only the user's own preference and the other project's stay
    assert!(backend.loops(None).await?.is_empty());
    let (_, preferences): (_, Preferences) = ax.client.get(paths::PREFERENCES).await?;
    let scopes: Vec<Scope> = preferences
        .set
        .into_iter()
        .map(|preference| preference.scope)
        .collect();
    assert_eq!(scopes, [Scope::Own, keep]);
    // the other project keeps its plan, its node and the node's history
    assert_eq!(backend.plans("keep").await?.len(), 1);
    let (status, _): (_, serde_json::Value) = ax.client.get(&paths::node(&kept, "K1")).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !backend
            .edits("keep", "node/main/K1", None, 10)
            .await?
            .is_empty()
    );
    // the removed plan is no plan, and the admins' log says who removed the project
    let (status, _): (_, serde_json::Value) = ax.client.get(&paths::plan(&central)).await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, log): (_, HistoryPage) = ax.client.get(paths::USER_HISTORY).await?;
    let entry = log
        .edits
        .iter()
        .find(|logged| {
            logged.edits.iter().any(
                |edit| matches!(edit, Edited::ProjectRemoved { project, .. } if project == "reef"),
            )
        })
        .expect("the log keeps the removal");
    assert_eq!(entry.author.describe().as_deref(), Some(TESTER));
    // and a second removal finds no such project
    let (status, again) = remove(&ax, "reef").await?;
    assert_eq!(
        (status, again),
        (StatusCode::NOT_FOUND, ProjectRemoved::NoSuchProject)
    );
    Ok(())
}

/// A removed remote project is listed no more, and its clone is gone from the service's disk; a
/// project registered again under its name starts with nothing of the old one's
///
/// # Arguments
///
/// * `ax` - The served service, cloning into the case's own directory
pub async fn a_removed_remote_project_is_listed_no_more_and_its_clone_is_gone<
    B: Backend + 'static,
>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    // a repo published to a bare remote, registered by its URL, with a plan and a node
    let (bare, _) = git::published(&ax.dir.join("up"), &[("docs/design.md", "# Design\n")])?;
    let url = format!("file://{}", bare.display());
    let new = NewProject::remote("up", url.clone(), None);
    let (status, added): (_, AddedProject) = ax.client.post(paths::PROJECTS, &new).await?;
    assert_eq!(status, StatusCode::CREATED, "{added:?}");
    let AddedProject::Added(project) = added else {
        anyhow::bail!("registering a remote project: {added:?}");
    };
    let clone = project.repo.clone();
    assert!(clone.is_dir(), "{} was cloned", clone.display());
    let plan = PlanName::new("up", "main")?;
    let (_, _): (_, AddedPlan) = ax
        .client
        .post(&paths::plans("up"), &NewPlan::new("main"))
        .await?;
    put(&ax, &plan, "A").await?;
    // removed, it names its URL and its clone, and the clone is gone
    let (status, removed) = remove(&ax, "up").await?;
    assert_eq!(status, StatusCode::OK, "{removed:?}");
    let ProjectRemoved::Removed(removed) = removed else {
        anyhow::bail!("up wasn't removed: {removed:?}");
    };
    assert_eq!(removed.plans, ["main"]);
    assert_eq!(removed.nodes, 1);
    assert_eq!(removed.remote.as_deref(), Some(url.as_str()));
    assert_eq!(removed.clone.as_deref(), Some(clone.as_path()));
    assert!(!clone.exists(), "{} is gone", clone.display());
    let clones = ax.dir.join("clones");
    assert_eq!(std::fs::read_dir(&clones)?.count(), 0);
    // it is listed no more, its remote with it, and the remote's own repo is untouched
    let (_, listed): (_, Vec<reef_api::Project>) = ax.client.get(paths::PROJECTS).await?;
    assert!(
        listed.iter().all(|project| project.name != "up"),
        "{listed:?}"
    );
    assert!(!ax.service.store().remotes().await?.contains_key("up"));
    assert!(bare.is_dir());
    // a second removal finds none
    let (status, again) = remove(&ax, "up").await?;
    assert_eq!(
        (status, again),
        (StatusCode::NOT_FOUND, ProjectRemoved::NoSuchProject)
    );
    // registered again under the name, it has a fresh clone and none of the old plans or nodes
    let (status, added): (_, AddedProject) = ax.client.post(paths::PROJECTS, &new).await?;
    assert_eq!(status, StatusCode::CREATED, "{added:?}");
    let (_, plans): (_, Vec<reef_api::PlanInfo>) = ax.client.get(&paths::plans("up")).await?;
    assert!(plans.is_empty(), "{plans:?}");
    let backend = ax.service.store().backend();
    assert!(
        backend
            .edits("up", "node/main/A", None, 10)
            .await?
            .is_empty()
    );
    Ok(())
}

/// A removal killed partway leaves the project listed, with the rows it hadn't reached, and
/// removing it again, after a restart, finishes it
///
/// # Arguments
///
/// * `sx` - The service and its plan, `reef/central`
pub async fn a_removal_killed_partway_is_finished_again<B: super::Reopen>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    let admin = an_admin(&sx.service).await?;
    let asker = reef_service::Asker {
        user: Some(&admin),
        ..reef_service::Asker::default()
    };
    // C1, started and queued, so its rows are found by its name and name it in turn
    let puts = vec![NodePut::new(work("C1", 0), None)];
    let checked = sx.service.put(&sx.plan, puts, &reef_api::NOBODY).await?;
    assert!(matches!(checked, Checked::Applied { .. }), "{checked:?}");
    let node = sx.plan.node("C1")?;
    let start = StartWork {
        start: start_in(&sx.repo, "C1", 'a'),
        replaces: None,
    };
    sx.service
        .start_work(&node, start, &reef_api::NOBODY)
        .await?;
    let queue = QueueEdit::Add {
        node: node.clone(),
        at: Place::Bottom,
    };
    sx.service
        .edit_queue("reef", queue, &reef_api::NOBODY)
        .await?;
    // a removal killed once the rows found by C1's name are gone, before the rows naming it
    sx.faults.fail_row_deletes_after(1);
    assert!(sx.service.remove_project(asker, "reef").await.is_err());
    // so the project is still listed, its history gone and its work record still there
    let backend = sx.service.store().backend();
    assert!(sx.service.store().project("reef").await?.is_some());
    assert!(
        backend
            .edits("reef", "node/central/C1", None, 10)
            .await?
            .is_empty()
    );
    assert_eq!(backend.work("reef", None).await?.len(), 1);
    // restarted, removing it again finishes it
    let sx = sx.reopen().await?;
    let admin = an_admin(&sx.service).await.or_else(|_| {
        // the admin made before the restart is kept, so the fixture's adds it no more
        anyhow::Ok(admin.clone())
    })?;
    let asker = reef_service::Asker {
        user: Some(&admin),
        ..reef_service::Asker::default()
    };
    let removed = sx.service.remove_project(asker, "reef").await?;
    let ProjectRemoved::Removed(removed) = removed else {
        anyhow::bail!("reef wasn't removed again: {removed:?}");
    };
    assert_eq!(
        (removed.plans, removed.nodes),
        (vec!["central".to_string()], 1)
    );
    // and, restarted once more, nothing of it is left
    let sx = sx.reopen().await?;
    let backend = sx.service.store().backend();
    assert!(sx.service.store().project("reef").await?.is_none());
    assert!(backend.plans("reef").await?.is_empty());
    assert!(backend.work("reef", None).await?.is_empty());
    assert!(backend.queue("reef").await?.is_empty());
    assert!(backend.edits("reef", "queue", None, 10).await?.is_empty());
    Ok(())
}
