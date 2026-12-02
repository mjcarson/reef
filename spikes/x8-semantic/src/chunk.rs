//! A document cut into windows a model embeds whole
//!
//! bge reads at most 512 wordpieces, its `[CLS]` and `[SEP]` among them, so a longer document
//! is cut into windows of at most [`WINDOW`] wordpieces by bge's own tokenizer, and a document
//! scores by its best window. Each window after the first is led by the document's title, so it
//! still says what it is part of. A window is a span of the document's text, so each model
//! tokenizes it itself: potion's vocabulary isn't bge's, but it reads any length.

use std::path::Path;
use tokenizers::Tokenizer;

use x7_search::docs::Document;

/// The most wordpieces a window holds, bge's 512 less its `[CLS]` and `[SEP]`
pub const WINDOW: usize = 510;

/// The most wordpieces a title may hold and still lead each window after the first
pub const LEAD: usize = 64;

/// One window of one document
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    /// The document's index in its corpus
    pub doc: usize,
    /// The window's text
    pub text: String,
}

/// A document's three fields as one text, title first, its empty fields left out
///
/// # Arguments
///
/// * `doc` - The document
pub fn text(doc: &Document) -> String {
    doc.fields()
        .iter()
        .filter(|field| !field.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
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

/// Cuts documents into windows by bge's tokenizer
pub struct Chunker {
    /// bge's WordPiece tokenizer, with no truncation and no padding
    tokenizer: Tokenizer,
}

impl Chunker {
    /// A chunker over bge's tokenizer, read from its `tokenizer.json`
    ///
    /// # Arguments
    ///
    /// * `path` - bge's `tokenizer.json`
    pub fn load(path: &Path) -> anyhow::Result<Chunker> {
        // read it, then let it count every token rather than cut or pad
        let mut tokenizer = Tokenizer::from_file(path).map_err(anyhow::Error::msg)?;
        tokenizer
            .with_truncation(None)
            .map_err(anyhow::Error::msg)?;
        tokenizer.with_padding(None);
        Ok(Chunker { tokenizer })
    }

    /// Every document's windows, in the documents' order
    ///
    /// # Arguments
    ///
    /// * `docs` - The documents
    pub fn chunks(&self, docs: &[Document]) -> anyhow::Result<Vec<Chunk>> {
        // each document's text, tokenized all at once
        let texts: Vec<String> = docs.iter().map(text).collect();
        let encodings = self
            .tokenizer
            .encode_batch(texts.iter().map(String::as_str).collect::<Vec<_>>(), false)
            .map_err(anyhow::Error::msg)?;
        let mut chunks = Vec::with_capacity(docs.len());
        for (index, ((doc, text), encoding)) in docs.iter().zip(&texts).zip(&encodings).enumerate()
        {
            chunks.extend(cut(index, doc, text, encoding.get_offsets()));
        }
        Ok(chunks)
    }

    /// One document's windows
    ///
    /// # Arguments
    ///
    /// * `index` - The document's index in its corpus
    /// * `doc` - The document
    pub fn chunk(&self, index: usize, doc: &Document) -> anyhow::Result<Vec<Chunk>> {
        // its text tokenized, then cut
        let text = text(doc);
        let encoding = self
            .tokenizer
            .encode(text.as_str(), false)
            .map_err(anyhow::Error::msg)?;
        Ok(cut(index, doc, &text, encoding.get_offsets()))
    }
}

/// A document's text cut into windows by its tokens' byte ranges
///
/// # Arguments
///
/// * `index` - The document's index in its corpus
/// * `doc` - The document
/// * `text` - Its text, title first
/// * `offsets` - Each of its tokens' byte range in `text`
pub fn cut(index: usize, doc: &Document, text: &str, offsets: &[(usize, usize)]) -> Vec<Chunk> {
    // the title leads later windows only where it is short, and is the text's first tokens
    let title = doc.title.trim();
    let title_tokens = offsets
        .iter()
        .take_while(|(start, _)| *start < title.len())
        .count();
    let lead = if !title.is_empty() && title_tokens <= LEAD {
        title_tokens
    } else {
        0
    };
    windows(offsets, text.len(), WINDOW, lead)
        .into_iter()
        .enumerate()
        .map(|(i, (start, end))| {
            // the window's span, led by the title after the first
            let span = &text[boundary(text, start)..boundary(text, end)];
            let text = if i == 0 || lead == 0 {
                span.to_string()
            } else {
                format!("{title}\n{span}")
            };
            Chunk { doc: index, text }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use x7_search::docs::Kind;

    /// One-byte tokens a space apart: token `i` is bytes `2i..2i+1`
    ///
    /// # Arguments
    ///
    /// * `n` - How many tokens
    fn spaced(n: usize) -> Vec<(usize, usize)> {
        (0..n).map(|i| (2 * i, 2 * i + 1)).collect()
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
        let doc = Document {
            link: "node:C1".into(),
            kind: Kind::Node,
            title: "C1 Title".into(),
            description: String::new(),
            body: String::new(),
        };
        let words: Vec<String> = (0..600).map(|i| format!("w{i}")).collect();
        let text = format!("C1 Title\n{}", words.join(" "));
        // its tokens: the title's two, then each word
        let mut offsets = vec![(0, 2), (3, 8)];
        let mut at = 9;
        for word in &words {
            offsets.push((at, at + word.len()));
            at += word.len() + 1;
        }
        let chunks = cut(0, &doc, &text, &offsets);
        // 602 tokens: 510, then the other 92 led by the title
        assert_eq!(chunks.len(), 2);
        assert!(chunks[0].text.starts_with("C1 Title\nw0 "));
        assert!(chunks[1].text.starts_with("C1 Title\nw508 "));
        assert!(chunks[1].text.ends_with("w599"));
    }
}
