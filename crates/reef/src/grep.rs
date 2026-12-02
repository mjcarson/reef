//! reef's grep: a pattern matched line by line over a project's knowledge, printed as ripgrep
//! prints a file's lines (C172)
//!
//! ```text
//! reef grep <PATTERN> [-i] [-F] [-w] [-C N] [--all-plans] [--scope S] [--kind K] [--type T]
//!                     [--status S] [--limit N]
//! ```
//!
//! - **The same documents a search ranks,** scoped and filtered as a search is: a plan's own
//!   nodes, page sections, design choices, session decisions and notes, its project's pages and
//!   notes, and your own notes, the nearest of each name, or every plan's with `--all-plans`.
//! - **What was written, line by line.** A node's title, why, what and details and body; a note's
//!   name, description and body, so its body opens at line 3; a section's heading and text; and a
//!   choice's, a decision's or a page's opening's text.
//! - **ripgrep's flags:** `-i` ignores case, `-F` matches the pattern as plain text, `-w` only
//!   whole words, and `-C N` shows N lines either side of each match.
//! - **Printed as ripgrep prints,** each line led by its document's link: `link:N:text` for a
//!   match, `link-N-text` for context, and `--` between groups that don't meet. With
//!   `--all-plans`, a plan's own line leads with its plan, `central/node:C12:3:…`.
//! - **The MCP tool prints the same,** since it runs the same function.

use reef_api::{GREP_MAX, GrepMatches, GrepQuery, NoteScope, SearchOf};
use std::io::Write;

use crate::client::Client;

/// Greps a plan's knowledge, or every plan of a project's, and prints each matched line with its
/// context
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose knowledge: a plan's, with its project's and the user's own, or every plan's
/// * `query` - The grep's pattern, flags, filters and limit
/// * `out` - Where to print the lines
pub async fn grep<W: Write>(
    client: &Client,
    of: SearchOf<'_>,
    query: &GrepQuery,
    out: &mut W,
) -> anyhow::Result<()> {
    // a grep with no pattern, or a filter that names nothing, is refused before anything is read
    query.checked().map_err(anyhow::Error::msg)?;
    let found = client
        .grep(of, query)
        .await?
        .ok_or_else(|| anyhow::anyhow!("this reef-serve can't grep: it needs upgrading to grep"))?;
    let every = matches!(of, SearchOf::Project(_));
    out.write_all(printed(&found, query, every).as_bytes())?;
    Ok(())
}

/// A grep's lines as `reef grep` prints them, as ripgrep prints a file's: `link:N:text` for a
/// match, `link-N-text` for context, and `--` between groups of lines that don't meet when it
/// shows context, then a line saying how many matched if its limit cut them
///
/// # Arguments
///
/// * `found` - What the grep matched, in order
/// * `query` - The grep, whose pattern a grep with no match names and whose context says whether
///   groups are split
/// * `every` - Whether every plan was grepped, so each plan's own line leads with its plan
///
/// # Examples
///
/// ```
/// use reef_api::{GrepDocument, GrepLine, GrepMatches, GrepQuery, HitKind, NoteScope};
///
/// let line = |number, text: &str, matched| GrepLine {
///     number,
///     text: text.into(),
///     matched,
///     marks: Vec::new(),
/// };
/// let node = GrepDocument {
///     link: "node:C12".into(),
///     kind: HitKind::Node,
///     scope: NoteScope::Plan,
///     plan: Some("central".into()),
///     lines: vec![
///         line(1, "C12 Rows", false),
///         line(2, "Rows are slow.", true),
///         line(5, "Rows!", true),
///     ],
/// };
/// let note = GrepDocument {
///     link: "note:schema-pins".into(),
///     kind: HitKind::Note,
///     scope: NoteScope::Project,
///     plan: None,
///     lines: vec![line(3, "Move all three rows.", true)],
/// };
/// let found = GrepMatches { documents: vec![node, note], matched: 3 };
/// let mut query = GrepQuery::new("rows");
/// query.context = Some(1);
/// assert_eq!(
///     reef::grep::printed(&found, &query, false),
///     "node:C12-1-C12 Rows\nnode:C12:2:Rows are slow.\n--\nnode:C12:5:Rows!\n--\n\
///      note:schema-pins:3:Move all three rows.\n"
/// );
/// // every plan's leads a plan's own lines with its plan, and no context means no `--`
/// query.context = None;
/// let printed = reef::grep::printed(&found, &query, true);
/// assert!(printed.starts_with("central/node:C12-1-C12 Rows\ncentral/node:C12:2:"), "{printed}");
/// assert!(printed.ends_with("Rows!\nnote:schema-pins:3:Move all three rows.\n"), "{printed}");
/// // a grep its limit cut says so, and one that matched nothing says what it looked for
/// let cut = GrepMatches { matched: 9, ..found };
/// assert!(reef::grep::printed(&cut, &query, false).ends_with(
///     "… 3 of 9 matching lines shown; a higher limit, up to 1000, shows more\n"
/// ));
/// assert_eq!(
///     reef::grep::printed(&GrepMatches::default(), &query, false),
///     "nothing matches `rows`\n"
/// );
/// ```
pub fn printed(found: &GrepMatches, query: &GrepQuery, every: bool) -> String {
    // a grep that matched nothing says what it looked for
    if found.documents.is_empty() {
        return format!("nothing matches `{}`\n", query.pattern);
    }
    // groups are split by `--` only when context is shown, as ripgrep splits them
    let split = query.context_lines() > 0;
    let mut text = String::new();
    // the line printed last, by its document and number, which a gap is found from
    let mut last: Option<(usize, usize)> = None;
    for (at, doc) in found.documents.iter().enumerate() {
        // its link, led by its plan's name where every plan was grepped and it is a plan's own
        let lead = match (&doc.plan, doc.scope) {
            (Some(plan), NoteScope::Plan) if every => format!("{plan}/{}", doc.link),
            _ => doc.link.clone(),
        };
        for line in &doc.lines {
            // a gap from the line before, in this document or the last one, is marked
            if split && last.is_some_and(|(was, number)| was != at || number + 1 != line.number) {
                text.push_str("--\n");
            }
            // a match by `:`, context by `-`, as ripgrep marks them
            let sep = if line.matched { ':' } else { '-' };
            text.push_str(&format!("{lead}{sep}{}{sep}{}\n", line.number, line.text));
            last = Some((at, line.number));
        }
    }
    // a grep its limit cut says how many lines matched in all
    let returned = found.returned();
    if returned < found.matched {
        text.push_str(&format!(
            "… {returned} of {} matching lines shown; a higher limit, up to {GREP_MAX}, shows \
             more\n",
            found.matched
        ));
    }
    text
}
