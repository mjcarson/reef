//! A project's register entries: the features and issues its plans promoted when they merged,
//! kept by the project so its registers still list them once their plans are gone (C174)
//!
//! A plan's registers list its own nodes of a kind, drawn from the plan as it stands. An entry is
//! what one of those nodes was when its plan's merge promoted it: its kind, number and name,
//! whether it was done, its what or its why, and where it came from. Every plan's register of
//! that kind lists the entries other plans promoted, after its own nodes.

use serde::{Deserialize, Serialize};

/// A feature or an issue a plan promoted to its project's registers (C174)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterEntry {
    /// The node's kind, `feature` or `issue`
    pub kind: String,
    /// The kind's number, if it has one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// The node's name, as its register lists it
    pub name: String,
    /// Whether it was done when it was promoted
    #[serde(default)]
    pub done: bool,
    /// Its what if it was done, else its why, rendered as its plan's register drew it
    #[serde(default)]
    pub text: String,
    /// The plan it came from, by its name within the project
    pub plan: String,
    /// The node's id in that plan
    pub node: String,
    /// The commit the plan's docs were read at when it was promoted, if it knew one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// When it was promoted, in milliseconds since the Unix epoch
    #[serde(default)]
    pub promoted_at: u64,
    /// The user who promoted it, if one was signed in
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

impl RegisterEntry {
    /// The key its row is kept under in its project: its plan, then its node's id
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::RegisterEntry;
    ///
    /// let entry = RegisterEntry {
    ///     kind: "feature".to_string(),
    ///     number: Some(12),
    ///     name: "Rows".to_string(),
    ///     done: true,
    ///     text: "Rows read back.".to_string(),
    ///     plan: "app".to_string(),
    ///     node: "C12".to_string(),
    ///     commit: None,
    ///     promoted_at: 0,
    ///     by: None,
    /// };
    /// assert_eq!(entry.key(), "app/C12");
    /// ```
    pub fn key(&self) -> String {
        format!("{}/{}", self.plan, self.node)
    }
}
