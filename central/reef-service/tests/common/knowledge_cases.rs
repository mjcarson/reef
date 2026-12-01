//! The service's index of a project's knowledge (C170): built from the store on a project's
//! first search, and kept current by every write, each case run over the twin and shoal
//!
//! Each case gives what it writes words of their own, so a search for one finds only what holds
//! it.

use reef_api::{
    Decided, DecisionKind, NewUser, NoteEdit, NoteEdited, Outcome, PlanRemoved, ProjectRemoved,
    RecordDecisions, User, UserAdded, UserRemoved, Via,
};
use reef_model::{NoteSpec, PlanName};
use reef_service::index::Scope;
use reef_service::{
    Asker, Backend, Checked, NodePut, NodeRemove, NodeWrite, PageEdit, PageEdited, PageWrite, Puts,
    WideOf,
};

use super::{Reopen, Sx, an_admin, work};

/// What a search found: each hit's scope and link, best first
type Found = Vec<(Scope, String)>;

/// Searches the case's project as a user, or as no one signed in
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `query` - The query
/// * `user` - Who asks, or `None` for no one signed in
async fn found<B: Backend>(sx: &Sx<B>, query: &str, user: Option<&str>) -> anyhow::Result<Found> {
    // every hit, by its scope and link
    let hits = sx.service.search(&sx.plan.project, query, user, 50).await?;
    Ok(hits.into_iter().map(|hit| (hit.scope, hit.link)).collect())
}

/// One hit of the case's plan
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `link` - The hit's link
fn in_plan<B>(sx: &Sx<B>, link: &str) -> Found {
    vec![(Scope::Plan(sx.plan.plan.clone()), link.to_string())]
}

/// A piece of work whose body holds a word
///
/// # Arguments
///
/// * `id` - The node's id
/// * `order` - Where it falls in its plan
/// * `word` - The word its body holds
fn saying(id: &str, order: u64, word: &str) -> NodeWrite {
    let mut node = work(id, order);
    node.body = format!("# {id}\n\nThe {word} is here.\n");
    node
}

/// Puts new nodes into a plan through the service, failing unless they are written
///
/// # Arguments
///
/// * `sx` - The service
/// * `plan` - The plan to put them in
/// * `nodes` - The nodes, each new
async fn put_new<B: Backend>(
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
        "not put: {answer:?}"
    );
    Ok(())
}

/// Puts a page of the case's plan, or of its project, failing unless it is written
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `project` - Whether the page is the project's rather than the plan's
/// * `path` - The page's path
/// * `text` - Its markdown
/// * `read` - The version its writer read, or `None` for a new page
async fn put_page<B: Backend>(
    sx: &Sx<B>,
    project: bool,
    path: &str,
    text: &str,
    read: Option<u64>,
) -> anyhow::Result<u64> {
    let edit = PageEdit::Put {
        page: PageWrite::new(path, text),
        read,
    };
    let edited = match project {
        true => {
            sx.service
                .edit_project_page(&sx.plan.project, edit, &reef_api::NOBODY)
                .await?
        }
        false => {
            sx.service
                .edit_page(&sx.plan, edit, &reef_api::NOBODY)
                .await?
        }
    };
    match edited {
        PageEdited::Applied {
            version: Some(version),
        } => Ok(version),
        other => anyhow::bail!("the page wasn't put: {other:?}"),
    }
}

/// A gotcha whose body holds a word
///
/// # Arguments
///
/// * `name` - The note's name
/// * `word` - The word its body holds
fn note(name: &str, word: &str) -> NoteSpec {
    NoteSpec {
        name: name.to_string(),
        note_type: "gotcha".to_string(),
        description: "One fact".to_string(),
        body: format!("Mind the {word}.\n"),
        ..NoteSpec::default()
    }
}

/// Puts a note of the case's plan, its project or a user, failing unless it is written
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `of` - Whose note it is: `None` for the plan's own
/// * `asker` - Who puts it
/// * `spec` - The note
async fn put_note<B: Backend>(
    sx: &Sx<B>,
    of: Option<WideOf<'_>>,
    asker: Asker<'_>,
    spec: NoteSpec,
) -> anyhow::Result<()> {
    let edit = NoteEdit::Put {
        note: spec,
        read: None,
    };
    let edited = match of {
        Some(of) => sx.service.edit_wide_note(of, edit, asker).await?,
        None => {
            sx.service
                .edit_note(&sx.plan, edit, &reef_api::NOBODY)
                .await?
        }
    };
    anyhow::ensure!(
        edited == NoteEdited::Applied { version: Some(1) },
        "not put: {edited:?}"
    );
    Ok(())
}

/// Keeps a plan a session asked approval for on a node, approved
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `id` - The node's id
/// * `plan` - The plan's markdown
async fn keep_decision<B: Backend>(sx: &Sx<B>, id: &str, plan: &str) -> anyhow::Result<()> {
    let decided = Decided {
        call: format!("toolu_{id}"),
        session: "s1".to_string(),
        via: Via::Terminal,
        asked_at: 1_000,
        answered_at: Some(2_000),
        kind: DecisionKind::Plan {
            plan: plan.to_string(),
            html: String::new(),
        },
        outcome: Some(Outcome::Approved),
        author: reef_api::Author::default(),
    };
    let record = RecordDecisions {
        decisions: vec![decided],
    };
    let node = sx.plan.node(id)?;
    sx.service
        .record_decisions(&node, record, &reef_api::NOBODY)
        .await?;
    Ok(())
}

/// Adds a user who isn't an admin, as an admin
///
/// # Arguments
///
/// * `sx` - The service
/// * `admin` - The admin who adds them
/// * `name` - Their name
async fn a_user<B: Backend>(sx: &Sx<B>, admin: &User, name: &str) -> anyhow::Result<User> {
    let new = NewUser {
        name: name.to_string(),
        password: "correct horse battery".to_string(),
        admin: false,
    };
    let asker = Asker {
        user: Some(admin),
        ..Asker::default()
    };
    match sx.service.add_user(new, asker).await? {
        UserAdded::Added(user) => Ok(user),
        UserAdded::NameTaken => anyhow::bail!("`{name}` was taken in a fresh service"),
    }
}

/// A node put, a page edited and a note removed are seen by the next search with no rebuild,
/// as is every other kind of write the index holds; and a user's own note is found by that user
/// alone
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn writes_are_searched_with_no_rebuild<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let nobody = Asker::default();
    // a node, a page and a note, each with a word of its own
    put_new(&sx, &sx.plan, vec![saying("C1", 0, "quokka")]).await?;
    let page = "# Design\n\n## Rows\n\nRows are zephyr fast.\n";
    let version = put_page(&sx, false, "design.md", page, None).await?;
    put_note(&sx, None, nobody, note("kumquat-facts", "kumquat")).await?;
    // the first search builds the index, which holds each
    assert_eq!(found(&sx, "quokka", None).await?, in_plan(&sx, "node:C1"));
    assert_eq!(
        found(&sx, "zephyr", None).await?,
        in_plan(&sx, "design.md#rows")
    );
    assert_eq!(
        found(&sx, "kumquat", None).await?,
        in_plan(&sx, "note:kumquat-facts")
    );
    // a node written around the service, which only a rebuild would read
    let hidden = saying("C9", 9, "pangolin");
    let put = sx.service.store().put(&sx.plan, hidden, None).await?;
    assert!(matches!(put, reef_service::Put::Applied { .. }), "{put:?}");
    // a node put, the page edited and the note removed, through the service
    put_new(&sx, &sx.plan, vec![saying("C2", 1, "wombat")]).await?;
    let page = "# Design\n\n## Rows\n\nRows are axolotl slow.\n";
    put_page(&sx, false, "design.md", page, Some(version)).await?;
    let removal = NoteEdit::Remove {
        name: "kumquat-facts".to_string(),
        read: 1,
    };
    let removed = sx
        .service
        .edit_note(&sx.plan, removal, &reef_api::NOBODY)
        .await?;
    assert_eq!(removed, NoteEdited::Applied { version: None });
    // each seen by the next search: the new node, the page's new text and not its old, and
    // the note no more
    assert_eq!(found(&sx, "wombat", None).await?, in_plan(&sx, "node:C2"));
    assert_eq!(
        found(&sx, "axolotl", None).await?,
        in_plan(&sx, "design.md#rows")
    );
    assert!(found(&sx, "zephyr", None).await?.is_empty());
    assert!(found(&sx, "kumquat", None).await?.is_empty());
    // with no rebuild: the node written around the service is still unknown to it
    assert!(found(&sx, "pangolin", None).await?.is_empty());
    // a project's page and a project's note, kept under the project
    put_page(
        &sx,
        true,
        "shared.md",
        "# Shared\n\nThe narwhal swims.\n",
        None,
    )
    .await?;
    let project = WideOf::Project(&sx.plan.project);
    put_note(&sx, Some(project), nobody, note("marmot-ways", "marmot")).await?;
    assert_eq!(
        found(&sx, "narwhal", None).await?,
        vec![(Scope::Project, "shared.md#shared".to_string())]
    );
    assert_eq!(
        found(&sx, "marmot", None).await?,
        vec![(Scope::Project, "note:marmot-ways".to_string())]
    );
    // a user's own note, found by their search alone
    let ada = an_admin(&sx.service).await?;
    a_user(&sx, &ada, "bob").await?;
    let asker = Asker {
        user: Some(&ada),
        ..Asker::default()
    };
    put_note(&sx, Some(WideOf::Mine), asker, note("tapir-tips", "tapir")).await?;
    assert_eq!(
        found(&sx, "tapir", Some("ada")).await?,
        vec![(
            Scope::User("ada".to_string()),
            "note:tapir-tips".to_string()
        )]
    );
    assert!(found(&sx, "tapir", Some("bob")).await?.is_empty());
    assert!(found(&sx, "tapir", None).await?.is_empty());
    // a decision kept on a node, found as the node's
    keep_decision(&sx, "C1", "# Ocelot plan\n\nTame the ocelot.\n").await?;
    assert_eq!(
        found(&sx, "ocelot", None).await?,
        in_plan(&sx, "node:C1#decision-1")
    );
    // and still nothing rebuilt it
    assert!(found(&sx, "pangolin", None).await?.is_empty());
    Ok(())
}

/// The index is built from the store alone, on a project's first search after a start: every
/// kind of document, each under its scope and link
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn the_index_is_built_from_the_store_after_a_start<B: Reopen>(
    sx: Sx<B>,
) -> anyhow::Result<()> {
    let nobody = Asker::default();
    // a node with a decision, a page with design choices and a plan's note
    put_new(&sx, &sx.plan, vec![saying("C1", 0, "quokka")]).await?;
    keep_decision(&sx, "C1", "# Ocelot plan\n\nTame the ocelot.\n").await?;
    let page = "# Design\n\n## Rows\n\nRows are zephyr fast.\n\n### Design choices\n\n\
                - **One write.** The heron waits.\n";
    put_page(&sx, false, "design.md", page, None).await?;
    put_note(&sx, None, nobody, note("kumquat-facts", "kumquat")).await?;
    // the project's page and note, and a user's own note
    put_page(
        &sx,
        true,
        "shared.md",
        "# Shared\n\nThe narwhal swims.\n",
        None,
    )
    .await?;
    let project = WideOf::Project(&sx.plan.project);
    put_note(&sx, Some(project), nobody, note("marmot-ways", "marmot")).await?;
    let ada = an_admin(&sx.service).await?;
    let asker = Asker {
        user: Some(&ada),
        ..Asker::default()
    };
    put_note(&sx, Some(WideOf::Mine), asker, note("tapir-tips", "tapir")).await?;
    // restarted, with nothing held in memory
    let sx = sx.reopen().await?;
    // the first search builds it from the store, and finds each by its scope and link
    let plan = Scope::Plan(sx.plan.plan.clone());
    let expected = [
        ("quokka", plan.clone(), "node:C1"),
        ("ocelot", plan.clone(), "node:C1#decision-1"),
        ("zephyr", plan.clone(), "design.md#rows"),
        ("heron", plan.clone(), "design.md#design-choices:1"),
        ("kumquat", plan.clone(), "note:kumquat-facts"),
        ("narwhal", Scope::Project, "shared.md#shared"),
        ("marmot", Scope::Project, "note:marmot-ways"),
        ("tapir", Scope::User("ada".to_string()), "note:tapir-tips"),
    ];
    for (word, scope, link) in expected {
        assert_eq!(
            found(&sx, word, Some("ada")).await?,
            vec![(scope, link.to_string())],
            "searching for {word}"
        );
    }
    Ok(())
}

/// Removing a node takes its decisions out with it, removing a plan its documents, removing a
/// user their own notes, and removing the project its index
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn removals_drop_their_documents<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let ada = an_admin(&sx.service).await?;
    let admin = Asker {
        user: Some(&ada),
        ..Asker::default()
    };
    // a node with a decision, another plan's node, and a user's own note
    put_new(&sx, &sx.plan, vec![saying("C1", 0, "quokka")]).await?;
    keep_decision(&sx, "C1", "# Ocelot plan\n\nTame the ocelot.\n").await?;
    let side = PlanName::new(sx.plan.project.as_str(), "side")?;
    sx.service.add_plan(&side, &reef_api::NOBODY).await?;
    put_new(&sx, &side, vec![saying("S1", 0, "wombat")]).await?;
    let bob = a_user(&sx, &ada, "bob").await?;
    let as_bob = Asker {
        user: Some(&bob),
        ..Asker::default()
    };
    put_note(&sx, Some(WideOf::Mine), as_bob, note("tapir-tips", "tapir")).await?;
    // each found by the search that builds the index
    assert_eq!(found(&sx, "ocelot", None).await?.len(), 1);
    assert_eq!(
        found(&sx, "wombat", None).await?,
        vec![(Scope::Plan("side".to_string()), "node:S1".to_string())]
    );
    assert_eq!(found(&sx, "tapir", Some("bob")).await?.len(), 1);
    // the node removed, and its decision with it
    let removal = Puts {
        puts: Vec::new(),
        removes: vec![NodeRemove::new("C1", 1)],
    };
    let answer = sx
        .service
        .batch(&sx.plan, removal, &reef_api::NOBODY)
        .await?;
    assert!(matches!(answer, Checked::Applied { .. }), "{answer:?}");
    assert!(found(&sx, "quokka", None).await?.is_empty());
    assert!(found(&sx, "ocelot", None).await?.is_empty());
    // the other plan removed, and its node with it
    let removed = sx.service.remove_plan(admin, &side).await?;
    assert!(matches!(removed, PlanRemoved::Removed(_)), "{removed:?}");
    assert!(found(&sx, "wombat", None).await?.is_empty());
    // the user removed, and their note with them
    let removed = sx.service.remove_user(admin, "bob").await?;
    assert!(
        matches!(removed, UserRemoved::Removed { .. }),
        "{removed:?}"
    );
    assert!(found(&sx, "tapir", Some("bob")).await?.is_empty());
    // the project removed, and its index with it, so a search finds no project to build
    let removed = sx.service.remove_project(admin, &sx.plan.project).await?;
    assert!(matches!(removed, ProjectRemoved::Removed(_)), "{removed:?}");
    assert!(found(&sx, "anything", None).await.is_err());
    Ok(())
}
