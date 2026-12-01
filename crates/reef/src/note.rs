//! reef's note commands: a plan's notes listed, got, put, removed and their history read
//! through the JSON API (C167)
//!
//! ```text
//! reef note ls [--type T]      # list the plan's notes under their types, each with its description
//! reef note get <NAME>         # print a note as a file, after the version it was read at
//! reef note put [FILE]         # put a note, from FILE or standard input
//! reef note rm <NAME>          # take a note out of the plan
//! reef note log <NAME>         # print a note's history, newest first
//! ```
//!
//! A note is one fact a session or a user wants the next to know: its keys as frontmatter, and
//! its body after them.
//!
//! - **The version rides in a comment.** `get` prints `# version: N` as the frontmatter's first
//!   line, which YAML reads as nothing. `put` reads it back as the version its writer read, so a
//!   put made after another writer's is refused as stale. A note without it is a new note, and is
//!   refused as stale if its name is taken.
//! - **Every edit is checked.** A note's links must lead to nodes, pages, headings and notes the
//!   plan has, and a note a node's or a page's text links can't be taken out.
//!
//! An edit that is stale, or that would add a problem to the plan, writes nothing and fails with
//! what was wrong.

use reef_api::{NoteEdit, NoteEdited, NoteListing, Refusal, StoredNote};
use reef_model::{NOTE_TYPES, NoteType, PlanName, check_note_name, parse_note_file};
use std::io::Write;

use crate::client::Client;
use crate::node::read_version;

/// The comment `get` prints a note's version in, inside its frontmatter
const VERSION_LINE: &str = "# version:";

/// Lists a plan's notes under their types, in the order the reference lists the types, each by
/// name with its description
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan whose notes to list
/// * `only` - The one type to list, or `None` for every type
/// * `out` - Where to print them
pub async fn ls<W: Write>(
    client: &Client,
    plan: &PlanName,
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
    let listing = listing(client, plan).await?;
    out.write_all(listed(&listing, only).as_bytes())?;
    Ok(())
}

/// A plan's notes, or an error saying the service keeps none, from a service older than notes
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan whose notes to read
async fn listing(client: &Client, plan: &PlanName) -> anyhow::Result<NoteListing> {
    client.notes(plan).await?.ok_or_else(|| {
        anyhow::anyhow!("this reef-serve keeps no notes: it needs upgrading to keep them")
    })
}

/// A plan's notes as `ls` prints them: each type that has any, then its notes a line each, by
/// name with its description
///
/// # Arguments
///
/// * `listing` - The plan's notes
/// * `only` - The one type to list, or `None` for every type
///
/// # Examples
///
/// ```
/// use reef::note::listed;
/// use reef_api::{NoteListing, StoredNote};
/// use reef_model::NoteSpec;
///
/// let note = |name: &str, note_type: &str| StoredNote {
///     note: NoteSpec { name: name.into(), note_type: note_type.into(), description: format!("About {name}"), ..NoteSpec::default() },
///     version: 1,
/// };
/// let listing = NoteListing { notes: vec![note("b-run", "recipe"), note("a-trap", "gotcha")] };
/// assert_eq!(listed(&listing, None), "gotcha\n  a-trap: About a-trap\nrecipe\n  b-run: About b-run\n");
/// assert_eq!(listed(&listing, Some("recipe")), "recipe\n  b-run: About b-run\n");
/// ```
pub fn listed(listing: &NoteListing, only: Option<&str>) -> String {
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
            text.push_str(&format!(
                "  {}: {}\n",
                stored.note.name, stored.note.description
            ));
        }
    }
    // and a plan with none says so
    if text.is_empty() {
        return match only {
            Some(only) => format!("the plan keeps no {only} notes\n"),
            None => "the plan keeps no notes\n".to_string(),
        };
    }
    text
}

/// Prints a note as a file, after the version it was read at
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan the note is in
/// * `name` - The note's name
/// * `out` - Where to print it
pub async fn get<W: Write>(
    client: &Client,
    plan: &PlanName,
    name: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // the note as it stands, or the service's error naming it
    let note = client.note(plan, name).await?;
    out.write_all(printed(&note).as_bytes())?;
    Ok(())
}

/// A note as `get` prints it: its frontmatter, the version it was read at first, then its body
///
/// # Arguments
///
/// * `stored` - The note as it was read
///
/// # Examples
///
/// ```
/// use reef::note::printed;
/// use reef_api::StoredNote;
/// use reef_model::NoteSpec;
///
/// let note = NoteSpec { name: "a-trap".into(), note_type: "gotcha".into(), description: "A trap".into(), body: "It bites.\n".into(), ..NoteSpec::default() };
/// let stored = StoredNote { note, version: 3 };
/// assert_eq!(printed(&stored), "---\n# version: 3\nname: a-trap\ntype: gotcha\ndescription: A trap\n---\nIt bites.\n");
/// ```
pub fn printed(stored: &StoredNote) -> String {
    // the note as a file, the version's comment opening its frontmatter
    let file = stored.note.to_file();
    let keys = file.strip_prefix("---\n").unwrap_or(&file);
    format!("---\n{VERSION_LINE} {}\n{keys}", stored.version)
}

/// Puts a note, unless it is stale or breaks the plan
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan to put it in
/// * `text` - The note as a file or as YAML, with the version line `get` printed, if it was got
/// * `out` - Where to print the note written, at its new version
pub async fn put<W: Write>(
    client: &Client,
    plan: &PlanName,
    text: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // the version its writer read, and the note
    let read = read_version(text)?;
    let note = parse_note_file(text).map_err(|error| match error.line {
        Some(line) => anyhow::anyhow!("the note doesn't read, at line {line}: {}", error.message),
        None => anyhow::anyhow!("the note doesn't read: {}", error.message),
    })?;
    // a name no note can have is refused before anything is sent
    check_note_name(&note.name)?;
    let name = note.name.clone();
    // checked against the whole plan
    let edited = client
        .edit_note(plan, &NoteEdit::Put { note, read })
        .await?;
    let version = settled(edited, plan, &name, "put")?;
    writeln!(
        out,
        "put note `{name}` at version {}",
        version.unwrap_or_default()
    )?;
    Ok(())
}

/// Takes a note out of a plan, unless it has moved on or that breaks the plan
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan to take it out of
/// * `name` - The note's name
/// * `out` - Where to print the note taken out
pub async fn rm<W: Write>(
    client: &Client,
    plan: &PlanName,
    name: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // the note at the version it stands at, so one that moves on before the removal is kept
    let stored = client.note(plan, name).await?;
    let edit = NoteEdit::Remove {
        name: name.to_string(),
        read: stored.version,
    };
    // checked against the whole plan
    let edited = client.edit_note(plan, &edit).await?;
    settled(edited, plan, name, "removal")?;
    writeln!(out, "removed note `{name}`")?;
    Ok(())
}

/// The version an applied edit left its note at, or an error saying why it wrote nothing
///
/// # Arguments
///
/// * `edited` - What came of the edit
/// * `plan` - The plan it was made to
/// * `name` - The note's name
/// * `action` - What the edit was, such as `put`, for the message
fn settled(
    edited: NoteEdited,
    plan: &PlanName,
    name: &str,
    action: &str,
) -> anyhow::Result<Option<u64>> {
    match edited {
        NoteEdited::Applied { version } => Ok(version),
        // the note wasn't as its writer read it, and what reads it again
        NoteEdited::Stale { refusal, .. } => {
            let hint = match refusal {
                Refusal::Moved => format!("`reef note get {name}` prints it as it stands"),
                Refusal::Exists => format!(
                    "to change it, put what `reef note get {name}` prints, keeping its \
                     `{VERSION_LINE} N` line"
                ),
                Refusal::Missing => {
                    format!("leave out the `{VERSION_LINE} N` line to put it as new")
                }
            };
            anyhow::bail!(
                "the {action} was refused, since note `{name}` of `{plan}` is not as it was \
                 read: {refusal}: {hint}"
            )
        }
        // check's own messages, one a line
        NoteEdited::Refused(problems) => {
            let lines: Vec<String> = problems
                .iter()
                .map(|problem| format!("  {problem}"))
                .collect();
            anyhow::bail!(
                "the {action} was refused, since it would add these problems to `{plan}`:\n{}",
                lines.join("\n")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{printed, settled};
    use crate::node::read_version;
    use reef_api::{NoteEdited, Refusal, StoredNote};
    use reef_model::{NoteSpec, PlanName, parse_note_file};

    /// What `get` prints, `put` reads back: the version, and the same note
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
        };
        let text = printed(&StoredNote {
            note: note.clone(),
            version: 4,
        });
        assert_eq!(read_version(&text).unwrap(), Some(4));
        assert_eq!(parse_note_file(&text).unwrap(), note);
    }

    /// A stale or refused edit fails saying what to do, and an applied one its version
    #[test]
    fn edits_settled_into_messages() {
        let plan = PlanName::new("reef", "central").unwrap();
        // an applied put says the version the note is now at
        let applied = NoteEdited::Applied { version: Some(2) };
        assert_eq!(settled(applied, &plan, "a", "put").unwrap(), Some(2));
        // a put of a new note over one that exists says how to change it
        let stale = NoteEdited::Stale {
            name: "a".to_string(),
            refusal: Refusal::Exists,
        };
        let error = settled(stale, &plan, "a", "put").unwrap_err().to_string();
        assert!(error.contains("`reef note get a`"), "{error}");
    }
}
