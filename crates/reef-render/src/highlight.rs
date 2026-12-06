//! A fenced code block highlighted by its language, as mdbook highlights one (C126)
//!
//! With the `highlight` feature, a block whose language bat's syntaxes know is written as spans
//! whose classes are its scopes' atoms, each prefixed `hl-`, inside a `code` marked `reef-hl`,
//! which a page's styles colour. Without it, or for a language none of them knows, a block is
//! left as the markdown writer writes it. The syntaxes are read once, the first time a block
//! asks for one.

#[cfg(feature = "highlight")]
use std::sync::OnceLock;

#[cfg(feature = "highlight")]
use syntect::html::{ClassStyle, ClassedHTMLGenerator};
#[cfg(feature = "highlight")]
use syntect::parsing::SyntaxSet;
#[cfg(feature = "highlight")]
use syntect::util::LinesWithEndings;

#[cfg(feature = "highlight")]
use crate::paths;

/// The language a fence's info string names: its first word, as mdbook reads `rust,ignore` as
/// `rust`, or none for a fence that names none
///
/// # Arguments
///
/// * `info` - The fence's info string
///
/// # Examples
///
/// ```
/// use reef_render::highlight::language;
///
/// assert_eq!(language("rust,ignore"), Some("rust"));
/// assert_eq!(language("toml {title=x}"), Some("toml"));
/// assert_eq!(language("  "), None);
/// ```
pub fn language(info: &str) -> Option<&str> {
    // the first word, split as a reef fence's is
    info.trim_start()
        .split(|c: char| c.is_whitespace() || c == ',' || c == '{')
        .next()
        .filter(|word| !word.is_empty())
}

/// bat's syntaxes, read once
#[cfg(feature = "highlight")]
fn syntaxes() -> &'static SyntaxSet {
    static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();
    SYNTAXES.get_or_init(two_face::syntax::extra_newlines)
}

/// A fenced block highlighted by the language its info string names, as the HTML its `pre`
/// is written as, or none for a language no syntax knows, which is left as written
///
/// # Arguments
///
/// * `info` - The fence's info string
/// * `code` - The block's text
#[cfg(feature = "highlight")]
pub fn code_block(info: &str, code: &str) -> Option<String> {
    // the syntax of the language it names, by its name or a file extension, if one knows it,
    // and not plain text, which has nothing to highlight
    let lang = language(info)?;
    let set = syntaxes();
    let syntax = set
        .find_syntax_by_token(lang)
        .filter(|syntax| syntax.name != "Plain Text")?;
    // each line written as spans of its scopes, the block left as written if one can't be read
    let mut spans = ClassedHTMLGenerator::new_with_class_style(
        syntax,
        set,
        ClassStyle::SpacedPrefixed { prefix: "hl-" },
    );
    for line in LinesWithEndings::from(code) {
        spans
            .parse_html_for_line_which_includes_newline(line)
            .ok()?;
    }
    // inside the `pre` and `code` the markdown writer writes, marked as highlighted
    Some(format!(
        "<pre><code class=\"language-{} reef-hl\">{}</code></pre>\n",
        paths::escape(lang),
        spans.finalize()
    ))
}

/// A fenced block left as written, since this build highlights none
///
/// # Arguments
///
/// * `info` - The fence's info string
/// * `code` - The block's text
#[cfg(not(feature = "highlight"))]
pub fn code_block(info: &str, code: &str) -> Option<String> {
    // nothing highlights here
    let _ = (info, code);
    None
}

/// What a highlighted line's text is coloured as, the six kinds the app's theme colours (C209)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hl {
    /// A comment
    Comment,
    /// A string, or raw markup
    String,
    /// A keyword, or a storage word such as `fn` or `struct`
    Keyword,
    /// A number or another constant, a built-in type or an annotation
    Number,
    /// A name being declared, a section's heading, or a function or macro named
    Title,
    /// A variable read or written, or a tag's name
    Variable,
}

/// One line of highlighted code: its runs of text, each coloured as its kind, or plain where
/// it has none
pub type Line = Vec<(Option<Hl>, String)>;

/// The kind of text one scope colours, as the app's theme rules colour a span of its classes,
/// most specific first, or none where it leaves its text the colour of the scope around it
///
/// # Arguments
///
/// * `scope` - The scope
#[cfg(feature = "highlight")]
fn scope_kind(scope: syntect::parsing::Scope) -> Option<Hl> {
    // the scope's atoms, as its span's classes
    let name = scope.build_string();
    let atoms: Vec<&str> = name.split('.').collect();
    let has = |rule: &[&str]| rule.iter().all(|atom| atoms.contains(atom));
    // three classes outrank two, which outrank one, and among equals the theme's later rule wins
    if has(&["entity", "name", "tag"])
        || has(&["variable", "other", "readwrite"])
        || has(&["variable", "parameter", "option"])
    {
        return Some(Hl::Variable);
    }
    if has(&["keyword", "operator"]) {
        return None;
    }
    if has(&["keyword", "name"]) {
        return Some(Hl::Variable);
    }
    if has(&["entity", "name"])
        || has(&["entity", "section"])
        || has(&["markup", "heading"])
        || has(&["support", "function"])
        || has(&["support", "macro"])
        || has(&["variable", "function"])
    {
        return Some(Hl::Title);
    }
    if has(&["support", "type"]) || has(&["variable", "language"]) || has(&["meta", "annotation"]) {
        return Some(Hl::Number);
    }
    if has(&["markup", "raw"]) {
        return Some(Hl::String);
    }
    if has(&["constant"]) {
        return Some(Hl::Number);
    }
    if has(&["keyword"]) || has(&["storage"]) {
        return Some(Hl::Keyword);
    }
    if has(&["string"]) {
        return Some(Hl::String);
    }
    if has(&["comment"]) {
        return Some(Hl::Comment);
    }
    None
}

/// Code highlighted by a language, line by line, each line's runs coloured as the app's theme
/// colours its spans, or none for a language no syntax knows (C209)
///
/// Each line stands alone, so a comment or a string that spans lines is coloured on each of
/// them. Tabs read as four spaces, and no line keeps its line ending.
///
/// # Arguments
///
/// * `language` - The language, by its name or a file extension
/// * `code` - The code
///
/// # Examples
///
/// ```
/// use reef_render::highlight::{Hl, lines};
///
/// let lines = lines("rs", "fn main() {}\n").unwrap();
/// assert_eq!(lines[0][0], (Some(Hl::Keyword), "fn".to_string()));
/// ```
#[cfg(feature = "highlight")]
pub fn lines(language: &str, code: &str) -> Option<Vec<Line>> {
    use std::collections::HashMap;
    use syntect::easy::ScopeRegionIterator;
    use syntect::parsing::{ParseState, ScopeStack};
    // the language's syntax, if one knows it, and not plain text, which has nothing to colour
    let set = syntaxes();
    let syntax = set
        .find_syntax_by_token(language)
        .filter(|syntax| syntax.name != "Plain Text")?;
    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    // each scope's kind, judged once
    let mut kinds: HashMap<syntect::parsing::Scope, Option<Hl>> = HashMap::new();
    let mut highlighted = Vec::new();
    for line in LinesWithEndings::from(code) {
        // the line's regions, each under the scopes open where it starts
        let ops = state.parse_line(line, set).ok()?;
        let mut runs: Line = Vec::new();
        for (text, op) in ScopeRegionIterator::new(&ops, line) {
            stack.apply(op).ok()?;
            let text = text.trim_end_matches(['\n', '\r']);
            if text.is_empty() {
                continue;
            }
            // coloured as the innermost scope that colours anything, as nested spans would be
            let kind = stack
                .as_slice()
                .iter()
                .rev()
                .find_map(|scope| *kinds.entry(*scope).or_insert_with(|| scope_kind(*scope)));
            // a run of the same kind as the last carries on from it
            let text = text.replace('\t', "    ");
            match runs.last_mut() {
                Some((last, run)) if *last == kind => run.push_str(&text),
                _ => runs.push((kind, text)),
            }
        }
        highlighted.push(runs);
    }
    Some(highlighted)
}

/// Code left unhighlighted, since this build highlights none
///
/// # Arguments
///
/// * `language` - The language, by its name or a file extension
/// * `code` - The code
#[cfg(not(feature = "highlight"))]
pub fn lines(language: &str, code: &str) -> Option<Vec<Line>> {
    // nothing highlights here
    let _ = (language, code);
    None
}

#[cfg(all(test, feature = "highlight"))]
mod tests {
    use super::*;

    /// The text of a line's runs of one kind, joined
    ///
    /// # Arguments
    ///
    /// * `line` - The line
    /// * `kind` - The kind
    fn of(line: &Line, kind: Option<Hl>) -> Vec<&str> {
        line.iter()
            .filter(|(k, _)| *k == kind)
            .map(|(_, text)| text.trim())
            .filter(|text| !text.is_empty())
            .collect()
    }

    /// A rust fn is highlighted line by line as the app's theme colours its spans: `fn` and
    /// `let` as keywords, the fn's name as a title, a string, each comment, and each line of a
    /// comment over several, with operators plain (C209)
    #[test]
    fn a_rust_fn_is_highlighted_line_by_line() {
        let code = "/// Says hi\nfn hi(n: u32) -> u32 {\n\tlet s = \"hi\"; // say it\n    /* one\n       two */\n    n + 1\n}\n";
        let lines = lines("rs", code).unwrap();
        assert_eq!(lines.len(), 7);
        // every line's text is as written, its tab four spaces, its line ending dropped
        let text: Vec<String> = lines
            .iter()
            .map(|line| line.iter().map(|(_, text)| text.as_str()).collect())
            .collect();
        assert_eq!(text[2], "    let s = \"hi\"; // say it");
        assert_eq!(text[6], "}");
        // a doc comment, the fn's name and its words
        assert_eq!(of(&lines[0], Some(Hl::Comment)), ["/// Says hi"]);
        assert_eq!(lines[1][0], (Some(Hl::Keyword), "fn".to_string()));
        assert_eq!(of(&lines[1], Some(Hl::Title)), ["hi"]);
        // a built-in type is storage, which the theme colours as a keyword
        assert_eq!(of(&lines[1], Some(Hl::Keyword)), ["fn", "u32", "u32"]);
        // a keyword, a string and a comment on one line
        assert!(
            of(&lines[2], Some(Hl::Keyword)).contains(&"let"),
            "{:?}",
            lines[2]
        );
        assert_eq!(of(&lines[2], Some(Hl::String)), ["\"hi\""]);
        assert_eq!(of(&lines[2], Some(Hl::Comment)), ["// say it"]);
        // a comment over two lines colours each
        assert_eq!(of(&lines[3], Some(Hl::Comment)), ["/* one"]);
        assert_eq!(of(&lines[4], Some(Hl::Comment)), ["two */"]);
        // and an operator is plain
        assert!(
            lines[5]
                .iter()
                .any(|(kind, text)| text.contains('+') && *kind != Some(Hl::Keyword)),
            "{:?}",
            lines[5]
        );
        // a language no syntax knows has no lines
        assert!(super::lines("nonesuch", "x\n").is_none());
        assert!(super::lines("txt", "x\n").is_none());
    }
}
