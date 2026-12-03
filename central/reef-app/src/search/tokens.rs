//! The plan bar's filter tokens (C182): `key:value` words typed in the search field, kept as
//! pills that narrow what it finds, as GitLab's filtered search keeps them
//!
//! A word that names a key and one of its values, followed by a space, is taken out of the text
//! as a token: `kind:feature`, `status:done`, `type:gotcha`, `scope:project`, `in:notes` or
//! `plan:all`. The word being typed is offered what it may become: a key while it is the start
//! of one, or with nothing typed, and a key's values once it names one with a `:`. Each key holds
//! one value, so a new token of a key takes the old one's place.

use reef_api::{NoteScope, Within};
use reef_model::kind::KINDS;
use reef_model::{NOTE_TYPES, NodeKind, NoteType, Status};

/// The statuses a node writes, in the order they are offered
pub const STATUSES: [Status; 4] = [
    Status::Todo,
    Status::InProgress,
    Status::Done,
    Status::Blocked,
];

/// A filter's key, which a token names before its `:`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// The one kind of document a hit may be: nodes, docs, notes or decisions
    In,
    /// The one kind of node a hit may be
    Kind,
    /// The one status a node hit may have written
    Status,
    /// The one type of note a hit may be
    Type,
    /// The one scope a hit may be kept in
    Scope,
    /// Every plan of the project, rather than the plan open
    Plan,
}

impl Key {
    /// Every key, in the order they are offered
    pub const ALL: [Key; 6] = [
        Key::In,
        Key::Kind,
        Key::Status,
        Key::Type,
        Key::Scope,
        Key::Plan,
    ];

    /// Its name, as a token writes it before its `:`
    pub fn as_str(self) -> &'static str {
        match self {
            Key::In => "in",
            Key::Kind => "kind",
            Key::Status => "status",
            Key::Type => "type",
            Key::Scope => "scope",
            Key::Plan => "plan",
        }
    }

    /// What it keeps to, said beside it where it is offered
    pub fn hint(self) -> &'static str {
        match self {
            Key::In => "nodes, docs, notes or decisions",
            Key::Kind => "a kind of node",
            Key::Status => "a node's status",
            Key::Type => "a type of note",
            Key::Scope => "the plan's, the project's or yours",
            Key::Plan => "every plan of the project",
        }
    }

    /// The key a name names, in any case, or `None` for a name that is none
    ///
    /// # Arguments
    ///
    /// * `name` - The name
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::search::tokens::Key;
    ///
    /// assert_eq!(Key::parse("Kind"), Some(Key::Kind));
    /// assert_eq!(Key::parse("label"), None);
    /// ```
    pub fn parse(name: &str) -> Option<Key> {
        let name = name.to_ascii_lowercase();
        Key::ALL.into_iter().find(|key| key.as_str() == name)
    }

    /// Its values, in the order they are offered
    pub fn values(self) -> Vec<&'static str> {
        match self {
            Key::In => Within::ALL.map(Within::as_str).to_vec(),
            Key::Kind => KINDS.to_vec(),
            Key::Status => STATUSES.map(Status::as_str).to_vec(),
            Key::Type => NOTE_TYPES.to_vec(),
            Key::Scope => [NoteScope::Plan, NoteScope::Project, NoteScope::Mine]
                .map(|scope| scope.as_str())
                .to_vec(),
            Key::Plan => vec!["all"],
        }
    }

    /// The value a written one names, as its filter reads it, or `None` for one it doesn't
    /// take: `bug` is the kind `issue`, as a node's `kind` takes it
    ///
    /// # Arguments
    ///
    /// * `written` - The value as written, in any case
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::search::tokens::Key;
    ///
    /// assert_eq!(Key::Kind.value_of("Bug"), Some("issue"));
    /// assert_eq!(Key::Status.value_of("in-progress"), Some("in-progress"));
    /// assert_eq!(Key::Plan.value_of("central"), None);
    /// ```
    pub fn value_of(self, written: &str) -> Option<&'static str> {
        let written = written.to_ascii_lowercase();
        match self {
            Key::In => Within::parse(&written).map(Within::as_str),
            Key::Kind => NodeKind::parse(&written).map(|kind| kind.as_str()),
            Key::Status => status_of(&written).map(Status::as_str),
            Key::Type => NoteType::parse(&written).map(|note_type| note_type.as_str()),
            Key::Scope => NoteScope::parse(&written).map(|scope| scope.as_str()),
            Key::Plan => (written == "all").then_some("all"),
        }
    }
}

/// The status a value names, or `None` for one that names none
///
/// # Arguments
///
/// * `value` - The value, as a status writes it
pub fn status_of(value: &str) -> Option<Status> {
    STATUSES.into_iter().find(|status| status.as_str() == value)
}

/// One filter typed in the field: a key and the value it keeps to
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token {
    /// The key
    pub key: Key,
    /// The value, as its filter reads it
    pub value: &'static str,
}

impl Token {
    /// The token a word names, `key:value` with a key and a value it takes, or `None`
    ///
    /// # Arguments
    ///
    /// * `word` - The word
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::search::tokens::{Key, Token};
    ///
    /// assert_eq!(Token::of("kind:bug"), Some(Token { key: Key::Kind, value: "issue" }));
    /// assert_eq!(Token::of("kind:"), None);
    /// assert_eq!(Token::of("rows"), None);
    /// ```
    pub fn of(word: &str) -> Option<Token> {
        let (key, value) = word.split_once(':')?;
        let key = Key::parse(key)?;
        Some(Token {
            key,
            value: key.value_of(value)?,
        })
    }
}

impl std::fmt::Display for Token {
    /// Writes it as it is typed, `key:value`
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.key.as_str(), self.value)
    }
}

/// Puts a token in, in the place of any of its key's
///
/// # Arguments
///
/// * `tokens` - The tokens typed
/// * `token` - The token to put
pub fn put(tokens: &mut Vec<Token>, token: Token) {
    match tokens.iter_mut().find(|held| held.key == token.key) {
        Some(held) => *held = token,
        None => tokens.push(token),
    }
}

/// The word being typed at the text's end, empty after a space, and the text before it
///
/// # Arguments
///
/// * `text` - What is typed
fn split_last(text: &str) -> (&str, &str) {
    // nothing is being typed after a space
    if text.ends_with(char::is_whitespace) {
        return (text, "");
    }
    match text.rfind(char::is_whitespace) {
        Some(at) => {
            let next = at + text[at..].chars().next().map_or(1, char::len_utf8);
            (&text[..next], &text[next..])
        }
        None => ("", text),
    }
}

/// The tokens a text holds in each word a space ends, and the text left without them
///
/// A text that holds none is left as it is, so its spaces stay as typed. The word being typed at
/// its end is left for the user to finish.
///
/// # Arguments
///
/// * `text` - What is typed
///
/// # Examples
///
/// ```
/// use reef_app::search::tokens::take;
///
/// let (tokens, left) = take("rows kind:feature status:done ");
/// let tokens: Vec<String> = tokens.iter().map(ToString::to_string).collect();
/// assert_eq!(tokens, ["kind:feature", "status:done"]);
/// assert_eq!(left, "rows ");
/// let (tokens, left) = take("kind:feature rows");
/// assert_eq!((tokens.len(), left.as_str()), (1, "rows"));
/// assert_eq!(take("kind:feature").0.len(), 0);
/// assert_eq!(take("two  spaces ").1, "two  spaces ");
/// ```
pub fn take(text: &str) -> (Vec<Token>, String) {
    let (done, typing) = split_last(text);
    // each word a space ends, a token's taken and the rest kept
    let mut tokens = Vec::new();
    let mut kept = Vec::new();
    for word in done.split_whitespace() {
        match Token::of(word) {
            Some(token) => put(&mut tokens, token),
            None => kept.push(word),
        }
    }
    if tokens.is_empty() {
        return (tokens, text.to_string());
    }
    // the words kept, then the one being typed, or a space to type the next after
    let mut left = kept.join(" ");
    if !left.is_empty() {
        left.push(' ');
    }
    left.push_str(typing);
    (tokens, left)
}

/// What the word being typed may become
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    /// A word that may be the start of a key, or nothing yet
    Key(String),
    /// A key named with a `:`, and the start of its value
    Value(Key, String),
}

/// What the word being typed at the text's end may become
///
/// # Arguments
///
/// * `text` - What is typed
///
/// # Examples
///
/// ```
/// use reef_app::search::tokens::{Key, Pending, pending};
///
/// assert_eq!(pending("rows st"), Pending::Key("st".into()));
/// assert_eq!(pending("rows kind:fe"), Pending::Value(Key::Kind, "fe".into()));
/// assert_eq!(pending("rows "), Pending::Key(String::new()));
/// ```
pub fn pending(text: &str) -> Pending {
    let (_, word) = split_last(text);
    // a known key and a `:` start a value, and anything else may start a key
    if let Some((key, value)) = word.split_once(':')
        && let Some(key) = Key::parse(key)
    {
        return Pending::Value(key, value.to_string());
    }
    Pending::Key(word.to_string())
}

/// The words a text searches for: all of it but a token still being typed at its end
///
/// # Arguments
///
/// * `text` - What is typed
///
/// # Examples
///
/// ```
/// use reef_app::search::tokens::words;
///
/// assert_eq!(words(" rows kind:fe"), "rows");
/// assert_eq!(words("rows st"), "rows st");
/// ```
pub fn words(text: &str) -> String {
    match pending(text) {
        Pending::Value(..) => split_last(text).0.trim().to_string(),
        Pending::Key(_) => text.trim().to_string(),
    }
}

/// Something offered for the word being typed
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// A key, which leaves `key:` typed to pick a value after
    Key(Key),
    /// One of a key's values, which makes the token
    Value(Key, &'static str),
}

impl Offer {
    /// It as it is typed: `key:` for a key, `key:value` for a value
    pub fn typed(self) -> String {
        match self {
            Offer::Key(key) => format!("{}:", key.as_str()),
            Offer::Value(key, value) => format!("{}:{value}", key.as_str()),
        }
    }
}

/// What the word being typed at a text's end is offered: each key not yet used while it is
/// empty, the keys it starts while it may be one, and once it names a key, the key's values it
/// starts
///
/// # Arguments
///
/// * `text` - What is typed
/// * `tokens` - The tokens typed already, whose keys aren't offered again
///
/// # Examples
///
/// ```
/// use reef_app::search::tokens::{Key, Offer, Token, offered};
///
/// let kind = Token::of("kind:feature").unwrap();
/// assert_eq!(offered("k", &[]), vec![Offer::Key(Key::Kind)]);
/// assert_eq!(offered("s", &[]), vec![Offer::Key(Key::Status), Offer::Key(Key::Scope)]);
/// assert!(!offered("", &[kind]).contains(&Offer::Key(Key::Kind)));
/// assert_eq!(offered("status:d", &[]), vec![Offer::Value(Key::Status, "done")]);
/// assert!(offered("rows", &[]).is_empty());
/// ```
pub fn offered(text: &str, tokens: &[Token]) -> Vec<Offer> {
    match pending(text) {
        // the keys it may start, but those already used
        Pending::Key(word) => {
            let word = word.to_ascii_lowercase();
            Key::ALL
                .into_iter()
                .filter(|key| tokens.iter().all(|token| token.key != *key))
                .filter(|key| key.as_str().starts_with(&word))
                .map(Offer::Key)
                .collect()
        }
        // the key's values it starts
        Pending::Value(key, start) => {
            let start = start.to_ascii_lowercase();
            key.values()
                .into_iter()
                .filter(|value| value.starts_with(&start))
                .map(|value| Offer::Value(key, value))
                .collect()
        }
    }
}

/// Picks an offer for the word being typed, putting a value's token in, and gives back the text
/// as it is then: `key:` typed in the word's place for a key, or the word taken out for a value
///
/// # Arguments
///
/// * `text` - What is typed
/// * `offer` - The offer picked
/// * `tokens` - The tokens typed, which a value's goes in
///
/// # Examples
///
/// ```
/// use reef_app::search::tokens::{Key, Offer, pick};
///
/// let mut tokens = Vec::new();
/// assert_eq!(pick("rows k", Offer::Key(Key::Kind), &mut tokens), "rows kind:");
/// assert_eq!(pick("rows kind:fe", Offer::Value(Key::Kind, "feature"), &mut tokens), "rows ");
/// assert_eq!(tokens[0].to_string(), "kind:feature");
/// ```
pub fn pick(text: &str, offer: Offer, tokens: &mut Vec<Token>) -> String {
    let (before, _) = split_last(text);
    match offer {
        // the key typed in the word's place, its values offered next
        Offer::Key(key) => format!("{before}{}:", key.as_str()),
        // the token made, and the word gone
        Offer::Value(key, value) => {
            put(tokens, Token { key, value });
            before.to_string()
        }
    }
}

/// Takes the last token back into the text to be edited, as GitLab's Backspace does in an
/// empty field, giving the text it leaves, or `None` with no token to take
///
/// # Arguments
///
/// * `tokens` - The tokens typed
///
/// # Examples
///
/// ```
/// use reef_app::search::tokens::{Token, back};
///
/// let mut tokens = vec![Token::of("kind:feature").unwrap(), Token::of("in:nodes").unwrap()];
/// assert_eq!(back(&mut tokens).as_deref(), Some("in:nodes"));
/// assert_eq!(tokens.len(), 1);
/// assert_eq!(back(&mut Vec::new()), None);
/// ```
pub fn back(tokens: &mut Vec<Token>) -> Option<String> {
    tokens.pop().map(|token| token.to_string())
}
