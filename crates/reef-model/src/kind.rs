//! What kind of work a node is: a feature, an issue, an optimization, a spike, a question or a
//! milestone, each with a number and a name, or a refactor, docs, a chore or generic work
//!
//! A node writes its kind in a short form, `kind: feature`, whose number is taken from the id's
//! digits (C138 is Feature 138) and whose name from its title with a leading id dropped, or in a
//! long form that gives either, `kind: { issue: 346, name: Paced reads go out together }`. A kind
//! is written back in the short form when its number and name are those defaults, and a node
//! that names none is generic, writing no `kind` at all.
//!
//! [`numbered_by`] reads the kind shoal's books number their work by from a node's title or id
//! (`Item 346: …`, `O171 …`, `F125. …`, an id like `X17`), for `reef node kinds` to propose.

use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Each kind's key, in the order the reference lists them
pub const KINDS: [&str; 10] = [
    "feature",
    "issue",
    "optimization",
    "spike",
    "question",
    "milestone",
    "refactor",
    "docs",
    "chore",
    "generic",
];

/// What breaks a leading id from the rest of a title, beside whitespace
const SEPARATORS: [char; 5] = ['.', ':', '-', '–', '—'];

/// What kind of work a node is, as written, or resolved against its id and title
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum NodeKind {
    /// Something the plan delivers: a capability its users or callers get
    Feature(Numbered),
    /// A bug or known issue, found and then fixed
    Issue(Numbered),
    /// Work that makes something faster or cheaper without changing what it does
    Optimization(Numbered),
    /// An investigation that answers what the plan can't decide without it
    Spike(Numbered),
    /// A question the plan decides
    Question(Numbered),
    /// A body of work delivered together, most often a group
    Milestone(Numbered),
    /// A change to how the code is laid out that changes nothing it does
    Refactor,
    /// Writing or fixing documentation
    Docs,
    /// Upkeep: builds, dependencies, tooling and the like
    Chore,
    /// Work that names no kind
    #[default]
    Generic,
}

/// A numbered kind's number and name, each taken from its node's id and title unless written
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Numbered {
    /// The kind's number, or `None` to take it from the id's digits
    pub number: Option<u32>,
    /// The node's name, or `None` to take it from its title
    pub name: Option<String>,
}

impl NodeKind {
    /// The kind an author's word names, with no number or name written, or `None` for a word
    /// that names no kind
    ///
    /// # Arguments
    ///
    /// * `word` - The kind's key as written, in any case, or one of its aliases
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NodeKind;
    ///
    /// assert_eq!(NodeKind::parse("Bug").map(|kind| kind.as_str()), Some("issue"));
    /// assert_eq!(NodeKind::parse("epic"), None);
    /// ```
    pub fn parse(word: &str) -> Option<NodeKind> {
        // a numbered kind takes its number and name from its node until either is written
        let numbered = Numbered::default();
        Some(match word.trim().to_ascii_lowercase().as_str() {
            "feature" => NodeKind::Feature(numbered),
            "issue" | "bug" | "fix" => NodeKind::Issue(numbered),
            "optimization" | "optimisation" => NodeKind::Optimization(numbered),
            "spike" => NodeKind::Spike(numbered),
            "question" => NodeKind::Question(numbered),
            "milestone" => NodeKind::Milestone(numbered),
            "refactor" => NodeKind::Refactor,
            "docs" | "doc" => NodeKind::Docs,
            "chore" => NodeKind::Chore,
            "generic" => NodeKind::Generic,
            _ => return None,
        })
    }

    /// The kind's key, as a node's `kind` writes it
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeKind::Feature(_) => "feature",
            NodeKind::Issue(_) => "issue",
            NodeKind::Optimization(_) => "optimization",
            NodeKind::Spike(_) => "spike",
            NodeKind::Question(_) => "question",
            NodeKind::Milestone(_) => "milestone",
            NodeKind::Refactor => "refactor",
            NodeKind::Docs => "docs",
            NodeKind::Chore => "chore",
            NodeKind::Generic => "generic",
        }
    }

    /// The kind's name, as a reader sees it before its number
    pub fn label(&self) -> &'static str {
        match self {
            NodeKind::Feature(_) => "Feature",
            NodeKind::Issue(_) => "Issue",
            NodeKind::Optimization(_) => "Optimization",
            NodeKind::Spike(_) => "Spike",
            NodeKind::Question(_) => "Question",
            NodeKind::Milestone(_) => "Milestone",
            NodeKind::Refactor => "Refactor",
            NodeKind::Docs => "Docs",
            NodeKind::Chore => "Chore",
            NodeKind::Generic => "Generic",
        }
    }

    /// A numbered kind's number and name, or `None` for a kind with neither
    pub fn numbered(&self) -> Option<&Numbered> {
        match self {
            NodeKind::Feature(numbered)
            | NodeKind::Issue(numbered)
            | NodeKind::Optimization(numbered)
            | NodeKind::Spike(numbered)
            | NodeKind::Question(numbered)
            | NodeKind::Milestone(numbered) => Some(numbered),
            NodeKind::Refactor | NodeKind::Docs | NodeKind::Chore | NodeKind::Generic => None,
        }
    }

    /// A numbered kind's number and name, to fill in or tidy, or `None` for a kind with neither
    pub fn numbered_mut(&mut self) -> Option<&mut Numbered> {
        match self {
            NodeKind::Feature(numbered)
            | NodeKind::Issue(numbered)
            | NodeKind::Optimization(numbered)
            | NodeKind::Spike(numbered)
            | NodeKind::Question(numbered)
            | NodeKind::Milestone(numbered) => Some(numbered),
            NodeKind::Refactor | NodeKind::Docs | NodeKind::Chore | NodeKind::Generic => None,
        }
    }

    /// The kind's number, written or resolved, if it has one
    pub fn number(&self) -> Option<u32> {
        self.numbered().and_then(|numbered| numbered.number)
    }

    /// The node's name, written or resolved, if its kind is numbered and has one
    pub fn name(&self) -> Option<&str> {
        self.numbered()
            .and_then(|numbered| numbered.name.as_deref())
    }

    /// Whether this is the kind of a node that names none
    pub fn is_generic(&self) -> bool {
        *self == NodeKind::Generic
    }

    /// This kind with the number and name it doesn't write filled in: the number from the id's
    /// digits and the name from the title, with a leading id dropped
    ///
    /// A number stays `None` when the id has no digits, which [`Graph::build`] reports.
    ///
    /// [`Graph::build`]: crate::Graph::build
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    /// * `title` - The node's title, as it is shown
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NodeKind;
    ///
    /// let kind = NodeKind::parse("feature").unwrap().resolve("C138", "C138 A queued node's badge");
    /// assert_eq!((kind.number(), kind.name()), (Some(138), Some("A queued node's badge")));
    /// ```
    pub fn resolve(mut self, id: &str, title: &str) -> NodeKind {
        // only a numbered kind has a number and a name to fill in
        if let Some(numbered) = self.numbered_mut() {
            // the number from the id's digits, unless it is written
            if numbered.number.is_none() {
                numbered.number = id_number(id);
            }
            // and the name from the title, unless it is written
            if numbered.name.is_none() {
                numbered.name = Some(name_from_title(id, title));
            }
        }
        self
    }

    /// Drop a written number or name that is only what its node would give it, so the kind is
    /// written back in its short form when both are
    ///
    /// A name is kept when the node writes no title, since its title is then that name.
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    /// * `title` - The node's title, if it writes one
    pub fn tidy(&mut self, id: &str, title: Option<&str>) {
        // only a numbered kind writes a number or a name
        let Some(numbered) = self.numbered_mut() else {
            return;
        };
        // a number that is the id's own goes
        if numbered.number.is_some() && numbered.number == id_number(id) {
            numbered.number = None;
        }
        // and so does a name that is the written title's, with its leading id dropped
        if let (Some(name), Some(title)) = (&numbered.name, title)
            && *name == name_from_title(id, title)
        {
            numbered.name = None;
        }
    }

    /// The tag a text list prints before a node's name: its kind's label and its number
    /// (`Feature 138`), its label alone for an unnumbered kind, or `None` for a generic node
    pub fn tag(&self) -> Option<String> {
        match (self, self.number()) {
            // a generic node is tagged with nothing
            (NodeKind::Generic, _) => None,
            // a numbered kind with its number
            (_, Some(number)) => Some(format!("{} {number}", self.label())),
            // and any other with its label alone
            _ => Some(self.label().to_string()),
        }
    }

    /// A node as a text list prints it: its tag, then its name for a numbered kind or its title
    /// for any other, or the title alone for a generic node
    ///
    /// # Arguments
    ///
    /// * `title` - The node's title
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NodeKind;
    ///
    /// let kind = NodeKind::parse("feature").unwrap().resolve("C138", "A queued node's badge");
    /// assert_eq!(kind.listed("A queued node's badge"), "Feature 138 A queued node's badge");
    /// assert_eq!(NodeKind::Refactor.listed("C55 Split the store"), "Refactor C55 Split the store");
    /// assert_eq!(NodeKind::Generic.listed("central"), "central");
    /// ```
    pub fn listed(&self, title: &str) -> String {
        // a generic node is listed by its title alone
        let Some(tag) = self.tag() else {
            return title.to_string();
        };
        // a numbered kind names its node, and any other keeps the title
        let rest = self.name().unwrap_or(title);
        match rest.is_empty() {
            true => tag,
            false => format!("{tag} {rest}"),
        }
    }
}

/// The number a numbered kind takes from an id: its first run of digits, or `None` for an id
/// with none, or a run too long for a number
///
/// # Arguments
///
/// * `id` - The node's id
///
/// # Examples
///
/// ```
/// use reef_model::kind::id_number;
///
/// assert_eq!(id_number("C138"), Some(138));
/// assert_eq!(id_number("m23a"), Some(23));
/// assert_eq!(id_number("central"), None);
/// ```
pub fn id_number(id: &str) -> Option<u32> {
    // where the id's first digit is, if it has one
    let start = id.find(|c: char| c.is_ascii_digit())?;
    // and the run of digits from there
    let digits: String = id[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// The name a numbered kind takes from a title: the title with a leading copy of its node's id
/// dropped, with the `.`, `:` or dash and the spaces after it, or the whole title when that
/// would leave nothing
///
/// # Arguments
///
/// * `id` - The node's id
/// * `title` - The node's title
///
/// # Examples
///
/// ```
/// use reef_model::kind::name_from_title;
///
/// assert_eq!(name_from_title("C145", "C145 A node's kind"), "A node's kind");
/// assert_eq!(name_from_title("F125", "F125. Archive reads in runs"), "Archive reads in runs");
/// assert_eq!(name_from_title("C14", "C145 is not C14"), "C145 is not C14");
/// ```
pub fn name_from_title(id: &str, title: &str) -> String {
    let title = title.trim();
    // whether a character breaks the id from what follows it
    let breaks = |c: char| c.is_whitespace() || SEPARATORS.contains(&c);
    // what follows the title's opening id, in any case, when a break follows it
    let rest = title
        .get(..id.len())
        .filter(|head| !id.is_empty() && head.eq_ignore_ascii_case(id))
        .map(|_| &title[id.len()..])
        .filter(|rest| rest.is_empty() || rest.starts_with(breaks));
    // the rest with its breaks dropped, or the whole title when there is no rest
    match rest.map(|rest| rest.trim_start_matches(breaks)) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => title.to_string(),
    }
}

/// The kind a letter of shoal's numbering names: `I` an issue, `F` a feature, `O` an
/// optimization, `X` a spike, `Q` a question and `M` a milestone
///
/// # Arguments
///
/// * `letter` - The letter a number opens with
fn lettered(letter: char) -> Option<NodeKind> {
    // a numbered kind, its number and name left to be written
    let numbered = Numbered::default();
    Some(match letter {
        'I' => NodeKind::Issue(numbered),
        'F' => NodeKind::Feature(numbered),
        'O' => NodeKind::Optimization(numbered),
        'X' => NodeKind::Spike(numbered),
        'Q' => NodeKind::Question(numbered),
        'M' => NodeKind::Milestone(numbered),
        _ => return None,
    })
}

/// The kind and number that open some text in shoal's numbering, `Item 346` or a letter and its
/// digits (`F125`), and what follows the digits, or `None` for text that opens with neither
///
/// # Arguments
///
/// * `text` - The text to read, such as a title or an id
fn numbering(text: &str) -> Option<(NodeKind, u32, &str)> {
    // `Item` and whitespace open an issue's number, and any other number opens with a letter
    let (kind, digits) = match text.strip_prefix("Item") {
        Some(rest) if rest.starts_with(char::is_whitespace) => {
            (NodeKind::Issue(Numbered::default()), rest.trim_start())
        }
        _ => {
            let mut chars = text.chars();
            let kind = lettered(chars.next()?)?;
            (kind, chars.as_str())
        }
    };
    // the number is the run of digits after it, which must have one
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    let number = digits[..end].parse().ok()?;
    Some((kind, number, &digits[end..]))
}

/// The kind a node's numbering names, as shoal's books number their work, with its number and
/// name written, or `None` for a node numbered by neither its title nor its id
///
/// A title that opens with `Item 346`, or with `I`, `F`, `O`, `X`, `Q` or `M` and a number, and
/// then ends or breaks (`F125.`, `O171 `, `Item 346:`), names an issue, a feature, an
/// optimization, a spike, a question or a milestone of that number, named by the rest of the
/// title. Else an id that is such a letter and number alone (`X17`) names one, named by the
/// title with any copy of the id dropped. A name left empty is `None`.
///
/// # Arguments
///
/// * `id` - The node's id
/// * `title` - The node's title, empty if it writes none
///
/// # Examples
///
/// ```
/// use reef_model::kind::numbered_by;
///
/// let kind = numbered_by("C12", "Item 346: Paced reads").unwrap();
/// assert_eq!((kind.as_str(), kind.number(), kind.name()), ("issue", Some(346), Some("Paced reads")));
/// let kind = numbered_by("X17", "Paced scans").unwrap();
/// assert_eq!((kind.as_str(), kind.number(), kind.name()), ("spike", Some(17), Some("Paced scans")));
/// assert_eq!(numbered_by("C150", "Kinds read from numbered titles"), None);
/// ```
pub fn numbered_by(id: &str, title: &str) -> Option<NodeKind> {
    let title = title.trim();
    // whether a character breaks a number from what follows it
    let breaks = |c: char| c.is_whitespace() || SEPARATORS.contains(&c);
    // a title opening with a number that a break follows names its kind, the rest its name
    let from_title = numbering(title)
        .filter(|(_, _, rest)| rest.is_empty() || rest.starts_with(breaks))
        .map(|(kind, number, rest)| (kind, number, rest.trim_start_matches(breaks).to_string()));
    // else an id that is a number alone, named by the title with any copy of the id dropped
    let (mut kind, number, name) = match from_title {
        Some(found) => found,
        None => {
            let (kind, number, _) = numbering(id).filter(|(_, _, rest)| rest.is_empty())?;
            (kind, number, name_from_title(id, title))
        }
    };
    // the number and name written into the kind, an empty name as none
    if let Some(numbered) = kind.numbered_mut() {
        *numbered = Numbered {
            number: Some(number),
            name: (!name.is_empty()).then_some(name),
        };
    }
    Some(kind)
}

/// The message for a word that names no kind, listing the kinds
///
/// # Arguments
///
/// * `word` - The word as written
pub fn unknown(word: &str) -> String {
    // the kinds in the reference's order, the last after an "or"
    let (last, rest) = KINDS.split_last().expect("there are kinds");
    format!(
        "`{word}` is not a kind: a node's kind is {} or {last}",
        rest.join(", ")
    )
}

impl<'de> Deserialize<'de> for NodeKind {
    /// Read a kind from its short form, a word, or its long form, a map of one numbered kind's
    /// key, holding its number or nothing, and its `name`
    ///
    /// # Arguments
    ///
    /// * `d` - The deserializer to read the kind from
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // read it as whichever form it is written in, so a problem is told at its own line
        d.deserialize_any(KindVisitor)
    }
}

/// Reads a kind in either of its forms
struct KindVisitor;

impl<'de> Visitor<'de> for KindVisitor {
    type Value = NodeKind;

    /// Say what a kind is written as, for a value of another type
    ///
    /// # Arguments
    ///
    /// * `f` - Where to write it
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a kind: a word such as `feature`, or a map such as `{ issue: 346, name: … }`")
    }

    /// Read the short form, the kind's key alone
    ///
    /// # Arguments
    ///
    /// * `word` - The word written
    fn visit_str<E: de::Error>(self, word: &str) -> Result<NodeKind, E> {
        NodeKind::parse(word).ok_or_else(|| E::custom(unknown(word)))
    }

    /// Read the long form: one numbered kind's key, holding its number or nothing, and `name`
    ///
    /// # Arguments
    ///
    /// * `map` - The map written
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<NodeKind, A::Error> {
        use de::Error;
        use serde_json::Value as J;
        // the kind with the number its key holds, and the name beside it
        let mut kind: Option<(NodeKind, Option<u32>)> = None;
        let mut name = None;
        while let Some(key) = map.next_key::<String>()? {
            // the name is text, or nothing
            if key == "name" {
                name = match map.next_value::<J>()? {
                    J::Null => None,
                    J::String(text) => Some(text),
                    _ => return Err(A::Error::custom("a kind's `name` is text")),
                };
                continue;
            }
            // any other key names the kind, and only one may
            let found = NodeKind::parse(&key).ok_or_else(|| A::Error::custom(unknown(&key)))?;
            if kind.is_some() {
                return Err(A::Error::custom(
                    "a kind's map names one kind, and `name` beside it",
                ));
            }
            // holding its number, a whole number, or nothing to take it from the id
            let number = match map.next_value::<J>()? {
                J::Null => None,
                J::Number(number) => match number.as_u64().and_then(|n| u32::try_from(n).ok()) {
                    Some(number) => Some(number),
                    None => {
                        return Err(A::Error::custom(format!(
                            "`{key}: {number}`: a kind's number is a whole number, 0 or more"
                        )));
                    }
                },
                _ => {
                    return Err(A::Error::custom(format!(
                        "`{key}:` holds the kind's number"
                    )));
                }
            };
            kind = Some((found, number));
        }
        // the map must name its kind
        let Some((mut kind, number)) = kind else {
            return Err(A::Error::custom(
                "a kind's map names its kind, such as `{ issue: 346, name: … }`",
            ));
        };
        // and only a numbered kind takes a number or a name
        let key = kind.as_str();
        let Some(numbered) = kind.numbered_mut() else {
            return Err(A::Error::custom(format!(
                "`{key}` takes no number or name: write `kind: {key}`"
            )));
        };
        *numbered = Numbered { number, name };
        Ok(kind)
    }
}

impl Serialize for NodeKind {
    /// Write a kind in its short form when it writes no number or name, and in its long form,
    /// with only what it writes, when it does
    ///
    /// # Arguments
    ///
    /// * `s` - The serializer to write the kind to
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.numbered() {
            // a number or a name written takes the long form
            Some(Numbered { number, name }) if number.is_some() || name.is_some() => {
                let mut map = s.serialize_map(None)?;
                // the kind's key holds its number, or nothing for the id's
                map.serialize_entry(self.as_str(), number)?;
                // then its name, if it is written
                if let Some(name) = name {
                    map.serialize_entry("name", name)?;
                }
                map.end()
            }
            // any other is its key alone
            _ => s.serialize_str(self.as_str()),
        }
    }
}

#[cfg(all(test, feature = "parse"))]
mod tests {
    use super::*;
    use crate::NodeSpec;

    /// Read a node's YAML, which must parse
    ///
    /// # Arguments
    ///
    /// * `yaml` - The node's YAML
    fn spec(yaml: &str) -> NodeSpec {
        NodeSpec::from_yaml(yaml).unwrap_or_else(|error| panic!("{yaml}: {error:?}"))
    }

    /// A plan of one node, built, which must have no problems
    ///
    /// # Arguments
    ///
    /// * `yaml` - The node's YAML
    fn built(yaml: &str) -> crate::Graph {
        // the node kept as a plan keeps it, with no body
        let record = crate::Record {
            spec: spec(yaml),
            body: String::new(),
            order: 0,
            origin: crate::Origin::default(),
        };
        let (graph, problems) = crate::Graph::build(crate::nodes_from_records(vec![record]));
        assert!(problems.is_empty(), "{yaml}: {problems:?}");
        graph
    }

    /// A node's kind resolved as the graph resolves it
    ///
    /// # Arguments
    ///
    /// * `yaml` - The node's YAML
    fn resolved(yaml: &str) -> NodeKind {
        built(yaml).node(0).kind.clone()
    }

    /// `kind: feature` takes its number from the id's digits and its name from the title, with a
    /// leading id dropped
    #[test]
    fn the_short_form_takes_the_ids_number_and_the_titles_name() {
        // the number is the id's digits, and the name the title with its id dropped
        let kind = resolved("id: C138\nkind: feature\ntitle: C138 A queued node's badge\n");
        assert_eq!(kind.as_str(), "feature");
        assert_eq!(
            (kind.number(), kind.name()),
            (Some(138), Some("A queued node's badge"))
        );
        assert_eq!(kind.tag().as_deref(), Some("Feature 138"));
        // a title that is the name alone is the name
        let kind = resolved("id: X4\nkind: spike\ntitle: Paced reads\n");
        assert_eq!((kind.number(), kind.name()), (Some(4), Some("Paced reads")));
        // a leading id is dropped in any case, with what breaks it from the name
        assert_eq!(
            resolved("id: f125\nkind: feature\ntitle: 'F125. Archive reads'\n").name(),
            Some("Archive reads")
        );
        assert_eq!(
            resolved("id: m16\nkind: milestone\ntitle: 'M16: Nodes'\n").name(),
            Some("Nodes")
        );
        // a title that only starts with the id's text keeps it
        assert_eq!(
            resolved("id: C14\nkind: feature\ntitle: C145 Kinds\n").name(),
            Some("C145 Kinds")
        );
        // the first run of digits is the number
        assert_eq!(resolved("id: m23a\nkind: question\n").number(), Some(23));
        // a node with no title is named by its id
        assert_eq!(resolved("id: C7\nkind: chore\n"), NodeKind::Chore);
        assert_eq!(resolved("id: C7\nkind: feature\n").name(), Some("C7"));
    }

    /// `kind: { issue: 346, name: … }` gives the number and the name, and either alone the one
    #[test]
    fn the_long_form_gives_both() {
        // a number and a name written are the kind's
        let yaml = "id: I346\nkind: { issue: 346, name: Paced reads go out together }\n";
        let kind = resolved(yaml);
        assert_eq!(
            (kind.as_str(), kind.number(), kind.name()),
            ("issue", Some(346), Some("Paced reads go out together"))
        );
        // and a node with no title takes the name as its title
        assert_eq!(built(yaml).node(0).title, "Paced reads go out together");
        // a number alone takes the name from the title, and a name alone the number from the id
        let kind = resolved("id: C1\ntitle: C1 Rows\nkind: { optimization: 171 }\n");
        assert_eq!((kind.number(), kind.name()), (Some(171), Some("Rows")));
        let kind = resolved("id: C1\ntitle: C1 Rows\nkind: { feature: ~, name: Pages }\n");
        assert_eq!((kind.number(), kind.name()), (Some(1), Some("Pages")));
        // a number gives a node with no digits its own
        assert_eq!(
            resolved("id: central\nkind: { milestone: 0 }\n").number(),
            Some(0)
        );
    }

    /// Each kind's key reads in any case, and so does each alias
    #[test]
    fn every_kind_and_alias_reads() {
        // each key reads as its kind, in any case
        for key in KINDS {
            let kind = NodeKind::parse(&key.to_uppercase()).unwrap_or_else(|| panic!("{key}"));
            assert_eq!(kind.as_str(), key);
        }
        // and each alias as the kind it stands for
        for (alias, key) in [
            ("bug", "issue"),
            ("fix", "issue"),
            ("optimisation", "optimization"),
            ("doc", "docs"),
        ] {
            assert_eq!(
                NodeKind::parse(alias).map(|kind| kind.as_str()),
                Some(key),
                "{alias}"
            );
        }
        // six are numbered and four are not
        let numbered = KINDS
            .iter()
            .filter(|key| NodeKind::parse(key).unwrap().numbered().is_some())
            .count();
        assert_eq!(numbered, 6);
    }

    /// A word that is no kind, and a long form that is malformed, are refused as they are read
    #[test]
    fn what_is_not_a_kind_is_refused() {
        // a word that is no kind is refused at its line, naming the kinds
        let error = NodeSpec::from_yaml("id: C1\nkind: epic\n").unwrap_err();
        assert_eq!(error.line, Some(2), "{error:?}");
        assert!(error.message.contains("`epic` is not a kind"), "{error:?}");
        assert!(error.message.contains("feature, issue, optimization, spike, question, milestone, refactor, docs, chore or generic"), "{error:?}");
        // as is a map naming no kind, or one that isn't
        for (yaml, says) in [
            ("kind: { epic: 3 }", "`epic` is not a kind"),
            ("kind: { name: Rows }", "names its kind"),
            ("kind: { feature: 1, issue: 2 }", "names one kind"),
            (
                "kind: { refactor: 3 }",
                "`refactor` takes no number or name",
            ),
            ("kind: { feature: -1 }", "a whole number"),
            ("kind: { feature: 1.5 }", "a whole number"),
            ("kind: { feature: 4294967296 }", "a whole number"),
            ("kind: { feature: one }", "holds the kind's number"),
            ("kind: { feature: 1, name: [a] }", "`name` is text"),
            ("kind: [feature]", "expected a kind"),
        ] {
            let error = NodeSpec::from_yaml(&format!("id: C1\n{yaml}\n")).unwrap_err();
            assert!(error.message.contains(says), "{yaml}: {error:?}");
        }
    }

    /// A kind reads back as written, in its short form when its number and name are the
    /// defaults, and a node with none writes no `kind`
    #[test]
    fn a_kind_reads_back_as_written() {
        // the short form stays short, written just after the id
        let yaml = "id: C138\nkind: feature\ntitle: A queued node's badge\n";
        assert_eq!(spec(yaml).to_yaml(), yaml);
        assert_eq!(
            spec("id: C55\nkind: refactor\n").to_yaml(),
            "id: C55\nkind: refactor\n"
        );
        // a long form that gives only the defaults is written back short
        let long = "id: C138\nkind: { feature: 138, name: A queued node's badge }\ntitle: C138 A queued node's badge\n";
        assert_eq!(
            spec(long).to_yaml(),
            "id: C138\nkind: feature\ntitle: C138 A queued node's badge\n"
        );
        // one that gives another number or name keeps what differs
        let other = "id: I346\nkind: { issue: 12, name: Paced reads }\ntitle: Paced reads\n";
        assert_eq!(
            spec(other).to_yaml(),
            "id: I346\nkind:\n  issue: 12\ntitle: Paced reads\n"
        );
        let named =
            "id: I346\nkind: { issue: 346, name: Paced reads }\ntitle: Item 346 paced reads\n";
        assert_eq!(
            spec(named).to_yaml(),
            "id: I346\nkind:\n  issue: null\n  name: Paced reads\ntitle: Item 346 paced reads\n"
        );
        // a name is kept under a node with no title, since it is the title
        let untitled = "id: I346\nkind: { issue: 346, name: Paced reads }\n";
        assert_eq!(
            spec(untitled).to_yaml(),
            "id: I346\nkind:\n  issue: null\n  name: Paced reads\n"
        );
        // a member's kind is tidied against its own id and title
        let group = "id: M1\nnodes:\n  - { id: C2, kind: { feature: 2 } }\n";
        assert_eq!(
            spec(group).to_yaml(),
            "id: M1\nnodes:\n- id: C2\n  kind: feature\n"
        );
        // each reads back as the spec it was printed from
        for yaml in [yaml, long, other, named, untitled, group] {
            let first = spec(yaml);
            assert_eq!(spec(&first.to_yaml()), first, "{yaml}");
        }
        // and a node with no kind writes none
        let none = spec("id: C1\ntitle: C1 Rows\n");
        assert_eq!(none.kind, None);
        assert_eq!(none.to_yaml(), "id: C1\ntitle: C1 Rows\n");
        // generic, written, is kept as written
        assert_eq!(
            spec("id: C1\nkind: generic\n").to_yaml(),
            "id: C1\nkind: generic\n"
        );
    }

    /// A text list names a node by its tag, then its name or title
    #[test]
    fn kinds_are_listed_with_their_tags() {
        // a numbered kind is listed by its tag and name, the title's id gone
        let feature = resolved("id: C145\nkind: feature\ntitle: C145 A node's kind\n");
        assert_eq!(
            feature.listed("C145 A node's kind"),
            "Feature 145 A node's kind"
        );
        // an unnumbered kind keeps its title after its label, and a generic node its title alone
        assert_eq!(NodeKind::Docs.tag().as_deref(), Some("Docs"));
        assert_eq!(NodeKind::Docs.listed("C81 The book"), "Docs C81 The book");
        assert_eq!(NodeKind::Generic.tag(), None);
        assert_eq!(NodeKind::Generic.listed("central"), "central");
        // a numbered kind with no number left to it is listed by its label
        let unnumbered = NodeKind::parse("spike")
            .unwrap()
            .resolve("central", "Reads");
        assert_eq!(unnumbered.listed("Reads"), "Spike Reads");
    }

    /// A title or an id numbered as shoal's books number their work gives its kind, number and
    /// name, and one numbered otherwise gives none
    #[test]
    fn shoals_numbering_gives_a_kind() {
        // the kind, number and name a node's numbering gives, if any
        let read = |id: &str, title: &str| {
            numbered_by(id, title).map(|kind| {
                (
                    kind.as_str(),
                    kind.number(),
                    kind.name().map(str::to_string),
                )
            })
        };
        // an item is an issue, named by what follows its number and the break after it
        assert_eq!(
            read("C12", "Item 346: paced reads…"),
            Some(("issue", Some(346), Some("paced reads…".to_string())))
        );
        // a letter and a number name their kind, whatever the break after the number
        assert_eq!(
            read("C13", "O171 A node's syncs…"),
            Some((
                "optimization",
                Some(171),
                Some("A node's syncs…".to_string())
            ))
        );
        assert_eq!(
            read("C14", "F125. Archive reads in runs"),
            Some((
                "feature",
                Some(125),
                Some("Archive reads in runs".to_string())
            ))
        );
        assert_eq!(
            read("C15", "I7 — Torn writes"),
            Some(("issue", Some(7), Some("Torn writes".to_string())))
        );
        for (title, key) in [("Q62 Rows?", "question"), ("M23: Scans", "milestone")] {
            assert_eq!(
                read("C16", title).map(|found| found.0),
                Some(key),
                "{title}"
            );
        }
        // an id that is a number names its kind, named by its title with any copy of it dropped
        assert_eq!(
            read("X17", "X17 Paced scans"),
            Some(("spike", Some(17), Some("Paced scans".to_string())))
        );
        assert_eq!(
            read("X17", "Paced scans"),
            Some(("spike", Some(17), Some("Paced scans".to_string())))
        );
        // and one with no title names nothing
        assert_eq!(read("X17", ""), Some(("spike", Some(17), None)));
        // a title's number is read before an id's
        assert_eq!(
            read("X17", "Item 3: Rows"),
            Some(("issue", Some(3), Some("Rows".to_string())))
        );
        // a number alone is the title, so there is no name
        assert_eq!(read("C18", "F41"), Some(("feature", Some(41), None)));
        // a title with no such number gives none, and nor does its id if it isn't one
        for (id, title) in [
            ("C150", "A node's kind"),
            ("C145", "C145 A node's kind"),
            ("C19", "Item 350's steps named"),
            ("C20", "FX12 Rows"),
            ("C21", "f125 Rows"),
            ("C22", "I am a title"),
            ("C23", "Itemized 3 rows"),
            ("C24", "F12a Rows"),
            ("X17a", "Rows"),
            ("x17", "Rows"),
            ("central", ""),
        ] {
            assert_eq!(read(id, title), None, "{id}: {title}");
        }
    }
}
