//! reef's MCP server against a served service: JSON-RPC lines in, as Claude Code sends them
//!
//! Each case serves the in-memory twin on a loopback port of its own, as the CLI's suite does,
//! and runs `reef mcp`'s tools over an in-process pipe instead of standard input and output.

// with `embedded`, the shared fixtures' pool open nests futures past the compiler's default depth
#![recursion_limit = "256"]

mod common;

use reef::Conf;
use reef::cli::PlanPick;
use reef::mcp::{self, Tools};
use reef_api::{EditLoop, LoopEdit, Pane, Place, QueueEdit};
use reef_model::PlanName;
use reef_service::MemoryBackend;
use serde_json::{Value, json};
use tokio::io::{
    AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf,
};

use common::http::Ax;

/// The handshake's protocol version: the newest that still has an `initialize`
const PROTOCOL: &str = "2025-11-25";

/// A client of the MCP server, speaking JSON-RPC a line at a time
struct Session {
    /// The server's answers, a line each
    answers: Lines<BufReader<ReadHalf<DuplexStream>>>,
    /// Where the client's messages go
    sends: WriteHalf<DuplexStream>,
    /// The id the next request takes
    id: u64,
}

impl Session {
    /// Starts the server over a pipe, and shakes hands with it as Claude Code does
    ///
    /// # Arguments
    ///
    /// * `ax` - The served service, whose plan the tools work in
    async fn open(ax: &Ax<MemoryBackend>) -> anyhow::Result<Session> {
        Session::open_in(ax, None).await
    }

    /// Starts the server over a pipe in a session's pane, and shakes hands with it
    ///
    /// # Arguments
    ///
    /// * `ax` - The served service, whose plan the tools work in
    /// * `pane` - The pane the session runs in, whose loop next_task takes nodes for
    async fn open_in(ax: &Ax<MemoryBackend>, pane: Option<Pane>) -> anyhow::Result<Session> {
        Session::open_over(ax, client_of(ax)?, pane).await
    }

    /// Starts the server over a pipe with a client of its own, in a session's pane, and shakes
    /// hands with it
    ///
    /// # Arguments
    ///
    /// * `ax` - The served service, whose plan the tools work in
    /// * `client` - The client the tools call the service with
    /// * `pane` - The pane the session runs in, whose loop next_task takes nodes for
    async fn open_over(
        ax: &Ax<MemoryBackend>,
        client: reef::Client,
        pane: Option<Pane>,
    ) -> anyhow::Result<Session> {
        // the tools over a client of the served twin, started in the plan's repo
        let tools = Tools::new(client, ax.repo.clone(), PlanPick::default()).in_pane(pane);
        // served over one end of a pipe, the session holding the other
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let (reader, writer) = tokio::io::split(theirs);
        tokio::spawn(mcp::serve(tools, reader, writer));
        let (answers, sends) = tokio::io::split(ours);
        let mut session = Session {
            answers: BufReader::new(answers).lines(),
            sends,
            id: 0,
        };
        // the handshake, then the notice that it is done
        let params = json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {},
            "clientInfo": {"name": "reef-tests", "version": "0"},
        });
        let info = session.request("initialize", params).await?;
        assert_eq!(info["serverInfo"]["name"], "reef", "{info}");
        session
            .send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await?;
        Ok(session)
    }

    /// Sends one message, as a line of JSON
    ///
    /// # Arguments
    ///
    /// * `message` - The message
    async fn send(&mut self, message: Value) -> anyhow::Result<()> {
        let mut line = serde_json::to_vec(&message)?;
        line.push(b'\n');
        self.sends.write_all(&line).await?;
        Ok(())
    }

    /// Sends a request and waits for its answer's result
    ///
    /// # Arguments
    ///
    /// * `method` - The request's method
    /// * `params` - Its parameters
    async fn request(&mut self, method: &str, params: Value) -> anyhow::Result<Value> {
        // a fresh id, so the answer can be told from any other message
        self.id += 1;
        let id = self.id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await?;
        loop {
            let line =
                self.answers.next_line().await?.ok_or_else(|| {
                    anyhow::anyhow!("the server closed before answering {method}")
                })?;
            let answer: Value = serde_json::from_str(&line)?;
            // a notice or a request of the server's own is passed over
            if answer["id"] != json!(id) {
                continue;
            }
            anyhow::ensure!(answer.get("error").is_none(), "{method} failed: {answer}");
            return Ok(answer["result"].clone());
        }
    }

    /// Calls a tool, returning its text and whether it was an error
    ///
    /// # Arguments
    ///
    /// * `name` - The tool's name
    /// * `arguments` - Its arguments
    async fn call(&mut self, name: &str, arguments: Value) -> anyhow::Result<(String, bool)> {
        let params = json!({"name": name, "arguments": arguments});
        let result = self.request("tools/call", params).await?;
        // a tool answers in text, and says whether it failed
        let text = result["content"][0]["text"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("{name} answered no text: {result}"))?
            .to_string();
        let failed = result["isError"].as_bool().unwrap_or(false);
        Ok((text, failed))
    }
}

/// The CLI's client of a served twin, as the MCP server holds one, signed in with the login the
/// case's credentials file keeps, which a twin with no user yet holds none of
///
/// # Arguments
///
/// * `ax` - The served service
fn client_of(ax: &Ax<MemoryBackend>) -> anyhow::Result<reef::Client> {
    // a config naming the twin's port and where reef's own CA is kept, and the case's login
    let mut conf = Conf::default();
    conf.api.address = ax.address;
    conf.api.certs = Some(ax.certs.clone());
    conf.credentials = Some(ax.credentials.clone());
    reef::Client::new(&conf)
}

/// The CLI's client of a served twin, signed in with a token kept in a credentials file of the
/// case's own, as `reef login` keeps one
///
/// # Arguments
///
/// * `ax` - The served service
/// * `user` - The user the token signs in
/// * `token` - The token
fn signed_client_of(
    ax: &Ax<MemoryBackend>,
    user: &str,
    token: &str,
) -> anyhow::Result<reef::Client> {
    // the login kept for the root the client calls, and the config naming that file
    let credentials = ax.dir.join(format!("credentials-{user}.toml"));
    let login = reef::credentials::Login {
        user: user.to_string(),
        token: token.to_string(),
    };
    reef::credentials::keep(&credentials, &format!("https://{}", ax.address), login)?;
    let mut conf = Conf::default();
    conf.api.address = ax.address;
    conf.api.certs = Some(ax.certs.clone());
    conf.credentials = Some(credentials);
    reef::Client::new(&conf)
}

/// Claude's writes through the tools name Claude, for the user the client's token signs in,
/// and the same client's own writes outside the tools name the user alone
#[tokio::test]
async fn claudes_writes_are_marked_for_its_user() -> anyhow::Result<()> {
    // a twin asking every caller to sign in, and ada, its first user, signed in
    let ax = common::Fx::memory("mcp-claudes-writes")
        .await?
        .api_signing_in()
        .await?;
    common::sign_in_cases::first_admin(&ax, "ada").await?;
    let request = reef_api::SignIn {
        name: "ada".to_string(),
        password: common::sign_in_cases::PASSWORD.to_string(),
        label: Some("a case".to_string()),
    };
    let (_, issued): (_, reef_api::IssuedToken) =
        ax.client.post(reef_api::paths::TOKENS, &request).await?;
    let mut session =
        Session::open_over(&ax, signed_client_of(&ax, "ada", &issued.token)?, None).await?;
    // a node put and set in progress through the tools
    let yaml = "id: C1\ntitle: C1 Some work\ndescription:\n  why: Without C1, something is \
                missing.\n  what: With C1, it is there.\n";
    let (put, failed) = session.call("put", json!({"yaml": yaml})).await?;
    assert!(!failed, "{put}");
    let (status, failed) = session
        .call("status", json!({"id": "C1", "status": "in-progress"}))
        .await?;
    assert!(!failed, "{status}");
    // each is Claude's, for ada, in the node's history
    let client = signed_client_of(&ax, "ada", &issued.token)?;
    let node = ax.plan.node("C1")?;
    let history = client.node_history(&node, None).await?;
    let authors: Vec<Option<String>> = history
        .edits
        .iter()
        .map(|logged| logged.author.describe())
        .collect();
    assert_eq!(
        authors,
        vec![
            Some("Claude, for ada".to_string()),
            Some("Claude, for ada".to_string())
        ]
    );
    // a thread ada starts herself, and Claude's reply to it through the tools
    let new = reef_api::NewThread {
        target: reef_api::Target::Node,
        body: "Why?".to_string(),
        by: reef_api::Writer::User,
        review: false,
    };
    let ada = ax.client.signed(&issued.token);
    let (_, commented): (_, reef_api::Commented) = ada
        .post(&reef_api::paths::node_comments(&node), &new)
        .await?;
    let reef_api::Commented::Added { thread, .. } = commented else {
        anyhow::bail!("the thread wasn't kept: {commented:?}");
    };
    let (replied, failed) = session
        .call(
            "reply",
            json!({"thread": thread.number, "body": "Because."}),
        )
        .await?;
    assert!(!failed, "{replied}");
    let thread = client
        .thread(&ax.plan, thread.number)
        .await?
        .expect("the thread is kept");
    let said: Vec<Option<String>> = thread
        .comments
        .iter()
        .map(|comment| comment.author.describe())
        .collect();
    assert_eq!(
        said,
        vec![Some("ada".to_string()), Some("Claude, for ada".to_string())]
    );
    assert!(!thread.wants_answer());
    Ok(())
}

/// The `history` tool prints a node's history as `reef node log` does, naming Claude's edits as
/// Claude's for the user signed in, and a cursor no page named comes back as a tool error
#[tokio::test]
async fn the_history_tool_prints_node_log() -> anyhow::Result<()> {
    // a twin asking every caller to sign in, and ada, its first user, signed in
    let ax = common::Fx::memory("mcp-history-tool")
        .await?
        .api_signing_in()
        .await?;
    common::sign_in_cases::first_admin(&ax, "ada").await?;
    let request = reef_api::SignIn {
        name: "ada".to_string(),
        password: common::sign_in_cases::PASSWORD.to_string(),
        label: Some("a case".to_string()),
    };
    let (_, issued): (_, reef_api::IssuedToken) =
        ax.client.post(reef_api::paths::TOKENS, &request).await?;
    let mut session =
        Session::open_over(&ax, signed_client_of(&ax, "ada", &issued.token)?, None).await?;
    // a node never edited says so, as the command does
    let (never, failed) = session.call("history", json!({"id": "C1"})).await?;
    assert!(!failed, "{never}");
    assert_eq!(never, "no edit of `reef/central/C1` is kept\n");
    // a node put and set in progress through the tools
    let yaml = "id: C1\ntitle: C1 Some work\ndescription:\n  why: Without C1, something is \
                missing.\n  what: With C1, it is there.\n";
    let (put, failed) = session.call("put", json!({"yaml": yaml})).await?;
    assert!(!failed, "{put}");
    let (status, failed) = session
        .call("status", json!({"id": "C1", "status": "in-progress"}))
        .await?;
    assert!(!failed, "{status}");
    // the tool's text is the command's, each edit Claude's for ada
    let (told, failed) = session.call("history", json!({"id": "C1"})).await?;
    assert!(!failed, "{told}");
    let client = signed_client_of(&ax, "ada", &issued.token)?;
    let mut printed = Vec::new();
    reef::history::node(&client, &ax.plan.node("C1")?, None, false, &mut printed).await?;
    assert_eq!(told, String::from_utf8(printed)?);
    let lines: Vec<&str> = told.lines().collect();
    assert_eq!(lines.len(), 2, "{told}");
    assert!(
        lines[0].starts_with("v2 ")
            && lines[0].ends_with("  Claude, for ada: status unset → in-progress"),
        "{told}"
    );
    assert!(
        lines[1].starts_with("v1 ") && lines[1].ends_with("  Claude, for ada: added"),
        "{told}"
    );
    // and a cursor no page named is a tool error, saying where one comes from
    let (bad, failed) = session
        .call("history", json!({"id": "C1", "older": "nope"}))
        .await?;
    assert!(failed, "{bad}");
    assert!(bad.contains("no history's cursor"), "{bad}");
    Ok(())
}

/// A node put with a kind through the tools is got back with it, next lists it by its tag, and
/// the history tool names the key in its place once it is edited
#[tokio::test]
async fn a_kind_put_through_the_tools_is_got_back() -> anyhow::Result<()> {
    // a twin with `reef/central` listed, served on a port of its own
    let ax = common::Fx::memory("mcp-kind").await?.api().await?;
    let mut session = Session::open(&ax).await?;
    // an issue with a name and no title, its number the id's, put through the tools
    let yaml = "id: I346\nkind: { issue: 346, name: Paced reads go out together }\ndescription:\n  \
                why: Paced reads go out one at a time.\n  what: They go out together.\n";
    let (put, failed) = session.call("put", json!({"yaml": yaml})).await?;
    assert!(!failed, "{put}");
    // got back with its name, which stands for its title, and the id's number left to the id
    let (got, failed) = session.call("get", json!({"id": "I346"})).await?;
    assert!(!failed, "{got}");
    assert!(
        got.starts_with(
            "# version: 1\nid: I346\nkind:\n  issue: null\n  name: Paced reads go out together\ndescription:\n"
        ),
        "{got}"
    );
    // next lists it by its tag and its name
    let (next, failed) = session.call("next", json!({})).await?;
    assert!(!failed, "{next}");
    assert!(
        next.contains("I346  Issue 346 Paced reads go out together\n"),
        "{next}"
    );
    // given the name as its title, its kind is written short and put back
    let short = got.replace(
        "kind:\n  issue: null\n  name: Paced reads go out together\n",
        "kind: issue\ntitle: Paced reads go out together\n",
    );
    let (put, failed) = session.call("put", json!({"yaml": short})).await?;
    assert!(!failed, "{put}");
    let (again, failed) = session.call("get", json!({"id": "I346"})).await?;
    assert!(!failed, "{again}");
    assert!(
        again.starts_with(
            "# version: 2\nid: I346\nkind: issue\ntitle: Paced reads go out together\n"
        ),
        "{again}"
    );
    // and the history tool names the kind before the title
    let (told, failed) = session.call("history", json!({"id": "I346"})).await?;
    assert!(!failed, "{told}");
    let newest = told.lines().next().unwrap_or_default();
    assert!(
        newest.starts_with("v2 ") && newest.ends_with(": edited kind, title"),
        "{told}"
    );
    Ok(())
}

/// The `notes` and `note` tools print what `reef note` does: a note put through `note` is got
/// back, listed by type and its history read through `notes`, its edits Claude's for the user
/// signed in, and a put that breaks the plan comes back as a tool error with check's message
/// (C167)
#[tokio::test]
async fn the_note_tools_print_what_note_prints() -> anyhow::Result<()> {
    // a twin asking every caller to sign in, and ada, its first user, signed in
    let ax = common::Fx::memory("mcp-note-tools")
        .await?
        .api_signing_in()
        .await?;
    common::sign_in_cases::first_admin(&ax, "ada").await?;
    let request = reef_api::SignIn {
        name: "ada".to_string(),
        password: common::sign_in_cases::PASSWORD.to_string(),
        label: Some("a case".to_string()),
    };
    let (_, issued): (_, reef_api::IssuedToken) =
        ax.client.post(reef_api::paths::TOKENS, &request).await?;
    let mut session =
        Session::open_over(&ax, signed_client_of(&ax, "ada", &issued.token)?, None).await?;
    let client = signed_client_of(&ax, "ada", &issued.token)?;
    // a plan with no notes says so, as the command does
    let (none, failed) = session.call("notes", json!({})).await?;
    assert!(!failed, "{none}");
    assert_eq!(none, "the plan keeps no notes\n");
    // a note put through the tool
    let text = "---\nname: a-trap\ntype: gotcha\ndescription: A trap\n---\nIt bites.\n";
    let (put, failed) = session.call("note", json!({"text": text})).await?;
    assert!(!failed, "{put}");
    assert_eq!(put, "put note `a-trap` at version 1\n");
    // is listed by type and got back, each as the command prints it
    let (listed, failed) = session.call("notes", json!({"type": "gotcha"})).await?;
    assert!(!failed, "{listed}");
    let mut printed = Vec::new();
    let under = reef::note::Whose::Under(&ax.plan);
    reef::note::ls(&client, under, Some("gotcha"), &mut printed).await?;
    assert_eq!(listed, String::from_utf8(printed)?);
    assert_eq!(listed, "gotcha\n  a-trap: A trap\n");
    let (got, failed) = session.call("notes", json!({"name": "a-trap"})).await?;
    assert!(!failed, "{got}");
    assert_eq!(got, format!("---\n# version: 1\n{}", &text[4..]));
    // put back with its body edited, over the version got
    let edited = got.replace("It bites.", "It bites twice.");
    let (put, failed) = session.call("note", json!({"text": edited})).await?;
    assert!(!failed, "{put}");
    // and its history names each edit Claude's for ada
    let (told, failed) = session
        .call("notes", json!({"name": "a-trap", "log": true}))
        .await?;
    assert!(!failed, "{told}");
    let mut printed = Vec::new();
    let own = reef_api::NotesOf::Plan(&ax.plan);
    reef::history::note(&client, own, "a-trap", None, false, &mut printed).await?;
    assert_eq!(told, String::from_utf8(printed)?);
    let lines: Vec<&str> = told.lines().collect();
    assert_eq!(lines.len(), 2, "{told}");
    assert!(
        lines[0].ends_with("  Claude, for ada: edited the body"),
        "{told}"
    );
    assert!(lines[1].ends_with("  Claude, for ada: added"), "{told}");
    // a note linking a node the plan lacks is a tool error carrying check's message
    let broken = "name: b-run\ntype: recipe\ndescription: How\nlinks: [node:Z9]\n";
    let (refused, failed) = session.call("note", json!({"text": broken})).await?;
    assert!(failed, "{refused}");
    assert!(
        refused.contains("note `b-run`: the link `node:Z9` names `Z9`, which is not a node"),
        "{refused}"
    );
    // a project's note and one of ada's own, each put with its scope (C168)
    let shared = "---\nname: b-shared\ntype: recipe\ndescription: Shared\n---\nRun it.\n";
    let (put, failed) = session
        .call("note", json!({"text": shared, "scope": "project"}))
        .await?;
    assert!(!failed, "{put}");
    assert_eq!(put, "put note `b-shared` at version 1 of the project\n");
    let mine = "---\nname: c-mine\ntype: feedback\ndescription: Mine\n---\nAsk first.\n";
    let (put, failed) = session
        .call("note", json!({"text": mine, "scope": "mine"}))
        .await?;
    assert!(!failed, "{put}");
    // are listed among the plan's, each marked, as the command lists them
    let (listed, failed) = session.call("notes", json!({})).await?;
    assert!(!failed, "{listed}");
    let mut printed = Vec::new();
    reef::note::ls(&client, under, None, &mut printed).await?;
    assert_eq!(listed, String::from_utf8(printed)?);
    assert!(
        listed.contains("  b-shared: Shared (project)\n"),
        "{listed}"
    );
    assert!(listed.contains("  c-mine: Mine (mine)\n"), "{listed}");
    // or one scope's alone
    let (listed, failed) = session.call("notes", json!({"scope": "mine"})).await?;
    assert!(!failed, "{listed}");
    let mut printed = Vec::new();
    let only = reef::note::Whose::Only(reef_api::NotesOf::Mine);
    reef::note::ls(&client, only, None, &mut printed).await?;
    assert_eq!(listed, String::from_utf8(printed)?);
    assert_eq!(listed, "feedback\n  c-mine: Mine (mine)\n");
    // the project's got back names its scope, so a put of it lands there again
    let (got, failed) = session.call("notes", json!({"name": "b-shared"})).await?;
    assert!(!failed, "{got}");
    assert!(
        got.starts_with("---\n# version: 1\n# scope: project\n"),
        "{got}"
    );
    let (put, failed) = session
        .call(
            "note",
            json!({"text": got.replace("Run it.", "Run it twice.")}),
        )
        .await?;
    assert!(!failed, "{put}");
    assert_eq!(put, "put note `b-shared` at version 2 of the project\n");
    // an unknown scope is a tool error
    let (wrong, failed) = session.call("notes", json!({"scope": "everyone"})).await?;
    assert!(failed, "{wrong}");
    assert!(
        wrong.contains("`scope` takes `plan`, `project` or `mine`"),
        "{wrong}"
    );
    // and the tool removes each, as `reef note rm` does
    let (removed, failed) = session.call("note", json!({"remove": "a-trap"})).await?;
    assert!(!failed, "{removed}");
    assert_eq!(removed, "removed note `a-trap`\n");
    let (removed, failed) = session
        .call("note", json!({"remove": "b-shared", "scope": "project"}))
        .await?;
    assert!(!failed, "{removed}");
    assert_eq!(removed, "removed note `b-shared` of the project\n");
    // a note linking a file of the repo, put through the tool, is stamped there (C177)
    std::fs::create_dir_all(ax.repo.join("src"))?;
    std::fs::write(ax.repo.join("src/a.rs"), "fn a() {}\n")?;
    common::git::run(&ax.repo, &["add", "-A"])?;
    common::git::run(&ax.repo, &["commit", "-q", "-m", "a"])?;
    let linking = "---\nname: d-path\ntype: gotcha\ndescription: On a.rs\nlinks:\n- src/a.rs\n---\nIt bites.\n";
    let (put, failed) = session.call("note", json!({"text": linking})).await?;
    assert!(!failed, "{put}");
    // the file changes, so it is listed as stale, as the command lists it
    std::fs::write(ax.repo.join("src/a.rs"), "fn a() { 1 }\n")?;
    common::git::run(&ax.repo, &["commit", "-q", "-am", "later"])?;
    let head = common::git::run(&ax.repo, &["rev-parse", "HEAD"])?;
    let (listed, failed) = session.call("notes", json!({"type": "gotcha"})).await?;
    assert!(!failed, "{listed}");
    let mut printed = Vec::new();
    reef::note::ls(&client, under, Some("gotcha"), &mut printed).await?;
    assert_eq!(listed, String::from_utf8(printed)?);
    assert_eq!(
        listed,
        "gotcha\n  d-path: On a.rs (stale: src/a.rs changed)\n"
    );
    // confirmed through the tool, stamped at the commit checked out, it is stale no more
    let (confirmed, failed) = session.call("note", json!({"confirm": "d-path"})).await?;
    assert!(!failed, "{confirmed}");
    assert_eq!(
        confirmed,
        format!("confirmed note `d-path` at {}, version 2\n", &head[..7])
    );
    let (listed, failed) = session.call("notes", json!({"type": "gotcha"})).await?;
    assert!(!failed, "{listed}");
    assert_eq!(listed, "gotcha\n  d-path: On a.rs\n");
    // and naming two things to do at once is a tool error
    let (both, failed) = session
        .call("note", json!({"confirm": "d-path", "remove": "d-path"}))
        .await?;
    assert!(failed, "{both}");
    assert!(both.contains("give one of `text`"), "{both}");
    Ok(())
}

/// The search tool prints what `reef search` prints, each hit led by its link, for a plan's own,
/// its project's and the user's own, or every plan's; its filters leave hits out, and one that
/// names nothing is a tool error (C171)
#[tokio::test]
async fn the_search_tool_prints_what_search_prints() -> anyhow::Result<()> {
    use reef_api::{SearchOf, SearchQuery};
    // a twin asking every caller to sign in, and ada, its first user, signed in
    let ax = common::Fx::memory("mcp-search-tool")
        .await?
        .api_signing_in()
        .await?;
    common::sign_in_cases::first_admin(&ax, "ada").await?;
    let request = reef_api::SignIn {
        name: "ada".to_string(),
        password: common::sign_in_cases::PASSWORD.to_string(),
        label: Some("a case".to_string()),
    };
    let (_, issued): (_, reef_api::IssuedToken) =
        ax.client.post(reef_api::paths::TOKENS, &request).await?;
    let mut session =
        Session::open_over(&ax, signed_client_of(&ax, "ada", &issued.token)?, None).await?;
    let client = signed_client_of(&ax, "ada", &issued.token)?;
    // a node, a page section, a plan's note and one of ada's own, each about ibises
    let yaml = "id: C1\ntitle: Ibis rows\ndescription:\n  why: Rows are slow.\n  what: Rows \
                go out together.\n";
    let (put, failed) = session.call("put", json!({"yaml": yaml})).await?;
    assert!(!failed, "{put}");
    let page = reef_service::PageEdit::Put {
        page: reef_api::PageWrite::new("design/birds.md", "# Birds\n\nThe ibis wades.\n"),
        read: None,
    };
    ax.service
        .edit_page(&ax.plan, page, &reef_api::NOBODY)
        .await?;
    let trap = "---\nname: ibis-trap\ntype: gotcha\ndescription: A trap\n---\nIbises bite.\n";
    let (put, failed) = session.call("note", json!({"text": trap})).await?;
    assert!(!failed, "{put}");
    let mine = "---\nname: my-ibis\ntype: feedback\ndescription: Mine\n---\nAn ibis.\n";
    let (put, failed) = session
        .call("note", json!({"text": mine, "scope": "mine"}))
        .await?;
    assert!(!failed, "{put}");
    // the tool prints what the command prints
    let (found, failed) = session.call("search", json!({"query": "ibis"})).await?;
    assert!(!failed, "{found}");
    let mut printed = Vec::new();
    let query = SearchQuery::new("ibis");
    reef::search::search(&client, SearchOf::Plan(&ax.plan), &query, &mut printed).await?;
    assert_eq!(found, String::from_utf8(printed)?);
    // each hit led by its link, with its snippet under it
    let mut leads: Vec<&str> = found
        .lines()
        .filter(|line| !line.starts_with("  "))
        .map(|line| line.split(' ').next().unwrap_or_default())
        .collect();
    leads.sort();
    assert_eq!(
        leads,
        vec![
            "design/birds.md#birds",
            "node:C1",
            "note:ibis-trap",
            "note:my-ibis"
        ],
        "{found}"
    );
    assert!(found.contains("note:my-ibis (feedback, mine)\n"), "{found}");
    assert!(found.contains("  The **ibis** wades.\n"), "{found}");
    // every plan's, as the command prints it too
    let (every, failed) = session
        .call("search", json!({"query": "ibis", "all_plans": true}))
        .await?;
    assert!(!failed, "{every}");
    let mut printed = Vec::new();
    let project = SearchOf::Project(&ax.plan.project);
    reef::search::search(&client, project, &query, &mut printed).await?;
    assert_eq!(every, String::from_utf8(printed)?);
    assert!(
        every.contains("node:C1  Ibis rows (plan central)\n"),
        "{every}"
    );
    // filters leave hits out
    let (notes, failed) = session
        .call("search", json!({"query": "ibis", "type": "gotcha"}))
        .await?;
    assert!(!failed, "{notes}");
    assert!(notes.starts_with("note:ibis-trap (gotcha)\n"), "{notes}");
    assert_eq!(notes.lines().count(), 2, "{notes}");
    let (todo, failed) = session
        .call(
            "search",
            json!({"query": "ibis", "status": "todo", "limit": 1}),
        )
        .await?;
    assert!(!failed, "{todo}");
    assert!(todo.starts_with("node:C1  Ibis rows\n"), "{todo}");
    // one kind of document's alone (C182)
    let (within, failed) = session
        .call("search", json!({"query": "ibis", "in": "notes"}))
        .await?;
    assert!(!failed, "{within}");
    assert!(within.contains("note:ibis-trap (gotcha)\n"), "{within}");
    assert!(within.contains("note:my-ibis (feedback, mine)\n"), "{within}");
    assert!(!within.contains("node:"), "{within}");
    // code, which `in: code` alone lists, as the command prints it (C206)
    ingest_wade(&ax).await?;
    let (code, failed) = session
        .call("search", json!({"query": "ibis", "in": "code"}))
        .await?;
    assert!(!failed, "{code}");
    let mut printed = Vec::new();
    let mut code_query = SearchQuery::new("ibis");
    code_query.within = Some(reef_api::Within::Code);
    reef::search::search(&client, SearchOf::Plan(&ax.plan), &code_query, &mut printed).await?;
    assert_eq!(code, String::from_utf8(printed)?);
    assert!(
        code.starts_with("code:src/lib.rs::wade  fn reef::wade\n"),
        "{code}"
    );
    // and a filter that names nothing, or a plan beside every plan, is a tool error
    let (wrong, failed) = session
        .call("search", json!({"query": "ibis", "kind": "epic"}))
        .await?;
    assert!(failed, "{wrong}");
    assert!(wrong.contains("`epic` is no node's kind"), "{wrong}");
    let (wrong, failed) = session
        .call("search", json!({"query": "ibis", "in": "pages"}))
        .await?;
    assert!(failed, "{wrong}");
    assert!(
        wrong.contains("`in` takes `nodes`, `docs`, `notes`, `decisions` or `code`"),
        "{wrong}"
    );
    let (wrong, failed) = session
        .call(
            "search",
            json!({"query": "ibis", "all_plans": true, "plan": "central"}),
        )
        .await?;
    assert!(failed, "{wrong}");
    // nothing found says so
    let (none, failed) = session.call("search", json!({"query": "zebra"})).await?;
    assert!(!failed, "{none}");
    assert_eq!(none, "nothing matches `zebra`\n");
    Ok(())
}

/// Ingests a library of one fn whose doc comment is about an ibis as the newest commit of the
/// branch the `reef` project's working tree has checked out, as `reef code ingest` sends it
/// (C206)
///
/// # Arguments
///
/// * `ax` - The served twin
async fn ingest_wade(ax: &Ax<MemoryBackend>) -> anyhow::Result<()> {
    use reef_api::code::{CODE_VERSION, CodeItem, Fingerprint};
    use reef_api::outline::{ItemKind, Span};
    use reef_api::{AddCodeBlobs, AddCodeCommit, Author, CodeBlob, CodeCommit, CodeFile};
    // the file's own module and its fn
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
        id: "ef".repeat(20),
        text: Some("use std::fmt;\n\n/// The ibis wades\npub fn wade() {}\n".to_string()),
        items: vec![
            item("", ItemKind::Mod, 1, 4),
            item("wade", ItemKind::Fn, 3, 4),
        ],
        unread: None,
        values: None,
    };
    let project = &ax.plan.project;
    let blobs = AddCodeBlobs {
        version: CODE_VERSION,
        blobs: vec![blob.clone()],
    };
    ax.service.add_code_blobs(project, &blobs).await?;
    let branch = common::git::run(&ax.repo, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let add = AddCodeCommit {
        commit: CodeCommit {
            sha: "fa".repeat(20),
            parents: Vec::new(),
            version: CODE_VERSION,
            files: vec![CodeFile {
                path: "src/lib.rs".to_string(),
                blob: blob.id,
                module: "reef".to_string(),
            }],
        },
        branch: Some(branch.trim().to_string()),
    };
    ax.service
        .add_code_commit(project, add, &Author::default())
        .await?;
    Ok(())
}

/// The grep tool prints what `reef grep` prints, each line led by its link, for a plan's own, its
/// project's and the user's own, or every plan's; ripgrep's flags and search's filters pass
/// through, and a pattern regex can't read is a tool error showing where (C172)
#[tokio::test]
async fn the_grep_tool_prints_what_grep_prints() -> anyhow::Result<()> {
    use reef_api::{GrepQuery, SearchOf};
    // a twin asking every caller to sign in, and ada, its first user, signed in
    let ax = common::Fx::memory("mcp-grep-tool")
        .await?
        .api_signing_in()
        .await?;
    common::sign_in_cases::first_admin(&ax, "ada").await?;
    let request = reef_api::SignIn {
        name: "ada".to_string(),
        password: common::sign_in_cases::PASSWORD.to_string(),
        label: Some("a case".to_string()),
    };
    let (_, issued): (_, reef_api::IssuedToken) =
        ax.client.post(reef_api::paths::TOKENS, &request).await?;
    let mut session =
        Session::open_over(&ax, signed_client_of(&ax, "ada", &issued.token)?, None).await?;
    let client = signed_client_of(&ax, "ada", &issued.token)?;
    // a node, a page section, a plan's note and one of ada's own, each naming `Text file busy`
    let yaml = "id: C1\ntitle: Busy scripts\ndescription:\n  why: A script hits `Text file \
                busy`.\n  what: It retries.\n";
    let (put, failed) = session.call("put", json!({"yaml": yaml})).await?;
    assert!(!failed, "{put}");
    let page = reef_service::PageEdit::Put {
        page: reef_api::PageWrite::new("design/run.md", "# Run\n\nOn Text file busy, retry.\n"),
        read: None,
    };
    ax.service
        .edit_page(&ax.plan, page, &reef_api::NOBODY)
        .await?;
    let trap = "---\nname: etxtbsy\ntype: gotcha\ndescription: A trap\n---\nText file busy (os \
                error 26).\n";
    let (put, failed) = session.call("note", json!({"text": trap})).await?;
    assert!(!failed, "{put}");
    let mine = "---\nname: my-busy\ntype: feedback\ndescription: Mine\n---\ntext file BUSY.\n";
    let (put, failed) = session
        .call("note", json!({"text": mine, "scope": "mine"}))
        .await?;
    assert!(!failed, "{put}");
    // the tool prints what the command prints
    let args = json!({"pattern": "text file busy", "ignore_case": true});
    let (found, failed) = session.call("grep", args).await?;
    assert!(!failed, "{found}");
    let mut printed = Vec::new();
    let mut query = GrepQuery::new("text file busy");
    query.ignore_case = true;
    reef::grep::grep(&client, SearchOf::Plan(&ax.plan), &query, &mut printed).await?;
    assert_eq!(found, String::from_utf8(printed)?);
    assert_eq!(
        found,
        "design/run.md#run:2:On Text file busy, retry.\n\
         node:C1:2:A script hits `Text file busy`.\n\
         note:etxtbsy:3:Text file busy (os error 26).\n\
         note:my-busy:3:text file BUSY.\n"
    );
    // every plan's, as the command prints it too, a plan's own lines led by its plan
    let args = json!({"pattern": "Text file busy", "all_plans": true});
    let (every, failed) = session.call("grep", args).await?;
    assert!(!failed, "{every}");
    let mut printed = Vec::new();
    let project = SearchOf::Project(&ax.plan.project);
    reef::grep::grep(
        &client,
        project,
        &GrepQuery::new("Text file busy"),
        &mut printed,
    )
    .await?;
    assert_eq!(every, String::from_utf8(printed)?);
    assert!(every.contains("central/node:C1:2:A script hits"), "{every}");
    // plain text, context and a note's type pass through
    let args = json!({
        "pattern": "(os error 26)",
        "fixed_strings": true,
        "context": 1,
        "type": "gotcha",
    });
    let (around, failed) = session.call("grep", args).await?;
    assert!(!failed, "{around}");
    assert_eq!(
        around,
        "note:etxtbsy-2-A trap\nnote:etxtbsy:3:Text file busy (os error 26).\n"
    );
    // a pattern regex can't read is a tool error with a caret under its fault, and nothing
    // matched says so
    let (wrong, failed) = session
        .call("grep", json!({"pattern": "(os error"}))
        .await?;
    assert!(failed, "{wrong}");
    assert!(wrong.contains("unclosed group"), "{wrong}");
    assert!(wrong.contains("    (os error\n    ^\n"), "{wrong}");
    let (none, failed) = session.call("grep", json!({"pattern": "zebra"})).await?;
    assert!(!failed, "{none}");
    assert_eq!(none, "nothing matches `zebra`\n");
    Ok(())
}

/// Exactly the tools that only read say so, the tools say what the CLI does, and a put that
/// breaks the plan comes back as a tool error with check's message
#[tokio::test]
async fn read_only_tools_say_so_and_writes_say_why_they_fail() -> anyhow::Result<()> {
    // a twin with `reef/central` listed, served on a port of its own
    let ax = common::Fx::memory("mcp-tools").await?.api().await?;
    let mut session = Session::open(&ax).await?;
    // every tool is listed, and only those that read are marked read-only
    let listed = session.request("tools/list", json!({})).await?;
    let mut tools: Vec<(String, bool)> = listed["tools"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("no tools: {listed}"))?
        .iter()
        .map(|tool| {
            let name = tool["name"].as_str().unwrap_or_default().to_string();
            let read_only = tool["annotations"]["readOnlyHint"].as_bool() == Some(true);
            (name, read_only)
        })
        .collect();
    tools.sort();
    let expected = [
        ("accept", false),
        ("attach", false),
        ("check", true),
        ("comments", true),
        ("get", true),
        ("grep", true),
        ("history", true),
        ("next", true),
        ("next_task", false),
        ("note", false),
        ("notes", true),
        ("put", false),
        ("reply", false),
        ("resolve", false),
        ("search", true),
        ("status", false),
    ];
    let expected: Vec<(String, bool)> = expected
        .iter()
        .map(|(name, read_only)| (name.to_string(), *read_only))
        .collect();
    assert_eq!(tools, expected);
    // a node put as YAML, and read back with its version line
    let yaml = "id: C1\ntitle: C1 Some work\ndescription:\n  why: Without C1, something is \
                missing.\n  what: With C1, it is there.\n";
    let (put, failed) = session.call("put", json!({"yaml": yaml})).await?;
    assert_eq!((put.as_str(), failed), ("put `C1` at version 1\n", false));
    let (got, failed) = session.call("get", json!({"id": "C1"})).await?;
    assert!(!failed, "{got}");
    assert!(got.starts_with("# version: 1\nid: C1\n"), "{got}");
    // ready to start, then started, and the plan whole
    let (next, _) = session.call("next", json!({})).await?;
    assert!(
        next.starts_with("Ready to start (1), in plan order:\n  C1"),
        "{next}"
    );
    let (status, failed) = session
        .call("status", json!({"id": "C1", "status": "in-progress"}))
        .await?;
    assert_eq!(
        (status.as_str(), failed),
        ("`C1` is in-progress, at version 2\n", false)
    );
    let (checked, failed) = session.call("check", json!({})).await?;
    assert_eq!(
        (checked.as_str(), failed),
        ("`reef/central` has no problems\n", false)
    );
    // a put that adds a problem is a tool error with check's message, and writes nothing
    let broken = "id: C2\nneeds: [nope]\ndescription: {why: Slow., what: Fast.}\n";
    let (refused, failed) = session.call("put", json!({"yaml": broken})).await?;
    assert!(failed, "{refused}");
    assert!(
        refused.contains("reef/central/C2: needs `nope`, which is not a node"),
        "{refused}"
    );
    let (missing, failed) = session.call("get", json!({"id": "C2"})).await?;
    assert!(failed && missing.contains("not in its plan"), "{missing}");
    // and a criterion it doesn't have is refused as the CLI refuses it
    let accept = json!({"id": "C1", "criterion": 1, "status": "met"});
    let (refused, failed) = session.call("accept", accept).await?;
    assert!(failed, "{refused}");
    assert!(
        refused.contains("`C1` has 0 acceptance criteria"),
        "{refused}"
    );
    Ok(())
}

/// The `accept` tool attaches the files it is given, read from the repo the server runs in, as
/// the criterion's evidence, and the `attach` tool attaches one for the node's text and says the
/// markdown that draws it (C133)
#[tokio::test]
async fn accept_attaches_a_file() -> anyhow::Result<()> {
    // a twin with `reef/central` listed, and a node with a criterion
    let ax = common::Fx::memory("mcp-attach").await?.api().await?;
    let mut session = Session::open(&ax).await?;
    let yaml = "id: C1\ntitle: C1 Some work\ndescription:\n  why: Without C1, something is \
                missing.\n  what: With C1, it is there.\nacceptance:\n  - feature: It plays\n";
    let (put, failed) = session.call("put", json!({"yaml": yaml})).await?;
    assert!(!failed, "{put}");
    // a cast in the repo, accepted as the criterion's evidence
    std::fs::create_dir_all(ax.repo.join("shots"))?;
    std::fs::write(
        ax.repo.join("shots/run.cast"),
        common::api_cases::HELLO_CAST,
    )?;
    let accept = json!({
        "id": "C1",
        "criterion": 1,
        "status": "met",
        "test": "check.py::plays",
        "attach": ["shots/run.cast"],
    });
    let (said, failed) = session.call("accept", accept).await?;
    assert_eq!(
        (said.as_str(), failed),
        (
            "criterion 1 of `C1` is met, at version 2\nattached run.cast as its evidence\n",
            false
        )
    );
    let (got, _) = session.call("get", json!({"id": "C1"})).await?;
    assert!(got.contains("  evidence:\n  - run.cast\n"), "{got}");
    let node = ax.plan.node("C1")?;
    let (_, bytes) = ax
        .service
        .attachment(&node, "run.cast")
        .await?
        .expect("it was attached");
    assert_eq!(bytes, common::api_cases::HELLO_CAST);
    // a screenshot attached for the node's text, under a name of its own
    std::fs::write(ax.repo.join("shots/now.png"), common::api_cases::PIXEL_PNG)?;
    let attach = json!({"id": "C1", "file": "shots/now.png", "name": "canvas.png"});
    let (said, failed) = session.call("attach", attach).await?;
    assert!(!failed, "{said}");
    assert!(
        said.contains("`![canvas.png](attach:canvas.png)`"),
        "{said}"
    );
    // and a file that isn't one is a tool error, attaching nothing
    std::fs::write(ax.repo.join("shots/notes.txt"), "notes")?;
    let (refused, failed) = session
        .call("attach", json!({"id": "C1", "file": "shots/notes.txt"}))
        .await?;
    assert!(
        failed && refused.contains("attachment name `notes.txt`"),
        "{refused}"
    );
    assert_eq!(ax.service.attachments(&node).await?.len(), 2);
    Ok(())
}

/// next_task takes the queue's first ready node and starts it, passing over a waiting entry and
/// saying why; hands the same node out again until it is done; never hands two loops one node;
/// takes no ready work the user didn't queue; and says what everything waits on once nothing is
/// left to take
#[tokio::test]
async fn next_task_skips_a_waiting_queued_node_and_says_why() -> anyhow::Result<()> {
    // a twin with `reef/central` listed, and a session in a Claude Code process of its own
    let ax = common::Fx::memory("mcp-next-task").await?.api().await?;
    let client = client_of(&ax)?;
    let here = Pane::Claude { pid: 4242 };
    let there = Pane::Claude { pid: 4243 };
    let mut first = Session::open_in(&ax, Some(here.clone())).await?;
    // A, then B that needs A, then C
    for (id, needs) in [("A", ""), ("B", "needs: [A]\n"), ("C", "")] {
        let yaml = format!(
            "id: {id}\ntitle: {id} Some work\n{needs}description:\n  why: Without {id}, \
             something is missing.\n  what: With {id}, it is there.\n"
        );
        let (put, failed) = first.call("put", json!({"yaml": yaml})).await?;
        assert!(!failed, "{put}");
    }
    // B queued ahead of C, and A not at all
    let plan = PlanName::new("reef", "central")?;
    for id in ["B", "C"] {
        let add = QueueEdit::Add {
            node: plan.node(id)?,
            at: Place::Bottom,
        };
        client.edit_queue("reef", &add).await?;
    }
    // with no loop in the pane, it is refused, saying how to start one
    let (refused, failed) = first.call("next_task", json!({})).await?;
    assert!(failed, "{refused}");
    assert!(refused.contains("`! reef start`"), "{refused}");
    // a loop in each of two panes, over every plan of `reef`
    for pane in [&here, &there] {
        let start = EditLoop {
            pane: pane.clone(),
            edit: LoopEdit::Start {
                project: "reef".to_string(),
                plan: None,
                session: None,
                width: None,
                opens: None,
                pid: None,
            },
        };
        client.edit_loop(&start).await?;
    }
    // the first takes C, the queue's first ready entry, passing over B and saying why
    let (took, failed) = first.call("next_task", json!({})).await?;
    assert!(!failed, "{took}");
    assert!(
        took.starts_with("Took `reef/central/C` for the loop in Claude Code process 4242."),
        "{took}"
    );
    assert!(took.contains("\n# version: 2\nid: C\n"), "{took}");
    assert!(
        took.contains(
            "Skipped in the queue (1):\n  reef/central/B  B Some work\n      needs A (todo)\n"
        ),
        "{took}"
    );
    // and starts it here, in progress
    assert!(took.contains("started `C` in "), "{took}");
    assert!(took.contains("`C` is in-progress, at version 2"), "{took}");
    // its start, and its status set, are Claude's for the user signed in, as the put was
    let started = client
        .work_of(&plan.node("C")?)
        .await?
        .expect("C's start is recorded");
    assert_eq!(
        started.started_by.describe().as_deref(),
        Some("Claude, for tester")
    );
    let history = client.node_history(&plan.node("C")?, None).await?;
    assert!(!history.edits.is_empty());
    for logged in &history.edits {
        assert_eq!(
            logged.author.describe().as_deref(),
            Some("Claude, for tester"),
            "v{:?}",
            logged.version
        );
    }
    // a second call before it is done hands out C again, starting nothing
    let (again, failed) = first.call("next_task", json!({})).await?;
    assert!(!failed, "{again}");
    assert!(
        again.starts_with("`reef/central/C` is still this loop's, in-progress: carry on"),
        "{again}"
    );
    assert!(!again.contains("started `C`"), "{again}");
    // the other loop never takes C, nor A, which is ready but not queued
    let mut second = Session::open_in(&ax, Some(there.clone())).await?;
    let (other, failed) = second.call("next_task", json!({})).await?;
    assert!(!failed, "{other}");
    assert!(
        other.starts_with(
            "Nothing queued is ready to take for the loop in Claude Code process 4243, which \
             takes only the user's queue: the user queues a node with `reef queue add <ID>`, or \
             from reef's app.\n\nHeld by other loops (1):\n  reef/central/C  by the loop in \
             Claude Code process 4242\n"
        ),
        "{other}"
    );
    // and takes A once the user queues it
    let add = QueueEdit::Add {
        node: plan.node("A")?,
        at: Place::Bottom,
    };
    client.edit_queue("reef", &add).await?;
    let (other, failed) = second.call("next_task", json!({})).await?;
    assert!(!failed, "{other}");
    assert!(
        other.starts_with("Took `reef/central/A` for the loop in Claude Code process 4243."),
        "{other}"
    );
    // with C done, the first has nothing to take: A is the other loop's, and B waits on it
    let (done, failed) = first
        .call("status", json!({"id": "C", "status": "done"}))
        .await?;
    assert!(!failed, "{done}");
    let (nothing, failed) = first.call("next_task", json!({})).await?;
    assert!(!failed, "{nothing}");
    assert!(
        nothing.starts_with(
            "Nothing queued is ready to take for the loop in Claude Code process 4242, which \
             takes only the user's queue: the user queues a node with `reef queue add <ID>`, or \
             from reef's app.\n\nHeld by other loops (1):\n  reef/central/A  by the loop in \
             Claude Code process 4243\n"
        ),
        "{nothing}"
    );
    assert!(nothing.contains("Skipped in the queue (1):"), "{nothing}");
    assert!(nothing.contains("needs A (in-progress)"), "{nothing}");
    // and the loops say which node each holds
    let loops = client.project_loops("reef").await?;
    let held: Vec<(Pane, Option<String>)> = loops
        .into_iter()
        .map(|feeding| (feeding.pane, feeding.node.map(|node| node.id)))
        .collect();
    assert_eq!(
        held,
        [
            (here, Some("C".to_string())),
            (there, Some("A".to_string()))
        ]
    );
    Ok(())
}

/// The comments tool lists a node's open threads whole, each comment with who wrote it, and
/// reads; the reply and resolve tools write as Claude, resolve linking the thread's own node's
/// latest revision, and a thread that isn't there is a tool error saying so
#[tokio::test]
async fn comment_tools_list_threads_and_answer_as_claude() -> anyhow::Result<()> {
    // a twin with `reef/central` listed, and C1 started and captured once
    let ax = common::Fx::memory("mcp-comments").await?.api().await?;
    let mut session = Session::open(&ax).await?;
    let yaml = "id: C1\ntitle: C1 Some work\ndescription:\n  why: Without C1, something is \
                missing.\n  what: With C1, it is there.\n";
    let (put, failed) = session.call("put", json!({"yaml": yaml})).await?;
    assert!(!failed, "{put}");
    let node = ax.plan.node("C1")?;
    let start = reef_api::StartWork {
        start: common::work_cases::start_in(&ax.repo, "C1", 'a'),
        replaces: None,
    };
    let (_, started): (_, reef_api::Started) = ax
        .client
        .post(&reef_api::paths::node_work(&node), &start)
        .await?;
    let reef_api::Started::Recorded { record, .. } = started else {
        anyhow::bail!("the start wasn't recorded: {started:?}");
    };
    let add = reef_api::AddCapture {
        pinned: record.start.pinned.clone(),
        shas: reef_api::CaptureShas {
            head: "d".repeat(40),
            tree: "e".repeat(40),
            merge_base: None,
            base: record.start.start_tree.clone(),
        },
        conflicts: Vec::new(),
        files: vec![common::work_cases::added_file("src/a.rs", "one\ntwo\n")],
        resolves: Vec::new(),
        commits: Vec::new(),
        draft: false,
    };
    let (_, _): (_, reef_api::Captured) = ax
        .client
        .post(&reef_api::paths::captures(&node), &add)
        .await?;
    // none open yet, then two threads the user started
    let (listed, failed) = session.call("comments", json!({})).await?;
    assert_eq!(
        (listed.as_str(), failed),
        ("`reef/central` has no open comment threads\n", false)
    );
    let mut numbers = Vec::new();
    for body in ["Why one?", "And two?"] {
        let new = reef_api::NewThread {
            target: reef_api::Target::Node,
            body: body.to_string(),
            by: reef_api::Writer::User,
            review: false,
        };
        let (_, commented): (_, reef_api::Commented) = ax
            .client
            .post(&reef_api::paths::node_comments(&node), &new)
            .await?;
        let reef_api::Commented::Added { thread, .. } = commented else {
            anyhow::bail!("the thread wasn't kept: {commented:?}");
        };
        numbers.push(thread.number);
    }
    // the node's open threads, whole
    let (listed, failed) = session.call("comments", json!({"id": "C1"})).await?;
    assert!(!failed, "{listed}");
    assert!(
        listed.starts_with("`reef/central/C1` has 2 open comment threads:"),
        "{listed}"
    );
    assert!(
        listed.contains(&format!(
            "#{} on `reef/central/C1`, the node as a whole: open\n    #{} by tester:\n        \
             Why one?",
            numbers[0], numbers[0]
        )),
        "{listed}"
    );
    // and it ends with how to answer them: a reply first, then both in the commit's trailer
    assert!(
        listed.contains(&format!(
            "To answer the threads that want one (#{}, #{}): Before committing, reply in each \
             thread you answer with a change",
            numbers[0], numbers[1]
        )),
        "{listed}"
    );
    assert!(
        listed.contains(&format!(
            "`--trailer 'Reef-Resolves: {}, {}'`",
            numbers[0], numbers[1]
        )),
        "{listed}"
    );
    // a question back leaves the first open, its last word Claude's
    let (replied, failed) = session
        .call("reply", json!({"thread": numbers[0], "body": "Which one?"}))
        .await?;
    assert!(!failed, "{replied}");
    let client = client_of(&ax)?;
    let first = client.thread(&ax.plan, numbers[0]).await?.unwrap();
    assert!(first.is_open() && !first.wants_answer());
    assert_eq!(first.comments[1].author.by, reef_api::Writer::Claude);
    // the second resolved with no change, linking C1's latest revision, after Claude's reply
    let (resolved, failed) = session
        .call(
            "resolve",
            json!({"thread": numbers[1], "reply": "Two is the count."}),
        )
        .await?;
    assert!(!failed, "{resolved}");
    assert!(
        resolved.ends_with(&format!(
            "resolved #{} of `reef/central`, answered by revision 1 of `reef/central/C1`\n",
            numbers[1]
        )),
        "{resolved}"
    );
    let second = client.thread(&ax.plan, numbers[1]).await?.unwrap();
    assert!(!second.is_open());
    assert_eq!(second.resolved_by().map(|by| by.revision), Some(1));
    assert_eq!(second.comments[1].author.by, reef_api::Writer::Claude);
    // listing every thread shows the resolved one too
    let (all, _) = session.call("comments", json!({"all": true})).await?;
    assert!(all.contains("the node as a whole: resolved"), "{all}");
    // and a thread that isn't there is an error the tool says
    let (missing, failed) = session.call("resolve", json!({"thread": 99})).await?;
    assert!(failed);
    assert!(missing.contains("has no comment thread 99"), "{missing}");
    Ok(())
}

/// In a project of several plans, a session's tools take a bare id in the plan its pane's loop
/// is held to, a plan named in full in its own project, and a session with no loop is told
/// which form `plan` takes
#[tokio::test]
async fn tools_take_a_bare_id_in_their_loops_plan() -> anyhow::Result<()> {
    // a twin with `reef/central` listed, a second plan beside it, and a node in that plan
    let ax = common::Fx::memory("mcp-loops-plan").await?.api().await?;
    let client = client_of(&ax)?;
    let other = PlanName::new("reef", "other")?;
    client.add_plan(&other).await?;
    let mut loose = Session::open(&ax).await?;
    let yaml = "id: X\ntitle: X Some work\ndescription:\n  why: Without X, something is \
                missing.\n  what: With X, it is there.\n";
    let (put, failed) = loose
        .call("put", json!({"yaml": yaml, "plan": "other"}))
        .await?;
    assert!(!failed, "{put}");
    // with no loop, a bare id is refused, saying to name the plan by its name alone
    let (refused, failed) = loose.call("get", json!({"id": "X"})).await?;
    assert!(failed, "{refused}");
    assert!(
        refused.contains("by its name alone, such as `central`"),
        "{refused}"
    );
    // the plan named in full, in its own project, is taken, and one of another isn't
    let (got, failed) = loose
        .call("get", json!({"id": "X", "plan": "reef/other"}))
        .await?;
    assert!(!failed, "{got}");
    assert!(got.contains("id: X"), "{got}");
    let (refused, failed) = loose
        .call("get", json!({"id": "X", "plan": "shoal/other"}))
        .await?;
    assert!(failed, "{refused}");
    // a session in a pane whose loop is held to `other` takes the bare id there
    let pane = Pane::Claude { pid: 5150 };
    let start = EditLoop {
        pane: pane.clone(),
        edit: LoopEdit::Start {
            project: "reef".to_string(),
            plan: Some("other".to_string()),
            session: None,
            width: None,
            opens: None,
            pid: None,
        },
    };
    client.edit_loop(&start).await?;
    let mut held = Session::open_in(&ax, Some(pane)).await?;
    let (got, failed) = held.call("get", json!({"id": "X"})).await?;
    assert!(!failed, "{got}");
    assert!(got.contains("id: X"), "{got}");
    let (status, failed) = held
        .call("status", json!({"id": "X", "status": "in-progress"}))
        .await?;
    assert!(!failed, "{status}");
    Ok(())
}

/// next_task hands a node the notes that bear on it, linking it, its doc or a path its text
/// names, then up to five more its title and why find, each by name and description, before the
/// steps that finish it, which ask what it taught (C175)
#[tokio::test]
async fn next_task_hands_a_node_its_notes() -> anyhow::Result<()> {
    // a twin with `reef/central` listed, and a session in a Claude Code process of its own
    let ax = common::Fx::memory("mcp-next-task-notes")
        .await?
        .api()
        .await?;
    let client = client_of(&ax)?;
    let here = Pane::Claude { pid: 4252 };
    let mut session = Session::open_in(&ax, Some(here.clone())).await?;
    // a page with a section for A's doc to name
    let page = reef_service::PageEdit::Put {
        page: reef_api::PageWrite::new("design/ibis.md", "# Ibis\n\n## Rows\n\nThe rows.\n"),
        read: None,
    };
    ax.service
        .edit_page(&ax.plan, page, &reef_api::NOBODY)
        .await?;
    // A, whose doc is that section and whose details name a file, and B
    let a = "id: A\ntitle: A Ibis rows sent together\ndocs: [design/ibis.md#rows]\n\
             description:\n  why: Wading ibises flood the heron ledger with rows.\n  what: \
             Rows go out together.\n  details: Change `src/ledger.rs`.\n";
    let b = "id: B\ntitle: B Other work\ndescription:\n  why: Without B, something is \
             missing.\n  what: With B, it is there.\n";
    for yaml in [a, b] {
        let (put, failed) = session.call("put", json!({"yaml": yaml})).await?;
        assert!(!failed, "{put}");
    }
    // notes linking A, its page, the file it names (the project's), and B
    let note = |name: &str, description: &str, links: &[&str], body: &str| {
        let links: String = links.iter().map(|link| format!("- {link}\n")).collect();
        format!(
            "---\nname: {name}\ntype: gotcha\ndescription: {description}\nlinks:\n{links}---\n\
             {body}\n"
        )
    };
    let bearing = [
        (
            note("by-node", "Linked to A", &["node:A"], "Its node."),
            "plan",
        ),
        (
            note("by-page", "On the page", &["design/ibis.md"], "Its page."),
            "plan",
        ),
        (
            note("by-path", "On the file", &["src/ledger.rs"], "Its file."),
            "project",
        ),
        (
            note("on-b", "Linked to B", &["node:B"], "Unrelated entirely."),
            "plan",
        ),
    ];
    for (text, scope) in &bearing {
        let (put, failed) = session
            .call("note", json!({"text": text, "scope": scope}))
            .await?;
        assert!(!failed, "{put}");
    }
    // and six that link nothing but share A's words, of which five are found
    for n in 1..=6 {
        let text = format!(
            "---\nname: found-{n}\ntype: finding\ndescription: Heron ledger {n}\n---\nIbises \
             wading through the heron ledger.\n"
        );
        let (put, failed) = session.call("note", json!({"text": text})).await?;
        assert!(!failed, "{put}");
    }
    // A queued, and a loop in the session's pane
    let add = QueueEdit::Add {
        node: ax.plan.node("A")?,
        at: Place::Bottom,
    };
    client.edit_queue("reef", &add).await?;
    let start = EditLoop {
        pane: here.clone(),
        edit: LoopEdit::Start {
            project: "reef".to_string(),
            plan: None,
            session: None,
            width: None,
            opens: None,
            pid: None,
        },
    };
    client.edit_loop(&start).await?;
    // next_task takes A
    let (took, failed) = session.call("next_task", json!({})).await?;
    assert!(!failed, "{took}");
    assert!(took.starts_with("Took `reef/central/A`"), "{took}");
    // the three that bear on it first, by name, each with its type, any wider scope and its
    // description, and never B's
    let bear = took
        .find(
            "Notes that bear on it, linking it, its docs or a path it names (3):\n\
             - by-node (gotcha): Linked to A\n\
             - by-page (gotcha): On the page\n\
             - by-path (gotcha, project): On the file\n",
        )
        .unwrap_or_else(|| panic!("no bearing notes: {took}"));
    assert!(!took.contains("on-b"), "{took}");
    // then five found by its title and why, none listed twice
    let found = took
        .find("Notes its title and why find (5):\n")
        .unwrap_or_else(|| panic!("no found notes: {took}"));
    assert!(bear < found, "{took}");
    let listed: Vec<&str> = took[found..]
        .lines()
        .skip(1)
        .take_while(|line| line.starts_with("- "))
        .collect();
    assert_eq!(listed.len(), 5, "{took}");
    for line in &listed {
        assert!(line.starts_with("- found-"), "{took}");
        assert!(line.contains(" (finding): Heron ledger "), "{took}");
    }
    assert_eq!(took.matches("- by-node ").count(), 1, "{took}");
    // how to read one, before the steps that finish it, which ask what it taught
    let read = took
        .find("Read one with reef's notes tool by its name, or `reef note get <NAME>`.\n")
        .unwrap_or_else(|| panic!("no way to read one: {took}"));
    let steps = took
        .find("How to finish it:\n")
        .unwrap_or_else(|| panic!("no steps: {took}"));
    assert!(found < read && read < steps, "{took}");
    assert!(took[steps..].contains(&reef::task::learned("A")), "{took}");
    Ok(())
}
