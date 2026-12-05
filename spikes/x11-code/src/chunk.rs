//! An item cut into windows a model embeds whole, as knowledge search cuts a document
//!
//! An item's text is its path, then its own source. bge reads at most 512 wordpieces, so a
//! longer text is cut into windows of at most [`WINDOW`] wordpieces by bge's own tokenizer with
//! X8's [`windows`], and each window after the first is led by the item's path and head, so it
//! still says what it is part of. An item scores by its best window. Every model embeds the
//! same windows, each tokenizing them itself.

use std::path::Path;
use tokenizers::Tokenizer;

use x8_semantic::chunk::{LEAD, WINDOW, windows};

use crate::corpus::Item;

/// One window of one item
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    /// The item's index in its corpus
    pub item: usize,
    /// The window's text
    pub text: String,
}

/// An item's whole text: its path, then its own source
///
/// # Arguments
///
/// * `item` - The item
pub fn text(item: &Item) -> String {
    format!("{}\n{}", item.path, item.source)
}

/// What leads each window after an item's first: its path and head
///
/// # Arguments
///
/// * `item` - The item
pub fn lead(item: &Item) -> String {
    format!("{} {}", item.path, item.head).trim().to_string()
}

/// Cuts items into windows by bge's tokenizer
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

    /// Every item's windows, in the items' order
    ///
    /// # Arguments
    ///
    /// * `items` - The items
    pub fn chunks(&self, items: &[Item]) -> anyhow::Result<Vec<Chunk>> {
        // each item's text and lead, tokenized a batch at a time
        let mut chunks = Vec::with_capacity(items.len());
        for (batch, part) in items.chunks(1024).enumerate() {
            let texts: Vec<String> = part.iter().map(text).collect();
            let leads: Vec<String> = part.iter().map(lead).collect();
            let encodings = self
                .tokenizer
                .encode_batch(texts.iter().map(String::as_str).collect::<Vec<_>>(), false)
                .map_err(anyhow::Error::msg)?;
            let led = self
                .tokenizer
                .encode_batch(leads.iter().map(String::as_str).collect::<Vec<_>>(), false)
                .map_err(anyhow::Error::msg)?;
            for (i, ((text, lead), (encoding, lead_encoding))) in texts
                .iter()
                .zip(&leads)
                .zip(encodings.iter().zip(&led))
                .enumerate()
            {
                let index = batch * 1024 + i;
                chunks.extend(cut(
                    index,
                    text,
                    lead,
                    lead_encoding.len(),
                    encoding.get_offsets(),
                ));
            }
        }
        Ok(chunks)
    }

    /// How many wordpieces a text is
    ///
    /// # Arguments
    ///
    /// * `text` - The text
    pub fn count(&self, text: &str) -> anyhow::Result<usize> {
        Ok(self
            .tokenizer
            .encode(text, false)
            .map_err(anyhow::Error::msg)?
            .len())
    }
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

/// An item's text cut into windows by its tokens' byte ranges
///
/// # Arguments
///
/// * `index` - The item's index in its corpus
/// * `text` - Its text, its path first
/// * `lead` - What leads each window after the first
/// * `lead_tokens` - How many wordpieces the lead is
/// * `offsets` - Each of its text's tokens' byte range
pub fn cut(
    index: usize,
    text: &str,
    lead: &str,
    lead_tokens: usize,
    offsets: &[(usize, usize)],
) -> Vec<Chunk> {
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
            let text = if i == 0 || lead_tokens == 0 {
                span.to_string()
            } else {
                format!("{lead}\n{span}")
            };
            Chunk { item: index, text }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One-word tokens a space apart, with their byte ranges
    ///
    /// # Arguments
    ///
    /// * `n` - How many words
    fn words(n: usize) -> (String, Vec<(usize, usize)>) {
        // each word `wN`, a space between
        let mut text = String::new();
        let mut offsets = Vec::new();
        for i in 0..n {
            if i > 0 {
                text.push(' ');
            }
            let start = text.len();
            text.push_str(&format!("w{i}"));
            offsets.push((start, text.len()));
        }
        (text, offsets)
    }

    /// An item that fits is one window, and each later window of a longer one is led by its
    /// path and head, leaving room for them
    #[test]
    fn later_windows_are_led() {
        // 300 tokens fit one window
        let (short, offsets) = words(300);
        let chunks = cut(3, &short, "a::f fn f()", 5, &offsets);
        assert_eq!(chunks.len(), 1);
        assert_eq!(
            (chunks[0].item, chunks[0].text.as_str()),
            (3, short.as_str())
        );
        // 1,000 tokens: 510, then strides of 505 each led by the lead
        let (long, offsets) = words(1000);
        let chunks = cut(0, &long, "a::f fn f()", 5, &offsets);
        assert_eq!(chunks.len(), 2);
        assert!(chunks[0].text.starts_with("w0 "));
        assert!(chunks[1].text.starts_with("a::f fn f()\nw510 "));
        assert!(chunks[1].text.ends_with("w999"));
        // a lead too long leads nothing
        let chunks = cut(0, &long, "a::f fn f()", LEAD + 1, &offsets);
        assert!(chunks[1].text.starts_with("w510 "));
    }
}
