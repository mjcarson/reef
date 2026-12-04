//! reef's note commands: notes listed, got, put, removed and their history read through the
//! JSON API, a plan's (C167), its project's or the user's own (C168)
//!
//! ```text
//! reef note ls [--type T] [--scope S]   # list notes under their types, each with its description
//! reef note get <NAME> [--scope S]      # print a note as a file, after the version it was read at
//! reef note put [FILE] [--scope S]      # put a note, from FILE or standard input
//! reef note rm <NAME> [--scope S]       # take a note out
//! reef note confirm <NAME> [--scope S]  # say a note still holds, stamping it at this checkout
//! reef note log <NAME> [--scope S]      # print a note's history, newest first
//! reef note import <DIR> [--apply]      # bring Claude Code's memories in (C176, `memories`)
//! ```
//!
//! A note is one fact a session or a user wants the next to know: its keys as frontmatter, and
//! its body after them.
//!
//! - **Three scopes.** A note is kept with its plan, with its project for every plan of it, or
//!   with its user alone, under every plan of every project. `--scope plan|project|mine` names
//!   one. Without it, `ls` and `get` read every note the plan reads, the nearest of each name,
//!   each wider one marked with its scope, while `put`, `rm` and `log` take the plan's own.
//! - **The version rides in a comment.** `get` prints `# version: N` as the frontmatter's first
//!   line, which YAML reads as nothing. `put` reads it back as the version its writer read, so a
//!   put made after another writer's is refused as stale. A note without it is a new note, and is
//!   refused as stale if its name is taken.
//! - **So does a wider note's scope.** `get` prints `# scope: project` or `# scope: mine` after
//!   the version, and `put` with no `--scope` puts the note back where it was read.
//! - **Each put of a note linking a repo path is stamped** (C177). It keeps the commit its
//!   writer's checkout was at, and each repo path it links as that worktree had it, so the service
//!   can flag a note whose paths changed or went since as one that may be stale. `put` stamps it
//!   anew from the directory it runs in, whatever `written` its text says, and `confirm` puts a
//!   note back as it stands, stamped, to say it still holds. `ls` and `get` say which paths
//!   changed. A note linking no repo path keeps no stamp, since nothing can make it stale.
//! - **So is each of its `code:` links** (C187): resolved in the worktree as it is, and stamped
//!   with its item's name, kind and fingerprints. One that resolves to no one item refuses the
//!   put, naming the closest items, before anything is sent.
//! - **Every edit is checked.** A plan's note's links must lead to nodes, pages, headings and
//!   notes the plan reads, and a note a node's or a page's text links can't be taken out. A
//!   project's or a user's note's links to notes must name another of its scope.
//!
//! An edit that is stale, or that would add a problem, writes nothing and fails with what was
//! wrong.

use anyhow::Context;
use reef_api::{NoteEdit, NoteEdited, NoteListing, NoteScope, NotesOf, Refusal, StoredNote};
use reef_model::{
    FlaggedTie, NOTE_TYPES, NoteSpec, NoteType, NoteWritten, PlanName, StaleLink, check_note_name,
    parse_note_file,
};
use std::io::Write;
use std::path::Path;

use crate::client::Client;
use crate::git::Checkout;
use crate::node::read_version;
use crate::tie;

/// The comment `get` prints a note's version in, inside its frontmatter
const VERSION_LINE: &str = "# version:";

/// The comment `get` prints a wider note's scope in, after its version (C168)
const SCOPE_LINE: &str = "# scope:";

/// The comment `get` prints each repo path a note links that changed or went since it was
/// written in, after its version and scope (C177)
const STALE_LINE: &str = "# stale:";

/// Which notes a read names: every note a plan reads, or one scope's alone (C168)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose<'a> {
    /// Every note the plan reads, its own, its project's and the user's, the nearest of each
    /// name
    Under(&'a PlanName),
    /// One scope's alone: a plan's own, a project's or the user's own
    Only(NotesOf<'a>),
}

impl<'a> Whose<'a> {
    /// The notes a route answers with, which a read of a plan's own alone filters
    fn route(&self) -> NotesOf<'a> {
        match self {
            Whose::Under(plan) => NotesOf::Plan(plan),
            Whose::Only(of) => *of,
        }
    }

    /// Whether a note the route answered with is one this read names
    ///
    /// # Arguments
    ///
    /// * `stored` - The note the route answered with
    fn names(&self, stored: &StoredNote) -> bool {
        match self {
            // every note a plan reads, or the one scope a wider route answers with alone
            Whose::Under(_) | Whose::Only(NotesOf::Project(_) | NotesOf::Mine) => true,
            // while a plan's route answers with its project's and the user's too
            Whose::Only(NotesOf::Plan(_)) => stored.scope == NoteScope::Plan,
        }
    }

    /// Who keeps the notes, as a listing with none says so
    fn keeps(&self) -> &'static str {
        match self {
            Whose::Under(_) | Whose::Only(NotesOf::Plan(_)) => "the plan keeps",
            Whose::Only(NotesOf::Project(_)) => "the project keeps",
            Whose::Only(NotesOf::Mine) => "you keep",
        }
    }
}

/// Whose notes a command picked, owned, so a read or a write borrows from it (C168)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    /// Every note a plan reads, its own, its project's and the user's
    Under(PlanName),
    /// A plan's own alone
    Plan(PlanName),
    /// A project's, which every plan of it reads
    Project(String),
    /// The user's own
    Mine,
}

impl Picked {
    /// The notes a read names
    pub fn whose(&self) -> Whose<'_> {
        match self {
            Picked::Under(plan) => Whose::Under(plan),
            other => Whose::Only(other.of()),
        }
    }

    /// The one scope's notes a write or a history names: a plan's own for every note it reads
    pub fn of(&self) -> NotesOf<'_> {
        match self {
            Picked::Under(plan) | Picked::Plan(plan) => NotesOf::Plan(plan),
            Picked::Project(project) => NotesOf::Project(project),
            Picked::Mine => NotesOf::Mine,
        }
    }
}

/// The `--scope` a command with this scope takes, as a hint names it, empty for a plan's own
///
/// # Arguments
///
/// * `scope` - The note's scope
fn scope_flag(scope: NoteScope) -> String {
    match scope {
        NoteScope::Plan => String::new(),
        scope => format!(" --scope {scope}"),
    }
}

/// Lists notes under their types, in the order the reference lists the types, each by name with
/// its description, and a wider one with its scope
///
/// # Arguments
///
/// * `client` - The service's client
/// * `whose` - Which notes to list
/// * `only` - The one type to list, or `None` for every type
/// * `out` - Where to print them
pub async fn ls<W: Write>(
    client: &Client,
    whose: Whose<'_>,
    only: Option<&str>,
    out: &mut W,
) -> anyhow::Result<()> {
    // a type no note can have is refused before anything is read
    if let Some(only) = only
        && NoteType::parse(only).is_none()
    {
        anyhow::bail!(
            "`{only}` is no note's type: one of {}",
            NOTE_TYPES.join(", ")
        );
    }
    // every note as it stands, by name
    let mut listing = listing(client, whose.route()).await?;
    listing.notes.retain(|stored| whose.names(stored));
    out.write_all(listed(&listing, only, whose.keeps()).as_bytes())?;
    Ok(())
}

/// Notes, or an error saying the service keeps none, from a service older than them
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose notes to read
pub(crate) async fn listing(client: &Client, of: NotesOf<'_>) -> anyhow::Result<NoteListing> {
    client.notes(of).await?.ok_or_else(|| match of {
        NotesOf::Plan(_) => {
            anyhow::anyhow!("this reef-serve keeps no notes: it needs upgrading to keep them")
        }
        _ => anyhow::anyhow!(
            "this reef-serve keeps no notes wider than a plan: it needs upgrading to keep them"
        ),
    })
}

/// Notes as `ls` prints them: each type that has any, then its notes a line each, by name with
/// its description, a wider one with its scope after, and one that may be stale with the paths
/// that changed (C177)
///
/// # Arguments
///
/// * `listing` - The notes
/// * `only` - The one type to list, or `None` for every type
/// * `keeps` - Who keeps them, as a listing with none says so: `the plan keeps`
///
/// # Examples
///
/// ```
/// use reef::note::listed;
/// use reef_api::{NoteListing, NoteScope, StoredNote};
/// use reef_model::NoteSpec;
///
/// use reef_model::{LinkChange, StaleLink};
///
/// let note = |name: &str, note_type: &str, scope| StoredNote {
///     note: NoteSpec { name: name.into(), note_type: note_type.into(), description: format!("About {name}"), ..NoteSpec::default() },
///     version: 1,
///     scope,
///     stale: Vec::new(),
///     flagged: Vec::new(),
/// };
/// let listing = NoteListing { notes: vec![note("b-run", "recipe", NoteScope::Project), note("a-trap", "gotcha", NoteScope::Plan)] };
/// assert_eq!(listed(&listing, None, "the plan keeps"), "gotcha\n  a-trap: About a-trap\nrecipe\n  b-run: About b-run (project)\n");
/// // a note whose paths changed or went since it was written says which
/// let mut stale = listing.clone();
/// stale.notes[1].stale = vec![
///     StaleLink { path: "src/a.rs".into(), change: LinkChange::Changed },
///     StaleLink { path: "src/b.rs".into(), change: LinkChange::Gone },
/// ];
/// assert!(listed(&stale, Some("gotcha"), "").contains("  a-trap: About a-trap (stale: src/a.rs changed, src/b.rs gone)\n"));
/// // and one whose tied code changed since, which (C188)
/// stale.notes[1].flagged = vec![reef_model::FlaggedTie { link: "code:src/a.rs::f".into(), change: reef_model::TieChange::Changed }];
/// assert!(listed(&stale, Some("gotcha"), "").contains("(stale: src/a.rs changed, src/b.rs gone, code:src/a.rs::f changed)\n"));
/// assert_eq!(listed(&listing, Some("recipe"), "the plan keeps"), "recipe\n  b-run: About b-run (project)\n");
/// assert_eq!(listed(&NoteListing::default(), None, "you keep"), "you keep no notes\n");
/// ```
pub fn listed(listing: &NoteListing, only: Option<&str>, keeps: &str) -> String {
    let mut text = String::new();
    // each type in the reference's order, then any other a note was kept with
    let mut types: Vec<&str> = NOTE_TYPES.to_vec();
    for stored in &listing.notes {
        if !types.contains(&stored.note.note_type.as_str()) {
            types.push(&stored.note.note_type);
        }
    }
    for note_type in types {
        if only.is_some_and(|only| only != note_type) {
            continue;
        }
        // a type with no note is left out
        let notes: Vec<&StoredNote> = listing
            .notes
            .iter()
            .filter(|stored| stored.note.note_type == note_type)
            .collect();
        if notes.is_empty() {
            continue;
        }
        text.push_str(note_type);
        text.push('\n');
        for stored in notes {
            // a note kept wider than its plan says where
            let scope = match stored.scope {
                NoteScope::Plan => String::new(),
                scope => format!(" ({scope})"),
            };
            // and one whose paths or tied code changed or went since it was written says which
            let stale = match stored.stale.is_empty() && stored.flagged.is_empty() {
                true => String::new(),
                false => format!(" (stale: {})", stale_paths(&stored.stale, &stored.flagged)),
            };
            text.push_str(&format!(
                "  {}: {}{scope}{stale}\n",
                stored.note.name, stored.note.description
            ));
        }
    }
    // and none at all says so
    if text.is_empty() {
        return match only {
            Some(only) => format!("{keeps} no {only} notes\n"),
            None => format!("{keeps} no notes\n"),
        };
    }
    text
}

/// Prints a note as a file, after the version it was read at, and the scope of a wider one
///
/// # Arguments
///
/// * `client` - The service's client
/// * `whose` - Which notes to read it from: the nearest of its name a plan reads, or one scope's
/// * `name` - The note's name
/// * `out` - Where to print it
pub async fn get<W: Write>(
    client: &Client,
    whose: Whose<'_>,
    name: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // the note as it stands, or the service's error naming it
    let note = read(client, whose, name).await?;
    out.write_all(printed(&note).as_bytes())?;
    Ok(())
}

/// Reads a note as it stands, from the notes a read names, or fails naming whose it isn't
///
/// # Arguments
///
/// * `client` - The service's client
/// * `whose` - Which notes to read it from
/// * `name` - The note's name
async fn read(client: &Client, whose: Whose<'_>, name: &str) -> anyhow::Result<StoredNote> {
    let stored = client.note(whose.route(), name).await?;
    // a plan's own note alone, not the project's or the user's of its name it reads
    if !whose.names(&stored) {
        let whose_note = match stored.scope {
            NoteScope::Plan => "its own",
            NoteScope::Project => "the project's",
            NoteScope::Mine => "yours",
        };
        anyhow::bail!(
            "{} keeps no note `{name}` of its own: the one it reads is {whose_note}, which \
             `--scope {}` names",
            whose.route(),
            stored.scope
        );
    }
    Ok(stored)
}

/// Each path a note links and each tie it holds that changed or went since it was written, as
/// a listing says them: `src/a.rs changed, code:src/b.rs::f gone`
///
/// # Arguments
///
/// * `stale` - The paths, as the service judged them
/// * `flagged` - The ties, as the service judged them (C188)
pub fn stale_paths(stale: &[StaleLink], flagged: &[FlaggedTie]) -> String {
    // each path and how it changed, in the order judged, then each tie
    stale
        .iter()
        .map(StaleLink::to_string)
        .chain(flagged.iter().map(FlaggedTie::to_string))
        .collect::<Vec<String>>()
        .join(", ")
}

/// A note as `get` prints it: its frontmatter, the version it was read at first, then the scope
/// of a wider one, then a line for each path and tie that changed or went since it was written,
/// then its body
///
/// # Arguments
///
/// * `stored` - The note as it was read
///
/// # Examples
///
/// ```
/// use reef::note::printed;
/// use reef_api::{NoteScope, StoredNote};
/// use reef_model::NoteSpec;
///
/// let note = NoteSpec { name: "a-trap".into(), note_type: "gotcha".into(), description: "A trap".into(), body: "It bites.\n".into(), ..NoteSpec::default() };
/// let stored = StoredNote { note, version: 3, scope: NoteScope::Plan, stale: Vec::new(), flagged: Vec::new() };
/// assert_eq!(printed(&stored), "---\n# version: 3\nname: a-trap\ntype: gotcha\ndescription: A trap\n---\nIt bites.\n");
/// let wider = StoredNote { scope: NoteScope::Project, ..stored.clone() };
/// assert!(printed(&wider).starts_with("---\n# version: 3\n# scope: project\nname: a-trap\n"));
/// // a note whose paths changed since it was written says so, at the commit it was written at
/// let mut stale = stored;
/// stale.note.written = Some(reef_model::NoteWritten { commit: "33988542355d".into(), ..Default::default() });
/// stale.stale = vec![reef_model::StaleLink { path: "src/a.rs".into(), change: reef_model::LinkChange::Gone }];
/// assert!(printed(&stale).starts_with("---\n# version: 3\n# stale: src/a.rs gone since 3398854\nname: a-trap\n"));
/// // and so does one whose tied code changed (C188)
/// stale.flagged = vec![reef_model::FlaggedTie { link: "code:src/a.rs::f".into(), change: reef_model::TieChange::Changed }];
/// assert!(printed(&stale).contains("# stale: src/a.rs gone since 3398854\n# stale: code:src/a.rs::f changed since 3398854\nname:"));
/// ```
pub fn printed(stored: &StoredNote) -> String {
    // the note as a file, the version's comment opening its frontmatter
    let file = stored.note.to_file();
    let keys = file.strip_prefix("---\n").unwrap_or(&file);
    // and a wider note's scope after it, which a put reads back
    let scope = match stored.scope {
        NoteScope::Plan => String::new(),
        scope => format!("{SCOPE_LINE} {scope}\n"),
    };
    // then each path that changed or went since the commit it was written at
    let since = stored
        .note
        .written
        .as_ref()
        .map(|written| format!(" since {}", written.short()))
        .unwrap_or_default();
    let stale: String = stored
        .stale
        .iter()
        .map(StaleLink::to_string)
        .chain(stored.flagged.iter().map(FlaggedTie::to_string))
        .map(|link| format!("{STALE_LINE} {link}{since}\n"))
        .collect();
    format!(
        "---\n{VERSION_LINE} {}\n{scope}{stale}{keys}",
        stored.version
    )
}

/// The scope a note's file names in the `# scope:` comment `get` printed, or `None` if it names
/// none
///
/// Like the version, it is a comment before the YAML's first line.
///
/// # Arguments
///
/// * `text` - The note as a file or as YAML
///
/// # Examples
///
/// ```
/// use reef::note::read_scope;
/// use reef_api::NoteScope;
///
/// assert_eq!(read_scope("---\n# version: 3\n# scope: mine\nname: a\n").unwrap(), Some(NoteScope::Mine));
/// assert_eq!(read_scope("name: a\n").unwrap(), None);
/// ```
pub fn read_scope(text: &str) -> anyhow::Result<Option<NoteScope>> {
    let mut scope = None;
    for line in text.lines() {
        let line = line.trim();
        // blank lines and a document's opening `---` come before the YAML too
        if line.is_empty() || line == "---" {
            continue;
        }
        // the first line that isn't a comment is the YAML's own
        if !line.starts_with('#') {
            break;
        }
        // a comment that isn't the scope is the version or the writer's own
        let Some(value) = line.strip_prefix(SCOPE_LINE) else {
            continue;
        };
        // a scope reef keeps notes in, given once
        let value = value.trim();
        let read = NoteScope::parse(value).ok_or_else(|| {
            anyhow::anyhow!("`{SCOPE_LINE}` takes `plan`, `project` or `mine`, not `{value}`")
        })?;
        if scope.replace(read).is_some() {
            anyhow::bail!("the note has two `{SCOPE_LINE}` lines, and a put reads one");
        }
    }
    Ok(scope)
}

/// The scope a put writes to: the one `--scope` names, else the one the note's file names, else
/// its plan's own
///
/// # Arguments
///
/// * `flag` - The scope `--scope` names, if it names one
/// * `text` - The note as a file or as YAML
///
/// # Examples
///
/// ```
/// use reef::note::put_scope;
/// use reef_api::NoteScope;
///
/// let file = "# scope: project\nname: a\n";
/// assert_eq!(put_scope(None, file).unwrap(), NoteScope::Project);
/// assert_eq!(put_scope(None, "name: a\n").unwrap(), NoteScope::Plan);
/// assert!(put_scope(Some(NoteScope::Mine), file).is_err());
/// ```
pub fn put_scope(flag: Option<NoteScope>, text: &str) -> anyhow::Result<NoteScope> {
    match (flag, read_scope(text)?) {
        // a project's note put in the plan is the plan's fork of it (C174)
        (Some(NoteScope::Plan), Some(NoteScope::Project)) => Ok(NoteScope::Plan),
        // a flag and a file that disagree otherwise are a mistake, not a choice
        (Some(flag), Some(file)) if flag != file => anyhow::bail!(
            "`--scope {flag}` names another scope than the note's `{SCOPE_LINE} {file}` line: \
             drop one of them"
        ),
        (flag, file) => Ok(flag.or(file).unwrap_or_default()),
    }
}

/// Whether a put forks a project's note into the plan: `--scope plan` over a note whose
/// `# scope:` line says it was read from the project (C174)
///
/// # Arguments
///
/// * `flag` - The scope `--scope` names, if it names one
/// * `text` - The note as a file or as YAML
///
/// # Examples
///
/// ```
/// use reef::note::forks;
/// use reef_api::NoteScope;
///
/// let file = "# scope: project\nname: a\n";
/// assert!(forks(Some(NoteScope::Plan), file).unwrap());
/// assert!(!forks(None, file).unwrap());
/// assert!(!forks(Some(NoteScope::Plan), "name: a\n").unwrap());
/// ```
pub fn forks(flag: Option<NoteScope>, text: &str) -> anyhow::Result<bool> {
    Ok(flag == Some(NoteScope::Plan) && read_scope(text)? == Some(NoteScope::Project))
}

/// Puts a note, unless it is stale or breaks the plan or its scope
///
/// A fork is the plan's own copy of a project's note `get` printed, flagged to promote, its
/// version line naming the project's version it was read at (C174).
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose notes to put it in
/// * `text` - The note as a file or as YAML, with the version line `get` printed, if it was got
/// * `fork` - Whether it forks the project's note into the plan
/// * `dir` - The directory whose checkout stamps it, its working directory
/// * `out` - Where to print the note written, at its new version
pub async fn put<W: Write>(
    client: &Client,
    of: NotesOf<'_>,
    text: &str,
    fork: bool,
    dir: &Path,
    out: &mut W,
) -> anyhow::Result<()> {
    // the version its writer read, and the note
    let read = read_version(text)?;
    let mut note = parse_note_file(text).map_err(|error| match error.line {
        Some(line) => anyhow::anyhow!("the note doesn't read, at line {line}: {}", error.message),
        None => anyhow::anyhow!("the note doesn't read: {}", error.message),
    })?;
    // a name no note can have is refused before anything is sent
    check_note_name(&note.name)?;
    // stamped at this checkout, whatever its text said it was written against
    note.written = stamp(dir, &note)?;
    let name = note.name.clone();
    // a fork names the project's version it was read at, which its version line says
    let edit = match (fork, read) {
        (true, Some(from)) => NoteEdit::Fork { note, from },
        (true, None) => anyhow::bail!(
            "a fork of project note `{name}` names the version it was read at: put the file \
             `reef note get {name}` printed, its `{VERSION_LINE}` line kept"
        ),
        (false, read) => NoteEdit::Put { note, read },
    };
    // checked against the whole plan, or within its scope
    let edited = client.edit_note(of, &edit).await?;
    let version = settled(edited, of, &name, "put")?;
    match (fork, read) {
        (true, Some(from)) => writeln!(
            out,
            "forked note `{name}` from the project's version {from}, at version {}, flagged to \
             promote",
            version.unwrap_or_default()
        )?,
        _ => writeln!(
            out,
            "put note `{name}` at version {}{}",
            version.unwrap_or_default(),
            scope_said(of)
        )?,
    }
    Ok(())
}

/// What a note is written against in the checkout a directory is in, or `None` for a note that
/// links no repo path and ties no code, which nothing can make stale, and outside any git repo,
/// or in one with no commit yet (C177)
///
/// Each `code:` link it names is resolved in the worktree as it is and stamped with its item's
/// fingerprints, and one that resolves to no one item refuses the put, naming the closest
/// items, before anything is sent (C187).
///
/// # Arguments
///
/// * `dir` - The directory, in the writer's checkout
/// * `note` - The note to stamp
pub fn stamp(dir: &Path, note: &NoteSpec) -> anyhow::Result<Option<NoteWritten>> {
    // a note naming no repo path and tying no code has nothing to judge, so it keeps no stamp
    if !note.is_stamped() {
        return Ok(None);
    }
    // a directory in no repo, or a bare one, stamps nothing
    let Ok(checkout) = Checkout::open(dir) else {
        return Ok(None);
    };
    let written = checkout
        .written(note)
        .with_context(|| format!("stamping note `{}` at {}", note.name, dir.display()))?;
    // and each tie its item's prints, as the worktree has it
    let Some(mut written) = written else {
        return Ok(None);
    };
    written.code = tie::note_ties(&checkout, note)?;
    Ok(Some(written))
}

/// Puts a note back as it stands, stamped at this checkout, to say it still holds, which clears
/// any flag that its paths changed since it was written (C177)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose notes it is in
/// * `name` - The note's name
/// * `dir` - The directory whose checkout stamps it, its working directory
/// * `out` - Where to print the note confirmed, at its new version
pub async fn confirm<W: Write>(
    client: &Client,
    of: NotesOf<'_>,
    name: &str,
    dir: &Path,
    out: &mut W,
) -> anyhow::Result<()> {
    // the note at the version it stands at, so one that moves on before the confirm is kept
    let stored = read(client, Whose::Only(of), name).await?;
    let mut note = stored.note;
    // one naming no repo path and tying no code is never judged stale, so there is nothing to
    // confirm
    if !note.is_stamped() {
        writeln!(
            out,
            "note `{name}`{} links no repo path and ties no code, so nothing can make it stale: \
             left as it is",
            scope_said(of)
        )?;
        return Ok(());
    }
    // stamped here, which a directory in no repo with a commit can't do
    let Some(written) = stamp(dir, &note)? else {
        anyhow::bail!(
            "confirming note `{name}` stamps it at the commit this checkout is at, and {} is in \
             no git repo with a commit",
            dir.display()
        );
    };
    let short = written.short().to_string();
    note.written = Some(written);
    // put back over the version read, checked as any put is
    let edit = NoteEdit::Put {
        note,
        read: Some(stored.version),
    };
    let edited = client.edit_note(of, &edit).await?;
    let version = settled(edited, of, name, "confirm")?;
    writeln!(
        out,
        "confirmed note `{name}`{} at {short}, version {}",
        scope_said(of),
        version.unwrap_or_default()
    )?;
    Ok(())
}

/// Takes a note out, unless it has moved on or that breaks the plan or its scope
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose notes to take it out of
/// * `name` - The note's name
/// * `out` - Where to print the note taken out
pub async fn rm<W: Write>(
    client: &Client,
    of: NotesOf<'_>,
    name: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // the note at the version it stands at, so one that moves on before the removal is kept
    let stored = read(client, Whose::Only(of), name).await?;
    let edit = NoteEdit::Remove {
        name: name.to_string(),
        read: stored.version,
    };
    // checked against the whole plan, or a project's against every plan of it
    let edited = client.edit_note(of, &edit).await?;
    settled(edited, of, name, "removal")?;
    writeln!(out, "removed note `{name}`{}", scope_said(of))?;
    Ok(())
}

/// Where an edit landed, as its line says it after the note: nothing for a plan's own
///
/// # Arguments
///
/// * `of` - Whose notes it edited
fn scope_said(of: NotesOf<'_>) -> &'static str {
    match of {
        NotesOf::Plan(_) => "",
        NotesOf::Project(_) => " of the project",
        NotesOf::Mine => " of your own",
    }
}

/// The version an applied edit left its note at, or an error saying why it wrote nothing
///
/// # Arguments
///
/// * `edited` - What came of the edit
/// * `of` - Whose notes it was made to
/// * `name` - The note's name
/// * `action` - What the edit was, such as `put`, for the message
fn settled(
    edited: NoteEdited,
    of: NotesOf<'_>,
    name: &str,
    action: &str,
) -> anyhow::Result<Option<u64>> {
    let flag = scope_flag(of.scope());
    match edited {
        NoteEdited::Applied { version } => Ok(version),
        // the note wasn't as its writer read it, and what reads it again
        NoteEdited::Stale { refusal, .. } => {
            let hint = match refusal {
                Refusal::Moved => format!("`reef note get {name}{flag}` prints it as it stands"),
                Refusal::Exists => format!(
                    "to change it, put what `reef note get {name}{flag}` prints, keeping its \
                     `{VERSION_LINE} N` line"
                ),
                Refusal::Missing => {
                    format!("leave out the `{VERSION_LINE} N` line to put it as new")
                }
            };
            anyhow::bail!(
                "the {action} was refused, since note `{name}` of {of} is not as it was read: \
                 {refusal}: {hint}"
            )
        }
        // check's own messages, one a line
        NoteEdited::Refused(problems) => {
            let lines: Vec<String> = problems
                .iter()
                .map(|problem| format!("  {problem}"))
                .collect();
            let whose = match of {
                NotesOf::Mine => "your notes".to_string(),
                of => of.to_string(),
            };
            anyhow::bail!(
                "the {action} was refused, since it would add these problems to {whose}:\n{}",
                lines.join("\n")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{printed, put_scope, read_scope, settled};
    use crate::node::read_version;
    use reef_api::{NoteEdited, NoteScope, NotesOf, Refusal, StoredNote};
    use reef_model::{LinkChange, NoteSpec, NoteWritten, PlanName, StaleLink, parse_note_file};
    use std::collections::BTreeMap;

    /// What `get` prints, `put` reads back: the version, the scope, and the same note
    #[test]
    fn printed_note_reads_back() {
        // a note with every key, its body holding a rule of its own
        let note = NoteSpec {
            name: "rustfmt-scope".to_string(),
            note_type: "gotcha".to_string(),
            description: "Never cargo fmt".to_string(),
            links: vec!["node:C167".to_string()],
            promote: true,
            body: "Format through stdin.\n\n---\n\nThen check.\n".to_string(),
            written: None,
        };
        let text = printed(&StoredNote {
            note: note.clone(),
            version: 4,
            scope: NoteScope::Plan,
            stale: Vec::new(),
            flagged: Vec::new(),
        });
        assert_eq!(read_version(&text).unwrap(), Some(4));
        assert_eq!(read_scope(&text).unwrap(), None);
        assert_eq!(parse_note_file(&text).unwrap(), note);
        // and a project's note names its scope too, which a put takes
        let text = printed(&StoredNote {
            note: note.clone(),
            version: 2,
            scope: NoteScope::Project,
            stale: Vec::new(),
            flagged: Vec::new(),
        });
        assert_eq!(read_version(&text).unwrap(), Some(2));
        assert_eq!(read_scope(&text).unwrap(), Some(NoteScope::Project));
        assert_eq!(put_scope(None, &text).unwrap(), NoteScope::Project);
        assert_eq!(parse_note_file(&text).unwrap(), note);
        // a stamped note whose paths changed says so in comments, which read back as nothing
        let stamped = NoteSpec {
            links: vec!["src/a.rs".to_string(), "src/b.rs".to_string()],
            written: Some(NoteWritten {
                commit: "0123456789abcdef".to_string(),
                paths: BTreeMap::from([
                    ("src/a.rs".to_string(), Some("1".repeat(40))),
                    ("src/b.rs".to_string(), Some("2".repeat(40))),
                ]),
                ..NoteWritten::default()
            }),
            ..note
        };
        let text = printed(&StoredNote {
            note: stamped.clone(),
            version: 3,
            scope: NoteScope::Project,
            stale: vec![
                StaleLink {
                    path: "src/a.rs".to_string(),
                    change: LinkChange::Changed,
                },
                StaleLink {
                    path: "src/b.rs".to_string(),
                    change: LinkChange::Gone,
                },
            ],
            flagged: vec![reef_model::FlaggedTie {
                link: "code:src/a.rs::f".to_string(),
                change: reef_model::TieChange::Moved {
                    to: "code:src/c.rs::f".to_string(),
                },
            }],
        });
        assert!(
            text.starts_with(
                "---\n# version: 3\n# scope: project\n# stale: src/a.rs changed since 0123456\n\
                 # stale: src/b.rs gone since 0123456\n\
                 # stale: code:src/a.rs::f moved to code:src/c.rs::f since 0123456\n\
                 name: rustfmt-scope\n"
            ),
            "{text}"
        );
        assert_eq!(read_version(&text).unwrap(), Some(3));
        assert_eq!(read_scope(&text).unwrap(), Some(NoteScope::Project));
        assert_eq!(parse_note_file(&text).unwrap(), stamped);
    }

    /// A scope line names a scope reef keeps notes in, once
    #[test]
    fn scope_lines_are_read_once() {
        assert!(read_scope("# scope: everyone\nname: a\n").is_err());
        assert!(read_scope("# scope: mine\n# scope: mine\nname: a\n").is_err());
        // and one after the YAML starts is the body's, not the note's
        assert_eq!(read_scope("name: a\n# scope: mine\n").unwrap(), None);
    }

    /// A stale or refused edit fails saying what to do, and an applied one its version
    #[test]
    fn edits_settled_into_messages() {
        let plan = PlanName::new("reef", "central").unwrap();
        let of = NotesOf::Plan(&plan);
        // an applied put says the version the note is now at
        let applied = NoteEdited::Applied { version: Some(2) };
        assert_eq!(settled(applied, of, "a", "put").unwrap(), Some(2));
        // a put of a new note over one that exists says how to change it
        let stale = NoteEdited::Stale {
            name: "a".to_string(),
            refusal: Refusal::Exists,
        };
        let error = settled(stale.clone(), of, "a", "put")
            .unwrap_err()
            .to_string();
        assert!(error.contains("`reef note get a`"), "{error}");
        // and a project's note's hint names its scope
        let error = settled(stale, NotesOf::Project("reef"), "a", "put")
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("`reef note get a --scope project`"),
            "{error}"
        );
        assert!(error.contains("of project `reef`"), "{error}");
    }
}
