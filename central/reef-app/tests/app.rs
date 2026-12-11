//! The app's server over shoal in-process: its pages, its server functions and reef's JSON API on
//! one port, with plans put through the CLI as a user would
//!
//! One server serves every case, since the service is the process's own. Each case works in a
//! project of its own. Every caller signs in, so the server has a user of its own, an admin,
//! whose token the suite's requests send and whose login the CLI's credentials file keeps.

// a handler's future over shoal's client nests past the compiler's default depth
#![recursion_limit = "256"]

use reef_api::{NewUser, TokenKind, UserAdded};
use reef_service::{Asker, Conf, Service};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use tokio::runtime::Runtime;

/// The one server every case talks to, and what it needs to talk to it
struct Fx {
    /// The runtime the server, the service and every case run on
    runtime: Runtime,
    /// Where the app listens
    address: SocketAddr,
    /// The directory every case's repos and files go in
    dir: PathBuf,
    /// A config naming the app's address, for the CLI
    conf: PathBuf,
    /// The credentials file holding the suite's user's login, for the CLI
    credentials: PathBuf,
    /// The token the suite's user signs in with, which its own requests send
    token: String,
    /// A plain HTTP client
    http: reqwest::Client,
}

/// The name of the user the suite's server has of its own
const TESTER: &str = "tester";

/// The password the suite's user signs in with
const PASSWORD: &str = "correct horse battery";

/// The server, started the first time a case asks
fn fx() -> &'static Fx {
    static FX: OnceLock<Fx> = OnceLock::new();
    FX.get_or_init(|| Fx::start().expect("the app's server starts"))
}

impl Fx {
    /// Opens the service over a fresh in-process pool and serves the app's router on a port of
    /// its own
    fn start() -> anyhow::Result<Fx> {
        // a fresh directory under cargo's target dir, rather than a tmpfs `/tmp`
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("reef-app");
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        // Dioxus serves the client's files from `public` beside the binary, where dx bundles
        // them, and the suite's binary has none: an empty one serves the pages alone
        let exe = std::env::current_exe()?;
        let public = exe
            .parent()
            .ok_or_else(|| anyhow::anyhow!("{} has no directory", exe.display()))?
            .join("public");
        std::fs::create_dir_all(public)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        // the service over a pool of its own, its first user signed in, and the app's router on
        // any free local port
        let (address, token) = runtime.block_on(async {
            let mut conf = Conf::default();
            conf.shoal.data = Some(dir.join("shoal"));
            conf.shoal.cores = 1;
            let service = Service::shared(&conf).await?;
            let token = tester(service).await?;
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let address = listener.local_addr()?;
            let router = reef_app::server::router(service);
            tokio::spawn(async move { axum::serve(listener, router).await });
            anyhow::Ok((address, token))
        })?;
        // the CLI finds the app where the config says the JSON API is, served plain here, as
        // only a proxy on this host is, since the suite is of the app and not its listeners
        let conf = dir.join("reef.toml");
        std::fs::write(&conf, format!("[api]\nurl = \"http://{address}\"\n"))?;
        // and the suite's user's login, kept for that root
        let credentials = dir.join("credentials.toml");
        let login = reef::credentials::Login {
            user: TESTER.to_string(),
            token: token.clone(),
        };
        reef::credentials::keep(&credentials, &format!("http://{address}"), login)?;
        let http = reqwest::Client::builder().no_proxy().build()?;
        Ok(Fx {
            runtime,
            address,
            dir,
            conf,
            credentials,
            token,
            http,
        })
    }

    /// Runs one `reef` command from a directory, returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The working directory to run it from
    /// * `args` - The command line after `reef --conf <config> --credentials <file>`
    async fn reef(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<String> {
        // the command line as typed, with the app's config and the suite's user's login named
        let conf = self.conf.to_str().expect("the config is a utf-8 path");
        let credentials = self
            .credentials
            .to_str()
            .expect("the credentials are a utf-8 path");
        let line = ["reef", "--conf", conf, "--credentials", credentials]
            .into_iter()
            .chain(args.iter().copied());
        let cli = reef::Cli::from_args(line)?;
        // run it, keeping what it printed
        let mut out = Vec::new();
        reef::run(cli, cwd, &mut out).await?;
        Ok(String::from_utf8(out)?)
    }

    /// Registers a fresh repo as a project, with its plans listed and one node put in each,
    /// all through the CLI, returning the repo
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name, which names its repo's directory too
    /// * `plans` - The plans to list in it
    async fn project(&self, project: &str, plans: &[&str]) -> anyhow::Result<PathBuf> {
        // a repo of its own, registered under the project's name
        let repo = repo(&self.dir.join(project))?;
        let path = repo.to_str().expect("the repo is a utf-8 path");
        self.reef(&repo, &["project", "add", project, "--repo", path])
            .await?;
        for plan in plans {
            // each plan listed, then given a node, which says why and what
            self.reef(&repo, &["plan", "new", plan]).await?;
            let file = self.dir.join(format!("{project}-{plan}.yaml"));
            std::fs::write(
                &file,
                format!(
                    "id: A1\ntitle: \"A1 The first of {plan}\"\ndescription:\n  why: \"{plan} has nothing in it.\"\n  what: \"{plan} has a node.\"\n"
                ),
            )?;
            let file = file.to_str().expect("the file is a utf-8 path");
            self.reef(&repo, &["node", "put", file, "--plan", plan])
                .await?;
        }
        Ok(repo)
    }

    /// Gets a path from the app, returning its status and its body
    ///
    /// # Arguments
    ///
    /// * `path` - The path, with its query
    async fn get(&self, path: &str) -> anyhow::Result<(u16, String)> {
        // as the suite's user, as every caller signs in
        let response = self
            .http
            .get(format!("http://{}{path}", self.address))
            .bearer_auth(&self.token)
            .send()
            .await?;
        let status = response.status().as_u16();
        Ok((status, response.text().await?))
    }
}

/// Adds the suite's user as the service's first, an admin from its own host, and signs them in,
/// returning their token
///
/// # Arguments
///
/// * `service` - The service the app serves
async fn tester(service: &Service) -> anyhow::Result<String> {
    // the first user, from the service's own host
    let new = NewUser {
        name: TESTER.to_string(),
        password: PASSWORD.to_string(),
        admin: true,
    };
    let local = Asker {
        local: true,
        ..Asker::default()
    };
    let UserAdded::Added(_) = service.add_user(new, local).await? else {
        anyhow::bail!("`{TESTER}` was taken in a fresh service");
    };
    // and a token for the suite's requests and the CLI
    let issued = service
        .sign_in(TESTER, PASSWORD, TokenKind::Cli, "the suite", None)
        .await?
        .ok_or_else(|| anyhow::anyhow!("`{TESTER}` didn't sign in"))?;
    Ok(issued.token)
}

/// Makes a fresh git repo with one commit
///
/// # Arguments
///
/// * `dir` - Where to make it, wiped first
fn repo(dir: &Path) -> anyhow::Result<PathBuf> {
    // wipe what an earlier run left, and start an empty repo there
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    std::fs::create_dir_all(dir)?;
    for args in [
        &["init", "-q"][..],
        &["commit", "-q", "--allow-empty", "-m", "start"][..],
    ] {
        // from the directory alone, as the suite's author, with no one's config
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=reef",
                "-c",
                "user.email=reef@example.invalid",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()?;
        anyhow::ensure!(
            output.status.success(),
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(dir.canonicalize()?)
}

/// The JSON API answers on the app's own port: the projects, a plan and its payload
#[test]
fn the_json_api_answers_on_the_apps_port() -> anyhow::Result<()> {
    let fx = fx();
    fx.runtime.block_on(async {
        // a project and a plan put through the CLI, which found the app as the JSON API
        fx.project("api", &["central"]).await?;
        // the projects, as the JSON API lists them
        let (status, body) = fx.get(reef_api::paths::PROJECTS).await?;
        assert_eq!(status, 200, "{body}");
        let projects: Vec<reef_api::Project> = serde_json::from_str(&body)?;
        assert!(projects.iter().any(|project| project.name == "api"));
        // the plan's payload holds the node the CLI put
        let plan = reef_model::PlanName::new("api", "central")?;
        let (status, body) = fx.get(&reef_api::paths::payload(&plan)).await?;
        assert_eq!(status, 200, "{body}");
        let payload: reef_model::Payload = serde_json::from_str(&body)?;
        assert_eq!(
            payload
                .nodes
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["A1"]
        );
        anyhow::Ok(())
    })
}

/// The front page is rendered on the server with a link to every plan of every project
#[test]
fn the_picker_links_every_plan() -> anyhow::Result<()> {
    let fx = fx();
    fx.runtime.block_on(async {
        // two plans in one project
        fx.project("picker", &["first", "second"]).await?;
        // the front page, as the server renders it
        let (status, body) = fx.get("/").await?;
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("picker"), "{body}");
        for plan in ["first", "second"] {
            let href = format!("href=\"/plans/picker/{plan}\"");
            assert!(body.contains(&href), "no {href} in {body}");
        }
        anyhow::Ok(())
    })
}

/// The markup after a marker, up to the next of another, or to its end
///
/// # Arguments
///
/// * `body` - The page's markup
/// * `from` - Where the part starts, which must be there
/// * `to` - What ends it, if it comes
fn part<'a>(body: &'a str, from: &str, to: &str) -> &'a str {
    // after the marker, up to whatever comes next of the other
    let start = body
        .find(from)
        .unwrap_or_else(|| panic!("no {from} in {body}"));
    let rest = &body[start + from.len()..];
    match rest.find(to) {
        Some(end) => &rest[..end],
        None => rest,
    }
}

/// Markup without its comments, such as the markers Dioxus leaves around text for hydration
///
/// # Arguments
///
/// * `markup` - The markup
fn unmarked(markup: &str) -> String {
    // everything outside a comment, in order
    let mut kept = String::with_capacity(markup.len());
    let mut rest = markup;
    while let Some(start) = rest.find("<!--") {
        kept.push_str(&rest[..start]);
        // an unclosed comment runs to the end
        rest = match rest[start..].find("-->") {
            Some(end) => &rest[start + end + 3..],
            None => "",
        };
    }
    kept.push_str(rest);
    kept
}

/// The front page is rendered on the server with each plan summed up, so it reads right before
/// the page's script runs: its project's counts, the active plan first though the other was
/// written since, who started its node, what went done today, who listed each, and its last
/// update relative, the exact time on hover
#[test]
fn the_front_page_sums_up_each_plan_on_the_server() -> anyhow::Result<()> {
    let fx = fx();
    fx.runtime.block_on(async {
        // two plans, one with its node started, then the other's node done
        let repo = fx.project("explorer", &["busy", "quiet"]).await?;
        fx.reef(&repo, &["start", "A1", "--plan", "busy"]).await?;
        fx.reef(&repo, &["status", "A1", "done", "--plan", "quiet"])
            .await?;
        // the front page, as the server renders it, without the markers hydration reads
        let (status, body) = fx.get("/").await?;
        assert_eq!(status, 200, "{body}");
        let body = unmarked(&body);
        // the project's card counts its plans and the active one
        let card = part(&body, "data-project=\"explorer\"", "data-project=\"");
        assert!(card.contains("2 plans · 1 active"), "{card}");
        // the active plan comes first, though the other was written since
        let busy = card
            .find("class=\"reef-app-plan-row active\" data-plan=\"explorer/busy\"")
            .expect("busy is listed active");
        let quiet = card
            .find("class=\"reef-app-plan-row\" data-plan=\"explorer/quiet\"")
            .expect("quiet is listed idle");
        assert!(busy < quiet, "busy isn't first in {card}");
        // the active plan names its node in progress and who started it, with no session on it
        let row = part(card, "data-plan=\"explorer/busy\"", "data-plan=\"");
        assert!(row.contains("s-no-sessions"), "{row}");
        assert!(row.contains("<code>A1</code> tester"), "{row}");
        assert!(row.contains("0 of 1 done"), "{row}");
        // the other counts its node done today, and says who listed it and wrote it last, just
        // now, with the exact time on hover
        let row = part(card, "data-plan=\"explorer/quiet\"", "data-plan=\"");
        assert!(row.contains("1 of 1 done"), "{row}");
        assert!(row.contains("1 done in the last 24 hours"), "{row}");
        assert!(row.contains("title=\"A1\""), "{row}");
        assert!(row.contains("listed by tester"), "{row}");
        let updated = part(row, "class=\"reef-app-updated\" title=\"", "</span>");
        assert!(
            updated.contains(" UTC\"") && updated.contains("updated just now by tester"),
            "{updated}"
        );
        anyhow::Ok(())
    })
}

/// A plan's page is rendered on the server naming its plan, and a plan that isn't there says so
#[test]
fn a_plans_page_names_its_plan() -> anyhow::Result<()> {
    let fx = fx();
    fx.runtime.block_on(async {
        fx.project("page", &["central"]).await?;
        // the plan's own page
        let (status, body) = fx.get("/plans/page/central").await?;
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("page/central"), "{body}");
        assert!(!body.contains("class=\"reef-app-error\""), "{body}");
        // a plan its project doesn't have
        let (_, body) = fx.get("/plans/page/missing").await?;
        assert!(body.contains("is not a plan of its project"), "{body}");
        // the reef.css the pages link
        let (status, body) = fx.get("/reef.css").await?;
        assert_eq!(status, 200);
        assert!(body.contains(".reef"), "reef.css is empty");
        anyhow::Ok(())
    })
}

/// The editor's save writes a node over the version it read, and writes nothing for a stale
/// save, one that would add a problem, or YAML that isn't the node's
#[test]
fn the_editor_saves_over_the_version_it_read() -> anyhow::Result<()> {
    use reef_app::calls::{Saved, node_text, save_node};
    let fx = fx();
    fx.runtime.block_on(async {
        let repo = fx.project("editor", &["central"]).await?;
        // the server functions as the panel calls them, on the server's side
        let read = || node_text("editor".into(), "central".into(), "A1".into());
        let save = |yaml: String, version: u64| {
            save_node(
                "editor".into(),
                "central".into(),
                "A1".into(),
                yaml,
                version,
            )
        };
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        // a new title, over the version read, is written
        let text = read().await.map_err(failed)?;
        let renamed = text
            .yaml
            .replace("The first of central", "The first, renamed");
        let saved = save(renamed, text.version).await.map_err(failed)?;
        assert!(
            matches!(saved, Saved::Applied { version } if version > text.version),
            "{saved:?}"
        );
        let text = read().await.map_err(failed)?;
        assert!(text.yaml.contains("The first, renamed"), "{}", text.yaml);
        // the CLI moves it on, so a save from the older reading is stale and shows the newer
        fx.reef(&repo, &["status", "A1", "done"]).await?;
        let saved = save(text.yaml.clone(), text.version)
            .await
            .map_err(failed)?;
        match saved {
            Saved::Stale { now: Some(now) } => {
                assert!(now.version > text.version);
                assert!(now.yaml.contains("status: done"), "{}", now.yaml);
            }
            other => panic!("a save from an older reading was {other:?}"),
        }
        // a need the plan lacks would add a problem, so it is refused with check's message
        let text = read().await.map_err(failed)?;
        let broken = format!("{}needs: [NOPE]\n", text.yaml);
        match save(broken, text.version).await.map_err(failed)? {
            Saved::Refused { problems } => {
                assert!(problems.iter().any(|p| p.contains("NOPE")), "{problems:?}")
            }
            other => panic!("a need the plan lacks was {other:?}"),
        }
        // YAML that isn't a spec, and another node's, write nothing
        for yaml in ["id: [".to_string(), text.yaml.replace("id: A1", "id: A2")] {
            let saved = save(yaml.clone(), text.version).await.map_err(failed)?;
            assert!(matches!(saved, Saved::Invalid { .. }), "{yaml}: {saved:?}");
        }
        assert_eq!(read().await.map_err(failed)?, text);
        anyhow::Ok(())
    })
}

/// The queue's server functions move an entry by writing its one row, take one off, and the CLI
/// lists the queue as they left it
#[test]
fn the_queue_moves_an_entry_with_one_row() -> anyhow::Result<()> {
    use reef_api::{Place, QueueEdit, Queued};
    use reef_app::calls::{edit_queue, queue};
    let fx = fx();
    fx.runtime.block_on(async {
        // two plans of A1 each, and B1 in the first, queued after them through the CLI
        let repo = fx.project("queued", &["first", "second"]).await?;
        let file = fx.dir.join("queued-b1.yaml");
        std::fs::write(
            &file,
            "id: B1\ntitle: \"B1 The second of first\"\ndescription:\n  why: \"first has one node.\"\n  what: \"first has two.\"\n",
        )?;
        let file = file.to_str().expect("the file is a utf-8 path");
        fx.reef(&repo, &["node", "put", file, "--plan", "first"])
            .await?;
        for node in ["queued/first/A1", "queued/second/A1", "queued/first/B1"] {
            fx.reef(&repo, &["queue", "add", node]).await?;
        }
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        // the queue as the panel reads it
        let ranks = |listing: reef_api::QueueListing| -> Vec<(String, String)> {
            listing
                .entries
                .into_iter()
                .map(|listed| (listed.entry.node.to_string(), listed.rank))
                .collect()
        };
        let before = ranks(queue("queued".into(), "first".into()).await.map_err(failed)?);
        // `first`'s queue alone, A1 then B1
        assert_eq!(before.len(), 2, "{before:?}");
        // B1 to the top, as a drag does it
        let edit = QueueEdit::Move {
            node: "queued/first/B1".parse()?,
            at: Place::Top,
        };
        let moved = edit_queue("queued".into(), edit).await.map_err(failed)?;
        assert!(matches!(moved, Queued::Applied { .. }), "{moved:?}");
        let after = ranks(queue("queued".into(), "first".into()).await.map_err(failed)?);
        // B1 is first, under a rank of its own, and A1's row is as it was
        assert_eq!(after[0].0, "queued/first/B1");
        assert_ne!(after[0].1, before[1].1);
        assert_eq!(&after[1..], &before[..1]);
        // and the CLI lists it first
        let ls = fx.reef(&repo, &["queue", "ls"]).await?;
        assert!(ls.starts_with("1. queued/first/B1 "), "{ls}");
        // taken off through the server function, it is gone from the CLI's listing too
        let edit = QueueEdit::Remove {
            node: "queued/first/B1".parse()?,
        };
        edit_queue("queued".into(), edit).await.map_err(failed)?;
        let ls = fx.reef(&repo, &["queue", "ls"]).await?;
        assert!(!ls.contains("B1"), "{ls}");
        anyhow::Ok(())
    })
}

/// The node menu's server function sets a node's status over the version it read, writes
/// nothing for a status the node has already, and refuses a group, whose status is its members'
#[test]
fn a_status_is_set_over_the_version_read() -> anyhow::Result<()> {
    use reef_app::calls::{StatusSet, node_text, set_status};
    use reef_model::Status;
    let fx = fx();
    fx.runtime.block_on(async {
        // a plan of A1, and a group G1 of one member put beside it through the CLI
        let repo = fx.project("statused", &["only"]).await?;
        let file = fx.dir.join("statused-g1.yaml");
        std::fs::write(
            &file,
            "id: G1\ntitle: \"G1 A group\"\ndescription:\n  why: \"only has no group.\"\n  what: \"only has one.\"\nnodes:\n- id: M1\n  title: \"M1 Its member\"\n  description:\n    why: \"G1 is empty.\"\n    what: \"G1 has a member.\"\n",
        )?;
        let file = file.to_str().expect("the file is a utf-8 path");
        fx.reef(&repo, &["node", "put", file, "--plan", "only"])
            .await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        // the status a node is at, as the editor reads it
        let read = || async {
            node_text("statused".into(), "only".into(), "A1".into())
                .await
                .map_err(failed)
        };
        let set = |id: &str, status: Status| {
            set_status("statused".into(), "only".into(), id.to_string(), status)
        };
        // A1 blocked is written over the version read, a version later
        let before = read().await?;
        match set("A1", Status::Blocked).await.map_err(failed)? {
            StatusSet::Applied { version } => assert!(version > before.version, "{version}"),
            other => panic!("blocking A1 was {other:?}"),
        }
        let blocked = read().await?;
        assert!(blocked.yaml.contains("status: blocked"), "{}", blocked.yaml);
        // blocked again writes nothing
        let again = set("A1", Status::Blocked).await.map_err(failed)?;
        assert_eq!(again, StatusSet::Unchanged);
        assert_eq!(read().await?.version, blocked.version);
        // back to do, the default, its status is left out of its YAML
        let undone = set("A1", Status::Todo).await.map_err(failed)?;
        assert!(matches!(undone, StatusSet::Applied { .. }), "{undone:?}");
        let todo = read().await?;
        assert!(!todo.yaml.contains("status:"), "{}", todo.yaml);
        // a group's status is its members', and a node the plan lacks has none
        assert_eq!(
            set("G1", Status::Done).await.map_err(failed)?,
            StatusSet::Group
        );
        assert_eq!(
            set("NOPE", Status::Done).await.map_err(failed)?,
            StatusSet::NotInPlan
        );
        // the member is a node like any other
        let member = set("M1", Status::InProgress).await.map_err(failed)?;
        assert!(matches!(member, StatusSet::Applied { .. }), "{member:?}");
        anyhow::Ok(())
    })
}

/// A node's captured revisions are served by the app's server functions, each listing its files,
/// and each file's hunks fetched alone, as the Changes tab opens it
#[test]
fn revisions_are_served_a_file_at_a_time() -> anyhow::Result<()> {
    use reef_app::calls::{revision_file, revisions};
    let fx = fx();
    fx.runtime.block_on(async {
        // A1 started in its project's repo, a file written there and staged, and captured
        let repo = fx.project("captured", &["central"]).await?;
        fx.reef(&repo, &["start", "A1"]).await?;
        std::fs::write(repo.join("a.txt"), "one\ntwo\n")?;
        let staged = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["add", "a.txt"])
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .status()?;
        anyhow::ensure!(staged.success(), "git add failed");
        let out = fx.reef(&repo, &["node", "capture"]).await?;
        assert!(out.starts_with("captured `A1` as revision 1"), "{out}");
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        // the revision lists its file without its hunks
        let listed = revisions("captured".into(), "central".into(), "A1".into())
            .await
            .map_err(failed)?;
        let [revision] = &listed[..] else {
            anyhow::bail!("one capture listed {} revisions", listed.len());
        };
        assert_eq!(revision.revision, 1);
        assert_eq!(revision.files[0].path(), "a.txt");
        assert_eq!((revision.files[0].added, revision.files[0].removed), (2, 0));
        // and the file is fetched alone, its lines numbered, or none for a path not listed
        let file = |path: &str| {
            revision_file(
                "captured".into(),
                "central".into(),
                "A1".into(),
                1,
                path.into(),
            )
        };
        let read = file("a.txt").await.map_err(failed)?;
        let read = read.ok_or_else(|| anyhow::anyhow!("the listed file wasn't served"))?;
        let lines: Vec<(Option<u32>, &str)> = read.hunks[0]
            .lines
            .iter()
            .map(|line| (line.new, line.text.as_str()))
            .collect();
        assert_eq!(lines, [(Some(1), "one"), (Some(2), "two")]);
        assert!(file("b.txt").await.map_err(failed)?.is_none());
        anyhow::Ok(())
    })
}

/// A node's timeline is served whole: its edits, its start, its capture and its comment, newest
/// first
#[test]
fn a_nodes_timeline_is_served() -> anyhow::Result<()> {
    use reef_api::Target;
    use reef_app::calls::{node_timeline, start_thread};
    let fx = fx();
    fx.runtime.block_on(async {
        // A1 put, started, a file staged and captured, then a thread started on it
        let repo = fx.project("timeline", &["central"]).await?;
        fx.reef(&repo, &["start", "A1"]).await?;
        std::fs::write(repo.join("a.txt"), "one\ntwo\n")?;
        let staged = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["add", "a.txt"])
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .status()?;
        anyhow::ensure!(staged.success(), "git add failed");
        fx.reef(&repo, &["node", "capture"]).await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        start_thread(
            "timeline".into(),
            "central".into(),
            "A1".into(),
            Target::Node,
            "Why *this*?\n\nMore below.".into(),
            false,
        )
        .await
        .map_err(failed)?;
        // newest first: the comment, the capture, the status `reef start` set once it recorded
        // the start, the start, and A1's addition
        let timeline = node_timeline("timeline".into(), "central".into(), "A1".into(), 0)
            .await
            .map_err(failed)?;
        let told: Vec<(&str, String)> = timeline
            .moments
            .iter()
            .map(|moment| (moment.kind(), moment.describe()))
            .collect();
        let kinds: Vec<&str> = told.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(
            kinds,
            ["comment", "capture", "edit", "start", "edit"],
            "{told:?}"
        );
        assert_eq!(told[0].1, "commented in thread #1: Why *this*?");
        assert_eq!(told[1].1, "captured revision 1: 1 file +2 −0");
        assert_eq!(told[2].1, "status unset → in-progress");
        assert!(told[3].1.starts_with("started on main at "), "{told:?}");
        assert_eq!(told[4].1, "added");
        assert!(!timeline.older);
        assert!(
            timeline
                .moments
                .windows(2)
                .all(|pair| pair[0].at >= pair[1].at)
        );
        anyhow::Ok(())
    })
}

/// A plan's timeline is read from its newest write, as many pages as asked, so a read of more
/// holds a read of fewer's writes first, with no gap or repeat between them (C141)
#[test]
fn a_plans_activity_is_read_from_the_newest() -> anyhow::Result<()> {
    use reef_api::{Edited, HISTORY_MAX};
    use reef_app::calls::plan_activity;
    let fx = fx();
    fx.runtime.block_on(async {
        // A1 put, then its status set 204 times through the CLI, which makes 205 writes
        let repo = fx.project("activity", &["central"]).await?;
        let total = HISTORY_MAX + 5;
        for n in 1..total {
            let status = if n % 2 == 1 { "in-progress" } else { "todo" };
            fx.reef(&repo, &["status", "A1", status]).await?;
        }
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        // a read of 200 holds the newest 200, by the suite's user, with older ones kept
        let first = plan_activity(
            "activity".into(),
            "central".into(),
            HISTORY_MAX,
            0,
            u64::MAX,
        )
        .await
        .map_err(failed)?;
        assert_eq!(first.page.writes.len(), HISTORY_MAX);
        assert!(first.page.older.is_some());
        assert!(first.now >= first.page.writes[0].at);
        assert_eq!(first.page.writes[0].author.user.as_deref(), Some(TESTER));
        // a read of more holds them all, the newest 200 as the first read had them
        let all = plan_activity(
            "activity".into(),
            "central".into(),
            2 * HISTORY_MAX,
            0,
            u64::MAX,
        )
        .await
        .map_err(failed)?;
        assert_eq!(all.page.writes.len(), total);
        assert!(all.page.older.is_none());
        assert_eq!(all.page.writes[..HISTORY_MAX], first.page.writes[..]);
        assert!(
            all.page
                .writes
                .windows(2)
                .all(|pair| pair[0].at >= pair[1].at)
        );
        // each leaves A1 at the version before the one above it, so none is missed or repeated,
        // and the oldest is its addition
        let versions: Vec<Option<u64>> = all
            .page
            .writes
            .iter()
            .map(|wrote| wrote.nodes[0].version)
            .collect();
        let expected: Vec<Option<u64>> = (1..=total as u64).rev().map(Some).collect();
        assert_eq!(versions, expected);
        assert_eq!(all.page.writes[total - 1].nodes[0].edits, [Edited::Added]);
        anyhow::Ok(())
    })
}

/// Comments are kept and read through the app's server functions: a thread on the node and one
/// on a line of its revision, a reply, and a mark over the version read, a stale one refused;
/// then a review started, its comments read back pending and unmarkable, and submitted at once
#[test]
fn comments_are_kept_through_server_functions() -> anyhow::Result<()> {
    use reef_api::{Anchor, Commented, Marked, ReviewState, Reviewed, Side, Target, ThreadState};
    use reef_app::calls::{
        mark_review, mark_thread, plan_reviews, plan_threads, reply_to, start_thread,
    };
    let fx = fx();
    fx.runtime.block_on(async {
        // A1 started and captured with one new file
        let repo = fx.project("commented", &["central"]).await?;
        fx.reef(&repo, &["start", "A1"]).await?;
        std::fs::write(repo.join("a.txt"), "one\ntwo\n")?;
        let staged = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["add", "a.txt"])
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .status()?;
        anyhow::ensure!(staged.success(), "git add failed");
        fx.reef(&repo, &["node", "capture"]).await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let (project, plan) = (|| "commented".to_string(), || "central".to_string());
        // a general thread, and one on the file's second line, each kept
        let general = start_thread(
            project(),
            plan(),
            "A1".into(),
            Target::Node,
            "Looks *good*".into(),
            false,
        )
        .await
        .map_err(failed)?;
        assert!(
            matches!(general, Commented::Added { comment: 1, .. }),
            "{general:?}"
        );
        let line = Target::Line(Anchor {
            revision: 1,
            path: "a.txt".to_string(),
            side: Side::New,
            line: 2,
        });
        let on_line = start_thread(
            project(),
            plan(),
            "A1".into(),
            line.clone(),
            "Why two?".into(),
            false,
        )
        .await
        .map_err(failed)?;
        assert!(
            matches!(on_line, Commented::Added { comment: 2, .. }),
            "{on_line:?}"
        );
        // a reply in the line's thread, then the plan's threads read back rendered
        let replied = reply_to(project(), plan(), 2, "Because.".into(), false)
            .await
            .map_err(failed)?;
        assert!(
            matches!(replied, Commented::Added { comment: 3, .. }),
            "{replied:?}"
        );
        let threads = plan_threads(project(), plan()).await.map_err(failed)?;
        let read: Vec<(u32, Target, usize)> = threads
            .iter()
            .map(|thread| (thread.number, thread.target.clone(), thread.comments.len()))
            .collect();
        assert_eq!(read, [(1, Target::Node, 1), (2, line, 2)]);
        assert_eq!(threads[0].comments[0].html, "<p>Looks <em>good</em></p>\n");
        // resolved over the version read, then stale over the same version
        let resolved = mark_thread(project(), plan(), 2, ThreadState::Resolved, 1)
            .await
            .map_err(failed)?;
        let Marked::Marked { thread } = resolved else {
            anyhow::bail!("the mark was refused: {resolved:?}");
        };
        assert_eq!((thread.state, thread.version), (ThreadState::Resolved, 2));
        let stale = mark_thread(project(), plan(), 2, ThreadState::Open, 1)
            .await
            .map_err(failed)?;
        assert!(matches!(stale, Marked::Stale { .. }), "{stale:?}");
        // a thread started in a review, which starts one, and a reply added to it
        let pending = start_thread(
            project(),
            plan(),
            "A1".into(),
            Target::Node,
            "Later, maybe.".into(),
            true,
        )
        .await
        .map_err(failed)?;
        let Commented::Added { thread, comment } = pending else {
            anyhow::bail!("the review's thread wasn't kept: {pending:?}");
        };
        assert!(thread.pending && thread.comments[0].review.is_some());
        assert_eq!(comment, 5);
        let added = reply_to(project(), plan(), 5, "And this.".into(), true)
            .await
            .map_err(failed)?;
        assert!(
            matches!(added, Commented::Added { comment: 6, .. }),
            "{added:?}"
        );
        let reviews = plan_reviews(project(), plan()).await.map_err(failed)?;
        assert_eq!(reviews.len(), 1);
        assert_eq!((reviews[0].number, reviews[0].comments), (4, 2));
        // the app reads it pending, and it can't be marked until the review is submitted
        let threads = plan_threads(project(), plan()).await.map_err(failed)?;
        assert!(
            threads
                .iter()
                .any(|thread| thread.number == 5 && thread.pending)
        );
        let early = mark_thread(project(), plan(), 5, ThreadState::Resolved, 1)
            .await
            .map_err(failed)?;
        assert!(matches!(early, Marked::Pending { thread: 5 }), "{early:?}");
        // submitted over the version read, it is published, and no review is open
        let submitted = mark_review(
            project(),
            plan(),
            "A1".into(),
            ReviewState::Submitted,
            reviews[0].version,
        )
        .await
        .map_err(failed)?;
        assert!(
            matches!(submitted, Reviewed::Marked { .. }),
            "{submitted:?}"
        );
        let threads = plan_threads(project(), plan()).await.map_err(failed)?;
        let published = threads.iter().find(|thread| thread.number == 5).unwrap();
        assert!(!published.pending && published.comments.iter().all(|c| c.review.is_none()));
        assert!(
            plan_reviews(project(), plan())
                .await
                .map_err(failed)?
                .is_empty()
        );
        anyhow::Ok(())
    })
}

/// A chapter is answered as runs of HTML and views: its headings under mdbook's ids, its links
/// under the plan's served docs, and each fence a view between runs, and a plan naming no docs
/// opens with its root node's body, read the same way
#[test]
fn a_chapter_is_answered_as_runs() -> anyhow::Result<()> {
    use reef_app::calls::{book, chapter, node_chapter};
    use reef_model::{BookItem, Run};
    let fx = fx();
    fx.runtime.block_on(async {
        // a plan whose docs are a folder of its pages: an intro, and a chapter with a fence
        let repo = fx.project("chaptered", &["central", "bare"]).await?;
        let pages = [
            ("docs/README.md", "# Intro\n\nRead [the rows](rows.md#rows).\n"),
            (
                "docs/rows.md",
                "# Rows\n\n## Rows\n\nSee [A1](node:A1).\n\n```reef\nfocus = \"A1\"\n```\n\n```reef\nbogus = 1\n```\n\nAfter.\n",
            ),
        ];
        for (path, text) in pages {
            let file = fx.dir.join(path.replace('/', "-"));
            std::fs::write(&file, text)?;
            let file = file.to_str().expect("the file is a utf-8 path");
            fx.reef(&repo, &["page", "put", path, file, "--plan", "central"])
                .await?;
        }
        fx.reef(&repo, &["plan", "docs", "central", "docs"]).await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let project = || "chaptered".to_string();
        let plan = || "central".to_string();
        // the book lists both, each with the page it is served as
        let read = book(project(), plan()).await.map_err(failed)?;
        let served = "/api/v1/projects/chaptered/plans/central/docs/";
        let pages: Vec<(Option<&str>, Option<&str>)> = read
            .chapters()
            .into_iter()
            .map(|c| (c.path.as_deref(), c.page.as_deref()))
            .collect();
        let intro = format!("{served}docs/index.html");
        let rows_page = format!("{served}docs/rows.html");
        assert_eq!(
            pages,
            [
                (Some("docs/README.md"), Some(intro.as_str())),
                (Some("docs/rows.md"), Some(rows_page.as_str())),
            ],
            "{read:?}"
        );
        // the chapter is its runs: HTML with mdbook's ids, a view, a fence that can't be read,
        // then HTML
        let text = chapter(project(), plan(), "docs/rows.md".into())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("the chapter wasn't answered"))?;
        assert_eq!(text.title, "Rows");
        let [
            Run::Html { html: first },
            Run::View { spec },
            Run::Unread { error },
            Run::Html { html: last },
        ] = &text.runs[..]
        else {
            anyhow::bail!("runs of HTML, a view, an unread fence and HTML: {text:?}");
        };
        assert!(first.starts_with("<h1 id=\"rows\">Rows</h1>"), "{first}");
        assert!(first.contains("<h2 id=\"rows-1\">Rows</h2>"), "{first}");
        assert!(first.contains(r#"data-goto="A1""#), "{first}");
        assert_eq!(spec.focus.as_deref(), Some("A1"));
        assert!(error.contains("bogus"), "{error}");
        assert_eq!(last, "<p>After.</p>\n");
        // a link to another chapter leads to the page the book serves it as, at its heading
        let intro_text = chapter(project(), plan(), "docs/README.md".into())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("the intro wasn't answered"))?;
        let [Run::Html { html }] = &intro_text.runs[..] else {
            anyhow::bail!("the intro is one run: {intro_text:?}");
        };
        assert!(html.contains(&format!("href=\"{rows_page}#rows\"")), "{html}");
        // a doc the plan has none of is no chapter
        assert!(
            chapter(project(), plan(), "docs/gone.md".into())
                .await
                .map_err(failed)?
                .is_none()
        );
        // a plan naming no docs opens with its root node, its body read as runs under its title
        let node = fx.dir.join("chaptered-bare-a1.md");
        std::fs::write(
            &node,
            "---\n# version: 1\nid: A1\ntitle: \"A1 The first of bare\"\ndescription:\n  why: \"bare has nothing in it.\"\n  what: \"bare has a node.\"\n---\n\nThe plan's root.\n\n```reef\nexpand = \"all\"\n```\n",
        )?;
        let node = node.to_str().expect("the file is a utf-8 path");
        fx.reef(&repo, &["node", "put", node, "--plan", "bare"])
            .await?;
        let bare = book(project(), "bare".into()).await.map_err(failed)?;
        let Some(BookItem::Chapter(root)) = bare.items.first() else {
            anyhow::bail!("a plan naming no docs opens with its root: {bare:?}");
        };
        assert_eq!((root.node.as_deref(), root.page.as_deref()), (Some("A1"), None));
        let text = node_chapter(project(), "bare".into(), "A1".into())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("the root's chapter wasn't answered"))?;
        assert_eq!(text.title, "A1 The first of bare");
        let [Run::Html { html }, Run::View { .. }] = &text.runs[..] else {
            anyhow::bail!("the root's body is HTML, then its view: {text:?}");
        };
        assert!(
            html.starts_with("<h1 id=\"a1-the-first-of-bare\">A1 The first of bare</h1>"),
            "{html}"
        );
        assert!(html.contains("<p>The plan's root.</p>"), "{html}");
        assert!(
            node_chapter(project(), "bare".into(), "Z9".into())
                .await
                .map_err(failed)?
                .is_none()
        );
        anyhow::Ok(())
    })
}

/// A node's runs that ended are served with it once the store keeps them, on its Timeline too,
/// and each criterion naming a test that ran gets that test's last result (C108)
#[test]
fn a_nodes_kept_runs_and_its_criteria_results_are_served() -> anyhow::Result<()> {
    use reef_api::{
        Author, Binary, BinaryState, EndedTest, OpenRun, RunReport, RunState, TestOutcome,
    };
    use reef_app::calls::{criterion_results, node_test_runs, node_timeline};
    let fx = fx();
    fx.runtime.block_on(async {
        // a node whose criteria name a test that will run, and one that won't
        let repo = fx.project("kept-runs", &["central"]).await?;
        let file = fx.dir.join("kept-runs-a2.yaml");
        std::fs::write(
            &file,
            "id: A2\ntitle: \"A2 Tested\"\ndescription:\n  why: \"Nothing adds.\"\n  what: \"It adds.\"\nacceptance:\n- unit: It adds\n  test: crates/kept/src/lib.rs::tests::adds\n- unit: It never ran\n  test: crates/kept/src/lib.rs::tests::never\n",
        )?;
        let file = file.to_str().expect("the file is a utf-8 path");
        fx.reef(&repo, &["node", "put", file, "--plan", "central"])
            .await?;
        // a run on it passes, its tests told as they ended
        let service = reef_app::server::service();
        let open = OpenRun {
            id: "kept-a2".to_string(),
            project: "kept-runs".to_string(),
            plan: Some("central".to_string()),
            node: Some("A2".to_string()),
            host: "box".to_string(),
            cwd: "/src/kept".into(),
            commit: None,
            command: ["cargo", "test"].map(String::from).to_vec(),
            elapsed_ms: 0,
            state: RunState::Building,
            binaries: Vec::new(),
            failures: Vec::new(),
            ended: Vec::new(),
        };
        service.open_test_run(open, &Author::default()).await?;
        let report = RunReport {
            elapsed_ms: 1_000,
            state: RunState::Passed,
            binaries: vec![Binary {
                package: "kept".to_string(),
                target: "unittests src/lib.rs".to_string(),
                total: 1,
                guessed: false,
                passed: 1,
                failed: 0,
                ignored: 0,
                state: BinaryState::Done,
                started_ms: Some(100),
                ended_ms: Some(900),
            }],
            failures: Vec::new(),
            ended: vec![EndedTest {
                binary: 0,
                test: "tests::adds".to_string(),
                outcome: TestOutcome::Passed,
            }],
        };
        service.report_test_run("kept-a2", report).await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let project = || "kept-runs".to_string();
        // the node's runs, as the Tests tab lists them
        let runs = node_test_runs(project(), "central".into(), "A2".into())
            .await
            .map_err(failed)?;
        let ids: Vec<(&str, RunState)> = runs
            .iter()
            .map(|run| (run.id.as_str(), run.state))
            .collect();
        assert_eq!(ids, [("kept-a2", RunState::Passed)]);
        // its Timeline's run
        let timeline = node_timeline(project(), "central".into(), "A2".into(), 50)
            .await
            .map_err(failed)?;
        let tested: Vec<String> = timeline
            .moments
            .iter()
            .filter(|moment| moment.kind() == "test")
            .map(|moment| moment.describe())
            .collect();
        assert_eq!(tested, ["tests passed: 1 of 1 in 1.0 s · cargo test"]);
        // and the criterion whose test ran, alone
        let found = criterion_results(project(), "central".into(), "A2".into())
            .await
            .map_err(failed)?;
        let said: Vec<(&str, Vec<(&str, TestOutcome)>)> = found
            .iter()
            .map(|(test, results)| {
                let results = results
                    .iter()
                    .map(|result| (result.test.as_str(), result.outcome))
                    .collect();
                (test.as_str(), results)
            })
            .collect();
        assert_eq!(
            said,
            [(
                "crates/kept/src/lib.rs::tests::adds",
                vec![("tests::adds", TestOutcome::Passed)]
            )]
        );
        anyhow::Ok(())
    })
}

/// A project's test runs are served as its page reads them: listed newest first with each
/// failure's output left out, and one read whole with its outputs, its node's and its plan's
/// names kept
#[test]
fn test_runs_are_served_through_server_functions() -> anyhow::Result<()> {
    use reef_api::{Author, Binary, BinaryState, FailedTest, OpenRun, RunReport, RunState};
    use reef_app::calls::{test_run, test_runs};
    let fx = fx();
    fx.runtime.block_on(async {
        // a run on A1, and a later one on no node
        fx.project("testing", &["central"]).await?;
        let service = reef_app::server::service();
        let open = |id: &str, node: Option<&str>| OpenRun {
            id: id.to_string(),
            project: "testing".to_string(),
            plan: node.map(|_| "central".to_string()),
            node: node.map(str::to_string),
            host: "box".to_string(),
            cwd: "/src/testing".into(),
            commit: None,
            command: ["cargo", "test"].map(String::from).to_vec(),
            elapsed_ms: 0,
            state: RunState::Building,
            binaries: Vec::new(),
            failures: Vec::new(),
            ended: Vec::new(),
        };
        service
            .open_test_run(open("on-a1", Some("A1")), &Author::default())
            .await?;
        // A1's run has one binary halfway, one of its tests failed
        let report = RunReport {
            elapsed_ms: 1_500,
            state: RunState::Running,
            binaries: vec![Binary {
                package: "testing".to_string(),
                target: "unittests src/lib.rs".to_string(),
                total: 4,
                guessed: false,
                passed: 1,
                failed: 1,
                ignored: 0,
                state: BinaryState::Running,
                started_ms: Some(200),
                ended_ms: None,
            }],
            failures: vec![FailedTest {
                binary: 0,
                test: "tests::it_fails".to_string(),
                output: "thread 'tests::it_fails' panicked at src/lib.rs:4:9".to_string(),
            }],
            ended: Vec::new(),
        };
        service.report_test_run("on-a1", report).await?;
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        service
            .open_test_run(open("on-none", None), &Author::default())
            .await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        // listed newest first, the failure named but its output left out
        let listed = test_runs("testing".into()).await.map_err(failed)?;
        let ids: Vec<&str> = listed.iter().map(|run| run.id.as_str()).collect();
        assert_eq!(ids, ["on-none", "on-a1"]);
        let on_a1 = &listed[1];
        assert_eq!(
            (on_a1.plan.as_deref(), on_a1.node.as_deref()),
            (Some("central"), Some("A1"))
        );
        assert_eq!((on_a1.done(), on_a1.left(), on_a1.failed()), (2, 2, 1));
        assert_eq!(on_a1.failures.len(), 1);
        assert_eq!(on_a1.failures[0].test, "tests::it_fails");
        assert!(on_a1.failures[0].output.is_empty(), "{on_a1:?}");
        assert_eq!(
            (listed[0].plan.as_deref(), listed[0].node.as_deref()),
            (None, None)
        );
        // read whole, its output is there
        let whole = test_run("on-a1".into()).await.map_err(failed)?;
        assert_eq!(whole.state, RunState::Running);
        assert!(
            whole.failures[0]
                .output
                .contains("panicked at src/lib.rs:4:9"),
            "{whole:?}"
        );
        // and a project or a run the service doesn't hold is refused
        assert!(test_runs("nowhere".into()).await.is_err());
        assert!(test_run("never-opened".into()).await.is_err());
        anyhow::Ok(())
    })
}

/// The crate a tied project's repo holds (C191)
const TIED_LIB: &str = "\
pub mod more;

/// Adds one
pub fn f(x: u32) -> u32 {
    x + 1
}

pub fn g() -> u32 {
    7
}

pub enum E {
    A,
    B,
}
";

/// Runs git in a repo as the suite's author, returning what it printed
///
/// # Arguments
///
/// * `repo` - The repo
/// * `args` - The command line after `git`
fn git(repo: &Path, args: &[&str]) -> anyhow::Result<String> {
    // from the directory alone, as the suite's author, with no one's config
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args([
            "-c",
            "user.name=reef",
            "-c",
            "user.email=reef@example.invalid",
        ])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_string())
}

/// Writes files into a repo, commits every change and ingests the commit's code, returning the
/// commit (C191)
///
/// # Arguments
///
/// * `fx` - The suite's server
/// * `repo` - The repo
/// * `files` - Each file's path and text
/// * `message` - The commit's message
async fn land(
    fx: &Fx,
    repo: &Path,
    files: &[(&str, &str)],
    message: &str,
) -> anyhow::Result<String> {
    for (path, text) in files {
        let file = repo.join(path);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(file, text)?;
    }
    git(repo, &["add", "-A"])?;
    git(repo, &["commit", "-q", "-m", message])?;
    fx.reef(repo, &["code", "ingest"]).await?;
    git(repo, &["rev-parse", "HEAD"])
}

/// A project of one plan whose repo holds a small crate, its code ingested, with a page and a
/// note put that tie it, returning the repo and the commit the ties were stamped at (C191)
///
/// # Arguments
///
/// * `fx` - The suite's server
/// * `project` - The project's name
/// * `page` - The text of the plan's page `design/calls.md`
/// * `note` - The text of a note the plan keeps
async fn tied(fx: &Fx, project: &str, page: &str, note: &str) -> anyhow::Result<(PathBuf, String)> {
    let repo = fx.project(project, &["central"]).await?;
    let first = land(
        fx,
        &repo,
        &[
            ("Cargo.toml", "[package]\nname = \"tied\"\n"),
            ("src/lib.rs", TIED_LIB),
            ("src/more.rs", "pub fn k() {}\n"),
        ],
        "a crate",
    )
    .await?;
    // the page and the note, each stamped as the checkout stands
    for (name, text, kind) in [("calls.md", page, "page"), ("note.md", note, "note")] {
        let file = fx.dir.join(format!("{project}-{name}"));
        std::fs::write(&file, text)?;
        let file = file.to_str().expect("the file is a utf-8 path");
        match kind {
            "page" => {
                fx.reef(
                    &repo,
                    &["page", "put", "design/calls.md", file, "--plan", "central"],
                )
                .await?
            }
            _ => {
                fx.reef(&repo, &["note", "put", file, "--plan", "central"])
                    .await?
            }
        };
    }
    Ok((repo, first))
}

/// HTML's text: its tags dropped and the entities a highlighter writes read back
///
/// # Arguments
///
/// * `html` - The HTML
fn text_of(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match (c, in_tag) {
            ('<', _) => in_tag = true,
            ('>', true) => in_tag = false,
            (c, false) => text.push(c),
            _ => {}
        }
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// A page's tied sections are listed with their items in page order, each heading marked, a
/// note's under its name with no mark, and each item opens its source highlighted (C191)
#[test]
fn a_chapter_lists_its_tied_code_and_opens_it_highlighted() -> anyhow::Result<()> {
    use reef_app::calls::{chapter, tied_source};
    use reef_model::{ItemKind, Run};
    let fx = fx();
    fx.runtime.block_on(async {
        let page = "# Calls\n\nNo tie here.\n\n## Variants\n\n[E::A](code:src/lib.rs::E::A) is the first.\n\n## Calling f\n\nCall [f](code:src/lib.rs::f) with a number, as [k](code:src/more.rs::k?body) does.\n";
        let note = "---\nname: calling-f\ntype: finding\ndescription: How f is called\nlinks:\n- code:src/lib.rs::f\n---\nWith a number.\n";
        let (_, first) = tied(fx, "tied-listed", page, note).await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let (project, plan) = (|| "tied-listed".to_string(), || "central".to_string());
        // the page's tied sections, in the order the page writes them, each item fresh
        let text = chapter(project(), plan(), "design/calls.md".into())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("the page wasn't answered"))?;
        let listed: Vec<(&str, &str, Vec<(&str, &str, ItemKind, bool)>)> = text
            .code
            .iter()
            .map(|section| {
                let items = section
                    .items
                    .iter()
                    .map(|item| (item.link.as_str(), item.name.as_str(), item.kind, item.change.is_some()))
                    .collect();
                (section.anchor.as_str(), section.title.as_str(), items)
            })
            .collect();
        assert_eq!(
            listed,
            [
                (
                    "variants",
                    "Variants",
                    vec![("code:src/lib.rs::E::A", "E::A", ItemKind::Variant, false)]
                ),
                (
                    "calling-f",
                    "Calling f",
                    vec![
                        ("code:src/lib.rs::f", "f", ItemKind::Fn, false),
                        ("code:src/more.rs::k?body", "k", ItemKind::Fn, false),
                    ]
                ),
            ]
        );
        // each tied heading carries its mark, and the untied one none
        let html: String = text
            .runs
            .iter()
            .filter_map(|run| match run {
                Run::Html { html } => Some(html.as_str()),
                _ => None,
            })
            .collect();
        assert!(html.contains("<h2 id=\"calling-f\">Calling f<button type=\"button\" class=\"reef-code-mark\" data-code=\"calling-f\""), "{html}");
        assert!(html.contains("<h2 id=\"variants\">Variants<button"), "{html}");
        assert!(html.contains("<h1 id=\"calls\">Calls</h1>"), "{html}");
        // an item opens its source at the newest ingested commit, highlighted
        let source = tied_source(project(), plan(), "design/calls.md".into(), "calling-f".into(), "code:src/lib.rs::f".into())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("f wasn't opened"))?;
        assert_eq!((source.commit.as_str(), source.stamped.as_str()), (first.as_str(), first.as_str()));
        assert_eq!((source.file.as_str(), source.change.clone(), source.diff.clone()), ("src/lib.rs", None, None));
        assert!(source.path.ends_with("::f"), "{source:?}");
        let span = source.span.ok_or_else(|| anyhow::anyhow!("f has no span: {source:?}"))?;
        assert_eq!(span.end, 6, "{source:?}");
        let html = source.html.clone().unwrap_or_default();
        assert!(html.contains("class=\"language-rs reef-hl\"") && html.contains("hl-"), "{html}");
        assert!(text_of(&html).contains("pub fn f(x: u32) -> u32 {\n    x + 1\n}"), "{html}");
        // one in another file too
        let k = tied_source(project(), plan(), "design/calls.md".into(), "calling-f".into(), "code:src/more.rs::k?body".into())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("k wasn't opened"))?;
        assert_eq!(k.file, "src/more.rs");
        assert!(text_of(k.html.as_deref().unwrap_or_default()).contains("pub fn k() {}"), "{k:?}");
        // a note's page lists its ties under its name, and marks no heading
        let page = chapter(project(), plan(), "notes/calling-f.md".into())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("the note's page wasn't answered"))?;
        assert_eq!(page.code.len(), 1, "{:?}", page.code);
        assert_eq!((page.code[0].anchor.as_str(), page.code[0].title.as_str()), ("", "calling-f"));
        assert_eq!(page.code[0].items.len(), 1);
        assert!(!format!("{:?}", page.runs).contains("reef-code-mark"), "{:?}", page.runs);
        let noted = tied_source(project(), plan(), "notes/calling-f.md".into(), String::new(), "code:src/lib.rs::f".into())
            .await
            .map_err(failed)?;
        assert!(noted.is_some_and(|noted| noted.html.is_some()));
        // a link its section doesn't tie, and a section that isn't there, open nothing
        for (anchor, link) in [("calling-f", "code:src/lib.rs::g"), ("nowhere", "code:src/lib.rs::f")] {
            let none = tied_source(project(), plan(), "design/calls.md".into(), anchor.into(), link.into())
                .await
                .map_err(failed)?;
            assert_eq!(none, None, "{anchor} {link}");
        }
        anyhow::Ok(())
    })
}

/// A flagged item shows its diff since its stamp, numbered as its file's lines are, and a
/// confirm stamps it alone at the commit shown, so its sibling stays flagged and a later change
/// diffs from the confirmed commit; a note's tie confirms the same way, and one whose item went
/// is refused (C191)
#[test]
fn a_flagged_item_shows_its_diff_and_confirms() -> anyhow::Result<()> {
    use reef_api::{LineKind, TieConfirmed};
    use reef_app::calls::{chapter, confirm_tie, tied_source};
    use reef_model::{Run, TieChange};
    let fx = fx();
    fx.runtime.block_on(async {
        let page = "# Calls\n\n## Calling\n\nCall [f](code:src/lib.rs::f), then [g](code:src/lib.rs::g).\n";
        let note = "---\nname: calling-f\ntype: finding\ndescription: How f is called\nlinks:\n- code:src/lib.rs::f\n---\nWith a number.\n";
        let (repo, first) = tied(fx, "tied-flagged", page, note).await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let (project, plan) = (|| "tied-flagged".to_string(), || "central".to_string());
        let calls = || "design/calls.md".to_string();
        let (f, g) = (|| "code:src/lib.rs::f".to_string(), || "code:src/lib.rs::g".to_string());
        // f's parameter and g's return type changed
        let lib = TIED_LIB
            .replace("pub fn f(x: u32)", "pub fn f(x: u64)")
            .replace("pub fn g() -> u32", "pub fn g() -> u64");
        let second = land(fx, &repo, &[("src/lib.rs", &lib)], "wider numbers").await?;
        // both flag the section, its mark saying so
        let text = chapter(project(), plan(), calls()).await.map_err(failed)?.unwrap_or_default();
        let changes: Vec<Option<TieChange>> = text.code[0].items.iter().map(|item| item.change.clone()).collect();
        assert_eq!(changes, [Some(TieChange::Changed), Some(TieChange::Changed)]);
        let Some(Run::Html { html }) = text.runs.first() else {
            anyhow::bail!("no HTML run: {:?}", text.runs);
        };
        assert!(html.contains("class=\"reef-code-mark flagged\" data-code=\"calling\""), "{html}");
        // f's diff since its stamp: its old line removed and its new one added, each at line 4
        let source = tied_source(project(), plan(), calls(), "calling".into(), f())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("f wasn't opened"))?;
        assert_eq!(source.change, Some(TieChange::Changed));
        assert_eq!((source.commit.as_str(), source.stamped.as_str()), (second.as_str(), first.as_str()));
        let lines: Vec<(LineKind, Option<u32>, Option<u32>, String)> = source
            .diff
            .clone()
            .unwrap_or_default()
            .into_iter()
            .flat_map(|hunk| hunk.lines)
            .filter(|line| line.kind != LineKind::Context)
            .map(|line| (line.kind, line.old, line.new, line.text))
            .collect();
        assert_eq!(
            lines,
            [
                (LineKind::Removed, Some(4), None, "pub fn f(x: u32) -> u32 {".to_string()),
                (LineKind::Added, None, Some(4), "pub fn f(x: u64) -> u32 {".to_string()),
            ]
        );
        // a confirm of code no longer the newest is stale, and of what was shown stamps f alone
        let stale = confirm_tie(project(), plan(), calls(), "calling".into(), f(), first.clone())
            .await
            .map_err(failed)?;
        assert!(matches!(stale, TieConfirmed::Stale(_)), "{stale:?}");
        let confirmed = confirm_tie(project(), plan(), calls(), "calling".into(), f(), second.clone())
            .await
            .map_err(failed)?;
        assert_eq!(confirmed, TieConfirmed::Confirmed);
        let text = chapter(project(), plan(), calls()).await.map_err(failed)?.unwrap_or_default();
        let changes: Vec<(&str, Option<TieChange>)> = text.code[0]
            .items
            .iter()
            .map(|item| (item.name.as_str(), item.change.clone()))
            .collect();
        assert_eq!(changes, [("f", None), ("g", Some(TieChange::Changed))]);
        let fresh = tied_source(project(), plan(), calls(), "calling".into(), f())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("f wasn't opened"))?;
        assert_eq!((fresh.change, fresh.diff, fresh.stamped), (None, None, second.clone()));
        // `reef link ls` names the commit f was confirmed at, its section's staying the first
        let listed = fx.reef(&repo, &["link", "ls", "design/calls.md", "--plan", "central"]).await?;
        assert!(listed.starts_with(&format!("design/calls.md#calling  (page) at {}\n", &first[..12])), "{listed}");
        let f_line = listed.lines().find(|line| line.starts_with("  code:src/lib.rs::f ")).unwrap_or_default();
        assert!(f_line.ends_with(&format!("  at {}", &second[..12])), "{listed}");
        // a later change to f diffs from the commit it was confirmed at
        let lib = lib.replace("pub fn f(x: u64)", "pub fn f(x: i64)");
        let third = land(fx, &repo, &[("src/lib.rs", &lib)], "a signed number").await?;
        let again = tied_source(project(), plan(), calls(), "calling".into(), f())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("f wasn't opened"))?;
        assert_eq!((again.change, again.stamped.as_str()), (Some(TieChange::Changed), second.as_str()));
        let removed: Vec<String> = again
            .diff
            .unwrap_or_default()
            .into_iter()
            .flat_map(|hunk| hunk.lines)
            .filter(|line| line.kind == LineKind::Removed)
            .map(|line| line.text)
            .collect();
        assert_eq!(removed, ["pub fn f(x: u64) -> u32 {"]);
        // the note's tie confirms the same way, at the commit it was shown
        let note_page = || "notes/calling-f.md".to_string();
        let noted = tied_source(project(), plan(), note_page(), String::new(), f())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("the note's f wasn't opened"))?;
        assert_eq!(noted.change, Some(TieChange::Changed));
        let confirmed = confirm_tie(project(), plan(), note_page(), String::new(), f(), third.clone())
            .await
            .map_err(failed)?;
        assert_eq!(confirmed, TieConfirmed::Confirmed);
        let page = chapter(project(), plan(), note_page()).await.map_err(failed)?.unwrap_or_default();
        assert_eq!(page.code[0].items[0].change, None, "{:?}", page.code);
        // g renamed is no item to confirm: its section wants an edit
        let lib = lib.replace("pub fn g()", "pub fn gg()");
        let fourth = land(fx, &repo, &[("src/lib.rs", &lib)], "g renamed").await?;
        let went = tied_source(project(), plan(), calls(), "calling".into(), g())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("g wasn't opened"))?;
        assert!(matches!(went.change, Some(TieChange::Gone | TieChange::Moved { .. })), "{went:?}");
        let refused = confirm_tie(project(), plan(), calls(), "calling".into(), g(), fourth)
            .await
            .map_err(failed)?;
        assert!(matches!(&refused, TieConfirmed::Refused(why) if why.contains("names no item")), "{refused:?}");
        anyhow::Ok(())
    })
}

/// A tied item and its section's flags are read from the code central reef keeps, so a
/// worktree whose files were emptied or deleted since changes nothing they show (C191)
#[test]
fn tied_code_is_read_from_the_store_alone() -> anyhow::Result<()> {
    use reef_app::calls::{chapter, tied_source};
    let fx = fx();
    fx.runtime.block_on(async {
        let page = "# Calls\n\n## Calling\n\nCall [f](code:src/lib.rs::f), as [k](code:src/more.rs::k) does.\n";
        let note = "---\nname: stored-f\ntype: finding\ndescription: f, kept\nlinks:\n- code:src/lib.rs::f\n---\nKept.\n";
        let (repo, first) = tied(fx, "tied-stored", page, note).await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let (project, plan) = (|| "tied-stored".to_string(), || "central".to_string());
        // the worktree's crate emptied and one of its files deleted, none of it committed
        std::fs::write(repo.join("src/lib.rs"), "// nothing here\n")?;
        std::fs::remove_file(repo.join("src/more.rs"))?;
        // the section still lists both, fresh, and each opens as it was ingested
        let text = chapter(project(), plan(), "design/calls.md".into()).await.map_err(failed)?.unwrap_or_default();
        let fresh: Vec<bool> = text.code[0].items.iter().map(|item| item.change.is_none()).collect();
        assert_eq!(fresh, [true, true]);
        for (link, holds) in [
            ("code:src/lib.rs::f", "pub fn f(x: u32) -> u32 {"),
            ("code:src/more.rs::k", "pub fn k() {}"),
        ] {
            let source = tied_source(project(), plan(), "design/calls.md".into(), "calling".into(), link.into())
                .await
                .map_err(failed)?
                .ok_or_else(|| anyhow::anyhow!("{link} wasn't opened"))?;
            assert_eq!(source.commit, first);
            assert!(text_of(source.html.as_deref().unwrap_or_default()).contains(holds), "{source:?}");
        }
        // as does a note's tie
        let noted = tied_source(project(), plan(), "notes/stored-f.md".into(), String::new(), "code:src/lib.rs::f".into())
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("the note's f wasn't opened"))?;
        assert!(text_of(noted.html.as_deref().unwrap_or_default()).contains("x + 1"), "{noted:?}");
        anyhow::Ok(())
    })
}

/// The crate a graphed project's repo holds (C194): `f`, `h` calling `f` and `more::k`, a type
/// whose method calls `h`, and a test module calling `h`
const GRAPHED_LIB: &str = "\
pub mod more;

/// Adds one
pub fn f(x: u32) -> u32 {
    x + 1
}

/// Adds one to seven
pub fn h() -> u32 {
    f(more::k())
}

pub struct S {
    pub n: u32,
}

impl S {
    pub fn new() -> S {
        S { n: h() }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn h_is_eight() {
        assert_eq!(super::h(), 8);
    }
}
";

/// A project of one plan whose repo holds [`GRAPHED_LIB`], its `more` module and an
/// integration test, its code ingested, with a page tying `f` and `k` and a note tying `h`, then
/// a second commit that widens `f`, so its tie is flagged (C194)
///
/// # Arguments
///
/// * `fx` - The suite's server
/// * `project` - The project's name
async fn graphed(fx: &Fx, project: &str) -> anyhow::Result<String> {
    let repo = fx.project(project, &["central"]).await?;
    land(
        fx,
        &repo,
        &[
            ("Cargo.toml", "[package]\nname = \"graphed\"\n"),
            ("src/lib.rs", GRAPHED_LIB),
            ("src/more.rs", "pub fn k() -> u32 {\n    7\n}\n"),
            (
                "tests/calls.rs",
                "#[test]\nfn new_holds_eight() {\n    assert_eq!(graphed::S::new().n, 8);\n}\n",
            ),
        ],
        "a crate",
    )
    .await?;
    // the page and the note, each stamped as the checkout stands
    let page = "# Calls\n\n## Calling f\n\nCall [f](code:src/lib.rs::f) with a number.\n\n## Seven\n\n[k](code:src/more.rs::k) is seven.\n";
    let note = "---\nname: eight\ntype: finding\ndescription: h is eight\nlinks:\n- code:src/lib.rs::h\n---\nAlways.\n";
    for (name, text, kind) in [("calls.md", page, "page"), ("note.md", note, "note")] {
        let file = fx.dir.join(format!("{project}-{name}"));
        std::fs::write(&file, text)?;
        let file = file.to_str().expect("the file is a utf-8 path");
        match kind {
            "page" => {
                fx.reef(
                    &repo,
                    &["page", "put", "design/calls.md", file, "--plan", "central"],
                )
                .await?
            }
            _ => {
                fx.reef(&repo, &["note", "put", file, "--plan", "central"])
                    .await?
            }
        };
    }
    // and `f` widened, which flags the page's tie to it
    let widened = GRAPHED_LIB.replace("pub fn f(x: u32) -> u32 {", "pub fn f(x: u64) -> u64 {");
    land(fx, &repo, &[("src/lib.rs", widened.as_str())], "f widened").await
}

/// The labels of a code graph's boxes, each with its group's label (C194, C203)
///
/// # Arguments
///
/// * `graph` - The graph
fn boxes_of(graph: &reef_api::CodeGraph) -> Vec<(String, Option<String>)> {
    graph
        .nodes
        .iter()
        .map(|node| {
            (
                node.label.clone(),
                node.parent.map(|p| graph.nodes[p].label.clone()),
            )
        })
        .collect()
}

/// The arrows of a code graph, by their ends' labels, whether they call and how many edges
/// each stands for, sorted (C194, C203)
///
/// # Arguments
///
/// * `graph` - The graph
fn arrows_of(graph: &reef_api::CodeGraph) -> Vec<(String, String, bool, u32)> {
    let mut arrows: Vec<(String, String, bool, u32)> = graph
        .arrows
        .iter()
        .map(|arrow| {
            (
                graph.nodes[arrow.from].label.clone(),
                graph.nodes[arrow.to].label.clone(),
                arrow.calls,
                arrow.count,
            )
        })
        .collect();
    arrows.sort();
    arrows
}

/// The edges a code graph's arrows out of one box stand for, in all
///
/// # Arguments
///
/// * `graph` - The graph
/// * `from` - The box's label
fn counted_from(graph: &reef_api::CodeGraph, from: &str) -> u32 {
    graph
        .arrows
        .iter()
        .filter(|arrow| graph.nodes[arrow.from].label == from)
        .map(|arrow| arrow.count)
        .sum()
}

/// An open set of crates and modules as the app's call carries it, by their ids
///
/// # Arguments
///
/// * `ids` - The crates' and the modules' ids
fn open_query(ids: &[&str]) -> String {
    ids.join("\n")
}

/// The code graph draws every crate closed, opens a crate in place to its modules, and a module
/// to its items, the rest as it was, each arrow joining the nearest shown boxes and counting
/// the edges it stands for, and each box badged by the ties naming it and how many are flagged
/// (C194, C203)
#[test]
fn the_code_graph_opens_crates_and_modules_in_place() -> anyhow::Result<()> {
    use reef_app::calls::code_graph;
    let fx = fx();
    fx.runtime.block_on(async {
        let head = graphed(fx, "graphed-levels").await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let (project, plan) = (|| "graphed-levels".to_string(), || "central".to_string());
        let read = |ids: &[&str]| code_graph(project(), plan(), open_query(ids), false);
        // every crate closed: the package's lib, and its integration test calling it
        let crates = read(&[])
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("no code was answered"))?;
        assert_eq!(crates.commit, head);
        assert!(crates.open.is_empty());
        assert_eq!(
            boxes_of(&crates),
            [("calls".to_string(), None), ("graphed".to_string(), None)]
        );
        let into_lib = crates.arrows.clone();
        assert_eq!(into_lib.len(), 1, "{into_lib:?}");
        assert_eq!(
            (into_lib[0].from, into_lib[0].to, into_lib[0].calls),
            (0, 1, true)
        );
        // the lib counts its items, the three ties naming them, and the one flagged
        let lib = &crates.nodes[1];
        assert_eq!(
            (lib.id.as_str(), lib.tied, lib.flagged),
            ("crate:#graphed", 3, 1)
        );
        assert_eq!(lib.items, 7, "{lib:?}");
        // the lib open: its modules in its box, the test beside it as it was, and the test's
        // edges into the lib counted again between the boxes now shown
        let modules = read(&["crate:#graphed"]).await.map_err(failed)?.unwrap();
        assert_eq!(
            modules.open.crates.iter().collect::<Vec<_>>(),
            ["crate:#graphed"]
        );
        let g = || Some("graphed".to_string());
        assert_eq!(
            boxes_of(&modules),
            [
                ("calls".to_string(), None),
                ("graphed".to_string(), None),
                ("graphed".to_string(), g()),
                ("more".to_string(), g()),
                ("tests".to_string(), g()),
            ]
        );
        let calls: Vec<(String, String, bool)> = arrows_of(&modules)
            .into_iter()
            .map(|(from, to, calls, _)| (from, to, calls))
            .collect();
        assert_eq!(
            calls,
            [
                ("calls".to_string(), "graphed".to_string(), true),
                ("graphed".to_string(), "more".to_string(), true),
                ("tests".to_string(), "graphed".to_string(), true),
            ]
        );
        assert_eq!(counted_from(&modules, "calls"), into_lib[0].count);
        // and the lib's root module: its items, the type holding its field and method, the
        // test crate and the modules around them as boxes, and the module open in its crate
        let root = modules.nodes[2].id.clone();
        assert_eq!(root, "mod:#graphed");
        let items = read(&["crate:#graphed", "mod:#graphed", "mod:#gone"])
            .await
            .map_err(failed)?
            .unwrap();
        assert_eq!(
            items.open.modules.iter().collect::<Vec<_>>(),
            ["mod:#graphed"]
        );
        let m = || Some("graphed".to_string());
        let s = || Some("S".to_string());
        assert_eq!(
            boxes_of(&items),
            [
                ("calls".to_string(), None),
                ("graphed".to_string(), None),
                ("graphed".to_string(), g()),
                ("f".to_string(), m()),
                ("h".to_string(), m()),
                ("S".to_string(), m()),
                ("n".to_string(), s()),
                ("new".to_string(), s()),
                ("more".to_string(), g()),
                ("tests".to_string(), g()),
            ]
        );
        let calls: Vec<(String, String, bool, u32)> = arrows_of(&items)
            .into_iter()
            .filter(|arrow| arrow.2)
            .collect();
        assert_eq!(
            calls,
            [
                ("calls".to_string(), "new".to_string(), true, 1),
                ("h".to_string(), "f".to_string(), true, 1),
                ("h".to_string(), "more".to_string(), true, 1),
                ("new".to_string(), "h".to_string(), true, 1),
                ("tests".to_string(), "h".to_string(), true, 1),
            ]
        );
        assert_eq!(counted_from(&items, "calls"), into_lib[0].count);
        // `f` is tied and flagged, and `h` tied by the note
        let named = |label: &str| items.nodes.iter().find(|node| node.label == label).unwrap();
        assert_eq!((named("f").tied, named("f").flagged), (1, 1));
        assert_eq!((named("h").tied, named("h").flagged), (1, 0));
        assert_eq!(named("h").module.as_deref(), Some("mod:#graphed"));
        // the tests module open too: its test inside it, a test, and nothing else closed
        let tests = read(&["crate:#graphed", "mod:#graphed", "mod:#graphed::tests"])
            .await
            .map_err(failed)?
            .unwrap();
        let test = tests
            .nodes
            .iter()
            .find(|node| node.label == "h_is_eight")
            .unwrap();
        assert!(test.test);
        assert_eq!(
            test.parent.map(|p| tests.nodes[p].id.as_str()),
            Some("mod:#graphed::tests")
        );
        assert!(tests.nodes.iter().any(|node| node.label == "f"));
        // the lib closed again, its modules kept open for when it opens, and every crate as
        // it was
        let closed = read(&["mod:#graphed", "mod:#graphed::tests"])
            .await
            .map_err(failed)?
            .unwrap();
        assert_eq!(boxes_of(&closed), boxes_of(&crates));
        assert_eq!(closed.arrows, crates.arrows);
        assert_eq!(closed.open.modules.len(), 2);
        // and a line naming neither a crate nor a module is refused
        assert!(
            code_graph(project(), plan(), "crates".into(), false)
                .await
                .is_err()
        );
        anyhow::Ok(())
    })
}

/// The fns of a calls graph, by label, each with the label of the group holding it and its calls
/// not drawn (C208)
///
/// # Arguments
///
/// * `graph` - The graph
fn fns_of(graph: &reef_api::CodeGraph) -> Vec<(String, Option<String>, u32)> {
    graph
        .nodes
        .iter()
        .filter(|node| !node.kind.opens())
        .map(|node| {
            (
                node.label.clone(),
                node.parent.map(|p| graph.nodes[p].label.clone()),
                node.more,
            )
        })
        .collect()
}

/// A calls graph draws every fn a fn reaches by its calls to the depth picked, each once, in
/// its crate and module, the start first, counting each fn's calls past the depth, which
/// opening it draws in place; a start that isn't a fn, or a depth past what is offered, is
/// refused (C208)
#[test]
fn code_calls_draw_a_fns_reach_by_crate_and_module() -> anyhow::Result<()> {
    use reef_app::calls::code_calls;
    let fx = fx();
    fx.runtime.block_on(async {
        let head = graphed(fx, "graphed-calls").await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let (project, plan) = (|| "graphed-calls".to_string(), || "central".to_string());
        let from = || "src/lib.rs::S::new".to_string();
        let read = |depth: u32, open: &[&str]| {
            code_calls(
                project(),
                plan(),
                from(),
                None,
                depth,
                false,
                open_query(open),
                false,
            )
        };
        // a call deep: `new` and the `h` it calls, in the lib's crate and root module, `h`
        // counting the two fns it calls past the depth
        let one = read(1, &[])
            .await
            .map_err(failed)?
            .ok_or_else(|| anyhow::anyhow!("no code was answered"))?;
        assert_eq!(one.commit, head);
        let g = || Some("graphed".to_string());
        assert_eq!(
            boxes_of(&one),
            [
                ("graphed".to_string(), None),
                ("graphed".to_string(), g()),
                ("S::new".to_string(), g()),
                ("h".to_string(), g()),
            ]
        );
        assert_eq!(one.nodes[2].id, "src/lib.rs::S::new");
        assert_eq!(
            fns_of(&one),
            [("S::new".to_string(), g(), 0), ("h".to_string(), g(), 2)]
        );
        assert_eq!(
            arrows_of(&one),
            [("S::new".to_string(), "h".to_string(), true, 1)]
        );
        let calls = one.calls.clone().expect("a calls graph says what it drew");
        assert_eq!((calls.reached, calls.folded), (1, 0));
        assert_eq!(
            (calls.asked.from.as_str(), calls.asked.depth),
            ("src/lib.rs::S::new", 1)
        );
        // two calls deep: `f` beside them, and `k` in the `more` module, each once
        let two = read(2, &[]).await.map_err(failed)?.unwrap();
        let more = || Some("more".to_string());
        assert_eq!(
            boxes_of(&two),
            [
                ("graphed".to_string(), None),
                ("graphed".to_string(), g()),
                ("S::new".to_string(), g()),
                ("h".to_string(), g()),
                ("f".to_string(), g()),
                ("more".to_string(), g()),
                ("k".to_string(), more()),
            ]
        );
        assert_eq!(
            arrows_of(&two),
            [
                ("S::new".to_string(), "h".to_string(), true, 1),
                ("h".to_string(), "f".to_string(), true, 1),
                ("h".to_string(), "k".to_string(), true, 1),
            ]
        );
        assert!(fns_of(&two).iter().all(|(_, _, more)| *more == 0));
        // three deep reaches nothing more, and draws the same
        let three = read(3, &[]).await.map_err(failed)?.unwrap();
        assert_eq!(boxes_of(&three), boxes_of(&two));
        assert_eq!(three.calls.unwrap().reached, 3);
        // `h` opened a call deep draws what it calls in place, as two deep does
        let opened = read(1, &["src/lib.rs::h"]).await.map_err(failed)?.unwrap();
        assert_eq!(boxes_of(&opened), boxes_of(&two));
        assert_eq!(arrows_of(&opened), arrows_of(&two));
        assert_eq!(
            opened.calls.unwrap().asked.open.iter().collect::<Vec<_>>(),
            ["src/lib.rs::h"]
        );
        // a start that isn't a fn, or names nothing, and a depth past what is offered, are refused
        for (start, depth) in [
            ("src/lib.rs::S", 1),
            ("src/lib.rs::gone", 1),
            ("src/lib.rs::h", 0),
            ("src/lib.rs::h", reef_api::CALLS_DEPTH_MAX + 1),
        ] {
            let refused = code_calls(
                project(),
                plan(),
                start.to_string(),
                None,
                depth,
                false,
                String::new(),
                false,
            )
            .await;
            assert!(refused.is_err(), "{start} at {depth}: {refused:?}");
        }
        anyhow::Ok(())
    })
}

/// A search of the code graph finds crates, modules and items by name and path, best first,
/// each with the crate and the module that open its way (C203)
#[test]
fn code_find_opens_an_items_way() -> anyhow::Result<()> {
    use reef_api::CodeKind;
    use reef_app::calls::code_find;
    let fx = fx();
    fx.runtime.block_on(async {
        graphed(fx, "graphed-find").await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let find = |text: &str| {
            code_find(
                "graphed-find".to_string(),
                "central".to_string(),
                text.to_string(),
            )
        };
        // a test by the start of its name, with its crate and its inline module
        let hits = find("H_IS").await.map_err(failed)?.unwrap();
        let first = &hits.first().expect("a hit").found;
        assert_eq!(
            (
                first.id.as_str(),
                first.krate.as_str(),
                first.module.as_deref()
            ),
            (
                "src/lib.rs::tests::h_is_eight",
                "crate:#graphed",
                Some("mod:#graphed::tests")
            )
        );
        // a module by its name before the items its path holds
        let more = find("more").await.map_err(failed)?.unwrap();
        let kinds: Vec<(CodeKind, &str)> = more
            .iter()
            .map(|hit| (hit.found.kind, hit.found.id.as_str()))
            .collect();
        assert_eq!(
            kinds.first(),
            Some(&(CodeKind::Module, "mod:#graphed::more"))
        );
        assert!(
            kinds.iter().any(|(_, id)| *id == "src/more.rs::k"),
            "{kinds:?}"
        );
        // and a word nothing holds finds nothing
        assert!(find("zebrafish").await.map_err(failed)?.unwrap().is_empty());
        anyhow::Ok(())
    })
}

/// The Code view's search lists an item by a word of its doc comment after the names, with its
/// crate and module and its snippet marking the word, and an item named so once (C206)
#[test]
fn code_find_lists_what_code_search_finds() -> anyhow::Result<()> {
    use reef_app::calls::code_find;
    let fx = fx();
    fx.runtime.block_on(async {
        graphed(fx, "graphed-search").await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let find = |text: &str| {
            code_find(
                "graphed-search".to_string(),
                "central".to_string(),
                text.to_string(),
            )
        };
        // `h` by its doc comment's "seven", no name holding it
        let hits = find("seven").await.map_err(failed)?.unwrap();
        let first = hits.first().expect("a hit");
        assert_eq!(
            (
                first.found.id.as_str(),
                first.found.krate.as_str(),
                first.found.module.as_deref()
            ),
            ("src/lib.rs::h", "crate:#graphed", Some("mod:#graphed"))
        );
        let snippet = first.snippet.clone().expect("a search's snippet");
        let [from, to] = snippet.marks[0];
        assert_eq!(&snippet.text[from..to], "seven");
        // `f` by its name first, with no snippet, and listed once though search finds it too
        let hits = find("f").await.map_err(failed)?.unwrap();
        assert_eq!(hits[0].found.id, "src/lib.rs::f");
        assert!(hits[0].snippet.is_none());
        let fs = hits
            .iter()
            .filter(|hit| hit.found.id == "src/lib.rs::f")
            .count();
        assert_eq!(fs, 1);
        anyhow::Ok(())
    })
}

/// An item opened in the code graph's panel shows its source highlighted, the sections and notes
/// that tie it, flagged ones first, the tests that reach it through other items, nearest first,
/// and its edges (C194)
#[test]
fn an_item_shows_its_source_sections_and_tests() -> anyhow::Result<()> {
    use reef_api::EdgeKind;
    use reef_app::calls::code_item;
    use reef_model::TieChange;
    let fx = fx();
    fx.runtime.block_on(async {
        let head = graphed(fx, "graphed-items").await?;
        let failed = |error: dioxus::prelude::ServerFnError| anyhow::anyhow!("{error}");
        let (project, plan) = (|| "graphed-items".to_string(), || "central".to_string());
        let open = |name: &str| {
            code_item(
                project(),
                plan(),
                head.clone(),
                "src/lib.rs".into(),
                name.into(),
            )
        };
        // `f`: its source as widened, its section flagged, and the tests reaching it through `h`
        let f = open("f").await.map_err(failed)?;
        assert_eq!(
            (f.path.as_str(), f.krate.as_str(), f.module.as_str()),
            ("graphed::f", "crate:#graphed", "mod:#graphed")
        );
        let html = f.html.clone().unwrap_or_default();
        assert!(html.contains("reef-hl"), "{html}");
        assert!(
            text_of(&html).contains("pub fn f(x: u64) -> u64 {"),
            "{html}"
        );
        let sections: Vec<(&str, &str, &str, bool, Option<TieChange>)> = f
            .sections
            .iter()
            .map(|s| {
                (
                    s.page.as_str(),
                    s.anchor.as_str(),
                    s.title.as_str(),
                    s.note,
                    s.change.clone(),
                )
            })
            .collect();
        assert_eq!(
            sections,
            [(
                "design/calls.md",
                "calling-f",
                "Calling f",
                false,
                Some(TieChange::Changed)
            )]
        );
        let tests: Vec<(&str, u32)> = f.tests.iter().map(|t| (t.path.as_str(), t.steps)).collect();
        assert_eq!(
            tests,
            [
                ("graphed::tests::h_is_eight", 2),
                ("calls::new_holds_eight", 3)
            ]
        );
        assert_eq!(f.tests_found, 2);
        let callers: Vec<(EdgeKind, &str)> = f
            .into
            .iter()
            .map(|end| (end.kind, end.crate_path.as_str()))
            .collect();
        assert_eq!(
            callers,
            [
                (EdgeKind::Contains, "graphed"),
                (EdgeKind::Calls, "graphed::h")
            ]
        );
        // `h`: tied by the note alone, fresh, and called straight by its test
        let h = open("h").await.map_err(failed)?;
        let noted: Vec<(&str, &str, bool, bool)> = h
            .sections
            .iter()
            .map(|s| {
                (
                    s.page.as_str(),
                    s.title.as_str(),
                    s.note,
                    s.change.is_some(),
                )
            })
            .collect();
        assert_eq!(noted, [("notes/eight.md", "eight", true, false)]);
        assert_eq!(
            h.tests.first().map(|t| (t.path.as_str(), t.steps)),
            Some(("graphed::tests::h_is_eight", 1))
        );
        assert_eq!(
            (h.tests[0].krate.as_str(), h.tests[0].module.as_str()),
            ("crate:#graphed", "mod:#graphed::tests")
        );
        // an item tied by nothing lists no section, and one the file lacks is refused
        let n = open("S::n").await.map_err(failed)?;
        assert!(n.sections.is_empty() && n.tests.is_empty(), "{n:?}");
        assert!(open("gone").await.is_err());
        anyhow::Ok(())
    })
}
