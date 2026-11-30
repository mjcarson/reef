//! Kinds of nodes in the viewers: which kinds the reader shows in full, and the toolbar's chips
//! that mute the rest (C147). Pure, so it is tested natively.
//!
//! A kind switched off is muted, not hidden: the view's root takes `reef-mute-<kind>`, and CSS
//! fades each box of that kind and each arrow whose two ends are muted. So muting needs no new
//! layout, and a muted node can still be clicked, opened and searched.

use crate::markup::esc;
use reef_model::Graph;
use reef_model::kind::KINDS;

/// Which kinds of nodes are shown in full, in [`KINDS`] order, every kind tracked whether a
/// plan has it or not
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindFilter(pub [bool; KINDS.len()]);

impl Default for KindFilter {
    /// Every kind shown in full
    fn default() -> Self {
        KindFilter([true; KINDS.len()])
    }
}

impl KindFilter {
    /// Where the filter is kept: one for every view, on every page of the book
    pub const STORAGE_KEY: &'static str = "reef:kinds";

    /// Whether a kind is shown in full, or muted
    ///
    /// # Arguments
    ///
    /// * `key` - The kind's key, such as `feature`; a word that names no kind is shown
    pub fn shows(&self, key: &str) -> bool {
        index(key).is_none_or(|i| self.0[i])
    }

    /// This filter with a kind switched on or off
    ///
    /// # Arguments
    ///
    /// * `key` - The kind's key; a word that names no kind changes nothing
    pub fn toggled(mut self, key: &str) -> KindFilter {
        // flip the kind's own switch, leaving every other kind's as it was
        if let Some(i) = index(key) {
            self.0[i] = !self.0[i];
        }
        self
    }

    /// The kinds shown, as stored: `feature,issue,docs`
    pub fn to_stored(self) -> String {
        KINDS
            .iter()
            .zip(self.0)
            .filter(|(_, on)| *on)
            .map(|(key, _)| *key)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// A filter as stored, each word that names no kind ignored
    ///
    /// # Arguments
    ///
    /// * `stored` - The kinds shown, as [`KindFilter::to_stored`] writes them
    pub fn from_stored(stored: &str) -> KindFilter {
        // every kind is muted but those the stored list names
        let mut f = KindFilter([false; KINDS.len()]);
        for i in stored.split(',').filter_map(|word| index(word.trim())) {
            f.0[i] = true;
        }
        f
    }

    /// The kinds a view mutes: those its plan has that are switched off, so a stored kind the
    /// plan lacks is ignored
    ///
    /// # Arguments
    ///
    /// * `present` - The plan's kinds, as [`of_plan`] lists them
    pub fn muted(&self, present: &[&'static str]) -> Vec<&'static str> {
        present
            .iter()
            .copied()
            .filter(|key| !self.shows(key))
            .collect()
    }
}

/// Where a kind's switch is in a [`KindFilter`], or `None` for a word that names no kind
///
/// # Arguments
///
/// * `key` - The kind's key
fn index(key: &str) -> Option<usize> {
    KINDS.iter().position(|kind| *kind == key)
}

/// The kinds a plan's nodes have, in [`KINDS`] order, generic among them if any node names no
/// kind
///
/// # Arguments
///
/// * `g` - The plan
pub fn of_plan(g: &Graph) -> Vec<&'static str> {
    // which of the kinds any node is of
    let mut has = [false; KINDS.len()];
    for i in 0..g.len() {
        if let Some(at) = index(g.node(i).kind.as_str()) {
            has[at] = true;
        }
    }
    KINDS
        .iter()
        .zip(has)
        .filter(|(_, has)| *has)
        .map(|(key, _)| *key)
        .collect()
}

/// The kind a `data-act="kind:<key>"` names, or `None` for another act
///
/// # Arguments
///
/// * `act` - The act a button names
pub fn act_kind(act: &str) -> Option<&'static str> {
    let key = act.strip_prefix("kind:")?;
    KINDS.iter().copied().find(|kind| *kind == key)
}

/// A kind's name, as its chip says it: `Feature`
///
/// # Arguments
///
/// * `key` - The kind's key
pub fn label(key: &str) -> &'static str {
    reef_model::NodeKind::parse(key).map_or("Generic", |kind| kind.label())
}

/// A kind's name in the plural, as its chip's tooltip says it: `features`
///
/// # Arguments
///
/// * `key` - The kind's key
pub fn plural_label(key: &str) -> &'static str {
    match key {
        "feature" => "features",
        "issue" => "issues",
        "optimization" => "optimizations",
        "spike" => "spikes",
        "question" => "questions",
        "milestone" => "milestones",
        "refactor" => "refactors",
        "docs" => "docs",
        "chore" => "chores",
        _ => "generic nodes",
    }
}

/// A chip's tooltip, which says what pressing it does: `Mute features`
///
/// # Arguments
///
/// * `key` - The kind's key
/// * `on` - Whether the kind is shown in full now
pub fn chip_title(key: &str, on: bool) -> String {
    format!("{} {}", if on { "Mute" } else { "Show" }, plural_label(key))
}

/// One chip: mutes or shows kind `key` in every view, in the kind's colour
///
/// # Arguments
///
/// * `key` - The kind's key
/// * `on` - Whether the kind is shown in full now
pub fn chip(key: &str, on: bool) -> String {
    format!(
        r#"<button class="reef-kind-chip kind-{key}{cls}" data-act="kind:{key}" aria-pressed="{on}" title="{title}">{label}</button>"#,
        key = esc(key),
        cls = if on { " on" } else { "" },
        title = chip_title(key, on),
        label = label(key),
    )
}

/// The toolbar's chips, one for each kind the plan has, or nothing when every node is generic
///
/// # Arguments
///
/// * `present` - The plan's kinds, as [`of_plan`] lists them
/// * `f` - Which kinds are shown in full
pub fn toolbar(present: &[&'static str], f: &KindFilter) -> String {
    // a plan of generic nodes alone has nothing to tell apart
    if present.iter().all(|key| *key == "generic") {
        return String::new();
    }
    let chips: String = present.iter().map(|key| chip(key, f.shows(key))).collect();
    format!(
        r#"<span class="reef-kind-filter" role="group" aria-label="Kinds of nodes shown">{chips}</span>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use reef_model::{Node, NodeKind, Numbered};

    /// A plan of a feature, an issue and an untyped node
    fn plan() -> Graph {
        let mk = |id: &str, kind: NodeKind| Node {
            id: id.into(),
            title: id.into(),
            kind,
            ..Node::default()
        };
        let numbered = |number| Numbered {
            number: Some(number),
            name: None,
        };
        let (g, problems) = Graph::build(vec![
            mk("i", NodeKind::Issue(numbered(2))),
            mk("f", NodeKind::Feature(numbered(1))),
            mk("n", NodeKind::Generic),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        g
    }

    /// The filter toggles one kind alone, is stored as the kinds shown and reads back, and a
    /// stored word that names no kind is ignored
    #[test]
    fn the_filter_toggles_and_is_stored() {
        // every kind is shown at first, and a toggle mutes one kind alone
        let f = KindFilter::default().toggled("issue");
        assert!(!f.shows("issue") && f.shows("feature") && f.shows("generic"));
        assert_eq!(f.toggled("issue"), KindFilter::default());
        // stored as the kinds shown, every kind's switch kept, and read back
        assert_eq!(
            f.to_stored(),
            "feature,optimization,spike,question,milestone,refactor,docs,chore,generic"
        );
        assert_eq!(KindFilter::from_stored(&f.to_stored()), f);
        assert_eq!(
            KindFilter::from_stored(""),
            KindFilter([false; KINDS.len()])
        );
        // a word that names no kind is ignored when read and changes nothing when toggled
        assert_eq!(
            KindFilter::from_stored(" feature ,epic"),
            KindFilter::from_stored("feature")
        );
        assert_eq!(KindFilter::default().toggled("epic"), KindFilter::default());
        assert!(KindFilter::from_stored("").shows("epic"));
    }

    /// A view mutes only the kinds its plan has, so a stored kind the plan lacks is ignored
    #[test]
    fn a_stored_kind_the_plan_lacks_is_ignored() {
        let g = plan();
        let present = of_plan(&g);
        // the plan's kinds in the reference's order, generic for its untyped node
        assert_eq!(present, vec!["feature", "issue", "generic"]);
        // spikes are muted as stored, but the plan has none, so only issues are muted
        let f = KindFilter::from_stored("feature,generic");
        assert_eq!(f.muted(&present), vec!["issue"]);
        // and the chips are the plan's kinds alone
        let bar = toolbar(&present, &f);
        assert_eq!(bar.matches("reef-kind-chip").count(), 3, "{bar}");
        assert!(!bar.contains("kind:spike"), "{bar}");
    }

    /// Each chip says its kind, whether it is on, and what pressing it does, and a plan of
    /// generic nodes alone draws none
    #[test]
    fn the_chips() {
        let f = KindFilter::default().toggled("issue");
        assert_eq!(
            chip("feature", true),
            r#"<button class="reef-kind-chip kind-feature on" data-act="kind:feature" aria-pressed="true" title="Mute features">Feature</button>"#
        );
        let bar = toolbar(&["feature", "issue", "generic"], &f);
        assert!(
            bar.starts_with(r#"<span class="reef-kind-filter" role="group""#),
            "{bar}"
        );
        assert!(bar.contains(r#"class="reef-kind-chip kind-issue" data-act="kind:issue" aria-pressed="false" title="Show issues">Issue<"#), "{bar}");
        assert!(
            bar.contains(r#"title="Mute generic nodes">Generic<"#),
            "{bar}"
        );
        assert_eq!(toolbar(&["generic"], &f), "");
        assert_eq!(toolbar(&[], &f), "");
        // a chip's act names its kind, and no other act does
        assert_eq!(act_kind("kind:optimization"), Some("optimization"));
        assert_eq!(act_kind("kind:epic"), None);
        assert_eq!(act_kind("acc:unit"), None);
    }
}
