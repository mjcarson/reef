//! Removing a project with its plans and everything else it keeps, and a remote project's clone
//! with it (C79), or one plan of a project with everything it keeps (C164)

use reef_api::{
    AddCapture, AddedPlan, AddedProject, BinaryState, Branched, CaptureShas, Captured, Checked,
    Commented, DocsNamed, EditLoop, Edited, EndedTest, HistoryPage, LoopEdit, LoopEdited, NewPlan,
    NewProject, NewReply, NewThread, NodePut, NodeRemove, PageEdit, PageEdited, PageWrite, Pane,
    Place, PlanBranch, PlanDocs, PlanRemoved, Preferences, ProjectRemoved, Puts, QueueEdit, Queued,
    RemovedPlan, RunReport, RunState, Scope, SetPreference, StartWork, Started, Target,
    TestOutcome, TestRun, Writer, paths,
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
        everyone: false,
    };
    let (status, _): (_, Preferences) = ax.client.put(paths::PREFERENCES, &set).await?;
    anyhow::ensure!(status == StatusCode::OK, "setting a preference: {status}");
    Ok(())
}

/// Sets a preference for everyone working a project or a plan through the API, as the case's
/// user, an admin (C151)
///
/// # Arguments
///
/// * `ax` - The served service
/// * `value` - The `mode` it is set to
/// * `scope` - The project or plan it is set for
async fn prefer_for_everyone<B: Backend + 'static>(
    ax: &Ax<B>,
    value: &str,
    scope: Scope,
) -> anyhow::Result<()> {
    let set = SetPreference {
        key: "mode".to_string(),
        value: Some(value.to_string()),
        scope,
        everyone: true,
    };
    let (status, _): (_, Preferences) = ax.client.put(paths::PREFERENCES, &set).await?;
    anyhow::ensure!(
        status == StatusCode::OK,
        "setting one for everyone: {status}"
    );
    Ok(())
}

/// The scopes of the preferences set for everyone, as the case's user reads them
///
/// # Arguments
///
/// * `ax` - The served service
async fn everyones_scopes<B: Backend + 'static>(ax: &Ax<B>) -> anyhow::Result<Vec<Scope>> {
    let (_, preferences): (_, Preferences) = ax.client.get(paths::PREFERENCES).await?;
    Ok(preferences
        .everyone
        .into_iter()
        .map(|preference| preference.scope)
        .collect())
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

/// Removes one plan through the API, answering its status and outcome (C164)
///
/// # Arguments
///
/// * `ax` - The served service
/// * `plan` - The plan's full name
async fn remove_plan<B: Backend + 'static>(
    ax: &Ax<B>,
    plan: &PlanName,
) -> anyhow::Result<(StatusCode, PlanRemoved)> {
    let request = ax.client.request(Method::DELETE, &paths::plan(plan));
    let response = ax.client.raw(request).await?;
    let status = response.status();
    Ok((status, response.json().await?))
}

/// Starts a loop in a pane through the API, over one plan of `reef` or over every plan of it
///
/// # Arguments
///
/// * `ax` - The served service
/// * `pane` - The pane it is kept by
/// * `plan` - The one plan it takes from, or `None` for every plan
/// * `session` - The session feeding it
async fn start_loop<B: Backend + 'static>(
    ax: &Ax<B>,
    pane: &Pane,
    plan: Option<&str>,
    session: &str,
) -> anyhow::Result<()> {
    let loop_start = EditLoop {
        pane: pane.clone(),
        edit: LoopEdit::Start {
            project: "reef".to_string(),
            plan: plan.map(str::to_string),
            session: Some(session.to_string()),
            width: None,
            opens: None,
            pid: None,
        },
    };
    let (status, started): (_, LoopEdited) = ax.client.post(paths::LOOPS, &loop_start).await?;
    anyhow::ensure!(status == StatusCode::OK, "starting a loop: {started:?}");
    Ok(())
}

/// What [`fill`] put in the case's project, to look for once it, or its plan, is removed
struct Filled {
    /// `reef/central`, with every kind of row a plan keeps
    central: PlanName,
    /// `reef/side`, with a node started, queued and threaded on
    side: PlanName,
    /// `keep/main`, another project's plan, with a node
    kept: PlanName,
    /// The objects of the attachments on central's nodes
    objects: Vec<String>,
    /// Every revision central's row named
    central_revisions: Vec<RevisionKey>,
    /// Every revision side's row named
    side_revisions: Vec<RevisionKey>,
    /// The user's override for the other project
    keep: Scope,
}

/// Fills the case's project with every row a project or a plan keeps: a second plan with a node,
/// a thread, a start and a queue entry; another project with a plan and a node; and on central a
/// captured start, threads, a decision, a queue entry, attachments, a test run, nodes taken out,
/// a branch, a page, docs, a loop held to it, a loop over every plan, and the user's overrides
/// for each scope
///
/// # Arguments
///
/// * `ax` - The served service, its project `reef` a local repo with the plan `central`
async fn fill<B: Backend + 'static>(ax: &Ax<B>) -> anyhow::Result<Filled> {
    let central = ax.plan.clone();
    // a second plan, with a node started, queued and a thread on it
    let side = PlanName::new("reef", "side")?;
    let (_, _): (_, AddedPlan) = ax
        .client
        .post(&paths::plans("reef"), &NewPlan::new("side"))
        .await?;
    put(ax, &side, "X").await?;
    let x = side.node("X")?;
    thread(ax, &x).await?;
    start(ax, &x, 'c').await?;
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
    put(ax, &kept, "K1").await?;
    // C1 started and captured, a thread on it replied to, a decision, a queue entry, an
    // attachment and a test run that ended
    put(ax, &central, "C1").await?;
    let c1 = central.node("C1")?;
    let (pinned, base) = start(ax, &c1, 'a').await?;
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
    thread(ax, &c1).await?;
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
    // C1 queued, then X, each kept in its plan's queue log and in the project's
    for node in [&c1, &x] {
        let queue = QueueEdit::Add {
            node: node.clone(),
            at: Place::Bottom,
        };
        let (_, _): (_, Queued) = ax.client.post(&paths::queue("reef"), &queue).await?;
    }
    let mut objects = vec![attach(ax, &c1).await?];
    tested(ax, &c1).await?;
    // C2 started and attached, then taken out of the plan, which keeps its work and attachment
    let version = put(ax, &central, "C2").await?;
    let c2 = central.node("C2")?;
    start(ax, &c2, 'b').await?;
    objects.push(attach(ax, &c2).await?);
    take_out(ax, &central, "C2", version).await?;
    // C3 put and taken out with nothing else, named by its history and its plan's activity alone
    let version = put(ax, &central, "C3").await?;
    take_out(ax, &central, "C3", version).await?;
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
    // a note linking the page (C167)
    let note = reef_api::NoteEdit::Put {
        note: reef_model::NoteSpec {
            name: "a-trap".to_string(),
            note_type: "gotcha".to_string(),
            description: "A trap".to_string(),
            links: vec!["docs/intro.md".to_string()],
            ..reef_model::NoteSpec::default()
        },
        read: None,
    };
    let (status, noted): (_, reef_api::NoteEdited) =
        ax.client.post(&paths::notes(&central), &note).await?;
    assert_eq!(status, StatusCode::OK, "{noted:?}");
    // and a note of the project's, which every plan of it reads (C168)
    let project = reef_api::NotesOf::Project("reef");
    let (status, noted): (_, reef_api::NoteEdited) =
        ax.client.post(&paths::notes_of(project), &note).await?;
    assert_eq!(status, StatusCode::OK, "{noted:?}");
    // and a page of the project's, which every plan of it reads under its own (C169)
    let page = PageEdit::Put {
        page: PageWrite::new("design/shared.md", "# Shared\n"),
        read: None,
    };
    let pages = paths::pages_of(reef_api::PagesOf::Project("reef"));
    let (status, edited): (_, PageEdited) = ax.client.post(&pages, &page).await?;
    assert_eq!(status, StatusCode::OK, "{edited:?}");
    let docs = PlanDocs {
        docs: Some("docs/".to_string()),
    };
    let (status, named): (_, DocsNamed) = ax.client.put(&paths::book(&central), &docs).await?;
    assert_eq!(status, StatusCode::OK, "{named:?}");
    // a loop taking from central alone, and one taking from every plan, holding nothing
    start_loop(ax, &Pane::Claude { pid: 7 }, Some("central"), "s1").await?;
    start_loop(ax, &Pane::Claude { pid: 8 }, None, "s2").await?;
    // and the user's overrides for the project and each plan beside their own and another
    // project's
    prefer(ax, "auto", Scope::Own).await?;
    let reef = Scope::Project {
        project: "reef".to_string(),
    };
    prefer(ax, "plan", reef.clone()).await?;
    prefer(ax, "auto", Scope::plan(&central)).await?;
    let keep = Scope::Project {
        project: "keep".to_string(),
    };
    prefer(ax, "plan", keep.clone()).await?;
    prefer(ax, "auto", Scope::plan(&side)).await?;
    // and those set for everyone working the project, each plan and the other project
    prefer_for_everyone(ax, "plan", reef.clone()).await?;
    prefer_for_everyone(ax, "auto", Scope::plan(&central)).await?;
    prefer_for_everyone(ax, "auto", Scope::plan(&side)).await?;
    prefer_for_everyone(ax, "auto", keep.clone()).await?;
    // every revision each plan's row names, read before the rows go
    let backend = ax.service.store().backend();
    let mut revisions = Vec::new();
    for plan in [&central, &side] {
        let row = backend.plan(plan).await?.expect("the plan is listed");
        let named: Vec<RevisionKey> = [row.current, row.pending, row.retired, row.pages_current]
            .into_iter()
            .filter(|revision| *revision != 0)
            .map(|revision| RevisionKey::new(plan, revision))
            .collect();
        revisions.push(named);
    }
    let side_revisions = revisions.pop().expect("side's revisions");
    let central_revisions = revisions.pop().expect("central's revisions");
    assert!(
        !backend
            .edits("reef", "node/central/C3", None, 10)
            .await?
            .is_empty()
    );
    Ok(Filled {
        central,
        side,
        kept,
        objects,
        central_revisions,
        side_revisions,
        keep,
    })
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
    let filled = fill(&ax).await?;
    let (central, side, kept) = (&filled.central, &filled.side, &filled.kept);
    let backend = ax.service.store().backend();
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
    for key in filled
        .central_revisions
        .iter()
        .chain(&filled.side_revisions)
    {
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
    for object in &filled.objects {
        assert_eq!(backend.get_object(object).await?, None, "{object}");
    }
    // nor its comments, its notes, its plans' activity, or any of its histories
    for plan in [central, side] {
        assert!(backend.comments("reef", &plan.plan, None).await?.is_empty());
        assert!(backend.notes("reef", &plan.plan, None).await?.is_empty());
        assert!(backend.activity(plan, None, 10).await?.is_empty(), "{plan}");
    }
    // the project's own notes and pages and their activity among them (C168, C169)
    assert!(backend.notes("reef", "", None).await?.is_empty());
    let project_pages = RevisionKey {
        project: "reef".to_string(),
        plan: String::new(),
        revision: reef_service::PROJECT_PAGES_REVISION,
    };
    assert!(backend.pages(&project_pages, None).await?.is_empty());
    let every_plan = PlanName {
        project: "reef".to_string(),
        plan: String::new(),
    };
    assert!(backend.activity(&every_plan, None, 10).await?.is_empty());
    let subjects = [
        "node/central/C1",
        "node/central/C2",
        "node/central/C3",
        "node/side/X",
        "page/central/docs/intro.md",
        "note/central/a-trap",
        "note//a-trap",
        "page//design/shared.md",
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
    assert_eq!(scopes, [Scope::Own, filled.keep.clone()]);
    // and of those set for everyone, only the other project's
    assert!(backend.everyone_preferences("reef").await?.is_empty());
    assert_eq!(
        everyones_scopes(&ax).await?,
        std::slice::from_ref(&filled.keep)
    );
    // the other project keeps its plan, its node and the node's history
    assert_eq!(backend.plans("keep").await?.len(), 1);
    let (status, _): (_, serde_json::Value) = ax.client.get(&paths::node(kept, "K1")).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !backend
            .edits("keep", "node/main/K1", None, 10)
            .await?
            .is_empty()
    );
    // the removed plan is no plan, and the admins' log says who removed the project
    let (status, _): (_, serde_json::Value) = ax.client.get(&paths::plan(central)).await?;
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

/// Every row a plan keeps goes with it, in every table and the attachments' bucket: its nodes and
/// pages at every revision, its queue entries and their copies in the project's queue log, its
/// work records, revisions and their files, comments, decisions, attachments, test runs and
/// results, branch, docs, histories, activity, the loop held to it and every user's overrides
/// for it, those of nodes taken out of it included. Its project's other plan, the project's own
/// rows and logs, a loop over every plan, and another project's rows stay (C164)
///
/// # Arguments
///
/// * `ax` - The served service, its project `reef` a local repo with the plan `central`
pub async fn a_removed_plan_takes_every_row_with_it<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    let filled = fill(&ax).await?;
    let (central, side, kept) = (&filled.central, &filled.side, &filled.kept);
    let backend = ax.service.store().backend();
    // removed, the one node it has now is said to have gone
    let (status, removed) = remove_plan(&ax, central).await?;
    assert_eq!(status, StatusCode::OK, "{removed:?}");
    let gone = RemovedPlan {
        plan: central.clone(),
        nodes: 1,
    };
    assert_eq!(removed, PlanRemoved::Removed(gone));
    // its project lists the other plan alone, and nothing of it is left at any revision, while
    // the other plan keeps its nodes
    let plans: Vec<String> = backend
        .plans("reef")
        .await?
        .into_iter()
        .map(|row| row.name)
        .collect();
    assert_eq!(plans, ["side"]);
    for key in &filled.central_revisions {
        assert!(backend.nodes(key, None).await?.is_empty(), "{key:?}");
        assert!(backend.pages(key, None).await?.is_empty(), "{key:?}");
    }
    let row = backend.plan(side).await?.expect("the other plan is listed");
    let current = RevisionKey::new(side, row.current);
    assert_eq!(backend.nodes(&current, None).await?.len(), 1);
    // nor its queue entries, work records, branch or docs, while the other plan's and the
    // project's commands' last runs stay
    let queue: Vec<(String, String)> = backend
        .queue("reef")
        .await?
        .into_iter()
        .map(|row| (row.plan, row.id))
        .collect();
    assert_eq!(queue, [("side".to_string(), "X".to_string())]);
    let work: Vec<String> = backend
        .work("reef", None)
        .await?
        .into_iter()
        .map(|row| row.node)
        .collect();
    assert_eq!(work, ["side/X"]);
    assert!(!backend.test_commands("reef").await?.is_empty());
    assert!(backend.plan_branches("reef").await?.is_empty());
    assert!(backend.plan_docs("reef").await?.is_empty());
    // nor any of its nodes' own rows, of the node it has and those taken out
    for node in ["central/C1", "central/C2", "central/C3"] {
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
    for object in &filled.objects {
        assert_eq!(backend.get_object(object).await?, None, "{object}");
    }
    // nor its comments, notes, activity or histories, while the other plan's and the project's
    // stay
    assert!(backend.comments("reef", "central", None).await?.is_empty());
    assert!(backend.notes("reef", "central", None).await?.is_empty());
    assert!(backend.activity(central, None, 10).await?.is_empty());
    assert!(!backend.comments("reef", "side", None).await?.is_empty());
    assert!(!backend.activity(side, None, 10).await?.is_empty());
    // the project's own notes and pages among those that stay, with their history (C168,
    // C169)
    assert_eq!(backend.notes("reef", "", None).await?.len(), 1);
    assert_eq!(
        backend.edits("reef", "note//a-trap", None, 10).await?.len(),
        1
    );
    let project_pages = RevisionKey {
        project: "reef".to_string(),
        plan: String::new(),
        revision: reef_service::PROJECT_PAGES_REVISION,
    };
    assert_eq!(backend.pages(&project_pages, None).await?.len(), 1);
    assert_eq!(
        backend
            .edits("reef", "page//design/shared.md", None, 10)
            .await?
            .len(),
        1
    );
    for subject in [
        "node/central/C1",
        "node/central/C2",
        "node/central/C3",
        "page/central/docs/intro.md",
        "note/central/a-trap",
        "plan/central",
        "queue/central",
    ] {
        let edits = backend.edits("reef", subject, None, 10).await?;
        assert!(edits.is_empty(), "{subject}: {edits:?}");
    }
    for subject in ["node/side/X", "plan/side", "queue/side", "project", "loops"] {
        let edits = backend.edits("reef", subject, None, 10).await?;
        assert!(!edits.is_empty(), "{subject} keeps its history");
    }
    // the project's queue log keeps the other plan's entry alone
    let logged = backend.edits("reef", "queue", None, 10).await?;
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert!(logged[0].record.contains("reef/side/X"), "{logged:?}");
    // the loop held to it went, and the loop over every plan stays
    let panes: Vec<Pane> = ax
        .service
        .store()
        .loops()
        .await?
        .into_iter()
        .map(|held| held.pane)
        .collect();
    assert_eq!(panes, [Pane::Claude { pid: 8 }]);
    // only the user's override for it went
    let (_, preferences): (_, Preferences) = ax.client.get(paths::PREFERENCES).await?;
    let scopes: Vec<Scope> = preferences
        .set
        .into_iter()
        .map(|preference| preference.scope)
        .collect();
    let reef = Scope::Project {
        project: "reef".to_string(),
    };
    assert_eq!(
        scopes,
        [
            Scope::Own,
            filled.keep.clone(),
            reef.clone(),
            Scope::plan(side)
        ]
    );
    // and of those set for everyone, only the one for it went
    assert_eq!(
        everyones_scopes(&ax).await?,
        [filled.keep.clone(), reef, Scope::plan(side)]
    );
    // the other project keeps its plan, its node and the node's history
    assert_eq!(backend.plans("keep").await?.len(), 1);
    let (status, _): (_, serde_json::Value) = ax.client.get(&paths::node(kept, "K1")).await?;
    assert_eq!(status, StatusCode::OK);
    // the removed plan is no plan, the other one is, and the admins' log says who removed it
    let (status, _): (_, serde_json::Value) = ax.client.get(&paths::plan(central)).await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _): (_, serde_json::Value) = ax.client.get(&paths::plan(side)).await?;
    assert_eq!(status, StatusCode::OK);
    let (_, log): (_, HistoryPage) = ax.client.get(paths::USER_HISTORY).await?;
    let newest = log.edits.first().expect("the log keeps the removal");
    assert_eq!(newest.author.describe().as_deref(), Some(TESTER));
    assert_eq!(
        newest.edits,
        [Edited::PlanRemoved {
            project: "reef".to_string(),
            plan: "central".to_string(),
            nodes: 1,
        }]
    );
    // and a second removal finds no such plan
    let (status, again) = remove_plan(&ax, central).await?;
    assert_eq!(
        (status, again),
        (StatusCode::NOT_FOUND, PlanRemoved::NoSuchPlan)
    );
    Ok(())
}

/// A plan a loop over every plan of its project holds a node of is left as it was, its removal
/// naming the loop's pane and the node; once the loop stops, the plan goes (C164)
///
/// # Arguments
///
/// * `ax` - The served service, its project `reef` with the plan `central`
pub async fn a_plan_a_wide_loop_holds_is_left<B: Backend + 'static>(
    ax: Ax<B>,
) -> anyhow::Result<()> {
    let central = ax.plan.clone();
    put(&ax, &central, "C1").await?;
    let c1 = central.node("C1")?;
    // a loop over every plan of reef, holding C1
    let pane = Pane::Claude { pid: 9 };
    start_loop(&ax, &pane, None, "s9").await?;
    let hold = EditLoop {
        pane: pane.clone(),
        edit: LoopEdit::Hold {
            node: Some(c1.clone()),
            members: Vec::new(),
        },
    };
    let (status, held): (_, LoopEdited) = ax.client.post(paths::LOOPS, &hold).await?;
    assert_eq!(status, StatusCode::OK, "{held:?}");
    // its removal is refused, naming the pane and the node, and nothing goes
    let (status, refused) = remove_plan(&ax, &central).await?;
    let named = PlanRemoved::Held {
        pane: pane.clone(),
        node: c1.clone(),
    };
    assert_eq!((status, refused), (StatusCode::CONFLICT, named));
    let backend = ax.service.store().backend();
    assert_eq!(backend.plans("reef").await?.len(), 1);
    let (status, _): (_, serde_json::Value) = ax.client.get(&paths::node(&central, "C1")).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !backend
            .edits("reef", "node/central/C1", None, 10)
            .await?
            .is_empty()
    );
    // once the loop stops, the plan goes
    let stop = EditLoop {
        pane,
        edit: LoopEdit::Stop,
    };
    let (status, stopped): (_, LoopEdited) = ax.client.post(paths::LOOPS, &stop).await?;
    assert_eq!(status, StatusCode::OK, "{stopped:?}");
    let (status, removed) = remove_plan(&ax, &central).await?;
    assert_eq!(status, StatusCode::OK, "{removed:?}");
    assert!(backend.plans("reef").await?.is_empty());
    Ok(())
}

/// A plan's removal killed partway leaves the plan listed, with the rows it hadn't reached, and
/// removing it again, after a restart, finishes it, its project still registered (C164)
///
/// # Arguments
///
/// * `sx` - The service and its plan, `reef/central`
pub async fn a_plan_removal_killed_partway_is_finished_again<B: super::Reopen>(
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
    assert!(sx.service.remove_plan(asker, &sx.plan).await.is_err());
    // so the plan is still listed, its node's history gone and its work record still there
    let backend = sx.service.store().backend();
    assert!(backend.plan(&sx.plan).await?.is_some());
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
    let removed = sx.service.remove_plan(asker, &sx.plan).await?;
    let gone = RemovedPlan {
        plan: sx.plan.clone(),
        nodes: 1,
    };
    assert_eq!(removed, PlanRemoved::Removed(gone));
    // and, restarted once more, nothing of it is left, while its project is still registered
    let sx = sx.reopen().await?;
    let backend = sx.service.store().backend();
    assert!(sx.service.store().project("reef").await?.is_some());
    assert!(backend.plan(&sx.plan).await?.is_none());
    assert!(backend.work("reef", None).await?.is_empty());
    assert!(backend.queue("reef").await?.is_empty());
    assert!(backend.edits("reef", "queue", None, 10).await?.is_empty());
    assert!(
        backend
            .edits("reef", "queue/central", None, 10)
            .await?
            .is_empty()
    );
    Ok(())
}
