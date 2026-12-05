//! A document cut into windows a model embeds whole, as X8's spike cut them (C178)
//!
//! bge reads at most 512 wordpieces, its `[CLS]` and `[SEP]` among them, so a longer document is
//! cut into windows of at most [`WINDOW`] wordpieces by bge's own tokenizer, and a document scores
//! by its best window. Each window after the first is led by the document's title, so it still
//! says what it is part of. A window is a span of the document's text, cut where a wordpiece
//! starts or ends.
//!
//! An item of code is cut as X11's spike cut it (C206): its text is its path, then its own
//! source, and each window after the first is led by its path and its head, such as a fn's
//! signature, which isn't the opening of its text, so its wordpieces are counted on their own.

use crate::index::Document;
use crate::index::documents::Kind;

/// The most wordpieces a window holds, bge's 512 less its `[CLS]` and `[SEP]`
pub const WINDOW: usize = 510;

/// The most wordpieces a title may hold and still lead each window after the first
pub const LEAD: usize = 64;

/// A document's text a model embeds: a knowledge document's three fields, title first, its
/// empty fields left out, or an item's path, then its own source (C206)
///
/// # Arguments
///
/// * `doc` - The document
pub fn text(doc: &Document) -> String {
    // an item's path and source, as X11 embedded them
    if doc.kind == Kind::Code {
        return format!("{}\n{}", doc.title, doc.body);
    }
    doc.fields()
        .iter()
        .filter(|field| !field.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
}

/// What leads each of a document's windows after its first: a knowledge document's title, or
/// an item's path and head (C206)
///
/// # Arguments
///
/// * `doc` - The document
pub fn lead(doc: &Document) -> String {
    match doc.kind {
        // an item's path and head, which aren't its text's opening
        Kind::Code => format!(
            "{} {}",
            doc.title,
            doc.facets.head.as_deref().unwrap_or_default()
        )
        .trim()
        .to_string(),
        // a knowledge document's title, which opens its text
        _ => doc.title.trim().to_string(),
    }
}

/// Whether a document's lead opens its text, so its wordpieces are the text's first ones,
/// rather than counted on their own, as an item's are (C206)
///
/// # Arguments
///
/// * `doc` - The document
pub fn lead_opens(doc: &Document) -> bool {
    doc.kind != Kind::Code
}

/// How many of a text's tokens a lead that opens it takes, as a knowledge document's title opens
/// its text
///
/// # Arguments
///
/// * `lead` - The lead
/// * `offsets` - Each of the text's tokens' byte range, in order
pub fn opening_tokens(lead: &str, offsets: &[(usize, usize)]) -> usize {
    offsets
        .iter()
        .take_while(|(start, _)| *start < lead.len())
        .count()
}

/// The byte ranges of a text's windows, from its tokens' byte ranges
///
/// The first window takes the text's first `window` tokens from its start; each one after it
/// takes the next `window - lead` tokens, leaving room for the title that leads it.
///
/// # Arguments
///
/// * `offsets` - Each token's byte range in the text, in order
/// * `len` - The text's length in bytes
/// * `window` - The most tokens a window holds
/// * `lead` - How many tokens the title leading each later window takes
pub fn windows(
    offsets: &[(usize, usize)],
    len: usize,
    window: usize,
    lead: usize,
) -> Vec<(usize, usize)> {
    // a text that fits is one window, the whole of it
    if offsets.len() <= window {
        return vec![(0, len)];
    }
    // the first window from the text's start, then the rest a stride at a time
    let mut ranges = vec![(0, offsets[window - 1].1)];
    let stride = window - lead;
    let mut start = window;
    while start < offsets.len() {
        let end = (start + stride).min(offsets.len());
        // the last window runs to the text's end
        let stop = if end == offsets.len() {
            len
        } else {
            offsets[end - 1].1
        };
        ranges.push((offsets[start].0, stop));
        start = end;
    }
    ranges
}

/// The nearest char boundary at or before a byte offset
///
/// # Arguments
///
/// * `text` - The text
/// * `at` - The byte offset
fn boundary(text: &str, mut at: usize) -> usize {
    // step back until the offset starts a char
    at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// A document's text cut into windows by its tokens' byte ranges, each after the first led by
/// its lead where the lead is short
///
/// # Arguments
///
/// * `text` - The document's text, as [`text`] makes it
/// * `lead` - What leads each window after the first, as [`lead`] makes it
/// * `lead_tokens` - How many wordpieces the lead is
/// * `offsets` - Each of its text's tokens' byte range in `text`
pub fn cut(text: &str, lead: &str, lead_tokens: usize, offsets: &[(usize, usize)]) -> Vec<String> {
    // the lead leads later windows only where it is short
    let lead_tokens = if !lead.is_empty() && lead_tokens <= LEAD {
        lead_tokens
    } else {
        0
    };
    windows(offsets, text.len(), WINDOW, lead_tokens)
        .into_iter()
        .enumerate()
        .map(|(i, (start, end))| {
            // the window's span, led by the lead after the first
            let span = &text[boundary(text, start)..boundary(text, end)];
            if i == 0 || lead_tokens == 0 {
                span.to_string()
            } else {
                format!("{lead}\n{span}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{cut, lead, lead_opens, opening_tokens, text, windows};
    use crate::index::documents::{Document, Facets, Kind, Scope, Source};

    /// One-byte tokens a space apart: token `i` is bytes `2i..2i+1`
    ///
    /// # Arguments
    ///
    /// * `n` - How many tokens
    fn spaced(n: usize) -> Vec<(usize, usize)> {
        (0..n).map(|i| (2 * i, 2 * i + 1)).collect()
    }

    /// A node's document with a title and nothing else
    ///
    /// # Arguments
    ///
    /// * `title` - Its title
    fn titled(title: &str) -> Document {
        Document {
            scope: Scope::Plan("central".to_string()),
            source: Source::Node("C1".to_string()),
            link: "node:C1".to_string(),
            kind: Kind::Node,
            title: title.to_string(),
            description: String::new(),
            body: String::new(),
            facets: Facets::default(),
        }
    }

    /// A text that fits is one window, and a longer one is cut into windows within the limit,
    /// each later one leaving room for its lead
    #[test]
    fn windows_stay_within_the_limit() {
        // ten tokens fit a window of ten
        assert_eq!(windows(&spaced(10), 19, 10, 3), vec![(0, 19)]);
        // twenty-five tokens: ten, then strides of seven, the last to the text's end
        let ranges = windows(&spaced(25), 49, 10, 3);
        assert_eq!(ranges, vec![(0, 19), (20, 33), (34, 47), (48, 49)]);
        // every token is in exactly one window, and none holds more than its share
        let tokens = |(start, end): (usize, usize)| (start..end).filter(|b| b % 2 == 0).count();
        assert_eq!(ranges.iter().map(|r| tokens(*r)).sum::<usize>(), 25);
        assert!(ranges[1..].iter().all(|r| tokens(*r) <= 7));
    }

    /// Each window after the first is led by the document's title
    #[test]
    fn later_windows_are_led_by_the_title() {
        // a document whose title is its text's first two tokens
        let doc = titled("C1 Title");
        let words: Vec<String> = (0..600).map(|i| format!("w{i}")).collect();
        let text = format!("C1 Title\n{}", words.join(" "));
        // its tokens: the title's two, then each word
        let mut offsets = vec![(0, 2), (3, 8)];
        let mut at = 9;
        for word in &words {
            offsets.push((at, at + word.len()));
            at += word.len() + 1;
        }
        let lead = lead(&doc);
        assert!(lead_opens(&doc));
        let windows = cut(&text, &lead, opening_tokens(&lead, &offsets), &offsets);
        // 602 tokens: 510, then the other 92 led by the title
        assert_eq!(windows.len(), 2);
        assert!(windows[0].starts_with("C1 Title\nw0 "));
        assert!(windows[1].starts_with("C1 Title\nw508 "));
        assert!(windows[1].ends_with("w599"));
    }

    /// A document's text is its fields, title first, its empty ones left out
    #[test]
    fn a_text_leaves_out_empty_fields() {
        // a title and a body, with an empty description between them
        let mut doc = titled("C1 Title");
        doc.description = "  ".to_string();
        doc.body = "Its body.".to_string();
        assert_eq!(text(&doc), "C1 Title\nIts body.");
    }

    /// An item's text is its path, then its source, its docs and head left to BM25, and each of
    /// its windows after the first is led by its path and head, counted on their own (C206)
    #[test]
    fn code_windows_are_led_by_path_and_head() {
        // an item whose source runs to 600 words
        let words: Vec<String> = (0..600).map(|i| format!("w{i}")).collect();
        let doc = Document {
            scope: Scope::Project,
            source: Source::Code("src/a.rs".to_string()),
            link: "code:src/a.rs::f".to_string(),
            kind: Kind::Code,
            title: "a::f".to_string(),
            description: "Makes one\nfn f()".to_string(),
            body: words.join(" "),
            facets: Facets {
                head: Some("fn f()".to_string()),
                ..Facets::default()
            },
        };
        let text = text(&doc);
        assert!(text.starts_with("a::f\nw0 w1 "));
        assert!(!text.contains("Makes one"));
        // its lead is its path and head, which its text doesn't open with
        assert_eq!(lead(&doc), "a::f fn f()");
        assert!(!lead_opens(&doc));
        // its tokens: the path's one, then each word
        let mut offsets = vec![(0, 4)];
        let mut at = 5;
        for word in &words {
            offsets.push((at, at + word.len()));
            at += word.len() + 1;
        }
        // 601 tokens: 510, then the other 91 led by the path and head, of five wordpieces
        let windows = cut(&text, &lead(&doc), 5, &offsets);
        assert_eq!(windows.len(), 2);
        assert!(windows[0].starts_with("a::f\nw0 "));
        assert!(windows[1].starts_with("a::f fn f()\nw509 "));
        assert!(windows[1].ends_with("w599"));
    }
}
