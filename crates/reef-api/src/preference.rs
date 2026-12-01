//! A user's preferences: what each one changes, the values it takes, and where it was set
//!
//! - **Only keys reef knows.** Each key is one of [`KEYS`], which says the values it takes and
//!   the one a user who never set it gets, so a user who sets nothing gets reef as it worked
//!   before preferences. An unknown key, or a value its key doesn't take, is refused with what it
//!   takes ([`check`]), so a typo never silently does nothing.
//! - **Set for everything, a project or a plan.** A user sets a key for themselves
//!   ([`Scope::Own`]), or again for a project ([`Scope::Project`]) or one plan of it
//!   ([`Scope::Plan`]). The most specific wins: the plan's, else its project's, else their own,
//!   else the key's default ([`Preferences::value`]). Clearing one falls back to the next one out.
//! - **Set for everyone working a project or a plan** (C151). An admin sets a key for everyone
//!   working a project or one plan of it ([`Preferences::everyone`]). It sits beneath each
//!   user's own overrides and above their own for everything: a user's plan's override, else
//!   their project's, else everyone's for the plan, else everyone's for the project, else their
//!   own, else the default.
//! - **Read at a node's start.** The loop records the mode a node is worked in as it holds the
//!   node, so a change made while a node is worked takes effect at the next one.

use reef_model::PlanName;
use serde::{Deserialize, Serialize};
use std::fmt;

use crate::user::Author;

/// The key that picks the mode a node the loop takes is worked in
pub const MODE: &str = "mode";

/// A preference reef knows: its key, what it changes, the values it takes and its default
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// The key, as it is set
    pub key: &'static str,
    /// What it changes, as a reader is told
    pub about: &'static str,
    /// Every value it takes
    pub takes: &'static [&'static str],
    /// The value a user who never set it gets
    pub default: &'static str,
}

/// Every preference reef knows
pub const KEYS: &[Key] = &[Key {
    key: MODE,
    about: "The mode each node the loop takes is worked in: planned in plan mode, with the plan \
            put up for approval, or worked in auto mode, with no plan to approve",
    takes: &["plan", "auto"],
    default: "plan",
}];

/// The preference reef knows by a key, if it knows one
///
/// # Arguments
///
/// * `key` - The key
///
/// # Examples
///
/// ```
/// use reef_api::preference::{MODE, key};
///
/// assert_eq!(key(MODE).map(|known| known.default), Some("plan"));
/// assert!(key("colour").is_none());
/// ```
pub fn key(key: &str) -> Option<&'static Key> {
    KEYS.iter().find(|known| known.key == key)
}

/// Checks a key, and a value for it if one is given, against the preferences reef knows,
/// saying what it takes where it is refused
///
/// # Arguments
///
/// * `name` - The key
/// * `value` - The value to set it to, or `None` where it is cleared
///
/// # Examples
///
/// ```
/// use reef_api::preference::check;
///
/// assert!(check("mode", Some("auto")).is_ok());
/// assert!(check("mode", None).is_ok());
/// assert_eq!(
///     check("mode", Some("fast")).unwrap_err(),
///     "`mode` takes `plan` or `auto`, not `fast`"
/// );
/// assert_eq!(check("colour", None).unwrap_err(), "reef knows no preference `colour`: it knows `mode`");
/// ```
pub fn check(name: &str, value: Option<&str>) -> Result<&'static Key, String> {
    // a key reef knows, named with every key it does know where it isn't one
    let Some(known) = key(name) else {
        let keys = either(KEYS.iter().map(|known| known.key));
        return Err(format!(
            "reef knows no preference `{name}`: it knows {keys}"
        ));
    };
    // and a value that key takes
    match value {
        Some(value) if !known.takes.contains(&value) => Err(format!(
            "`{name}` takes {}, not `{value}`",
            either(known.takes.iter().copied())
        )),
        _ => Ok(known),
    }
}

/// Names a list of choices in backticks, the last two joined by "or"
///
/// # Arguments
///
/// * `choices` - The choices
fn either<'a, I: Iterator<Item = &'a str>>(choices: I) -> String {
    // each choice in backticks
    let quoted: Vec<String> = choices.map(|choice| format!("`{choice}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => "nothing".to_string(),
    }
}

/// The mode a node the loop takes is worked in, as the `mode` preference picks it
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkMode {
    /// Planned in plan mode, the plan put up for the user's approval before any work
    #[default]
    Plan,
    /// Worked in auto mode, with no plan to approve
    Auto,
}

impl WorkMode {
    /// The mode as the `mode` preference names it, which is also Claude Code's name for it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::preference::WorkMode;
    ///
    /// assert_eq!(WorkMode::Plan.claude(), "plan");
    /// assert_eq!(WorkMode::Auto.claude(), "auto");
    /// ```
    pub fn claude(self) -> &'static str {
        match self {
            WorkMode::Plan => "plan",
            WorkMode::Auto => "auto",
        }
    }

    /// The mode a value of the `mode` preference names, plan mode for any other
    ///
    /// # Arguments
    ///
    /// * `value` - The value
    pub fn of(value: &str) -> WorkMode {
        match value {
            "auto" => WorkMode::Auto,
            _ => WorkMode::Plan,
        }
    }
}

impl fmt::Display for WorkMode {
    /// Write the mode as a reader is told it: "plan mode" or "auto mode"
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} mode", self.claude())
    }
}

/// Where a preference was set: for everything the user works, a project or one plan of it
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "for", rename_all = "kebab-case")]
pub enum Scope {
    /// The user's own, for everything they work
    Own,
    /// An override for every plan of a project
    Project {
        /// The project's name
        project: String,
    },
    /// An override for one plan of a project
    Plan {
        /// The project the plan belongs to
        project: String,
        /// The plan's name within its project
        plan: String,
    },
}

impl Scope {
    /// An override for one plan
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan
    pub fn plan(plan: &PlanName) -> Scope {
        Scope::Plan {
            project: plan.project.clone(),
            plan: plan.plan.clone(),
        }
    }

    /// Whether a preference set here covers work in a place: the user's own covers
    /// everything, a project's its every plan, and a plan's itself
    ///
    /// # Arguments
    ///
    /// * `place` - Where the work is: in a plan, in a project whose plans no plan's override
    ///   names, or outside any project as [`Scope::Own`]
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::Scope;
    ///
    /// let reef = Scope::Project { project: "reef".to_string() };
    /// let central = Scope::plan(&"reef/central".parse().unwrap());
    /// assert!(reef.covers(&central) && Scope::Own.covers(&central));
    /// assert!(!central.covers(&reef) && !reef.covers(&Scope::Own));
    /// ```
    pub fn covers(&self, place: &Scope) -> bool {
        match (self, place) {
            (Scope::Own, _) => true,
            (Scope::Project { project }, Scope::Project { project: there })
            | (Scope::Project { project }, Scope::Plan { project: there, .. }) => project == there,
            (Scope::Plan { .. }, Scope::Plan { .. }) => self == place,
            (Scope::Project { .. } | Scope::Plan { .. }, _) => false,
        }
    }

    /// How specific it is, so the most specific of those that cover a plan wins
    fn rank(&self) -> u8 {
        match self {
            Scope::Own => 0,
            Scope::Project { .. } => 1,
            Scope::Plan { .. } => 2,
        }
    }
}

impl fmt::Display for Scope {
    /// Write where it was set as a reader is told it: "everything", a project's name, or a
    /// plan's `project/plan`
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Scope::Own => write!(f, "everything"),
            Scope::Project { project } => write!(f, "{project}"),
            Scope::Plan { project, plan } => write!(f, "{project}/{plan}"),
        }
    }
}

/// One preference a user set: its key, its value, and where and when it was set
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preference {
    /// The key
    pub key: String,
    /// The value it was set to
    pub value: String,
    /// Where it was set
    pub scope: Scope,
    /// When it was set, in milliseconds since the Unix epoch
    pub set_at: u64,
    /// Who set it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub set_by: Author,
}

/// A key's value for some work, and where it came from
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolved {
    /// The value
    pub value: String,
    /// Where it was set, or `None` for the key's default
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Scope>,
    /// Whether it was set for everyone working there, rather than by the user
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub everyone: bool,
}

/// Every preference one user set, their own and each override, and those set for everyone
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferences {
    /// Each one set, the user's own first, then each project's and each plan's, by key
    #[serde(default)]
    pub set: Vec<Preference>,
    /// Each one an admin set for everyone working a project or a plan (C151), each project's
    /// before its plans', by key
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub everyone: Vec<Preference>,
}

impl Preferences {
    /// The preference set for a key in one scope, if one was
    ///
    /// # Arguments
    ///
    /// * `key` - The key
    /// * `scope` - Where it was set
    pub fn find(&self, key: &str, scope: &Scope) -> Option<&Preference> {
        self.set
            .iter()
            .find(|set| set.key == key && set.scope == *scope)
    }

    /// The preference set for everyone for a key in one scope, if one was
    ///
    /// # Arguments
    ///
    /// * `key` - The key
    /// * `scope` - Where it was set, a project or a plan
    pub fn find_everyone(&self, key: &str, scope: &Scope) -> Option<&Preference> {
        self.everyone
            .iter()
            .find(|set| set.key == key && set.scope == *scope)
    }

    /// A key's value for work in a place: the user's most specific override that covers it,
    /// else the most specific one set for everyone that does, else the user's own, else the
    /// key's default
    ///
    /// # Arguments
    ///
    /// * `key` - The key, one of [`KEYS`]
    /// * `place` - Where the work is: a plan, a project, or [`Scope::Own`] outside any
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::preference::{Preference, Preferences, Scope};
    ///
    /// let set = |value: &str, scope| Preference {
    ///     key: "mode".to_string(),
    ///     value: value.to_string(),
    ///     scope,
    ///     set_at: 1,
    ///     set_by: Default::default(),
    /// };
    /// let reef = Scope::Project { project: "reef".to_string() };
    /// let central = Scope::plan(&"reef/central".parse().unwrap());
    /// let prefs = Preferences {
    ///     set: vec![set("auto", Scope::Own), set("plan", reef.clone())],
    ///     everyone: vec![set("auto", central.clone())],
    /// };
    /// // the user's project override wins over one set for everyone working the plan
    /// let found = prefs.value("mode", &central);
    /// assert_eq!((found.value.as_str(), found.from), ("plan", Some(reef)));
    /// // and outside the project the user's own holds
    /// assert_eq!(prefs.value("mode", &Scope::Own).value, "auto");
    /// // a key never set reads as its default
    /// assert_eq!(Preferences::default().value("mode", &central).value, "plan");
    /// ```
    pub fn value(&self, key: &str, place: &Scope) -> Resolved {
        // the user's own override, else everyone's, else the user's own for everything
        let found = most_specific(&self.set, key, place)
            .map(|set| (set, false))
            .or_else(|| most_specific(&self.everyone, key, place).map(|set| (set, true)))
            .or_else(|| self.find(key, &Scope::Own).map(|set| (set, false)));
        match found {
            Some((set, everyone)) => Resolved {
                value: set.value.clone(),
                from: Some(set.scope.clone()),
                everyone,
            },
            // else the key's default, which an unknown key has none of
            None => Resolved {
                value: self::key(key)
                    .map(|known| known.default.to_string())
                    .unwrap_or_default(),
                from: None,
                everyone: false,
            },
        }
    }

    /// The mode a node of a plan is worked in, as the `mode` preference picks it
    ///
    /// # Arguments
    ///
    /// * `plan` - The node's plan
    pub fn mode(&self, plan: &PlanName) -> WorkMode {
        WorkMode::of(&self.value(MODE, &Scope::plan(plan)).value)
    }

    /// Sets a preference, or clears it, returning whether anything changed
    ///
    /// One set for everyone is set among [`Preferences::everyone`], and any other among the
    /// user's own. The caller has checked the key and its value ([`check`]).
    ///
    /// # Arguments
    ///
    /// * `set` - What to set or clear
    /// * `at` - When, in milliseconds since the Unix epoch
    /// * `by` - Who sets it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::preference::{Preferences, Scope, SetPreference};
    ///
    /// let mut prefs = Preferences::default();
    /// let auto = SetPreference {
    ///     key: "mode".to_string(),
    ///     value: Some("auto".to_string()),
    ///     scope: Scope::Own,
    ///     everyone: false,
    /// };
    /// assert!(prefs.apply(&auto, 5, &Default::default()));
    /// // setting it to what it holds changes nothing
    /// assert!(!prefs.apply(&auto, 6, &Default::default()));
    /// // and clearing it falls back to the default
    /// assert!(prefs.apply(&SetPreference { value: None, ..auto }, 7, &Default::default()));
    /// assert_eq!(prefs.value("mode", &Scope::Own).value, "plan");
    /// ```
    pub fn apply(&mut self, set: &SetPreference, at: u64, by: &Author) -> bool {
        // one set for everyone among everyone's, any other among the user's own
        let list = match set.everyone {
            true => &mut self.everyone,
            false => &mut self.set,
        };
        apply_to(list, set, at, by)
    }
}

/// The most specific of a list's preferences for a key that covers some work, leaving out a
/// user's own for everything, which only a list of the user's holds
///
/// # Arguments
///
/// * `list` - The preferences
/// * `key` - The key
/// * `place` - Where the work is
fn most_specific<'a>(list: &'a [Preference], key: &str, place: &Scope) -> Option<&'a Preference> {
    list.iter()
        .filter(|set| set.key == key && set.scope != Scope::Own && set.scope.covers(place))
        .max_by_key(|set| set.scope.rank())
}

/// Sets a preference in a list, or clears it, returning whether anything changed
///
/// # Arguments
///
/// * `list` - The preferences, kept in order of scope then key
/// * `set` - What to set or clear
/// * `at` - When, in milliseconds since the Unix epoch
/// * `by` - Who sets it
fn apply_to(list: &mut Vec<Preference>, set: &SetPreference, at: u64, by: &Author) -> bool {
    // where the same key was set in the same scope, if it was
    let at_index = list
        .iter()
        .position(|kept| kept.key == set.key && kept.scope == set.scope);
    let changed = match (&set.value, at_index) {
        // the value it holds already changes nothing
        (Some(value), Some(index)) if list[index].value == *value => false,
        // a new value replaces the one set there
        (Some(value), Some(index)) => {
            list[index] = Preference {
                key: set.key.clone(),
                value: value.clone(),
                scope: set.scope.clone(),
                set_at: at,
                set_by: by.clone(),
            };
            true
        }
        // or is set there for the first time
        (Some(value), None) => {
            list.push(Preference {
                key: set.key.clone(),
                value: value.clone(),
                scope: set.scope.clone(),
                set_at: at,
                set_by: by.clone(),
            });
            true
        }
        // a clear drops it, and clearing one never set changes nothing
        (None, Some(index)) => {
            list.remove(index);
            true
        }
        (None, None) => false,
    };
    // kept in order: the user's own, then each project's and each plan's, by key
    list.sort_by(|a, b| (&a.scope, &a.key).cmp(&(&b.scope, &b.key)));
    changed
}

/// A request to set one of the caller's preferences, or clear it, or as an admin one for
/// everyone working a project or a plan
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetPreference {
    /// The key, one of [`KEYS`]
    pub key: String,
    /// The value to set it to, or `None` to clear it, falling back to the next one out
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Where it is set
    pub scope: Scope,
    /// Whether it is set for everyone working that project or plan, which only an admin may
    /// (C151), rather than for the caller alone
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub everyone: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A preference of `mode` set in a scope
    ///
    /// # Arguments
    ///
    /// * `value` - Its value
    /// * `scope` - Where it was set
    fn mode(value: &str, scope: Scope) -> Preference {
        Preference {
            key: MODE.to_string(),
            value: value.to_string(),
            scope,
            set_at: 1,
            set_by: Author::default(),
        }
    }

    /// The most specific preference that covers a plan wins, and clearing one falls back
    #[test]
    fn the_most_specific_wins_and_a_clear_falls_back() {
        // the user's own, a project's and a plan's
        let central: PlanName = "reef/central".parse().unwrap();
        let docs: PlanName = "reef/docs".parse().unwrap();
        let reef = Scope::Project {
            project: "reef".to_string(),
        };
        let mut prefs = Preferences {
            set: vec![
                mode("auto", Scope::Own),
                mode("plan", reef.clone()),
                mode("auto", Scope::plan(&central)),
            ],
            everyone: Vec::new(),
        };
        // the plan's wins for its own plan, the project's for another of its plans
        assert_eq!(prefs.mode(&central), WorkMode::Auto);
        assert_eq!(prefs.mode(&docs), WorkMode::Plan);
        // the user's own for another project's, and outside any plan
        assert_eq!(prefs.mode(&"shoal/main".parse().unwrap()), WorkMode::Auto);
        assert_eq!(prefs.value(MODE, &Scope::Own).from, Some(Scope::Own));
        // clearing the plan's falls back to the project's
        let clear = |scope| SetPreference {
            key: MODE.to_string(),
            value: None,
            scope,
            everyone: false,
        };
        assert!(prefs.apply(&clear(Scope::plan(&central)), 2, &Author::default()));
        let in_central = Scope::plan(&central);
        assert_eq!(prefs.value(MODE, &in_central).from, Some(reef.clone()));
        // then the project's to the user's own, then theirs to the default
        assert!(prefs.apply(&clear(reef), 3, &Author::default()));
        assert_eq!(prefs.mode(&central), WorkMode::Auto);
        assert!(prefs.apply(&clear(Scope::Own), 4, &Author::default()));
        assert_eq!(
            prefs.value(MODE, &in_central),
            Resolved {
                value: "plan".to_string(),
                from: None,
                everyone: false,
            }
        );
        assert!(prefs.set.is_empty());
    }

    /// Preferences are kept in order of scope, the user's own first
    #[test]
    fn preferences_are_kept_in_order_of_scope() {
        // set from the most specific out
        let mut prefs = Preferences::default();
        let plan = Scope::plan(&"reef/central".parse().unwrap());
        let project = Scope::Project {
            project: "reef".to_string(),
        };
        for scope in [plan.clone(), project.clone(), Scope::Own] {
            let set = SetPreference {
                key: MODE.to_string(),
                value: Some("auto".to_string()),
                scope,
                everyone: false,
            };
            prefs.apply(&set, 1, &Author::default());
        }
        // and listed from the least
        let scopes: Vec<&Scope> = prefs.set.iter().map(|set| &set.scope).collect();
        assert_eq!(scopes, [&Scope::Own, &project, &plan]);
    }

    /// A scope is spoken as a tagged object, and a preference with it
    #[test]
    fn scopes_are_spoken_tagged() {
        // the user's own, a project's and a plan's
        let own = serde_json::to_value(Scope::Own).unwrap();
        assert_eq!(own, serde_json::json!({ "for": "own" }));
        let plan = Scope::plan(&"reef/central".parse().unwrap());
        assert_eq!(
            serde_json::to_value(&plan).unwrap(),
            serde_json::json!({ "for": "plan", "project": "reef", "plan": "central" })
        );
        // a request to clear one leaves its value out
        let clear = SetPreference {
            key: MODE.to_string(),
            value: None,
            scope: plan,
            everyone: false,
        };
        let spoken = serde_json::to_value(&clear).unwrap();
        assert_eq!(
            spoken,
            serde_json::json!({
                "key": "mode",
                "scope": { "for": "plan", "project": "reef", "plan": "central" },
            })
        );
        assert_eq!(
            serde_json::from_value::<SetPreference>(spoken).unwrap(),
            clear
        );
        // and the modes by Claude Code's names
        assert_eq!(serde_json::to_value(WorkMode::Auto).unwrap(), "auto");
        assert_eq!(WorkMode::Auto.to_string(), "auto mode");
    }

    /// One set for everyone sits beneath a user's overrides and above their own for everything,
    /// and each clear falls back to the next one out
    #[test]
    fn everyones_sit_beneath_a_users_overrides() {
        // a user who prefers auto mode for everything, and plan mode for everyone working the
        // project and auto mode for everyone working its plan
        let central: PlanName = "reef/central".parse().unwrap();
        let docs: PlanName = "reef/docs".parse().unwrap();
        let reef = Scope::Project {
            project: "reef".to_string(),
        };
        let in_central = Scope::plan(&central);
        let mut prefs = Preferences {
            set: vec![mode("auto", Scope::Own)],
            everyone: vec![mode("plan", reef.clone()), mode("auto", in_central.clone())],
        };
        // everyone's for the plan wins in it, and everyone's for the project in another plan
        let found = prefs.value(MODE, &in_central);
        assert_eq!(
            (found.value.as_str(), found.from, found.everyone),
            ("auto", Some(in_central.clone()), true)
        );
        assert_eq!(prefs.mode(&docs), WorkMode::Plan);
        // both over the user's own, which holds in another project and outside any plan
        assert_eq!(prefs.mode(&"shoal/main".parse().unwrap()), WorkMode::Auto);
        assert!(!prefs.value(MODE, &Scope::Own).everyone);
        // a user's override for the project wins over everyone's for the plan, and a plan's
        // override of theirs over that
        let set = |value: Option<&str>, scope: &Scope, everyone| SetPreference {
            key: MODE.to_string(),
            value: value.map(str::to_string),
            scope: scope.clone(),
            everyone,
        };
        assert!(prefs.apply(&set(Some("plan"), &reef, false), 2, &Author::default()));
        assert_eq!(prefs.mode(&central), WorkMode::Plan);
        assert!(!prefs.value(MODE, &in_central).everyone);
        assert!(prefs.apply(
            &set(Some("auto"), &in_central, false),
            3,
            &Author::default()
        ));
        assert_eq!(prefs.mode(&central), WorkMode::Auto);
        assert_eq!(prefs.set.len(), 3);
        // clearing the user's overrides falls back to everyone's for the plan
        assert!(prefs.apply(&set(None, &in_central, false), 4, &Author::default()));
        assert!(prefs.apply(&set(None, &reef, false), 5, &Author::default()));
        assert!(prefs.value(MODE, &in_central).everyone);
        // then everyone's for the plan to everyone's for the project
        assert!(prefs.apply(&set(None, &in_central, true), 6, &Author::default()));
        let found = prefs.value(MODE, &in_central);
        assert_eq!(
            (found.value.as_str(), found.from, found.everyone),
            ("plan", Some(reef.clone()), true)
        );
        // then to the user's own, then to the default
        assert!(prefs.apply(&set(None, &reef, true), 7, &Author::default()));
        assert_eq!(prefs.value(MODE, &in_central).from, Some(Scope::Own));
        assert!(prefs.apply(&set(None, &Scope::Own, false), 8, &Author::default()));
        assert_eq!(prefs.value(MODE, &in_central).from, None);
        assert!(prefs.set.is_empty() && prefs.everyone.is_empty());
        // and none set for everyone, nor a request for one's own, says so on the wire
        let spoken = serde_json::to_value(&prefs).unwrap();
        assert_eq!(spoken, serde_json::json!({ "set": [] }));
        let own = serde_json::to_value(set(None, &Scope::Own, false)).unwrap();
        assert_eq!(own.get("everyone"), None);
        let everyone = serde_json::to_value(set(None, &reef, true)).unwrap();
        assert_eq!(everyone["everyone"], true);
    }
}
