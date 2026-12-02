//! reef's promotion commands: what a plan's merge left to promote or leave, decided an item at a
//! time, and the register entries its project keeps (C174)
//!
//! ```text
//! reef promote ls [--all]           # list what the plan's merge left open, or every item listed
//! reef promote <ITEM>               # promote a note, page, done feature or issue to the project
//! reef promote <ITEM> --leave       # leave a listed item in the plan, listed no more
//! reef note promote <NAME>          # promote one note by hand, at any time
//! reef register ls [--kind KIND]    # list the features and issues the project's plans promoted
//! ```
//!
//! An item is named by its link: `note:<name>`, `node:<ID>` or a page's path.
//!
//! - **A merge promotes what is flagged.** `reef plan branch --merged` onto the project's own
//!   branch copies each note and page flagged `promote` to the project, and lists the rest for
//!   review, which [`merged`] prints.
//! - **A promoted note or page goes over the project's** of its name, whose history keeps the
//!   one it replaced, and a promoted feature or issue is kept as a register entry, which outlives
//!   its plan.

use reef_api::{Promote, Promoted, Promotion, PromotionItem, PromotionKind, PromotionState};
use reef_model::PlanName;
use std::io::Write;

use crate::client::Client;

/// Prints what a plan's merge promoted at once, held for review, and listed, after the line that
/// says where the plan follows now
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `promotion` - What the merge promoted and listed
/// * `out` - Where to print it
pub fn merged<W: Write>(plan: &PlanName, promotion: &Promotion, out: &mut W) -> anyhow::Result<()> {
    // each flagged item promoted at once
    for item in &promotion.promoted {
        writeln!(out, "promoted {item} to the project")?;
    }
    // each flagged item held, with why
    for item in &promotion.held {
        writeln!(out, "held {} for review: {}", item.item, held_for(item))?;
    }
    // and how many it listed, with how to see them
    if promotion.listed > 0 {
        writeln!(
            out,
            "listed {} for review: `reef promote ls --plan {}`",
            promotion.listed, plan.plan
        )?;
    }
    Ok(())
}

/// Why an item was held, as a listing says it: its write's problems, else how it stands against
/// the project's
///
/// # Arguments
///
/// * `item` - The listed item
fn held_for(item: &PromotionItem) -> String {
    match &item.held {
        Some(held) if !held.is_empty() => held.clone(),
        _ => item.listed.as_str().to_string(),
    }
}

/// Lists what a plan's merge left to promote or leave, the open items unless `all`, each by its
/// link with what it is, why it was listed and its title
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan's full name
/// * `all` - Whether to list the items promoted or left too
/// * `out` - Where to print them
pub async fn ls<W: Write>(
    client: &Client,
    plan: &PlanName,
    all: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    let Some(listing) = client.promotions(plan, all).await? else {
        anyhow::bail!(
            "reef's service has no promotions, so it is older than this `reef`: install \
             `reef-serve` again and restart it"
        );
    };
    if listing.items.is_empty() {
        match all {
            true => writeln!(out, "`{plan}` has had nothing listed for review")?,
            false => writeln!(out, "`{plan}` has nothing left to promote or leave")?,
        }
        return Ok(());
    }
    // its links lined up, then what each is
    let width = listing
        .items
        .iter()
        .map(|item| item.item.len())
        .max()
        .unwrap_or_default();
    for item in &listing.items {
        writeln!(out, "{:<width$}  {}", item.item, described(item, all))?;
        // a held one says why on a line of its own
        if let Some(held) = item.held.as_deref().filter(|held| !held.is_empty()) {
            writeln!(out, "{:<width$}  held: {held}", "")?;
        }
    }
    Ok(())
}

/// What a listed item is, as a listing line says it: its kind, why it was listed unless it is
/// work, its title, and with `all` where it stands
///
/// # Arguments
///
/// * `item` - The listed item
/// * `all` - Whether decided items are listed too, so each says where it stands
fn described(item: &PromotionItem, all: bool) -> String {
    // its kind, and how it stands against the project's for a note or a page
    let mut said = match item.kind {
        PromotionKind::Note | PromotionKind::Page => {
            format!("{}, {}", item.kind.as_str(), item.listed.as_str())
        }
        PromotionKind::Feature | PromotionKind::Issue => item.kind.as_str().to_string(),
    };
    // what it is, or that it is gone
    match item.gone {
        true => said.push_str(": gone from the plan"),
        false if !item.title.is_empty() => said.push_str(&format!(": {}", item.title)),
        false => {}
    }
    // and where it stands, once decided
    if all && item.state != PromotionState::Open {
        let by = item
            .decided_by
            .as_ref()
            .and_then(|author| author.describe())
            .map(|by| format!(" by {by}"))
            .unwrap_or_default();
        said.push_str(&format!(" ({}{by})", item.state.as_str()));
    }
    said
}

/// Promotes one of a plan's notes, pages, done features or issues to its project, or leaves one
/// its merge listed
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan's full name
/// * `item` - The item's link: `note:<name>`, `node:<ID>` or a page's path
/// * `leave` - Whether to leave it rather than promote it
/// * `out` - Where to print what came of it
pub async fn decide<W: Write>(
    client: &Client,
    plan: &PlanName,
    item: &str,
    leave: bool,
    out: &mut W,
) -> anyhow::Result<()> {
    let request = Promote {
        item: item.to_string(),
        leave,
    };
    match client.promote(plan, &request).await? {
        // a note or a page written to the project
        Promoted::Applied {
            item,
            kind: PromotionKind::Note | PromotionKind::Page,
            version,
            replaced,
        } => {
            let replaced = match replaced {
                true => ", over the project's own",
                false => "",
            };
            writeln!(
                out,
                "promoted {item} to the project at version {}{replaced}",
                version.unwrap_or_default()
            )?;
        }
        // a feature or an issue kept as a register entry
        Promoted::Applied { item, replaced, .. } => {
            let replaced = match replaced {
                true => ", over the entry it had",
                false => "",
            };
            writeln!(out, "kept {item} in the project's registers{replaced}")?;
        }
        Promoted::Left { item } => writeln!(out, "left {item} in `{plan}`")?,
        Promoted::Unknown { reason, .. } => anyhow::bail!("{reason}"),
        Promoted::Refused(problems) => {
            let lines: Vec<String> = problems
                .iter()
                .map(|problem| format!("  {problem}"))
                .collect();
            anyhow::bail!(
                "{item} wasn't promoted, since the project's copy would add these problems:\n{}",
                lines.join("\n")
            )
        }
    }
    Ok(())
}

/// Lists a project's register entries, the features and issues its plans promoted, or one
/// kind's alone
///
/// # Arguments
///
/// * `client` - The service's client
/// * `project` - The project's name
/// * `kind` - The one kind to list, `feature` or `issue`, or `None` for both
/// * `out` - Where to print them
pub async fn registers<W: Write>(
    client: &Client,
    project: &str,
    kind: Option<&str>,
    out: &mut W,
) -> anyhow::Result<()> {
    let Some(listing) = client.registers(project).await? else {
        anyhow::bail!(
            "reef's service has no register entries, so it is older than this `reef`: install \
             `reef-serve` again and restart it"
        );
    };
    // the kind asked for, by kind then number
    let mut entries: Vec<_> = listing
        .entries
        .into_iter()
        .filter(|entry| kind.is_none_or(|kind| entry.kind == kind))
        .collect();
    if entries.is_empty() {
        writeln!(out, "project `{project}` keeps no register entries")?;
        return Ok(());
    }
    entries.sort_by(|a, b| {
        (&a.kind, a.number.is_none(), a.number, &a.plan, &a.node).cmp(&(
            &b.kind,
            b.number.is_none(),
            b.number,
            &b.plan,
            &b.node,
        ))
    });
    for entry in entries {
        // its kind and number, its name, where it came from and whether it was done
        let number = entry
            .number
            .map(|number| format!(" {number}"))
            .unwrap_or_default();
        let state = match entry.done {
            true => "done",
            false => "open",
        };
        writeln!(
            out,
            "{}{number}  {}  (from {}/{}, {state})",
            entry.kind, entry.name, entry.plan, entry.node
        )?;
    }
    Ok(())
}
