//! The plan bar's filter tokens (C182): `key:value` words typed in the search field, kept as
//! pills that narrow what it finds, as GitLab's filtered search keeps them
//!
//! A word that names a key and one of its values, followed by a space, is taken out of the text
//! as a token: `kind:feature`, `status:done`, `type:gotcha`, `scope:project`, `in:notes` or
//! `plan:all`. The word being typed is offered what it may become: a key while it is the start
//! of one, or with nothing typed, and a key's values once it names one with a `:`. Each key holds
//! one value, so a new token of a key takes the old one's place.
//!
//! Four keys light the graph's nodes by who added them or took them to done, and when (C183):
//! `CreatedBy:` and `CompletedBy:` name a user, offered from those who wrote the plan, and
//! `CreatedWhen:` and `CompletedWhen:` a span of days, one day or two either side of `..`, either
//! left open, offered as today, yesterday and the last week, month and the month so far.

use reef_api::user::check_user_name;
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
    /// The user who added a node the graph lights (C183)
    CreatedBy,
    /// The span of days a node the graph lights was added in (C183)
    CreatedWhen,
    /// The user who took a node the graph lights to done (C183)
    CompletedBy,
    /// The span of days a node the graph lights was taken to done in (C183)
    CompletedWhen,
}

impl Key {
    /// Every key, in the order they are offered
    pub const ALL: [Key; 10] = [
        Key::In,
        Key::Kind,
        Key::Status,
        Key::Type,
        Key::Scope,
        Key::Plan,
        Key::CreatedBy,
        Key::CreatedWhen,
        Key::CompletedBy,
        Key::CompletedWhen,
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
            Key::CreatedBy => "CreatedBy",
            Key::CreatedWhen => "CreatedWhen",
            Key::CompletedBy => "CompletedBy",
            Key::CompletedWhen => "CompletedWhen",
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
            Key::CreatedBy => "lights the nodes a user added",
            Key::CreatedWhen => "lights the nodes added within some days",
            Key::CompletedBy => "lights the nodes a user took to done",
            Key::CompletedWhen => "lights the nodes taken to done within some days",
        }
    }

    /// Whether its value is a user's name, as `CreatedBy:` and `CompletedBy:` take
    pub fn names_user(self) -> bool {
        matches!(self, Key::CreatedBy | Key::CompletedBy)
    }

    /// Whether its value is a span of days, as `CreatedWhen:` and `CompletedWhen:` take
    pub fn names_days(self) -> bool {
        matches!(self, Key::CreatedWhen | Key::CompletedWhen)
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
    /// assert_eq!(Key::parse("createdby"), Some(Key::CreatedBy));
    /// assert_eq!(Key::parse("label"), None);
    /// ```
    pub fn parse(name: &str) -> Option<Key> {
        Key::ALL
            .into_iter()
            .find(|key| key.as_str().eq_ignore_ascii_case(name))
    }

    /// Its fixed values, in the order they are offered: none for a key whose values are a
    /// user's name or a span of days, which [`Dynamic`] offers
    pub fn values(self) -> Vec<&'static str> {
        match self {
            // knowledge's kinds alone, as the plan bar never searches code (C206)
            Key::In => Within::KNOWLEDGE.map(Within::as_str).to_vec(),
            Key::Kind => KINDS.to_vec(),
            Key::Status => STATUSES.map(Status::as_str).to_vec(),
            Key::Type => NOTE_TYPES.to_vec(),
            Key::Scope => [NoteScope::Plan, NoteScope::Project, NoteScope::Mine]
                .map(|scope| scope.as_str())
                .to_vec(),
            Key::Plan => vec!["all"],
            Key::CreatedBy | Key::CreatedWhen | Key::CompletedBy | Key::CompletedWhen => Vec::new(),
        }
    }

    /// The value a written one names, as its filter reads it, or `None` for one it doesn't
    /// take: `bug` is the kind `issue`, as a node's `kind` takes it, a user's name is kept as
    /// written, and a span of days must be one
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
    /// assert_eq!(Key::Kind.value_of("Bug").as_deref(), Some("issue"));
    /// assert_eq!(Key::Status.value_of("in-progress").as_deref(), Some("in-progress"));
    /// assert_eq!(Key::Plan.value_of("central"), None);
    /// assert_eq!(Key::In.value_of("notes").as_deref(), Some("notes"));
    /// assert_eq!(Key::In.value_of("code"), None);
    /// assert_eq!(Key::CreatedBy.value_of("Ada").as_deref(), Some("Ada"));
    /// assert_eq!(Key::CreatedBy.value_of("-ada"), None);
    /// assert_eq!(Key::CompletedWhen.value_of("2026-11-28..").as_deref(), Some("2026-11-28.."));
    /// assert_eq!(Key::CompletedWhen.value_of("last-week"), None);
    /// ```
    pub fn value_of(self, written: &str) -> Option<String> {
        // a user's name and a span of days are kept as written, once checked
        if self.names_user() {
            return check_user_name(written).ok().map(|()| written.to_string());
        }
        if self.names_days() {
            return Days::parse(written).map(|_| written.to_string());
        }
        // and each fixed value as its filter writes it
        let written = written.to_ascii_lowercase();
        let value = match self {
            Key::In => Within::parse(&written)
                .filter(|within| Within::KNOWLEDGE.contains(within))
                .map(Within::as_str),
            Key::Kind => NodeKind::parse(&written).map(|kind| kind.as_str()),
            Key::Status => status_of(&written).map(Status::as_str),
            Key::Type => NoteType::parse(&written).map(|note_type| note_type.as_str()),
            Key::Scope => NoteScope::parse(&written).map(|scope| scope.as_str()),
            Key::Plan => (written == "all").then_some("all"),
            Key::CreatedBy | Key::CreatedWhen | Key::CompletedBy | Key::CompletedWhen => None,
        };
        value.map(str::to_string)
    }
}

/// A span of days a `CreatedWhen:` or `CompletedWhen:` filter names, in the browser's time zone:
/// its first day and its last, each `YYYY-MM-DD`, either left open (C183)
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Days {
    /// Its first day, or `None` to start at the plan's first write
    pub from: Option<String>,
    /// Its last day, in it, or `None` to run to the plan's newest write
    pub to: Option<String>,
}

impl Days {
    /// The span a value names: one day, or two either side of `..`, either left out but not
    /// both, the last not before the first; or `None` for a value that names none
    ///
    /// A day is checked for its shape alone, so the server refuses one such as `2026-02-30`.
    ///
    /// # Arguments
    ///
    /// * `value` - The value, as typed
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::search::tokens::Days;
    ///
    /// let day = Days::parse("2026-11-28").unwrap();
    /// assert_eq!((day.from.as_deref(), day.to.as_deref()), (Some("2026-11-28"), Some("2026-11-28")));
    /// let since = Days::parse("2026-11-28..").unwrap();
    /// assert_eq!((since.from.as_deref(), since.to), (Some("2026-11-28"), None));
    /// let until = Days::parse("..2026-11-30").unwrap();
    /// assert_eq!((until.from, until.to.as_deref()), (None, Some("2026-11-30")));
    /// assert!(Days::parse("2026-11-28..2026-12-03").is_some());
    /// assert_eq!(Days::parse("2026-12-03..2026-11-28"), None);
    /// assert_eq!(Days::parse(".."), None);
    /// assert_eq!(Days::parse("2026-13-01"), None);
    /// assert_eq!(Days::parse("today"), None);
    /// ```
    pub fn parse(value: &str) -> Option<Days> {
        // one day is its own first and last
        let (from, to) = value.split_once("..").unwrap_or((value, value));
        if from.is_empty() && to.is_empty() {
            return None;
        }
        // each end a day, or left open
        let end = |day: &str| match day.is_empty() {
            true => Some(None),
            false => is_day(day).then(|| Some(day.to_string())),
        };
        let (from, to) = (end(from)?, end(to)?);
        // a span that ends before it starts holds no day, and days written alike sort as dates
        if let (Some(from), Some(to)) = (&from, &to)
            && to < from
        {
            return None;
        }
        Some(Days { from, to })
    }
}

/// Whether a word is a day written `YYYY-MM-DD`, its month 01 to 12 and its day 01 to 31
///
/// # Arguments
///
/// * `word` - The word
fn is_day(word: &str) -> bool {
    // four digits, a dash, two, a dash and two
    let shaped = word.len() == 10
        && word.char_indices().all(|(at, c)| match at {
            4 | 7 => c == '-',
            _ => c.is_ascii_digit(),
        });
    if !shaped {
        return false;
    }
    // a month of the year and a day a month may have
    let month: u8 = word[5..7].parse().unwrap_or(0);
    let day: u8 = word[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Token {
    /// The key
    pub key: Key,
    /// The value, as its filter reads it
    pub value: String,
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
    /// assert_eq!(Token::of("kind:bug"), Some(Token { key: Key::Kind, value: "issue".into() }));
    /// let by = Token::of("createdby:ada").unwrap();
    /// assert_eq!((by.key, by.to_string()), (Key::CreatedBy, "CreatedBy:ada".to_string()));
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    /// A key, which leaves `key:` typed to pick a value after
    Key(Key),
    /// One of a key's values, which makes the token, and what it is, said beside it, if it says
    Value(Key, String, Option<&'static str>),
}

impl Offer {
    /// It as it is typed: `key:` for a key, `key:value` for a value
    pub fn typed(&self) -> String {
        match self {
            Offer::Key(key) => format!("{}:", key.as_str()),
            Offer::Value(key, value, _) => format!("{}:{value}", key.as_str()),
        }
    }
}

/// The values offered for the keys whose values aren't fixed (C183)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dynamic {
    /// The users who wrote the plan, the newest writer first, offered for `CreatedBy:` and
    /// `CompletedBy:`
    pub users: Vec<String>,
    /// Spans of days around today, each with what it is, offered for `CreatedWhen:` and
    /// `CompletedWhen:`
    pub spans: Vec<(String, &'static str)>,
}

impl Dynamic {
    /// A key's values offered, each with what it is, if it says: its fixed ones, the users who
    /// wrote the plan, or the spans of days around today
    ///
    /// # Arguments
    ///
    /// * `key` - The key
    fn values(&self, key: Key) -> Vec<(String, Option<&'static str>)> {
        if key.names_user() {
            return self.users.iter().map(|user| (user.clone(), None)).collect();
        }
        if key.names_days() {
            return self
                .spans
                .iter()
                .map(|(span, said)| (span.clone(), Some(*said)))
                .collect();
        }
        key.values()
            .into_iter()
            .map(|value| (value.to_string(), None))
            .collect()
    }
}

/// What the word being typed at a text's end is offered: each key not yet used while it is
/// empty, the keys it starts while it may be one, and once it names a key, the key's values it
/// starts, in any case
///
/// # Arguments
///
/// * `text` - What is typed
/// * `tokens` - The tokens typed already, whose keys aren't offered again
/// * `dynamic` - The values offered for the keys whose values aren't fixed
///
/// # Examples
///
/// ```
/// use reef_app::search::tokens::{Dynamic, Key, Offer, Token, offered};
///
/// let none = Dynamic::default();
/// let kind = Token::of("kind:feature").unwrap();
/// assert_eq!(offered("k", &[], &none), vec![Offer::Key(Key::Kind)]);
/// assert_eq!(offered("s", &[], &none), vec![Offer::Key(Key::Status), Offer::Key(Key::Scope)]);
/// assert_eq!(offered("completed", &[], &none), [Key::CompletedBy, Key::CompletedWhen].map(Offer::Key));
/// assert!(!offered("", &[kind], &none).contains(&Offer::Key(Key::Kind)));
/// assert_eq!(offered("status:d", &[], &none), vec![Offer::Value(Key::Status, "done".into(), None)]);
/// assert!(offered("rows", &[], &none).is_empty());
/// // a user's name is offered from those who wrote the plan, and a span from those around today
/// let dynamic = Dynamic {
///     users: vec!["ada".into(), "bob".into()],
///     spans: vec![("2026-12-03".into(), "today"), ("2026-11-27..2026-12-03".into(), "the last 7 days")],
/// };
/// assert_eq!(offered("CreatedBy:B", &[], &dynamic), vec![Offer::Value(Key::CreatedBy, "bob".into(), None)]);
/// assert_eq!(offered("completedwhen:", &[], &dynamic).len(), 2);
/// assert_eq!(offered("kind:", &[], &dynamic).len(), offered("kind:", &[], &none).len());
/// ```
pub fn offered(text: &str, tokens: &[Token], dynamic: &Dynamic) -> Vec<Offer> {
    match pending(text) {
        // the keys it may start, but those already used
        Pending::Key(word) => {
            let word = word.to_ascii_lowercase();
            Key::ALL
                .into_iter()
                .filter(|key| tokens.iter().all(|token| token.key != *key))
                .filter(|key| key.as_str().to_ascii_lowercase().starts_with(&word))
                .map(Offer::Key)
                .collect()
        }
        // the key's values it starts
        Pending::Value(key, start) => {
            let start = start.to_ascii_lowercase();
            dynamic
                .values(key)
                .into_iter()
                .filter(|(value, _)| value.to_ascii_lowercase().starts_with(&start))
                .map(|(value, said)| Offer::Value(key, value, said))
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
/// assert_eq!(pick("rows kind:fe", Offer::Value(Key::Kind, "feature".into(), None), &mut tokens), "rows ");
/// assert_eq!(tokens[0].to_string(), "kind:feature");
/// ```
pub fn pick(text: &str, offer: Offer, tokens: &mut Vec<Token>) -> String {
    let (before, _) = split_last(text);
    match offer {
        // the key typed in the word's place, its values offered next
        Offer::Key(key) => format!("{before}{}:", key.as_str()),
        // the token made, and the word gone
        Offer::Value(key, value, _) => {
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
