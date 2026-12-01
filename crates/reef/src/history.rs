//! `reef node log`, `reef page log` and `reef queue log`: who made each edit, what it changed and
//! when, newest first
//!
//! Each line is one write: the version it left its node or page at, when it was made, who made
//! it, and what it changed, such as `v5  2026-11-26 05:47:07 +0000  Claude, for ada: status
//! in-progress → done`. A write made before its server asked every caller to sign in names
//! nobody, so its line leaves who out, and a whole plan's write says so.
//!
//! A history is read a page of 200 entries at a time. A page with older entries kept ends by
//! naming the cursor onto them, which `--older` hands back; `--all` reads every page.
//!
//! `reef loop log` and `reef user log` print the acts on a project's loops and sessions, and on
//! reef's users, the same way, but with no version, since an act leaves none (C89).
//!
//! `reef plan log` prints a plan's writes (C140), each a line of when and who, then a line for
//! each node and page it wrote, saying what it changed of it as `reef node log` says it.

use reef_api::{ActivityPage, Author, HistoryPage, Logged, NotesOf, PagesOf, Wrote};
use reef_model::{NodeName, PlanName};
use std::future::Future;
use std::io::Write;

use crate::client::Client;
use crate::start::when;

/// Prints a page of a history, newest first, a line an entry, or says there is none, then the
/// cursor onto its older entries if any are kept
///
/// # Arguments
///
/// * `page` - The page, its entries newest first
/// * `none` - What to say of a history with no entry
/// * `out` - Where to print it
pub fn show<W: Write>(page: &HistoryPage, none: &str, out: &mut W) -> anyhow::Result<()> {
    // nothing kept is said plainly
    if page.edits.is_empty() {
        writeln!(out, "{none}")?;
    }
    for logged in &page.edits {
        writeln!(out, "{}", line(logged))?;
    }
    // and older entries, if any are kept, are a cursor away
    if let Some(older) = &page.older {
        writeln!(out, "older edits are kept: pass --older {older}")?;
    }
    Ok(())
}

/// Prints a page of acts, newest first, a line an act with no version, or says there is none,
/// then the cursor onto its older acts if any are kept
///
/// # Arguments
///
/// * `page` - The page, its acts newest first
/// * `none` - What to say of a log with no act
/// * `out` - Where to print it
pub fn show_acts<W: Write>(page: &HistoryPage, none: &str, out: &mut W) -> anyhow::Result<()> {
    // nothing kept is said plainly
    if page.edits.is_empty() {
        writeln!(out, "{none}")?;
    }
    for logged in &page.edits {
        // when, who if anyone is known, then what was done
        let mut line = when(logged.at);
        if let Some(who) = logged.author.describe() {
            line.push_str("  ");
            line.push_str(&who);
        }
        line.push_str(": ");
        line.push_str(&logged.describe());
        writeln!(out, "{line}")?;
    }
    // and older acts, if any are kept, are a cursor away
    if let Some(older) = &page.older {
        writeln!(out, "older acts are kept: pass --older {older}")?;
    }
    Ok(())
}

/// What a listing says of who did something, if anyone known did, such as `registered by ada`
///
/// # Arguments
///
/// * `done` - What was done, such as `registered`
/// * `author` - Who did it
///
/// # Examples
///
/// ```
/// use reef::history::by_whom;
/// use reef_api::{Author, Writer};
///
/// let ada = Author { user: Some("ada".to_string()), since: Some(1), by: Writer::Claude };
/// assert_eq!(by_whom("added", &ada).as_deref(), Some("added by Claude, for ada"));
/// assert_eq!(by_whom("added", &Author::default()), None);
/// ```
pub fn by_whom(done: &str, author: &Author) -> Option<String> {
    author.describe().map(|who| format!("{done} by {who}"))
}

/// One entry as a line: the version it left, when, who if known, and what it changed
///
/// # Arguments
///
/// * `logged` - The entry
fn line(logged: &Logged) -> String {
    // the version it left, if it left one, then when
    let version = logged
        .version
        .map_or_else(|| "-".to_string(), |version| format!("v{version}"));
    let mut line = format!("{version:<5} {}", when(logged.at));
    // who, if anyone is known
    if let Some(who) = logged.author.describe() {
        line.push_str("  ");
        line.push_str(&who);
    }
    // then what it changed, and whether it wrote the whole plan
    line.push_str(": ");
    line.push_str(&logged.describe());
    if logged.whole_plan {
        line.push_str(" (the whole plan written)");
    }
    line
}

/// A page of a log that is read a page at a time, newest first, which `--all` reads to its end
pub trait Paged {
    /// Takes the cursor onto the page older than this one, if older entries are kept
    fn take_older(&mut self) -> Option<String>;

    /// Takes in the page older than this one: its entries after these, and its cursor as this
    /// page's own
    ///
    /// # Arguments
    ///
    /// * `older` - The page older than this one
    fn extend(&mut self, older: Self);
}

impl Paged for HistoryPage {
    /// Takes the cursor onto the page older than this one, if older edits are kept
    fn take_older(&mut self) -> Option<String> {
        self.older.take()
    }

    /// Takes in the page older than this one: its edits after these, and its cursor
    ///
    /// # Arguments
    ///
    /// * `older` - The page older than this one
    fn extend(&mut self, older: Self) {
        self.edits.extend(older.edits);
        self.older = older.older;
    }
}

impl Paged for ActivityPage {
    /// Takes the cursor onto the page older than this one, if older writes are kept
    fn take_older(&mut self) -> Option<String> {
        self.older.take()
    }

    /// Takes in the page older than this one: its writes after these, and its cursor
    ///
    /// # Arguments
    ///
    /// * `older` - The page older than this one
    fn extend(&mut self, older: Self) {
        self.writes.extend(older.writes);
        self.older = older.older;
    }
}

/// Reads a log from the page asked for: that page alone, or it and every older one
///
/// # Arguments
///
/// * `older` - The cursor a page named, or `None` for the newest page
/// * `all` - Whether to read every page older than it too
/// * `read` - Reads one page, the one older than a cursor or the newest
pub async fn pages<P, F, Fut>(older: Option<&str>, all: bool, read: F) -> anyhow::Result<P>
where
    P: Paged,
    F: Fn(Option<String>) -> Fut,
    Fut: Future<Output = anyhow::Result<P>>,
{
    // the page asked for
    let mut page = read(older.map(str::to_string)).await?;
    // then, for all of it, each older page in turn until none is left
    while all && let Some(cursor) = page.take_older() {
        let next = read(Some(cursor)).await?;
        page.extend(next);
    }
    Ok(page)
}

/// Prints a page of a plan's writes, newest first: a line of when and who for each, then a line
/// for each node, page and note it wrote, or says there is none, then the cursor onto its older
/// writes if any are kept
///
/// # Arguments
///
/// * `page` - The page, its writes newest first
/// * `none` - What to say of a plan with no write kept
/// * `out` - Where to print it
pub fn show_writes<W: Write>(page: &ActivityPage, none: &str, out: &mut W) -> anyhow::Result<()> {
    // nothing kept is said plainly
    if page.writes.is_empty() {
        writeln!(out, "{none}")?;
    }
    for wrote in &page.writes {
        // when and who, then each node and page it wrote
        writeln!(out, "{}", write_line(wrote))?;
        for touched in &wrote.nodes {
            writeln!(out, "  {}", touched_line(&touched.name, touched))?;
        }
        for touched in &wrote.pages {
            let page = format!("page {}", touched.name);
            writeln!(out, "  {}", touched_line(&page, touched))?;
        }
        for touched in &wrote.notes {
            let note = format!("note {}", touched.name);
            writeln!(out, "  {}", touched_line(&note, touched))?;
        }
    }
    // and older writes, if any are kept, are a cursor away
    if let Some(older) = &page.older {
        writeln!(out, "older writes are kept: pass --older {older}")?;
    }
    Ok(())
}

/// A write's own line: when, who if known, and whether it wrote the whole plan
///
/// # Arguments
///
/// * `wrote` - The write
fn write_line(wrote: &Wrote) -> String {
    // when, then who, if anyone is known
    let mut line = when(wrote.at);
    if let Some(who) = wrote.author.describe() {
        line.push_str("  ");
        line.push_str(&who);
    }
    // and whether it wrote the whole plan
    if wrote.whole_plan {
        line.push_str(" (the whole plan written)");
    }
    line
}

/// A node's, a page's or a note's line under its write: its name, the version the write left it
/// at if it left one, and what it changed
///
/// # Arguments
///
/// * `name` - What to call it: a node's id, `page` and a page's path, or `note` and a note's
///   name
/// * `touched` - What the write changed of it
fn touched_line(name: &str, touched: &reef_api::Touched) -> String {
    // its name, then the version it was left at, if one was
    let mut line = name.to_string();
    if let Some(version) = touched.version {
        line.push_str(&format!(" v{version}"));
    }
    // then what it changed
    line.push_str(": ");
    line.push_str(&touched.describe());
    line
}

/// Prints a plan's writes, newest first, each with what it changed of each node and page
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan's full name
/// * `older` - The cursor a page named, to print the page older than it, or `None` for the newest
/// * `all` - Whether to print every page from there on
/// * `out` - Where to print it
pub async fn plan<W: Write>(
    client: &Client,
    plan: &PlanName,
    older: Option<&str>,
    all: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    let page = pages(older, all, |older| async move {
        client.plan_activity(plan, older.as_deref()).await
    })
    .await?;
    show_writes(&page, &format!("no write to `{plan}` is kept"), out)
}

/// Prints a node's history, newest first
///
/// # Arguments
///
/// * `client` - The service's client
/// * `node` - The node's full name
/// * `older` - The cursor a page named, to print the page older than it, or `None` for the newest
/// * `all` - Whether to print every page from there on
/// * `out` - Where to print it
pub async fn node<W: Write>(
    client: &Client,
    node: &NodeName,
    older: Option<&str>,
    all: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    let page = pages(older, all, |older| async move {
        client.node_history(node, older.as_deref()).await
    })
    .await?;
    show(&page, &format!("no edit of `{node}` is kept"), out)
}

/// Prints one of a plan's own pages' history, or of its project's, newest first (C169)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose pages
/// * `path` - The page's path
/// * `older` - The cursor a page named, to print the page older than it, or `None` for the newest
/// * `all` - Whether to print every page from there on
/// * `out` - Where to print it
pub async fn page<W: Write>(
    client: &Client,
    of: PagesOf<'_>,
    path: &str,
    older: Option<&str>,
    all: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    let page = pages(older, all, |older| async move {
        client.page_history(of, path, older.as_deref()).await
    })
    .await?;
    show(&page, &format!("no edit of page `{path}` is kept"), out)
}

/// Prints one of a plan's own notes' history, or of a project's or the user's own, newest first
/// (C167, C168)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose notes: a plan's own, a project's or the user's own (C168)
/// * `name` - The note's name
/// * `older` - The cursor a page named, to print the page older than it, or `None` for the newest
/// * `all` - Whether to print every page from there on
/// * `out` - Where to print it
pub async fn note<W: Write>(
    client: &Client,
    of: NotesOf<'_>,
    name: &str,
    older: Option<&str>,
    all: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    let page = pages(older, all, |older| async move {
        client.note_history(of, name, older.as_deref()).await
    })
    .await?;
    show(&page, &format!("no edit of note `{name}` is kept"), out)
}

/// Prints a plan's queue's history, or its project's whole queue's, newest first
///
/// # Arguments
///
/// * `client` - The service's client
/// * `project` - The project's name
/// * `plan` - The plan whose queue's history to print, or `None` for every plan's
/// * `older` - The cursor a page named, to print the page older than it, or `None` for the newest
/// * `all` - Whether to print every page from there on
/// * `out` - Where to print it
pub async fn queue<W: Write>(
    client: &Client,
    project: &str,
    plan: Option<&PlanName>,
    older: Option<&str>,
    all: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    // the plan's own history, else the project's, which spans every plan
    let page = pages(older, all, |older| async move {
        match plan {
            Some(plan) => client.plan_queue_history(plan, older.as_deref()).await,
            None => client.queue_history(project, older.as_deref()).await,
        }
    })
    .await?;
    let whose = plan.map_or_else(|| project.to_string(), ToString::to_string);
    show(&page, &format!("no edit of `{whose}`'s queue is kept"), out)
}

/// Prints a project's loops' and sessions' history, newest first
///
/// # Arguments
///
/// * `client` - The service's client
/// * `project` - The project's name
/// * `older` - The cursor a page named, to print the page older than it, or `None` for the newest
/// * `all` - Whether to print every page from there on
/// * `out` - Where to print it
pub async fn loops<W: Write>(
    client: &Client,
    project: &str,
    older: Option<&str>,
    all: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    let page = pages(older, all, |older| async move {
        client.loop_history(project, older.as_deref()).await
    })
    .await?;
    show_acts(
        &page,
        &format!("no act on `{project}`'s loops is kept"),
        out,
    )
}

/// Prints the log of acts on reef's users, newest first, which only an admin may read
///
/// # Arguments
///
/// * `client` - The service's client
/// * `older` - The cursor a page named, to print the page older than it, or `None` for the newest
/// * `all` - Whether to print every page from there on
/// * `out` - Where to print it
pub async fn users<W: Write>(
    client: &Client,
    older: Option<&str>,
    all: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    let page = pages(older, all, |older| async move {
        client.user_history(older.as_deref()).await
    })
    .await?;
    show_acts(&page, "no act on a user is kept", out)
}

#[cfg(test)]
mod tests {
    use super::{pages, show, show_acts, show_writes};
    use reef_api::{
        ActivityPage, Author, Edited, HistoryPage, Logged, Place, Touched, Writer, Wrote,
    };
    use reef_model::Status;

    /// Each entry is a line: its version, when, who if known, and what it changed
    #[test]
    fn entries_print_a_line_each() {
        let ada = Author {
            user: Some("ada".to_string()),
            since: Some(1),
            by: Writer::Claude,
        };
        let history = vec![
            Logged {
                at: 1_795_000_000_123,
                author: ada,
                version: Some(5),
                whole_plan: false,
                edits: vec![Edited::Status {
                    from: Some(Status::InProgress),
                    to: Some(Status::Done),
                }],
            },
            Logged {
                at: 0,
                author: Author::default(),
                version: None,
                whole_plan: true,
                edits: vec![Edited::Queued {
                    node: "reef/central/C50".parse().unwrap(),
                    at: Place::Top,
                }],
            },
        ];
        let page = HistoryPage {
            edits: history,
            older: None,
        };
        let mut out = Vec::new();
        show(&page, "none", &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "v5    2026-11-18 11:06:40 +0000  Claude, for ada: status in-progress → done\n\
             -     1970-01-01 00:00:00 +0000: queued reef/central/C50 at the top (the whole plan \
             written)\n"
        );
        // a page with older entries kept ends naming the cursor onto them
        let paged = HistoryPage {
            older: Some("00000000000000000001.00000000000000ab".to_string()),
            ..page
        };
        let mut out = Vec::new();
        show(&paged, "none", &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(
            out.ends_with(
                "older edits are kept: pass --older 00000000000000000001.00000000000000ab\n"
            ),
            "{out}"
        );
        // and a history with nothing kept says so
        let mut out = Vec::new();
        show(&HistoryPage::default(), "no edit of `C1` is kept", &mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "no edit of `C1` is kept\n");
    }

    /// An entry at a time, as numbers, for a history read in pages
    ///
    /// # Arguments
    ///
    /// * `at` - The entry's time, which names it
    fn entry(at: u64) -> Logged {
        Logged {
            at,
            author: Author::default(),
            version: None,
            whole_plan: false,
            edits: vec![Edited::Body],
        }
    }

    /// One page is read unless every page is asked for, which reads each older page in turn
    #[tokio::test]
    async fn every_page_is_read_only_when_asked() {
        // three pages, newest first, each naming the next by the time it starts at
        let read = |older: Option<String>| async move {
            let page = match older.as_deref() {
                None => HistoryPage {
                    edits: vec![entry(6), entry(5)],
                    older: Some("4".to_string()),
                },
                Some("4") => HistoryPage {
                    edits: vec![entry(4), entry(3)],
                    older: Some("2".to_string()),
                },
                Some("2") => HistoryPage {
                    edits: vec![entry(2)],
                    older: None,
                },
                Some(other) => anyhow::bail!("no page after {other}"),
            };
            Ok(page)
        };
        let times = |page: &HistoryPage| page.edits.iter().map(|e| e.at).collect::<Vec<_>>();
        // the newest page alone keeps its cursor
        let page = pages(None, false, read).await.unwrap();
        assert_eq!(
            (times(&page), page.older.as_deref()),
            (vec![6, 5], Some("4"))
        );
        // a cursor reads the page older than it
        let page = pages(Some("4"), false, read).await.unwrap();
        assert_eq!(
            (times(&page), page.older.as_deref()),
            (vec![4, 3], Some("2"))
        );
        // and all of it reads to the end, naming no cursor
        let page = pages(None, true, read).await.unwrap();
        assert_eq!((times(&page), page.older), (vec![6, 5, 4, 3, 2], None));
    }

    /// A plan's write is a line of when and who, then a line for each node, page and note it
    /// wrote, each at the version it left, then the cursor onto older writes
    #[test]
    fn writes_print_a_line_and_one_for_each_node_and_page() {
        let ada = Author {
            user: Some("ada".to_string()),
            since: Some(1),
            by: Writer::Claude,
        };
        // ada's write of two nodes and a page, then a whole-plan write by nobody whose node's
        // edit wasn't kept
        let page = ActivityPage {
            writes: vec![
                Wrote {
                    at: 1_795_000_000_123,
                    author: ada,
                    whole_plan: false,
                    nodes: vec![
                        Touched {
                            name: "C1".to_string(),
                            version: Some(5),
                            edits: vec![Edited::Status {
                                from: Some(Status::InProgress),
                                to: Some(Status::Done),
                            }],
                        },
                        Touched {
                            name: "C2".to_string(),
                            version: None,
                            edits: vec![Edited::Removed],
                        },
                    ],
                    pages: vec![Touched {
                        name: "design/a.md".to_string(),
                        version: Some(2),
                        edits: vec![Edited::Text],
                    }],
                    notes: vec![Touched {
                        name: "a-trap".to_string(),
                        version: Some(1),
                        edits: vec![Edited::Added],
                    }],
                    done: vec!["C1".to_string()],
                },
                Wrote {
                    at: 0,
                    whole_plan: true,
                    nodes: vec![Touched {
                        name: "C3".to_string(),
                        ..Touched::default()
                    }],
                    ..Wrote::default()
                },
            ],
            older: Some("cursor".to_string()),
        };
        let mut out = Vec::new();
        show_writes(&page, "none", &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "2026-11-18 11:06:40 +0000  Claude, for ada\n\
             \x20 C1 v5: status in-progress → done\n\
             \x20 C2: removed\n\
             \x20 page design/a.md v2: edited the text\n\
             \x20 note a-trap v1: added\n\
             1970-01-01 00:00:00 +0000 (the whole plan written)\n\
             \x20 C3: its edit wasn't kept\n\
             older writes are kept: pass --older cursor\n"
        );
        // and a plan with no write kept says so
        let mut out = Vec::new();
        show_writes(
            &ActivityPage::default(),
            "no write to `p` is kept",
            &mut out,
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "no write to `p` is kept\n");
    }

    /// An act is a line with no version: when, who if known, and what was done, then the cursor
    /// onto older acts
    #[test]
    fn acts_print_a_line_each() {
        let ada = Author {
            user: Some("ada".to_string()),
            since: Some(1),
            by: Writer::User,
        };
        let page = HistoryPage {
            edits: vec![Logged {
                at: 1_795_000_000_123,
                author: ada,
                version: None,
                whole_plan: false,
                edits: vec![Edited::User {
                    name: "bob".to_string(),
                    act: reef_api::UserAct::Added { admin: false },
                }],
            }],
            older: Some("cursor".to_string()),
        };
        let mut out = Vec::new();
        show_acts(&page, "none", &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "2026-11-18 11:06:40 +0000  ada: added bob\nolder acts are kept: pass --older cursor\n"
        );
    }
}
