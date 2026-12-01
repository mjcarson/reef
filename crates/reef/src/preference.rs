//! `reef preference`: listing, setting and clearing your preferences
//!
//! - **Your own, for everything,** unless `--project` or `--plan` sets an override. A bare
//!   `--project` is the project the working directory is in, and a bare `--plan` the plan its
//!   checkout picks, as every other command picks them. A named plan is `plan` in the checkout's
//!   project, or `project/plan`.
//! - **For everyone working a project or a plan,** with `--everyone`, as an admin (C151). It sits
//!   beneath each user's own overrides for the project or plan and above their own for
//!   everything, and needs `--project` or `--plan` to say where.
//! - **Listed as they hold here.** `ls` gives each key's value for the plan the checkout picks,
//!   and where it comes from, then every preference set, the user's own first, then every one
//!   set for everyone and who set it. Outside a registered checkout, or where it picks no plan,
//!   only the user's own and the defaults hold.

use clap::Args;
use reef_api::preference::{KEYS, Resolved};
use reef_api::{Scope, SetPreference};
use reef_model::PlanName;
use std::io::Write;
use std::path::Path;

use crate::cli::{self, Pick, columns};
use crate::client::Client;

/// Where a preference is set: your own unless a project or plan is named
#[derive(Debug, Clone, Default, Args)]
pub struct ScopePick {
    /// Set it for a project's every plan: the working directory's project, or the one named
    #[arg(
        long,
        value_name = "NAME",
        num_args = 0..=1,
        default_missing_value = "",
        conflicts_with = "plan",
        group = "place"
    )]
    pub project: Option<String>,
    /// Set it for one plan: the one the checkout picks, or the one named, as `plan` or
    /// `project/plan`
    #[arg(
        long,
        value_name = "PLAN",
        num_args = 0..=1,
        default_missing_value = "",
        group = "place"
    )]
    pub plan: Option<String>,
    /// Set it for everyone working that project or plan, as an admin: it holds for each user
    /// beneath their own overrides there, and over their own for everything
    #[arg(long, requires = "place")]
    pub everyone: bool,
}

/// The scope a command line names: your own, a project's or a plan's
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose project and checkout a bare flag picks
/// * `pick` - The flags given
async fn scope_of(client: &Client, cwd: &Path, pick: &ScopePick) -> anyhow::Result<Scope> {
    match (&pick.project, &pick.plan) {
        // a project, the working directory's where none is named
        (Some(project), _) => {
            let named = Pick {
                project: (!project.is_empty()).then(|| project.clone()),
            };
            let project = cli::picked(client, cwd, &named).await?;
            Ok(Scope::Project {
                project: project.name,
            })
        }
        // a plan written in full names its own project
        (None, Some(plan)) if plan.contains('/') => {
            let plan: PlanName = plan.parse()?;
            Ok(Scope::plan(&plan))
        }
        // else a plan of the working directory's project, the one its checkout picks if unnamed
        (None, Some(plan)) => {
            let project = cli::picked(client, cwd, &Pick::default()).await?;
            let named = (!plan.is_empty()).then_some(plan.as_str());
            let plan = cli::plan_in(client, cwd, project, named).await?;
            Ok(Scope::plan(&plan))
        }
        // and neither is your own
        (None, None) => Ok(Scope::Own),
    }
}

/// Sets one of your preferences, or clears it, and says what holds now
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose project and checkout a bare flag picks
/// * `key` - The key
/// * `value` - The value to set it to, or `None` to clear it
/// * `pick` - Where to set it
/// * `out` - Where to say what was done
pub async fn set<W: Write>(
    client: &Client,
    cwd: &Path,
    key: &str,
    value: Option<&str>,
    pick: &ScopePick,
    out: &mut W,
) -> anyhow::Result<()> {
    // checked here too, so a typo is told before the project or plan is looked for
    reef_api::preference::check(key, value).map_err(|error| anyhow::anyhow!(error))?;
    let scope = scope_of(client, cwd, pick).await?;
    let set = SetPreference {
        key: key.to_string(),
        value: value.map(str::to_string),
        scope: scope.clone(),
        everyone: pick.everyone,
    };
    let preferences = client.set_preference(&set).await?;
    // what was done, and what holds now where it was done
    let place = match (&scope, pick.everyone) {
        (scope, true) => format!("for everyone working {scope}"),
        (Scope::Own, false) => "for everything".to_string(),
        (scope, false) => format!("for {scope}"),
    };
    match value {
        Some(value) => writeln!(out, "`{key}` is `{value}` {place}")?,
        None => {
            // a clear falls back to the next one out
            let holds = preferences.value(key, &scope);
            writeln!(out, "cleared `{key}` {place}, so {}", holding(key, &holds))?;
        }
    }
    Ok(())
}

/// What a key holds and where it came from, as a sentence's end
///
/// # Arguments
///
/// * `key` - The key
/// * `holds` - Its value, and where it was set
fn holding(key: &str, holds: &Resolved) -> String {
    match (&holds.from, holds.everyone) {
        (None, _) => format!("`{key}` is `{}`, its default", holds.value),
        (Some(scope), true) => format!(
            "`{key}` is `{}`, as it is set for everyone working {scope}",
            holds.value
        ),
        (Some(Scope::Own), false) => {
            format!("`{key}` is `{}`, as you set it for everything", holds.value)
        }
        (Some(scope), false) => format!("`{key}` is `{}`, as you set it for {scope}", holds.value),
    }
}

/// Lists each key's value for the plan the checkout picks, and where it comes from, then every
/// preference you set, then every one set for everyone and who set it
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, whose checkout picks the plan
/// * `out` - Where to list them
pub async fn ls<W: Write>(client: &Client, cwd: &Path, out: &mut W) -> anyhow::Result<()> {
    let preferences = client.preferences().await?;
    // the plan the checkout picks, if it is in a registered project and picks one
    let plan = here(client, cwd).await;
    match &plan {
        Some(plan) => writeln!(out, "for {plan}:")?,
        None => writeln!(out, "for work outside any plan:")?,
    }
    let place = plan.as_ref().map_or(Scope::Own, Scope::plan);
    let rows = KEYS.iter().map(|known| {
        // each key's value, and where it came from
        let holds = preferences.value(known.key, &place);
        let from = match (&holds.from, holds.everyone) {
            (None, _) => "(default)".to_string(),
            (Some(scope), true) => format!("(set for everyone working {scope})"),
            (Some(Scope::Own), false) => "(yours)".to_string(),
            (Some(scope), false) => format!("(set for {scope})"),
        };
        (
            format!("  {}", known.key),
            format!("{}  {from}", holds.value),
        )
    });
    columns(out, rows)?;
    // then every one set, the user's own first
    match (preferences.set.is_empty(), preferences.everyone.is_empty()) {
        (true, true) => writeln!(out, "you set none, so each is its default")?,
        (true, false) => writeln!(out, "you set none")?,
        (false, _) => {
            writeln!(out, "set:")?;
            let rows = preferences.set.iter().map(|set| {
                (
                    format!("  {}", set.scope),
                    format!(
                        "{} = {}  set {}",
                        set.key,
                        set.value,
                        crate::start::when(set.set_at)
                    ),
                )
            });
            columns(out, rows)?;
        }
    }
    // then every one set for everyone, and who set it
    if preferences.everyone.is_empty() {
        return Ok(());
    }
    writeln!(out, "set for everyone:")?;
    let rows = preferences.everyone.iter().map(|set| {
        let by = set
            .set_by
            .describe()
            .unwrap_or_else(|| "nobody".to_string());
        (
            format!("  {}", set.scope),
            format!(
                "{} = {}  set {} by {by}",
                set.key,
                set.value,
                crate::start::when(set.set_at)
            ),
        )
    });
    columns(out, rows)
}

/// The plan a working directory's checkout picks, or `None` outside a registered project or
/// where it picks none
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
async fn here(client: &Client, cwd: &Path) -> Option<PlanName> {
    // a registered project's, then the plan its checkout picks
    let project = cli::picked(client, cwd, &Pick::default()).await.ok()?;
    cli::plan_in(client, cwd, project, None).await.ok()
}
