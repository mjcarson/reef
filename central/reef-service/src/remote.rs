//! Git remotes: the URLs a project may be registered by, how two spellings of one repo match,
//! and the git commands that keep a clone of one branch of it
//!
//! A remote project's clone is bare, made by `git init --bare` and filled by the same fetch every
//! later fetch runs, so registering and fetching take one path. It keeps each fetched branch's
//! whole history, so a note is judged as on a local project (C185). The URL is passed to
//! each command rather than kept as the clone's `origin`, so the row the store keeps is the one
//! place it lives. Git runs with the service's own account and environment, so a private remote
//! is reached through that account's ssh keys or credential helpers, never a password in the
//! URL, which every caller of reef would see listed. Git never asks for one either: it has no
//! terminal, and is told not to prompt.
//!
//! A private remote over https can be given a personal access token of its own instead (C159), a
//! [`Credential`]. Git gets it as an `Authorization` header set through its environment, as
//! `actions/checkout` passes one, so no argument `ps` shows holds it, and with the account's own
//! credential helpers turned off, so none stands in for a wrong token. curl drops the header on a
//! redirect to another host, and git's trace redacts it. Only the commands that reach the remote
//! get it: [`default_branch`], [`heads`] and [`fetch`].
//!
//! This runs git through the CLI, as [`crate::repo`] does, so its transports and credentials are
//! git's own. It touches no shoal.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use gix::bstr::{BStr, ByteSlice};
use gix::url::Scheme;
use std::ffi::OsStr;
use std::net::IpAddr;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tracing::instrument;

use crate::repo::GIT_ENV;

/// How long one git command may run before it is stopped
const GIT_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// The longest URL a project may be registered by
const URL_MAX: usize = 2048;

/// The transports git may use for the service, leaving out `ext::` and every remote helper
const ALLOWED_PROTOCOLS: &str = "file:git:http:https:ssh";

/// The username a token is sent as unless another is named: GitHub takes it with classic and
/// fine-grained tokens, and GitLab doesn't check the username of a personal or project token
pub const DEFAULT_TOKEN_USER: &str = "x-access-token";

/// A personal access token git sends a remote, and the username it is sent as (C159)
///
/// Its `Debug` leaves the token out.
#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    /// The username it is sent as
    pub user: String,
    /// The token
    pub token: String,
}

impl std::fmt::Debug for Credential {
    /// Shows the username alone, never the token
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credential")
            .field("user", &self.user)
            .field("token", &"…")
            .finish()
    }
}

impl Credential {
    /// The header git sends it in: HTTP basic auth of its username and token
    fn header(&self) -> String {
        // basic auth is the two joined by a colon, as base64
        let pair = format!("{}:{}", self.user, self.token);
        format!("Authorization: Basic {}", BASE64.encode(pair))
    }

    /// The config git reads from its environment to send it: the account's credential helpers
    /// and extra headers cleared, then the header alone
    fn config(&self) -> [(&'static str, String); 3] {
        // an empty value resets each list, so nothing the account set is sent beside it
        [
            ("credential.helper", String::new()),
            ("http.extraHeader", String::new()),
            ("http.extraHeader", self.header()),
        ]
    }
}

/// Checks a URL a token may be sent to: https, or http to this host alone
///
/// A token sent over plain http to another host could be read on the way, and ssh, git and
/// file remotes take none.
///
/// # Arguments
///
/// * `url` - The remote's URL, already checked
///
/// # Examples
///
/// ```
/// use reef_service::remote::fits_token;
///
/// assert!(fits_token("https://github.com/reef/shop.git").is_ok());
/// assert!(fits_token("http://127.0.0.1:8080/shop.git").is_ok());
/// assert!(fits_token("http://example.com/shop.git").is_err());
/// assert!(fits_token("git@github.com:reef/shop.git").is_err());
/// ```
pub fn fits_token(url: &str) -> Result<(), BadRemote> {
    // read as git reads it
    let parsed = checked(url)?;
    match parsed.scheme {
        // https carries it encrypted to any host
        Scheme::Https => Ok(()),
        // plain http only to this host, as a forge beside the service is reached
        Scheme::Http if parsed.host().is_some_and(is_loopback) => Ok(()),
        Scheme::Http => Err(BadRemote(format!(
            "{} is plain http to another host, which a token would cross unencrypted: a token is              sent over https",
            redacted(&parsed)
        ))),
        _ => Err(BadRemote(format!(
            "{} is reached over {}, which takes no token: a token is sent over https",
            redacted(&parsed),
            parsed.scheme.as_str()
        ))),
    }
}

/// Whether a URL's host is this host's loopback: `localhost`, or a loopback address
///
/// # Arguments
///
/// * `host` - The host, as git reads it, an IPv6 address in brackets or not
fn is_loopback(host: &str) -> bool {
    // a name, or an address in either form
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || bare
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

/// A URL or branch a project can't be registered by, and why
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadRemote(pub String);

impl std::fmt::Display for BadRemote {
    /// Says what is wrong with the URL or branch, and what to give instead
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BadRemote {}

/// A git command against a remote, or a clone of one, that failed, and what git said
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchFailed(pub String);

impl std::fmt::Display for FetchFailed {
    /// Says what was being done, and what git said of it
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FetchFailed {}

/// Checks a URL a project may be registered by
///
/// It must be a file, git, ssh, http or https URL, or a form git reads as one (`user@host:path`,
/// or an absolute path), carrying no password, and no user at all over http(s), where a token is
/// often put in its place. A local path must be absolute, since the service's working directory
/// is no one's. Nothing in it may be read by git or ssh as an option.
///
/// # Arguments
///
/// * `url` - The URL as given
///
/// # Examples
///
/// ```
/// use reef_service::remote::checked;
///
/// assert!(checked("git@example.com:reef/reef.git").is_ok());
/// assert!(checked("https://ada:hunter2@example.com/reef.git").is_err());
/// assert!(checked("ext::sh -c touch% /tmp/pwned").is_err());
/// ```
pub fn checked(url: &str) -> Result<gix::Url, BadRemote> {
    // a URL no one would write, before git reads it
    if url.len() > URL_MAX {
        return Err(BadRemote(format!(
            "a remote's URL is at most {URL_MAX} bytes, and this one is {}",
            url.len()
        )));
    }
    if url.chars().any(char::is_control) {
        return Err(BadRemote(
            "a remote's URL can't hold control characters".to_string(),
        ));
    }
    // read as git reads it
    let parsed = gix::url::parse(BStr::new(url))
        .map_err(|error| BadRemote(format!("`{url}` is not a URL git can fetch: {error}")))?;
    // only the transports git runs itself, and none that runs a command here
    match &parsed.scheme {
        Scheme::File | Scheme::Git | Scheme::Ssh | Scheme::Http | Scheme::Https => {}
        other => {
            return Err(BadRemote(format!(
                "`{url}` fetches through `{}`, which reef doesn't run: use an https, ssh, git or \
                 file URL",
                other.as_str()
            )));
        }
    }
    // every caller of reef sees a project's URL, so it can't carry a secret
    if parsed.password().is_some() {
        return Err(BadRemote(format!(
            "{} carries a password, which every caller of reef would see: give the service's \
             account an ssh key or a credential helper instead",
            redacted(&parsed)
        )));
    }
    if matches!(parsed.scheme, Scheme::Http | Scheme::Https) && parsed.user().is_some() {
        return Err(BadRemote(format!(
            "{} names a user, where a token is often kept, and every caller of reef would see \
             it: give the service's account a credential helper instead",
            redacted(&parsed)
        )));
    }
    // a local path is the service's, and must name one place whatever its working directory
    if parsed.scheme == Scheme::File && !parsed.path.starts_with(b"/") {
        return Err(BadRemote(format!(
            "`{url}` is a relative path: name the repo by its absolute path on the service's host"
        )));
    }
    // nothing git hands to ssh, or to itself, may read as an option
    let path = parsed.path.strip_prefix(b"/").unwrap_or(&parsed.path);
    let host_unsafe = parsed.host().is_some() && parsed.host_argument_safe().is_none();
    if host_unsafe || path.starts_with(b"-") {
        return Err(BadRemote(format!(
            "`{url}` has a host or path that starts with `-`, which git would read as an option"
        )));
    }
    Ok(parsed)
}

/// A URL with its user and password left out, to name in a message
///
/// # Arguments
///
/// * `url` - The URL to name
fn redacted(url: &gix::Url) -> String {
    // the same URL, with nobody in it
    let mut url = url.clone();
    url.set_user(None);
    url.set_password(None);
    format!("`{}`", url.to_bstring())
}

/// The key every spelling of one repo's URL shares, or `None` for one git can't read
///
/// A repo on a host is its host and path, so its scheme, its user and its port are left out, and
/// so are a trailing `/` and `.git`: `git@host:o/r.git`, `ssh://git@host:22/o/r` and
/// `https://HOST/o/r/` are one repo. A local repo is its path, kept apart from any host's.
///
/// # Arguments
///
/// * `url` - The URL, as a project was registered by or a checkout fetches from
///
/// # Examples
///
/// ```
/// use reef_service::remote::key;
///
/// assert_eq!(key("git@example.com:reef/reef.git"), key("https://example.com/reef/reef"));
/// assert_ne!(key("https://example.com/reef/reef"), key("https://example.com/reef/shoal"));
/// ```
pub fn key(url: &str) -> Option<String> {
    // read as git reads it, its host already lowercased
    let parsed = gix::url::parse(BStr::new(url)).ok()?;
    let path = parsed.path.to_str_lossy();
    // a trailing slash, then `.git`, then a slash before it, are all one repo
    let path = path.trim_end_matches('/');
    let path = path
        .strip_suffix(".git")
        .unwrap_or(path)
        .trim_end_matches('/');
    match parsed.host() {
        // a repo on a host, however it is reached
        Some(host) => Some(format!("{host}/{}", path.trim_start_matches('/'))),
        // a repo on this host, by its path
        None => Some(format!("file:{path}")),
    }
}

/// The branch a remote's `HEAD` names, its default
///
/// # Arguments
///
/// * `url` - The remote's URL, already checked
/// * `credential` - The token to reach it with, or `None` for the service's own account's
#[instrument(name = "remote::default_branch", skip_all, err(Debug))]
pub async fn default_branch(url: &str, credential: Option<&Credential>) -> anyhow::Result<String> {
    // ask the remote what its HEAD points at
    let what = format!("asking {url} for its default branch");
    let args = ["ls-remote", "--symref", "--", url, "HEAD"];
    let said = git(None, args, credential, &what).await?;
    // a remote with no symbolic HEAD, such as an empty one, names none
    match symref(&said) {
        Some(branch) => Ok(branch),
        None => Err(BadRemote(format!(
            "{url} names no default branch: name the branch whose docs to read"
        ))
        .into()),
    }
}

/// The branches a remote has, by name, in the order git lists them
///
/// # Arguments
///
/// * `url` - The remote's URL, already checked
/// * `credential` - The token to reach it with, or `None` for the service's own account's
#[instrument(name = "remote::heads", skip_all, err(Debug))]
pub async fn heads(url: &str, credential: Option<&Credential>) -> anyhow::Result<Vec<String>> {
    // ask the remote for its branches alone
    let what = format!("asking {url} for its branches");
    let said = git(None, ["ls-remote", "--heads", "--", url], credential, &what).await?;
    Ok(heads_in(&said))
}

/// The branches a `git ls-remote --heads` names: a commit and `refs/heads/<branch>` a line
///
/// # Arguments
///
/// * `said` - What it printed
fn heads_in(said: &str) -> Vec<String> {
    said.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter_map(|(_, name)| name.strip_prefix("refs/heads/"))
        .map(str::to_string)
        .collect()
}

/// The branch a `git ls-remote --symref … HEAD` names, if it names one
///
/// # Arguments
///
/// * `said` - What it printed: `ref: refs/heads/<branch>\tHEAD`, then HEAD's commit
fn symref(said: &str) -> Option<String> {
    // the one line that says where HEAD points
    said.lines().find_map(|line| {
        let target = line.strip_prefix("ref: ")?.strip_suffix("\tHEAD")?;
        target.strip_prefix("refs/heads/").map(str::to_string)
    })
}

/// Checks that a branch's name is one git keeps
///
/// # Arguments
///
/// * `branch` - The branch's name, without `refs/heads/`
#[instrument(name = "remote::check_branch", skip_all, err(Debug))]
pub async fn check_branch(branch: &str) -> anyhow::Result<()> {
    // a name git would read as an option is no branch's
    if branch.is_empty() || branch.starts_with('-') {
        return Err(BadRemote(format!("`{branch}` is not a branch's name")).into());
    }
    // git judges the rest, by the full ref the branch would be
    let full = format!("refs/heads/{branch}");
    match git(
        None,
        ["check-ref-format", full.as_str()],
        None,
        "checking a branch",
    )
    .await
    {
        Ok(_) => Ok(()),
        Err(_) => Err(BadRemote(format!("`{branch}` is not a branch's name")).into()),
    }
}

/// The hash a remote's branch is named by, `sha1` or `sha256`, as `git init --object-format`
/// takes it
///
/// git can't fetch into a clone that hashes otherwise than its remote, so a clone is made with
/// its remote's format, read from the length of the commit `ls-remote` names.
///
/// # Arguments
///
/// * `url` - The remote's URL, already checked
/// * `branch` - The branch to read it from
/// * `credential` - The token to reach it with, or `None` for the service's own account's
#[instrument(name = "remote::object_format", skip_all, err(Debug))]
pub async fn object_format(
    url: &str,
    branch: &str,
    credential: Option<&Credential>,
) -> anyhow::Result<&'static str> {
    // the branch's own ref alone, so the line read is its commit
    let what = format!("asking {url} how it hashes");
    let full = format!("refs/heads/{branch}");
    let args = ["ls-remote", "--", url, full.as_str()];
    let said = git(None, args, credential, &what).await?;
    Ok(format_in(&said))
}

/// The object format of the first commit a `git ls-remote` prints, `sha1` if it prints none
///
/// # Arguments
///
/// * `said` - What it printed: a commit and a ref a line
fn format_in(said: &str) -> &'static str {
    // 64 hex digits are SHA-256's; anything else, or a branch not there yet, is git's default
    match said.lines().find_map(|line| line.split_once('\t')) {
        Some((commit, _)) if commit.len() == 64 => "sha256",
        _ => "sha1",
    }
}

/// Makes an empty bare repo for a clone, keeping no sample hooks
///
/// # Arguments
///
/// * `dir` - Where the clone goes: a directory that doesn't exist yet, or an empty one
/// * `branch` - The branch its `HEAD` names
/// * `format` - The hash it keeps objects by, its remote's, from [`object_format`]
#[instrument(name = "remote::make", skip_all, err(Debug))]
pub async fn make(dir: &Path, branch: &str, format: &str) -> anyhow::Result<()> {
    // an empty template, so the clone holds nothing git would run
    let initial = format!("--initial-branch={branch}");
    let hashed = format!("--object-format={format}");
    let args: [&OsStr; 7] = [
        "init".as_ref(),
        "--bare".as_ref(),
        "--quiet".as_ref(),
        "--template=".as_ref(),
        initial.as_ref(),
        hashed.as_ref(),
        dir.as_os_str(),
    ];
    git(
        None,
        args,
        None,
        &format!("making a clone at {}", dir.display()),
    )
    .await?;
    Ok(())
}

/// Fetches a branch into a clone with its whole history, following a force-push
///
/// A clone made shallow, as every clone was before C185, is deepened by it, so a walk back
/// from the branch's tip reaches the commits notes were written at.
///
/// # Arguments
///
/// * `clone` - The clone, made by [`make`]
/// * `url` - The remote's URL, already checked
/// * `branch` - The branch to fetch
/// * `credential` - The token to reach it with, or `None` for the service's own account's
#[instrument(name = "remote::fetch", skip_all, err(Debug))]
pub async fn fetch(
    clone: &Path,
    url: &str,
    branch: &str,
    credential: Option<&Credential>,
) -> anyhow::Result<()> {
    // the branch over its own ref, whatever it was before, with no hook run and no FETCH_HEAD
    let refspec = format!("+refs/heads/{branch}:refs/heads/{branch}");
    let mut args = vec![
        "-c",
        "core.hooksPath=/dev/null",
        "fetch",
        "--quiet",
        "--no-tags",
    ];
    // a shallow clone deepened, since git refuses to unshallow one that is whole already
    if is_shallow(clone).await? {
        args.push("--unshallow");
    }
    args.extend([
        "--update-head-ok",
        "--no-write-fetch-head",
        "--",
        url,
        refspec.as_str(),
    ]);
    git(
        Some(clone),
        args,
        credential,
        &format!("fetching `{branch}` from {url}"),
    )
    .await?;
    Ok(())
}

/// Whether a clone is shallow: filled by a depth-1 fetch before C185, and not deepened since
///
/// # Arguments
///
/// * `clone` - The clone
#[instrument(name = "remote::is_shallow", skip_all, err(Debug))]
pub async fn is_shallow(clone: &Path) -> anyhow::Result<bool> {
    // git says `true` of a repo with a shallow boundary, and `false` of a whole or empty one
    let args = ["rev-parse", "--is-shallow-repository"];
    let said = git(
        Some(clone),
        args,
        None,
        &format!("reading whether {} is shallow", clone.display()),
    )
    .await?;
    Ok(said.trim() == "true")
}

/// The commit a clone's branch is at
///
/// # Arguments
///
/// * `clone` - The clone
/// * `branch` - The branch
#[instrument(name = "remote::tip", skip_all, err(Debug))]
pub async fn tip(clone: &Path, branch: &str) -> anyhow::Result<String> {
    // the branch's commit, as its full hex id
    let rev = format!("refs/heads/{branch}^{{commit}}");
    let args = ["rev-parse", "--verify", "--end-of-options", rev.as_str()];
    let said = git(
        Some(clone),
        args,
        None,
        &format!("reading `{branch}` in its clone"),
    )
    .await?;
    Ok(said.trim().to_string())
}

/// Deletes a removed project's clone, refusing any directory that isn't a clone the clones'
/// directory holds, and answers whether one was there to delete (C79)
///
/// A clone is made as `<clones>/<name>.<ms>.git`, the clones' directory as its canonical path,
/// so a project's row naming anything else, such as a local repo, is never deleted.
///
/// # Arguments
///
/// * `clone` - The clone's directory, as its project's row names it
/// * `clones` - The directory the service makes clones in
#[instrument(name = "remote::remove_clone", skip_all, err(Debug))]
pub async fn remove_clone(clone: &Path, clones: &Path) -> anyhow::Result<bool> {
    // the clones' directory as a clone was made under it, and the clone as one of its own
    let clones = match tokio::fs::canonicalize(clones).await {
        Ok(clones) => clones,
        Err(error) => anyhow::bail!(
            "the clones' directory {} can't be read, so {} wasn't removed: {error}",
            clones.display(),
            clone.display()
        ),
    };
    let named = clone
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| name.ends_with(".git") && !name.starts_with('.'));
    anyhow::ensure!(
        clone.is_absolute() && clone.parent() == Some(clones.as_path()) && named,
        "{} isn't a clone in {}, so it wasn't removed",
        clone.display(),
        clones.display()
    );
    // a clone gone already, as a removal killed after deleting it leaves it, deletes nothing
    match tokio::fs::remove_dir_all(clone).await {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(anyhow::anyhow!(
            "the clone {} couldn't be removed: {error}",
            clone.display()
        )),
    }
}

/// Runs git with none of the variables that would point it at another repo, and no prompt
///
/// It is stopped after [`GIT_TIMEOUT`], and killed if its caller stops waiting.
///
/// # Arguments
///
/// * `dir` - The repo to run in, or `None` for a command that needs none
/// * `args` - Its arguments
/// * `credential` - The token to send the remote, through git's environment alone, if any
/// * `what` - What it does, for the message if it fails
async fn git<I, S>(
    dir: Option<&Path>,
    args: I,
    credential: Option<&Credential>,
    what: &str,
) -> Result<String, FetchFailed>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    // git as it would run, its token in its environment
    let mut git = command(dir, args, credential);
    // run it, but not forever
    let output = match tokio::time::timeout(GIT_TIMEOUT, git.output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(error)) => return Err(FetchFailed(format!("{what}: running git: {error}"))),
        Err(_) => {
            return Err(FetchFailed(format!(
                "{what}: git ran longer than {} s, so it was stopped",
                GIT_TIMEOUT.as_secs()
            )));
        }
    };
    // a failure says what git said of it
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(FetchFailed(format!("{what}: {}", said.trim())));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| FetchFailed(format!("{what}: git printed text that isn't utf-8")))
}

/// The git command [`git`] runs: in the repo named, with no variable that would point it at
/// another, no prompt, only the transports git runs itself, and a token in its environment
///
/// # Arguments
///
/// * `dir` - The repo to run in, or `None` for a command that needs none
/// * `args` - Its arguments
/// * `credential` - The token to send the remote, if any
fn command<I, S>(dir: Option<&Path>, args: I, credential: Option<&Credential>) -> Command
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    // git in the repo named, or none, from its arguments alone
    let mut git = Command::new("git");
    if let Some(dir) = dir {
        git.arg("-C").arg(dir);
    }
    git.args(args);
    for var in GIT_ENV {
        git.env_remove(var);
    }
    // no terminal to ask on, no helper that asks, and only the transports git runs itself
    git.env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_ALLOW_PROTOCOL", ALLOWED_PROTOCOLS)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // a token as config from the environment, which no argument holds, so `ps` never shows it
    if let Some(credential) = credential {
        let config = credential.config();
        git.env("GIT_CONFIG_COUNT", config.len().to_string());
        for (index, (key, value)) in config.into_iter().enumerate() {
            git.env(format!("GIT_CONFIG_KEY_{index}"), key)
                .env(format!("GIT_CONFIG_VALUE_{index}"), value);
        }
    }
    git
}

#[cfg(test)]
mod tests {
    use super::{Credential, FetchFailed, checked, command, fits_token, key, symref};
    use std::ffi::OsStr;

    /// A token that a test can look for in anything said of it
    const TOKEN: &str = "glpat-hunter2-secret";

    /// The variables a command sets, by name, its removals left out
    ///
    /// # Arguments
    ///
    /// * `git` - The command
    fn envs(git: &tokio::process::Command) -> Vec<(String, String)> {
        git.as_std()
            .get_envs()
            .filter_map(|(key, value)| Some((key, value?)))
            .map(|(key, value)| {
                (
                    key.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect()
    }

    /// Git gets a token through its environment alone, as a basic auth header with the
    /// account's helpers cleared, and a command without one sets none of it
    #[test]
    fn a_token_goes_to_git_through_its_environment_alone() {
        // a fetch with a token
        let credential = Credential {
            user: "x-access-token".to_string(),
            token: TOKEN.to_string(),
        };
        let args = ["ls-remote", "--heads", "--", "https://example.com/shop.git"];
        let git = command(None, args, Some(&credential));
        // its arguments are as they were, with no token in any
        let argv: Vec<&OsStr> = git.as_std().get_args().collect();
        assert_eq!(argv, args.map(OsStr::new));
        // its environment clears the helpers and extra headers, then sends the header
        let set = envs(&git);
        let get = |key: &str| {
            set.iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(get("GIT_CONFIG_COUNT"), Some("3"));
        assert_eq!(get("GIT_CONFIG_KEY_0"), Some("credential.helper"));
        assert_eq!(get("GIT_CONFIG_VALUE_0"), Some(""));
        assert_eq!(get("GIT_CONFIG_KEY_1"), Some("http.extraHeader"));
        assert_eq!(get("GIT_CONFIG_VALUE_1"), Some(""));
        assert_eq!(get("GIT_CONFIG_KEY_2"), Some("http.extraHeader"));
        // basic auth of `x-access-token:<token>`, as base64
        assert_eq!(
            get("GIT_CONFIG_VALUE_2"),
            Some("Authorization: Basic eC1hY2Nlc3MtdG9rZW46Z2xwYXQtaHVudGVyMi1zZWNyZXQ=")
        );
        // and still no prompt, and only the transports git runs itself
        assert_eq!(get("GIT_TERMINAL_PROMPT"), Some("0"));
        assert!(get("GIT_ALLOW_PROTOCOL").is_some());
        // a command without one sets no config at all
        let bare = envs(&command(None, args, None));
        assert!(
            bare.iter().all(|(name, _)| !name.starts_with("GIT_CONFIG")),
            "{bare:?}"
        );
        // and a credential's Debug shows its user alone
        let shown = format!("{credential:?}");
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(shown.contains("x-access-token"), "{shown}");
    }

    /// A token is sent over https, or plain http to this host alone, and no other remote
    /// takes one
    #[test]
    fn a_token_is_refused_for_ssh_file_and_plain_http_to_another_host() {
        // https anywhere, and http to this host by any name for it
        for url in [
            "https://github.com/reef/shop.git",
            "https://gitlab.example:8443/reef/shop",
            "http://127.0.0.1:9418/shop.git",
            "http://127.1.2.3/shop.git",
            "http://localhost:8080/shop.git",
            "http://[::1]:8080/shop.git",
        ] {
            assert!(fits_token(url).is_ok(), "{url} was refused");
        }
        // plain http elsewhere, ssh in either form, git and a path on the host
        for url in [
            "http://example.com/shop.git",
            "http://10.0.0.5/shop.git",
            "ssh://git@github.com/reef/shop.git",
            "git@github.com:reef/shop.git",
            "git://example.com/shop.git",
            "file:///srv/shop.git",
            "/srv/shop.git",
        ] {
            let error = fits_token(url).expect_err(url).to_string();
            assert!(error.contains("https"), "{url}: {error}");
        }
        // and a URL git couldn't fetch at all is refused as it always was
        assert!(fits_token("ext::sh -c touch% /tmp/pwned").is_err());
    }

    /// A remote that refuses a token says what git said, which never holds the token
    #[tokio::test]
    async fn no_failed_fetch_says_its_token() {
        // a loopback port nothing answers on, asked with a token
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("its address").port();
        drop(listener);
        let url = format!("http://127.0.0.1:{port}/shop.git");
        let credential = Credential {
            user: "x-access-token".to_string(),
            token: TOKEN.to_string(),
        };
        let failed = super::heads(&url, Some(&credential))
            .await
            .expect_err("nothing answers there");
        // it failed as a fetch, saying where, and nothing of the token or its header
        let said = format!("{failed:#} {failed:?}");
        assert!(failed.downcast_ref::<FetchFailed>().is_some(), "{said}");
        assert!(said.contains(&url), "{said}");
        assert!(!said.contains("hunter2"), "{said}");
        assert!(!said.contains("Basic"), "{said}");
    }

    /// Every spelling of one repo's URL shares a key, and different repos don't
    #[test]
    fn urls_of_one_repo_share_a_key() {
        // scp-like, ssh with a user and port, and https with a trailing slash or `.git`
        let one = [
            "git@example.com:reef/reef.git",
            "ssh://git@example.com:22/reef/reef",
            "https://EXAMPLE.com/reef/reef/",
            "https://example.com/reef/reef.git",
            "http://example.com:8080/reef/reef.git/",
            "git://example.com/reef/reef",
        ];
        let first = key(one[0]).expect("a key");
        assert_eq!(first, "example.com/reef/reef");
        for url in one {
            assert_eq!(key(url).as_deref(), Some(first.as_str()), "{url}");
        }
        // a local repo is its path, by any spelling, and never a host's
        assert_eq!(key("/srv/reef.git"), key("file:///srv/reef"));
        assert_eq!(key("/srv/reef.git").as_deref(), Some("file:/srv/reef"));
        assert_ne!(key("/srv/reef"), key("https://srv/reef"));
        // another repo on the same host, or another host, is another key
        assert_ne!(key("https://example.com/reef/shoal"), Some(first.clone()));
        assert_ne!(key("https://example.org/reef/reef"), Some(first));
        // a path's case is the repo's own
        assert_ne!(
            key("https://example.com/Reef/reef"),
            key("https://example.com/reef/reef")
        );
    }

    /// A URL that would leak a secret, run a command or be read as an option is refused
    #[test]
    fn urls_that_leak_or_run_commands_are_refused() {
        // each transport git runs itself, and the forms it reads as them
        for url in [
            "https://example.com/reef.git",
            "http://example.com/reef.git",
            "ssh://git@example.com/reef.git",
            "git@example.com:reef/reef.git",
            "git://example.com/reef.git",
            "file:///srv/reef.git",
            "/srv/reef.git",
        ] {
            assert!(checked(url).is_ok(), "{url} was refused");
        }
        // a password anywhere, or any user over http(s), where a token is often put
        for url in [
            "https://ada:hunter2@example.com/reef.git",
            "https://ghp_token@example.com/reef.git",
            "ssh://git:hunter2@example.com/reef.git",
        ] {
            let error = checked(url).expect_err(url).to_string();
            assert!(
                !error.contains("hunter2") && !error.contains("ghp_token"),
                "{error}"
            );
        }
        // a transport that runs a command, or a remote helper
        assert!(checked("ext::sh -c touch% /tmp/pwned").is_err());
        assert!(checked("fd::17").is_err());
        assert!(checked("persistent-https://example.com/reef").is_err());
        // a relative path, and anything git or ssh would read as an option
        assert!(checked("../reef").is_err());
        assert!(checked("ssh://-oProxyCommand=touch/reef").is_err());
        assert!(checked("example.com:-reef").is_err());
        // control characters, and a URL too long to be one
        assert!(checked("https://example.com/reef\n.git").is_err());
        let long = format!("https://example.com/{}", "r".repeat(3000));
        assert!(checked(&long).is_err());
    }

    /// A remote's branches are read from the refs `ls-remote --heads` prints
    #[test]
    fn heads_are_read_from_ls_remote() {
        // two branches, one with a slash in its name
        let said = "0123\trefs/heads/main\n4567\trefs/heads/feature/x\n";
        assert_eq!(super::heads_in(said), ["main", "feature/x"]);
        assert!(super::heads_in("").is_empty());
    }

    /// The default branch is read from the symbolic ref `ls-remote` prints, if it prints one
    #[test]
    fn default_branch_is_read_from_ls_remote() {
        // a remote whose HEAD names a branch
        let said = "ref: refs/heads/trunk\tHEAD\n6376987ff439ffc7ac19bb8c1cf7bcd908f5f522\tHEAD\n";
        assert_eq!(symref(said).as_deref(), Some("trunk"));
        // one that names a commit alone, or nothing, names no branch
        assert_eq!(
            symref("6376987ff439ffc7ac19bb8c1cf7bcd908f5f522\tHEAD\n"),
            None
        );
        assert_eq!(symref(""), None);
    }

    /// A remote's object format is read from the length of the commit `ls-remote` prints
    #[test]
    fn object_format_is_read_from_ls_remote() {
        // SHA-1's 40 hex digits and SHA-256's 64
        let sha1 = "6376987ff439ffc7ac19bb8c1cf7bcd908f5f522\trefs/heads/main\n";
        assert_eq!(super::format_in(sha1), "sha1");
        let sha256 = format!("{}\trefs/heads/main\n", "3987b43b".repeat(8));
        assert_eq!(super::format_in(&sha256), "sha256");
        // a branch that isn't there yet is git's default
        assert_eq!(super::format_in(""), "sha1");
    }

    /// A remote that hashes with SHA-256 clones as one with SHA-1 does, the clone hashing as
    /// its remote does, since git can't fetch between the two
    #[tokio::test]
    async fn a_sha256_remote_clones() -> anyhow::Result<()> {
        // a SHA-256 repo with a commit, and a SHA-1 one beside it, as remotes
        let root = std::env::temp_dir().join(format!("reef-sha256-clone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        let root = std::fs::canonicalize(&root)?;
        for format in ["sha1", "sha256"] {
            let remote = root.join(format!("{format}.repo"));
            let run = |args: &[&str]| {
                let status = std::process::Command::new("git")
                    .arg("-C")
                    .arg(&remote)
                    .args(["-c", "user.name=reef", "-c", "user.email=reef@example.com"])
                    .args(args)
                    .stdout(std::process::Stdio::null())
                    .status()
                    .expect("git runs");
                assert!(status.success(), "git {args:?}");
            };
            std::fs::create_dir_all(&remote)?;
            let hashed = format!("--object-format={format}");
            run(&["init", "--quiet", "--initial-branch=main", &hashed]);
            std::fs::write(remote.join("README.md"), "# shop\n")?;
            run(&["add", "README.md"]);
            run(&["commit", "--quiet", "-m", "first"]);
            // its format read from it, and a clone made with it fetches its branch's commit
            let url = format!("file://{}", remote.display());
            let read = super::object_format(&url, "main", None).await?;
            assert_eq!(read, format);
            let clone = root.join(format!("{format}.clone.git"));
            super::make(&clone, "main", read).await?;
            super::fetch(&clone, &url, "main", None).await?;
            let tip = super::tip(&clone, "main").await?;
            assert_eq!(tip.len(), if format == "sha256" { 64 } else { 40 });
            // and gix reads the clone, as the service reads every clone
            let repo = gix::open_opts(&clone, gix::open::Options::isolated())?;
            assert_eq!(repo.head_id()?.to_string(), tip);
        }
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    /// Only a clone the clones' directory holds is removed: never a directory beside it, above
    /// it or anywhere else
    #[tokio::test]
    async fn only_a_clone_in_the_clones_directory_is_removed() -> anyhow::Result<()> {
        // a clones' directory of this run's own, with a clone in it and a repo beside it
        let root = std::env::temp_dir().join(format!("reef-remove-clone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        let root = std::fs::canonicalize(&root)?;
        let clones = root.join("clones");
        let clone = clones.join("shop.17.git");
        let repo = root.join("shop");
        std::fs::create_dir_all(clone.join("objects"))?;
        std::fs::create_dir_all(&repo)?;
        // a local repo, the clones' directory itself and a path that climbs out are refused
        assert!(super::remove_clone(&repo, &clones).await.is_err());
        assert!(super::remove_clone(&clones, &clones).await.is_err());
        let climbs = clones.join("..").join("shop");
        assert!(super::remove_clone(&climbs, &clones).await.is_err());
        let relative = std::path::Path::new("clones/shop.17.git");
        assert!(super::remove_clone(relative, &clones).await.is_err());
        assert!(repo.is_dir() && clones.is_dir());
        // the clone goes, and removing it again finds none
        assert!(super::remove_clone(&clone, &clones).await?);
        assert!(!clone.exists());
        assert!(!super::remove_clone(&clone, &clones).await?);
        // and nothing beside it went with it
        assert!(repo.is_dir() && clones.is_dir());
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }
}
