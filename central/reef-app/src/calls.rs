//! The server functions the app's pages call, each a call on the service
//!
//! They sit under `/app/`, apart from the JSON API's `/api/v1`, whose wire format the CLI and
//! the hooks depend on. Their answers are the service's own types, from `reef-api`.

use dioxus::prelude::*;
use reef_api::{
    ActivityCounts, ActivityPage, Commented, CountBy, Decision, FileDiff, GrepMatches, GrepQuery,
    HISTORY_MAX, HistoryPage, Loop, Marked, Me, PasswordChange, PasswordChanged, PlanInfo,
    PlanRemoved, PlanSummary, Preferences, Project, ProjectRemoved, QueueEdit, QueueListing,
    Queued, Review, ReviewState, Reviewed, Revision, SearchHit, SearchQuery, Session, SessionAct,
    SessionActed, SetPreference, SignedOut, StoredNote, Target, TestResult, TestRun, Thread,
    ThreadState, TieConfirmed, TiedSource, TokenInfo, TokenSet, TokenShown, Transcript, User,
    UserRemoved, Worked, WorkedQuery,
};
#[cfg(feature = "server")]
use reef_api::{Checked, NodePut, NodeWrite, Puts, lift, puts_for};
#[cfg(feature = "server")]
use reef_api::{CountsQuery, HistoryQuery, MarkReview, MarkThread, NewReply, NewThread, Writer};
use reef_api::{Promoted, PromotionItem};
use reef_model::{Book, ChapterText, Payload, Status};
#[cfg(feature = "server")]
use reef_model::{NodeSpec, PlanName};
use serde::{Deserialize, Serialize};

use crate::side::timeline::NodeTimeline;

/// A project and its plans, as the plan page's switcher lists them
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectPlans {
    /// The project: its name and repo
    pub project: Project,
    /// Its plans, by name
    pub plans: Vec<PlanInfo>,
}

/// Whom the server takes this browser for, and whether it asks callers to sign in
#[get("/app/me")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::me", skip_all, err(Debug))
)]
pub async fn me() -> Result<Me, ServerFnError> {
    // the caller the guard found for this request
    let caller = caller();
    Ok(Me {
        user: caller.user,
        required: true,
    })
}

/// The caller the guard found for this request, or nobody outside one
#[cfg(feature = "server")]
fn caller() -> reef_service::auth::Caller {
    dioxus::fullstack::FullstackContext::current()
        .and_then(|context| context.extension::<reef_service::auth::Caller>())
        .unwrap_or_default()
}

/// What the account page shows: who this browser is signed in as, their tokens, and every user
/// to an admin
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// Whom the server takes this browser for, and whether it asks callers to sign in
    pub me: Me,
    /// Their tokens, oldest first, this browser's marked
    pub tokens: Vec<TokenInfo>,
    /// Every user, if they are an admin, else none
    pub users: Vec<User>,
    /// The newest page of the log of acts on users, if they are an admin, else empty
    #[serde(default)]
    pub log: HistoryPage,
}

/// A project and the names of its plans, which a preference can be overridden for
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Places {
    /// The project's name
    pub project: String,
    /// Its plans' names
    pub plans: Vec<String>,
}

/// What the preferences page shows: who this browser is signed in as, every preference they set
/// and every one set for everyone, and the projects and plans an override can be set for (C184)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreferencesPage {
    /// Whom the server takes this browser for, and whether it asks callers to sign in
    pub me: Me,
    /// Every preference they set, their own and each override, and every one set for everyone
    pub preferences: Preferences,
    /// Every project with its plans, which an override can be set for
    pub places: Vec<Places>,
}

/// Who this browser is signed in as, their tokens, and every user and the log of acts on them if
/// they are an admin
#[get("/app/account")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::account", skip_all, err(Debug))
)]
pub async fn account() -> Result<Account, ServerFnError> {
    let caller = caller();
    let service = crate::server::service();
    let me = Me {
        user: caller.user.clone(),
        required: true,
    };
    // nobody signed in has no tokens to show
    let Some(user) = &caller.user else {
        return Ok(Account {
            me,
            tokens: Vec::new(),
            users: Vec::new(),
            log: HistoryPage::default(),
        });
    };
    let tokens = service.tokens(caller.asker(), None).await.map_err(failed)?;
    // every user, and the log of acts on them, only to an admin
    let (users, log) = match user.admin {
        true => {
            let users = service.users(caller.asker()).await.map_err(failed)?;
            let log = service
                .user_history(caller.asker(), &HistoryQuery::default())
                .await
                .map_err(failed)?;
            (users, log)
        }
        false => (Vec::new(), HistoryPage::default()),
    };
    Ok(Account {
        me,
        tokens,
        users,
        log,
    })
}

/// Who this browser is signed in as, every preference they set and every one set for everyone,
/// and the projects and plans an override can be set for (C184)
#[get("/app/preferences")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::preferences_page", skip_all, err(Debug))
)]
pub async fn preferences_page() -> Result<PreferencesPage, ServerFnError> {
    let caller = caller();
    let service = crate::server::service();
    let me = Me {
        user: caller.user.clone(),
        required: true,
    };
    // nobody signed in has no preferences to show
    if caller.user.is_none() {
        return Ok(PreferencesPage {
            me,
            preferences: Preferences::default(),
            places: Vec::new(),
        });
    }
    // their preferences, and every project's plans, which an override names
    let preferences = service.preferences(caller.asker()).await.map_err(failed)?;
    let mut places = Vec::new();
    for project in service.projects().await.map_err(failed)? {
        // one removed since the listing is left out, rather than failing the page
        let plans = match service.plans(&project.name).await {
            Ok(plans) => plans,
            Err(error) if error.is::<reef_service::NotRegistered>() => continue,
            Err(error) => return Err(failed(error)),
        };
        places.push(Places {
            project: project.name,
            plans: plans.into_iter().map(|plan| plan.name.plan).collect(),
        });
    }
    Ok(PreferencesPage {
        me,
        preferences,
        places,
    })
}

/// Sets one of this browser's user's preferences, or clears it, returning every preference they
/// set as it now stands
///
/// # Arguments
///
/// * `set` - The key, its value or none to clear it, and where it is set
#[post("/app/account/preference")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::set_preference", skip_all, err(Debug))
)]
pub async fn set_preference(set: SetPreference) -> Result<Preferences, ServerFnError> {
    crate::server::service()
        .set_preference(caller().asker(), set)
        .await
        .map_err(failed)
}

/// Changes a password: this browser's user's own with their current one, or another user's by
/// an admin, which revokes that user's tokens
///
/// # Arguments
///
/// * `name` - The user whose password it is
/// * `change` - The current password, for one's own, and the new one
#[post("/app/account/password")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::change_password", skip_all, err(Debug))
)]
pub async fn change_password(
    name: String,
    change: PasswordChange,
) -> Result<PasswordChanged, ServerFnError> {
    crate::server::service()
        .change_password(caller().asker(), &name, change)
        .await
        .map_err(failed)
}

/// Revokes a token by its id: one of this browser's user's, or anyone's by an admin
///
/// # Arguments
///
/// * `id` - The token's id, as the account page lists it
#[post("/app/account/revoke")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::revoke_token", skip_all, err(Debug))
)]
pub async fn revoke_token(id: String) -> Result<SignedOut, ServerFnError> {
    let revoked = crate::server::service()
        .revoke_token(caller().asker(), &id)
        .await
        .map_err(failed)?;
    Ok(SignedOut { revoked })
}

/// Removes a user and their tokens, which only an admin may, and never the last admin
///
/// # Arguments
///
/// * `name` - The user's name
#[post("/app/account/remove")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::remove_user", skip_all, err(Debug))
)]
pub async fn remove_user(name: String) -> Result<UserRemoved, ServerFnError> {
    crate::server::service()
        .remove_user(caller().asker(), &name)
        .await
        .map_err(failed)
}

/// Removes a project with its plans and everything else it keeps, and a remote project's clone,
/// which only an admin may (C79)
///
/// # Arguments
///
/// * `name` - The project's name
#[post("/app/projects/remove")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::remove_project", skip_all, err(Debug))
)]
pub async fn remove_project(name: String) -> Result<ProjectRemoved, ServerFnError> {
    crate::server::service()
        .remove_project(caller().asker(), &name)
        .await
        .map_err(failed)
}

/// Removes one plan of a project with everything it keeps, which only an admin may (C164)
///
/// # Arguments
///
/// * `project` - The project's name
/// * `plan` - The plan's name within it
#[post("/app/plans/remove")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::remove_plan", skip_all, err(Debug))
)]
pub async fn remove_plan(project: String, plan: String) -> Result<PlanRemoved, ServerFnError> {
    let plan = plan_name(project, plan)?;
    crate::server::service()
        .remove_plan(caller().asker(), &plan)
        .await
        .map_err(failed)
}

/// What came of setting or removing a remote project's token, and its token as it stands after
/// (C159)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenChanged {
    /// What came of it
    pub set: TokenSet,
    /// Who set the token it keeps now, and when, if it keeps one
    pub token: Option<TokenShown>,
}

/// Sets a remote project's personal access token once it reaches the repo, which only its
/// registrant or an admin may (C159)
///
/// # Arguments
///
/// * `name` - The project's name
/// * `token` - The token
/// * `user` - The username to send it as, or `None` or empty for the default
#[post("/app/projects/token")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::set_project_token", skip_all, err(Debug))
)]
pub async fn set_project_token(
    name: String,
    token: String,
    user: Option<String>,
) -> Result<TokenChanged, ServerFnError> {
    // set, if the caller may and it reaches the repo, then the token as it stands
    let service = crate::server::service();
    let user = user.filter(|user| !user.trim().is_empty());
    let new = reef_api::NewToken::new(token, user);
    let set = service
        .set_token(&name, &new, caller().asker())
        .await
        .map_err(failed)?;
    let token = token_of(&name).await?;
    Ok(TokenChanged { set, token })
}

/// Removes a remote project's personal access token, which only its registrant or an admin may
/// (C159)
///
/// # Arguments
///
/// * `name` - The project's name
#[post("/app/projects/token/remove")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::remove_project_token", skip_all, err(Debug))
)]
pub async fn remove_project_token(name: String) -> Result<TokenChanged, ServerFnError> {
    // removed, if the caller may, then the token as it stands
    let set = crate::server::service()
        .remove_token(&name, caller().asker())
        .await
        .map_err(failed)?;
    let token = token_of(&name).await?;
    Ok(TokenChanged { set, token })
}

/// Who set a project's token, and when, as the service lists the project now
///
/// # Arguments
///
/// * `name` - The project's name
#[cfg(feature = "server")]
#[tracing::instrument(name = "calls::token_of", skip_all, err(Debug))]
async fn token_of(name: &str) -> Result<Option<TokenShown>, ServerFnError> {
    // the project as it is listed, and its remote's token
    let projects = crate::server::service().projects().await.map_err(failed)?;
    Ok(projects
        .into_iter()
        .find(|project| project.name == name)
        .and_then(|project| project.remote)
        .and_then(|remote| remote.token))
}

/// Whether a call failed because the server asks this browser to sign in, and it isn't
///
/// # Arguments
///
/// * `error` - What the call failed with
pub fn signed_out(error: &ServerFnError) -> bool {
    // the guard answers 401 before the call runs
    matches!(error, ServerFnError::ServerError { code: 401, .. })
}

/// A project and each of its plans summed up, as the front page's explorer shows them
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSummaries {
    /// The project: its name, its repo, and who registered it
    pub project: Project,
    /// Each of its plans summed up, in its listing's order
    pub plans: Vec<PlanSummary>,
    /// Whether the caller manages it as its registrant does, setting its token (C159)
    #[serde(default)]
    pub manages: bool,
}

/// Every project with its plans summed up, and the server's clock as it read them
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Explored {
    /// Every registered project, by name, each with its plans summed up
    pub projects: Vec<ProjectSummaries>,
    /// Whether the caller is an admin, who may remove a project (C79)
    #[serde(default)]
    pub admin: bool,
    /// When the server began reading them, in milliseconds since the epoch, which the page's
    /// relative times count from, so the server's render and the browser's agree, and which
    /// tells this read from a newer one
    pub now: u64,
}

/// One project's plans summed up, read again, and when the server began reading them
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summed {
    /// Each of its plans summed up, in its listing's order
    pub plans: Vec<PlanSummary>,
    /// When the server began reading them, in milliseconds since the epoch, which tells this
    /// read from the page's own
    pub at: u64,
}

/// Every registered project, by name, with each of its plans summed up: who listed it, what it
/// follows, its nodes, its last update, who works on what, and its state of work
#[get("/app/explorer")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::explorer", skip_all, err(Debug))
)]
pub async fn explorer() -> Result<Explored, ServerFnError> {
    // the clock as the read begins, so a change before it is in what is read
    let now = now_ms();
    // each project, then its plans summed up in one read of its work
    let service = crate::server::service();
    let caller = caller();
    let projects = service.projects().await.map_err(failed)?;
    let mut explored = Vec::with_capacity(projects.len());
    for project in projects {
        // one removed since the listing is left out, rather than failing the page
        let plans = match service.plan_summaries(&project.name).await {
            Ok(plans) => plans,
            Err(error) if error.is::<reef_service::NotRegistered>() => continue,
            Err(error) => return Err(failed(error)),
        };
        // and whether the caller may set its token, which only a remote project takes
        let manages = match project.remote {
            Some(_) => service.may_manage(&project.name, caller.asker()).await,
            None => false,
        };
        explored.push(ProjectSummaries {
            project,
            plans,
            manages,
        });
    }
    // and whether the caller may remove one, as the guard found them
    let admin = caller.user.is_some_and(|user| user.admin);
    Ok(Explored {
        projects: explored,
        admin,
        now,
    })
}

/// One project's plans summed up, which the front page reads again after a change to it, with
/// when the read began
///
/// # Arguments
///
/// * `project` - The project's name
#[get("/app/plan-summaries?project")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::plan_summaries", skip_all, err(Debug))
)]
pub async fn plan_summaries(project: String) -> Result<Summed, ServerFnError> {
    // the clock as the read begins, then its plans, refused for a project that isn't registered
    let at = now_ms();
    let plans = crate::server::service()
        .plan_summaries(&project)
        .await
        .map_err(failed)?;
    Ok(Summed { plans, at })
}

/// The server's clock, in milliseconds since the epoch
#[cfg(feature = "server")]
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// One plan's name and the revision its readers load
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[get("/app/plan?project&plan")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::plan_info", skip_all, err(Debug))
)]
pub async fn plan_info(project: String, plan: String) -> Result<PlanInfo, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    // the plan among its project's, which names an unregistered project
    let plans = crate::server::service()
        .plans(&name.project)
        .await
        .map_err(failed)?;
    plans
        .into_iter()
        .find(|info| info.name == name)
        .ok_or_else(|| ServerFnError::new(format!("`{name}` is not a plan of its project")))
}

/// A plan's payload for the viewer, its doc links absolute paths to the pages the service
/// renders
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[get("/app/payload?project&plan")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::payload", skip_all, err(Debug))
)]
pub async fn payload(project: String, plan: String) -> Result<Payload, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    crate::server::service()
        .payload(&name)
        .await
        .map_err(failed)
}

/// A plan's docs as a book: its chapters in order, each with the page it is served as, or its
/// root node's chapter then its pages for a plan that names no docs
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[get("/app/book?project&plan")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::book", skip_all, err(Debug))
)]
pub async fn book(project: String, plan: String) -> Result<Book, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    // read as the caller, whose own notes it lists too (C173)
    let caller = caller();
    let user = caller.user.as_ref().map(|user| user.name.as_str());
    crate::server::service()
        .read(&name, user)
        .await
        .map_err(failed)
}

/// One of a plan's docs as a chapter of its book: runs of HTML, each fence a view of the plan
/// between them, or `None` if the plan has no doc at the path
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The doc's path from the root of the plan's docs
#[get("/app/chapter?project&plan&path")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::chapter", skip_all, err(Debug))
)]
pub async fn chapter(
    project: String,
    plan: String,
    path: String,
) -> Result<Option<ChapterText>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    // read as the caller, whose own notes have pages too (C173)
    let caller = caller();
    let user = caller.user.as_ref().map(|user| user.name.as_str());
    crate::server::service()
        .chapter(&name, &path, user)
        .await
        .map_err(failed)
}

/// One item a chapter's section or note ties, opened from the code central reef keeps: its
/// source today, highlighted, and a flagged one's diff since its stamp, or `None` if the section
/// or note holds no such tie (C191)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The chapter's path from the root of the plan's docs
/// * `anchor` - The section's anchor, or empty for a note's or the text before a first heading
/// * `link` - The tie's link as written
#[get("/app/tied-source?project&plan&path&anchor&link")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::tied_source", skip_all, err(Debug))
)]
pub async fn tied_source(
    project: String,
    plan: String,
    path: String,
    anchor: String,
    link: String,
) -> Result<Option<TiedSource>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    // read as the caller, whose own notes have pages too
    let caller = caller();
    let user = caller.user.as_ref().map(|user| user.name.as_str());
    crate::server::service()
        .tied_source(&name, &path, &anchor, &link, user)
        .await
        .map_err(failed)
}

/// Confirms one tie of a chapter's section or note still holds, stamping it again at the commit
/// its reader was shown, its section's or note's other ties left as they were (C191)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The chapter's path from the root of the plan's docs
/// * `anchor` - The section's anchor, or empty for a note's or the text before a first heading
/// * `link` - The tie's link as written
/// * `commit` - The commit its item was shown at
#[post("/app/confirm-tie")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::confirm_tie", skip_all, err(Debug))
)]
pub async fn confirm_tie(
    project: String,
    plan: String,
    path: String,
    anchor: String,
    link: String,
    commit: String,
) -> Result<TieConfirmed, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    // confirmed as the caller, whose own notes they may be
    let caller = caller();
    crate::server::service()
        .confirm_tie(&name, &path, &anchor, &link, &commit, caller.asker())
        .await
        .map_err(failed)
}

/// The code graph of a plan's newest ingested commit with some crates and modules open: every
/// crate, each open crate's modules and each open module's items, each box badged by the ties
/// naming it, or `None` if no commit is ingested on the branch the plan follows (C194, C203)
///
/// Its arguments go in a POST's body, not a query, since an open set of a few hundred modules
/// passes the 16 KB of headers an HTTP/2 server takes (C211).
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `open` - The crates and modules open, each id on a line of its own
///   ([`reef_api::CodeOpen::to_query`])
/// * `code` - Whether each fn's box carries its source, to draw inlined (C209)
#[post("/app/code-graph")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::code_graph", skip_all, err(Debug))
)]
pub async fn code_graph(
    project: String,
    plan: String,
    open: String,
    code: bool,
) -> Result<Option<reef_api::CodeGraph>, ServerFnError> {
    // a name that breaks the naming rule, or a line naming neither a crate nor a module, is
    // refused before the store is read
    let name = plan_name(project, plan)?;
    let open = reef_api::CodeOpen::from_query(&open).ok_or_else(|| {
        ServerFnError::new("each line of what is open must name a crate or a module")
    })?;
    // read as the caller, whose own notes' ties badge it too
    let caller = caller();
    crate::server::service()
        .code_graph(&name, &open, code, caller.asker())
        .await
        .map_err(failed)
}

/// The calls of a fn of a plan's newest ingested commit: every fn it reaches by its calls within
/// a depth, each once in its crate and module, the start first, past the cap folded, with the fns,
/// modules and crates opened further drawn too, or `None` if no commit is ingested on the branch
/// the plan follows (C208)
///
/// With a `value`, one of the fn's params or `let`s followed through its calls instead (C210).
/// Its arguments go in a POST's body, not a query, as the code graph's do, since what is opened
/// further only grows (C211).
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `from` - The fn it starts at, by its id: its file, then its name in it
/// * `value` - The param or `let` whose value it follows, by its name, `#2` and on for a name
///   bound again, or none to graph every call (C210)
/// * `depth` - How many calls deep it walks, from 1 to [`reef_api::CALLS_DEPTH_MAX`]
/// * `maybe` - Whether maybe calls are followed too
/// * `open` - The fns, modules and crates opened further, each id on a line of its own
///   ([`reef_api::CodeCalls::open_query`])
/// * `code` - Whether each fn's box carries its source, to draw inlined (C209)
#[post("/app/code-calls")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::code_calls", skip_all, err(Debug))
)]
pub async fn code_calls(
    project: String,
    plan: String,
    from: String,
    value: Option<String>,
    depth: u32,
    maybe: bool,
    open: String,
    code: bool,
) -> Result<Option<reef_api::CodeGraph>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    let asked = reef_api::CodeCalls {
        from,
        value,
        depth,
        maybe,
        open: reef_api::CodeCalls::open_from_query(&open),
    };
    // read as the caller, whose own notes' ties badge it too
    let caller = caller();
    crate::server::service()
        .code_calls(&name, &asked, code, caller.asker())
        .await
        .map_err(failed)
}

/// The most crates, modules and items a search of the code graph lists (C203, C206)
pub const CODE_FOUND_MAX: usize = 12;

/// What the Code view's search lists for some text, or `None` if no commit is ingested on the
/// branch the plan follows: the crates, modules and items a name or path names whole or starts
/// with (C203), then the items code search finds by words and meaning, each with its snippet
/// (C206)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `text` - What was typed
#[get("/app/code-find?project&plan&text")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::code_find", skip_all, err(Debug))
)]
pub async fn code_find(
    project: String,
    plan: String,
    text: String,
) -> Result<Option<Vec<reef_api::CodeHit>>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    crate::server::service()
        .code_find(&name, &text, CODE_FOUND_MAX)
        .await
        .map_err(failed)
}

/// One item of an ingested commit opened in the code graph's panel: its source highlighted, the
/// sections and notes that tie it, the tests that reach it and its edges (C194)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `commit` - The commit the graph was read at
/// * `file` - The item's file's path from the repo's root
/// * `name` - The item's name in the file
#[get("/app/code-item?project&plan&commit&file&name")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::code_item", skip_all, err(Debug))
)]
pub async fn code_item(
    project: String,
    plan: String,
    commit: String,
    file: String,
    name: String,
) -> Result<reef_api::CodeItemView, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let plan = plan_name(project, plan)?;
    // read as the caller, whose own notes' ties are listed too
    let caller = caller();
    crate::server::service()
        .code_item(&plan, &commit, &file, &name, caller.asker())
        .await
        .map_err(failed)
}

/// A node's body as a chapter of its plan's book, as a plan that names no docs opens with its
/// root node's, or `None` if the plan has no such node
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
#[get("/app/node-chapter?project&plan&id")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::node_chapter", skip_all, err(Debug))
)]
pub async fn node_chapter(
    project: String,
    plan: String,
    id: String,
) -> Result<Option<ChapterText>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    crate::server::service()
        .node_chapter(&name, &id)
        .await
        .map_err(failed)
}

/// A plan's own queue: each of its entries with its rank, and whether next takes it, and if not
/// why
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[get("/app/queue?project&plan")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::queue", skip_all, err(Debug))
)]
pub async fn queue(project: String, plan: String) -> Result<QueueListing, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    // refused for a plan that isn't listed
    crate::server::service()
        .plan_queue(&name)
        .await
        .map_err(failed)
}

/// One project and its plans, each with the branch it follows, for the plan page's switcher
///
/// # Arguments
///
/// * `project` - The project's name
#[get("/app/plans?project")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::project_plans", skip_all, err(Debug))
)]
pub async fn project_plans(project: String) -> Result<ProjectPlans, ServerFnError> {
    // the project, with its remote, and the plans it lists
    let service = crate::server::service();
    let found = service
        .projects()
        .await
        .map_err(failed)?
        .into_iter()
        .find(|listed| listed.name == project)
        .ok_or_else(|| ServerFnError::new(format!("project `{project}` is not registered")))?;
    let plans = service.plans(&project).await.map_err(failed)?;
    Ok(ProjectPlans {
        project: found,
        plans,
    })
}

/// Edits a plan's queue: puts a node in it, moves one, or takes one off among its plan's own
/// entries, writing its one row
///
/// A node that isn't queued, or isn't in its plan, is an answer, not a failure, and changes
/// nothing.
///
/// # Arguments
///
/// * `project` - The project whose queue it is
/// * `edit` - The edit
#[post("/app/queue")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::edit_queue", skip_all, err(Debug))
)]
pub async fn edit_queue(project: String, edit: QueueEdit) -> Result<Queued, ServerFnError> {
    // under the queue's lock, told to the change stream once it is made
    crate::server::service()
        .edit_queue(&project, edit, &caller().author())
        .await
        .map_err(failed)
}

/// The notes a plan reads: its own, its project's and the caller's, the nearest of each name,
/// by name, each with the scope it is kept in (C173)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[get("/app/notes?project&plan")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::notes", skip_all, err(Debug))
)]
pub async fn notes(project: String, plan: String) -> Result<Vec<StoredNote>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    // read as the caller, whose own notes are among them
    let caller = caller();
    crate::server::service()
        .notes(&name, caller.asker())
        .await
        .map_err(failed)
}

/// What a plan's merge left to promote or leave, the open items in link order (C174)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[get("/app/promotions?project&plan")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::promotions", skip_all, err(Debug))
)]
pub async fn promotions(
    project: String,
    plan: String,
) -> Result<Vec<PromotionItem>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    crate::server::service()
        .promotions(&name, false)
        .await
        .map_err(failed)
}

/// Promotes one of a plan's items to its project, or leaves one its merge listed, as the caller
/// (C174)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `item` - The item's link: `note:<name>`, `node:<ID>` or a page's path
/// * `leave` - Whether to leave it rather than promote it
#[post("/app/promote")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::promote", skip_all, err(Debug))
)]
pub async fn promote(
    project: String,
    plan: String,
    item: String,
    leave: bool,
) -> Result<Promoted, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    let request = reef_api::Promote { item, leave };
    crate::server::service()
        .promote(&name, request, &caller().author())
        .await
        .map_err(failed)
}

/// A project's knowledge ranked as `reef search` ranks it: from one plan, which sees its own,
/// its project's and the caller's, or from every plan of the project, best first (C173)
///
/// A query with no word, or filters that can't go together, is refused with why.
///
/// # Arguments
///
/// * `project` - The project
/// * `plan` - The plan searched from, or `None` for every plan of the project
/// * `query` - The words, filters and limit
#[post("/app/search")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::search", skip_all, err(Debug))
)]
pub async fn search(
    project: String,
    plan: Option<String>,
    query: SearchQuery,
) -> Result<Vec<SearchHit>, ServerFnError> {
    // a name that breaks the naming rule is refused before the index is read
    if let Some(plan) = &plan {
        plan_name(project.clone(), plan.clone())?;
    }
    // searched as the caller, whose own notes alone are found
    let caller = caller();
    let user = caller.user.as_ref().map(|user| user.name.as_str());
    crate::server::service()
        .search(&project, plan.as_deref(), &query, user)
        .await
        .map_err(failed)
}

/// A project's knowledge matched line by line as `reef grep` matches it, from one plan or from
/// every plan of the project, each document's matching lines with their context (C173)
///
/// A pattern that doesn't compile, or filters that can't go together, is refused with why.
///
/// # Arguments
///
/// * `project` - The project
/// * `plan` - The plan matched from, or `None` for every plan of the project
/// * `query` - The pattern, its flags, filters, context and limit
#[post("/app/grep")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::grep", skip_all, err(Debug))
)]
pub async fn grep(
    project: String,
    plan: Option<String>,
    query: GrepQuery,
) -> Result<GrepMatches, ServerFnError> {
    // a name that breaks the naming rule is refused before the index is read
    if let Some(plan) = &plan {
        plan_name(project.clone(), plan.clone())?;
    }
    // matched as the caller, whose own notes alone are read
    let caller = caller();
    let user = caller.user.as_ref().map(|user| user.name.as_str());
    crate::server::service()
        .grep(&project, plan.as_deref(), &query, user)
        .await
        .map_err(failed)
}

/// A node's decisions: each plan its sessions asked approval for and each question they asked,
/// and what came of it, each plan rendered
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
#[get("/app/decisions?project&plan&id")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::node_decisions", skip_all, err(Debug))
)]
pub async fn node_decisions(
    project: String,
    plan: String,
    id: String,
) -> Result<Vec<Decision>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let node = plan_name(project, plan)?
        .node(id)
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::server::service()
        .node_decisions(&node)
        .await
        .map_err(failed)
}

/// The most edits of a node the app reads at once, however far back it is asked to show
pub const HISTORY_SHOWN_MAX: usize = 50 * HISTORY_MAX;

/// A node's history: who made each edit of it, what it changed and when, newest first, as many
/// pages as hold a number of edits, with the cursor onto the older ones if any are kept
///
/// Each read starts from the newest, so a read again after an edit shows what was shown before
/// and the edit too, with nothing between them left out.
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
/// * `count` - How many edits to read, a page at the least and [`HISTORY_SHOWN_MAX`] at most
#[get("/app/history?project&plan&id&count")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::node_history", skip_all, err(Debug))
)]
pub async fn node_history(
    project: String,
    plan: String,
    id: String,
    count: usize,
) -> Result<HistoryPage, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let node = plan_name(project, plan)?
        .node(id)
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    history_pages(&node, count).await.map_err(failed)
}

/// Reads a node's history from its newest edit, a page at a time, until it holds a number of
/// edits or none is left
///
/// # Arguments
///
/// * `node` - The node's full name
/// * `count` - How many edits to read, a page at the least and [`HISTORY_SHOWN_MAX`] at most
#[cfg(feature = "server")]
#[tracing::instrument(name = "calls::history_pages", skip_all, err(Debug))]
async fn history_pages(node: &reef_model::NodeName, count: usize) -> anyhow::Result<HistoryPage> {
    let service = crate::server::service();
    // a page at the least, and never more than the most the app reads
    let count = count.clamp(HISTORY_MAX, HISTORY_SHOWN_MAX);
    let mut page = service.node_history(node, &HistoryQuery::default()).await?;
    // then each older page in turn, until it holds as many as asked or none is left
    while page.edits.len() < count
        && let Some(older) = page.older.take()
    {
        let next = service
            .node_history(node, &HistoryQuery::older(older))
            .await?;
        page.edits.extend(next.edits);
        page.older = next.older;
    }
    Ok(page)
}

/// A plan's writes, newest first, each with what it changed of each node and page, and the
/// server's clock as it read them (C141)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanActivity {
    /// The writes read, newest first, and the cursor onto the older ones if any are kept
    pub page: ActivityPage,
    /// When the server began reading them, in milliseconds since the epoch, which the
    /// timeline's relative times count from
    pub now: u64,
}

/// A plan's timeline: its writes, newest first, each with when, who and what it changed of each
/// node and page, as many pages as hold a number of writes, with the cursor onto the older ones
/// if any are kept (C141)
///
/// Each read starts from the newest, so a read again after a write shows what was shown before
/// and the write too, with nothing between them left out. A window, a day's or an hour's the
/// calendar picked (C142), reads only the writes within it.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `count` - How many writes to read, a page at the least and [`HISTORY_SHOWN_MAX`] at most
/// * `from` - The window's start, in milliseconds since the epoch, 0 for all of time
/// * `to` - The window's end, not in it, in milliseconds since the epoch, `u64::MAX` for none
#[get("/app/activity?project&plan&count&from&to")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::plan_activity", skip_all, err(Debug))
)]
pub async fn plan_activity(
    project: String,
    plan: String,
    count: usize,
    from: u64,
    to: u64,
) -> Result<PlanActivity, ServerFnError> {
    // the clock as the read begins, so a write before it is in what is read
    let now = now_ms();
    // a name that breaks the naming rule is refused before the store is read
    let plan = plan_name(project, plan)?;
    let page = activity_pages(&plan, count, from..to)
        .await
        .map_err(failed)?;
    Ok(PlanActivity { page, now })
}

/// Reads a plan's activity in a window from its newest write, a page at a time, until it holds
/// a number of writes or none is left
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `count` - How many writes to read, a page at the least and [`HISTORY_SHOWN_MAX`] at most
/// * `window` - The window, in milliseconds since the epoch, its start in it and its end not
#[cfg(feature = "server")]
#[tracing::instrument(name = "calls::activity_pages", skip_all, err(Debug))]
async fn activity_pages(
    plan: &PlanName,
    count: usize,
    window: std::ops::Range<u64>,
) -> anyhow::Result<ActivityPage> {
    let service = crate::server::service();
    // a page at the least, and never more than the most the app reads
    let count = count.clamp(HISTORY_MAX, HISTORY_SHOWN_MAX);
    let mut page = service
        .plan_activity_within(plan, &HistoryQuery::default(), window.clone())
        .await?;
    // then each older page in turn, until it holds as many as asked or none is left
    while page.writes.len() < count
        && let Some(older) = page.older.take()
    {
        let next = service
            .plan_activity_within(plan, &HistoryQuery::older(older), window.clone())
            .await?;
        page.writes.extend(next.writes);
        page.older = next.older;
    }
    Ok(page)
}

/// A plan's node changes counted a cell a day over the last 53 weeks, or a cell an hour over the
/// last 28 days, in the browser's time zone, for the timeline's calendar (C142)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `by` - What each cell spans
/// * `tz` - The browser's time zone, by its IANA name
#[get("/app/activity-counts?project&plan&by&tz")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::activity_counts", skip_all, err(Debug))
)]
pub async fn activity_counts(
    project: String,
    plan: String,
    by: CountBy,
    tz: String,
) -> Result<ActivityCounts, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let plan = plan_name(project, plan)?;
    // the default window by that unit, ending today in that zone
    let query = CountsQuery {
        by: Some(by),
        tz: Some(tz),
        from: None,
        to: None,
    };
    crate::server::service()
        .plan_activity_counts(&plan, &query)
        .await
        .map_err(failed)
}

/// The nodes of a plan a user added, and those they took to done that are done now, within a
/// span of days in the browser's time zone, which the bar's who and when filters light (C183)
///
/// A zone reef doesn't know, a day that isn't one, or a span that runs backwards is refused
/// with why.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `query` - Whose writes, in which zone, over which days
#[post("/app/activity-nodes")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::nodes_worked", skip_all, err(Debug))
)]
pub async fn nodes_worked(
    project: String,
    plan: String,
    query: WorkedQuery,
) -> Result<Worked, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let plan = plan_name(project, plan)?;
    crate::server::service()
        .plan_worked(&plan, &query)
        .await
        .map_err(failed)
}

/// The users who wrote a plan, by name, the newest writer first, which the bar offers for its
/// `CreatedBy:` and `CompletedBy:` filters (C183)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[get("/app/activity-authors?project&plan")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::plan_authors", skip_all, err(Debug))
)]
pub async fn plan_authors(project: String, plan: String) -> Result<Vec<String>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let plan = plan_name(project, plan)?;
    crate::server::service()
        .plan_authors(&plan)
        .await
        .map_err(failed)
}

/// A node's timeline: its edits, starts, captures and comments, newest first, its edits read
/// as the History tab reads them, and whether older edits are kept
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
/// * `count` - How many of its edits to read, a page at the least and [`HISTORY_SHOWN_MAX`] at
///   most
#[get("/app/timeline?project&plan&id&count")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::node_timeline", skip_all, err(Debug))
)]
pub async fn node_timeline(
    project: String,
    plan: String,
    id: String,
    count: usize,
) -> Result<NodeTimeline, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let node = plan_name(project, plan)?
        .node(id)
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    let service = crate::server::service();
    // its edits and starts, its revisions, its published threads, and its latest start
    let page = history_pages(&node, count).await.map_err(failed)?;
    let revisions = service.revisions(&node).await.map_err(failed)?;
    let threads = service
        .node_threads(&node, reef_service::Pending::Leave)
        .await
        .map_err(failed)?;
    let work = service.work_of(&node).await.map_err(failed)?;
    // and its test runs that ended
    let runs = service
        .node_test_runs(&node)
        .await
        .map_err(failed)?
        .into_iter()
        .filter(|run| run.state.ended())
        .collect();
    // merged, newest first
    Ok(crate::side::timeline::merge(
        page, work, revisions, threads, runs,
    ))
}

/// A project's runners' sessions, and every loop feeding it, a terminal's or a runner's
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Runners {
    /// The sessions of runners taking nodes from it, each gone if its runner went silent
    pub sessions: Vec<Session>,
    /// The loops feeding it, by pane
    pub loops: Vec<Loop>,
}

/// A project's runners' sessions, and the loops feeding it
///
/// # Arguments
///
/// * `project` - The project
#[get("/app/sessions?project")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::runners", skip_all, err(Debug))
)]
pub async fn runners(project: String) -> Result<Runners, ServerFnError> {
    // refused for a project that isn't registered
    let service = crate::server::service();
    let sessions = service.project_sessions(&project).await.map_err(failed)?;
    let loops = service.project_loops(&project).await.map_err(failed)?;
    Ok(Runners { sessions, loops })
}

/// Embedding's progress over a range, of the projects the reader may read: the last minutes
/// picked, or a zoom's own times (C207)
///
/// Every signed-in reader may read every project, as the front page lists them, so each is
/// shown to anyone the guard let in.
///
/// # Arguments
///
/// * `project` - The one project to show, or empty for every one
/// * `span` - How many minutes back from now the range reaches, unless it is a zoom
/// * `from` - When a zoom starts, in milliseconds since the epoch, or 0 for none
/// * `to` - When a zoom ends, or 0 for none
#[get("/app/embedding?project&span&from&to")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::embedding", skip_all, err(Debug))
)]
pub async fn embedding(
    project: String,
    span: u64,
    from: u64,
    to: u64,
) -> Result<reef_api::embedding::Progress, ServerFnError> {
    use reef_api::embedding::{SPANS_MIN, ZOOM_MIN_MS};
    let now = now_ms();
    // every project the reader may read
    let service = crate::server::service();
    let readable: Vec<String> = service
        .projects()
        .await
        .map_err(failed)?
        .into_iter()
        .map(|project| project.name)
        .collect();
    // a zoom's own times, never narrower than a minute, else the minutes picked up to now
    let (from, to) = if from > 0 && to > from {
        (from, to.max(from + ZOOM_MIN_MS))
    } else {
        let span = span.clamp(SPANS_MIN[0], SPANS_MIN[SPANS_MIN.len() - 1]);
        (now.saturating_sub(span * 60_000), now)
    };
    let only = (!project.is_empty()).then_some(project.as_str());
    Ok(service.embedding_progress(&readable, only, from, to, now))
}

/// A project's test runs, newest first, each gone if its client went silent and each failure's
/// output left out
///
/// # Arguments
///
/// * `project` - The project
#[get("/app/test-runs?project")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::test_runs", skip_all, err(Debug))
)]
pub async fn test_runs(project: String) -> Result<Vec<TestRun>, ServerFnError> {
    // refused for a project that isn't registered
    crate::server::service()
        .project_test_runs(&project)
        .await
        .map_err(failed)
}

/// A node's test runs, newest first: those the service holds and those its store kept once
/// they ended, each failure's output left out
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
#[get("/app/node-test-runs?project&plan&id")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::node_test_runs", skip_all, err(Debug))
)]
pub async fn node_test_runs(
    project: String,
    plan: String,
    id: String,
) -> Result<Vec<TestRun>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let node = plan_name(project, plan)?
        .node(id)
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::server::service()
        .node_test_runs(&node)
        .await
        .map_err(failed)
}

/// The last results on a node of the tests its criteria name, by each criterion's `test:`, a
/// criterion whose tests never ran on it left out
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
#[get("/app/criterion-results?project&plan&id")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::criterion_results", skip_all, err(Debug))
)]
pub async fn criterion_results(
    project: String,
    plan: String,
    id: String,
) -> Result<std::collections::BTreeMap<String, Vec<TestResult>>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    let node = name
        .node(id.clone())
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    let service = crate::server::service();
    // the tests its criteria name, as the node stands now
    let Some(stored) = service.get(&name, &id).await.map_err(failed)? else {
        return Ok(std::collections::BTreeMap::new());
    };
    let tests: Vec<String> = stored
        .spec
        .acceptance
        .iter()
        .filter_map(|criterion| criterion.test.clone())
        .collect();
    service
        .criterion_results(&node, &tests)
        .await
        .map_err(failed)
}

/// One test run, each failure kept with its output
///
/// # Arguments
///
/// * `id` - The run's id, as its client named it
#[get("/app/test-run?id")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::test_run", skip_all, err(Debug))
)]
pub async fn test_run(id: String) -> Result<TestRun, ServerFnError> {
    // refused for a run the service doesn't hold
    crate::server::service().test_run(&id).await.map_err(failed)
}

/// A runner's session's transcript after the entries read already
///
/// # Arguments
///
/// * `id` - The session's id
/// * `after` - How many of its entries were read already
#[get("/app/session?id&after")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::session_transcript", skip_all, err(Debug))
)]
pub async fn session_transcript(id: String, after: u64) -> Result<Transcript, ServerFnError> {
    // as far back as the service keeps
    crate::server::service()
        .session_transcript(&id, after)
        .await
        .map_err(failed)
}

/// Asks something of a runner's session: starts, pauses or stops its loop, answers one of its
/// prompts, or replies to Claude
///
/// A prompt that no longer waits, a Claude that isn't waiting, or a runner that is gone is an
/// answer, not a failure, and sends nothing.
///
/// # Arguments
///
/// * `id` - The session's id
/// * `act` - What is asked of it
#[post("/app/session")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::act_on_session", skip_all, err(Debug))
)]
pub async fn act_on_session(id: String, act: SessionAct) -> Result<SessionActed, ServerFnError> {
    // a loop changed as its pane's would be, or an order queued for the runner, in the name of
    // whoever the browser signs in
    crate::server::service()
        .act_on_session(&id, act, &caller().author())
        .await
        .map_err(failed)
}

/// A node's captured revisions, oldest first, each listing its files without their hunks
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
#[get("/app/revisions?project&plan&id")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::revisions", skip_all, err(Debug))
)]
pub async fn revisions(
    project: String,
    plan: String,
    id: String,
) -> Result<Vec<Revision>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let node = plan_name(project, plan)?
        .node(id)
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::server::service()
        .revisions(&node)
        .await
        .map_err(failed)
}

/// One file of a node's revision, its hunks and all, fetched when it is opened, or `None` if the
/// revision doesn't list it
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
/// * `revision` - The revision's number
/// * `path` - The path the file is shown under
#[get("/app/revision-file?project&plan&id&revision&path")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::revision_file", skip_all, err(Debug))
)]
pub async fn revision_file(
    project: String,
    plan: String,
    id: String,
    revision: u32,
    path: String,
) -> Result<Option<FileDiff>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let node = plan_name(project, plan)?
        .node(id)
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::server::service()
        .revision_file(&node, revision, &path)
        .await
        .map_err(failed)
}

/// A plan's comment threads, on every node of it, by number, each comment rendered, those
/// pending in a review included, as their reviewer sees them
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[get("/app/threads?project&plan")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::plan_threads", skip_all, err(Debug))
)]
pub async fn plan_threads(project: String, plan: String) -> Result<Vec<Thread>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    crate::server::service()
        .threads(&name, reef_service::Pending::Include)
        .await
        .map_err(failed)
}

/// A plan's open reviews, by number
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
#[get("/app/reviews?project&plan")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::plan_reviews", skip_all, err(Debug))
)]
pub async fn plan_reviews(project: String, plan: String) -> Result<Vec<Review>, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    crate::server::service()
        .open_reviews(&name)
        .await
        .map_err(failed)
}

/// Submits a node's open review, publishing its comments at once, or discards it, over the
/// version it was read at
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
/// * `state` - Whether it is submitted or discarded
/// * `read` - The version of the review the mark was made against
#[post("/app/review")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::mark_review", skip_all, err(Debug))
)]
pub async fn mark_review(
    project: String,
    plan: String,
    id: String,
    state: ReviewState,
    read: u64,
) -> Result<Reviewed, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let node = plan_name(project, plan)?
        .node(id)
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::server::service()
        .mark_review(&node, MarkReview { state, read }, &caller().author())
        .await
        .map_err(failed)
}

/// Starts a thread on a node, or on a line of one of its revisions
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
/// * `target` - What the thread is on
/// * `body` - Its first comment's body, as markdown
/// * `review` - Whether it is written in the node's review, started for it if none is open
#[post("/app/thread")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::start_thread", skip_all, err(Debug))
)]
pub async fn start_thread(
    project: String,
    plan: String,
    id: String,
    target: Target,
    body: String,
    review: bool,
) -> Result<Commented, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let node = plan_name(project, plan)?
        .node(id)
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::server::service()
        .start_thread(
            &node,
            NewThread {
                target,
                body,
                by: Writer::User,
                review,
            },
            &caller().author(),
        )
        .await
        .map_err(failed)
}

/// Replies in a thread of a plan
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `thread` - The thread's number
/// * `body` - The reply's body, as markdown
/// * `review` - Whether it is written in the node's review, started for it if none is open
#[post("/app/reply")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::reply_to", skip_all, err(Debug))
)]
pub async fn reply_to(
    project: String,
    plan: String,
    thread: u32,
    body: String,
    review: bool,
) -> Result<Commented, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    crate::server::service()
        .reply(
            &name,
            thread,
            NewReply {
                body,
                by: Writer::User,
                review,
            },
            &caller().author(),
        )
        .await
        .map_err(failed)
}

/// Marks a thread open or resolved, over the version it was read at
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `thread` - The thread's number
/// * `state` - The state to mark it
/// * `read` - The version of the thread the mark was made against
#[post("/app/mark")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::mark_thread", skip_all, err(Debug))
)]
pub async fn mark_thread(
    project: String,
    plan: String,
    thread: u32,
    state: ThreadState,
    read: u64,
) -> Result<Marked, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    crate::server::service()
        .mark_thread(
            &name,
            thread,
            MarkThread { state, read },
            &caller().author(),
        )
        .await
        .map_err(failed)
}

/// A node as the editor shows it
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeText {
    /// The node's id
    pub id: String,
    /// Its spec, as frontmatter
    pub yaml: String,
    /// The version it was read at, which a save names
    pub version: u64,
    /// Each problem the plan has at this node, as check says it
    pub problems: Vec<String>,
}

/// What came of saving a node's YAML
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Saved {
    /// Written, at this new version
    Applied {
        /// The node's version now
        version: u64,
    },
    /// The node changed after the editor read it, so nothing was written
    Stale {
        /// The node as it is now, or `None` if it was removed
        now: Option<NodeText>,
    },
    /// The plan would have problems it hadn't, so nothing was written
    Refused {
        /// Each problem it would add, as check says it
        problems: Vec<String>,
    },
    /// The YAML isn't this node's spec, so nothing was written
    Invalid {
        /// What is wrong with it
        message: String,
    },
}

/// What came of setting a node's status
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StatusSet {
    /// Written, at this new version
    Applied {
        /// The node's version now
        version: u64,
    },
    /// The node was at that status already, so nothing was written
    Unchanged,
    /// The node is a group, whose status is its members', so nothing was written
    Group,
    /// The plan has no such node
    NotInPlan,
    /// The node changed between being read and being put back, so nothing was written
    Stale,
    /// The plan would have problems it hadn't, so nothing was written
    Refused {
        /// Each problem it would add, as check says it
        problems: Vec<String>,
    },
}

/// A node's YAML, at the version it is at, with the problems the plan has at it
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
#[get("/app/node?project&plan&id")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::node_text", skip_all, err(Debug))
)]
pub async fn node_text(
    project: String,
    plan: String,
    id: String,
) -> Result<NodeText, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    text_of(&name, &id)
        .await?
        .ok_or_else(|| ServerFnError::new(format!("`{name}/{id}` is not in its plan")))
}

/// Saves a node's YAML over the version the editor read, unless the node moved on since or the
/// plan would have a problem it hadn't
///
/// The YAML goes in as `reef node put` puts it: the node keeps its place and body, and members
/// listed inline go in as new nodes with it, all checked as one change.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node being edited, which the YAML must keep
/// * `yaml` - The node's spec, as frontmatter
/// * `read` - The version the editor read
#[post("/app/save")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::save_node", skip_all, err(Debug))
)]
pub async fn save_node(
    project: String,
    plan: String,
    id: String,
    yaml: String,
    read: u64,
) -> Result<Saved, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    // the YAML must be this node's spec
    let spec = match NodeSpec::from_yaml(&yaml) {
        Ok(spec) => spec,
        Err(error) => {
            return Ok(Saved::Invalid {
                message: error.message,
            });
        }
    };
    if spec.id != id {
        return Ok(Saved::Invalid {
            message: format!(
                "the YAML is of `{}`, not `{id}`: a node's id can't change here",
                spec.id
            ),
        });
    }
    // the node at the version read, its members lifted out, placed as the CLI places them
    let service = crate::server::service();
    let listing = service.list(&name).await.map_err(failed)?;
    let puts = puts_for(&listing, lift(spec), Some(read));
    // checked against the whole plan as one change
    match service
        .batch(&name, Puts::new(puts), &caller().author())
        .await
        .map_err(failed)?
    {
        Checked::Applied { versions } => Ok(Saved::Applied {
            version: versions.first().copied().unwrap_or(read),
        }),
        Checked::Stale(_) => Ok(Saved::Stale {
            now: text_of(&name, &id).await?,
        }),
        Checked::Refused(problems) => Ok(Saved::Refused {
            problems: problems.iter().map(ToString::to_string).collect(),
        }),
    }
}

/// Sets a node's status, putting it back over the version it was read at, as `reef status` does
///
/// A group's status is its members', so a group's is refused, and a status the node has already
/// writes nothing.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
/// * `status` - Where its work now stands
#[post("/app/status")]
#[cfg_attr(
    feature = "server",
    tracing::instrument(name = "calls::set_status", skip_all, err(Debug))
)]
pub async fn set_status(
    project: String,
    plan: String,
    id: String,
    status: Status,
) -> Result<StatusSet, ServerFnError> {
    // a name that breaks the naming rule is refused before the store is read
    let name = plan_name(project, plan)?;
    // the plan as it stands, since whether a node is a group is whether others name it
    let service = crate::server::service();
    let listing = service.list(&name).await.map_err(failed)?;
    let Some(stored) = listing.nodes.iter().find(|node| node.spec.id == id) else {
        return Ok(StatusSet::NotInPlan);
    };
    if listing
        .nodes
        .iter()
        .any(|member| member.spec.group.as_deref() == Some(id.as_str()))
    {
        return Ok(StatusSet::Group);
    }
    // to do is the default, which the canonical YAML leaves out
    let wanted = (status != Status::Todo).then_some(status);
    if stored.spec.status == wanted {
        return Ok(StatusSet::Unchanged);
    }
    // the node as read, with its new status
    let read = stored.version;
    let mut write = NodeWrite::from(stored.clone());
    write.spec.status = wanted;
    // put back over the version read, checked against the whole plan
    let put = NodePut::new(write, Some(read));
    match service
        .put(&name, vec![put], &caller().author())
        .await
        .map_err(failed)?
    {
        Checked::Applied { versions } => Ok(StatusSet::Applied {
            version: versions.first().copied().unwrap_or(read),
        }),
        Checked::Stale(_) => Ok(StatusSet::Stale),
        Checked::Refused(problems) => Ok(StatusSet::Refused {
            problems: problems.iter().map(ToString::to_string).collect(),
        }),
    }
}

/// A node as the editor shows it, if its plan has it
///
/// # Arguments
///
/// * `name` - The plan
/// * `id` - The node's id
#[cfg(feature = "server")]
async fn text_of(name: &PlanName, id: &str) -> Result<Option<NodeText>, ServerFnError> {
    // the node as stored, if it is
    let service = crate::server::service();
    let Some(stored) = service.get(name, id).await.map_err(failed)? else {
        return Ok(None);
    };
    // the problems check finds at this node, which a stored node's are named for
    let at = format!("{name}/{id}");
    let problems = service
        .check(name)
        .await
        .map_err(failed)?
        .into_iter()
        .filter(|problem| problem.source == at)
        .map(|problem| problem.message)
        .collect();
    Ok(Some(NodeText {
        id: id.to_string(),
        yaml: stored.spec.to_yaml(),
        version: stored.version,
        problems,
    }))
}

/// A plan's full name from the route's two parts
///
/// # Arguments
///
/// * `project` - The project's name
/// * `plan` - The plan's name within it
#[cfg(feature = "server")]
fn plan_name(project: String, plan: String) -> Result<PlanName, ServerFnError> {
    PlanName::new(project, plan).map_err(|error| ServerFnError::new(error.to_string()))
}

/// A service's error as a server function's, with its causes
///
/// # Arguments
///
/// * `error` - What went wrong
#[cfg(feature = "server")]
fn failed(error: anyhow::Error) -> ServerFnError {
    ServerFnError::new(format!("{error:#}"))
}
