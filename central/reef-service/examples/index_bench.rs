//! Times a project's knowledge index built: from the store on its first search, and from its
//! documents alone (C170)
//!
//! ```sh
//! cargo +nightly run --release -p reef-service --features embedded --example index_bench
//! cargo +stable run --release -p reef-service --example index_bench -- --rounds 20
//! cargo run --release -p reef-service --example index_bench -- --project shoal
//! ```
//!
//! The project, `reef` unless `--project` names another, is read from the central reef that
//! reef's config names, signed in as the CLI is: each plan's nodes with their bodies, its own
//! pages, its own notes, and each node's session decisions, then the project's pages and notes.
//! A service older than notes or project pages serves none, and the bench says so. They are
//! written unchecked into a fresh store, under a project registered for an empty directory, as
//! the service would hold them.
//!
//! Each figure is timed over three warm-up rounds, then `--rounds` timed ones (10 by default):
//!
//! - the whole build, as reef-serve does it: a fresh `Service` over the store each round, whose
//!   first `search` reads every partition the index holds and builds it (`index-build-ms`);
//! - the index alone, from the documents already in hand, as X7's spike timed it
//!   (`index-only-ms`);
//! - a query's top 10, X7's twenty queries from `spikes/x7-search/queries.toml` asked of the
//!   index in hand each round, its p50 and p99 pooled over every query and round (`search-ms`,
//!   C171), then the same with each hit's snippet, as a search's hits are made (`search-hits-ms`);
//! - each of those queries through `Service::search` of one plan, scoped, filtered and snippeted
//!   as a route asks it, in process (`search-service-ms`).
//!
//! It runs over the in-memory twin, and with `embedded` over an in-process pool of two shards
//! too, its data under `central/target`.

// a handler's future over shoal's client nests past the compiler's default depth
#![recursion_limit = "256"]

use reef_api::{
    Decision, NewUser, NoteEdit, NoteScope, NotesOf, PageWrite, PagesOf, SearchQuery, StoredNote,
    StoredPage, UserAdded, Wanted,
};
use reef_model::{NodeName, PlanName};
#[cfg(feature = "embedded")]
use reef_service::Conf;
use reef_service::index::documents::{self, Document, Kind, Scope, is_indexed_page};
use reef_service::index::{Bm25, Filter, query};
use reef_service::{Asker, Backend, NodeWrite, PlanWrite, Service, Store, WideOf};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// How many untimed rounds each figure runs first
const WARMUP: usize = 3;

/// How many hits each timed query asks for, as X7 timed them
const TOP: usize = 10;

/// X7's queries, each asked of the index every round
#[derive(serde::Deserialize)]
struct Queries {
    /// Each query
    query: Vec<Query>,
}

/// One of X7's queries
#[derive(serde::Deserialize)]
struct Query {
    /// What it asks
    text: String,
}

/// One plan of the project, as central reef served it
struct Plan {
    /// The plan's full name
    name: PlanName,
    /// Its nodes, each a node of its own
    nodes: Vec<NodeWrite>,
    /// Each node's decisions, by its id
    decisions: Vec<(String, Vec<Decision>)>,
    /// Its own pages
    pages: Vec<StoredPage>,
    /// Its own notes
    notes: Vec<StoredNote>,
}

/// The project as central reef served it
struct Corpus {
    /// The project's name
    project: String,
    /// Its plans
    plans: Vec<Plan>,
    /// The project's own pages
    pages: Vec<StoredPage>,
    /// The project's own notes
    notes: Vec<StoredNote>,
}

/// Reads the project from central reef, then times its index over each backend this build has
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // `--rounds N` and `--project NAME`, else ten of reef
    let (rounds, project) = args(std::env::args().skip(1))?;
    let corpus = fetch(&project).await?;
    // the documents the index is built of, and how many of each kind
    let docs = corpus_documents(&corpus);
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for doc in &docs {
        *kinds.entry(format!("{:?}", doc.kind)).or_default() += 1;
    }
    let bytes: usize = docs
        .iter()
        .map(|doc| doc.fields().iter().map(|field| field.len()).sum::<usize>())
        .sum();
    println!(
        "{project}: {} plans, {} documents ({:.1} MiB of text): {kinds:?}",
        corpus.plans.len(),
        docs.len(),
        bytes as f64 / (1024.0 * 1024.0)
    );
    // the index alone, from the documents in hand
    let mut alone = Vec::with_capacity(rounds);
    for round in 0..WARMUP + rounds {
        let copy = docs.clone();
        let started = Instant::now();
        let index = Bm25::build(copy);
        let took = started.elapsed();
        assert_eq!(index.len(), docs.len(), "every document indexed once");
        if round >= WARMUP {
            alone.push(took);
        }
    }
    println!(
        "index-only-ms (the index from its documents): {}",
        figures(&mut alone)
    );
    // X7's queries asked of the index in hand: its own top 10, then the hits with snippets
    let queries = queries()?;
    let index = Bm25::build(docs.clone());
    let mut ranked = Vec::with_capacity(rounds * queries.len());
    let mut snipped = Vec::with_capacity(rounds * queries.len());
    let wanted = Wanted {
        limit: TOP,
        ..Wanted::default()
    };
    let every = Filter {
        plan: None,
        user: None,
        wanted: &wanted,
    };
    for round in 0..WARMUP + rounds {
        for text in &queries {
            let started = Instant::now();
            let hits = index.search(text, TOP, |_| true);
            let took = started.elapsed();
            std::hint::black_box(&hits);
            let started = Instant::now();
            let made = query::hits(&index, text, &every);
            let made_in = started.elapsed();
            std::hint::black_box(&made);
            if round >= WARMUP {
                ranked.push(took);
                snipped.push(made_in);
            }
        }
    }
    println!(
        "search-ms (a query's top {TOP} from the index): {}",
        percentiles(&mut ranked)
    );
    println!(
        "search-hits-ms (the same with each hit's snippet): {}",
        percentiles(&mut snipped)
    );
    // the whole build over the twin, always
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/bench/index");
    bench("twin", Service::memory(), &corpus, &dir, docs.len(), rounds).await?;
    // and over an in-process pool, with the engine
    #[cfg(feature = "embedded")]
    {
        let mut conf = Conf::default();
        let data = dir.join("shoal");
        if data.exists() {
            std::fs::remove_dir_all(&data)?;
        }
        std::fs::create_dir_all(&data)?;
        conf.shoal.data = Some(data.canonicalize()?);
        conf.shoal.cores = 2;
        let service = Service::open(&conf).await?;
        let store = bench("shoal", service, &corpus, &dir, docs.len(), rounds).await?;
        Service::new(store).close().await?;
    }
    Ok(())
}

/// Reads a project from the central reef reef's config names
///
/// # Arguments
///
/// * `project` - The project's name
async fn fetch(project: &str) -> anyhow::Result<Corpus> {
    // the service reef's config names, signed in as the CLI is
    let conf = reef::Conf::load(None)?;
    let client = reef::Client::new(&conf)?;
    let mut plans = Vec::new();
    for info in client.plans(project).await? {
        eprintln!("reading {}", info.name);
        // its nodes, then each one's decisions
        let listing = client.list(&info.name).await?;
        let mut decisions = Vec::new();
        for stored in &listing.nodes {
            let node = NodeName::new(info.name.clone(), stored.spec.id.clone())?;
            decisions.push((stored.spec.id.clone(), client.decisions(&node).await?));
        }
        let nodes = listing.nodes.into_iter().map(NodeWrite::from).collect();
        // its own pages, and its own notes where the service keeps notes
        let pages = client.pages(PagesOf::Plan(&info.name)).await?.pages;
        let notes = match client.notes(NotesOf::Plan(&info.name)).await? {
            Some(listing) => listing
                .notes
                .into_iter()
                .filter(|note| note.scope == NoteScope::Plan)
                .collect(),
            None => {
                eprintln!("{}: the service keeps no notes, so it has none", info.name);
                Vec::new()
            }
        };
        plans.push(Plan {
            name: info.name,
            nodes,
            decisions,
            pages,
            notes,
        });
    }
    // the project's own pages and notes, where the service keeps them
    let pages = match client.project_pages(project).await? {
        Some(listing) => listing.pages,
        None => {
            eprintln!("{project}: the service keeps no project pages, so it has none");
            Vec::new()
        }
    };
    let notes = match client.notes(NotesOf::Project(project)).await? {
        Some(listing) => listing.notes,
        None => Vec::new(),
    };
    Ok(Corpus {
        project: project.to_string(),
        plans,
        pages,
        notes,
    })
}

/// The documents a project's index holds, as the service would make them
///
/// # Arguments
///
/// * `corpus` - The project
fn corpus_documents(corpus: &Corpus) -> Vec<Document> {
    let mut docs = Vec::new();
    for plan in &corpus.plans {
        let scope = Scope::Plan(plan.name.plan.clone());
        // its nodes, then each node's decisions, its pages and its notes
        for node in &plan.nodes {
            let stored = reef_api::StoredNode {
                spec: node.spec.clone(),
                body: node.body.clone(),
                order: node.order,
                version: 1,
            };
            docs.push(documents::node(&scope, &stored));
        }
        for (id, decisions) in &plan.decisions {
            for decision in decisions {
                docs.push(documents::decision(&scope, id, decision));
            }
        }
        for page in plan.pages.iter().filter(|page| is_indexed_page(&page.path)) {
            docs.extend(documents::page(&scope, &page.path, &page.text));
        }
        for note in &plan.notes {
            docs.push(documents::note(&scope, note));
        }
    }
    // the project's own pages and notes
    for page in corpus
        .pages
        .iter()
        .filter(|page| is_indexed_page(&page.path))
    {
        docs.extend(documents::page(&Scope::Project, &page.path, &page.text));
    }
    for note in &corpus.notes {
        docs.push(documents::note(&Scope::Project, note));
    }
    docs
}

/// Writes the project into a fresh service's store, then times its index built from the store
/// by the first search of a fresh service over it, each round
///
/// # Arguments
///
/// * `label` - The backend's name, for the output
/// * `service` - A fresh service
/// * `corpus` - The project
/// * `dir` - A directory of the bench's own, which holds the project's empty repo
/// * `expected` - How many documents the index should hold
/// * `rounds` - How many timed rounds to take
async fn bench<B: Backend>(
    label: &str,
    service: Service<B>,
    corpus: &Corpus,
    dir: &Path,
    expected: usize,
    rounds: usize,
) -> anyhow::Result<Store<B>> {
    // the bench is the service's first user, an admin from its host
    let new = NewUser {
        name: "bench".to_string(),
        password: "correct horse battery".to_string(),
        admin: true,
    };
    let local = Asker {
        local: true,
        ..Asker::default()
    };
    let UserAdded::Added(admin) = service.add_user(new, local).await? else {
        anyhow::bail!("a fresh service already has a bench user");
    };
    let asker = Asker {
        user: Some(&admin),
        ..Asker::default()
    };
    // the project, registered for an empty directory of its own
    let repo = dir.join(format!("repo-{label}"));
    if repo.exists() {
        std::fs::remove_dir_all(&repo)?;
    }
    std::fs::create_dir_all(&repo)?;
    service.add_project(&corpus.project, &repo, asker).await?;
    // each plan written unchecked, then its decisions kept
    for plan in &corpus.plans {
        service.add_plan(&plan.name, &reef_api::NOBODY).await?;
        let write = PlanWrite {
            nodes: plan.nodes.clone(),
            pages: Some(
                plan.pages
                    .iter()
                    .map(|page| PageWrite::new(page.path.as_str(), page.text.as_str()))
                    .collect(),
            ),
            notes: Some(plan.notes.iter().map(|note| note.note.clone()).collect()),
        };
        service.store().write_plan(&plan.name, write).await?;
        for (id, decisions) in &plan.decisions {
            let node = plan.name.node(id.as_str())?;
            let decided = decisions.iter().map(|kept| kept.decided.clone()).collect();
            service.store().record_decisions(&node, decided).await?;
        }
    }
    // the project's own pages and notes, through the service
    for page in &corpus.pages {
        let edit = reef_service::PageEdit::Put {
            page: PageWrite::new(page.path.as_str(), page.text.as_str()),
            read: None,
        };
        service
            .edit_project_page(&corpus.project, edit, &reef_api::NOBODY)
            .await?;
    }
    for note in &corpus.notes {
        let edit = NoteEdit::Put {
            note: note.note.clone(),
            read: None,
        };
        let of = WideOf::Project(&corpus.project);
        service.edit_wide_note(of, edit, asker).await?;
    }
    // a fresh service over the store each round, whose first search builds the index
    let mut store = service.into_store();
    let mut built = Vec::with_capacity(rounds);
    for round in 0..WARMUP + rounds {
        let service = Service::new(store);
        let started = Instant::now();
        let hits = service
            .search(&corpus.project, None, &SearchQuery::new("index"), None)
            .await?;
        let took = started.elapsed();
        anyhow::ensure!(!hits.is_empty(), "a search for `index` found nothing");
        if round >= WARMUP {
            built.push(took);
        }
        store = service.into_store();
    }
    println!(
        "{label}: index-build-ms (the first search, every partition read and indexed): {}",
        figures(&mut built)
    );
    // what the last build held, checked against the documents made from what was fetched
    let service = Service::new(store);
    let kinds = [
        Kind::Node,
        Kind::Section,
        Kind::Choice,
        Kind::Decision,
        Kind::Note,
    ];
    let held: Vec<Kind> = service
        .with_index(&corpus.project, |index| {
            index.documents().map(|doc| doc.kind).collect()
        })
        .await?;
    eprintln!(
        "{label}: the index holds {} of {expected} documents, of kinds {:?}",
        held.len(),
        kinds
            .iter()
            .map(|kind| held.iter().filter(|held| *held == kind).count())
            .collect::<Vec<_>>()
    );
    // X7's queries through the service, scoped to the first plan as a route asks
    let plan = corpus
        .plans
        .first()
        .map(|plan| plan.name.plan.clone())
        .ok_or_else(|| anyhow::anyhow!("`{}` has no plans", corpus.project))?;
    let queries = queries()?;
    let mut served = Vec::with_capacity(rounds * queries.len());
    for round in 0..WARMUP + rounds {
        for text in &queries {
            let search = SearchQuery::new(text.as_str());
            let started = Instant::now();
            let hits = service
                .search(&corpus.project, Some(&plan), &search, Some("bench"))
                .await?;
            let took = started.elapsed();
            std::hint::black_box(&hits);
            if round >= WARMUP {
                served.push(took);
            }
        }
    }
    println!(
        "{label}: search-service-ms (Service::search of `{plan}`, in process): {}",
        percentiles(&mut served)
    );
    Ok(service.into_store())
}

/// A set of rounds as `[median, lo, hi]` in milliseconds
///
/// # Arguments
///
/// * `rounds` - Each round's time, sorted in place
fn figures(rounds: &mut [Duration]) -> String {
    rounds.sort();
    let ms = |took: Duration| took.as_secs_f64() * 1000.0;
    let median = ms(rounds[rounds.len() / 2]);
    let lo = ms(rounds[0]);
    let hi = ms(rounds[rounds.len() - 1]);
    format!(
        "[{median:.3}, {lo:.3}, {hi:.3}] ms over {} rounds",
        rounds.len()
    )
}

/// Each query's time pooled as its p50 and p99 in milliseconds
///
/// # Arguments
///
/// * `took` - Each query's time, sorted in place
fn percentiles(took: &mut [Duration]) -> String {
    took.sort();
    let ms = |at: f64| {
        let index = ((took.len() as f64 * at).ceil() as usize).clamp(1, took.len()) - 1;
        took[index].as_secs_f64() * 1000.0
    };
    format!(
        "p50 {:.4}, p99 {:.4} ms over {} queries",
        ms(0.50),
        ms(0.99),
        took.len()
    )
}

/// X7's queries' texts, from the spike's `queries.toml`
fn queries() -> anyhow::Result<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/x7-search/queries.toml");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| anyhow::anyhow!("reading {}: {error}", path.display()))?;
    let queries: Queries = toml::from_str(&text)?;
    Ok(queries.query.into_iter().map(|query| query.text).collect())
}

/// The number of timed rounds and the project a command line asks for
///
/// # Arguments
///
/// * `args` - The arguments after the program's name
fn args(mut args: impl Iterator<Item = String>) -> anyhow::Result<(usize, String)> {
    let mut rounds = 10;
    let mut project = "reef".to_string();
    while let Some(arg) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| anyhow::anyhow!("`{arg}` needs a value"))?;
        match arg.as_str() {
            // `--rounds N`, at least one
            "--rounds" => {
                rounds = value.parse()?;
                anyhow::ensure!(rounds > 0, "`--rounds` must be at least 1");
            }
            // `--project NAME`
            "--project" => project = value,
            _ => anyhow::bail!(
                "unknown argument `{arg}`: usage: index_bench [--rounds N] [--project NAME]"
            ),
        }
    }
    Ok((rounds, project))
}
