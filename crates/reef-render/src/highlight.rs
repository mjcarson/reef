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
