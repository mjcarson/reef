//! The name a loop's session goes by: the title of the node its loop holds for it (C137)
//!
//! ```text
//! reef hook user-prompt-submit [--pane KEY]   # Claude Code's UserPromptSubmit hook
//! ```
//!
//! - **Named through Claude Code's hooks.** Claude Code 2.1.332 takes a session's name from a
//!   UserPromptSubmit hook's `sessionTitle`, and from a SessionStart hook's for a session started,
//!   resumed or forked, never one a clear started, a plan approval's included. No other hook names
//!   it. So reef names the session at each prompt ([`user_prompt_submit`]) and at each session
//!   start ([`crate::loops::session_start`]). It types no `/rename`, since keys typed as a plan's
//!   or a question's dialog opens would answer it. A name outlives a clear.
//! - **For the node its loop holds for it:** the loop's own node in the loop's pane, else the
//!   member the pane joined ([`task::working`]). That holds whether next_task has handed it out
//!   yet or not. Two loops never hold the same node, so the name is never one another loop took.
//! - **Held before it is asked for.** No hook names a session between next_task and the next
//!   prompt typed, since a plan approval's prompt runs no UserPromptSubmit. So the waiter, `reef
//!   take`, a clear between nodes and a start with no multiplexer hold a queued node, or a round
//!   of a done node's comments, before the prompt that asks for it, and that prompt names it. A
//!   wider loop's round or own first node is taken by next_task itself, and named at the next
//!   prompt the user types.
//! - **Its title as its plan has it,** such as `C137 A loop's session named for its node`, with
//!   `(comments)` after a round's. A loop that takes from several plans puts the plan's name
//!   before it, as `central: C137 …`.
//! - **Named again at every prompt,** so a name given with `/rename` lasts until the next one. A
//!   session whose pane works no node, or whose loop is between nodes, keeps the name it has.
//! - **It fails open.** A service that doesn't answer names nothing, and never holds a prompt
//!   back.

use reef_api::Pane;
use serde::Deserialize;
use std::io::Write;

use crate::client::Client;
use crate::task;

/// What follows a round's name
pub const ROUND: &str = " (comments)";

/// What Claude Code's UserPromptSubmit and SessionStart hooks are handed of the session's name
#[derive(Debug, Default, Deserialize)]
pub struct Named {
    /// The name the session goes by now, if it has one
    #[serde(default)]
    pub session_title: Option<String>,
}

/// The name a session working a node goes by
///
/// # Arguments
///
/// * `title` - The node's title
/// * `plan` - The name of the node's plan, for a loop that takes from several plans
/// * `round` - Whether the node is worked for a round of its comments
///
/// # Examples
///
/// ```
/// use reef::title::titled;
///
/// let title = "C137 A loop's session named for its node";
/// assert_eq!(titled(title, None, false), title);
/// assert_eq!(
///     titled(title, Some("central"), true),
///     "central: C137 A loop's session named for its node (comments)"
/// );
/// ```
pub fn titled(title: &str, plan: Option<&str>, round: bool) -> String {
    // the plan's name first, for a loop that takes from several
    let mut name = match plan {
        Some(plan) => format!("{plan}: {title}"),
        None => title.to_string(),
    };
    // and a round marked as one
    if round {
        name.push_str(ROUND);
    }
    name
}

/// The name of the session in a pane: the title of the node its loop holds for it, or `None`
/// for a pane that works no node, or whose loop is between nodes
///
/// # Arguments
///
/// * `client` - The service's client
/// * `pane` - The session's pane
pub async fn title_of(client: &Client, pane: &Pane) -> anyhow::Result<Option<String>> {
    // the node the pane's session works, the member it joined included
    let loops = client.loops().await?;
    let Some((by, node)) = task::working(&loops, pane) else {
        return Ok(None);
    };
    // a node whose end was acted on is behind the loop, so the session keeps the name it has
    if by.acted.as_ref() == Some(node) {
        return Ok(None);
    }
    // its title as its plan has it, else the name its kind writes, else its id
    let stored = client.node(&node.plan, &node.id).await?;
    let title = stored.spec.title_or_name().unwrap_or(&node.id).to_string();
    // whether it is worked for a round of its comments
    let round = task::wanted(client, node).await?.is_some();
    // and its plan's name, where the loop takes from several plans
    let plans = task::plans_of(client, by).await?;
    let plan = (plans.len() > 1).then_some(node.plan.plan.as_str());
    Ok(Some(titled(&title, plan, round)))
}

/// The name to give the session in a pane, if it should be given one: the title of the node its
/// loop holds for it, unless the session goes by that name already
///
/// # Arguments
///
/// * `client` - The service's client
/// * `named` - What the hook was handed of the session's name
/// * `pane` - The session's pane, if it could be found
pub async fn renamed(
    client: &Client,
    named: &Named,
    pane: Option<&Pane>,
) -> anyhow::Result<Option<String>> {
    // a session whose pane is unknown has no loop to name it for
    let Some(pane) = pane else {
        return Ok(None);
    };
    // the node's name, unless the session has it already
    let title = title_of(client, pane).await?;
    Ok(title.filter(|title| named.session_title.as_deref() != Some(title.as_str())))
}

/// Names the session for the node its loop holds for it, as Claude Code's UserPromptSubmit hook
///
/// Claude Code adds whatever a UserPromptSubmit hook prints as plain text to the prompt's
/// context. So this prints nothing but the name's JSON, and only for a name the session doesn't
/// have already. Anything that goes wrong names nothing and is said on standard error, so a
/// prompt is never held back.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `input` - What the hook was handed on standard input
/// * `pane` - The session's pane, if it could be found
/// * `out` - Where the hook's output goes
pub async fn user_prompt_submit<W: Write>(
    client: &Client,
    input: &str,
    pane: Option<&Pane>,
    out: &mut W,
) -> anyhow::Result<()> {
    // the session's name as it stands, from an input that reads as Claude Code's
    let named: Named = match serde_json::from_str(input) {
        Ok(named) => named,
        Err(error) => {
            eprintln!("reef: the UserPromptSubmit hook's input doesn't read as one: {error}");
            return Ok(());
        }
    };
    // the name to give it, if any, a service that doesn't answer giving none
    let title = match renamed(client, &named, pane).await {
        Ok(title) => title,
        Err(error) => {
            eprintln!("reef: naming the session for its node failed: {error:#}");
            None
        }
    };
    let Some(title) = title else {
        out.flush()?;
        return Ok(());
    };
    // the name, as Claude Code reads a UserPromptSubmit's JSON
    let said = serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "UserPromptSubmit",
            "sessionTitle": title,
        }
    });
    writeln!(out, "{said}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Named, titled};

    /// A node's name is its title, a round's marked, and the plan's name leads a loop's that
    /// takes from several plans
    #[test]
    fn a_name_is_the_nodes_title_marked() {
        // the title alone, then a round's, then with its plan, then both
        let title = "C61 Clearing between nodes";
        assert_eq!(titled(title, None, false), "C61 Clearing between nodes");
        assert_eq!(
            titled(title, None, true),
            "C61 Clearing between nodes (comments)"
        );
        assert_eq!(
            titled(title, Some("central"), false),
            "central: C61 Clearing between nodes"
        );
        assert_eq!(
            titled(title, Some("central"), true),
            "central: C61 Clearing between nodes (comments)"
        );
    }

    /// The hooks' input is read for the session's name alone, which may be missing
    #[test]
    fn the_hooks_input_names_the_session_or_doesnt() {
        // a named session, then one with no name, then one whose name is null
        let named: Named = serde_json::from_str(
            r#"{"session_id":"s1","prompt":"next","session_title":"C61 Clearing"}"#,
        )
        .unwrap();
        assert_eq!(named.session_title.as_deref(), Some("C61 Clearing"));
        let unnamed: Named = serde_json::from_str(r#"{"session_id":"s1"}"#).unwrap();
        assert_eq!(unnamed.session_title, None);
        let null: Named = serde_json::from_str(r#"{"session_title":null}"#).unwrap();
        assert_eq!(null.session_title, None);
    }
}
