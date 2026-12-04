//! reef's page commands: a plan's own markdown pages, or its project's (C169), listed, got, put
//! and removed through the JSON API
//!
//! ```text
//! reef page ls [--scope S]                  # list the pages, each at its version
//! reef page get <PATH> [--scope S]          # print a page's markdown, after the version it was read at
//! reef page put <PATH> [FILE] [--scope S]   # put a page's markdown, from FILE or standard input
//!   [--promote|--no-promote]                # and flag it to promote when its plan merges, or not
//! reef page rm <PATH> [--scope S]           # take a page out
//! reef page log <PATH> [--scope S]          # print a page's history, newest first
//! ```
//!
//! A page is named by its path, as a node's doc link names it: a plan's pages lie over its
//! project's, which lie over its repo's files, and a page hides what is under it at its path.
//!
//! - **Two scopes.** A page is kept with its plan, or with its project for every plan of it.
//!   `--scope plan|project` names one. Without it, `ls` and `get` read every page the plan sees,
//!   its own and its project's that its own don't hide, each of the project's marked, while
//!   `put`, `rm` and `log` take the plan's own.
//! - **The version rides in a comment.** `get` prints `<!-- version: N -->` on the line before
//!   the markdown, which markdown renders as nothing. `put` reads that first line back as the
//!   version its writer read, and leaves it out of the page, so a put made after another
//!   writer's is refused as stale. Markdown without it is a new page, and is refused as stale
//!   if the path is taken.
//! - **So does a project's page's scope.** `get` prints `<!-- scope: project -->` after the
//!   version, and `put` with no `--scope` puts the page back where it was read. Put with
//!   `--scope plan`, it is the plan's fork of the project's page, flagged to promote (C174).
//! - **A plan's page can be flagged to promote** when its plan merges, by `put --promote`, and
//!   `--no-promote` clears it. `ls` marks a flagged page `promote` (C174).
//! - **Its ties are stamped** (C187). Each `code:` link in a section's text, the text under its
//!   nearest heading, is resolved in the worktree as it is before the page is sent, and one that
//!   resolves to no one item refuses the put. Once the page is written, each section's ties are
//!   sent with its items' fingerprints and the commit HEAD is at; a section whose text is
//!   unchanged keeps the stamp it had. Outside a checkout the page is put unstamped.
//! - **Every edit is checked.** A page that a node's doc link names, or whose heading one
//!   names, can't be taken out or lose that heading while the link stands. A project's page is
//!   checked against every plan of the project, and its links to notes against the project's.
//!
//! An edit that is stale, or that would add a problem, writes nothing and fails with what was
//! wrong.

use reef_api::{
    ErrorCode, PageEdit, PageEdited, PageScope, PageWrite, PagesOf, Refusal, StoredPage,
    check_page_path,
};
use reef_model::PlanName;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::client::{Client, is_code};
use crate::git::Checkout;
use crate::tie;

/// What opens the comment `get` prints a page's version in
const VERSION_OPEN: &str = "<!-- version:";

/// What opens the comment `get` prints a project's page's scope in, after its version (C169)
const SCOPE_OPEN: &str = "<!-- scope:";

/// What closes either
const VERSION_CLOSE: &str = "-->";

/// Whose pages a page command picked (C169)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    /// Every page a plan sees: its own, then its project's that its own don't hide
    Under(PlanName),
    /// A plan's own alone
    Plan(PlanName),
    /// A project's own, which every plan of it sees under its own
    Project(String),
}

impl Picked {
    /// The one scope's pages a write or a history names: a plan's own for every page it sees
    pub fn of(&self) -> PagesOf<'_> {
        match self {
            Picked::Under(plan) | Picked::Plan(plan) => PagesOf::Plan(plan),
            Picked::Project(project) => PagesOf::Project(project),
        }
    }
}

/// The `--scope` a command with this scope takes, as a hint names it, empty for a plan's own
///
/// # Arguments
///
/// * `scope` - The page's scope
fn scope_flag(scope: PageScope) -> String {
    match scope {
        PageScope::Plan => String::new(),
        scope => format!(" --scope {scope}"),
    }
}

/// Lists pages by path, each at the version an edit of it names: every page a plan sees, each
/// of its project's marked, or one scope's alone
///
/// # Arguments
///
/// * `client` - The service's client
/// * `picked` - Whose pages to list
/// * `out` - Where to print them
pub async fn ls<W: Write>(client: &Client, picked: &Picked, out: &mut W) -> anyhow::Result<()> {
    // each page as it stands, with the scope it is kept in, and those flagged to promote
    let own = client.pages(picked.of()).await?;
    let flagged = own.promote;
    let mut listed: Vec<(StoredPage, PageScope)> = own
        .pages
        .into_iter()
        .map(|page| (page, picked.of().scope()))
        .collect();
    // and for every page a plan sees, its project's that its own don't hide, from a service that
    // keeps them
    if let Picked::Under(plan) = picked
        && let Some(project) = client.project_pages(&plan.project).await?
    {
        let hidden: Vec<String> = listed.iter().map(|(page, _)| page.path.clone()).collect();
        listed.extend(
            project
                .pages
                .into_iter()
                .filter(|page| !hidden.contains(&page.path))
                .map(|page| (page, PageScope::Project)),
        );
        listed.sort_by(|(a, _), (b, _)| a.path.cmp(&b.path));
    }
    if listed.is_empty() {
        writeln!(out, "{} keeps no pages", picked.of())?;
        return Ok(());
    }
    // a page marked with its scope where it isn't the one listed, and a flagged one so (C174)
    for (page, scope) in &listed {
        match (picked, scope) {
            (Picked::Under(_), PageScope::Project) => {
                writeln!(out, "{} (version {}, project)", page.path, page.version)?
            }
            _ if flagged.contains(&page.path) => {
                writeln!(out, "{} (version {}, promote)", page.path, page.version)?
            }
            _ => writeln!(out, "{} (version {})", page.path, page.version)?,
        }
    }
    Ok(())
}

/// Reads the page a command picked at a path: the plan's own, else for every page it sees its
/// project's, with the scope it is kept in
///
/// A page neither keeps fails with the plan's own error, which names it.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `picked` - Whose pages to read
/// * `path` - The page's path
async fn read(
    client: &Client,
    picked: &Picked,
    path: &str,
) -> anyhow::Result<(StoredPage, PageScope)> {
    match client.page(picked.of(), path).await {
        Ok(page) => Ok((page, picked.of().scope())),
        // a plan's page that isn't there may be its project's, which it sees
        Err(error) if is_code(&error, ErrorCode::NotFound) => {
            let Picked::Under(plan) = picked else {
                return Err(error);
            };
            match client.page(PagesOf::Project(&plan.project), path).await {
                Ok(page) => Ok((page, PageScope::Project)),
                // and a page neither keeps is the plan's to say
                Err(_) => Err(error),
            }
        }
        Err(error) => Err(error),
    }
}

/// Prints a page's markdown, after the version it was read at, and the scope it is kept in for
/// a project's page
///
/// # Arguments
///
/// * `client` - The service's client
/// * `picked` - Whose pages to read
/// * `path` - The page's path
/// * `out` - Where to print it
pub async fn get<W: Write>(
    client: &Client,
    picked: &Picked,
    path: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // the page as it stands, or the service's error naming it
    let (page, scope) = read(client, picked, path).await?;
    out.write_all(printed_in(&page, scope).as_bytes())?;
    Ok(())
}

/// The scope a put writes to: the one `--scope` names, else the one the page's scope line
/// names, else its plan's own
///
/// # Arguments
///
/// * `flag` - The scope `--scope` names, if it was given
/// * `text` - The markdown, as `get` printed it or as written by hand
///
/// # Examples
///
/// ```
/// use reef::page::put_scope;
/// use reef_api::PageScope;
///
/// let got = "<!-- version: 2 -->\n<!-- scope: project -->\n# K\n";
/// assert_eq!(put_scope(None, got).unwrap(), PageScope::Project);
/// assert_eq!(put_scope(None, "# K\n").unwrap(), PageScope::Plan);
/// assert_eq!(put_scope(Some(PageScope::Plan), got).unwrap(), PageScope::Plan);
/// ```
pub fn put_scope(flag: Option<PageScope>, text: &str) -> anyhow::Result<PageScope> {
    // the scope line comes after the version line, if either is there
    let (_, rest) = read_version(text)?;
    let (file, _) = read_scope(rest)?;
    match (flag, file) {
        // a project's page put in the plan is the plan's fork of it (C174)
        (Some(PageScope::Plan), Some(PageScope::Project)) => Ok(PageScope::Plan),
        // a flag and a page that disagree otherwise are a mistake, not a choice
        (Some(flag), Some(file)) if flag != file => anyhow::bail!(
            "`--scope {flag}` names another scope than the page's `{SCOPE_OPEN} {file} \
             {VERSION_CLOSE}` line: drop one of them"
        ),
        (flag, file) => Ok(flag.or(file).unwrap_or_default()),
    }
}

/// Whether a put forks a project's page into the plan: `--scope plan` over a page whose
/// `<!-- scope: -->` line says it was read from the project (C174)
///
/// # Arguments
///
/// * `flag` - The scope `--scope` names, if it was given
/// * `text` - The markdown, as `get` printed it or as written by hand
///
/// # Examples
///
/// ```
/// use reef::page::forks;
/// use reef_api::PageScope;
///
/// let got = "<!-- version: 2 -->\n<!-- scope: project -->\n# K\n";
/// assert!(forks(Some(PageScope::Plan), got).unwrap());
/// assert!(!forks(None, got).unwrap());
/// ```
pub fn forks(flag: Option<PageScope>, text: &str) -> anyhow::Result<bool> {
    let (_, rest) = read_version(text)?;
    let (file, _) = read_scope(rest)?;
    Ok(flag == Some(PageScope::Plan) && file == Some(PageScope::Project))
}

/// What a page's put writes: its path and markdown, whether it forks the project's page, and
/// how to set its flag to promote
#[derive(Debug, Clone, Copy)]
pub struct Put<'a> {
    /// The page's path
    pub path: &'a str,
    /// The markdown, after the version and scope lines `get` printed, if it was got
    pub text: &'a str,
    /// Whether it forks the project's page into the plan, flagged to promote (C174)
    pub fork: bool,
    /// Whether to flag the plan's page to promote when it merges, or clear its flag, or `None`
    /// to leave it as it is (C174)
    pub flag: Option<bool>,
}

/// Puts a page's markdown, unless it is stale or breaks the plan, or for a project's page the
/// project or any plan of it
///
/// A fork is the plan's own copy of a project's page `get` printed, flagged to promote, its
/// version line naming the project's version it was read at, and a flag set or cleared once the
/// page is written (C174).
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose pages to put it in
/// * `put` - The page, and whether it forks or flags it
/// * `cwd` - The working directory, which may be in a clone of a remote project's repo
/// * `out` - Where to print the page written, at its new version
pub async fn put<W: Write>(
    client: &Client,
    of: PagesOf<'_>,
    put: Put<'_>,
    cwd: &Path,
    out: &mut W,
) -> anyhow::Result<()> {
    let path = put.path;
    // a path no page can have is refused before anything is sent, and so is a project's page
    // flagged, since a project's pages are promoted to, never from
    check_page_path(path).map_err(|why| anyhow::anyhow!("{why}"))?;
    if put.flag.is_some() && matches!(of, PagesOf::Project(_)) {
        anyhow::bail!(
            "a project's page is promoted to, never from, so it has no flag to promote: flag a \
             plan's page"
        );
    }
    // the version its writer read, and the markdown without the lines that say it and its scope
    let (read, rest) = read_version(put.text)?;
    let (_, text) = read_scope(rest)?;
    // its ties, resolved here before anything is sent, so one that resolves to nothing refuses it
    let ties = tie::page_ties(cwd, path, text)?;
    let page = PageWrite::new(path, text);
    let edit = match (put.fork, read) {
        (true, Some(from)) => PageEdit::Fork { page, from },
        (true, None) => anyhow::bail!(
            "a fork of project page `{path}` names the version it was read at: put the markdown \
             `reef page get {path}` printed, its `{VERSION_OPEN} … {VERSION_CLOSE}` line kept"
        ),
        (false, read) => PageEdit::Put { page, read },
    };
    // checked against the whole plan, or every plan of the project
    let edited = client.edit_page(of, &edit).await?;
    let version = settled(edited, of, path, "put")?;
    match (put.fork, read) {
        (true, Some(from)) => writeln!(
            out,
            "forked page `{path}` from the project's version {from}, at version {}, flagged to \
             promote",
            version.unwrap_or_default()
        )?,
        _ => writeln!(
            out,
            "put page `{path}` at version {}{}",
            version.unwrap_or_default(),
            scope_said(of)
        )?,
    }
    // its ties stamped, once it is written
    if let Some(ties) = &ties {
        tie::put_page_ties(client, of, ties, out).await?;
    }
    // and its flag set or cleared, once it is written
    if let Some(promote) = put.flag {
        let flag = PageEdit::Flag {
            path: path.to_string(),
            promote,
        };
        let edited = client.edit_page(of, &flag).await?;
        settled(edited, of, path, "flag")?;
        match promote {
            true => writeln!(out, "flagged page `{path}` to promote when its plan merges")?,
            false => writeln!(out, "page `{path}` is flagged to promote no more")?,
        }
    }
    // a plan's page hides its project's at its path, which is worth knowing when there is one
    let project = match of {
        PagesOf::Plan(plan) => {
            let under = client.page(PagesOf::Project(&plan.project), path).await;
            if under.is_ok() {
                writeln!(
                    out,
                    "note: the page hides project `{}`'s page at its path, which `{plan}` read \
                     before",
                    plan.project
                )?;
            }
            plan.project.as_str()
        }
        PagesOf::Project(project) => project,
    };
    // and either hides the repo's file at its path, which is worth knowing when there is one
    let projects = client.projects().await?;
    let repo = match projects.into_iter().find(|found| found.name == project) {
        // a local project's repo is on this host
        Some(found) if found.remote.is_none() => Some(found.repo),
        // a remote project's is the clone of it here, if this is one
        Some(found) => clone_here(client, cwd, &found.name).await?,
        None => None,
    };
    if repo.is_some_and(|repo| repo.join(path).is_file()) {
        writeln!(
            out,
            "note: the page hides the file `{path}` in `{project}`'s repo, which its links led to"
        )?;
    }
    Ok(())
}

/// What a put's or a removal's line says after the page's path: nothing for a plan's own, and
/// whose it is for a project's
///
/// # Arguments
///
/// * `of` - Whose pages
fn scope_said(of: PagesOf<'_>) -> &'static str {
    match of {
        PagesOf::Plan(_) => "",
        PagesOf::Project(_) => " of the project",
    }
}

/// The root of the checkout a directory is in, if it is a clone of a remote project's repo
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The directory
/// * `project` - The remote project's name
async fn clone_here(client: &Client, cwd: &Path, project: &str) -> anyhow::Result<Option<PathBuf>> {
    // a directory in no checkout is no clone
    let Ok(checkout) = Checkout::open(cwd) else {
        return Ok(None);
    };
    // one whose remotes find the project is a clone of its repo
    let found = client.find_project(checkout.root()).await?;
    Ok(found
        .is_some_and(|found| found.name == project)
        .then(|| checkout.root().to_path_buf()))
}

/// Takes a page out of a plan, or out of its project, unless it has moved on or that breaks the
/// plan, or any plan of the project
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose pages to take it out of
/// * `path` - The page's path
/// * `out` - Where to print the page taken out
pub async fn rm<W: Write>(
    client: &Client,
    of: PagesOf<'_>,
    path: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // the page at the version it stands at, so one that moves on before the removal is kept
    let page = match client.page(of, path).await {
        Ok(page) => page,
        // a plan's page that isn't there may be the project's it reads, which a flag names
        Err(error) if is_code(&error, ErrorCode::NotFound) => {
            if let PagesOf::Plan(plan) = of
                && client
                    .page(PagesOf::Project(&plan.project), path)
                    .await
                    .is_ok()
            {
                anyhow::bail!(
                    "`{plan}` keeps no page `{path}` of its own: the one it reads is the \
                     project's, which `--scope project` names"
                );
            }
            return Err(error);
        }
        Err(error) => return Err(error),
    };
    let edit = PageEdit::Remove {
        path: path.to_string(),
        read: page.version,
    };
    // checked against the whole plan, or every plan of the project
    let edited = client.edit_page(of, &edit).await?;
    settled(edited, of, path, "removal")?;
    writeln!(out, "removed page `{path}`{}", scope_said(of))?;
    Ok(())
}

/// A plan's own page as `get` prints it: the version it was read at, as a comment, then its
/// markdown
///
/// # Arguments
///
/// * `page` - The page as it was read
///
/// # Examples
///
/// ```
/// use reef::page::printed;
/// use reef_api::StoredPage;
///
/// let page = StoredPage { path: "plan.md".into(), text: "# Plan\n".into(), version: 3 };
/// assert_eq!(printed(&page), "<!-- version: 3 -->\n# Plan\n");
/// ```
pub fn printed(page: &StoredPage) -> String {
    printed_in(page, PageScope::Plan)
}

/// A page as `get` prints it: the version it was read at, as a comment, then for a project's
/// page its scope, as another, then its markdown (C169)
///
/// # Arguments
///
/// * `page` - The page as it was read
/// * `scope` - Where it is kept
///
/// # Examples
///
/// ```
/// use reef::page::printed_in;
/// use reef_api::{PageScope, StoredPage};
///
/// let page = StoredPage { path: "k.md".into(), text: "# K\n".into(), version: 3 };
/// assert_eq!(
///     printed_in(&page, PageScope::Project),
///     "<!-- version: 3 -->\n<!-- scope: project -->\n# K\n"
/// );
/// ```
pub fn printed_in(page: &StoredPage, scope: PageScope) -> String {
    // the version first, as a comment markdown renders as nothing
    let mut printed = format!("{VERSION_OPEN} {} {VERSION_CLOSE}\n", page.version);
    // then a project's page's scope, so a put with no `--scope` puts it back there
    if scope != PageScope::Plan {
        printed.push_str(&format!("{SCOPE_OPEN} {scope} {VERSION_CLOSE}\n"));
    }
    // then the page as written
    printed.push_str(&page.text);
    printed
}

/// Reads the scope a page was got from, from the first line of the markdown after its version
/// line, and the markdown after it, or `None` and the whole markdown where that line isn't the
/// scope's (C169)
///
/// # Arguments
///
/// * `text` - The markdown after the version line, if it had one
///
/// # Examples
///
/// ```
/// use reef::page::read_scope;
/// use reef_api::PageScope;
///
/// assert_eq!(
///     read_scope("<!-- scope: project -->\n# K\n").unwrap(),
///     (Some(PageScope::Project), "# K\n")
/// );
/// assert_eq!(read_scope("# K\n").unwrap(), (None, "# K\n"));
/// ```
pub fn read_scope(text: &str) -> anyhow::Result<(Option<PageScope>, &str)> {
    // the first line, and the markdown after it
    let (first, rest) = match text.split_once('\n') {
        Some((first, rest)) => (first, rest),
        None => (text, ""),
    };
    // a first line that isn't the scope's comment is the page's own
    let Some(value) = first
        .trim()
        .strip_prefix(SCOPE_OPEN)
        .and_then(|value| value.strip_suffix(VERSION_CLOSE))
    else {
        return Ok((None, text));
    };
    // a scope reef keeps pages in
    let value = value.trim();
    let scope = PageScope::parse(value).ok_or_else(|| {
        anyhow::anyhow!("`{SCOPE_OPEN} … {VERSION_CLOSE}` takes `plan` or `project`, not `{value}`")
    })?;
    Ok((Some(scope), rest))
}

/// Reads the version a page was got at from its first line, and the markdown after it, or
/// `None` and the whole markdown for a new page
///
/// Only a first line that is the comment `get` prints is read, and left out of the page.
///
/// # Arguments
///
/// * `text` - The markdown, as `get` printed it or as written by hand
///
/// # Examples
///
/// ```
/// use reef::page::read_version;
///
/// assert_eq!(read_version("<!-- version: 3 -->\n# Plan\n").unwrap(), (Some(3), "# Plan\n"));
/// assert_eq!(read_version("# Plan\n").unwrap(), (None, "# Plan\n"));
/// ```
pub fn read_version(text: &str) -> anyhow::Result<(Option<u64>, &str)> {
    // the first line, and the markdown after it
    let (first, rest) = match text.split_once('\n') {
        Some((first, rest)) => (first, rest),
        None => (text, ""),
    };
    // a first line that isn't the version's comment is the page's own
    let Some(value) = first
        .trim()
        .strip_prefix(VERSION_OPEN)
        .and_then(|value| value.strip_suffix(VERSION_CLOSE))
    else {
        return Ok((None, text));
    };
    // the version is the number `get` printed
    let value = value.trim();
    let read: u64 = value.parse().map_err(|_| {
        anyhow::anyhow!(
            "`{VERSION_OPEN} … {VERSION_CLOSE}` takes the number `reef page get` printed, not \
             `{value}`"
        )
    })?;
    Ok((Some(read), rest))
}

/// The version an applied edit left its page at, or an error saying why it wrote nothing
///
/// # Arguments
///
/// * `edited` - What came of the edit
/// * `of` - Whose pages it was made to
/// * `path` - The page's path
/// * `action` - What the edit was, such as `put`, for the message
fn settled(
    edited: PageEdited,
    of: PagesOf<'_>,
    path: &str,
    action: &str,
) -> anyhow::Result<Option<u64>> {
    match edited {
        PageEdited::Applied { version } => Ok(version),
        // the page wasn't as its writer read it, and what reads it again
        PageEdited::Stale { refusal, .. } => {
            let flag = scope_flag(of.scope());
            let hint = match refusal {
                Refusal::Moved => format!("`reef page get {path}{flag}` prints it as it stands"),
                Refusal::Exists => format!(
                    "to change it, put what `reef page get {path}{flag}` prints, keeping its \
                     `{VERSION_OPEN} … {VERSION_CLOSE}` line"
                ),
                Refusal::Missing => format!(
                    "leave out the `{VERSION_OPEN} … {VERSION_CLOSE}` line to put it as new"
                ),
            };
            anyhow::bail!(
                "the {action} was refused, since page `{path}` of {of} is not as it was read: \
                 {refusal}: {hint}"
            )
        }
        // check's own messages, one a line
        PageEdited::Refused(problems) => {
            let lines: Vec<String> = problems
                .iter()
                .map(|problem| format!("  {problem}"))
                .collect();
            anyhow::bail!(
                "the {action} was refused, since it would add these problems to {of}:\n{}",
                lines.join("\n")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{forks, printed, printed_in, put_scope, read_scope, read_version, settled};
    use reef_api::{PageEdited, PageScope, PagesOf, Refusal, StoredPage};
    use reef_model::{Diagnostic, PlanName};

    /// What `get` prints, `put` reads back: the version, and the same markdown
    #[test]
    fn printed_page_reads_back() {
        // a page, its markdown opening with a comment of its own
        let page = StoredPage {
            path: "design/app.md".to_string(),
            text: "<!-- the app -->\n# The app\n\n## Rows\n".to_string(),
            version: 7,
        };
        let text = printed(&page);
        assert_eq!(read_version(&text).unwrap(), (Some(7), page.text.as_str()));
        // only the first line is read, so the page's own comment is kept as written
        assert_eq!(
            read_version(&page.text).unwrap(),
            (None, page.text.as_str())
        );
        // a page of one line, the version's, is empty
        assert_eq!(read_version("<!-- version: 2 -->").unwrap(), (Some(2), ""));
        // a version that isn't a number is refused, naming what it should be
        let error = read_version("<!-- version: two -->\n# A\n")
            .unwrap_err()
            .to_string();
        assert!(error.contains("not `two`"), "{error}");
    }

    /// A stale or refused edit fails saying what to do, and an applied one its version
    #[test]
    fn edits_settled_into_messages() {
        let plan = PlanName::new("reef", "central").unwrap();
        // an applied put says the version the page is now at
        let applied = PageEdited::Applied { version: Some(2) };
        assert_eq!(
            settled(applied, PagesOf::Plan(&plan), "a.md", "put").unwrap(),
            Some(2)
        );
        // a stale one says how to read the page again
        let stale = PageEdited::Stale {
            path: "a.md".to_string(),
            refusal: Refusal::Moved,
        };
        let error = settled(stale, PagesOf::Plan(&plan), "a.md", "put")
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "the put was refused, since page `a.md` of `reef/central` is not as it was read: it \
             changed since it was read: `reef page get a.md` prints it as it stands"
        );
        // and a refused one lists check's messages
        let refused = PageEdited::Refused(vec![Diagnostic {
            source: "reef/central/C1".to_string(),
            line: None,
            message: "doc `a.md` not found (looked for a.md)".to_string(),
        }]);
        let error = settled(refused, PagesOf::Plan(&plan), "a.md", "removal")
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(
                "the removal was refused, since it would add these problems to `reef/central`:\n  "
            ),
            "{error}"
        );
        assert!(
            error.ends_with("doc `a.md` not found (looked for a.md)"),
            "{error}"
        );
    }

    /// A project's page prints its scope after its version, and both read back (C169)
    #[test]
    fn a_project_page_prints_its_scope() {
        // a project's page, its markdown opening with a comment of its own
        let page = StoredPage {
            path: "design/k.md".to_string(),
            text: "<!-- the doc -->\n# K\n".to_string(),
            version: 4,
        };
        let text = printed_in(&page, PageScope::Project);
        assert_eq!(
            text,
            "<!-- version: 4 -->\n<!-- scope: project -->\n<!-- the doc -->\n# K\n"
        );
        // the version, then the scope, then the page as written, its own comment left alone
        let (read, rest) = read_version(&text).unwrap();
        assert_eq!(read, Some(4));
        let (scope, rest) = read_scope(rest).unwrap();
        assert_eq!(scope, Some(PageScope::Project));
        assert_eq!(rest, "<!-- the doc -->\n# K\n");
        // a plan's own page prints no scope, so a put of it stays the plan's
        assert_eq!(
            printed(&page),
            "<!-- version: 4 -->\n<!-- the doc -->\n# K\n"
        );
        assert_eq!(put_scope(None, &printed(&page)).unwrap(), PageScope::Plan);
        // the scope line puts a page back where it was got, and a flag that agrees is no matter
        assert_eq!(put_scope(None, &text).unwrap(), PageScope::Project);
        assert_eq!(
            put_scope(Some(PageScope::Project), &text).unwrap(),
            PageScope::Project
        );
        // while the plan's flag over the project's line is the plan's fork of the page (C174)
        assert_eq!(
            put_scope(Some(PageScope::Plan), &text).unwrap(),
            PageScope::Plan
        );
        assert!(forks(Some(PageScope::Plan), &text).unwrap());
        assert!(!forks(None, &text).unwrap());
        // a scope line alone names a new page's scope
        assert_eq!(
            put_scope(None, "<!-- scope: project -->\n# K\n").unwrap(),
            PageScope::Project
        );
        // and a scope reef keeps no pages in is refused
        let error = read_scope("<!-- scope: mine -->\n")
            .unwrap_err()
            .to_string();
        assert!(error.contains("not `mine`"), "{error}");
    }

    /// A project's page's refusal names the project, and its hint the flag (C169)
    #[test]
    fn a_project_pages_edits_settle_naming_the_project() {
        let stale = PageEdited::Stale {
            path: "k.md".to_string(),
            refusal: Refusal::Moved,
        };
        let error = settled(stale, PagesOf::Project("reef"), "k.md", "put")
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "the put was refused, since page `k.md` of project `reef` is not as it was read: it \
             changed since it was read: `reef page get k.md --scope project` prints it as it \
             stands"
        );
    }
}
