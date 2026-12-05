//! reef's commands: projects, plans and nodes, each a few calls to the JSON API
//!
//! ```text
//! reef [--conf PATH] project add <NAME> [--repo DIR]
//! reef [--conf PATH] project add <NAME> --url URL [--branch NAME] [--token | --token-file PATH] [--token-user NAME]
//! reef [--conf PATH] project token [--token-file PATH] [--user NAME] [--remove] [--project NAME]
//! reef [--conf PATH] project ls
//! reef [--conf PATH] project show [--project NAME]
//! reef [--conf PATH] plan new <NAME> [--project NAME]
//! reef [--conf PATH] plan ls [--long] [--project NAME]
//! reef [--conf PATH] plan rm <NAME> [--yes] [--project NAME]
//! reef [--conf PATH] node put [FILE] [--project NAME] [--plan NAME]
//! reef [--conf PATH] node get <ID> [--md] [--project NAME] [--plan NAME]
//! reef [--conf PATH] node rm <ID>... [--project NAME] [--plan NAME]
//! reef [--conf PATH] node capture [ID] [--project NAME] [--plan NAME]
//! reef [--conf PATH] page ls [--scope S] [--project NAME] [--plan NAME]
//! reef [--conf PATH] page get <PATH> [--scope S] [--project NAME] [--plan NAME]
//! reef [--conf PATH] page put <PATH> [FILE] [--scope S] [--project NAME] [--plan NAME]
//! reef [--conf PATH] page rm <PATH> [--scope S] [--project NAME] [--plan NAME]
//! reef [--conf PATH] start [--plan NAME] [--pane KEY] [--session ID] [--width N] [--no-open] [--project NAME]
//! reef [--conf PATH] take [NODE] [--here] [--base BRANCH] [--restart] [--pane KEY] [--project NAME] [--plan NAME]
//! reef [--conf PATH] stop [--pane KEY]
//! reef [--conf PATH] attach [--plan NAME] [--project NAME]
//! reef [--conf PATH] detach
//! reef [--conf PATH] join [NODE] [--pane KEY] [--project NAME]
//! reef [--conf PATH] work [ID] [--project NAME] [--plan NAME]
//! reef [--conf PATH] test [ARGS]...
//! reef [--conf PATH] comment ls [--node ID] [--all] [--project NAME] [--plan NAME]
//! reef [--conf PATH] comment reply <N> <TEXT> [--project NAME] [--plan NAME]
//! reef [--conf PATH] comment resolve <N> [--node ID] [--revision N] [--reply TEXT] [--project NAME] [--plan NAME]
//! reef [--conf PATH] status <ID> <STATUS> [--project NAME] [--plan NAME]
//! reef [--conf PATH] accept <ID> [<N> <STATUS> [--test TEST]] [--project NAME] [--plan NAME]
//! reef [--conf PATH] check [--project NAME] [--plan NAME]
//! reef [--conf PATH] next [--project NAME] [--plan NAME]
//! reef [--conf PATH] queue add <ID> [--top | --bottom | --before ID | --after ID] [--project NAME] [--plan NAME]
//! reef [--conf PATH] queue move <ID> (--top | --bottom | --before ID | --after ID) [--project NAME] [--plan NAME]
//! reef [--conf PATH] queue rm <ID>... [--project NAME] [--plan NAME]
//! reef [--conf PATH] queue ls [--project NAME]
//! reef [--conf PATH] loop pause [--pane KEY]
//! reef [--conf PATH] loop ls [--project NAME]
//! reef [--conf PATH] loop log [--older CURSOR | --all] [--project NAME]
//! reef [--conf PATH] loop release <NODE> [--project NAME]
//! reef [--conf PATH] loop run [--start] [--claude PATH] [--permission-mode MODE] [--plan NAME] [--project NAME] [-- ARGS...]
//! reef [--conf PATH] loop start|stop|take|attach|detach ...   # the older names of start, stop, take, join and detach
//! reef [--conf PATH] hook session-start [--pane KEY]
//! reef [--conf PATH] hook post-commit
//! reef [--conf PATH] hook post-rewrite <KIND>
//! reef [--conf PATH] hook post-merge [SQUASH]
//! reef [--conf PATH] hook post-tool-use
//! reef [--conf PATH] hook stop [--pane KEY]
//! reef [--conf PATH] hook clear --pane KEY --session ID --pid PID [--holds NODE] [--acted NODE] [--clear] [--paused] [--wait]
//! reef [--conf PATH] hook follow --session ID --pid PID --claude ID --pane KEY --project NAME --cwd DIR --inbox PATH [--plan NAME] [--transcript PATH]
//! reef [--conf PATH] hook worktree-create
//! reef [--conf PATH] hook worktree-remove
//! reef [--conf PATH] code ingest [--project NAME]
//! reef [--conf PATH] code ls [FILE] [--commit REV] [--project NAME] [--plan NAME]
//! reef [--conf PATH] code show <FILE[::NAME]> [--commit REV] [--project NAME] [--plan NAME]
//! reef [--conf PATH] mcp [--project NAME] [--plan NAME]
//! reef [--conf PATH] import [BOOK] [--replace] [--project NAME] [--plan NAME]
//! reef [--conf PATH] export <DIR> [--replace] [--project NAME] [--plan NAME]
//! reef [--conf PATH] login [--user NAME] [--password-file PATH] [--label TEXT]
//! reef [--conf PATH] logout
//! reef [--conf PATH] whoami
//! reef [--conf PATH] user add <NAME> [--admin] [--password-file PATH]
//! reef [--conf PATH] user ls
//! reef [--conf PATH] user passwd [NAME] [--password-file PATH] [--current-file PATH]
//! reef [--conf PATH] user rm <NAME>
//! reef [--conf PATH] token ls [--user NAME]
//! reef [--conf PATH] token revoke [ID]... [--others]
//! reef [--conf PATH] preference ls
//! reef [--conf PATH] preference set <KEY> <VALUE> [--project [NAME] | --plan [PLAN]] [--everyone]
//! reef [--conf PATH] preference clear <KEY> [--project [NAME] | --plan [PLAN]] [--everyone]
//! reef skill [DIR] [--print]
//! reef claude install [DIR]
//! reef version [--json]
//! reef [--conf PATH] update [--check] [--force]
//! ```
//!
//! The working directory picks the project: the registered project whose repo holds it, its main
//! repo's for a linked worktree. `--project` names one instead. A node's plan is the project's
//! only plan, unless `--plan` names one, and so is a page's. `take --here` and `node capture`
//! read the checkout they run in, which must be the project's repo or a linked worktree of it,
//! and a capture's node must be worked there. `comment ls` lists a plan's open threads, or a
//! node's, and `comment resolve` links the latest revision of the node the working directory's
//! worktree is on, unless `--node` names one. `next` and the queue span the project's plans,
//! and `--plan` narrows `next` to one. `start`, `stop`, `take`, `join` and `loop` work on the
//! loop of the pane they run in, zellij's or tmux's or else the Claude Code
//! process that ran them, unless `--pane` names one, and a loop spans the project's plans unless
//! `--plan` names one. `start`, typed in a Claude Code session as `! reef start`, starts the
//! pane's loop, asks the session for the queue's first node at once, and attaches the session
//! to central reef. A loop takes only the user's queue, and in zellij or tmux it waits for a
//! node to be queued once the queue is empty. `take`, as the MCP tool next_task, takes the
//! loop's next node and starts it in the working directory's checkout, or the next group for a
//! loop `--width` made wider than one. `take <NODE>` works that node next, named by its id or its
//! full name, in a loop of its own where the pane has none, and outside Claude Code, or with
//! `--here`, records its start in this checkout alone. `join` has the session it runs in work a
//! group's member, in a worktree of its own, and `hook worktree-create` makes that worktree for
//! `claude -w <id>`. `attach` attaches the Claude Code session it is typed in to central reef, as
//! `detach` lets go of it, and `loop run` runs a loop's sessions headless. `loop start`, `stop`,
//! `take`, `attach` and `detach` are the older names of `start`, `stop`, `take`, `join` and
//! `detach`, and do the same, as `start <ID>` still records a node's start here, as `take <ID>
//! --here` does. The capture hooks work on the node the working directory's worktree is on, and do
//! nothing where there is none. `test` runs `cargo test` with every argument after it, as typed,
//! and tells the run to the project the working directory picks, on the node its worktree is on,
//! where central reef answers; reef's own options go before it. `import` picks the project the book
//! is in, and lists the plan `--plan` names if it isn't listed. `export` picks the project the new
//! book's directory is in. `skill` writes into the repo that holds its directory, and `claude
//! install` into the checkout that holds its directory, and neither needs reef's config or its
//! service, nor does `version`, which prints the build this binary is. Every command sends the token `login` kept for the service, from the file
//! `--credentials` names, else `$REEF_TOKEN`, else the file `$REEF_CREDENTIALS` names, else
//! `$XDG_CONFIG_HOME/reef/credentials.toml`. A stamped `reef` that reads a newer build of
//! itself in an answer starts `reef update --auto` in the background, unless `[client] update`
//! is false, and `update` swaps this binary for the service's build by hand.

use clap::{Args, Parser, Subcommand};
use reef_api::work::on_worktree;
use reef_api::{
    AddedProject, Attach, BranchFetched, Branched, DocsNamed, Fetched, NewToken, Pane, PlanInfo,
    PlanRemoved, PlanSummary, Project, ProjectRemoved, PushSecret, SessionState, TokenSet,
    TokenShown, WorkRecord, Writer,
};
use reef_api::{GREP_LIMIT, GrepQuery, SEARCH_LIMIT, SearchQuery, Within};
use reef_api::{NOTE_SCOPES, NoteScope, PAGE_SCOPES, PageScope};
use reef_model::{Book, BookFrom, BookItem, Met, NodeName, PlanName, Status};
use reef_render::chapters::shown_docs;
use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use crate::attachment;
use crate::capture;
use crate::claude;
use crate::clear;
use crate::client::Client;
use crate::code;
use crate::comment;
use crate::conf::Conf;
use crate::export;
use crate::follow;
use crate::git::Checkout;
use crate::grep;
use crate::history;
use crate::hook;
use crate::import;
use crate::login;
use crate::loops;
use crate::mcp::{self, Tools};
use crate::memories;
use crate::node;
use crate::note;
use crate::open;
use crate::page;
use crate::preference::{self, ScopePick};
use crate::promotion;
use crate::queue;
use crate::run as runner;
use crate::search::{self, Knowledge};
use crate::skill;
use crate::start;
use crate::task;
use crate::tie;
use crate::title;
use crate::update;
use crate::work;

/// reef's terminal client: projects, plans and nodes, through the service's JSON API
#[derive(Debug, Parser)]
#[command(name = "reef", version, about)]
pub struct Cli {
    /// reef's config, else `$REEF_CONFIG`, else `$XDG_CONFIG_HOME/reef/config.toml`
    #[arg(long, global = true, value_name = "PATH")]
    pub conf: Option<PathBuf>,
    /// reef's credentials file, else `$REEF_TOKEN`, else `$REEF_CREDENTIALS`, else
    /// `$XDG_CONFIG_HOME/reef/credentials.toml`
    #[arg(long, global = true, value_name = "PATH")]
    pub credentials: Option<PathBuf>,
    /// What to do
    #[command(subcommand)]
    pub command: Command,
    /// Whether a person at a terminal can be asked to confirm, else whether standard input and
    /// standard error are both a terminal
    ///
    /// No argument sets it. A caller that runs `reef` in its own process, such as a test, sets
    /// it so a confirmation is never waited on.
    #[arg(skip)]
    pub interactive: Option<bool>,
}

impl Cli {
    /// Parses a command line, the program's name first, without clap in the caller's tree
    ///
    /// # Arguments
    ///
    /// * `args` - The command line, such as `["reef", "plan", "ls"]`
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::Cli;
    ///
    /// let cli = Cli::from_args(["reef", "plan", "new", "central"]).unwrap();
    /// assert_eq!(cli.conf, None);
    /// ```
    pub fn from_args<I, T>(args: I) -> Result<Cli, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        // `reef test`'s arguments are kept as typed, a leading `--` clap takes included
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        let cli = <Cli as Parser>::try_parse_from(&args)?;
        Ok(cli.typed(&args))
    }

    /// Parses a command line, the program's name first, printing usage and exiting on one it
    /// can't read, as clap's own parse does
    ///
    /// # Arguments
    ///
    /// * `args` - The command line, such as `std::env::args_os()`
    pub fn parse_args<I, T>(args: I) -> Cli
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        // `reef test`'s arguments are kept as typed, a leading `--` clap takes included
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        <Cli as Parser>::parse_from(&args).typed(&args)
    }

    /// The command line as parsed, `reef test`'s arguments replaced by those typed after
    /// `test`, since clap takes a `--` that comes first, which cargo needs to see
    ///
    /// # Arguments
    ///
    /// * `args` - The command line, the program's name first
    fn typed(mut self, args: &[OsString]) -> Cli {
        if let Command::Test { args: parsed, .. } = &mut self.command
            && let Some(typed) = test_tail(args)
        {
            *parsed = typed;
        }
        self
    }
}

/// The arguments typed after `test`, past reef's own options, if the command is `reef test`
///
/// # Arguments
///
/// * `args` - The command line, the program's name first
fn test_tail(args: &[OsString]) -> Option<Vec<OsString>> {
    let mut rest = args.iter().skip(1);
    while let Some(arg) = rest.next() {
        match arg.to_str() {
            // reef's own options, and the value each takes
            Some("--conf" | "--credentials") => {
                rest.next();
            }
            Some(option)
                if option.starts_with("--conf=") || option.starts_with("--credentials=") => {}
            // the command, and everything after it, as typed
            Some("test") => return Some(rest.cloned().collect()),
            _ => return None,
        }
    }
    None
}

/// reef's commands
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Set reef working in this Claude Code session, typed as `! reef start`: start the pane's
    /// loop on the user's queue, ask for its first node at once, and attach the session to
    /// central reef
    ///
    /// The loop takes the queue's nodes one after another, each in a fresh context, and stops at
    /// the queue's end. In zellij or tmux it then waits, typing nothing and spending no tokens,
    /// until a node is queued, and takes it. A paused loop is set running again, moving on to the
    /// next node when it is between nodes.
    Start {
        /// A node's id: the older `reef start <ID>`, which records its start in this checkout as
        /// `reef take <ID> --here` does
        #[arg(hide = true, value_name = "ID")]
        id: Option<String>,
        /// The branch other work comes in on, for the older `reef start <ID>`
        #[arg(long, hide = true, value_name = "BRANCH", requires = "id")]
        base: Option<String>,
        /// Start a node started already again, for the older `reef start <ID>`
        #[arg(long, hide = true, requires = "id")]
        restart: bool,
        /// The pane, and what the loop starts with
        #[command(flatten)]
        start: StartArgs,
    },
    /// Work a node next in this session, typed as `! reef take <NODE>`, or take the loop's next
    /// node as the MCP tool next_task does
    ///
    /// A pane with no loop starts one holding the node alone, which stops once it is done. A loop
    /// holding none, or between nodes, holds it at once, and one mid-node takes it next. Outside
    /// Claude Code, or with `--here`, it records the node's start in this checkout instead.
    Take(TakeArgs),
    /// Stop this pane's loop, letting go of the node it holds
    Stop {
        /// The pane, as `reef loop ls` prints it, else this one
        #[arg(long, value_name = "KEY")]
        pane: Option<String>,
    },
    /// Attach the Claude Code session this is typed in to central reef, as `! reef attach`, so
    /// its app shows the session's transcript as it works
    ///
    /// The session is answered in its terminal as ever. `reef start` attaches it too, so this is
    /// for watching a session that isn't working the loop.
    Attach {
        /// The project and plan the session is shown with, if not the working directory's
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Detach the Claude Code session this is typed in from central reef, as `! reef detach`
    Detach,
    /// Work a member of a loop's group in the session this runs in, typed as `! reef join`: its
    /// worktree made from this checkout, the node started there and this pane joined to it
    Join(JoinArgs),
    /// Register, list and show projects
    #[command(subcommand)]
    Project(ProjectCommand),
    /// List a plan in a project, and list a project's plans
    #[command(subcommand)]
    Plan(PlanCommand),
    /// Put, get and remove a plan's nodes as YAML
    #[command(subcommand)]
    Node(NodeCommand),
    /// List, put, get and remove a plan's own pages as markdown
    ///
    /// A plan's pages lie over its repo's files, and nodes link to them as they do to the repo's.
    #[command(subcommand)]
    Page(PageCommand),
    /// List, put, get and remove a plan's notes, each one fact its sessions and users want the
    /// next to know
    ///
    /// A note is a gotcha, recipe, finding, decision, reference or feedback, with links to the
    /// nodes, pages, notes and files it bears on. Markdown links one as `note:<name>`.
    #[command(subcommand)]
    Note(NoteCommand),
    /// Search the project's knowledge, ranked by BM25 and by meaning: nodes, page sections,
    /// design choices, session decisions and notes, each hit led by its link with a snippet of
    /// its text
    ///
    /// A plan's search sees its own, its project's and your own notes, the nearest of each name,
    /// and `--all-plans` every plan's. Words are matched lowercased and stemmed, so "decisions"
    /// finds "decision", and a word in a title outranks the same word in a body. The filters only
    /// leave hits out.
    ///
    /// `--in code` searches the code instead: every item at the head of the branch the plan
    /// follows, by its path, signature, doc comments and source, a camel-case name by its parts
    /// too, each hit led by its `code:<file>::<name>` link.
    Search {
        /// The words to look for
        #[arg(required = true, value_name = "WORDS")]
        words: Vec<String>,
        /// Search every plan of the project, rather than the picked plan's own, its project's and
        /// yours
        #[arg(long, conflicts_with = "plan")]
        all_plans: bool,
        /// The one scope a hit may be kept in: `plan`, its `project`, or `mine`
        #[arg(long, value_name = "SCOPE", value_parser = note_scope_parser())]
        scope: Option<NoteScope>,
        /// The one kind of node a hit may be, such as feature, issue or spike
        #[arg(long, value_name = "KIND")]
        kind: Option<String>,
        /// The one type of note a hit may be: gotcha, recipe, finding, decision, reference or
        /// feedback
        #[arg(long = "type", value_name = "TYPE")]
        note_type: Option<String>,
        /// The one status a node hit may have written: todo, in-progress, done or blocked
        #[arg(long, value_name = "STATUS", value_parser = work::parse_status)]
        status: Option<Status>,
        /// The one kind of document a hit may be: nodes, docs (page sections and design
        /// choices), notes or decisions; or code, the items at the head of the plan's branch,
        /// which no other search lists
        #[arg(long = "in", value_name = "WHAT", value_parser = within_parser(&Within::ALL))]
        within: Option<Within>,
        /// How many hits to print at most, from 1 to 100
        #[arg(long, value_name = "N", default_value_t = SEARCH_LIMIT)]
        limit: usize,
        /// The plan to search, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Grep the project's knowledge line by line, as ripgrep greps files: nodes, page sections,
    /// design choices, session decisions and notes, each line led by its link
    ///
    /// It reads the same documents a search ranks, scoped and filtered as a search is, and
    /// matches what was written of each: a node's title, why, what and details and body, a note's
    /// name, description and body, a section's heading and text. A match prints as
    /// `note:schema-pins:3:text` and a line of context as `note:schema-pins-4-text`, with `--`
    /// between groups that don't meet. With `--all-plans`, a plan's own line leads with its plan.
    Grep {
        /// The regex to match each line against, or with `-F` the text; a pattern starting with
        /// `-` goes after `--`
        #[arg(value_name = "PATTERN")]
        pattern: String,
        /// Match case-insensitively
        #[arg(short = 'i', long)]
        ignore_case: bool,
        /// Match the pattern as plain text, not a regex
        #[arg(short = 'F', long)]
        fixed_strings: bool,
        /// Match only whole words
        #[arg(short = 'w', long)]
        word_regexp: bool,
        /// Show N lines either side of each match, up to 20
        #[arg(short = 'C', long, value_name = "N")]
        context: Option<usize>,
        /// Grep every plan of the project, rather than the picked plan's own, its project's and
        /// yours
        #[arg(long, conflicts_with = "plan")]
        all_plans: bool,
        /// The one scope a matched document may be kept in: `plan`, its `project`, or `mine`
        #[arg(long, value_name = "SCOPE", value_parser = note_scope_parser())]
        scope: Option<NoteScope>,
        /// The one kind of node a matched document may be, such as feature, issue or spike
        #[arg(long, value_name = "KIND")]
        kind: Option<String>,
        /// The one type of note a matched document may be: gotcha, recipe, finding, decision,
        /// reference or feedback
        #[arg(long = "type", value_name = "TYPE")]
        note_type: Option<String>,
        /// The one status a matched node may have written: todo, in-progress, done or blocked
        #[arg(long, value_name = "STATUS", value_parser = work::parse_status)]
        status: Option<Status>,
        /// The one kind of document a matched one may be: nodes, docs (page sections and design
        /// choices), notes or decisions
        #[arg(long = "in", value_name = "WHAT", value_parser = within_parser(&Within::KNOWLEDGE))]
        within: Option<Within>,
        /// How many matching lines to print at most, from 1 to 1000
        #[arg(long, value_name = "N", default_value_t = GREP_LIMIT)]
        limit: usize,
        /// The plan to grep, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Promote one of a plan's notes, pages, done features or issues to its project, or leave
    /// one its merge listed, or list what is left with `ls`
    ///
    /// A merge onto the project's own branch promotes what was flagged `promote` and lists the
    /// rest. An item is named by its link: `note:<name>`, `node:<ID>` or a page's path. A note or
    /// a page goes over the project's of its name, and a feature or an issue is kept as one of
    /// the project's register entries, which outlive the plan.
    Promote(PromoteArgs),
    /// List the features and issues a project's plans promoted to its registers
    #[command(subcommand)]
    Register(RegisterCommand),
    /// List, put, get and remove a node's attachments: screenshots and asciinema casts
    ///
    /// A node's text draws one as `![alt](attach:<name>)`, and a criterion names those that show
    /// it met in its `evidence`.
    #[command(subcommand)]
    Attachment(AttachmentCommand),
    /// Show a node's work record: where its work happens and what it started from
    ///
    /// Without an id, the node this worktree is on: the one started here last, in any of the
    /// project's plans.
    Work {
        /// The node's id, else the node this worktree is on
        id: Option<String>,
        /// The plan a node named is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Run `cargo test` with these arguments, as given, telling central reef how far it has got
    ///
    /// Its output is cargo's, through a pty where a terminal watches, and it exits with cargo's
    /// code. Each test binary's tests are counted before any runs, and the run is told on the
    /// node this worktree is on. Where no project is found or central reef doesn't answer, it
    /// says so once and the tests run as they would have. reef's own options go before `test`.
    ///
    /// `reef test --nextest [ARGS]` runs `cargo nextest run [ARGS]` instead, read from
    /// nextest's own lines, the run told as one binary of the total nextest says it starts.
    ///
    /// `reef test --map [ARGS]` runs `cargo nextest run [ARGS]` under coverage, and keeps the
    /// items each test ran in central reef at the commit HEAD is at. It needs the toolchain's
    /// llvm-tools (`rustup component add llvm-tools`).
    ///
    /// `reef test --affected[=BASE] [ARGS]` runs `cargo nextest run [ARGS]` of only the tests
    /// whose reach or coverage holds an item changed since BASE, else since the start of the
    /// node this worktree is on, else since HEAD. A changed or new test always runs, as does
    /// one no map knows; a changed file no map speaks for, or a macro's definition, runs its
    /// package's tests and its dependents', and a cargo file the whole suite. It says which maps
    /// it read, and how old each is.
    Test {
        /// Run `cargo nextest run` rather than `cargo test`, read from nextest's own lines; it
        /// goes first, before cargo's arguments
        #[arg(long)]
        nextest: bool,
        /// Run `cargo nextest run` under coverage, and keep the items each test ran at HEAD's
        /// commit; it goes first, before cargo's arguments
        #[arg(long)]
        map: bool,
        /// Run `cargo nextest run` of only the tests a change since BASE needs, else since the
        /// node's start, else since HEAD; it goes first, before cargo's arguments
        #[arg(long, value_name = "BASE", num_args = 0..=1, require_equals = true)]
        affected: Option<Option<String>>,
        /// cargo test's arguments, `--` and libtest's after it included, as typed
        #[arg(
            trailing_var_arg = true,
            allow_hyphen_values = true,
            value_name = "ARGS"
        )]
        args: Vec<OsString>,
    },
    /// List a plan's comment threads, reply in them, and resolve them by the changes that
    /// answered them
    #[command(subcommand)]
    Comment(CommentCommand),
    /// Set where a node's work stands: todo, in-progress, done or blocked
    ///
    /// A group's status is derived from its members, so only a member's is set.
    Status {
        /// The node's id
        id: String,
        /// Where its work now stands
        #[arg(value_name = "STATUS", value_parser = work::parse_status)]
        status: Status,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// List a node's acceptance criteria, or set whether one is met: met, unmet or todo
    ///
    /// Criteria are numbered from 1, in the order written. A performance criterion with a
    /// target is met or not by its metric's figures, so its status isn't set here.
    Accept {
        /// The node's id
        id: String,
        /// The criterion's number, from the list this prints without one
        #[arg(value_name = "N", requires = "met")]
        criterion: Option<usize>,
        /// Whether it is met
        #[arg(value_name = "STATUS", value_parser = work::parse_met)]
        met: Option<Met>,
        /// The test that checks it, such as `tests/scan.rs::dropped_client`
        #[arg(long, value_name = "TEST", requires = "criterion")]
        test: Option<String>,
        /// A screenshot or cast that shows it, attached to the node and named as the criterion's
        /// evidence; given again for each
        #[arg(long, value_name = "FILE", requires = "criterion")]
        attach: Vec<PathBuf>,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Print the plan's problems, as `mdbook-reef check` prints a book's, failing if it has any
    Check {
        /// The plan to check, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Print the work ready to start, the queue's first, then in plan order, and what the rest
    /// waits on
    ///
    /// In the plan `--plan` names, else the one the checkout picks, by its branch or the node
    /// its worktree is on, leaving the queue's entries of other plans out. Across the project's
    /// plans where nothing picks one, or with `--all`.
    Next {
        /// The plan to look in, if not the one the checkout picks
        #[command(flatten)]
        pick: PlanPick,
        /// Look across every plan of the project, whichever the checkout picks
        #[arg(long, conflicts_with = "plan")]
        all: bool,
    },
    /// Order the work to take first: the project's queue, which next follows
    #[command(subcommand)]
    Queue(QueueCommand),
    /// Import a book's plan into a plan as one revision: each node of its files a node of the
    /// plan, inline members and all, with its links leading from the repo's root
    ///
    /// The book is checked first, and one with any problem imports nothing. A plan named with
    /// `--plan` is listed if it isn't. A plan that has nodes loses those the book doesn't have,
    /// so it is replaced only with `--replace`.
    Import {
        /// The book's directory, which holds its `book.toml`
        #[arg(value_name = "BOOK", default_value = ".")]
        book: PathBuf,
        /// Replace the plan's nodes, if it has any
        #[arg(long)]
        replace: bool,
        /// The plan to import into, if not the project's only plan, and the project the book
        /// is in, if not the one its directory belongs to
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Export a plan to a new book: a file for each group, its members listed inline, with its
    /// links leading from the book's files
    ///
    /// The directory must be new or empty, and in the project's repo. Importing the book gives
    /// the plan back. With `--replace` it is a reef book instead, which the plan is written back
    /// over, keeping the book's files, its summary and its `book.toml`.
    Export {
        /// The directory to write the book in
        #[arg(value_name = "DIR")]
        dir: PathBuf,
        /// Write over the reef book in the directory, keeping its layout: each node's file, its
        /// summary and its `book.toml`
        #[arg(long)]
        replace: bool,
        /// The plan to export, if not the project's only plan, and the project it is in, if not
        /// the one the directory belongs to
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Pause, list and let go of the terminal loops that feed sessions their nodes, and run their
    /// sessions headless
    ///
    /// A loop is kept by the pane its session runs in, which every `/clear` keeps, so run these
    /// in the session's own pane, as `! reef loop pause`, or name one with `--pane`. `reef start`,
    /// `stop`, `take`, `join` and `detach` drive it, and `loop start`, `stop`, `take`, `attach`
    /// and `detach` are their older names.
    #[command(subcommand)]
    Loop(LoopCommand),
    /// Claude Code's and git's hooks, each of Claude Code's handed its event's input on
    /// standard input
    #[command(subcommand)]
    Hook(HookCommand),
    /// Send a commit's code to central reef, and read what it keeps: each file's items, their
    /// crate paths, spans, sources and fingerprints
    ///
    /// git's post-commit, post-rewrite and post-merge hooks ingest every commit, sending only the
    /// files the service lacks, so a plan reads the newest commit ingested on its branch.
    #[command(subcommand)]
    Code(CodeCommand),
    /// Read the ties of pages' and repo docs' sections to items of code, each stamped with its
    /// item's fingerprints by the writer's checkout (C187), confirm a flagged section still
    /// holds (C188), list the sections a node's change left behind (C189), and offer and accept
    /// the ties a text's names ask for (C190)
    ///
    /// `reef page put` stamps a page's sections' `code:` links, and git's post-commit hook a repo
    /// doc's when a commit changes it. A tie whose item changed, went or moved since it was
    /// stamped, at the newest commit ingested on the plan's branch, is flagged until its section
    /// is edited or confirmed.
    #[command(subcommand)]
    Link(LinkCommand),
    /// Serve get, check, next, next_task, put, status, accept, comments, reply and resolve as
    /// MCP tools over standard input and output, for Claude Code
    ///
    /// get, check, next and comments only read, and say so, so plan mode runs them without a
    /// prompt. next_task takes nodes for the loop of the pane the server runs in: its
    /// multiplexer's, else the Claude Code process that started it. reply and resolve write as
    /// Claude.
    Mcp {
        /// The project and plan the tools work in, if not the working directory's and its
        /// only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Write the Claude skill for central reef to `.claude/skills/reef` at the root of the repo
    /// that holds a directory, over the mdbook skill if it is there
    ///
    /// It teaches Claude to keep the plan in step with the work through reef's MCP tools and
    /// this CLI, and names the tools and commands of the reef that wrote it.
    Skill {
        /// A directory in the repo
        #[arg(value_name = "DIR", default_value = ".")]
        dir: PathBuf,
        /// Print its SKILL.md instead of writing it
        #[arg(long)]
        print: bool,
    },
    /// Set a repo up for Claude Code and the loop
    #[command(subcommand)]
    Claude(ClaudeCommand),
    /// Log in to the service: trade a user's name and password for a token, kept for every
    /// `reef` this user runs here
    ///
    /// The password is asked for on the terminal, never taken as an argument.
    Login {
        /// The user's name, else this host's user's
        #[arg(long, value_name = "NAME")]
        user: Option<String>,
        /// Read the password from a file's first line, or `-` for standard input
        #[arg(long, value_name = "PATH")]
        password_file: Option<PathBuf>,
        /// What the token is for, else `reef on <host>`
        #[arg(long, value_name = "TEXT")]
        label: Option<String>,
    },
    /// Log out of the service: revoke the token kept for it, and forget it here
    Logout,
    /// Say who the service takes this `reef` for, and whether it asks callers to sign in
    Whoami,
    /// Add, list and remove the service's users, and change their passwords
    #[command(subcommand)]
    User(UserCommand),
    /// List and revoke the tokens that sign a user in
    #[command(subcommand)]
    Token(TokenCommand),
    /// List, set and clear your preferences: how reef works for you, for everything you work or
    /// for a project or a plan
    #[command(subcommand)]
    Preference(PreferenceCommand),
    /// Print which build this `reef` is: its version, and the commit it was built from and that
    /// commit's date, if it was stamped with them
    ///
    /// A release's `reef` is stamped; one `cargo install` built is not.
    Version {
        /// Print it as JSON: `version`, `commit`, `committed` in seconds since the epoch, and
        /// `target`
        #[arg(long)]
        json: bool,
    },
    /// Replace this `reef` with the build the service hands its users, if it is newer
    ///
    /// A stamped `reef` does this by itself, in the background, when an answer names a newer
    /// build, unless `[client] update = false`. A build `cargo install` made is replaced only by
    /// hand. A reefadm release's own `reef` is left to `reefadm upgrade`.
    Update {
        /// Only say whether the service hands out a newer build, installing nothing
        #[arg(long, conflicts_with = "force")]
        check: bool,
        /// Install the service's build even if it isn't newer than this one
        #[arg(long)]
        force: bool,
        /// Run as the updater a command starts: quietly, newer builds alone
        #[arg(long, hide = true, conflicts_with_all = ["check", "force"])]
        auto: bool,
        /// Replace this file instead of this binary
        #[arg(long, hide = true, value_name = "PATH")]
        into: Option<PathBuf>,
    },
}

/// What can be done with the service's users
#[derive(Debug, Subcommand)]
pub enum UserCommand {
    /// Add a user: the first from the service's own host, who is an admin, and the rest as an
    /// admin
    Add {
        /// The new user's name
        name: String,
        /// Let them add other users
        #[arg(long)]
        admin: bool,
        /// Read their password from a file's first line, or `-` for standard input
        #[arg(long, value_name = "PATH")]
        password_file: Option<PathBuf>,
    },
    /// List every user, which only an admin may, each with who added them
    Ls,
    /// Print the log of acts on users, which only an admin may: who added or removed each, set
    /// a password or revoked a token, newest first, 200 acts at a time
    Log {
        /// How far back to print
        #[command(flatten)]
        paging: Paging,
    },
    /// Change a password: your own with your current one, or another user's as an admin, which
    /// revokes their tokens
    ///
    /// The passwords are asked for on the terminal, never taken as arguments.
    Passwd {
        /// The user whose password to set, else your own
        name: Option<String>,
        /// Read the new password from a file's first line, or `-` for standard input
        #[arg(long, value_name = "PATH")]
        password_file: Option<PathBuf>,
        /// Read your current password from a file's first line, or `-` for standard input
        #[arg(long, value_name = "PATH")]
        current_file: Option<PathBuf>,
    },
    /// Remove a user and revoke their tokens, which only an admin may, and never the last admin
    Rm {
        /// The user's name
        name: String,
    },
}

/// What can be done with the tokens that sign a user in
#[derive(Debug, Subcommand)]
pub enum TokenCommand {
    /// List your tokens, the one this `reef` sends marked, or another user's as an admin
    Ls {
        /// The user whose tokens to list, else your own
        #[arg(long, value_name = "NAME")]
        user: Option<String>,
    },
    /// Revoke tokens by their ids, as `reef token ls` shows them
    Revoke {
        /// The tokens' ids
        #[arg(required_unless_present = "others")]
        ids: Vec<String>,
        /// Revoke every token of yours but the one this `reef` sends
        #[arg(long, conflicts_with = "ids")]
        others: bool,
    },
}

/// What can be done with your preferences
#[derive(Debug, Subcommand)]
pub enum PreferenceCommand {
    /// List each preference's value for the plan the checkout picks, and where it comes from,
    /// then every preference you set
    Ls,
    /// Set a preference: your own for everything, or an override for a project or a plan, the
    /// most specific of which wins, or as an admin one for everyone working a project or a plan
    ///
    /// `mode` picks the mode each node the loop takes is worked in: `plan`, the default, plans
    /// it in plan mode for your approval, and `auto` works it in auto mode with no plan to
    /// approve. A change takes effect at the next node, never the one under way. One set for
    /// everyone holds beneath each user's overrides and over their own for everything.
    Set {
        /// The key, such as `mode`
        key: String,
        /// The value to set it to, such as `auto`
        value: String,
        /// Where to set it
        #[command(flatten)]
        scope: ScopePick,
    },
    /// Clear a preference, so the next one out holds: a plan's falls back to its project's, a
    /// project's to the one set for everyone working the plan, then the project, then your own,
    /// and your own to the default
    Clear {
        /// The key, such as `mode`
        key: String,
        /// Where it was set
        #[command(flatten)]
        scope: ScopePick,
    },
}

/// What can be set up for Claude Code
#[derive(Debug, Subcommand)]
pub enum ClaudeCommand {
    /// Set the checkout that holds a directory up for the loop: reef's MCP server in `.mcp.json`,
    /// its hooks in `.claude/settings.json`, its server enabled and its tools allowed in
    /// `.claude/settings.local.json`, git's post-commit and post-rewrite, and the skill
    ///
    /// Running it again changes nothing. Commit `.mcp.json`, `.claude/settings.json` and the
    /// skill, so every worktree checks them out. The local settings stay out of git, and reef's
    /// WorktreeCreate copies them into each worktree it makes.
    Install {
        /// A directory in the checkout
        #[arg(value_name = "DIR", default_value = ".")]
        dir: PathBuf,
    },
}

/// What can be done with projects
#[derive(Debug, Subcommand)]
pub enum ProjectCommand {
    /// Register a project for the repo that holds a directory, or by its git URL
    Add {
        /// The project's name
        name: String,
        /// A directory in its repo, else the working directory
        #[arg(long, value_name = "DIR", conflicts_with = "url")]
        repo: Option<PathBuf>,
        /// The git URL its repo is fetched from, which the service clones and reads docs from
        #[arg(long)]
        url: Option<String>,
        /// The branch whose docs the service reads, else the remote's default
        #[arg(long, requires = "url")]
        branch: Option<String>,
        /// Ask on the terminal for a personal access token to fetch a private repo with, which
        /// the service keeps sealed and never shows
        #[arg(long, requires = "url", conflicts_with = "token_file")]
        token: bool,
        /// Read the token from a file's first line instead, or standard input's for `-`
        #[arg(long, value_name = "PATH", requires = "url")]
        token_file: Option<PathBuf>,
        /// The username to send the token as, such as a GitLab deploy token's, else
        /// `x-access-token`, which GitHub and GitLab take with a personal access token
        #[arg(long, value_name = "NAME", requires = "url")]
        token_user: Option<String>,
    },
    /// Fetch a remote project's branch, so the service reads its docs at its tip
    Fetch {
        /// The project to fetch instead
        #[command(flatten)]
        pick: Pick,
    },
    /// Make a remote project a new push secret, which its forge's push webhook signs each
    /// delivery with, so the service fetches it on every push; it replaces any made before
    Hook {
        /// Remove its push secret instead, so its webhook fetches nothing
        #[arg(long)]
        remove: bool,
        /// The project to hook instead
        #[command(flatten)]
        pick: Pick,
    },
    /// Give a remote project a personal access token to fetch a private repo with, asked for
    /// on the terminal, which the service checks reaches the repo, keeps sealed and never
    /// shows; it replaces any set before
    Token {
        /// Read the token from a file's first line instead, or standard input's for `-`
        #[arg(long, value_name = "PATH", conflicts_with = "remove")]
        token_file: Option<PathBuf>,
        /// The username to send it as, such as a GitLab deploy token's, else `x-access-token`
        #[arg(long, value_name = "NAME", conflicts_with = "remove")]
        user: Option<String>,
        /// Remove its token instead, so the service fetches it as its own account again
        #[arg(long)]
        remove: bool,
        /// The project to give it to instead
        #[command(flatten)]
        pick: Pick,
    },
    /// List every registered project and its repo
    Ls,
    /// Remove a project, which only an admin may: its plans, nodes, pages, queue, work,
    /// comments and history, and a remote project's clone, for good
    Rm {
        /// The project's name, which is never taken from the working directory
        name: String,
        /// Remove it without typing its name to confirm, as a script with no terminal must
        #[arg(long)]
        yes: bool,
    },
    /// Show the project the working directory belongs to
    Show {
        /// The project to show instead
        #[command(flatten)]
        pick: Pick,
    },
}

/// What can be done with a project's plans
#[derive(Debug, Subcommand)]
pub enum PlanCommand {
    /// List a new, empty plan in the project
    New {
        /// The plan's name within its project
        name: String,
        /// The branch of the project's repo it follows, whose docs it reads, if not the
        /// project's own
        #[arg(long)]
        branch: Option<String>,
        /// The project to list it in, if not the working directory's
        #[command(flatten)]
        pick: Pick,
    },
    /// List the project's plans, the revision each is at and the branch each follows
    Ls {
        /// Sum each plan up too: its state of work, its nodes done, its last update and who
        /// works on what
        #[arg(long)]
        long: bool,
        /// The project whose plans to list, if not the working directory's
        #[command(flatten)]
        pick: Pick,
    },
    /// Remove a plan from its project, which only an admin may: its nodes, pages, queue, work,
    /// comments and history, for good
    Rm {
        /// The plan's name within its project
        name: String,
        /// Remove it without typing its name to confirm, as a script with no terminal must
        #[arg(long)]
        yes: bool,
        /// The project the plan is in, if not the working directory's
        #[command(flatten)]
        pick: Pick,
    },
    /// Set the branch a plan follows, whose docs it reads, unless its links break there
    Branch {
        /// The plan's name within its project
        name: String,
        /// The branch to follow, without `refs/heads/`
        #[arg(required_unless_present_any = ["clear", "merged"])]
        branch: Option<String>,
        /// Follow the project's own branch again instead
        #[arg(long, conflicts_with = "branch")]
        clear: bool,
        /// Follow the branch the plan's branch was merged into, as this checkout's history says
        #[arg(long, conflicts_with_all = ["branch", "clear"])]
        merged: bool,
        /// The project the plan is in, if not the working directory's
        #[command(flatten)]
        pick: Pick,
    },
    /// Name the docs a plan reads as its book, a folder or a summary, unless they aren't there;
    /// with neither a path nor `--clear`, print what it names and its chapters
    Docs {
        /// The plan's name within its project
        name: String,
        /// The folder, or the summary in mdbook's format, from the root of its docs: its pages
        /// over its repo's files. A path ending `.md` is a summary, and `.` the root.
        path: Option<String>,
        /// Name no docs, so its book is its root node, then its pages
        #[arg(long, conflicts_with = "path")]
        clear: bool,
        /// The project the plan is in, if not the working directory's
        #[command(flatten)]
        pick: Pick,
    },
    /// Print a plan's writes: who made each, when, and what it changed of each node and page,
    /// newest first, 200 writes at a time
    Log {
        /// The plan's name within its project, else its only plan, or the one the checkout picks
        name: Option<String>,
        /// The project the plan is in, if not the working directory's
        #[command(flatten)]
        pick: Pick,
        /// How far back to print
        #[command(flatten)]
        paging: Paging,
    },
}

/// What can be done with a plan's nodes
#[derive(Debug, Subcommand)]
pub enum NodeCommand {
    /// Put a node's YAML or markdown and its inline members, unless it is stale or breaks the
    /// plan
    ///
    /// YAML or frontmatter that starts with the `# version:` line `get` printed changes the
    /// node got; without one it is a new node. YAML keeps the node's body, and markdown, a
    /// node file's frontmatter between `---` lines and then its body, replaces it.
    Put {
        /// The YAML or markdown to put, else standard input, which `-` names too
        #[arg(value_name = "FILE")]
        file: Option<PathBuf>,
        /// The plan to put it in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Print a node's YAML, after the `# version:` line a put of it keeps
    Get {
        /// The node's id
        id: String,
        /// Print it as a node file: its frontmatter, the `# version:` line inside it, then its
        /// body, whose links lead from the repo's root
        #[arg(long)]
        md: bool,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Move the nodes named to another plan of the project, everything of theirs with them,
    /// unless that breaks either plan
    ///
    /// A group moves with its members, and a node whose group stays behind joins `--group`, or
    /// none. A need left across the two plans is refused, so a subtree of needs moves whole:
    /// name each node of it, or the group that holds it.
    Move {
        /// The nodes to move, by id
        #[arg(required = true)]
        ids: Vec<String>,
        /// The plan to move them to, by its name within the project
        #[arg(long, value_name = "PLAN")]
        to: String,
        /// The group of that plan a node joins whose own group stays behind
        #[arg(long, value_name = "ID")]
        group: Option<String>,
        /// The plan they are in, if not the one the checkout picks
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Remove the nodes named as one change, unless it breaks the plan
    ///
    /// A group goes only with its members named too, and a node another needs only once
    /// nothing needs it.
    Rm {
        /// The ids of the nodes to remove
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
        /// The plan they are in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// List the kind each node that writes none is numbered by, as shoal's books number their
    /// work, and put them all as one change with `--apply`
    ///
    /// A title that opens with `Item 346`, or with `I`, `F`, `O`, `X`, `Q` or `M` and a number
    /// (`F125.`, `O171`), names an issue, a feature, an optimization, a spike, a question or a
    /// milestone of that number; else an id that is such a letter and number (`X17`) names one.
    /// Each node given a kind is titled by its name alone, the rest of its title.
    Kinds {
        /// Put the kinds listed, each node's version moving once, rather than only list them
        #[arg(long)]
        apply: bool,
        /// The plan whose nodes to give kinds, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Capture a node's changes in this worktree, and keep them as a revision of its own
    ///
    /// The diff runs from the node's start, carried over whatever its base branch brought in
    /// since, to this worktree: every tracked file as it is, staged new ones included, and
    /// untracked files left out unless its start had them. Only this checkout is read.
    Capture {
        /// The node's id, else the node this worktree is on: the one started here last
        id: Option<String>,
        /// The plan a node named is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Print a node's history: who made each edit, what it changed and when, newest first, 200
    /// edits at a time
    Log {
        /// The node's id
        id: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// How far back to print
        #[command(flatten)]
        paging: Paging,
    },
}

/// What `reef start` and `reef loop start` take: the pane, and what its loop starts with
#[derive(Debug, Clone, Default, Args)]
pub struct StartArgs {
    /// The pane, as `reef loop ls` prints it, else this one
    #[arg(long, value_name = "KEY")]
    pub pane: Option<String>,
    /// The session feeding it, else the one this runs in, if Claude Code ran it
    #[arg(long, value_name = "ID")]
    pub session: Option<String>,
    /// How many ready nodes it works at once: its session the first, and each other in a session
    /// and worktree of its own; else it keeps its width, one for a new loop
    #[arg(long, value_name = "N")]
    pub width: Option<u8>,
    /// Open no pane for a group's members, leaving each for `claude -w <id>` or `reef join`
    #[arg(long)]
    pub no_open: bool,
    /// The one plan to take nodes from, else every plan of the project
    #[command(flatten)]
    pub pick: PlanPick,
}

/// What `reef take` and `reef loop take` take: the node to work next, if one, and where
#[derive(Debug, Clone, Default, Args)]
pub struct TakeArgs {
    /// The node to work next, by its id or its full name, such as `C124` or `reef/central/C124`,
    /// else the loop's next node, as the MCP tool next_task takes it
    #[arg(value_name = "NODE")]
    pub node: Option<String>,
    /// Only record the node's start in this checkout, as outside Claude Code: its worktree,
    /// branch, base branch and start, pinned, and the node marked in progress
    #[arg(long, requires = "node")]
    pub here: bool,
    /// The branch other work comes in on, for a start recorded here, else the repo's default:
    /// the branch `origin/HEAD` names, else `main` or `master`
    #[arg(long, value_name = "BRANCH", requires = "node")]
    pub base: Option<String>,
    /// Record a node started already again, from here, replacing its record
    #[arg(long, requires = "node")]
    pub restart: bool,
    /// The pane, as `reef loop ls` prints it, else this one
    #[arg(long, value_name = "KEY")]
    pub pane: Option<String>,
    /// The project, and the plan a node's bare id is in, if not the working directory's
    #[command(flatten)]
    pub pick: PlanPick,
}

impl TakeArgs {
    /// Whether a take only records its node's start in this checkout: asked to with `--here`,
    /// `--base` or `--restart`, or run outside Claude Code with no pane named, where there is no
    /// session to work it
    ///
    /// # Arguments
    ///
    /// * `in_claude` - Whether a Claude Code session ran it, as `CLAUDE_CODE_SESSION_ID` says
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::cli::TakeArgs;
    ///
    /// let take = TakeArgs { node: Some("C124".to_string()), ..TakeArgs::default() };
    /// assert!(take.records(false));
    /// assert!(!take.records(true));
    /// ```
    pub fn records(&self, in_claude: bool) -> bool {
        // asked for, or with no session to work it
        self.here || self.base.is_some() || self.restart || (self.pane.is_none() && !in_claude)
    }
}

/// What `reef join` and `reef loop attach` take: the member to work, if one, and where
#[derive(Debug, Clone, Default, Args)]
pub struct JoinArgs {
    /// The member, by its id or its full name, else the first member no session has joined
    #[arg(value_name = "NODE")]
    pub node: Option<String>,
    /// The pane, as `reef loop ls` prints it, else this one
    #[arg(long, value_name = "KEY")]
    pub pane: Option<String>,
    /// The project whose member to work, if not the working directory's
    #[command(flatten)]
    pub pick: Pick,
}

/// What can be done with a pane's loop
#[derive(Debug, Subcommand)]
pub enum LoopCommand {
    /// The older name of `reef start`, which it does the same as
    Start(StartArgs),
    /// Pause this pane's loop, so it stops once the node it is on is done
    Pause {
        /// The pane, as `reef loop ls` prints it, else this one
        #[arg(long, value_name = "KEY")]
        pane: Option<String>,
    },
    /// The older name of `reef stop`, which it does the same as
    Stop {
        /// The pane, as `reef loop ls` prints it, else this one
        #[arg(long, value_name = "KEY")]
        pane: Option<String>,
    },
    /// List the loops feeding the project: each pane, whether it runs, its plan, its node, its
    /// session, and who started it
    Ls {
        /// The project whose loops to list, if not the working directory's
        #[command(flatten)]
        pick: Pick,
    },
    /// Print the project's loops' and sessions' history: who started, paused, stopped or handed
    /// off each loop, what each took and let go of, and who attached each session, newest first,
    /// 200 acts at a time
    Log {
        /// The project whose loops' history to print, if not the working directory's
        #[command(flatten)]
        pick: Pick,
        /// How far back to print
        #[command(flatten)]
        paging: Paging,
    },
    /// The older name of `reef take`, which it does the same as
    Take(TakeArgs),
    /// Run a loop's sessions headless in this checkout, a fresh one a node, attached to central
    /// reef so its app starts the loop, shows each session's transcript and answers its prompts
    ///
    /// It runs until Ctrl-C, which ends any session, lets go of the loop's node and detaches.
    /// Typed in a Claude Code session it attaches that session instead and returns at once, as
    /// `reef attach` does: the app shows its transcript as it works, and it is answered in its
    /// terminal as ever.
    Run {
        /// Start the loop at once, rather than wait for the app to
        #[arg(long)]
        start: bool,
        /// The Claude Code to run, else `claude`
        #[arg(long, value_name = "PATH")]
        claude: Option<String>,
        /// The permission mode each session starts in, else Claude Code's default for a headless
        /// session
        #[arg(long, value_name = "MODE")]
        permission_mode: Option<String>,
        /// The one plan to take nodes from, else every plan of the project
        #[command(flatten)]
        pick: PlanPick,
        /// More arguments for each session, after `--`, such as `-- --model sonnet`
        #[arg(last = true, value_name = "ARGS")]
        args: Vec<String>,
    },
    /// The older name of `reef detach`, which it does the same as
    Detach,
    /// The older name of `reef join`, which it does the same as
    Attach(JoinArgs),
    /// Let go of a member of a loop's group that never got a session, or is blocked, so the
    /// group ends without it and any loop may take its node again
    Release {
        /// The member, by its id or its full name
        #[arg(value_name = "NODE")]
        id: String,
        /// The project whose loop holds it, if not the working directory's
        #[command(flatten)]
        pick: Pick,
    },
}

/// A commit's code in central reef: the ingest git's hooks run, and reads of what it keeps
#[derive(Debug, Subcommand)]
pub enum CodeCommand {
    /// Send this checkout's HEAD: each Rust file's items, with their crate paths, spans,
    /// sources and fingerprints, sending only the files the service lacks
    ///
    /// The commit becomes the newest of the branch it is on, which a plan that follows the
    /// branch reads. git's hooks run this on every commit; run it by hand where they aren't
    /// installed.
    Ingest {
        /// The project to ingest into, instead of the one the checkout belongs to
        #[command(flatten)]
        pick: Pick,
    },
    /// List the files of the newest commit ingested on the plan's branch, each with its module
    /// path, or one file's items, each with its kind, crate path, lines and fingerprints
    Ls {
        /// The file whose items to list, by its path from the repo's root or from here
        #[arg(value_name = "FILE")]
        file: Option<String>,
        /// Read this commit instead of the plan's newest, any revision this checkout resolves or
        /// a full commit id
        #[arg(long, value_name = "REV")]
        commit: Option<String>,
        /// The plan whose branch to read, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Print an item's source as the service keeps it, or a whole file's, from the newest
    /// commit ingested on the plan's branch
    Show {
        /// The item, as its file and its name in the file, such as
        /// `crates/reef/src/outline/rust.rs::Rust::items`, or a file alone
        #[arg(value_name = "FILE[::NAME]")]
        item: String,
        /// Read this commit instead of the plan's newest, any revision this checkout resolves or
        /// a full commit id
        #[arg(long, value_name = "REV")]
        commit: Option<String>,
        /// The plan whose branch to read, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// List an item's edges both ways at the newest commit ingested on the plan's branch: what
    /// it calls, may call, uses, implements and contains, and what calls, uses, implements and
    /// contains it, each with its lines
    ///
    /// A call left with several fns its receiver could be is a maybe call to each.
    Edges {
        /// The item, as its file and its name in the file, such as
        /// `crates/reef/src/code.rs::ingest`, or a file alone for its module
        #[arg(value_name = "FILE[::NAME]")]
        item: String,
        /// Read this commit instead of the plan's newest, any revision this checkout resolves or
        /// a full commit id
        #[arg(long, value_name = "REV")]
        commit: Option<String>,
        /// The plan whose branch to read, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
}

/// The ties of pages' and repo docs' sections to items of code (C187)
#[derive(Debug, Subcommand)]
pub enum LinkCommand {
    /// List each stamped section of the plan's pages and repo docs, or of the project's pages:
    /// its path and anchor, where it is kept and the commit it was stamped at, then each tie with
    /// its item, kind and fingerprints, and how its item changed since, if it did (C188)
    Ls {
        /// The one page's or doc's path, from the repo's root
        #[arg(value_name = "PATH")]
        path: Option<String>,
        /// The plan whose pages and docs to read, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The plan's pages and docs, else the project's own pages
        #[command(flatten)]
        scope: PageScopeFlag,
    },
    /// Say a page's or a repo doc's sections still hold, though code they tie changed: stamp
    /// their ties again at this checkout, so they are flagged no more (C188)
    ///
    /// A page's text is read as the service keeps it, a repo doc's as the worktree has it, and
    /// each link resolved in the worktree as it is. A link that names no item any more refuses
    /// it: edit the section instead.
    Confirm {
        /// The page's or doc's path, from the repo's root, then `#` and one section's anchor
        /// (`#` alone for the text before the first heading), else every section
        #[arg(value_name = "PATH[#ANCHOR]")]
        place: String,
        /// The plan whose pages and docs to stamp, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The plan's pages and docs, else the project's own pages
        #[command(flatten)]
        scope: PageScopeFlag,
    },
    /// List the sections tied to code the node this worktree is on changed, in a way their ties
    /// watch, that weren't edited or confirmed since, each with what clears it (C189)
    ///
    /// The node's diff is read here, from its start to the worktree as a seal takes it, so
    /// nothing waits on an ingest. The sections are the plan's pages' and repo docs', its
    /// project's pages' and the notes it reads. A change to a fn's body or a comment alone
    /// leaves a signature tie out. next_task's finishing steps run it before the commit, and the
    /// Stop hook holds a loop's turn once for any it still lists.
    Changed {
        /// The project, if not the one the working directory belongs to
        #[command(flatten)]
        pick: Pick,
    },
    /// Offer the ties a text asks for: each name in backticks that resolves to exactly one item
    /// of the repo, and each that names exactly one item the node this worktree is on changed,
    /// with the `reef link accept` that writes it (C190)
    ///
    /// With no place, it reads the node's own text: the sections of repo docs its diff changed,
    /// the plan's and its project's pages edited since it started, and the notes that link it.
    /// The repo's items are read from the worktree as a seal takes it. Nothing is written, and
    /// an offer left alone is forgotten.
    Suggest {
        /// A page's or doc's path, from the repo's root, then `#` and one section's anchor if
        /// one is named, or `note:<NAME>`; else the node's own text
        #[arg(value_name = "PLACE")]
        place: Option<String>,
        /// The plan whose pages, docs and notes to read, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// A page of the plan's, else of the project's own
        #[command(flatten)]
        scope: PageScopeFlag,
    },
    /// Tie a name a section or a note writes to the item a link names, as `reef link suggest`
    /// offers it, and stamp it at this checkout (C190)
    ///
    /// A page's or a repo doc's section has its first writing of the name in backticks, outside
    /// a link, made the link: a page is put, and a doc is written in the worktree and its
    /// sections stamped there. A note gains the link in its `links:` and is put in its own
    /// scope. A link that resolves to no one item refuses it, naming the closest.
    Accept {
        /// The section, `PATH#ANCHOR` (`#` alone for the text before the first heading), or
        /// `note:<NAME>`
        #[arg(value_name = "PLACE")]
        place: String,
        /// The name, as the text writes it between its backticks
        #[arg(value_name = "NAME")]
        name: String,
        /// The `code:` link that ties it
        #[arg(value_name = "LINK")]
        link: String,
        /// The plan whose pages, docs and notes to write, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// A page of the plan's, else of the project's own
        #[command(flatten)]
        scope: PageScopeFlag,
    },
}

/// Claude Code's and git's hooks
#[derive(Debug, Subcommand)]
pub enum HookCommand {
    /// SessionStart: hand this pane's loop to the session that started, a clear's included
    SessionStart {
        /// The pane, else the one the session runs in
        #[arg(long, value_name = "KEY")]
        pane: Option<String>,
    },
    /// git's post-commit: draft the node this worktree is on, unless a rebase is under way
    PostCommit,
    /// git's post-rewrite: ingest the commit and draft the node this worktree is on once a
    /// rebase ends
    PostRewrite {
        /// What rewrote the commits, as git passes it: `rebase`, or `amend`, which post-commit
        /// drafted already
        #[arg(value_name = "KIND")]
        kind: String,
    },
    /// git's post-merge: ingest the commit a merge or a pull left, a fast-forward's included
    PostMerge {
        /// Whether the merge was a squash, as git passes it, which changes nothing here
        #[arg(value_name = "SQUASH")]
        squash: Option<String>,
    },
    /// PostToolUse, after reef's status tool: draft the node it marked done, if this worktree
    /// is on it
    PostToolUse,
    /// PreToolUse: mark a plan put up for approval on this pane's loop, ask for next_task while
    /// it would hand out a node to plan, and refuse a write for a node whose plan isn't up yet
    PreToolUse {
        /// The pane, else the one the session runs in
        #[arg(long, value_name = "KEY")]
        pane: Option<String>,
    },
    /// PermissionRequest, for next_task: allow it, in plan mode, while it would hand out a node
    /// to plan
    PermissionRequest {
        /// The pane, else the one the session runs in
        #[arg(long, value_name = "KEY")]
        pane: Option<String>,
    },
    /// Stop: seal the node this worktree is on once it is done, its draft or its first revision,
    /// keep the session's plans and questions with their nodes, then act once on the end of the
    /// node this pane's loop holds, clearing the session in a zellij or tmux pane when another
    /// node is next
    Stop {
        /// The pane, else the one the session runs in
        #[arg(long, value_name = "KEY")]
        pane: Option<String>,
    },
    /// UserPromptSubmit: name the session for the node this pane's loop holds for it
    UserPromptSubmit {
        /// The pane, else the one the session runs in
        #[arg(long, value_name = "KEY")]
        pane: Option<String>,
    },
    /// SessionEnd: keep the plans and questions of the session that ended, a clear's included,
    /// with their nodes
    SessionEnd {
        /// The pane, else the one the session ran in
        #[arg(long, value_name = "KEY")]
        pane: Option<String>,
    },
    /// The injector, which Stop, a start or a take starts in the background: once the session is
    /// idle and its input box empty, type `/clear`, if told to, and the next node's kickoff into
    /// its zellij or tmux pane, first waiting for a node to be queued, if told to
    Clear {
        /// The pane to type into, as `reef loop ls` prints it
        #[arg(long, value_name = "KEY")]
        pane: String,
        /// The session running in the pane, which is typed into
        #[arg(long, value_name = "ID")]
        session: String,
        /// The Claude Code process the session runs in, `CLAUDE_PID`
        #[arg(long, value_name = "PID")]
        pid: u32,
        /// The node the loop must still hold, else none
        #[arg(long, value_name = "NODE")]
        holds: Option<String>,
        /// The node whose end the loop must have acted on last, else none
        #[arg(long, value_name = "NODE")]
        acted: Option<String>,
        /// Type `/clear` before the kickoff, since the session worked a node
        #[arg(long)]
        clear: bool,
        /// Type into the loop though it is paused, as a take's one-node loop is
        #[arg(long)]
        paused: bool,
        /// Wait for a node to be queued first, and hold it for the loop
        #[arg(long)]
        wait: bool,
        /// The node whose end the loop acted on, which it must still hold, as an older Stop
        /// named it: `--holds` and `--acted` both, with `--clear`
        #[arg(long, value_name = "NODE", hide = true, conflicts_with_all = ["holds", "acted"])]
        after: Option<String>,
    },
    /// The follower, which `reef loop run` typed in a Claude Code session starts in the
    /// background: it streams the session's transcript to central reef until the session is
    /// detached or ends
    Follow {
        /// The id central reef keeps the session under
        #[arg(long, value_name = "ID")]
        session: String,
        /// The Claude Code process the session runs in, `CLAUDE_PID`
        #[arg(long, value_name = "PID")]
        pid: u32,
        /// Claude Code's id for the session, `CLAUDE_CODE_SESSION_ID`
        #[arg(long, value_name = "ID")]
        claude: String,
        /// The pane the session runs in, as `reef loop ls` prints it
        #[arg(long, value_name = "KEY")]
        pane: String,
        /// The project the session is shown with
        #[arg(long, value_name = "NAME")]
        project: String,
        /// The one plan of it the session narrows to, if one
        #[arg(long, value_name = "NAME")]
        plan: Option<String>,
        /// The checkout the session runs in
        #[arg(long, value_name = "DIR")]
        cwd: PathBuf,
        /// The follower's inbox, which SessionStart and `reef detach` write to
        #[arg(long, value_name = "PATH")]
        inbox: PathBuf,
        /// The transcript Claude Code writes for the session, else found once it is written
        #[arg(long, value_name = "PATH")]
        transcript: Option<PathBuf>,
    },
    /// WorktreeCreate, for `claude -w <name>`: a node's worktree, `.claude/worktrees/<id>` on
    /// `reef/<id>`, with the node started there, or a plain one for a name that is no node, its
    /// path printed alone
    WorktreeCreate,
    /// WorktreeRemove: a last draft of the node the worktree is on, then the worktree removed,
    /// never forced, its branch kept
    WorktreeRemove,
}

/// What can be done with a plan's comment threads
#[derive(Debug, Subcommand)]
pub enum CommentCommand {
    /// List the plan's open threads, or one node's, each with where it is and every comment
    Ls {
        /// The node whose threads to list: a bare id in the plan, or `project/plan/id`
        #[arg(long, value_name = "ID")]
        node: Option<String>,
        /// List resolved threads too
        #[arg(long)]
        all: bool,
        /// The plan whose threads to list, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Reply in a thread, leaving it open or resolved as it is
    Reply {
        /// The thread's number in its plan
        #[arg(value_name = "N")]
        thread: u32,
        /// The reply, as markdown
        #[arg(value_name = "TEXT")]
        body: String,
        /// The plan the thread is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Resolve a thread, linking the revision that answered it, as a commit's `Reef-Resolves`
    /// trailer does when it is captured
    ///
    /// The revision is the latest of the node this worktree is on, the one started here last,
    /// unless `--node` and `--revision` name another.
    Resolve {
        /// The thread's number in its plan
        #[arg(value_name = "N")]
        thread: u32,
        /// The node whose revision answered it: a bare id in the thread's plan, or
        /// `project/plan/id`
        #[arg(long, value_name = "ID")]
        node: Option<String>,
        /// The revision that answered it, else the node's latest
        #[arg(long, value_name = "N")]
        revision: Option<u32>,
        /// A reply to keep in it first, as markdown, such as how it was answered
        #[arg(long, value_name = "TEXT")]
        reply: Option<String>,
        /// The plan the thread is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
}

/// What can be done with a plan's own pages, or its project's (C169)
#[derive(Debug, Subcommand)]
pub enum PageCommand {
    /// List pages by path, each at its version
    ///
    /// Without `--scope`, every page the plan sees: its own, and its project's that its own
    /// don't hide, each of those marked `project`.
    Ls {
        /// The plan whose pages to list, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// Only the plan's own pages, or only its project's
        #[command(flatten)]
        scope: PageScopeFlag,
    },
    /// Print a page's markdown, after the `<!-- version: -->` line a put of it keeps
    ///
    /// Without `--scope`, the plan's own page, else its project's, which a
    /// `<!-- scope: project -->` line after the version marks.
    Get {
        /// The page's path, as a doc link names it
        path: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// Only the plan's own page, or only its project's
        #[command(flatten)]
        scope: PageScopeFlag,
    },
    /// Put a page's markdown, unless it is stale or breaks the plan, or any plan of the project
    ///
    /// Markdown whose first line is the `<!-- version: -->` line `get` printed changes the page
    /// got; markdown without one is a new page. A page hides the repo's file at its path, and a
    /// plan's page its project's. Without `--scope`, it goes where its `<!-- scope: -->` line
    /// says, else to the plan. A project's page `get` printed, put with `--scope plan`, is the
    /// plan's fork of it, flagged to promote, which its merge writes back over the project's if
    /// the project's is still as it was read.
    Put {
        /// The page's path, as a doc link names it
        path: String,
        /// The markdown to put, else standard input, which `-` names too
        #[arg(value_name = "FILE")]
        file: Option<PathBuf>,
        /// The plan to put it in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// Put it in the plan, or in its project for every plan of it
        #[command(flatten)]
        scope: PageScopeFlag,
        /// Flag the plan's page to promote to its project when the plan merges (C174)
        #[arg(long, conflicts_with = "no_promote")]
        promote: bool,
        /// Clear the plan's page's flag to promote
        #[arg(long)]
        no_promote: bool,
    },
    /// Take a page out of the plan, or its project, unless a node's doc link still names it
    Rm {
        /// The page's path
        path: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// Take it out of the plan, the default, or out of its project
        #[command(flatten)]
        scope: PageScopeFlag,
    },
    /// Print a page's history: who edited it and when, newest first, 200 edits at a time
    Log {
        /// The page's path
        path: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The plan's own page's history, the default, or its project's
        #[command(flatten)]
        scope: PageScopeFlag,
        /// How far back to print
        #[command(flatten)]
        paging: Paging,
    },
}

/// What `reef promote` takes: an item to promote or leave, or `ls` to list what is left (C174)
#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct PromoteArgs {
    /// `ls` lists what the plan's merge left to promote or leave
    #[command(subcommand)]
    pub command: Option<PromoteCommand>,
    /// The item to promote or leave: `note:<name>`, `node:<ID>` or a page's path
    #[arg(value_name = "ITEM")]
    pub item: Option<String>,
    /// Leave the item in the plan, listed no more, rather than promote it
    #[arg(long)]
    pub leave: bool,
    /// The plan the item is in, if not the project's only plan
    #[command(flatten)]
    pub pick: PlanPick,
}

/// What `reef promote` lists (C174)
#[derive(Debug, Subcommand)]
pub enum PromoteCommand {
    /// List what a plan's merge left to promote or leave, each by its link with what it is and
    /// why it was listed
    Ls {
        /// List the items promoted or left too, each saying which and by whom
        #[arg(long)]
        all: bool,
        /// The plan whose list to print, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
}

/// What can be read of a project's registers (C174)
#[derive(Debug, Subcommand)]
pub enum RegisterCommand {
    /// List the features and issues the project's plans promoted, each with the plan and node it
    /// came from and whether it was done
    Ls {
        /// The one kind to list: `feature` or `issue`
        #[arg(long, value_name = "KIND", value_parser = ["feature", "issue"])]
        kind: Option<String>,
        /// The project, if not the working directory's
        #[command(flatten)]
        pick: Pick,
    },
}

/// The one scope a page command names (C169)
#[derive(Debug, Clone, Default, Args)]
pub struct PageScopeFlag {
    /// Where the page is kept: `plan`, or its `project`, which every plan of it reads under its
    /// own pages
    #[arg(long, value_name = "SCOPE", value_parser = page_scope_parser())]
    pub scope: Option<PageScope>,
}

/// Takes a scope reef keeps pages in, by its name
fn page_scope_parser() -> impl clap::builder::TypedValueParser<Value = PageScope> {
    use clap::builder::TypedValueParser;
    // only a scope's own name, so each one clap takes reads
    clap::builder::PossibleValuesParser::new(PAGE_SCOPES)
        .map(|scope: String| PageScope::parse(&scope).expect("clap took only a scope's name"))
}

/// What can be done with notes: a plan's (C167), its project's or your own (C168)
#[derive(Debug, Subcommand)]
pub enum NoteCommand {
    /// List the notes under their types, each by name with its description
    ///
    /// Without `--scope`, every note the plan reads: its own, its project's and yours, the
    /// nearest of each name, a wider one marked with its scope.
    Ls {
        /// The one type to list: gotcha, recipe, finding, decision, reference or feedback
        #[arg(long = "type", value_name = "TYPE")]
        note_type: Option<String>,
        /// The plan whose notes to list, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The one scope to list
        #[command(flatten)]
        scope: NoteScopeFlag,
    },
    /// Print a note as a file: its keys as frontmatter, the `# version:` line a put of it keeps
    /// first, a wider note's `# scope:` line after it, a `# stale:` line for each linked path
    /// that changed or went since it was written, then its body
    ///
    /// Without `--scope`, the nearest of its name the plan reads: its own, its project's or yours.
    Get {
        /// The note's name
        name: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The one scope to read it from
        #[command(flatten)]
        scope: NoteScopeFlag,
    },
    /// Put a note, unless it is stale or breaks the plan or its scope
    ///
    /// A note whose frontmatter has the `# version:` line `get` printed changes the note got; one
    /// without it is a new note. A note is a file, its keys as frontmatter and its body after, or
    /// YAML alone, its body as a `body` key. It goes where `--scope` says, else where its
    /// `# scope:` line says, else to the plan. A project's note `get` printed, put with `--scope
    /// plan`, is the plan's fork of it, flagged to promote, which its merge writes back over the
    /// project's if the project's is still as it was read.
    Put {
        /// The note to put, else standard input, which `-` names too
        #[arg(value_name = "FILE")]
        file: Option<PathBuf>,
        /// The plan to put it in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The scope to put it in
        #[command(flatten)]
        scope: NoteScopeFlag,
    },
    /// Promote one of the plan's notes to its project by hand, at any time, over the project's
    /// note of its name (C174)
    Promote {
        /// The note's name
        name: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Say a note still holds: put it back as it stands, stamped at the commit this checkout is
    /// at and its linked paths as this worktree has them, which clears any flag that they changed
    /// or went since it was written (C177)
    Confirm {
        /// The note's name
        name: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The scope it is in, else the plan's own
        #[command(flatten)]
        scope: NoteScopeFlag,
    },
    /// Take a note out, unless a node's, a page's or a note's text still links it
    Rm {
        /// The note's name
        name: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The scope to take it out of, else the plan's own
        #[command(flatten)]
        scope: NoteScopeFlag,
    },
    /// Bring a folder of Claude Code's memories in as notes: list what it would put, and with
    /// `--apply` put them as one batch (C176)
    ///
    /// Each memory's `name`, `description`, `metadata.type` and `[[name]]` links become a note's
    /// name, description, type and `note:` links. Claude's `user` and `feedback` become
    /// `feedback`, `reference` stays `reference` and `project` becomes `finding`. A link to a
    /// memory not brought in, and no note it may link, is dropped and listed. A memory already
    /// as its note says is left out, so running it again puts only what changed.
    Import {
        /// The memory folder, such as `~/.claude/projects/<repo>/memory`
        #[arg(value_name = "DIR")]
        dir: PathBuf,
        /// The memories to bring in, by name or by file, else every one
        #[arg(value_name = "NAME")]
        names: Vec<String>,
        /// Put them, as one batch, rather than list what would be put
        #[arg(long)]
        apply: bool,
        /// The plan to put them in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The scope to put them in, else the plan's own
        #[command(flatten)]
        scope: NoteScopeFlag,
    },
    /// Print a note's history: who edited it and when, newest first, 200 edits at a time
    Log {
        /// The note's name
        name: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
        /// The scope it is in, else the plan's own
        #[command(flatten)]
        scope: NoteScopeFlag,
        /// How far back to print
        #[command(flatten)]
        paging: Paging,
    },
}

/// The one scope a note command names (C168)
#[derive(Debug, Clone, Default, Args)]
pub struct NoteScopeFlag {
    /// Where the note is kept: `plan`, its `project`, which every plan of it reads, or `mine`,
    /// which you alone read under every plan
    #[arg(long, value_name = "SCOPE", value_parser = note_scope_parser())]
    pub scope: Option<NoteScope>,
}

/// Takes a scope reef keeps notes in, by its name
fn note_scope_parser() -> impl clap::builder::TypedValueParser<Value = NoteScope> {
    use clap::builder::TypedValueParser;
    // only a scope's own name, so each one clap takes reads
    clap::builder::PossibleValuesParser::new(NOTE_SCOPES)
        .map(|scope: String| NoteScope::parse(&scope).expect("clap took only a scope's name"))
}

/// Takes a kind of document a search or a grep keeps to, by its name: any a search reads, code
/// among them, or a project's knowledge alone, which a grep reads (C206)
///
/// # Arguments
///
/// * `kinds` - The kinds it takes
fn within_parser(kinds: &[Within]) -> impl clap::builder::TypedValueParser<Value = Within> {
    use clap::builder::TypedValueParser;
    // only a kind's own name, so each one clap takes reads
    let names: Vec<&'static str> = kinds.iter().map(|kind| kind.as_str()).collect();
    clap::builder::PossibleValuesParser::new(names)
        .map(|within: String| Within::parse(&within).expect("clap took only a kind's name"))
}

/// What can be done with a node's attachments
#[derive(Debug, Subcommand)]
pub enum AttachmentCommand {
    /// List a node's attachments by name, each with its kind and size
    Ls {
        /// The node's id
        id: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Write an attachment's bytes to a file, or to standard output
    Get {
        /// The node's id
        id: String,
        /// The attachment's name
        name: String,
        /// The file to write, else standard output
        #[arg(long, short = 'o', value_name = "FILE")]
        output: Option<PathBuf>,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Attach a PNG, a JPEG or an asciinema cast of at most 8 MiB, in place of one of its name
    Put {
        /// The node's id
        id: String,
        /// The file to attach
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// The name to attach it under, ending in its kind's extension, else the file's name
        #[arg(long)]
        name: Option<String>,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Remove an attachment, unless the node's text or evidence still names it
    Rm {
        /// The node's id
        id: String,
        /// The attachment's name
        name: String,
        /// The plan it is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
}

/// What can be done with a project's queue
#[derive(Debug, Subcommand)]
pub enum QueueCommand {
    /// Queue a node, at the bottom unless a place is given, moving it if it is queued already
    Add {
        /// The node: a bare id in the plan, or `project/plan/id`
        id: String,
        /// Where it goes
        #[command(flatten)]
        at: At,
        /// The plan a bare id is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Move a queued node
    Move {
        /// The node: a bare id in the plan, or `project/plan/id`
        id: String,
        /// Where it goes, which a move needs
        #[command(flatten)]
        at: At,
        /// The plan a bare id is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// Take nodes off the queue
    Rm {
        /// The nodes: bare ids in the plan, or `project/plan/id`
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
        /// The plan a bare id is in, if not the project's only plan
        #[command(flatten)]
        pick: PlanPick,
    },
    /// List a plan's queue, each entry ready, waiting on what, in progress, blocked, done or
    /// missing: the plan named, else the one the checkout picks, else every plan's
    Ls {
        /// The plan whose queue to list, if not the one the checkout picks
        #[command(flatten)]
        pick: PlanPick,
        /// List every plan's entries, in the project's order, whichever the checkout picks
        #[arg(long, conflicts_with = "plan")]
        all: bool,
    },
    /// Print a plan's queue's history: who queued, moved or took off each entry, newest first,
    /// 200 edits at a time: the plan named, else the one the checkout picks, else every plan's
    Log {
        /// The plan whose queue's history to print, if not the one the checkout picks
        #[command(flatten)]
        pick: PlanPick,
        /// How far back to print
        #[command(flatten)]
        paging: Paging,
    },
}

/// Where in the queue a node goes: at one end, or beside a queued node
#[derive(Debug, Clone, Default, Args)]
#[group(multiple = false)]
pub struct At {
    /// First, ahead of every other entry
    #[arg(long)]
    pub top: bool,
    /// Last, after every other entry
    #[arg(long)]
    pub bottom: bool,
    /// Just before a queued node: a bare id in this node's plan, or `project/plan/id`
    #[arg(long, value_name = "ID")]
    pub before: Option<String>,
    /// Just after a queued node: a bare id in this node's plan, or `project/plan/id`
    #[arg(long, value_name = "ID")]
    pub after: Option<String>,
}

/// Whose notes a note command picked, picking only what its scope needs (C168)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose project and plan are picked unless named
/// * `pick` - The project and plan named on the command line, if any
/// * `scope` - The one scope named, or `None` for every note the plan reads
async fn picked_notes(
    client: &Client,
    cwd: &Path,
    pick: &PlanPick,
    scope: Option<NoteScope>,
) -> anyhow::Result<note::Picked> {
    Ok(match scope {
        // the plan's, for every note it reads or its own alone
        None => note::Picked::Under(picked_plan(client, cwd, pick).await?),
        Some(NoteScope::Plan) => note::Picked::Plan(picked_plan(client, cwd, pick).await?),
        // the project's, whichever plan
        Some(NoteScope::Project) => {
            note::Picked::Project(picked(client, cwd, &pick.project).await?.name)
        }
        // and the user's own, whatever the project
        Some(NoteScope::Mine) => note::Picked::Mine,
    })
}

/// Whose pages a page command picked, picking only what its scope needs (C169)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose project and plan are picked unless named
/// * `pick` - The project and plan named on the command line, if any
/// * `scope` - The one scope named, or `None` for every page the plan sees
async fn picked_pages(
    client: &Client,
    cwd: &Path,
    pick: &PlanPick,
    scope: Option<PageScope>,
) -> anyhow::Result<page::Picked> {
    Ok(match scope {
        // the plan's, for every page it sees or its own alone
        None => page::Picked::Under(picked_plan(client, cwd, pick).await?),
        Some(PageScope::Plan) => page::Picked::Plan(picked_plan(client, cwd, pick).await?),
        // and the project's, whichever plan
        Some(PageScope::Project) => {
            page::Picked::Project(picked(client, cwd, &pick.project).await?.name)
        }
    })
}

/// A project named on the command line, else the working directory's
#[derive(Debug, Clone, Default, Args)]
pub struct Pick {
    /// The project to use, instead of the one the working directory belongs to
    #[arg(long, value_name = "NAME")]
    pub project: Option<String>,
}

/// How far back a history is printed: its newest 200 edits, the 200 older than a cursor, or
/// every one
#[derive(Debug, Clone, Default, Args)]
pub struct Paging {
    /// Print the edits older than this cursor, which a page with older edits ends by naming
    #[arg(long, value_name = "CURSOR", conflicts_with = "all")]
    pub older: Option<String>,
    /// Print every edit kept, not only the newest 200
    #[arg(long)]
    pub all: bool,
}

/// A plan named on the command line, else the picked project's only plan
#[derive(Debug, Clone, Default, Args)]
pub struct PlanPick {
    /// The project the plan is in
    #[command(flatten)]
    pub project: Pick,
    /// The plan to use within the project, instead of its only plan
    #[arg(long, value_name = "NAME")]
    pub plan: Option<String>,
}

/// Runs a command against the service reef's config names
///
/// # Arguments
///
/// * `cli` - The command line, parsed
/// * `cwd` - The working directory, absolute, which picks the project and anchors relative paths
/// * `out` - Where to print what the command found or did
///
/// # Examples
///
/// ```no_run
/// use clap::Parser;
/// use reef::Cli;
///
/// # async fn example() -> anyhow::Result<()> {
/// let cli = Cli::parse_from(["reef", "plan", "ls"]);
/// reef::run(cli, &std::env::current_dir()?, &mut std::io::stdout()).await?;
/// # Ok(())
/// # }
/// ```
pub async fn run<W: Write>(cli: Cli, cwd: &Path, out: &mut W) -> anyhow::Result<()> {
    // the skill only writes files, so a broken config or a stopped service can't stop it
    if let Command::Skill { dir, print } = &cli.command {
        return match print {
            true => skill::print(out),
            false => skill::write(&cwd.join(dir), out).map(|_| ()),
        };
    }
    // nor can they stop setting a repo up, which only writes files too
    if let Command::Claude(ClaudeCommand::Install { dir }) = &cli.command {
        return claude::install(&cwd.join(dir), out).map(|_| ());
    }
    // nor saying which build this is, which a server asks of its client before it serves it
    if let Command::Version { json } = &cli.command {
        return update::version(*json, out);
    }
    // nor can they stop the tests, which run whether or not central reef hears of them
    if let Command::Test { args, .. } = cli.command {
        let tests = crate::test_run::Tests {
            conf: cli.conf.map(|path| cwd.join(path)),
            credentials: cli.credentials.map(|path| cwd.join(path)),
            cwd: cwd.to_path_buf(),
            args,
            mode: crate::test_run::Mode::detect(),
            llvm: None,
        };
        return crate::test_run::run(tests, out, &mut std::io::stderr()).await;
    }
    // whether a person can be asked to confirm, as the caller says, else as the terminal does
    let interactive = cli
        .interactive
        .unwrap_or_else(|| std::io::stdin().is_terminal() && std::io::stderr().is_terminal());
    // the config named, read from the working directory, else the one the service reads
    let named = cli.conf.map(|path| cwd.join(path));
    let mut conf = Conf::load(named.as_deref())?;
    // and the credentials file named, read from the working directory too
    conf.credentials = cli.credentials.map(|path| cwd.join(path));
    let credentials = conf.credentials.clone();
    let client = Client::new(&conf)?;
    // what the commands driving a pane's loop hand the processes they start in the background
    let drive = Drive {
        client: &client,
        cwd,
        named: named.as_deref(),
        source: conf.source.as_deref(),
        credentials: credentials.as_deref(),
    };
    match cli.command {
        Command::Project(ProjectCommand::Add {
            name,
            repo,
            url: None,
            ..
        }) => project_add(&client, cwd, &name, repo.as_deref(), out).await,
        Command::Project(ProjectCommand::Add {
            name,
            url: Some(url),
            branch,
            token,
            token_file,
            token_user,
            ..
        }) => {
            // a token asked for or read before anything is sent, if one is to be given
            let token = match (token, token_file) {
                (false, None) => {
                    anyhow::ensure!(
                        token_user.is_none(),
                        "`--token-user` names who a token is sent as: give one with `--token` or \
                         `--token-file`"
                    );
                    None
                }
                (_, file) => Some(read_token(cwd, file.as_deref(), &name, token_user)?),
            };
            project_add_remote(&client, &name, &url, branch.as_deref(), token, out).await
        }
        Command::Project(ProjectCommand::Fetch { pick }) => {
            project_fetch(&client, cwd, &pick, out).await
        }
        Command::Project(ProjectCommand::Hook { remove, pick }) => {
            project_hook(&client, cwd, remove, &pick, out).await
        }
        Command::Project(ProjectCommand::Token {
            token_file,
            user,
            remove,
            pick,
        }) => {
            let token = TokenGiven {
                file: token_file.as_deref(),
                user,
                remove,
            };
            project_token(&client, cwd, token, &pick, out).await
        }
        Command::Project(ProjectCommand::Ls) => project_ls(&client, out).await,
        Command::Project(ProjectCommand::Rm { name, yes }) => {
            project_rm(&client, &name, yes, interactive, out).await
        }
        Command::Project(ProjectCommand::Show { pick }) => {
            project_show(&client, cwd, &pick, out).await
        }
        Command::Plan(PlanCommand::New { name, branch, pick }) => {
            plan_new(&client, cwd, &name, branch, &pick, out).await
        }
        Command::Plan(PlanCommand::Ls { long, pick }) => {
            plan_ls(&client, cwd, &pick, long, out).await
        }
        Command::Plan(PlanCommand::Rm { name, yes, pick }) => {
            plan_rm(&client, cwd, &name, yes, interactive, &pick, out).await
        }
        Command::Plan(PlanCommand::Branch {
            name,
            branch,
            merged,
            pick,
            ..
        }) => match merged {
            true => plan_merged(&client, cwd, &name, &pick, out).await,
            false => plan_branch(&client, cwd, &name, branch, &pick, out).await,
        },
        Command::Plan(PlanCommand::Docs {
            name,
            path,
            clear,
            pick,
        }) => plan_docs(&client, cwd, &name, path, clear, &pick, out).await,
        Command::Plan(PlanCommand::Log { name, pick, paging }) => {
            // the plan named, else the one the project or the checkout picks
            let project = picked(&client, cwd, &pick).await?;
            let plan = plan_in(&client, cwd, project, name.as_deref()).await?;
            let older = paging.older.as_deref();
            history::plan(&client, &plan, older, paging.all, out).await
        }
        Command::Node(NodeCommand::Put { file, pick }) => {
            // the YAML first, so a file that can't be read asks nothing of the service
            let text = node::read_input(cwd, file.as_deref())?;
            let plan = picked_plan(&client, cwd, &pick).await?;
            node::put(&client, &plan, &text, out).await
        }
        Command::Node(NodeCommand::Get { id, md, pick }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            node::get(&client, &plan, &id, md, out).await
        }
        Command::Node(NodeCommand::Move {
            ids,
            to,
            group,
            pick,
        }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            node::move_nodes(&client, &plan, ids, &to, group, out).await
        }
        Command::Node(NodeCommand::Rm { ids, pick }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            node::rm(&client, &plan, &ids, out).await
        }
        Command::Node(NodeCommand::Kinds { apply, pick }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            node::kinds(&client, &plan, apply, out).await
        }
        Command::Node(NodeCommand::Capture { id, pick }) => {
            capture::capture(&client, cwd, id.as_deref(), &pick, out).await
        }
        Command::Node(NodeCommand::Log { id, pick, paging }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            let older = paging.older.as_deref();
            history::node(&client, &plan.node(id)?, older, paging.all, out).await
        }
        Command::Page(PageCommand::Ls { pick, scope }) => {
            // every page the plan sees, or one scope's alone
            let picked = picked_pages(&client, cwd, &pick, scope.scope).await?;
            page::ls(&client, &picked, out).await
        }
        Command::Page(PageCommand::Get { path, pick, scope }) => {
            let picked = picked_pages(&client, cwd, &pick, scope.scope).await?;
            page::get(&client, &picked, &path, out).await
        }
        Command::Page(PageCommand::Put {
            path,
            file,
            pick,
            scope,
            promote,
            no_promote,
        }) => {
            // the markdown first, so a file that can't be read asks nothing of the service, and
            // it goes where the flag says, else where its scope line says, else to the plan, a
            // project's page put in the plan forking it (C174)
            let text = node::read_input(cwd, file.as_deref())?;
            let fork = page::forks(scope.scope, &text)?;
            let scope = page::put_scope(scope.scope, &text)?;
            let picked = picked_pages(&client, cwd, &pick, Some(scope)).await?;
            let flag = match (promote, no_promote) {
                (true, _) => Some(true),
                (_, true) => Some(false),
                _ => None,
            };
            let put = page::Put {
                path: &path,
                text: &text,
                fork,
                flag,
            };
            page::put(&client, picked.of(), put, cwd, out).await
        }
        Command::Page(PageCommand::Rm { path, pick, scope }) => {
            let scope = scope.scope.unwrap_or_default();
            let picked = picked_pages(&client, cwd, &pick, Some(scope)).await?;
            page::rm(&client, picked.of(), &path, out).await
        }
        Command::Page(PageCommand::Log {
            path,
            pick,
            scope,
            paging,
        }) => {
            let scope = scope.scope.unwrap_or_default();
            let picked = picked_pages(&client, cwd, &pick, Some(scope)).await?;
            let older = paging.older.as_deref();
            history::page(&client, picked.of(), &path, older, paging.all, out).await
        }
        Command::Note(NoteCommand::Ls {
            note_type,
            pick,
            scope,
        }) => {
            // every note the plan reads, or one scope's alone
            let picked = picked_notes(&client, cwd, &pick, scope.scope).await?;
            note::ls(&client, picked.whose(), note_type.as_deref(), out).await
        }
        Command::Note(NoteCommand::Get { name, pick, scope }) => {
            let picked = picked_notes(&client, cwd, &pick, scope.scope).await?;
            note::get(&client, picked.whose(), &name, out).await
        }
        Command::Note(NoteCommand::Put { file, pick, scope }) => {
            // the note first, so a file that can't be read asks nothing of the service, and it
            // goes where the flag says, else where its file says, else to the plan
            let text = node::read_input(cwd, file.as_deref())?;
            let fork = note::forks(scope.scope, &text)?;
            let scope = note::put_scope(scope.scope, &text)?;
            let picked = picked_notes(&client, cwd, &pick, Some(scope)).await?;
            // stamped at the checkout it is put from
            note::put(&client, picked.of(), &text, fork, cwd, out).await
        }
        Command::Note(NoteCommand::Confirm { name, pick, scope }) => {
            // the plan's own note unless another scope is named, stamped at this checkout
            let scope = scope.scope.unwrap_or_default();
            let picked = picked_notes(&client, cwd, &pick, Some(scope)).await?;
            note::confirm(&client, picked.of(), &name, cwd, out).await
        }
        Command::Note(NoteCommand::Import {
            dir,
            names,
            apply,
            pick,
            scope,
        }) => {
            // the plan's own notes unless another scope is named, the folder read from here
            let scope = scope.scope.unwrap_or_default();
            let picked = picked_notes(&client, cwd, &pick, Some(scope)).await?;
            let dir = cwd.join(dir);
            memories::import(&client, picked.of(), &dir, &names, apply, cwd, out).await
        }
        Command::Note(NoteCommand::Promote { name, pick }) => {
            // the plan's own note, promoted as `reef promote note:<name>` promotes it (C174)
            let plan = picked_plan(&client, cwd, &pick).await?;
            let item = reef_api::ItemOf::Note(&name).link();
            promotion::decide(&client, &plan, &item, false, out).await
        }
        Command::Promote(PromoteArgs {
            command: Some(PromoteCommand::Ls { all, pick }),
            ..
        }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            promotion::ls(&client, &plan, all, out).await
        }
        Command::Promote(PromoteArgs {
            command: None,
            item,
            leave,
            pick,
        }) => {
            let Some(item) = item else {
                anyhow::bail!(
                    "name an item to promote, `note:<name>`, `node:<ID>` or a page's path, or \
                     list them with `reef promote ls`"
                );
            };
            let plan = picked_plan(&client, cwd, &pick).await?;
            promotion::decide(&client, &plan, &item, leave, out).await
        }
        Command::Register(RegisterCommand::Ls { kind, pick }) => {
            let project = picked(&client, cwd, &pick).await?;
            promotion::registers(&client, &project.name, kind.as_deref(), out).await
        }
        Command::Note(NoteCommand::Rm { name, pick, scope }) => {
            let scope = scope.scope.unwrap_or_default();
            let picked = picked_notes(&client, cwd, &pick, Some(scope)).await?;
            note::rm(&client, picked.of(), &name, out).await
        }
        Command::Note(NoteCommand::Log {
            name,
            pick,
            scope,
            paging,
        }) => {
            let scope = scope.scope.unwrap_or_default();
            let picked = picked_notes(&client, cwd, &pick, Some(scope)).await?;
            let older = paging.older.as_deref();
            history::note(&client, picked.of(), &name, older, paging.all, out).await
        }
        Command::Search {
            words,
            all_plans,
            scope,
            kind,
            note_type,
            status,
            within,
            limit,
            pick,
        } => {
            // its words and filters, refused before anything is read if they can't be searched
            let query = SearchQuery {
                q: words.join(" "),
                scope,
                kind,
                note_type,
                status,
                within,
                limit: Some(limit),
            };
            query.checked().map_err(anyhow::Error::msg)?;
            // every plan of the project, or the picked plan's own, its project's and yours
            let of = knowledge(&client, cwd, all_plans, &pick).await?;
            search::search(&client, of.of(), &query, out).await
        }
        Command::Grep {
            pattern,
            ignore_case,
            fixed_strings,
            word_regexp,
            context,
            all_plans,
            scope,
            kind,
            note_type,
            status,
            within,
            limit,
            pick,
        } => {
            // its pattern, flags and filters, refused before anything is read if they can't be
            // grepped
            let query = GrepQuery {
                pattern,
                ignore_case,
                fixed_strings,
                word_regexp,
                context,
                scope,
                kind,
                note_type,
                status,
                within,
                limit: Some(limit),
            };
            query.checked().map_err(anyhow::Error::msg)?;
            // every plan of the project, or the picked plan's own, its project's and yours
            let of = knowledge(&client, cwd, all_plans, &pick).await?;
            grep::grep(&client, of.of(), &query, out).await
        }
        Command::Attachment(AttachmentCommand::Ls { id, pick }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            attachment::ls(&client, &plan, &id, out).await
        }
        Command::Attachment(AttachmentCommand::Get {
            id,
            name,
            output,
            pick,
        }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            attachment::get(&client, &plan, &id, &name, cwd, output.as_deref(), out).await
        }
        Command::Attachment(AttachmentCommand::Put {
            id,
            file,
            name,
            pick,
        }) => {
            // the file first, so one that can't be attached asks nothing of the service
            let upload = attachment::Upload::read(cwd, &file, name.as_deref())?;
            let plan = picked_plan(&client, cwd, &pick).await?;
            attachment::put(&client, &plan, &id, upload, out).await
        }
        Command::Attachment(AttachmentCommand::Rm { id, name, pick }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            attachment::rm(&client, &plan, &id, &name, out).await
        }
        // the older `reef start <ID>` records the node's start here, as `take --here` does
        Command::Start {
            id: Some(id),
            base,
            restart,
            start,
        } => {
            let take = TakeArgs {
                node: Some(id),
                here: true,
                base,
                restart,
                pane: start.pane,
                pick: start.pick,
            };
            drive.take(&take, out).await
        }
        Command::Start { start, .. } => drive.start(&start, out).await,
        Command::Take(take) => drive.take(&take, out).await,
        Command::Stop { pane } => drive.stop(pane.as_deref(), out).await,
        Command::Attach { pick } => drive.attach(&pick, out).await,
        Command::Detach => drive.detach(out).await,
        Command::Join(join) => drive.join(&join, out).await,
        Command::Work { id, pick } => start::work(&client, cwd, id.as_deref(), &pick, out).await,
        Command::Comment(CommentCommand::Ls { node, all, pick }) => {
            comment::ls(&client, cwd, node.as_deref(), all, false, &pick, out).await
        }
        Command::Comment(CommentCommand::Reply { thread, body, pick }) => {
            comment::reply(&client, cwd, thread, &body, Writer::User, &pick, out).await
        }
        Command::Comment(CommentCommand::Resolve {
            thread,
            node,
            revision,
            reply,
            pick,
        }) => {
            // the node named, else the one this worktree is on
            let answering = match node.as_deref() {
                Some(named) => comment::Answering::Named(named),
                None => comment::Answering::Here,
            };
            comment::resolve(
                &client,
                cwd,
                thread,
                answering,
                revision,
                reply.as_deref(),
                Writer::User,
                &pick,
                out,
            )
            .await
        }
        Command::Status { id, status, pick } => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            work::status(&client, &plan, &id, status, out).await
        }
        Command::Accept {
            id,
            criterion,
            met,
            test,
            attach,
            pick,
        } => {
            // each file first, so one that can't be attached asks nothing of the service
            let uploads = attach
                .iter()
                .map(|file| attachment::Upload::read(cwd, file, None))
                .collect::<anyhow::Result<Vec<_>>>()?;
            let plan = picked_plan(&client, cwd, &pick).await?;
            // a criterion named comes with whether it is met, which clap requires
            let set = criterion.zip(met);
            work::accept(&client, &plan, &id, set, test.as_deref(), uploads, out).await
        }
        Command::Check { pick } => {
            // each problem, then a plan with any fails, as `mdbook-reef check` does
            let plan = picked_plan(&client, cwd, &pick).await?;
            let count = work::check(&client, &plan, out).await?;
            if count > 0 {
                anyhow::bail!("{}", work::problems(&plan, count));
            }
            writeln!(out, "{}", work::problems(&plan, 0))?;
            Ok(())
        }
        Command::Next { pick, all } => {
            // the plan named or picked, else every plan of the project
            let (project, plan) = next_plan(&client, cwd, &pick, all).await?;
            // a checkout still on a branch its plan moved from is told where the plan went
            if let Some(note) = moved_here(&client, cwd, &project).await? {
                writeln!(out, "{note}\n")?;
            }
            match plan {
                Some(plan) => work::next(&client, &plan, out).await,
                None => work::project_next(&client, &project.name, out).await,
            }
        }
        Command::Queue(QueueCommand::Add { id, at, pick }) => {
            queue::add(&client, cwd, &id, &at, &pick, out).await
        }
        Command::Queue(QueueCommand::Move { id, at, pick }) => {
            queue::mv(&client, cwd, &id, &at, &pick, out).await
        }
        Command::Queue(QueueCommand::Rm { ids, pick }) => {
            queue::rm(&client, cwd, &ids, &pick, out).await
        }
        Command::Queue(QueueCommand::Ls { pick, all }) => {
            // the plan named or picked, else every plan's entries
            let (project, plan) = next_plan(&client, cwd, &pick, all).await?;
            queue::ls(&client, &project.name, plan.as_ref(), out).await
        }
        Command::Queue(QueueCommand::Log { pick, paging }) => {
            // the plan named or picked, else the project's whole queue's history
            let (project, plan) = next_plan(&client, cwd, &pick, false).await?;
            let older = paging.older.as_deref();
            history::queue(
                &client,
                &project.name,
                plan.as_ref(),
                older,
                paging.all,
                out,
            )
            .await
        }
        Command::Import {
            book,
            replace,
            pick,
        } => import::import(&client, cwd, &book, &pick, replace, out).await,
        Command::Export { dir, replace, pick } => {
            export::export(&client, cwd, &dir, &pick, replace, out).await
        }
        Command::Loop(command) => {
            // the pane named, else the one this process runs in, as its environment says
            let var = |name: &str| std::env::var(name).ok();
            match command {
                // the older names, which do as the new ones do
                LoopCommand::Start(start) => drive.start(&start, out).await,
                LoopCommand::Stop { pane } => drive.stop(pane.as_deref(), out).await,
                LoopCommand::Take(take) => drive.take(&take, out).await,
                LoopCommand::Attach(join) => drive.join(&join, out).await,
                LoopCommand::Detach => drive.detach(out).await,
                LoopCommand::Pause { pane } => {
                    let here = loops::Here::find(pane.as_deref(), var)?;
                    loops::pause(&client, &here, out).await
                }
                LoopCommand::Ls { pick } => {
                    let here = reef_api::Pane::from_env(var);
                    loops::ls(&client, cwd, here.as_ref(), &pick, out).await
                }
                LoopCommand::Log { pick, paging } => {
                    let project = picked(&client, cwd, &pick).await?;
                    let older = paging.older.as_deref();
                    history::loops(&client, &project.name, older, paging.all, out).await
                }
                LoopCommand::Release { id, pick } => {
                    // a group done by it moves on, the injector reaching the same service
                    let spawn = |order: &clear::Clear| {
                        clear::spawn(order, named.as_deref(), credentials.as_deref())
                    };
                    loops::release(&client, cwd, &id, &pick, spawn, out).await
                }
                LoopCommand::Run {
                    start,
                    claude,
                    permission_mode,
                    pick,
                    args,
                } => {
                    // each session's MCP server and hooks reach the same service, through the
                    // config this reef read
                    let runs = runner::Runs {
                        claude,
                        start,
                        mode: permission_mode,
                        args,
                        conf: conf.source.clone(),
                        credentials: conf.credentials.clone(),
                    };
                    // and so does an attached session's follower
                    let spawn = |follow: &follow::Follow| {
                        follow::spawn(follow, conf.source.as_deref(), conf.credentials.as_deref())
                    };
                    loop_run(&client, cwd, var, &runs, &pick, spawn, out).await
                }
            }
        }
        Command::Hook(HookCommand::SessionStart { pane }) => {
            // the session's pane, then the event Claude Code handed the hook
            let var = |name: &str| std::env::var(name).ok();
            let here = loops::Here::find(pane.as_deref(), var)?;
            // and the inbox of a follower of its Claude Code process, if one follows it
            let inbox = here.pid.and_then(|pid| follow::inbox_of(var, pid).ok());
            let input = stdin()?;
            loops::session_start(
                &client,
                &input,
                cwd,
                &here.pane,
                here.pid,
                inbox.as_deref(),
                out,
            )
            .await
        }
        Command::Hook(HookCommand::UserPromptSubmit { pane }) => {
            // the session's pane, if it can be found, then the event Claude Code handed the hook
            let var = |name: &str| std::env::var(name).ok();
            let here = loops::Here::find(pane.as_deref(), var).ok();
            let input = stdin()?;
            let pane = here.as_ref().map(|here| &here.pane);
            title::user_prompt_submit(&client, &input, pane, out).await
        }
        Command::Hook(HookCommand::PostCommit) => hook::post_commit(&client, cwd, out).await,
        Command::Hook(HookCommand::PostRewrite { kind }) => {
            // git writes the commits it rewrote to the hook, which are drained unread
            stdin()?;
            hook::post_rewrite(&client, cwd, &kind, out).await
        }
        Command::Hook(HookCommand::PostMerge { .. }) => hook::post_merge(&client, cwd, out).await,
        Command::Code(CodeCommand::Ingest { pick }) => {
            code::ingest_here(&client, cwd, &pick, out).await
        }
        Command::Code(CodeCommand::Ls { file, commit, pick }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            code::ls(&client, cwd, &plan, file.as_deref(), commit.as_deref(), out).await
        }
        Command::Code(CodeCommand::Show { item, commit, pick }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            code::show(&client, cwd, &plan, &item, commit.as_deref(), out).await
        }
        Command::Code(CodeCommand::Edges { item, commit, pick }) => {
            let plan = picked_plan(&client, cwd, &pick).await?;
            code::edges(&client, cwd, &plan, &item, commit.as_deref(), out).await
        }
        Command::Link(LinkCommand::Ls { path, pick, scope }) => {
            // the plan's pages and docs, or the project's own pages
            let picked = match scope.scope.unwrap_or_default() {
                PageScope::Plan => page::Picked::Plan(picked_plan(&client, cwd, &pick).await?),
                PageScope::Project => {
                    page::Picked::Project(picked(&client, cwd, &pick.project).await?.name)
                }
            };
            tie::ls(&client, picked.of(), path.as_deref(), out).await
        }
        Command::Link(LinkCommand::Confirm { place, pick, scope }) => {
            // the plan's pages and docs, or the project's own pages
            let picked = match scope.scope.unwrap_or_default() {
                PageScope::Plan => page::Picked::Plan(picked_plan(&client, cwd, &pick).await?),
                PageScope::Project => {
                    page::Picked::Project(picked(&client, cwd, &pick.project).await?.name)
                }
            };
            tie::confirm(&client, picked.of(), cwd, &place, out).await
        }
        Command::Link(LinkCommand::Changed { pick }) => {
            tie::changed(&client, cwd, &pick, out).await
        }
        Command::Link(LinkCommand::Suggest { place, pick, scope }) => {
            // a page named is the plan's, or the project's own
            let project_pages = scope.scope == Some(PageScope::Project);
            tie::suggest::suggest(&client, cwd, &pick, project_pages, place.as_deref(), out).await
        }
        Command::Link(LinkCommand::Accept {
            place,
            name,
            link,
            pick,
            scope,
        }) => {
            // a page named is the plan's, or the project's own
            let project_pages = scope.scope == Some(PageScope::Project);
            tie::suggest::accept(
                &client,
                cwd,
                &pick,
                project_pages,
                &place,
                &name,
                &link,
                out,
            )
            .await
        }
        Command::Hook(HookCommand::PostToolUse) => {
            let input = stdin()?;
            hook::post_tool_use(&client, cwd, &input, out).await
        }
        Command::Hook(HookCommand::PreToolUse { pane }) => {
            // the pane named, else the session's, and none holds nothing back
            let var = |name: &str| std::env::var(name).ok();
            let pane = match pane {
                Some(key) => Some(key.parse::<reef_api::Pane>()?),
                None => reef_api::Pane::from_env(var),
            };
            // where what it finds is left for PermissionRequest, in reef's state directory
            let records = clear::state_dir(var).ok().map(|dir| dir.join("asked"));
            let input = stdin()?;
            hook::pre_tool_use(&client, cwd, &input, pane.as_ref(), records.as_deref(), out).await
        }
        Command::Hook(HookCommand::PermissionRequest { pane }) => {
            // the pane named, else the session's, and none leaves the dialog as it is
            let var = |name: &str| std::env::var(name).ok();
            let pane = match pane {
                Some(key) => Some(key.parse::<reef_api::Pane>()?),
                None => reef_api::Pane::from_env(var),
            };
            // where PreToolUse left what it found, in reef's state directory
            let records = clear::state_dir(var).ok().map(|dir| dir.join("asked"));
            let input = stdin()?;
            hook::permission_request(&client, cwd, &input, pane.as_ref(), records.as_deref(), out)
                .await
        }
        Command::Hook(HookCommand::SessionEnd { pane }) => {
            // the pane named, else the session's, which says where its answers were given
            let var = |name: &str| std::env::var(name).ok();
            let pane = match pane {
                Some(key) => Some(key.parse::<reef_api::Pane>()?),
                None => reef_api::Pane::from_env(var),
            };
            let input = stdin()?;
            hook::session_end(&client, cwd, &input, pane.as_ref(), out).await
        }
        Command::Hook(HookCommand::Stop { pane }) => {
            // the pane named, else the session's, and none is no loop to end a node of
            let var = |name: &str| std::env::var(name).ok();
            let pane = match pane {
                Some(key) => Some(key.parse::<reef_api::Pane>()?),
                None => reef_api::Pane::from_env(var),
            };
            // the Claude Code process, which the injector asks whether the session is idle
            let pid = var("CLAUDE_PID").and_then(|pid| pid.trim().parse().ok());
            let input = stdin()?;
            // the injector reaches the same service, through the config this reef was named
            let spawn = |order: &clear::Clear| {
                clear::spawn(order, named.as_deref(), credentials.as_deref())
            };
            hook::stop(&client, cwd, &input, pane.as_ref(), pid, spawn, out).await
        }
        Command::Hook(HookCommand::Clear {
            pane,
            session,
            pid,
            holds,
            acted,
            clear,
            paused,
            wait,
            after,
        }) => {
            // what Stop, a start or a take handed it, each part as it was written
            let node = |text: Option<String>| -> anyhow::Result<Option<NodeName>> {
                text.map(|text| {
                    text.parse()
                        .map_err(|error| anyhow::anyhow!("`{text}` names no node: {error}"))
                })
                .transpose()
            };
            // an older Stop's `--after` is the node held and acted on, cleared after
            let order = match node(after)? {
                Some(done) => clear::Clear::after(pane.parse()?, session, pid, done),
                None => clear::Clear {
                    pane: pane.parse()?,
                    session,
                    pid,
                    holds: node(holds)?,
                    acted: node(acted)?,
                    clears: clear,
                    paused,
                    waits: wait,
                },
            };
            clear::run(&client, &order, &mut std::io::stderr()).await
        }
        Command::Hook(HookCommand::Follow {
            session,
            pid,
            claude,
            pane,
            project,
            plan,
            cwd: dir,
            inbox,
            transcript,
        }) => {
            // the session as it attached, which the follower attaches again if it is forgotten
            let follow = follow::Follow {
                attach: Attach {
                    id: Some(session),
                    pane: pane.parse()?,
                    project,
                    plan,
                    host: runner::host_name(),
                    cwd: dir,
                    state: SessionState::Working,
                    entries: Vec::new(),
                    prompts: Vec::new(),
                    claude: Some(claude),
                },
                pid,
                inbox,
                transcript,
            };
            // its log is its standard error, which `reef loop run` pointed at follow.log
            follow::run(&client, &follow, &mut std::io::stderr())
                .await
                .map(|_| ())
        }
        Command::Hook(HookCommand::WorktreeCreate) => {
            // the session's pane, which joins the node's member if it is one
            let var = |name: &str| std::env::var(name).ok();
            let pane = reef_api::Pane::from_env(var);
            let input = stdin()?;
            // Claude Code reads the path from standard output, so the rest goes to standard error
            let mut said = std::io::stderr();
            hook::worktree_create(&client, cwd, &input, pane.as_ref(), &mut said, out).await
        }
        Command::Hook(HookCommand::WorktreeRemove) => {
            let input = stdin()?;
            hook::worktree_remove(&client, &input, out).await
        }
        Command::Mcp { pick } => {
            // the pane the session runs in, its multiplexer's else the Claude Code that started it
            let var = |name: &str| std::env::var(name).ok();
            let pane = loops::server_pane(var, std::os::unix::process::parent_id());
            // the protocol owns standard output, so nothing is printed to `out`
            let tools = Tools::new(client, cwd.to_path_buf(), pick).in_pane(pane);
            mcp::serve(tools, tokio::io::stdin(), tokio::io::stdout()).await
        }
        Command::Login {
            user,
            password_file,
            label,
        } => {
            let file = password_file.map(|file| cwd.join(file));
            login::login(
                &client,
                user.as_deref(),
                file.as_deref(),
                label.as_deref(),
                out,
            )
            .await
        }
        Command::Logout => login::logout(&client, out).await,
        Command::Whoami => login::whoami(&client, out).await,
        Command::User(UserCommand::Add {
            name,
            admin,
            password_file,
        }) => {
            let file = password_file.map(|file| cwd.join(file));
            login::user_add(&client, &name, admin, file.as_deref(), out).await
        }
        Command::User(UserCommand::Ls) => login::user_ls(&client, out).await,
        Command::User(UserCommand::Log { paging }) => {
            history::users(&client, paging.older.as_deref(), paging.all, out).await
        }
        Command::User(UserCommand::Passwd {
            name,
            password_file,
            current_file,
        }) => {
            let password_file = password_file.map(|file| cwd.join(file));
            let current_file = current_file.map(|file| cwd.join(file));
            let files = login::PasswordFiles {
                new: password_file.as_deref(),
                current: current_file.as_deref(),
            };
            login::user_passwd(&client, name.as_deref(), files, out).await
        }
        Command::User(UserCommand::Rm { name }) => login::user_rm(&client, &name, out).await,
        Command::Token(TokenCommand::Ls { user }) => {
            login::token_ls(&client, user.as_deref(), out).await
        }
        Command::Token(TokenCommand::Revoke { ids, others }) => {
            login::token_revoke(&client, &ids, others, out).await
        }
        Command::Preference(PreferenceCommand::Ls) => preference::ls(&client, cwd, out).await,
        Command::Preference(PreferenceCommand::Set { key, value, scope }) => {
            preference::set(&client, cwd, &key, Some(&value), &scope, out).await
        }
        Command::Preference(PreferenceCommand::Clear { key, scope }) => {
            preference::set(&client, cwd, &key, None, &scope, out).await
        }
        Command::Update {
            check,
            force,
            auto,
            into,
        } => {
            let asked = update::Asked {
                check,
                force,
                auto,
                into: into.map(|into| cwd.join(into)),
            };
            // the updater's word goes to its log, its standard error, and a hand's to the terminal
            match auto {
                true => update::update(&client, &asked, &mut std::io::stderr()).await,
                false => update::update(&client, &asked, out).await,
            }
        }
        // written above, before the config was read
        Command::Skill { .. } => unreachable!("the skill is written before the config is read"),
        Command::Claude(_) => unreachable!("a repo is set up before the config is read"),
        Command::Test { .. } => unreachable!("the tests run before the config is read"),
        Command::Version { .. } => unreachable!("the build is printed before the config is read"),
    }
}

/// Reads all of standard input, as a hook is handed its event
fn stdin() -> anyhow::Result<String> {
    // the whole of it, which the hook's caller closes once written
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
    Ok(input)
}

/// Registers a project for the repo that holds a directory
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `name` - The project's name
/// * `repo` - A directory in its repo, else the working directory
/// * `out` - Where to print the project registered
async fn project_add<W: Write>(
    client: &Client,
    cwd: &Path,
    name: &str,
    repo: Option<&Path>,
    out: &mut W,
) -> anyhow::Result<()> {
    // the service reads the repo as this host sees it, so it is sent absolute
    let dir = std::path::absolute(cwd.join(repo.unwrap_or(Path::new("."))))?;
    match client.add_project(name, &dir).await? {
        // the service located the repo's root, which is what was registered
        AddedProject::Added(project) => {
            writeln!(
                out,
                "registered `{}` for {}",
                project.name,
                project.repo.display()
            )?;
            Ok(())
        }
        AddedProject::NameTaken => {
            anyhow::bail!("a project named `{name}` is already registered")
        }
        AddedProject::RepoTaken { project } => anyhow::bail!(
            "the repo that holds {} is already registered as `{project}`",
            dir.display()
        ),
    }
}

/// Registers a project by its git URL, which the service clones before it answers
///
/// # Arguments
///
/// * `client` - The service's client
/// * `name` - The project's name
/// * `url` - The URL its repo is fetched from
/// * `branch` - The branch whose docs the service reads, else the remote's default
/// * `token` - The personal access token to fetch it with, if it is private
/// * `out` - Where to print the project registered
async fn project_add_remote<W: Write>(
    client: &Client,
    name: &str,
    url: &str,
    branch: Option<&str>,
    token: Option<NewToken>,
    out: &mut W,
) -> anyhow::Result<()> {
    // the service checks the URL, clones it with any token, and reads its branch's tip
    match client.add_remote_project(name, url, branch, token).await? {
        AddedProject::Added(project) => {
            writeln!(
                out,
                "registered `{}` for {}",
                project.name,
                shown_repo(&project)
            )?;
            // a token kept says so, never what it is
            if let Some(token) = project
                .remote
                .as_ref()
                .and_then(|remote| remote.token.as_ref())
            {
                writeln!(out, "its token is kept sealed, sent as `{}`", token.user)?;
            }
            Ok(())
        }
        AddedProject::NameTaken => {
            anyhow::bail!("a project named `{name}` is already registered")
        }
        AddedProject::RepoTaken { project } => {
            anyhow::bail!("the repo {url} fetches from is already registered as `{project}`")
        }
    }
}

/// Makes a remote project a new push secret and says where its forge posts pushes, or removes
/// its secret
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose project is hooked unless another is named
/// * `remove` - Whether to remove its secret rather than make one
/// * `pick` - The project named instead, if one is
/// * `out` - Where to say what came of it
async fn project_hook<W: Write>(
    client: &Client,
    cwd: &Path,
    remove: bool,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the project, then its secret made or removed by the service
    let project = picked(client, cwd, pick).await?;
    let answer = match remove {
        true => client.remove_push_secret(&project.name).await?,
        false => client.make_push_secret(&project.name).await?,
    };
    match answer {
        PushSecret::Made {
            secret,
            path,
            replaced,
        } => {
            // what to give the forge, and where this reef reaches the webhook
            let replacing = match replaced {
                true => ", replacing the one made before, which signs nothing now",
                false => "",
            };
            writeln!(out, "`{}` has a new push secret{replacing}:", project.name)?;
            writeln!(out)?;
            writeln!(out, "  URL     {}", client.url_of(&path))?;
            writeln!(out, "  secret  {secret}")?;
            writeln!(out)?;
            writeln!(
                out,
                "Add a webhook for push events to its repo on its forge, posting JSON to that URL \
                 with this secret: GitHub, Gitea, Forgejo, Gogs and Bitbucket sign each delivery \
                 with it, and GitLab sends it as its token. It is shown this once: run `reef \
                 project hook` again for a new one."
            )?;
            // a forge on another host can't reach this host's loopback
            if client.is_loopback() {
                writeln!(
                    out,
                    "That URL is this host's loopback: the forge needs the address the service's \
                     `[api.tls]` listener serves, at the same path."
                )?;
            }
        }
        PushSecret::Removed { was_set: true } => writeln!(
            out,
            "`{}`'s push secret is removed, so its webhook fetches nothing",
            project.name
        )?,
        PushSecret::Removed { was_set: false } => {
            writeln!(out, "`{}` had no push secret to remove", project.name)?
        }
        PushSecret::Local => anyhow::bail!(
            "project `{}` reads its docs from {} on the service's host as they stand, so it is \
             never fetched and has no push webhook",
            project.name,
            project.repo.display()
        ),
    }
    Ok(())
}

/// How `reef project token` was told to give a token, or take one away
pub struct TokenGiven<'a> {
    /// The file to read the token from, `-` for standard input, or `None` for the terminal
    pub file: Option<&'a Path>,
    /// The username to send it as, else the service's default
    pub user: Option<String>,
    /// Whether to remove the project's token rather than set one
    pub remove: bool,
}

/// Reads a personal access token: a file's first line, standard input's for `-`, else asked
/// for on the terminal with echo off
///
/// # Arguments
///
/// * `cwd` - The working directory, which a relative path is read from
/// * `file` - The file to read it from, `-` for standard input, or `None` for the terminal
/// * `project` - The project it is for, which the terminal's prompt names
/// * `user` - The username to send it as, else the service's default
fn read_token(
    cwd: &Path,
    file: Option<&Path>,
    project: &str,
    user: Option<String>,
) -> anyhow::Result<NewToken> {
    // `-` is standard input, so it is never read as a file in the working directory
    let file = file.map(|file| match file == Path::new("-") {
        true => file.to_path_buf(),
        false => cwd.join(file),
    });
    let prompt = format!("personal access token for `{project}`: ");
    let token = reef_api::prompt::read_password(&prompt, file.as_deref())?;
    let token = token.trim();
    anyhow::ensure!(!token.is_empty(), "no token was given for `{project}`");
    Ok(NewToken::new(token, user))
}

/// Sets a remote project's personal access token, read from a file or the terminal, or
/// removes it, and says what came of it
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose project gets it unless another is named
/// * `given` - Where to read the token from and who to send it as, or to remove it
/// * `pick` - The project named instead, if one is
/// * `out` - Where to say what came of it
async fn project_token<W: Write>(
    client: &Client,
    cwd: &Path,
    given: TokenGiven<'_>,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the project, which must be fetched to take a token, before one is asked for
    let project = picked(client, cwd, pick).await?;
    let local = || {
        anyhow::anyhow!(
            "project `{}` reads its docs from {} on the service's host as they stand, so it is \
             never fetched and takes no token",
            project.name,
            project.repo.display()
        )
    };
    if project.remote.is_none() {
        return Err(local());
    }
    // then its token set or removed by the service
    let answer = match given.remove {
        true => client.remove_token(&project.name).await?,
        false => {
            let token = read_token(cwd, given.file, &project.name, given.user)?;
            client.set_token(&project.name, &token).await?
        }
    };
    let url = project.shown_repo();
    match answer {
        TokenSet::Set { replaced: false } => writeln!(
            out,
            "`{}`'s token is set (it reaches `{url}`)",
            project.name
        )?,
        TokenSet::Set { replaced: true } => writeln!(
            out,
            "`{}`'s token is replaced (it reaches `{url}`)",
            project.name
        )?,
        TokenSet::Removed { was_set: true } => writeln!(
            out,
            "`{}`'s token is removed, so the service fetches it as its own account",
            project.name
        )?,
        TokenSet::Removed { was_set: false } => {
            writeln!(out, "`{}` had no token to remove", project.name)?
        }
        TokenSet::Local => return Err(local()),
    }
    Ok(())
}

/// Fetches a remote project's branch, and says whether it moved
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `pick` - The project named, if one was
/// * `out` - Where to print what came of it
async fn project_fetch<W: Write>(
    client: &Client,
    cwd: &Path,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the project, then its branch's tip, fetched by the service
    let project = picked(client, cwd, pick).await?;
    let branch = project
        .remote
        .as_ref()
        .map(|remote| remote.branch.clone())
        .unwrap_or_default();
    let fetched = client.fetch_project(&project.name).await?;
    match &fetched {
        Fetched::Moved { from, to, .. } => writeln!(
            out,
            "`{}`'s `{branch}` moved from {} to {}",
            project.name,
            short(from),
            short(to)
        )?,
        Fetched::Unchanged { commit, .. } => writeln!(
            out,
            "`{}`'s `{branch}` is still at {}",
            project.name,
            short(commit)
        )?,
        Fetched::Local => anyhow::bail!(
            "project `{}` reads its docs from {} on the service's host as they stand, so there is \
             nothing to fetch",
            project.name,
            project.repo.display()
        ),
    }
    // then each other branch a plan follows, in the order the service fetched them
    for each in fetched.branches() {
        match each {
            BranchFetched::Moved {
                branch,
                from: Some(from),
                to,
            } => writeln!(
                out,
                "`{}`'s `{branch}` moved from {} to {}",
                project.name,
                short(from),
                short(to)
            )?,
            BranchFetched::Moved {
                branch,
                from: None,
                to,
            } => writeln!(
                out,
                "`{}`'s `{branch}` was fetched at {}",
                project.name,
                short(to)
            )?,
            BranchFetched::Unchanged { branch, commit } => writeln!(
                out,
                "`{}`'s `{branch}` is still at {}",
                project.name,
                short(commit)
            )?,
            BranchFetched::Failed { branch, error } => writeln!(
                out,
                "`{}`'s `{branch}` couldn't be fetched, so its plans read it where it was: {error}",
                project.name
            )?,
        }
    }
    Ok(())
}

/// A commit's first seven hex digits, as git abbreviates it
///
/// # Arguments
///
/// * `commit` - The commit's full hex id
fn short(commit: &str) -> &str {
    // a commit is hex, so any byte is a char boundary
    &commit[..commit.len().min(7)]
}

/// A project's repo as `ls` and `show` print it: a remote's URL and the commit its docs are read
/// at, else the repo's path on the service's host
///
/// # Arguments
///
/// * `project` - The project
fn shown_repo(project: &Project) -> String {
    match &project.remote {
        Some(remote) => format!("{} (`{}` at {})", remote.url, remote.branch, remote.short()),
        None => project.repo.display().to_string(),
    }
}

/// A project as `ls` and `show` print it: its repo, then who registered it, if anyone known did
///
/// # Arguments
///
/// * `project` - The project
fn project_line(project: &Project) -> String {
    let mut line = shown_repo(project);
    if let Some(registered) = project
        .registered
        .as_ref()
        .and_then(|registered| history::by_whom("registered", &registered.author))
    {
        line.push_str(", ");
        line.push_str(&registered);
    }
    // a private remote's token, by who set it and when, so an expired one can be told
    if let Some(token) = project
        .remote
        .as_ref()
        .and_then(|remote| remote.token.as_ref())
    {
        line.push_str(", ");
        line.push_str(&token_line(token));
    }
    line
}

/// A remote's token as `ls` and `show` print it: who set it, if anyone known did, and the day
///
/// # Arguments
///
/// * `token` - The token, as the service shows it
fn token_line(token: &TokenShown) -> String {
    // the day it was set, in UTC
    let day = update::day(i64::try_from(token.set_at / 1000).unwrap_or(i64::MAX));
    match history::by_whom("token set", &token.set_by) {
        Some(by) => format!("{by}, {day}"),
        None => format!("token set {day}"),
    }
}

/// Lists every registered project and its repo
///
/// # Arguments
///
/// * `client` - The service's client
/// * `out` - Where to print them
async fn project_ls<W: Write>(client: &Client, out: &mut W) -> anyhow::Result<()> {
    // every project, by name, its repo and who registered it beside it
    let projects = client.projects().await?;
    let rows = projects
        .iter()
        .map(|project| (project.name.clone(), project_line(project)));
    columns(out, rows)
}

/// Removes a project, which only an admin may, once its name is typed on the terminal or
/// `--yes` is passed, and says what went
///
/// # Arguments
///
/// * `client` - The service's client
/// * `name` - The project's name
/// * `yes` - Whether to remove it without asking
/// * `interactive` - Whether a person at a terminal can be asked to confirm
/// * `out` - Where to say what went
async fn project_rm<W: Write>(
    client: &Client,
    name: &str,
    yes: bool,
    interactive: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    // what would go, said before anything does
    let Some(project) = client
        .projects()
        .await?
        .into_iter()
        .find(|project| project.name == name)
    else {
        anyhow::bail!("no project is named `{name}` at {}", client.base());
    };
    let plans: Vec<String> = client
        .plans(name)
        .await?
        .into_iter()
        .map(|plan| plan.name.plan)
        .collect();
    let going = removal_warning(&project, &plans);
    // confirmed by its name typed, by --yes, or not at all
    match (yes, interactive) {
        (true, _) => {}
        (false, true) => {
            let typed = confirm_name(&going, name).await?;
            if typed != name {
                anyhow::bail!("`{typed}` isn't `{name}`, so nothing was removed");
            }
        }
        (false, false) => anyhow::bail!(
            "{going}, so it is removed only once its name is typed on a terminal: pass --yes to \
             remove it with no terminal"
        ),
    }
    match client.remove_project(name).await? {
        ProjectRemoved::Removed(removed) => {
            writeln!(
                out,
                "removed `{name}` from {}: {}",
                client.base(),
                removed.describe()
            )?;
            Ok(())
        }
        ProjectRemoved::NoSuchProject => {
            anyhow::bail!("no project is named `{name}` at {}", client.base())
        }
    }
}

/// What removing a project takes with it, as its confirmation says
///
/// # Arguments
///
/// * `project` - The project
/// * `plans` - The names of its plans
fn removal_warning(project: &Project, plans: &[String]) -> String {
    // its plans by name, then everything of theirs, then a remote's clone
    let plans = match plans {
        [] => "no plans".to_string(),
        [plan] => format!("plan `{plan}`"),
        plans => format!(
            "{} plans ({})",
            plans.len(),
            plans
                .iter()
                .map(|plan| format!("`{plan}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let clone = match &project.remote {
        Some(remote) => format!(", and the service's clone of {}", remote.url),
        None => String::new(),
    };
    format!(
        "removing `{}` deletes {plans} with every node, page, queue entry, work record, comment \
         and edit of theirs{clone}, for good",
        project.name
    )
}

/// Removes one plan of a project, which only an admin may, once its name is typed on the
/// terminal or `--yes` is passed, and says what went (C164)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `name` - The plan's name within its project
/// * `yes` - Whether to remove it without asking
/// * `interactive` - Whether a person at a terminal can be asked to confirm
/// * `pick` - The project the plan is in, if not the working directory's
/// * `out` - Where to say what went
async fn plan_rm<W: Write>(
    client: &Client,
    cwd: &Path,
    name: &str,
    yes: bool,
    interactive: bool,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the plan's full name, and that its project lists it, before anything is asked
    let project = picked(client, cwd, pick).await?;
    let plan = PlanName::new(project.name.clone(), name)?;
    let missing = || {
        anyhow::anyhow!(
            "no plan is named `{name}` in `{}` at {}",
            project.name,
            client.base()
        )
    };
    let plans = client.plans(&project.name).await?;
    if !plans.iter().any(|listed| listed.name == plan) {
        return Err(missing());
    }
    let going = format!(
        "removing plan `{plan}` deletes its nodes and pages with every queue entry, work record,          comment, attachment and edit of theirs, for good"
    );
    // confirmed by its name typed, by --yes, or not at all
    match (yes, interactive) {
        (true, _) => {}
        (false, true) => {
            let typed = confirm_name(&going, name).await?;
            if typed != name {
                anyhow::bail!("`{typed}` isn't `{name}`, so nothing was removed");
            }
        }
        (false, false) => anyhow::bail!(
            "{going}, so it is removed only once its name is typed on a terminal: pass --yes to \
             remove it with no terminal"
        ),
    }
    match client.remove_plan(&plan).await? {
        PlanRemoved::Removed(removed) => {
            writeln!(
                out,
                "removed plan `{name}` from `{}` at {}: {}",
                project.name,
                client.base(),
                removed.describe()
            )?;
            Ok(())
        }
        PlanRemoved::Held { pane, node } => anyhow::bail!(
            "`{plan}` wasn't removed, since the loop in {pane} holds `{node}`: stop it with `reef \
             stop --pane {pane}`, or let go of a member of its group with `reef loop release {}`, \
             then remove the plan",
            node.id
        ),
        PlanRemoved::NoSuchPlan => Err(missing()),
    }
}

/// Asks the person at the terminal to type a project's or a plan's name to remove it, answering
/// what they typed, its line ending left off
///
/// # Arguments
///
/// * `going` - What removing it takes with it
/// * `name` - The project's or the plan's name
async fn confirm_name(going: &str, name: &str) -> anyhow::Result<String> {
    // asked on standard error, so standard output says only what was done
    let ask = format!("{going}.\nType `{name}` to remove it: ");
    let typed = tokio::task::spawn_blocking(move || {
        let mut stderr = std::io::stderr();
        stderr.write_all(ask.as_bytes())?;
        stderr.flush()?;
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        Ok::<_, std::io::Error>(line)
    })
    .await??;
    Ok(typed.trim_end_matches(['\r', '\n']).to_string())
}

/// Shows the project the working directory belongs to, or the one named
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `pick` - The project named, if one was
/// * `out` - Where to print it
async fn project_show<W: Write>(
    client: &Client,
    cwd: &Path,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the project, its repo and who registered it
    let project = picked(client, cwd, pick).await?;
    let line = project_line(&project);
    columns(out, [(project.name, line)].into_iter())
}

/// Lists a new, empty plan in the picked project
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `name` - The plan's name within its project
/// * `pick` - The project named, if one was
/// * `out` - Where to print what came of it
async fn plan_new<W: Write>(
    client: &Client,
    cwd: &Path,
    name: &str,
    branch: Option<String>,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the plan's full name keeps the rule names share
    let project = picked(client, cwd, pick).await?;
    let plan = PlanName::new(project.name.clone(), name)?;
    // a plan already listed is left as it is, which is no failure
    match client.add_plan(&plan).await?.added {
        true => writeln!(out, "listed `{plan}`")?,
        false => writeln!(out, "`{plan}` is already listed")?,
    }
    // then the branch it follows, if one was named
    if let Some(branch) = branch {
        branched(client, &project, &plan, Some(branch), out).await?;
    }
    Ok(())
}

/// Sets the branch a plan of the picked project follows, or drops it with `--clear`
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `name` - The plan's name within its project
/// * `branch` - The branch to follow, or `None` for the project's own
/// * `pick` - The project named, if one was
/// * `out` - Where to print what came of it
async fn plan_branch<W: Write>(
    client: &Client,
    cwd: &Path,
    name: &str,
    branch: Option<String>,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the plan's full name keeps the rule names share
    let project = picked(client, cwd, pick).await?;
    let plan = PlanName::new(project.name.clone(), name)?;
    branched(client, &project, &plan, branch, out).await
}

/// Names the docs a plan of the picked project reads as its book, or clears them, or prints
/// what it names and its chapters
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `name` - The plan's name within its project
/// * `path` - The folder or summary to name, if one was
/// * `clear` - Whether to name none
/// * `pick` - The project named, if one was
/// * `out` - Where to print what came of it
async fn plan_docs<W: Write>(
    client: &Client,
    cwd: &Path,
    name: &str,
    path: Option<String>,
    clear: bool,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // find the project to use and build the plan's full name, which checks the name is valid
    let project = picked(client, cwd, pick).await?;
    let plan = PlanName::new(project.name.clone(), name)?;
    // print the plan's book as an outline when neither a path nor `--clear` was given
    if path.is_none() && !clear {
        let book = client.book(&plan).await?;
        return print_book(&plan, &book, out);
    }
    // ask the service to name or clear the plan's docs, checked against the whole plan first
    match client.set_plan_docs(&plan, path).await? {
        DocsNamed::Applied {
            plan: info,
            changed,
        } => {
            // say "already" when the plan named these docs before
            let already = match changed {
                true => "",
                false => " already",
            };
            // print the docs the plan names now, or that it names none
            match &info.docs {
                Some(docs) => writeln!(
                    out,
                    "`{plan}` reads its docs from `{}`{already}",
                    shown_docs(docs)
                )?,
                None => writeln!(
                    out,
                    "`{plan}` names no docs{already}: its book is its root node, then its pages"
                )?,
            }
            Ok(())
        }
        DocsNamed::Refused(problems) => {
            // fail with each problem the docs would add on an indented line of its own
            let lines: Vec<String> = problems
                .iter()
                .map(|problem| format!("  {problem}"))
                .collect();
            anyhow::bail!(
                "`{plan}` names what it did, since those docs would add these problems:\n{}",
                lines.join("\n")
            )
        }
    }
}

/// Prints what a plan's book is read from, then its chapters as an outline: each chapter by its
/// number, title and doc, indented by its depth, each part as `# title`, and each separator as
/// `---`
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `book` - Its book
/// * `out` - Where to print it
fn print_book<W: Write>(plan: &PlanName, book: &Book, out: &mut W) -> anyhow::Result<()> {
    // print where the book is read from
    match &book.from {
        BookFrom::Folder { path } | BookFrom::Summary { path } => {
            writeln!(out, "`{plan}` reads its docs from `{}`", shown_docs(path))?;
        }
        BookFrom::Plan => writeln!(
            out,
            "`{plan}` names no docs: its book is its root node, then its pages"
        )?,
    }
    // print the title its summary gives it, if it has one
    if let Some(title) = &book.title {
        writeln!(out, "titled {title}")?;
    }
    // say so when the book has no chapters at all
    if book.items.is_empty() {
        writeln!(out, "it has no chapters")?;
    }
    // print each item, with a chapter's own items indented beneath it
    for line in outline(&book.items) {
        writeln!(out, "{line}")?;
    }
    Ok(())
}

/// A book's items as an outline's lines: each chapter by its number, title and doc, or the node
/// it shows, indented two spaces a level, each part as `# title`, and each separator as `---`
///
/// # Arguments
///
/// * `items` - The book's items
fn outline(items: &[BookItem]) -> Vec<String> {
    /// Adds each item's lines at a depth
    ///
    /// # Arguments
    ///
    /// * `items` - The items
    /// * `depth` - How deep they are
    /// * `out` - Where each line is added
    fn walk(items: &[BookItem], depth: usize, out: &mut Vec<String>) {
        // indent each line two spaces for every level deep it is
        let indent = "  ".repeat(depth);
        for item in items {
            match item {
                BookItem::Chapter(chapter) => {
                    // start with the chapter's number, which a prefix or suffix chapter lacks
                    let mut line = indent.clone();
                    if !chapter.number.is_empty() {
                        line.push_str(&chapter.shown_number());
                        line.push(' ');
                    }
                    // add its title, then the doc or node it shows, if any
                    line.push_str(&chapter.title);
                    match (&chapter.path, &chapter.node) {
                        (Some(path), _) => line.push_str(&format!(" ({path})")),
                        (None, Some(node)) => line.push_str(&format!(" (node {node})")),
                        (None, None) => {}
                    }
                    out.push(line);
                    // add the chapters nested under it one level deeper
                    walk(&chapter.items, depth + 1, out);
                }
                // print a part's title as a heading
                BookItem::Part { title } => out.push(format!("{indent}# {title}")),
                // print a separator as a rule
                BookItem::Separator => out.push(format!("{indent}---")),
            }
        }
    }
    // walk the book's items from the top level down
    let mut out = Vec::new();
    walk(items, 0, &mut out);
    out
}

/// Moves a plan of the picked project to the branch its branch was merged into, as the working
/// directory's checkout's history says
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, a checkout of the project
/// * `name` - The plan's name within its project
/// * `pick` - The project named, if one was
/// * `out` - Where to print what came of it
async fn plan_merged<W: Write>(
    client: &Client,
    cwd: &Path,
    name: &str,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the plan, the branch it follows, and its nodes' work, read before git is
    let project = picked(client, cwd, pick).await?;
    let plan = PlanName::new(project.name.clone(), name)?;
    let plans = client.plans(&project.name).await?;
    let info = plans
        .iter()
        .find(|info| info.name == plan)
        .ok_or_else(|| anyhow::anyhow!("`{plan}` is not listed: `reef plan ls` lists its plans"))?;
    let records = client.work(&project.name).await?;
    // where the plan's branch was merged, read from the checkout's history
    let to = merged_into(cwd, &project, info, &records)?;
    writeln!(out, "`{plan}`'s branch was merged into `{to}`")?;
    branched(client, &project, &plan, Some(to), out).await
}

/// The branch a plan's branch was merged into, as a checkout's history says
///
/// The old branch's last commit is the checkout's own or its remote's, else the commit the
/// service last fetched of it, else the newest capture of a node of the plan started on it, so a
/// branch deleted after its merge is still followed.
///
/// # Arguments
///
/// * `cwd` - The working directory, a checkout of the project
/// * `project` - The project
/// * `info` - The plan
/// * `records` - The project's work records
fn merged_into(
    cwd: &Path,
    project: &Project,
    info: &PlanInfo,
    records: &[WorkRecord],
) -> anyhow::Result<String> {
    // the checkout, and the branch the plan follows now
    let here = Here::read(cwd, project).ok_or_else(|| {
        anyhow::anyhow!(
            "`--merged` reads the history of a checkout of `{}`: run it from one",
            project.name
        )
    })?;
    let Some(old) = followed(project, info, here.main_branch.as_deref()).map(str::to_string) else {
        anyhow::bail!(
            "`{}` reads its project's working tree, on no branch: name the branch it follows",
            info.name
        );
    };
    let checkout = Checkout::open(cwd)?;
    let tips = checkout.branch_tips()?;
    // its last commit: here, else as the service last fetched it, else its newest capture
    let captured = records
        .iter()
        .filter(|record| record.node.plan == info.name)
        .filter(|record| record.start.branch.as_deref() == Some(old.as_str()))
        .flat_map(|record| record.captures.iter())
        .max_by_key(|capture| capture.at)
        .map(|capture| capture.shas.head.clone());
    let tip = tips
        .iter()
        .find(|(name, _)| *name == old)
        .map(|(_, tip)| tip.clone())
        .or_else(|| {
            project
                .remote
                .as_ref()
                .and_then(|remote| remote.commit_of(Some(&old)).map(str::to_string))
        })
        .or(captured)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "nothing here says where `{old}` was last: name the branch to follow, \
                 `reef plan branch {} <branch>`",
                info.name.plan
            )
        })?;
    if !checkout.has_object(&tip)? {
        anyhow::bail!(
            "this checkout has no commit {}, where `{old}` was last: fetch it, then try again",
            reef_api::project::short(&tip)
        );
    }
    // every other branch whose history holds it
    let mut holding = Vec::new();
    for (name, at) in &tips {
        if *name != old && checkout.is_ancestor(&tip, at)? {
            holding.push(name.clone());
        }
    }
    // the project's own branch first, then the checkout's, else the one that holds it
    let own = match &project.remote {
        Some(remote) => Some(remote.branch.as_str()),
        None => here.main_branch.as_deref(),
    };
    pick_merged(
        &info.name.plan,
        &old,
        &tip,
        &holding,
        own,
        here.branch.as_deref(),
    )
}

/// The branch to follow of those that hold an old branch's last commit: the project's own,
/// else the checkout's, else the only one, refused where none holds it or several do
///
/// # Arguments
///
/// * `plan` - The plan's name, for the refusal
/// * `old` - The branch it follows now
/// * `tip` - That branch's last commit
/// * `holding` - The other branches whose history holds it
/// * `own` - The project's own branch, if known
/// * `current` - The branch the checkout has, if any
pub(crate) fn pick_merged(
    plan: &str,
    old: &str,
    tip: &str,
    holding: &[String],
    own: Option<&str>,
    current: Option<&str>,
) -> anyhow::Result<String> {
    let short = reef_api::project::short(tip);
    // none holds it: a squash or a rebase leaves no trace git can follow
    if holding.is_empty() {
        anyhow::bail!(
            "no branch here holds {short}, where `{old}` was last: a squash or a rebase leaves \
             no trace git can follow, so name the branch it went to, `reef plan branch {plan} \
             <branch>`"
        );
    }
    // the project's own, then the checkout's, then the only one
    for preferred in [own, current].into_iter().flatten() {
        if holding.iter().any(|name| name == preferred) {
            return Ok(preferred.to_string());
        }
    }
    match holding {
        [only] => Ok(only.clone()),
        many => {
            let names: Vec<String> = many.iter().map(|name| format!("`{name}`")).collect();
            anyhow::bail!(
                "{short}, where `{old}` was last, is in {}: name the one to follow, `reef plan \
                 branch {plan} <branch>`",
                names.join(", ")
            )
        }
    }
}

/// Sets the branch a plan follows and says what it follows now, or why it can't
///
/// # Arguments
///
/// * `client` - The service's client
/// * `project` - The plan's project, whose remote says where each branch was fetched
/// * `plan` - The plan's full name
/// * `branch` - The branch to follow, or `None` for the project's own
/// * `out` - Where to print what came of it
async fn branched<W: Write>(
    client: &Client,
    project: &Project,
    plan: &PlanName,
    branch: Option<String>,
    out: &mut W,
) -> anyhow::Result<()> {
    match client.set_plan_branch(plan, branch).await? {
        Branched::Applied {
            plan: info,
            changed,
            promotion,
        } => {
            // the project again, since a remote one may have just fetched the branch
            let project = client
                .projects()
                .await?
                .into_iter()
                .find(|listed| listed.name == project.name)
                .unwrap_or_else(|| project.clone());
            let follows = follows(&project, info.branch.as_deref());
            match changed {
                true => writeln!(out, "`{plan}` {follows}")?,
                false => writeln!(out, "`{plan}` {follows} already")?,
            }
            // and what a merge onto the project's own branch promoted and listed (C174)
            if let Some(promotion) = &promotion {
                promotion::merged(plan, promotion, out)?;
            }
            Ok(())
        }
        Branched::NoBranch { branch, reason } => {
            anyhow::bail!("`{plan}` can't follow `{branch}`: {reason}")
        }
        Branched::Refused(problems) => {
            let lines: Vec<String> = problems
                .iter()
                .map(|problem| format!("  {problem}"))
                .collect();
            anyhow::bail!(
                "`{plan}` follows what it did, since its docs at that branch would add these \
                 problems:\n{}",
                lines.join("\n")
            )
        }
    }
}

/// What a plan follows, as a person is told: its branch and where it was fetched, or its
/// project's own
///
/// # Arguments
///
/// * `project` - The plan's project
/// * `branch` - The branch the plan follows, or `None` for its project's own
fn follows(project: &Project, branch: Option<&str>) -> String {
    match (&project.remote, branch) {
        // a remote project's branch, where it was last fetched
        (Some(remote), branch) => {
            let name = branch.unwrap_or(&remote.branch);
            match remote.commit_of(branch) {
                Some(commit) => format!("follows `{name}` at {}", short(commit)),
                None => format!("follows `{name}`, not fetched yet"),
            }
        }
        // a local project's branch, read where it is checked out or at its tip
        (None, Some(branch)) => format!("follows `{branch}`"),
        (None, None) => "reads its project's working tree".to_string(),
    }
}

/// Lists the picked project's plans and the revision each is at, each summed up beneath it if
/// asked
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `pick` - The project named, if one was
/// * `long` - Whether to sum each plan up too
/// * `out` - Where to print them
async fn plan_ls<W: Write>(
    client: &Client,
    cwd: &Path,
    pick: &Pick,
    long: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    // every plan of the project, summed up if asked, which says its listing too
    let project = picked(client, cwd, pick).await?;
    let plans: Vec<(PlanInfo, Vec<String>)> = match long {
        true => client
            .plan_summaries(&project.name)
            .await?
            .into_iter()
            .map(|summary| {
                let lines = summed_up(&summary);
                (summary.plan, lines)
            })
            .collect(),
        false => client
            .plans(&project.name)
            .await?
            .into_iter()
            .map(|info| (info, Vec::new()))
            .collect(),
    };
    // each by name, its listing beside it, and its summary's lines beneath that
    let mut rows = Vec::new();
    for (info, lines) in plans {
        rows.push((info.name.to_string(), listed(&project, &info)));
        rows.extend(lines.into_iter().map(|line| (String::new(), line)));
    }
    columns(out, rows.into_iter())
}

/// A plan's listing as a line: its revision, what it follows, and who listed it
///
/// # Arguments
///
/// * `project` - The plan's project
/// * `info` - The plan as its listing names it
fn listed(project: &Project, info: &PlanInfo) -> String {
    // start the line with the plan's revision and the branch it follows
    let mut line = format!(
        "revision {}, {}",
        info.revision,
        follows(project, info.branch.as_deref())
    );
    // add the docs the plan names, if it names any
    if let Some(docs) = &info.docs {
        line.push_str(&format!(", docs `{}`", shown_docs(docs)));
    }
    // and who listed it, if that is known
    if let Some(listed) = info
        .registered
        .as_ref()
        .and_then(|registered| history::by_whom("listed", &registered.author))
    {
        line.push_str(", ");
        line.push_str(&listed);
    }
    line
}

/// A plan summed up as lines: whether it is active, its state of work, its nodes done, its last
/// update, then each node in progress, live session and live run on it
///
/// # Arguments
///
/// * `summary` - The plan summed up
fn summed_up(summary: &PlanSummary) -> Vec<String> {
    // whether work goes on, its state, and how far it has got
    let mut first = format!(
        "{}, {}, {} of {} nodes done, {} in the last 24 hours",
        if summary.active { "active" } else { "idle" },
        summary.state.describe(),
        summary.nodes.done,
        summary.nodes.total(),
        summary.done_today.len(),
    );
    // when it was last written, and by whom if that is known
    match &summary.updated {
        Some(updated) => {
            first.push_str(&format!(", updated {}", start::when(updated.at)));
            if let Some(who) = updated.author.describe() {
                first.push_str(&format!(" by {who}"));
            }
        }
        None => first.push_str(", no update kept"),
    }
    let mut lines = vec![first];
    // each node in progress, and who started it
    for working in &summary.in_progress {
        let mut line = format!("{} in progress", working.node);
        if let Some(started) = history::by_whom("started", &working.started_by) {
            line.push_str(", ");
            line.push_str(&started);
        }
        lines.push(line);
    }
    // each live session, its loop's node, where it stands, and who attached it
    for session in &summary.sessions {
        let mut line = format!("session {}", session.id);
        if let Some(node) = &session.node {
            line.push_str(&format!(" on {node}"));
        }
        line.push_str(&format!(", {}", session.state.describe()));
        if let Some(attached) = history::by_whom("attached", &session.attached_by) {
            line.push_str(", ");
            line.push_str(&attached);
        }
        lines.push(line);
    }
    // each live run, its node, where it stands, and who started it
    for run in &summary.runs {
        let mut line = format!("run {}", run.id);
        if let Some(node) = &run.node {
            line.push_str(&format!(" on {node}"));
        }
        line.push_str(&format!(", {}", run.state.describe()));
        if let Some(started) = history::by_whom("started", &run.started_by) {
            line.push_str(", ");
            line.push_str(&started);
        }
        lines.push(line);
    }
    lines
}

/// What the commands that drive a pane's loop work from: the service, the working directory, and
/// the config and credentials the injector and the follower they start in the background are
/// handed, so they reach the same service signed in as this reef is
struct Drive<'a> {
    /// The service's client
    client: &'a Client,
    /// The working directory, which picks the project
    cwd: &'a Path,
    /// The config named with `--conf`, which the injector is handed
    named: Option<&'a Path>,
    /// The config this reef read, which a follower is handed
    source: Option<&'a Path>,
    /// The credentials file named, which both are handed
    credentials: Option<&'a Path>,
}

impl Drive<'_> {
    /// Starts the loop of the pane this runs in, or the one named, asks it for its first node,
    /// and attaches the Claude Code session it is typed in to central reef, as `reef start` does
    ///
    /// # Arguments
    ///
    /// * `args` - The pane, and what the loop starts with
    /// * `out` - Where to print what came of it
    async fn start<W: Write>(&self, args: &StartArgs, out: &mut W) -> anyhow::Result<()> {
        // the pane named, else the one this process runs in, as its environment says
        let var = |name: &str| std::env::var(name).ok();
        let here = loops::Here::find(args.pane.as_deref(), var)?;
        // the injector reaches the same service, as Stop's does
        let spawn = |order: &clear::Clear| clear::spawn(order, self.named, self.credentials);
        let starts = loops::Starts {
            session: args.session.clone(),
            width: args.width,
            opens: args.no_open.then_some(false),
        };
        loops::start(
            self.client,
            self.cwd,
            &here,
            &starts,
            &args.pick,
            spawn,
            out,
        )
        .await?;
        // typed in the session's own pane, the session attaches too
        if args.pane.is_none() {
            self.attach_too(var, &args.pick, out).await;
        }
        Ok(())
    }

    /// Attaches the Claude Code session a start is typed in to central reef, as `reef attach`
    /// does, unless it is a runner's or attached already; a failure is said, and the start stands
    ///
    /// # Arguments
    ///
    /// * `var` - Reads one of this process's environment variables
    /// * `pick` - The project and plan the session is shown with, if named
    /// * `out` - Where to print what came of it
    async fn attach_too<W, F>(&self, var: F, pick: &PlanPick, out: &mut W)
    where
        W: Write,
        F: Fn(&str) -> Option<String>,
    {
        // only a terminal's own session, which no follower follows yet
        let Ok(Some(here)) = follow::in_claude(&var) else {
            return;
        };
        if here.pane.runs() || follow::holder(&here.inbox).is_some() {
            return;
        }
        let spawn = |follow: &follow::Follow| follow::spawn(follow, self.source, self.credentials);
        if let Err(error) = follow::attach(self.client, self.cwd, &here, pick, spawn, out).await {
            let _ = writeln!(
                out,
                "reef couldn't attach this session to central reef, so the app won't show it: \
                 {error:#}"
            );
        }
    }

    /// Works a node next, takes the loop's next node as next_task does, or records a node's
    /// start in this checkout, as `reef take` does
    ///
    /// # Arguments
    ///
    /// * `args` - The node, if one, where, and whether only its start is recorded
    /// * `out` - Where to print what came of it
    async fn take<W: Write>(&self, args: &TakeArgs, out: &mut W) -> anyhow::Result<()> {
        // the pane named, else the one this process runs in, as its environment says
        let var = |name: &str| std::env::var(name).ok();
        let in_claude = var("CLAUDE_CODE_SESSION_ID").is_some_and(|id| !id.trim().is_empty());
        let Some(text) = &args.node else {
            // no node named: the loop's next, as next_task takes it
            let here = loops::Here::find(args.pane.as_deref(), var)?;
            let pick = &args.pick.project;
            return task::next_task(
                self.client,
                self.cwd,
                Some(&here.pane),
                pick,
                open::open,
                out,
            )
            .await;
        };
        // outside Claude Code, or when asked, the node's start is recorded here alone
        if args.records(in_claude) {
            return self.start_here(text, args, out).await;
        }
        // else the pane's loop works it next, the injector reaching the same service
        let here = loops::Here::find(args.pane.as_deref(), var)?;
        let spawn = |order: &clear::Clear| clear::spawn(order, self.named, self.credentials);
        loops::take(self.client, self.cwd, &here, text, &args.pick, spawn, out).await
    }

    /// Records a node's start in this checkout, as the older `reef start <ID>` did, the node
    /// named by its id in the picked plan or by its full name
    ///
    /// # Arguments
    ///
    /// * `text` - The node as typed
    /// * `args` - The base branch, whether to start it again, and the plan picked
    /// * `out` - Where to print what came of it
    async fn start_here<W: Write>(
        &self,
        text: &str,
        args: &TakeArgs,
        out: &mut W,
    ) -> anyhow::Result<()> {
        // a full name picks its own project and plan
        let (id, pick) = match text.contains('/') {
            true => {
                let node: NodeName = text.parse()?;
                let pick = PlanPick {
                    project: Pick {
                        project: Some(node.plan.project.clone()),
                    },
                    plan: Some(node.plan.plan.clone()),
                };
                (node.id, pick)
            }
            false => (text.to_string(), args.pick.clone()),
        };
        let base = args.base.as_deref();
        start::start(self.client, self.cwd, &id, &pick, base, args.restart, out).await
    }

    /// Stops the loop of the pane this runs in, or the one named, letting go of its node
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane named, if one was
    /// * `out` - Where to print what came of it
    async fn stop<W: Write>(&self, pane: Option<&str>, out: &mut W) -> anyhow::Result<()> {
        let here = loops::Here::find(pane, |name: &str| std::env::var(name).ok())?;
        loops::stop(self.client, &here, out).await
    }

    /// Attaches the Claude Code session this is typed in to central reef, as `reef attach` does
    ///
    /// # Arguments
    ///
    /// * `pick` - The project and plan the session is shown with, if named
    /// * `out` - Where to print what came of it
    async fn attach<W: Write>(&self, pick: &PlanPick, out: &mut W) -> anyhow::Result<()> {
        let var = |name: &str| std::env::var(name).ok();
        // a runner's own session is in the app already
        if Pane::from_env(var).is_some_and(|pane| pane.runs()) {
            anyhow::bail!("this session is a runner's, which reef's app shows already");
        }
        // only the session it is typed in can be attached
        let Some(here) = follow::in_claude(var)? else {
            anyhow::bail!(
                "`reef attach` attaches the Claude Code session it is typed in: type it in the \
                 session, as `! reef attach`. `reef loop run` runs a loop's sessions headless \
                 instead"
            );
        };
        let spawn = |follow: &follow::Follow| follow::spawn(follow, self.source, self.credentials);
        follow::attach(self.client, self.cwd, &here, pick, spawn, out)
            .await
            .map(|_| ())
    }

    /// Detaches the Claude Code session this is typed in from central reef
    ///
    /// # Arguments
    ///
    /// * `out` - Where to print what came of it
    async fn detach<W: Write>(&self, out: &mut W) -> anyhow::Result<()> {
        // only the session it is typed in can be let go of
        let Some(here) = follow::in_claude(|name: &str| std::env::var(name).ok())? else {
            anyhow::bail!(
                "`reef detach` detaches the Claude Code session it is typed in: type it in the \
                 session `! reef start` or `! reef attach` attached, as `! reef detach`"
            );
        };
        follow::detach(&here, out).await
    }

    /// Has the session this runs in work a member of a loop's group, as `reef join` does
    ///
    /// # Arguments
    ///
    /// * `args` - The member, if one, and where
    /// * `out` - Where to print what came of it
    async fn join<W: Write>(&self, args: &JoinArgs, out: &mut W) -> anyhow::Result<()> {
        let here = loops::Here::find(args.pane.as_deref(), |name: &str| std::env::var(name).ok())?;
        let node = args.node.as_deref();
        loops::attach(self.client, self.cwd, &here, node, &args.pick, out).await
    }
}

/// What `reef loop run` does: typed in a Claude Code session, it attaches that session and starts
/// its follower, and returns; anywhere else, it runs a loop's sessions headless here until
/// Ctrl-C
///
/// A runner's own session is shown already, so it is refused there.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose checkout and project it runs in
/// * `var` - Reads one of this process's environment variables
/// * `runs` - How to run a runner's sessions, none of which an attached session takes
/// * `pick` - The project and plan named, if they were
/// * `spawn` - Starts an attached session's follower in the background, as [`follow::spawn`]
///   does, returning its process
/// * `out` - Where to print what came of it
pub async fn loop_run<W, F, S>(
    client: &Client,
    cwd: &Path,
    var: F,
    runs: &runner::Runs,
    pick: &PlanPick,
    spawn: S,
    out: &mut W,
) -> anyhow::Result<()>
where
    W: Write,
    F: Fn(&str) -> Option<String>,
    S: FnOnce(&follow::Follow) -> anyhow::Result<u32>,
{
    // a runner's own session is in the app already
    let in_session = var("CLAUDE_CODE_SESSION_ID").is_some_and(|id| !id.trim().is_empty());
    if in_session && Pane::from_env(&var).is_some_and(|pane| pane.runs()) {
        anyhow::bail!("this session is a runner's, which reef's app shows already");
    }
    // typed in a Claude Code session, that session attaches, as it runs
    if let Some(here) = follow::in_claude(&var)? {
        let asked = runs.start || runs.claude.is_some() || runs.mode.is_some();
        if asked || !runs.args.is_empty() {
            anyhow::bail!(
                "typed in a Claude Code session, `reef loop run` attaches that session as it \
                 runs, so it takes no `--start`, `--claude`, `--permission-mode` or arguments \
                 for Claude: run `reef loop run` outside Claude Code for a headless runner"
            );
        }
        return follow::attach(client, cwd, &here, pick, spawn, out)
            .await
            .map(|_| ());
    }
    // else a runner, headless, until Ctrl-C
    runner::run(client, cwd, runs, pick, out).await
}

/// The project a command works in: the one named, else the working directory's
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `pick` - The project named, if one was
pub(crate) async fn picked(client: &Client, cwd: &Path, pick: &Pick) -> anyhow::Result<Project> {
    // a project named must be registered
    if let Some(name) = &pick.project {
        let projects = client.projects().await?;
        return projects
            .into_iter()
            .find(|project| &project.name == name)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "no project named `{name}` is registered: `reef project ls` lists them"
                )
            });
    }
    // else the one whose repo holds the working directory, its main repo's in a worktree
    client.find_project(cwd).await?.ok_or_else(|| {
        anyhow::anyhow!(
            "no project is registered for {} or its remotes: register one with `reef project add \
             <name>`, or `--url` for one the service clones, or name one with `--project`",
            cwd.display()
        )
    })
}

/// Whose knowledge a search or a grep reads: every plan of the picked project's, or the picked
/// plan's own, its project's and the user's own (C172)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `all_plans` - Whether every plan of the project is read
/// * `pick` - The project and plan named, if they were
pub async fn knowledge(
    client: &Client,
    cwd: &Path,
    all_plans: bool,
    pick: &PlanPick,
) -> anyhow::Result<Knowledge> {
    if all_plans {
        // every plan of the project, which no one plan narrows
        let project = picked(client, cwd, &pick.project).await?;
        Ok(Knowledge::Project(project.name))
    } else {
        Ok(Knowledge::Plan(picked_plan(client, cwd, pick).await?))
    }
}

/// The plan a node command works in: the one named in the picked project, else its only plan,
/// else the one the working directory's checkout picks
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `pick` - The project and plan named, if they were
pub async fn picked_plan(client: &Client, cwd: &Path, pick: &PlanPick) -> anyhow::Result<PlanName> {
    // the plan is in the project named, else the working directory's
    let project = picked(client, cwd, &pick.project).await?;
    plan_in(client, cwd, project, pick.plan.as_deref()).await
}

/// The plan named in a project, else the project's only plan, else the one a checkout picks:
/// the one that follows its branch, else the plan of the node its worktree is on
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose checkout picks a plan where none is named
/// * `project` - The project the plan is in
/// * `plan` - The plan named, if one was
pub(crate) async fn plan_in(
    client: &Client,
    cwd: &Path,
    project: Project,
    plan: Option<&str>,
) -> anyhow::Result<PlanName> {
    // a plan named keeps the rule names share, and the service says if it isn't listed
    if let Some(plan) = plan {
        return named_plan(&project.name, plan);
    }
    // else the project's only plan
    let plans = client.plans(&project.name).await?;
    match plans.as_slice() {
        [only] => return Ok(only.name.clone()),
        [] => anyhow::bail!(
            "project `{}` lists no plans: list one with `reef plan new <name>`",
            project.name
        ),
        _ => (),
    }
    // else the one the checkout picks
    if let Some(picked) = checkout_plan(client, cwd, &project, &plans).await? {
        return Ok(picked);
    }
    // and nothing picking one, each plan is named with what it follows
    let here = Here::read(cwd, &project);
    anyhow::bail!("{}", unpicked(&project, &plans, here.as_ref()))
}

/// Where a checkout is: its worktree, the branch it has checked out, and, for a local project,
/// the branch its main worktree has, which a plan that follows no branch reads
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Here {
    /// The worktree's root
    pub root: PathBuf,
    /// The branch checked out, or `None` on a detached HEAD
    pub branch: Option<String>,
    /// The branch a local project's main worktree has checked out, if it is a local project's
    pub main_branch: Option<String>,
}

impl Here {
    /// Where the checkout holding a directory is, or `None` outside one
    ///
    /// Each read is done before it returns, so no git handle is held across a wait.
    ///
    /// # Arguments
    ///
    /// * `cwd` - The working directory
    /// * `project` - The project it belongs to
    pub(crate) fn read(cwd: &Path, project: &Project) -> Option<Here> {
        // the checkout, its root and its branch
        let checkout = Checkout::open(cwd).ok()?;
        let root = checkout.root().to_path_buf();
        let branch = checkout.branch().ok().flatten();
        // a local project's own branch is the one its main worktree has
        let main_branch = match &project.remote {
            Some(_) => None,
            None => Checkout::open(&project.repo)
                .ok()
                .and_then(|main| main.branch().ok().flatten()),
        };
        Some(Here {
            root,
            branch,
            main_branch,
        })
    }
}

/// The branch a plan follows: its own, else its project's, the branch a remote project was
/// registered by, or the one a local project's main worktree has
///
/// # Arguments
///
/// * `project` - The plan's project
/// * `info` - The plan, as its listing names it
/// * `main_branch` - The branch a local project's main worktree has checked out, if known
pub(crate) fn followed<'a>(
    project: &'a Project,
    info: &'a PlanInfo,
    main_branch: Option<&'a str>,
) -> Option<&'a str> {
    // its own, else its project's
    info.branch.as_deref().or(match &project.remote {
        Some(remote) => Some(remote.branch.as_str()),
        None => main_branch,
    })
}

/// The one plan that follows a branch, if exactly one does
///
/// # Arguments
///
/// * `project` - The project
/// * `plans` - Its plans
/// * `here` - Where the checkout is
pub(crate) fn branch_plan(project: &Project, plans: &[PlanInfo], here: &Here) -> Option<PlanName> {
    // a detached HEAD is on no branch
    let branch = here.branch.as_deref()?;
    let following: Vec<&PlanInfo> = plans
        .iter()
        .filter(|info| followed(project, info, here.main_branch.as_deref()) == Some(branch))
        .collect();
    match following.as_slice() {
        [one] => Some(one.name.clone()),
        [] => moved_from(plans, branch).map(|(info, _)| info.name.clone()),
        _ => None,
    }
}

/// The one plan that followed a branch before and moved on, and the branch it follows now, if
/// exactly one did
///
/// # Arguments
///
/// * `plans` - The project's plans
/// * `branch` - The branch a checkout is on
pub(crate) fn moved_from<'a>(
    plans: &'a [PlanInfo],
    branch: &str,
) -> Option<(&'a PlanInfo, String)> {
    // the plans that followed it before, one of which it must be
    let before: Vec<&PlanInfo> = plans
        .iter()
        .filter(|info| info.was.iter().any(|was| was == branch))
        .collect();
    match before.as_slice() {
        [one] => Some((one, one.branch.clone().unwrap_or_default())),
        _ => None,
    }
}

/// What a checkout still on a branch its plan moved from is told: where the plan went, and how
/// to work on its branch, or `None` for a checkout on no such branch
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `project` - The project
pub(crate) async fn moved_here(
    client: &Client,
    cwd: &Path,
    project: &Project,
) -> anyhow::Result<Option<String>> {
    // the checkout's branch, which no plan follows now
    let Some(here) = Here::read(cwd, project) else {
        return Ok(None);
    };
    let Some(branch) = here.branch.as_deref() else {
        return Ok(None);
    };
    let plans = client.plans(&project.name).await?;
    let main_branch = here.main_branch.as_deref();
    if plans
        .iter()
        .any(|info| followed(project, info, main_branch) == Some(branch))
    {
        return Ok(None);
    }
    // and a plan that followed it before, which says where it went
    Ok(moved_from(&plans, branch).map(|(info, now)| {
        let now = match now.is_empty() {
            true => "its project's own branch".to_string(),
            false => format!("`{now}`"),
        };
        format!(
            "`{}` follows {now} now, not `{branch}`, which this checkout is on: check out its \
             branch to work where it is",
            info.name
        )
    }))
}

/// The plan a checkout picks among a project's plans: the one that follows its branch, else
/// the plan of the node its worktree is on, such as a group member's worktree on `reef/<id>`
///
/// The branch comes first, so a checkout switched to another branch moves to its plan.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `project` - The project
/// * `plans` - Its plans
pub(crate) async fn checkout_plan(
    client: &Client,
    cwd: &Path,
    project: &Project,
    plans: &[PlanInfo],
) -> anyhow::Result<Option<PlanName>> {
    // outside a checkout, nothing picks one
    let Some(here) = Here::read(cwd, project) else {
        return Ok(None);
    };
    // the one plan that follows its branch
    if let Some(plan) = branch_plan(project, plans, &here) {
        return Ok(Some(plan));
    }
    // else the plan of the node started there last, if it is still listed
    let records = client.work(&project.name).await?;
    Ok(on_worktree(&records, &here.root)
        .map(|record| record.node.plan.clone())
        .filter(|plan| plans.iter().any(|info| info.name == *plan)))
}

/// The plan `next` looks in: the one named, else the only one, else the one the checkout
/// picks, or `None` to look across every plan of the project, where nothing picks one or every
/// plan is asked for
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose checkout picks a plan where none is named
/// * `pick` - The project and plan named, if they were
/// * `all` - Whether every plan is asked for
pub(crate) async fn next_plan(
    client: &Client,
    cwd: &Path,
    pick: &PlanPick,
    all: bool,
) -> anyhow::Result<(Project, Option<PlanName>)> {
    // the project, then a plan named in it
    let project = picked(client, cwd, &pick.project).await?;
    if let Some(plan) = &pick.plan {
        let plan = named_plan(&project.name, plan)?;
        return Ok((project, Some(plan)));
    }
    if all {
        return Ok((project, None));
    }
    // else the one the checkout picks among several, or every plan
    let plans = client.plans(&project.name).await?;
    if plans.len() < 2 {
        return Ok((project, None));
    }
    let picked = checkout_plan(client, cwd, &project, &plans).await?;
    Ok((project, picked))
}

/// The plan a new loop started here is held to where none is named: among a project's several
/// plans, the one the checkout picks, by its branch or the node its worktree is on
///
/// A project of one plan, or a checkout that picks none, holds it to none, so the loop takes
/// from every plan, a plan listed later among them.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose checkout picks the plan
/// * `project` - The project the loop feeds
pub(crate) async fn held_plan(
    client: &Client,
    cwd: &Path,
    project: &Project,
) -> anyhow::Result<Option<String>> {
    // one plan is every plan
    let plans = client.plans(&project.name).await?;
    if plans.len() < 2 {
        return Ok(None);
    }
    // else the one the checkout picks, if it picks one
    let picked = checkout_plan(client, cwd, project, &plans).await?;
    Ok(picked.map(|plan| plan.plan))
}

/// The work record of the node started last in a worktree, narrowed to the plan the
/// checkout's branch picks where the project has several plans
///
/// A commit on `main`, in a checkout whose last start was a node of another branch's plan, so
/// isn't taken as that node's.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `project` - The project the worktree belongs to
/// * `worktree` - The worktree's root
pub(crate) async fn worktree_record(
    client: &Client,
    project: &Project,
    worktree: &Path,
) -> anyhow::Result<Option<WorkRecord>> {
    // every record of the project, and the plan the checkout's branch picks among several
    let records = client.work(&project.name).await?;
    let plans = client.plans(&project.name).await?;
    let narrowed = match (plans.len() > 1, Here::read(worktree, project)) {
        (true, Some(here)) => branch_plan(project, &plans, &here),
        _ => None,
    };
    // the node started there last, of that plan if one was picked
    let kept: Vec<WorkRecord> = records
        .into_iter()
        .filter(|record| {
            narrowed
                .as_ref()
                .is_none_or(|plan| record.node.plan == *plan)
        })
        .collect();
    Ok(on_worktree(&kept, worktree).cloned())
}

/// Why no plan was picked: each plan named with what it follows, and how to name one
///
/// # Arguments
///
/// * `project` - The project
/// * `plans` - Its plans, several of them
/// * `here` - Where the checkout is, if the working directory is in one
fn unpicked(project: &Project, plans: &[PlanInfo], here: Option<&Here>) -> String {
    // each plan alone, with the branch it follows
    let main_branch = here.and_then(|here| here.main_branch.as_deref());
    let named: Vec<String> = plans
        .iter()
        .map(|info| match followed(project, info, main_branch) {
            Some(branch) => format!("`{}` (follows `{branch}`)", info.name.plan),
            None => format!("`{}` (its project's working tree)", info.name.plan),
        })
        .collect();
    // and where the checkout is, if that says why it picked none
    let on = match here.and_then(|here| here.branch.as_deref()) {
        Some(branch) => format!(", and this checkout's `{branch}` picks none of them"),
        None => String::new(),
    };
    format!(
        "project `{}` lists {} plans, {}{on}: name one by its name alone, such as `{}`, with \
         `--plan`, or a tool's `plan`, or check out a branch one follows",
        project.name,
        plans.len(),
        named.join(", "),
        plans[0].name.plan
    )
}

/// A plan named within a project: its name alone, or written in full as `project/plan` for
/// that project
///
/// # Arguments
///
/// * `project` - The project's name
/// * `plan` - The plan as it was named
///
/// # Examples
///
/// ```
/// use reef::cli::named_plan;
///
/// assert_eq!(named_plan("reef", "central").unwrap().to_string(), "reef/central");
/// assert_eq!(named_plan("reef", "reef/central").unwrap().to_string(), "reef/central");
/// assert!(named_plan("reef", "shoal/central").is_err());
/// ```
pub fn named_plan(project: &str, plan: &str) -> anyhow::Result<PlanName> {
    // a name alone is the project's
    if !plan.contains('/') {
        return Ok(PlanName::new(project, plan)?);
    }
    // one written in full must be of this project
    let full: PlanName = plan.parse()?;
    if full.project != project {
        anyhow::bail!(
            "plan `{plan}` is project `{}`'s, not `{project}`'s: name a plan of `{project}` by its \
             name alone, such as `{}`",
            full.project,
            full.plan
        );
    }
    Ok(full)
}

/// Prints rows of two columns, the first padded to its widest
///
/// # Arguments
///
/// * `out` - Where to print them
/// * `rows` - Each row's two cells
pub(crate) fn columns<W: Write>(
    out: &mut W,
    rows: impl Iterator<Item = (String, String)>,
) -> anyhow::Result<()> {
    // the first column is as wide as its widest cell
    let rows: Vec<(String, String)> = rows.collect();
    let width = rows
        .iter()
        .map(|(left, _)| left.chars().count())
        .max()
        .unwrap_or(0);
    for (left, right) in rows {
        writeln!(out, "{left:<width$}  {right}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        AttachmentCommand, ClaudeCommand, Cli, CodeCommand, Command, CommentCommand, Here,
        HookCommand, JoinArgs, LoopCommand, NodeCommand, PageCommand, PlanCommand,
        PreferenceCommand, ProjectCommand, PromoteArgs, PromoteCommand, QueueCommand, StartArgs,
        TakeArgs, UserCommand, branch_plan, clear, columns, listed, named_plan, pick_merged,
        summed_up, unpicked,
    };
    use clap::{CommandFactory, Parser};
    use reef_api::{
        Author, LiveRun, LiveSession, NodeCounts, PlanInfo, PlanSummary, Project, Registered,
        Remote, RunState, SessionState, Updated, Working,
    };
    use reef_model::PlanName;
    use reef_model::{Met, NodeName, Status};
    use std::path::{Path, PathBuf};

    /// A plan written as `project/plan` is taken in its own project and refused in another,
    /// which says to name it alone, and a name alone is the project's
    #[test]
    fn a_plan_named_in_full_is_taken_in_its_own_project() {
        // its name alone, and in full, name one plan
        assert_eq!(
            named_plan("live", "allow").unwrap().to_string(),
            "live/allow"
        );
        assert_eq!(
            named_plan("live", "live/allow").unwrap().to_string(),
            "live/allow"
        );
        // one of another project is refused, saying which form to take
        let error = named_plan("live", "shoal/allow").unwrap_err().to_string();
        assert!(error.contains("project `shoal`'s"), "{error}");
        assert!(
            error.contains("by its name alone, such as `allow`"),
            "{error}"
        );
        // and a name of three parts is no plan's
        assert!(named_plan("live", "live/allow/B").is_err());
    }

    /// One of a project's plans, following a branch or its project's own
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name
    /// * `branch` - The branch it follows, or `None` for its project's own
    fn info(project: &str, plan: &str, branch: Option<&str>) -> PlanInfo {
        PlanInfo {
            name: PlanName::new(project, plan).unwrap(),
            revision: 1,
            registered: None,
            branch: branch.map(str::to_string),
            was: Vec::new(),
            docs: None,
        }
    }

    /// A checkout in a worktree, on a branch, of a local project whose main worktree is on
    /// another
    ///
    /// # Arguments
    ///
    /// * `branch` - The branch the checkout has, or `None` for a detached HEAD
    /// * `main_branch` - The branch the project's main worktree has
    fn here(branch: Option<&str>, main_branch: Option<&str>) -> Here {
        Here {
            root: PathBuf::from("/src/reef"),
            branch: branch.map(str::to_string),
            main_branch: main_branch.map(str::to_string),
        }
    }

    /// The one plan that follows a checkout's branch is picked, a plan following no branch
    /// follows its project's, and two that follow one branch, or none, pick nothing
    #[test]
    fn a_checkout_picks_the_one_plan_that_follows_its_branch() {
        // a local project whose main worktree is on `main`, with one plan reading it
        let local = Project {
            name: "reef".to_string(),
            repo: "/src/reef".into(),
            remote: None,
            registered: None,
        };
        let plans = [
            info("reef", "central", None),
            info("reef", "side", Some("b2")),
        ];
        let picked = |branch| branch_plan(&local, &plans, &here(branch, Some("main")));
        assert_eq!(
            picked(Some("b2")).map(|plan| plan.plan),
            Some("side".to_string())
        );
        assert_eq!(
            picked(Some("main")).map(|plan| plan.plan),
            Some("central".to_string())
        );
        assert_eq!(picked(Some("feature")), None);
        assert_eq!(picked(None), None);
        // a remote project's plan with no branch follows the one it was registered by
        let remote = Project {
            remote: Some(Remote {
                url: "https://example.com/reef.git".to_string(),
                branch: "trunk".to_string(),
                commit: "a".repeat(40),
                fetched_at: 1,
                branches: Default::default(),
                token: None,
            }),
            ..local.clone()
        };
        let picked = branch_plan(&remote, &plans, &here(Some("trunk"), None));
        assert_eq!(picked.map(|plan| plan.plan), Some("central".to_string()));
        // and two plans on one branch pick neither
        let twins = [info("reef", "a", Some("b2")), info("reef", "b", Some("b2"))];
        assert_eq!(branch_plan(&local, &twins, &here(Some("b2"), None)), None);
    }

    /// A remote's token is listed by who set it and the day, and never by anything else of it
    #[test]
    fn a_projects_token_is_listed_by_who_set_it_and_when() {
        // a remote project whose token ada set
        let mut project = Project {
            name: "shop".to_string(),
            repo: "/data/clones/shop.git".into(),
            remote: Some(Remote {
                url: "https://example.com/shop.git".to_string(),
                branch: "main".to_string(),
                commit: "a".repeat(40),
                fetched_at: 1,
                branches: Default::default(),
                token: Some(reef_api::TokenShown {
                    user: "x-access-token".to_string(),
                    set_at: 1_796_000_000_000,
                    set_by: reef_api::Author {
                        user: Some("ada".to_string()),
                        since: Some(1),
                        ..reef_api::Author::default()
                    },
                }),
            }),
            registered: None,
        };
        let line = super::project_line(&project);
        assert_eq!(
            line,
            "https://example.com/shop.git (`main` at aaaaaaa), token set by ada, 2026-11-30"
        );
        // one set by nobody known says the day alone
        let remote = project.remote.as_mut().unwrap();
        remote.token.as_mut().unwrap().set_by = reef_api::Author::default();
        assert!(
            super::project_line(&project).ends_with(", token set 2026-11-30"),
            "{}",
            super::project_line(&project)
        );
    }

    /// A merged branch is followed into the project's own branch, else the checkout's, else the
    /// only one that holds it, and one no branch holds, as a squash leaves it, is refused naming
    /// how to give the branch
    #[test]
    fn a_merge_git_cant_follow_is_refused() {
        let tip = "abcdef0123456789abcdef0123456789abcdef01";
        let holding =
            |names: &[&str]| -> Vec<String> { names.iter().map(|name| name.to_string()).collect() };
        // the project's own branch wins, then the checkout's, then the only one
        let picked = pick_merged(
            "side",
            "b2",
            tip,
            &holding(&["dev", "main"]),
            Some("main"),
            Some("dev"),
        );
        assert_eq!(picked.unwrap(), "main");
        let picked = pick_merged(
            "side",
            "b2",
            tip,
            &holding(&["dev", "rel"]),
            Some("main"),
            Some("dev"),
        );
        assert_eq!(picked.unwrap(), "dev");
        let picked = pick_merged("side", "b2", tip, &holding(&["rel"]), Some("main"), None);
        assert_eq!(picked.unwrap(), "rel");
        // several and none preferred is refused, naming them
        let error = pick_merged("side", "b2", tip, &holding(&["rel", "dev"]), None, None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("`rel`, `dev`"), "{error}");
        // and none, as a squash leaves it, says to name the branch
        let error = pick_merged("side", "b2", tip, &[], Some("main"), None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("no branch here holds abcdef0"), "{error}");
        assert!(error.contains("a squash or a rebase"), "{error}");
        assert!(
            error.contains("`reef plan branch side <branch>`"),
            "{error}"
        );
    }

    /// With nothing to pick, the refusal names each plan alone and the branch it follows, says
    /// the checkout's branch picks none, and says how to name one
    #[test]
    fn with_nothing_to_pick_the_refusal_names_each_plan_and_its_branch() {
        // a remote project registered by `main`, a plan on it and one on `b2`
        let project = Project {
            name: "reef".to_string(),
            repo: "/data/clones/reef.git".into(),
            remote: Some(Remote {
                url: "https://example.com/reef.git".to_string(),
                branch: "main".to_string(),
                commit: "a".repeat(40),
                fetched_at: 1,
                branches: Default::default(),
                token: None,
            }),
            registered: None,
        };
        let plans = [
            info("reef", "central", None),
            info("reef", "side", Some("b2")),
        ];
        let said = unpicked(&project, &plans, Some(&here(Some("feature"), None)));
        assert!(said.contains("lists 2 plans"), "{said}");
        assert!(said.contains("`central` (follows `main`)"), "{said}");
        assert!(said.contains("`side` (follows `b2`)"), "{said}");
        assert!(
            said.contains("this checkout's `feature` picks none of them"),
            "{said}"
        );
        assert!(
            said.contains("by its name alone, such as `central`"),
            "{said}"
        );
        assert!(said.contains("check out a branch one follows"), "{said}");
        // outside a checkout, it says nothing of a branch
        let said = unpicked(&project, &plans, None);
        assert!(!said.contains("this checkout's"), "{said}");
    }

    /// clap's own checks of the command line's shape
    #[test]
    fn command_line_is_well_formed() {
        Cli::command().debug_assert();
    }

    /// `reef promote` takes an item to promote or leave, or `ls` to list what is left, and a
    /// page's put flags it to promote or clears it, but not both (C174)
    #[test]
    fn promote_takes_an_item_or_ls() {
        // an item, left
        let left = Cli::try_parse_from(["reef", "promote", "note:a-trap", "--leave"]).unwrap();
        match left.command {
            Command::Promote(PromoteArgs {
                command: None,
                item,
                leave,
                ..
            }) => assert_eq!((item.as_deref(), leave), (Some("note:a-trap"), true)),
            other => panic!("parsed as {other:?}"),
        }
        // `ls`, with every item listed
        let ls = Cli::try_parse_from(["reef", "promote", "ls", "--all", "--plan", "app"]).unwrap();
        match ls.command {
            Command::Promote(PromoteArgs {
                command: Some(PromoteCommand::Ls { all, pick }),
                item: None,
                ..
            }) => assert_eq!((all, pick.plan.as_deref()), (true, Some("app"))),
            other => panic!("parsed as {other:?}"),
        }
        // and a page flagged and cleared at once is refused
        let both = [
            "reef",
            "page",
            "put",
            "a.md",
            "a.md",
            "--promote",
            "--no-promote",
        ];
        assert!(Cli::try_parse_from(both).is_err());
    }

    /// `--conf` goes anywhere, and `--project` only where a project is picked
    #[test]
    fn arguments_go_where_they_mean_something() {
        // `--conf` before or after the command
        let before = Cli::try_parse_from(["reef", "--conf", "a.toml", "plan", "ls"]).unwrap();
        let after = Cli::try_parse_from(["reef", "plan", "ls", "--conf", "a.toml"]).unwrap();
        assert_eq!(before.conf, Some(PathBuf::from("a.toml")));
        assert_eq!(after.conf, Some(PathBuf::from("a.toml")));
        // a plan's project is picked on the command line
        let new = Cli::try_parse_from(["reef", "plan", "new", "central", "--project", "reef"]);
        match new.unwrap().command {
            Command::Plan(PlanCommand::New { name, branch, pick }) => {
                assert_eq!(name, "central");
                assert_eq!(branch, None);
                assert_eq!(pick.project.as_deref(), Some("reef"));
            }
            other => panic!("parsed as {other:?}"),
        }
        // a plan's branch is named, or cleared, but not both, and one of them is needed
        let branch = Cli::try_parse_from(["reef", "plan", "branch", "app", "dev"]);
        match branch.unwrap().command {
            Command::Plan(PlanCommand::Branch {
                name,
                branch,
                clear,
                ..
            }) => {
                assert_eq!(
                    (name.as_str(), branch.as_deref(), clear),
                    ("app", Some("dev"), false)
                );
            }
            other => panic!("parsed as {other:?}"),
        }
        assert!(Cli::try_parse_from(["reef", "plan", "branch", "app", "--clear"]).is_ok());
        assert!(Cli::try_parse_from(["reef", "plan", "branch", "app"]).is_err());
        assert!(Cli::try_parse_from(["reef", "plan", "branch", "app", "dev", "--clear"]).is_err());
        // parse a path to name as the plan's docs
        let docs = Cli::try_parse_from(["reef", "plan", "docs", "app", "docs/"]);
        match docs.unwrap().command {
            Command::Plan(PlanCommand::Docs {
                name, path, clear, ..
            }) => {
                assert_eq!(
                    (name.as_str(), path.as_deref(), clear),
                    ("app", Some("docs/"), false)
                );
            }
            other => panic!("parsed as {other:?}"),
        }
        // accept `--clear` or neither, which prints the book, but refuse a path with `--clear`
        assert!(Cli::try_parse_from(["reef", "plan", "docs", "app", "--clear"]).is_ok());
        assert!(Cli::try_parse_from(["reef", "plan", "docs", "app"]).is_ok());
        assert!(Cli::try_parse_from(["reef", "plan", "docs", "app", "docs", "--clear"]).is_err());
        // a plan's log names its plan or leaves it to the checkout, and pages as a history does
        let log = Cli::try_parse_from(["reef", "plan", "log", "app", "--all", "--project", "x"]);
        match log.unwrap().command {
            Command::Plan(PlanCommand::Log { name, pick, paging }) => {
                assert_eq!((name.as_deref(), paging.all), (Some("app"), true));
                assert_eq!(pick.project.as_deref(), Some("x"));
            }
            other => panic!("parsed as {other:?}"),
        }
        let log = Cli::try_parse_from(["reef", "plan", "log", "--older", "c"]);
        assert!(matches!(
            log.unwrap().command,
            Command::Plan(PlanCommand::Log { name: None, paging, .. }) if paging.older.as_deref() == Some("c")
        ));
        assert!(Cli::try_parse_from(["reef", "plan", "log", "--older", "c", "--all"]).is_err());
        // a project added takes its repo, and `--project` means nothing there
        let add = Cli::try_parse_from(["reef", "project", "add", "reef", "--repo", "../reef"]);
        assert!(matches!(
            add.unwrap().command,
            Command::Project(ProjectCommand::Add { repo: Some(_), .. })
        ));
        assert!(Cli::try_parse_from(["reef", "project", "add", "x", "--project", "y"]).is_err());
        assert!(Cli::try_parse_from(["reef", "project", "ls", "--project", "y"]).is_err());
        // a node's project and plan are picked on the command line
        let get = Cli::try_parse_from(["reef", "node", "get", "C17", "--plan", "central"]);
        match get.unwrap().command {
            Command::Node(NodeCommand::Get { id, md, pick }) => {
                assert_eq!(id, "C17");
                assert!(!md);
                assert_eq!(pick.plan.as_deref(), Some("central"));
                assert_eq!(pick.project.project, None);
            }
            other => panic!("parsed as {other:?}"),
        }
        // and it is printed as a node file when asked
        let get = Cli::try_parse_from(["reef", "node", "get", "C17", "--md"]);
        assert!(matches!(
            get.unwrap().command,
            Command::Node(NodeCommand::Get { md: true, .. })
        ));
        // a put's file is optional, and `rm` needs at least one id
        let put = Cli::try_parse_from(["reef", "node", "put", "--project", "reef"]);
        assert!(matches!(
            put.unwrap().command,
            Command::Node(NodeCommand::Put { file: None, .. })
        ));
        assert!(Cli::try_parse_from(["reef", "node", "rm"]).is_err());
        // a page is named by its path, and put from a file or standard input
        let put = Cli::try_parse_from(["reef", "page", "put", "design/app.md", "app.md"]);
        match put.unwrap().command {
            Command::Page(PageCommand::Put { path, file, .. }) => {
                assert_eq!(path, "design/app.md");
                assert_eq!(file.as_deref(), Some(Path::new("app.md")));
            }
            other => panic!("parsed as {other:?}"),
        }
        assert!(Cli::try_parse_from(["reef", "page", "get"]).is_err());
        assert!(Cli::try_parse_from(["reef", "page", "rm", "a.md", "b.md"]).is_err());
        assert!(Cli::try_parse_from(["reef", "page", "ls", "--plan", "central"]).is_ok());
        let rm = Cli::try_parse_from(["reef", "node", "rm", "M3", "C11"]).unwrap();
        assert!(matches!(
            rm.command,
            Command::Node(NodeCommand::Rm { ids, .. }) if ids == ["M3", "C11"]
        ));
        // `kinds` only lists unless it is asked to apply them
        let kinds = Cli::try_parse_from(["reef", "node", "kinds", "--plan", "shoal"]).unwrap();
        assert!(matches!(
            kinds.command,
            Command::Node(NodeCommand::Kinds { apply: false, pick }) if pick.plan.as_deref() == Some("shoal")
        ));
        let apply = Cli::try_parse_from(["reef", "node", "kinds", "--apply"]).unwrap();
        assert!(matches!(
            apply.command,
            Command::Node(NodeCommand::Kinds { apply: true, .. })
        ));
        // and `--plan` means nothing where no plan is picked
        assert!(Cli::try_parse_from(["reef", "plan", "ls", "--plan", "x"]).is_err());
    }

    /// A status and a criterion's status take the frontmatter's names, and a criterion named
    /// needs one
    #[test]
    fn work_commands_take_what_frontmatter_does() {
        // a status by its name or an alias, and a name that isn't one refused
        let status = Cli::try_parse_from(["reef", "status", "C18", "wip", "--plan", "central"]);
        match status.unwrap().command {
            Command::Status { id, status, pick } => {
                assert_eq!((id.as_str(), status), ("C18", Status::InProgress));
                assert_eq!(pick.plan.as_deref(), Some("central"));
            }
            other => panic!("parsed as {other:?}"),
        }
        assert!(Cli::try_parse_from(["reef", "status", "C18", "nearly"]).is_err());
        assert!(Cli::try_parse_from(["reef", "status", "C18"]).is_err());
        // a node's criteria listed, or one set with its test
        let list = Cli::try_parse_from(["reef", "accept", "C18"]).unwrap();
        assert!(matches!(
            list.command,
            Command::Accept {
                criterion: None,
                met: None,
                ..
            }
        ));
        let set = ["reef", "accept", "C18", "2", "met", "--test", "t.rs::a"];
        match Cli::try_parse_from(set).unwrap().command {
            Command::Accept {
                criterion,
                met,
                test,
                ..
            } => {
                assert_eq!((criterion, met), (Some(2), Some(Met::Met)));
                assert_eq!(test.as_deref(), Some("t.rs::a"));
            }
            other => panic!("parsed as {other:?}"),
        }
        // a criterion's evidence is attached file by file
        let shown = [
            "reef", "accept", "C18", "2", "met", "--attach", "a.png", "--attach", "b.cast",
        ];
        match Cli::try_parse_from(shown).unwrap().command {
            Command::Accept { attach, .. } => {
                assert_eq!(attach, [PathBuf::from("a.png"), PathBuf::from("b.cast")]);
            }
            other => panic!("parsed as {other:?}"),
        }
        assert!(Cli::try_parse_from(["reef", "accept", "C18", "--attach", "a.png"]).is_err());
        // and a node's attachments are listed, got, put under a name and removed
        let put = [
            "reef",
            "attachment",
            "put",
            "C18",
            "shot.png",
            "--name",
            "now.png",
        ];
        match Cli::try_parse_from(put).unwrap().command {
            Command::Attachment(AttachmentCommand::Put { id, file, name, .. }) => {
                assert_eq!(
                    (id.as_str(), file, name.as_deref()),
                    ("C18", PathBuf::from("shot.png"), Some("now.png"))
                );
            }
            other => panic!("parsed as {other:?}"),
        }
        let get = [
            "reef",
            "attachment",
            "get",
            "C18",
            "now.png",
            "-o",
            "out.png",
        ];
        assert!(matches!(
            Cli::try_parse_from(get).unwrap().command,
            Command::Attachment(AttachmentCommand::Get {
                output: Some(_),
                ..
            })
        ));
        assert!(Cli::try_parse_from(["reef", "attachment", "ls", "C18"]).is_ok());
        assert!(Cli::try_parse_from(["reef", "attachment", "rm", "C18"]).is_err());
        // a criterion needs whether it is met, and a test needs its criterion
        assert!(Cli::try_parse_from(["reef", "accept", "C18", "2"]).is_err());
        assert!(Cli::try_parse_from(["reef", "accept", "C18", "--test", "t.rs"]).is_err());
        assert!(Cli::try_parse_from(["reef", "accept", "C18", "x", "met"]).is_err());
        // check and next pick a plan, and take nothing else
        let check = Cli::try_parse_from(["reef", "check", "--project", "reef"]).unwrap();
        assert!(matches!(check.command, Command::Check { .. }));
        assert!(Cli::try_parse_from(["reef", "next", "C18"]).is_err());
        // and the MCP server picks its project and plan the same way
        let mcp = Cli::try_parse_from(["reef", "mcp", "--plan", "central"]).unwrap();
        assert!(matches!(
            mcp.command,
            Command::Mcp { pick } if pick.plan.as_deref() == Some("central")
        ));
    }

    /// A queue command takes one place at most, and its project and plan as a node command does
    #[test]
    fn queue_commands_take_one_place() {
        // a node added with a place beside another, in a plan named
        let add = [
            "reef", "queue", "add", "C24", "--before", "C22", "--plan", "central",
        ];
        match Cli::try_parse_from(add).unwrap().command {
            Command::Queue(QueueCommand::Add { id, at, pick }) => {
                assert_eq!(id, "C24");
                assert_eq!(at.before.as_deref(), Some("C22"));
                assert!(!at.top && !at.bottom && at.after.is_none());
                assert_eq!(pick.plan.as_deref(), Some("central"));
            }
            other => panic!("parsed as {other:?}"),
        }
        // with no place, and moved to the top
        let add = Cli::try_parse_from(["reef", "queue", "add", "C24"]).unwrap();
        assert!(matches!(
            add.command,
            Command::Queue(QueueCommand::Add { at, .. }) if !at.top && at.before.is_none()
        ));
        let mv = Cli::try_parse_from(["reef", "queue", "move", "C24", "--top"]).unwrap();
        assert!(matches!(
            mv.command,
            Command::Queue(QueueCommand::Move { at, .. }) if at.top
        ));
        // two places at once are refused
        assert!(Cli::try_parse_from(["reef", "queue", "add", "C24", "--top", "--bottom"]).is_err());
        let two = [
            "reef", "queue", "move", "C24", "--before", "a", "--after", "b",
        ];
        assert!(Cli::try_parse_from(two).is_err());
        // `rm` needs an id, and `ls` lists a project's queue, so it takes no plan
        assert!(Cli::try_parse_from(["reef", "queue", "rm"]).is_err());
        let rm = Cli::try_parse_from(["reef", "queue", "rm", "C21", "C22"]).unwrap();
        assert!(matches!(
            rm.command,
            Command::Queue(QueueCommand::Rm { ids, .. }) if ids == ["C21", "C22"]
        ));
        assert!(Cli::try_parse_from(["reef", "queue", "ls", "--project", "reef"]).is_ok());
        assert!(Cli::try_parse_from(["reef", "queue", "ls", "--plan", "central"]).is_ok());
        assert!(Cli::try_parse_from(["reef", "queue", "ls", "--all"]).is_ok());
        assert!(
            Cli::try_parse_from(["reef", "queue", "ls", "--plan", "central", "--all"]).is_err()
        );
    }

    /// A preference is set for everything, or for a project or a plan, named or the checkout's,
    /// and for everyone working one only where one is named
    #[test]
    fn preferences_parse() {
        // your own, with no place named
        let own = Cli::try_parse_from(["reef", "preference", "set", "mode", "auto"]).unwrap();
        match own.command {
            Command::Preference(PreferenceCommand::Set { key, value, scope }) => {
                assert_eq!((key.as_str(), value.as_str()), ("mode", "auto"));
                assert_eq!((scope.project, scope.plan), (None, None));
            }
            other => panic!("parsed as {other:?}"),
        }
        // the checkout's plan, by a bare flag, and a project by name
        let line = ["reef", "preference", "clear", "mode", "--plan"];
        match Cli::try_parse_from(line).unwrap().command {
            Command::Preference(PreferenceCommand::Clear { scope, .. }) => {
                assert_eq!(scope.plan.as_deref(), Some(""));
            }
            other => panic!("parsed as {other:?}"),
        }
        let line = [
            "reef",
            "preference",
            "set",
            "mode",
            "plan",
            "--project",
            "up",
        ];
        match Cli::try_parse_from(line).unwrap().command {
            Command::Preference(PreferenceCommand::Set { scope, .. }) => {
                assert_eq!(scope.project.as_deref(), Some("up"));
            }
            other => panic!("parsed as {other:?}"),
        }
        // and a project and a plan at once are refused
        let both = [
            "reef",
            "preference",
            "set",
            "mode",
            "auto",
            "--project",
            "--plan",
        ];
        assert!(Cli::try_parse_from(both).is_err());
        // one for everyone working the checkout's plan
        let line = [
            "reef",
            "preference",
            "clear",
            "mode",
            "--plan",
            "--everyone",
        ];
        match Cli::try_parse_from(line).unwrap().command {
            Command::Preference(PreferenceCommand::Clear { scope, .. }) => {
                assert_eq!(scope.plan.as_deref(), Some(""));
                assert!(scope.everyone);
            }
            other => panic!("parsed as {other:?}"),
        }
        // which is your own unless it says so, and refused for everything
        let own = Cli::try_parse_from(["reef", "preference", "set", "mode", "auto"]).unwrap();
        match own.command {
            Command::Preference(PreferenceCommand::Set { scope, .. }) => assert!(!scope.everyone),
            other => panic!("parsed as {other:?}"),
        }
        let everything = ["reef", "preference", "set", "mode", "plan", "--everyone"];
        assert!(Cli::try_parse_from(everything).is_err());
        // and one for everyone working the checkout's project
        let line = [
            "reef",
            "preference",
            "set",
            "mode",
            "plan",
            "--project",
            "--everyone",
        ];
        match Cli::try_parse_from(line).unwrap().command {
            Command::Preference(PreferenceCommand::Set { scope, .. }) => {
                assert_eq!(scope.project.as_deref(), Some(""));
                assert!(scope.everyone);
            }
            other => panic!("parsed as {other:?}"),
        }
    }

    /// `user log` and `loop log` page as the other logs do, and `--older` and `--all` don't go
    /// together
    #[test]
    fn act_logs_parse() {
        // every act on a user
        let users = Cli::try_parse_from(["reef", "user", "log", "--all"]).unwrap();
        match users.command {
            Command::User(UserCommand::Log { paging }) => assert!(paging.all),
            other => panic!("parsed as {other:?}"),
        }
        // a page of another project's loops' acts
        let line = ["reef", "loop", "log", "--project", "up", "--older", "c1"];
        match Cli::try_parse_from(line).unwrap().command {
            Command::Loop(LoopCommand::Log { pick, paging }) => {
                assert_eq!(pick.project.as_deref(), Some("up"));
                assert_eq!(paging.older.as_deref(), Some("c1"));
            }
            other => panic!("parsed as {other:?}"),
        }
        // and a cursor with every page is refused
        assert!(Cli::try_parse_from(["reef", "user", "log", "--all", "--older", "c1"]).is_err());
    }

    /// `loop run` takes no Claude of its own unless one is named, `loop detach` takes nothing,
    /// and the follower's command line parses as its follow writes it
    #[test]
    fn attaching_a_terminals_session_parses() {
        // a run with nothing named, as it is typed in a Claude Code session
        let run = Cli::try_parse_from(["reef", "loop", "run"]).unwrap();
        match run.command {
            Command::Loop(LoopCommand::Run {
                start,
                claude,
                permission_mode,
                args,
                ..
            }) => {
                assert!(!start && claude.is_none() && permission_mode.is_none() && args.is_empty());
            }
            other => panic!("parsed as {other:?}"),
        }
        // and a runner's, its Claude and that Claude's arguments named
        let line = [
            "reef", "loop", "run", "--claude", "./c", "--", "--model", "sonnet",
        ];
        match Cli::try_parse_from(line).unwrap().command {
            Command::Loop(LoopCommand::Run { claude, args, .. }) => {
                assert_eq!(claude.as_deref(), Some("./c"));
                assert_eq!(args, ["--model", "sonnet"]);
            }
            other => panic!("parsed as {other:?}"),
        }
        // a detach takes nothing, since it is the session it is typed in that is let go of
        let detach = Cli::try_parse_from(["reef", "loop", "detach"]).unwrap();
        assert!(matches!(detach.command, Command::Loop(LoopCommand::Detach)));
        assert!(Cli::try_parse_from(["reef", "loop", "detach", "--pane", "claude:7"]).is_err());
        // the follower's command line, as a follow writes it
        let follow = crate::follow::Follow {
            attach: reef_api::Attach {
                id: Some("k3x9-7".to_string()),
                pane: reef_api::Pane::Claude { pid: 4242 },
                project: "reef".to_string(),
                plan: Some("central".to_string()),
                host: "box".to_string(),
                cwd: "/src/reef".into(),
                state: reef_api::SessionState::Working,
                entries: Vec::new(),
                prompts: Vec::new(),
                claude: Some("s1".to_string()),
            },
            pid: 4242,
            inbox: "/state/reef/follow/4242.jsonl".into(),
            transcript: Some("/home/me/.claude/projects/-src-reef/s1.jsonl".into()),
        };
        let line = std::iter::once("reef".to_string()).chain(follow.args());
        match Cli::try_parse_from(line).unwrap().command {
            Command::Hook(HookCommand::Follow {
                session,
                pid,
                claude,
                pane,
                project,
                plan,
                cwd,
                inbox,
                transcript,
            }) => {
                assert_eq!(
                    (session.as_str(), pid, claude.as_str()),
                    ("k3x9-7", 4242, "s1")
                );
                assert_eq!((pane.as_str(), project.as_str()), ("claude:4242", "reef"));
                assert_eq!(plan.as_deref(), Some("central"));
                assert_eq!(cwd, std::path::Path::new("/src/reef"));
                assert_eq!(inbox, follow.inbox);
                assert_eq!(transcript, follow.transcript);
            }
            other => panic!("parsed as {other:?}"),
        }
        // with its inbox left out, it is refused
        let short = [
            "reef",
            "hook",
            "follow",
            "--session",
            "k3x9-7",
            "--pid",
            "4242",
            "--claude",
            "s1",
            "--pane",
            "claude:4242",
            "--project",
            "reef",
            "--cwd",
            "/src/reef",
        ];
        assert!(Cli::try_parse_from(short).is_err());
    }

    /// A start takes its node, a base and whether to start again, and `work` its node or none
    #[test]
    fn start_and_work_take_a_node() {
        // the older start of a node, its base named, starting it again, in a plan named, is a
        // take of it here
        let line = [
            "reef",
            "start",
            "C30",
            "--base",
            "main",
            "--restart",
            "--plan",
            "central",
        ];
        match Cli::try_parse_from(line).unwrap().command {
            Command::Start {
                id,
                base,
                restart,
                start,
            } => {
                assert_eq!(
                    (id.as_deref(), base.as_deref(), restart),
                    (Some("C30"), Some("main"), true)
                );
                assert_eq!(start.pick.plan.as_deref(), Some("central"));
            }
            other => panic!("parsed as {other:?}"),
        }
        // with neither, the repo's default base and a first start
        let plain = Cli::try_parse_from(["reef", "start", "C30"]).unwrap();
        assert!(matches!(
            plain.command,
            Command::Start {
                base: None,
                restart: false,
                ..
            }
        ));
        // a start with no node starts the loop, and a base or restart needs a node
        let bare = Cli::try_parse_from(["reef", "start"]).unwrap();
        assert!(matches!(bare.command, Command::Start { id: None, .. }));
        assert!(Cli::try_parse_from(["reef", "start", "--restart"]).is_err());
        assert!(Cli::try_parse_from(["reef", "start", "C30", "C31"]).is_err());
        // `work` names a node, or none for the one this worktree is on
        let named = Cli::try_parse_from(["reef", "work", "C30"]).unwrap();
        assert!(matches!(named.command, Command::Work { id: Some(id), .. } if id == "C30"));
        let here = Cli::try_parse_from(["reef", "work", "--project", "reef"]).unwrap();
        assert!(matches!(here.command, Command::Work { id: None, .. }));
    }

    /// The five commands that drive reef parse as the `reef loop` commands they replace did, the
    /// older names parsing to the same arguments
    #[test]
    fn the_commands_that_drive_reef_parse_as_their_older_names() {
        // a start, of one plan, as wide as named, opening no panes, in a pane named
        let start = |line: &[&str]| -> StartArgs {
            match Cli::try_parse_from(line).unwrap().command {
                Command::Start {
                    id: None, start, ..
                } => start,
                Command::Loop(LoopCommand::Start(start)) => start,
                other => panic!("parsed as {other:?}"),
            }
        };
        let tail = [
            "--pane",
            "claude:7",
            "--session",
            "s1",
            "--width",
            "2",
            "--no-open",
            "--plan",
            "central",
        ];
        let new = start(&[&["reef", "start"][..], &tail[..]].concat());
        let old = start(&[&["reef", "loop", "start"][..], &tail[..]].concat());
        assert_eq!(format!("{new:?}"), format!("{old:?}"));
        assert_eq!(
            (new.pane.as_deref(), new.session.as_deref(), new.width),
            (Some("claude:7"), Some("s1"), Some(2))
        );
        assert!(new.no_open);
        assert_eq!(new.pick.plan.as_deref(), Some("central"));
        // a take, of a node by its id or its full name, or of none, the older name alike
        let take = |line: &[&str]| -> TakeArgs {
            match Cli::try_parse_from(line).unwrap().command {
                Command::Take(take) | Command::Loop(LoopCommand::Take(take)) => take,
                other => panic!("parsed as {other:?}"),
            }
        };
        for node in ["C124", "reef/central/C124"] {
            let new = take(&["reef", "take", node, "--pane", "claude:7"]);
            let old = take(&["reef", "loop", "take", node, "--pane", "claude:7"]);
            assert_eq!(format!("{new:?}"), format!("{old:?}"));
            assert_eq!(new.node.as_deref(), Some(node));
            assert!(!new.records(true), "a pane named works it in that loop");
        }
        let next = take(&["reef", "take", "--project", "reef"]);
        assert_eq!(
            (next.node, next.pick.project.project.as_deref()),
            (None, Some("reef"))
        );
        // only its start recorded, with `--here`, a base, a restart, or outside Claude Code
        let here = take(&["reef", "take", "C124", "--here"]);
        assert!(here.records(true));
        let based = take(&["reef", "take", "C124", "--base", "main"]);
        assert!(based.records(true));
        let again = take(&["reef", "take", "C124", "--restart"]);
        assert!(again.records(true));
        let plain = take(&["reef", "take", "C124"]);
        assert!(plain.records(false) && !plain.records(true));
        // and those need a node
        for flag in [&["--here"][..], &["--base", "main"], &["--restart"]] {
            let line = [&["reef", "take"][..], flag].concat();
            assert!(Cli::try_parse_from(line).is_err(), "{flag:?}");
        }
        // a stop takes a pane or none, and nothing else
        for line in [&["reef", "stop"][..], &["reef", "loop", "stop"]] {
            assert!(matches!(
                Cli::try_parse_from(line).unwrap().command,
                Command::Stop { pane: None } | Command::Loop(LoopCommand::Stop { pane: None })
            ));
        }
        assert!(Cli::try_parse_from(["reef", "stop", "--plan", "x"]).is_err());
        // attach and detach take the session they are typed in, so no pane
        let attach = Cli::try_parse_from(["reef", "attach", "--plan", "central"]).unwrap();
        match attach.command {
            Command::Attach { pick } => assert_eq!(pick.plan.as_deref(), Some("central")),
            other => panic!("parsed as {other:?}"),
        }
        assert!(Cli::try_parse_from(["reef", "attach", "--pane", "claude:7"]).is_err());
        let detach = Cli::try_parse_from(["reef", "detach"]).unwrap();
        assert!(matches!(detach.command, Command::Detach));
        assert!(Cli::try_parse_from(["reef", "detach", "--pane", "claude:7"]).is_err());
        // a join takes a member by its id or its name, or none, as the older attach did
        let join = |line: &[&str]| -> JoinArgs {
            match Cli::try_parse_from(line).unwrap().command {
                Command::Join(join) | Command::Loop(LoopCommand::Attach(join)) => join,
                other => panic!("parsed as {other:?}"),
            }
        };
        let new = join(&["reef", "join", "reef/central/C60", "--pane", "claude:7"]);
        let old = join(&[
            "reef",
            "loop",
            "attach",
            "reef/central/C60",
            "--pane",
            "claude:7",
        ]);
        assert_eq!(format!("{new:?}"), format!("{old:?}"));
        assert_eq!(new.node.as_deref(), Some("reef/central/C60"));
        assert_eq!(join(&["reef", "join"]).node, None);
        assert!(Cli::try_parse_from(["reef", "join", "--plan", "central"]).is_err());
    }

    /// The injector's command line parses back to the order that wrote it, an older Stop's
    /// `--after` included
    #[test]
    fn the_injectors_order_parses_as_it_was_written() {
        let pane: reef_api::Pane = "zellij:work:3".parse().unwrap();
        let done: NodeName = "reef/central/C61".parse().unwrap();
        let held = reef_api::Loop {
            pane: pane.clone(),
            project: "reef".to_string(),
            plan: None,
            session: Some("s1".to_string()),
            node: Some("reef/central/C70".parse().unwrap()),
            acted: None,
            planned: None,
            auto: Vec::new(),
            state: reef_api::LoopState::Paused,
            version: 3,
            started_at: 1,
            width: 1,
            opens: true,
            pid: Some(4242),
            members: Vec::new(),
            started_by: reef_api::Author::default(),
            changed_by: reef_api::Author::default(),
            aside: None,
        };
        // an older Stop's, a waiting one, a new loop's and a take's
        let orders = [
            clear::Clear::after(pane.clone(), "s1".to_string(), 4242, done.clone()),
            clear::Clear::waiting(
                pane.clone(),
                "s1".to_string(),
                4242,
                Some(done.clone()),
                Some(done.clone()),
            ),
            clear::Clear::waiting(pane.clone(), "s1".to_string(), 4242, None, None),
            clear::Clear::kickoff(pane.clone(), "s1".to_string(), 4242, &held, false),
        ];
        for order in orders {
            let line = [vec!["reef".to_string()], order.args()].concat();
            match Cli::try_parse_from(&line).unwrap().command {
                Command::Hook(HookCommand::Clear {
                    pane,
                    session,
                    pid,
                    holds,
                    acted,
                    clear,
                    paused,
                    wait,
                    after: None,
                }) => {
                    let parsed = clear::Clear {
                        pane: pane.parse().unwrap(),
                        session,
                        pid,
                        holds: holds.map(|node| node.parse().unwrap()),
                        acted: acted.map(|node| node.parse().unwrap()),
                        clears: clear,
                        paused,
                        waits: wait,
                    };
                    assert_eq!(parsed, order, "{line:?}");
                }
                other => panic!("parsed as {other:?}"),
            }
        }
        // an older Stop's line names the node done alone, which no newer flag goes with
        let older = [
            "reef",
            "hook",
            "clear",
            "--pane",
            "zellij:work:3",
            "--session",
            "s1",
            "--pid",
            "4242",
            "--after",
            "reef/central/C61",
        ];
        assert!(matches!(
            Cli::try_parse_from(older).unwrap().command,
            Command::Hook(HookCommand::Clear {
                after: Some(_),
                holds: None,
                ..
            })
        ));
        let both = [&older[..], &["--holds", "reef/central/C61"]].concat();
        assert!(Cli::try_parse_from(both).is_err());
    }

    /// A loop command takes a pane or none, a take and a release a node, and a hook its event
    #[test]
    fn loop_commands_take_a_pane() {
        // attach, the older join, takes a member's id or none, and a pane or none
        let attach = Cli::try_parse_from(["reef", "loop", "attach", "C60"]).unwrap();
        match attach.command {
            Command::Loop(LoopCommand::Attach(join)) => {
                assert_eq!((join.node.as_deref(), join.pane), (Some("C60"), None));
            }
            other => panic!("parsed as {other:?}"),
        }
        assert!(Cli::try_parse_from(["reef", "loop", "attach", "--plan", "central"]).is_err());
        // pause and stop take a pane or none, and nothing else
        let pause = Cli::try_parse_from(["reef", "loop", "pause"]).unwrap();
        assert!(matches!(
            pause.command,
            Command::Loop(LoopCommand::Pause { pane: None })
        ));
        assert!(Cli::try_parse_from(["reef", "loop", "stop", "--plan", "x"]).is_err());
        // ls lists a project's loops, so it takes no plan
        assert!(Cli::try_parse_from(["reef", "loop", "ls", "--project", "reef"]).is_ok());
        assert!(Cli::try_parse_from(["reef", "loop", "ls", "--plan", "central"]).is_err());
        // take takes a pane or none, and a project and plan a node's bare id is in
        let take = Cli::try_parse_from(["reef", "loop", "take", "--pane", "claude:7"]).unwrap();
        match take.command {
            Command::Loop(LoopCommand::Take(take)) => {
                assert_eq!(
                    (take.pane.as_deref(), take.pick.project.project),
                    (Some("claude:7"), None)
                );
            }
            other => panic!("parsed as {other:?}"),
        }
        // release takes a member by its id or its full name
        let release = ["reef", "loop", "release", "reef/central/C60"];
        assert!(matches!(
            Cli::try_parse_from(release).unwrap().command,
            Command::Loop(LoopCommand::Release { id, .. }) if id == "reef/central/C60"
        ));
        // and the SessionStart hook takes a pane or none
        let hook = Cli::try_parse_from(["reef", "hook", "session-start"]).unwrap();
        assert!(matches!(
            hook.command,
            Command::Hook(HookCommand::SessionStart { pane: None })
        ));
        // as UserPromptSubmit does, which takes nothing else on the command line
        let prompted = Cli::try_parse_from(["reef", "hook", "user-prompt-submit"]).unwrap();
        assert!(matches!(
            prompted.command,
            Command::Hook(HookCommand::UserPromptSubmit { pane: None })
        ));
        let line = [
            "reef",
            "hook",
            "user-prompt-submit",
            "--pane",
            "zellij:work:3",
        ];
        assert!(matches!(
            Cli::try_parse_from(line).unwrap().command,
            Command::Hook(HookCommand::UserPromptSubmit { pane: Some(key) }) if key == "zellij:work:3"
        ));
        assert!(Cli::try_parse_from(["reef", "hook", "user-prompt-submit", "x"]).is_err());
        // the worktree hooks take their input on standard input alone
        for (event, parsed) in [
            ("worktree-create", HookCommand::WorktreeCreate),
            ("worktree-remove", HookCommand::WorktreeRemove),
        ] {
            let hook = Cli::try_parse_from(["reef", "hook", event]).unwrap();
            assert_eq!(format!("{:?}", hook.command), format!("Hook({parsed:?})"));
            assert!(Cli::try_parse_from(["reef", "hook", event, "x"]).is_err());
        }
    }

    /// git's hooks take what git passes them, and Claude Code's take their input on standard
    /// input alone
    #[test]
    fn capture_hooks_take_what_their_callers_pass() {
        // post-commit takes nothing, and post-rewrite what rewrote the commits
        let commit = Cli::try_parse_from(["reef", "hook", "post-commit"]).unwrap();
        assert!(matches!(
            commit.command,
            Command::Hook(HookCommand::PostCommit)
        ));
        let rewrite = Cli::try_parse_from(["reef", "hook", "post-rewrite", "rebase"]).unwrap();
        assert!(matches!(
            rewrite.command,
            Command::Hook(HookCommand::PostRewrite { kind }) if kind == "rebase"
        ));
        assert!(Cli::try_parse_from(["reef", "hook", "post-rewrite"]).is_err());
        assert!(Cli::try_parse_from(["reef", "hook", "post-commit", "x"]).is_err());
        // post-merge takes whether it squashed, or nothing (C186)
        let merge = Cli::try_parse_from(["reef", "hook", "post-merge", "0"]).unwrap();
        assert!(matches!(
            merge.command,
            Command::Hook(HookCommand::PostMerge { squash: Some(squash) }) if squash == "0"
        ));
        assert!(Cli::try_parse_from(["reef", "hook", "post-merge"]).is_ok());
        // and the code's commands take a file, an item, a commit and a plan
        let ls = Cli::try_parse_from(["reef", "code", "ls", "src/lib.rs", "--commit", "HEAD~1"])
            .unwrap();
        assert!(matches!(
            ls.command,
            Command::Code(CodeCommand::Ls { file: Some(file), commit: Some(commit), .. })
                if file == "src/lib.rs" && commit == "HEAD~1"
        ));
        let show =
            Cli::try_parse_from(["reef", "code", "show", "a.rs::A::b", "--plan", "p"]).unwrap();
        assert!(matches!(
            show.command,
            Command::Code(CodeCommand::Show { item, .. }) if item == "a.rs::A::b"
        ));
        // and an item's edges (C192)
        let edges = Cli::try_parse_from(["reef", "code", "edges", "a.rs::A::b"]).unwrap();
        assert!(matches!(
            edges.command,
            Command::Code(CodeCommand::Edges { item, .. }) if item == "a.rs::A::b"
        ));
        assert!(Cli::try_parse_from(["reef", "code", "show"]).is_err());
        assert!(Cli::try_parse_from(["reef", "code", "ingest", "x"]).is_err());
        // PostToolUse and Stop take nothing on the command line
        let used = Cli::try_parse_from(["reef", "hook", "post-tool-use"]).unwrap();
        assert!(matches!(
            used.command,
            Command::Hook(HookCommand::PostToolUse)
        ));
        let stop = Cli::try_parse_from(["reef", "--conf", "a.toml", "hook", "stop"]).unwrap();
        assert!(matches!(
            stop.command,
            Command::Hook(HookCommand::Stop { pane: None })
        ));
        // Stop takes the pane whose loop it ends a node of, as SessionStart does
        let named = Cli::try_parse_from(["reef", "hook", "stop", "--pane", "claude:7"]).unwrap();
        assert!(matches!(
            named.command,
            Command::Hook(HookCommand::Stop { pane: Some(key) }) if key == "claude:7"
        ));
        assert!(Cli::try_parse_from(["reef", "hook", "stop", "x"]).is_err());
        // PreToolUse and PermissionRequest take the pane whose loop holds work back, or none
        let pre = Cli::try_parse_from(["reef", "hook", "pre-tool-use"]).unwrap();
        assert!(matches!(
            pre.command,
            Command::Hook(HookCommand::PreToolUse { pane: None })
        ));
        let line = ["reef", "hook", "permission-request", "--pane", "claude:7"];
        let asked = Cli::try_parse_from(line).unwrap();
        assert!(matches!(
            asked.command,
            Command::Hook(HookCommand::PermissionRequest { pane: Some(key) }) if key == "claude:7"
        ));
        assert!(Cli::try_parse_from(["reef", "hook", "pre-tool-use", "x"]).is_err());
    }

    /// A resolve takes its thread's number, and the node and revision that answered it or none
    #[test]
    fn comment_resolve_takes_a_thread() {
        // a thread resolved by a node and revision named, in a plan named
        let line = [
            "reef",
            "comment",
            "resolve",
            "12",
            "--node",
            "C37",
            "--revision",
            "3",
            "--plan",
            "central",
        ];
        match Cli::try_parse_from(line).unwrap().command {
            Command::Comment(CommentCommand::Resolve {
                thread,
                node,
                revision,
                pick,
                ..
            }) => {
                assert_eq!(
                    (thread, node.as_deref(), revision),
                    (12, Some("C37"), Some(3))
                );
                assert_eq!(pick.plan.as_deref(), Some("central"));
            }
            other => panic!("parsed as {other:?}"),
        }
        // with neither, the node this worktree is on and its latest revision
        let plain = Cli::try_parse_from(["reef", "comment", "resolve", "12"]).unwrap();
        assert!(matches!(
            plain.command,
            Command::Comment(CommentCommand::Resolve {
                node: None,
                revision: None,
                ..
            })
        ));
        // a thread is a number, and one is needed
        assert!(Cli::try_parse_from(["reef", "comment", "resolve"]).is_err());
        assert!(Cli::try_parse_from(["reef", "comment", "resolve", "#12"]).is_err());
        // a reply may go with a resolve
        let answered =
            Cli::try_parse_from(["reef", "comment", "resolve", "12", "--reply", "Done"]).unwrap();
        assert!(matches!(
            answered.command,
            Command::Comment(CommentCommand::Resolve { reply: Some(text), .. }) if text == "Done"
        ));
    }

    /// Listing takes a node and whether to list every thread, and a reply its thread and text
    #[test]
    fn comment_ls_and_reply_take_their_thread() {
        // a node's threads, resolved ones too
        let listed =
            Cli::try_parse_from(["reef", "comment", "ls", "--node", "C43", "--all"]).unwrap();
        assert!(matches!(
            listed.command,
            Command::Comment(CommentCommand::Ls { node: Some(id), all: true, .. }) if id == "C43"
        ));
        // the plan's open ones by default
        let plain = Cli::try_parse_from(["reef", "comment", "ls"]).unwrap();
        assert!(matches!(
            plain.command,
            Command::Comment(CommentCommand::Ls {
                node: None,
                all: false,
                ..
            })
        ));
        // a reply names its thread and says something
        let reply = Cli::try_parse_from(["reef", "comment", "reply", "12", "Why two?"]).unwrap();
        assert!(matches!(
            reply.command,
            Command::Comment(CommentCommand::Reply { thread: 12, body, .. }) if body == "Why two?"
        ));
        assert!(Cli::try_parse_from(["reef", "comment", "reply", "12"]).is_err());
    }

    /// The skill takes a directory or none, and whether to print it, and no project or plan
    #[test]
    fn skill_takes_a_directory() {
        // a directory named, printed instead of written
        let named = Cli::try_parse_from(["reef", "skill", "../other", "--print"]).unwrap();
        match named.command {
            Command::Skill { dir, print } => {
                assert_eq!((dir.as_path(), print), (Path::new("../other"), true));
            }
            other => panic!("parsed as {other:?}"),
        }
        // none is the working directory, written
        let here = Cli::try_parse_from(["reef", "skill"]).unwrap();
        assert!(matches!(
            here.command,
            Command::Skill { dir, print: false } if dir == Path::new(".")
        ));
        // it writes into a repo, not a project's plan
        assert!(Cli::try_parse_from(["reef", "skill", "--project", "reef"]).is_err());
        assert!(Cli::try_parse_from(["reef", "skill", "a", "b"]).is_err());
    }

    /// Setting a repo up takes a directory or none, and no project or plan
    #[test]
    fn claude_install_takes_a_directory() {
        // a directory named
        let named = Cli::try_parse_from(["reef", "claude", "install", "../other"]).unwrap();
        assert!(matches!(
            named.command,
            Command::Claude(ClaudeCommand::Install { dir }) if dir == Path::new("../other")
        ));
        // none is the working directory
        let here = Cli::try_parse_from(["reef", "claude", "install"]).unwrap();
        assert!(matches!(
            here.command,
            Command::Claude(ClaudeCommand::Install { dir }) if dir == Path::new(".")
        ));
        // it writes into a checkout, not a project's plan
        assert!(Cli::try_parse_from(["reef", "claude", "install", "--project", "r"]).is_err());
        assert!(Cli::try_parse_from(["reef", "claude"]).is_err());
    }

    /// `reef test` keeps every argument typed after it, a leading `--` included, and reef's own
    /// options before it are reef's
    #[test]
    fn test_keeps_its_arguments_as_typed() {
        // the arguments after `test`, for the command parsed
        let typed = |line: &[&str]| match Cli::from_args(line).unwrap().command {
            Command::Test { args, .. } => args,
            other => panic!("parsed as {other:?}"),
        };
        // a leading `--`, which clap alone would take
        assert_eq!(
            typed(&["reef", "test", "--", "--nocapture"]),
            ["--", "--nocapture"]
        );
        assert_eq!(
            typed(&["reef", "test", "-p", "x", "--", "--ignored"]),
            ["-p", "x", "--", "--ignored"]
        );
        assert!(typed(&["reef", "test"]).is_empty());
        // reef's own options before it
        let cli = Cli::from_args(["reef", "--conf", "c.toml", "test", "--workspace"]).unwrap();
        assert_eq!(cli.conf.as_deref(), Some(Path::new("c.toml")));
        assert!(matches!(cli.command, Command::Test { args, .. } if args == ["--workspace"]));
        assert_eq!(
            typed(&["reef", "--credentials=k.toml", "test", "--", "a"]),
            ["--", "a"]
        );
        // a leading `--nextest` is reef's flag, and stays among them, which say what runs
        let cli = Cli::from_args(["reef", "test", "--nextest", "-p", "x"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Test { nextest: true, args, .. } if args == ["--nextest", "-p", "x"]
        ));
        // and so is a leading `--map`
        let cli = Cli::from_args(["reef", "test", "--map", "-p", "x"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Test { map: true, args, .. } if args == ["--map", "-p", "x"]
        ));
    }

    /// The first column is padded to its widest cell
    #[test]
    fn columns_line_up() {
        // two rows of different widths
        let mut out = Vec::new();
        let rows = [
            ("reef".to_string(), "/src/reef".to_string()),
            ("shoal-db".to_string(), "/src/shoal".to_string()),
        ];
        columns(&mut out, rows.into_iter()).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "reef      /src/reef\nshoal-db  /src/shoal\n"
        );
        // and none prints nothing
        let mut out = Vec::new();
        columns(&mut out, std::iter::empty()).unwrap();
        assert!(out.is_empty());
    }

    /// `reef plan ls --long` sums each plan up beneath its listing: whether it is active, its
    /// state of work, its nodes done, those done in the last 24 hours, its last update, and who
    /// works on what
    #[test]
    fn plan_ls_long_sums_up_each_plan() {
        // `--long` is taken
        let cli = Cli::try_parse_from(["reef", "plan", "ls", "--long"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Plan(PlanCommand::Ls { long: true, .. })
        ));
        // a plan ada listed, a node bob started, a session ada attached and a run of bob's
        let named = |user: &str| Author {
            user: Some(user.to_string()),
            since: Some(1),
            ..Author::default()
        };
        let project = Project {
            name: "reef".to_string(),
            repo: "/src/reef".into(),
            remote: None,
            registered: None,
        };
        let plan = PlanInfo {
            registered: Some(Registered {
                at: 1,
                author: named("ada"),
            }),
            ..info("reef", "central", None)
        };
        let busy = PlanSummary::new(
            plan.clone(),
            None,
            NodeCounts {
                todo: 3,
                in_progress: 2,
                done: 7,
                blocked: 0,
            },
            Some(Updated {
                at: 1_795_000_000_123,
                author: named("bob"),
            }),
            vec!["C1".to_string(), "C4".to_string()],
            vec![
                Working {
                    node: "C2".to_string(),
                    started_by: named("bob"),
                    started_at: Some(5),
                },
                Working {
                    node: "C3".to_string(),
                    started_by: Author::default(),
                    started_at: None,
                },
            ],
            vec![LiveSession {
                id: "k3x9".to_string(),
                attached_by: named("ada"),
                node: Some("C2".to_string()),
                state: SessionState::Waiting,
            }],
            vec![LiveRun {
                id: "r-1".to_string(),
                node: Some("C2".to_string()),
                state: RunState::Running,
                started_by: named("bob"),
            }],
        );
        // its listing first, then the summary's lines beneath it
        assert_eq!(
            listed(&project, &busy.plan),
            "revision 1, reads its project's working tree, listed by ada"
        );
        assert_eq!(
            summed_up(&busy),
            vec![
                "active, testing, 7 of 12 nodes done, 2 in the last 24 hours, updated \
                 2026-11-18 11:06:40 +0000 by bob"
                    .to_string(),
                "C2 in progress, started by bob".to_string(),
                "C3 in progress".to_string(),
                "session k3x9 on C2, waiting for a reply, attached by ada".to_string(),
                "run r-1 on C2, running, started by bob".to_string(),
            ]
        );
        // a quiet plan reads idle, with no sessions, and one with no update kept says so
        let quiet = PlanSummary::new(
            plan,
            None,
            NodeCounts::default(),
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(
            summed_up(&quiet),
            vec![
                "idle, no sessions, 0 of 0 nodes done, 0 in the last 24 hours, no update kept"
                    .to_string()
            ]
        );
    }
}
