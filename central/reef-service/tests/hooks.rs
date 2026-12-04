//! The capture hooks against a served service, git's run by real git and Claude Code's handed
//! the input it hands them
//!
//! Each case serves the in-memory twin on a loopback port of its own, as the CLI's suite does,
//! and installs git's post-commit and post-rewrite hooks in its repo's common hooks dir, which
//! every worktree of the repo runs. A hook execs this test binary, naming [`reef_shim`] alone,
//! which runs `reef hook …` in-process with the case's config and logs what it printed, so the
//! hooks git runs are reef's own code. Claude Code's PostToolUse and Stop are called in-process
//! with the JSON Claude Code hands them. git runs off the runtime's threads, since a hook it
//! runs calls back into the service this process serves.

// with `embedded`, the shared fixtures' pool open nests futures past the compiler's default depth
#![recursion_limit = "256"]

mod common;

use reef_api::{FileDiff, Revision};
use reef_model::PlanName;
use reef_service::MemoryBackend;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::faulty::Faults;
use common::git;
use common::http::{Ax, TESTER};

#[path = "../../../crates/reef/tests/support/oracle.rs"]
mod oracle;

/// The variable naming the command line a hook runs this binary as `reef` with
const SHIM_ARGS: &str = "REEF_SHIM_ARGS";

/// The variable naming the file a hook logs each run to
const SHIM_LOG: &str = "REEF_SHIM_LOG";

/// Not a case: what the git hooks these cases install run, `reef` in this binary's place
///
/// A hook execs this binary naming this test alone, with the command line to run `reef` with in
/// [`SHIM_ARGS`], the case's config in `REEF_CONFIG` and its log in [`SHIM_LOG`]. It runs the
/// command from the hook's working directory, logs the command and what it printed, and exits
/// as `reef` would. Run by the suite, with no command line, it does nothing.
#[test]
fn reef_shim() {
    let Ok(args) = std::env::var(SHIM_ARGS) else {
        return;
    };
    // the command as `reef` runs it, on a runtime of its own
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime builds");
    let line = std::iter::once("reef").chain(args.split_whitespace());
    let mut out = Vec::new();
    let ran = runtime.block_on(async {
        let cli = reef::Cli::from_args(line)?;
        let cwd = std::env::current_dir()?;
        reef::run(cli, &cwd, &mut out).await
    });
    let printed = String::from_utf8_lossy(&out).into_owned();
    print!("{printed}");
    // each run logged as its command, then what it printed or how it failed
    let said = match &ran {
        Ok(()) => printed.replace('\n', "\\n"),
        Err(error) => format!("failed: {error:#}"),
    };
    if let Ok(log) = std::env::var(SHIM_LOG) {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .expect("the shim's log opens");
        writeln!(file, "{args}\t{said}").expect("the shim's log is written");
    }
    std::process::exit(match ran {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("reef: {error:#}");
            1
        }
    });
}

/// A served twin, a config naming its address, and a repo with reef's git hooks installed
struct Hx {
    /// The served service, and the case's own directory
    ax: Ax<MemoryBackend>,
    /// The faults its backend can be armed with
    faults: Arc<Faults>,
    /// The config file naming the server's address
    conf: PathBuf,
    /// The repo of project `cli`, whose plan `docs` holds the case's nodes
    repo: PathBuf,
    /// The file the hooks log each run to
    log: PathBuf,
}

impl Hx {
    /// Serves a fresh twin, registers project `cli` for a fresh repo with plan `docs` holding
    /// the nodes named, each queued in turn, and installs reef's git hooks in the repo
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name, which names its directory
    /// * `ids` - The ids of the plan's nodes, each a piece of work
    async fn new(case: &str, ids: &[&str]) -> anyhow::Result<Hx> {
        // a twin served on a port of its own, its faults kept, and the config the CLI reads
        // its address from
        let fx = common::Fx::memory(&format!("hooks-{case}")).await?;
        let faults = fx.faults.clone();
        let ax = fx.api().await?;
        let conf = ax.dir.join("reef.toml");
        std::fs::write(&conf, ax.cli_config())?;
        let repo = git::repo(&ax.dir.join("cli"))?;
        let log = ax.dir.join("hooks.log");
        let hx = Hx {
            ax,
            faults,
            conf,
            repo,
            log,
        };
        // the project, its plan and its nodes
        hx.reef(&hx.repo, &["project", "add", "cli"]).await?;
        hx.reef(&hx.repo, &["plan", "new", "docs"]).await?;
        for id in ids {
            let file = hx.ax.dir.join(format!("{id}.yml"));
            std::fs::write(&file, work(id))?;
            let file = file.to_str().expect("the case's dir is utf-8");
            hx.reef(&hx.repo, &["node", "put", file]).await?;
        }
        // each queued in turn, since a loop takes only the user's queue
        for id in ids {
            hx.reef(&hx.repo, &["queue", "add", id]).await?;
        }
        // and reef's git hooks where every worktree of the repo runs them
        hx.install()?;
        Ok(hx)
    }

    /// Installs post-commit, post-rewrite and post-merge in the repo's common hooks dir, each
    /// exec'ing this binary as `reef hook …`
    fn install(&self) -> anyhow::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        // the common dir, which every linked worktree runs its hooks from
        let common = git::run(
            &self.repo,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        let hooks = Path::new(&common).join("hooks");
        std::fs::create_dir_all(&hooks)?;
        let exe = std::env::current_exe()?;
        for (hook, args) in [
            ("post-commit", "hook post-commit"),
            ("post-rewrite", "hook post-rewrite $1"),
            ("post-merge", "hook post-merge $1"),
        ] {
            // the case's config and its user's login, which no token of the developer's beats
            let script = format!(
                "#!/bin/sh\nunset REEF_TOKEN\nREEF_CONFIG='{}' REEF_CREDENTIALS='{}' {SHIM_LOG}='{}' \
                 {SHIM_ARGS}=\"{args}\" exec '{}' reef_shim --exact --nocapture --quiet\n",
                self.conf.display(),
                self.ax.credentials.display(),
                self.log.display(),
                exe.display()
            );
            let path = hooks.join(hook);
            std::fs::write(&path, script)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    }

    /// Runs one `reef` command from a directory, returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The working directory to run it from
    /// * `args` - The command line after `reef --conf <config> --credentials <file>`
    async fn reef(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<String> {
        // the command line as typed, with the case's config and its user's login named
        let conf = self.conf.to_str().expect("the config is a utf-8 path");
        let credentials = self
            .ax
            .credentials
            .to_str()
            .expect("the credentials are a utf-8 path");
        let line = ["reef", "--conf", conf, "--credentials", credentials]
            .into_iter()
            .chain(args.iter().copied());
        let cli = reef::Cli::from_args(line)?;
        let mut out = Vec::new();
        reef::run(cli, cwd, &mut out).await?;
        Ok(String::from_utf8(out)?)
    }

    /// A client of the case's service, as the CLI makes one, signed in as the case's own user
    fn client(&self) -> anyhow::Result<reef::Client> {
        let mut conf = reef::Conf::load(Some(&self.conf))?;
        conf.credentials = Some(self.ax.credentials.clone());
        reef::Client::new(&conf)
    }

    /// Calls Claude Code's PostToolUse hook as it is called after reef's status tool sets a
    /// node's status, returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `id` - The node set
    /// * `status` - The status it was set to
    async fn status_used(&self, cwd: &Path, id: &str, status: &str) -> anyhow::Result<String> {
        // the input Claude Code hands it, as X3's runs saw it
        let input = serde_json::json!({
            "session_id": "s1",
            "transcript_path": "/dev/null",
            "cwd": cwd,
            "hook_event_name": "PostToolUse",
            "tool_name": "mcp__reef__status",
            "tool_input": { "id": id, "status": status },
            "tool_response": [{ "type": "text", "text": format!("`{id}` is {status}\n") }],
        });
        let mut out = Vec::new();
        reef::hook::post_tool_use(&self.client()?, &self.repo, &input.to_string(), &mut out)
            .await?;
        Ok(String::from_utf8(out)?)
    }

    /// Calls Claude Code's Stop hook as it is called when a turn ends in a session with no pane,
    /// returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    async fn stopped(&self, cwd: &Path) -> anyhow::Result<String> {
        self.stopped_in(cwd, None, false).await
    }

    /// Calls Claude Code's Stop hook as it is called when a turn ends in a pane, returning what
    /// it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key, if the session runs in one
    /// * `active` - Whether Claude Code says a Stop hook kept this turn going
    async fn stopped_in(
        &self,
        cwd: &Path,
        pane: Option<&str>,
        active: bool,
    ) -> anyhow::Result<String> {
        // no Claude Code process named, so no injector is ever started
        let (said, spawned) = self.stopped_by(cwd, pane, active, None, false).await?;
        assert!(spawned.is_empty(), "{spawned:?}");
        Ok(said)
    }

    /// Calls Claude Code's Stop hook as it is called when a turn ends in a pane, the Claude
    /// Code process named or not, returning what it printed and each injector it would have
    /// started, which is recorded rather than started
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key, if the session runs in one
    /// * `active` - Whether Claude Code says a Stop hook kept this turn going
    /// * `pid` - The Claude Code process, `CLAUDE_PID`, if Claude Code named it
    /// * `fails` - Whether starting the injector fails
    async fn stopped_by(
        &self,
        cwd: &Path,
        pane: Option<&str>,
        active: bool,
        pid: Option<u32>,
        fails: bool,
    ) -> anyhow::Result<(String, Vec<reef::clear::Clear>)> {
        // a transcript that holds nothing
        let nothing = Path::new("/dev/null");
        self.stopped_after(cwd, pane, active, pid, fails, nothing)
            .await
    }

    /// Calls Claude Code's Stop hook as `stopped_by` does, handing it the session's transcript,
    /// returning what it printed and each injector it would have started
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key, if the session runs in one
    /// * `active` - Whether Claude Code says a Stop hook kept this turn going
    /// * `pid` - The Claude Code process, `CLAUDE_PID`, if Claude Code named it
    /// * `fails` - Whether starting the injector fails
    /// * `transcript` - The session's transcript
    async fn stopped_after(
        &self,
        cwd: &Path,
        pane: Option<&str>,
        active: bool,
        pid: Option<u32>,
        fails: bool,
        transcript: &Path,
    ) -> anyhow::Result<(String, Vec<reef::clear::Clear>)> {
        // the input Claude Code hands it
        let input = serde_json::json!({
            "session_id": "s1",
            "transcript_path": transcript,
            "cwd": cwd,
            "hook_event_name": "Stop",
            "stop_hook_active": active,
        });
        let pane: Option<reef_api::Pane> = pane.map(str::parse).transpose()?;
        // each injector it starts recorded, never run, so no pane is typed into
        let mut spawned = Vec::new();
        let spawn = |order: &reef::clear::Clear| {
            spawned.push(order.clone());
            match fails {
                true => anyhow::bail!("no such program"),
                false => Ok(()),
            }
        };
        let mut out = Vec::new();
        reef::hook::stop(
            &self.client()?,
            &self.repo,
            &input.to_string(),
            pane.as_ref(),
            pid,
            spawn,
            &mut out,
        )
        .await?;
        Ok((String::from_utf8(out)?, spawned))
    }

    /// Runs `reef start` as Claude Code runs it in a session's own pane, `! reef start`,
    /// returning what it printed and each injector it would have started, which is recorded
    /// rather than started
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key
    /// * `session` - The session running there, `CLAUDE_CODE_SESSION_ID`
    /// * `pid` - Its Claude Code process, `CLAUDE_PID`
    async fn started_by(
        &self,
        cwd: &Path,
        pane: &str,
        session: &str,
        pid: u32,
    ) -> anyhow::Result<(String, Vec<reef::clear::Clear>)> {
        // the pane, session and process Claude Code names to its `!` commands
        let here = reef::loops::Here {
            pane: pane.parse()?,
            session: Some(session.to_string()),
            pid: Some(pid),
        };
        // each injector it starts recorded, never run, so no pane is typed into
        let mut spawned = Vec::new();
        let spawn = |order: &reef::clear::Clear| {
            spawned.push(order.clone());
            Ok(())
        };
        let mut out = Vec::new();
        reef::loops::start(
            &self.client()?,
            cwd,
            &here,
            &reef::loops::Starts::default(),
            &reef::cli::PlanPick::default(),
            spawn,
            &mut out,
        )
        .await?;
        Ok((String::from_utf8(out)?, spawned))
    }

    /// Runs `reef take <node>` as Claude Code runs it in a session's own pane, `! reef take`,
    /// returning what it printed and each injector it would have started, which is recorded
    /// rather than started
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key
    /// * `session` - The session running there, `CLAUDE_CODE_SESSION_ID`
    /// * `pid` - Its Claude Code process, `CLAUDE_PID`
    /// * `node` - The node as typed, by its id or its full name
    async fn taken_by(
        &self,
        cwd: &Path,
        pane: &str,
        session: &str,
        pid: u32,
        node: &str,
    ) -> anyhow::Result<(String, Vec<reef::clear::Clear>)> {
        // the pane, session and process Claude Code names to its `!` commands
        let here = reef::loops::Here {
            pane: pane.parse()?,
            session: Some(session.to_string()),
            pid: Some(pid),
        };
        // each injector it starts recorded, never run, so no pane is typed into
        let mut spawned = Vec::new();
        let spawn = |order: &reef::clear::Clear| {
            spawned.push(order.clone());
            Ok(())
        };
        let mut out = Vec::new();
        reef::loops::take(
            &self.client()?,
            cwd,
            &here,
            node,
            &reef::cli::PlanPick::default(),
            spawn,
            &mut out,
        )
        .await?;
        Ok((String::from_utf8(out)?, spawned))
    }

    /// Puts another piece of work in the plan, queued at the bottom if asked
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    /// * `queued` - Whether it is queued
    async fn put_work(&self, id: &str, queued: bool) -> anyhow::Result<()> {
        // its YAML, put as the CLI puts it
        let file = self.ax.dir.join(format!("{id}.yml"));
        std::fs::write(&file, work(id))?;
        let file = file.to_str().expect("the case's dir is utf-8");
        self.reef(&self.repo, &["node", "put", file]).await?;
        if queued {
            self.reef(&self.repo, &["queue", "add", id]).await?;
        }
        Ok(())
    }

    /// Calls Claude Code's SessionStart hook as it is called when a clear starts a new session
    /// in a pane, returning what it printed
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane's key
    /// * `session` - The new session's id
    async fn cleared_in(&self, pane: &str, session: &str) -> anyhow::Result<String> {
        self.session_started(pane, session, "clear").await
    }

    /// Calls Claude Code's SessionStart hook as it is called when a session starts in a pane,
    /// returning what it printed
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane's key
    /// * `session` - The new session's id
    /// * `source` - Why it started: `startup`, `resume`, `clear` or `compact`
    async fn session_started(
        &self,
        pane: &str,
        session: &str,
        source: &str,
    ) -> anyhow::Result<String> {
        // the input Claude Code hands it
        let input = serde_json::json!({
            "session_id": session,
            "transcript_path": "/dev/null",
            "cwd": self.repo,
            "hook_event_name": "SessionStart",
            "source": source,
        });
        let mut out = Vec::new();
        reef::loops::session_start(
            &self.client()?,
            &input.to_string(),
            &self.repo,
            &pane.parse()?,
            None,
            None,
            &mut out,
        )
        .await?;
        Ok(String::from_utf8(out)?)
    }

    /// Calls Claude Code's UserPromptSubmit hook as it is called when a prompt is sent in a pane,
    /// returning the name it gave the session, if it gave one
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane's key
    /// * `title` - The name the session goes by already, if it has one
    async fn prompted_in(&self, pane: &str, title: Option<&str>) -> anyhow::Result<Option<String>> {
        // the input Claude Code 2.1.332 hands it
        let input = serde_json::json!({
            "session_id": "s1",
            "transcript_path": "/dev/null",
            "cwd": self.repo,
            "hook_event_name": "UserPromptSubmit",
            "prompt": "next",
            "session_title": title,
        });
        let pane: reef_api::Pane = pane.parse()?;
        let mut out = Vec::new();
        reef::title::user_prompt_submit(&self.client()?, &input.to_string(), Some(&pane), &mut out)
            .await?;
        let said = String::from_utf8(out)?;
        // nothing printed names nothing, and else one JSON object names it
        if said.trim().is_empty() {
            return Ok(None);
        }
        let value: serde_json::Value = serde_json::from_str(&said)?;
        let output = &value["hookSpecificOutput"];
        assert_eq!(output["hookEventName"], "UserPromptSubmit", "{said}");
        Ok(output["sessionTitle"].as_str().map(str::to_string))
    }

    /// A node's revisions, each with its files fetched
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id in `cli/docs`
    async fn changes(&self, id: &str) -> anyhow::Result<Vec<(Revision, Vec<FileDiff>)>> {
        let client = self.client()?;
        let node = PlanName::new("cli", "docs")?.node(id)?;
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

    /// How many captures a node's record has added since its start
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id in `cli/docs`
    async fn captures(&self, id: &str) -> anyhow::Result<Vec<reef_api::CaptureRead>> {
        let node = PlanName::new("cli", "docs")?.node(id)?;
        let record = self.client()?.work_of(&node).await?;
        Ok(record.expect("the node was started").captures)
    }

    /// Each run of a git hook logged so far: its command line and what it printed
    fn logged(&self) -> anyhow::Result<Vec<(String, String)>> {
        // a log no hook wrote is empty
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        Ok(text
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(args, said)| (args.to_string(), said.replace("\\n", "\n")))
            .collect())
    }

    /// Starts a loop as `! reef loop start --width N` starts it in a session's own pane,
    /// returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key
    /// * `width` - How many nodes it works at once
    /// * `opens` - Whether reef opens its members' panes
    async fn started_wide(
        &self,
        cwd: &Path,
        pane: &str,
        width: u8,
        opens: bool,
    ) -> anyhow::Result<String> {
        // the pane, session and process Claude Code names to its `!` commands
        let here = reef::loops::Here {
            pane: pane.parse()?,
            session: Some("s1".to_string()),
            pid: Some(4242),
        };
        let starts = reef::loops::Starts {
            session: None,
            width: Some(width),
            opens: (!opens).then_some(false),
        };
        let mut out = Vec::new();
        // a fresh start only waits for its first node, with no clear
        let spawn = |order: &reef::clear::Clear| {
            anyhow::ensure!(
                order.waits && !order.clears && order.holds.is_none(),
                "a fresh start only waits for its first node: {order:?}"
            );
            Ok(())
        };
        reef::loops::start(
            &self.client()?,
            cwd,
            &here,
            &starts,
            &reef::cli::PlanPick::default(),
            spawn,
            &mut out,
        )
        .await?;
        Ok(String::from_utf8(out)?)
    }

    /// Calls next_task as the MCP tool calls it in a pane, returning what it printed and each
    /// member's pane it would have opened, which is recorded rather than opened
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key
    async fn taken_in(
        &self,
        cwd: &Path,
        pane: &str,
    ) -> anyhow::Result<(String, Vec<reef::open::Open>)> {
        let pane: reef_api::Pane = pane.parse()?;
        // each pane it opens recorded, never opened
        let mut opened = Vec::new();
        let open = |order: &reef::open::Open| {
            opened.push(order.clone());
            Ok(())
        };
        let mut out = Vec::new();
        reef::task::next_task(
            &self.client()?,
            cwd,
            Some(&pane),
            &reef::cli::Pick::default(),
            open,
            &mut out,
        )
        .await?;
        Ok((String::from_utf8(out)?, opened))
    }

    /// Calls Claude Code's WorktreeCreate hook as `claude -w <name>` calls it from a directory
    /// in a pane, returning the path it printed and what else it said
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `name` - The worktree's name
    /// * `pane` - The new session's pane, if it has one
    async fn worktree_made(
        &self,
        cwd: &Path,
        name: &str,
        pane: Option<&str>,
    ) -> anyhow::Result<(String, String)> {
        // the input Claude Code hands it
        let input = serde_json::json!({
            "session_id": "w1",
            "transcript_path": "/dev/null",
            "cwd": cwd,
            "hook_event_name": "WorktreeCreate",
            "name": name,
        });
        let pane: Option<reef_api::Pane> = pane.map(str::parse).transpose()?;
        let (mut said, mut out) = (Vec::new(), Vec::new());
        reef::hook::worktree_create(
            &self.client()?,
            &self.repo,
            &input.to_string(),
            pane.as_ref(),
            &mut said,
            &mut out,
        )
        .await?;
        Ok((String::from_utf8(out)?, String::from_utf8(said)?))
    }

    /// Calls Claude Code's PreToolUse hook as it is called before a tool runs in a pane,
    /// returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key
    /// * `tool` - The tool asked for, as Claude Code names it
    /// * `mode` - The session's permission mode, if Claude Code names one
    async fn tool_asked(
        &self,
        cwd: &Path,
        pane: &str,
        tool: &str,
        mode: Option<&str>,
    ) -> anyhow::Result<String> {
        // the input Claude Code hands it, and where what it finds is left for PermissionRequest
        let input = tool_input(cwd, "PreToolUse", tool, mode);
        let pane: reef_api::Pane = pane.parse()?;
        let records = self.records();
        let mut out = Vec::new();
        reef::hook::pre_tool_use(
            &self.client()?,
            cwd,
            &input,
            Some(&pane),
            Some(&records),
            &mut out,
        )
        .await?;
        Ok(String::from_utf8(out)?)
    }

    /// The case's own directory for what PreToolUse leaves for PermissionRequest
    fn records(&self) -> PathBuf {
        self.ax.dir.join("asked")
    }

    /// Calls Claude Code's PermissionRequest hook as it is called when a tool would ask in a
    /// pane, returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key
    /// * `tool` - The tool asked for, as Claude Code names it
    /// * `mode` - The session's permission mode
    async fn permission_asked(
        &self,
        cwd: &Path,
        pane: &str,
        tool: &str,
        mode: &str,
    ) -> anyhow::Result<String> {
        // what PreToolUse left in the case's records answers first
        let records = self.records();
        self.permission_with(cwd, pane, tool, mode, Some(&records))
            .await
    }

    /// Calls Claude Code's PermissionRequest hook with no records of what PreToolUse found, so it
    /// asks the service, returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key
    /// * `tool` - The tool asked for, as Claude Code names it
    /// * `mode` - The session's permission mode
    async fn permission_fallback(
        &self,
        cwd: &Path,
        pane: &str,
        tool: &str,
        mode: &str,
    ) -> anyhow::Result<String> {
        // with nowhere to look, the service is asked
        self.permission_with(cwd, pane, tool, mode, None).await
    }

    /// Calls Claude Code's PermissionRequest hook in a pane, looking for what PreToolUse left
    /// where it is told to, returning what it printed
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key
    /// * `tool` - The tool asked for, as Claude Code names it
    /// * `mode` - The session's permission mode
    /// * `records` - Where PreToolUse left what it found, if anywhere
    async fn permission_with(
        &self,
        cwd: &Path,
        pane: &str,
        tool: &str,
        mode: &str,
        records: Option<&Path>,
    ) -> anyhow::Result<String> {
        // the input Claude Code hands it, which names no tool call, as 2.1.332's doesn't
        let mut input: serde_json::Value =
            serde_json::from_str(&tool_input(cwd, "PermissionRequest", tool, Some(mode)))?;
        if let Some(fields) = input.as_object_mut() {
            fields.remove("tool_use_id");
        }
        let pane: reef_api::Pane = pane.parse()?;
        let mut out = Vec::new();
        reef::hook::permission_request(
            &self.client()?,
            cwd,
            &input.to_string(),
            Some(&pane),
            records,
            &mut out,
        )
        .await?;
        Ok(String::from_utf8(out)?)
    }

    /// Calls Claude Code's WorktreeRemove hook as it is called for a worktree it is done with,
    /// returning what it printed
    ///
    /// # Arguments
    ///
    /// * `path` - The worktree's root
    async fn worktree_removed(&self, path: &Path) -> anyhow::Result<String> {
        let input = serde_json::json!({
            "session_id": "w1",
            "transcript_path": "/dev/null",
            "cwd": self.repo,
            "hook_event_name": "WorktreeRemove",
            "worktree_path": path,
        });
        let mut out = Vec::new();
        reef::hook::worktree_remove(&self.client()?, &input.to_string(), &mut out).await?;
        Ok(String::from_utf8(out)?)
    }

    /// Calls Claude Code's Stop hook as it is called when a turn ends in a session in a pane,
    /// naming the session, returning what it printed and each injector it would have started
    ///
    /// # Arguments
    ///
    /// * `cwd` - The session's working directory
    /// * `pane` - The pane's key
    /// * `session` - The session that stopped
    /// * `pid` - Its Claude Code process, `CLAUDE_PID`
    async fn stopped_as(
        &self,
        cwd: &Path,
        pane: &str,
        session: &str,
        pid: u32,
    ) -> anyhow::Result<(String, Vec<reef::clear::Clear>)> {
        let input = serde_json::json!({
            "session_id": session,
            "transcript_path": "/dev/null",
            "cwd": cwd,
            "hook_event_name": "Stop",
            "stop_hook_active": false,
        });
        let pane: reef_api::Pane = pane.parse()?;
        let mut spawned = Vec::new();
        let spawn = |order: &reef::clear::Clear| {
            spawned.push(order.clone());
            Ok(())
        };
        let mut out = Vec::new();
        reef::hook::stop(
            &self.client()?,
            &self.repo,
            &input.to_string(),
            Some(&pane),
            Some(pid),
            spawn,
            &mut out,
        )
        .await?;
        Ok((String::from_utf8(out)?, spawned))
    }

    /// Runs `reef loop release` from a directory, returning what it printed and each injector it
    /// would have started, which is recorded rather than started
    ///
    /// # Arguments
    ///
    /// * `cwd` - The working directory to run it from
    /// * `id` - The member's id
    async fn released(
        &self,
        cwd: &Path,
        id: &str,
    ) -> anyhow::Result<(String, Vec<reef::clear::Clear>)> {
        // each injector it starts recorded, never run, so no pane is typed into
        let mut spawned = Vec::new();
        let spawn = |order: &reef::clear::Clear| {
            spawned.push(order.clone());
            Ok(())
        };
        let mut out = Vec::new();
        reef::loops::release(
            &self.client()?,
            cwd,
            id,
            &reef::cli::Pick::default(),
            spawn,
            &mut out,
        )
        .await?;
        Ok((String::from_utf8(out)?, spawned))
    }
}

/// A piece of work's YAML that says why and what
///
/// # Arguments
///
/// * `id` - The node's id
fn work(id: &str) -> String {
    format!(
        "id: {id}\ntitle: {id} Some work\ndescription:\n  why: Without {id}, something is \
         missing.\n  what: With {id}, it is there.\n"
    )
}

/// Runs git off the runtime's threads, since a hook it runs calls back into the service this
/// process serves, returning its output trimmed
///
/// # Arguments
///
/// * `dir` - The directory to run in
/// * `args` - Git's arguments
async fn hooked(dir: &Path, args: &[&str]) -> anyhow::Result<String> {
    let dir = dir.to_path_buf();
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    tokio::task::spawn_blocking(move || {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        git::run(&dir, &args)
    })
    .await?
}

/// Writes a file and commits it off the runtime's threads, returning the commit
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `path` - The file's path in it
/// * `text` - What it holds
/// * `message` - The commit's message
async fn committed(dir: &Path, path: &str, text: &str, message: &str) -> anyhow::Result<String> {
    // write it, then stage and commit it, git's hooks and all
    std::fs::write(dir.join(path), text)?;
    hooked(dir, &["add", path]).await?;
    hooked(dir, &["commit", "-q", "-m", message]).await?;
    hooked(dir, &["rev-parse", "HEAD"]).await
}

/// A node Claude marks done has a captured revision before the next node starts: each commit
/// keeps its draft current, the mark drafts what is uncommitted, Stop seals it once and only
/// once it is done, and the next node starts after it; git's hook captures each commit as the
/// user its login signs in, and the seal keeps them
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_marked_done_is_captured_before_the_next_starts() -> anyhow::Result<()> {
    let hx = Hx::new("done", &["A", "B"]).await?;
    // a commit on main, before any node starts, captures nothing
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    assert_eq!(
        hx.logged()?,
        [("hook post-commit".to_string(), String::new())]
    );
    // A worked in a linked worktree, which runs the repo's common hooks
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["start", "A"]).await?;
    committed(&a, "a.txt", "A's first\n", "A one").await?;
    let changes = hx.changes("A").await?;
    let [(r1, _)] = &changes[..] else {
        panic!("A's commit kept {} revisions", changes.len());
    };
    assert_eq!((r1.revision, r1.draft), (1, true));
    // git's hook, a process of its own, sent it as the user its login signs in
    assert_eq!(r1.author.describe().as_deref(), Some(TESTER));
    let (_, said) = hx.logged()?.pop().expect("A's commit ran post-commit");
    assert!(
        said.starts_with("reef: drafted `A` as revision 1, 1 file +1 -0\n"),
        "{said}"
    );
    // a turn that ends while A is in progress seals nothing
    assert_eq!(hx.stopped(&a).await?, "");
    assert!(hx.changes("A").await?[0].0.draft);
    // more of A's work, left uncommitted, then A marked done through reef's status tool
    std::fs::write(a.join("a.txt"), "A's first\nA's second\n")?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    let said = hx.status_used(&a, "A", "done").await?;
    assert_eq!(
        said,
        "reef: updated `A`'s draft, revision 1, 1 file +2 -0\n"
    );
    // the plan's export committed after the mark, which only Stop comes after
    std::fs::write(a.join("plan.md"), "A is done\n")?;
    hooked(&a, &["add", "-A"]).await?;
    hooked(&a, &["commit", "-q", "-m", "A done"]).await?;
    let (_, said) = hx.logged()?.pop().expect("the export ran post-commit");
    assert!(
        said.starts_with("reef: updated `A`'s draft, revision 1, 2 files"),
        "{said}"
    );
    // the turn's end seals it as it now is, git's diff of its base and tree
    let said = hx.stopped(&a).await?;
    assert_eq!(said, "reef: sealed `A` as revision 1, 2 files +3 -0\n");
    let sealed = hx.changes("A").await?;
    let [(revision, files)] = &sealed[..] else {
        panic!("A's seal left {} revisions", sealed.len());
    };
    assert!(!revision.draft);
    assert_eq!(revision.author.describe().as_deref(), Some(TESTER));
    assert_eq!(
        revision.shas.head,
        hooked(&a, &["rev-parse", "HEAD"]).await?
    );
    let expected = oracle::git_diff(&a, &revision.shas.base, &revision.shas.tree);
    assert_eq!(files, &expected);
    // the next turn's end seals nothing again
    assert_eq!(hx.stopped(&a).await?, "");
    assert_eq!(hx.changes("A").await?, sealed);
    // and B starts there after it, with A sealed and B's commits B's own
    let out = hx.reef(&a, &["start", "B"]).await?;
    assert!(!out.contains("sealed"), "{out}");
    committed(&a, "b.txt", "B's\n", "B one").await?;
    assert_eq!(hx.changes("A").await?, sealed);
    assert_eq!(hx.changes("B").await?.len(), 1);
    // a status tool that marked another node, or set no node done, drafts nothing
    assert_eq!(hx.status_used(&a, "A", "done").await?, "");
    assert_eq!(hx.status_used(&a, "B", "blocked").await?, "");
    Ok(())
}

/// A node done that no Stop sealed is sealed by the start of the next node in its worktree,
/// as the worktree stands when the next node starts from it
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_seals_the_done_node_it_moves_on_from() -> anyhow::Result<()> {
    let hx = Hx::new("start-seals", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    // A drafted by its commit, marked done, and its last edit left uncommitted
    hx.reef(&a, &["start", "A"]).await?;
    committed(&a, "a.txt", "A's\n", "A one").await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    std::fs::write(a.join("a.txt"), "A's\nA's last\n")?;
    // B starts in the same turn, so no Stop came between: the start seals A first
    let out = hx.reef(&a, &["start", "B"]).await?;
    assert!(
        out.starts_with("sealed `A` as revision 1, 1 file +2 -0\nstarted `B` in "),
        "{out}"
    );
    let changes = hx.changes("A").await?;
    let [(revision, _)] = &changes[..] else {
        panic!("A kept {} revisions", changes.len());
    };
    assert!(!revision.draft);
    // A's seal ends where B's start begins
    let b = hx
        .client()?
        .work_of(&PlanName::new("cli", "docs")?.node("B")?)
        .await?;
    assert_eq!(revision.shas.tree, b.expect("B started").start.start_tree);
    // a node not done is left as its draft when the next starts
    committed(&a, "b.txt", "B's\n", "B one").await?;
    let out = hx.reef(&a, &["start", "C"]).await?;
    assert!(!out.contains("sealed"), "{out}");
    assert!(hx.changes("B").await?[0].0.draft);
    Ok(())
}

/// A squash right after a node is done loses none of its changes: a local squash between the
/// mark and the seal leaves the diff Stop seals as it was, and once the node is squash-merged,
/// its branch, worktree and pin deleted and git pruned, every revision reads back as it was
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_squash_right_after_done_loses_nothing() -> anyhow::Result<()> {
    let hx = Hx::new("squash", &["A"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // A worked in a worktree of its own, two commits of it, then marked done
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["start", "A"]).await?;
    let start = hooked(&a, &["rev-parse", "HEAD"]).await?;
    let first = committed(&a, "a.txt", "A's first\n", "A one").await?;
    let second = committed(&a, "a.txt", "A's first\nA's second\n", "A two").await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    hx.status_used(&a, "A", "done").await?;
    let drafted = hx.changes("A").await?;
    assert!(drafted[0].0.draft);
    // A's commits squashed locally before the turn ends, which leaves its tree as it was
    hooked(&a, &["reset", "-q", "--soft", &start]).await?;
    hooked(&a, &["commit", "-q", "-m", "A, squashed"]).await?;
    let squashed = hooked(&a, &["rev-parse", "HEAD"]).await?;
    assert_eq!(hx.changes("A").await?, drafted);
    // the turn's end seals the same files, naming the squashed head that holds them
    hx.stopped(&a).await?;
    let before = hx.changes("A").await?;
    let [(revision, files)] = &before[..] else {
        panic!("A's seal left {} revisions", before.len());
    };
    assert!(!revision.draft);
    assert_eq!(revision.shas.head, squashed);
    assert_eq!(files, &drafted[0].1);
    // A squash-merged into main, then its worktree, branch and pin deleted
    hooked(&hx.repo, &["merge", "--squash", "-q", "cli-a"]).await?;
    hooked(&hx.repo, &["commit", "-q", "-m", "A, merged"]).await?;
    let path = a.to_str().expect("utf-8");
    hooked(&hx.repo, &["worktree", "remove", "--force", path]).await?;
    hooked(&hx.repo, &["branch", "-q", "-D", "cli-a"]).await?;
    hooked(&hx.repo, &["update-ref", "-d", "refs/reef/start/docs/A"]).await?;
    // every reflog expired and git pruned, so the commits A's captures read are gone
    hooked(&hx.repo, &["reflog", "expire", "--expire=now", "--all"]).await?;
    hooked(&hx.repo, &["gc", "-q", "--prune=now"]).await?;
    for gone in [&first, &second, &squashed] {
        assert!(
            !git::succeeds(&hx.repo, &["cat-file", "-e", gone])?,
            "{gone} survived the prune"
        );
    }
    // and every revision and file reads back byte for byte
    let after = hx.changes("A").await?;
    assert_eq!(
        serde_json::to_string(&after)?,
        serde_json::to_string(&before)?
    );
    Ok(())
}

/// A rebase's picks capture nothing, and its end captures once: post-commit runs for each pick
/// and does nothing, post-rewrite drafts the rebased node once, holding only its own changes,
/// and an amend is drafted once, by post-commit
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rebase_captures_once_at_its_end() -> anyhow::Result<()> {
    let hx = Hx::new("rebase", &["A"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // A's two commits in a worktree of its own, each drafted
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["start", "A"]).await?;
    committed(&a, "a.txt", "A's first\n", "A one").await?;
    committed(&a, "b.txt", "A's second\n", "A two").await?;
    assert_eq!(hx.captures("A").await?.len(), 2);
    // main moves on meanwhile
    committed(&hx.repo, "main.txt", "main's\n", "main moves on").await?;
    let ran = hx.logged()?.len();
    // A rebased onto it, a pick at a time
    hooked(&a, &["rebase", "-q", "main"]).await?;
    let head = hooked(&a, &["rev-parse", "HEAD"]).await?;
    let runs = hx.logged()?.split_off(ran);
    let commits: Vec<&(String, String)> = runs
        .iter()
        .filter(|(args, _)| args == "hook post-commit")
        .collect();
    let rewrites: Vec<&(String, String)> = runs
        .iter()
        .filter(|(args, _)| args.starts_with("hook post-rewrite"))
        .collect();
    // each pick ran post-commit, which drafted nothing, and the end drafted once
    assert_eq!(commits.len(), 2, "{runs:?}");
    assert!(commits.iter().all(|(_, said)| said.is_empty()), "{runs:?}");
    let [(args, said)] = &rewrites[..] else {
        panic!(
            "the rebase ran post-rewrite {} times: {runs:?}",
            rewrites.len()
        );
    };
    assert_eq!(args, "hook post-rewrite rebase");
    assert!(
        said.starts_with("reef: updated `A`'s draft, revision 1, 2 files +2 -0\n"),
        "{said}"
    );
    let captures = hx.captures("A").await?;
    assert_eq!(captures.len(), 3);
    assert_eq!(captures[2].shas.head, head);
    // the draft holds A's own changes, carried over what main brought in
    let changes = hx.changes("A").await?;
    let [(revision, files)] = &changes[..] else {
        panic!("the rebase left {} revisions", changes.len());
    };
    assert!(revision.draft);
    let paths: Vec<&str> = files.iter().map(|file| file.path()).collect();
    assert_eq!(paths, ["a.txt", "b.txt"]);
    assert_eq!(
        revision.shas.merge_base,
        Some(hooked(&a, &["rev-parse", "main"]).await?)
    );
    // an amend runs post-commit and post-rewrite, and is drafted once, by post-commit
    let ran = hx.logged()?.len();
    std::fs::write(a.join("b.txt"), "A's second, amended\n")?;
    hooked(&a, &["commit", "-q", "-a", "--amend", "--no-edit"]).await?;
    let runs = hx.logged()?.split_off(ran);
    let names: Vec<&str> = runs.iter().map(|(args, _)| args.as_str()).collect();
    assert_eq!(names, ["hook post-commit", "hook post-rewrite amend"]);
    assert!(
        runs[0].1.starts_with("reef: updated `A`'s draft"),
        "{runs:?}"
    );
    assert_eq!(runs[1].1, "");
    assert_eq!(hx.captures("A").await?.len(), 4);
    Ok(())
}

/// git's hooks ingest each commit's code, a node started or not and saying nothing: a commit
/// on the branch a plan follows becomes its newest, a rebase's picks are left to its end, which
/// is ingested once, and a fast-forward, which makes no commit, is ingested by post-merge (C186)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn git_hooks_ingest_every_commits_code() -> anyhow::Result<()> {
    let hx = Hx::new("ingest", &[]).await?;
    let client = hx.client()?;
    let plan = PlanName::new("cli", "docs")?;
    // the plan follows main, whichever branch the repo has checked out
    hx.reef(&hx.repo, &["plan", "branch", "docs", "main"])
        .await?;
    // a crate's commits on main, with no node started, each ingested
    std::fs::create_dir_all(hx.repo.join("src"))?;
    committed(
        &hx.repo,
        "Cargo.toml",
        "[package]\nname = \"cli\"\n",
        "manifest",
    )
    .await?;
    let one = committed(&hx.repo, "src/lib.rs", "pub fn one() {}\n", "one").await?;
    let head = client
        .plan_code(&plan)
        .await?
        .expect("main's commit is ingested");
    assert_eq!(head.branch, "main");
    assert_eq!(head.commit.commit.sha, one);
    let modules: Vec<(&str, &str)> = head
        .commit
        .commit
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.module.as_str()))
        .collect();
    assert_eq!(modules, [("src/lib.rs", "cli")]);
    // with its edges (C192): the file's module contains its fn
    let edges = client
        .code_edges("cli", &one, "src/lib.rs", Some("one"))
        .await?;
    let into: Vec<(reef_api::EdgeKind, &str, &str)> = edges
        .into
        .iter()
        .map(|end| (end.kind, end.path.as_str(), end.name.as_str()))
        .collect();
    assert_eq!(into, [(reef_api::EdgeKind::Contains, "src/lib.rs", "")]);
    // and nothing said of it
    assert!(
        hx.logged()?.iter().all(|(_, said)| said.is_empty()),
        "{:?}",
        hx.logged()?
    );
    // a topic's two commits, rebased onto main once it moves on
    hooked(&hx.repo, &["switch", "-q", "-c", "topic"]).await?;
    committed(&hx.repo, "src/a.rs", "pub fn a() {}\n", "a").await?;
    committed(&hx.repo, "src/b.rs", "pub fn b() {}\n", "b").await?;
    hooked(&hx.repo, &["switch", "-q", "main"]).await?;
    let moved = committed(&hx.repo, "src/c.rs", "pub fn c() {}\n", "c").await?;
    hooked(&hx.repo, &["switch", "-q", "topic"]).await?;
    hooked(&hx.repo, &["rebase", "-q", "main"]).await?;
    let picked = hooked(&hx.repo, &["rev-parse", "HEAD~1"]).await?;
    let rebased = hooked(&hx.repo, &["rev-parse", "HEAD"]).await?;
    // the end of the rebase is ingested, and its first pick, half built, isn't
    assert!(client.code_commit("cli", &rebased).await?.is_some());
    assert!(client.code_commit("cli", &picked).await?.is_none());
    let stored = client.code_commit("cli", &rebased).await?.unwrap();
    assert_eq!(stored.commit.parents, vec![picked]);
    assert_eq!(stored.commit.files.len(), 4);
    // its edges with it, though its parent was never ingested to resolve from
    let edges = client
        .code_edges("cli", &rebased, "src/b.rs", None)
        .await?;
    assert_eq!(edges.out.len(), 1, "{edges:?}");
    // main's newest is still its own
    let head = client.plan_code(&plan).await?.unwrap();
    assert_eq!(head.commit.commit.sha, moved);
    // until it fast-forwards to the topic, which post-merge ingests
    hooked(&hx.repo, &["switch", "-q", "main"]).await?;
    hooked(&hx.repo, &["merge", "-q", "--ff-only", "topic"]).await?;
    let head = client.plan_code(&plan).await?.unwrap();
    assert_eq!(head.commit.commit.sha, rebased);
    let merges: Vec<(String, String)> = hx
        .logged()?
        .into_iter()
        .filter(|(args, _)| args.starts_with("hook post-merge"))
        .collect();
    assert_eq!(merges, [("hook post-merge 0".to_string(), String::new())]);
    Ok(())
}

/// An ingest that fails is said, and the node's draft is still taken (C186)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_ingest_leaves_the_draft_to_go_on() -> anyhow::Result<()> {
    let hx = Hx::new("ingest-fails", &["A"]).await?;
    // A started, and its commit's code refused once its blobs are kept
    hx.reef(&hx.repo, &["start", "A"]).await?;
    hx.faults.fail_next_code_commit();
    committed(&hx.repo, "lib.rs", "pub fn a() {}\n", "A one").await?;
    let (_, said) = hx.logged()?.pop().expect("A's commit ran post-commit");
    // the ingest's failure is said, then the draft is taken as ever
    assert!(said.starts_with("reef: code ingest: "), "{said}");
    assert!(said.contains("killed before writing code commit"), "{said}");
    assert!(said.contains("reef: drafted `A` as revision 1"), "{said}");
    // and the next commit ingests, its blob kept already
    let two = committed(
        &hx.repo,
        "lib.rs",
        "pub fn a() {}\npub fn b() {}\n",
        "A two",
    )
    .await?;
    assert!(hx.client()?.code_commit("cli", &two).await?.is_some());
    Ok(())
}

/// What a Stop hook told the user, read out of the JSON it printed
///
/// # Arguments
///
/// * `said` - What the hook printed
fn told(said: &str) -> String {
    // one JSON object, whose `systemMessage` Claude Code shows the user
    let value: serde_json::Value = serde_json::from_str(said)
        .unwrap_or_else(|error| panic!("the Stop hook printed no JSON ({error}): {said}"));
    value["systemMessage"]
        .as_str()
        .unwrap_or_else(|| panic!("the Stop hook told the user nothing: {said}"))
        .to_string()
}

/// What a SessionStart hook added to the session's context and the name it gave the session,
/// read out of the JSON it printed, each empty or `None` where it printed nothing
///
/// # Arguments
///
/// * `said` - What the hook printed
fn started(said: &str) -> (String, Option<String>) {
    // nothing printed adds nothing and names nothing
    if said.trim().is_empty() {
        return (String::new(), None);
    }
    // else one JSON object, whose parts Claude Code reads
    let value: serde_json::Value = serde_json::from_str(said)
        .unwrap_or_else(|error| panic!("the SessionStart hook printed no JSON ({error}): {said}"));
    let output = &value["hookSpecificOutput"];
    assert_eq!(output["hookEventName"], "SessionStart", "{said}");
    let context = output["additionalContext"].as_str().unwrap_or_default();
    let title = output["sessionTitle"].as_str().map(str::to_string);
    (context.to_string(), title)
}

/// The Stop hook acts once on the end of each node a pane's loop holds, whatever
/// `stop_hook_active` says: nothing mid-node, then the next node named once it is done, the
/// loop's pause once a paused loop's node is done, and nothing else ready once the last is done,
/// each said once
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_loop_acts_once_on_each_nodes_end() -> anyhow::Result<()> {
    let hx = Hx::new("loop-ends", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // a loop in a pane, which takes A into a worktree of its own
    let pane = "claude:4242";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    // a turn's end mid-node lets Claude stop and says nothing, chained or not
    committed(&a, "a.txt", "A's\n", "A one").await?;
    for active in [false, true] {
        assert_eq!(hx.stopped_in(&a, Some(pane), active).await?, "");
    }
    // once A is done, the turn's end seals it and names the next node, once
    hx.reef(&a, &["status", "A", "done"]).await?;
    let said = told(&hx.stopped_in(&a, Some(pane), true).await?);
    assert!(said.starts_with("reef: sealed `A` as revision 1"), "{said}");
    assert!(
        said.ends_with(
            "\nreef: `cli/docs/A` is done. `cli/docs/B` is next: `/clear`, then say `next`"
        ),
        "{said}"
    );
    let listed = hx.reef(&a, &["loop", "ls"]).await?;
    assert!(listed.contains("acted on `cli/docs/A`'s end"), "{listed}");
    for active in [true, false] {
        assert_eq!(hx.stopped_in(&a, Some(pane), active).await?, "");
    }
    // B taken, then the loop paused: B's end says the loop stops there, once
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    hx.reef(&a, &["loop", "pause", "--pane", pane]).await?;
    assert_eq!(hx.stopped_in(&a, Some(pane), false).await?, "");
    hx.reef(&a, &["status", "B", "done"]).await?;
    let said = told(&hx.stopped_in(&a, Some(pane), true).await?);
    assert!(
        said.ends_with("reef: `cli/docs/B` is done, and the loop is paused: `! reef start` moves on to the next node"),
        "{said}"
    );
    assert!(!said.contains("is next"), "{said}");
    assert_eq!(hx.stopped_in(&a, Some(pane), true).await?, "");
    // running again, it takes C, and C's end finds nothing else ready, once
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/C`"), "{took}");
    hx.reef(&a, &["status", "C", "done"]).await?;
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(
        said.ends_with("reef: `cli/docs/C` is done, and nothing queued is ready to take: queue one, then say `next`"),
        "{said}"
    );
    assert_eq!(hx.stopped_in(&a, Some(pane), false).await?, "");
    // and a pane with no loop, or no pane, leaves the turn's end to the seal alone
    assert_eq!(hx.stopped_in(&a, Some("claude:5151"), false).await?, "");
    assert_eq!(hx.stopped(&a).await?, "");
    Ok(())
}

/// In a zellij pane, a node's end with another next starts the injector once, handed the pane,
/// the session that stopped, its Claude Code process and the node, and tells the user reef
/// clears; the clear's new session is told which node is next, and a plan approval's mid-node
/// clear is told nothing. An injector that can't start leaves the clear to the user.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_loop_in_zellij_clears_between_nodes() -> anyhow::Result<()> {
    let hx = Hx::new("loop-clears", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // a loop in a zellij pane, which takes A into a worktree of its own
    let pane = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    // mid-node, nothing is cleared and a plan approval's clear is told nothing, but named for A
    let (said, spawned) = hx
        .stopped_by(&a, Some(pane), false, Some(4242), false)
        .await?;
    assert_eq!((said.as_str(), spawned.len()), ("", 0));
    assert_eq!(
        started(&hx.cleared_in(pane, "s2").await?),
        (String::new(), Some("A Some work".to_string()))
    );
    // once A is done, the turn's end starts the injector once and says reef clears
    hx.reef(&a, &["status", "A", "done"]).await?;
    let (said, spawned) = hx
        .stopped_by(&a, Some(pane), true, Some(4242), false)
        .await?;
    let said = told(&said);
    assert!(
        said.ends_with(
            "\nreef: `cli/docs/A` is done. `cli/docs/B` is next: reef clears the context and \
             asks for it once Claude is idle and the input box is empty"
        ),
        "{said}"
    );
    // the injector holds the next node before it clears, so the kickoff names it
    let a_done: reef_model::NodeName = "cli/docs/A".parse()?;
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            pane.parse()?,
            "s1".to_string(),
            4242,
            Some(a_done.clone()),
            Some(a_done),
        )]
    );
    let (said, spawned) = hx
        .stopped_by(&a, Some(pane), true, Some(4242), false)
        .await?;
    assert_eq!((said.as_str(), spawned.len()), ("", 0));
    // a clear the injector didn't hold for holds B itself, says so and how to take it, and
    // names the session for it
    let (context, title) = started(&hx.cleared_in(pane, "s3").await?);
    assert!(
        context.starts_with(
            "reef's loop in this pane is between nodes: `cli/docs/A` is done, and it holds \
             `cli/docs/B` for this session, next."
        ),
        "{context}"
    );
    assert!(context.contains("`mcp__reef__next_task`"), "{context}");
    assert_eq!(title.as_deref(), Some("B Some work"));
    let listed = hx.reef(&a, &["loop", "ls"]).await?;
    assert!(listed.contains("session s3"), "{listed}");
    // B taken as held: its plan approval's clear is told nothing, and named for B again
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    assert_eq!(
        started(&hx.cleared_in(pane, "s4").await?),
        (String::new(), Some("B Some work".to_string()))
    );
    // an injector that can't start leaves the clear to the user, saying why
    hx.reef(&a, &["status", "B", "done"]).await?;
    let (said, spawned) = hx
        .stopped_by(&a, Some(pane), false, Some(4242), true)
        .await?;
    let said = told(&said);
    assert!(
        said.ends_with(
            "reef: `cli/docs/B` is done. `cli/docs/C` is next: `/clear`, then say `next` (reef \
             couldn't clear it itself: no such program)"
        ),
        "{said}"
    );
    assert_eq!(spawned.len(), 1);
    // and with no Claude Code process named, nothing is started at C's end
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/C`"), "{took}");
    hx.reef(&a, &["status", "C", "done"]).await?;
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(said.contains("nothing queued is ready"), "{said}");
    Ok(())
}

/// A transcript's records as Claude Code writes them, one a line: a background shell started as
/// `b11`, `Run the tests`, and a monitor as `b22`, `disk space`, its half hour from now
fn background_started() -> String {
    // the monitor's start stamped as Claude Code stamps it, so its timeout runs from now
    let now = time::OffsetDateTime::now_utc();
    let stamp = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
        now.millisecond()
    );
    let records = [
        serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use",
            "id": "t1", "name": "Bash", "input": {"command": "reef test", "description":
            "Run the tests", "run_in_background": true}}]}}),
        serde_json::json!({"type": "user", "toolUseResult": {"backgroundTaskId": "b11"},
            "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content":
            "Command running in background with ID: b11."}]}}),
        serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use",
            "id": "t2", "name": "Monitor", "input": {"command": "df -h /", "description":
            "disk space", "timeout_ms": 1_800_000}}]}}),
        serde_json::json!({"type": "user", "timestamp": stamp, "toolUseResult": {"taskId":
            "b22", "timeoutMs": 1_800_000, "persistent": false}, "message": {"content":
            [{"type": "tool_result", "tool_use_id": "t2", "content": "Monitor started (task b22,"}]}}),
    ];
    records.iter().map(|record| format!("{record}\n")).collect()
}

/// A node done while the session's background work runs holds its turn open once, naming each
/// task and leaving its end unacted on, and the next Stop, on the turn the block continues,
/// acts on it once that work is stopped or whatever still runs. Mid-node, or with nothing
/// running, a turn's end goes on as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_done_with_background_work_holds_its_turn_once() -> anyhow::Result<()> {
    let hx = Hx::new("loop-background", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // a loop in a zellij pane, which takes A into a worktree of its own
    let pane = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    // the session started a background shell and a monitor
    let transcript = hx.ax.dir.join("background.jsonl");
    std::fs::write(&transcript, background_started())?;
    // mid-node, a turn's end with both running says nothing, as before
    committed(&a, "a.txt", "A's\n", "A one").await?;
    let (said, spawned) = hx
        .stopped_after(&a, Some(pane), false, Some(4242), false, &transcript)
        .await?;
    assert_eq!((said.as_str(), spawned.len()), ("", 0));
    // once A is done, its turn is held open, naming both, the seal said beside it
    hx.reef(&a, &["status", "A", "done"]).await?;
    let (said, spawned) = hx
        .stopped_after(&a, Some(pane), false, Some(4242), false, &transcript)
        .await?;
    let held: serde_json::Value = serde_json::from_str(&said)?;
    assert_eq!(held["decision"], "block", "{said}");
    let reason = held["reason"].as_str().unwrap_or_default();
    assert!(
        reason.starts_with(
            "`cli/docs/A` is done, but background work this session started still runs: the \
             shell `b11` (Run the tests) and the monitor `b22` (disk space)."
        ),
        "{reason}"
    );
    assert!(reason.contains("Stop each with TaskStop"), "{reason}");
    let sealed = held["systemMessage"].as_str().unwrap_or_default();
    assert!(
        sealed.starts_with("reef: sealed `A` as revision 1"),
        "{said}"
    );
    // its end isn't acted on, and nothing clears the session
    assert!(spawned.is_empty(), "{spawned:?}");
    let listed = hx.reef(&a, &["loop", "ls"]).await?;
    assert!(!listed.contains("acted on"), "{listed}");
    // the turn the block continues stops the shell, and the monitor's notification ends it
    let stopped = [
        serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use",
            "id": "t3", "name": "TaskStop", "input": {"task_id": "b11"}}]}}),
        serde_json::json!({"type": "queue-operation", "operation": "enqueue", "content":
            "<task-notification>\n<task-id>b22</task-id>\n<status>completed</status>\n</task-notification>"}),
    ];
    let mut text = std::fs::read_to_string(&transcript)?;
    for record in stopped {
        text.push_str(&format!("{record}\n"));
    }
    std::fs::write(&transcript, &text)?;
    // so its Stop acts on A's end, once, and hands the pane to the injector
    let (said, spawned) = hx
        .stopped_after(&a, Some(pane), true, Some(4242), false, &transcript)
        .await?;
    let said = told(&said);
    assert!(
        said.ends_with(
            "reef: `cli/docs/A` is done. `cli/docs/B` is next: reef clears the context and asks \
             for it once Claude is idle and the input box is empty"
        ),
        "{said}"
    );
    assert_eq!(spawned.len(), 1);
    let listed = hx.reef(&a, &["loop", "ls"]).await?;
    assert!(listed.contains("acted on `cli/docs/A`'s end"), "{listed}");
    // B, with nothing running at its end, hands off at once
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    hx.reef(&a, &["status", "B", "done"]).await?;
    let (said, spawned) = hx
        .stopped_after(&a, Some(pane), false, Some(4242), false, &transcript)
        .await?;
    assert!(told(&said).contains("`cli/docs/C` is next"), "{said}");
    assert_eq!(spawned.len(), 1);
    // and a turn a Stop hook kept going is never held, whatever still runs: C's end, its shell
    // running, is acted on
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/C`"), "{took}");
    std::fs::write(&transcript, background_started())?;
    hx.reef(&a, &["status", "C", "done"]).await?;
    let (said, spawned) = hx
        .stopped_after(&a, Some(pane), true, Some(4242), false, &transcript)
        .await?;
    assert!(told(&said).contains("nothing queued is ready"), "{said}");
    assert_eq!(spawned.len(), 1);
    Ok(())
}

/// A doc whose first section ties `S::m`'s signature, and whose second ties the variant
/// `Edited::Promoted`, of [`TIED_LIB`]
const TIED_DOC: &str = "# Doc\n\n## One\n\nSee [m](code:src/lib.rs::S::m).\n\n## Two\n\nSee [the variant](code:src/lib.rs::Edited::Promoted?body).\n";

/// Commits [`TIED_LIB`] and [`TIED_DOC`] on the repo's main worktree, which git's post-commit
/// stamps, then takes the queue's first node with a loop in a pane into a worktree of its own,
/// returning that worktree (C189)
///
/// # Arguments
///
/// * `hx` - The case
/// * `pane` - The loop's pane
async fn tied_loop(hx: &Hx, pane: &str) -> anyhow::Result<PathBuf> {
    // a crate and its doc, the doc's ties stamped by post-commit
    std::fs::create_dir_all(hx.repo.join("src"))?;
    std::fs::create_dir_all(hx.repo.join("docs"))?;
    std::fs::write(hx.repo.join("src/lib.rs"), TIED_LIB)?;
    hooked(&hx.repo, &["add", "src/lib.rs"]).await?;
    committed(&hx.repo, "docs/a.md", TIED_DOC, "a crate and its doc").await?;
    let plan = PlanName::new("cli", "docs")?;
    let of = reef_api::PagesOf::Plan(&plan);
    let stamped = hx.client()?.ties(of, Some("docs/a.md")).await?;
    assert_eq!(stamped.len(), 2, "{stamped:?}");
    // the loop, which takes A into a worktree of its own
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    Ok(a)
}

/// What Stop held a turn open for, read out of the block it printed
///
/// # Arguments
///
/// * `said` - What the Stop hook printed
fn held_for(said: &str) -> String {
    let held: serde_json::Value = serde_json::from_str(said)
        .unwrap_or_else(|error| panic!("the Stop hook printed no JSON ({error}): {said}"));
    assert_eq!(held["decision"], "block", "{said}");
    held["reason"].as_str().unwrap_or_default().to_string()
}

/// A node done that changed the signature of an item a doc's section and a note tie holds its
/// turn open, naming each with what clears it, until each is confirmed, and the turn a block
/// continues is never held again (C189)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_signature_change_holds_stop_once_until_its_sections_are_confirmed() -> anyhow::Result<()>
{
    let hx = Hx::new("ties-signature", &["A", "B"]).await?;
    let pane = "zellij:work:3";
    // a note tying m, beside the doc's sections, and A taken
    let note = hx.ax.dir.join("calling-m.md");
    std::fs::write(
        &note,
        "---\nname: calling-m\ntype: finding\ndescription: How m is called\nlinks:\n- \
         code:src/lib.rs::S::m\n---\nm takes nothing.\n",
    )?;
    let a = tied_loop(&hx, pane).await?;
    let note = note.to_str().expect("the case's dir is utf-8");
    hx.reef(&a, &["note", "put", note]).await?;
    // nothing changed, nothing waits
    let none = "no section tied to code `cli/docs/A` changed waits on an edit or a confirm\n";
    assert_eq!(hx.reef(&a, &["link", "changed"]).await?, none);
    // A changes m's signature, and its turn's end mid-node says nothing
    let stepped = TIED_LIB.replace("pub fn m(&self) -> u32", "pub fn m(&self, by: u32) -> u32");
    committed(&a, "src/lib.rs", &stepped, "m takes a step").await?;
    assert_eq!(hx.stopped_in(&a, Some(pane), false).await?, "");
    // the doc's section and the note tying m wait, the section tying the variant doesn't
    let doc = "- doc `docs/a.md#one`: `code:src/lib.rs::S::m` changed. Edit it, or if it still \
               holds, `reef link confirm docs/a.md#one`\n";
    let noted = "- note `calling-m`: `code:src/lib.rs::S::m` changed. Edit it, or if it still \
                 holds, `reef note confirm calling-m`\n";
    let lead = "`cli/docs/A` changed code these sections tie, and they weren't edited or \
                confirmed since:\n";
    assert_eq!(
        hx.reef(&a, &["link", "changed"]).await?,
        format!("{lead}{doc}{noted}")
    );
    // once A is done, its turn is held open, naming both and what clears each
    hx.reef(&a, &["status", "A", "done"]).await?;
    let reason = held_for(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(
        reason.starts_with(&format!(
            "`cli/docs/A` is done, but it changed code these sections tie, and they weren't \
             edited or confirmed since:\n{doc}{noted}Edit each that no longer holds"
        )),
        "{reason}"
    );
    assert!(!reason.contains("#two"), "{reason}");
    // and its end isn't acted on
    let listed = hx.reef(&a, &["loop", "ls"]).await?;
    assert!(!listed.contains("acted on"), "{listed}");
    // the section confirmed, a turn's end names the note alone
    hx.reef(&a, &["link", "confirm", "docs/a.md#one"]).await?;
    let reason = held_for(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(reason.contains(noted) && !reason.contains(doc), "{reason}");
    // and with the note confirmed too, nothing waits, and A's end is acted on
    hx.reef(&a, &["note", "confirm", "calling-m"]).await?;
    assert_eq!(hx.reef(&a, &["link", "changed"]).await?, none);
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(said.contains("`cli/docs/B` is next"), "{said}");
    // B changes m's signature again, but the turn a block continues is never held: B's end is
    // acted on, its sections left to their flags
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    let again = stepped.replace("by: u32", "by: u64");
    committed(&a, "src/lib.rs", &again, "m takes a wider step").await?;
    hx.reef(&a, &["status", "B", "done"]).await?;
    let waiting = hx.reef(&a, &["link", "changed"]).await?;
    assert!(
        waiting.contains(doc) && waiting.contains(noted),
        "{waiting}"
    );
    let said = told(&hx.stopped_in(&a, Some(pane), true).await?);
    assert!(said.contains("nothing queued is ready"), "{said}");
    Ok(())
}

/// A second file of the crate with its own `S::m`, so `S::m` alone names two items of the repo
const OTHER_LIB: &str = "\
pub struct S;

impl S {
    pub fn m(&self) -> u32 {
        1
    }
}
";

/// The ties a node's own text asks for are offered, by a name of one item of the repo or of
/// one item the node changed, and an offer accepted writes its link and is stamped: a page's
/// section put, a repo doc's written in the worktree, a note's links, so none is offered again
/// (C190)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_accepted_offer_is_stamped() -> anyhow::Result<()> {
    let hx = Hx::new("ties-suggest", &["A", "B"]).await?;
    let pane = "zellij:work:3";
    // a second `S::m` beside the crate's, committed before A starts
    std::fs::create_dir_all(hx.repo.join("src"))?;
    std::fs::write(hx.repo.join("src/other.rs"), OTHER_LIB)?;
    hooked(&hx.repo, &["add", "src/other.rs"]).await?;
    let a = tied_loop(&hx, pane).await?;
    // nothing A wrote asks for a tie yet
    let none = "no name in the text `cli/docs/A` wrote asks for a tie it doesn't hold\n";
    assert_eq!(hx.reef(&a, &["link", "suggest"]).await?, none);
    // A changes the body of the crate's `S::m`, then writes a doc, a note and a page naming items
    let bodied = TIED_LIB.replace("        self.f\n", "        self.f + 1\n");
    committed(&a, "src/lib.rs", &bodied, "m adds one").await?;
    let doc = "# B\n\n## One\n\nThe variant `Edited::Promoted`, and `m` as `S::m` reads `S::f`.\n";
    committed(&a, "docs/b.md", doc, "a doc naming items").await?;
    let note = hx.ax.dir.join("calling-m.md");
    std::fs::write(
        &note,
        "---\nname: calling-m\ntype: finding\ndescription: How `m` is called\nlinks:\n- \
         node:A\n---\n`S::m` takes nothing.\n",
    )?;
    let note = note.to_str().expect("the case's dir is utf-8");
    hx.reef(&a, &["note", "put", note]).await?;
    let page = hx.ax.dir.join("p.md");
    std::fs::write(
        &page,
        "# P\n\nThe enum `Edited`, and `Edited::Kept` in it.\n",
    )?;
    let page = page.to_str().expect("the case's dir is utf-8");
    hx.reef(&a, &["page", "put", "design/p.md", page]).await?;
    // each name of one item is offered, `S::m` as the one of two A changed, but `m` alone none,
    // with the command that accepts it
    let edited = "- page `design/p.md#p`: `Edited` is `code:src/lib.rs::Edited`. If it describes \
                  it, `reef link accept design/p.md#p 'Edited' code:src/lib.rs::Edited`\n";
    let kept = "- page `design/p.md#p`: `Edited::Kept` is `code:src/lib.rs::Edited::Kept`. If it \
                describes it, `reef link accept design/p.md#p 'Edited::Kept' \
                code:src/lib.rs::Edited::Kept`\n";
    let promoted = "- doc `docs/b.md#one`: `Edited::Promoted` is \
                    `code:src/lib.rs::Edited::Promoted`. If it describes it, `reef link accept \
                    docs/b.md#one 'Edited::Promoted' code:src/lib.rs::Edited::Promoted`\n";
    let m = "- doc `docs/b.md#one`: `S::m` is `code:src/lib.rs::S::m`, which `cli/docs/A` \
             changed. If it describes it, `reef link accept docs/b.md#one 'S::m' \
             code:src/lib.rs::S::m`\n";
    let field = "- doc `docs/b.md#one`: `S::f` is `code:src/lib.rs::S::f`. If it describes it, \
                 `reef link accept docs/b.md#one 'S::f' code:src/lib.rs::S::f`\n";
    let noted = "- note `calling-m`: `S::m` is `code:src/lib.rs::S::m`, which `cli/docs/A` \
                 changed. If it describes it, `reef link accept note:calling-m 'S::m' \
                 code:src/lib.rs::S::m`\n";
    let lead = "the text `cli/docs/A` wrote names these items, which it doesn't tie yet:\n";
    assert_eq!(
        hx.reef(&a, &["link", "suggest"]).await?,
        format!("{lead}{edited}{kept}{promoted}{m}{field}{noted}")
    );
    // the page's offer accepted is put and stamped
    let said = hx
        .reef(
            &a,
            &[
                "link",
                "accept",
                "design/p.md#p",
                "Edited",
                "code:src/lib.rs::Edited",
            ],
        )
        .await?;
    assert!(
        said.starts_with("tied `Edited` in page `design/p.md#p` to `code:src/lib.rs::Edited`\n"),
        "{said}"
    );
    let plan = PlanName::new("cli", "docs")?;
    let of = reef_api::PagesOf::Plan(&plan);
    let client = hx.client()?;
    let stamped = client.ties(of, Some("design/p.md")).await?;
    assert_eq!(stamped.len(), 1, "{stamped:?}");
    assert_eq!(
        stamped[0].ties.get("code:src/lib.rs::Edited"),
        Some(&tie_of(&bodied, "Edited"))
    );
    let written = client.page(of, "design/p.md").await?.text;
    assert!(
        written.contains("The enum [`Edited`](code:src/lib.rs::Edited), and `Edited::Kept`"),
        "{written}"
    );
    // the doc's is written in the worktree and its section stamped there
    let said = hx
        .reef(
            &a,
            &[
                "link",
                "accept",
                "docs/b.md#one",
                "S::m",
                "code:src/lib.rs::S::m",
            ],
        )
        .await?;
    assert!(
        said.contains("stamped the ties of doc `docs/b.md`'s sections at"),
        "{said}"
    );
    let written = std::fs::read_to_string(a.join("docs/b.md"))?;
    assert!(
        written.contains("and `m` as [`S::m`](code:src/lib.rs::S::m) reads"),
        "{written}"
    );
    let stamped = client.ties(of, Some("docs/b.md")).await?;
    assert_eq!(stamped.len(), 1, "{stamped:?}");
    assert_eq!(stamped[0].anchor, "one");
    assert_eq!(
        stamped[0].ties.get("code:src/lib.rs::S::m"),
        Some(&tie_of(&bodied, "S::m"))
    );
    // and the note's gains the link among its own, stamped
    hx.reef(
        &a,
        &[
            "link",
            "accept",
            "note:calling-m",
            "S::m",
            "code:src/lib.rs::S::m",
        ],
    )
    .await?;
    let stored = client
        .note(reef_api::NotesOf::Plan(&plan), "calling-m")
        .await?;
    assert!(
        stored
            .note
            .links
            .contains(&"code:src/lib.rs::S::m".to_string()),
        "{stored:?}"
    );
    let written = stored.note.written.expect("the note is stamped");
    assert_eq!(
        written.code.get("code:src/lib.rs::S::m"),
        Some(&tie_of(&bodied, "S::m"))
    );
    // so none is offered again, and the rest still are
    assert_eq!(
        hx.reef(&a, &["link", "suggest"]).await?,
        format!("{lead}{kept}{promoted}{field}")
    );
    // and an offer accepted twice finds no name left to tie
    let twice = hx
        .reef(
            &a,
            &[
                "link",
                "accept",
                "docs/b.md#one",
                "S::m",
                "code:src/lib.rs::S::m",
            ],
        )
        .await
        .expect_err("a name tied already has nothing to accept");
    assert!(
        twice
            .to_string()
            .contains("writes no `S::m` in a code span outside a link"),
        "{twice}"
    );
    Ok(())
}

/// A node done that changed only the body of an item a section's signature tie names, and a
/// comment, holds nothing, while a body change under a `?body` tie holds the turn (C189)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_body_or_comment_change_holds_nothing() -> anyhow::Result<()> {
    let hx = Hx::new("ties-body", &["A", "B"]).await?;
    let pane = "zellij:work:3";
    let a = tied_loop(&hx, pane).await?;
    // A changes m's body, a comment in it and its doc comment
    let bodied = TIED_LIB
        .replace(
            "        self.f\n",
            "        // the field, and one more\n        self.f + 1\n",
        )
        .replace("impl S {\n", "impl S {\n    /// The field, and one more\n");
    committed(&a, "src/lib.rs", &bodied, "m adds one").await?;
    // nothing waits, and A's end is acted on at once
    let none = "no section tied to code `cli/docs/A` changed waits on an edit or a confirm\n";
    assert_eq!(hx.reef(&a, &["link", "changed"]).await?, none);
    hx.reef(&a, &["status", "A", "done"]).await?;
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(said.contains("`cli/docs/B` is next"), "{said}");
    // B adds a section watching m's body, stamped by its commit, then changes the body
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    let watching = format!("{TIED_DOC}\n## Three\n\nm [adds](code:src/lib.rs::S::m?body) one.\n");
    committed(&a, "docs/a.md", &watching, "how m works").await?;
    let doubled = bodied.replace("self.f + 1", "self.f + 2");
    committed(&a, "src/lib.rs", &doubled, "m adds two").await?;
    // so that section waits, and B's turn is held for it alone
    hx.reef(&a, &["status", "B", "done"]).await?;
    let reason = held_for(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(
        reason.contains(
            "- doc `docs/a.md#three`: `code:src/lib.rs::S::m?body` changed. Edit it, or if it \
             still holds, `reef link confirm docs/a.md#three`\n"
        ),
        "{reason}"
    );
    assert!(
        !reason.contains("#one") && !reason.contains("#two"),
        "{reason}"
    );
    Ok(())
}

/// SessionStart tells the follower of the session's Claude Code process where a clear moved it,
/// whether or not a loop runs in its pane, and writes nothing where no follower's inbox is
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_clear_tells_the_sessions_follower_where_it_moved() -> anyhow::Result<()> {
    let hx = Hx::new("follow-moves", &["A"]).await?;
    // the inbox of a follower of process 4242, under the case's own state directory
    let state = hx.ax.dir.join("state").display().to_string();
    let env = |name: &str| (name == "XDG_STATE_HOME").then(|| state.clone());
    let inbox = reef::follow::inbox_of(env, 4242)?;
    assert!(inbox.starts_with(hx.ax.dir.join("state").join("reef").join("follow")));
    // what Claude Code hands SessionStart after a clear
    let transcript = hx.ax.dir.join("claude").join("s2.jsonl");
    let input = serde_json::json!({
        "session_id": "s2",
        "transcript_path": transcript,
        "cwd": hx.repo,
        "hook_event_name": "SessionStart",
        "source": "clear",
    })
    .to_string();
    let pane: reef_api::Pane = "claude:4242".parse()?;
    let start = |inbox: Option<std::path::PathBuf>| {
        let (hx, input, pane) = (&hx, input.clone(), pane.clone());
        async move {
            let mut out = Vec::new();
            reef::loops::session_start(
                &hx.client()?,
                &input,
                &hx.repo,
                &pane,
                Some(4242),
                inbox.as_deref(),
                &mut out,
            )
            .await?;
            anyhow::Ok(String::from_utf8(out)?)
        }
    };
    // with no follower, no inbox is made
    assert_eq!(start(Some(inbox.clone())).await?, "");
    assert!(!inbox.exists());
    // with one, it is told the new session and its file, though no loop runs in the pane
    std::fs::create_dir_all(inbox.parent().expect("the inbox is in a directory"))?;
    std::fs::write(&inbox, "")?;
    assert_eq!(start(Some(inbox.clone())).await?, "");
    assert_eq!(
        reef::follow::events(&inbox),
        [reef::follow::Event::Moved {
            claude: "s2".to_string(),
            transcript,
        }]
    );
    Ok(())
}

/// A start in a session's own zellij pane moves a loop between nodes on as Stop does: once a
/// paused loop's node is done, it starts the injector once, handed the session, its Claude Code
/// process and the node, and says reef clears. A fresh start asks for the queue's first node with
/// no clear, one with nothing queued ready waits for a node, and one mid-node or naming the pane
/// starts none, the named one saying `/clear`, then `next`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_between_nodes_moves_on() -> anyhow::Result<()> {
    let hx = Hx::new("loop-starts", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let pane = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    // a fresh start holds nothing, so it asks for the queue's first node, waiting with no clear
    let (said, spawned) = hx.started_by(&a, pane, "s1", 4242).await?;
    assert!(said.starts_with("started a loop in zellij"), "{said}");
    assert!(
        said.ends_with(
            "\n`cli/docs/A` is first: reef asks for it once Claude is idle and the input box is \
             empty\n"
        ),
        "{said}"
    );
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            pane.parse()?,
            "s1".to_string(),
            4242,
            None,
            None
        )]
    );
    // nor does a start mid-node, which leaves the session on its node
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    let (said, spawned) = hx.started_by(&a, pane, "s1", 4242).await?;
    assert!(said.ends_with("holding `cli/docs/A`\n"), "{said}");
    assert_eq!(spawned.len(), 0);
    // paused, A's end says the loop stops there, and nothing is cleared
    hx.reef(&a, &["loop", "pause", "--pane", pane]).await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(
        said.ends_with("`! reef start` moves on to the next node"),
        "{said}"
    );
    // a start then moves on: the injector started once, and reef says it clears
    let (said, spawned) = hx.started_by(&a, pane, "s2", 4242).await?;
    assert!(
        said.ends_with(
            "\n`cli/docs/A` is done. `cli/docs/B` is next: reef clears the context and asks for it \
             once Claude is idle and the input box is empty\n"
        ),
        "{said}"
    );
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            pane.parse()?,
            "s2".to_string(),
            4242,
            Some("cli/docs/A".parse()?),
            Some("cli/docs/A".parse()?),
        )]
    );
    // a start naming the pane, from wherever, types nothing and leaves the clear to the user
    let said = hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    assert!(
        said.ends_with("`cli/docs/A` is done. `cli/docs/B` is next: `/clear`, then say `next`\n"),
        "{said}"
    );
    // and once the last queued node is done, a start waits for a node to be queued
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    hx.reef(&a, &["status", "C", "done"]).await?;
    hx.reef(&a, &["status", "B", "done"]).await?;
    // B's end waits for a node to be queued, with the process the loop keeps
    let (said, spawned) = hx.stopped_by(&a, Some(pane), false, None, false).await?;
    assert!(told(&said).contains("nothing queued is ready"), "{said}");
    assert_eq!(spawned.len(), 1);
    assert!(spawned[0].waits, "{spawned:?}");
    // and a start then waits again, the newer waiter taking over
    let (said, spawned) = hx.started_by(&a, pane, "s3", 4242).await?;
    assert!(
        said.ends_with(
            "nothing queued is ready to take: reef takes the next node queued once Claude is \
             idle and the input box is empty\n"
        ),
        "{said}"
    );
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            pane.parse()?,
            "s3".to_string(),
            4242,
            Some("cli/docs/B".parse()?),
            Some("cli/docs/B".parse()?),
        )]
    );
    Ok(())
}

/// `! reef start` sets reef working on the queue alone: a fresh loop asks for the queue's first
/// node at once, with no clear, or waits for one when nothing queued is ready, and ready work no
/// one queued is never taken. Without a multiplexer the user says `next`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_kicks_off_the_queue() -> anyhow::Result<()> {
    let hx = Hx::new("kickoff", &["A", "B"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let pane = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    // with nothing queued, a fresh start waits for the first node queued
    hx.reef(&a, &["queue", "rm", "A", "B"]).await?;
    let (said, spawned) = hx.started_by(&a, pane, "s1", 4242).await?;
    assert!(
        said.ends_with(
            "\nnothing queued is ready to take yet: reef takes the first node queued once \
             Claude is idle and the input box is empty\n"
        ),
        "{said}"
    );
    let fresh = reef::clear::Clear::waiting(pane.parse()?, "s1".to_string(), 4242, None, None);
    assert_eq!(spawned, vec![fresh.clone()]);
    assert!(!fresh.clears);
    // and A and B, ready but not queued, are never taken
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(
        took.starts_with(
            "Nothing queued is ready to take for the loop in zellij session `work`, pane 3, \
             which takes only the user's queue"
        ),
        "{took}"
    );
    // with B queued, a start names it first, and waits the same way
    hx.reef(&a, &["loop", "stop", "--pane", pane]).await?;
    hx.reef(&a, &["queue", "add", "B"]).await?;
    let (said, spawned) = hx.started_by(&a, pane, "s2", 4242).await?;
    assert!(
        said.ends_with(
            "\n`cli/docs/B` is first: reef asks for it once Claude is idle and the input box is \
             empty\n"
        ),
        "{said}"
    );
    assert_eq!(spawned.len(), 1);
    assert!(spawned[0].waits && spawned[0].holds.is_none());
    // which the waiter holds for the loop at once, so next_task hands it out as taken
    let client = hx.client()?;
    let loops = client.loops().await?;
    let feeding = loops
        .iter()
        .find(|feeding| feeding.pane.to_string() == pane)
        .expect("the start's loop");
    match reef::task::waited(&client, feeding, &loops).await? {
        Some(reef::task::Found::Held(held)) => {
            assert_eq!(held.node, Some("cli/docs/B".parse()?));
        }
        other => panic!("waited for {other:?}"),
    }
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(
        took.starts_with("Took `cli/docs/B` for the loop in zellij"),
        "{took}"
    );
    // a session with no multiplexer has A held for it and is told to say `next`, and nothing is
    // started, so the prompt that asks for A names the session for it
    hx.reef(&a, &["queue", "add", "A"]).await?;
    let (said, spawned) = hx.started_by(&a, "claude:5151", "s9", 5151).await?;
    assert!(
        said.ends_with("\n`cli/docs/A` is first, held for this session: say `next` to take it\n"),
        "{said}"
    );
    assert!(spawned.is_empty(), "{spawned:?}");
    let named = hx.prompted_in("claude:5151", None).await?;
    assert_eq!(named.as_deref(), Some("A Some work"));
    let (took, _) = hx.taken_in(&a, "claude:5151").await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    Ok(())
}

/// `! reef take <node>` works that node next, named by its id or its full name: in a pane with
/// no loop it starts one holding the node alone, paused, and asks for it at once; between nodes
/// it holds the node and clears first; mid-node it queues the node at the top. It refuses a
/// done node and another loop's, and `--here` records a start alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_take_works_a_node_next() -> anyhow::Result<()> {
    let hx = Hx::new("take", &["A", "B", "C", "D"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let pane = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    // a pane with no loop starts one holding B alone, paused, and asks for it with no clear
    let (said, spawned) = hx.taken_by(&a, pane, "s1", 4242, "B").await?;
    assert_eq!(
        said,
        "started a loop in zellij session `work`, pane 3 holding `cli/docs/B` alone, which stops \
         once `cli/docs/B` is done, for `! reef start` to move on to the queue: reef asks for it \
         once Claude is idle and the input box is empty\n"
    );
    assert_eq!(spawned.len(), 1);
    let order = &spawned[0];
    assert_eq!(order.holds, Some("cli/docs/B".parse()?));
    assert_eq!(order.acted, None);
    assert!(order.paused && !order.clears && !order.waits);
    // so next_task hands B out as taken, though the loop is paused and A is first in the queue
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    // and B's end stops the loop there
    hx.reef(&a, &["status", "B", "done"]).await?;
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(
        said.ends_with("is paused: `! reef start` moves on to the next node"),
        "{said}"
    );
    // between nodes, a take by full name holds C at once, clearing B's context first
    let (said, spawned) = hx.taken_by(&a, pane, "s2", 4242, "cli/docs/C").await?;
    assert_eq!(
        said,
        "the loop in zellij session `work`, pane 3 holds `cli/docs/C` now: reef clears the \
         context and asks for it once Claude is idle and the input box is empty\n"
    );
    assert_eq!(spawned.len(), 1);
    assert_eq!(spawned[0].holds, Some("cli/docs/C".parse()?));
    assert_eq!(spawned[0].acted, Some("cli/docs/B".parse()?));
    assert!(spawned[0].clears && spawned[0].paused);
    // mid-node, a take queues A at the top, to come once C is done
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.starts_with("Took `cli/docs/C`"), "{took}");
    hx.reef(&a, &["queue", "move", "A", "--bottom"]).await?;
    let (said, spawned) = hx.taken_by(&a, pane, "s3", 4242, "A").await?;
    assert_eq!(
        said,
        "queued `cli/docs/A` at the top, so the loop in zellij session `work`, pane 3 takes it \
         once `cli/docs/C` is done\n"
    );
    assert!(spawned.is_empty(), "{spawned:?}");
    let queue = hx.reef(&a, &["queue", "ls"]).await?;
    assert!(queue.starts_with("1. A  "), "{queue}");
    // a done node, and another loop's, are refused, saying why
    let done = hx.taken_by(&a, "claude:5151", "s9", 5151, "B").await;
    let done = format!("{:#}", done.expect_err("a done node is refused"));
    assert!(done.contains("`cli/docs/B` is done"), "{done}");
    let held = hx.taken_by(&a, "claude:5151", "s9", 5151, "C").await;
    let held = format!("{:#}", held.expect_err("another loop's node is refused"));
    assert!(
        held.contains("`cli/docs/C` is held by the loop in zellij session `work`, pane 3"),
        "{held}"
    );
    // a session with no multiplexer is told to say `next`
    let (said, spawned) = hx.taken_by(&a, "claude:5151", "s9", 5151, "D").await?;
    assert!(said.ends_with(": say `next` to take it\n"), "{said}");
    assert!(spawned.is_empty(), "{spawned:?}");
    // and `--here` records a start in this checkout alone, as `reef start <ID>` did
    hx.put_work("E", false).await?;
    let started = hx.reef(&a, &["take", "E", "--here"]).await?;
    assert!(started.contains("`E`"), "{started}");
    let record = hx.reef(&a, &["work", "E"]).await?;
    assert!(record.contains(&a.display().to_string()), "{record}");
    let older = hx.reef(&a, &["start", "E"]).await;
    assert!(
        older.is_err(),
        "the older start of E refuses it, as started already"
    );
    Ok(())
}

/// A node's end with nothing queued ready hands the loop's zellij pane to the waiter, which holds
/// the next node queued for it, never one no one queued; a pane with no multiplexer is told to
/// queue one and say `next`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_on_an_empty_queue_waits() -> anyhow::Result<()> {
    let hx = Hx::new("empty-queue", &["A", "B"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let pane = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    let b = git::worktree(&hx.repo, &hx.ax.dir.join("cli-b"))?;
    // A taken and done, with B taken by a bare Claude Code process's loop
    hx.started_by(&a, pane, "s1", 4242).await?;
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    hx.started_by(&b, "claude:5151", "s9", 5151).await?;
    let (took, _) = hx.taken_in(&b, "claude:5151").await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    hx.reef(&a, &["status", "A", "done"]).await?;
    // so A's end waits for a node to be queued, in its own pane with its session and process
    let (said, spawned) = hx
        .stopped_by(&a, Some(pane), false, Some(4242), false)
        .await?;
    assert!(
        told(&said).ends_with(
            "reef: `cli/docs/A` is done, and nothing queued is ready to take: reef takes the next \
             node queued once Claude is idle and the input box is empty"
        ),
        "{said}"
    );
    let a_done: reef_model::NodeName = "cli/docs/A".parse()?;
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            pane.parse()?,
            "s1".to_string(),
            4242,
            Some(a_done.clone()),
            Some(a_done.clone()),
        )]
    );
    // the waiter finds nothing while ready work is unqueued, and holds C once it is queued
    let client = hx.client()?;
    let feeding = |loops: &[reef_api::Loop]| {
        loops
            .iter()
            .find(|feeding| feeding.pane.to_string() == pane)
            .cloned()
            .expect("A's loop")
    };
    hx.put_work("C", false).await?;
    let loops = client.loops().await?;
    assert_eq!(
        reef::task::waited(&client, &feeding(&loops), &loops).await?,
        None
    );
    hx.reef(&a, &["queue", "add", "C"]).await?;
    let loops = client.loops().await?;
    match reef::task::waited(&client, &feeding(&loops), &loops).await? {
        Some(reef::task::Found::Held(held)) => {
            assert_eq!(held.node, Some("cli/docs/C".parse()?));
            assert_eq!(held.acted, Some(a_done.clone()));
        }
        other => panic!("waited for {other:?}"),
    }
    // and B's end in the bare process's pane is the user's to move on
    hx.reef(&b, &["status", "B", "done"]).await?;
    let (said, spawned) = hx
        .stopped_by(&b, Some("claude:5151"), false, Some(5151), false)
        .await?;
    assert!(
        told(&said).ends_with("nothing queued is ready to take: queue one, then say `next`"),
        "{said}"
    );
    assert!(spawned.is_empty(), "{spawned:?}");
    Ok(())
}

/// A loop's session is named for the node its loop holds for it, never one another loop took
/// first: a pane working no node is named nothing, whatever it goes by; each prompt names a
/// session for its node unless it goes by that name already, a user's own name included; a loop
/// between nodes leaves the name as it is; a start with no multiplexer holds its first node, so
/// the prompt that asks for it names it; and a clear between nodes holds the next node no other
/// loop holds and names the session for it, which next_task then hands out
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_loops_session_is_named_for_the_node_it_holds() -> anyhow::Result<()> {
    let hx = Hx::new("named", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let pane = "zellij:work:3";
    let bare = "claude:5151";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    let b = git::worktree(&hx.repo, &hx.ax.dir.join("cli-b"))?;
    // a pane with no loop is named nothing, whatever it goes by, and starts with no name given
    assert_eq!(hx.prompted_in(pane, None).await?, None);
    assert_eq!(hx.prompted_in(pane, Some("my own name")).await?, None);
    assert_eq!(
        started(&hx.session_started(pane, "s0", "startup").await?),
        (String::new(), None)
    );
    // A taken in zellij names its session at every prompt, a user's own name replaced, unless
    // the session goes by A's already
    hx.started_by(&a, pane, "s1", 4242).await?;
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    assert_eq!(
        hx.prompted_in(pane, None).await?.as_deref(),
        Some("A Some work")
    );
    assert_eq!(
        hx.prompted_in(pane, Some("my own name")).await?.as_deref(),
        Some("A Some work")
    );
    assert_eq!(hx.prompted_in(pane, Some("A Some work")).await?, None);
    // A done and its end acted on: between nodes, the session keeps the name it has
    hx.reef(&a, &["status", "A", "done"]).await?;
    let (_, spawned) = hx
        .stopped_by(&a, Some(pane), false, Some(4242), false)
        .await?;
    assert_eq!(spawned.len(), 1);
    assert_eq!(hx.prompted_in(pane, Some("A Some work")).await?, None);
    // B, next in the queue, is held first by a bare Claude Code process's loop, whose start
    // holds it so the prompt that asks for it names it, before next_task hands it out
    let (said, spawned) = hx.started_by(&b, bare, "s9", 5151).await?;
    assert!(
        said.ends_with("\n`cli/docs/B` is first, held for this session: say `next` to take it\n"),
        "{said}"
    );
    assert!(spawned.is_empty(), "{spawned:?}");
    assert_eq!(
        hx.prompted_in(bare, None).await?.as_deref(),
        Some("B Some work")
    );
    let (took, _) = hx.taken_in(&b, bare).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    // so A's clear holds C, the next node no other loop holds, and names the session for it,
    // never for B
    let (context, title) = started(&hx.cleared_in(pane, "s2").await?);
    assert!(
        context.starts_with(
            "reef's loop in this pane is between nodes: `cli/docs/A` is done, and it holds \
             `cli/docs/C` for this session, next."
        ),
        "{context}"
    );
    assert_eq!(title.as_deref(), Some("C Some work"));
    assert_eq!(
        hx.prompted_in(pane, None).await?.as_deref(),
        Some("C Some work")
    );
    assert_eq!(
        hx.prompted_in(bare, None).await?.as_deref(),
        Some("B Some work")
    );
    // and next_task hands C out as taken, still named for it
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.starts_with("Took `cli/docs/C`"), "{took}");
    assert_eq!(hx.prompted_in(pane, Some("C Some work")).await?, None);
    // a session the user works outside the loop, in a pane of its own, keeps its own name
    assert_eq!(
        hx.prompted_in("zellij:work:9", Some("my own name")).await?,
        None
    );
    Ok(())
}

/// Two ready nodes are worked at once, each in its own worktree, and the next group starts only
/// once both are done: a loop two wide in zellij takes A with B beside it and opens B's pane;
/// B's session gets its worktree from WorktreeCreate and takes B; A's end waits on B and clears
/// nothing; B's end, the last, seals only B's changes and clears the loop's own pane; and
/// next_task takes no new group until `reef/B` is merged, a merge that drafts nothing into A
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_group_is_worked_at_once_and_ends_once() -> anyhow::Result<()> {
    let hx = Hx::new("group", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // a loop two wide in a zellij pane, its session s1 in Claude Code process 4242
    let lead = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    let said = hx.started_wide(&a, lead, 2, true).await?;
    assert!(said.contains(", 2 nodes at once\n"), "{said}");
    // it takes A for itself and B beside it, opening B's pane from its own checkout
    let (took, opened) = hx.taken_in(&a, lead).await?;
    assert!(
        took.starts_with(
            "Took `cli/docs/A` for the loop in zellij session `work`, pane 3, with 1 more of its \
             group beside it for sessions of their own. Work only `cli/docs/A` here."
        ),
        "{took}"
    );
    assert!(
        took.contains("cli/docs/B  a pane of its own was opened, running `claude -w B`"),
        "{took}"
    );
    assert_eq!(
        opened,
        vec![reef::open::Open {
            beside: lead.parse()?,
            root: a.clone(),
            id: "B".to_string(),
        }]
    );
    // B's session, `claude -w B` in zellij pane 7, gets its worktree from reef
    let member = "zellij:work:7";
    let (path, said) = hx.worktree_made(&a, "B", Some(member)).await?;
    let b = hx.repo.join(".claude/worktrees/B").canonicalize()?;
    assert_eq!(path, format!("{}\n", b.display()));
    assert!(said.contains("reef: started `B` in"), "{said}");
    assert!(
        said.ends_with(
            "reef: this session works `cli/docs/B` for the loop in zellij session `work`, pane 3\n"
        ),
        "{said}"
    );
    assert_eq!(git::run(&b, &["branch", "--show-current"])?, "reef/B");
    let listed = hx.reef(&a, &["loop", "ls"]).await?;
    assert!(
        listed.contains("2 at once, with `cli/docs/B` in zellij:work:7"),
        "{listed}"
    );
    // B's session starts named for its member, as each prompt there names it, and the loop's
    // own session is named for A at its next prompt, next_task having taken A itself
    let (context, title) = started(&hx.session_started(member, "w1", "startup").await?);
    assert!(
        context.starts_with("This session works `cli/docs/B`"),
        "{context}"
    );
    assert_eq!(title.as_deref(), Some("B Some work"));
    assert_eq!(
        hx.prompted_in(member, None).await?.as_deref(),
        Some("B Some work")
    );
    assert_eq!(
        hx.prompted_in(lead, None).await?.as_deref(),
        Some("A Some work")
    );
    // and next_task there hands it B, started in its worktree, which a second call does again
    for _ in 0..2 {
        let (took, opened) = hx.taken_in(&b, member).await?;
        assert!(
            took.starts_with("`cli/docs/B` is this session's, a member of the loop in zellij session `work`, pane 3's group"),
            "{took}"
        );
        assert!(
            took.contains(&format!("started in {} on `reef/B`", b.display())),
            "{took}"
        );
        assert!(opened.is_empty());
    }
    // both worked at once, each committing in its own worktree
    committed(&a, "a.txt", "A's\n", "A").await?;
    committed(&b, "b.txt", "B's\n", "B").await?;
    // A done first: its end waits on B, and nothing is cleared
    hx.reef(&a, &["status", "A", "done"]).await?;
    let (said, spawned) = hx.stopped_as(&a, lead, "s1", 4242).await?;
    let said = told(&said);
    assert!(
        said.ends_with(
            "reef: `cli/docs/A` is done. Its group waits on `cli/docs/B`: this pane moves on \
             once they are all done"
        ),
        "{said}"
    );
    assert!(spawned.is_empty(), "{spawned:?}");
    let (took, _) = hx.taken_in(&a, lead).await?;
    assert!(
        took.starts_with("`cli/docs/A` is done, and its group waits on `cli/docs/B`"),
        "{took}"
    );
    // B done last: its end seals B and clears the loop's own pane, with the loop's session
    hx.reef(&b, &["status", "B", "done"]).await?;
    let (said, spawned) = hx.stopped_as(&b, member, "w1", 7777).await?;
    let said = told(&said);
    assert!(said.starts_with("reef: sealed `B` as revision 1"), "{said}");
    assert!(
        said.ends_with(
            "reef: `cli/docs/B` was the last of its group to be done, so the loop's pane moves \
             on. `cli/docs/A` is done. `cli/docs/C` is next: reef clears the context and asks \
             for it once Claude is idle and the input box is empty"
        ),
        "{said}"
    );
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            lead.parse()?,
            "s1".to_string(),
            4242,
            Some("cli/docs/A".parse()?),
            Some("cli/docs/A".parse()?),
        )]
    );
    // each captured only its own changes
    for (id, file) in [("A", "a.txt"), ("B", "b.txt")] {
        let changes = hx.changes(id).await?;
        let paths: Vec<String> = changes
            .last()
            .map(|(_, files)| files.iter().map(|f| f.path().to_string()).collect())
            .unwrap_or_default();
        assert_eq!(paths, [file], "{id}");
    }
    // the group's end is acted on once, from either pane
    for (cwd, pane) in [(&a, lead), (&b, member)] {
        let (said, spawned) = hx.stopped_as(cwd, pane, "s1", 4242).await?;
        assert_eq!((said.as_str(), spawned.len()), ("", 0), "{pane}");
    }
    // after the clear, no new group is taken until B's branch is merged
    let (took, opened) = hx.taken_in(&a, lead).await?;
    assert!(took.contains("so no new group is taken"), "{took}");
    assert!(
        took.contains("  git merge reef/B    # cli/docs/B"),
        "{took}"
    );
    assert!(opened.is_empty());
    let listed = hx.reef(&a, &["loop", "ls"]).await?;
    assert!(listed.contains("on `cli/docs/A`"), "{listed}");
    // merged, concluded by `git commit` as a conflict's resolution is, which runs post-commit
    // on the merge and drafts nothing of B's into A, the next group is C alone
    hooked(&a, &["merge", "-q", "--no-ff", "--no-commit", "reef/B"]).await?;
    hooked(&a, &["commit", "-q", "--no-edit"]).await?;
    let revisions: Vec<bool> = hx
        .changes("A")
        .await?
        .iter()
        .map(|(revision, _)| revision.draft)
        .collect();
    assert_eq!(revisions, [false], "A's changes after the merge");
    let (took, opened) = hx.taken_in(&a, lead).await?;
    assert!(
        took.starts_with(
            "Took `cli/docs/C` for the loop in zellij session `work`, pane 3. Plan it now"
        ),
        "{took}"
    );
    assert!(opened.is_empty());
    Ok(())
}

/// A member let go of is no longer waited on, and another loop can take its node: a loop two
/// wide takes A with B beside it, and B never gets a session; A's end waits on B; `reef loop
/// release` refuses the loop's own node, then lets go of B, which ends the group and clears the
/// loop's pane as the last Stop would; A's Stop then says nothing, another loop takes B, the
/// first loop's next group is C alone, and B, now another loop's own node, is no member to let go
/// of
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_member_let_go_of_is_waited_on_no_more() -> anyhow::Result<()> {
    let hx = Hx::new("release", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // a loop two wide in a zellij pane takes A, with B beside it whose session never comes
    let lead = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.started_wide(&a, lead, 2, true).await?;
    let (took, _) = hx.taken_in(&a, lead).await?;
    assert!(
        took.contains("with 1 more of its group beside it"),
        "{took}"
    );
    // A done: its end waits on B, and nothing is cleared
    committed(&a, "a.txt", "A's\n", "A").await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    let (said, spawned) = hx.stopped_as(&a, lead, "s1", 4242).await?;
    assert!(
        told(&said).ends_with(
            "Its group waits on `cli/docs/B`: this pane moves on once they are all done"
        ),
        "{said}"
    );
    assert!(spawned.is_empty(), "{spawned:?}");
    // the loop's own node is its session's, and no member to let go of
    let refused = hx
        .reef(&a, &["loop", "release", "A"])
        .await
        .expect_err("the loop's own node was let go of");
    assert!(
        format!("{refused:#}").contains(
            "`A` is the loop in zellij session `work`, pane 3's own node, which its own session \
             works, not a member of its group: `reef stop --pane zellij:work:3` lets go of \
             it"
        ),
        "{refused:#}"
    );
    // B let go of ends the group, clearing the loop's own pane with its session
    let (said, spawned) = hx.released(&a, "B").await?;
    assert_eq!(
        said,
        "let go of `cli/docs/B`, a member of the group of the loop in zellij session `work`, \
         pane 3: its group waits on it no more, and any loop may take it again\n`cli/docs/B` was \
         the last its group waited on, so the loop's pane moves on. `cli/docs/A` is done. \
         `cli/docs/B` is next: reef clears the context and asks for it once Claude is idle and \
         the input box is empty\n"
    );
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            lead.parse()?,
            "s1".to_string(),
            4242,
            Some("cli/docs/A".parse()?),
            Some("cli/docs/A".parse()?),
        )]
    );
    let listed = hx.reef(&a, &["loop", "ls"]).await?;
    assert!(!listed.contains("cli/docs/B"), "{listed}");
    let logged = hx.reef(&a, &["loop", "log"]).await?;
    assert!(
        logged.contains(
            "the loop in zellij session `work`, pane 3 let go of `cli/docs/B`, a member of its \
             group"
        ),
        "{logged}"
    );
    // so the group's end is acted on once, and A's Stop says nothing more
    let (said, spawned) = hx.stopped_as(&a, lead, "s1", 4242).await?;
    assert_eq!((said.as_str(), spawned.len()), ("", 0));
    // another loop, in a checkout of its own, takes B
    let other = "zellij:work:9";
    let b = git::worktree(&hx.repo, &hx.ax.dir.join("cli-b"))?;
    hx.started_by(&b, other, "s9", 9999).await?;
    let (took, _) = hx.taken_in(&b, other).await?;
    assert!(
        took.starts_with("Took `cli/docs/B` for the loop in zellij session `work`, pane 9."),
        "{took}"
    );
    // the first loop's next group is C alone, B being the other loop's
    let (took, opened) = hx.taken_in(&a, lead).await?;
    assert!(
        took.starts_with("Took `cli/docs/C` for the loop in zellij session `work`, pane 3."),
        "{took}"
    );
    assert!(opened.is_empty());
    // and B, the other loop's own node now, and C, the first's, are no members to let go of
    for (id, pane) in [("B", "pane 9"), ("C", "pane 3")] {
        let refused = hx
            .reef(&a, &["loop", "release", id])
            .await
            .expect_err("a loop's own node was let go of");
        assert!(
            format!("{refused:#}").contains(&format!(
                "`{id}` is the loop in zellij session `work`, {pane}'s own node"
            )),
            "{refused:#}"
        );
    }
    Ok(())
}

/// A blocked member let go of keeps its status, worktree and branch, and the group ends without
/// it, its branch never asked to be merged: a loop two wide takes A with B beside it, B's session
/// commits in its worktree and is blocked, A's end waits on B, and once B is let go of the group
/// ends with nothing else ready, B's Stop says nothing, and the loop's next take names no merge
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_blocked_member_let_go_of_keeps_its_worktree() -> anyhow::Result<()> {
    let hx = Hx::new("release-blocked", &["A", "B"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // a loop two wide takes A with B beside it, and B's session gets its worktree
    let lead = "zellij:work:3";
    let member = "zellij:work:7";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.started_wide(&a, lead, 2, true).await?;
    hx.taken_in(&a, lead).await?;
    hx.worktree_made(&a, "B", Some(member)).await?;
    let b = hx.repo.join(".claude/worktrees/B").canonicalize()?;
    hx.taken_in(&b, member).await?;
    // B commits, then is blocked, while A is done and waits on it
    committed(&b, "b.txt", "B's\n", "B").await?;
    hx.reef(&b, &["status", "B", "blocked"]).await?;
    committed(&a, "a.txt", "A's\n", "A").await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    let (said, _) = hx.stopped_as(&a, lead, "s1", 4242).await?;
    assert!(
        told(&said).contains("Its group waits on `cli/docs/B`"),
        "{said}"
    );
    // B let go of stays blocked in its worktree, and the group ends with nothing else ready
    let (said, spawned) = hx.released(&hx.repo, "B").await?;
    assert!(
        said.starts_with(&format!(
            "let go of `cli/docs/B`, a member of the group of the loop in zellij session `work`, \
             pane 3: its group waits on it no more, and any loop may take it again. It stays \
             blocked, started in {} on `reef/B` at ",
            b.display()
        )),
        "{said}"
    );
    assert!(
        said.ends_with(
            ", which is kept with its branch\n`cli/docs/B` was the last its group waited on, so \
             the loop's pane moves on. `cli/docs/A` is done, and nothing queued is ready to take: \
             reef takes the next node queued once Claude is idle and the input box is empty\n"
        ),
        "{said}"
    );
    // so the loop's pane waits for a node to be queued, with its own session and process
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            lead.parse()?,
            "s1".to_string(),
            4242,
            Some("cli/docs/A".parse()?),
            Some("cli/docs/A".parse()?),
        )]
    );
    assert!(b.join("b.txt").exists());
    assert_eq!(git::run(&b, &["branch", "--show-current"])?, "reef/B");
    // B's session works no member now, so its Stop acts on nothing
    let (said, spawned) = hx.stopped_as(&b, member, "w1", 7777).await?;
    assert!(!said.contains("reef:"), "{said}");
    assert!(spawned.is_empty(), "{spawned:?}");
    // and the loop's next take asks for no merge of B's branch
    let (took, _) = hx.taken_in(&a, lead).await?;
    assert!(!took.contains("git merge reef/B"), "{took}");
    assert!(!took.contains("so no new group is taken"), "{took}");
    Ok(())
}

/// WorktreeCreate makes `.claude/worktrees/<id>` on `reef/<id>` with the node started there,
/// kept out of the main worktree's snapshots, and made again is the same; a member another
/// session works is refused, and a name that is no node gets a plain worktree. `reef loop
/// attach` gives an open session a member and says to enter its worktree, a session in a
/// member's worktree that no pane joined is joined by its next_task, a loop that opens no panes
/// names the ways a member gets a session, and WorktreeRemove drafts the node, then removes its
/// worktree but never one with changes, keeping the branch
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn worktrees_are_made_for_nodes_and_attached() -> anyhow::Result<()> {
    let hx = Hx::new("worktrees", &["A", "B", "C", "D"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let main = git::run(&hx.repo, &["branch", "--show-current"])?;
    // a loop four wide in tmux, opening no panes, in a checkout of its own
    let lead = "tmux:/tmp/t:%1";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.started_wide(&a, lead, 4, false).await?;
    let (took, opened) = hx.taken_in(&a, lead).await?;
    assert!(opened.is_empty());
    for id in ["B", "C"] {
        assert!(
            took.contains(&format!(
                "cli/docs/{id}  waits for a session of its own: `claude -w {id}` run from {}, or \
                 `! reef join {id}` in a Claude session already open",
                a.display()
            )),
            "{took}"
        );
    }
    // B's worktree made from the main checkout, on its own branch, based on main's
    let (path, said) = hx
        .worktree_made(&hx.repo, "B", Some("tmux:/tmp/t:%2"))
        .await?;
    let b = hx.repo.join(".claude/worktrees/B").canonicalize()?;
    assert_eq!(path.trim_end(), b.display().to_string());
    assert!(said.contains(&format!("reef: base      {main}")), "{said}");
    let record = hx.reef(&b, &["work"]).await?;
    assert!(record.contains("branch    reef/B"), "{record}");
    // out of the main worktree's snapshots, excluded once however often it is made
    let excluded = |repo: &Path| -> anyhow::Result<usize> {
        let common = git::run(
            repo,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        let text = std::fs::read_to_string(Path::new(&common).join("info/exclude"))?;
        Ok(text
            .lines()
            .filter(|line| *line == "/.claude/worktrees/")
            .count())
    };
    assert_eq!(git::run(&hx.repo, &["status", "--porcelain"])?, "");
    // made again from the same pane, it is the same worktree
    let (again, said) = hx
        .worktree_made(&hx.repo, "B", Some("tmux:/tmp/t:%2"))
        .await?;
    assert_eq!(again, path);
    assert!(said.contains("is in"), "{said}");
    assert_eq!(excluded(&hx.repo)?, 1);
    // and asked for from another pane, it is refused, since B has a session
    let error = hx
        .worktree_made(&hx.repo, "B", Some("tmux:/tmp/t:%9"))
        .await
        .expect_err("a second session was given B");
    assert!(
        format!("{error:#}").contains("has a session already, in tmux pane %2"),
        "{error:#}"
    );
    // a name that is no node gets a plain worktree, starting nothing
    let (plain, _) = hx.worktree_made(&hx.repo, "scratch", None).await?;
    let scratch = hx.repo.join(".claude/worktrees/scratch").canonicalize()?;
    assert_eq!(plain.trim_end(), scratch.display().to_string());
    assert_eq!(
        git::run(&scratch, &["branch", "--show-current"])?,
        "worktree-scratch"
    );
    // an open session in tmux pane %3 attaches to the member still waiting, C
    let attached = hx
        .reef(&hx.repo, &["loop", "attach", "--pane", "tmux:/tmp/t:%3"])
        .await?;
    let c = hx.repo.join(".claude/worktrees/C").canonicalize()?;
    assert!(
        attached.contains(&format!(
            "`cli/docs/C` is this session's, a member of the group of the loop in tmux pane %1 \
             on /tmp/t, in {} on `reef/C`. Enter that worktree with EnterWorktree (path: {}), \
             then take the node with next_task",
            c.display(),
            c.display()
        )),
        "{attached}"
    );
    // and its next_task, served from the main checkout, hands it C
    let (took, _) = hx.taken_in(&hx.repo, "tmux:/tmp/t:%3").await?;
    assert!(took.starts_with("`cli/docs/C` is this session's"), "{took}");
    // D's worktree made where WorktreeCreate finds no pane, its session's next_task joins it there
    let (path, said) = hx.worktree_made(&hx.repo, "D", None).await?;
    let d = hx.repo.join(".claude/worktrees/D").canonicalize()?;
    assert_eq!(path.trim_end(), d.display().to_string());
    assert!(!said.contains("this session works"), "{said}");
    let (took, _) = hx.taken_in(&d, "claude:5555").await?;
    assert!(took.starts_with("`cli/docs/D` is this session's"), "{took}");
    let listed = hx.reef(&a, &["loop", "ls"]).await?;
    assert!(
        listed.contains("with `cli/docs/D` in claude:5555"),
        "{listed}"
    );
    // with every member joined, an attach finds none waiting, and the loop's pane joins none
    let error = hx
        .reef(&hx.repo, &["loop", "attach", "--pane", "tmux:/tmp/t:%4"])
        .await
        .expect_err("an attach found a member no session had");
    assert!(
        format!("{error:#}").contains("waits for a session"),
        "{error:#}"
    );
    let error = hx
        .reef(&hx.repo, &["loop", "attach", "B", "--pane", lead])
        .await
        .expect_err("the loop's own pane attached to a member");
    assert!(
        format!("{error:#}").contains("runs a loop of its own"),
        "{error:#}"
    );
    // B's worktree, its work committed, is drafted and removed, its branch kept
    committed(&b, "b.txt", "B's\n", "B").await?;
    let said = hx.worktree_removed(&b).await?;
    assert!(
        said.ends_with(&format!("reef: removed {}\n", b.display())),
        "{said}"
    );
    assert!(!b.exists());
    assert!(git::succeeds(
        &hx.repo,
        &["rev-parse", "--verify", "-q", "refs/heads/reef/B"]
    )?);
    // and C's, holding a change nothing committed, is left as it is
    std::fs::write(c.join("base.txt"), "changed\n")?;
    let error = hx
        .worktree_removed(&c)
        .await
        .expect_err("a worktree with changes was removed");
    assert!(
        format!("{error:#}").contains("was left as it is"),
        "{error:#}"
    );
    assert!(c.exists());
    Ok(())
}

/// A member's worktree has the repo's local settings: WorktreeCreate copies the asking
/// checkout's `.claude/settings.local.json` into each worktree it makes, a plain one's included,
/// once git ignores it, and never while git would take it in as the node's change
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_members_worktree_gets_the_local_settings() -> anyhow::Result<()> {
    let hx = Hx::new("local", &["B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // local settings that git doesn't ignore yet, whatever the machine's own ignore file says,
    // where Claude Code puts `**/.claude/settings.local.json`
    let local =
        r#"{ "enabledMcpjsonServers": ["reef"], "permissions": { "allow": ["mcp__reef"] } }"#;
    std::fs::create_dir_all(hx.repo.join(".claude"))?;
    std::fs::write(hx.repo.join(reef::claude::LOCAL), local)?;
    let checkout = reef::git::Checkout::open(&hx.repo)?;
    checkout.exclude(&format!("!{}", reef::claude::LOCAL_EXCLUDED))?;
    // B's worktree is made without them, since they would be its change
    let (_, said) = hx.worktree_made(&hx.repo, "B", None).await?;
    let b = hx.repo.join(".claude/worktrees/B");
    assert!(!b.join(reef::claude::LOCAL).exists());
    assert!(!said.contains("copied"), "{said}");
    // ignored as `reef claude install` leaves them, its line after the one above, C's worktree
    // gets the same bytes
    checkout.exclude(reef::claude::LOCAL_EXCLUDED)?;
    let (_, said) = hx.worktree_made(&hx.repo, "C", None).await?;
    let c = hx.repo.join(".claude/worktrees/C").canonicalize()?;
    assert_eq!(std::fs::read_to_string(c.join(reef::claude::LOCAL))?, local);
    assert!(
        said.contains(&format!(
            "reef: copied .claude/settings.local.json into {}",
            c.display()
        )),
        "{said}"
    );
    // which leaves C's worktree clean, so no capture of C holds them
    assert_eq!(git::run(&c, &["status", "--porcelain"])?, "");
    // a plain worktree gets them too
    let (plain, _) = hx.worktree_made(&hx.repo, "scratch", None).await?;
    let scratch = Path::new(plain.trim_end());
    assert_eq!(
        std::fs::read_to_string(scratch.join(reef::claude::LOCAL))?,
        local
    );
    // and made again, a worktree keeps its own
    std::fs::write(c.join(reef::claude::LOCAL), "{}")?;
    let (_, said) = hx.worktree_made(&hx.repo, "C", None).await?;
    assert!(said.contains("is in"), "{said}");
    assert_eq!(std::fs::read_to_string(c.join(reef::claude::LOCAL))?, "{}");
    Ok(())
}

/// Comments on a node of `cli/docs`, as the app does, returning the thread's number
///
/// # Arguments
///
/// * `hx` - The case
/// * `id` - The node's id
/// * `target` - What the thread is on
/// * `body` - Its first comment
async fn commented(hx: &Hx, id: &str, target: reef_api::Target, body: &str) -> anyhow::Result<u32> {
    // a thread written by the user, through the JSON API
    let node = PlanName::new("cli", "docs")?.node(id)?;
    let new = reef_api::NewThread {
        target,
        body: body.to_string(),
        by: reef_api::Writer::User,
        review: false,
    };
    let path = reef_api::paths::node_comments(&node);
    let (_, commented): (_, reef_api::Commented) = hx.ax.client.post(&path, &new).await?;
    match commented {
        reef_api::Commented::Added { thread, .. } => Ok(thread.number),
        other => panic!("a thread on `{node}` wasn't kept: {other:?}"),
    }
}

/// A thread of `cli/docs`, which must be there
///
/// # Arguments
///
/// * `hx` - The case
/// * `number` - The thread's number
async fn thread_of(hx: &Hx, number: u32) -> anyhow::Result<reef_api::Thread> {
    let plan = PlanName::new("cli", "docs")?;
    Ok(hx
        .client()?
        .thread(&plan, number)
        .await?
        .expect("the thread is there"))
}

/// A line of `a.txt` in one of a node's revisions, on the side its worktree has
///
/// # Arguments
///
/// * `revision` - The revision's number
/// * `line` - The line's number
fn line_of(revision: u32, line: u32) -> reef_api::Target {
    reef_api::Target::Line(reef_api::Anchor {
        revision,
        path: "a.txt".to_string(),
        side: reef_api::Side::New,
        line,
    })
}

/// Squashes the fixups on a worktree's branch into their commits, off the runtime's threads,
/// as a round's steps say
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `onto` - The commit the rebase starts after
async fn squashed(dir: &Path, onto: &str) -> anyhow::Result<String> {
    hooked(
        dir,
        &[
            "-c",
            "sequence.editor=true",
            "rebase",
            "-q",
            "-i",
            "--autosquash",
            "--autostash",
            "--rebase-merges",
            onto,
        ],
    )
    .await
}

/// A comment left on a done node comes back before any new node, as a round of it: the node is
/// started again here and handed back with its threads and how its fix goes into its commit. The
/// round's fixup resolves the thread it names, its squash leaves the node one commit holding the
/// fix, and the round's revision holds only the fix. Its end is acted on as a node's, and a
/// thread reopened since comes back for a second round, which resolves it again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_comment_on_a_done_node_comes_back_as_a_round_squashed_into_its_commit()
-> anyhow::Result<()> {
    let hx = Hx::new("rounds", &["A", "B"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let base = git::run(&hx.repo, &["rev-parse", "HEAD"])?;
    // a loop takes A into a worktree of its own, and A's work is committed, done and sealed
    let pane = "claude:4242";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    let first = committed(&a, "a.txt", "one\ntwo\n", "Add a").await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(
        said.ends_with("`cli/docs/B` is next: `/clear`, then say `next`"),
        "{said}"
    );
    // the user comments on A's second line, and on A as a whole, once its end was acted on
    let on_line = commented(&hx, "A", line_of(1, 2), "Two should be a number").await?;
    let general = commented(&hx, "A", reef_api::Target::Node, "Why a.txt?").await?;
    // so A comes back before B, started again here and in progress, its threads and its
    // commit's fixup named
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(
        took.starts_with("`cli/docs/A` is done, but 2 of its comment threads want an answer"),
        "{took}"
    );
    assert!(!took.contains("cli/docs/B"), "{took}");
    assert!(
        took.contains(&format!(
            "#{on_line} on `cli/docs/A`, a.txt:2 in revision 1: open"
        )),
        "{took}"
    );
    assert!(took.contains("        Two should be a number"), "{took}");
    let fixup =
        format!("git commit --fixup={first} --trailer 'Reef-Resolves: {on_line}, {general}'");
    assert!(took.contains(&fixup), "{took}");
    // a reply in each thread the fix answers comes before the fixup that resolves it
    let reply = took
        .find("2. Before committing, reply in each thread you answer with a change")
        .unwrap_or_else(|| panic!("no reply step: {took}"));
    assert!(
        took.find(&fixup).is_some_and(|commit| reply < commit),
        "{took}"
    );
    assert!(
        took.contains(&format!("--rebase-merges {first}~1")),
        "{took}"
    );
    assert!(took.contains("status: in-progress"), "{took}");
    let record = hx
        .client()?
        .work_of(&PlanName::new("cli", "docs")?.node("A")?)
        .await?;
    assert_eq!(record.map(|record| record.start.start), Some(first.clone()));
    // a second call mid-round hands out the round again
    let again = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(
        again.contains("for a round of its open comments"),
        "{again}"
    );
    assert!(again.contains(&fixup), "{again}");
    // the round: the general thread answered with no change, as Claude, then A done
    let client = hx.client()?;
    let mut out = Vec::new();
    reef::comment::resolve(
        &client,
        &a,
        general,
        reef::comment::Answering::Own,
        None,
        Some("It holds the numbers."),
        reef_api::Writer::Claude,
        &reef::cli::PlanPick::default(),
        &mut out,
    )
    .await?;
    let answered = thread_of(&hx, general).await?;
    assert!(!answered.is_open());
    assert_eq!(
        answered.comments.last().map(|comment| comment.author.by),
        Some(reef_api::Writer::Claude)
    );
    std::fs::write(a.join("a.txt"), "one\n2\n")?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    hx.status_used(&a, "A", "done").await?;
    // the fixup naming the line's thread resolves it when its post-commit captures it
    hooked(
        &a,
        &[
            "commit",
            "-qa",
            &format!("--fixup={first}"),
            "--trailer",
            &format!("Reef-Resolves: {on_line}"),
        ],
    )
    .await?;
    let resolved = thread_of(&hx, on_line).await?;
    assert!(!resolved.is_open(), "{resolved:?}");
    let by = resolved.resolved_by().expect("a change resolved it");
    assert_eq!(by.revision, 2);
    assert_eq!(
        by.commit.as_ref().map(|commit| commit.summary.as_str()),
        Some("fixup! Add a")
    );
    // squashed in, A is one commit again, holding the fix
    squashed(&a, &format!("{first}~1")).await?;
    let commits = git::run(&a, &["log", "--format=%s", &format!("{base}..HEAD")])?;
    assert_eq!(commits, "Add a");
    let rewritten = git::run(&a, &["rev-parse", "HEAD"])?;
    assert_ne!(rewritten, first);
    assert_eq!(git::run(&a, &["show", "HEAD:a.txt"])?, "one\n2");
    // the round's end seals its revision, which holds only the fix, and names B next
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(said.starts_with("reef: sealed `A` as revision 2"), "{said}");
    assert!(
        said.ends_with("`cli/docs/B` is next: `/clear`, then say `next`"),
        "{said}"
    );
    let node = PlanName::new("cli", "docs")?.node("A")?;
    let revisions = client.revisions(&node).await?;
    assert_eq!(revisions.len(), 2);
    assert!(!revisions[1].draft);
    assert_eq!(revisions[1].counts(), (1, 1));
    assert!(
        revisions[1].commits.is_empty(),
        "{:?}",
        revisions[1].commits
    );
    assert_eq!(
        revisions[0]
            .commits
            .iter()
            .map(|commit| commit.commit.as_str())
            .collect::<Vec<_>>(),
        [first.as_str()]
    );
    // the user reopens the line's thread, so A comes back for a second round, its commit found
    // again though the squash rewrote it
    let sealed = thread_of(&hx, on_line).await?;
    assert_eq!(sealed.outdated, Some(2), "its line was edited");
    let reopen = reef_api::MarkThread {
        state: reef_api::ThreadState::Open,
        read: sealed.version,
    };
    let path = reef_api::paths::thread_state(&PlanName::new("cli", "docs")?, on_line);
    let (_, marked): (_, reef_api::Marked) = hx.ax.client.put(&path, &reopen).await?;
    assert!(
        matches!(marked, reef_api::Marked::Marked { .. }),
        "{marked:?}"
    );
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(
        took.starts_with("`cli/docs/A` is done, but 1 of its comment threads wants an answer"),
        "{took}"
    );
    assert!(
        took.contains(&format!(
            "git commit --fixup={rewritten} --trailer 'Reef-Resolves: {on_line}'"
        )),
        "{took}"
    );
    // a second fixup, a change of its own, resolves it again
    std::fs::write(a.join("a.txt"), "1\n2\n")?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    hooked(
        &a,
        &[
            "commit",
            "-qa",
            &format!("--fixup={rewritten}"),
            "--date=2030-01-01T00:00:00",
            "--trailer",
            &format!("Reef-Resolves: {on_line}"),
        ],
    )
    .await?;
    let again = thread_of(&hx, on_line).await?;
    assert!(!again.is_open(), "{again:?}");
    assert_eq!(again.resolutions.len(), 2);
    squashed(&a, &format!("{rewritten}~1")).await?;
    assert_eq!(
        git::run(&a, &["log", "--format=%s", &format!("{base}..HEAD")])?,
        "Add a"
    );
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(said.starts_with("reef: sealed `A` as revision 3"), "{said}");
    // and with nothing left to answer, B is taken
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    Ok(())
}

/// A thread Claude answered last, with a question back, waits on the user rather than calling
/// for another round, and a round answered without a change keeps no empty revision; the user's
/// answer brings the node back for a round again
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_thread_claude_answered_last_waits_on_the_user() -> anyhow::Result<()> {
    let hx = Hx::new("waits", &["A", "B"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // A worked, done and sealed in a loop's worktree
    let pane = "claude:4242";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    committed(&a, "a.txt", "one\ntwo\n", "Add a").await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    hx.stopped_in(&a, Some(pane), false).await?;
    // a question on A's line takes A again for a round
    let asked = commented(&hx, "A", line_of(1, 1), "Is one right?").await?;
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(
        took.starts_with("`cli/docs/A` is done, but 1 of its"),
        "{took}"
    );
    // Claude asks back, as reef's reply tool does, and marks A done with no change
    let client = hx.client()?;
    let mut out = Vec::new();
    reef::comment::reply(
        &client,
        &a,
        asked,
        "Which one?",
        reef_api::Writer::Claude,
        &reef::cli::PlanPick::default(),
        &mut out,
    )
    .await?;
    let waiting = thread_of(&hx, asked).await?;
    assert!(waiting.is_open() && !waiting.wants_answer());
    hx.reef(&a, &["status", "A", "done"]).await?;
    hx.status_used(&a, "A", "done").await?;
    // its end keeps no empty revision, and B is next, not another round
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(!said.contains("sealed"), "{said}");
    assert!(
        said.ends_with("`cli/docs/B` is next: `/clear`, then say `next`"),
        "{said}"
    );
    let node = PlanName::new("cli", "docs")?.node("A")?;
    assert_eq!(client.revisions(&node).await?.len(), 1);
    let listed = hx.reef(&a, &["comment", "ls"]).await?;
    assert!(
        listed.contains(&format!("#{asked} on `cli/docs/A`, a.txt:1 in revision 1: open, waiting on the user's answer to Claude")),
        "{listed}"
    );
    assert!(
        listed.contains("    #2 by Claude, for tester:\n        Which one?"),
        "{listed}"
    );
    // the user's answer brings A back before B
    hx.reef(&a, &["comment", "reply", &asked.to_string(), "The first"])
        .await?;
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(
        took.starts_with("`cli/docs/A` is done, but 1 of its"),
        "{took}"
    );
    Ok(())
}

/// A round on a node whose commit a remote branch holds already never rewrites it: its fix is
/// a fixup of its own, left for a later squash
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pushed_nodes_round_leaves_its_fixup_unsquashed() -> anyhow::Result<()> {
    let hx = Hx::new("pushed", &["A", "B"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // A worked, done and sealed, then pushed, as a fetch would record it
    let pane = "claude:4242";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    let first = committed(&a, "a.txt", "one\ntwo\n", "Add a").await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    hx.stopped_in(&a, Some(pane), false).await?;
    git::run(&a, &["update-ref", "refs/remotes/origin/cli-a", &first])?;
    // a comment brings A back, its fix a fixup of the pushed commit with no rebase
    let asked = commented(&hx, "A", line_of(1, 2), "Two?").await?;
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(
        took.contains(
            "is on `origin/cli-a` already, so it isn't rewritten: commit everything the round \
             changed as a fixup of it"
        ),
        "{took}"
    );
    assert!(
        took.contains(&format!(
            "git commit --fixup={first} --trailer 'Reef-Resolves: {asked}'"
        )),
        "{took}"
    );
    assert!(!took.contains("GIT_SEQUENCE_EDITOR"), "{took}");
    Ok(())
}

/// A comment written in a review is hidden from Claude until the review is submitted: no round
/// of it, nothing in `reef comment ls`, no resolve by hand; once submitted, it comes back as a
/// round before anything else
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_review_is_hidden_from_the_loop_until_submitted() -> anyhow::Result<()> {
    let hx = Hx::new("reviews", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // A worked, done and sealed in a loop's worktree
    let pane = "claude:4242";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    committed(&a, "a.txt", "one\ntwo\n", "Add a").await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    hx.stopped_in(&a, Some(pane), false).await?;
    // the user writes a comment on A in a review, which stays pending
    let node = PlanName::new("cli", "docs")?.node("A")?;
    let new = reef_api::NewThread {
        target: line_of(1, 2),
        body: "Two should be a number".to_string(),
        by: reef_api::Writer::User,
        review: true,
    };
    let (_, commented): (_, reef_api::Commented) = hx
        .ax
        .client
        .post(&reef_api::paths::node_comments(&node), &new)
        .await?;
    let reef_api::Commented::Added { thread, .. } = commented else {
        anyhow::bail!("the review's comment wasn't kept: {commented:?}");
    };
    // so the loop takes B, Claude's listing shows nothing, and it can't be resolved by hand
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    assert!(!took.contains("comment thread"), "{took}");
    let listed = hx.reef(&a, &["comment", "ls"]).await?;
    assert_eq!(listed, "`cli/docs` has no open comment threads\n");
    let number = thread.number.to_string();
    let refused = hx
        .reef(&a, &["comment", "resolve", &number, "--node", "A"])
        .await
        .unwrap_err();
    assert!(
        refused.to_string().contains("has no comment thread"),
        "{refused:#}"
    );
    // B done, the review submitted: B's end names A's comments next, and A is taken again
    hx.reef(&a, &["status", "B", "done"]).await?;
    let review: Option<reef_api::Review> = hx
        .ax
        .client
        .get(&reef_api::paths::node_review(&node))
        .await?
        .1;
    let review = review.expect("A's review is open");
    let submit = reef_api::MarkReview {
        state: reef_api::ReviewState::Submitted,
        read: review.version,
    };
    let (_, reviewed): (_, reef_api::Reviewed) = hx
        .ax
        .client
        .put(&reef_api::paths::node_review(&node), &submit)
        .await?;
    assert!(
        matches!(reviewed, reef_api::Reviewed::Marked { .. }),
        "{reviewed:?}"
    );
    let said = told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert!(
        said.ends_with("`cli/docs/B` is done. `cli/docs/A`'s open comments come next: `/clear`, then say `next`"),
        "{said}"
    );
    let took = hx.reef(&a, &["loop", "take", "--pane", pane]).await?;
    assert!(
        took.starts_with("`cli/docs/A` is done, but 1 of its comment threads wants an answer"),
        "{took}"
    );
    assert!(took.contains("Two should be a number"), "{took}");
    Ok(())
}

/// Comments on a node of `cli/docs` in its review, as the app does, returning the thread's
/// number: it stays pending until the review is submitted
///
/// # Arguments
///
/// * `hx` - The case
/// * `id` - The node's id
/// * `body` - Its first comment, on the node as a whole
async fn reviewed(hx: &Hx, id: &str, body: &str) -> anyhow::Result<u32> {
    // a thread written by the user in the node's review, through the JSON API
    let node = PlanName::new("cli", "docs")?.node(id)?;
    let new = reef_api::NewThread {
        target: reef_api::Target::Node,
        body: body.to_string(),
        by: reef_api::Writer::User,
        review: true,
    };
    let path = reef_api::paths::node_comments(&node);
    let (_, commented): (_, reef_api::Commented) = hx.ax.client.post(&path, &new).await?;
    match commented {
        reef_api::Commented::Added { thread, .. } => Ok(thread.number),
        other => panic!("a review's thread on `{node}` wasn't kept: {other:?}"),
    }
}

/// Submits a node's open review in `cli/docs`, as the app's *Submit review* does, publishing
/// its comments at once
///
/// # Arguments
///
/// * `hx` - The case
/// * `id` - The node's id
async fn submitted(hx: &Hx, id: &str) -> anyhow::Result<()> {
    // the review as it stands, then submitted over the version read
    let node = PlanName::new("cli", "docs")?.node(id)?;
    let path = reef_api::paths::node_review(&node);
    let (_, review): (_, Option<reef_api::Review>) = hx.ax.client.get(&path).await?;
    let review = review.expect("the node's review is open");
    let submit = reef_api::MarkReview {
        state: reef_api::ReviewState::Submitted,
        read: review.version,
    };
    let (_, reviewed): (_, reef_api::Reviewed) = hx.ax.client.put(&path, &submit).await?;
    assert!(
        matches!(reviewed, reef_api::Reviewed::Marked { .. }),
        "{reviewed:?}"
    );
    Ok(())
}

/// The paths a node's revisions hold, each revision's in order, with whether it is sealed and
/// its added and removed lines
///
/// # Arguments
///
/// * `hx` - The case
/// * `id` - The node's id in `cli/docs`
async fn held(hx: &Hx, id: &str) -> anyhow::Result<Vec<(bool, Vec<String>, (u32, u32))>> {
    let node = PlanName::new("cli", "docs")?.node(id)?;
    let revisions = hx.client()?.revisions(&node).await?;
    Ok(revisions
        .iter()
        .map(|revision| {
            let paths = revision
                .files
                .iter()
                .map(|file| file.path().to_string())
                .collect();
            (!revision.draft, paths, revision.counts())
        })
        .collect())
}

/// The loop end to end, as C44 ran it live in zellij: three queued nodes taken in the queue's
/// order in one pane, each handed out with the steps that finish it. A comment left on the
/// first while it is planned comes back as a round of it before the second, and that node's
/// file, which its first pass left untracked, comes into the round's revision rather than its
/// start. A review of the second is hidden until it is submitted mid-node, and a pause made
/// mid-node stops the loop once the node is done, clearing nothing; a start then moves it on to
/// that node's round, squashed into its commit, then the third. Each node's end is acted on once,
/// starting one injector while another node is next, and each node's revisions hold only its own
/// file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn three_queued_nodes_run_end_to_end() -> anyhow::Result<()> {
    let hx = Hx::new("end-to-end", &["A", "B", "C"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let base = git::run(&hx.repo, &["rev-parse", "HEAD"])?;
    // the user's queue, out of plan order
    for id in ["C", "A", "B"] {
        hx.reef(&hx.repo, &["queue", "add", id]).await?;
    }
    // a loop started in its session's own zellij pane, in a worktree of its own
    let pane = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    let (said, spawned) = hx.started_by(&a, pane, "s1", 4242).await?;
    assert!(said.starts_with("started a loop in zellij"), "{said}");
    assert!(said.contains("`cli/docs/C` is first"), "{said}");
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            pane.parse()?,
            "s1".to_string(),
            4242,
            None,
            None
        )]
    );
    // C, the queue's first, is taken first, with the steps that finish it for its plan
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.starts_with("Took `cli/docs/C`"), "{took}");
    assert!(
        took.contains("End your plan with the steps that finish it"),
        "{took}"
    );
    assert!(
        took.contains(&reef::task::finish_steps(
            &"cli/docs/C".parse()?,
            &[],
            reef_api::WorkMode::Plan
        )),
        "{took}"
    );
    // the user comments on C while it is planned, so C handed out again mid-node has Claude
    // reply in the thread before the commit naming it
    let general = commented(&hx, "C", reef_api::Target::Node, "Give c.txt a second line").await?;
    let (again, _) = hx.taken_in(&a, pane).await?;
    assert!(
        again.starts_with("`cli/docs/C` is still this loop's"),
        "{again}"
    );
    assert!(
        again.contains(&reef::task::finish_steps(
            &"cli/docs/C".parse()?,
            &[general],
            reef_api::WorkMode::Plan
        )),
        "{again}"
    );
    assert!(
        again.contains(&format!(
            "2. Answer its open comment thread #{general}. Before committing, reply in each \
             thread you answer with a change"
        )),
        "{again}"
    );
    // its first pass leaves c.txt untracked
    std::fs::write(a.join("c.txt"), "c\n")?;
    hx.reef(&a, &["status", "C", "done"]).await?;
    hx.status_used(&a, "C", "done").await?;
    // so C's end seals nothing, and names its comments next, starting one injector
    let (said, spawned) = hx
        .stopped_by(&a, Some(pane), false, Some(4242), false)
        .await?;
    let said = told(&said);
    assert!(
        said.starts_with("reef: sealed `C` as revision 1, 0 files"),
        "{said}"
    );
    assert!(
        said.ends_with(
            "\nreef: `cli/docs/C` is done, and its open comments come next: reef clears the \
             context and asks for them once Claude is idle and the input box is empty"
        ),
        "{said}"
    );
    let clear = |session: &str, after: &str| -> anyhow::Result<reef::clear::Clear> {
        Ok(reef::clear::Clear::waiting(
            pane.parse()?,
            session.to_string(),
            4242,
            Some(after.parse()?),
            Some(after.parse()?),
        ))
    };
    assert_eq!(spawned, vec![clear("s1", "cli/docs/C")?]);
    // the clear holds C again for the session, for the round, says so and names it for the
    // round, and next_task takes C again before A
    let (context, title) = started(&hx.cleared_in(pane, "s2").await?);
    assert!(
        context.contains(
            "`cli/docs/C` is done, and it holds it again for this session, for a round of its \
             open comments, next."
        ),
        "{context}"
    );
    assert_eq!(title.as_deref(), Some("C Some work (comments)"));
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(
        took.starts_with("`cli/docs/C` is done, but 1 of its comment threads wants an answer"),
        "{took}"
    );
    assert!(!took.contains("cli/docs/A"), "{took}");
    assert!(took.contains("as a commit of its own"), "{took}");
    // which each prompt names the session for, marked as a round of its comments
    assert_eq!(
        hx.prompted_in(pane, None).await?.as_deref(),
        Some("C Some work (comments)")
    );
    // the round commits c.txt, naming the thread, which its post-commit resolves
    std::fs::write(a.join("c.txt"), "c\nC\n")?;
    hx.reef(&a, &["status", "C", "done"]).await?;
    hx.status_used(&a, "C", "done").await?;
    hooked(&a, &["add", "c.txt"]).await?;
    let trailer = format!("Reef-Resolves: {general}");
    hooked(&a, &["commit", "-q", "-m", "Add c", "--trailer", &trailer]).await?;
    assert!(!thread_of(&hx, general).await?.is_open());
    // the round's end seals c.txt whole, left out of the round's start, and names A next
    let (said, spawned) = hx.stopped_as(&a, pane, "s2", 4242).await?;
    let said = told(&said);
    assert!(
        said.starts_with("reef: sealed `C` as revision 2, 1 file +2 -0"),
        "{said}"
    );
    assert!(
        said.ends_with(
            "\nreef: `cli/docs/C` is done. `cli/docs/A` is next: reef clears the context and \
             asks for it once Claude is idle and the input box is empty"
        ),
        "{said}"
    );
    assert_eq!(spawned, vec![clear("s2", "cli/docs/C")?]);
    // the clear holds A for the session, and names it for A
    let (context, title) = started(&hx.cleared_in(pane, "s3").await?);
    assert!(
        context.contains("`cli/docs/C` is done, and it holds `cli/docs/A` for this session"),
        "{context}"
    );
    assert_eq!(title.as_deref(), Some("A Some work"));
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    // mid-node, the user writes a review of A, which Claude can't see, pauses the loop, and
    // submits the review
    let review = reviewed(&hx, "A", "End the greeting with `!`").await?;
    let listed = hx.reef(&a, &["comment", "ls"]).await?;
    assert_eq!(listed, "`cli/docs` has no open comment threads\n");
    let paused = hx.reef(&a, &["loop", "pause", "--pane", pane]).await?;
    assert!(
        paused.ends_with("it stops once `cli/docs/A` is done\n"),
        "{paused}"
    );
    submitted(&hx, "A").await?;
    let listed = hx.reef(&a, &["comment", "ls"]).await?;
    assert!(
        listed.contains(&format!(
            "#{review} on `cli/docs/A`, the node as a whole: open"
        )),
        "{listed}"
    );
    // A committed and done: the loop stops there, clearing nothing, and says so once
    let first_a = committed(&a, "a.txt", "hello\n", "Add a").await?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    hx.status_used(&a, "A", "done").await?;
    let (said, spawned) = hx.stopped_as(&a, pane, "s3", 4242).await?;
    let said = told(&said);
    assert!(
        said.starts_with("reef: sealed `A` as revision 1, 1 file +1 -0"),
        "{said}"
    );
    assert!(
        said.ends_with(
            "\nreef: `cli/docs/A` is done, and the loop is paused: `! reef start` moves on \
             to the next node"
        ),
        "{said}"
    );
    assert!(spawned.is_empty(), "{spawned:?}");
    let (said, spawned) = hx
        .stopped_by(&a, Some(pane), true, Some(4242), false)
        .await?;
    assert_eq!((said.as_str(), spawned.len()), ("", 0));
    // a start in the pane moves it on to A's round, starting one injector
    let (said, spawned) = hx.started_by(&a, pane, "s3", 4242).await?;
    assert!(
        said.ends_with(
            "\n`cli/docs/A` is done, and its open comments come next: reef clears the context \
             and asks for them once Claude is idle and the input box is empty\n"
        ),
        "{said}"
    );
    assert_eq!(spawned, vec![clear("s3", "cli/docs/A")?]);
    hx.cleared_in(pane, "s4").await?;
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(
        took.starts_with("`cli/docs/A` is done, but 1 of its comment threads wants an answer"),
        "{took}"
    );
    assert!(took.contains("End the greeting with `!`"), "{took}");
    let fixup = format!("git commit --fixup={first_a} --trailer 'Reef-Resolves: {review}'");
    assert!(took.contains(&fixup), "{took}");
    // A's round: a fixup that resolves the review's thread, squashed into A's commit
    std::fs::write(a.join("a.txt"), "hello!\n")?;
    hx.reef(&a, &["status", "A", "done"]).await?;
    hx.status_used(&a, "A", "done").await?;
    let trailer = format!("Reef-Resolves: {review}");
    hooked(
        &a,
        &[
            "commit",
            "-qa",
            &format!("--fixup={first_a}"),
            "--trailer",
            &trailer,
        ],
    )
    .await?;
    assert!(!thread_of(&hx, review).await?.is_open());
    squashed(&a, &format!("{first_a}~1")).await?;
    let (said, spawned) = hx.stopped_as(&a, pane, "s4", 4242).await?;
    let said = told(&said);
    assert!(
        said.starts_with("reef: sealed `A` as revision 2, 1 file +1 -1"),
        "{said}"
    );
    assert!(
        said.ends_with(
            "`cli/docs/A` is done. `cli/docs/B` is next: reef clears the context and \
             asks for it once Claude is idle and the input box is empty"
        ),
        "{said}"
    );
    assert_eq!(spawned, vec![clear("s4", "cli/docs/A")?]);
    // B, the queue's last, then nothing queued is ready, so the pane waits for a node
    hx.cleared_in(pane, "s5").await?;
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    committed(&a, "b.txt", "red\n", "Add b").await?;
    hx.reef(&a, &["status", "B", "done"]).await?;
    hx.status_used(&a, "B", "done").await?;
    let (said, spawned) = hx.stopped_as(&a, pane, "s5", 4242).await?;
    let said = told(&said);
    assert!(
        said.ends_with(
            "reef: `cli/docs/B` is done, and nothing queued is ready to take: reef takes the \
             next node queued once Claude is idle and the input box is empty"
        ),
        "{said}"
    );
    assert_eq!(
        spawned,
        vec![reef::clear::Clear::waiting(
            pane.parse()?,
            "s5".to_string(),
            4242,
            Some("cli/docs/B".parse()?),
            Some("cli/docs/B".parse()?),
        )]
    );
    // each node is one commit, its round's fix squashed in where it had one
    let commits = git::run(&a, &["log", "--format=%s", &format!("{base}..HEAD")])?;
    assert_eq!(commits, "Add b\nAdd a\nAdd c");
    assert_eq!(git::run(&a, &["show", "HEAD~1:a.txt"])?, "hello!");
    // and each node's sealed revisions hold only its own file
    let file = |path: &str| vec![path.to_string()];
    assert_eq!(
        held(&hx, "C").await?,
        vec![(true, Vec::new(), (0, 0)), (true, file("c.txt"), (2, 0))]
    );
    assert_eq!(
        held(&hx, "A").await?,
        vec![(true, file("a.txt"), (1, 0)), (true, file("a.txt"), (1, 1))]
    );
    assert_eq!(held(&hx, "B").await?, vec![(true, file("b.txt"), (1, 0))]);
    Ok(())
}

/// One line of a session's transcript, as Claude Code writes it: a call or a result, at a time
///
/// # Arguments
///
/// * `second` - The second of 2026-11-23T17:00 it was written at
/// * `block` - The call or result
/// * `record` - Claude Code's own record of a result, if it kept one
fn said(second: u32, block: serde_json::Value, record: Option<serde_json::Value>) -> String {
    // a call is the assistant's, a result the user's
    let kind = match block["type"].as_str() {
        Some("tool_use") => "assistant",
        _ => "user",
    };
    let mut line = serde_json::json!({
        "type": kind,
        "sessionId": "s1",
        "timestamp": format!("2026-11-23T17:00:{second:02}.000Z"),
        "message": { "role": kind, "content": [block] },
    });
    if let Some(record) = record {
        line["toolUseResult"] = record;
    }
    line.to_string()
}

/// A session's plans and questions are kept with the nodes its next_task took, read from its
/// transcript at each turn's end and at the session's, each once, an answer read later filling
/// its question in; a plan approved with a clear is read as approved from the session the clear
/// starts, and stays so; one asked before any next_task goes, at a turn's end, to the node its
/// checkout was started on
#[tokio::test]
async fn a_sessions_decisions_are_kept_with_its_nodes() -> anyhow::Result<()> {
    use reef_api::{DecisionKind, Outcome, Via};
    use serde_json::json;
    let hx = Hx::new("decisions", &["A", "B"]).await?;
    let client = hx.client()?;
    let (a, b): (reef_model::NodeName, reef_model::NodeName) =
        ("cli/docs/A".parse()?, "cli/docs/B".parse()?);
    let question = json!({"questions": [{
        "question": "Which greeting?", "header": "Greeting", "multiSelect": false,
        "options": [{"label": "Hello", "description": ""}, {"label": "Hi", "description": ""}],
    }]});
    let terminal_no = "The user doesn't want to proceed with this tool use. The tool use was \
                       rejected. To tell you how to proceed, the user said:\nName the test.";
    // a turn: A taken, its question answered, a plan rejected in the terminal, the next approved,
    // then B taken and its question asked, each line written twice as Claude Code does
    let mut lines = vec![
        said(
            1,
            json!({"type": "tool_use", "id": "n1", "name": "mcp__reef__next_task", "input": {}}),
            None,
        ),
        said(
            2,
            json!({"type": "tool_result", "tool_use_id": "n1", "content": [{"type": "text", "text": "Took `cli/docs/A` for the loop in tmux pane %3."}]}),
            None,
        ),
        said(
            3,
            json!({"type": "tool_use", "id": "q1", "name": "AskUserQuestion", "input": question}),
            None,
        ),
        said(
            5,
            json!({"type": "tool_result", "tool_use_id": "q1", "content": "Your questions have been answered: \"Which greeting?\"=\"Hi\"."}),
            Some(json!({"answers": {"Which greeting?": "Hi"}})),
        ),
        said(
            6,
            json!({"type": "tool_use", "id": "p1", "name": "ExitPlanMode", "input": {"plan": "# Plan\n\nWrite it."}}),
            None,
        ),
        said(
            9,
            json!({"type": "tool_result", "tool_use_id": "p1", "content": terminal_no, "is_error": true}),
            None,
        ),
        said(
            10,
            json!({"type": "tool_use", "id": "p2", "name": "ExitPlanMode", "input": {"plan": "# Plan\n\nWrite it, tested."}}),
            None,
        ),
        said(
            12,
            json!({"type": "tool_result", "tool_use_id": "p2", "content": "User has approved your plan."}),
            None,
        ),
        said(
            20,
            json!({"type": "tool_use", "id": "n2", "name": "mcp__reef__next_task", "input": {}}),
            None,
        ),
        said(
            21,
            json!({"type": "tool_result", "tool_use_id": "n2", "content": [{"type": "text", "text": "Took `cli/docs/B` for the loop in tmux pane %3."}]}),
            None,
        ),
        said(
            22,
            json!({"type": "tool_use", "id": "q2", "name": "AskUserQuestion", "input": question}),
            None,
        ),
    ];
    lines.extend(lines.clone());
    let transcript = hx.ax.dir.join("s1.jsonl");
    std::fs::write(&transcript, lines.join("\n") + "\n")?;
    let input =
        json!({ "session_id": "s1", "cwd": hx.repo, "transcript_path": transcript }).to_string();
    // the turn's end keeps them, in a terminal
    let mut out = Vec::new();
    reef::hook::stop(&client, &hx.repo, &input, None, None, |_| Ok(()), &mut out).await?;
    let kept = client.decisions(&a).await?;
    assert_eq!(kept.len(), 3, "{kept:#?}");
    assert!(
        kept.iter()
            .all(|decision| decision.decided.via == Via::Terminal)
    );
    assert_eq!(
        kept.iter()
            .map(|decision| decision.number)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let answers =
        std::collections::BTreeMap::from([("Which greeting?".to_string(), "Hi".to_string())]);
    assert_eq!(
        kept[0].decided.outcome,
        Some(Outcome::Answered {
            answers: answers.clone()
        })
    );
    assert_eq!(
        kept[1].decided.outcome,
        Some(Outcome::Rejected {
            feedback: "Name the test.".to_string()
        })
    );
    assert!(
        matches!(&kept[2].decided.kind, DecisionKind::Plan { html, .. } if html.contains("<h1"))
    );
    assert_eq!(kept[2].decided.outcome, Some(Outcome::Approved));
    let pending = client.decisions(&b).await?;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].decided.outcome, None);
    // the session's end, B's question answered since: nothing twice, and B's filled in
    let answer = said(
        30,
        json!({"type": "tool_result", "tool_use_id": "q2", "content": "Your questions have been answered: \"Which greeting?\"=\"Hello\"."}),
        None,
    );
    std::fs::write(&transcript, lines.join("\n") + "\n" + &answer + "\n")?;
    reef::hook::session_end(&client, &hx.repo, &input, None, &mut out).await?;
    assert_eq!(client.decisions(&a).await?, kept, "A's are as they were");
    let answered = client.decisions(&b).await?;
    assert_eq!((answered.len(), answered[0].version), (1, 2));
    let hello =
        std::collections::BTreeMap::from([("Which greeting?".to_string(), "Hello".to_string())]);
    assert_eq!(
        answered[0].decided.outcome,
        Some(Outcome::Answered { answers: hello })
    );
    assert_eq!(
        answered[0].decided.answered_at,
        Some(answered[0].decided.asked_at + 8000)
    );
    // a plan approved with a clear: refused with no words in the planning session, whose end
    // keeps that, then approved as that call's in the session the clear starts, on A, which the
    // checkout was started on
    hx.reef(&hx.repo, &["start", "A"]).await?;
    let planning = [
        said(
            50,
            json!({"type": "tool_use", "id": "n3", "name": "mcp__reef__next_task", "input": {}}),
            None,
        ),
        said(
            51,
            json!({"type": "tool_result", "tool_use_id": "n3", "content": "`cli/docs/A` is still this loop's, in progress: carry on with it."}),
            None,
        ),
        said(
            52,
            json!({"type": "tool_use", "id": "p4", "name": "ExitPlanMode", "input": {"plan": "# Plan\n\nIn capitals."}}),
            None,
        ),
        said(
            55,
            json!({"type": "tool_result", "tool_use_id": "p4", "is_error": true, "content": "The user doesn't want to proceed with this tool use. STOP what you are doing."}),
            Some(json!("User rejected tool use")),
        ),
    ];
    let planned = hx.ax.dir.join("s3.jsonl");
    std::fs::write(&planned, planning.join("\n") + "\n")?;
    let ended = json!({ "cwd": hx.repo, "transcript_path": planned }).to_string();
    reef::hook::session_end(&client, &hx.repo, &ended, None, &mut out).await?;
    let refused = client.decisions(&a).await?;
    assert_eq!(refused.len(), 4);
    assert_eq!(
        refused[3].decided.outcome,
        Some(Outcome::Rejected {
            feedback: String::new()
        })
    );
    let carried = [
        json!({"type": "user", "timestamp": "2026-11-23T17:00:56.000Z", "message": {"role": "user", "content": "Implement the following plan:\n\n# Plan"}, "planContent": "# Plan\n\nIn capitals."}).to_string(),
        json!({"type": "data-flow-records", "sessionId": "s4", "records": [{"tool_name": "ExitPlanMode", "tool_use_id": "p4"}]}).to_string(),
    ];
    let cleared = hx.ax.dir.join("s4.jsonl");
    std::fs::write(&cleared, carried.join("\n") + "\n")?;
    let stopped =
        json!({ "session_id": "s4", "cwd": hx.repo, "transcript_path": cleared }).to_string();
    reef::hook::stop(
        &client,
        &hx.repo,
        &stopped,
        None,
        None,
        |_| Ok(()),
        &mut out,
    )
    .await?;
    // the approval stands, however often the planning session is read again
    reef::hook::session_end(&client, &hx.repo, &ended, None, &mut out).await?;
    let approved = client.decisions(&a).await?;
    assert_eq!(approved.len(), 4, "{approved:#?}");
    assert_eq!(approved[3].decided.outcome, Some(Outcome::Approved));
    assert_eq!(approved[3].decided.session, "s1");
    // a session that asks before any next_task: its end places nothing, since its pane's loop may
    // have moved on, and its Stop places it on the node its checkout is on, B, via a runner's app
    hx.reef(&hx.repo, &["start", "B"]).await?;
    let early = [
        said(
            40,
            json!({"type": "tool_use", "id": "p3", "name": "ExitPlanMode", "input": {"plan": "# B's plan"}}),
            None,
        ),
        said(
            41,
            json!({"type": "tool_result", "tool_use_id": "p3", "content": "User has approved your plan."}),
            None,
        ),
    ];
    let second = hx.ax.dir.join("s2.jsonl");
    std::fs::write(&second, early.join("\n") + "\n")?;
    let input = json!({ "cwd": hx.repo, "transcript_path": second }).to_string();
    let runner: reef_api::Pane = "reef:k3x9-4242".parse()?;
    reef::hook::session_end(&client, &hx.repo, &input, Some(&runner), &mut out).await?;
    assert_eq!(client.decisions(&b).await?.len(), 1);
    reef::hook::stop(
        &client,
        &hx.repo,
        &input,
        Some(&runner),
        None,
        |_| Ok(()),
        &mut out,
    )
    .await?;
    let on_b = client.decisions(&b).await?;
    assert_eq!(on_b.len(), 2, "{on_b:#?}");
    assert_eq!((on_b[1].number, on_b[1].decided.via), (2, Via::App));
    Ok(())
}

/// A commit is captured into the node of the plan its checkout's branch follows: a checkout
/// moved to another plan's branch drafts nothing into the node it last started for the plan
/// before
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_commit_is_captured_in_the_plan_its_branch_follows() -> anyhow::Result<()> {
    // `docs`, following `d1`, holds A, and `side`, following `b2`, holds S
    let hx = Hx::new("branch-plans", &["A"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    hooked(&hx.repo, &["branch", "d1"]).await?;
    hooked(&hx.repo, &["branch", "b2"]).await?;
    hx.reef(&hx.repo, &["plan", "branch", "docs", "d1"]).await?;
    hx.reef(&hx.repo, &["plan", "new", "side", "--branch", "b2"])
        .await?;
    let file = hx.ax.dir.join("S.yml");
    std::fs::write(&file, work("S"))?;
    let file = file.to_str().expect("the case's dir is utf-8");
    hx.reef(&hx.repo, &["node", "put", file, "--plan", "side"])
        .await?;
    // S worked in a linked worktree on `b2`, and its commit drafted into it
    let w = hx.ax.dir.join("cli-w");
    let w_path = w.to_str().expect("a utf-8 path");
    hooked(&hx.repo, &["worktree", "add", "-q", w_path, "b2"]).await?;
    let w = w.canonicalize()?;
    hx.reef(&w, &["start", "S"]).await?;
    committed(&w, "s.txt", "S's\n", "S one").await?;
    let (_, said) = hx.logged()?.pop().expect("S's commit ran post-commit");
    assert!(
        said.starts_with("reef: drafted `S` as revision 1"),
        "{said}"
    );
    // the worktree moved to `d1`, whose plan has no node started there, drafts nothing
    hooked(&w, &["checkout", "-q", "d1"]).await?;
    committed(&w, "d.txt", "d1's\n", "on d1").await?;
    let (_, said) = hx
        .logged()?
        .pop()
        .expect("the commit on d1 ran post-commit");
    assert!(!said.contains("`S`"), "{said}");
    let node = PlanName::new("cli", "side")?.node("S")?;
    let revisions = hx.client()?.revisions(&node).await?;
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0].files.len(), 1, "{:?}", revisions[0].files);
    Ok(())
}

/// What Claude Code hands PreToolUse and PermissionRequest for a tool, as Claude Code 2.1.332
/// hands it
///
/// # Arguments
///
/// * `cwd` - The session's working directory
/// * `event` - The hook's event
/// * `tool` - The tool asked for
/// * `mode` - The session's permission mode, if Claude Code names one
fn tool_input(cwd: &Path, event: &str, tool: &str, mode: Option<&str>) -> String {
    let mut input = serde_json::json!({
        "session_id": "s1",
        "transcript_path": "/dev/null",
        "cwd": cwd,
        "hook_event_name": event,
        "tool_name": tool,
        "tool_input": {},
        "tool_use_id": "toolu_1",
    });
    // a mode only where Claude Code named one
    if let Some(mode) = mode {
        input["permission_mode"] = mode.into();
    }
    input.to_string()
}

/// The decision PreToolUse printed and its reason, or `None` where it printed nothing
///
/// # Arguments
///
/// * `said` - What it printed
fn decided(said: &str) -> Option<(String, String)> {
    // nothing printed lets the tool by
    if said.trim().is_empty() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(said)
        .unwrap_or_else(|error| panic!("PreToolUse printed no JSON ({error}): {said}"));
    let output = &value["hookSpecificOutput"];
    assert_eq!(output["hookEventName"], "PreToolUse", "{said}");
    let decision = output["permissionDecision"].as_str().unwrap_or_default();
    let reason = output["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default();
    Some((decision.to_string(), reason.to_string()))
}

/// Whether PreToolUse refused a write for a node, naming it
///
/// # Arguments
///
/// * `said` - What it printed
/// * `node` - The node's full name
fn refused_for(said: &str, node: &str) -> bool {
    decided(said).is_some_and(|(decision, reason)| {
        decision == "deny" && reason.contains(&format!("holds `{node}`"))
    })
}

/// Whether PreToolUse asked for next_task, to put the session in plan mode for a node
///
/// # Arguments
///
/// * `said` - What it printed
/// * `node` - The node's full name
fn asked_to_plan(said: &str, node: &str) -> bool {
    decided(said).is_some_and(|(decision, reason)| {
        decision == "ask" && reason.contains(&format!("to plan `{node}`"))
    })
}

/// A loop's node's writes wait for its plan: next_task is asked for, then allowed in plan mode,
/// while it would hand out a node with no plan put up for approval; once it is handed out, its
/// writes are refused outside plan mode, by Bash, an edit or one of reef's tools that writes,
/// until ExitPlanMode in plan mode marks its plan, after which nothing is asked again, as after
/// an approval's clear. Reads, plan mode, a mode not named, a pane with no loop and a loop
/// between nodes hold nothing back; a round is planned again, and a node held but not handed out
/// yet holds nothing back until next_task hands it out
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unplanned_node_holds_writes_back() -> anyhow::Result<()> {
    let hx = Hx::new("plans", &["A", "B"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let pane = "claude:4242";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    // before A is taken, next_task is asked for, to plan A, and allowed in plan mode
    let take = "mcp__reef__next_task";
    let said = hx.tool_asked(&a, pane, take, Some("auto")).await?;
    assert!(asked_to_plan(&said, "cli/docs/A"), "{said}");
    let allowed = hx.permission_asked(&a, pane, take, "auto").await?;
    let allowed: serde_json::Value = serde_json::from_str(&allowed)?;
    assert_eq!(
        allowed,
        serde_json::json!({
            "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": {
                    "behavior": "allow",
                    "updatedPermissions": [
                        { "type": "setMode", "mode": "plan", "destination": "session" }
                    ],
                },
            }
        })
    );
    // but nothing is held back while the loop holds nothing
    assert_eq!(hx.tool_asked(&a, pane, "Write", Some("auto")).await?, "");
    // once next_task hands A out, A's writes are refused outside plan mode, whatever writes
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(
        took.starts_with(
            "Took `cli/docs/A` for the loop in Claude Code process 4242. Plan it now in plan mode"
        ),
        "{took}"
    );
    for (tool, mode) in [
        ("Write", "auto"),
        ("Edit", "acceptEdits"),
        ("Bash", "default"),
        ("NotebookEdit", "bypassPermissions"),
        ("mcp__reef__status", "auto"),
        ("mcp__reef__put", "auto"),
    ] {
        let said = hx.tool_asked(&a, pane, tool, Some(mode)).await?;
        assert!(refused_for(&said, "cli/docs/A"), "{tool} in {mode}: {said}");
    }
    // reads, plan mode, a mode not named and a pane with no loop hold nothing back
    for (tool, mode, on) in [
        ("Read", Some("auto"), pane),
        ("mcp__reef__get", Some("auto"), pane),
        ("mcp__reef__comments", Some("auto"), pane),
        ("Write", Some("plan"), pane),
        ("Bash", None, pane),
        ("Write", Some("auto"), "claude:5151"),
        (take, Some("auto"), "claude:5151"),
    ] {
        let said = hx.tool_asked(&a, on, tool, mode).await?;
        assert_eq!(said, "", "{tool} in {mode:?} in {on}");
    }
    // next_task called again before A is planned is still asked for, and allowed in plan mode
    let said = hx.tool_asked(&a, pane, take, Some("auto")).await?;
    assert!(asked_to_plan(&said, "cli/docs/A"), "{said}");
    assert_ne!(hx.permission_asked(&a, pane, take, "default").await?, "");
    // ExitPlanMode outside plan mode marks nothing
    assert_eq!(
        hx.tool_asked(&a, pane, "ExitPlanMode", Some("auto"))
            .await?,
        ""
    );
    let said = hx.tool_asked(&a, pane, "Write", Some("auto")).await?;
    assert!(refused_for(&said, "cli/docs/A"), "{said}");
    // in plan mode it marks A's plan, after which A's writes go through, and next_task isn't
    // asked for again, as after an approval's clear
    assert_eq!(
        hx.tool_asked(&a, pane, "ExitPlanMode", Some("plan"))
            .await?,
        ""
    );
    for tool in ["Write", "Bash", "mcp__reef__status", take] {
        assert_eq!(
            hx.tool_asked(&a, pane, tool, Some("auto")).await?,
            "",
            "{tool}"
        );
    }
    assert_eq!(hx.permission_asked(&a, pane, take, "auto").await?, "");
    // A done and its end acted on, next_task is asked for, to plan B, the queue's next
    hx.reef(&a, &["status", "A", "done"]).await?;
    told(&hx.stopped_in(&a, Some(pane), false).await?);
    let said = hx.tool_asked(&a, pane, take, Some("auto")).await?;
    assert!(asked_to_plan(&said, "cli/docs/B"), "{said}");
    // a comment on A brings A back as a round, which is planned again
    commented(&hx, "A", reef_api::Target::Node, "Why a.txt?").await?;
    let said = hx.tool_asked(&a, pane, take, Some("auto")).await?;
    assert!(asked_to_plan(&said, "cli/docs/A"), "{said}");
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(
        took.starts_with("`cli/docs/A` is done, but 1 of its comment threads wants"),
        "{took}"
    );
    let said = hx.tool_asked(&a, pane, "Edit", Some("auto")).await?;
    assert!(refused_for(&said, "cli/docs/A"), "{said}");
    assert_eq!(
        hx.tool_asked(&a, pane, "ExitPlanMode", Some("plan"))
            .await?,
        ""
    );
    assert_eq!(hx.tool_asked(&a, pane, "Edit", Some("auto")).await?, "");
    // the round done, a take holds B at once, as the waiter does: B isn't handed out yet, so
    // nothing is held back, but next_task is asked for, to plan it
    hx.reef(&a, &["status", "A", "done"]).await?;
    told(&hx.stopped_in(&a, Some(pane), false).await?);
    hx.taken_by(&a, pane, "s2", 4242, "B").await?;
    assert_eq!(hx.tool_asked(&a, pane, "Write", Some("auto")).await?, "");
    let said = hx.tool_asked(&a, pane, take, Some("auto")).await?;
    assert!(asked_to_plan(&said, "cli/docs/B"), "{said}");
    // handed out, it is held back until its own plan goes up
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
    let said = hx.tool_asked(&a, pane, "Write", Some("auto")).await?;
    assert!(refused_for(&said, "cli/docs/B"), "{said}");
    // and once its end is acted on, the loop between nodes holds nothing back, planned or not
    hx.reef(&a, &["status", "B", "done"]).await?;
    told(&hx.stopped_in(&a, Some(pane), false).await?);
    assert_eq!(hx.tool_asked(&a, pane, "Write", Some("auto")).await?, "");
    Ok(())
}

/// Whether PreToolUse asked for next_task, to put the session in auto mode for a node
///
/// # Arguments
///
/// * `said` - What it printed
/// * `node` - The node's full name
fn asked_to_work_in_auto(said: &str, node: &str) -> bool {
    decided(said).is_some_and(|(decision, reason)| {
        decision == "ask" && reason.contains(&format!("in auto mode to work `{node}`"))
    })
}

/// What PermissionRequest prints to allow next_task, putting the session in a mode
///
/// # Arguments
///
/// * `mode` - The mode, as Claude Code names it
fn allowed_in(mode: &str) -> serde_json::Value {
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": {
                "behavior": "allow",
                "updatedPermissions": [
                    { "type": "setMode", "mode": mode, "destination": "session" }
                ],
            },
        }
    })
}

/// A node whose user prefers auto mode is worked in it: next_task is asked for outside auto mode
/// and allowed in it, its reply and steps ask for no plan, and none of its writes wait for one.
/// A preference changed while it is worked leaves it in auto mode, and the next node is planned
/// in plan mode, as C134 makes sure of
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_auto_node_is_worked_in_auto_mode() -> anyhow::Result<()> {
    let hx = Hx::new("auto", &["A", "B"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    let pane = "claude:4343";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.reef(&a, &["loop", "start", "--pane", pane]).await?;
    // the case's user prefers auto mode for the plan the checkout picks
    let set = hx
        .reef(&a, &["preference", "set", "mode", "auto", "--plan"])
        .await?;
    assert_eq!(set.trim(), "`mode` is `auto` for cli/docs");
    // so next_task is asked for outside auto mode, to work A in it, and allowed in auto mode
    let take = "mcp__reef__next_task";
    for mode in ["default", "plan", "acceptEdits"] {
        let said = hx.tool_asked(&a, pane, take, Some(mode)).await?;
        assert!(asked_to_work_in_auto(&said, "cli/docs/A"), "{mode}: {said}");
    }
    let allowed = hx.permission_asked(&a, pane, take, "default").await?;
    let allowed: serde_json::Value = serde_json::from_str(&allowed)?;
    assert_eq!(allowed, allowed_in("auto"));
    // and isn't asked for in auto mode, which the session is in already
    assert_eq!(hx.tool_asked(&a, pane, take, Some("auto")).await?, "");
    // next_task hands A out to be worked in auto mode, with no plan to follow
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(
        took.starts_with(
            "Took `cli/docs/A` for the loop in Claude Code process 4343. Work it now in auto mode"
        ),
        "{took}"
    );
    assert!(!took.contains("Plan it now"), "{took}");
    assert!(
        took.contains(&reef::task::finish_steps(
            &"cli/docs/A".parse()?,
            &[],
            reef_api::WorkMode::Auto
        )),
        "{took}"
    );
    // none of its writes wait for a plan, whatever the session's mode
    for (tool, mode) in [
        ("Write", "auto"),
        ("Edit", "acceptEdits"),
        ("Bash", "default"),
        ("mcp__reef__status", "auto"),
    ] {
        assert_eq!(
            hx.tool_asked(&a, pane, tool, Some(mode)).await?,
            "",
            "{tool} in {mode}"
        );
    }
    // the preference cleared while A is worked, A stays in auto mode
    let cleared = hx
        .reef(&a, &["preference", "clear", "mode", "--plan"])
        .await?;
    assert!(
        cleared.contains("`mode` is `plan`, its default"),
        "{cleared}"
    );
    let said = hx.tool_asked(&a, pane, take, Some("default")).await?;
    assert!(asked_to_work_in_auto(&said, "cli/docs/A"), "{said}");
    let (again, _) = hx.taken_in(&a, pane).await?;
    assert!(
        again.starts_with("`cli/docs/A` is still this loop's"),
        "{again}"
    );
    assert_eq!(hx.tool_asked(&a, pane, "Write", Some("auto")).await?, "");
    // and B, next, is planned in plan mode, as every node is by default
    hx.reef(&a, &["status", "A", "done"]).await?;
    told(&hx.stopped_in(&a, Some(pane), false).await?);
    let said = hx.tool_asked(&a, pane, take, Some("auto")).await?;
    assert!(asked_to_plan(&said, "cli/docs/B"), "{said}");
    let allowed = hx.permission_asked(&a, pane, take, "auto").await?;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&allowed)?,
        allowed_in("plan")
    );
    let (took, _) = hx.taken_in(&a, pane).await?;
    assert!(took.contains("Plan it now in plan mode"), "{took}");
    let said = hx.tool_asked(&a, pane, "Write", Some("auto")).await?;
    assert!(refused_for(&said, "cli/docs/B"), "{said}");
    Ok(())
}

/// A group's member is planned on its own: its session is put in plan mode as next_task hands it
/// out, its writes wait for its own plan, and its plan, marked from its pane, leaves the loop's
/// own node waiting for its own
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_members_plan_is_its_own() -> anyhow::Result<()> {
    let hx = Hx::new("member-plans", &["A", "B"]).await?;
    committed(&hx.repo, "base.txt", "base\n", "base").await?;
    // a loop two wide in a zellij pane takes A, and B beside it
    let lead = "zellij:work:3";
    let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
    hx.started_wide(&a, lead, 2, false).await?;
    let (took, _) = hx.taken_in(&a, lead).await?;
    assert!(took.starts_with("Took `cli/docs/A`"), "{took}");
    // B's session gets its worktree, and next_task there is asked for, to plan B
    let member = "zellij:work:7";
    hx.worktree_made(&a, "B", Some(member)).await?;
    let b = hx.repo.join(".claude/worktrees/B").canonicalize()?;
    let take = "mcp__reef__next_task";
    let said = hx.tool_asked(&b, member, take, Some("auto")).await?;
    assert!(asked_to_plan(&said, "cli/docs/B"), "{said}");
    assert_ne!(hx.permission_asked(&b, member, take, "auto").await?, "");
    // handed out, B's writes wait for B's plan, and A's for A's
    let (took, _) = hx.taken_in(&b, member).await?;
    assert!(took.starts_with("`cli/docs/B` is this session's"), "{took}");
    let said = hx.tool_asked(&b, member, "Write", Some("auto")).await?;
    assert!(refused_for(&said, "cli/docs/B"), "{said}");
    let said = hx.tool_asked(&a, lead, "Write", Some("auto")).await?;
    assert!(refused_for(&said, "cli/docs/A"), "{said}");
    // B's plan put up in its own pane is marked for B alone
    assert_eq!(
        hx.tool_asked(&b, member, "ExitPlanMode", Some("plan"))
            .await?,
        ""
    );
    assert_eq!(hx.tool_asked(&b, member, "Write", Some("auto")).await?, "");
    assert_eq!(hx.tool_asked(&b, member, take, Some("auto")).await?, "");
    let said = hx.tool_asked(&a, lead, "Write", Some("auto")).await?;
    assert!(refused_for(&said, "cli/docs/A"), "{said}");
    // and A's, in the loop's own pane, is A's
    assert_eq!(
        hx.tool_asked(&a, lead, "ExitPlanMode", Some("plan"))
            .await?,
        ""
    );
    assert_eq!(hx.tool_asked(&a, lead, "Write", Some("auto")).await?, "");
    Ok(())
}

/// A loop two wide puts its lead's session in the mode its node is worked in, as a loop one node
/// wide does: PreToolUse on the lead's next_task asks for it, to plan its node or to work it in
/// auto mode, and leaves what it found for PermissionRequest, which allows it in that mode from
/// that record and, with none, by asking the service. Asked again before the node's plan goes up,
/// it is allowed again in the same mode (C154)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wide_loops_lead_is_put_in_its_nodes_mode() -> anyhow::Result<()> {
    for mode in ["plan", "auto"] {
        let hx = Hx::new(&format!("wide-lead-{mode}"), &["A", "B"]).await?;
        committed(&hx.repo, "base.txt", "base\n", "base").await?;
        let lead = "tmux:/tmp/tmux-1000/c154:%0";
        let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
        // the case's user prefers auto mode for the plan, before the loop starts
        if mode == "auto" {
            hx.reef(&a, &["preference", "set", "mode", "auto", "--plan"])
                .await?;
        }
        let said = hx.started_wide(&a, lead, 2, false).await?;
        assert!(said.contains(", 2 nodes at once\n"), "{mode}: {said}");
        // the session is outside the node's mode, so next_task is asked for, to take A in it
        let take = "mcp__reef__next_task";
        let outside = match mode {
            "plan" => "auto",
            _ => "default",
        };
        let left = hx.records().join("s1.json");
        let asks = |said: &str| match mode {
            "plan" => asked_to_plan(said, "cli/docs/A"),
            _ => asked_to_work_in_auto(said, "cli/docs/A"),
        };
        let said = hx.tool_asked(&a, lead, take, Some(outside)).await?;
        assert!(asks(&said), "{mode}: {said}");
        assert!(left.exists(), "{mode}: PreToolUse left no record");
        // PermissionRequest allows it in the node's mode from that record, which it takes
        let allowed = hx.permission_asked(&a, lead, take, outside).await?;
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&allowed)?,
            allowed_in(mode),
            "{mode}"
        );
        assert!(!left.exists(), "{mode}: PermissionRequest left the record");
        // and with no record, by asking the service, in the same mode
        let allowed = hx.permission_fallback(&a, lead, take, outside).await?;
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&allowed)?,
            allowed_in(mode),
            "{mode}"
        );
        // next_task takes A for the lead, with B beside it as its member
        let (took, opened) = hx.taken_in(&a, lead).await?;
        assert!(
            took.starts_with(
                "Took `cli/docs/A` for the loop in tmux pane %0 on /tmp/tmux-1000/c154, with 1 \
                 more of its group beside it for sessions of their own. Work only `cli/docs/A` \
                 here."
            ),
            "{mode}: {took}"
        );
        assert!(took.contains("\n  cli/docs/B  "), "{mode}: {took}");
        assert!(opened.is_empty(), "{mode}: {opened:?}");
        // asked again before A's plan goes up, the lead is allowed again in the same mode
        let said = hx.tool_asked(&a, lead, take, Some(outside)).await?;
        assert!(asks(&said), "{mode} again: {said}");
        let allowed = hx.permission_asked(&a, lead, take, outside).await?;
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&allowed)?,
            allowed_in(mode),
            "{mode} again"
        );
        let allowed = hx.permission_fallback(&a, lead, take, outside).await?;
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&allowed)?,
            allowed_in(mode),
            "{mode} again"
        );
        // in the node's mode already, nothing is asked, and no record is left
        let said = hx.tool_asked(&a, lead, take, Some(mode)).await?;
        assert_eq!(said, "", "{mode} in it");
        assert!(!left.exists(), "{mode}: a record left with nothing asked");
    }
    Ok(())
}

/// Puts a note through the CLI, in a scope of the case's plan, its project or its user's own
///
/// # Arguments
///
/// * `hx` - The case
/// * `name` - The note's name
/// * `note_type` - Its type
/// * `description` - Its description
/// * `scope` - Where it is kept: `plan`, `project` or `mine`
async fn put_note(
    hx: &Hx,
    name: &str,
    note_type: &str,
    description: &str,
    scope: &str,
) -> anyhow::Result<String> {
    // the note as a file, put from the repo as a user would
    let file = hx.ax.dir.join(format!("{name}.md"));
    let text = format!(
        "---\nname: {name}\ntype: {note_type}\ndescription: {description}\n---\nIts body.\n"
    );
    std::fs::write(&file, text)?;
    let file = file.to_str().expect("the case's dir is utf-8");
    hx.reef(&hx.repo, &["note", "put", file, "--scope", scope])
        .await
}

/// SessionStart gives a session the index of the notes its plan reads, its own, its project's
/// and the user's, a line each by type, and cuts a long one short within its cap, saying how
/// many more there are; with no notes it adds nothing (C175)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_start_lists_the_notes_the_plan_reads() -> anyhow::Result<()> {
    let hx = Hx::new("notes-index", &["A"]).await?;
    let pane = "claude:4343";
    // with no notes, a session starting is told nothing
    let (context, _) = started(&hx.session_started(pane, "s1", "startup").await?);
    assert_eq!(context, "");
    // a note of the plan's, one of the project's and one of the user's own
    put_note(&hx, "c-way", "feedback", "About c-way", "mine").await?;
    put_note(&hx, "b-run", "recipe", "About b-run", "project").await?;
    put_note(&hx, "a-trap", "gotcha", "About a-trap", "plan").await?;
    // each a line, by type, after a lead naming whose they are and how to read one
    let (context, _) = started(&hx.session_started(pane, "s2", "startup").await?);
    assert!(
        context.starts_with("reef keeps 3 notes for the plan `cli/docs`, its project and you:"),
        "{context}"
    );
    assert!(context.contains("reef's notes tool"), "{context}");
    assert!(
        context.ends_with(
            "\n- a-trap (gotcha): About a-trap\n- b-run (recipe, project): About b-run\n\
             - c-way (feedback, mine): About c-way\n"
        ),
        "{context}"
    );
    // a clear's new session is given it too
    let (context, _) = started(&hx.cleared_in(pane, "s3").await?);
    assert!(context.contains("- a-trap (gotcha)"), "{context}");
    // and fifty more, each with a long description, are cut short within the cap
    let long = "x".repeat(200);
    for n in 0..50 {
        put_note(&hx, &format!("n{n:02}"), "gotcha", &long, "plan").await?;
    }
    let (context, _) = started(&hx.session_started(pane, "s4", "startup").await?);
    assert!(
        context.len() <= reef::recall::INDEX_CAP,
        "{}",
        context.len()
    );
    assert!(context.starts_with("reef keeps 53 notes"), "{context}");
    let shown = context
        .lines()
        .filter(|line| line.starts_with("- "))
        .count();
    assert!(shown < 53, "{context}");
    assert!(
        context.ends_with(&format!(
            "…and {} more: reef's notes tool lists every one.\n",
            53 - shown
        )),
        "{context}"
    );
    // each description cut short
    assert!(
        context.contains(&format!("{}…\n", "x".repeat(149))),
        "{context}"
    );
    Ok(())
}

/// A crate's library a doc's ties name: an enum's variant and a struct's method (C187)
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

/// A commit that changes a repo doc's section stamps it again: git's post-commit resolves each
/// section's `code:` links against the commit, a commit that leaves the doc alone stamps
/// nothing, a section whose text is unchanged keeps its stamp, and a link that resolves to no
/// item is said while the commit lands (C187)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_commit_that_changes_a_docs_section_stamps_it_again() -> anyhow::Result<()> {
    let hx = Hx::new("doc-ties", &[]).await?;
    let client = hx.client()?;
    let plan = PlanName::new("cli", "docs")?;
    let of = reef_api::PagesOf::Plan(&plan);
    hx.reef(&hx.repo, &["plan", "branch", "docs", "main"])
        .await?;
    // a crate and a doc whose two sections tie its items, committed together
    std::fs::create_dir_all(hx.repo.join("src"))?;
    std::fs::create_dir_all(hx.repo.join("docs"))?;
    std::fs::write(hx.repo.join("src/lib.rs"), TIED_LIB)?;
    hooked(&hx.repo, &["add", "src/lib.rs"]).await?;
    let doc = "# Doc\n\n## One\n\nSee [m](code:src/lib.rs::S::m).\n\n## Two\n\nSee [the variant](code:src/lib.rs::Edited::Promoted?body).\n";
    let first = committed(&hx.repo, "docs/a.md", doc, "a crate and its doc").await?;
    // both sections are stamped at that commit, each with its item's prints there
    let stamps = |ties: &[reef_api::StoredTies]| -> Vec<(String, String, Vec<reef_model::Tie>)> {
        ties.iter()
            .map(|section| {
                (
                    section.anchor.clone(),
                    section.commit.clone(),
                    section.ties.values().cloned().collect(),
                )
            })
            .collect()
    };
    let ties = client.ties(of, Some("docs/a.md")).await?;
    assert!(
        ties.iter()
            .all(|section| section.home == reef_api::TieHome::Repo),
        "{ties:?}"
    );
    let one_at_first = (
        "one".to_string(),
        first.clone(),
        vec![tie_of(TIED_LIB, "S::m")],
    );
    let two_at_first = (
        "two".to_string(),
        first.clone(),
        vec![tie_of(TIED_LIB, "Edited::Promoted")],
    );
    assert_eq!(stamps(&ties), [one_at_first.clone(), two_at_first.clone()]);
    // a commit changing only the item's signature leaves the stamps as they were
    let stepped = TIED_LIB.replace("pub fn m(&self) -> u32", "pub fn m(&self, by: u32) -> u32");
    committed(&hx.repo, "src/lib.rs", &stepped, "m takes a step").await?;
    let ties = client.ties(of, Some("docs/a.md")).await?;
    assert_eq!(stamps(&ties), [one_at_first.clone(), two_at_first.clone()]);
    // a commit changing section one's text stamps one again, with the new signature, and two
    // keeps its stamp
    let reworded = doc.replace("See [m]", "Now see [m]");
    let third = committed(&hx.repo, "docs/a.md", &reworded, "one reworded").await?;
    let ties = client.ties(of, Some("docs/a.md")).await?;
    let one_at_third = ("one".to_string(), third, vec![tie_of(&stepped, "S::m")]);
    assert_ne!(one_at_third.2, one_at_first.2);
    assert_eq!(stamps(&ties), [one_at_third.clone(), two_at_first.clone()]);
    // and the hooks said nothing of any of it
    assert!(
        hx.logged()?.iter().all(|(_, said)| said.is_empty()),
        "{:?}",
        hx.logged()?
    );
    // a section tying a typo is said, and the commit lands with the rest stamped
    let typo = format!("{reworded}\n## Three\n\nSee [mm](code:src/lib.rs::S::mm).\n");
    let fourth = committed(&hx.repo, "docs/a.md", &typo, "a typo").await?;
    assert_eq!(
        hooked(&hx.repo, &["log", "-1", "--format=%s"]).await?,
        "a typo"
    );
    let said: Vec<String> = hx
        .logged()?
        .into_iter()
        .filter(|(_, said)| !said.is_empty())
        .map(|(args, said)| format!("{args}: {said}"))
        .collect();
    assert_eq!(
        said,
        [
            "hook post-commit: reef: doc ties: `docs/a.md` section `#three`: \
          `code:src/lib.rs::S::mm` names no item of `src/lib.rs`; the closest are \
          `code:src/lib.rs::S::m`, `code:src/lib.rs::S::f` and `code:src/lib.rs::S`\n"
        ],
    );
    let ties = client.ties(of, Some("docs/a.md")).await?;
    assert_eq!(stamps(&ties), [one_at_third, two_at_first]);
    assert!(ties.iter().all(|section| section.commit != fourth));
    // and a doc taken out takes its stamps with it
    hooked(&hx.repo, &["rm", "-q", "docs/a.md"]).await?;
    hooked(&hx.repo, &["commit", "-q", "-m", "no doc"]).await?;
    assert!(client.ties(of, None).await?.is_empty());
    Ok(())
}
