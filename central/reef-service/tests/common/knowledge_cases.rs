//! The service's index of a project's knowledge (C170): built from the store on a project's
//! first search, and kept current by every write, each case run over the twin and shoal
//!
//! Each case gives what it writes words of their own, so a search for one finds only what holds
//! it. A search by meaning (C178) is run with [`Concepts`], a toy model whose dimensions are
//! groups of words that mean the same, so a query that shares no word with its answer finds it by
//! meaning alone.

use reef_api::{
    Decided, DecisionKind, GrepQuery, NewUser, NoteEdit, NoteEdited, NoteScope, Outcome,
    PlanRemoved, ProjectRemoved, RecordDecisions, SearchQuery, User, UserAdded, UserRemoved, Via,
};
use reef_model::{NodeKind, NoteSpec, PlanName, Status};
use reef_service::index::{Document, Scope};
use reef_service::semantic::weights::{Taken, Weights};
use reef_service::semantic::{Embedder, windows};
use reef_service::service::CODE_INDEX_UNUSED_FOR;
use reef_service::{
    Asker, Backend, BadSearch, Checked, NodePut, NodeRemove, NodeWrite, NotListed, PageEdit,
    PageEdited, PageWrite, Puts, WideOf,
};

use super::{Reopen, Sx, an_admin, now_ms, work};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The groups of words a [`Concepts`] model knows, each a dimension: words in one group mean the
/// same, and no two groups share a stem
const CONCEPTS: [&[&str]; 3] = [
    &[
        "credential",
        "credentials",
        "passphrase",
        "passphrases",
        "password",
        "passwords",
    ],
    &["hashed", "kept", "saved", "stored"],
    &["canvas", "drawing", "picture", "sketch"],
];

/// A toy model: a text's vector counts its words of each of [`CONCEPTS`]' groups, beside a
/// constant dimension every text has, so a text of no group's words is still a vector
#[derive(Default)]
pub struct Concepts {
    /// How many documents it has embedded
    embedded: AtomicUsize,
}

impl Concepts {
    /// How many documents it has embedded
    pub fn embedded(&self) -> usize {
        self.embedded.load(Ordering::SeqCst)
    }

    /// A text's vector, normalised
    ///
    /// # Arguments
    ///
    /// * `text` - The text
    fn vector(text: &str) -> Vec<f32> {
        // each group's words counted, then the constant dimension
        let mut vector = vec![0f32; CONCEPTS.len() + 1];
        for word in text.split(|c: char| !c.is_alphanumeric()) {
            let word = word.to_lowercase();
            if let Some(at) = CONCEPTS
                .iter()
                .position(|group| group.contains(&word.as_str()))
            {
                vector[at] += 1.0;
            }
        }
        vector[CONCEPTS.len()] = 0.5;
        let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
        vector.iter().map(|x| x / norm).collect()
    }
}

impl Embedder for Concepts {
    /// Its name, which its vectors are kept with
    fn model(&self) -> &str {
        "toy/concepts"
    }

    /// One dimension a group, and the constant one
    fn dims(&self) -> usize {
        CONCEPTS.len() + 1
    }

    /// A document's whole text, one window
    ///
    /// # Arguments
    ///
    /// * `doc` - The document
    fn windows(&self, doc: &Document) -> anyhow::Result<Vec<String>> {
        // a document is counted as embedded once its windows are asked for
        self.embedded.fetch_add(1, Ordering::SeqCst);
        Ok(vec![windows::text(doc)])
    }

    /// Each window's vector
    ///
    /// # Arguments
    ///
    /// * `windows` - The windows
    fn passages(&self, windows: &[String]) -> anyhow::Result<Vec<f32>> {
        Ok(windows
            .iter()
            .flat_map(|text| Concepts::vector(text))
            .collect())
    }

    /// A query's vector
    ///
    /// # Arguments
    ///
    /// * `text` - The query
    fn query(&self, text: &str) -> anyhow::Result<Vec<f32>> {
        Ok(Concepts::vector(text))
    }
}

/// Gives a service the toy model, answering it to count what it embeds
///
/// # Arguments
///
/// * `sx` - The service
fn with_concepts<B: Backend>(sx: &Sx<B>) -> Arc<Concepts> {
    let model = Arc::new(Concepts::default());
    sx.service.set_embedder(model.clone());
    model
}

/// A piece of work whose body says something in words of its own, which none of its other text
/// shares with the queries the cases ask
///
/// # Arguments
///
/// * `id` - The node's id
/// * `order` - Where it falls in its plan
/// * `said` - What its body says
fn about(id: &str, order: u64, said: &str) -> NodeWrite {
    let mut node = work(id, order);
    node.body = format!("# {id}\n\n{said}\n");
    node
}

/// The link of a search's first hit, if it has one
///
/// # Arguments
///
/// * `found` - What the search found
fn first(found: &Found) -> Option<&str> {
    found.first().map(|(_, link)| link.as_str())
}

/// Whether a search found a link at all
///
/// # Arguments
///
/// * `found` - What the search found
/// * `link` - The link
fn holds(found: &Found, link: &str) -> bool {
    found.iter().any(|(_, held)| held == link)
}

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
    // every plan's hits, by the scope the index keeps each in and its link
    let mut search = SearchQuery::new(query);
    search.limit = Some(50);
    let hits = sx
        .service
        .search(&sx.plan.project, None, &search, user)
        .await?;
    Ok(hits
        .into_iter()
        .map(|hit| {
            let scope = match hit.scope {
                NoteScope::Plan => Scope::Plan(hit.plan.unwrap_or_default()),
                NoteScope::Project => Scope::Project,
                NoteScope::Mine => Scope::User(user.unwrap_or_default().to_string()),
            };
            (scope, hit.link)
        })
        .collect())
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

/// What a search of one plan, or of every plan, found: each hit's scope, plan and link, sorted
type Searched = Vec<(NoteScope, Option<String>, String)>;

/// Searches the case's project as a read is scoped: one plan's, or every plan's, as a user
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `plan` - The plan searched, or `None` for every plan
/// * `query` - The search
/// * `user` - Who asks
async fn searched<B: Backend>(
    sx: &Sx<B>,
    plan: Option<&str>,
    query: &SearchQuery,
    user: Option<&str>,
) -> anyhow::Result<Searched> {
    // every hit, by where it is kept and its link, sorted so the order of equals doesn't matter
    let hits = sx
        .service
        .search(&sx.plan.project, plan, query, user)
        .await?;
    let mut found: Searched = hits
        .into_iter()
        .map(|hit| (hit.scope, hit.plan, hit.link))
        .collect();
    found.sort();
    Ok(found)
}

/// A plan's search sees its own knowledge, its project's and its asker's own, the nearest of each
/// name; a search of every plan sees each plan's; nobody sees another user's own notes; and the
/// filters only leave hits out (C171)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_search_is_scoped_as_a_read<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let nobody = Asker::default();
    let central = sx.plan.plan.clone();
    // the plan's own: a done feature, a page and a note, each about lemurs
    let mut feature = saying("C1", 0, "lemur");
    feature.spec.title = Some("Lemur tracking".to_string());
    feature.spec.kind = NodeKind::parse("feature");
    feature.spec.status = Some(Status::Done);
    put_new(&sx, &sx.plan, vec![feature, saying("C2", 1, "lemur")]).await?;
    put_page(
        &sx,
        false,
        "design.md",
        "# Design\n\nThe lemur leaps.\n",
        None,
    )
    .await?;
    put_note(&sx, None, nobody, note("plan-lemur", "lemur")).await?;
    // another plan's node
    let side = PlanName::new(sx.plan.project.as_str(), "side")?;
    sx.service.add_plan(&side, &reef_api::NOBODY).await?;
    put_new(&sx, &side, vec![saying("S1", 0, "lemur")]).await?;
    // the project's page at the plan's page's path, which the plan's hides, another of its own,
    // and a note
    let text = "# Design\n\nThe project's lemur.\n";
    put_page(&sx, true, "design.md", text, None).await?;
    put_page(&sx, true, "shared.md", "# Shared\n\nA lemur.\n", None).await?;
    let project = WideOf::Project(&sx.plan.project);
    put_note(&sx, Some(project), nobody, note("lemur-ways", "lemur")).await?;
    // ada's own notes, one of them named as the project's, and bob's
    let ada = an_admin(&sx.service).await?;
    let bob = a_user(&sx, &ada, "bob").await?;
    let as_ada = Asker {
        user: Some(&ada),
        ..Asker::default()
    };
    let as_bob = Asker {
        user: Some(&bob),
        ..Asker::default()
    };
    put_note(&sx, Some(WideOf::Mine), as_ada, note("lemur-ways", "lemur")).await?;
    put_note(&sx, Some(WideOf::Mine), as_ada, note("ada-lemur", "lemur")).await?;
    put_note(&sx, Some(WideOf::Mine), as_bob, note("bob-lemur", "lemur")).await?;
    let mut query = SearchQuery::new("lemurs");
    query.limit = Some(50);
    let own = |link: &str| (NoteScope::Plan, Some(central.clone()), link.to_string());
    let wide = |scope, link: &str| (scope, None, link.to_string());
    // the plan's: its own, the project's but its page the plan hides, and ada's but the note the
    // project names too
    let found = searched(&sx, Some(&central), &query, Some("ada")).await?;
    assert_eq!(
        found,
        vec![
            own("design.md#design"),
            own("node:C1"),
            own("node:C2"),
            own("note:plan-lemur"),
            wide(NoteScope::Project, "note:lemur-ways"),
            wide(NoteScope::Project, "shared.md#shared"),
            wide(NoteScope::Mine, "note:ada-lemur"),
        ]
    );
    // every plan's: the other plan's node and the project's page too, but never bob's
    let found = searched(&sx, None, &query, Some("ada")).await?;
    let side_node = (
        NoteScope::Plan,
        Some("side".to_string()),
        "node:S1".to_string(),
    );
    assert!(found.contains(&side_node), "{found:?}");
    assert!(found.contains(&wide(NoteScope::Project, "design.md#design")));
    assert!(!found.contains(&wide(NoteScope::Mine, "note:bob-lemur")));
    assert_eq!(found.len(), 9, "{found:?}");
    // bob's search finds his own note, never ada's, and no one's finds a user's own
    let found = searched(&sx, Some(&central), &query, Some("bob")).await?;
    let mine: Vec<&String> = found
        .iter()
        .filter(|(scope, _, _)| *scope == NoteScope::Mine)
        .map(|(_, _, link)| link)
        .collect();
    assert_eq!(mine, vec!["note:bob-lemur"]);
    let found = searched(&sx, None, &query, None).await?;
    assert!(found.iter().all(|(scope, _, _)| *scope != NoteScope::Mine));
    // a feature's hit is named as text lists name it, its snippet marking the word
    let hits = sx
        .service
        .search(&sx.plan.project, Some(&central), &query, Some("ada"))
        .await?;
    let c1 = hits
        .iter()
        .find(|hit| hit.link == "node:C1")
        .ok_or_else(|| anyhow::anyhow!("no C1 in {hits:?}"))?;
    assert_eq!(c1.title, "Feature 1 Lemur tracking");
    assert_eq!(c1.status, Some(Status::Done));
    let [from, to] = c1.snippet.marks[0];
    assert_eq!(c1.snippet.text[from..to].to_lowercase(), "lemur");
    // the filters: one scope's, one node kind's, one status's, one note type's
    let narrowed = |edit: fn(&mut SearchQuery)| {
        let mut query = query.clone();
        edit(&mut query);
        query
    };
    let projects = narrowed(|query| query.scope = Some(NoteScope::Project));
    assert_eq!(
        searched(&sx, Some(&central), &projects, Some("ada")).await?,
        vec![
            wide(NoteScope::Project, "note:lemur-ways"),
            wide(NoteScope::Project, "shared.md#shared"),
        ]
    );
    let features = narrowed(|query| query.kind = Some("feature".to_string()));
    assert_eq!(
        searched(&sx, None, &features, Some("ada")).await?,
        vec![own("node:C1")]
    );
    let todo = narrowed(|query| query.status = Some(Status::Todo));
    assert_eq!(
        searched(&sx, Some(&central), &todo, Some("ada")).await?,
        vec![own("node:C2")]
    );
    let gotchas = narrowed(|query| query.note_type = Some("gotcha".to_string()));
    assert_eq!(
        searched(&sx, Some(&central), &gotchas, Some("ada")).await?,
        vec![
            own("note:plan-lemur"),
            wide(NoteScope::Project, "note:lemur-ways"),
            wide(NoteScope::Mine, "note:ada-lemur"),
        ]
    );
    // a search that can't be run as asked, and a plan that isn't listed, are refused
    let refused = narrowed(|query| query.kind = Some("epic".to_string()));
    let error = sx
        .service
        .search(&sx.plan.project, Some(&central), &refused, None)
        .await
        .expect_err("an unknown kind is refused");
    assert!(error.downcast_ref::<BadSearch>().is_some(), "{error:#}");
    let error = sx
        .service
        .search(&sx.plan.project, Some("nowhere"), &query, None)
        .await
        .expect_err("a plan that isn't listed is refused");
    assert!(error.downcast_ref::<NotListed>().is_some(), "{error:#}");
    Ok(())
}

/// Each line a grep returned: its document's scope, plan and link, its number, and whether it
/// matched rather than shown as context
type Grepped = Vec<(NoteScope, Option<String>, String, usize, bool)>;

/// Greps the case's project as a read is scoped: one plan's, or every plan's, as a user
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `plan` - The plan grepped, or `None` for every plan
/// * `query` - The grep
/// * `user` - Who asks
async fn grepped<B: Backend>(
    sx: &Sx<B>,
    plan: Option<&str>,
    query: &GrepQuery,
    user: Option<&str>,
) -> anyhow::Result<Grepped> {
    // every line in grep's own order, which is part of what it answers
    let found = sx.service.grep(&sx.plan.project, plan, query, user).await?;
    Ok(found
        .documents
        .into_iter()
        .flat_map(|doc| {
            doc.lines.into_iter().map(move |line| {
                let (scope, plan, link) = (doc.scope, doc.plan.clone(), doc.link.clone());
                (scope, plan, link, line.number, line.matched)
            })
        })
        .collect())
}

/// A grep is scoped and filtered as a search is: a plan's sees its own knowledge, its project's
/// and its asker's own, the nearest of each name, line by line in grep's order; every plan's sees
/// each plan's, named by its plan; nobody sees another user's own notes; ripgrep's flags pass
/// through; and a pattern regex can't read is refused (C172)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_grep_is_scoped_as_a_search<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let nobody = Asker::default();
    let central = sx.plan.plan.clone();
    let busy = "ETXTBSY (os error 26)";
    // the plan's own: a done feature, a node to do, a page and a note, each holding the error
    let mut feature = saying("C1", 0, busy);
    feature.spec.kind = NodeKind::parse("feature");
    feature.spec.status = Some(Status::Done);
    put_new(&sx, &sx.plan, vec![feature, saying("C2", 1, busy)]).await?;
    let text = format!("# Design\n\nThe {busy} comes back.\n");
    put_page(&sx, false, "design.md", &text, None).await?;
    put_note(&sx, None, nobody, note("plan-busy", busy)).await?;
    // another plan's node
    let side = PlanName::new(sx.plan.project.as_str(), "side")?;
    sx.service.add_plan(&side, &reef_api::NOBODY).await?;
    put_new(&sx, &side, vec![saying("S1", 0, busy)]).await?;
    // the project's page at the plan's page's path, which the plan's hides, another of its own,
    // and a note
    let text = format!("# Design\n\nThe project's {busy}.\n");
    put_page(&sx, true, "design.md", &text, None).await?;
    let text = format!("# Shared\n\nAn {busy}.\n");
    put_page(&sx, true, "shared.md", &text, None).await?;
    let project = WideOf::Project(&sx.plan.project);
    put_note(&sx, Some(project), nobody, note("busy-ways", busy)).await?;
    // ada's own notes, one of them named as the project's, and bob's
    let ada = an_admin(&sx.service).await?;
    let bob = a_user(&sx, &ada, "bob").await?;
    let as_ada = Asker {
        user: Some(&ada),
        ..Asker::default()
    };
    let as_bob = Asker {
        user: Some(&bob),
        ..Asker::default()
    };
    put_note(&sx, Some(WideOf::Mine), as_ada, note("busy-ways", busy)).await?;
    put_note(&sx, Some(WideOf::Mine), as_ada, note("ada-busy", busy)).await?;
    put_note(&sx, Some(WideOf::Mine), as_bob, note("bob-busy", busy)).await?;
    let mut query = GrepQuery::new("(os error 26)");
    query.fixed_strings = true;
    let own = |link: &str, number| {
        let plan = Some(central.clone());
        (NoteScope::Plan, plan, link.to_string(), number, true)
    };
    let wide = |scope, link: &str, number| (scope, None, link.to_string(), number, true);
    // the plan's, in grep's order: its own pages, nodes and notes, a node's text after its title,
    // why and what, a note's after its name and description; then the project's but the page the
    // plan hides; then ada's but the note the project names too
    let plan_lines = vec![
        own("design.md#design", 2),
        own("node:C1", 6),
        own("node:C2", 6),
        own("note:plan-busy", 3),
        wide(NoteScope::Project, "shared.md#shared", 2),
        wide(NoteScope::Project, "note:busy-ways", 3),
        wide(NoteScope::Mine, "note:ada-busy", 3),
    ];
    assert_eq!(
        grepped(&sx, Some(&central), &query, Some("ada")).await?,
        plan_lines
    );
    // every plan's: the other plan's node, named by its plan, and the project's page, never bob's
    let every = grepped(&sx, None, &query, Some("ada")).await?;
    let side_line = (
        NoteScope::Plan,
        Some("side".to_string()),
        "node:S1".to_string(),
        6,
        true,
    );
    assert_eq!(every[4], side_line, "{every:?}");
    assert!(every.contains(&wide(NoteScope::Project, "design.md#design", 2)));
    assert!(!every.iter().any(|line| line.2 == "note:bob-busy"));
    assert_eq!(every.len(), 9, "{every:?}");
    // bob's grep finds his own note, never ada's, and no one's finds a user's own
    let mine = |found: Grepped| -> Vec<String> {
        found
            .into_iter()
            .filter(|line| line.0 == NoteScope::Mine)
            .map(|line| line.2)
            .collect()
    };
    let found = grepped(&sx, Some(&central), &query, Some("bob")).await?;
    assert_eq!(mine(found), vec!["note:bob-busy"]);
    assert!(mine(grepped(&sx, None, &query, None).await?).is_empty());
    // ripgrep's flags pass through: a lowercase pattern matches only ignoring case
    let mut lower = GrepQuery::new("etxtbsy");
    assert!(
        grepped(&sx, Some(&central), &lower, Some("ada"))
            .await?
            .is_empty()
    );
    lower.ignore_case = true;
    let found = grepped(&sx, Some(&central), &lower, Some("ada")).await?;
    assert_eq!(found, plan_lines);
    // context around the plan's note, its description before its body
    let narrowed = |edit: fn(&mut GrepQuery)| {
        let mut query = query.clone();
        edit(&mut query);
        query
    };
    let around = narrowed(|query| {
        query.context = Some(1);
        query.scope = Some(NoteScope::Plan);
        query.note_type = Some("gotcha".to_string());
    });
    let plan = Some(central.clone());
    assert_eq!(
        grepped(&sx, Some(&central), &around, Some("ada")).await?,
        vec![
            (
                NoteScope::Plan,
                plan.clone(),
                "note:plan-busy".to_string(),
                2,
                false
            ),
            own("note:plan-busy", 3),
        ]
    );
    // search's filters: a node's kind, a node's status, one scope's
    let features = narrowed(|query| query.kind = Some("feature".to_string()));
    assert_eq!(
        grepped(&sx, None, &features, Some("ada")).await?,
        vec![own("node:C1", 6)]
    );
    let todo = narrowed(|query| query.status = Some(Status::Todo));
    assert_eq!(
        grepped(&sx, Some(&central), &todo, Some("ada")).await?,
        vec![own("node:C2", 6)]
    );
    let projects = narrowed(|query| query.scope = Some(NoteScope::Project));
    assert_eq!(
        grepped(&sx, Some(&central), &projects, Some("ada")).await?,
        plan_lines[4..6].to_vec()
    );
    // a limit cuts the lines in grep's order and says how many matched in all
    let two = narrowed(|query| query.limit = Some(2));
    let found = sx
        .service
        .grep(&sx.plan.project, Some(&central), &two, Some("ada"))
        .await?;
    assert_eq!(found.returned(), 2);
    assert_eq!(found.matched, 7);
    // a pattern regex can't read, a filter that names nothing, and a plan that isn't listed are
    // refused
    let error = sx
        .service
        .grep(
            &sx.plan.project,
            Some(&central),
            &GrepQuery::new("(os error"),
            None,
        )
        .await
        .expect_err("an open group is refused");
    assert!(error.downcast_ref::<BadSearch>().is_some(), "{error:#}");
    assert!(error.to_string().contains("unclosed group"), "{error:#}");
    let refused = narrowed(|query| query.kind = Some("epic".to_string()));
    let error = sx
        .service
        .grep(&sx.plan.project, Some(&central), &refused, None)
        .await
        .expect_err("an unknown kind is refused");
    assert!(error.downcast_ref::<BadSearch>().is_some(), "{error:#}");
    let error = sx
        .service
        .grep(&sx.plan.project, Some("nowhere"), &query, None)
        .await
        .expect_err("a plan that isn't listed is refused");
    assert!(error.downcast_ref::<NotListed>().is_some(), "{error:#}");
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
/// user their own notes, and removing the project its index, each with their kept vectors
///
/// A search by meaning finds the nearest documents to any words, so a removed document is shown
/// gone by its absence from the hits, not by a search finding nothing.
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn removals_drop_their_documents<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    with_concepts(&sx);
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
    // each embedded, its vectors kept (C178)
    sx.service.embed_pending().await?;
    let store = sx.service.store();
    let project = sx.plan.project.clone();
    let central = sx.plan.plan.clone();
    assert!(store.vector(&project, &central, "node:C1").await?.is_some());
    assert!(
        store
            .vector(&project, &central, "node:C1#decision-1")
            .await?
            .is_some()
    );
    assert!(!store.vectors(&project, "side").await?.is_empty());
    assert!(!store.vectors("", "bob").await?.is_empty());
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
    assert!(!holds(&found(&sx, "quokka", None).await?, "node:C1"));
    assert!(!holds(
        &found(&sx, "ocelot", None).await?,
        "node:C1#decision-1"
    ));
    // their vectors dropped by the worker, never found by meaning meanwhile
    sx.service.embed_pending().await?;
    assert!(store.vector(&project, &central, "node:C1").await?.is_none());
    assert!(
        store
            .vector(&project, &central, "node:C1#decision-1")
            .await?
            .is_none()
    );
    // the other plan removed, and its node with it
    let removed = sx.service.remove_plan(admin, &side).await?;
    assert!(matches!(removed, PlanRemoved::Removed(_)), "{removed:?}");
    assert!(!holds(&found(&sx, "wombat", None).await?, "node:S1"));
    assert!(store.vectors(&project, "side").await?.is_empty());
    // the user removed, and their note with them
    let removed = sx.service.remove_user(admin, "bob").await?;
    assert!(
        matches!(removed, UserRemoved::Removed { .. }),
        "{removed:?}"
    );
    assert!(!holds(
        &found(&sx, "tapir", Some("bob")).await?,
        "note:tapir-tips"
    ));
    assert!(store.vectors("", "bob").await?.is_empty());
    // the project removed, and its index with it, so a search finds no project to build
    put_page(
        &sx,
        true,
        "shared.md",
        "# Shared\n\nThe narwhal swims.\n",
        None,
    )
    .await?;
    sx.service.embed_pending().await?;
    assert!(!store.vectors(&project, "").await?.is_empty());
    let removed = sx.service.remove_project(admin, &sx.plan.project).await?;
    assert!(matches!(removed, ProjectRemoved::Removed(_)), "{removed:?}");
    assert!(found(&sx, "anything", None).await.is_err());
    // with every plan's vectors and its own
    assert!(store.vectors(&project, &central).await?.is_empty());
    assert!(store.vectors(&project, "").await?.is_empty());
    Ok(())
}

/// A document put is found by meaning once its windows are embedded, and a search until then
/// answers by BM25 alone (C178)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn a_put_is_found_by_meaning_once_embedded<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let model = with_concepts(&sx);
    // a node about passwords, in none of the query's words
    let asked = "where are passphrases saved";
    put_new(
        &sx,
        &sx.plan,
        vec![about("C1", 0, "Credentials hashed by argon2.")],
    )
    .await?;
    // the search that builds the index ranks by BM25 alone, which finds it by its own word only
    assert!(found(&sx, asked, None).await?.is_empty());
    assert_eq!(found(&sx, "argon2", None).await?, in_plan(&sx, "node:C1"));
    // once embedded, the question finds it by meaning, and its word still finds it first
    assert!(sx.service.embed_pending().await? >= 1);
    assert_eq!(first(&found(&sx, asked, None).await?), Some("node:C1"));
    assert_eq!(first(&found(&sx, "argon2", None).await?), Some("node:C1"));
    // a node put afterwards is found by its words at once, and by meaning only once embedded
    let before = model.embedded();
    put_new(&sx, &sx.plan, vec![about("C2", 1, "A canvas sketch.")]).await?;
    assert_eq!(first(&found(&sx, "sketch", None).await?), Some("node:C2"));
    assert!(!holds(
        &found(&sx, "picture drawing", None).await?,
        "node:C2"
    ));
    assert_eq!(sx.service.embed_pending().await?, 1);
    assert_eq!(model.embedded(), before + 1);
    assert_eq!(
        first(&found(&sx, "picture drawing", None).await?),
        Some("node:C2")
    );
    // and its question still finds the first
    assert_eq!(first(&found(&sx, asked, None).await?), Some("node:C1"));
    Ok(())
}

/// Vectors outlive a restart: a service started again over the same store reads them, so it
/// embeds only the documents changed since, and a write that leaves a document's text as it was
/// embeds nothing (C178)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn vectors_outlive_a_restart<B: Reopen>(sx: Sx<B>) -> anyhow::Result<()> {
    let nobody = Asker::default();
    with_concepts(&sx);
    // two nodes, a page, a plan's note and a user's own note, embedded
    put_new(
        &sx,
        &sx.plan,
        vec![
            about("C1", 0, "Credentials hashed by argon2."),
            about("C2", 1, "A canvas sketch."),
        ],
    )
    .await?;
    put_page(
        &sx,
        false,
        "design.md",
        "# Design\n\n## Rows\n\nRows.\n",
        None,
    )
    .await?;
    put_note(&sx, None, nobody, note("kumquat-facts", "kumquat")).await?;
    let ada = an_admin(&sx.service).await?;
    let asker = Asker {
        user: Some(&ada),
        ..Asker::default()
    };
    put_note(&sx, Some(WideOf::Mine), asker, note("tapir-tips", "tapir")).await?;
    found(&sx, "rows", None).await?;
    let first_pass = sx.service.embed_pending().await?;
    assert!(first_pass >= 5, "embedded {first_pass}");
    let asked = "where are passphrases saved";
    assert_eq!(first(&found(&sx, asked, None).await?), Some("node:C1"));
    // started again, with a model that has embedded nothing
    let sx = sx.reopen().await?;
    let model = with_concepts(&sx);
    // its first search builds the index and ranks by BM25 alone, its vectors not read yet
    assert!(found(&sx, asked, None).await?.is_empty());
    // then the kept vectors are read, and nothing is embedded again
    assert_eq!(sx.service.embed_pending().await?, 0);
    assert_eq!(model.embedded(), 0);
    assert_eq!(first(&found(&sx, asked, None).await?), Some("node:C1"));
    // a node whose text changed is embedded again, alone
    let changed = reef_api::NodePut::new(about("C2", 1, "A canvas drawing."), Some(1));
    let answer = sx
        .service
        .put(&sx.plan, vec![changed], &reef_api::NOBODY)
        .await?;
    assert!(matches!(answer, Checked::Applied { .. }), "{answer:?}");
    assert_eq!(sx.service.embed_pending().await?, 1);
    assert_eq!(model.embedded(), 1);
    // and one whose status alone changed, its text as it was, embeds nothing
    let mut done = about("C1", 0, "Credentials hashed by argon2.");
    done.spec.status = Some(Status::Done);
    let answer = sx
        .service
        .put(
            &sx.plan,
            vec![reef_api::NodePut::new(done, Some(1))],
            &reef_api::NOBODY,
        )
        .await?;
    assert!(matches!(answer, Checked::Applied { .. }), "{answer:?}");
    assert_eq!(sx.service.embed_pending().await?, 0);
    assert_eq!(model.embedded(), 1);
    assert_eq!(first(&found(&sx, asked, None).await?), Some("node:C1"));
    Ok(())
}

/// A crate's library whose two fns say what they do in words of [`CONCEPTS`]' groups, and the
/// items its walker finds, each line numbered from 1 (C206)
const CODE_LIB: &str =
    "/// Credentials hashed by argon2\npub fn keep() {}\n\n/// A canvas sketch\npub fn draw() {}\n";

/// Ingests [`CODE_LIB`] as the case's project's branch's newest commit, as `reef code ingest`
/// sends it, returning the branch (C206)
///
/// # Arguments
///
/// * `sx` - The service and its plan
async fn ingest_code<B: Backend>(sx: &Sx<B>) -> anyhow::Result<String> {
    use reef_api::code::{CODE_VERSION, CodeItem, Fingerprint};
    use reef_api::outline::{ItemKind, Span};
    use reef_api::{AddCodeBlobs, AddCodeCommit, Author, CodeBlob, CodeCommit, CodeFile};
    // the file's own module and its two fns
    let item = |name: &str, kind, start, end| CodeItem {
        name: name.to_string(),
        kind,
        owner: None,
        via: None,
        span: Span { start, end },
        sig: Fingerprint(1),
        body: Fingerprint(2),
        signature: None,
    };
    let blob = CodeBlob {
        id: "ab".repeat(20),
        text: Some(CODE_LIB.to_string()),
        items: vec![
            item("", ItemKind::Mod, 1, 5),
            item("keep", ItemKind::Fn, 1, 2),
            item("draw", ItemKind::Fn, 4, 5),
        ],
        unread: None,
        values: None,
    };
    let project = &sx.plan.project;
    let blobs = AddCodeBlobs {
        version: CODE_VERSION,
        blobs: vec![blob.clone()],
    };
    sx.service.add_code_blobs(project, &blobs).await?;
    // the commit, the newest of the branch the project's working tree has checked out
    let branch = super::git::run(&sx.repo, &["rev-parse", "--abbrev-ref", "HEAD"])?
        .trim()
        .to_string();
    let add = AddCodeCommit {
        commit: CodeCommit {
            sha: "cd".repeat(20),
            parents: Vec::new(),
            version: CODE_VERSION,
            files: vec![CodeFile {
                path: "src/lib.rs".to_string(),
                blob: blob.id,
                module: "reef".to_string(),
            }],
        },
        branch: Some(branch.clone()),
    };
    sx.service
        .add_code_commit(project, add, &Author::default())
        .await?;
    Ok(branch)
}

/// The links of a code search's hits of the case's plan, best first (C206)
///
/// # Arguments
///
/// * `sx` - The service and its plan
/// * `query` - The query
async fn code_found<B: Backend>(sx: &Sx<B>, query: &str) -> anyhow::Result<Vec<String>> {
    let mut search = SearchQuery::new(query);
    search.within = Some(reef_api::Within::Code);
    let hits = sx
        .service
        .search(&sx.plan.project, Some(&sx.plan.plan), &search, None)
        .await?;
    Ok(hits.into_iter().map(|hit| hit.link).collect())
}

/// Code's vectors outlive a restart, kept by their texts' hashes, so a service started again
/// embeds none of them, and they go with their project (C206)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn code_vectors_outlive_a_restart<B: Reopen>(sx: Sx<B>) -> anyhow::Result<()> {
    let model = with_concepts(&sx);
    ingest_code(&sx).await?;
    // the first code search builds the branch's index, then each item is embedded once
    let asked = "where are passphrases saved";
    assert!(code_found(&sx, asked).await?.is_empty());
    assert_eq!(sx.service.embed_pending().await?, 3);
    assert_eq!(model.embedded(), 3);
    assert_eq!(
        code_found(&sx, asked).await?.first().map(String::as_str),
        Some("code:src/lib.rs::keep")
    );
    // kept a row a text, linked by its hash, under the project's code
    let store = sx.service.store();
    let rows = store
        .vectors(&sx.plan.project, reef_service::store::CODE_VECTORS)
        .await?;
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter()
            .all(|row| row.link == format!("{:016x}", row.hash))
    );
    // started again, with a model that has embedded nothing
    let sx = sx.reopen().await?;
    let model = with_concepts(&sx);
    // its first code search builds the index and ranks by BM25 alone, its vectors not read yet
    assert!(code_found(&sx, asked).await?.is_empty());
    // then the kept rows are read by hash, and nothing is embedded again
    assert_eq!(sx.service.embed_pending().await?, 0);
    assert_eq!(model.embedded(), 0);
    assert_eq!(
        code_found(&sx, asked).await?.first().map(String::as_str),
        Some("code:src/lib.rs::keep")
    );
    // and they go with their project
    let ada = an_admin(&sx.service).await?;
    let admin = Asker {
        user: Some(&ada),
        ..Asker::default()
    };
    let removed = sx.service.remove_project(admin, &sx.plan.project).await?;
    assert!(matches!(removed, ProjectRemoved::Removed(_)), "{removed:?}");
    let rows = sx
        .service
        .store()
        .vectors(&sx.plan.project, reef_service::store::CODE_VECTORS)
        .await?;
    assert!(rows.is_empty(), "{} rows left", rows.len());
    Ok(())
}

/// A branch's code index no search has used for a while is let go, and its next search builds
/// it again, its vectors read back with none embedded again (C214)
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn an_unused_code_index_is_let_go<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let model = with_concepts(&sx);
    let branch = ingest_code(&sx).await?;
    // the first code search builds the branch's index, then each item is embedded once
    let asked = "where are passphrases saved";
    assert!(code_found(&sx, asked).await?.is_empty());
    assert_eq!(sx.service.embed_pending().await?, 3);
    assert_eq!(model.embedded(), 3);
    // kept while a search has used it lately
    let now = now_ms();
    assert!(sx.service.let_go_unused(now).code_indexes.is_empty());
    // let go once unused past the bound, and only once
    let unused_for = u64::try_from(CODE_INDEX_UNUSED_FOR.as_millis())?;
    let later = now + unused_for + 60_000;
    let gone = sx.service.let_go_unused(later);
    assert_eq!(gone.code_indexes, vec![(sx.plan.project.clone(), branch)]);
    assert!(sx.service.let_go_unused(later).is_empty());
    // its next search builds it again, ranking by BM25 alone until its vectors are read
    assert!(code_found(&sx, asked).await?.is_empty());
    // then its kept rows are read by hash, and nothing is embedded again
    assert_eq!(sx.service.embed_pending().await?, 0);
    assert_eq!(model.embedded(), 3);
    assert_eq!(
        code_found(&sx, asked).await?.first().map(String::as_str),
        Some("code:src/lib.rs::keep")
    );
    Ok(())
}

/// The model's files are kept in the store once checked, and read back from it with no other
/// source, so a service over shoal needs the network once (C178)
///
/// It reads bge-small's files from the Hugging Face cache, as X8's spike left them, and passes
/// where there is none, since no case may fetch them.
///
/// # Arguments
///
/// * `sx` - The service and its plan
pub async fn the_model_is_kept_in_the_store<B: Backend>(sx: Sx<B>) -> anyhow::Result<()> {
    let Some(cache) = Weights::hugging_face_cache().filter(|cache| cache.exists()) else {
        return Ok(());
    };
    // imported from the cache's snapshot, then read back with nowhere else to read from
    let store = sx.service.store();
    let (imported, taken) = Weights::load(store, Some(&cache)).await?;
    assert_eq!(taken, Taken::Imported);
    let nowhere = sx.dir.join("no-model-here");
    let (kept, taken) = Weights::load(store, Some(&nowhere)).await?;
    assert_eq!(taken, Taken::Kept);
    assert_eq!(kept.config, imported.config);
    assert_eq!(kept.tokenizer, imported.tokenizer);
    assert!(
        kept.model == imported.model,
        "the weights came back changed"
    );
    Ok(())
}
