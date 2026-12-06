//! The CLI against a served service: each command run in-process, as the terminal runs it
//!
//! Each case serves the in-memory twin on a loopback port of its own, names that port in a
//! config of the case's own, and runs `reef`'s commands from the working directory it picks. The
//! JSON API's suite already runs every route against both backends, so these run on the twin.

// with `embedded`, the shared fixtures' pool open nests futures past the compiler's default depth
#![recursion_limit = "256"]

mod common;

use reef_model::spec::parse_node_file;
use reef_model::{NoteLink, Payload, PlanName};
use reef_render::ROOT;
use reef_render::book::{Plan, book_attachments, book_notes, read_nodes};
use reef_render::markdown::ATTACHED;
use reef_render::notes::note_path;
use reef_render::paths;
use reef_service::MemoryBackend;
use reef_service::semantic::Embedder;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use common::git;
use common::http::{Ax, TESTER, fake_client, stamped};

/// A served twin, a config naming its address, and a credentials file of the case's own
struct Cx {
    /// The served service, and the case's own directory
    ax: Ax<MemoryBackend>,
    /// The config file naming the server's address
    conf: PathBuf,
    /// The credentials file every command is named, so no token of the developer's is sent
    credentials: PathBuf,
}

impl Cx {
    /// Serves a fresh twin and writes a config naming its address
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name, which names its directory
    async fn new(case: &str) -> anyhow::Result<Cx> {
        // a twin with `reef` registered and `reef/central` listed, served on a port of its own
        let ax = common::Fx::memory(&format!("cli-{case}"))
            .await?
            .api()
            .await?;
        Cx::over(ax)
    }

    /// Serves a fresh twin that asks every caller to sign in, and writes a config naming its
    /// address
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name, which names its directory
    async fn signing_in(case: &str) -> anyhow::Result<Cx> {
        // as `new`, with sign-in required
        let ax = common::Fx::memory(&format!("cli-{case}"))
            .await?
            .api_signing_in()
            .await?;
        Cx::over(ax)
    }

    /// Serves a fresh twin that asks every caller to sign in over TLS beside its loopback port,
    /// and writes a config naming its TLS root and the CA it is trusted by, as another host's
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name, which names its directory
    async fn over_tls(case: &str) -> anyhow::Result<Cx> {
        // as `signing_in`, over TLS too
        let ax = common::Fx::memory(&format!("cli-{case}"))
            .await?
            .api_over_tls()
            .await?;
        let tls = ax.tls.as_ref().expect("the fixture serves over TLS");
        // the root another host calls, by the name its certificate names, and the CA's root
        let conf = ax.dir.join("reef.toml");
        std::fs::write(
            &conf,
            format!(
                "[api]\nurl = \"https://localhost:{}/\"\nca = \"{}\"\n",
                tls.address.port(),
                tls.minted.ca.display()
            ),
        )?;
        let credentials = ax.dir.join("home/reef/credentials.toml");
        Ok(Cx {
            ax,
            conf,
            credentials,
        })
    }

    /// Serves a fresh twin handing its users a fake client, stamped, and writes a config naming
    /// its address
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name, which names its directory
    /// * `build` - The build the fake client says it is
    async fn serving(case: &str, build: &reef_api::Build) -> anyhow::Result<Cx> {
        // the client a release would hold, read as the service reads one
        let fx = common::Fx::memory(&format!("cli-{case}")).await?;
        let client = fake_client(&fx.dir.join("release/bin/reef"), build)?;
        let served = reef_service::Served::read(&client).await?;
        Cx::over(fx.api_serving(served).await?)
    }

    /// Writes a config naming a served twin's address, beside a credentials file of the case's
    /// own
    ///
    /// # Arguments
    ///
    /// * `ax` - The served twin
    fn over(ax: Ax<MemoryBackend>) -> anyhow::Result<Cx> {
        // the config the CLI reads its address and reef's own CA from
        let conf = ax.dir.join("reef.toml");
        std::fs::write(&conf, ax.cli_config())?;
        let credentials = ax.dir.join("home/reef/credentials.toml");
        Ok(Cx {
            ax,
            conf,
            credentials,
        })
    }

    /// A client of the case's service, as the CLI makes one from the case's config and
    /// credentials
    fn client(&self) -> anyhow::Result<reef::Client> {
        // the config the CLI reads, and the login the case's credentials file keeps
        let mut conf = reef::Conf::load(Some(&self.conf))?;
        conf.credentials = Some(self.credentials.clone());
        reef::Client::new(&conf)
    }

    /// Runs one `reef` command from a directory, returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The working directory to run it from
    /// * `args` - The command line after `reef --conf <config> --credentials <file>`
    async fn reef(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<String> {
        // the command line as typed, with the case's config and credentials named
        let conf = self.conf.to_str().expect("the config is a utf-8 path");
        let credentials = self
            .credentials
            .to_str()
            .expect("the credentials are a utf-8 path");
        let line = ["reef", "--conf", conf, "--credentials", credentials]
            .into_iter()
            .chain(args.iter().copied());
        let mut cli = reef::Cli::from_args(line)?;
        // with nobody at a terminal to confirm anything, run it, keeping what it printed
        cli.interactive = Some(false);
        let mut out = Vec::new();
        reef::run(cli, cwd, &mut out).await?;
        Ok(String::from_utf8(out)?)
    }

    /// Runs one `reef` command that is to fail, returning what it printed before it did and its
    /// error
    ///
    /// # Arguments
    ///
    /// * `cwd` - The working directory to run it from
    /// * `args` - The command line after `reef --conf <config> --credentials <file>`
    async fn failing(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<(String, String)> {
        // the command line as typed, with the case's config and credentials named
        let conf = self.conf.to_str().expect("the config is a utf-8 path");
        let credentials = self
            .credentials
            .to_str()
            .expect("the credentials are a utf-8 path");
        let line = ["reef", "--conf", conf, "--credentials", credentials]
            .into_iter()
            .chain(args.iter().copied());
        let mut cli = reef::Cli::from_args(line)?;
        // with nobody at a terminal to confirm anything, run it, keeping what it printed and how
        // it failed
        cli.interactive = Some(false);
        let mut out = Vec::new();
        let error = reef::run(cli, cwd, &mut out)
            .await
            .expect_err(&format!("`reef {}` succeeded", args.join(" ")));
        Ok((String::from_utf8(out)?, error.to_string()))
    }

    /// Makes a fresh repo in the case's directory
    ///
    /// # Arguments
    ///
    /// * `name` - The repo's directory name
    fn repo(&self, name: &str) -> anyhow::Result<PathBuf> {
        git::repo(&self.ax.dir.join(name))
    }

    /// Writes YAML to a file in the case's directory, returning its path for a command line
    ///
    /// # Arguments
    ///
    /// * `name` - The file's name
    /// * `text` - The YAML
    fn yaml(&self, name: &str, text: &str) -> anyhow::Result<String> {
        let path = self.ax.dir.join(name);
        std::fs::write(&path, text)?;
        Ok(path.to_str().expect("the case's dir is utf-8").to_string())
    }

    /// Puts YAML from a file, from the `reef` project's repo, returning what it printed
    ///
    /// # Arguments
    ///
    /// * `name` - The file to write the YAML to
    /// * `text` - The YAML
    async fn put(&self, name: &str, text: &str) -> anyhow::Result<String> {
        let file = self.yaml(name, text)?;
        self.reef(&self.ax.repo, &["node", "put", &file]).await
    }
}

/// A piece of work's YAML that says why and what, with the needs given
///
/// # Arguments
///
/// * `id` - The node's id
/// * `needs` - The ids it needs
fn work(id: &str, needs: &[&str]) -> String {
    format!(
        "id: {id}\ntitle: {id} Some work\nneeds: [{}]\ndescription:\n  why: Without {id}, \
         something is missing.\n  what: With {id}, it is there.\n",
        needs.join(", ")
    )
}

/// A group's YAML, with two members inline that say why and what
const GROUP: &str = "\
id: G
title: G A group
nodes:
  - id: m1
    title: m1 Some work
    description:
      why: Without m1, something is missing.
      what: With m1, it is there.
  - id: m2
    title: m2 Some work
    description:
      why: Without m2, something is missing.
      what: With m2, it is there.
";

/// The first word of each line a command printed: the names it listed
///
/// # Arguments
///
/// * `out` - What the command printed
fn names(out: &str) -> Vec<&str> {
    out.lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

/// `reef node log` prints a node's newest 200 edits and ends naming the cursor onto the rest,
/// which `--older` prints, and `--all` prints every edit
#[tokio::test]
async fn logs_page_back() -> anyhow::Result<()> {
    let cx = Cx::new("logs-page-back").await?;
    let repo = cx.ax.repo.clone();
    // C1 added, then its body edited 204 times, through the JSON API
    let nodes = reef_api::paths::nodes(&cx.ax.plan);
    let total = reef_api::HISTORY_MAX as u64 + 5;
    let mut c1 = common::work("C1", 0);
    for read in 0..total {
        c1.body = format!("# C1\n\nEdit {read}.\n");
        let read = (read > 0).then_some(read);
        let puts = reef_api::Puts::new(vec![reef_api::NodePut::new(c1.clone(), read)]);
        let (status, _): (_, reef_api::Checked) = cx.ax.client.post(&nodes, &puts).await?;
        anyhow::ensure!(status.is_success(), "put {read:?}: {status}");
    }
    // the newest 200, newest first, then the cursor onto the other five
    let log = cx.reef(&repo, &["node", "log", "C1"]).await?;
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 201, "{log}");
    assert!(lines[0].starts_with(&format!("v{total} ")), "{log}");
    assert!(lines[199].starts_with("v6 "), "{log}");
    let cursor = lines[200]
        .strip_prefix("older edits are kept: pass --older ")
        .expect("the page names its cursor");
    // `--older` prints those five, C1's addition last, and names no cursor
    let older = cx
        .reef(&repo, &["node", "log", "C1", "--older", cursor])
        .await?;
    let lines: Vec<&str> = older.lines().collect();
    assert_eq!(lines.len(), 5, "{older}");
    assert!(lines[0].starts_with("v5 "), "{older}");
    assert!(
        lines[4].starts_with("v1 ") && lines[4].ends_with(": added"),
        "{older}"
    );
    // `--all` prints every edit, newest first, and no cursor
    let all = cx.reef(&repo, &["node", "log", "C1", "--all"]).await?;
    let lines: Vec<&str> = all.lines().collect();
    assert_eq!(lines.len(), total as usize, "{all}");
    assert!(lines[0].starts_with(&format!("v{total} ")) && lines[204].starts_with("v1 "));
    assert!(!all.contains("--older"), "{all}");
    // and a cursor no page named is refused, saying where one comes from
    let (_, error) = cx
        .failing(&repo, &["node", "log", "C1", "--older", "nope"])
        .await?;
    assert!(error.contains("no history's cursor"), "{error}");
    Ok(())
}

/// `reef plan log` prints a plan's newest 200 writes, each a line with one for each node it
/// wrote, and ends naming the cursor onto the rest, which `--older` prints, and `--all` prints
/// every write
#[tokio::test]
async fn a_plans_log_pages_back() -> anyhow::Result<()> {
    let cx = Cx::new("plans-log-pages-back").await?;
    let repo = cx.ax.repo.clone();
    // a plan never written says so
    let log = cx.reef(&repo, &["plan", "log"]).await?;
    assert_eq!(log, "no write to `reef/central` is kept\n");
    // C1 and C2 added in one write, then C1's body edited 204 times, through the JSON API
    let nodes = reef_api::paths::nodes(&cx.ax.plan);
    let both = reef_api::Puts::new(vec![
        reef_api::NodePut::new(common::work("C1", 0), None),
        reef_api::NodePut::new(common::work("C2", 1), None),
    ]);
    let (status, _): (_, reef_api::Checked) = cx.ax.client.post(&nodes, &both).await?;
    anyhow::ensure!(status.is_success(), "the batch: {status}");
    let total = reef_api::HISTORY_MAX as u64 + 5;
    let mut c1 = common::work("C1", 0);
    for read in 1..total {
        c1.body = format!("# C1\n\nEdit {read}.\n");
        let puts = reef_api::Puts::new(vec![reef_api::NodePut::new(c1.clone(), Some(read))]);
        let (status, _): (_, reef_api::Checked) = cx.ax.client.post(&nodes, &puts).await?;
        anyhow::ensure!(status.is_success(), "put {read}: {status}");
    }
    // the newest 200, newest first, each a line of when and a line for C1, then the cursor
    let log = cx.reef(&repo, &["plan", "log"]).await?;
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 401, "{log}");
    assert!(!lines[0].starts_with(' '), "{log}");
    assert_eq!(lines[1], format!("  C1 v{total}: edited the body"), "{log}");
    assert_eq!(lines[399], "  C1 v6: edited the body", "{log}");
    let cursor = lines[400]
        .strip_prefix("older writes are kept: pass --older ")
        .expect("the page names its cursor");
    // `--older` prints the other five, the write that added both last, and names no cursor
    let older = cx.reef(&repo, &["plan", "log", "--older", cursor]).await?;
    let lines: Vec<&str> = older.lines().collect();
    assert_eq!(lines.len(), 11, "{older}");
    assert_eq!(lines[1], "  C1 v5: edited the body", "{older}");
    assert_eq!(&lines[9..], ["  C1 v1: added", "  C2 v1: added"], "{older}");
    // `--all` prints every write, newest first, and no cursor, as naming the plan does
    let all = cx.reef(&repo, &["plan", "log", "--all"]).await?;
    assert_eq!(all.lines().count(), 204 * 2 + 3, "{all}");
    assert!(!all.contains("--older"), "{all}");
    let named = cx.reef(&repo, &["plan", "log", "central", "--all"]).await?;
    assert_eq!(named, all);
    // and a cursor no page named is refused, saying where one comes from
    let (_, error) = cx
        .failing(&repo, &["plan", "log", "--older", "nope"])
        .await?;
    assert!(error.contains("no history's cursor"), "{error}");
    Ok(())
}

/// `reef node log`, `page log` and `queue log` print who made each edit and what it changed, and
/// `reef comment ls` and `queue ls` name the user signed in
#[tokio::test]
async fn histories_name_their_authors() -> anyhow::Result<()> {
    let cx = Cx::signing_in("histories").await?;
    let repo = cx.ax.repo.clone();
    let password = cx.ax.dir.join("password");
    std::fs::write(&password, "correct horse battery\n")?;
    let password = password.to_str().expect("the case's dir is utf-8");
    // ada, the first user, logged in
    cx.reef(&repo, &["user", "add", "ada", "--password-file", password])
        .await?;
    cx.reef(
        &repo,
        &["login", "--user", "ada", "--password-file", password],
    )
    .await?;
    // a node never edited says so
    let log = cx.reef(&repo, &["node", "log", "C1"]).await?;
    assert_eq!(log, "no edit of `reef/central/C1` is kept\n");
    // ada puts C1 and sets it in progress
    cx.put("c1.yaml", &work("C1", &[])).await?;
    cx.reef(&repo, &["status", "C1", "in-progress"]).await?;
    let log = cx.reef(&repo, &["node", "log", "C1"]).await?;
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(lines[0].starts_with("v2 "), "{log}");
    assert!(
        lines[0].ends_with("  ada: status unset → in-progress"),
        "{log}"
    );
    assert!(
        lines[1].starts_with("v1 ") && lines[1].ends_with("  ada: added"),
        "{log}"
    );
    // a page, and the queue, keep theirs
    let page = cx.yaml("a.md", "# A\n")?;
    cx.reef(&repo, &["page", "put", "design/a.md", &page])
        .await?;
    let log = cx.reef(&repo, &["page", "log", "design/a.md"]).await?;
    assert!(log.trim_end().ends_with("  ada: added"), "{log}");
    cx.reef(&repo, &["queue", "add", "C1"]).await?;
    let log = cx.reef(&repo, &["queue", "log"]).await?;
    assert!(
        log.trim_end()
            .ends_with("  ada: queued reef/central/C1 at the bottom"),
        "{log}"
    );
    let listed = cx.reef(&repo, &["queue", "ls"]).await?;
    assert!(listed.contains("queued by ada"), "{listed}");
    // a thread ada starts, listed with her name, and her reply too
    let node = cx.ax.plan.node("C1")?;
    let ada = reef_api::Author {
        user: Some("ada".to_string()),
        since: None,
        by: reef_api::Writer::User,
    };
    let new = reef_api::NewThread {
        target: reef_api::Target::Node,
        body: "Why?".to_string(),
        by: reef_api::Writer::User,
        review: false,
    };
    let reef_api::Commented::Added { thread, .. } =
        cx.ax.service.start_thread(&node, new, &ada).await?
    else {
        anyhow::bail!("the thread wasn't kept");
    };
    let number = thread.number.to_string();
    cx.reef(&repo, &["comment", "reply", &number, "Because."])
        .await?;
    let listed = cx.reef(&repo, &["comment", "ls"]).await?;
    assert!(
        listed.contains(&format!("    #{number} by ada:")),
        "{listed}"
    );
    assert!(listed.contains("by ada:\n        Because."), "{listed}");
    // and a history with nothing kept says so
    let log = cx.reef(&repo, &["page", "log", "design/none.md"]).await?;
    assert_eq!(log, "no edit of page `design/none.md` is kept\n");
    Ok(())
}

/// A token from `reef login` lets the CLI write, until `reef logout` revokes it
#[tokio::test]
async fn login_lets_the_cli_write_until_logout() -> anyhow::Result<()> {
    let cx = Cx::signing_in("login").await?;
    let repo = cx.ax.repo.clone();
    let password = cx.ax.dir.join("password");
    std::fs::write(&password, "correct horse battery\n")?;
    let password = password.to_str().expect("the case's dir is utf-8");
    // the first user, from this host, is an admin
    let added = cx
        .reef(&repo, &["user", "add", "ada", "--password-file", password])
        .await?;
    assert!(added.contains("added `ada`, an admin"), "{added}");
    // nobody logged in can't write, and is told how to
    let node = cx.yaml("c1.yaml", &work("C1", &[]))?;
    let (_, refused) = cx.failing(&repo, &["node", "put", &node]).await?;
    assert!(refused.contains("asks you to sign in"), "{refused}");
    assert!(refused.contains(&cx.ax.address.to_string()), "{refused}");
    assert!(refused.contains("run `reef login`"), "{refused}");
    // a wrong password logs nobody in, and keeps nothing
    let wrong = cx.ax.dir.join("wrong");
    std::fs::write(&wrong, "not the password\n")?;
    let wrong = wrong.to_str().expect("the case's dir is utf-8");
    let (_, failed) = cx
        .failing(&repo, &["login", "--user", "ada", "--password-file", wrong])
        .await?;
    assert!(failed.contains("don't match"), "{failed}");
    assert!(!cx.credentials.exists(), "a failed login kept a file");
    // logged in, the token is kept privately and the password nowhere
    let login = cx
        .reef(
            &repo,
            &["login", "--user", "ada", "--password-file", password],
        )
        .await?;
    assert!(login.contains("logged in to"), "{login}");
    assert!(login.contains("as `ada`, an admin"), "{login}");
    let kept = std::fs::read_to_string(&cx.credentials)?;
    assert!(kept.contains("token = \"reef_"), "{kept}");
    assert!(!kept.contains("correct horse"), "{kept}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&cx.credentials)?.permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    // so the CLI writes, and says whom it is taken for
    let put = cx.reef(&repo, &["node", "put", &node]).await?;
    assert!(put.contains("C1"), "{put}");
    let me = cx.reef(&repo, &["whoami"]).await?;
    assert!(me.starts_with("`ada`, an admin"), "{me}");
    // an admin adds another user, and lists both
    let bob = cx
        .reef(&repo, &["user", "add", "bob", "--password-file", password])
        .await?;
    assert!(bob.contains("added `bob` to"), "{bob}");
    let users = cx.reef(&repo, &["user", "ls"]).await?;
    assert_eq!(names(&users), ["ada", "bob"]);
    // logged out, the token is revoked and forgotten, so writing is refused again
    let out = cx.reef(&repo, &["logout"]).await?;
    assert!(out.contains("logged out of"), "{out}");
    assert!(!std::fs::read_to_string(&cx.credentials)?.contains("reef_"));
    let other = cx.yaml("c2.yaml", &work("C2", &[]))?;
    let (_, refused) = cx.failing(&repo, &["node", "put", &other]).await?;
    assert!(refused.contains("run `reef login`"), "{refused}");
    let again = cx.reef(&repo, &["logout"]).await?;
    assert!(again.contains("not logged in"), "{again}");
    Ok(())
}

/// The CLI changes a password, lists and revokes tokens, and removes a user, and says what it
/// refuses
#[tokio::test]
async fn the_cli_manages_passwords_users_and_tokens() -> anyhow::Result<()> {
    let cx = Cx::signing_in("manage").await?;
    let repo = cx.ax.repo.clone();
    // a password file for each password the case uses
    let file = |name: &str, password: &str| -> anyhow::Result<String> {
        let path = cx.ax.dir.join(name);
        std::fs::write(&path, format!("{password}\n"))?;
        Ok(path.to_str().expect("the case's dir is utf-8").to_string())
    };
    let old = file("old", "correct horse battery")?;
    let new = file("new", "a newer horse battery")?;
    let wrong = file("wrong", "not the password")?;
    // ada, the first admin, logged in, and bob and carol beside her
    cx.reef(&repo, &["user", "add", "ada", "--password-file", &old])
        .await?;
    cx.reef(
        &repo,
        &[
            "login",
            "--user",
            "ada",
            "--password-file",
            &old,
            "--label",
            "first",
        ],
    )
    .await?;
    for name in ["bob", "carol"] {
        cx.reef(&repo, &["user", "add", name, "--password-file", &old])
            .await?;
    }
    // her one token, marked as this reef's
    let listed = cx.reef(&repo, &["token", "ls"]).await?;
    assert_eq!(listed.lines().count(), 1, "{listed}");
    assert!(
        listed.contains("cli") && listed.contains("first  (this reef)"),
        "{listed}"
    );
    // her own password needs her current one, right, and keeps her token signing in
    let (_, refused) = cx
        .failing(
            &repo,
            &[
                "user",
                "passwd",
                "--current-file",
                &wrong,
                "--password-file",
                &new,
            ],
        )
        .await?;
    assert!(refused.contains("doesn't match"), "{refused}");
    let changed = cx
        .reef(
            &repo,
            &[
                "user",
                "passwd",
                "--current-file",
                &old,
                "--password-file",
                &new,
            ],
        )
        .await?;
    assert!(changed.contains("changed your password"), "{changed}");
    assert!(cx.reef(&repo, &["whoami"]).await?.starts_with("`ada`"));
    // a second login, by the new one, leaves two tokens, and `--others` revokes the first
    let (_, refused) = cx
        .failing(&repo, &["login", "--user", "ada", "--password-file", &old])
        .await?;
    assert!(refused.contains("don't match"), "{refused}");
    cx.reef(
        &repo,
        &[
            "login",
            "--user",
            "ada",
            "--password-file",
            &new,
            "--label",
            "second",
        ],
    )
    .await?;
    let listed = cx.reef(&repo, &["token", "ls"]).await?;
    assert_eq!(listed.lines().count(), 2, "{listed}");
    let first = names(&listed)[0].to_string();
    let revoked = cx.reef(&repo, &["token", "revoke", "--others"]).await?;
    assert_eq!(revoked.trim(), format!("revoked {first}"));
    let listed = cx.reef(&repo, &["token", "ls"]).await?;
    assert_eq!(listed.lines().count(), 1, "{listed}");
    assert!(listed.contains("second  (this reef)"), "{listed}");
    // a token of nobody's is said so
    let (_, refused) = cx
        .failing(&repo, &["token", "revoke", "0123456789abcdef"])
        .await?;
    assert!(refused.contains("no token of yours"), "{refused}");
    // bob's, set by an admin, revokes the token he had
    cx.reef(&repo, &["logout"]).await?;
    cx.reef(&repo, &["login", "--user", "bob", "--password-file", &old])
        .await?;
    cx.reef(&repo, &["logout"]).await?;
    cx.reef(
        &repo,
        &["login", "--user", "carol", "--password-file", &old],
    )
    .await?;
    // carol, no admin, sets nobody's password, lists nobody's tokens and removes nobody
    let (_, refused) = cx
        .failing(&repo, &["user", "passwd", "bob", "--password-file", &new])
        .await?;
    assert!(refused.contains("only an admin"), "{refused}");
    let (_, refused) = cx.failing(&repo, &["token", "ls", "--user", "bob"]).await?;
    assert!(refused.contains("only an admin"), "{refused}");
    let (_, refused) = cx.failing(&repo, &["user", "rm", "bob"]).await?;
    assert!(refused.contains("only an admin"), "{refused}");
    // back as ada, she sets bob's, which revokes his token, and lists his tokens
    cx.reef(&repo, &["login", "--user", "ada", "--password-file", &new])
        .await?;
    let bobs = cx.reef(&repo, &["token", "ls", "--user", "bob"]).await?;
    assert!(bobs.contains("no tokens sign bob in"), "{bobs}");
    let set = cx
        .reef(&repo, &["user", "passwd", "bob", "--password-file", &new])
        .await?;
    assert!(set.contains("set the password of `bob`"), "{set}");
    // she removes carol, revoking her token, and carol is gone
    let removed = cx.reef(&repo, &["user", "rm", "carol"]).await?;
    assert!(
        removed.contains("removed `carol`") && removed.contains("revoking 1 token"),
        "{removed}"
    );
    let users = cx.reef(&repo, &["user", "ls"]).await?;
    assert_eq!(names(&users), ["ada", "bob"]);
    let (_, refused) = cx.failing(&repo, &["user", "rm", "carol"]).await?;
    assert!(refused.contains("no user is named `carol`"), "{refused}");
    // and the last admin stays
    let (_, refused) = cx.failing(&repo, &["user", "rm", "ada"]).await?;
    assert!(refused.contains("last admin"), "{refused}");
    Ok(())
}

/// reef serves over TLS beside its loopback port, and the CLI given `[api] url` and `ca` signs in
/// and writes over it, refusing a certificate it has no root for
#[tokio::test]
async fn the_cli_signs_in_and_writes_over_tls() -> anyhow::Result<()> {
    let cx = Cx::over_tls("tls").await?;
    let repo = cx.ax.repo.clone();
    let port = cx.ax.tls.as_ref().expect("served over TLS").address.port();
    let root = format!("https://localhost:{port}");
    let password = cx.ax.dir.join("password");
    std::fs::write(&password, "correct horse battery\n")?;
    let password = password.to_str().expect("the case's dir is utf-8");
    // the first user, over TLS from this host, is an admin
    let added = cx
        .reef(&repo, &["user", "add", "ada", "--password-file", password])
        .await?;
    assert!(added.contains("added `ada`, an admin"), "{added}");
    // nobody logged in is told where, by the root the config names
    let node = cx.yaml("c1.yaml", &work("C1", &[]))?;
    let (_, refused) = cx.failing(&repo, &["node", "put", &node]).await?;
    assert!(refused.contains(&root), "{refused}");
    assert!(refused.contains("run `reef login`"), "{refused}");
    // a login keeps its token by that root, with no `/` at its end
    let login = cx
        .reef(
            &repo,
            &["login", "--user", "ada", "--password-file", password],
        )
        .await?;
    assert!(login.contains(&root), "{login}");
    let kept = std::fs::read_to_string(&cx.credentials)?;
    assert!(kept.contains(&format!("\"{root}\"")), "{kept}");
    // so the CLI finds the project, writes over TLS, and reads it back
    let put = cx.reef(&repo, &["node", "put", &node]).await?;
    assert!(put.contains("C1"), "{put}");
    let got = cx.reef(&repo, &["node", "get", "C1"]).await?;
    assert!(got.contains("C1 Some work"), "{got}");
    // and the loopback port still answers this host, over plain HTTP
    let me = cx
        .ax
        .client
        .get::<reef_api::Me>(reef_api::paths::ME)
        .await?;
    assert_eq!(me.0, reqwest::StatusCode::OK);
    // a CLI with no root for the certificate refuses it, saying so rather than that nothing runs
    let untrusting = cx.ax.dir.join("untrusting.toml");
    std::fs::write(&untrusting, format!("[api]\nurl = \"{root}\"\n"))?;
    let credentials = cx
        .credentials
        .to_str()
        .expect("the credentials are a utf-8 path");
    let untrusting = untrusting.to_str().expect("the case's dir is utf-8");
    let line = [
        "reef",
        "--conf",
        untrusting,
        "--credentials",
        credentials,
        "whoami",
    ];
    let mut out = Vec::new();
    let error = reef::run(reef::Cli::from_args(line)?, &repo, &mut out)
        .await
        .expect_err("a certificate no root signs was trusted");
    let message = format!("{error:#}");
    assert!(message.contains("certificate"), "{message}");
    assert!(!message.contains("isn't running"), "{message}");
    Ok(())
}

/// With no login kept, the CLI is refused on loopback too, told to run `reef login`, and says
/// the service asks every caller to sign in
#[tokio::test]
async fn the_cli_with_no_login_is_told_to_run_reef_login() -> anyhow::Result<()> {
    let cx = Cx::signing_in("no-login").await?;
    let repo = cx.ax.repo.clone();
    // a put with no token kept is refused, saying how to sign in
    let node = cx.yaml("c1.yaml", &work("C1", &[]))?;
    let (_, refused) = cx.failing(&repo, &["node", "put", &node]).await?;
    assert!(refused.contains("reef login"), "{refused}");
    // and the service says it asks every caller
    let me = cx.reef(&repo, &["whoami"]).await?;
    assert!(me.contains("asks every caller to sign in"), "{me}");
    Ok(())
}

/// Every write through the CLI names the user it signs in, on loopback too: a put and a status, a
/// start, a capture, a queued entry, and a reply to a thread and its resolve
#[tokio::test]
async fn every_write_through_the_cli_names_its_user() -> anyhow::Result<()> {
    let cx = Cx::new("every-write").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    let node = PlanName::new("cli", "docs")?.node("A")?;
    let client = cx.client()?;
    // A put, then set in progress, each edit in its history under the user's name
    cx.reef(&repo, &["status", "A", "in-progress"]).await?;
    let log = cx.reef(&repo, &["node", "log", "A"]).await?;
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(
        lines[0].ends_with("  tester: status unset → in-progress"),
        "{log}"
    );
    assert!(lines[1].ends_with("  tester: added"), "{log}");
    // A started on a branch, its record naming who started it
    git::run(&repo, &["checkout", "-q", "-b", "work"])?;
    cx.reef(&repo, &["start", "A"]).await?;
    let records = client.work("cli").await?;
    let record = records
        .iter()
        .find(|record| record.node == node)
        .expect("A's start is recorded");
    assert_eq!(record.started_by.describe().as_deref(), Some(TESTER));
    // its work captured, the revision naming who sent it
    write_files_in(&repo, &[("a.txt", b"A's work\n")])?;
    commit_all(&repo, "A")?;
    cx.reef(&repo, &["node", "capture"]).await?;
    let revisions = client.revisions(&node).await?;
    assert_eq!(revisions.len(), 1, "{revisions:?}");
    assert_eq!(revisions[0].author.describe().as_deref(), Some(TESTER));
    // queued, naming who queued it
    cx.reef(&repo, &["queue", "add", "A"]).await?;
    let listed = cx.reef(&repo, &["queue", "ls"]).await?;
    assert!(listed.contains("queued by tester"), "{listed}");
    // and a thread on it, replied to and resolved from the CLI, each act naming the user
    let number = comment_on(&cx, "A", "Is it done?").await?;
    cx.reef(&repo, &["comment", "reply", &number.to_string(), "It is."])
        .await?;
    cx.reef(&repo, &["comment", "resolve", &number.to_string()])
        .await?;
    let thread = thread_of(&cx, number).await?;
    let authors: Vec<Option<String>> = thread
        .comments
        .iter()
        .map(|comment| comment.author.describe())
        .collect();
    assert_eq!(
        authors,
        vec![Some(TESTER.to_string()), Some(TESTER.to_string())]
    );
    let resolved = thread.resolved_by().expect("the resolve linked a revision");
    assert_eq!(resolved.author.describe().as_deref(), Some(TESTER));
    Ok(())
}

/// `reef user log` and `reef loop log` print who did what, and `user ls`, `loop ls`, `project
/// ls` and `plan ls` name who added, started, registered or listed each
#[tokio::test]
async fn acts_name_their_authors() -> anyhow::Result<()> {
    let cx = Cx::signing_in("acts").await?;
    let password = cx.ax.dir.join("password");
    std::fs::write(&password, "correct horse battery\n")?;
    let password = password.to_str().expect("the case's dir is utf-8");
    let repo = cx.repo("cli")?;
    // ada, the first user, added from this host by nobody signed in, then signed in
    cx.reef(&repo, &["user", "add", "ada", "--password-file", password])
        .await?;
    cx.reef(
        &repo,
        &["login", "--user", "ada", "--password-file", password],
    )
    .await?;
    // ada adds bob, registers a project and lists a plan in it
    cx.reef(&repo, &["user", "add", "bob", "--password-file", password])
        .await?;
    cx.reef(&repo, &["project", "add", "cli"]).await?;
    cx.reef(&repo, &["plan", "new", "docs"]).await?;
    // `user ls` names who added bob, and `user log` who did each act, newest first
    let users = cx.reef(&repo, &["user", "ls"]).await?;
    assert_eq!(users, "ada  admin\nbob  added by ada\n");
    let log = cx.reef(&repo, &["user", "log"]).await?;
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(lines[0].ends_with(" +0000  ada: added bob"), "{log}");
    assert!(lines[1].ends_with(" +0000: added ada, an admin"), "{log}");
    // `project ls` and `plan ls` name who registered and listed them, the fixture's nobody
    let projects = cx.reef(&repo, &["project", "ls"]).await?;
    let lines: Vec<&str> = projects.lines().collect();
    assert!(
        lines[0].starts_with("cli ") && lines[0].ends_with(", registered by ada"),
        "{projects}"
    );
    assert!(
        lines[1].starts_with("reef ") && !lines[1].contains("registered by"),
        "{projects}"
    );
    let plans = cx.reef(&repo, &["plan", "ls"]).await?;
    assert!(plans.ends_with(", listed by ada\n"), "{plans}");
    // ada starts a loop in a pane and pauses it; `loop ls` and `loop log` say who
    cx.reef(&repo, &["loop", "start", "--pane", "claude:4242"])
        .await?;
    cx.reef(&repo, &["loop", "pause", "--pane", "claude:4242"])
        .await?;
    let listed = cx.reef(&repo, &["loop", "ls"]).await?;
    assert!(listed.trim_end().ends_with(", started by ada"), "{listed}");
    let log = cx.reef(&repo, &["loop", "log"]).await?;
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(
        lines[0].ends_with("  ada: paused the loop in Claude Code process 4242"),
        "{log}"
    );
    assert!(
        lines[1].ends_with("  ada: started a loop in Claude Code process 4242, feeding every plan"),
        "{log}"
    );
    Ok(())
}

/// A project registered from its repo and a plan listed in it show in `reef plan ls`
#[tokio::test]
async fn project_add_and_plan_new_show_in_plan_ls() -> anyhow::Result<()> {
    let cx = Cx::new("plan-ls").await?;
    // a project registered from a directory deep in its repo is registered for the repo's root
    let repo = cx.repo("cli")?;
    let deep = repo.join("src");
    std::fs::create_dir_all(&deep)?;
    let added = cx.reef(&deep, &["project", "add", "cli"]).await?;
    assert_eq!(added, format!("registered `cli` for {}\n", repo.display()));
    // a plan listed in the working directory's project, once
    let listed = cx.reef(&deep, &["plan", "new", "docs"]).await?;
    assert_eq!(listed, "listed `cli/docs`\n");
    let again = cx.reef(&repo, &["plan", "new", "docs"]).await?;
    assert_eq!(again, "`cli/docs` is already listed\n");
    // shows in `plan ls`, with the revision readers load
    let plans = cx.reef(&repo, &["plan", "ls"]).await?;
    assert_eq!(names(&plans), ["cli/docs"]);
    assert!(plans.contains("revision "), "{plans}");
    // `--long` sums it up beneath: idle, holding nothing, its listing its last update
    let long = cx.reef(&repo, &["plan", "ls", "--long"]).await?;
    let lines: Vec<&str> = long.lines().collect();
    let [listed, summed] = lines[..] else {
        anyhow::bail!("`plan ls --long` printed {long:?}");
    };
    assert!(listed.starts_with("cli/docs  revision "), "{long}");
    let summed = summed.trim_start();
    assert!(
        summed
            .starts_with("idle, no sessions, 0 of 0 nodes done, 0 in the last 24 hours, updated "),
        "{long}"
    );
    assert!(summed.ends_with(" by tester"), "{long}");
    // and `project ls` lists it beside the project the fixture registered, by name
    let projects = cx.reef(&repo, &["project", "ls"]).await?;
    assert_eq!(names(&projects), ["cli", "reef"]);
    // `--project` reaches another project's plans from here
    let other = cx.reef(&repo, &["plan", "ls", "--project", "reef"]).await?;
    assert_eq!(names(&other), ["reef/central"]);
    Ok(())
}

/// A linked worktree picks its main repo's project
#[tokio::test]
async fn linked_worktree_picks_its_main_repos_project() -> anyhow::Result<()> {
    let cx = Cx::new("worktree").await?;
    // a project for a repo, and a worktree of it beside it
    let repo = cx.repo("cli")?;
    cx.reef(&repo, &["project", "add", "cli"]).await?;
    let linked = git::worktree(&repo, &cx.ax.dir.join("cli-linked"))?;
    // from the worktree, the main repo's project is the one shown
    let shown = cx.reef(&linked, &["project", "show"]).await?;
    assert_eq!(names(&shown), ["cli"]);
    assert!(shown.contains(&repo.display().to_string()), "{shown}");
    // and a plan listed from it lands in that project
    let listed = cx.reef(&linked, &["plan", "new", "docs"]).await?;
    assert_eq!(listed, "listed `cli/docs`\n");
    Ok(())
}

/// A directory no project holds, and a project that isn't registered, say how to fix it
#[tokio::test]
async fn unregistered_dir_says_how_to_register() -> anyhow::Result<()> {
    let cx = Cx::new("unregistered").await?;
    // a repo no project is registered for
    let lonely = cx.repo("lonely")?;
    let error = cx.reef(&lonely, &["plan", "ls"]).await.unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains("no project is registered for"),
        "{message}"
    );
    assert!(message.contains("reef project add"), "{message}");
    assert!(message.contains("--project"), "{message}");
    // a project named that isn't registered
    let error = cx
        .reef(&lonely, &["project", "show", "--project", "nope"])
        .await
        .unwrap_err();
    assert!(error.to_string().contains("`nope`"), "{error}");
    Ok(())
}

/// A taken name, and a repo another project holds, are refused, saying which
#[tokio::test]
async fn taken_name_and_repo_are_refused() -> anyhow::Result<()> {
    let cx = Cx::new("taken").await?;
    // `cli` registered for one repo
    let repo = cx.repo("cli")?;
    cx.reef(&repo, &["project", "add", "cli"]).await?;
    // the name again, for another repo
    let other = cx.repo("other")?;
    let error = cx
        .reef(&other, &["project", "add", "cli"])
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("a project named `cli` is already registered"),
        "{error}"
    );
    // the repo again, under another name, named by `--repo` from elsewhere
    let repo_arg = repo.to_str().expect("the repo is a utf-8 path");
    let error = cx
        .reef(&other, &["project", "add", "again", "--repo", repo_arg])
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("already registered as `cli`"),
        "{error}"
    );
    Ok(())
}

/// A put naming a need that isn't a node gets check's message, and writes nothing
#[tokio::test]
async fn put_naming_an_unknown_need_gets_checks_message() -> anyhow::Result<()> {
    let cx = Cx::new("unknown-need").await?;
    // a node that needs one the plan doesn't have
    let error = cx
        .put("c99.yml", &work("C99", &["nope"]))
        .await
        .unwrap_err();
    let message = error.to_string();
    assert!(message.starts_with("the put was refused"), "{message}");
    assert!(
        message.contains("reef/central/C99: needs `nope`, which is not a node"),
        "{message}"
    );
    // and nothing was written
    let error = cx
        .reef(&cx.ax.repo, &["node", "get", "C99"])
        .await
        .unwrap_err();
    assert!(error.to_string().contains("not in its plan"), "{error}");
    Ok(())
}

/// A node got, edited and put back is written, and a put over a version since moved on, or a
/// new node over one that exists, is stale
#[tokio::test]
async fn got_node_put_back_and_stale_put_refused() -> anyhow::Result<()> {
    let cx = Cx::new("round-trip").await?;
    let repo = cx.ax.repo.clone();
    // a new node, written by hand with no version line
    let new = work("C1", &[]);
    assert_eq!(cx.put("c1.yml", &new).await?, "put `C1` at version 1\n");
    // got after the version it was read at, and the YAML it was put as
    let got = cx.reef(&repo, &["node", "get", "C1"]).await?;
    assert!(got.starts_with("# version: 1\nid: C1\n"), "{got}");
    assert!(got.contains("title: C1 Some work\n"), "{got}");
    // edited and put back, it moves on a version
    let edited = got.replace("title: C1 Some work", "title: C1 Edited work");
    assert_eq!(cx.put("c1.yml", &edited).await?, "put `C1` at version 2\n");
    let again = cx.reef(&repo, &["node", "get", "C1"]).await?;
    assert!(again.starts_with("# version: 2\n"), "{again}");
    assert!(again.contains("title: C1 Edited work\n"), "{again}");
    // what was got before that is stale now, and says what reads it again
    let error = cx.put("c1.yml", &got).await.unwrap_err().to_string();
    assert!(
        error.contains("`C1`: it changed since it was read"),
        "{error}"
    );
    assert!(error.contains("`reef node get C1`"), "{error}");
    // and a new node over one that exists says to keep the version line
    let error = cx.put("c1.yml", &new).await.unwrap_err().to_string();
    assert!(error.contains("`C1`: it already exists"), "{error}");
    assert!(error.contains("`# version:`"), "{error}");
    // a group goes in with its members inline, each a node of its own in it
    let put = cx.put("g.yml", GROUP).await?;
    assert_eq!(
        put,
        "put `G` at version 1\nput `m1` at version 1\nput `m2` at version 1\n"
    );
    let member = cx.reef(&repo, &["node", "get", "m1"]).await?;
    assert!(member.contains("group: G\n"), "{member}");
    let group = cx.reef(&repo, &["node", "get", "G"]).await?;
    assert!(!group.contains("nodes:"), "{group}");
    Ok(())
}

/// A node put with a kind through the CLI is got back with it, its history names the key in
/// its place, `next` lists it by its tag, a kind check can't read or a number its kind holds
/// already is refused, and an export writes the kind to the node's frontmatter
#[tokio::test]
async fn a_kind_is_got_back_logged_in_place_and_exported() -> anyhow::Result<()> {
    let cx = Cx::new("kind").await?;
    let repo = cx.ax.repo.clone();
    // a feature, put with its kind's short form and its name as its title
    let feature =
        work("C1", &[]).replace("title: C1 Some work\n", "kind: feature\ntitle: Some work\n");
    assert_eq!(cx.put("c1.yml", &feature).await?, "put `C1` at version 1\n");
    // got back with its kind, just after its id
    let got = cx.reef(&repo, &["node", "get", "C1"]).await?;
    assert!(
        got.starts_with("# version: 1\nid: C1\nkind: feature\ntitle: Some work\n"),
        "{got}"
    );
    // made an issue with a number and a name of its own, retitled, and put back
    let edited = got.replace(
        "kind: feature\ntitle: Some work\n",
        "kind: { issue: 346, name: Paced reads go out together }\ntitle: Paced reads\n",
    );
    assert_eq!(cx.put("c1.yml", &edited).await?, "put `C1` at version 2\n");
    let again = cx.reef(&repo, &["node", "get", "C1"]).await?;
    assert!(
        again.contains(
            "\nkind:\n  issue: 346\n  name: Paced reads go out together\ntitle: Paced reads\n"
        ),
        "{again}"
    );
    // its history names the kind before the title, in the order a spec writes them
    let log = cx.reef(&repo, &["node", "log", "C1"]).await?;
    let newest = log.lines().next().unwrap_or_default();
    assert!(
        newest.starts_with("v2 ") && newest.ends_with(": edited kind, title"),
        "{log}"
    );
    // next lists it by its tag and its name
    let next = cx.reef(&repo, &["next"]).await?;
    assert!(
        next.contains("C1  Issue 346 Paced reads go out together\n"),
        "{next}"
    );
    // a second issue 346 is refused with check's message
    let twin = work("C2", &[]).replace("title: C2 Some work\n", "kind: { issue: 346 }\n");
    let error = cx.put("c2.yml", &twin).await.unwrap_err().to_string();
    assert!(
        error.contains("reef/central/C2: Issue 346 is `C1`'s too"),
        "{error}"
    );
    // and so is a kind that isn't one
    let unknown = work("C3", &[]).replace("title: C3 Some work\n", "kind: epic\n");
    let error = cx.put("c3.yml", &unknown).await.unwrap_err().to_string();
    assert!(error.contains("`epic` is not a kind"), "{error}");
    // neither was written
    for id in ["C2", "C3"] {
        let error = cx
            .reef(&repo, &["node", "get", id])
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("not in its plan"), "{id}: {error}");
    }
    // exported, the kind is in the node file's frontmatter, and reads back as it was put
    cx.reef(&repo, &["export", "out"]).await?;
    let (files, problems) = read_nodes(&repo.join("out/src"), &[]);
    assert!(problems.is_empty(), "{problems:?}");
    let c1 = files
        .iter()
        .find(|file| file.spec.id == "C1")
        .expect("C1 is exported");
    let text = std::fs::read_to_string(repo.join("out/src").join(&c1.rel))?;
    assert!(
        text.contains("\nkind:\n  issue: 346\n  name: Paced reads go out together\n"),
        "{text}"
    );
    let kind = c1.spec.kind.as_ref().expect("C1 has a kind");
    assert_eq!(
        (kind.as_str(), kind.number(), kind.name()),
        ("issue", Some(346), Some("Paced reads go out together"))
    );
    Ok(())
}

/// `reef node kinds` lists the kind each numbered title or id names and writes nothing, and
/// `--apply` puts them as one change, each node titled by its name and its version moving once,
/// or puts none of them if one would break the plan
#[tokio::test]
async fn kinds_are_listed_then_put_from_numbered_titles() -> anyhow::Result<()> {
    let cx = Cx::new("kinds").await?;
    let repo = cx.ax.repo.clone();
    // a node retitled from the work helper's title
    let titled = |id: &str, title: &str| {
        work(id, &[]).replace(
            &format!("title: {id} Some work\n"),
            &format!("title: {title}\n"),
        )
    };
    // numbered by a title its id repeats, by a title alone, and by an id alone
    cx.put("f41.yml", &titled("F41", "F41 Read consistency levels"))
        .await?;
    cx.put("c12.yml", &titled("C12", "'Item 346: Paced reads'"))
        .await?;
    cx.put("x17.yml", &work("X17", &[])).await?;
    // and numbered by nothing, or writing a kind already
    cx.put("c13.yml", &work("C13", &[])).await?;
    cx.put("o5.yml", &titled("O5", "O5 Rows\nkind: refactor"))
        .await?;
    // each kind is listed by its tag and name, and nothing is written
    let listed = cx.reef(&repo, &["node", "kinds"]).await?;
    assert_eq!(
        listed,
        "F41  Feature 41 Read consistency levels\n\
         C12  Issue 346 Paced reads\n\
         X17  Spike 17 Some work\n\
         3 nodes of `reef/central` would be given a kind, each titled by its name: `--apply` \
         puts them\n"
    );
    for id in ["F41", "C12", "X17", "C13"] {
        let got = cx.reef(&repo, &["node", "get", id]).await?;
        assert!(got.starts_with("# version: 1\n"), "{got}");
        assert!(!got.contains("kind:"), "{got}");
    }
    // applied, each is put once, as one change
    let applied = cx.reef(&repo, &["node", "kinds", "--apply"]).await?;
    assert_eq!(
        applied,
        "put `F41` at version 2: Feature 41 Read consistency levels\n\
         put `C12` at version 2: Issue 346 Paced reads\n\
         put `X17` at version 2: Spike 17 Some work\n"
    );
    // each with its kind, in the short form where its id gives the number, titled by its name
    for (id, head) in [
        (
            "F41",
            "# version: 2\nid: F41\nkind: feature\ntitle: Read consistency levels\n",
        ),
        (
            "C12",
            "# version: 2\nid: C12\nkind:\n  issue: 346\ntitle: Paced reads\n",
        ),
        (
            "X17",
            "# version: 2\nid: X17\nkind: spike\ntitle: Some work\n",
        ),
    ] {
        let got = cx.reef(&repo, &["node", "get", id]).await?;
        assert!(got.starts_with(head), "{id}: {got}");
    }
    // its history names the kind and the title in one edit
    let log = cx.reef(&repo, &["node", "log", "F41"]).await?;
    let newest = log.lines().next().unwrap_or_default();
    assert!(
        newest.starts_with("v2 ") && newest.ends_with(": edited kind, title"),
        "{log}"
    );
    // while the rest are as they were
    let c13 = cx.reef(&repo, &["node", "get", "C13"]).await?;
    assert!(
        c13.starts_with("# version: 1\nid: C13\ntitle: C13 Some work\n"),
        "{c13}"
    );
    let o5 = cx.reef(&repo, &["node", "get", "O5"]).await?;
    assert!(
        o5.starts_with("# version: 1\nid: O5\nkind: refactor\ntitle: O5 Rows\n"),
        "{o5}"
    );
    // with nothing left to give, nothing is listed, and no version moves again
    let again = cx.reef(&repo, &["node", "kinds", "--apply"]).await?;
    assert_eq!(
        again,
        "no node of `reef/central` that writes no kind has a numbered title or id\n"
    );
    let f41 = cx.reef(&repo, &["node", "get", "F41"]).await?;
    assert!(f41.starts_with("# version: 2\n"), "{f41}");
    // a number another node of its kind holds is refused with check's message, and so is the
    // rest of the change
    cx.put("c14.yml", &titled("C14", "'Item 346: Twin reads'"))
        .await?;
    cx.put("c15.yml", &titled("C15", "Q3 Rows")).await?;
    let (printed, error) = cx.failing(&repo, &["node", "kinds", "--apply"]).await?;
    assert_eq!(printed, "");
    assert!(error.starts_with("the put was refused"), "{error}");
    assert!(
        error.contains("reef/central/C14: Issue 346 is `C12`'s too"),
        "{error}"
    );
    let c15 = cx.reef(&repo, &["node", "get", "C15"]).await?;
    assert!(
        c15.starts_with("# version: 1\nid: C15\ntitle: Q3 Rows\n"),
        "{c15}"
    );
    Ok(())
}

/// A node's body put as a node file through the CLI is stored, drawn and exported, a put of YAML
/// alone keeps it, and one put at a stale version is refused, writing nothing
#[tokio::test]
async fn body_put_through_the_cli_is_stored_drawn_and_exported() -> anyhow::Result<()> {
    let cx = Cx::new("body-put").await?;
    let repo = cx.ax.repo.clone();
    // a group and its members, put as YAML, the group with no body yet
    cx.put("g.yml", GROUP).await?;
    let got = cx.reef(&repo, &["node", "get", "G", "--md"]).await?;
    assert!(got.starts_with("---\n# version: 1\nid: G\n"), "{got}");
    assert!(got.ends_with("\n---\n"), "{got}");
    // got as a node file, given a body with a fence of its own, and put back
    let body = "# G A group\n\nThe group's own words.\n\n```reef\nfocus = \"G\"\n```\n";
    let written = format!("{got}{body}");
    assert_eq!(cx.put("g.md", &written).await?, "put `G` at version 2\n");
    // stored as written, and printed back after its frontmatter
    let stored = cx
        .ax
        .service
        .get(&cx.ax.plan, "G")
        .await?
        .expect("G is stored");
    assert_eq!(stored.body, body);
    let again = cx.reef(&repo, &["node", "get", "G", "--md"]).await?;
    assert!(again.starts_with("---\n# version: 2\nid: G\n"), "{again}");
    assert!(again.ends_with(&format!("\n---\n{body}")), "{again}");
    // drawn in the sidebar, its first heading and its fence left out as a book's are
    let payload = cx.ax.service.payload(&cx.ax.plan).await?;
    let drawn = payload
        .nodes
        .iter()
        .find(|node| node.id == "G")
        .expect("G is drawn");
    assert!(
        drawn.html.contains("The group's own words."),
        "{}",
        drawn.html
    );
    assert!(!drawn.html.contains("focus"), "{}", drawn.html);
    // the version-1 file put again is stale, and leaves the body as it was
    let error = cx.put("g.md", &got).await.unwrap_err().to_string();
    assert!(
        error.contains("`G`: it changed since it was read"),
        "{error}"
    );
    let kept = cx
        .ax
        .service
        .get(&cx.ax.plan, "G")
        .await?
        .expect("G is stored");
    assert_eq!((kept.version, kept.body.as_str()), (2, body));
    // YAML alone, retitling it, keeps the body
    let yaml = cx.reef(&repo, &["node", "get", "G"]).await?;
    let retitled = yaml.replace("title: G A group", "title: G The group");
    assert_eq!(cx.put("g.yml", &retitled).await?, "put `G` at version 3\n");
    let kept = cx
        .ax
        .service
        .get(&cx.ax.plan, "G")
        .await?
        .expect("G is stored");
    assert_eq!(kept.body, body);
    // exported, the body is its file's, its members inline in its frontmatter
    cx.reef(&repo, &["export", "out"]).await?;
    let file = std::fs::read_to_string(repo.join("out/src/001-g.md"))?;
    let (spec, fm) = parse_node_file(&file)
        .map_err(|error| anyhow::anyhow!("001-g.md: {error:?}"))?
        .expect("the file is G's");
    assert_eq!(spec.id, "G");
    assert_eq!(spec.nodes.len(), 2);
    assert_eq!(fm.body, body);
    Ok(())
}

/// A node another needs can't be removed, nor a group without its members, and the nodes named
/// together go
#[tokio::test]
async fn rm_names_every_node_it_removes() -> anyhow::Result<()> {
    let cx = Cx::new("rm").await?;
    let repo = cx.ax.repo.clone();
    // a group of two, and work that needs one of them
    cx.put("g.yml", GROUP).await?;
    cx.put("w.yml", &work("W", &["m1"])).await?;
    // a node another needs is kept, with check's message
    let error = cx.reef(&repo, &["node", "rm", "m1"]).await.unwrap_err();
    let message = error.to_string();
    assert!(message.starts_with("the removal was refused"), "{message}");
    assert!(
        message.contains("reef/central/W: needs `m1`, which is not a node"),
        "{message}"
    );
    // a group alone is kept, since its members would name a group that isn't a node
    let error = cx.reef(&repo, &["node", "rm", "G"]).await.unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains("reef/central/m1: group `G` is not a node"),
        "{message}"
    );
    // a node the plan doesn't have is named, and nothing is sent
    let error = cx
        .reef(&repo, &["node", "rm", "W", "nope"])
        .await
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "node `reef/central/nope` is not in its plan"
    );
    // what needs the member goes first, then the group with its members named
    assert_eq!(cx.reef(&repo, &["node", "rm", "W"]).await?, "removed `W`\n");
    let removed = cx.reef(&repo, &["node", "rm", "G", "m1", "m2"]).await?;
    assert_eq!(removed, "removed `G`\nremoved `m1`\nremoved `m2`\n");
    let error = cx.reef(&repo, &["node", "get", "G"]).await.unwrap_err();
    assert!(error.to_string().contains("not in its plan"), "{error}");
    Ok(())
}

/// A node's plan is the project's only plan, and with several, the one `--plan` names
#[tokio::test]
async fn node_commands_take_the_only_plan_or_the_one_named() -> anyhow::Result<()> {
    let cx = Cx::new("pick-plan").await?;
    let repo = cx.ax.repo.clone();
    // with one plan, it is the one put to
    cx.put("a.yml", &work("A", &[])).await?;
    // with two, a command says which there are and how to name one
    cx.reef(&repo, &["plan", "new", "other"]).await?;
    let error = cx
        .reef(&repo, &["node", "get", "A"])
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("`central` (follows `"), "{error}");
    assert!(error.contains("`other` (follows `"), "{error}");
    assert!(error.contains("by its name alone"), "{error}");
    assert!(error.contains("`--plan`"), "{error}");
    // and each plan named is its own
    let got = cx
        .reef(&repo, &["node", "get", "A", "--plan", "central"])
        .await?;
    assert!(got.starts_with("# version: 1\nid: A\n"), "{got}");
    let error = cx
        .reef(&repo, &["node", "get", "A", "--plan", "other"])
        .await
        .unwrap_err();
    assert!(error.to_string().contains("not in its plan"), "{error}");
    Ok(())
}

/// Marking a group's last member done makes the group done, and what needs it ready
#[tokio::test]
async fn group_done_when_its_last_member_is() -> anyhow::Result<()> {
    let cx = Cx::new("group-done").await?;
    let repo = cx.ax.repo.clone();
    // a group of two members, and a node that needs the group
    cx.put("g.yml", GROUP).await?;
    cx.put("d.yml", &work("D", &["G"])).await?;
    // the members are ready, and the node waits on the group
    let next = cx.reef(&repo, &["next"]).await?;
    assert_eq!(
        next,
        "Ready to start (2), in plan order:\n  m1  m1 Some work\n  m2  m2 Some work\n\n\
         Waiting (1):\n  D   D Some work\n        needs G (todo)\n"
    );
    // one member done leaves the group in progress, and the node waiting on it
    let done = cx.reef(&repo, &["status", "m1", "done"]).await?;
    assert_eq!(done, "`m1` is done, at version 2\n");
    let next = cx.reef(&repo, &["next"]).await?;
    assert!(
        next.starts_with("Ready to start (1), in plan order:\n  m2"),
        "{next}"
    );
    assert!(next.contains("needs G (in-progress)"), "{next}");
    // the last one done makes the group done, and the node ready
    cx.reef(&repo, &["status", "m2", "done"]).await?;
    let next = cx.reef(&repo, &["next"]).await?;
    assert_eq!(
        next,
        "Ready to start (1), in plan order:\n  D  D Some work\n\nWaiting (0):\n  nothing\n"
    );
    Ok(())
}

/// A group's status is never set, a status already set writes nothing, and a node not in the
/// plan is named
#[tokio::test]
async fn status_is_set_on_work_alone() -> anyhow::Result<()> {
    let cx = Cx::new("status").await?;
    let repo = cx.ax.repo.clone();
    cx.put("g.yml", GROUP).await?;
    // a group is done when its members are, so its own is refused
    let error = cx
        .reef(&repo, &["status", "G", "done"])
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("`G` is a group"), "{error}");
    // a member's is set once, and setting it again says so and writes nothing
    let started = cx.reef(&repo, &["status", "m1", "in-progress"]).await?;
    assert_eq!(started, "`m1` is in-progress, at version 2\n");
    let again = cx.reef(&repo, &["status", "m1", "wip"]).await?;
    assert_eq!(again, "`m1` is already in-progress\n");
    let got = cx.reef(&repo, &["node", "get", "m1"]).await?;
    assert!(got.starts_with("# version: 2\n"), "{got}");
    assert!(got.contains("status: in-progress\n"), "{got}");
    // back to to do, which the canonical YAML leaves out
    cx.reef(&repo, &["status", "m1", "todo"]).await?;
    let got = cx.reef(&repo, &["node", "get", "m1"]).await?;
    assert!(!got.contains("status:"), "{got}");
    // and a node the plan doesn't have is named in it
    let error = cx
        .reef(&repo, &["status", "nope", "done"])
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("`reef/central/nope` is not in its plan"),
        "{error}"
    );
    Ok(())
}

/// A node's criteria are listed by number, one is set met with its test, and one met by its
/// metric, or one it doesn't have, is refused
#[tokio::test]
async fn accept_lists_and_sets_criteria() -> anyhow::Result<()> {
    let cx = Cx::new("accept").await?;
    let repo = cx.ax.repo.clone();
    // a node with a unit criterion and a performance one met by its metric's figures
    let yaml = format!(
        "{}acceptance:\n  - unit: Rows round-trip\n  - kind: performance\n    text: Scans are \
         fast\n    metric: scan-ms\n    at-most: 10\nperformance:\n  metrics:\n    - name: \
         scan-ms\n      before: 20\n      after: 5\n",
        work("C1", &[])
    );
    cx.put("c1.yml", &yaml).await?;
    // listed by number, with whether each is met
    let listed = cx.reef(&repo, &["accept", "C1"]).await?;
    assert_eq!(
        listed,
        "1. todo  unit: Rows round-trip\n2. by its metric  perf: Scans are fast\n"
    );
    // the first set met, with the test that checks it
    let set = [
        "accept",
        "C1",
        "1",
        "met",
        "--test",
        "tests/rows.rs::round_trip",
    ];
    let met = cx.reef(&repo, &set).await?;
    assert_eq!(met, "criterion 1 of `C1` is met, at version 2\n");
    let got = cx.reef(&repo, &["node", "get", "C1"]).await?;
    assert!(
        got.contains("- unit: Rows round-trip\n  status: met\n  test: tests/rows.rs::round_trip\n"),
        "{got}"
    );
    let listed = cx.reef(&repo, &["accept", "C1"]).await?;
    assert!(
        listed.starts_with("1. met  unit: Rows round-trip\n   test: tests/rows.rs::round_trip\n"),
        "{listed}"
    );
    // the second is met or not by its metric, so it isn't set by hand
    let error = cx
        .reef(&repo, &["accept", "C1", "2", "met"])
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("by its metric"), "{error}");
    // and a third isn't there
    let error = cx
        .reef(&repo, &["accept", "C1", "3", "met"])
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("`C1` has 2 acceptance criteria"), "{error}");
    Ok(())
}

/// A node's attachments are put from a file, listed, got back byte for byte and removed, a file
/// that isn't the kind its name says refused before it is sent, and one the node names kept
/// (C133)
#[tokio::test]
async fn attachment_commands_put_list_get_and_remove() -> anyhow::Result<()> {
    let cx = Cx::new("attachments").await?;
    let repo = cx.ax.repo.clone();
    cx.put("c1.yml", &work("C1", &[])).await?;
    std::fs::write(repo.join("shot.png"), common::api_cases::PIXEL_PNG)?;
    std::fs::write(repo.join("run.cast"), common::api_cases::HELLO_CAST)?;
    // put under its own name, and under another, each saying how its node draws it
    let put = cx
        .reef(&repo, &["attachment", "put", "C1", "shot.png"])
        .await?;
    assert_eq!(
        put,
        "attached shot.png (png, 67 B)\ndraw it in `C1`'s text with `![shot.png](attach:shot.png)`, \
         or name it in a criterion's `evidence`\n"
    );
    let put = cx
        .reef(
            &repo,
            &[
                "attachment",
                "put",
                "C1",
                "run.cast",
                "--name",
                "hello.cast",
            ],
        )
        .await?;
    assert!(put.starts_with("attached hello.cast (cast, "), "{put}");
    // a file named as another kind than it is goes nowhere
    let error = cx
        .reef(
            &repo,
            &["attachment", "put", "C1", "shot.png", "--name", "shot.cast"],
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("named as a cast but its bytes are a png"),
        "{error}"
    );
    // both are listed, and one reads back byte for byte
    let listed = cx.reef(&repo, &["attachment", "ls", "C1"]).await?;
    assert_eq!(listed, "hello.cast (cast, 77 B)\nshot.png (png, 67 B)\n");
    cx.reef(
        &repo,
        &["attachment", "get", "C1", "shot.png", "-o", "back.png"],
    )
    .await?;
    assert_eq!(
        std::fs::read(repo.join("back.png"))?,
        common::api_cases::PIXEL_PNG
    );
    // one the node's text names stays, and the other goes
    let named = work("C1", &[]).replace("With C1, it is there.", "\"Now: ![x](attach:shot.png)\"");
    let got = cx.reef(&repo, &["node", "get", "C1"]).await?;
    let version = got.lines().next().unwrap_or_default().to_string();
    cx.put("c1.yml", &format!("{version}\n{named}")).await?;
    let error = cx
        .reef(&repo, &["attachment", "rm", "C1", "shot.png"])
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("names its attachment `shot.png`"), "{error}");
    let removed = cx
        .reef(&repo, &["attachment", "rm", "C1", "hello.cast"])
        .await?;
    assert_eq!(removed, "removed `hello.cast` from `C1`\n");
    let listed = cx.reef(&repo, &["attachment", "ls", "C1"]).await?;
    assert_eq!(listed, "shot.png (png, 67 B)\n");
    Ok(())
}

/// `reef accept` attaches each file given as the criterion's evidence, in the same put as its
/// status and test, and names each once however often it is given (C133)
#[tokio::test]
async fn accept_attaches_a_file_as_evidence() -> anyhow::Result<()> {
    let cx = Cx::new("accept-attach").await?;
    let repo = cx.ax.repo.clone();
    let yaml = format!("{}acceptance:\n  - feature: It plays\n", work("C1", &[]));
    cx.put("c1.yml", &yaml).await?;
    std::fs::write(repo.join("run.cast"), common::api_cases::HELLO_CAST)?;
    std::fs::write(repo.join("shot.png"), common::api_cases::PIXEL_PNG)?;
    // met, by its test, shown by a cast and a screenshot
    let set = [
        "accept",
        "C1",
        "1",
        "met",
        "--test",
        "check.py::plays",
        "--attach",
        "run.cast",
        "--attach",
        "shot.png",
    ];
    let met = cx.reef(&repo, &set).await?;
    assert_eq!(
        met,
        "criterion 1 of `C1` is met, at version 2\nattached run.cast, shot.png as its evidence\n"
    );
    // the node names both as its evidence, and keeps their bytes
    let got = cx.reef(&repo, &["node", "get", "C1"]).await?;
    assert!(
        got.contains("- feature: It plays\n  status: met\n  test: check.py::plays\n  evidence:\n  - run.cast\n  - shot.png\n"),
        "{got}"
    );
    let node = cx.ax.plan.node("C1")?;
    let (_, bytes) = cx
        .ax
        .service
        .attachment(&node, "run.cast")
        .await?
        .expect("it was attached");
    assert_eq!(bytes, common::api_cases::HELLO_CAST);
    // attached again it replaces the bytes, and is named once
    let again = cx
        .reef(&repo, &["accept", "C1", "1", "met", "--attach", "run.cast"])
        .await?;
    assert_eq!(again, "criterion 1 of `C1` is already met\n");
    let listed = cx.reef(&repo, &["accept", "C1"]).await?;
    assert_eq!(
        listed,
        "1. met  feature: It plays\n   test: check.py::plays\n   evidence: run.cast, shot.png\n"
    );
    // and a file that can't be attached sets nothing
    std::fs::write(repo.join("notes.txt"), "notes")?;
    let error = cx
        .reef(
            &repo,
            &["accept", "C1", "1", "unmet", "--attach", "notes.txt"],
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("attachment name `notes.txt`"), "{error}");
    let listed = cx.reef(&repo, &["accept", "C1"]).await?;
    assert!(listed.starts_with("1. met"), "{listed}");
    Ok(())
}

/// `reef export` writes each node's attachments into the book under `src/attachments/<ID>/`,
/// byte for byte, which the book's check finds every name in, and `--replace` writes a changed
/// one again and removes one the plan no longer has (C133)
#[tokio::test]
async fn export_writes_attachments() -> anyhow::Result<()> {
    let cx = Cx::new("export-attachments").await?;
    let repo = cx.ax.repo.clone();
    // a node that draws a screenshot and is shown met by a cast
    let yaml = format!(
        "{}acceptance:\n  - feature: It plays\n",
        work("C1", &[]).replace(
            "With C1, it is there.",
            "\"With C1, it is there: ![now](attach:shot.png)\""
        )
    );
    let node = cx.ax.plan.node("C1")?;
    cx.put("c1.yml", &work("C1", &[])).await?;
    let author = &reef_api::NOBODY;
    cx.ax
        .service
        .put_attachment(&node, "shot.png", common::api_cases::PIXEL_PNG, author)
        .await?;
    cx.ax
        .service
        .put_attachment(&node, "run.cast", common::api_cases::HELLO_CAST, author)
        .await?;
    let got = cx.reef(&repo, &["node", "get", "C1"]).await?;
    let version = got.lines().next().unwrap_or_default().to_string();
    let evidence = yaml.replace(
        "  - feature: It plays\n",
        "  - feature: It plays\n    evidence: run.cast\n",
    );
    cx.put("c1.yml", &format!("{version}\n{evidence}")).await?;
    // exported, each attachment in its node's folder, byte for byte
    let out = cx.reef(&repo, &["export", "book"]).await?;
    assert!(
        out.starts_with("exported 1 node and 2 attachments of `reef/central` to book"),
        "{out}"
    );
    let folder = repo.join("book/src/attachments/C1");
    assert_eq!(
        std::fs::read(folder.join("shot.png"))?,
        common::api_cases::PIXEL_PNG
    );
    assert_eq!(
        std::fs::read(folder.join("run.cast"))?,
        common::api_cases::HELLO_CAST
    );
    // which the book's check finds, and its viewer's payload names under the book's folder
    let opened = reef::import::open_book(&repo.join("book"))?;
    let plan = Plan::load(&opened.src, &opened.config);
    assert!(plan.diags.is_empty(), "{}", plan.errors());
    let payload = serde_json::to_string(&plan.payload(&HashSet::new()))?;
    assert!(payload.contains("reef-attached:/C1/shot.png"), "{payload}");
    // a file the plan doesn't have is removed by `--replace`, and a changed one written again
    std::fs::write(folder.join("old.png"), common::api_cases::PIXEL_PNG)?;
    std::fs::write(folder.join("shot.png"), b"\x89PNG\r\n\x1a\nstale")?;
    let out = cx.reef(&repo, &["export", "book", "--replace"]).await?;
    assert!(out.contains("removed src/attachments/C1/old.png"), "{out}");
    assert!(!folder.join("old.png").exists());
    assert_eq!(
        std::fs::read(folder.join("shot.png"))?,
        common::api_cases::PIXEL_PNG
    );
    Ok(())
}

/// `reef search` ranks the plan's knowledge, titles over bodies, each hit led by its link with
/// a snippet under it, refuses a filter that names nothing before asking, and says when nothing
/// matches (C171)
#[tokio::test]
async fn search_prints_ranked_hits() -> anyhow::Result<()> {
    let cx = Cx::new("search").await?;
    let repo = cx.ax.repo.clone();
    // a node whose title holds the word, one whose body does, and one without it
    let titled = "id: C1\ntitle: Gecko rows\nkind: feature\nstatus: done\ndescription:\n  \
                  why: Rows are slow.\n  what: Rows go out together.\n";
    cx.put("c1.yml", titled).await?;
    let bodied = "id: C2\ntitle: C2 Other work\ndescription:\n  why: Without C2, a gecko \
                  waits.\n  what: With C2, it is there.\n";
    cx.put("c2.yml", bodied).await?;
    cx.put("c3.yml", &work("C3", &[])).await?;
    // the title's hit first, by its kind's name and its status, then the body's, each snippet
    // marking the word as written
    let found = cx.reef(&repo, &["search", "geckos"]).await?;
    assert_eq!(
        found,
        "node:C1  Feature 1 Gecko rows (done)\n  Rows are slow. Rows go out together.\n\
         node:C2  C2 Other work\n  Without C2, a **gecko** waits. With C2, it is there.\n"
    );
    // a node's filter leaves the other out
    let found = cx
        .reef(&repo, &["search", "gecko", "--status", "todo"])
        .await?;
    assert!(found.starts_with("node:C2  "), "{found}");
    assert!(!found.contains("node:C1"), "{found}");
    // every plan's, the one plan's hits marked with it
    let found = cx.reef(&repo, &["search", "gecko", "--all-plans"]).await?;
    assert!(
        found.starts_with("node:C1  Feature 1 Gecko rows (done, plan central)\n"),
        "{found}"
    );
    // nothing found says so, and a filter that names nothing is refused
    let found = cx.reef(&repo, &["search", "zebra"]).await?;
    assert_eq!(found, "nothing matches `zebra`\n");
    let (_, error) = cx
        .failing(&repo, &["search", "gecko", "--type", "tip"])
        .await?;
    assert!(error.contains("`tip` is no note's type"), "{error}");
    let (_, error) = cx
        .failing(
            &repo,
            &["search", "gecko", "--kind", "feature", "--type", "gotcha"],
        )
        .await?;
    assert!(error.contains("together they find nothing"), "{error}");
    // one kind of document's alone, and a node's filter with another kind's refused (C182)
    let found = cx
        .reef(&repo, &["search", "gecko", "--in", "nodes"])
        .await?;
    assert!(found.starts_with("node:C1  "), "{found}");
    let found = cx
        .reef(&repo, &["search", "gecko", "--in", "notes"])
        .await?;
    assert_eq!(found, "nothing matches `gecko`\n");
    let (_, error) = cx
        .failing(
            &repo,
            &["search", "gecko", "--in", "docs", "--kind", "feature"],
        )
        .await?;
    assert!(error.contains("`in docs` finds none"), "{error}");
    Ok(())
}

/// `reef grep` prints each matched line as ripgrep prints a file's, led by its document's link
/// and numbered over what was written of it, with context and `--` between groups; takes
/// search's scopes and filters and ripgrep's flags; and refuses a pattern regex can't read,
/// showing where (C172)
#[tokio::test]
async fn grep_prints_lines_as_ripgrep() -> anyhow::Result<()> {
    let cx = Cx::new("grep").await?;
    let repo = cx.ax.repo.clone();
    // a done feature and a node to do, each naming a path in its why or what, and a note on it
    let feature = "id: C1\ntitle: Pinned schemas\nkind: feature\nstatus: done\ndescription:\n  \
                   why: A new table moves schema.rs's pin.\n  what: Each pin moves with it.\n";
    cx.put("c1.yml", feature).await?;
    let todo = "id: C2\ntitle: C2 Other work\ndescription:\n  why: Without C2, nothing.\n  \
                what: With C2, schema.rs is read.\n";
    cx.put("c2.yml", todo).await?;
    let pins = "---\nname: schema-pins\ntype: gotcha\ndescription: A new table moves the pinned \
                schema id\n---\nMove the pin in schema.rs,\nreef-serve.rs and reefadm's schema.rs.\n";
    let file = cx.yaml("pins.md", pins)?;
    cx.reef(&repo, &["note", "put", &file]).await?;
    // each line led by its link and number, nodes before notes, a note's body from line 3
    let found = cx.reef(&repo, &["grep", "-F", "schema.rs"]).await?;
    assert_eq!(
        found,
        "node:C1:2:A new table moves schema.rs's pin.\n\
         node:C2:3:With C2, schema.rs is read.\n\
         note:schema-pins:3:Move the pin in schema.rs,\n\
         note:schema-pins:4:reef-serve.rs and reefadm's schema.rs.\n"
    );
    // a line of context either side, and `--` between groups that don't meet
    let found = cx
        .reef(&repo, &["grep", "-F", "-C", "1", "schema.rs"])
        .await?;
    assert_eq!(
        found,
        "node:C1-1-C1 Pinned schemas\n\
         node:C1:2:A new table moves schema.rs's pin.\n\
         node:C1-3-Each pin moves with it.\n\
         --\n\
         node:C2-2-Without C2, nothing.\n\
         node:C2:3:With C2, schema.rs is read.\n\
         --\n\
         note:schema-pins-2-A new table moves the pinned schema id\n\
         note:schema-pins:3:Move the pin in schema.rs,\n\
         note:schema-pins:4:reef-serve.rs and reefadm's schema.rs.\n"
    );
    // whole words, ignoring case: `pin` but not `pinned` or `Pinned`
    let found = cx.reef(&repo, &["grep", "-w", "-i", "PIN"]).await?;
    assert_eq!(
        found,
        "node:C1:2:A new table moves schema.rs's pin.\n\
         node:C1:3:Each pin moves with it.\n\
         note:schema-pins:3:Move the pin in schema.rs,\n"
    );
    // search's filters: a node's kind and status, a note's type
    let leads = |found: &str| -> Vec<String> {
        found
            .lines()
            .map(|line| line.split(':').take(2).collect::<Vec<_>>().join(":"))
            .collect()
    };
    let found = cx
        .reef(&repo, &["grep", "-F", "schema.rs", "--kind", "feature"])
        .await?;
    assert_eq!(leads(&found), vec!["node:C1"]);
    let found = cx
        .reef(&repo, &["grep", "-F", "schema.rs", "--status", "todo"])
        .await?;
    assert_eq!(leads(&found), vec!["node:C2"]);
    let found = cx
        .reef(&repo, &["grep", "-F", "schema.rs", "--type", "gotcha"])
        .await?;
    assert_eq!(leads(&found), vec!["note:schema-pins", "note:schema-pins"]);
    // one kind of document's alone (C182)
    let found = cx
        .reef(&repo, &["grep", "-F", "schema.rs", "--in", "notes"])
        .await?;
    assert_eq!(leads(&found), vec!["note:schema-pins", "note:schema-pins"]);
    let found = cx
        .reef(&repo, &["grep", "-F", "schema.rs", "--in", "nodes"])
        .await?;
    assert_eq!(leads(&found), vec!["node:C1", "node:C2"]);
    // every plan's leads each plan's own line with its plan
    let found = cx
        .reef(&repo, &["grep", "-F", "schema.rs", "--all-plans"])
        .await?;
    assert!(
        found.starts_with("central/node:C1:2:A new table"),
        "{found}"
    );
    assert!(found.contains("\ncentral/note:schema-pins:4:"), "{found}");
    // a limit cuts the lines and says how many matched in all
    let found = cx
        .reef(&repo, &["grep", "-F", "schema.rs", "--limit", "1"])
        .await?;
    assert_eq!(
        found,
        "node:C1:2:A new table moves schema.rs's pin.\n\
         … 1 of 4 matching lines shown; a higher limit, up to 1000, shows more\n"
    );
    // nothing matched says so; a pattern regex can't read is refused showing where, and a filter
    // that names nothing before anything is asked
    let found = cx.reef(&repo, &["grep", "zebra"]).await?;
    assert_eq!(found, "nothing matches `zebra`\n");
    let (_, error) = cx.failing(&repo, &["grep", "schema(rs"]).await?;
    assert!(
        error.contains("grep can't read `schema(rs` as a regex"),
        "{error}"
    );
    assert!(error.contains("unclosed group"), "{error}");
    assert!(error.contains("      ^"), "{error}");
    let (_, error) = cx.failing(&repo, &["grep", "pin", "--type", "tip"]).await?;
    assert!(error.contains("`tip` is no note's type"), "{error}");
    Ok(())
}

/// A note is put from a file, got back as a file after its version, listed under its type, put
/// again over that version and taken out, and its history names who changed what (C167)
#[tokio::test]
async fn note_commands_put_get_list_and_log() -> anyhow::Result<()> {
    let cx = Cx::signing_in("note-commands").await?;
    let repo = cx.ax.repo.clone();
    let password = cx.ax.dir.join("password");
    std::fs::write(&password, "correct horse battery\n")?;
    let password = password.to_str().expect("the case's dir is utf-8");
    // ada, the first user, logged in, and bob added by her
    cx.reef(&repo, &["user", "add", "ada", "--password-file", password])
        .await?;
    let login = |user: &'static str| {
        let cx = &cx;
        let repo = &repo;
        async move {
            cx.reef(
                repo,
                &["login", "--user", user, "--password-file", password],
            )
            .await
        }
    };
    login("ada").await?;
    cx.reef(&repo, &["user", "add", "bob", "--password-file", password])
        .await?;
    // a plan keeps no notes at first
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(ls, "the plan keeps no notes\n");
    // ada's gotcha and recipe are put from files
    let trap =
        "---\nname: a-trap\ntype: gotcha\ndescription: A trap\nlinks:\n- node:C1\n---\nIt bites.\n";
    cx.put("c1.yml", &work("C1", &[])).await?;
    let file = cx.yaml("trap.md", trap)?;
    let put = cx.reef(&repo, &["note", "put", &file]).await?;
    assert_eq!(put, "put note `a-trap` at version 1\n");
    let file = cx.yaml(
        "run.yml",
        "name: b-run\ntype: recipe\ndescription: How to run it\nbody: Run it.\n",
    )?;
    cx.reef(&repo, &["note", "put", &file]).await?;
    // listed under their types, the reference's order, or one type alone
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "gotcha\n  a-trap: A trap\nrecipe\n  b-run: How to run it\n"
    );
    let ls = cx.reef(&repo, &["note", "ls", "--type", "recipe"]).await?;
    assert_eq!(ls, "recipe\n  b-run: How to run it\n");
    let (_, error) = cx.failing(&repo, &["note", "ls", "--type", "tip"]).await?;
    assert!(error.contains("`tip` is no note's type"), "{error}");
    // got back as a file, its version first
    let got = cx.reef(&repo, &["note", "get", "a-trap"]).await?;
    assert_eq!(got, format!("---\n# version: 1\n{}", &trap[4..]));
    // put again as new it is refused as taken
    let file = cx.yaml("trap.md", trap)?;
    let (_, error) = cx.failing(&repo, &["note", "put", &file]).await?;
    assert!(
        error.contains("to change it, put what `reef note get a-trap` prints"),
        "{error}"
    );
    // bob puts back what he got, its body edited, over the version it read
    login("bob").await?;
    let file = cx.yaml("v1.md", &got.replace("It bites.", "It bites twice."))?;
    let put = cx.reef(&repo, &["note", "put", &file]).await?;
    assert_eq!(put, "put note `a-trap` at version 2\n");
    // and put again at that version it is stale
    let (_, error) = cx.failing(&repo, &["note", "put", &file]).await?;
    assert!(
        error.contains("`reef note get a-trap` prints it as it stands"),
        "{error}"
    );
    // its history names who changed what, newest first
    let log = cx.reef(&repo, &["note", "log", "a-trap"]).await?;
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(
        lines[0].starts_with("v2 ") && lines[0].ends_with("  bob: edited the body"),
        "{log}"
    );
    assert!(
        lines[1].starts_with("v1 ") && lines[1].ends_with("  ada: added"),
        "{log}"
    );
    // and the plan's log names the note it touched
    let plan_log = cx.reef(&repo, &["plan", "log"]).await?;
    assert!(
        plan_log.contains("  note a-trap v2: edited the body\n"),
        "{plan_log}"
    );
    // a removal takes it out, and a note it doesn't keep is not found
    let rm = cx.reef(&repo, &["note", "rm", "b-run"]).await?;
    assert_eq!(rm, "removed note `b-run`\n");
    let (_, error) = cx.failing(&repo, &["note", "get", "b-run"]).await?;
    assert!(error.contains("no note `b-run`"), "{error}");
    Ok(())
}

/// A note linking repo paths is stamped as its put's checkout has them, and once a commit
/// changes or removes one it is flagged stale in its listing, its get, a search hit and check,
/// while a note put beside an uncommitted edit to its own path isn't flagged once that lands
/// (C177)
#[tokio::test]
async fn a_note_linking_a_changed_path_is_flagged_stale() -> anyhow::Result<()> {
    let cx = Cx::new("stale-notes").await?;
    let repo = cx.ax.repo.clone();
    // files a note can link, committed
    write_files(
        &repo,
        &[
            ("src/a.rs", "fn a() {}\n"),
            ("src/b.rs", "fn b() {}\n"),
            ("src/c.rs", "fn c() {}\n"),
        ],
    )?;
    let first = commit_all(&repo, "files")?;
    // a note linking two of them, put as they stand
    let trap = cx.yaml(
        "trap.md",
        "---\nname: a-trap\ntype: gotcha\ndescription: A trap\nlinks:\n- src/a.rs\n- ./src/b.rs\n---\nIt bites.\n",
    )?;
    cx.reef(&repo, &["note", "put", &trap]).await?;
    // and one put beside an uncommitted edit to its own path
    std::fs::write(repo.join("src/c.rs"), "fn c() { 1 }\n")?;
    let own = cx.yaml(
        "own.md",
        "---\nname: own-edit\ntype: finding\ndescription: Its own edit\nlinks:\n- src/c.rs\n---\nFound.\n",
    )?;
    cx.reef(&repo, &["note", "put", &own]).await?;
    // each stamped at the commit it was put at, and neither is stale yet
    let got = cx.reef(&repo, &["note", "get", "a-trap"]).await?;
    assert!(
        got.contains(&format!(
            "written:\n  commit: {first}\n  paths:\n    src/a.rs: "
        )),
        "{got}"
    );
    assert!(!got.contains("# stale:"), "{got}");
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "gotcha\n  a-trap: A trap\nfinding\n  own-edit: Its own edit\n"
    );
    // a.rs edited and b.rs removed, committed with c.rs's own edit
    std::fs::write(repo.join("src/a.rs"), "fn a() { todo!() }\n")?;
    std::fs::remove_file(repo.join("src/b.rs"))?;
    commit_all(&repo, "later")?;
    // a-trap is flagged in its listing, and own-edit, whose edit landed, isn't
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "gotcha\n  a-trap: A trap (stale: src/a.rs changed, src/b.rs gone)\nfinding\n  own-edit: \
         Its own edit\n"
    );
    // its get says which paths, since the commit it was written at
    let short = &first[..7];
    let got = cx.reef(&repo, &["note", "get", "a-trap"]).await?;
    assert!(
        got.starts_with(&format!(
            "---\n# version: 1\n# stale: src/a.rs changed since {short}\n# stale: src/b.rs gone \
             since {short}\nname: a-trap\n"
        )),
        "{got}"
    );
    // a search hit says so
    let found = cx.reef(&repo, &["search", "bites"]).await?;
    assert!(
        found.contains("note:a-trap (gotcha, stale: src/a.rs changed, src/b.rs gone)\n"),
        "{found}"
    );
    // and check lists each path as a problem of the note, naming how to clear it
    let (printed, error) = cx.failing(&repo, &["check"]).await?;
    assert_eq!(
        printed,
        format!(
            "error: note `a-trap`: links `src/a.rs`, changed since the note was written at \
             {short}: check it still holds, then `reef note confirm a-trap` or put it again\n\
             error: note `a-trap`: links `src/b.rs`, gone since the note was written at {short}: \
             check it still holds, then `reef note confirm a-trap` or put it again\n"
        )
    );
    assert_eq!(error, "`reef/central` has 2 problems");
    // the note's page in the plan's book says it may be stale, and which paths changed
    let page = cx
        .ax
        .service
        .chapter(&cx.ax.plan, "notes/a-trap.md", None)
        .await?
        .expect("the note's page");
    let html: String = page
        .runs
        .iter()
        .filter_map(|run| match run {
            reef_model::Run::Html { html } => Some(html.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        html.contains(r#"<span class="reef-note-stale">may be stale</span>"#),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            "Since it was written at <code>{short}</code>: <code>src/a.rs</code> changed, \
             <code>src/b.rs</code> gone."
        )),
        "{html}"
    );
    Ok(())
}

/// On a project registered by its URL, a note is flagged once a fetched commit changes a path
/// it links, whether it was written at the commit the clone was first fetched at or at one
/// before it, as it would be on a local project (C185)
#[tokio::test]
async fn a_note_on_a_url_project_is_flagged_once_its_path_changes() -> anyhow::Result<()> {
    let cx = Cx::new("url-stale-notes").await?;
    // a repo published to a bare remote, and a user's clone of its first commit
    let (bare, work) = git::published(
        &cx.ax.dir.join("up"),
        &[("src/a.rs", "fn a() {}\n"), ("src/b.rs", "fn b() {}\n")],
    )?;
    let bare_path = bare.to_str().expect("the remote is a utf-8 path");
    let clone_of = |name: &str| -> anyhow::Result<PathBuf> {
        // a clone of the remote as it stands, beside the others
        let dir = cx.ax.dir.join(name);
        let path = dir.to_str().expect("the case's dir is utf-8");
        git::run(&cx.ax.dir, &["clone", "-q", bare_path, path])?;
        Ok(dir.canonicalize()?)
    };
    let old = clone_of("old")?;
    // the remote moves on, then the project is registered by its URL
    git::write(&work, "src/c.rs", "fn c() {}\n")?;
    commit_all(&work, "c")?;
    let first = git::push(&work)?;
    let url = format!("file://{}", bare.display());
    let added = cx
        .reef(&cx.ax.dir, &["project", "add", "up", "--url", &url])
        .await?;
    assert!(
        added.starts_with(&format!(
            "registered `up` for {url} (`main` at {}",
            &first[..7]
        )),
        "{added}"
    );
    cx.reef(&cx.ax.dir, &["plan", "new", "notes", "--project", "up"])
        .await?;
    // a note written at the commit before the clone's first, and one at that first commit
    let mine = clone_of("mine")?;
    let early = cx.yaml(
        "early.md",
        "---\nname: early-trap\ntype: gotcha\ndescription: Early\nlinks:\n- src/a.rs\n---\nIt \
         bites.\n",
    )?;
    cx.reef(&old, &["note", "put", &early]).await?;
    let tip = cx.yaml(
        "tip.md",
        "---\nname: tip-trap\ntype: gotcha\ndescription: Tip\nlinks:\n- src/b.rs\n---\nIt \
         bites.\n",
    )?;
    cx.reef(&mine, &["note", "put", &tip]).await?;
    let fresh = "gotcha\n  early-trap: Early\n  tip-trap: Tip\n";
    assert_eq!(cx.reef(&mine, &["note", "ls"]).await?, fresh);
    // both paths change in a commit pushed, which isn't fetched yet
    write_files(
        &work,
        &[
            ("src/a.rs", "fn a() { 1 }\n"),
            ("src/b.rs", "fn b() { 2 }\n"),
        ],
    )?;
    commit_all(&work, "later")?;
    git::push(&work)?;
    assert_eq!(cx.reef(&mine, &["note", "ls"]).await?, fresh);
    // once fetched, each note is flagged by the path it links
    let fetched = cx.reef(&mine, &["project", "fetch"]).await?;
    assert!(
        fetched.starts_with("`up`'s `main` moved from "),
        "{fetched}"
    );
    let ls = cx.reef(&mine, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "gotcha\n  early-trap: Early (stale: src/a.rs changed)\n  tip-trap: Tip (stale: \
         src/b.rs changed)\n"
    );
    // and check lists each, since the commit it was written at
    let (printed, _) = cx.failing(&mine, &["check"]).await?;
    let before = git::run(&old, &["rev-parse", "--short=7", "HEAD"])?;
    for (name, path, at) in [
        ("early-trap", "src/a.rs", before.as_str()),
        ("tip-trap", "src/b.rs", &first[..7]),
    ] {
        assert!(
            printed.contains(&format!(
                "error: note `{name}`: links `{path}`, changed since the note was written at {at}"
            )),
            "{printed}"
        );
    }
    Ok(())
}

/// A stale note is cleared by `reef note confirm`, or by putting it again, each stamping it at
/// the commit its checkout is at, and the confirm is kept in its history; one naming no repo path
/// has nothing to confirm (C177)
#[tokio::test]
async fn putting_or_confirming_a_note_clears_its_stale_flag() -> anyhow::Result<()> {
    let cx = Cx::new("confirm-notes").await?;
    let repo = cx.ax.repo.clone();
    // two notes, each linking a committed file
    write_files(
        &repo,
        &[("src/a.rs", "fn a() {}\n"), ("src/b.rs", "fn b() {}\n")],
    )?;
    commit_all(&repo, "files")?;
    for (file, name, path) in [
        ("a.md", "a-trap", "src/a.rs"),
        ("b.md", "b-trap", "src/b.rs"),
    ] {
        let text = format!(
            "---\nname: {name}\ntype: gotcha\ndescription: About {path}\nlinks:\n- {path}\n---\n\
             It bites.\n"
        );
        let file = cx.yaml(file, &text)?;
        cx.reef(&repo, &["note", "put", &file]).await?;
    }
    // both files change, so both notes are stale
    write_files(
        &repo,
        &[
            ("src/a.rs", "fn a() { 1 }\n"),
            ("src/b.rs", "fn b() { 2 }\n"),
        ],
    )?;
    let later = commit_all(&repo, "later")?;
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "gotcha\n  a-trap: About src/a.rs (stale: src/a.rs changed)\n  b-trap: About src/b.rs \
         (stale: src/b.rs changed)\n"
    );
    // a-trap confirmed, stamped at the commit now checked out
    let confirmed = cx.reef(&repo, &["note", "confirm", "a-trap"]).await?;
    assert_eq!(
        confirmed,
        format!("confirmed note `a-trap` at {}, version 2\n", &later[..7])
    );
    // b-trap put again, as get printed it, its stale lines and old stamp with it
    let got = cx.reef(&repo, &["note", "get", "b-trap"]).await?;
    assert!(got.contains("# stale: src/b.rs changed since "), "{got}");
    let file = cx.yaml("b-again.md", &got)?;
    let put = cx.reef(&repo, &["note", "put", &file]).await?;
    assert_eq!(put, "put note `b-trap` at version 2\n");
    // neither is stale now, each stamped at the new commit
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "gotcha\n  a-trap: About src/a.rs\n  b-trap: About src/b.rs\n"
    );
    for name in ["a-trap", "b-trap"] {
        let got = cx.reef(&repo, &["note", "get", name]).await?;
        assert!(got.contains(&format!("  commit: {later}\n")), "{got}");
    }
    let checked = cx.reef(&repo, &["check"]).await?;
    assert_eq!(checked, "`reef/central` has no problems\n");
    // the confirm is in a-trap's history, as its stamp's edit
    let log = cx.reef(&repo, &["note", "log", "a-trap"]).await?;
    assert!(
        log.lines()
            .next()
            .is_some_and(|line| line.starts_with("v2 ") && line.contains("written")),
        "{log}"
    );
    // a note naming no repo path and tying no code is never stale, and a confirm leaves it as it
    // is
    let plain = cx.yaml(
        "plain.md",
        "---\nname: plain\ntype: recipe\ndescription: Run it\n---\nRun it.\n",
    )?;
    cx.reef(&repo, &["note", "put", &plain]).await?;
    let confirmed = cx.reef(&repo, &["note", "confirm", "plain"]).await?;
    assert_eq!(
        confirmed,
        "note `plain` links no repo path and ties no code, so nothing can make it stale: left \
         as it is\n"
    );
    let got = cx.reef(&repo, &["note", "get", "plain"]).await?;
    assert!(
        got.starts_with("---\n# version: 1\n") && !got.contains("written:"),
        "{got}"
    );
    Ok(())
}

/// `reef note import` lists a folder of Claude Code's memories and changes nothing, and
/// `--apply` puts them as one batch, memories that link each other together and a link to one
/// left behind dropped; brought in again they are the same, and naming one brings in it alone
/// (C176)
#[tokio::test]
async fn memories_are_imported_as_notes() -> anyhow::Result<()> {
    let cx = Cx::new("memory-import").await?;
    let repo = cx.ax.repo.clone();
    let plan = cx.ax.plan.to_string();
    // a memory folder as Claude Code keeps it: its index, two memories linking each other, the
    // first linking one left behind too, and one of a type no note has
    let dir = cx.ax.dir.join("memory");
    std::fs::create_dir_all(&dir)?;
    let memory = |name: &str, memory_type: &str, body: &str| {
        format!(
            "---\nname: {name}\ndescription: \"About {name}\"\nmetadata:\n  node_type: memory\n  \
             type: {memory_type}\n  originSessionId: 8c53ae33\n---\n\n{body}"
        )
    };
    let files = [
        (
            "MEMORY.md",
            "- [Schema pins](schema-pins.md) — three pins\n".to_string(),
        ),
        (
            "schema-pins.md",
            memory(
                "schema-pins",
                "project",
                "Move all three pins.\n\nRelated: [[central-tests]], [[disk-space]]\n",
            ),
        ),
        (
            "central-tests.md",
            memory(
                "central-tests",
                "feedback",
                "Run them from central/.\n\nRelated: [[schema-pins]]\n",
            ),
        ),
        ("odd.md", memory("odd", "idea", "Odd.\n")),
    ];
    for (file, text) in &files {
        std::fs::write(dir.join(file), text)?;
    }
    let folder = dir.to_str().expect("the case's dir is utf-8");
    // listed, each memory as the note it would be, and nothing put
    let tail = "passes over MEMORY.md: it has no memory's name\n\
                skips odd.md: its type `idea` is neither a memory's (user, feedback, project, \
                reference) nor a note's\n";
    let listed = cx.reef(&repo, &["note", "import", folder]).await?;
    assert_eq!(
        listed,
        format!(
            "new central-tests (feedback): About central-tests\n\
             new schema-pins (finding): About schema-pins\n\
             drops [[disk-space]] from schema-pins: no memory brought in and no note it may link \
             has that name\n\
             {tail}2 notes to put in `{plan}`: --apply puts them as one batch\n"
        )
    );
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(ls, "the plan keeps no notes\n");
    // put as one batch, though each links the other
    let put = cx
        .reef(&repo, &["note", "import", folder, "--apply"])
        .await?;
    assert!(
        put.ends_with(&format!(
            "put 2 notes in `{plan}` as one batch: central-tests at version 1, schema-pins at \
             version 1\n"
        )),
        "{put}"
    );
    // each a note of its memory's keys, its links leading to the note brought in with it
    let got = cx.reef(&repo, &["note", "get", "schema-pins"]).await?;
    assert_eq!(
        got,
        "---\n# version: 1\nname: schema-pins\ntype: finding\ndescription: About schema-pins\n\
         links:\n- note:central-tests\n---\nMove all three pins.\n\n\
         Related: [central-tests](note:central-tests), `disk-space`\n"
    );
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "finding\n  schema-pins: About schema-pins\nfeedback\n  central-tests: About central-tests\n"
    );
    // brought in again, each is the same, so nothing is put
    let again = cx
        .reef(&repo, &["note", "import", folder, "--apply"])
        .await?;
    assert_eq!(
        again,
        format!(
            "same central-tests (feedback): About central-tests\n\
             same schema-pins (finding): About schema-pins\n\
             drops [[disk-space]] from schema-pins: no memory brought in and no note it may link \
             has that name\n\
             {tail}nothing to put in `{plan}`\n"
        )
    );
    // a memory edited and named alone goes over its note, its link to the other now a note's
    let edited = memory(
        "central-tests",
        "feedback",
        "Run them from central/, always.\n\nRelated: [[schema-pins]]\n",
    );
    std::fs::write(dir.join("central-tests.md"), edited)?;
    let one = cx
        .reef(
            &repo,
            &["note", "import", folder, "central-tests", "--apply"],
        )
        .await?;
    assert_eq!(
        one,
        format!(
            "update central-tests (feedback) over version 1: About central-tests\n\
             {tail}put 1 note in `{plan}` as one batch: central-tests at version 2\n"
        )
    );
    let got = cx.reef(&repo, &["note", "get", "central-tests"]).await?;
    assert!(
        got.ends_with(
            "Run them from central/, always.\n\nRelated: [schema-pins](note:schema-pins)\n"
        ),
        "{got}"
    );
    // and a memory the folder doesn't hold is named
    let (_, error) = cx
        .failing(&repo, &["note", "import", folder, "gone"])
        .await?;
    assert!(
        error.contains("holds no memory `gone`: it holds central-tests, schema-pins"),
        "{error}"
    );
    Ok(())
}

/// `--scope` puts, lists, gets, logs and takes out a project's notes and the user's own, a
/// wider note got names its scope so a put of it lands back there, and an export writes the
/// plan's own notes alone (C168)
#[tokio::test]
async fn note_scopes_from_the_command_line() -> anyhow::Result<()> {
    let cx = Cx::signing_in("note-scopes").await?;
    let repo = cx.ax.repo.clone();
    let password = cx.ax.dir.join("password");
    std::fs::write(&password, "correct horse battery\n")?;
    let password = password.to_str().expect("the case's dir is utf-8");
    // ada, the first user, logged in
    cx.reef(&repo, &["user", "add", "ada", "--password-file", password])
        .await?;
    cx.reef(
        &repo,
        &["login", "--user", "ada", "--password-file", password],
    )
    .await?;
    // a note of the plan's, one of the project's and one of her own
    let note = |name: &str, note_type: &str| {
        format!("---\nname: {name}\ntype: {note_type}\ndescription: About {name}\n---\nIt holds.\n")
    };
    let own = cx.yaml("own.md", &note("a-own", "gotcha"))?;
    let put = cx.reef(&repo, &["note", "put", &own]).await?;
    assert_eq!(put, "put note `a-own` at version 1\n");
    let shared = cx.yaml("shared.md", &note("b-shared", "recipe"))?;
    let put = cx
        .reef(&repo, &["note", "put", &shared, "--scope", "project"])
        .await?;
    assert_eq!(put, "put note `b-shared` at version 1 of the project\n");
    let mine = cx.yaml("mine.md", &note("c-mine", "feedback"))?;
    let put = cx
        .reef(&repo, &["note", "put", &mine, "--scope", "mine"])
        .await?;
    assert_eq!(put, "put note `c-mine` at version 1 of your own\n");
    // the plan reads all three, each wider one marked
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "gotcha\n  a-own: About a-own\nrecipe\n  b-shared: About b-shared (project)\nfeedback\n  c-mine: About c-mine (mine)\n"
    );
    // while a scope lists its own alone
    let cases = [
        ("plan", "gotcha\n  a-own: About a-own\n"),
        ("project", "recipe\n  b-shared: About b-shared (project)\n"),
        ("mine", "feedback\n  c-mine: About c-mine (mine)\n"),
    ];
    for (scope, listed) in cases {
        let ls = cx.reef(&repo, &["note", "ls", "--scope", scope]).await?;
        assert_eq!(ls, listed, "{scope}");
    }
    // a wider note got names its scope after its version
    let got = cx.reef(&repo, &["note", "get", "b-shared"]).await?;
    assert!(
        got.starts_with("---\n# version: 1\n# scope: project\nname: b-shared\n"),
        "{got}"
    );
    // so a put of it, with no flag, lands back in the project
    let edited = cx.yaml("shared2.md", &got.replace("It holds.", "It holds twice."))?;
    let put = cx.reef(&repo, &["note", "put", &edited]).await?;
    assert_eq!(put, "put note `b-shared` at version 2 of the project\n");
    // and a flag that says otherwise is refused
    let (_, error) = cx
        .failing(&repo, &["note", "put", &edited, "--scope", "mine"])
        .await?;
    assert!(
        error.contains("`--scope mine` names another scope"),
        "{error}"
    );
    // a removal with no flag takes out the plan's own, so it says where the note is
    let (_, error) = cx.failing(&repo, &["note", "rm", "b-shared"]).await?;
    assert!(
        error.contains("the one it reads is the project's, which `--scope project` names"),
        "{error}"
    );
    let (_, error) = cx
        .failing(&repo, &["note", "get", "c-mine", "--scope", "plan"])
        .await?;
    assert!(error.contains("the one it reads is yours"), "{error}");
    // its history is the project's note's own
    let log = cx
        .reef(&repo, &["note", "log", "b-shared", "--scope", "project"])
        .await?;
    assert_eq!(log.lines().count(), 2, "{log}");
    // an export writes the plan's own note alone
    let out = cx.reef(&repo, &["export", "book"]).await?;
    assert!(out.contains("and 1 note of `reef/central`"), "{out}");
    let notes: Vec<String> = std::fs::read_dir(repo.join("book/src/notes"))?
        .map(|entry| anyhow::Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<anyhow::Result<_>>()?;
    assert_eq!(notes, ["a-own.md"]);
    // and each wider note is taken out with its scope
    let rm = cx
        .reef(&repo, &["note", "rm", "b-shared", "--scope", "project"])
        .await?;
    assert_eq!(rm, "removed note `b-shared` of the project\n");
    let rm = cx
        .reef(&repo, &["note", "rm", "c-mine", "--scope", "mine"])
        .await?;
    assert_eq!(rm, "removed note `c-mine` of your own\n");
    let ls = cx.reef(&repo, &["note", "ls", "--scope", "mine"]).await?;
    assert_eq!(ls, "you keep no notes\n");
    Ok(())
}

/// `reef export` writes each note to `notes/<name>.md` with its frontmatter, which the book's
/// check leaves be, and `reef import` reads them back with nothing added: the same notes, and no
/// page for any (C167)
#[tokio::test]
async fn export_writes_notes_and_import_reads_them_back() -> anyhow::Result<()> {
    let cx = Cx::new("export-notes").await?;
    let repo = cx.ax.repo.clone();
    // a node, a page, and notes that link them and each other
    cx.put("c1.yml", &work("C1", &[])).await?;
    write_files(
        &repo,
        &[(
            "scratch/design.md",
            "# Design\n\n## Rows\n\nEach node a row.\n",
        )],
    )?;
    cx.reef(&repo, &["page", "put", "design.md", "scratch/design.md"])
        .await?;
    let notes = [
        (
            "trap.md",
            "---\nname: a-trap\ntype: gotcha\ndescription: A trap\nlinks:\n- node:C1\n- design.md#rows\n- note:b-run\n- src/lib.rs\npromote: true\n---\nIt bites.\n\nSee [the run](note:b-run).\n",
        ),
        (
            "run.md",
            "---\nname: b-run\ntype: recipe\ndescription: How to run it\nlinks:\n- note:a-trap\n---\nRun it.\n",
        ),
    ];
    // b-run first, then a-trap, then b-run again with its link back
    let run = cx.yaml(
        "run0.md",
        "---\nname: b-run\ntype: recipe\ndescription: How to run it\n---\nRun it.\n",
    )?;
    cx.reef(&repo, &["note", "put", &run]).await?;
    let trap = cx.yaml(notes[0].0, notes[0].1)?;
    cx.reef(&repo, &["note", "put", &trap]).await?;
    let got = cx.reef(&repo, &["note", "get", "b-run"]).await?;
    let linked = got.replace(
        "description: How to run it\n",
        "description: How to run it\nlinks:\n- note:a-trap\n",
    );
    let run = cx.yaml(notes[1].0, &linked)?;
    cx.reef(&repo, &["note", "put", &run]).await?;
    // exported, each note at its own path, its keys as frontmatter and its body after
    let out = cx.reef(&repo, &["export", "book"]).await?;
    assert!(
        out.starts_with("exported 1 node and 1 page and 2 notes of `reef/central` to book"),
        "{out}"
    );
    let src = repo.join("book/src");
    // a-trap links a repo path, so it keeps the commit it was put at, its path missing (C177)
    let head = git::run(&repo, &["rev-parse", "HEAD"])?;
    let stamped = notes[0].1.replace(
        "promote: true\n---\n",
        &format!(
            "promote: true\nwritten:\n  commit: {head}\n  paths:\n    src/lib.rs: null\n---\n"
        ),
    );
    assert_eq!(
        std::fs::read_to_string(src.join("notes/a-trap.md"))?,
        stamped
    );
    assert_eq!(
        std::fs::read_to_string(src.join("notes/b-run.md"))?,
        notes[1].1
    );
    // listed in no summary, and the book checks clean
    let summary = std::fs::read_to_string(src.join("SUMMARY.md"))?;
    assert!(!summary.contains("notes/"), "{summary}");
    let opened = reef::import::open_book(&repo.join("book"))?;
    let plan = Plan::load(&opened.src, &opened.config);
    assert!(plan.diags.is_empty(), "{}", plan.errors());
    // imported into a plan of its own, the same notes, and no page for any
    let out = cx
        .reef(&repo, &["import", "book", "--plan", "again"])
        .await?;
    assert!(
        out.starts_with("imported 1 node and 1 page and 2 notes from book into `reef/again`"),
        "{out}"
    );
    let again = PlanName::new("reef", "again")?;
    let read = |plan: PlanName| {
        let cx = &cx;
        async move {
            let notes = cx.ax.service.store().notes(&plan).await?;
            anyhow::Ok(
                notes
                    .into_iter()
                    .map(|stored| stored.note)
                    .collect::<Vec<_>>(),
            )
        }
    };
    assert_eq!(read(again.clone()).await?, read(cx.ax.plan.clone()).await?);
    let pages: Vec<String> = cx
        .ax
        .service
        .pages(&again)
        .await?
        .pages
        .into_iter()
        .map(|page| page.path)
        .collect();
    assert_eq!(pages, ["design.md"]);
    // an export over the book writes nothing it has, the project's two plans named by one
    let central = ["--plan", "central"];
    let with = |args: &[&'static str]| [args, &central[..]].concat();
    let out = cx
        .reef(&repo, &with(&["export", "book", "--replace"]))
        .await?;
    assert!(out.contains(": 0 files written, "), "{out}");
    // and once a note is gone, its file goes with it, and its link with it
    let got = cx.reef(&repo, &with(&["note", "get", "a-trap"])).await?;
    let unlinked = got
        .replace("- note:b-run\n", "")
        .replace("\n\nSee [the run](note:b-run).\n", "\n");
    let trap = cx.yaml("trap2.md", &unlinked)?;
    cx.reef(
        &repo,
        &[&with(&["note", "put"])[..], &[trap.as_str()]].concat(),
    )
    .await?;
    let got = cx.reef(&repo, &with(&["note", "get", "b-run"])).await?;
    let run = cx.yaml("run2.md", &got.replace("links:\n- note:a-trap\n", ""))?;
    cx.reef(
        &repo,
        &[&with(&["note", "put"])[..], &[run.as_str()]].concat(),
    )
    .await?;
    cx.reef(&repo, &with(&["note", "rm", "b-run"])).await?;
    let out = cx
        .reef(&repo, &with(&["export", "book", "--replace"]))
        .await?;
    assert!(out.contains("removed src/notes/b-run.md"), "{out}");
    assert!(!src.join("notes/b-run.md").exists());
    assert!(src.join("notes/a-trap.md").exists());
    Ok(())
}

/// `reef export` writes each of the project's notes the plan's text links, or a note it links
/// links in turn, beside the plan's own, its scope in a comment, and no other; `reef import`
/// leaves out each still as the project keeps it and takes one edited in the book as the plan's
/// own; an export over the book keeps them (C173)
#[tokio::test]
async fn export_writes_the_project_notes_its_plan_links() -> anyhow::Result<()> {
    let cx = Cx::new("export-project-notes").await?;
    let repo = cx.ax.repo.clone();
    cx.put("c1.yml", &work("C1", &[])).await?;
    // the project's notes: one the plan links, one that links in turn, and one no one links
    let wide = [
        (
            "deeper.md",
            "---\nname: deeper\ntype: finding\ndescription: What it found\n---\nIt found it.\n",
        ),
        (
            "shared.md",
            "---\nname: shared-run\ntype: recipe\ndescription: How to run it\nlinks:\n- note:deeper\n---\nRun it.\n",
        ),
        (
            "unlinked.md",
            "---\nname: unlinked\ntype: recipe\ndescription: Never linked\n---\nAlone.\n",
        ),
    ];
    for (file, text) in wide {
        let path = cx.yaml(file, text)?;
        cx.reef(&repo, &["note", "put", &path, "--scope", "project"])
            .await?;
    }
    // and the plan's own note linking the project's recipe from its body
    let trap = "---\nname: a-trap\ntype: gotcha\ndescription: A trap\n---\nSee [the run](note:shared-run).\n";
    let path = cx.yaml("trap.md", trap)?;
    cx.reef(&repo, &["note", "put", &path]).await?;
    // exported, the plan's own as written, the two linked of the project's naming their scope
    let out = cx.reef(&repo, &["export", "book"]).await?;
    assert!(out.contains(" and 3 notes of `reef/central`"), "{out}");
    let src = repo.join("book/src");
    assert_eq!(std::fs::read_to_string(src.join("notes/a-trap.md"))?, trap);
    for (file, text) in &wide[..2] {
        let name = text.lines().nth(1).unwrap().trim_start_matches("name: ");
        let written = std::fs::read_to_string(src.join(format!("notes/{name}.md")))?;
        let keys = text.strip_prefix("---\n").unwrap();
        assert_eq!(written, format!("---\n# scope: project\n{keys}"), "{file}");
    }
    assert!(!src.join("notes/unlinked.md").exists());
    // imported into a plan of its own, the project's left out, as it reads them anyway
    let out = cx
        .reef(&repo, &["import", "book", "--plan", "again"])
        .await?;
    assert!(
        out.contains(" and 1 note from book into `reef/again`")
            && out.contains("leaving out 2 notes the project keeps as the book has it"),
        "{out}"
    );
    let names = |plan: PlanName| {
        let cx = &cx;
        async move {
            let notes = cx.ax.service.store().notes(&plan).await?;
            anyhow::Ok(
                notes
                    .into_iter()
                    .map(|stored| stored.note.name)
                    .collect::<Vec<_>>(),
            )
        }
    };
    assert_eq!(names(PlanName::new("reef", "again")?).await?, ["a-trap"]);
    // one edited in the book becomes the plan's own
    let shared = src.join("notes/shared-run.md");
    let edited = std::fs::read_to_string(&shared)?.replace("Run it.", "Run it twice.");
    std::fs::write(&shared, edited)?;
    let out = cx
        .reef(&repo, &["import", "book", "--plan", "edited"])
        .await?;
    assert!(
        out.contains(" and 2 notes from book into `reef/edited`")
            && out.contains("leaving out 1 note the project keeps as the book has it"),
        "{out}"
    );
    assert_eq!(
        names(PlanName::new("reef", "edited")?).await?,
        ["a-trap", "shared-run"]
    );
    // and an export over the book writes the project's back, and removes neither
    let out = cx
        .reef(&repo, &["export", "book", "--replace", "--plan", "central"])
        .await?;
    assert!(out.contains(": 1 file written, "), "{out}");
    assert!(!out.contains("removed src/notes/"), "{out}");
    assert_eq!(
        std::fs::read_to_string(&shared)?,
        format!(
            "---\n# scope: project\n{}",
            wide[1].1.strip_prefix("---\n").unwrap()
        )
    );
    Ok(())
}

/// A book's attachments are put back by `reef import`, so a plan exported and imported again
/// keeps them, byte for byte, and loses those the book doesn't have (C133)
#[tokio::test]
async fn import_uploads_attachments() -> anyhow::Result<()> {
    let cx = Cx::new("import-attachments").await?;
    let repo = cx.ax.repo.clone();
    // a node with a cast, exported
    let node = cx.ax.plan.node("C1")?;
    cx.put("c1.yml", &work("C1", &[])).await?;
    let author = &reef_api::NOBODY;
    cx.ax
        .service
        .put_attachment(&node, "run.cast", common::api_cases::HELLO_CAST, author)
        .await?;
    cx.reef(&repo, &["export", "book"]).await?;
    // imported into a plan of its own, its cast with it
    let out = cx
        .reef(&repo, &["import", "book", "--plan", "again"])
        .await?;
    assert!(
        out.starts_with("imported 1 node and 1 attachment from book into `reef/again`"),
        "{out}"
    );
    let again = PlanName::new("reef", "again")?.node("C1")?;
    let (_, bytes) = cx
        .ax
        .service
        .attachment(&again, "run.cast")
        .await?
        .expect("it was imported");
    assert_eq!(bytes, common::api_cases::HELLO_CAST);
    // and one the plan has that the book doesn't is taken out by the next import
    cx.ax
        .service
        .put_attachment(&again, "extra.png", common::api_cases::PIXEL_PNG, author)
        .await?;
    cx.reef(&repo, &["import", "book", "--plan", "again", "--replace"])
        .await?;
    let names: Vec<String> = cx
        .ax
        .service
        .attachments(&again)
        .await?
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(names, ["run.cast"]);
    Ok(())
}

/// A plan with no problems says so, and one with a problem prints it and fails, and `next`
/// warns of it
#[tokio::test]
async fn check_fails_on_a_plan_with_a_problem() -> anyhow::Result<()> {
    let cx = Cx::new("check").await?;
    let repo = cx.ax.repo.clone();
    // a node whose doc is in the working tree, which leaves the plan whole
    std::fs::create_dir_all(repo.join("docs"))?;
    std::fs::write(repo.join("docs/a.md"), "# A\n\nThe design.\n")?;
    let linked = format!("{}docs: [docs/a.md]\n", work("C1", &[]));
    cx.put("c1.yml", &linked).await?;
    let checked = cx.reef(&repo, &["check"]).await?;
    assert_eq!(checked, "`reef/central` has no problems\n");
    // the doc's removal breaks it: check prints the problem, then fails naming the count
    std::fs::remove_file(repo.join("docs/a.md"))?;
    let (printed, error) = cx.failing(&repo, &["check"]).await?;
    assert_eq!(
        printed,
        "error: reef/central/C1: doc `docs/a.md` not found (looked for docs/a.md)\n"
    );
    assert_eq!(error, "`reef/central` has 1 problem");
    // and next still says what is ready, after a warning that the plan has a problem
    let next = cx.reef(&repo, &["next"]).await?;
    assert!(
        next.starts_with(
            "warning: `reef/central` has 1 problem; `reef check` lists them\nReady to start (1)"
        ),
        "{next}"
    );
    Ok(())
}

/// A queued entry that waits shows the needs it waits on, and next skips it for the queue's
/// ready entries until they are done
#[tokio::test]
async fn a_waiting_entry_shows_the_needs_it_waits_on() -> anyhow::Result<()> {
    let cx = Cx::new("queue-waits").await?;
    let repo = cx.ax.repo.clone();
    // A, B needing A, and C
    cx.put("a.yml", &work("A", &[])).await?;
    cx.put("b.yml", &work("B", &["A"])).await?;
    cx.put("c.yml", &work("C", &[])).await?;
    // B queued, then C at the top
    let added = cx.reef(&repo, &["queue", "add", "B"]).await?;
    assert_eq!(added, "`B` is queued 1 of 1\n");
    let added = cx.reef(&repo, &["queue", "add", "C", "--top"]).await?;
    assert_eq!(added, "`C` is queued 1 of 2\n");
    // the queue says C is ready, and B waits on A, each queued by the case's own user
    let ls = cx.reef(&repo, &["queue", "ls"]).await?;
    assert_eq!(
        ls,
        "1. C  ready    C Some work\n      queued by tester\n2. B  waiting  B Some work\n      \
         needs A (todo)\n      queued by tester\n"
    );
    // next takes C first, then A in plan order, and says it skipped B, and why
    let next = cx.reef(&repo, &["next"]).await?;
    assert_eq!(
        next,
        "Ready to start (2), queued first, then in plan order:\n  C  C Some work\n  A  A Some \
         work\n\nSkipped in the queue (1):\n  B  B Some work\n       needs A (todo)\n\n\
         Waiting (1):\n  B  B Some work\n       needs A (todo)\n"
    );
    // once A is done, B is ready, and next takes the queue in its order
    cx.reef(&repo, &["status", "A", "done"]).await?;
    let ls = cx.reef(&repo, &["queue", "ls"]).await?;
    assert_eq!(
        ls,
        "1. C  ready  C Some work\n      queued by tester\n2. B  ready  B Some work\n      queued \
         by tester\n"
    );
    let next = cx.reef(&repo, &["next"]).await?;
    assert_eq!(
        next,
        "Ready to start (2), queued first, then in plan order:\n  C  C Some work\n  B  B Some \
         work\n\nWaiting (0):\n  nothing\n"
    );
    // and an entry taken off is gone
    let off = cx.reef(&repo, &["queue", "rm", "C", "B"]).await?;
    assert_eq!(off, "took `C` off the queue\ntook `B` off the queue\n");
    let ls = cx.reef(&repo, &["queue", "ls"]).await?;
    assert_eq!(
        ls,
        "the queue of `reef` is empty: `reef queue add <ID>` queues a node\n"
    );
    Ok(())
}

/// next spans the project's plans, naming nodes in full, and `--plan` narrows it to one, leaving
/// the other plans' entries out, and each plan's queue is placed among its own entries alone
#[tokio::test]
async fn next_spans_the_projects_plans_and_plan_narrows_it() -> anyhow::Result<()> {
    let cx = Cx::new("queue-spans").await?;
    let repo = cx.ax.repo.clone();
    // a second plan, and a piece of work in each
    cx.reef(&repo, &["plan", "new", "other"]).await?;
    let a = cx.yaml("a.yml", &work("A", &[]))?;
    cx.reef(&repo, &["node", "put", &a, "--plan", "central"])
        .await?;
    let x = cx.yaml("x.yml", &work("X", &[]))?;
    cx.reef(&repo, &["node", "put", &x, "--plan", "other"])
        .await?;
    // X queued by its full name, which needs no plan picked
    let added = cx.reef(&repo, &["queue", "add", "reef/other/X"]).await?;
    assert_eq!(added, "`reef/other/X` is queued 1 of 1\n");
    // across both plans, X first, every node named in full
    let next = cx.reef(&repo, &["next"]).await?;
    assert_eq!(
        next,
        "Ready to start (2), queued first, then in plan order:\n  reef/other/X    X Some work\n  \
         reef/central/A  A Some work\n\nWaiting (0):\n  nothing\n"
    );
    let ls = cx.reef(&repo, &["queue", "ls"]).await?;
    assert_eq!(
        ls,
        "1. reef/other/X  ready  X Some work\n                 queued by tester\n"
    );
    // narrowed to central, as next of that plan alone was before the queue
    let next = cx.reef(&repo, &["next", "--plan", "central"]).await?;
    assert_eq!(
        next,
        "Ready to start (1), in plan order:\n  A  A Some work\n\nWaiting (0):\n  nothing\n"
    );
    // each plan's queue is its own: A goes at the top of `central`'s, which holds it alone
    let added = cx
        .reef(&repo, &["queue", "add", "A", "--plan", "central", "--top"])
        .await?;
    assert_eq!(added, "`A` is queued 1 of 1\n");
    let ls = cx
        .reef(&repo, &["queue", "ls", "--plan", "central"])
        .await?;
    assert_eq!(ls, "1. A  ready  A Some work\n      queued by tester\n");
    // and a place beside another plan's entry is refused, saying why
    let (_, error) = cx
        .failing(
            &repo,
            &[
                "queue",
                "add",
                "A",
                "--plan",
                "central",
                "--before",
                "reef/other/X",
            ],
        )
        .await?;
    assert!(error.contains("among its own entries"), "{error}");
    Ok(())
}

/// Each queue command says what it refuses and how to see what is queued
#[tokio::test]
async fn queue_commands_say_what_they_refuse() -> anyhow::Result<()> {
    let cx = Cx::new("queue-refuses").await?;
    let repo = cx.ax.repo.clone();
    cx.put("a.yml", &work("A", &[])).await?;
    // a move of a node not queued, or one beside a node not queued
    let (_, error) = cx.failing(&repo, &["queue", "move", "A", "--top"]).await?;
    assert_eq!(error, "`A` isn't queued: `reef queue ls` lists what is");
    let (_, error) = cx
        .failing(&repo, &["queue", "add", "A", "--before", "B"])
        .await?;
    assert_eq!(error, "`B` isn't queued: `reef queue ls` lists what is");
    // a move that says nowhere, and a removal of a node not queued
    let (_, error) = cx.failing(&repo, &["queue", "move", "A"]).await?;
    assert!(error.contains("needs where to"), "{error}");
    let (_, error) = cx.failing(&repo, &["queue", "rm", "A"]).await?;
    assert_eq!(error, "`A` isn't queued: `reef queue ls` lists what is");
    // a node not in its plan, and one of another project
    let (_, error) = cx.failing(&repo, &["queue", "add", "nope"]).await?;
    assert_eq!(error, "node `reef/central/nope` is not in its plan");
    let (_, error) = cx.failing(&repo, &["queue", "add", "app/main/A"]).await?;
    assert!(error.contains("not of project `reef`"), "{error}");
    // and nothing was queued
    let ls = cx.reef(&repo, &["queue", "ls"]).await?;
    assert!(ls.starts_with("the queue of `reef` is empty"), "{ls}");
    Ok(())
}

/// The keys of a node in the viewer's payload that say where it was written, which a book's
/// nodes and a stored plan's give differently
const PROVENANCE: [&str; 5] = ["source", "line", "name", "inline", "page"];

/// Copies a directory's files and directories into another, making it
///
/// # Arguments
///
/// * `from` - The directory to copy
/// * `to` - Where to copy it to
fn copy_dir(from: &Path, to: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        // each directory copied in turn, each file as it is
        if path.is_dir() {
            copy_dir(&path, &to.join(entry.file_name()))?;
        } else {
            std::fs::copy(&path, to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// Writes files under a directory, making the directories each is in
///
/// # Arguments
///
/// * `dir` - The directory to write them under
/// * `files` - Each file's path under it, and its text
fn write_files(dir: &Path, files: &[(&str, &str)]) -> anyhow::Result<()> {
    for (path, text) in files {
        let path = dir.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text)?;
    }
    Ok(())
}

/// Where a book's links are served once it is imported
struct Served<'a> {
    /// Where the service serves its plan's docs
    docs: &'a str,
    /// Where the service serves its plan's attachments
    attachments: &'a str,
    /// The book's `src`, from the repo's root
    prefix: &'a str,
    /// The book's pages and its notes' files, by their paths from its `src`, which the plan
    /// serves at the same paths
    pages: &'a HashSet<String>,
    /// The id of the node heading each of the book's node files, by the file's path from its
    /// `src`
    nodes: &'a HashMap<String, String>,
}

/// Text with each link a book's payload writes from its root made to lead where the service's
/// payload links lead: under its plan's docs, to the plan's page if the link names one of the
/// book's pages or notes, to its node's box if it is a markdown link into a node's file, and
/// from the repo's root otherwise
///
/// A link is a field that starts with the root, or an `href` or `src` that does. The root named
/// anywhere else is prose, such as a node's text quoting it, which the service swaps for its
/// docs' path as it is. A doc link is a field of its own, and leads to the file it reads. Every
/// attachment's placeholder, in a link or in prose, is swapped for where the service serves
/// its plan's attachments, as the service swaps it.
///
/// # Arguments
///
/// * `text` - The text the links are in
/// * `book` - Where the book's links are served
fn served(text: &str, book: &Served) -> String {
    // each attachment under where the service serves them, wherever it sits
    let text = text.replace(ATTACHED, book.attachments);
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find(ROOT) {
        // the text before the link, then the link's path from where the service serves it
        out.push_str(&rest[..at]);
        let link = out.is_empty() || out.ends_with("href=\"") || out.ends_with("src=\"");
        let after = &rest[at + ROOT.len()..];
        let end = after
            .find(['"', '\'', '#', '<', '>', ' ', '\n', ')'])
            .unwrap_or(after.len());
        let path = &after[..end];
        // a markdown link into a node's file is one to its node's box, at no heading
        let node = paths::md_of(path)
            .iter()
            .find_map(|md| book.nodes.get(md.as_str()));
        if let Some(id) = node.filter(|_| out.ends_with("href=\"")) {
            out.push_str(&format!("javascript:void 0\" data-goto=\"{id}"));
            let rest_of = &after[end..];
            rest = rest_of.find('"').map_or(rest_of, |at| &rest_of[at..]);
            continue;
        }
        out.push_str(book.docs);
        // a page at the same path, else the repo's file
        let page = paths::md_of(path).iter().any(|md| book.pages.contains(md));
        match link && !page {
            true => out.push_str(&paths::join(book.prefix, path)),
            false => out.push_str(path),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// A payload as JSON, without where each node was written, and with a book's links made to
/// lead where the service's do
///
/// # Arguments
///
/// * `payload` - The viewer's payload
/// * `book` - Where a book's links are served, for a book's payload
fn comparable(payload: Payload, book: Option<&Served>) -> anyhow::Result<Value> {
    /// Each string in a value with its book links served, as `served` makes them
    ///
    /// # Arguments
    ///
    /// * `value` - The value to change
    /// * `book` - Where the book's links are served
    fn serve_all(value: &mut Value, book: &Served) {
        match value {
            Value::String(text) => *text = served(text, book),
            Value::Array(items) => items.iter_mut().for_each(|item| serve_all(item, book)),
            Value::Object(map) => map.values_mut().for_each(|item| serve_all(item, book)),
            _ => {}
        }
    }
    let mut json = serde_json::to_value(payload)?;
    // where each node was written is left out
    for node in json["nodes"].as_array_mut().into_iter().flatten() {
        let node = node.as_object_mut().expect("a node is an object");
        PROVENANCE.iter().for_each(|key| {
            node.remove(*key);
        });
    }
    // and a book's links are served as the service's are
    if let Some(book) = book {
        serve_all(&mut json, book);
    }
    Ok(json)
}

/// Checks that the plan a book was imported into draws as mdbook-reef draws the book, apart
/// from where each node was written, naming the first node that doesn't
///
/// # Arguments
///
/// * `cx` - The case, whose plan the book was imported into
/// * `book` - The book's directory
/// * `prefix` - The book's `src`, from the repo's root
async fn draws_as_the_book(cx: &Cx, book: &Path, prefix: &str) -> anyhow::Result<()> {
    // the book's payload, as mdbook-reef builds it from its files
    let opened = reef::import::open_book(book)?;
    let plan = Plan::load(&opened.src, &opened.config);
    anyhow::ensure!(
        plan.diags.is_empty(),
        "the book has problems:\n{}",
        plan.errors()
    );
    let docs = reef_api::paths::docs(&cx.ax.plan);
    let attachments = reef_api::paths::attachments(&cx.ax.plan);
    let (files, _) = read_nodes(&opened.src, &opened.config.roots);
    // the book's pages, and each note's file, which the plan serves at the same path as a page
    let mut pages: HashSet<String> = reef::import::pages_of(&opened.src, &files)?
        .into_iter()
        .collect();
    pages.extend(
        book_notes(&opened.src)
            .0
            .iter()
            .map(|note| note_path(&note.name)),
    );
    let nodes: HashMap<String, String> = files
        .iter()
        .map(|file| (file.rel.clone(), file.spec.id.clone()))
        .collect();
    let book = Served {
        docs: &docs,
        attachments: &attachments,
        prefix,
        pages: &pages,
        nodes: &nodes,
    };
    let from_book = comparable(plan.payload(&HashSet::new()), Some(&book))?;
    // and the plan's, as the service serves it
    let stored = comparable(cx.ax.service.payload(&cx.ax.plan).await?, None)?;
    // the same nodes in the same order, each the same, or the first that differs named
    let ids = |json: &Value| -> Vec<String> {
        json["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|node| node["id"].as_str().unwrap_or_default().to_string())
            .collect()
    };
    assert_eq!(ids(&from_book), ids(&stored));
    for (book_node, stored_node) in from_book["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(stored["nodes"].as_array().into_iter().flatten())
    {
        assert_eq!(book_node, stored_node, "node `{}` differs", book_node["id"]);
    }
    Ok(())
}

/// The example book imported into a plan draws as mdbook-reef draws the book, apart from where
/// each node was written
#[tokio::test]
async fn imported_book_draws_as_mdbook_does() -> anyhow::Result<()> {
    let cx = Cx::new("import-example").await?;
    // the example book, copied into the `reef` project's repo
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../example-book");
    let book = cx.ax.repo.join("example-book");
    copy_dir(&example.join("src"), &book.join("src"))?;
    std::fs::copy(example.join("book.toml"), book.join("book.toml"))?;
    // imported into the project's only plan, from the repo's root
    let out = cx.reef(&cx.ax.repo, &["import", "example-book"]).await?;
    assert!(
        out.starts_with(
            "imported 202 nodes and 100 pages from example-book into `reef/central` at revision "
        ),
        "{out}"
    );
    // its nodes check as the book's do, and draw as the book's do
    let checked = cx.reef(&cx.ax.repo, &["check"]).await?;
    assert_eq!(checked, "`reef/central` has no problems\n");
    draws_as_the_book(&cx, &book, "example-book/src").await
}

/// A synthetic book whose nodes link every way a node can, from its body, its description, its
/// design choices, its measurements' note and its criteria, inline, by reference, to a heading
/// of its own file and out of the book into the repo, and whose page links to a page, to a
/// node's file, out of the book, to a heading of its own, and names a page in a fence
const LINKED_BOOK: [(&str, &str); 6] = [
    ("README.md", "# The repo\n\n## Setup\n\nSet it up.\n"),
    (
        "book/book.toml",
        "[book]\nsrc = \"src\"\n\n[preprocessor.reef]\n",
    ),
    (
        "book/src/design.md",
        "# Design\n\n## Rows\n\nEach node a row: [notes](plan/notes.md), [g](plan/g.md#x), \
         [setup](../../README.md#setup), [rows](#rows).\n\n```reef\npage = \"plan/notes.md\"\n```\n",
    ),
    (
        "book/src/plan/a.md",
        "---\nid: a\ntitle: a Some work\ngroup: g\ndocs: [../design.md]\n\
         description: { why: Without a., what: With a. }\n---\nSee [g](g.md) and [rows](../design.md#rows).\n",
    ),
    (
        "book/src/plan/g.md",
        "---\nid: g\ntitle: g The group\ndocs: [../design.md#rows]\nnodes:\n  - id: m\n    \
         body: \"# M heading\\n\\nSee [the repo](../../../README.md#setup) and [rows][r].\\n\\n[r]: ../design.md#rows\\n\"\n    \
         description:\n      why: \"Without [rows](../design.md#rows), slow.\"\n      what: \"Fast, see [x](#x).\"\n      \
         details: \"![a picture](../picture.png)\"\n    decisions: [\"[the design](../design.md)\"]\n    \
         performance:\n      note: \"Measured as [rows](../design.md#rows) says.\"\n      metrics: [{ name: n, before: 2, after: 1 }]\n    \
         acceptance:\n      - unit: \"Works as [the design](../design.md) says\"\n---\n\
         # G\n\n## X\n\nThe group: [rows](../design.md#rows), [its own](#x), [the repo](../../../README.md), <a@b.org>.\n",
    ),
    ("book/src/plan/notes.md", "# Notes\n\nA doc, not a node.\n"),
];

/// Every link a book's node writes leads where it did once the book is imported, and a member's
/// body stays in its spec
#[tokio::test]
async fn import_rebases_every_link() -> anyhow::Result<()> {
    let cx = Cx::new("import-links").await?;
    write_files(&cx.ax.repo, &LINKED_BOOK)?;
    // imported from the book's own directory, which picks its project
    let out = cx.reef(&cx.ax.repo.join("book"), &["import"]).await?;
    assert!(
        out.starts_with("imported 3 nodes and 2 pages from . into `reef/central`"),
        "{out}"
    );
    draws_as_the_book(&cx, &cx.ax.repo.join("book"), "book/src").await?;
    // the links lead from the repo's root, out of the book where it was left, a README to
    // the index mdbook writes for it
    let payload = cx.ax.service.payload(&cx.ax.plan).await?;
    let docs = reef_api::paths::docs(&cx.ax.plan);
    let g = payload
        .nodes
        .iter()
        .find(|node| node.id == "g")
        .expect("g is drawn");
    assert!(
        g.html.contains(&format!("href=\"{docs}index.html\"")),
        "{}",
        g.html
    );
    assert!(
        g.html
            .contains(r#"<a href="javascript:void 0" data-goto="g">its own</a>"#),
        "{}",
        g.html
    );
    assert!(g.html.contains("href=\"mailto:a@b.org\""), "{}", g.html);
    // a link into a node's file names the node, the heading it named kept for an export
    let a = cx
        .ax
        .service
        .get(&cx.ax.plan, "a")
        .await?
        .expect("a is stored");
    assert!(a.body.starts_with("See [g](node:g) and "), "{}", a.body);
    let g_body = cx
        .ax
        .service
        .get(&cx.ax.plan, "g")
        .await?
        .expect("g is stored");
    assert!(
        g_body.body.contains("[its own](node:g#x)"),
        "{}",
        g_body.body
    );
    // the member keeps its body in its spec, its row's is empty, and it is titled by its id
    let m = cx
        .ax
        .service
        .get(&cx.ax.plan, "m")
        .await?
        .expect("m is stored");
    assert!(
        m.spec
            .body
            .as_deref()
            .is_some_and(|body| body.starts_with("# M heading")),
        "{m:?}"
    );
    assert_eq!(m.body, "");
    let drawn = payload
        .nodes
        .iter()
        .find(|node| node.id == "m")
        .expect("m is drawn");
    assert_eq!(drawn.title, "m");
    // its stored links are written from the repo's root, over which the book's pages lie
    assert_eq!(
        m.spec.description.as_ref().and_then(|d| d.why.as_deref()),
        Some("Without [rows](design.md#rows), slow.")
    );
    assert_eq!(m.spec.docs, Vec::<String>::new());
    let g_stored = cx
        .ax
        .service
        .get(&cx.ax.plan, "g")
        .await?
        .expect("g is stored");
    assert_eq!(g_stored.spec.docs, ["design.md#rows"]);
    // the book's pages are the plan's, at their paths from its `src`
    let pages = cx.ax.service.pages(&cx.ax.plan).await?.pages;
    let paths: Vec<&str> = pages.iter().map(|page| page.path.as_str()).collect();
    assert_eq!(paths, ["design.md", "plan/notes.md"]);
    // a page's links to pages and its own headings are as written, its fence too, and its
    // others lead to the repo's files from where it is
    assert_eq!(
        pages[0].text,
        "# Design\n\n## Rows\n\nEach node a row: [notes](plan/notes.md), [g](node:g#x), \
         [setup](README.md#setup), [rows](#rows).\n\n```reef\npage = \"plan/notes.md\"\n```\n"
    );
    // and served, they lead where they did: the page, the node's box, and the repo's README
    let page = cx
        .ax
        .service
        .doc_page(&cx.ax.plan, "design.html", None)
        .await?
        .expect("the page is served");
    for href in [
        format!("href=\"{docs}plan/notes.html\""),
        r#"href="javascript:void 0" data-goto="g""#.to_string(),
        format!("href=\"{docs}index.html#setup\""),
        format!("href=\"{docs}design.html#rows\""),
    ] {
        assert!(page.contains(&href), "{href} isn't in {page}");
    }
    Ok(())
}

/// An import refuses a plan that has nodes unless told to replace them, a book that names its
/// own sections, a book with a problem and an id a plan can't name, writing nothing
#[tokio::test]
async fn import_refuses() -> anyhow::Result<()> {
    let cx = Cx::new("import-refuses").await?;
    let repo = cx.ax.repo.clone();
    let node = |id: &str, extra: &str| {
        format!(
            "---\nid: \"{id}\"\ntitle: {id} Some work\n{extra}description: {{ why: W, what: X }}\n---\n"
        )
    };
    write_files(
        &repo,
        &[
            ("book/book.toml", "[preprocessor.reef]\n"),
            ("book/src/plan/a.md", &node("a", "")),
        ],
    )?;
    // a first import into the empty plan, then a second only with `--replace`
    cx.reef(&repo, &["import", "book"]).await?;
    let (_, error) = cx.failing(&repo, &["import", "book"]).await?;
    assert_eq!(
        error,
        "`reef/central` has 1 node, which an import replaces: pass `--replace` to replace them"
    );
    let out = cx.reef(&repo, &["import", "book", "--replace"]).await?;
    assert!(out.starts_with("imported 1 node from book"), "{out}");
    let revision = cx.ax.service.list(&cx.ax.plan).await?.revision;
    // a book briefed from sections of its own
    write_files(
        &repo,
        &[
            (
                "own/book.toml",
                "[preprocessor.reef]\nwhy-sections = [\"Why\"]\n",
            ),
            ("own/src/a.md", &node("a", "")),
        ],
    )?;
    let (_, error) = cx.failing(&repo, &["import", "own", "--replace"]).await?;
    assert!(error.contains("names its own doc sections"), "{error}");
    // a book with a problem says it at its file and line
    write_files(
        &repo,
        &[
            ("broken/book.toml", "[preprocessor.reef]\n"),
            ("broken/src/a.md", &node("a", "docs: [missing.md]\n")),
        ],
    )?;
    let (_, error) = cx
        .failing(&repo, &["import", "broken", "--replace"])
        .await?;
    assert!(
        error.starts_with("broken has 1 problem, so nothing was imported:"),
        "{error}"
    );
    assert!(
        error.contains("a.md:") && error.contains("missing.md"),
        "{error}"
    );
    // an id a plan can't name
    write_files(
        &repo,
        &[
            ("slash/book.toml", "[preprocessor.reef]\n"),
            ("slash/src/a.md", &node("a/b", "")),
        ],
    )?;
    let (_, error) = cx.failing(&repo, &["import", "slash", "--replace"]).await?;
    assert!(
        error.starts_with("a.md: `a/b` can't be a node of `reef/central`"),
        "{error}"
    );
    // a link to a repo file a page of the book would hide
    write_files(
        &repo,
        &[
            ("README.md", "# The repo\n"),
            ("shadow/book.toml", "[preprocessor.reef]\n"),
            ("shadow/src/a.md", &node("a", "docs: [README.md]\n")),
            ("shadow/src/README.md", "# The book's own\n"),
            (
                "shadow/src/b.md",
                &format!("{}[the repo](../../README.md)\n", node("b", "")),
            ),
        ],
    )?;
    let (_, error) = cx
        .failing(&repo, &["import", "shadow", "--replace"])
        .await?;
    assert_eq!(
        error,
        "b.md: the link `../../README.md` leads to the repo's `README.md`, which the book's page \
         at that path would hide once imported"
    );
    // a node file outside the book's roots, which would be kept as a page a book reads as a node
    write_files(
        &repo,
        &[
            (
                "rooted/book.toml",
                "[preprocessor.reef]\nroots = [\"plan\"]\n",
            ),
            ("rooted/src/plan/a.md", &node("a", "")),
            ("rooted/src/notes.md", &node("n", "")),
        ],
    )?;
    let (_, error) = cx
        .failing(&repo, &["import", "rooted", "--replace"])
        .await?;
    assert!(
        error.starts_with("notes.md has a node's frontmatter, an `id`, but is outside"),
        "{error}"
    );
    // and none of them wrote anything
    assert_eq!(cx.ax.service.list(&cx.ax.plan).await?.revision, revision);
    // a plan with pages and no nodes is replaced only when asked too
    cx.reef(&repo, &["plan", "new", "paged"]).await?;
    write_files(&repo, &[("plan.md", "# Plan\n")])?;
    cx.reef(
        &repo,
        &["page", "put", "plan.md", "plan.md", "--plan", "paged"],
    )
    .await?;
    let (_, error) = cx
        .failing(&repo, &["import", "book", "--plan", "paged"])
        .await?;
    assert_eq!(
        error,
        "`reef/paged` has 0 nodes and 1 page, which an import replaces: pass `--replace` to \
         replace them"
    );
    Ok(())
}

/// Copies the example book's `book.toml` and `src` into a directory
///
/// # Arguments
///
/// * `to` - The directory to copy it to
fn example_book(to: &Path) -> anyhow::Result<()> {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../example-book");
    copy_dir(&example.join("src"), &to.join("src"))?;
    std::fs::copy(example.join("book.toml"), to.join("book.toml"))?;
    Ok(())
}

/// Every file under a directory, by its path from it, with its bytes, since a book's
/// attachments aren't text
///
/// # Arguments
///
/// * `dir` - The directory to read
fn read_tree(dir: &Path) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in std::fs::read_dir(&next)? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(dir)?.to_string_lossy().to_string();
                out.push((rel, std::fs::read(&path)?));
            }
        }
    }
    // in an order that doesn't hang on the order they were read in
    out.sort();
    Ok(out)
}

/// Checks that two plans hold the same nodes, each with its spec and body, and in the same
/// places if asked, and the same pages
///
/// # Arguments
///
/// * `cx` - The case, whose service holds both plans
/// * `a` - One plan
/// * `b` - The other
/// * `placed` - Whether each node must have the same place in the written order too
async fn same_plans(cx: &Cx, a: &PlanName, b: &PlanName, placed: bool) -> anyhow::Result<()> {
    let mut first = cx.ax.service.list(a).await?.nodes;
    let mut second = cx.ax.service.list(b).await?.nodes;
    // by id, if their places may differ
    if !placed {
        first.sort_by(|x, y| x.spec.id.cmp(&y.spec.id));
        second.sort_by(|x, y| x.spec.id.cmp(&y.spec.id));
    }
    // each node its spec, its body and its place, if asked
    assert_eq!(first.len(), second.len());
    for (x, y) in first.iter().zip(&second) {
        assert_eq!(
            (&x.spec, &x.body),
            (&y.spec, &y.body),
            "`{}` differs",
            x.spec.id
        );
        if placed {
            assert_eq!(x.order, y.order, "`{}` moved", x.spec.id);
        }
    }
    // and each page
    let pages = |pages: Vec<reef_api::StoredPage>| -> Vec<(String, String)> {
        pages
            .into_iter()
            .map(|page| (page.path, page.text))
            .collect()
    };
    let first = cx.ax.service.pages(a).await?.pages;
    let second = cx.ax.service.pages(b).await?.pages;
    assert_eq!(pages(first), pages(second));
    Ok(())
}

/// A plan exported to a book and imported again gives the same specs, bodies and order, and
/// the book exports again to the same files
#[tokio::test]
async fn export_then_import_gives_equal_specs() -> anyhow::Result<()> {
    let cx = Cx::new("export-round-trip").await?;
    let repo = cx.ax.repo.clone();
    // the example book, imported
    example_book(&repo.join("example-book"))?;
    cx.reef(&repo, &["import", "example-book"]).await?;
    // exported to a new book in the repo, a file for each of the book's node files
    let out = cx
        .reef(&repo, &["export", "out", "--plan", "central"])
        .await?;
    assert!(
        out.starts_with("exported 202 nodes and 100 pages of `reef/central` to out in 112 files:"),
        "{out}"
    );
    // which mdbook-reef finds no problems in
    let opened = reef::import::open_book(&repo.join("out"))?;
    let plan = Plan::load(&opened.src, &opened.config);
    assert!(plan.diags.is_empty(), "{}", plan.errors());
    // imported again, into a plan of its own, each node and page as the first import wrote it
    cx.reef(&repo, &["import", "out", "--plan", "again"])
        .await?;
    let again = PlanName::new("reef", "again")?;
    same_plans(&cx, &cx.ax.plan, &again, true).await?;
    assert_eq!(cx.ax.service.pages(&again).await?.pages.len(), 100);
    // the summary lists each page after the node files
    let summary = std::fs::read_to_string(repo.join("out/src/SUMMARY.md"))?;
    assert!(
        summary.contains("\n# Pages\n\n- [") && summary.contains("](plan.md)\n"),
        "{summary}"
    );
    // and exported again, it writes the same files, titled by its own plan
    cx.reef(&repo, &["export", "out2", "--plan", "again"])
        .await?;
    let retitled: Vec<(String, Vec<u8>)> = read_tree(&repo.join("out"))?
        .into_iter()
        .map(|(path, bytes)| {
            let text = String::from_utf8_lossy(&bytes);
            (
                path,
                text.replace("reef/central", "reef/again").into_bytes(),
            )
        })
        .collect();
    assert_eq!(retitled, read_tree(&repo.join("out2"))?);
    Ok(())
}

/// A plan's registers are exported as pages its summary lists last, each a fence that
/// mdbook-reef reads and draws from the book's plan, which import leaves out; exported over the
/// book they are kept as written, and a kind gone takes its register with it (C148)
#[tokio::test]
async fn export_writes_the_registers_its_summary_lists() -> anyhow::Result<()> {
    let cx = Cx::new("export-registers").await?;
    let repo = cx.ax.repo.clone();
    // a generic root, a feature done, a feature open and an issue
    let kinded = |id: &str, kind: &str| {
        work(id, &[]).replace(
            &format!("title: {id} Some work\n"),
            &format!("kind: {kind}\ntitle: Work {id}\n"),
        )
    };
    cx.put("r.yml", &work("R", &[])).await?;
    cx.put(
        "c2.yml",
        &format!("{}status: done\n", kinded("C2", "feature")),
    )
    .await?;
    cx.put("c4.yml", &kinded("C4", "feature")).await?;
    cx.put("c7.yml", &kinded("C7", "issue")).await?;
    // exported, each register is its fence under its title, listed last in the kinds' order
    cx.reef(&repo, &["export", "out"]).await?;
    let src = repo.join("out/src");
    let features = std::fs::read_to_string(src.join("registers/feature.md"))?;
    assert_eq!(
        features,
        "# Features\n\n```reef\nregister = \"feature\"\n```\n"
    );
    assert!(src.join("registers/issue.md").is_file());
    let summary = std::fs::read_to_string(src.join("SUMMARY.md"))?;
    assert!(
        summary.ends_with(
            "\n# Registers\n\n- [Features](registers/feature.md)\n- [Issues](registers/issue.md)\n"
        ),
        "{summary}"
    );
    // the book's plan has no problems, and its fence draws the features from it
    let opened = reef::import::open_book(&repo.join("out"))?;
    let plan = Plan::load(&opened.src, &opened.config);
    assert!(plan.diags.is_empty(), "{}", plan.errors());
    let fence = features
        .split("```reef\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .unwrap_or_default();
    let Ok(reef_render::registers::FenceSpec::Register(kind)) =
        reef_render::registers::read_fence(fence)
    else {
        panic!("a register fence: {fence}");
    };
    let drawn = reef_render::registers::html(&plan.graph, &kind, &|_| None);
    assert!(
        drawn.contains(">Work C2<") && drawn.contains(">Work C4<"),
        "{drawn}"
    );
    assert!(!drawn.contains("Work C7"), "{drawn}");
    // imported, it is the same plan, its registers no pages of it
    cx.reef(&repo, &["import", "out", "--plan", "again"])
        .await?;
    let again = PlanName::new("reef", "again")?;
    same_plans(&cx, &cx.ax.plan, &again, true).await?;
    assert!(cx.ax.service.pages(&again).await?.pages.is_empty());
    // exported over the book, it is written as it is
    let central = ["--plan", "central"];
    let replace = ["export", "out", "--replace"];
    let out = cx.reef(&repo, &[&replace[..], &central].concat()).await?;
    assert!(out.contains(": 0 files written, "), "{out}");
    // the issue made a feature, the issues' register goes, and its line with it
    let got = cx
        .reef(&repo, &["node", "get", "C7", "--plan", "central"])
        .await?;
    let file = cx.yaml("c7.yml", &got.replace("kind: issue", "kind: feature"))?;
    cx.reef(&repo, &["node", "put", &file, "--plan", "central"])
        .await?;
    let out = cx.reef(&repo, &[&replace[..], &central].concat()).await?;
    assert!(out.contains("removed src/registers/issue.md"), "{out}");
    assert!(!src.join("registers/issue.md").exists());
    let summary = std::fs::read_to_string(src.join("SUMMARY.md"))?;
    assert!(
        summary.ends_with("\n# Registers\n\n- [Features](registers/feature.md)\n"),
        "{summary}"
    );
    Ok(())
}

/// An export refuses a directory that holds anything, and one outside the project's repo,
/// leaving no directory it made behind
#[tokio::test]
async fn export_refuses() -> anyhow::Result<()> {
    let cx = Cx::new("export-refuses").await?;
    let repo = cx.ax.repo.clone();
    cx.put("a.yml", &work("A", &[])).await?;
    // a directory with anything in it
    write_files(&repo, &[("full/notes.md", "# Notes\n")])?;
    let (_, error) = cx.failing(&repo, &["export", "full"]).await?;
    assert_eq!(
        error,
        "full isn't empty: export writes a new book, or over a reef book with `--replace`"
    );
    // a directory outside the project's repo, which the export takes away again
    let (_, error) = cx
        .failing(&repo, &["export", "../outside", "--project", "reef"])
        .await?;
    assert!(error.contains("is not in project `reef`'s repo"), "{error}");
    assert!(!cx.ax.dir.join("outside").exists());
    // a page at the path a node's file is written to
    write_files(&repo, &[("clash.md", "# Clash\n")])?;
    cx.reef(&repo, &["page", "put", "001-a.md", "clash.md"])
        .await?;
    let (_, error) = cx.failing(&repo, &["export", "clash"]).await?;
    assert_eq!(
        error,
        "page `001-a.md` has the name the file of node `A` is written to: move the page"
    );
    assert!(!repo.join("clash").exists());
    cx.reef(&repo, &["page", "rm", "001-a.md"]).await?;
    // and the plan exports where it may
    let out = cx.reef(&repo, &["export", "book"]).await?;
    assert!(
        out.starts_with("exported 1 node of `reef/central` to book in 1 file:"),
        "{out}"
    );
    Ok(())
}

/// `--scope project` puts, lists, gets, logs and takes out a project's own pages, which every
/// plan reads under its own: a project's page got names its scope so a put of it lands back
/// there, and a plan's page put over one says it hides it (C169)
#[tokio::test]
async fn page_scopes_from_the_command_line() -> anyhow::Result<()> {
    let cx = Cx::new("page-scopes").await?;
    let repo = cx.ax.repo.clone();
    // a page of the project's, and one of the plan's own
    write_files(
        &repo,
        &[
            ("scratch/k.md", "# Knowledge\n\n## Rows\n\nShared.\n"),
            ("scratch/own.md", "# Own\n"),
        ],
    )?;
    let put = cx
        .reef(
            &repo,
            &[
                "page",
                "put",
                "design/k.md",
                "scratch/k.md",
                "--scope",
                "project",
            ],
        )
        .await?;
    assert_eq!(put, "put page `design/k.md` at version 1 of the project\n");
    let put = cx
        .reef(&repo, &["page", "put", "own.md", "scratch/own.md"])
        .await?;
    assert_eq!(put, "put page `own.md` at version 1\n");
    // the plan sees both, the project's marked, while a scope lists its own alone
    let ls = cx.reef(&repo, &["page", "ls"]).await?;
    assert_eq!(ls, "design/k.md (version 1, project)\nown.md (version 1)\n");
    let cases = [
        ("plan", "own.md (version 1)\n"),
        ("project", "design/k.md (version 1)\n"),
    ];
    for (scope, listed) in cases {
        let ls = cx.reef(&repo, &["page", "ls", "--scope", scope]).await?;
        assert_eq!(ls, listed, "{scope}");
    }
    // the project's page got names its scope after its version
    let got = cx.reef(&repo, &["page", "get", "design/k.md"]).await?;
    assert_eq!(
        got,
        "<!-- version: 1 -->\n<!-- scope: project -->\n# Knowledge\n\n## Rows\n\nShared.\n"
    );
    // so a put of it, with no flag, lands back in the project, without the scope's line
    write_files(&repo, &[("scratch/k2.md", &format!("{got}\nMore.\n"))])?;
    let put = cx
        .reef(&repo, &["page", "put", "design/k.md", "scratch/k2.md"])
        .await?;
    assert_eq!(put, "put page `design/k.md` at version 2 of the project\n");
    let got = cx
        .reef(&repo, &["page", "get", "design/k.md", "--scope", "project"])
        .await?;
    assert_eq!(
        got,
        "<!-- version: 2 -->\n<!-- scope: project -->\n# Knowledge\n\n## Rows\n\nShared.\n\nMore.\n"
    );
    // and `--scope plan` over it forks it into the plan, refused as stale for a version the
    // project's page has moved on from (C174)
    let (_, error) = cx
        .failing(
            &repo,
            &[
                "page",
                "put",
                "design/k.md",
                "scratch/k2.md",
                "--scope",
                "plan",
            ],
        )
        .await?;
    assert!(
        error.contains("page `design/k.md` of `reef/central` is not as it was read"),
        "{error}"
    );
    // a removal with no flag takes out the plan's own, so it says where the page is
    let (_, error) = cx.failing(&repo, &["page", "rm", "design/k.md"]).await?;
    assert!(
        error.contains("the one it reads is the project's, which `--scope project` names"),
        "{error}"
    );
    // a node links its heading, so the project can't take that out
    let linked =
        "id: A\ntitle: A Some work\ndocs: [design/k.md#rows]\ndescription: { why: W, what: X }\n";
    cx.put("a.yml", linked).await?;
    let (_, error) = cx
        .failing(&repo, &["page", "rm", "design/k.md", "--scope", "project"])
        .await?;
    assert!(
        error.starts_with(
            "the removal was refused, since it would add these problems to project `reef`:"
        ),
        "{error}"
    );
    assert!(
        error.contains("reef/central/A: doc `design/k.md#rows`"),
        "{error}"
    );
    // its history is the project's page's own
    let log = cx
        .reef(&repo, &["page", "log", "design/k.md", "--scope", "project"])
        .await?;
    assert_eq!(log.lines().count(), 2, "{log}");
    let log = cx.reef(&repo, &["page", "log", "design/k.md"]).await?;
    assert_eq!(log, "no edit of page `design/k.md` is kept\n");
    // a plan's own page over it says it hides it, and is the one the plan then sees
    write_files(
        &repo,
        &[("scratch/hide.md", "# Hidden\n\n## Rows\n\nThe plan's.\n")],
    )?;
    let put = cx
        .reef(&repo, &["page", "put", "design/k.md", "scratch/hide.md"])
        .await?;
    assert_eq!(
        put,
        "put page `design/k.md` at version 1\nnote: the page hides project `reef`'s page at its \
         path, which `reef/central` read before\n"
    );
    let ls = cx.reef(&repo, &["page", "ls"]).await?;
    assert_eq!(ls, "design/k.md (version 1)\nown.md (version 1)\n");
    let got = cx.reef(&repo, &["page", "get", "design/k.md"]).await?;
    assert_eq!(
        got,
        "<!-- version: 1 -->\n# Hidden\n\n## Rows\n\nThe plan's.\n"
    );
    // so the project's page can go, the plan's hiding it, and the project keeps none
    let rm = cx
        .reef(&repo, &["page", "rm", "design/k.md", "--scope", "project"])
        .await?;
    assert_eq!(rm, "removed page `design/k.md` of the project\n");
    let ls = cx
        .reef(&repo, &["page", "ls", "--scope", "project"])
        .await?;
    assert_eq!(ls, "project `reef` keeps no pages\n");
    Ok(())
}

/// An export writes each of the project's pages a summary of the plan's lists, the plan's book
/// or the book's own over `--replace`, and none it doesn't, and an import of the book leaves
/// out each still as the project keeps it, so it adds nothing to the plan (C169)
#[tokio::test]
async fn export_writes_the_project_pages_a_summary_lists() -> anyhow::Result<()> {
    let cx = Cx::new("project-pages-export").await?;
    let repo = cx.ax.repo.clone();
    // two of the project's pages, the plan's summary listing the first, and a node linking it
    write_files(
        &repo,
        &[
            ("scratch/k.md", "# Knowledge\n\n## Rows\n\nShared.\n"),
            ("scratch/u.md", "# Unlisted\n"),
            (
                "scratch/summary.md",
                "# Summary\n\n- [Knowledge](../design/k.md)\n",
            ),
        ],
    )?;
    for (path, file) in [
        ("design/k.md", "scratch/k.md"),
        ("design/unlisted.md", "scratch/u.md"),
    ] {
        cx.reef(&repo, &["page", "put", path, file, "--scope", "project"])
            .await?;
    }
    cx.reef(
        &repo,
        &["page", "put", "book/SUMMARY.md", "scratch/summary.md"],
    )
    .await?;
    cx.reef(&repo, &["plan", "docs", "central", "book/SUMMARY.md"])
        .await?;
    let linked =
        "id: A\ntitle: A Some work\ndocs: [design/k.md#rows]\ndescription: { why: W, what: X }\n";
    cx.put("a.yml", linked).await?;
    // a new book holds the page the plan's book lists, said as the project's, and not the other
    let out = cx.reef(&repo, &["export", "out"]).await?;
    assert!(
        out.starts_with("exported 1 node and 2 pages (1 the project's) of `reef/central`"),
        "{out}"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("out/src/design/k.md"))?,
        "# Knowledge\n\n## Rows\n\nShared.\n"
    );
    assert!(!repo.join("out/src/design/unlisted.md").exists());
    // imported back, the project's page is left out, so the plan keeps its own page alone
    let out = cx.reef(&repo, &["import", "out", "--replace"]).await?;
    assert!(
        out.contains("leaving out 1 page the project keeps as the book has it"),
        "{out}"
    );
    // a whole plan's write carrying its version on, and its text as it was
    let ls = cx.reef(&repo, &["page", "ls", "--scope", "plan"]).await?;
    assert_eq!(ls, "book/SUMMARY.md (version 2)\n");
    let got = cx.reef(&repo, &["page", "get", "book/SUMMARY.md"]).await?;
    assert_eq!(
        got,
        "<!-- version: 2 -->\n# Summary\n\n- [Knowledge](../design/k.md)\n"
    );
    assert_eq!(
        cx.reef(&repo, &["check"]).await?,
        "`reef/central` has no problems\n"
    );
    // over the book, a page its own summary lists is written too, and its line kept
    let summary = repo.join("out/src/SUMMARY.md");
    let listed = std::fs::read_to_string(&summary)?;
    std::fs::write(
        &summary,
        format!("{listed}- [Unlisted](design/unlisted.md)\n"),
    )?;
    let out = cx.reef(&repo, &["export", "out", "--replace"]).await?;
    assert!(out.contains("3 pages (2 the project's)"), "{out}");
    assert!(repo.join("out/src/design/unlisted.md").is_file());
    assert!(
        std::fs::read_to_string(&summary)?.contains("[Unlisted](design/unlisted.md)"),
        "{out}"
    );
    // and exported again, nothing changes
    let out = cx.reef(&repo, &["export", "out", "--replace"]).await?;
    assert!(out.contains("0 files written"), "{out}");
    // while a page edited in the book is the plan's own once imported, hiding the project's
    std::fs::write(
        repo.join("out/src/design/unlisted.md"),
        "# Unlisted, edited\n",
    )?;
    let out = cx.reef(&repo, &["import", "out", "--replace"]).await?;
    assert!(
        out.contains("leaving out 1 page the project keeps as the book has it"),
        "{out}"
    );
    let ls = cx.reef(&repo, &["page", "ls", "--scope", "plan"]).await?;
    assert_eq!(
        ls,
        "book/SUMMARY.md (version 3)\ndesign/unlisted.md (version 1)\n"
    );
    Ok(())
}

/// A plan's pages are listed, got, put and removed by version, each edit checked against the
/// plan, and a page put over a file of the repo says so
#[tokio::test]
async fn page_commands_edit_by_version() -> anyhow::Result<()> {
    let cx = Cx::new("page-commands").await?;
    let repo = cx.ax.repo.clone();
    // a plan keeps no pages at first
    let ls = cx.reef(&repo, &["page", "ls"]).await?;
    assert_eq!(ls, "`reef/central` keeps no pages\n");
    // a new page is put from a file, and put again as new is refused as taken
    write_files(
        &repo,
        &[(
            "scratch/design.md",
            "# Design\n\n## Rows\n\nEach node a row.\n",
        )],
    )?;
    let put = cx
        .reef(&repo, &["page", "put", "design.md", "scratch/design.md"])
        .await?;
    assert_eq!(put, "put page `design.md` at version 1\n");
    let (_, error) = cx
        .failing(&repo, &["page", "put", "design.md", "scratch/design.md"])
        .await?;
    assert_eq!(
        error,
        "the put was refused, since page `design.md` of `reef/central` is not as it was read: it \
         already exists: to change it, put what `reef page get design.md` prints, keeping its \
         `<!-- version: … -->` line"
    );
    // what get prints is put back as a change to the version it read
    let got = cx.reef(&repo, &["page", "get", "design.md"]).await?;
    assert_eq!(
        got,
        "<!-- version: 1 -->\n# Design\n\n## Rows\n\nEach node a row.\n"
    );
    write_files(&repo, &[("scratch/v1.md", &format!("{got}\nMore.\n"))])?;
    let put = cx
        .reef(&repo, &["page", "put", "design.md", "scratch/v1.md"])
        .await?;
    assert_eq!(put, "put page `design.md` at version 2\n");
    // and put at that version again it is stale
    let (_, error) = cx
        .failing(&repo, &["page", "put", "design.md", "scratch/v1.md"])
        .await?;
    assert!(error.contains("it changed since it was read"), "{error}");
    // a node links its heading, so it can't be taken out, nor lose that heading
    let linked =
        "id: A\ntitle: A Some work\ndocs: [design.md#rows]\ndescription: { why: W, what: X }\n";
    cx.put("a.yml", linked).await?;
    let (_, error) = cx.failing(&repo, &["page", "rm", "design.md"]).await?;
    assert!(
        error.starts_with(
            "the removal was refused, since it would add these problems to `reef/central`:"
        ),
        "{error}"
    );
    assert!(
        error.contains("doc `design.md#rows` not found (looked for design.md)"),
        "{error}"
    );
    write_files(
        &repo,
        &[(
            "scratch/v2.md",
            "<!-- version: 2 -->\n# Design\n\nNo rows.\n",
        )],
    )?;
    let (_, error) = cx
        .failing(&repo, &["page", "put", "design.md", "scratch/v2.md"])
        .await?;
    assert!(
        error.contains("design.md has no heading with the id `rows`"),
        "{error}"
    );
    // a page over a file of the repo says it hides it
    write_files(&repo, &[("notes.md", "# The repo's notes\n")])?;
    let put = cx
        .reef(&repo, &["page", "put", "notes.md", "scratch/design.md"])
        .await?;
    assert_eq!(
        put,
        "put page `notes.md` at version 1\nnote: the page hides the file `notes.md` in `reef`'s \
         repo, which its links led to\n"
    );
    let ls = cx.reef(&repo, &["page", "ls"]).await?;
    assert_eq!(ls, "design.md (version 2)\nnotes.md (version 1)\n");
    // once nothing links it, it comes out, and a path no page can have is refused
    cx.reef(&repo, &["node", "rm", "A"]).await?;
    let rm = cx.reef(&repo, &["page", "rm", "design.md"]).await?;
    assert_eq!(rm, "removed page `design.md`\n");
    let (_, error) = cx
        .failing(&repo, &["page", "put", "../out.md", "scratch/design.md"])
        .await?;
    assert_eq!(
        error,
        "`../out.md` has a part starting with `.`, which a book leaves out"
    );
    let (_, error) = cx.failing(&repo, &["page", "get", "design.md"]).await?;
    assert!(
        error.contains("no page `design.md` in `reef/central`"),
        "{error}"
    );
    Ok(())
}

/// `reef plan docs` names a folder or a summary that is there, is refused one that isn't, prints
/// what a plan names and its chapters, and clears them; once named, a page edit that takes a
/// chapter away is refused, a repo file taken away shows in `reef check`, and `reef plan ls`
/// shows the docs (C122)
#[tokio::test]
async fn plan_docs_names_only_what_is_there() -> anyhow::Result<()> {
    // start a scratch service and get the repo its project is registered from
    let cx = Cx::new("plan-docs").await?;
    let repo = cx.ax.repo.clone();
    // write a folder of docs to the repo, plus a summary and a chapter to keep as pages
    write_files(
        &repo,
        &[
            ("docs/README.md", "# The docs\n\nWhat they are for.\n"),
            ("docs/guide.md", "# Guide\n"),
            ("docs/book/intro.md", "# Intro\n"),
            (
                "scratch/SUMMARY.md",
                "# Summary\n\n- [Intro](intro.md)\n- [Later](later.md)\n",
            ),
            ("scratch/later.md", "# Later\n"),
        ],
    )?;
    // put the summary and its later chapter as pages under the repo's `docs/book` folder
    for (page, file) in [
        ("docs/book/SUMMARY.md", "scratch/SUMMARY.md"),
        ("docs/book/later.md", "scratch/later.md"),
    ] {
        cx.reef(&repo, &["page", "put", page, file]).await?;
    }
    // print the book of a plan that names no docs yet, which lists only its pages
    let shown = cx.reef(&repo, &["plan", "docs", "central"]).await?;
    assert_eq!(
        shown,
        "`reef/central` names no docs: its book is its root node, then its pages\n\
         # Pages\n\
         Summary (docs/book/SUMMARY.md)\n\
         Later (docs/book/later.md)\n"
    );
    // name a folder that is there as the plan's docs
    let named = cx
        .reef(&repo, &["plan", "docs", "central", "docs/"])
        .await?;
    assert_eq!(named, "`reef/central` reads its docs from `docs/`\n");
    // name the same folder written another way, which changes nothing
    let again = cx
        .reef(&repo, &["plan", "docs", "central", "./docs"])
        .await?;
    assert_eq!(
        again,
        "`reef/central` reads its docs from `docs/` already\n"
    );
    // print the folder as an outline of its README, its files, then the folder its summary
    // orders, with the plan's pages laid over the repo's files
    let shown = cx.reef(&repo, &["plan", "docs", "central"]).await?;
    assert_eq!(
        shown,
        "`reef/central` reads its docs from `docs/`\n\
         The docs (docs/README.md)\n\
         Guide (docs/guide.md)\n\
         book\n  \
           1. Intro (docs/book/intro.md)\n  \
           2. Later (docs/book/later.md)\n"
    );
    // name a summary that is there in place of the folder
    let named = cx
        .reef(&repo, &["plan", "docs", "central", "docs/book/SUMMARY.md"])
        .await?;
    assert_eq!(
        named,
        "`reef/central` reads its docs from `docs/book/SUMMARY.md`\n"
    );
    // make sure `plan ls` shows the summary the plan now names
    let plans = cx.reef(&repo, &["plan", "ls"]).await?;
    assert!(plans.contains(", docs `docs/book/SUMMARY.md`"), "{plans}");
    // try to name docs that aren't there or that leave the repo, each of which is refused
    for (path, said) in [
        ("gone/", "the plan's docs: `gone/` isn't there"),
        (
            "docs/GONE.md",
            "the plan's docs: `docs/GONE.md` isn't there",
        ),
        ("../docs", "the plan's docs: `../docs` leaves the repo"),
    ] {
        // name the bad path and expect the service to refuse it
        let (_, error) = cx
            .failing(&repo, &["plan", "docs", "central", path])
            .await?;
        // make sure the refusal says the plan kept its docs and lists the problem found
        assert!(
            error.starts_with(
                "`reef/central` names what it did, since those docs would add these problems:"
            ),
            "{path}: {error}"
        );
        assert!(error.contains(said), "{path}: {error}");
    }
    // make sure the plan still names the summary after every refusal
    let plans = cx.reef(&repo, &["plan", "ls"]).await?;
    assert!(plans.contains(", docs `docs/book/SUMMARY.md`"), "{plans}");
    // try to remove a page the summary lists, which is refused as a missing chapter
    let (_, error) = cx
        .failing(&repo, &["page", "rm", "docs/book/later.md"])
        .await?;
    assert!(
        error.contains("docs/book/SUMMARY.md: lists `docs/book/later.md`, which isn't there"),
        "{error}"
    );
    // try to remove the summary itself, which is refused since the plan names it
    let (_, error) = cx
        .failing(&repo, &["page", "rm", "docs/book/SUMMARY.md"])
        .await?;
    assert!(
        error.contains("the plan's docs: `docs/book/SUMMARY.md` isn't there"),
        "{error}"
    );
    // make sure the plan has no problems while every chapter is there
    assert_eq!(
        cx.reef(&repo, &["check"]).await?,
        "`reef/central` has no problems\n"
    );
    // delete a chapter the summary lists from the working tree, which no write can refuse
    std::fs::remove_file(repo.join("docs/book/intro.md"))?;
    // make sure `check` now lists the missing chapter as a problem at the summary
    let (printed, error) = cx.failing(&repo, &["check"]).await?;
    assert_eq!(
        printed,
        "error: docs/book/SUMMARY.md: lists `docs/book/intro.md`, which isn't there\n"
    );
    assert_eq!(error, "`reef/central` has 1 problem");
    // clear the plan's docs so it names none again
    let cleared = cx
        .reef(&repo, &["plan", "docs", "central", "--clear"])
        .await?;
    assert_eq!(
        cleared,
        "`reef/central` names no docs: its book is its root node, then its pages\n"
    );
    // make sure `plan ls` no longer shows any docs for the plan
    let plans = cx.reef(&repo, &["plan", "ls"]).await?;
    assert!(!plans.contains("docs `"), "{plans}");
    // remove the page the summary listed, which nothing refuses now that no docs are named
    let rm = cx
        .reef(&repo, &["page", "rm", "docs/book/later.md"])
        .await?;
    assert_eq!(rm, "removed page `docs/book/later.md`\n");
    Ok(())
}

/// A book whose page links into a group's file inline and by reference, at a heading of it, and
/// into another node's file, and whose node links a heading of the group's file
const NODE_LINKED_BOOK: [(&str, &str); 4] = [
    (
        "book/book.toml",
        "[book]\nsrc = \"src\"\n\n[preprocessor.reef]\n",
    ),
    (
        "book/src/design.md",
        "# Design\n\n## Rows\n\nSee [M](plan/m.md), [W](plan/w.md) and [rows][r].\n\n[r]: plan/m.md#rows\n",
    ),
    (
        "book/src/plan/m.md",
        "---\nid: M\ntitle: M The milestone\nnodes:\n  - id: C\n    title: C Some work\n    \
         description: { why: Without C., what: With C. }\n---\n# M\n\n## Rows\n\nRows.\n",
    ),
    (
        "book/src/plan/w.md",
        "---\nid: W\ntitle: W Other work\ndocs: [../design.md#rows]\n\
         description: { why: Without W., what: \"With W, as [M's rows](m.md#rows) say.\" }\n---\n# W\n",
    ),
];

/// A link into a node's file names the node once imported: the sidebar is given it as a link
/// to the node's box, a page or node naming a node the plan lacks is a problem, so the node
/// can't be removed while a page links it, and an export writes it back to the node's file
#[tokio::test]
async fn links_into_node_files_name_their_nodes() -> anyhow::Result<()> {
    let cx = Cx::new("node-links").await?;
    let repo = cx.ax.repo.clone();
    write_files(&repo, &NODE_LINKED_BOOK)?;
    let book = repo.join("book");
    let before = read_tree(&book)?;
    // imported, every link into a node's file names its node, at the heading it named
    let out = cx.reef(&repo, &["import", "book"]).await?;
    assert!(
        out.starts_with("imported 3 nodes and 1 page from book"),
        "{out}"
    );
    assert_eq!(
        cx.reef(&repo, &["check"]).await?,
        "`reef/central` has no problems\n"
    );
    let pages = cx.ax.service.pages(&cx.ax.plan).await?.pages;
    assert_eq!(
        pages[0].text,
        "# Design\n\n## Rows\n\nSee [M](node:M), [W](node:W) and [rows][r].\n\n[r]: node:M#rows\n"
    );
    let w = cx
        .ax
        .service
        .get(&cx.ax.plan, "W")
        .await?
        .expect("W is stored");
    assert_eq!(
        w.spec.description.as_ref().and_then(|d| d.what.as_deref()),
        Some("With W, as [M's rows](node:M#rows) say.")
    );
    // its doc link reads the page, as written
    assert_eq!(w.spec.docs, ["design.md#rows"]);
    // the sidebar is given each as a link to its node's box, in the served page and the payload
    let page = cx
        .ax
        .service
        .doc_page(&cx.ax.plan, "design.html", None)
        .await?
        .expect("the page is served");
    for anchor in [
        r#"<a href="javascript:void 0" data-goto="M">M</a>"#,
        r#"<a href="javascript:void 0" data-goto="W">W</a>"#,
        r#"<a href="javascript:void 0" data-goto="M">rows</a>"#,
    ] {
        assert!(page.contains(anchor), "{anchor} isn't in {page}");
    }
    let payload = cx.ax.service.payload(&cx.ax.plan).await?;
    let drawn = payload
        .nodes
        .iter()
        .find(|node| node.id == "W")
        .expect("W is drawn");
    assert!(
        drawn
            .what
            .contains(r#"<a href="javascript:void 0" data-goto="M">M's rows</a>"#),
        "{}",
        drawn.what
    );
    // so W can't be removed while the page links it, and the refusal names the page
    let (_, error) = cx.failing(&repo, &["node", "rm", "W"]).await?;
    assert!(
        error.contains("page `design.md`: the link `node:W` names `W`, which is not a node"),
        "{error}"
    );
    assert!(cx.ax.service.get(&cx.ax.plan, "W").await?.is_some());
    // and a page put naming a node the plan lacks is refused, writing nothing
    let got = cx.reef(&repo, &["page", "get", "design.md"]).await?;
    let gone = cx.yaml("design.md", &format!("{got}\nAnd [gone](node:C99).\n"))?;
    let (_, error) = cx
        .failing(&repo, &["page", "put", "design.md", &gone])
        .await?;
    assert!(
        error.contains("page `design.md`: the link `node:C99` names `C99`, which is not a node"),
        "{error}"
    );
    // a node's markdown naming one is refused the same, at the node
    let w_yaml = cx.reef(&repo, &["node", "get", "W"]).await?;
    let gone = w_yaml.replace("as [M's rows](node:M#rows) say", "as [gone](node:C99) says");
    let error = cx.put("w.yml", &gone).await.unwrap_err().to_string();
    assert!(
        error.contains("reef/central/W: the link `node:C99` names `C99`, which is not a node"),
        "{error}"
    );
    // exported to a new book, each leads to the file its node is written in
    cx.reef(&repo, &["export", "out"]).await?;
    let design = std::fs::read_to_string(repo.join("out/src/design.md"))?;
    assert_eq!(
        design,
        "# Design\n\n## Rows\n\nSee [M](001-m.md), [W](002-w.md) and [rows][r].\n\n[r]: 001-m.md#rows\n"
    );
    let w_file = std::fs::read_to_string(repo.join("out/src/002-w.md"))?;
    assert!(
        w_file.contains("as [M's rows](001-m.md#rows) say"),
        "{w_file}"
    );
    // and written back over its own book, each is as it was written
    let out = cx.reef(&repo, &["export", "book", "--replace"]).await?;
    assert!(
        out.ends_with(", 0 removed\n  added src/SUMMARY.md\n"),
        "{out}"
    );
    let after: Vec<(String, Vec<u8>)> = read_tree(&book)?
        .into_iter()
        .filter(|(path, _)| path != "src/SUMMARY.md")
        .collect();
    kept_as_written(&before, &after)?;
    Ok(())
}

/// This plan's own book, imported, checks clean, draws as the book does and serves every
/// design page once the book is taken away, and its export has the page its overview's fence
/// names
#[tokio::test]
async fn imported_pages_outlive_the_book() -> anyhow::Result<()> {
    let cx = Cx::new("plan-outlives").await?;
    let repo = cx.ax.repo.clone();
    // this repo's plan, copied into the project's repo
    let book = this_plan(&repo)?;
    let pages = reef::import::pages_of(&book.join("src"), &read_nodes(&book.join("src"), &[]).0)?;
    let attachments = attachments_said(&book.join("src"));
    let notes = notes_said(&book.join("src"));
    // imported, every design page, attachment and note with it
    let out = cx.reef(&repo, &["import", "plan"]).await?;
    assert!(
        out.contains(&format!(
            " and {} pages{attachments}{notes} from plan into `reef/central`",
            pages.len()
        )),
        "{out}"
    );
    draws_as_the_book(&cx, &book, "plan/src").await?;
    // the book taken away, the plan still checks clean
    std::fs::remove_dir_all(&book)?;
    let checked = cx.reef(&repo, &["check"]).await?;
    assert_eq!(checked, "`reef/central` has no problems\n");
    // and serves each of its pages
    for page in &pages {
        let html = paths::html_of(page);
        let served = cx.ax.service.doc_page(&cx.ax.plan, &html, None).await?;
        assert!(
            served.is_some_and(|html| html.contains("<main>")),
            "{page} isn't served"
        );
    }
    // exported, the overview's fence names a page the export has
    cx.reef(&repo, &["export", "out"]).await?;
    let overview = read_tree(&repo.join("out/src"))?
        .into_iter()
        .find(|(_, bytes)| bytes.starts_with(b"---\nid: central\n"))
        .expect("the overview is exported");
    assert!(
        String::from_utf8_lossy(&overview.1).contains("page = \"plan.md\""),
        "{}",
        overview.0
    );
    assert!(repo.join("out/src/plan.md").is_file());
    Ok(())
}

/// Copies this repo's plan, its `book.toml` and its `src`, into a repo, with each file outside
/// the book that its nodes' docs or its notes link at its path from the repo's root, returning
/// where the book is
///
/// # Arguments
///
/// * `repo` - The repo to copy it into
fn this_plan(repo: &Path) -> anyhow::Result<PathBuf> {
    // this repo's root, and its plan's book under it
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let plan_book = root.join("plan");
    let book = repo.join("plan");
    copy_dir(&plan_book.join("src"), &book.join("src"))?;
    std::fs::copy(plan_book.join("book.toml"), book.join("book.toml"))?;
    // and each file outside the book a node's docs or a note links, so the copy checks as the
    // plan does
    let src = book.join("src");
    for path in docs_outside(&src, "plan/src")
        .into_iter()
        .chain(notes_outside(&src))
    {
        let to = repo.join(&path);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(root.join(&path), to)
            .map_err(|error| anyhow::anyhow!("copying {path}: {error}"))?;
    }
    Ok(book)
}

/// The files of a repo outside a book that the book's nodes' docs link, each by its path from
/// the repo's root
///
/// # Arguments
///
/// * `src` - The book's `src`
/// * `prefix` - The book's `src`, from the repo's root
fn docs_outside(src: &Path, prefix: &str) -> HashSet<String> {
    let (files, _) = read_nodes(src, &[]);
    let mut linked = HashSet::new();
    for file in files {
        // the file's path from the repo's root, which its links lead from
        let from = format!("{prefix}/{}", file.rel);
        // its node and each member inline in it, each with docs of its own
        for spec in reef_api::lift(file.spec) {
            for link in &spec.docs {
                // a file of the repo, but not one in the book, which is copied with it, nor one
                // outside the repo, which check is left to find
                if let paths::Target::Internal { path, .. } = paths::resolve(&from, link)
                    && !path.starts_with(&format!("{prefix}/"))
                    && !path.starts_with("..")
                {
                    linked.insert(path);
                }
            }
        }
    }
    linked
}

/// The files of a repo outside a book that the book's notes link as docs, each by its path from
/// the repo's root, which a note's link leads from
///
/// Only a link that ends `.md` is checked against the file it names, so only those are
/// returned: a note's other links to the repo are kept as written.
///
/// # Arguments
///
/// * `src` - The book's `src`
fn notes_outside(src: &Path) -> HashSet<String> {
    let mut linked = HashSet::new();
    // each note the book holds
    for note in book_notes(src).0 {
        for link in &note.links {
            // a doc that isn't one of the book's files, so is one of the repo's
            if let NoteLink::Page { path, .. } = NoteLink::of(link.trim())
                && !src.join(path).is_file()
            {
                linked.insert(path.to_string());
            }
        }
    }
    linked
}

/// The clause an import or export adds after its nodes and pages for a book's attachments:
/// nothing if it has none, else how many
///
/// # Arguments
///
/// * `src` - The book's `src`
fn attachments_said(src: &Path) -> String {
    // every node's attachments in the book, counted together
    let count: usize = book_attachments(src).0.values().map(BTreeSet::len).sum();
    // said as the CLI says them, singular for one
    match count {
        0 => String::new(),
        1 => " and 1 attachment".to_string(),
        count => format!(" and {count} attachments"),
    }
}

/// How many notes a book holds, as `reef export` says them after its attachments: one file
/// each under its `src/notes`
///
/// # Arguments
///
/// * `src` - The book's `src`
fn notes_said(src: &Path) -> String {
    // every note's file, counted
    let count = std::fs::read_dir(src.join("notes"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "md"))
                .count()
        })
        .unwrap_or(0);
    // said as the CLI says them, singular for one
    match count {
        0 => String::new(),
        1 => " and 1 note".to_string(),
        count => format!(" and {count} notes"),
    }
}

/// Checks that a book written over holds what it did: the same files, each node file's nodes
/// the same and its body byte for byte, and every other file byte for byte
///
/// # Arguments
///
/// * `before` - The book's files before, as `read_tree` reads them
/// * `after` - The book's files after
fn kept_as_written(
    before: &[(String, Vec<u8>)],
    after: &[(String, Vec<u8>)],
) -> anyhow::Result<()> {
    // the same files
    let paths = |tree: &[(String, Vec<u8>)]| -> Vec<String> {
        tree.iter().map(|(path, _)| path.clone()).collect()
    };
    assert_eq!(paths(before), paths(after));
    for ((path, was), (_, now)) in before.iter().zip(after) {
        // a file that isn't text, such as an attachment, the same bytes
        let (Ok(was), Ok(now)) = (std::str::from_utf8(was), std::str::from_utf8(now)) else {
            assert!(was == now, "{path} differs");
            continue;
        };
        // each read as a node file, if it is one
        let was_node =
            parse_node_file(was).map_err(|error| anyhow::anyhow!("{path}: {error:?}"))?;
        let now_node =
            parse_node_file(now).map_err(|error| anyhow::anyhow!("{path}: {error:?}"))?;
        match (was_node, now_node) {
            // a node file's nodes the same, however its frontmatter is styled, and its body
            (Some((was_spec, was_fm)), Some((now_spec, now_fm))) => {
                assert_eq!(
                    reef_api::lift(was_spec),
                    reef_api::lift(now_spec),
                    "{path}'s nodes differ"
                );
                assert_eq!(was_fm.body, now_fm.body, "{path}'s body differs");
            }
            // and any other file as it was
            _ => assert_eq!(was, now, "{path} differs"),
        }
    }
    Ok(())
}

/// Checks that a book imported, then exported over itself, holds what it did, draws as it
/// did, is written as it is by a second export, and imports again as the same plan, returning
/// what the first export printed
///
/// # Arguments
///
/// * `cx` - The case, whose project's repo holds the book
/// * `book` - The book's directory
/// * `name` - The book's directory, as the command line names it from the repo's root
async fn written_back(cx: &Cx, book: &Path, name: &str) -> anyhow::Result<String> {
    let repo = &cx.ax.repo;
    let before = read_tree(book)?;
    // imported, then exported over the book it came from
    cx.reef(repo, &["import", name]).await?;
    let out = cx.reef(repo, &["export", name, "--replace"]).await?;
    let after = read_tree(book)?;
    kept_as_written(&before, &after)?;
    draws_as_the_book(cx, book, &format!("{name}/src")).await?;
    // a second export finds every file as it would write it
    let again = cx.reef(repo, &["export", name, "--replace"]).await?;
    assert!(again.contains(": 0 files written, "), "{again}");
    assert_eq!(read_tree(book)?, after);
    // and imported again, it is the same plan, each node in its place
    cx.reef(repo, &["import", name, "--plan", "again"]).await?;
    same_plans(cx, &cx.ax.plan, &PlanName::new("reef", "again")?, true).await?;
    Ok(out)
}

/// This plan, imported and exported over the book it came from, keeps every file at its path,
/// each node file's body, its pages, its summary, its `book.toml` and its other files as they
/// were, and a second export writes nothing
#[tokio::test]
async fn export_replace_writes_this_plan_back_as_it_was() -> anyhow::Result<()> {
    let cx = Cx::new("replace-this-plan").await?;
    let book = this_plan(&cx.ax.repo)?;
    let attachments = attachments_said(&book.join("src"));
    let notes = notes_said(&book.join("src"));
    // the viewer and a picture, which no export writes
    write_files(
        &book,
        &[
            ("reef.css", "/* the viewer */\n"),
            ("src/x.svg", "<svg/>\n"),
        ],
    )?;
    let out = written_back(&cx, &book, "plan").await?;
    assert!(
        out.contains(&format!(
            " pages{attachments}{notes} of `reef/central` over the book in plan: "
        )) && out.ends_with(" unchanged, 0 removed\n"),
        "{out}"
    );
    Ok(())
}

/// The example book, its node files deep under its `src` and unlisted in its summary, is
/// written back over itself as it was
#[tokio::test]
async fn export_replace_keeps_the_example_books_layout() -> anyhow::Result<()> {
    let cx = Cx::new("replace-example").await?;
    let book = cx.ax.repo.join("example-book");
    example_book(&book)?;
    let out = written_back(&cx, &book, "example-book").await?;
    assert!(
        out.starts_with(
            "exported 202 nodes and 100 pages of `reef/central` over the book in example-book: "
        ),
        "{out}"
    );
    Ok(())
}

/// Every link a node or a page writes leads to the same file and heading once the plan is
/// written back over its book: a heading of its own file, another node's file, a page, a
/// reference, a picture and the repo outside the book, and a book with no summary gets one
#[tokio::test]
async fn export_replace_rebases_links_from_each_file() -> anyhow::Result<()> {
    let cx = Cx::new("replace-links").await?;
    let repo = cx.ax.repo.clone();
    write_files(&repo, &LINKED_BOOK)?;
    let book = repo.join("book");
    let before = read_tree(&book)?;
    cx.reef(&repo, &["import", "book"]).await?;
    let out = cx.reef(&repo, &["export", "book", "--replace"]).await?;
    assert!(
        out.ends_with(", 0 removed\n  added src/SUMMARY.md\n"),
        "{out}"
    );
    // a summary written as a new book's is, listing the node files, then the pages
    let mut after = read_tree(&book)?;
    let at = after
        .iter()
        .position(|(path, _)| path == "src/SUMMARY.md")
        .expect("a summary is written");
    let (_, summary) = after.remove(at);
    assert_eq!(
        String::from_utf8(summary)?,
        "# Summary\n\n- [a Some work](plan/a.md)\n- [g The group](plan/g.md)\n\n# Pages\n\n\
         - [Design](design.md)\n- [Notes](plan/notes.md)\n"
    );
    // and every other file as it was, each link as written
    kept_as_written(&before, &after)?;
    draws_as_the_book(&cx, &book, "book/src").await?;
    let again = cx.reef(&repo, &["export", "book", "--replace"]).await?;
    assert!(
        again.contains(": 0 files written, 5 unchanged, 0 removed\n"),
        "{again}"
    );
    Ok(())
}

/// A book a plan is written back over: a root, two groups in files of their own, each with a
/// member, a page, a page no node links, a picture, and a summary in parts
const KEPT_BOOK: [(&str, &str); 8] = [
    (
        "book/book.toml",
        "[book]\nsrc = \"src\"\n\n[preprocessor.reef]\n",
    ),
    (
        "book/src/SUMMARY.md",
        "# Summary\n\n[Root](root.md)\n\n# Groups\n\n- [G The group](groups/g.md)\n\
         - [H Another](groups/h.md)\n\n# Design\n\n- [Design](design.md)\n",
    ),
    (
        "book/src/root.md",
        "---\nid: root\ntitle: Root\ndescription: { why: W, what: X }\n---\n# Root\n",
    ),
    (
        "book/src/groups/g.md",
        "---\nid: G\ntitle: G The group\ngroup: root\nnodes:\n  - id: g1\n    title: g1 First\n    \
         description: { why: W, what: X }\n---\n# G\n\nSee [the design](../design.md#rows).\n",
    ),
    (
        "book/src/groups/h.md",
        "---\nid: H\ntitle: H Another\ngroup: root\nnodes:\n  - id: h1\n    title: h1 Only\n    \
         description: { why: W, what: X }\n---\n# H\n",
    ),
    (
        "book/src/design.md",
        "# Design\n\n## Rows\n\nRows, as [G](groups/g.md) says.\n",
    ),
    ("book/src/old.md", "# Old notes\n"),
    ("book/src/picture.svg", "<svg/>\n"),
];

/// Nodes and pages put and removed through the terminal land in the book written back over:
/// a member in its group's file, a top-level node in a file of its own, a group's file and a
/// page removed, a new page listed after the last, and a group retitled in the summary. A file
/// moved by hand stays where it was put, and the book imports as the plan, each node in the
/// book's order
#[tokio::test]
async fn export_replace_places_new_and_removed_nodes() -> anyhow::Result<()> {
    let cx = Cx::new("replace-places").await?;
    let repo = cx.ax.repo.clone();
    write_files(&repo, &KEPT_BOOK)?;
    let book = repo.join("book");
    cx.reef(&repo, &["import", "book"]).await?;
    // a member of G and a node of its own put, H and its member removed, a page swapped
    cx.put(
        "g2.yml",
        "id: g2\ntitle: g2 Second\ngroup: G\ndocs: [design.md#rows]\ndescription: { why: W, what: X }\n",
    )
    .await?;
    cx.put(
        "t.yml",
        "id: T\ntitle: T Top\ndocs: [design.md]\ndescription: { why: W, what: X }\n",
    )
    .await?;
    cx.reef(&repo, &["node", "rm", "H", "h1"]).await?;
    cx.reef(&repo, &["page", "rm", "old.md"]).await?;
    write_files(&repo, &[("scratch/new.md", "# New notes\n")])?;
    cx.reef(&repo, &["page", "put", "notes/new.md", "scratch/new.md"])
        .await?;
    // and G retitled
    let got = cx.reef(&repo, &["node", "get", "G"]).await?;
    cx.put(
        "g.yml",
        &got.replace("title: G The group", "title: G Renamed"),
    )
    .await?;
    let before = read_tree(&book)?;
    // written back over the book, each change where it belongs
    let out = cx.reef(&repo, &["export", "book", "--replace"]).await?;
    assert!(
        out.starts_with("exported 5 nodes and 2 pages of `reef/central` over the book in book: ")
            && out.ends_with(
                ", 2 removed\n  added src/notes/new.md\n  added src/t.md\n  removed src/groups/h.md\n  \
                 removed src/old.md\n"
            ),
        "{out}"
    );
    let summary = std::fs::read_to_string(book.join("src/SUMMARY.md"))?;
    assert_eq!(
        summary,
        "# Summary\n\n[Root](root.md)\n\n# Groups\n\n- [G Renamed](groups/g.md)\n- [T Top](t.md)\n\n\
         # Design\n\n- [Design](design.md)\n- [New notes](notes/new.md)\n"
    );
    // the new member listed in its group's file, after the one before it, its link from there
    let g = std::fs::read_to_string(book.join("src/groups/g.md"))?;
    let (spec, fm) = parse_node_file(&g)
        .map_err(|error| anyhow::anyhow!("{error:?}"))?
        .expect("G's file holds G");
    assert_eq!(spec.title.as_deref(), Some("G Renamed"));
    let members: Vec<&str> = spec.nodes.iter().map(|node| node.id.as_str()).collect();
    assert_eq!(members, ["g1", "g2"]);
    assert_eq!(spec.nodes[1].docs, ["../design.md#rows"]);
    assert_eq!(fm.body, "# G\n\nSee [the design](../design.md#rows).\n");
    // the files gone, and the book's others left alone
    assert!(!book.join("src/groups/h.md").exists() && !book.join("src/old.md").exists());
    for (path, bytes) in &before {
        if ["book.toml", "src/picture.svg", "src/design.md"].contains(&path.as_str()) {
            assert_eq!(&std::fs::read(book.join(path))?, bytes, "{path} changed");
        }
    }
    // a file moved by hand stays where it was put, its links leading from there
    std::fs::create_dir_all(book.join("src/groups"))?;
    std::fs::rename(book.join("src/t.md"), book.join("src/groups/t.md"))?;
    std::fs::write(
        book.join("src/SUMMARY.md"),
        summary.replace("(t.md)", "(groups/t.md)"),
    )?;
    let out = cx.reef(&repo, &["export", "book", "--replace"]).await?;
    assert!(
        out.contains(": 1 file written, 5 unchanged, 0 removed\n"),
        "{out}"
    );
    let t = std::fs::read_to_string(book.join("src/groups/t.md"))?;
    assert!(t.contains("docs:\n- ../design.md\n"), "{t}");
    let again = cx.reef(&repo, &["export", "book", "--replace"]).await?;
    assert!(again.contains(": 0 files written, "), "{again}");
    // imported again, the plan comes back, each node in the order the book's files sort in
    cx.reef(&repo, &["import", "book", "--plan", "again"])
        .await?;
    let again = PlanName::new("reef", "again")?;
    same_plans(&cx, &cx.ax.plan, &again, false).await?;
    let ids: Vec<String> = cx
        .ax
        .service
        .list(&again)
        .await?
        .nodes
        .into_iter()
        .map(|node| node.spec.id)
        .collect();
    assert_eq!(ids, ["G", "g1", "g2", "T", "root"]);
    // which the plan takes on when the book is imported over it
    cx.reef(&repo, &["import", "book", "--plan", "central", "--replace"])
        .await?;
    draws_as_the_book(&cx, &book, "book/src").await
}

/// Runs an export over a directory that is to be refused, checking that it leaves the
/// directory as it was, returning the error
///
/// # Arguments
///
/// * `cx` - The case, whose project's repo the directory is named from
/// * `dir` - The directory, as the command line names it from the repo's root
async fn refused_over(cx: &Cx, dir: &str) -> anyhow::Result<String> {
    let path = cx.ax.repo.join(dir);
    let before = read_tree(&path)?;
    let (_, error) = cx
        .failing(
            &cx.ax.repo,
            &["export", dir, "--replace", "--project", "reef"],
        )
        .await?;
    assert_eq!(read_tree(&path)?, before, "{dir} changed");
    Ok(error)
}

/// An export over a directory refuses one that holds no reef book, one briefed from sections
/// of its own, one outside the project's repo, one whose files aren't all nodes or pages, a
/// page at a node file's path, and a file or directory in the way, leaving each as it was
#[tokio::test]
async fn export_replace_refuses() -> anyhow::Result<()> {
    let cx = Cx::new("replace-refuses").await?;
    let repo = cx.ax.repo.clone();
    cx.put("a.yml", &work("A", &[])).await?;
    write_files(
        &repo,
        &[
            // no book, and a book with no reef plan
            ("notes/a.md", "# A\n"),
            ("plain/book.toml", "[book]\ntitle = \"x\"\n"),
            ("plain/src/a.md", "# A\n"),
            // a book briefed from sections of its own
            (
                "own/book.toml",
                "[preprocessor.reef]\nwhy-sections = [\"Why\"]\n",
            ),
            ("own/src/a.md", "# A\n"),
            // a file that isn't a node, and a node heading two files
            ("bad/book.toml", "[preprocessor.reef]\n"),
            ("bad/src/a.md", "---\nid: a\nstatus: sideways\n---\n"),
            ("twice/book.toml", "[preprocessor.reef]\n"),
            ("twice/src/a.md", "---\nid: A\n---\n"),
            ("twice/src/b.md", "---\nid: A\n---\n"),
        ],
    )?;
    write_files(
        &cx.ax.dir,
        &[
            ("outside/book.toml", "[preprocessor.reef]\n"),
            ("outside/src/a.md", "# A\n"),
        ],
    )?;
    assert_eq!(
        refused_over(&cx, "notes").await?,
        "notes holds no `book.toml`: `--replace` writes over a reef book, and an export without \
         it writes a new one"
    );
    let error = refused_over(&cx, "plain").await?;
    assert!(error.contains("has no `[preprocessor.reef]`"), "{error}");
    let error = refused_over(&cx, "own").await?;
    assert!(error.contains("names its own doc sections"), "{error}");
    let error = refused_over(&cx, "../outside").await?;
    assert!(error.contains("is not in project `reef`'s repo"), "{error}");
    let error = refused_over(&cx, "bad").await?;
    assert!(
        error.starts_with("the book's files can't all be read as nodes"),
        "{error}"
    );
    assert_eq!(
        refused_over(&cx, "twice").await?,
        "`A` heads both a.md and b.md in the book, so which file is its isn't known"
    );
    // a page at the path of a node's file in the book
    cx.reef(&repo, &["export", "kept"]).await?;
    write_files(&repo, &[("scratch/page.md", "# A page\n")])?;
    cx.reef(&repo, &["page", "put", "001-a.md", "scratch/page.md"])
        .await?;
    assert_eq!(
        refused_over(&cx, "kept").await?,
        "page `001-a.md` has the path of node `A`'s file in the book: move the page, or the \
         node's file"
    );
    cx.reef(&repo, &["page", "rm", "001-a.md"]).await?;
    // a directory where a page goes, and a file where its directory goes
    cx.reef(&repo, &["page", "put", "notes/new.md", "scratch/page.md"])
        .await?;
    write_files(&repo, &[("kept/src/notes/new.md/held.txt", "held\n")])?;
    assert_eq!(
        refused_over(&cx, "kept").await?,
        "notes/new.md is a directory in the book's src, where the export would write a file"
    );
    std::fs::remove_dir_all(repo.join("kept/src/notes"))?;
    write_files(&repo, &[("kept/src/notes", "a file\n")])?;
    assert_eq!(
        refused_over(&cx, "kept").await?,
        "notes is a file in the book's src, where the export would make a directory for \
         notes/new.md"
    );
    // and once out of the way, the plan is written over the book
    std::fs::remove_file(repo.join("kept/src/notes"))?;
    let out = cx.reef(&repo, &["export", "kept", "--replace"]).await?;
    assert!(
        out.starts_with("exported 1 node and 1 page of `reef/central` over the book in kept: ")
            && out.ends_with("  added src/notes/new.md\n"),
        "{out}"
    );
    Ok(())
}

/// A field of a work record as `reef start` and `reef work` print it
///
/// # Arguments
///
/// * `out` - What the command printed
/// * `key` - The field's name, such as `tree`
fn field<'a>(out: &'a str, key: &str) -> &'a str {
    // the first line whose first word is the key, its value after the padding
    out.lines()
        .find_map(|line| {
            line.strip_prefix(key)
                .filter(|rest| rest.starts_with(' '))
                .map(str::trim)
        })
        .unwrap_or_else(|| panic!("no `{key}` in:\n{out}"))
}

/// A project `cli` registered for a fresh repo, its plan `docs` holding the nodes given
///
/// # Arguments
///
/// * `cx` - The served twin
/// * `ids` - The ids of the nodes to put, each a piece of work
async fn cli_project(cx: &Cx, ids: &[&str]) -> anyhow::Result<PathBuf> {
    // the repo, its project and its plan
    let repo = cx.repo("cli")?;
    cx.reef(&repo, &["project", "add", "cli"]).await?;
    cx.reef(&repo, &["plan", "new", "docs"]).await?;
    // each node put from a file of its own
    for id in ids {
        let file = cx.yaml(&format!("{id}.yml"), &work(id, &[]))?;
        cx.reef(&repo, &["node", "put", &file]).await?;
    }
    Ok(repo)
}

/// `reef project rm` removes a project only once it is confirmed: with no terminal to type its
/// name on, it says what would go and to pass `--yes`, and with `--yes` it removes it and says
/// what went; a name no project has is said so (C79)
#[tokio::test]
async fn the_cli_removes_a_project() -> anyhow::Result<()> {
    let cx = Cx::new("project-rm").await?;
    // a project of its own, with a plan
    let repo = cx.repo("doomed")?;
    let dir = repo.to_str().expect("the repo is a utf-8 path");
    cx.reef(&repo, &["project", "add", "doomed", "--repo", dir])
        .await?;
    cx.reef(&repo, &["plan", "new", "main", "--project", "doomed"])
        .await?;
    // with nobody at a terminal and no --yes, nothing goes, and it says what would
    let (_, error) = cx.failing(&repo, &["project", "rm", "doomed"]).await?;
    assert!(
        error.contains("removing `doomed` deletes plan `main`"),
        "{error}"
    );
    assert!(error.contains("pass --yes"), "{error}");
    let listed = cx.reef(&repo, &["project", "ls"]).await?;
    assert!(names(&listed).contains(&"doomed"), "{listed}");
    // a name no project has is said so
    let (_, error) = cx
        .failing(&repo, &["project", "rm", "nope", "--yes"])
        .await?;
    assert!(error.contains("no project is named `nope`"), "{error}");
    // with --yes it goes, saying what went, and is listed no more
    let out = cx
        .reef(&repo, &["project", "rm", "doomed", "--yes"])
        .await?;
    assert!(out.starts_with("removed `doomed` from "), "{out}");
    assert!(out.contains(": 1 plan (main) and 0 nodes"), "{out}");
    let listed = cx.reef(&repo, &["project", "ls"]).await?;
    assert!(!names(&listed).contains(&"doomed"), "{listed}");
    Ok(())
}

/// `reef plan rm` removes a plan only once it is confirmed: with no terminal to type its name on,
/// it says what would go and to pass `--yes`, and with `--yes` it removes it and says what went;
/// a name its project lists no plan of is said so, and a checkout whose branch only that plan
/// followed then picks as one on a branch no plan follows (C164)
#[tokio::test]
async fn the_cli_removes_a_plan() -> anyhow::Result<()> {
    let cx = Cx::new("plan-rm").await?;
    let repo = cx.ax.repo.clone();
    // `other` follows `b3`, and `demo` follows `b2`, which a linked worktree has checked out, and
    // holds B
    git::run(&repo, &["branch", "b2"])?;
    git::run(&repo, &["branch", "b3"])?;
    let linked = cx.ax.dir.join("b2-checkout");
    let linked_path = linked.to_str().expect("a utf-8 path");
    git::run(&repo, &["worktree", "add", "-q", linked_path, "b2"])?;
    cx.reef(&repo, &["plan", "new", "other", "--branch", "b3"])
        .await?;
    cx.reef(&repo, &["plan", "new", "demo", "--branch", "b2"])
        .await?;
    let b = cx.yaml("b.yml", &work("B", &[]))?;
    cx.reef(&linked, &["node", "put", &b]).await?;
    let got = cx.reef(&linked, &["node", "get", "B"]).await?;
    assert!(got.contains("id: B"), "{got}");
    // with nobody at a terminal and no --yes, nothing goes, and it says what would
    let (_, error) = cx.failing(&repo, &["plan", "rm", "demo"]).await?;
    assert!(
        error.contains("removing plan `reef/demo` deletes its nodes and pages"),
        "{error}"
    );
    assert!(error.contains("pass --yes"), "{error}");
    let listed = cx.reef(&repo, &["plan", "ls"]).await?;
    assert!(listed.contains("demo"), "{listed}");
    // a name its project lists no plan of is said so
    let (_, error) = cx.failing(&repo, &["plan", "rm", "nope", "--yes"]).await?;
    assert!(
        error.contains("no plan is named `nope` in `reef`"),
        "{error}"
    );
    // with --yes it goes, saying what went, and is listed no more, its project's other plans
    // still listed
    let out = cx.reef(&repo, &["plan", "rm", "demo", "--yes"]).await?;
    assert!(
        out.starts_with("removed plan `demo` from `reef` at "),
        "{out}"
    );
    assert!(out.contains(": 1 node"), "{out}");
    let listed = cx.reef(&repo, &["plan", "ls"]).await?;
    assert!(!listed.contains("demo"), "{listed}");
    assert!(
        listed.contains("central") && listed.contains("other"),
        "{listed}"
    );
    // and the checkout on `b2` picks none of the plans left, naming each one's branch
    let (_, error) = cx.failing(&linked, &["node", "get", "B"]).await?;
    assert!(error.contains("`other` (follows `b3`)"), "{error}");
    assert!(
        error.contains("this checkout's `b2` picks none of them"),
        "{error}"
    );
    Ok(())
}

/// A user's clone of a remote project's repo finds the project by its remote, apart from the
/// service's own clone: it puts, starts and captures the project's nodes there, and a doc
/// section it pushes can be linked once the project is fetched
#[tokio::test]
async fn a_clone_of_a_remote_project_starts_and_captures_its_nodes() -> anyhow::Result<()> {
    let cx = Cx::new("remote-clone").await?;
    // a repo published to a bare remote, registered by its URL from outside any checkout of it
    let design = "# Design\n\n## Old\n\nThe old words.\n";
    let (bare, _) = git::published(&cx.ax.dir.join("up"), &[("docs/design.md", design)])?;
    let url = format!("file://{}", bare.display());
    let out = cx
        .reef(&cx.ax.dir, &["project", "add", "up", "--url", &url])
        .await?;
    assert!(
        out.starts_with(&format!("registered `up` for {url} (`main` at ")),
        "{out}"
    );
    cx.reef(&cx.ax.dir, &["plan", "new", "docs", "--project", "up"])
        .await?;
    // a user's own clone of it, which the service never reads
    let bare_path = bare.to_str().expect("the remote is a utf-8 path");
    let mine = cx.ax.dir.join("mine");
    let mine_path = mine.to_str().expect("the case's dir is utf-8");
    git::run(&cx.ax.dir, &["clone", "-q", bare_path, mine_path])?;
    let mine = mine.canonicalize()?;
    // finds the project by its remote
    let shown = cx.reef(&mine, &["project", "show"]).await?;
    assert!(shown.starts_with("up ") && shown.contains(&url), "{shown}");
    // a node put from it, linking a section of the doc the service fetched
    let a = cx.yaml(
        "A.yml",
        &format!("{}docs: [docs/design.md#old]\n", work("A", &[])),
    )?;
    cx.reef(&mine, &["node", "put", &a]).await?;
    // started on a branch there, and its committed work captured from there
    git::run(&mine, &["checkout", "-q", "-b", "work"])?;
    let started = cx.reef(&mine, &["start", "A"]).await?;
    assert!(
        started.starts_with(&format!("started `A` in {}\n", mine.display())),
        "{started}"
    );
    git::write(&mine, "src/lib.rs", "fn a() {}\n")?;
    commit_all(&mine, "A")?;
    let captured = cx.reef(&mine, &["node", "capture"]).await?;
    assert!(
        captured.starts_with(&format!(
            "captured `A` as revision 1 in {}\n",
            mine.display()
        )),
        "{captured}"
    );
    // kept as the node's revision, its file the one the user's clone changed
    let client = cx.client()?;
    let node = PlanName::new("up", "docs")?.node("A")?;
    let revisions = client.revisions(&node).await?;
    let paths: Vec<&str> = revisions[0].files.iter().map(|file| file.path()).collect();
    assert_eq!((revisions.len(), paths), (1, vec!["src/lib.rs"]));
    // a section pushed from the clone can't be linked until the project is fetched
    let revised = format!("{design}\n## New\n\nA section of its own.\n");
    git::write(&mine, "docs/design.md", &revised)?;
    commit_all(&mine, "a new section")?;
    git::push(&mine)?;
    let b = cx.yaml(
        "B.yml",
        &format!("{}docs: [docs/design.md#new]\n", work("B", &[])),
    )?;
    let (_, refused) = cx.failing(&mine, &["node", "put", &b]).await?;
    assert!(refused.contains("design.md"), "{refused}");
    let fetched = cx.reef(&mine, &["project", "fetch"]).await?;
    assert!(
        fetched.starts_with("`up`'s `main` moved from "),
        "{fetched}"
    );
    cx.reef(&mine, &["node", "put", &b]).await?;
    // fetched again, it is where it was, and `ls` shows the remote at its tip
    let again = cx.reef(&mine, &["project", "fetch"]).await?;
    assert!(again.starts_with("`up`'s `main` is still at "), "{again}");
    let tip = git::run(&mine, &["rev-parse", "--short=7", "HEAD"])?;
    let listed = cx.reef(&mine, &["project", "ls"]).await?;
    assert!(
        listed.contains(&format!("{url} (`main` at {tip})")),
        "{listed}"
    );
    // a local project has nothing to fetch
    let (_, local) = cx.failing(&cx.ax.repo, &["project", "fetch"]).await?;
    assert!(local.contains("nothing to fetch"), "{local}");
    // and a checkout of another repo can't start the remote project's nodes by naming it
    let (_, elsewhere) = cx
        .failing(&cx.ax.repo, &["start", "B", "--project", "up"])
        .await?;
    assert!(
        elsewhere.contains("is not in project `up`'s repo"),
        "{elsewhere}"
    );
    Ok(())
}

/// `reef project hook` makes a remote project a push secret and says where its forge posts:
/// a delivery signed with what it printed fetches the push, and once `--remove` takes the secret
/// away, the same delivery is refused, while a local project has no webhook to hook (C78)
#[tokio::test]
async fn a_hooked_project_is_fetched_on_a_push() -> anyhow::Result<()> {
    let cx = Cx::new("hook").await?;
    // a repo published to a bare remote, registered by its URL
    let (bare, checkout) = git::published(&cx.ax.dir.join("up"), &[("README.md", "# Up\n")])?;
    let url = format!("file://{}", bare.display());
    cx.reef(&cx.ax.dir, &["project", "add", "up", "--url", &url])
        .await?;
    // hooked, it prints the webhook's URL as this reef reaches it, and the secret
    let out = cx
        .reef(&cx.ax.dir, &["project", "hook", "--project", "up"])
        .await?;
    assert!(out.starts_with("`up` has a new push secret:\n"), "{out}");
    let shown = |label: &str| {
        out.lines()
            .find_map(|line| line.trim().strip_prefix(label))
            .map(|value| value.trim().to_string())
    };
    let push = reef_api::paths::push("up");
    let hook = shown("URL ").expect("the URL is printed");
    assert!(
        hook.starts_with("https://") && hook.ends_with(&push),
        "{out}"
    );
    let secret = shown("secret ").expect("the secret is printed");
    assert!(out.contains("this host's loopback"), "{out}");
    // a push, and a delivery signed with that secret, fetches it
    git::write(&checkout, "README.md", "# Up, revised\n")?;
    git::run(&checkout, &["commit", "-qam", "revised"])?;
    let tip = git::push(&checkout)?;
    let body = br#"{"ref":"refs/heads/main"}"#;
    let signed = || {
        let signature = common::api_cases::push_signature(&secret, body);
        Some(("x-hub-signature-256", format!("sha256={signature}")))
    };
    let (status, answer) = common::api_cases::deliver(&cx.ax, "up", signed(), body).await?;
    assert_eq!(status, reqwest::StatusCode::OK, "{answer}");
    assert_eq!(answer["moved"]["to"], Value::String(tip), "{answer}");
    // hooked again, it says the old one is replaced
    let again = cx
        .reef(&cx.ax.dir, &["project", "hook", "--project", "up"])
        .await?;
    assert!(again.contains("replacing the one made before"), "{again}");
    // removed, nothing it signed is let through, and removing it again finds none
    let removed = cx
        .reef(
            &cx.ax.dir,
            &["project", "hook", "--remove", "--project", "up"],
        )
        .await?;
    assert_eq!(
        removed,
        "`up`'s push secret is removed, so its webhook fetches nothing\n"
    );
    let (status, _) = common::api_cases::deliver(&cx.ax, "up", signed(), body).await?;
    assert_eq!(status, reqwest::StatusCode::UNAUTHORIZED);
    let none = cx
        .reef(
            &cx.ax.dir,
            &["project", "hook", "--remove", "--project", "up"],
        )
        .await?;
    assert_eq!(none, "`up` had no push secret to remove\n");
    // and a local project is never fetched, so it has no webhook
    let (_, local) = cx.failing(&cx.ax.repo, &["project", "hook"]).await?;
    assert!(local.contains("has no push webhook"), "{local}");
    Ok(())
}

/// `reef project add --token-file` registers a private remote with its token, `reef project
/// token` rotates it from another file, sent as another user, and `--remove` takes it away, so
/// a fetch is refused; the listing says who set it, and nothing printed holds it (C159)
#[tokio::test]
async fn the_cli_registers_a_private_remote_with_a_token_file() -> anyhow::Result<()> {
    let cx = Cx::new("token").await?;
    // a private repo on a forge, and its token in a file beside the case, with a line ending
    let (bare, checkout) = git::published(&cx.ax.dir.join("up"), &[("README.md", "# Up\n")])?;
    let forge = common::forge::Forge::serve(&bare, "glpat-first").await?;
    std::fs::write(cx.ax.dir.join("token.txt"), "glpat-first\n")?;
    // registered with the file, named from the working directory, it says its token is kept
    let out = cx
        .reef(
            &cx.ax.dir,
            &[
                "project",
                "add",
                "up",
                "--url",
                &forge.url,
                "--token-file",
                "token.txt",
            ],
        )
        .await?;
    assert!(
        out.starts_with(&format!("registered `up` for {}", forge.url)),
        "{out}"
    );
    assert!(
        out.contains("its token is kept sealed, sent as `x-access-token`"),
        "{out}"
    );
    // the listing says who set it and when
    let listed = cx.reef(&cx.ax.dir, &["project", "ls"]).await?;
    assert!(
        listed.contains(&format!("token set by {TESTER}, ")),
        "{listed}"
    );
    // a `--token-user` with no token to send is refused before anything is sent
    let (_, error) = cx
        .failing(
            &cx.ax.dir,
            &[
                "project",
                "add",
                "other",
                "--url",
                &forge.url,
                "--token-user",
                "bot",
            ],
        )
        .await?;
    assert!(error.contains("`--token-user`"), "{error}");
    // the forge rotates its token, so a fetch fails, until `reef project token` sets the new one
    forge.rotate("glpat-second");
    git::write(&checkout, "README.md", "# Up, revised\n")?;
    git::run(&checkout, &["commit", "-qam", "revised"])?;
    git::push(&checkout)?;
    let (_, error) = cx
        .failing(&cx.ax.dir, &["project", "fetch", "--project", "up"])
        .await?;
    assert!(!error.contains("glpat"), "{error}");
    std::fs::write(cx.ax.dir.join("rotated.txt"), "glpat-second\n")?;
    let rotate = [
        "project",
        "token",
        "--token-file",
        "rotated.txt",
        "--user",
        "deploy-bot",
        "--project",
        "up",
    ];
    let out = cx.reef(&cx.ax.dir, &rotate).await?;
    assert_eq!(
        out,
        format!("`up`'s token is replaced (it reaches `{}`)\n", forge.url)
    );
    let fetched = cx
        .reef(&cx.ax.dir, &["project", "fetch", "--project", "up"])
        .await?;
    assert!(!fetched.contains("glpat"), "{fetched}");
    assert_eq!(forge.users().last().map(String::as_str), Some("deploy-bot"));
    // a token the forge doesn't take is refused with git's word, and the kept one stays
    std::fs::write(cx.ax.dir.join("wrong.txt"), "glpat-wrong\n")?;
    let (_, error) = cx
        .failing(
            &cx.ax.dir,
            &[
                "project",
                "token",
                "--token-file",
                "wrong.txt",
                "--project",
                "up",
            ],
        )
        .await?;
    assert!(error.contains("doesn't reach"), "{error}");
    assert!(!error.contains("glpat-wrong"), "{error}");
    // removed, the fetch is refused, and removing it again finds none
    let out = cx
        .reef(
            &cx.ax.dir,
            &["project", "token", "--remove", "--project", "up"],
        )
        .await?;
    assert_eq!(
        out,
        "`up`'s token is removed, so the service fetches it as its own account\n"
    );
    cx.failing(&cx.ax.dir, &["project", "fetch", "--project", "up"])
        .await?;
    let out = cx
        .reef(
            &cx.ax.dir,
            &["project", "token", "--remove", "--project", "up"],
        )
        .await?;
    assert_eq!(out, "`up` had no token to remove\n");
    let listed = cx.reef(&cx.ax.dir, &["project", "ls"]).await?;
    assert!(!listed.contains("token set"), "{listed}");
    // and a local project takes none
    let (_, local) = cx
        .failing(
            &cx.ax.repo,
            &["project", "token", "--token-file", "../token.txt"],
        )
        .await?;
    assert!(local.contains("takes no token"), "{local}");
    Ok(())
}

/// Two nodes started at once in two worktrees are recorded apart: each its own worktree,
/// branch and start, its own uncommitted work in it, and each worktree on its own node
#[tokio::test]
async fn two_worktrees_at_once_are_recorded_apart() -> anyhow::Result<()> {
    let cx = Cx::new("start-apart").await?;
    let repo = cli_project(&cx, &["A", "B"]).await?;
    // a file on main, then a worktree for each node, each with work left uncommitted
    let main = git::commit(&repo, "base.txt", "base\n", "base")?;
    let a = git::worktree(&repo, &cx.ax.dir.join("cli-a"))?;
    let b = git::worktree(&repo, &cx.ax.dir.join("cli-b"))?;
    std::fs::write(a.join("a.txt"), "A's, uncommitted\n")?;
    std::fs::write(b.join("base.txt"), "base, as B left it\n")?;
    // both started at once, each from its own worktree
    let (started_a, started_b) =
        tokio::join!(cx.reef(&a, &["start", "A"]), cx.reef(&b, &["start", "B"]));
    let (started_a, started_b) = (started_a?, started_b?);
    assert!(
        started_a.starts_with(&format!("started `A` in {}\n", a.display())),
        "{started_a}"
    );
    assert!(started_a.contains("`A` is in-progress"), "{started_a}");
    assert!(started_b.contains("`B` is in-progress"), "{started_b}");
    // each worktree is on its own node, on its own branch, both forked from main
    let on_a = cx.reef(&a, &["work"]).await?;
    let on_b = cx.reef(&b, &["work"]).await?;
    assert_eq!(field(&on_a, "node"), "cli/docs/A");
    assert_eq!(field(&on_b, "node"), "cli/docs/B");
    assert_eq!(field(&on_a, "worktree"), a.display().to_string());
    assert_eq!(field(&on_b, "worktree"), b.display().to_string());
    assert_eq!(field(&on_a, "branch"), "cli-a");
    assert_eq!(field(&on_b, "branch"), "cli-b");
    for on in [&on_a, &on_b] {
        assert_eq!(field(on, "base"), "main");
        assert_eq!(field(on, "start"), main);
        assert_eq!(field(on, "fork"), main);
    }
    // a record read by name, from any worktree, is the same one
    assert_eq!(cx.reef(&b, &["work", "A"]).await?, on_a);
    assert_eq!(cx.reef(&repo, &["work", "B"]).await?, on_b);
    // each start's tree holds its own worktree's uncommitted work, and none of the other's
    let (tree_a, tree_b) = (field(&on_a, "tree"), field(&on_b, "tree"));
    let files = |tree: &str| git::run(&repo, &["ls-tree", "-r", "--name-only", tree]);
    let base = |tree: &str| git::run(&repo, &["cat-file", "blob", &format!("{tree}:base.txt")]);
    assert_eq!(files(tree_a)?, "a.txt\nbase.txt");
    assert_eq!(files(tree_b)?, "base.txt");
    assert_eq!(base(tree_a)?, "base");
    assert_eq!(base(tree_b)?, "base, as B left it");
    // each pinned under its own ref, which every worktree of the repo shares
    for (id, tree) in [("A", tree_a), ("B", tree_b)] {
        let pin = format!("refs/reef/start/docs/{id}");
        assert_eq!(
            git::run(&repo, &["rev-parse", &format!("{pin}^{{tree}}")])?,
            tree
        );
        assert_eq!(git::run(&repo, &["rev-parse", &format!("{pin}^")])?, main);
    }
    // neither worktree's index was touched
    assert_eq!(git::run(&a, &["status", "--porcelain"])?, "?? a.txt");
    assert_eq!(git::run(&b, &["status", "--porcelain"])?, "M base.txt");
    // and both are in progress
    for id in ["A", "B"] {
        let got = cx.reef(&repo, &["node", "get", id]).await?;
        assert!(got.contains("status: in-progress"), "{got}");
    }
    Ok(())
}

/// A node's start still reads after its branch is rebased and git is pruned: its pin keeps the
/// start's commit and tree, which nothing else does
#[tokio::test]
async fn start_reads_after_a_rebase_and_a_prune() -> anyhow::Result<()> {
    let cx = Cx::new("start-pruned").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    // an earlier node's commit on a branch off main, and work it left uncommitted
    git::run(&repo, &["checkout", "-q", "-b", "nodes"])?;
    let earlier = git::commit(&repo, "earlier.txt", "an earlier node\n", "earlier")?;
    std::fs::write(repo.join("left.txt"), "left uncommitted\n")?;
    // A started there, its start the earlier node's commit and what it left
    cx.reef(&repo, &["start", "A"]).await?;
    let record = cx.reef(&repo, &["work", "A"]).await?;
    assert_eq!(field(&record, "start"), earlier);
    let tree = field(&record, "tree").to_string();
    // then A's work committed with what was left, and main moving on
    std::fs::write(repo.join("a.txt"), "A's work\n")?;
    git::run(&repo, &["add", "-A"])?;
    git::run(&repo, &["commit", "-q", "-m", "A"])?;
    git::run(&repo, &["checkout", "-q", "main"])?;
    git::commit(&repo, "main.txt", "main moved on\n", "main")?;
    // the branch rebased onto main, which rewrites the earlier node's commit
    git::run(&repo, &["checkout", "-q", "nodes"])?;
    git::run(&repo, &["rebase", "-q", "main"])?;
    let rewritten = !git::succeeds(&repo, &["merge-base", "--is-ancestor", &earlier, "nodes"])?;
    assert!(rewritten, "the rebase left {earlier} on the branch");
    // nothing but the pin left naming the start: every reflog expired, and git pruned
    let prune = || -> anyhow::Result<()> {
        git::run(&repo, &["update-ref", "-d", "ORIG_HEAD"])?;
        git::run(&repo, &["reflog", "expire", "--expire=now", "--all"])?;
        git::run(&repo, &["gc", "-q", "--prune=now"])?;
        Ok(())
    };
    prune()?;
    // the start's commit and its tree are still there, and the record reads as it did
    assert!(git::succeeds(&repo, &["cat-file", "-e", &earlier])?);
    assert!(git::succeeds(&repo, &["cat-file", "-e", &tree])?);
    let files = git::run(&repo, &["ls-tree", "-r", "--name-only", &tree])?;
    assert_eq!(files, "earlier.txt\nleft.txt");
    assert_eq!(cx.reef(&repo, &["work", "A"]).await?, record);
    // without the pin, the same prune takes both
    git::run(&repo, &["update-ref", "-d", "refs/reef/start/docs/A"])?;
    git::run(&repo, &["checkout", "-q", "nodes"])?;
    prune().or_else(|_| {
        // ORIG_HEAD is already gone the second time
        git::run(&repo, &["reflog", "expire", "--expire=now", "--all"])?;
        git::run(&repo, &["gc", "-q", "--prune=now"]).map(|_| ())
    })?;
    assert!(!git::succeeds(&repo, &["cat-file", "-e", &tree])?);
    assert!(!git::succeeds(&repo, &["cat-file", "-e", &earlier])?);
    Ok(())
}

/// A start's base is `--base`, the repo's default, or the upstream of the base branch it is on,
/// and a start it can't record is refused, leaving the node's pin and record as they were
#[tokio::test]
async fn start_takes_its_base_and_refuses_what_it_cant_record() -> anyhow::Result<()> {
    let cx = Cx::new("start-base").await?;
    let repo = cli_project(&cx, &["A", "B", "C"]).await?;
    let group = cx.yaml("G.yml", GROUP)?;
    cx.reef(&repo, &["node", "put", &group]).await?;
    let main = git::run(&repo, &["rev-parse", "HEAD"])?;
    // on main with no upstream, nothing brings other work in
    let on_main = cx.reef(&repo, &["start", "A"]).await?;
    assert_eq!(field(&on_main, "branch"), "main");
    assert_eq!(field(&on_main, "base"), "none");
    assert_eq!(field(&on_main, "fork"), "none");
    let record = cx.reef(&repo, &["work", "A"]).await?;
    // on main tracking an upstream no fetch made, the upstream is the base
    git::run(&repo, &["remote", "add", "origin", "/nowhere/at/all"])?;
    git::run(&repo, &["update-ref", "refs/remotes/origin/main", &main])?;
    git::run(&repo, &["branch", "-q", "--set-upstream-to=origin/main"])?;
    let tracking = cx.reef(&repo, &["start", "B"]).await?;
    assert_eq!(field(&tracking, "base"), "origin/main");
    assert_eq!(field(&tracking, "fork"), main);
    // a base named is the base, on any branch
    git::run(&repo, &["checkout", "-q", "-b", "side"])?;
    let side = git::commit(&repo, "s.txt", "side\n", "side")?;
    git::run(&repo, &["branch", "-q", "other", &main])?;
    let named = cx.reef(&repo, &["start", "C", "--base", "other"]).await?;
    assert_eq!(field(&named, "base"), "other");
    assert_eq!(field(&named, "start"), side);
    assert_eq!(field(&named, "fork"), main);
    // refused, each saying why: started already, a base that names nothing, a group, a node
    // not in the plan, and a checkout of another project's repo
    let pin = git::run(&repo, &["rev-parse", "refs/reef/start/docs/A"])?;
    let (_, again) = cx.failing(&repo, &["start", "A"]).await?;
    assert!(again.contains("was started already"), "{again}");
    assert!(again.contains("--restart"), "{again}");
    let (_, base) = cx
        .failing(&repo, &["start", "A", "--restart", "--base", "nope"])
        .await?;
    assert!(base.contains("`--base nope`"), "{base}");
    let (_, grouped) = cx.failing(&repo, &["start", "G"]).await?;
    assert!(grouped.contains("is a group"), "{grouped}");
    let (_, missing) = cx.failing(&repo, &["start", "Z"]).await?;
    assert!(
        missing.contains("`Z` is not a node of `cli/docs`"),
        "{missing}"
    );
    let elsewhere = ["start", "A", "--restart", "--project", "cli"];
    let (_, other) = cx.failing(&cx.ax.repo, &elsewhere).await?;
    assert!(other.contains("is not in project `cli`'s repo"), "{other}");
    // none of which moved A's pin or its record
    assert_eq!(
        git::run(&repo, &["rev-parse", "refs/reef/start/docs/A"])?,
        pin
    );
    assert_eq!(cx.reef(&repo, &["work", "A"]).await?, record);
    // A started again from here replaces its record and its pin, and this worktree is on it
    let restarted = cx.reef(&repo, &["start", "A", "--restart"]).await?;
    assert_eq!(field(&restarted, "branch"), "side");
    assert_ne!(
        git::run(&repo, &["rev-parse", "refs/reef/start/docs/A"])?,
        pin
    );
    assert_eq!(
        field(&cx.reef(&repo, &["work"]).await?, "node"),
        "cli/docs/A"
    );
    // and a worktree where nothing started says so
    let fresh = git::worktree(&repo, &cx.ax.dir.join("cli-fresh"))?;
    let (_, none) = cx.failing(&fresh, &["work"]).await?;
    assert!(
        none.contains("no node of `cli` has been started in"),
        "{none}"
    );
    Ok(())
}

#[path = "../../../crates/reef/tests/support/oracle.rs"]
mod oracle;

/// A node's changes as the service keeps them: each revision, and each of its files fetched
///
/// # Arguments
///
/// * `cx` - The served twin
/// * `id` - The node's id in `cli/docs`
async fn changes_of(
    cx: &Cx,
    id: &str,
) -> anyhow::Result<Vec<(reef_api::Revision, Vec<reef_api::FileDiff>)>> {
    // a client of the case's service, as the CLI makes one
    let client = cx.client()?;
    let node = PlanName::new("cli", "docs")?.node(id)?;
    // every revision, then every file each lists
    let mut changes = Vec::new();
    for revision in client.revisions(&node).await? {
        let mut files = Vec::with_capacity(revision.files.len());
        for file in &revision.files {
            let read = client
                .revision_file(&node, revision.revision, file.path())
                .await?;
            files.push(read.expect("a file its revision lists reads"));
        }
        changes.push((revision, files));
    }
    Ok(changes)
}

/// Writes files into a worktree, making their directories
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `files` - Each file's path and what it holds
fn write_files_in(dir: &Path, files: &[(&str, &[u8])]) -> anyhow::Result<()> {
    for (path, bytes) in files {
        // its directory first, as git would check it out
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().expect("a file is in a directory"))?;
        std::fs::write(path, bytes)?;
    }
    Ok(())
}

/// Commits everything in a worktree, returning the commit
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `message` - The commit's message
fn commit_all(dir: &Path, message: &str) -> anyhow::Result<String> {
    // stage it all, then commit it
    git::run(dir, &["add", "-A"])?;
    git::run(dir, &["commit", "-q", "-m", message])?;
    git::run(dir, &["rev-parse", "HEAD"])
}

/// A file of numbered lines, each `line N`, for edits that leave most of it alone
///
/// # Arguments
///
/// * `count` - How many lines
fn numbered(count: usize) -> String {
    (1..=count).map(|n| format!("line {n}\n")).collect()
}

/// A captured diff matches `git diff` of its base and head when it is taken: committed and
/// uncommitted changes of every kind, each file as the service serves it, and a capture taken
/// again of the same work is unchanged
#[tokio::test]
async fn a_capture_matches_git_diff_when_taken() -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let cx = Cx::new("capture-diff").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    // a base on main holding every kind of file a change can touch
    write_files_in(
        &repo,
        &[
            ("edited.txt", numbered(40).as_bytes()),
            ("gone.txt", b"to be deleted\n"),
            ("renamed.txt", numbered(20).as_bytes()),
            ("run.sh", b"#!/bin/sh\necho hi\n"),
            ("blob.bin", b"\x00\x01 binary\n"),
            ("crlf.txt", b"one\r\ntwo\r\n"),
            ("no newline.txt", b"first\nlast"),
        ],
    )?;
    commit_all(&repo, "base")?;
    // A started on a branch off it
    git::run(&repo, &["checkout", "-q", "-b", "work"])?;
    cx.reef(&repo, &["start", "A"]).await?;
    // some of A's work committed: an edit, a delete, a rename and a mode change
    let edited = numbered(40).replace("line 3\n", "line three\n");
    write_files_in(&repo, &[("edited.txt", edited.as_bytes())])?;
    std::fs::remove_file(repo.join("gone.txt"))?;
    std::fs::rename(repo.join("renamed.txt"), repo.join("now named.txt"))?;
    let mut mode = std::fs::metadata(repo.join("run.sh"))?.permissions();
    mode.set_mode(0o755);
    std::fs::set_permissions(repo.join("run.sh"), mode)?;
    commit_all(&repo, "A, part one")?;
    // and some left uncommitted: binary, CRLF and no-final-newline edits, and a staged new file
    write_files_in(
        &repo,
        &[
            ("blob.bin", b"\x00\x02 binary, changed\n"),
            ("crlf.txt", b"one\r\n2\r\n"),
            ("no newline.txt", b"first\nlast, edited"),
            ("src/new.rs", b"fn main() {}\n"),
        ],
    )?;
    git::run(&repo, &["add", "src/new.rs"])?;
    // captured from the worktree, as revision 1
    let out = cx.reef(&repo, &["node", "capture"]).await?;
    assert!(
        out.starts_with(&format!(
            "captured `A` as revision 1 in {}\n",
            repo.display()
        )),
        "{out}"
    );
    assert!(out.contains(", the start\n"), "{out}");
    // what the service keeps is git's diff of the capture's base and tree, file for file
    let changes = changes_of(&cx, "A").await?;
    let [(revision, files)] = &changes[..] else {
        panic!("one capture kept {} revisions", changes.len());
    };
    assert_eq!(field(&out, "tree"), revision.shas.tree);
    assert_eq!(
        field(&out, "head"),
        git::run(&repo, &["rev-parse", "HEAD"])?
    );
    // the outline is reef's, not git's: only the Rust file has one, and the rest is git's
    let outlined: Vec<&str> = files
        .iter()
        .filter(|file| file.outline.is_some())
        .map(|file| file.path())
        .collect();
    assert_eq!(outlined, ["src/new.rs"]);
    let new_rs = files.iter().find(|file| file.path() == "src/new.rs");
    let items = &new_rs.and_then(|file| file.outline.as_ref()).unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!(
        (items[0].label(), items[0].change),
        ("fn main".to_string(), reef_api::ItemChange::Added)
    );
    let unoutlined: Vec<reef_api::FileDiff> = files
        .iter()
        .map(|file| reef_api::FileDiff {
            outline: None,
            ..file.clone()
        })
        .collect();
    let expected = oracle::git_diff(&repo, &revision.shas.base, &revision.shas.tree);
    assert_eq!(unoutlined, expected);
    let paths: Vec<&str> = files.iter().map(|file| file.path()).collect();
    assert_eq!(
        paths,
        [
            "blob.bin",
            "crlf.txt",
            "edited.txt",
            "gone.txt",
            "no newline.txt",
            "now named.txt",
            "run.sh",
            "src/new.rs"
        ]
    );
    // and the summary it lists is each file's own
    let summaries: Vec<reef_api::FileSummary> = files.iter().map(|file| file.summary()).collect();
    assert_eq!(revision.files, summaries);
    // the same work captured again, by id too, is unchanged and adds no revision
    let again = cx.reef(&repo, &["node", "capture", "A"]).await?;
    assert!(
        again.starts_with("`A` is unchanged since revision 1\n"),
        "{again}"
    );
    assert_eq!(changes_of(&cx, "A").await?.len(), 1);
    let record = cx.reef(&repo, &["work", "A"]).await?;
    assert_eq!(field(&record, "captures"), "2");
    // and capturing left the user's own staging as it was
    let status = git::run(&repo, &["status", "--porcelain"])?;
    let lines: Vec<&str> = status.lines().map(str::trim).collect();
    assert!(lines.contains(&"A  src/new.rs"), "{status}");
    assert!(lines.contains(&"M blob.bin"), "{status}");
    Ok(())
}

/// A capture outlines each Rust file from both of its sides, and the service keeps the outline
/// with the file and in its revision's listing: a struct's field and its impl's methods under
/// the struct, a fn removed and a struct added alone, and a file with no grammar has none
#[tokio::test]
async fn a_capture_outlines_its_rust_files() -> anyhow::Result<()> {
    use reef_api::ItemChange::{Added, Changed, Removed};
    let cx = Cx::new("capture-outline").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    // a base with a struct, its impl and a loose fn, and a file no grammar reads
    let base = "\
pub struct Scaler {
    count: u32,
}

impl Scaler {
    pub fn run(&self) -> u32 {
        self.count
    }
}

fn gone() {}
";
    write_files_in(
        &repo,
        &[
            ("src/scaler.rs", base.as_bytes()),
            ("notes.md", b"# Notes\n"),
        ],
    )?;
    commit_all(&repo, "base")?;
    git::run(&repo, &["checkout", "-q", "-b", "work"])?;
    cx.reef(&repo, &["start", "A"]).await?;
    // a field added, a method changed and one added, the fn removed and a struct added
    let edited = "\
pub struct Scaler {
    count: u32,
    rate: u32,
}

impl Scaler {
    pub fn run(&self) -> u32 {
        self.count * self.rate
    }

    pub fn stop(&self) {}
}

struct Fresh;
";
    write_files_in(
        &repo,
        &[
            ("src/scaler.rs", edited.as_bytes()),
            ("notes.md", b"# Notes\n\nMore.\n"),
        ],
    )?;
    cx.reef(&repo, &["node", "capture"]).await?;
    // the file as served holds its outline, and its revision's listing the same
    let changes = changes_of(&cx, "A").await?;
    let (revision, files) = &changes[0];
    let scaler = files
        .iter()
        .find(|file| file.path() == "src/scaler.rs")
        .unwrap();
    let outline = scaler.outline.as_ref().expect("the Rust file is outlined");
    assert_eq!(outline.language, "rust");
    let items: Vec<(String, Option<&str>, reef_api::ItemChange, u32, u32)> = outline
        .items
        .iter()
        .map(|item| {
            (
                item.label(),
                item.owner.as_ref().map(|owner| owner.name.as_str()),
                item.change,
                item.added,
                item.removed,
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            ("struct Scaler".to_string(), None, Changed, 1, 0),
            ("fn run".to_string(), Some("Scaler"), Changed, 1, 1),
            ("fn stop".to_string(), Some("Scaler"), Added, 2, 0),
            ("fn gone".to_string(), None, Removed, 0, 1),
            ("struct Fresh".to_string(), None, Added, 1, 0),
        ]
    );
    let listed = revision
        .files
        .iter()
        .find(|file| file.path() == "src/scaler.rs")
        .unwrap();
    assert_eq!(listed.outline.as_ref(), Some(outline));
    // and the markdown has none
    let notes = files.iter().find(|file| file.path() == "notes.md").unwrap();
    assert!(notes.outline.is_none());
    Ok(())
}

/// A seal leaves out untracked files no commit or add took, and keeps those its base has: a
/// `__pycache__` the node's run left stays out, a staged file goes in, and what the start left
/// untracked is the start's, not shown as deleted
#[tokio::test]
async fn a_seal_leaves_out_untracked_files() -> anyhow::Result<()> {
    let cx = Cx::new("capture-untracked").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    git::commit(&repo, "a.py", "print(1)\n", "base")?;
    // an earlier node's work left untracked, which A's start takes along
    git::run(&repo, &["checkout", "-q", "-b", "work"])?;
    write_files_in(&repo, &[("left.txt", b"left by an earlier node\n")])?;
    cx.reef(&repo, &["start", "A"]).await?;
    // A edits what is tracked and what was left, stages one new file and runs its code
    write_files_in(
        &repo,
        &[
            ("a.py", b"print(2)\n"),
            ("left.txt", b"left, then edited\n"),
            ("b.py", b"print(3)\n"),
            ("__pycache__/a.cpython-312.pyc", b"\x00bytecode"),
            ("notes.txt", b"never added\n"),
        ],
    )?;
    git::run(&repo, &["add", "b.py"])?;
    cx.reef(&repo, &["node", "capture"]).await?;
    // the revision holds the tracked, the staged and the start's own, and no other
    let changes = changes_of(&cx, "A").await?;
    let (revision, files) = &changes[0];
    let paths: Vec<(&str, reef_api::FileStatus)> = files
        .iter()
        .map(|file| (file.path(), file.status))
        .collect();
    use reef_api::FileStatus::{Added, Modified};
    assert_eq!(
        paths,
        [("a.py", Modified), ("b.py", Added), ("left.txt", Modified)]
    );
    // and it is still git's diff of its base and tree
    let expected = oracle::git_diff(&repo, &revision.shas.base, &revision.shas.tree);
    assert_eq!(files, &expected);
    Ok(())
}

/// The variable naming what the no-git case's child captures: its config, its credentials and
/// its worktree, a line each
const NO_GIT_CHILD: &str = "REEF_TEST_NO_GIT_CAPTURE";

/// Captures a node as the no-git case's child, whose `PATH` holds no git binary: from the
/// worktree, config and credentials its variable names
///
/// # Arguments
///
/// * `named` - The variable's value
async fn capture_with_no_git(named: &str) -> anyhow::Result<()> {
    // what the parent named, a line each
    let mut lines = named.lines();
    let (Some(conf), Some(credentials), Some(repo)) = (lines.next(), lines.next(), lines.next())
    else {
        anyhow::bail!("{NO_GIT_CHILD} names a config, credentials and a worktree: {named:?}");
    };
    // the case holds only if no git can be run from here
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        anyhow::ensure!(!dir.join("git").exists(), "{} holds git", dir.display());
    }
    let spawned = std::process::Command::new("git").arg("--version").output();
    anyhow::ensure!(spawned.is_err(), "git ran with no git on the PATH");
    // the capture, as typed in the worktree
    let line = [
        "reef",
        "--conf",
        conf,
        "--credentials",
        credentials,
        "node",
        "capture",
    ];
    let mut out = Vec::new();
    reef::run(reef::Cli::from_args(line)?, Path::new(repo), &mut out).await?;
    Ok(())
}

/// A capture succeeds with no git binary on the PATH: the case's child, run with a PATH that
/// holds none, captures a node whose start git made, and its revision is the seal and the diff
/// git's CLI takes of the same worktree
#[tokio::test]
async fn a_capture_needs_no_git_binary() -> anyhow::Result<()> {
    // the child only captures, from what its parent set up
    if let Ok(named) = std::env::var(NO_GIT_CHILD) {
        return capture_with_no_git(&named).await;
    }
    let cx = Cx::new("capture-no-git").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    git::commit(&repo, "a.py", "print(1)\n", "base")?;
    git::commit(&repo, "gone.txt", "to be deleted\n", "more")?;
    // an earlier node's work left untracked, which A's start takes along
    git::run(&repo, &["checkout", "-q", "-b", "work"])?;
    write_files_in(&repo, &[("left.txt", b"left by an earlier node\n")])?;
    cx.reef(&repo, &["start", "A"]).await?;
    // A edits, stages, deletes and runs, and edits what was left
    write_files_in(
        &repo,
        &[
            ("a.py", b"print(2)\n"),
            ("b.py", b"print(3)\n"),
            ("left.txt", b"left, then edited\n"),
            ("__pycache__/a.cpython-312.pyc", b"\x00bytecode"),
        ],
    )?;
    git::run(&repo, &["add", "b.py"])?;
    std::fs::remove_file(repo.join("gone.txt"))?;
    // this test binary again, running this case alone, with a PATH that holds no git
    let empty = cx.ax.dir.join("no-git-path");
    std::fs::create_dir_all(&empty)?;
    let named = [cx.conf.as_path(), cx.credentials.as_path(), repo.as_path()]
        .map(|path| path.display().to_string())
        .join("\n");
    let exe = std::env::current_exe()?;
    let child = tokio::task::spawn_blocking(move || {
        std::process::Command::new(exe)
            .args(["a_capture_needs_no_git_binary", "--exact", "--nocapture"])
            .env("PATH", &empty)
            .env(NO_GIT_CHILD, named)
            .output()
    })
    .await??;
    anyhow::ensure!(
        child.status.success(),
        "the child failed: {}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    // its revision holds A's own, as git's CLI seals and diffs the same worktree
    let changes = changes_of(&cx, "A").await?;
    anyhow::ensure!(changes.len() == 1, "{} revisions", changes.len());
    let (revision, files) = &changes[0];
    assert_eq!(
        revision.shas.tree,
        oracle::git_seal(&repo, &revision.shas.base)
    );
    let paths: Vec<(&str, reef_api::FileStatus)> = files
        .iter()
        .map(|file| (file.path(), file.status))
        .collect();
    use reef_api::FileStatus::{Added, Deleted, Modified};
    assert_eq!(
        paths,
        [
            ("a.py", Modified),
            ("b.py", Added),
            ("gone.txt", Deleted),
            ("left.txt", Modified)
        ]
    );
    assert_eq!(
        files,
        &oracle::git_diff(&repo, &revision.shas.base, &revision.shas.tree)
    );
    Ok(())
}

/// A node's changes still read after its commits are squashed and its branch deleted: its
/// worktree, branch and pin gone, every reflog expired and git pruned, the heads it read no
/// longer resolve, and every revision and file reads back as it was
#[tokio::test]
async fn changes_read_after_a_squash_and_a_deleted_branch() -> anyhow::Result<()> {
    let cx = Cx::new("capture-squash").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    git::commit(&repo, "base.txt", "base\n", "base")?;
    // A worked in a worktree of its own, two commits of it, then captured
    let a = git::worktree(&repo, &cx.ax.dir.join("cli-a"))?;
    cx.reef(&a, &["start", "A"]).await?;
    let first = git::commit(&a, "a.txt", "A's first\n", "A one")?;
    let second = git::commit(&a, "a.txt", "A's first\nA's second\n", "A two")?;
    cx.reef(&a, &["node", "capture"]).await?;
    let before = changes_of(&cx, "A").await?;
    assert_eq!(before[0].0.shas.head, second);
    // A squash-merged into main, then its worktree, branch and pin deleted
    git::run(&repo, &["merge", "--squash", "-q", "cli-a"])?;
    git::run(&repo, &["commit", "-q", "-m", "A, squashed"])?;
    git::run(
        &repo,
        &["worktree", "remove", "--force", a.to_str().expect("utf-8")],
    )?;
    git::run(&repo, &["branch", "-q", "-D", "cli-a"])?;
    git::run(&repo, &["update-ref", "-d", "refs/reef/start/docs/A"])?;
    // every reflog expired and git pruned, so the commits A's capture read are gone, and only
    // its tree is left, as the squash's own
    git::run(&repo, &["reflog", "expire", "--expire=now", "--all"])?;
    git::run(&repo, &["gc", "-q", "--prune=now"])?;
    for gone in [&first, &second] {
        assert!(
            !git::succeeds(&repo, &["cat-file", "-e", gone])?,
            "{gone} survived the prune"
        );
    }
    let squashed = git::run(&repo, &["rev-parse", "main^{tree}"])?;
    assert_eq!(before[0].0.shas.tree, squashed);
    // and every revision and file reads back byte for byte
    let after = changes_of(&cx, "A").await?;
    assert_eq!(
        serde_json::to_string(&after)?,
        serde_json::to_string(&before)?
    );
    Ok(())
}

/// A node's diff holds only its own changes after its branch is rebased onto a newer base: in a
/// row on one branch, its start is carried over what main brought in, and a rebase conflict in
/// an earlier node's file is named on the revision
#[tokio::test]
async fn a_rebased_node_holds_only_its_own_changes() -> anyhow::Result<()> {
    let cx = Cx::new("capture-rebase").await?;
    let repo = cli_project(&cx, &["A", "B"]).await?;
    // rebases make commits, so the repo names who makes them
    git::run(&repo, &["config", "user.name", "reef"])?;
    git::run(&repo, &["config", "user.email", "reef@example.invalid"])?;
    git::commit(&repo, "shared.txt", "one\ntwo\nthree\n", "base")?;
    // an earlier node's commit on a branch of nodes in a row, then A's start and work
    git::run(&repo, &["checkout", "-q", "-b", "nodes"])?;
    git::commit(&repo, "earlier.txt", "an earlier node\n", "earlier")?;
    cx.reef(&repo, &["start", "A"]).await?;
    git::commit(&repo, "a.txt", "A's work\n", "A")?;
    // main moves on with another node's change, and the branch is rebased onto it
    git::run(&repo, &["checkout", "-q", "main"])?;
    git::commit(&repo, "main.txt", "main moved on\n", "main")?;
    git::run(&repo, &["checkout", "-q", "nodes"])?;
    git::run(&repo, &["rebase", "-q", "main"])?;
    // A's capture holds A's file alone, its start carried over what main brought in
    let out = cx.reef(&repo, &["node", "capture", "A"]).await?;
    assert!(out.contains(", the start carried forward\n"), "{out}");
    assert!(!out.contains("conflicts"), "{out}");
    let changes = changes_of(&cx, "A").await?;
    let (revision, files) = &changes[0];
    let paths: Vec<&str> = files.iter().map(|file| file.path()).collect();
    assert_eq!(paths, ["a.txt"]);
    assert_eq!(
        files,
        &oracle::git_diff(&repo, &revision.shas.base, &revision.shas.tree)
    );
    assert_eq!(
        revision.shas.merge_base.as_deref(),
        Some(git::run(&repo, &["rev-parse", "main"])?.as_str())
    );
    // B starts where A left off, after an earlier node's edit of the shared file
    git::commit(
        &repo,
        "shared.txt",
        "one\nours\nthree\n",
        "A's last, in the shared file",
    )?;
    cx.reef(&repo, &["start", "B"]).await?;
    git::commit(&repo, "b.txt", "B's work\n", "B")?;
    // main changes the same line, and the rebase's conflict is resolved by hand
    git::run(&repo, &["checkout", "-q", "main"])?;
    git::commit(&repo, "shared.txt", "one\ntheirs\nthree\n", "main's edit")?;
    git::run(&repo, &["checkout", "-q", "nodes"])?;
    assert!(!git::succeeds(&repo, &["rebase", "-q", "main"])?);
    std::fs::write(repo.join("shared.txt"), "one\nresolved\nthree\n")?;
    git::run(&repo, &["add", "shared.txt"])?;
    git::run(&repo, &["-c", "core.editor=true", "rebase", "--continue"])?;
    // B's revision names the conflicted file, whose resolution its diff holds beside B's file
    let out = cx.reef(&repo, &["node", "capture", "B"]).await?;
    assert_eq!(field(&out, "conflicts"), "shared.txt");
    let changes = changes_of(&cx, "B").await?;
    let (revision, files) = &changes[0];
    assert_eq!(revision.conflicts, ["shared.txt"]);
    let paths: Vec<&str> = files.iter().map(|file| file.path()).collect();
    assert_eq!(paths, ["b.txt", "shared.txt"]);
    Ok(())
}

/// A capture is refused, saying why, where nothing was started, for a node worked elsewhere or
/// never started, and once its start's tree is pruned
#[tokio::test]
async fn capture_refuses_what_it_cant_take() -> anyhow::Result<()> {
    let cx = Cx::new("capture-refused").await?;
    let repo = cli_project(&cx, &["A", "B"]).await?;
    // nothing started in the repo yet
    let (_, none) = cx.failing(&repo, &["node", "capture"]).await?;
    assert!(
        none.contains("no node of `cli` has been started in"),
        "{none}"
    );
    // A started in a worktree of its own is captured there, not here
    let a = git::worktree(&repo, &cx.ax.dir.join("cli-a"))?;
    std::fs::write(a.join("wip.txt"), "A's, uncommitted\n")?;
    cx.reef(&a, &["start", "A"]).await?;
    let (_, elsewhere) = cx.failing(&repo, &["node", "capture", "A"]).await?;
    assert!(
        elsewhere.contains(&format!("`A` is worked in {}, not here", a.display())),
        "{elsewhere}"
    );
    // B was never started
    let (_, never) = cx.failing(&a, &["node", "capture", "B"]).await?;
    assert!(never.contains("`B` has not been started"), "{never}");
    // A's pin deleted and git pruned takes its start's tree, which is said
    git::run(&repo, &["update-ref", "-d", "refs/reef/start/docs/A"])?;
    git::run(&repo, &["reflog", "expire", "--expire=now", "--all"])?;
    git::run(&repo, &["gc", "-q", "--prune=now"])?;
    let (_, pruned) = cx.failing(&a, &["node", "capture"]).await?;
    assert!(pruned.contains("is gone from"), "{pruned}");
    assert!(pruned.contains("--restart"), "{pruned}");
    assert!(changes_of(&cx, "A").await?.is_empty());
    Ok(())
}

/// Starts a general thread on a node of `cli/docs` through the JSON API, as the app does, and
/// hands back its number
///
/// # Arguments
///
/// * `cx` - The served twin
/// * `id` - The node's id
/// * `body` - The thread's first comment
async fn comment_on(cx: &Cx, id: &str, body: &str) -> anyhow::Result<u32> {
    // a thread on the node as a whole
    let node = PlanName::new("cli", "docs")?.node(id)?;
    let new = reef_api::NewThread {
        target: reef_api::Target::Node,
        body: body.to_string(),
        by: reef_api::Writer::User,
        review: false,
    };
    let path = reef_api::paths::node_comments(&node);
    let (_, commented): (_, reef_api::Commented) = cx.ax.client.post(&path, &new).await?;
    match commented {
        reef_api::Commented::Added { thread, .. } => Ok(thread.number),
        other => panic!("a thread on `{node}` wasn't kept: {other:?}"),
    }
}

/// Reads a thread of `cli/docs` as the CLI's client does, which must be there
///
/// # Arguments
///
/// * `cx` - The served twin
/// * `number` - The thread's number
async fn thread_of(cx: &Cx, number: u32) -> anyhow::Result<reef_api::Thread> {
    // a client of the case's service, as the CLI makes one
    let client = cx.client()?;
    let plan = PlanName::new("cli", "docs")?;
    Ok(client
        .thread(&plan, number)
        .await?
        .expect("the thread is there"))
}

/// Commits what is staged and a file, with a message as written, returning the commit
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `path` - The file's path in it
/// * `text` - What it holds
/// * `message` - The whole message, trailers and all
fn commit_with(dir: &Path, path: &str, text: &str, message: &str) -> anyhow::Result<String> {
    // write it, stage it, commit it with the message as it is
    std::fs::write(dir.join(path), text)?;
    git::run(dir, &["add", path])?;
    git::run(dir, &["commit", "-q", "-m", message])?;
    git::run(dir, &["rev-parse", "HEAD"])
}

/// A commit's `Reef-Resolves` trailer resolves its comment once the commit is captured, the
/// revision it was captured in linked to it, and `reef comment resolve` links one by hand; both
/// links read the same once the node's commits are squashed, its branch deleted and git pruned
#[tokio::test]
async fn a_trailer_resolves_its_comment_and_the_link_survives_a_squash() -> anyhow::Result<()> {
    let cx = Cx::new("resolve-squash").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    git::commit(&repo, "base.txt", "base\n", "base")?;
    // A worked in a worktree of its own, captured once, then commented on twice
    let a = git::worktree(&repo, &cx.ax.dir.join("cli-a"))?;
    cx.reef(&a, &["start", "A"]).await?;
    git::commit(&a, "a.txt", "A's first\n", "A one")?;
    cx.reef(&a, &["node", "capture"]).await?;
    let lock = comment_on(&cx, "A", "Take the lock first").await?;
    let docs = comment_on(&cx, "A", "And the docs?").await?;
    assert_eq!((lock, docs), (1, 2));
    // the fix committed naming the first thread, and captured as revision 2
    let fix = commit_with(
        &a,
        "a.txt",
        "A's first, locked\n",
        "Take the lock\n\nIt raced the reader.\n\nReef-Resolves: 1",
    )?;
    let out = cx.reef(&a, &["node", "capture"]).await?;
    assert!(out.starts_with("captured `A` as revision 2 in "), "{out}");
    assert!(
        out.contains(&format!(
            "resolved #1, answered by {} Take the lock, with no reply since the user's last \
             comment: reply in it, saying what changed\n",
            &fix[..12]
        )),
        "{out}"
    );
    // the thread is resolved, revision 2 linked with the commit that answered it
    let resolved = thread_of(&cx, lock).await?;
    assert_eq!(resolved.state, reef_api::ThreadState::Resolved);
    let linked = resolved.resolved_by().expect("a revision was linked");
    assert_eq!(
        (linked.node.to_string(), linked.revision),
        ("cli/docs/A".to_string(), 2)
    );
    let commit = linked
        .commit
        .as_ref()
        .expect("the trailer's commit was kept");
    assert_eq!(
        (commit.commit.as_str(), commit.summary.as_str()),
        (fix.as_str(), "Take the lock")
    );
    // a capture with nothing new reads the trailer again, and says and writes nothing of it
    let again = cx.reef(&a, &["node", "capture"]).await?;
    assert!(
        again.starts_with("`A` is unchanged since revision 2\n"),
        "{again}"
    );
    assert!(!again.contains("#1"), "{again}");
    assert_eq!(thread_of(&cx, lock).await?, resolved);
    // the second resolved by hand from the worktree, linking A's latest revision
    let out = cx.reef(&a, &["comment", "resolve", "2"]).await?;
    assert_eq!(
        out,
        "resolved #2 of `cli/docs`, answered by revision 2 of `cli/docs/A`\n"
    );
    let by_hand = thread_of(&cx, docs).await?;
    assert_eq!(by_hand.state, reef_api::ThreadState::Resolved);
    assert_eq!(by_hand.resolved_by().map(|linked| linked.revision), Some(2));
    assert!(
        by_hand
            .resolved_by()
            .is_some_and(|linked| linked.commit.is_none())
    );
    let before = changes_of(&cx, "A").await?;
    // A squash-merged into main, then its worktree, branch and pin deleted
    git::run(&repo, &["merge", "--squash", "-q", "cli-a"])?;
    git::run(&repo, &["commit", "-q", "-m", "A, squashed"])?;
    git::run(
        &repo,
        &["worktree", "remove", "--force", a.to_str().expect("utf-8")],
    )?;
    git::run(&repo, &["branch", "-q", "-D", "cli-a"])?;
    git::run(&repo, &["update-ref", "-d", "refs/reef/start/docs/A"])?;
    git::run(&repo, &["reflog", "expire", "--expire=now", "--all"])?;
    git::run(&repo, &["gc", "-q", "--prune=now"])?;
    // the commit that answered the thread is gone from git
    assert!(
        !git::succeeds(&repo, &["cat-file", "-e", &fix])?,
        "{fix} survived the prune"
    );
    // and both threads still name the revision that answered them, which reads as it did
    assert_eq!(thread_of(&cx, lock).await?, resolved);
    assert_eq!(thread_of(&cx, docs).await?, by_hand);
    let after = changes_of(&cx, "A").await?;
    assert_eq!(
        serde_json::to_string(&after)?,
        serde_json::to_string(&before)?
    );
    assert_eq!(after[1].0.revision, 2);
    Ok(())
}

/// A capture whose trailer resolves a thread the user spoke last in says it has no reply, and
/// says nothing more of one Claude replied in first
#[tokio::test]
async fn a_trailer_says_when_it_resolves_a_thread_claude_never_replied_to() -> anyhow::Result<()> {
    let cx = Cx::new("resolve-unreplied").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    git::commit(&repo, "base.txt", "base\n", "base")?;
    // A worked in a worktree of its own, captured once, then asked two things
    let a = git::worktree(&repo, &cx.ax.dir.join("cli-a"))?;
    cx.reef(&a, &["start", "A"]).await?;
    git::commit(&a, "a.txt", "A's first\n", "A one")?;
    cx.reef(&a, &["node", "capture"]).await?;
    let lock = comment_on(&cx, "A", "Take the lock first").await?;
    let slower = comment_on(&cx, "A", "Is it slower?").await?;
    // Claude replies in the second, saying what changed, and leaves the first with no reply
    let mut out = Vec::new();
    reef::comment::reply(
        &cx.client()?,
        &a,
        slower,
        "Locked in `a.txt`, and no slower: the lock is taken once.",
        reef_api::Writer::Claude,
        &reef::cli::PlanPick::default(),
        &mut out,
    )
    .await?;
    // one commit names both, and its capture resolves them
    let fix = commit_with(
        &a,
        "a.txt",
        "A's first, locked\n",
        &format!("Take the lock\n\nReef-Resolves: {lock}, {slower}"),
    )?;
    let out = cx.reef(&a, &["node", "capture"]).await?;
    let short = &fix[..12];
    // the first is said to have no reply, and the second is said as any resolved thread is
    assert!(
        out.contains(&format!(
            "resolved #{lock}, answered by {short} Take the lock, with no reply since the user's \
             last comment: reply in it, saying what changed\n"
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!(
            "resolved #{slower}, answered by {short} Take the lock\n"
        )),
        "{out}"
    );
    // both are resolved, and only the second ends on Claude's word
    let unreplied = thread_of(&cx, lock).await?;
    let replied = thread_of(&cx, slower).await?;
    assert!(!unreplied.is_open() && !replied.is_open());
    assert!(!unreplied.last_word_is_claudes() && replied.last_word_is_claudes());
    // a capture with nothing new says nothing of either again
    let again = cx.reef(&a, &["node", "capture"]).await?;
    assert!(!again.contains("no reply"), "{again}");
    Ok(())
}

/// A trailer that names no thread, or no number, is said and resolves nothing; one whose change
/// resolved its thread before it was reopened leaves it open; and `reef comment resolve` refuses
/// a thread, node or revision that isn't there, saying what to do
#[tokio::test]
async fn trailers_and_resolve_say_what_they_cant_resolve() -> anyhow::Result<()> {
    let cx = Cx::new("resolve-refused").await?;
    let repo = cli_project(&cx, &["A"]).await?;
    git::commit(&repo, "base.txt", "base\n", "base")?;
    // A worked on a branch of the main worktree, commented on before anything was captured
    git::run(&repo, &["checkout", "-q", "-b", "nodes"])?;
    cx.reef(&repo, &["start", "A"]).await?;
    let lock = comment_on(&cx, "A", "Take the lock first").await?;
    // a commit naming a thread that isn't there, and no number at all
    let stray = commit_with(
        &repo,
        "a.txt",
        "A\n",
        "Stray\n\nReef-Resolves: 9\nReef-Resolves: the lock",
    )?;
    let out = cx.reef(&repo, &["node", "capture"]).await?;
    let short = &stray[..12];
    assert!(
        out.contains(&format!(
            "Reef-Resolves: 9 in {short} names no thread of `cli/docs`\n"
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!(
            "Reef-Resolves: the lock in {short} names no thread: give it"
        )),
        "{out}"
    );
    assert!(thread_of(&cx, lock).await?.is_open());
    // the thread resolved by a commit, then reopened, as the user does in the app
    let fix = commit_with(&repo, "a.txt", "A, locked\n", "Lock\n\nReef-Resolves: #1")?;
    let out = cx.reef(&repo, &["node", "capture"]).await?;
    assert!(out.contains("resolved #1, answered by"), "{out}");
    let resolved = thread_of(&cx, lock).await?;
    let mark = reef_api::MarkThread {
        state: reef_api::ThreadState::Open,
        read: resolved.version,
    };
    let path = reef_api::paths::thread_state(&PlanName::new("cli", "docs")?, lock);
    let (_, _): (_, reef_api::Marked) = cx.ax.client.put(&path, &mark).await?;
    // the commit amended, its message kept, is the same change, and the thread stays open
    std::fs::write(repo.join("a.txt"), "A, locked, amended\n")?;
    git::run(&repo, &["commit", "-q", "-a", "--amend", "--no-edit"])?;
    let amended = git::run(&repo, &["rev-parse", "HEAD"])?;
    assert_ne!(amended, fix);
    let out = cx.reef(&repo, &["node", "capture"]).await?;
    assert!(
        out.contains(&format!(
            "left #1 open: {} resolved it before it was reopened",
            &amended[..12]
        )),
        "{out}"
    );
    assert!(thread_of(&cx, lock).await?.is_open());
    // a new commit naming it resolves it again
    commit_with(
        &repo,
        "a.txt",
        "A, locked twice\n",
        "Lock again\n\nReef-Resolves: 1",
    )?;
    let out = cx.reef(&repo, &["node", "capture"]).await?;
    assert!(out.contains("resolved #1, answered by"), "{out}");
    assert_eq!(thread_of(&cx, lock).await?.resolutions.len(), 2);
    // a thread that isn't there, a revision the node lacks, a node the plan lacks
    let (_, none) = cx.failing(&repo, &["comment", "resolve", "9"]).await?;
    assert!(
        none.contains("`cli/docs` has no comment thread 9"),
        "{none}"
    );
    let (_, revision) = cx
        .failing(&repo, &["comment", "resolve", "1", "--revision", "9"])
        .await?;
    assert!(
        revision.contains("`cli/docs/A` has no revision 9"),
        "{revision}"
    );
    let (_, uncaptured) = cx
        .failing(&repo, &["comment", "resolve", "1", "--node", "B"])
        .await?;
    assert!(
        uncaptured.contains("`cli/docs/B` has no captured revision to link"),
        "{uncaptured}"
    );
    // and a worktree no node was started in names none
    let other = git::worktree(&repo, &cx.ax.dir.join("cli-other"))?;
    let (_, unstarted) = cx.failing(&other, &["comment", "resolve", "1"]).await?;
    assert!(
        unstarted.contains("no node of `cli` has been started in")
            && unstarted.contains("with `--node`"),
        "{unstarted}"
    );
    Ok(())
}

/// Has a pane's loop take a node through the JSON API, as next_task will, and hands back what
/// came of it
///
/// # Arguments
///
/// * `cx` - The served twin
/// * `pane` - The pane's key
/// * `id` - The node's id in `cli/docs`
async fn hold_in(cx: &Cx, pane: &str, id: &str) -> anyhow::Result<reef_api::LoopEdited> {
    // a hold of the node, sent as the CLI's client sends one
    let edit = reef_api::EditLoop {
        pane: pane.parse()?,
        edit: reef_api::LoopEdit::Hold {
            node: Some(PlanName::new("cli", "docs")?.node(id)?),
            members: Vec::new(),
        },
    };
    let (_, edited): (_, reef_api::LoopEdited) =
        cx.ax.client.post(reef_api::paths::LOOPS, &edit).await?;
    Ok(edited)
}

/// A pane's loop is started, resumed, listed, handed to a clear's new session by the
/// SessionStart hook with its node kept, paused and stopped; a second pane can't take its node,
/// and every command says what it can't do
#[tokio::test]
async fn a_loop_follows_its_pane_through_a_clear() -> anyhow::Result<()> {
    let cx = Cx::new("loop-pane").await?;
    let repo = cli_project(&cx, &["A", "B"]).await?;
    // no loop yet
    let none = cx.reef(&repo, &["loop", "ls"]).await?;
    assert_eq!(
        none,
        "no loop feeds `cli`: `! reef start` starts one in this pane\n"
    );
    // started in a pane, fed by the session that ran it, then started again, running already
    let pane = "claude:4242";
    let start = ["loop", "start", "--pane", pane, "--session", "s1"];
    let out = cx.reef(&repo, &start).await?;
    assert_eq!(
        out,
        "started a loop in Claude Code process 4242, feeding it every plan of `cli`\n\
         nothing queued is ready to take yet: queue one, then say `next`\n"
    );
    let again = cx.reef(&repo, &["loop", "start", "--pane", pane]).await?;
    assert_eq!(
        again,
        "the loop in Claude Code process 4242 is running, feeding it every plan of `cli`\n\
         nothing queued is ready to take yet: queue one, then say `next`\n"
    );
    // a start of one plan where it feeds every plan is busy
    let (_, busy) = cx
        .failing(&repo, &["loop", "start", "--pane", pane, "--plan", "docs"])
        .await?;
    assert!(
        busy.contains("has a loop already, feeding it every plan of `cli`"),
        "{busy}"
    );
    // it takes A, as next_task will, and lists it
    let held = hold_in(&cx, pane, "A").await?;
    assert!(
        matches!(held, reef_api::LoopEdited::Edited { .. }),
        "{held:?}"
    );
    let listed = cx.reef(&repo, &["loop", "ls"]).await?;
    assert_eq!(
        listed,
        "claude:4242  running, feeding every plan of `cli`, on `cli/docs/A`, session s1, started \
         by tester\n"
    );
    // a clear starts a new session in the pane, and the hook hands it the loop, saying it holds
    // A for the session, not begun yet, and naming the session for A, after its plan's name now
    // that the loop takes from two plans
    cx.reef(&repo, &["plan", "new", "other"]).await?;
    let client = cx.client()?;
    let cleared = r#"{"session_id":"s2","source":"clear","hook_event_name":"SessionStart"}"#;
    let mut printed = Vec::new();
    reef::loops::session_start(
        &client,
        cleared,
        &repo,
        &pane.parse()?,
        None,
        None,
        &mut printed,
    )
    .await?;
    let printed: serde_json::Value = serde_json::from_slice(&printed)?;
    let output = &printed["hookSpecificOutput"];
    let context = output["additionalContext"].as_str().unwrap_or_default();
    assert!(
        context.starts_with("reef's loop in this pane holds `cli/docs/A` for this session, next."),
        "{printed}"
    );
    assert_eq!(output["sessionTitle"], "docs: A Some work", "{printed}");
    let listed = cx.reef(&repo, &["loop", "ls"]).await?;
    assert_eq!(
        listed,
        "claude:4242  running, feeding every plan of `cli`, on `cli/docs/A`, session s2, started \
         by tester\n"
    );
    // a second pane's loop can't take A, and takes B
    let other = "claude:5151";
    cx.reef(&repo, &["loop", "start", "--pane", other, "--plan", "docs"])
        .await?;
    let refused = hold_in(&cx, other, "A").await?;
    assert!(
        matches!(&refused, reef_api::LoopEdited::Held { by, .. } if by.pane.to_string() == pane),
        "{refused:?}"
    );
    assert!(matches!(
        hold_in(&cx, other, "B").await?,
        reef_api::LoopEdited::Edited { .. }
    ));
    // paused, the first stops once A is done, and starting it again runs it
    let paused = cx.reef(&repo, &["loop", "pause", "--pane", pane]).await?;
    assert_eq!(
        paused,
        "paused the loop in Claude Code process 4242: it stops once `cli/docs/A` is done\n"
    );
    let listed = cx.reef(&repo, &["loop", "ls"]).await?;
    assert!(
        listed.contains("claude:4242  paused, feeding every plan of `cli`, on `cli/docs/A`"),
        "{listed}"
    );
    assert!(
        listed.contains("claude:5151  running, feeding `cli/docs`, on `cli/docs/B`"),
        "{listed}"
    );
    // stopped, it lets go of A, which the second can then take
    let stopped = cx.reef(&repo, &["loop", "stop", "--pane", pane]).await?;
    assert_eq!(
        stopped,
        "stopped the loop in Claude Code process 4242, which fed it every plan of `cli`, \
         letting go of `cli/docs/A`\n"
    );
    assert!(matches!(
        hold_in(&cx, other, "A").await?,
        reef_api::LoopEdited::Edited { .. }
    ));
    // a pane with no loop says so, and the hook in one leaves it be
    let (_, gone) = cx
        .failing(&repo, &["loop", "pause", "--pane", pane])
        .await?;
    assert!(
        gone.contains("no loop runs in Claude Code process 4242: `! reef start` starts one"),
        "{gone}"
    );
    let mut printed = Vec::new();
    reef::loops::session_start(
        &client,
        cleared,
        &repo,
        &pane.parse()?,
        None,
        None,
        &mut printed,
    )
    .await?;
    assert!(printed.is_empty());
    // and a pane's key that names none says what one is
    let (_, bad) = cx
        .failing(&repo, &["loop", "stop", "--pane", "screen:1"])
        .await?;
    assert!(bad.contains("`screen:1` is no pane"), "{bad}");
    Ok(())
}

/// A checkout on each branch of a project with two plans works in the plan that follows its
/// branch, with no `--plan`: its node commands, its check and its next
#[tokio::test]
async fn a_checkout_on_each_branch_works_in_its_plan() -> anyhow::Result<()> {
    let cx = Cx::new("checkout-plans").await?;
    let repo = cx.ax.repo.clone();
    // `central`, which reads the working tree, holds A
    cx.put("a.yml", &work("A", &[])).await?;
    // `side` follows `b2`, which a linked worktree has checked out, and holds B
    git::run(&repo, &["branch", "b2"])?;
    let linked = cx.ax.dir.join("b2-checkout");
    let linked_path = linked.to_str().expect("a utf-8 path");
    git::run(&repo, &["worktree", "add", "-q", linked_path, "b2"])?;
    let said = cx
        .reef(&repo, &["plan", "new", "side", "--branch", "b2"])
        .await?;
    assert!(said.contains("`reef/side` follows `b2`"), "{said}");
    let b = cx.yaml("b.yml", &work("B", &[]))?;
    cx.reef(&linked, &["node", "put", &b]).await?;
    // each checkout gets its own plan's node, and not the other's
    let got = cx.reef(&repo, &["node", "get", "A"]).await?;
    assert!(got.contains("id: A"), "{got}");
    let got = cx.reef(&linked, &["node", "get", "B"]).await?;
    assert!(got.contains("id: B"), "{got}");
    let (_, error) = cx.failing(&linked, &["node", "get", "A"]).await?;
    assert!(error.contains("reef/side/A"), "{error}");
    // each is checked alone, and next looks in its own plan
    let checked = cx.reef(&linked, &["check"]).await?;
    assert!(checked.contains("`reef/side` has no problems"), "{checked}");
    let next = cx.reef(&repo, &["next"]).await?;
    assert!(next.contains("A ") && !next.contains("B "), "{next}");
    let next = cx.reef(&linked, &["next"]).await?;
    assert!(next.contains("B ") && !next.contains("A "), "{next}");
    // and `--all` looks across both
    let next = cx.reef(&linked, &["next", "--all"]).await?;
    assert!(next.contains("A ") && next.contains("B "), "{next}");
    // the plans list what each follows
    let listed = cx.reef(&repo, &["plan", "ls"]).await?;
    assert!(
        listed.contains("reads its project's working tree"),
        "{listed}"
    );
    assert!(listed.contains("follows `b2`"), "{listed}");
    Ok(())
}

/// A worktree on a branch no plan follows, such as a group member's on `reef/<id>`, works in
/// the plan of the node started there, and a checkout that picks nothing names each plan's
/// branch
#[tokio::test]
async fn a_members_worktree_works_in_its_nodes_plan() -> anyhow::Result<()> {
    let cx = Cx::new("member-plan").await?;
    let repo = cx.ax.repo.clone();
    // two plans: `central`, reading the working tree, and `side` following `b2`
    cx.put("a.yml", &work("A", &[])).await?;
    git::run(&repo, &["branch", "b2"])?;
    cx.reef(&repo, &["plan", "new", "side", "--branch", "b2"])
        .await?;
    let b = cx.yaml("b.yml", &work("B", &[]))?;
    cx.reef(&repo, &["node", "put", &b, "--plan", "side"])
        .await?;
    // a worktree on a branch of its own, which no plan follows, picks none yet
    let member = git::worktree(&repo, &cx.ax.dir.join("reef-b"))?;
    let (_, error) = cx.failing(&member, &["node", "get", "B"]).await?;
    assert!(error.contains("`central` (follows `"), "{error}");
    assert!(error.contains("`side` (follows `b2`)"), "{error}");
    assert!(
        error.contains("this checkout's `reef-b` picks none of them"),
        "{error}"
    );
    // once B is started there, the worktree works in B's plan
    cx.reef(&member, &["start", "B", "--plan", "side"]).await?;
    let got = cx.reef(&member, &["node", "get", "B"]).await?;
    assert!(got.contains("id: B"), "{got}");
    // and next looks in that plan alone, where B is in progress and `central`'s A isn't listed
    let next = cx.reef(&member, &["next"]).await?;
    assert!(!next.contains("A "), "{next}");
    Ok(())
}

/// A loop started with no `--plan` in a checkout of one plan's branch is held to that plan, and
/// takes only that plan's work, while one started in the main checkout is held to its own
#[tokio::test]
async fn a_loop_started_on_a_branch_takes_only_that_branchs_plan() -> anyhow::Result<()> {
    let cx = Cx::new("loop-branch").await?;
    let repo = cx.ax.repo.clone();
    // `central`, reading the working tree, holds A, and `side`, following `b2`, holds S
    cx.put("a.yml", &work("A", &[])).await?;
    git::run(&repo, &["branch", "b2"])?;
    let linked = cx.ax.dir.join("b2-loop");
    let linked_path = linked.to_str().expect("a utf-8 path");
    git::run(&repo, &["worktree", "add", "-q", linked_path, "b2"])?;
    cx.reef(&repo, &["plan", "new", "side", "--branch", "b2"])
        .await?;
    let s = cx.yaml("s.yml", &work("S", &[]))?;
    cx.reef(&linked, &["node", "put", &s]).await?;
    // started in `b2`'s checkout, the loop feeds `side` alone
    let pane = "claude:6001";
    let out = cx.reef(&linked, &["loop", "start", "--pane", pane]).await?;
    assert_eq!(
        out,
        "started a loop in Claude Code process 6001, feeding it `reef/side`\n\
         nothing queued is ready to take yet: queue one, then say `next`\n"
    );
    // and takes S once it is queued, passing over `central`'s A, which it doesn't feed
    cx.reef(&linked, &["queue", "add", "S"]).await?;
    cx.reef(&repo, &["queue", "add", "A"]).await?;
    let took = cx.reef(&linked, &["loop", "take", "--pane", pane]).await?;
    assert!(took.contains("S Some work"), "{took}");
    assert!(!took.contains("A Some work"), "{took}");
    // one started in the main checkout feeds `central`
    let out = cx
        .reef(&repo, &["loop", "start", "--pane", "claude:6002"])
        .await?;
    assert_eq!(
        out,
        "started a loop in Claude Code process 6002, feeding it `reef/central`\n`reef/central/A` \
         is first: say `next` to take it\n"
    );
    Ok(())
}

/// A paused loop kept over every plan is resumed as it was kept, though the checkout it is
/// started again in now picks one plan of several
#[tokio::test]
async fn a_paused_loop_is_resumed_as_it_was_kept() -> anyhow::Result<()> {
    let cx = Cx::new("loop-kept").await?;
    let repo = cx.ax.repo.clone();
    // a loop over a project of one plan, which feeds every plan, paused
    cx.put("a.yml", &work("A", &[])).await?;
    let pane = "claude:7001";
    let out = cx.reef(&repo, &["loop", "start", "--pane", pane]).await?;
    assert_eq!(
        out,
        "started a loop in Claude Code process 7001, feeding it every plan of `reef`\n\
         nothing queued is ready to take yet: queue one, then say `next`\n"
    );
    cx.reef(&repo, &["loop", "pause", "--pane", pane]).await?;
    // a second plan, following `b2`, so the main checkout now picks `central`
    git::run(&repo, &["branch", "b2"])?;
    cx.reef(&repo, &["plan", "new", "side", "--branch", "b2"])
        .await?;
    // started again there, it resumes over every plan, rather than being busy with one
    let out = cx.reef(&repo, &["loop", "start", "--pane", pane]).await?;
    assert_eq!(
        out,
        "the loop in Claude Code process 7001 is running, feeding it every plan of `reef`\n\
         nothing queued is ready to take yet: queue one, then say `next`\n"
    );
    Ok(())
}

/// A plan whose branch was merged and deleted follows the branch that holds it with `--merged`,
/// the old branch's last commit the one the service last fetched of it
#[tokio::test]
async fn a_merged_branch_is_followed_with_merged() -> anyhow::Result<()> {
    let cx = Cx::new("merged-branch").await?;
    // a repo published to a bare remote, its `b2` a branch with a doc of its own
    let (bare, work_dir) = git::published(&cx.ax.dir.join("up"), &[("docs/main.md", "# Main\n")])?;
    git::run(&work_dir, &["checkout", "-q", "-b", "b2"])?;
    git::write(&work_dir, "docs/b2.md", "# B2\n\n## Only b2\n\nWords.\n")?;
    commit_all(&work_dir, "b2's doc")?;
    git::run(&work_dir, &["push", "-q", "origin", "b2"])?;
    // registered by its URL, with a plan following `b2` and a node linking its doc
    let url = format!("file://{}", bare.display());
    cx.reef(&cx.ax.dir, &["project", "add", "up", "--url", &url])
        .await?;
    cx.reef(
        &cx.ax.dir,
        &["plan", "new", "p2", "--branch", "b2", "--project", "up"],
    )
    .await?;
    let a = cx.yaml(
        "A.yml",
        &format!("{}docs: [docs/b2.md#only-b2]\n", work("A", &[])),
    )?;
    cx.reef(
        &cx.ax.dir,
        &["node", "put", &a, "--project", "up", "--plan", "p2"],
    )
    .await?;
    // `b2` merged into `main`, pushed, and deleted, on the remote and here
    git::run(&work_dir, &["checkout", "-q", "main"])?;
    git::run(
        &work_dir,
        &["merge", "-q", "--no-ff", "-m", "merge b2", "b2"],
    )?;
    git::run(&work_dir, &["push", "-q", "origin", "main"])?;
    git::run(&work_dir, &["push", "-q", "origin", "--delete", "b2"])?;
    git::run(&work_dir, &["branch", "-q", "-D", "b2"])?;
    cx.reef(&cx.ax.dir, &["project", "fetch", "--project", "up"])
        .await?;
    // `--merged` from the clone follows `main`, which holds `b2`'s last commit and its doc
    let out = cx
        .reef(
            &work_dir,
            &["plan", "branch", "p2", "--merged", "--project", "up"],
        )
        .await?;
    assert!(
        out.starts_with("`up/p2`'s branch was merged into `main`\n"),
        "{out}"
    );
    assert!(out.contains("`up/p2` follows `main` at "), "{out}");
    let listed = cx
        .reef(&work_dir, &["plan", "ls", "--project", "up"])
        .await?;
    assert!(listed.contains("follows `main`"), "{listed}");
    Ok(())
}

/// A merge with `--merged` promotes the plan's flagged notes and pages and lists the rest, which
/// `reef promote ls` lists, `reef promote` and `--leave` decide, and `reef note promote`
/// promotes by hand; a promoted feature is a register entry `reef register ls` lists, and a
/// project's note or page put in another plan is that plan's fork of it (C174)
#[tokio::test]
async fn promotion_from_the_command_line() -> anyhow::Result<()> {
    let cx = Cx::new("promotion").await?;
    // a repo published to a bare remote, with a branch `b2`
    let (bare, work_dir) = git::published(&cx.ax.dir.join("up"), &[("docs/main.md", "# Main\n")])?;
    git::run(&work_dir, &["checkout", "-q", "-b", "b2"])?;
    git::write(&work_dir, "docs/b2.md", "# B2\n")?;
    commit_all(&work_dir, "b2's doc")?;
    git::run(&work_dir, &["push", "-q", "origin", "b2"])?;
    // registered by its URL, with a plan following `b2`
    let url = format!("file://{}", bare.display());
    cx.reef(&cx.ax.dir, &["project", "add", "up", "--url", &url])
        .await?;
    cx.reef(
        &cx.ax.dir,
        &["plan", "new", "p2", "--branch", "b2", "--project", "up"],
    )
    .await?;
    // each command after this names the plan
    fn with<'a>(args: &[&'a str]) -> Vec<&'a str> {
        let plan = ["--project", "up", "--plan", "p2"];
        args.iter().copied().chain(plan).collect()
    }
    // a done feature and an open issue
    let feature = cx.yaml(
        "C1.yml",
        &format!("{}kind: feature\nstatus: done\n", work("C1", &[])),
    )?;
    cx.reef(&cx.ax.dir, &with(&["node", "put", &feature]))
        .await?;
    let issue = cx.yaml("C2.yml", &format!("{}kind: issue\n", work("C2", &[])))?;
    cx.reef(&cx.ax.dir, &with(&["node", "put", &issue])).await?;
    // a note flagged to promote and one not
    let note = |name: &str, promote: bool| {
        let flag = if promote { "promote: true\n" } else { "" };
        format!(
            "---\nname: {name}\ntype: gotcha\ndescription: About {name}\n{flag}---\nIt holds.\n"
        )
    };
    let flagged = cx.yaml("a-trap.md", &note("a-trap", true))?;
    cx.reef(&cx.ax.dir, &with(&["note", "put", &flagged]))
        .await?;
    let plain = cx.yaml("b-tip.md", &note("b-tip", false))?;
    cx.reef(&cx.ax.dir, &with(&["note", "put", &plain])).await?;
    // a page flagged as it is put, and one not
    let x = cx.yaml("x.md", "# X\n\nThe design.\n")?;
    let out = cx
        .reef(
            &cx.ax.dir,
            &with(&["page", "put", "design/x.md", &x, "--promote"]),
        )
        .await?;
    assert_eq!(
        out,
        "put page `design/x.md` at version 1\nflagged page `design/x.md` to promote when its plan \
         merges\n"
    );
    let y = cx.yaml("y.md", "# Y\n\nAnother.\n")?;
    cx.reef(&cx.ax.dir, &with(&["page", "put", "design/y.md", &y]))
        .await?;
    let ls = cx.reef(&cx.ax.dir, &with(&["page", "ls"])).await?;
    assert_eq!(
        ls,
        "design/x.md (version 1, promote)\ndesign/y.md (version 1)\n"
    );
    // `b2` merged into `main` and fetched, then `--merged` promotes the flagged ones
    git::run(&work_dir, &["checkout", "-q", "main"])?;
    git::run(
        &work_dir,
        &["merge", "-q", "--no-ff", "-m", "merge b2", "b2"],
    )?;
    git::run(&work_dir, &["push", "-q", "origin", "main"])?;
    cx.reef(&cx.ax.dir, &["project", "fetch", "--project", "up"])
        .await?;
    let out = cx
        .reef(
            &work_dir,
            &["plan", "branch", "p2", "--merged", "--project", "up"],
        )
        .await?;
    let (_, promoted) = out
        .split_once(" follows `main` at ")
        .expect("the plan follows main");
    let promoted = promoted
        .split_once('\n')
        .map(|(_, rest)| rest)
        .unwrap_or("");
    assert_eq!(
        promoted,
        "promoted note:a-trap to the project\npromoted design/x.md to the project\nlisted 6 for \
         review: `reef promote ls --plan p2`\n",
        "{out}"
    );
    // the rest are listed
    let ls = cx.reef(&cx.ax.dir, &with(&["promote", "ls"])).await?;
    assert_eq!(
        ls,
        "design/y.md  page, new: Y\nnode:C1      feature: Feature 1 Some work\nnode:C2      \
         issue: Issue 2 Some work\nnote:b-tip   note, new: About b-tip\n"
    );
    // decided an item at a time: a feature kept, a page left, a note promoted by hand
    let out = cx.reef(&cx.ax.dir, &with(&["promote", "node:C1"])).await?;
    assert_eq!(out, "kept node:C1 in the project's registers\n");
    let out = cx
        .reef(&cx.ax.dir, &with(&["promote", "design/y.md", "--leave"]))
        .await?;
    assert_eq!(out, "left design/y.md in `up/p2`\n");
    let out = cx
        .reef(&cx.ax.dir, &with(&["note", "promote", "b-tip"]))
        .await?;
    assert_eq!(out, "promoted note:b-tip to the project at version 1\n");
    // so only the issue is left, and `--all` says what came of the rest
    let ls = cx.reef(&cx.ax.dir, &with(&["promote", "ls"])).await?;
    assert_eq!(ls, "node:C2  issue: Issue 2 Some work\n");
    let all = cx
        .reef(&cx.ax.dir, &with(&["promote", "ls", "--all"]))
        .await?;
    assert!(
        all.contains("design/y.md  page, new: Y (left by tester)\n"),
        "{all}"
    );
    assert!(
        all.contains("note:a-trap  note, new: About a-trap (promoted by tester)\n"),
        "{all}"
    );
    // a decided item can't be left, and an item no plan has can't be promoted
    let (_, error) = cx
        .failing(&cx.ax.dir, &with(&["promote", "design/y.md", "--leave"]))
        .await?;
    assert!(error.contains("`design/y.md` was left already"), "{error}");
    let (_, error) = cx
        .failing(&cx.ax.dir, &with(&["promote", "note:ghost"]))
        .await?;
    assert!(error.contains("the plan has no note `ghost`"), "{error}");
    // the feature is a register entry
    let registers = cx
        .reef(&cx.ax.dir, &["register", "ls", "--project", "up"])
        .await?;
    assert_eq!(registers, "feature 1  Some work  (from p2/C1, done)\n");
    // a project's note and page, got and put in another plan, are its forks of them
    cx.reef(&cx.ax.dir, &["plan", "new", "p3", "--project", "up"])
        .await?;
    let got = cx
        .reef(
            &cx.ax.dir,
            &[
                "note",
                "get",
                "b-tip",
                "--scope",
                "project",
                "--project",
                "up",
            ],
        )
        .await?;
    let forked = cx.yaml("fork.md", &got)?;
    let out = cx
        .reef(
            &cx.ax.dir,
            &[
                "note",
                "put",
                &forked,
                "--scope",
                "plan",
                "--project",
                "up",
                "--plan",
                "p3",
            ],
        )
        .await?;
    assert_eq!(
        out,
        "forked note `b-tip` from the project's version 1, at version 1, flagged to promote\n"
    );
    let got = cx
        .reef(
            &cx.ax.dir,
            &[
                "page",
                "get",
                "design/x.md",
                "--scope",
                "project",
                "--project",
                "up",
            ],
        )
        .await?;
    let forked = cx.yaml("fork-x.md", &got)?;
    let out = cx
        .reef(
            &cx.ax.dir,
            &[
                "page",
                "put",
                "design/x.md",
                &forked,
                "--scope",
                "plan",
                "--project",
                "up",
                "--plan",
                "p3",
            ],
        )
        .await?;
    assert!(
        out.starts_with(
            "forked page `design/x.md` from the project's version 1, at version 1, flagged to \
             promote\n"
        ),
        "{out}"
    );
    Ok(())
}

/// A checkout still on a branch its plan moved from keeps working in the plan, and is told
/// where it moved
#[tokio::test]
async fn a_checkout_on_a_plans_old_branch_is_told_where_it_moved() -> anyhow::Result<()> {
    let cx = Cx::new("old-branch").await?;
    let repo = cx.ax.repo.clone();
    // `central` beside `side`, which follows `b2`, checked out in a linked worktree
    cx.put("a.yml", &work("A", &[])).await?;
    git::run(&repo, &["branch", "b2"])?;
    git::run(&repo, &["branch", "b3"])?;
    let linked = cx.ax.dir.join("b2-old");
    let linked_path = linked.to_str().expect("a utf-8 path");
    git::run(&repo, &["worktree", "add", "-q", linked_path, "b2"])?;
    cx.reef(&repo, &["plan", "new", "side", "--branch", "b2"])
        .await?;
    let s = cx.yaml("s.yml", &work("S", &[]))?;
    cx.reef(&linked, &["node", "put", &s]).await?;
    // `side` moves to `b3`, and remembers it followed `b2`
    let out = cx.reef(&repo, &["plan", "branch", "side", "b3"]).await?;
    assert!(out.contains("`reef/side` follows `b3`"), "{out}");
    // the worktree still on `b2` works in `side`, and next says where it went
    let got = cx.reef(&linked, &["node", "get", "S"]).await?;
    assert!(got.contains("id: S"), "{got}");
    let next = cx.reef(&linked, &["next"]).await?;
    assert!(
        next.starts_with(
            "`reef/side` follows `b3` now, not `b2`, which this checkout is on: check out its \
             branch to work where it is\n"
        ),
        "{next}"
    );
    assert!(next.contains("S ") && !next.contains("A "), "{next}");
    Ok(())
}

/// `reef node move` moves a subtree of needs to another plan, says what moved, and refuses a
/// node others left behind need, saying how to move it whole
#[tokio::test]
async fn node_move_moves_a_subtree_and_refuses_a_need_left_behind() -> anyhow::Result<()> {
    let cx = Cx::new("node-move").await?;
    let repo = cx.ax.repo.clone();
    // `central`'s A, and B needing it, beside an empty `side`
    cx.put("a.yml", &work("A", &[])).await?;
    cx.put("b.yml", &work("B", &["A"])).await?;
    cx.reef(&repo, &["plan", "new", "side"]).await?;
    // A alone is refused, B left behind needing it
    let (_, error) = cx
        .failing(
            &repo,
            &["node", "move", "A", "--to", "side", "--plan", "central"],
        )
        .await?;
    assert!(
        error.starts_with("nothing moved, since the move would add these problems"),
        "{error}"
    );
    assert!(error.contains("reef/central/B"), "{error}");
    // both at once move, and `side` holds them
    let out = cx
        .reef(
            &repo,
            &[
                "node", "move", "A", "B", "--to", "side", "--plan", "central",
            ],
        )
        .await?;
    assert_eq!(out, "moved `A`, `B` from `reef/central` to `reef/side`\n");
    let got = cx
        .reef(&repo, &["node", "get", "B", "--plan", "side"])
        .await?;
    assert!(got.contains("needs:\n- A\n"), "{got}");
    Ok(())
}

/// A binary of a case's own to update: a script that says it is an old `reef`
///
/// # Arguments
///
/// * `path` - Where to write it
fn old_reef(path: &Path) -> anyhow::Result<String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().expect("a binary is in a directory"))?;
    std::fs::write(path, "#!/bin/sh\necho old\n")?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(path.to_str().expect("the case's dir is utf-8").to_string())
}

/// `reef update` says what it would install when only asked, swaps a binary for the client the
/// service hands out, and leaves a reefadm release's own `reef` to reefadm
#[tokio::test]
async fn update_swaps_a_binary_for_the_served_client() -> anyhow::Result<()> {
    let build = stamped("dc5e68cd25c95db18f885357f505e97af24175f9", 1_795_800_000);
    let cx = Cx::serving("update", &build).await?;
    let repo = cx.ax.repo.clone();
    let target = cx.ax.dir.join("home/ada/.local/bin/reef");
    let into = old_reef(&target)?;
    // only asked, it says what it would install, and installs nothing
    let said = cx
        .reef(&repo, &["update", "--check", "--into", &into])
        .await?;
    assert!(
        said.contains("reef 0.1.0 dc5e68cd25c9 (2026-11-27)"),
        "{said}"
    );
    assert!(said.contains("`reef update` installs it"), "{said}");
    assert_eq!(std::fs::read_to_string(&target)?, "#!/bin/sh\necho old\n");
    // forced, it swaps the binary for the client
    let said = cx
        .reef(&repo, &["update", "--force", "--into", &into])
        .await?;
    assert!(
        said.starts_with(&format!(
            "updated {} to reef 0.1.0 dc5e68cd25c9 (2026-11-27)",
            target.display()
        )),
        "{said}"
    );
    let client = cx.ax.dir.join("release/bin/reef");
    assert_eq!(std::fs::read(&target)?, std::fs::read(&client)?);
    // which says the build the service named
    let output = std::process::Command::new(&target)
        .args(["version", "--json"])
        .output()?;
    let said: reef_api::Build = serde_json::from_slice(&output.stdout)?;
    assert_eq!(said, build);
    // a reefadm release's own `reef`, or the host's link into it, is reefadm's to replace
    let release = cx
        .ax
        .dir
        .join("opt/reef/releases/dc5e68cd25c9-20261127000000");
    let own = old_reef(&release.join("bin/reef"))?;
    std::fs::write(release.join("release.toml"), "")?;
    let (_, error) = cx.failing(&repo, &["update", "--into", &own]).await?;
    assert!(error.contains("`reefadm upgrade`"), "{error}");
    assert_eq!(std::fs::read_to_string(&own)?, "#!/bin/sh\necho old\n");
    Ok(())
}

/// `reef update` against a service that hands out no client says so, and changes nothing
#[tokio::test]
async fn update_says_when_the_service_hands_out_no_client() -> anyhow::Result<()> {
    let cx = Cx::new("update-none").await?;
    let target = cx.ax.dir.join("home/ada/.local/bin/reef");
    let into = old_reef(&target)?;
    let (_, error) = cx
        .failing(&cx.ax.repo, &["update", "--into", &into])
        .await?;
    assert!(error.contains("hands its users no `reef`"), "{error}");
    assert_eq!(std::fs::read_to_string(&target)?, "#!/bin/sh\necho old\n");
    Ok(())
}

/// The CLI lists, sets and clears your preferences: your own for everything, an override for the
/// checkout's project or a plan of it, each listed with where it comes from, a clear saying what
/// holds then, and a key, value or place that isn't there refused
#[tokio::test]
async fn the_cli_lists_sets_and_clears_preferences() -> anyhow::Result<()> {
    let cx = Cx::new("preferences").await?;
    let repo = cx.ax.repo.clone();
    // nothing set, so each key is its default for the plan the checkout picks
    let listed = cx.reef(&repo, &["preference", "ls"]).await?;
    assert_eq!(
        listed,
        "for reef/central:\n  mode  plan  (default)\nyou set none, so each is its default\n"
    );
    // your own, then the project's and the plan's over it, the plan's named alone
    let said = cx
        .reef(&repo, &["preference", "set", "mode", "auto"])
        .await?;
    assert_eq!(said, "`mode` is `auto` for everything\n");
    let said = cx
        .reef(&repo, &["preference", "set", "mode", "plan", "--project"])
        .await?;
    assert_eq!(said, "`mode` is `plan` for reef\n");
    let said = cx
        .reef(
            &repo,
            &["preference", "set", "mode", "auto", "--plan", "central"],
        )
        .await?;
    assert_eq!(said, "`mode` is `auto` for reef/central\n");
    // listed with where each comes from, the most specific holding here
    let listed = cx.reef(&repo, &["preference", "ls"]).await?;
    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(
        lines[..2],
        ["for reef/central:", "  mode  auto  (set for reef/central)"]
    );
    assert_eq!(lines[2], "set:");
    let places: Vec<&str> = lines[3..]
        .iter()
        .map(|line| line.split_whitespace().next().unwrap_or_default())
        .collect();
    assert_eq!(places, ["everything", "reef", "reef/central"]);
    assert!(lines[3].contains("mode = auto  set "), "{listed}");
    // each clear falls back to the next one out
    let said = cx
        .reef(&repo, &["preference", "clear", "mode", "--plan"])
        .await?;
    assert_eq!(
        said,
        "cleared `mode` for reef/central, so `mode` is `plan`, as you set it for reef\n"
    );
    let said = cx
        .reef(&repo, &["preference", "clear", "mode", "--project", "reef"])
        .await?;
    assert_eq!(
        said,
        "cleared `mode` for reef, so `mode` is `auto`, as you set it for everything\n"
    );
    let said = cx.reef(&repo, &["preference", "clear", "mode"]).await?;
    assert_eq!(
        said,
        "cleared `mode` for everything, so `mode` is `plan`, its default\n"
    );
    // a key reef doesn't know, a value it doesn't take, and a place that isn't there are refused
    for (args, says) in [
        (
            &["preference", "set", "colour", "red"][..],
            "reef knows no preference `colour`",
        ),
        (
            &["preference", "set", "mode", "fast"][..],
            "`mode` takes `plan` or `auto`, not `fast`",
        ),
        (
            &["preference", "set", "mode", "auto", "--project", "nope"][..],
            "no project named `nope` is registered",
        ),
        (
            &["preference", "set", "mode", "auto", "--plan", "nope"][..],
            "reef/nope",
        ),
    ] {
        let (_, error) = cx.failing(&repo, args).await?;
        assert!(error.contains(says), "{args:?}: {error}");
    }
    // and nothing was kept by them
    let listed = cx.reef(&repo, &["preference", "ls"]).await?;
    assert!(
        listed.ends_with("you set none, so each is its default\n"),
        "{listed}"
    );
    Ok(())
}

/// `reef preference` sets and clears a preference for everyone working the checkout's project or
/// plan with `--everyone`, which `ls` lists with who set it and names where a value comes from,
/// a user's own override winning over it and each clear falling back to the next one out, and
/// `--everyone` with no project or plan named is refused (C151)
#[tokio::test]
async fn the_cli_sets_preferences_for_everyone() -> anyhow::Result<()> {
    let cx = Cx::new("everyone").await?;
    let repo = cx.ax.repo.clone();
    // plan mode for everyone working the project, and auto mode for everyone working its plan
    let said = cx
        .reef(
            &repo,
            &[
                "preference",
                "set",
                "mode",
                "plan",
                "--project",
                "--everyone",
            ],
        )
        .await?;
    assert_eq!(said, "`mode` is `plan` for everyone working reef\n");
    let said = cx
        .reef(
            &repo,
            &["preference", "set", "mode", "auto", "--plan", "--everyone"],
        )
        .await?;
    assert_eq!(said, "`mode` is `auto` for everyone working reef/central\n");
    // listed with where the value comes from, then each with who set it
    let listed = cx.reef(&repo, &["preference", "ls"]).await?;
    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(
        lines[..4],
        [
            "for reef/central:",
            "  mode  auto  (set for everyone working reef/central)",
            "you set none",
            "set for everyone:",
        ],
        "{listed}"
    );
    let places: Vec<&str> = lines[4..]
        .iter()
        .map(|line| line.split_whitespace().next().unwrap_or_default())
        .collect();
    assert_eq!(places, ["reef", "reef/central"]);
    assert!(lines[4].contains("mode = plan  set "), "{listed}");
    assert!(lines[4].ends_with(&format!(" by {TESTER}")), "{listed}");
    // your own override for the plan wins over it, and clearing it falls back to it
    cx.reef(&repo, &["preference", "set", "mode", "plan", "--plan"])
        .await?;
    let listed = cx.reef(&repo, &["preference", "ls"]).await?;
    assert!(
        listed.starts_with("for reef/central:\n  mode  plan  (set for reef/central)\nset:\n"),
        "{listed}"
    );
    let said = cx
        .reef(&repo, &["preference", "clear", "mode", "--plan"])
        .await?;
    assert_eq!(
        said,
        "cleared `mode` for reef/central, so `mode` is `auto`, as it is set for everyone working \
         reef/central\n"
    );
    // each one for everyone cleared falls back to the next one out
    let said = cx
        .reef(
            &repo,
            &["preference", "clear", "mode", "--plan", "--everyone"],
        )
        .await?;
    assert_eq!(
        said,
        "cleared `mode` for everyone working reef/central, so `mode` is `plan`, as it is set \
         for everyone working reef\n"
    );
    let said = cx
        .reef(
            &repo,
            &["preference", "clear", "mode", "--project", "--everyone"],
        )
        .await?;
    assert_eq!(
        said,
        "cleared `mode` for everyone working reef, so `mode` is `plan`, its default\n"
    );
    // and one for everyone with no project or plan named is refused as it is parsed, before
    // anything is sent
    let line = ["reef", "preference", "set", "mode", "plan", "--everyone"];
    let error = reef::Cli::from_args(line).expect_err("`--everyone` alone parsed");
    assert!(error.to_string().contains("--project"), "{error}");
    let listed = cx.reef(&repo, &["preference", "ls"]).await?;
    assert_eq!(
        listed,
        "for reef/central:\n  mode  plan  (default)\nyou set none, so each is its default\n"
    );
    Ok(())
}

/// Writes a file in a repo and commits it, its directories made first, returning the commit
///
/// # Arguments
///
/// * `repo` - The repo
/// * `path` - The file's path in it
/// * `text` - What it holds
fn commit_file(repo: &Path, path: &str, text: &str) -> anyhow::Result<String> {
    // its directory, then the file, staged and committed
    if let Some(dir) = Path::new(path).parent() {
        std::fs::create_dir_all(repo.join(dir))?;
    }
    git::commit(repo, path, text, path)
}

/// A second ingest sends only the blobs its commit changed, and the project reads it as a whole
/// ingest of the same commit into another reads it (C186)
#[tokio::test]
async fn a_second_ingest_sends_only_changed_blobs_and_reads_as_a_whole_one() -> anyhow::Result<()> {
    let cx = Cx::new("code-ingest").await?;
    // a crate of two files, in a project with one plan
    let repo = cx.repo("code")?;
    commit_file(&repo, "Cargo.toml", "[package]\nname = \"code-crate\"\n")?;
    commit_file(
        &repo,
        "src/lib.rs",
        "pub mod a;\n\n/// The answer\npub fn answer() -> u32 {\n    42\n}\n",
    )?;
    commit_file(&repo, "src/a.rs", "pub enum E {\n    A,\n    B,\n}\n")?;
    cx.reef(&repo, &["project", "add", "code"]).await?;
    cx.reef(&repo, &["plan", "new", "central"]).await?;
    // the first ingest sends both, and one again sends nothing
    let first = cx.reef(&repo, &["code", "ingest"]).await?;
    assert!(first.contains(" on main: 2 files, 2 sent; "), "{first}");
    let again = cx.reef(&repo, &["code", "ingest"]).await?;
    assert!(again.contains(": 2 files, 0 sent; "), "{again}");
    // a commit that changes one file sends it alone
    let head = commit_file(
        &repo,
        "src/a.rs",
        "pub enum E {\n    A,\n    B,\n    C,\n}\n",
    )?;
    let second = cx.reef(&repo, &["code", "ingest"]).await?;
    assert!(second.contains(": 2 files, 1 sent; "), "{second}");
    // the plan reads it as its branch's newest, each file with its module
    let listed = cx.reef(&repo, &["code", "ls"]).await?;
    assert_eq!(
        listed,
        format!(
            "commit {} on main\nsrc/a.rs  code_crate::a\nsrc/lib.rs  code_crate\n",
            &head[..12]
        )
    );
    // each item with its crate path, lines and fingerprints, a variant among them
    let items = cx.reef(&repo.join("src"), &["code", "ls", "a.rs"]).await?;
    let shapes: Vec<String> = items
        .lines()
        .map(|line| line.split("  sig ").next().unwrap_or(line).to_string())
        .collect();
    assert_eq!(
        shapes,
        [
            "mod      code_crate::a  1-5",
            "enum     code_crate::a::E  1-5",
            "variant  code_crate::a::E::A  2-2",
            "variant  code_crate::a::E::B  3-3",
            "variant  code_crate::a::E::C  4-4",
        ]
    );
    // a whole ingest of the same commit into another project, from a clone, sends both
    let clone = cx.ax.dir.join("code-clone");
    if clone.exists() {
        std::fs::remove_dir_all(&clone)?;
    }
    git::run(
        &cx.ax.dir,
        &[
            "clone",
            "-q",
            repo.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    )?;
    let clone = clone.canonicalize()?;
    cx.reef(&clone, &["project", "add", "code-whole", "--repo", "."])
        .await?;
    let whole = cx
        .reef(&clone, &["code", "ingest", "--project", "code-whole"])
        .await?;
    assert!(whole.contains(": 2 files, 2 sent; "), "{whole}");
    // and both projects read the same commit, file by file, item by item
    let client = cx.client()?;
    let sent = client.code_commit("code", &head).await?.unwrap();
    let read = client.code_commit("code-whole", &head).await?.unwrap();
    assert_eq!(sent.commit, read.commit);
    for file in &sent.commit.files {
        let incremental = client.code_items("code", &head, &file.path).await?;
        let from_whole = client.code_items("code-whole", &head, &file.path).await?;
        assert_eq!(incremental, from_whole, "{}", file.path);
        let source = client.code_source("code", &head, &file.path, None).await?;
        let whole_source = client
            .code_source("code-whole", &head, &file.path, None)
            .await?;
        assert_eq!(source, whole_source, "{}", file.path);
    }
    Ok(())
}

/// The library the code search cases search: a fn whose doc comment and body say what it does in
/// words of their own, under a snake-case name, and a type under a camel-case one (C206)
const SEARCHED_LIB: &str = "\
/// Keeps the kumquat books balanced
pub fn tally_ledger(entries: &[u32]) -> u32 {
    let reconciled: u32 = entries.iter().sum();
    reconciled
}

/// A drawing of the trees
pub struct OrchardView {
    /// How many rows
    pub rows: u32,
}
";

/// Makes a repo of a crate named `searched` holding a library, registered as a project with
/// one plan, and ingests its code unless told not to (C206)
///
/// # Arguments
///
/// * `cx` - The case
/// * `name` - The repo's and the project's name
/// * `lib` - The library's text
/// * `ingest` - Whether to ingest its code
async fn searched_crate(cx: &Cx, name: &str, lib: &str, ingest: bool) -> anyhow::Result<PathBuf> {
    let repo = cx.repo(name)?;
    commit_file(&repo, "Cargo.toml", "[package]\nname = \"searched\"\n")?;
    commit_file(&repo, "src/lib.rs", lib)?;
    cx.reef(&repo, &["project", "add", name]).await?;
    cx.reef(&repo, &["plan", "new", "central"]).await?;
    if ingest {
        cx.reef(&repo, &["code", "ingest"]).await?;
    }
    Ok(repo)
}

/// What `reef search --in code` printed for some words, run from a repo
///
/// # Arguments
///
/// * `cx` - The case
/// * `repo` - The repo it is run from
/// * `words` - The words searched for
async fn code_search(cx: &Cx, repo: &Path, words: &str) -> anyhow::Result<String> {
    cx.reef(repo, &["search", words, "--in", "code"]).await
}

/// The first line of what a search printed
///
/// # Arguments
///
/// * `found` - What it printed
fn first_line(found: &str) -> &str {
    found.lines().next().unwrap_or_default()
}

/// `reef search --in code` finds an item by a word of its doc comment, a word of its body, and
/// a part of its snake-case or camel-case name, each hit led by its link and titled by its kind
/// and path with no scope, its snippet marking what it matched (C206)
#[tokio::test]
async fn code_is_found_by_its_words_and_its_names_parts() -> anyhow::Result<()> {
    let cx = Cx::new("code-search-words").await?;
    let repo = searched_crate(&cx, "searched", SEARCHED_LIB, true).await?;
    // by a word of its doc comment, the word marked
    let found = code_search(&cx, &repo, "kumquat").await?;
    assert_eq!(
        first_line(&found),
        "code:src/lib.rs::tally_ledger  fn searched::tally_ledger",
        "{found}"
    );
    assert!(
        found
            .lines()
            .nth(1)
            .unwrap_or_default()
            .contains("**kumquat**"),
        "{found}"
    );
    // by a word of its body
    let found = code_search(&cx, &repo, "reconciled").await?;
    assert!(
        first_line(&found).starts_with("code:src/lib.rs::tally_ledger  "),
        "{found}"
    );
    // by a part of its snake-case name
    let found = code_search(&cx, &repo, "ledger").await?;
    assert!(
        first_line(&found).starts_with("code:src/lib.rs::tally_ledger  "),
        "{found}"
    );
    // and a type by a part of its camel-case name, the part marked
    let found = code_search(&cx, &repo, "orchard").await?;
    assert_eq!(
        first_line(&found),
        "code:src/lib.rs::OrchardView  struct searched::OrchardView",
        "{found}"
    );
    assert!(found.contains("**Orchard**View"), "{found}");
    Ok(())
}

/// A knowledge search lists no code, `--in code` lists code alone, and a code search with
/// nothing ingested, with a scope, or a grep of code, is refused saying why (C206)
#[tokio::test]
async fn knowledge_searches_list_no_code() -> anyhow::Result<()> {
    use reef_api::{HitKind, SearchOf, SearchQuery, Within};
    let cx = Cx::new("code-search-apart").await?;
    let repo = searched_crate(&cx, "apart", SEARCHED_LIB, false).await?;
    // with nothing ingested, a code search says how to send it
    let (_, error) = cx
        .failing(&repo, &["search", "kumquat", "--in", "code"])
        .await?;
    assert!(
        error.contains("no code is ingested on branch `main`")
            && error.contains("reef code ingest"),
        "{error}"
    );
    cx.reef(&repo, &["code", "ingest"]).await?;
    // a word only code holds is no knowledge, in the plan or in every plan
    for args in [
        &["search", "kumquat"][..],
        &["search", "kumquat", "--all-plans"][..],
    ] {
        let found = cx.reef(&repo, args).await?;
        assert!(!found.contains("code:"), "{found}");
    }
    // and code's search lists code alone
    let plan = PlanName::new("apart", "central")?;
    let mut query = SearchQuery::new("kumquat trees rows");
    query.within = Some(Within::Code);
    let hits = cx
        .client()?
        .search(SearchOf::Plan(&plan), &query)
        .await?
        .unwrap()
        .hits;
    assert!(hits.len() >= 2, "{hits:?}");
    assert!(
        hits.iter()
            .all(|hit| hit.kind == HitKind::Code && hit.link.starts_with("code:")),
        "{hits:?}"
    );
    // code has no scope, and grep reads knowledge alone
    let (_, error) = cx
        .failing(
            &repo,
            &["search", "kumquat", "--in", "code", "--scope", "project"],
        )
        .await?;
    assert!(error.contains("together they find nothing"), "{error}");
    let refused = reef::Cli::from_args(["reef", "grep", "kumquat", "--in", "code"]);
    assert!(refused.is_err());
    Ok(())
}

/// The library the meaning case searches: a fn drawing in words of the toy model's canvas group
/// and one checking a login in its credentials group (C206)
const MEANING_LIB: &str = "\
/// Renders the board
pub fn render(board: &str) -> String {
    format!(\"{board} sketch\")
}

/// Checks a login
pub fn verify(user: &str) -> bool {
    user.ends_with(\"passphrase\")
}
";

/// A query sharing no word with an item finds it by meaning once its items are embedded, each
/// once, and a commit changing one fn's body embeds that fn alone, its old row dropped (C206)
#[tokio::test]
async fn code_is_found_by_meaning_and_a_commit_embeds_what_it_changed() -> anyhow::Result<()> {
    use common::knowledge_cases::Concepts;
    use reef_service::store::CODE_VECTORS;
    use std::sync::Arc;
    let cx = Cx::new("code-search-meaning").await?;
    let repo = searched_crate(&cx, "meaning", MEANING_LIB, true).await?;
    let model = Arc::new(Concepts::default());
    cx.ax.service.set_embedder(model.clone());
    // the first code search builds the branch's index and ranks by BM25 alone: no item says
    // "picture"
    let found = code_search(&cx, &repo, "picture").await?;
    assert_eq!(found, "nothing matches `picture`\n");
    // each item embedded once: the file's module and its two fns, a row a text
    assert_eq!(cx.ax.service.embed_pending().await?, 3);
    assert_eq!(model.embedded(), 3);
    let store = cx.ax.service.store();
    let kept: BTreeSet<String> = store
        .vectors("meaning", CODE_VECTORS)
        .await?
        .into_iter()
        .map(|row| row.link)
        .collect();
    assert_eq!(kept.len(), 3);
    // then a query in other words finds each by meaning
    let found = code_search(&cx, &repo, "picture").await?;
    assert!(
        first_line(&found).starts_with("code:src/lib.rs::render  "),
        "{found}"
    );
    let found = code_search(&cx, &repo, "credentials").await?;
    assert!(
        first_line(&found).starts_with("code:src/lib.rs::verify  "),
        "{found}"
    );
    // a commit changing one fn's body embeds it alone
    commit_file(
        &repo,
        "src/lib.rs",
        &MEANING_LIB.replace("ends_with", "starts_with"),
    )?;
    cx.reef(&repo, &["code", "ingest"]).await?;
    assert_eq!(cx.ax.service.embed_pending().await?, 1);
    assert_eq!(model.embedded(), 4);
    // its old row dropped and its new one kept, the rest as they were
    let now: BTreeSet<String> = store
        .vectors("meaning", CODE_VECTORS)
        .await?
        .into_iter()
        .map(|row| row.link)
        .collect();
    assert_eq!(now.len(), 3, "{now:?}");
    assert_eq!(kept.difference(&now).count(), 1, "{kept:?} {now:?}");
    // and the search reads the new head's words
    let found = code_search(&cx, &repo, "starts").await?;
    assert!(
        first_line(&found).starts_with("code:src/lib.rs::verify  "),
        "{found}"
    );
    Ok(())
}

/// A toy model whose first batch once it is shut holds the worker until the test lets it go, so
/// the queues can be sampled while the batch is in flight (C207)
struct Gated {
    /// The toy that embeds
    toy: common::knowledge_cases::Concepts,
    /// Whether the next batch is held
    shut: std::sync::atomic::AtomicBool,
    /// Rung as a held batch starts
    entered: tokio::sync::Notify,
    /// What lets a held batch go, taken by the batch it holds
    release: std::sync::Mutex<Option<std::sync::mpsc::Receiver<()>>>,
}

impl Embedder for Gated {
    /// The toy's name
    fn model(&self) -> &str {
        self.toy.model()
    }

    /// The toy's dimensions
    fn dims(&self) -> usize {
        self.toy.dims()
    }

    /// The toy's windows, one a document
    ///
    /// # Arguments
    ///
    /// * `doc` - The document
    fn windows(&self, doc: &reef_service::index::Document) -> anyhow::Result<Vec<String>> {
        self.toy.windows(doc)
    }

    /// The toy's vectors, once the test lets a held batch go
    ///
    /// # Arguments
    ///
    /// * `windows` - The windows
    fn passages(&self, windows: &[String]) -> anyhow::Result<Vec<f32>> {
        use std::sync::atomic::Ordering;
        // a shut gate holds this batch, on the worker's blocking thread, until it is let go
        if self.shut.swap(false, Ordering::SeqCst) {
            self.entered.notify_one();
            let release = self.release.lock().unwrap().take();
            if let Some(release) = release {
                let _ = release.recv();
            }
        }
        self.toy.passages(windows)
    }

    /// The toy's query vector
    ///
    /// # Arguments
    ///
    /// * `text` - The query
    fn query(&self, text: &str) -> anyhow::Result<Vec<f32>> {
        self.toy.query(text)
    }
}

/// The service samples each project's queues by source across an embedding run: what waits on
/// its documents and its code before the run, the same while a batch is in flight, and nothing
/// after, with each queue's rate and batch time, and only to readers of the project (C207)
#[tokio::test]
async fn embedding_is_sampled_by_project_and_source_across_a_run() -> anyhow::Result<()> {
    use reef_api::embedding::{Model, SAMPLE_EVERY_MS, Source};
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    let cx = Cx::new("embedding-progress").await?;
    let repo = searched_crate(&cx, "sampled", MEANING_LIB, true).await?;
    let (release, held) = std::sync::mpsc::channel();
    let model = Arc::new(Gated {
        toy: common::knowledge_cases::Concepts::default(),
        shut: std::sync::atomic::AtomicBool::new(false),
        entered: tokio::sync::Notify::new(),
        release: std::sync::Mutex::new(Some(held)),
    });
    cx.ax.service.set_embedder(model.clone());
    let service = &cx.ax.service;
    // a node put, then the project's documents and its code indexed and embedded whole, its
    // batches swept into a first sample
    let file = cx.yaml("S1.yml", &work("S1", &[]))?;
    cx.reef(&repo, &["node", "put", &file]).await?;
    cx.reef(&repo, &["search", "something"]).await?;
    code_search(&cx, &repo, "render").await?;
    service.embed_pending().await?;
    let base = 1_796_472_000_000;
    service.sample_embedding(base).await;
    // then two nodes more, and a commit changing one fn's body, its index moved by a search
    for id in ["S2", "S3"] {
        let file = cx.yaml(&format!("{id}.yml"), &work(id, &[]))?;
        cx.reef(&repo, &["node", "put", &file]).await?;
    }
    commit_file(
        &repo,
        "src/lib.rs",
        &MEANING_LIB.replace("ends_with", "starts_with"),
    )?;
    cx.reef(&repo, &["code", "ingest"]).await?;
    code_search(&cx, &repo, "render").await?;
    // what waits before the run: the new nodes' documents and the changed fn, a window each
    let (t0, t1, t2) = (
        base + 60_000,
        base + 60_000 + SAMPLE_EVERY_MS,
        base + 60_000 + 2 * SAMPLE_EVERY_MS,
    );
    service.sample_embedding(t0).await;
    let readable = vec!["sampled".to_string()];
    let before = service.embedding_progress(&readable, None, t0, t0, t0);
    let now = |progress: &reef_api::embedding::Progress, source: Source| {
        progress
            .now
            .iter()
            .find(|now| now.queue.project == "sampled" && now.queue.source == source)
            .cloned()
    };
    let docs = now(&before, Source::Documents).expect("the documents' queue");
    let code = now(&before, Source::Code).expect("the code's queue");
    assert!(docs.documents >= 2, "{docs:?}");
    assert_eq!(docs.windows, docs.documents);
    assert_eq!((code.documents, code.windows, code.unread), (1, 1, 0));
    assert!(!docs.estimated && !code.estimated);
    // while the first batch is held, what the worker took still waits
    model.shut.store(true, Ordering::SeqCst);
    let (embedded, ()) = tokio::join!(service.embed_pending(), async {
        model.entered.notified().await;
        service.sample_embedding(t1).await;
        release.send(()).unwrap();
    });
    assert_eq!(embedded?, docs.documents as usize + 1);
    let during = service.embedding_progress(&readable, None, t1, t1, t1);
    assert_eq!(
        now(&during, Source::Documents).map(|now| now.documents),
        Some(docs.documents)
    );
    assert_eq!(now(&during, Source::Code).map(|now| now.documents), Some(1));
    // after the run nothing waits, and each queue's rate and batch time are its own
    service.sample_embedding(t2).await;
    let after = service.embedding_progress(&readable, None, t0, t2 + SAMPLE_EVERY_MS - 1, t2);
    assert_eq!(after.model, Model::On);
    assert_eq!((after.documents(), after.windows()), (0, 0));
    let span = (60_000 + 2 * SAMPLE_EVERY_MS) as f64;
    let docs_after = now(&after, Source::Documents).expect("the documents' queue");
    let code_after = now(&after, Source::Code).expect("the code's queue");
    assert_eq!(docs_after.rate, docs.windows as f64 * 1000.0 / span);
    assert_eq!(code_after.rate, 1000.0 / span);
    assert!(docs_after.last_batch_ms.is_some() && code_after.last_batch_ms.is_some());
    // each source's series: its depth over the three samples, falling as the run ends
    let depths = |source: Source| -> Vec<Option<u64>> {
        after
            .series
            .iter()
            .find(|series| series.queue.source == source)
            .map(|series| series.points.iter().map(|point| point.windows).collect())
            .unwrap_or_default()
    };
    assert_eq!(
        depths(Source::Documents),
        vec![Some(docs.windows), Some(docs.windows), Some(0)]
    );
    assert_eq!(depths(Source::Code), vec![Some(1), Some(1), Some(0)]);
    let rates: Vec<Option<f64>> = after
        .series
        .iter()
        .find(|series| series.queue.source == Source::Code)
        .map(|series| series.points.iter().map(|point| point.rate).collect())
        .unwrap_or_default();
    assert_eq!(rates, vec![Some(0.0), Some(0.0), Some(0.2)]);
    // a reader of other projects alone is shown none of it
    let other = service.embedding_progress(&["other".to_string()], None, t0, t2, t2);
    assert!(other.now.is_empty() && other.series.is_empty());
    // nor is a reader who picked another project
    let picked = service.embedding_progress(&readable, Some("other"), t0, t2, t2);
    assert!(picked.now.is_empty() && picked.series.is_empty());
    Ok(())
}

/// The counts an ingest's line says of its edges: the sets sent, the references resolved
/// again, and the references the commit holds (C192)
///
/// # Arguments
///
/// * `said` - The ingest's line
fn edge_counts(said: &str) -> (usize, usize, usize) {
    // `...; N edges, S sets sent, R of T references resolved`
    let tail = said.rsplit_once("; ").map_or("", |(_, tail)| tail);
    let numbers: Vec<usize> = tail
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect();
    match numbers.as_slice() {
        [_, sets, resolved, refs] => (*sets, *resolved, *refs),
        _ => panic!("no edges said in {said}"),
    }
}

/// An item's edges as `kind path::name`, each way, as `code edges` reads them
///
/// # Arguments
///
/// * `edges` - The item's edges
fn ends(edges: &reef_api::ItemEdges) -> (Vec<String>, Vec<String>) {
    let said = |ends: &[reef_api::EdgeEnd]| -> Vec<String> {
        ends.iter()
            .map(|end| format!("{:?} {}::{}", end.kind, end.path, end.name))
            .collect()
    };
    (said(&edges.out), said(&edges.into))
}

/// A commit updates its edges without a whole ingest again: it resolves again only what it
/// could have changed, sends only the edge sets that changed, and reads as a whole ingest of
/// the same commit into another project reads it (C192)
#[tokio::test]
async fn a_commit_updates_the_edges_without_a_whole_ingest() -> anyhow::Result<()> {
    let cx = Cx::new("code-edges").await?;
    // a crate of three files whose fns call each other, in a project with one plan
    let repo = cx.repo("edges")?;
    commit_file(&repo, "Cargo.toml", "[package]\nname = \"edges\"\n")?;
    commit_file(
        &repo,
        "src/lib.rs",
        "pub mod a;\npub mod b;\n\n/// The answer\npub fn answer() -> u32 {\n    a::helper()\n}\n",
    )?;
    commit_file(&repo, "src/a.rs", "/// Helps\npub fn helper() -> u32 {\n    1\n}\n")?;
    let store = "\
/// A store
pub struct Store;

impl Store {
    /// Reads
    pub fn read(&self) -> u32 {
        crate::a::helper()
    }
}
";
    commit_file(&repo, "src/b.rs", store)?;
    cx.reef(&repo, &["project", "add", "edges"]).await?;
    cx.reef(&repo, &["plan", "new", "central"]).await?;
    // the first ingest resolves every reference and sends every set
    let first = cx.reef(&repo, &["code", "ingest"]).await?;
    let (sets, resolved, refs) = edge_counts(&first);
    assert_eq!((sets, resolved), (3, refs), "{first}");
    // an item's callers and callees are read from the service, by its plain name too
    let helper = cx.reef(&repo, &["code", "edges", "src/a.rs::helper"]).await?;
    assert!(helper.starts_with("src/a.rs::helper  edges::a::helper  at "), "{helper}");
    assert!(
        helper.contains("called by\n  src/b.rs::Store::read  line 7\n  src/lib.rs::answer  line 6\n"),
        "{helper}"
    );
    assert!(helper.contains("contained in\n  src/a.rs\n"), "{helper}");
    // a commit adding a method to one file sends that file's set alone, resolving only part
    let head = commit_file(
        &repo,
        "src/b.rs",
        &store.replace(
            "        crate::a::helper()\n    }\n",
            "        crate::a::helper()\n    }\n\n    /// Writes\n    pub fn write(&self) -> u32 {\n        self.read()\n    }\n",
        ),
    )?;
    let second = cx.reef(&repo, &["code", "ingest"]).await?;
    assert!(second.contains(": 3 files, 1 sent; "), "{second}");
    let (sets, resolved, refs) = edge_counts(&second);
    assert_eq!(sets, 1, "{second}");
    assert!(resolved < refs, "{second}");
    let read = cx.reef(&repo, &["code", "edges", "src/b.rs::Store::read"]).await?;
    assert!(
        read.contains("calls\n  src/a.rs::helper  line 7\n"),
        "{read}"
    );
    assert!(
        read.contains("called by\n  src/b.rs::Store::write  line 12\n"),
        "{read}"
    );
    // a whole ingest of the same commit into another project, from a clone, reads the same
    let clone = cx.ax.dir.join("edges-clone");
    if clone.exists() {
        std::fs::remove_dir_all(&clone)?;
    }
    git::run(
        &cx.ax.dir,
        &[
            "clone",
            "-q",
            repo.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    )?;
    let clone = clone.canonicalize()?;
    cx.reef(&clone, &["project", "add", "edges-whole", "--repo", "."])
        .await?;
    let whole = cx
        .reef(&clone, &["code", "ingest", "--project", "edges-whole"])
        .await?;
    let (sets, resolved, refs) = edge_counts(&whole);
    assert_eq!((sets, resolved), (3, refs), "{whole}");
    // item by item, both ways
    let client = cx.client()?;
    let stored = client.code_commit("edges", &head).await?.unwrap();
    for file in &stored.commit.files {
        let items = client.code_items("edges", &head, &file.path).await?;
        for item in &items.items {
            let name = Some(item.name.as_str());
            let incremental = client.code_edges("edges", &head, &file.path, name).await?;
            let from_whole = client
                .code_edges("edges-whole", &head, &file.path, name)
                .await?;
            assert_eq!(ends(&incremental), ends(&from_whole), "{}::{}", file.path, item.name);
        }
    }
    // while a commit with no edges kept says how to send them
    let (_, error) = cx
        .failing(
            &repo,
            &["code", "edges", "src/a.rs::nope"],
        )
        .await?;
    assert!(error.contains("no item named `nope`"), "{error}");
    Ok(())
}

/// Items and their source are read from the service alone, with no repo left on its host
/// (C186)
#[tokio::test]
async fn code_is_served_with_no_repo() -> anyhow::Result<()> {
    let cx = Cx::new("code-no-repo").await?;
    // a crate whose type has a trait's method, in a project whose plan follows main
    let repo = cx.repo("gone")?;
    commit_file(&repo, "Cargo.toml", "[package]\nname = \"gone\"\n")?;
    let lib = "\
/// A grammar
pub struct Rust;

impl Grammar for Rust {
    /// Its items
    fn items(&self) -> u8 {
        1
    }
}

pub trait Grammar {
    fn items(&self) -> u8;
}
";
    commit_file(&repo, "src/lib.rs", lib)?;
    cx.reef(&repo, &["project", "add", "gone"]).await?;
    cx.reef(&repo, &["plan", "new", "central", "--branch", "main"])
        .await?;
    cx.reef(&repo, &["code", "ingest"]).await?;
    // the repo goes, and every checkout of it
    std::fs::remove_dir_all(&repo)?;
    let outside = cx.ax.dir.join("outside");
    std::fs::create_dir_all(&outside)?;
    // its items are listed from what the service keeps
    let items = cx
        .reef(&outside, &["code", "ls", "src/lib.rs", "--project", "gone"])
        .await?;
    assert!(
        items.contains("fn       gone::Rust::items  5-8  sig "),
        "{items}"
    );
    assert!(
        items.contains("trait    gone::Grammar  11-13  sig "),
        "{items}"
    );
    // and an item's source, by its plain name, its doc comment and all
    let shown = cx
        .reef(
            &outside,
            &[
                "code",
                "show",
                "src/lib.rs::Rust::items",
                "--project",
                "gone",
            ],
        )
        .await?;
    assert_eq!(
        shown,
        "    /// Its items\n    fn items(&self) -> u8 {\n        1\n    }\n"
    );
    // or the whole file's
    let whole = cx
        .reef(
            &outside,
            &["code", "show", "src/lib.rs", "--project", "gone"],
        )
        .await?;
    assert_eq!(whole, lib);
    // while a name of no item says so
    let (_, error) = cx
        .failing(
            &outside,
            &["code", "show", "src/lib.rs::Nope", "--project", "gone"],
        )
        .await?;
    assert!(error.contains("no item named `Nope`"), "{error}");
    Ok(())
}

/// A crate's library a tie can name: an enum's variants, a struct's field and method, and a
/// trait's method on the struct (C187)
const TIED_LIB: &str = "\
pub enum Edited {
    Promoted,
    Kept,
}

pub struct S {
    pub f: u32,
}

impl S {
    pub fn m(&self) -> u32 {
        self.f
    }
}

pub trait Tr {
    fn n(&self) -> u32;
}

impl Tr for S {
    fn n(&self) -> u32 {
        1
    }
}
";

/// The stamp `Grammar::code` gives an item of a Rust file's text, as a tie of it keeps
///
/// # Arguments
///
/// * `text` - The file's text
/// * `name` - The item's name in the file
fn tie_of(text: &str, name: &str) -> reef_model::Tie {
    let grammar = reef::outline::grammar_for("src/lib.rs").expect("Rust has a grammar");
    let items = grammar.code(text).expect("the file parses");
    let item = items
        .iter()
        .find(|item| item.name == name)
        .unwrap_or_else(|| panic!("no item `{name}`"));
    reef_model::Tie::from(item)
}

/// A line of `reef link ls` for one tie: its link, its item's kind and name, and its prints
///
/// # Arguments
///
/// * `link` - The link as written
/// * `tie` - The tie's stamp
fn tie_line(link: &str, tie: &reef_model::Tie) -> String {
    format!(
        "  {link}  {} {}  sig {}  body {}\n",
        tie.kind.label(),
        tie.name,
        tie.sig,
        tie.body
    )
}

/// A put stamps its ties: a note's `written` keeps each `code:` link's item as the worktree has
/// it, a typo is refused naming the closest items, and a page's sections are stamped at HEAD,
/// one whose text is unchanged keeping its stamp and one that lost its ties dropped (C187)
#[tokio::test]
async fn a_put_stamps_its_ties() -> anyhow::Result<()> {
    let cx = Cx::new("ties").await?;
    let repo = cx.ax.repo.clone();
    let plan = PlanName::new("reef", "central")?;
    // a crate committed, then its method's signature edited and left uncommitted
    write_files(&repo, &[("src/lib.rs", TIED_LIB)])?;
    let head = commit_all(&repo, "a crate")?;
    let edited = TIED_LIB.replace("pub fn m(&self) -> u32", "pub fn m(&self, by: u32) -> u32");
    std::fs::write(repo.join("src/lib.rs"), &edited)?;
    // a note tying a method, a trait's method's body, a variant and a field
    let note = cx.yaml(
        "tied.md",
        "---\nname: tied\ntype: finding\ndescription: Tied to code\nlinks:\n- code:src/lib.rs::S::m\n- code:src/lib.rs::<S as Tr>::n?body\n- code:src/lib.rs::Edited::Promoted\n- code:src/lib.rs::S::f\n- src/lib.rs\n---\nIt holds.\n",
    )?;
    cx.reef(&repo, &["note", "put", &note]).await?;
    // each stamped as the worktree has it, the uncommitted edit included, at HEAD
    let client = cx.client()?;
    let stored = client.note(reef_api::NotesOf::Plan(&plan), "tied").await?;
    let written = stored.note.written.expect("the note is stamped");
    assert_eq!(written.commit, head);
    let expected: std::collections::BTreeMap<String, reef_model::Tie> = [
        ("code:src/lib.rs::S::m", "S::m"),
        ("code:src/lib.rs::<S as Tr>::n?body", "<S as Tr>::n"),
        ("code:src/lib.rs::Edited::Promoted", "Edited::Promoted"),
        ("code:src/lib.rs::S::f", "S::f"),
    ]
    .into_iter()
    .map(|(link, name)| (link.to_string(), tie_of(&edited, name)))
    .collect();
    assert_eq!(written.code, expected);
    assert_ne!(
        written.code["code:src/lib.rs::S::m"].sig,
        tie_of(TIED_LIB, "S::m").sig
    );
    assert_eq!(written.paths.len(), 1);
    // a typo is refused, naming the closest, and no note is written
    let typo = cx.yaml(
        "typo.md",
        "---\nname: typo\ntype: finding\ndescription: A typo\nlinks:\n- code:src/lib.rs::S::mm\n- code:src/gone.rs::x\n---\nOops.\n",
    )?;
    let (_, error) = cx.failing(&repo, &["note", "put", &typo]).await?;
    assert!(
        error.contains(
            "- `code:src/lib.rs::S::mm` names no item of `src/lib.rs`; the closest are \
             `code:src/lib.rs::S::m`"
        ),
        "{error}"
    );
    assert!(
        error.contains("- `code:src/gone.rs::x` names `src/gone.rs`, which isn't a file"),
        "{error}"
    );
    assert!(error.contains("so nothing was put"), "{error}");
    assert!(
        client
            .note(reef_api::NotesOf::Plan(&plan), "typo")
            .await
            .is_err()
    );
    // the edit committed, and a page whose two sections hold ties put
    let second = commit_all(&repo, "m takes a step")?;
    let short = &second[..12];
    let text = "# Tied\n\nNo tie here.\n\n## One\n\nSee [m](code:src/lib.rs::S::m).\n\n## Two\n\nSee [the variant](code:src/lib.rs::Edited::Promoted) and [n](code:src/lib.rs::<S%20as%20Tr>::n?body).\n";
    let page = cx.yaml("tied-page.md", text)?;
    let put = cx
        .reef(&repo, &["page", "put", "design/tied.md", &page])
        .await?;
    assert!(
        put.contains(&format!(
            "stamped the ties of page `design/tied.md`'s sections at {short}: 2 stamped, 0 kept, \
             0 dropped\n"
        )),
        "{put}"
    );
    // both are listed at HEAD, each tie with its item and prints
    let one = format!(
        "design/tied.md#one  (page) at {short}\n{}",
        tie_line("code:src/lib.rs::S::m", &tie_of(&edited, "S::m"))
    );
    let two_at = |commit: &str, lib: &str| {
        format!(
            "design/tied.md#two  (page) at {commit}\n{}{}",
            tie_line(
                "code:src/lib.rs::<S%20as%20Tr>::n?body",
                &tie_of(lib, "<S as Tr>::n")
            ),
            tie_line(
                "code:src/lib.rs::Edited::Promoted",
                &tie_of(lib, "Edited::Promoted")
            )
        )
    };
    let listed = cx.reef(&repo, &["link", "ls", "design/tied.md"]).await?;
    assert_eq!(listed, format!("{one}{}", two_at(short, &edited)));
    // the variant two ties changed and two's text edited, then the page put again
    let promoted = edited.replace("    Promoted,", "    Promoted(u8),");
    std::fs::write(repo.join("src/lib.rs"), &promoted)?;
    let third = commit_all(&repo, "a promotion holds a byte")?;
    let edited_text = text.replace("See [the variant]", "Now see [the variant]");
    let page = cx.yaml(
        "tied-page.md",
        &format!("<!-- version: 1 -->\n{edited_text}"),
    )?;
    let put = cx
        .reef(&repo, &["page", "put", "design/tied.md", &page])
        .await?;
    assert!(put.contains(": 1 stamped, 1 kept, 0 dropped\n"), "{put}");
    // one keeps its stamp, and two is stamped again at the new commit with the new signature
    let listed = cx.reef(&repo, &["link", "ls", "design/tied.md"]).await?;
    assert_eq!(listed, format!("{one}{}", two_at(&third[..12], &promoted)));
    assert_ne!(
        tie_of(&promoted, "Edited::Promoted").sig,
        tie_of(&edited, "Edited::Promoted").sig
    );
    // two's ties taken out drops its row
    let untied = edited_text.replace(
        "Now see [the variant](code:src/lib.rs::Edited::Promoted) and [n](code:src/lib.rs::<S%20as%20Tr>::n?body).",
        "Now see the variant.",
    );
    let page = cx.yaml("tied-page.md", &format!("<!-- version: 2 -->\n{untied}"))?;
    let put = cx
        .reef(&repo, &["page", "put", "design/tied.md", &page])
        .await?;
    assert!(put.contains(": 0 stamped, 1 kept, 1 dropped\n"), "{put}");
    let listed = cx.reef(&repo, &["link", "ls"]).await?;
    assert_eq!(listed, one);
    // a page tying a typo is refused before anything is written
    let typo = cx.yaml(
        "typo-page.md",
        "# T\n\n[x](code:src/lib.rs::Edited::Promotd)\n",
    )?;
    let (_, error) = cx
        .failing(&repo, &["page", "put", "design/typo.md", &typo])
        .await?;
    assert!(
        error.contains(
            "- section `#t`: `code:src/lib.rs::Edited::Promotd` names no item of `src/lib.rs`; \
             the closest are `code:src/lib.rs::Edited::Promoted`"
        ),
        "{error}"
    );
    let pages = cx.reef(&repo, &["page", "ls", "--scope", "plan"]).await?;
    assert!(!pages.contains("design/typo.md"), "{pages}");
    // a project's page is stamped in the project, its lead section included
    let lead = cx.yaml(
        "lead.md",
        "Tied to [the crate](code:src/lib.rs).\n\n# After\n\nNone.\n",
    )?;
    let put = cx
        .reef(
            &repo,
            &["page", "put", "design/lead.md", &lead, "--scope", "project"],
        )
        .await?;
    assert!(put.contains(": 1 stamped, 0 kept, 0 dropped\n"), "{put}");
    let listed = cx.reef(&repo, &["link", "ls", "--scope", "project"]).await?;
    assert_eq!(
        listed,
        format!(
            "design/lead.md  (page) at {}\n{}",
            &third[..12],
            tie_line("code:src/lib.rs", &tie_of(&promoted, ""))
        )
    );
    // and a page taken out takes its ties with it
    cx.reef(&repo, &["page", "rm", "design/tied.md"]).await?;
    let listed = cx.reef(&repo, &["link", "ls"]).await?;
    assert_eq!(listed, "no section holds a tie in `reef/central`\n");
    Ok(())
}

/// A crate's library whose items the judging tests change one way or another: a fn, an enum's
/// variants, a struct's fields and method, a type a method can move to, and a fn a file can
/// move to (C188)
const JUDGED_LIB: &str = "\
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

pub struct S {
    pub a: u32,
    pub b: u32,
}

impl S {
    pub fn h(&self) -> u32 {
        self.a + self.b
    }
}

pub struct Q;
";

/// Commits a crate whose library is [`JUDGED_LIB`] in the `reef` project's repo and ingests
/// its code, returning the commit (C188)
///
/// # Arguments
///
/// * `cx` - The case
async fn judged_crate(cx: &Cx) -> anyhow::Result<String> {
    write_files(
        &cx.ax.repo,
        &[
            ("Cargo.toml", "[package]\nname = \"judged\"\n"),
            ("src/lib.rs", JUDGED_LIB),
            ("src/more.rs", "pub fn k() {}\n"),
        ],
    )?;
    let head = commit_all(&cx.ax.repo, "a crate")?;
    cx.reef(&cx.ax.repo, &["code", "ingest"]).await?;
    Ok(head)
}

/// Writes files into the `reef` project's repo, commits them and ingests the commit's code,
/// returning the commit (C188)
///
/// # Arguments
///
/// * `cx` - The case
/// * `files` - Each file's path and text
/// * `message` - The commit's message
async fn land(cx: &Cx, files: &[(&str, &str)], message: &str) -> anyhow::Result<String> {
    write_files(&cx.ax.repo, files)?;
    let head = commit_all(&cx.ax.repo, message)?;
    cx.reef(&cx.ax.repo, &["code", "ingest"]).await?;
    Ok(head)
}

/// Each line of `reef link ls` for a tie flagged since it was stamped, which ends saying how its
/// item changed (C188)
///
/// # Arguments
///
/// * `listed` - What `reef link ls` printed
fn flagged_ties(listed: &str) -> Vec<&str> {
    listed
        .lines()
        .filter(|line| line.starts_with("  code:") && line.ends_with(')'))
        .collect()
}

/// A tie that watches its item's signature is flagged once a parameter changes, in the note's
/// listing, its get, a search hit, check and its page, and not by a change to its body, a
/// comment or its format (C188)
#[tokio::test]
async fn a_signature_tie_flags_on_a_changed_parameter_alone() -> anyhow::Result<()> {
    let cx = Cx::new("judged-signature").await?;
    let repo = cx.ax.repo.clone();
    let first = judged_crate(&cx).await?;
    // a note tying f's signature, put as the code stands
    let note = cx.yaml(
        "calls.md",
        "---\nname: calling-f\ntype: finding\ndescription: How f is called\nlinks:\n- code:src/lib.rs::f\n---\nf takes one number.\n",
    )?;
    cx.reef(&repo, &["note", "put", &note]).await?;
    // its body, its doc comment, a comment in it and its format changed, each landed alone
    let mut lib = JUDGED_LIB.to_string();
    for (from, to, what) in [
        ("x + 1", "x + 2", "f adds two"),
        ("/// Adds one", "/// Adds two", "f's doc says so"),
        (
            "    x + 2\n",
            "    // two, not one\n    x + 2\n",
            "a comment in f",
        ),
        (
            "pub fn f(x: u32) -> u32 {\n    // two, not one\n    x + 2\n}",
            "pub fn f( x : u32 )\n    -> u32 { x + 2 }",
            "f on two lines",
        ),
    ] {
        lib = lib.replace(from, to);
        land(&cx, &[("src/lib.rs", &lib)], what).await?;
        // none flags it
        let ls = cx.reef(&repo, &["note", "ls"]).await?;
        assert_eq!(ls, "finding\n  calling-f: How f is called\n", "{what}");
    }
    cx.reef(&repo, &["check"]).await?;
    // a parameter added flags it in its listing
    lib = lib.replace("pub fn f( x : u32 )", "pub fn f(x: u32, y: u32)");
    land(&cx, &[("src/lib.rs", &lib)], "f takes two").await?;
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "finding\n  calling-f: How f is called (stale: code:src/lib.rs::f changed)\n"
    );
    // its get, since the commit it was written at
    let short = &first[..7];
    let got = cx.reef(&repo, &["note", "get", "calling-f"]).await?;
    assert!(
        got.starts_with(&format!(
            "---\n# version: 1\n# stale: code:src/lib.rs::f changed since {short}\nname: \
             calling-f\n"
        )),
        "{got}"
    );
    // a search hit
    let found = cx.reef(&repo, &["search", "number"]).await?;
    assert!(
        found.contains("note:calling-f (finding, stale: code:src/lib.rs::f changed)\n"),
        "{found}"
    );
    // check, naming how to clear it, though it refuses no write
    let (printed, error) = cx.failing(&repo, &["check"]).await?;
    assert_eq!(
        printed,
        format!(
            "error: note `calling-f`: ties `code:src/lib.rs::f`, changed since the note was \
             written at {short}: check it still holds, then `reef note confirm calling-f` or put \
             it again\n"
        )
    );
    assert_eq!(error, "`reef/central` has 1 problem");
    // and the note's page in the plan's book
    let page = cx
        .ax
        .service
        .chapter(&cx.ax.plan, "notes/calling-f.md", None)
        .await?
        .expect("the note's page");
    let html: String = page
        .runs
        .iter()
        .filter_map(|run| match run {
            reef_model::Run::Html { html } => Some(html.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        html.contains(r#"<span class="reef-note-stale">may be stale</span>"#),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            "Since it was written at <code>{short}</code>: <code>code:src/lib.rs::f</code> \
             changed."
        )),
        "{html}"
    );
    // and the service judged it with no repo of its own: the note reads the same through the
    // client
    let client = cx.client()?;
    let stored = client
        .note(reef_api::NotesOf::Plan(&cx.ax.plan), "calling-f")
        .await?;
    assert_eq!(
        stored.flagged,
        [reef_model::FlaggedTie {
            link: "code:src/lib.rs::f".to_string(),
            change: reef_model::TieChange::Changed,
        }]
    );
    Ok(())
}

/// A tie that watches its item's body is flagged once a token of it changes, and not by a
/// comment or its format (C188)
#[tokio::test]
async fn a_body_tie_flags_on_a_token_change_alone() -> anyhow::Result<()> {
    let cx = Cx::new("judged-body").await?;
    let repo = cx.ax.repo.clone();
    judged_crate(&cx).await?;
    // a note tying f's body
    let note = cx.yaml(
        "body.md",
        "---\nname: how-f-works\ntype: finding\ndescription: How f works\nlinks:\n- code:src/lib.rs::f?body\n---\nIt adds one.\n",
    )?;
    cx.reef(&repo, &["note", "put", &note]).await?;
    // a doc comment, a comment in it and its format changed flag nothing
    let mut lib = JUDGED_LIB.to_string();
    for (from, to, what) in [
        ("/// Adds one", "/// Adds one to x", "f's doc"),
        (
            "    x + 1\n",
            "    // one more\n    x + 1\n",
            "a comment in f",
        ),
        (
            "    // one more\n    x + 1\n",
            "    // one more\n    x\n        + 1\n",
            "f's sum on two lines",
        ),
    ] {
        lib = lib.replace(from, to);
        land(&cx, &[("src/lib.rs", &lib)], what).await?;
        let ls = cx.reef(&repo, &["note", "ls"]).await?;
        assert_eq!(ls, "finding\n  how-f-works: How f works\n", "{what}");
    }
    // a token of its body changed flags it
    lib = lib.replace("        + 1\n", "        + 2\n");
    land(&cx, &[("src/lib.rs", &lib)], "f adds two").await?;
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "finding\n  how-f-works: How f works (stale: code:src/lib.rs::f?body changed)\n"
    );
    Ok(())
}

/// A tie naming a variant or a field is flagged by a change to that member alone, never by its
/// siblings, in `reef link ls`, a search hit and check (C188)
#[tokio::test]
async fn a_member_tie_flags_on_its_member_alone() -> anyhow::Result<()> {
    let cx = Cx::new("judged-members").await?;
    let repo = cx.ax.repo.clone();
    let first = judged_crate(&cx).await?;
    // a page whose sections tie a variant and a field
    let text = "# Members\n\n## Variant\n\nThe [first variant](code:src/lib.rs::E::A) is plain.\n\n## Field\n\nThe [first field](code:src/lib.rs::S::a) is a number.\n";
    let page = cx.yaml("members.md", text)?;
    cx.reef(&repo, &["page", "put", "design/members.md", &page])
        .await?;
    let listed = cx.reef(&repo, &["link", "ls", "design/members.md"]).await?;
    assert_eq!(flagged_ties(&listed), Vec::<&str>::new(), "{listed}");
    // each one's sibling changed flags neither
    let mut lib = JUDGED_LIB
        .replace("    B,\n", "    B(u8),\n")
        .replace("pub b: u32", "pub b: u64");
    land(&cx, &[("src/lib.rs", &lib)], "the siblings change").await?;
    let listed = cx.reef(&repo, &["link", "ls", "design/members.md"]).await?;
    assert_eq!(flagged_ties(&listed), Vec::<&str>::new(), "{listed}");
    cx.reef(&repo, &["check"]).await?;
    // the variant itself changed flags its section alone
    lib = lib.replace("    A,\n", "    A(u16),\n");
    land(
        &cx,
        &[("src/lib.rs", &lib)],
        "the first variant holds a number",
    )
    .await?;
    let listed = cx.reef(&repo, &["link", "ls", "design/members.md"]).await?;
    let flagged = flagged_ties(&listed);
    assert_eq!(flagged.len(), 1, "{listed}");
    assert!(
        flagged[0].starts_with("  code:src/lib.rs::E::A  variant E::A  sig ")
            && flagged[0].ends_with("  (changed)"),
        "{listed}"
    );
    // a search hit on its section says so, and the field's doesn't
    let found = cx.reef(&repo, &["search", "plain"]).await?;
    assert!(
        found
            .lines()
            .any(|line| line.starts_with("design/members.md#variant")
                && line.ends_with("(stale: code:src/lib.rs::E::A changed)")),
        "{found}"
    );
    let found = cx.reef(&repo, &["search", "number"]).await?;
    assert!(
        found
            .lines()
            .any(|line| line.starts_with("design/members.md#field") && !line.contains("stale")),
        "{found}"
    );
    // and check lists it as the section's problem
    let (printed, _) = cx.failing(&repo, &["check"]).await?;
    assert_eq!(
        printed,
        format!(
            "error: page `design/members.md#variant`: ties `code:src/lib.rs::E::A`, changed \
             since the section was stamped at {}: check it still holds, then `reef link confirm \
             design/members.md#variant` or edit it\n",
            &first[..7]
        )
    );
    Ok(())
}

/// A tie whose item went is offered the item found elsewhere: the one with its every token
/// under another path, else the one of its kind and own name, and is gone where none is found
/// (C188)
#[tokio::test]
async fn a_moved_item_is_offered_as_its_ties_new_place() -> anyhow::Result<()> {
    let cx = Cx::new("judged-moves").await?;
    let repo = cx.ax.repo.clone();
    let first = judged_crate(&cx).await?;
    // a note tying a fn, a method and a variant
    let note = cx.yaml(
        "moves.md",
        "---\nname: moving\ntype: finding\ndescription: What moves\nlinks:\n- code:src/lib.rs::g\n- code:src/lib.rs::S::h\n- code:src/lib.rs::E::B\n---\nThey move.\n",
    )?;
    cx.reef(&repo, &["note", "put", &note]).await?;
    // g moved to another file as it was, h to another type with a new body, and B taken out
    let lib = JUDGED_LIB
        .replace("pub fn g() -> u32 {\n    7\n}\n\n", "")
        .replace(
            "impl S {\n    pub fn h(&self) -> u32 {\n        self.a + self.b\n    }\n}\n",
            "",
        )
        .replace("    B,\n", "")
        .replace(
            "pub struct Q;\n",
            "pub struct Q;\n\nimpl Q {\n    pub fn h(&self) -> u32 {\n        0\n    }\n}\n",
        );
    land(
        &cx,
        &[
            ("src/lib.rs", &lib),
            (
                "src/more.rs",
                "pub fn k() {}\n\npub fn g() -> u32 {\n    7\n}\n",
            ),
        ],
        "things move",
    )
    .await?;
    // each offered where it went, or said gone
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(
        ls,
        "finding\n  moving: What moves (stale: code:src/lib.rs::E::B gone, code:src/lib.rs::S::h \
         moved to code:src/lib.rs::Q::h, code:src/lib.rs::g moved to code:src/more.rs::g)\n"
    );
    // and check offers each move as the link to write
    let (printed, _) = cx.failing(&repo, &["check"]).await?;
    let short = &first[..7];
    assert!(
        printed.contains(&format!(
            "error: note `moving`: ties `code:src/lib.rs::g`, moved to `code:src/more.rs::g` since \
             the note was written at {short}: link that instead, if it is the same item\n"
        )),
        "{printed}"
    );
    assert!(
        printed.contains(&format!(
            "error: note `moving`: ties `code:src/lib.rs::E::B`, gone since the note was written \
             at {short}: check it still holds"
        )),
        "{printed}"
    );
    Ok(())
}

/// A flagged section is cleared by `reef link confirm`, which stamps it again at the checkout's
/// commit, and a flagged note by `reef note confirm`; a section holding no tie, or a link that
/// no longer resolves, has nothing to confirm (C188)
#[tokio::test]
async fn confirming_a_section_clears_its_flag() -> anyhow::Result<()> {
    let cx = Cx::new("judged-confirm").await?;
    let repo = cx.ax.repo.clone();
    judged_crate(&cx).await?;
    // a page section and a note, each tying f
    let text =
        "# Calls\n\nNo tie here.\n\n## Calling f\n\nCall [f](code:src/lib.rs::f) with a number.\n";
    let page = cx.yaml("calls.md", text)?;
    cx.reef(&repo, &["page", "put", "design/calls.md", &page])
        .await?;
    let note = cx.yaml(
        "calls-note.md",
        "---\nname: calling-f\ntype: finding\ndescription: How f is called\nlinks:\n- code:src/lib.rs::f\n---\nWith a number.\n",
    )?;
    cx.reef(&repo, &["note", "put", &note]).await?;
    // and a repo doc's, stamped by git's post-commit as it is committed
    write_files(
        &repo,
        &[(
            "docs/calling.md",
            "# Calling

Call [f](code:src/lib.rs::f).
",
        )],
    )?;
    commit_all(&repo, "a doc")?;
    cx.reef(&repo, &["hook", "post-commit"]).await?;
    // f's parameter changed flags all three
    let lib = JUDGED_LIB.replace("pub fn f(x: u32)", "pub fn f(x: u64)");
    let second = land(&cx, &[("src/lib.rs", &lib)], "f takes a wider number").await?;
    let listed = cx.reef(&repo, &["link", "ls"]).await?;
    assert_eq!(flagged_ties(&listed).len(), 2, "{listed}");
    let (printed, _) = cx.failing(&repo, &["check"]).await?;
    assert_eq!(printed.lines().count(), 3, "{printed}");
    assert!(
        printed.contains("error: doc `docs/calling.md#calling`: ties `code:src/lib.rs::f`"),
        "{printed}"
    );
    // a section holding no tie has nothing to confirm
    let (_, error) = cx
        .failing(&repo, &["link", "confirm", "design/calls.md#calls"])
        .await?;
    assert_eq!(
        error,
        "section `#calls` of `design/calls.md` holds no tie, so there is nothing to confirm"
    );
    // the section confirmed is stamped again at the commit the checkout is at
    let confirmed = cx
        .reef(&repo, &["link", "confirm", "design/calls.md#calling-f"])
        .await?;
    assert_eq!(
        confirmed,
        format!(
            "confirmed `design/calls.md#calling-f` at {}: 1 stamped, 0 kept, 0 dropped\n",
            &second[..12]
        )
    );
    let listed = cx.reef(&repo, &["link", "ls", "design/calls.md"]).await?;
    assert!(
        listed.starts_with(&format!(
            "design/calls.md#calling-f  (page) at {}\n",
            &second[..12]
        )),
        "{listed}"
    );
    assert_eq!(flagged_ties(&listed), Vec::<&str>::new(), "{listed}");
    // the doc's, from the worktree's file
    let confirmed = cx
        .reef(&repo, &["link", "confirm", "docs/calling.md"])
        .await?;
    assert_eq!(
        confirmed,
        format!(
            "confirmed `docs/calling.md#calling` at {}: 1 stamped, 0 kept, 0 dropped\n",
            &second[..12]
        )
    );
    // and the note confirmed too, check is clean again
    cx.reef(&repo, &["note", "confirm", "calling-f"]).await?;
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(ls, "finding\n  calling-f: How f is called\n");
    cx.reef(&repo, &["check"]).await?;
    // a whole page confirmed at once, once f went, is refused, naming the closest
    let gone = lib.replace("pub fn f(x: u64)", "pub fn ff(x: u64)");
    land(&cx, &[("src/lib.rs", &gone)], "f is renamed").await?;
    let (_, error) = cx
        .failing(&repo, &["link", "confirm", "design/calls.md"])
        .await?;
    assert!(
        error.contains("so nothing was confirmed")
            && error.contains("`code:src/lib.rs::f` names no item of `src/lib.rs`"),
        "{error}"
    );
    Ok(())
}

/// A section stamped at a commit the plan's newest ingested commit hasn't reached isn't judged,
/// though that code differs from its stamp, and one written beside its writer's own
/// uncommitted edit isn't flagged before or after the edit lands (C188)
#[tokio::test]
async fn a_section_isnt_judged_before_its_writers_commit_is_ingested() -> anyhow::Result<()> {
    let cx = Cx::new("judged-reach").await?;
    let repo = cx.ax.repo.clone();
    judged_crate(&cx).await?;
    // f's parameter changed and committed, but not ingested
    let wider = JUDGED_LIB.replace("pub fn f(x: u32)", "pub fn f(x: u64)");
    write_files(&repo, &[("src/lib.rs", &wider)])?;
    commit_all(&repo, "f takes a wider number")?;
    // a page section tying f, stamped at that commit
    let text = "# Calls\n\nCall [f](code:src/lib.rs::f) with a wide number.\n";
    let page = cx.yaml("ahead.md", text)?;
    cx.reef(&repo, &["page", "put", "design/ahead.md", &page])
        .await?;
    // the newest ingested commit differs, but hasn't reached it, so it isn't judged
    let listed = cx.reef(&repo, &["link", "ls", "design/ahead.md"]).await?;
    assert_eq!(flagged_ties(&listed), Vec::<&str>::new(), "{listed}");
    cx.reef(&repo, &["check"]).await?;
    // once ingested, it is as stamped
    cx.reef(&repo, &["code", "ingest"]).await?;
    let listed = cx.reef(&repo, &["link", "ls", "design/ahead.md"]).await?;
    assert_eq!(flagged_ties(&listed), Vec::<&str>::new(), "{listed}");
    // a note put beside an uncommitted edit to f isn't flagged while the edit is uncommitted
    let wider_still = wider.replace("pub fn f(x: u64)", "pub fn f(x: u128)");
    std::fs::write(repo.join("src/lib.rs"), &wider_still)?;
    let note = cx.yaml(
        "own.md",
        "---\nname: own-edit\ntype: finding\ndescription: Its own edit\nlinks:\n- code:src/lib.rs::f\n---\nf takes a u128.\n",
    )?;
    cx.reef(&repo, &["note", "put", &note]).await?;
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(ls, "finding\n  own-edit: Its own edit\n");
    // nor once it lands, while the section, written before it, is flagged
    land(&cx, &[], "f takes a wider number still").await?;
    let ls = cx.reef(&repo, &["note", "ls"]).await?;
    assert_eq!(ls, "finding\n  own-edit: Its own edit\n");
    let listed = cx.reef(&repo, &["link", "ls", "design/ahead.md"]).await?;
    assert!(listed.ends_with("  (changed)\n"), "{listed}");
    Ok(())
}

/// The text of a lib whose generic fn calls a trait's own fn, which an impl's method implements,
/// calling a helper, and a test calling the generic fn with the impl's type (C195)
const SPEAK_LIB: &str = "\
/// Speaks
pub trait Speak {
    /// Says how loud
    fn speak(&self) -> u32;
}

/// A dog
pub struct Dog;

impl Speak for Dog {
    fn speak(&self) -> u32 {
        bark()
    }
}

/// How loud a bark is
fn bark() -> u32 {
    3
}

/// Speaks twice as loud
pub fn loud<S: Speak>(s: &S) -> u32 {
    s.speak() * 2
}

#[cfg(test)]
mod tests {
    #[test]
    fn loud_doubles() {
        assert_eq!(super::loud(&super::Dog), 6);
    }
}
";

/// A project of one plan whose repo holds [`SPEAK_LIB`] and an integration test calling it,
/// its code ingested and its tests' reach kept, returning the repo and the commit (C195)
///
/// # Arguments
///
/// * `cx` - The served service and its config
/// * `project` - The project's name, which names its repo
async fn speaking(cx: &Cx, project: &str) -> anyhow::Result<(PathBuf, String)> {
    let repo = cx.repo(project)?;
    commit_file(&repo, "Cargo.toml", "[package]\nname = \"speak\"\n")?;
    commit_file(&repo, "src/lib.rs", SPEAK_LIB)?;
    let head = commit_file(
        &repo,
        "tests/calls.rs",
        "#[test]\nfn dog_speaks() {\n    assert_eq!(speak::loud(&speak::Dog), 6);\n}\n",
    )?;
    cx.reef(&repo, &["project", "add", project]).await?;
    cx.reef(&repo, &["plan", "new", "central"]).await?;
    cx.reef(&repo, &["code", "ingest"]).await?;
    // its reach is kept after the ingest has its answer
    cx.ax.service.reach_settled().await;
    Ok((repo, head))
}

/// The tests an item of `src/lib.rs` opened in the code graph's panel names, by path, each with
/// its steps (C195)
///
/// # Arguments
///
/// * `service` - The service the panel reads
/// * `project` - The project's name
/// * `sha` - The commit
/// * `name` - The item's name in `src/lib.rs`
async fn panel_tests<B: reef_service::Backend>(
    service: &reef_service::Service<B>,
    project: &str,
    sha: &str,
    name: &str,
) -> anyhow::Result<Vec<(String, u32)>> {
    let plan = PlanName::new(project, "central")?;
    let item = service
        .code_item(
            &plan,
            sha,
            "src/lib.rs",
            name,
            reef_service::Asker::default(),
        )
        .await?;
    Ok(item
        .tests
        .into_iter()
        .map(|test| (test.path, test.steps))
        .collect())
}

/// A test that reaches an impl's method only through the trait's own fn its generic fn calls is
/// named in the method's panel, a step past the trait's fn, and in the panels of what the method
/// calls (C195)
#[tokio::test]
async fn an_impls_method_is_reached_through_its_traits_fn() -> anyhow::Result<()> {
    let cx = Cx::new("reach-trait").await?;
    let (repo, head) = speaking(&cx, "speak").await?;
    // `loud` calls the trait's own fn, and nothing calls the impl's method
    let loud = cx
        .reef(&repo, &["code", "edges", "src/lib.rs::loud"])
        .await?;
    assert!(
        loud.contains("calls\n  src/lib.rs::Speak::speak  line "),
        "{loud}"
    );
    let method = cx
        .reef(
            &repo,
            &["code", "edges", "src/lib.rs::<Dog as Speak>::speak"],
        )
        .await?;
    assert!(!method.contains("called by"), "{method}");
    // yet both tests are named in the method's panel, a step past the trait's fn
    let service = &cx.ax.service;
    let both = |steps: u32| {
        vec![
            ("calls::dog_speaks".to_string(), steps),
            ("speak::tests::loud_doubles".to_string(), steps),
        ]
    };
    assert_eq!(panel_tests(service, "speak", &head, "loud").await?, both(1));
    assert_eq!(
        panel_tests(service, "speak", &head, "Speak::speak").await?,
        both(2)
    );
    assert_eq!(
        panel_tests(service, "speak", &head, "<Dog as Speak>::speak").await?,
        both(3)
    );
    // and in the panel of what the method calls
    assert_eq!(panel_tests(service, "speak", &head, "bark").await?, both(4));
    Ok(())
}

/// The text of a lib whose start calls a generic fn, which calls a trait's own fn two types
/// implement, each calling a helper, and a fn whose untyped receiver's call may be either of two
/// types' methods (C208)
const CALLING_LIB: &str = "\
/// Speaks
pub trait Speak {
    /// Says how loud
    fn speak(&self) -> u32;
}

/// A dog
pub struct Dog;

impl Speak for Dog {
    fn speak(&self) -> u32 {
        bark()
    }
}

/// A cat
pub struct Cat;

impl Speak for Cat {
    fn speak(&self) -> u32 {
        purr()
    }
}

/// How loud a bark is
fn bark() -> u32 {
    3
}

/// How loud a purr is
fn purr() -> u32 {
    1
}

/// Speaks twice as loud
pub fn loud<S: Speak>(s: &S) -> u32 {
    s.speak() * 2
}

/// The one
pub struct A;

/// The other
pub struct B;

impl A {
    /// The one's
    pub fn frobnicate(&self) {}
}

impl B {
    /// The other's
    pub fn frobnicate(&self) {}
}

/// An untyped receiver's call may be either's
pub fn either(items: Vec<A>) {
    for item in items {
        item.frobnicate();
    }
}

/// Where it starts
pub fn start() -> u32 {
    either(Vec::new());
    loud(&Dog)
}
";

/// The fns of a calls graph by label, and its arrows by their ends' labels and whether each is
/// solid, sorted (C208)
///
/// # Arguments
///
/// * `graph` - The graph
fn calls_drawn(graph: &reef_api::CodeGraph) -> (Vec<String>, Vec<(String, String, bool)>) {
    let mut fns: Vec<String> = graph
        .nodes
        .iter()
        .filter(|node| !node.kind.opens())
        .map(|node| node.label.clone())
        .collect();
    fns.sort();
    let mut arrows: Vec<(String, String, bool)> = graph
        .arrows
        .iter()
        .map(|arrow| {
            (
                graph.nodes[arrow.from].label.clone(),
                graph.nodes[arrow.to].label.clone(),
                arrow.calls,
            )
        })
        .collect();
    arrows.sort();
    (fns, arrows)
}

/// A crate a value of another crate's is passed into, which gives it back
const VALUED_LIB: &str = "pub fn store(conf: &Conf) -> Conf {
    check(conf);
    conf.clone()
}
pub fn check(c: &Conf) {}
#[derive(Clone)]
pub struct Conf;
";

/// A binary passing its `conf` into the other crate, and on with what comes back
const VALUED_MAIN: &str = "use lib::{store, Conf};
fn main() {
    let conf = Conf;
    run(&conf);
}
fn run(conf: &Conf) {
    let kept = store(conf);
    show(&kept);
}
fn show(c: &Conf) {}
";

/// A param followed through its calls crosses into the crate it is passed to, each arrow named
/// by the param it becomes, back out into the `let` a fn gives it back to, and on, each fn's
/// lines reading it lit; its fn's panel offers its params and `let`s, and a value the fn
/// doesn't bind is refused (C210)
#[tokio::test]
async fn a_param_followed_crosses_crates_named_by_each_param() -> anyhow::Result<()> {
    use reef_api::CodeCalls;
    let cx = Cx::new("value-chain").await?;
    let repo = cx.repo("valued")?;
    commit_file(
        &repo,
        "Cargo.toml",
        "[workspace]\nmembers = [\"app\", \"lib\"]\n",
    )?;
    commit_file(&repo, "lib/Cargo.toml", "[package]\nname = \"lib\"\n")?;
    commit_file(&repo, "lib/src/lib.rs", VALUED_LIB)?;
    commit_file(
        &repo,
        "app/Cargo.toml",
        "[package]\nname = \"app\"\n\n[dependencies]\nlib = { path = \"../lib\" }\n",
    )?;
    let head = commit_file(&repo, "app/src/main.rs", VALUED_MAIN)?;
    cx.reef(&repo, &["project", "add", "valued"]).await?;
    cx.reef(&repo, &["plan", "new", "central"]).await?;
    cx.reef(&repo, &["code", "ingest"]).await?;
    cx.ax.service.reach_settled().await;
    let service = &cx.ax.service;
    let plan = PlanName::new("valued", "central")?;
    // `run`'s `conf`, with its code
    let asked = CodeCalls::of_value("app/src/main.rs::run", "conf");
    let graph = service
        .code_calls(&plan, &asked, true, reef_service::Asker::default())
        .await?
        .expect("code is ingested");
    let label = |at: usize| graph.nodes[at].label.clone();
    let mut arrows: Vec<(String, String, String)> = graph
        .arrows
        .iter()
        .map(|arrow| {
            (
                label(arrow.from),
                label(arrow.to),
                arrow.label.clone().unwrap_or_default(),
            )
        })
        .collect();
    arrows.sort();
    assert_eq!(
        arrows,
        [
            ("run", "show", "c"),
            ("run", "store", "conf"),
            ("store", "check", "c"),
            ("store", "run", "\u{21a9} kept"),
        ]
        .map(|(from, to, label)| (from.to_string(), to.to_string(), label.to_string()))
    );
    // across both crates, each fn lit where it reads the value
    let crates: Vec<&str> = graph
        .nodes
        .iter()
        .filter(|node| node.kind == reef_api::CodeKind::Crate)
        .map(|node| node.label.as_str())
        .collect();
    assert_eq!(crates, ["app", "lib"]);
    let lit = |name: &str| {
        graph
            .nodes
            .iter()
            .find(|node| node.name.as_deref() == Some(name))
            .map(|node| node.lit.clone())
            .unwrap_or_else(|| panic!("a box for {name}"))
    };
    assert_eq!(lit("run"), [7, 8]);
    assert_eq!(lit("store"), [2, 3]);
    assert!(
        graph
            .nodes
            .iter()
            .all(|node| node.code.is_some() || node.kind.opens())
    );
    let drawn = graph.calls.expect("it says what it drew");
    assert_eq!(drawn.asked.value.as_deref(), Some("conf"));
    assert_eq!(drawn.reached, 3);
    // its fn's panel offers its param, then its `let`
    let panel = service
        .code_item(
            &plan,
            &head,
            "app/src/main.rs",
            "run",
            reef_service::Asker::default(),
        )
        .await?;
    let offered: Vec<(String, Option<u32>, u32)> = panel
        .values
        .iter()
        .map(|binding| (binding.name.clone(), binding.param, binding.line))
        .collect();
    assert_eq!(
        offered,
        [
            ("conf".to_string(), Some(0), 6),
            ("kept".to_string(), None, 7)
        ]
    );
    // and a value it doesn't bind is refused
    let refused = service
        .code_calls(
            &plan,
            &CodeCalls::of_value("app/src/main.rs::run", "nope"),
            false,
            reef_service::Asker::default(),
        )
        .await
        .unwrap_err();
    assert!(
        format!("{refused:#}").contains("binds no param"),
        "{refused:#}"
    );
    Ok(())
}

/// The service's calls from a fn walk its call edges, through a trait's own fn to each impl's,
/// a call deeper, and its maybe edges only when asked, drawn dashed, each fn once, counting the
/// calls of those at the depth (C208)
#[tokio::test]
async fn calls_from_a_fn_walk_through_traits_and_maybe_edges() -> anyhow::Result<()> {
    use reef_api::CodeCalls;
    let cx = Cx::new("calls-from").await?;
    let repo = cx.repo("calling")?;
    commit_file(&repo, "Cargo.toml", "[package]\nname = \"calling\"\n")?;
    commit_file(&repo, "src/lib.rs", CALLING_LIB)?;
    cx.reef(&repo, &["project", "add", "calling"]).await?;
    cx.reef(&repo, &["plan", "new", "central"]).await?;
    cx.reef(&repo, &["code", "ingest"]).await?;
    let service = &cx.ax.service;
    let plan = PlanName::new("calling", "central")?;
    let read = |depth: u32, maybe: bool| {
        let asked = CodeCalls {
            from: "src/lib.rs::start".to_string(),
            value: None,
            depth,
            maybe,
            open: BTreeSet::new(),
        };
        let plan = plan.clone();
        async move {
            service
                .code_calls(&plan, &asked, false, reef_service::Asker::default())
                .await?
                .ok_or_else(|| anyhow::anyhow!("no code was answered"))
        }
    };
    let own = |names: &[&str]| -> Vec<String> {
        let mut names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
        names.sort();
        names
    };
    let arrow = |from: &str, to: &str, solid: bool| (from.to_string(), to.to_string(), solid);
    // three calls deep with no maybe calls: the generic fn, the trait's fn, and each impl's a
    // call past it, through the trait's fn, each counting the helper it calls past the depth
    let plain = read(3, false).await?;
    let (fns, arrows) = calls_drawn(&plain);
    assert_eq!(
        fns,
        own(&[
            "start",
            "either",
            "loud",
            "Speak::speak",
            "Dog::speak",
            "Cat::speak"
        ])
    );
    assert_eq!(
        arrows,
        [
            arrow("Speak::speak", "Cat::speak", true),
            arrow("Speak::speak", "Dog::speak", true),
            arrow("loud", "Speak::speak", true),
            arrow("start", "either", true),
            arrow("start", "loud", true),
        ]
    );
    let more = |graph: &reef_api::CodeGraph, label: &str| {
        graph
            .nodes
            .iter()
            .find(|node| node.label == label)
            .map(|node| node.more)
    };
    assert_eq!(more(&plain, "Dog::speak"), Some(1));
    assert_eq!(more(&plain, "Cat::speak"), Some(1));
    assert_eq!(more(&plain, "either"), Some(0));
    let calls = plain.calls.expect("a calls graph says what it drew");
    assert_eq!((calls.reached, calls.folded), (5, 0));
    // with maybe calls followed, `either` may call each type's method, drawn dashed
    let maybe = read(3, true).await?;
    let (fns, arrows) = calls_drawn(&maybe);
    assert!(fns.contains(&"A::frobnicate".to_string()), "{fns:?}");
    assert!(fns.contains(&"B::frobnicate".to_string()), "{fns:?}");
    assert!(
        arrows.contains(&arrow("either", "A::frobnicate", false)),
        "{arrows:?}"
    );
    assert!(
        arrows.contains(&arrow("either", "B::frobnicate", false)),
        "{arrows:?}"
    );
    assert!(arrows.contains(&arrow("loud", "Speak::speak", true)));
    // and four calls deep reaches each impl's helper, counting nothing past it
    let deeper = read(4, false).await?;
    let (fns, _) = calls_drawn(&deeper);
    assert!(fns.contains(&"bark".to_string()) && fns.contains(&"purr".to_string()));
    assert_eq!(more(&deeper, "Dog::speak"), Some(0));
    Ok(())
}

/// A crate whose fns write their signatures each their own way (C204)
const SIGNED_LIB: &str = "\
/// A store
pub struct Store;

impl Store {
    /// Takes a row
    pub async fn take(&mut self, mut row: u64, (a, _): (u8, u8)) -> Option<u64> {
        row += a as u64;
        Some(row)
    }
}

/// Reads
pub trait Reader {
    /// Reads one
    unsafe fn read(&self, at: usize) -> Vec<u8>;
}

impl Reader for Store {
    unsafe fn read(&self, at: usize) -> Vec<u8> {
        vec![0; at]
    }
}

/// The limit
pub const fn limit() -> usize {
    8
}
";

/// An ingest keeps each fn's signature, which a file's items, a level's boxes and an item's
/// panel serve, and the service refuses code a walker newer than its own read (C204)
#[tokio::test]
async fn an_ingest_keeps_a_fns_signature_and_serves_it() -> anyhow::Result<()> {
    use reef_api::code::{CODE_VERSION, CodeLacks, Param, Signature};
    use reef_api::{AddCodeBlobs, AddCodeCommit, CodeKind, CodeOpen};
    let cx = Cx::new("signatures").await?;
    let repo = cx.repo("signed")?;
    commit_file(&repo, "Cargo.toml", "[package]\nname = \"signed\"\n")?;
    let head = commit_file(&repo, "src/lib.rs", SIGNED_LIB)?;
    cx.reef(&repo, &["project", "add", "signed"]).await?;
    cx.reef(&repo, &["plan", "new", "central"]).await?;
    cx.reef(&repo, &["code", "ingest"]).await?;
    // the signature each fn keeps, and the items that keep none
    let take = Signature {
        is_async: true,
        params: vec![
            Param::new("&mut self", None),
            Param::new("mut row", Some("u64")),
            Param::new("(a, _)", Some("(u8, u8)")),
        ],
        returns: Some("Option<u64>".to_string()),
        ..Signature::default()
    };
    let read = Signature {
        is_unsafe: true,
        params: vec![Param::new("&self", None), Param::new("at", Some("usize"))],
        returns: Some("Vec<u8>".to_string()),
        ..Signature::default()
    };
    let limit = Signature {
        is_const: true,
        returns: Some("usize".to_string()),
        ..Signature::default()
    };
    let kept = [
        ("Store::take", Some(&take)),
        ("Reader::read", Some(&read)),
        ("<Store as Reader>::read", Some(&read)),
        ("limit", Some(&limit)),
        ("Store", None),
        ("impl Store", None),
        ("Reader", None),
    ];
    // the ingest kept each, as the file's items read
    let client = cx.client()?;
    let items = client.code_items("signed", &head, "src/lib.rs").await?;
    for (name, signature) in kept {
        let item = items
            .items
            .iter()
            .find(|item| item.name == name)
            .unwrap_or_else(|| panic!("no {name}"));
        assert_eq!(item.signature.as_ref(), signature, "{name}");
    }
    // a level's boxes serve them, once the crate and its module are open
    let service = &cx.ax.service;
    let plan = PlanName::new("signed", "central")?;
    let mut open = CodeOpen::default();
    for kind in [CodeKind::Crate, CodeKind::Module] {
        let graph = service
            .code_graph(&plan, &open, false, reef_service::Asker::default())
            .await?
            .expect("ingested");
        let opened = graph
            .nodes
            .iter()
            .find(|node| node.kind == kind)
            .unwrap_or_else(|| panic!("no {kind:?}"));
        match kind {
            CodeKind::Crate => open.crates.insert(opened.id.clone()),
            _ => open.modules.insert(opened.id.clone()),
        };
    }
    let graph = service
        .code_graph(&plan, &open, false, reef_service::Asker::default())
        .await?
        .expect("ingested");
    // an impl of a type the module holds is drawn as the type's box, so has none of its own
    for (name, signature) in kept.iter().filter(|(name, _)| !name.starts_with("impl ")) {
        let signature = *signature;
        let node = graph
            .nodes
            .iter()
            .find(|node| node.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no box for {name}"));
        assert_eq!(node.signature.as_ref(), signature, "{name}");
    }
    // a crate's box and a module's keep none
    assert!(
        graph
            .nodes
            .iter()
            .filter(|node| node.kind.opens())
            .all(|node| node.signature.is_none())
    );
    // and an item's panel serves its signature
    let panel = service
        .code_item(
            &plan,
            &head,
            "src/lib.rs",
            "Store::take",
            reef_service::Asker::default(),
        )
        .await?;
    assert_eq!(panel.item.signature.as_ref(), Some(&take));
    // a walker newer than the service's is refused at each step of an ingest, keeping nothing
    let newer = CODE_VERSION + 1;
    let lacks = CodeLacks {
        version: newer,
        commit: head.clone(),
        blobs: Vec::new(),
    };
    let refused = client.code_lacks("signed", &lacks).await.unwrap_err();
    assert!(
        refused.to_string().contains("upgrade reef-serve"),
        "{refused:#}"
    );
    let blobs = AddCodeBlobs {
        version: newer,
        blobs: Vec::new(),
    };
    assert!(client.add_code_blobs("signed", &blobs).await.is_err());
    let mut commit = client.code_commit("signed", &head).await?.unwrap().commit;
    commit.version = newer;
    let add = AddCodeCommit {
        commit,
        branch: Some("main".to_string()),
    };
    assert!(client.add_code_commit("signed", &add).await.is_err());
    Ok(())
}

/// A crate whose first fn calls a second on two lines and a third on one, for C209's code
/// inlined: its lines, from 1, are the doc comment, `fn start`, the two calls to `helper`, the
/// call to `other` and the closing brace
const INLINED_LIB: &str = "\
/// Starts it
pub fn start() -> u32 {
    let a = helper(1);
    let b = helper(2);
    a + other(b)
}

/// Helps it
pub fn helper(n: u32) -> u32 {
    n + 1
}

/// Doubles it
pub fn other(n: u32) -> u32 {
    n * 2
}
";

/// A code graph asked with code inlined carries each fn's source, numbered as its file and
/// highlighted, its declaring line found, and each arrow from a fn keeps the lines of the calls
/// it stands for; asked without, no box carries any (C209)
#[tokio::test]
async fn a_graph_asked_with_code_carries_each_fns_lines() -> anyhow::Result<()> {
    use reef_api::{CodeKind, CodeOpen, CodeRun, Hl};
    let cx = Cx::new("inlined").await?;
    let repo = cx.repo("inlined")?;
    commit_file(&repo, "Cargo.toml", "[package]\nname = \"inlined\"\n")?;
    commit_file(&repo, "src/lib.rs", INLINED_LIB)?;
    cx.reef(&repo, &["project", "add", "inlined"]).await?;
    cx.reef(&repo, &["plan", "new", "central"]).await?;
    cx.reef(&repo, &["code", "ingest"]).await?;
    // the crate and its module opened
    let service = &cx.ax.service;
    let plan = PlanName::new("inlined", "central")?;
    let mut open = CodeOpen::default();
    for kind in [CodeKind::Crate, CodeKind::Module] {
        let graph = service
            .code_graph(&plan, &open, false, reef_service::Asker::default())
            .await?
            .expect("ingested");
        let opened = graph
            .nodes
            .iter()
            .find(|node| node.kind == kind)
            .unwrap_or_else(|| panic!("no {kind:?}"));
        match kind {
            CodeKind::Crate => open.crates.insert(opened.id.clone()),
            _ => open.modules.insert(opened.id.clone()),
        };
    }
    // asked without code, no box carries any, though its arrows keep their lines
    let bare = service
        .code_graph(&plan, &open, false, reef_service::Asker::default())
        .await?
        .expect("ingested");
    assert!(bare.nodes.iter().all(|node| node.code.is_none()));
    let at = |graph: &reef_api::CodeGraph, name: &str| {
        graph
            .nodes
            .iter()
            .position(|node| node.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no box for {name}"))
    };
    let lines = |graph: &reef_api::CodeGraph, from: &str, to: &str| {
        let (from, to) = (at(graph, from), at(graph, to));
        graph
            .arrows
            .iter()
            .find(|arrow| arrow.from == from && arrow.to == to)
            .unwrap_or_else(|| panic!("no arrow from {from} to {to}"))
            .lines
            .clone()
    };
    assert_eq!(lines(&bare, "start", "helper"), [3, 4]);
    assert_eq!(lines(&bare, "start", "other"), [5]);
    // asked with code, each fn's box carries its source
    let graph = service
        .code_graph(&plan, &open, true, reef_service::Asker::default())
        .await?
        .expect("ingested");
    let start = graph.nodes[at(&graph, "start")]
        .code
        .clone()
        .expect("start's code");
    assert_eq!((start.first, start.head), (1, 1));
    assert_eq!(start.lines.len(), 6);
    assert_eq!(
        start.lines[0],
        [CodeRun(Some(Hl::Comment), "/// Starts it".to_string())]
    );
    assert!(start.lines[1].contains(&CodeRun(Some(Hl::Title), "start".to_string())));
    let text: String = start.lines[2].iter().map(|run| run.1.as_str()).collect();
    assert_eq!(text, "    let a = helper(1);");
    let other = graph.nodes[at(&graph, "other")]
        .code
        .clone()
        .expect("other's code");
    assert_eq!((other.first, other.head, other.lines.len()), (13, 1, 4));
    // the crate's box and the module's carry none, and the arrows are as they were
    assert!(
        graph
            .nodes
            .iter()
            .filter(|node| node.kind.opens())
            .all(|node| node.code.is_none())
    );
    assert_eq!(graph.arrows, bare.arrows);
    // a fn's calls graph carries them too
    let asked = reef_api::CodeCalls {
        from: graph.nodes[at(&graph, "start")].id.clone(),
        value: None,
        depth: 1,
        maybe: false,
        open: Default::default(),
    };
    let calls = service
        .code_calls(&plan, &asked, true, reef_service::Asker::default())
        .await?
        .expect("ingested");
    assert!(calls.nodes[at(&calls, "helper")].code.is_some());
    assert_eq!(lines(&calls, "start", "helper"), [3, 4]);
    Ok(())
}

/// Each ingest keeps each test fn's reach for the commit it makes its branch's newest, letting
/// go of the commit's before, and an item's tests are read from what was kept (C195)
#[tokio::test]
async fn each_ingest_keeps_its_tests_reach() -> anyhow::Result<()> {
    let cx = Cx::new("reach-kept").await?;
    let (repo, first) = speaking(&cx, "kept").await?;
    let store = cx.ax.service.store();
    // the ingest kept each test fn's reach, the impl's method through the trait's fn
    let kept = store
        .commit_reach("kept", &first)
        .await?
        .expect("the ingest kept its tests' reach");
    let tests: Vec<(&str, &str)> = kept
        .tests
        .iter()
        .map(|test| (test.file.as_str(), test.name.as_str()))
        .collect();
    assert_eq!(
        tests,
        [
            ("src/lib.rs", "tests::loud_doubles"),
            ("tests/calls.rs", "dog_speaks")
        ]
    );
    for test in &kept.tests {
        let reached = &test.reached["src/lib.rs"];
        for item in [("<Dog as Speak>::speak", 3), ("bark", 4), ("loud", 1)] {
            assert!(
                reached.contains(&(item.0.to_string(), item.1)),
                "{}: {reached:?}",
                test.name
            );
        }
    }
    // a second commit keeps its own, a third test's among them, and lets the first's go
    let quiet = "#[test]\nfn dog_speaks() {\n    assert_eq!(speak::loud(&speak::Dog), 6);\n}\n\n#[test]\nfn dog_is_a_dog() {\n    let _ = speak::Dog;\n}\n";
    let second = commit_file(&repo, "tests/calls.rs", quiet)?;
    cx.reef(&repo, &["code", "ingest"]).await?;
    cx.ax.service.reach_settled().await;
    assert_eq!(store.commit_reach("kept", &first).await?, None);
    let kept = store
        .commit_reach("kept", &second)
        .await?
        .expect("the second ingest kept its tests' reach");
    assert_eq!(kept.tests.len(), 3);
    let dog = kept
        .tests
        .iter()
        .find(|test| test.name == "dog_is_a_dog")
        .unwrap();
    assert_eq!(dog.reached["src/lib.rs"], [("Dog".to_string(), 1)]);
    // the reach kept, with `dog_speaks` doctored to reach `bark` no more, is what a service
    // restarted over the same rows names in `bark`'s panel
    let mut doctored = kept.clone();
    for test in doctored
        .tests
        .iter_mut()
        .filter(|test| test.name == "dog_speaks")
    {
        for items in test.reached.values_mut() {
            items.retain(|(name, _)| name != "bark");
        }
    }
    store.keep_reach("kept", &second, &doctored).await?;
    let restarted =
        reef_service::Service::new(reef_service::Store::new(store.backend().inner().clone()));
    assert_eq!(
        panel_tests(&restarted, "kept", &second, "bark").await?,
        [("speak::tests::loud_doubles".to_string(), 4)]
    );
    // while the walk, which the service that kept it holds in memory still, names both
    assert_eq!(
        panel_tests(&cx.ax.service, "kept", &second, "bark").await?,
        [
            ("calls::dog_speaks".to_string(), 4),
            ("speak::tests::loud_doubles".to_string(), 4)
        ]
    );
    Ok(())
}

/// `reef test --affected`'s reads: the maps that stand for a commit, its own else its branch's
/// newest, and the tests that reach a change's items by reach, with every test fn (C197)
#[tokio::test]
async fn the_tests_reaching_an_item_are_read() -> anyhow::Result<()> {
    use reef_api::code::{CoveredItem, MapsQuery, ReachingQuery};
    let cx = Cx::new("reaching").await?;
    let (repo, head) = speaking(&cx, "reaching").await?;
    let client = cx.client()?;
    let branch = git::run(&repo, &["branch", "--show-current"])?;
    let item = |file: &str, name: &str| CoveredItem {
        file: file.to_string(),
        name: name.to_string(),
    };
    // the ingested commit's reach stands for itself, and no coverage map is kept yet
    let query = MapsQuery {
        commit: Some(head.clone()),
        branches: vec![Some(branch.clone())],
    };
    let maps = client.code_maps("reaching", &query).await?.unwrap();
    assert_eq!(maps.reach.map(|at| at.commit), Some(head.clone()));
    assert_eq!(maps.coverage, None);
    // a commit never ingested is stood for by its branch's newest
    let unknown = "0".repeat(40);
    let query = MapsQuery {
        commit: Some(unknown.clone()),
        branches: vec![None, Some(branch.clone())],
    };
    let maps = client.code_maps("reaching", &query).await?.unwrap();
    let reach = maps.reach.unwrap();
    assert_eq!(
        (reach.commit.as_str(), reach.branch.as_deref()),
        (head.as_str(), Some(branch.as_str()))
    );
    // `bark` is reached by both tests, through the trait's fn for one of them
    let asked = ReachingQuery {
        items: vec![item("src/lib.rs", "bark"), item("src/lib.rs", "gone")],
    };
    let reaching = client
        .tests_reaching("reaching", &head, &asked)
        .await?
        .unwrap();
    let tests: Vec<(&str, &str)> = reaching
        .tests
        .iter()
        .map(|test| (test.file.as_str(), test.name.as_str()))
        .collect();
    assert_eq!(
        tests,
        [
            ("src/lib.rs", "tests::loud_doubles"),
            ("tests/calls.rs", "dog_speaks")
        ]
    );
    assert_eq!((reaching.reaching, reaching.found), (vec![0, 1], 1));
    // a test fn asked about reaches itself, and nothing else does
    let asked = ReachingQuery {
        items: vec![item("tests/calls.rs", "dog_speaks")],
    };
    let reaching = client
        .tests_reaching("reaching", &head, &asked)
        .await?
        .unwrap();
    assert_eq!(reaching.reaching, [1]);
    // while a commit never ingested has none
    assert_eq!(
        client.tests_reaching("reaching", &unknown, &asked).await?,
        None
    );
    // a coverage map kept on the branch stands for a commit of it that has none
    let map = reef_api::code::CoverageMap {
        version: reef_api::code::COVERAGE_VERSION,
        branch: Some(branch.clone()),
        dirty: true,
        run: None,
        items: vec![item("src/lib.rs", "bark")],
        tests: vec![reef_api::code::TestCoverage {
            binary: "speak::calls".to_string(),
            test: "dog_speaks".to_string(),
            test_fn: None,
            ran: vec![0],
        }],
    };
    client.put_coverage("reaching", &head, &map).await?.unwrap();
    let maps = client.code_maps("reaching", &query).await?.unwrap();
    let coverage = maps.coverage.unwrap();
    assert_eq!(
        (coverage.commit.as_str(), coverage.dirty, coverage.tests),
        (head.as_str(), true, 1)
    );
    Ok(())
}

/// One commit replayed by [`the_last_100_commits_replayed`]
#[derive(Debug, Default)]
struct Replayed {
    /// The commit, short
    commit: String,
    /// How many files it changed
    files: usize,
    /// Why it ran the whole suite, if it did
    whole: Option<String>,
    /// `reef-api`'s tests it ran at
    listed: usize,
    /// Those chosen with reach and the parent's map
    chosen: usize,
    /// Those chosen with reach alone
    chosen_by_reach: usize,
    /// Those that ran an item it changed, at it or its parent
    truth: usize,
    /// Those of the truth left out with reach and the parent's map
    missed: Vec<String>,
    /// Those of the truth left out with reach alone
    missed_by_reach: Vec<String>,
    /// The repo's test fns chosen by reach and the fallbacks, and all of them, both workspaces'
    repo: (usize, usize),
}

/// The middle of some shares, the mean of the two in the middle for an even count
///
/// # Arguments
///
/// * `shares` - The shares
fn median(mut shares: Vec<f64>) -> f64 {
    if shares.is_empty() {
        return 0.0;
    }
    shares.sort_by(f64::total_cmp);
    let middle = shares.len() / 2;
    match shares.len() % 2 {
        0 => (shares[middle - 1] + shares[middle]) / 2.0,
        _ => shares[middle],
    }
}

/// The packages of a workspace of a checkout, from `cargo metadata` offline
///
/// # Arguments
///
/// * `checkout` - The checkout's root
/// * `manifest` - The workspace's manifest, else the root's
fn replay_packages(
    checkout: &Path,
    manifest: Option<&str>,
) -> anyhow::Result<reef::test_run::affected::Packages> {
    let mut command = std::process::Command::new("cargo");
    command
        .args(["metadata", "--format-version", "1", "--offline"])
        .current_dir(checkout);
    if let Some(manifest) = manifest {
        command.args(["--manifest-path", manifest]);
    }
    let output = command.output()?;
    anyhow::ensure!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    reef::test_run::affected::Packages::from_metadata(&output.stdout, checkout)
}

/// The test fns of a workspace's members that reach and the fallbacks choose of a change, and
/// all of them, as `reef test --affected` would count them in test fns
///
/// # Arguments
///
/// * `packages` - The workspace's packages
/// * `changes` - What changed, read with those packages
/// * `reaching` - The tests reaching it at the parent, with every test fn there
fn repo_share(
    packages: &reef::test_run::affected::Packages,
    changes: &reef::test_run::affected::Changes,
    reaching: &reef_api::code::TestsReaching,
) -> (usize, usize) {
    // the members' test fns, each with its package
    let fns: Vec<(usize, &str)> = reaching
        .tests
        .iter()
        .enumerate()
        .filter_map(|(at, test)| Some((at, packages.package_of(&test.file)?)))
        .filter(|(_, package)| packages.members.contains(*package))
        .collect();
    let all = fns.len();
    if changes.is_empty() {
        return (0, all);
    }
    if changes.whole().is_some() {
        return (all, all);
    }
    // the packages a file no map speaks for runs, with their dependents
    let fallen: BTreeSet<&str> = changes
        .fallback_packages()
        .into_iter()
        .flat_map(|package| {
            packages
                .dependents
                .get(package)
                .into_iter()
                .flatten()
                .map(String::as_str)
                .chain([package])
        })
        .collect();
    let reached: HashSet<u32> = reaching.reaching.iter().copied().collect();
    let chosen = fns
        .iter()
        .filter(|(at, package)| {
            reached.contains(&(*at as u32))
                || changes.fns.contains(&reaching.tests[*at])
                || fallen.contains(package)
        })
        .count();
    (chosen, all)
}

/// This repo's last 100 commits replayed: at each, what `reef test --affected` chooses from its
/// parent, by reach at the parent and the parent's coverage map of `reef-api`, against the
/// tests that ran an item it changed by `reef-api`'s maps at it and its parent, which must all
/// be chosen; with the share of `reef-api`'s tests it runs, and of the repo's test fns reach and
/// the fallbacks choose (C197); run it with `--ignored --nocapture`, and `C197_REPLAYS=<n>` for
/// fewer commits
#[tokio::test]
#[ignore = "maps reef-api at each of this repo's last 100 commits: needs cargo-nextest and llvm-tools; run with --ignored --nocapture"]
async fn the_last_100_commits_replayed() -> anyhow::Result<()> {
    use reef::test_run::affected::{Changes, CoverageKnown, Known, Listed, ReachKnown, select};
    use reef_api::code::{KeptCoverage, ReachingQuery};
    let started = std::time::Instant::now();
    let cx = Cx::new("affected-replay").await?;
    // this repo at HEAD, cloned beside links to shoal and glommio, so central's manifest
    // resolves as it does beside reef
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let clone = cx.ax.dir.join("self");
    if clone.exists() {
        std::fs::remove_dir_all(&clone)?;
    }
    for beside in ["shoal", "glommio"] {
        let link = cx.ax.dir.join(beside);
        if !link.exists() {
            std::os::unix::fs::symlink(root.join("..").join(beside), &link)?;
        }
    }
    let (from, into) = (root.to_str().unwrap(), clone.to_str().unwrap());
    git::run(&cx.ax.dir, &["clone", "-q", "--local", from, into])?;
    let clone = clone.canonicalize()?;
    cx.reef(&clone, &["project", "add", "self", "--repo", "."])
        .await?;
    let client = cx.client()?;
    let checkout = reef::git::Checkout::open(&clone)?;
    let target = cx.ax.dir.join("target");
    let target = target.to_str().unwrap().to_string();
    // the last 101 commits on HEAD's first parents, oldest first, fewer where a quick try asks
    let replays: usize = std::env::var("C197_REPLAYS")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(100);
    let count = (replays + 1).to_string();
    let mut commits: Vec<String> = git::run(
        &clone,
        &["rev-list", "--first-parent", "-n", &count, "HEAD"],
    )?
    .lines()
    .map(str::to_string)
    .collect();
    commits.reverse();
    let mut previous: Option<KeptCoverage> = None;
    let mut replayed: Vec<Replayed> = Vec::new();
    let mut skipped = 0;
    for (at, commit) in commits.iter().enumerate() {
        let short: String = commit.chars().take(7).collect();
        // checked out clean and ingested, its workspaces' packages read
        git::run(&clone, &["checkout", "-qf", "--detach", commit])?;
        git::run(&clone, &["clean", "-fdq"])?;
        cx.reef(&clone, &["code", "ingest"]).await?;
        let packages = replay_packages(&clone, None)?;
        let central = replay_packages(&clone, Some("central/Cargo.toml")).ok();
        // what it changed from its parent, and the tests reaching that at the parent
        let parent = (at > 0).then(|| commits[at - 1].clone());
        let mut found = None;
        if let Some(parent) = &parent {
            let changes = Changes::between(&checkout, parent, commit, &packages)?;
            let items = ReachingQuery {
                items: changes.items.iter().cloned().collect(),
            };
            let reaching = client.tests_reaching("self", parent, &items).await?;
            found = Some((changes, reaching));
        }
        // then reef-api mapped at it, for the next commit and as this one's truth
        let tests = reef::test_run::Tests {
            conf: Some(cx.conf.clone()),
            credentials: Some(cx.credentials.clone()),
            cwd: clone.clone(),
            args: ["--map", "-p", "reef-api", "--target-dir", target.as_str()]
                .map(Into::into)
                .to_vec(),
            mode: reef::test_run::Mode::Pipes,
            llvm: None,
        };
        let mut err = Vec::new();
        let _ = reef::test_run::run(tests, &mut Vec::new(), &mut err).await;
        let kept = client.coverage("self", commit).await?;
        let (Some((changes, reaching)), Some(map)) = (found, &kept) else {
            if at > 0 {
                skipped += 1;
                println!(
                    "C197 replay {short}: skipped, no map: {}",
                    String::from_utf8_lossy(&err)
                        .lines()
                        .last()
                        .unwrap_or_default()
                );
            }
            previous = kept;
            continue;
        };
        // reef-api's tests at it, as its map holds them
        let listing: Vec<Listed> = map
            .map
            .tests
            .iter()
            .map(|test| Listed {
                binary: test.binary.clone(),
                package: test
                    .binary
                    .split("::")
                    .next()
                    .unwrap_or_default()
                    .to_string(),
                test: test.test.clone(),
            })
            .collect();
        let key = |test: &Listed| format!("{} {}", test.binary, test.test);
        // chosen with reach and the parent's map, and with reach alone
        let choose = |known: &Known| -> BTreeSet<String> {
            if changes.is_empty() {
                return BTreeSet::new();
            }
            if changes.whole().is_some() {
                return listing.iter().map(key).collect();
            }
            select(&listing, &changes, known, &packages)
                .into_iter()
                .map(|chosen| key(&listing[chosen.at]))
                .collect()
        };
        let by_reach = Known {
            reach: reaching.as_ref().map(ReachKnown::of),
            coverage: None,
        };
        let both = Known {
            coverage: previous
                .as_ref()
                .map(|map| CoverageKnown::of(map, &changes)),
            ..by_reach.clone()
        };
        let chosen = choose(&both);
        let chosen_by_reach = choose(&by_reach);
        // the truth: each test of it that ran a changed item, at it or at its parent
        let mut hit = CoverageKnown::of(map, &changes).hit;
        if let Some(previous) = &previous {
            hit.extend(CoverageKnown::of(previous, &changes).hit);
        }
        let listed: BTreeSet<String> = listing.iter().map(key).collect();
        let truth: BTreeSet<String> = hit
            .into_iter()
            .map(|(binary, test)| format!("{binary} {test}"))
            .filter(|test| listed.contains(test))
            .collect();
        // and the repo's test fns reach and the fallbacks choose, both workspaces'
        let mut repo = (0, 0);
        if let Some(reaching) = &reaching {
            let root_share = repo_share(&packages, &changes, reaching);
            repo = root_share;
            if let Some(central) = &central {
                let central_changes =
                    Changes::between(&checkout, parent.as_deref().unwrap(), commit, central)?;
                let central_share = repo_share(central, &central_changes, reaching);
                repo = (repo.0 + central_share.0, repo.1 + central_share.1);
            }
        }
        let row = Replayed {
            commit: short.clone(),
            files: changes.files.len(),
            whole: changes.whole().map(str::to_string),
            listed: listing.len(),
            chosen: chosen.len(),
            chosen_by_reach: chosen_by_reach.len(),
            truth: truth.len(),
            missed: truth.difference(&chosen).cloned().collect(),
            missed_by_reach: truth.difference(&chosen_by_reach).cloned().collect(),
            repo,
        };
        println!(
            "C197 replay {short}: {} files, {} items; reef-api {}/{} chosen ({} by reach alone), truth {}, missed {:?} ({:?} by reach alone); repo {}/{}{}",
            row.files,
            changes.items.len(),
            row.chosen,
            row.listed,
            row.chosen_by_reach,
            row.truth,
            row.missed,
            row.missed_by_reach,
            row.repo.0,
            row.repo.1,
            row.whole
                .as_ref()
                .map(|why| format!(", whole: {why}"))
                .unwrap_or_default()
        );
        replayed.push(row);
        previous = kept;
    }
    // the shares, the misses and the time, in one line
    let share = |chosen: usize, all: usize| match all {
        0 => 0.0,
        _ => chosen as f64 / all as f64,
    };
    let api: Vec<f64> = replayed
        .iter()
        .map(|row| share(row.chosen, row.listed))
        .collect();
    let api_reach: Vec<f64> = replayed
        .iter()
        .map(|row| share(row.chosen_by_reach, row.listed))
        .collect();
    let repo: Vec<f64> = replayed
        .iter()
        .map(|row| share(row.repo.0, row.repo.1))
        .collect();
    let mean = |shares: &[f64]| shares.iter().sum::<f64>() / shares.len().max(1) as f64;
    let missed: usize = replayed.iter().map(|row| row.missed.len()).sum();
    let missed_by_reach: usize = replayed.iter().map(|row| row.missed_by_reach.len()).sum();
    let whole: Vec<&str> = replayed
        .iter()
        .filter(|row| row.whole.is_some())
        .map(|row| row.commit.as_str())
        .collect();
    println!(
        "C197 replay: {} commits replayed, {skipped} skipped; {} with a test that ran a changed \
         item ({} such tests); missed {missed} with the parent's map, {missed_by_reach} by reach \
         alone; reef-api share median {:.3} (mean {:.3}), by reach alone {:.3}; repo test fns \
         share median {:.3} (mean {:.3}); whole suite on {} commits {whole:?}; {} s",
        replayed.len(),
        replayed.iter().filter(|row| row.truth > 0).count(),
        replayed.iter().map(|row| row.truth).sum::<usize>(),
        median(api.clone()),
        mean(&api),
        median(api_reach),
        median(repo.clone()),
        mean(&repo),
        whole.len(),
        started.elapsed().as_secs()
    );
    assert!(!replayed.is_empty());
    assert_eq!(missed, 0, "a test that ran a changed item was left out");
    Ok(())
}

/// Keeping this repo's tests' reach, timed and sized: the repo cloned at HEAD and ingested
/// whole, its reach kept after the ingest answers, then read back as a restarted service would
/// (C195); run it with `--ignored --nocapture`
#[tokio::test]
#[ignore = "ingests this whole repo: run with --ignored --nocapture"]
async fn this_repos_reach_is_kept_timed() -> anyhow::Result<()> {
    let cx = Cx::new("reach-self").await?;
    // this repo at HEAD, cloned, so its ingest's cache stays out of the checkout's git dir
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    let clone = cx.ax.dir.join("self");
    if clone.exists() {
        std::fs::remove_dir_all(&clone)?;
    }
    let (root, into) = (root.to_str().unwrap(), clone.to_str().unwrap());
    git::run(&cx.ax.dir, &["clone", "-q", "--local", root, into])?;
    let clone = clone.canonicalize()?;
    let head = git::run(&clone, &["rev-parse", "HEAD"])?.trim().to_string();
    cx.reef(&clone, &["project", "add", "self", "--repo", "."])
        .await?;
    // ingested whole, then its reach kept after the ingest has its answer
    let started = std::time::Instant::now();
    cx.reef(&clone, &["code", "ingest"]).await?;
    let ingested = started.elapsed();
    cx.ax.service.reach_settled().await;
    let kept = started.elapsed() - ingested;
    // what it kept, read back whole, and its rows' bytes
    let store = cx.ax.service.store();
    let reading = std::time::Instant::now();
    let reach = store.commit_reach("self", &head).await?.expect("kept");
    let read = reading.elapsed();
    let pairs: usize = reach
        .tests
        .iter()
        .map(|test| test.reached.values().map(Vec::len).sum::<usize>())
        .sum();
    let range = reef_service::schema::reach_range(&head);
    let rows = reef_service::Backend::code_reach(store.backend(), "self", range).await?;
    let bytes: usize = rows
        .iter()
        .map(|row| row.key.len() + row.record.len())
        .sum();
    let mut sizes: Vec<usize> = reach
        .tests
        .iter()
        .map(|test| test.reached.values().map(Vec::len).sum::<usize>())
        .collect();
    sizes.sort();
    let at = |share: f64| sizes[((sizes.len() - 1) as f64 * share) as usize];
    println!(
        "C195 reach: {} tests, {pairs} items reached in all (median {}, p90 {}, max {}), {} rows \
         of {bytes} bytes; ingest {} ms, keep after it {} ms, read back {} ms",
        reach.tests.len(),
        at(0.5),
        at(0.9),
        at(1.0),
        rows.len(),
        ingested.as_millis(),
        kept.as_millis(),
        read.as_millis()
    );
    assert!(!reach.tests.is_empty());
    Ok(())
}
