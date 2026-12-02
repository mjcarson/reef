//! Promotion's cases over the service: what a plan's merge promotes to its project, what it lists
//! for review, and the register entries a project keeps (C174)
//!
//! Each case's plan, `reef/central`, follows a branch of its project's repo, `b2`, then is moved
//! back onto the project's own, as `reef plan branch --merged` or `--clear` would move it.

use reef_api::{
    Branched, Change, Edited, HistoryQuery, ListedAs, NoteEdit, NoteEdited, Promote, Promoted,
    Promotion, PromotionKind, PromotionState, ReviewAct, StoredNote,
};
use reef_model::{NoteSpec, PlanName, Status};
use reef_service::{
    Asker, Backend, Checked, NodePut, NodeWrite, PageEdit, PageEdited, PageWrite, WideOf,
};
use std::time::Duration;

use super::{Sx, an_admin, git, work};

/// A note, flagged to promote or not, linking what it is given
///
/// # Arguments
///
/// * `name` - The note's name
/// * `promote` - Whether it is flagged to promote
/// * `links` - What it links
fn note(name: &str, promote: bool, links: &[&str]) -> NoteSpec {
    NoteSpec {
        name: name.to_string(),
        note_type: "gotcha".to_string(),
        description: format!("What {name} says"),
        links: links.iter().map(|link| link.to_string()).collect(),
        promote,
        body: format!("All about {name}.\n"),
        written: None,
    }
}

/// A node of a kind and a status, as a put writes it
///
/// # Arguments
///
/// * `id` - The node's id
/// * `order` - Where it falls in the order its plan was written in
/// * `kind` - Its kind's key
/// * `status` - Its status, if written
fn kinded(id: &str, order: u64, kind: &str, status: Option<Status>) -> NodeWrite {
    let mut node = work(id, order);
    node.spec.kind = reef_model::NodeKind::parse(kind);
    node.spec.status = status;
    node
}

/// Puts new nodes in a plan, failing unless they are written
///
/// # Arguments
///
/// * `sx` - The service
/// * `plan` - The plan
/// * `nodes` - The nodes
async fn put_nodes<B: Backend>(
    sx: &Sx<B>,
    plan: &PlanName,
    nodes: Vec<NodeWrite>,
) -> anyhow::Result<()> {
    let puts = nodes
        .into_iter()
        .map(|node| NodePut::new(node, None))
        .collect();
    let answer = sx.service.put(plan, puts, &reef_api::NOBODY).await?;
    anyhow::ensure!(
        matches!(answer, Checked::Applied { .. }),
        "the nodes weren't put: {answer:?}"
    );
    Ok(())
}

/// Writes a plan's note, failing unless it is written, and gives its version
///
/// # Arguments
///
/// * `sx` - The service
/// * `plan` - The plan
/// * `edit` - The note's edit
async fn note_in<B: Backend>(
    sx: &Sx<B>,
    plan: &PlanName,
    edit: NoteEdit,
) -> anyhow::Result<Option<u64>> {
    match sx.service.edit_note(plan, edit, &reef_api::NOBODY).await? {
        NoteEdited::Applied { version } => Ok(version),
        other => anyhow::bail!("the note wasn't written: {other:?}"),
    }
}

/// Writes one of the project's notes, failing unless it is written, and gives its version
///
/// # Arguments
///
/// * `sx` - The service
/// * `note` - The note
/// * `read` - The version its writer read, or `None` for a new one
async fn project_note<B: Backend>(
    sx: &Sx<B>,
    note: NoteSpec,
    read: Option<u64>,
) -> anyhow::Result<u64> {
    let edit = NoteEdit::Put { note, read };
    let of = WideOf::Project(&sx.plan.project);
    match sx
        .service
        .edit_wide_note(of, edit, Asker::default())
        .await?
    {
        NoteEdited::Applied {
            version: Some(version),
        } => Ok(version),
        other => anyhow::bail!("the project's note wasn't written: {other:?}"),
    }
}

/// Writes a page of a plan, failing unless it is written, and gives its version
///
/// # Arguments
///
/// * `sx` - The service
/// * `plan` - The plan
/// * `edit` - The page's edit
async fn page_in<B: Backend>(
    sx: &Sx<B>,
    plan: &PlanName,
    edit: PageEdit,
) -> anyhow::Result<Option<u64>> {
    match sx.service.edit_page(plan, edit, &reef_api::NOBODY).await? {
        PageEdited::Applied { version } => Ok(version),
        other => anyhow::bail!("the page wasn't written: {other:?}"),
    }
}

/// A plan's new page's edit
///
/// # Arguments
///
/// * `path` - The page's path
/// * `text` - Its markdown
fn new_page(path: &str, text: &str) -> PageEdit {
    PageEdit::Put {
        page: PageWrite::new(path, text),
        read: None,
    }
}

/// A plan's new note's edit
///
/// # Arguments
///
/// * `note` - The note
fn new_note(note: NoteSpec) -> NoteEdit {
    NoteEdit::Put { note, read: None }
}

/// Moves a plan onto a branch of its own, `b2`, which the case's repo gains, then back onto its
/// project's own branch, giving what the second change promoted
///
/// # Arguments
///
/// * `sx` - The service
/// * `plan` - The plan
async fn merge<B: Backend>(sx: &Sx<B>, plan: &PlanName) -> anyhow::Result<Promotion> {
    // a branch of the repo's, made once
    if !git::succeeds(&sx.repo, &["rev-parse", "--verify", "-q", "refs/heads/b2"])? {
        git::run(&sx.repo, &["branch", "b2"])?;
    }
    let asker = Asker::default();
    // onto the branch, which promotes nothing
    let branched = sx
        .service
        .set_plan_branch(plan, Some("b2".to_string()), &asker)
        .await?;
    match branched {
        Branched::Applied {
            promotion: None, ..
        } => {}
        other => anyhow::bail!("following `b2` wasn't applied alone: {other:?}"),
    }
    // and back onto the project's own, a merge
    match sx.service.set_plan_branch(plan, None, &asker).await? {
        Branched::Applied {
            changed: true,
            promotion: Some(promotion),
            ..
        } => Ok(promotion),
        other => anyhow::bail!("the merge promoted nothing: {other:?}"),
    }
}

/// The project's notes, by name
///
/// # Arguments
///
/// * `sx` - The service
async fn project_notes<B: Backend>(sx: &Sx<B>) -> anyhow::Result<Vec<StoredNote>> {
    let of = WideOf::Project(&sx.plan.project);
    sx.service.wide_notes(of, Asker::default()).await
}

/// The items a plan's merge listed, by their links and states
///
/// # Arguments
///
/// * `sx` - The service
/// * `plan` - The plan
/// * `all` - Whether to list the decided ones too
async fn listed<B: Backend>(
    sx: &Sx<B>,
    plan: &PlanName,
    all: bool,
) -> anyhow::Result<Vec<(String, PromotionState)>> {
    let items = sx.service.promotions(plan, all).await?;
    Ok(items
        .into_iter()
        .map(|item| (item.item, item.state))
        .collect())
}

/// Promotes or leaves one of a plan's items
///
/// # Arguments
///
/// * `sx` - The service
/// * `plan` - The plan
/// * `item` - The item's link
/// * `leave` - Whether to leave it
async fn decide<B: Backend>(
    sx: &Sx<B>,
    plan: &PlanName,
    item: &str,
    leave: bool,
) -> anyhow::Result<Promoted> {
    let request = Promote {
        item: item.to_string(),
        leave,
    };
    sx.service.promote(plan, request, &reef_api::NOBODY).await
}

/// A merge onto the project's own branch copies each flagged note and page to the project, each
/// project copy's history naming the plan, the node and the commit it came from, and tells the
/// plan's followers (C174)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_merge_promotes_flagged_notes_and_pages<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let plan = sx.plan.clone();
    // a page a done feature names, flagged, and one not, a flagged note linking the feature and
    // one not
    page_in(&sx, &plan, new_page("design/x.md", "# X\n\nThe design.\n")).await?;
    page_in(&sx, &plan, new_page("design/y.md", "# Y\n\nAnother.\n")).await?;
    let mut feature = kinded("C3", 0, "feature", Some(Status::Done));
    feature.spec.docs = vec!["design/x.md".to_string()];
    put_nodes(&sx, &plan, vec![feature]).await?;
    let flag = PageEdit::Flag {
        path: "design/x.md".to_string(),
        promote: true,
    };
    page_in(&sx, &plan, flag).await?;
    note_in(&sx, &plan, new_note(note("a-trap", true, &["node:C3"]))).await?;
    note_in(&sx, &plan, new_note(note("b-tip", false, &[]))).await?;
    // the page's flag is listed with the plan's pages, and its history keeps it
    let pages = sx.service.pages(&plan).await?;
    assert_eq!(pages.promote, ["design/x.md"]);
    // merged, each flagged one going at once, the rest listed
    let mut changes = sx.service.changes();
    let promotion = merge(&sx, &plan).await?;
    assert_eq!(promotion.promoted, ["note:a-trap", "design/x.md"]);
    assert!(promotion.held.is_empty(), "{promotion:?}");
    assert_eq!(promotion.listed, 5, "{promotion:?}");
    // the project keeps the note, not flagged, and the page
    let notes = project_notes(&sx).await?;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].note, note("a-trap", false, &["node:C3"]));
    let page = sx.service.project_page("reef", "design/x.md").await?;
    assert_eq!(
        page.map(|page| page.text).as_deref(),
        Some("# X\n\nThe design.\n")
    );
    assert!(
        sx.service
            .project_page("reef", "design/y.md")
            .await?
            .is_none()
    );
    // each copy's history names the plan, the node and the commit it came from
    let head = git::run(&sx.repo, &["rev-parse", "HEAD"])?;
    let promoted = Edited::Promoted {
        plan: "central".to_string(),
        node: Some("C3".to_string()),
        commit: Some(head),
    };
    let query = HistoryQuery::default();
    let of = WideOf::Project("reef");
    let history = sx
        .service
        .wide_note_history(of, "a-trap", &query, Asker::default())
        .await?;
    assert_eq!(history.edits[0].edits, [Edited::Added, promoted.clone()]);
    let history = sx
        .service
        .project_page_history("reef", "design/x.md", &query)
        .await?;
    assert_eq!(history.edits[0].edits, [Edited::Added, promoted]);
    // and the plan's followers are told its list changed
    let told = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match changes.recv().await {
                Ok(Change::PromotionsChanged { plan: told }) => break told,
                Ok(_) => continue,
                Err(error) => panic!("the stream ended: {error}"),
            }
        }
    })
    .await?;
    assert_eq!(told, plan);
    // the promoted ones are decided, the rest open
    let items = listed(&sx, &plan, true).await?;
    let open = PromotionState::Open;
    let expected = vec![
        ("design/x.md".to_string(), PromotionState::Promoted),
        ("design/y.md".to_string(), open),
        ("node:C3".to_string(), open),
        ("note:a-trap".to_string(), PromotionState::Promoted),
        ("note:b-tip".to_string(), open),
    ];
    assert_eq!(items, expected);
    Ok(())
}

/// A merge lists the plan's other notes and pages, its done features and its issues, which are
/// promoted or left an item at a time, a decided item never listed again, and a merge again lists
/// nothing it listed before (C174)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_merge_lists_the_rest_for_review_once<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let plan = sx.plan.clone();
    // a note, a page, a done feature, an open one and an open issue
    note_in(&sx, &plan, new_note(note("b-tip", false, &[]))).await?;
    page_in(&sx, &plan, new_page("design/y.md", "# Y\n\nAnother.\n")).await?;
    let nodes = vec![
        kinded("C3", 0, "feature", Some(Status::Done)),
        kinded("C4", 1, "feature", None),
        kinded("C5", 2, "issue", None),
    ];
    put_nodes(&sx, &plan, nodes).await?;
    // merged, nothing flagged, so all of it but the open feature is listed
    let promotion = merge(&sx, &plan).await?;
    assert!(promotion.promoted.is_empty(), "{promotion:?}");
    assert_eq!(promotion.listed, 4);
    let items = sx.service.promotions(&plan, false).await?;
    let seen: Vec<(&str, PromotionKind, ListedAs, &str)> = items
        .iter()
        .map(|item| {
            (
                item.item.as_str(),
                item.kind,
                item.listed,
                item.title.as_str(),
            )
        })
        .collect();
    let expected = [
        ("design/y.md", PromotionKind::Page, ListedAs::New, "Y"),
        (
            "node:C3",
            PromotionKind::Feature,
            ListedAs::Work,
            "Feature 3 Some work",
        ),
        (
            "node:C5",
            PromotionKind::Issue,
            ListedAs::Work,
            "Issue 5 Some work",
        ),
        (
            "note:b-tip",
            PromotionKind::Note,
            ListedAs::New,
            "What b-tip says",
        ),
    ];
    assert_eq!(seen, expected);
    // one promoted and one left, each decided
    let promoted = decide(&sx, &plan, "note:b-tip", false).await?;
    assert!(
        matches!(
            &promoted,
            Promoted::Applied {
                kind: PromotionKind::Note,
                version: Some(1),
                replaced: false,
                ..
            }
        ),
        "{promoted:?}"
    );
    let left = decide(&sx, &plan, "design/y.md", true).await?;
    assert_eq!(
        left,
        Promoted::Left {
            item: "design/y.md".to_string()
        }
    );
    let open = PromotionState::Open;
    let expected = vec![("node:C3".to_string(), open), ("node:C5".to_string(), open)];
    assert_eq!(listed(&sx, &plan, false).await?, expected);
    // a decided item can't be left again, nor one never listed
    let again = decide(&sx, &plan, "design/y.md", true).await?;
    assert!(matches!(again, Promoted::Unknown { .. }), "{again:?}");
    let unlisted = decide(&sx, &plan, "node:C4", true).await?;
    assert!(matches!(unlisted, Promoted::Unknown { .. }), "{unlisted:?}");
    // and an open feature isn't work a register keeps
    let open_feature = decide(&sx, &plan, "node:C4", false).await?;
    assert!(
        matches!(open_feature, Promoted::Unknown { .. }),
        "{open_feature:?}"
    );
    // a merge again lists nothing it listed before
    let promotion = merge(&sx, &plan).await?;
    assert_eq!(promotion.listed, 0, "{promotion:?}");
    assert_eq!(listed(&sx, &plan, false).await?, expected);
    // and the plan's history kept each act
    let all = listed(&sx, &plan, true).await?;
    assert_eq!(all.len(), 4, "{all:?}");
    Ok(())
}

/// A promoted feature or issue is kept as a register entry, which every other plan's register of
/// its kind lists, its node's history saying where it went, and which outlives its plan (C174)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn promoted_work_outlives_its_plan<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    // a second plan with a done feature and an open issue, merged
    let app = PlanName::new("reef", "app")?;
    sx.service.add_plan(&app, &reef_api::NOBODY).await?;
    let nodes = vec![
        kinded("C21", 0, "feature", Some(Status::Done)),
        kinded("C22", 1, "issue", None),
    ];
    put_nodes(&sx, &app, nodes).await?;
    merge(&sx, &app).await?;
    // each promoted as a register entry
    for item in ["node:C21", "node:C22"] {
        let promoted = decide(&sx, &app, item, false).await?;
        assert!(matches!(promoted, Promoted::Applied { .. }), "{promoted:?}");
    }
    let entries = sx.service.registers("reef").await?;
    let seen: Vec<(String, Option<u32>, bool, &str)> = entries
        .iter()
        .map(|entry| (entry.key(), entry.number, entry.done, entry.text.as_str()))
        .collect();
    let expected = [
        (
            "app/C21".to_string(),
            Some(21),
            true,
            "<p>With C21, it is there.</p>\n",
        ),
        (
            "app/C22".to_string(),
            Some(22),
            false,
            "<p>Without C22, something is missing.</p>\n",
        ),
    ];
    assert_eq!(seen, expected);
    // the feature's own history says it was promoted
    let node = reef_model::NodeName::new(app.clone(), "C21")?;
    let history = sx
        .service
        .node_history(&node, &HistoryQuery::default())
        .await?;
    assert!(
        matches!(&history.edits[0].edits[..], [Edited::Promoted { plan, .. }] if plan == "app"),
        "{history:?}"
    );
    // the other plan's book lists the registers, and its features' chapter lists the entry
    put_nodes(&sx, &sx.plan, vec![work("R", 0)]).await?;
    let book = sx.service.read(&sx.plan, None).await?;
    let paths: Vec<Option<String>> = book
        .chapters()
        .iter()
        .map(|chapter| chapter.path.clone())
        .collect();
    assert!(
        paths.contains(&Some("registers/feature.md".to_string())),
        "{paths:?}"
    );
    let text = sx
        .service
        .chapter(&sx.plan, "registers/feature.md", None)
        .await?
        .expect("a features' chapter");
    let html: String = text
        .runs
        .iter()
        .map(|run| match run {
            reef_model::Run::Html { html } => html.clone(),
            other => format!("{other:?}"),
        })
        .collect();
    assert!(html.contains("From merged plans"), "{html}");
    assert!(html.contains("app/C21"), "{html}");
    // removing the plan leaves its entries
    let admin = an_admin(&sx.service).await?;
    let asker = Asker {
        user: Some(&admin),
        ..Default::default()
    };
    sx.service.remove_plan(asker, &app).await?;
    let entries = sx.service.registers("reef").await?;
    assert_eq!(entries.len(), 2, "{entries:?}");
    Ok(())
}

/// A note is promoted by hand at any time, its plan unmerged, and is listed as decided, so a merge
/// never lists it (C174)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_note_is_promoted_by_hand<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let plan = sx.plan.clone();
    note_in(&sx, &plan, new_note(note("c-way", false, &[]))).await?;
    // promoted with no merge
    let promoted = decide(&sx, &plan, "note:c-way", false).await?;
    assert!(
        matches!(
            promoted,
            Promoted::Applied {
                replaced: false,
                ..
            }
        ),
        "{promoted:?}"
    );
    let notes = project_notes(&sx).await?;
    assert_eq!(notes[0].note, note("c-way", false, &[]));
    // decided already, so not open
    let all = listed(&sx, &plan, true).await?;
    assert_eq!(all, [("note:c-way".to_string(), PromotionState::Promoted)]);
    assert!(listed(&sx, &plan, false).await?.is_empty());
    // edited in the plan since, and merged, it isn't listed again
    let mut edited = note("c-way", false, &[]);
    edited.body = "Changed.\n".to_string();
    let put = NoteEdit::Put {
        note: edited,
        read: Some(1),
    };
    note_in(&sx, &plan, put).await?;
    let promotion = merge(&sx, &plan).await?;
    assert_eq!(promotion.listed, 0, "{promotion:?}");
    // and a promotion of a note the plan hasn't says so
    let ghost = decide(&sx, &plan, "note:ghost", false).await?;
    assert!(matches!(ghost, Promoted::Unknown { .. }), "{ghost:?}");
    Ok(())
}

/// A flagged note or page whose name the project has goes over the project's when it is a fork
/// of the project's version now, and is held for review as a conflict where the project's moved
/// since, or as taken where it forked nothing; an unedited fork promotes nothing (C174)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn forks_update_the_project_unless_it_moved<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let plan = sx.plan.clone();
    // the project's notes, each at version 1
    for name in ["p-one", "p-two", "p-three", "p-four"] {
        project_note(&sx, note(name, false, &[]), None).await?;
    }
    // forks of three, the first and second edited, then the project's second edited since
    let mut one = note("p-one", false, &[]);
    one.body = "The plan's word.\n".to_string();
    note_in(&sx, &plan, NoteEdit::Fork { note: one, from: 1 }).await?;
    let mut two = note("p-two", false, &[]);
    two.body = "The plan's other word.\n".to_string();
    note_in(&sx, &plan, NoteEdit::Fork { note: two, from: 1 }).await?;
    let four = note("p-four", false, &[]);
    note_in(
        &sx,
        &plan,
        NoteEdit::Fork {
            note: four,
            from: 1,
        },
    )
    .await?;
    let mut theirs = note("p-two", false, &[]);
    theirs.body = "The project's own word.\n".to_string();
    project_note(&sx, theirs, Some(1)).await?;
    // a fork is flagged, whatever was written
    let forked = sx.service.note(&plan, "p-one", Asker::default()).await?;
    assert!(forked.is_some_and(|note| note.note.promote));
    // a fork of a version the project moved on from is stale, as is one of a note it hasn't
    let stale = NoteEdit::Fork {
        note: note("p-three", false, &[]),
        from: 9,
    };
    let edited = sx
        .service
        .edit_note(&plan, stale, &reef_api::NOBODY)
        .await?;
    assert!(matches!(edited, NoteEdited::Stale { .. }), "{edited:?}");
    // a note of the plan's own at a name the project has, flagged, saying otherwise, is no fork
    let mut three = note("p-three", true, &[]);
    three.body = "The plan's own p-three.\n".to_string();
    note_in(&sx, &plan, new_note(three)).await?;
    // a project's page forked into the plan, edited, flagged as a fork is
    let edit = PageEdit::Put {
        page: PageWrite::new("design/z.md", "# Z\n\nThe project's.\n"),
        read: None,
    };
    let edited = sx
        .service
        .edit_project_page("reef", edit, &reef_api::NOBODY)
        .await?;
    assert_eq!(edited, PageEdited::Applied { version: Some(1) });
    let fork = PageEdit::Fork {
        page: PageWrite::new("design/z.md", "# Z\n\nThe plan's.\n"),
        from: 1,
    };
    page_in(&sx, &plan, fork).await?;
    assert_eq!(sx.service.pages(&plan).await?.promote, ["design/z.md"]);
    // merged: the forks of what the project left as it was go over it, and the rest are held
    let promotion = merge(&sx, &plan).await?;
    assert_eq!(promotion.promoted, ["note:p-one", "design/z.md"]);
    let held: Vec<(&str, ListedAs)> = promotion
        .held
        .iter()
        .map(|item| (item.item.as_str(), item.listed))
        .collect();
    assert_eq!(
        held,
        [
            ("note:p-three", ListedAs::Taken),
            ("note:p-two", ListedAs::Conflict)
        ]
    );
    assert!(promotion.held.iter().all(|item| item.held.is_some()));
    // the project's first note and its page are the plan's now, its second its own still
    let notes = project_notes(&sx).await?;
    let body = |name: &str| {
        notes
            .iter()
            .find(|note| note.note.name == name)
            .map(|note| note.note.body.clone())
    };
    assert_eq!(body("p-one").as_deref(), Some("The plan's word.\n"));
    assert_eq!(body("p-two").as_deref(), Some("The project's own word.\n"));
    let page = sx.service.project_page("reef", "design/z.md").await?;
    assert_eq!(
        page.map(|page| page.text).as_deref(),
        Some("# Z\n\nThe plan's.\n")
    );
    // the unedited fork was the project's already, so it isn't listed
    let items = listed(&sx, &plan, true).await?;
    assert!(
        !items.iter().any(|(item, _)| item == "note:p-four"),
        "{items:?}"
    );
    // a held one promoted by hand replaces the project's, whose history keeps the one it was
    let promoted = decide(&sx, &plan, "note:p-two", false).await?;
    assert!(
        matches!(promoted, Promoted::Applied { replaced: true, .. }),
        "{promoted:?}"
    );
    let notes = project_notes(&sx).await?;
    let two = notes.iter().find(|note| note.note.name == "p-two");
    assert_eq!(
        two.map(|note| note.note.body.as_str()),
        Some("The plan's other word.\n")
    );
    let history = sx
        .service
        .wide_note_history(
            WideOf::Project("reef"),
            "p-two",
            &HistoryQuery::default(),
            Asker::default(),
        )
        .await?;
    assert_eq!(history.edits.len(), 3, "{history:?}");
    // and the plan's own history says what was listed, held and promoted, the newest first
    let history = sx
        .service
        .plan_history(&plan, &HistoryQuery::default())
        .await?;
    let acts: Vec<Vec<Edited>> = history
        .edits
        .iter()
        .map(|logged| logged.edits.clone())
        .collect();
    let review = |item: &str, act: ReviewAct| Edited::Review {
        item: item.to_string(),
        act,
    };
    assert_eq!(acts[0], [review("note:p-two", ReviewAct::Promoted)]);
    assert_eq!(
        acts[1],
        [
            review("note:p-three", ReviewAct::Held),
            review("note:p-two", ReviewAct::Held)
        ]
    );
    assert!(
        acts.iter()
            .any(|edits| edits.contains(&review("design/z.md", ReviewAct::Promoted))),
        "{acts:?}"
    );
    Ok(())
}

/// An item of a plan as it stands, its fork kept, once its note is taken out and added again is
/// new, with no fork and no review (C174)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_note_taken_out_and_added_again_is_new<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let plan = sx.plan.clone();
    project_note(&sx, note("p-one", false, &[]), None).await?;
    let mut one = note("p-one", false, &[]);
    one.body = "Forked.\n".to_string();
    note_in(&sx, &plan, NoteEdit::Fork { note: one, from: 1 }).await?;
    // taken out, and a note of its name added again, flagged
    let remove = NoteEdit::Remove {
        name: "p-one".to_string(),
        read: 1,
    };
    note_in(&sx, &plan, remove).await?;
    let mut again = note("p-one", true, &[]);
    again.body = "Written anew.\n".to_string();
    note_in(&sx, &plan, new_note(again)).await?;
    // so a merge holds it as taken, not an update of the project's
    let promotion = merge(&sx, &plan).await?;
    assert!(promotion.promoted.is_empty(), "{promotion:?}");
    assert_eq!(promotion.held.len(), 1, "{promotion:?}");
    assert_eq!(promotion.held[0].listed, ListedAs::Taken);
    Ok(())
}

/// What a merge left for review is told apart from a change onto any other branch: following the
/// project's own branch by its name merges, as following none does (C174)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn following_the_projects_branch_by_name_merges<B: Backend>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    let plan = sx.plan.clone();
    note_in(&sx, &plan, new_note(note("a-trap", true, &[]))).await?;
    git::run(&sx.repo, &["branch", "b2"])?;
    let asker = Asker::default();
    sx.service
        .set_plan_branch(&plan, Some("b2".to_string()), &asker)
        .await?;
    // the repo's own branch, by the name its main worktree has checked out
    let own = git::run(&sx.repo, &["branch", "--show-current"])?;
    let branched = sx.service.set_plan_branch(&plan, Some(own), &asker).await?;
    match branched {
        Branched::Applied {
            promotion: Some(promotion),
            ..
        } => assert_eq!(promotion.promoted, ["note:a-trap"]),
        other => panic!("following the project's branch by name didn't merge: {other:?}"),
    }
    Ok(())
}
