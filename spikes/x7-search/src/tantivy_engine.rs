//! tantivy in RAM, with the shared analyzer registered as its tokenizer
//!
//! The index is `Index::create_in_ram`, its `link` a raw stored field it is replaced by, and its
//! text fields stored, so grep reads them back from its doc store. Terms are indexed with their
//! frequencies and no positions, as the in-house index keeps them. One writer, with one
//! indexing thread and a 50 MB budget, is kept beside the reader, since the write path needs it.
//!
//! A query is the `BooleanQuery` tantivy's `QueryParser` builds from plain words over the three
//! fields with their boosts: a `Should` clause for each term and field, a `BoostQuery` around a
//! `TermQuery`. It is built here from the shared analyzer's terms, since `QueryParser` would
//! read a word that splits into several terms (`x7-search`, `what's`) as a phrase, and its
//! syntax (`a:b`, `-c`) as operators, where the in-house index takes plain terms.

use regex::Regex;
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, BoostQuery, Occur, Query, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions, Value,
};
use tantivy::tokenizer::{Token, TokenStream, Tokenizer};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term};

use crate::analyze::Analyzer;
use crate::docs::Document;
use crate::{BOOSTS, Engine, Hit, Line, grep_fields};

/// The name the shared analyzer is registered under
const TOKENIZER: &str = "x7";

/// The writer's memory budget
const BUDGET: usize = 50_000_000;

/// The shared analyzer as a tantivy tokenizer
#[derive(Clone, Default)]
pub struct X7Tokenizer {
    /// The analyzer it wraps
    analyzer: Analyzer,
}

/// The terms of one text, handed to tantivy one at a time
pub struct X7Stream {
    /// The text's terms, with their offsets and positions
    tokens: Vec<Token>,
    /// How many have been handed out
    at: usize,
}

impl Tokenizer for X7Tokenizer {
    type TokenStream<'a> = X7Stream;

    /// Analyzes a text into its terms
    ///
    /// # Arguments
    ///
    /// * `text` - The text to analyze
    fn token_stream<'a>(&'a mut self, text: &'a str) -> X7Stream {
        // each term with its byte range and position
        let mut tokens = Vec::new();
        self.analyzer.each(text, |term, from, to| {
            tokens.push(Token {
                offset_from: from,
                offset_to: to,
                position: tokens.len(),
                text: term.to_string(),
                position_length: 1,
            });
        });
        X7Stream { tokens, at: 0 }
    }
}

impl TokenStream for X7Stream {
    /// Moves to the next term, saying whether there was one
    fn advance(&mut self) -> bool {
        // step past the last term handed out
        if self.at < self.tokens.len() {
            self.at += 1;
            true
        } else {
            false
        }
    }

    /// The term moved to last
    fn token(&self) -> &Token {
        &self.tokens[self.at - 1]
    }

    /// The term moved to last, to change
    fn token_mut(&mut self) -> &mut Token {
        &mut self.tokens[self.at - 1]
    }
}

/// The index's fields
#[derive(Clone, Copy)]
struct Fields {
    /// The document's link, raw, which a replace deletes by
    link: Field,
    /// Its title, description and body, in the order their boosts are listed
    text: [Field; 3],
}

/// tantivy in RAM over a project's documents
pub struct Tantivy {
    /// The analyzer queries are split by
    analyzer: Analyzer,
    /// The index's fields
    fields: Fields,
    /// The writer, kept for the write path
    writer: IndexWriter<TantivyDocument>,
    /// The reader, reloaded after each commit
    reader: IndexReader,
}

impl Tantivy {
    /// A document as tantivy stores it
    ///
    /// # Arguments
    ///
    /// * `doc` - The document
    fn document(&self, doc: &Document) -> TantivyDocument {
        to_tantivy(self.fields, doc)
    }
}

/// A document as tantivy stores it, by the index's fields
///
/// # Arguments
///
/// * `fields` - The index's fields
/// * `doc` - The document
fn to_tantivy(fields: Fields, doc: &Document) -> TantivyDocument {
    // its link, then its text fields
    let mut stored = TantivyDocument::default();
    stored.add_text(fields.link, &doc.link);
    for (field, text) in fields.text.into_iter().zip(doc.fields()) {
        stored.add_text(field, text);
    }
    stored
}

impl Engine for Tantivy {
    const NAME: &'static str = "tantivy";

    /// Indexes a project's documents in RAM, with one commit
    ///
    /// # Arguments
    ///
    /// * `docs` - The documents to index
    fn build(docs: &[Document]) -> anyhow::Result<Self> {
        // the link raw and stored, the text fields by the shared analyzer and stored
        let mut schema = Schema::builder();
        let link = schema.add_text_field("link", STRING | STORED);
        let options = TextOptions::default()
            .set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer(TOKENIZER)
                    .set_index_option(IndexRecordOption::WithFreqs),
            )
            .set_stored();
        let text = ["title", "description", "body"]
            .map(|name| schema.add_text_field(name, options.clone()));
        let fields = Fields { link, text };
        // the index in RAM, with the shared analyzer as its tokenizer
        let index = Index::create_in_ram(schema.build());
        index
            .tokenizers()
            .register(TOKENIZER, X7Tokenizer::default());
        // one writer thread, then every document and one commit
        let mut writer = index.writer_with_num_threads(1, BUDGET)?;
        for doc in docs {
            writer.add_document(to_tantivy(fields, doc))?;
        }
        writer.commit()?;
        // a reader reloaded by hand, after each commit
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        Ok(Tantivy {
            analyzer: Analyzer::default(),
            fields,
            writer,
            reader,
        })
    }

    /// The best hits for a query, as tantivy scores the query `QueryParser` would build
    ///
    /// # Arguments
    ///
    /// * `query` - The query's text
    /// * `limit` - How many hits to return at most
    fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Hit>> {
        // a boosted term query for each term in each field, any of which may match
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        for term in self.analyzer.unique_terms(query) {
            for (field, boost) in self.fields.text.into_iter().zip(BOOSTS) {
                let query = TermQuery::new(
                    Term::from_field_text(field, &term),
                    IndexRecordOption::WithFreqs,
                );
                clauses.push((
                    Occur::Should,
                    Box::new(BoostQuery::new(Box::new(query), boost)),
                ));
            }
        }
        // the best by score, each by its stored link
        let searcher = self.reader.searcher();
        let top = searcher.search(
            &BooleanQuery::new(clauses),
            &TopDocs::with_limit(limit).order_by_score(),
        )?;
        top.into_iter()
            .map(|(score, address)| {
                let doc: TantivyDocument = searcher.doc(address)?;
                let link = doc
                    .get_first(self.fields.link)
                    .and_then(|value| value.as_str())
                    .unwrap_or_default()
                    .to_string();
                Ok(Hit { link, score })
            })
            .collect()
    }

    /// Replaces the document with this one's link: a delete by its link, an add, a commit and
    /// the reader reloaded, so the next search sees it
    ///
    /// # Arguments
    ///
    /// * `doc` - The document as it now is
    fn replace(&mut self, doc: Document) -> anyhow::Result<()> {
        // delete the old one by its link, then add the new one
        self.writer
            .delete_term(Term::from_field_text(self.fields.link, &doc.link));
        self.writer.add_document(self.document(&doc))?;
        // commit, and have the reader see the commit
        self.writer.commit()?;
        self.reader.reload()?;
        Ok(())
    }

    /// Every line of every live document a pattern matches, read back from the doc store
    ///
    /// # Arguments
    ///
    /// * `pattern` - The pattern to match each line against
    fn grep(&self, pattern: &Regex) -> anyhow::Result<Vec<Line>> {
        let mut found = Vec::new();
        // each segment's live documents, decompressed from its store in turn
        let searcher = self.reader.searcher();
        for segment in searcher.segment_readers() {
            let store = segment.get_store_reader(1)?;
            for doc in store.iter::<TantivyDocument>(segment.alive_bitset()) {
                let doc = doc?;
                // its link and its fields as stored
                let field = |field| {
                    doc.get_first(field)
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                };
                let [title, description, body] = self.fields.text;
                grep_fields(
                    field(self.fields.link),
                    [field(title), field(description), field(body)],
                    pattern,
                    &mut found,
                );
            }
        }
        Ok(found)
    }
}
