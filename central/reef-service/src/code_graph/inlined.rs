//! A fn's source drawn in its box: its lines numbered as its file numbers them, each highlighted
//! as the app's theme colours code, and the line that declares it, which arrows into it enter
//! at (C209)

use reef_api::code::{CodeItem, CodeLines, CodeRun, Hl, plain};
use reef_render::highlight;

/// The widest a line of inlined code is drawn, in characters, as wide as rustfmt makes one; a
/// longer one is cut, ending in `…`
pub const CODE_LINE_MAX: usize = 100;

/// An item's source as its box draws it inlined: its lines from its file's text, numbered as
/// the file numbers them, each highlighted by the file's language or plain where none
/// highlights it, each cut to [`CODE_LINE_MAX`] characters, and the line that declares it
///
/// # Arguments
///
/// * `file` - The item's file, whose extension names its language
/// * `item` - The item
/// * `text` - Its file's text
pub fn code_lines(file: &str, item: &CodeItem, text: &str) -> CodeLines {
    // its lines, highlighted by its file's language where a syntax knows it
    let source = item.source(text);
    let language = std::path::Path::new(file)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    let lines: Vec<Vec<CodeRun>> = match highlight::lines(language, &source) {
        Some(lines) => lines
            .into_iter()
            .map(|line| {
                line.into_iter()
                    .map(|(kind, text)| CodeRun(kind.map(hl), text))
                    .collect()
            })
            .collect(),
        // else each line plain, as the highlighter would leave it
        None => source
            .lines()
            .map(|line| match line.is_empty() {
                true => Vec::new(),
                false => vec![CodeRun(None, line.replace('\t', "    "))],
            })
            .collect(),
    };
    // each cut to what a box draws, and the line that declares it found
    let lines: Vec<Vec<CodeRun>> = lines.into_iter().map(cut).collect();
    let head = head(&item.name, &lines);
    CodeLines {
        first: item.span.start.max(1),
        head,
        lines,
    }
}

/// The kind the API names for a kind the highlighter colours
///
/// # Arguments
///
/// * `kind` - The highlighter's kind
fn hl(kind: highlight::Hl) -> Hl {
    match kind {
        highlight::Hl::Comment => Hl::Comment,
        highlight::Hl::String => Hl::String,
        highlight::Hl::Keyword => Hl::Keyword,
        highlight::Hl::Number => Hl::Number,
        highlight::Hl::Title => Hl::Title,
        highlight::Hl::Variable => Hl::Variable,
    }
}

/// A line cut to [`CODE_LINE_MAX`] characters, its last kept run ending in `…`, or as it is
/// where it fits
///
/// # Arguments
///
/// * `line` - The line's runs
fn cut(line: Vec<CodeRun>) -> Vec<CodeRun> {
    // as it is where it fits
    let chars: usize = line.iter().map(|run| run.1.chars().count()).sum();
    if chars <= CODE_LINE_MAX {
        return line;
    }
    // else the runs that fit before the `…`, the last of them cut
    let mut room = CODE_LINE_MAX - 1;
    let mut kept = Vec::new();
    for CodeRun(kind, text) in line {
        let count = text.chars().count();
        if count >= room {
            let mut text: String = text.chars().take(room).collect();
            text.push('…');
            kept.push(CodeRun(kind, text));
            break;
        }
        room -= count;
        kept.push(CodeRun(kind, text));
    }
    kept
}

/// Which of an item's lines declares it, from 0: the first that writes `fn` and its own name,
/// else the first that is neither an attribute nor a comment, else its first
///
/// # Arguments
///
/// * `name` - The item's name in its file
/// * `lines` - Its lines
fn head(name: &str, lines: &[Vec<CodeRun>]) -> u32 {
    // its own name, past its owner and without the count that tells twins apart
    let plain = plain(name);
    let own = plain.rsplit("::").next().unwrap_or(&plain);
    let own = own.split('#').next().unwrap_or(own);
    let declares = format!("fn {own}");
    let texts: Vec<String> = lines
        .iter()
        .map(|line| line.iter().map(|run| run.1.as_str()).collect())
        .collect();
    // the line writing `fn` and its name, the name ending there
    let named = texts.iter().position(|text| {
        text.match_indices(&declares).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let after = text[at + declares.len()..].chars().next();
            !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
        })
    });
    // else the first that isn't an attribute or a comment
    let written = || {
        texts.iter().position(|text| {
            let text = text.trim_start();
            !text.is_empty()
                && !text.starts_with('#')
                && !text.starts_with("//")
                && !text.starts_with("/*")
                && !text.starts_with('*')
        })
    };
    named.or_else(written).unwrap_or(0) as u32
}

/// Whether a character can be part of a Rust identifier
///
/// # Arguments
///
/// * `c` - The character
fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;
    use reef_api::code::Fingerprint;
    use reef_api::outline::{ItemKind, Span};

    /// An item of a name over some of its file's lines
    ///
    /// # Arguments
    ///
    /// * `name` - Its name in its file
    /// * `start` - Its first line, from 1
    /// * `end` - Its last line
    fn item(name: &str, start: u32, end: u32) -> CodeItem {
        CodeItem {
            name: name.to_string(),
            kind: ItemKind::Fn,
            owner: None,
            via: None,
            span: Span { start, end },
            sig: Fingerprint(0),
            body: Fingerprint(0),
            signature: None,
        }
    }

    /// The text of a line's runs
    ///
    /// # Arguments
    ///
    /// * `line` - The line's runs
    fn text(line: &[CodeRun]) -> String {
        line.iter().map(|run| run.1.as_str()).collect()
    }

    /// A fn's lines are numbered from its first, its doc comments and attributes among them,
    /// highlighted, its declaring line found past them, and a line past the widest cut (C209)
    #[test]
    fn a_fns_code_is_numbered_and_headed() {
        let long = format!("    let s = \"{}\";", "x".repeat(120));
        let text = format!(
            "use std::fmt;\n\n/// Says hi\n#[inline]\n#[allow(\n    dead_code\n)]\npub fn hi_there(n: u32) -> u32 {{\n{long}\n    n + 1\n}}\n"
        );
        let code = code_lines("src/lib.rs", &item("hi_there", 3, 11), &text);
        assert_eq!(code.first, 3);
        assert_eq!(code.lines.len(), 9);
        assert_eq!(text_of(&code, 0), "/// Says hi");
        // its declaring line past the attribute over three lines
        assert_eq!(code.head, 5);
        assert_eq!(text_of(&code, 5), "pub fn hi_there(n: u32) -> u32 {");
        // highlighted: the doc comment a comment, `fn` a keyword, its name a title
        assert_eq!(
            code.lines[0],
            [CodeRun(Some(Hl::Comment), "/// Says hi".to_string())]
        );
        assert!(code.lines[5].contains(&CodeRun(Some(Hl::Title), "hi_there".to_string())));
        // the long line cut to the widest drawn, ending in `…`
        let cut = text_of(&code, 6);
        assert_eq!(cut.chars().count(), CODE_LINE_MAX);
        assert!(
            cut.ends_with('…') && cut.starts_with("    let s = \"xx"),
            "{cut}"
        );
        assert!(code.lines[6].iter().any(|run| run.0 == Some(Hl::String)));
        // a method found by its own name, past its type's, and a twin's count
        let text = "impl A {\n    /// b\n    fn b(&self) {}\n}\n";
        let code = code_lines("src/lib.rs", &item("A::b#2", 2, 3), text);
        assert_eq!((code.first, code.head), (2, 1));
        // `fn b` doesn't find `fn bc`, so the first line that isn't a comment is its head
        let text = "// x\nfn bc() {}\n";
        assert_eq!(code_lines("src/lib.rs", &item("b", 1, 2), text).head, 1);
        // a file no syntax highlights is plain, its tabs four spaces
        let code = code_lines("notes.txt", &item("b", 1, 2), "a\n\tb\n");
        assert_eq!(
            code.lines,
            [
                vec![CodeRun(None, "a".to_string())],
                vec![CodeRun(None, "    b".to_string())]
            ]
        );
    }

    /// The text of one of a fn's lines
    ///
    /// # Arguments
    ///
    /// * `code` - Its code
    /// * `at` - The line, from 0
    fn text_of(code: &CodeLines, at: usize) -> String {
        text(&code.lines[at])
    }
}
