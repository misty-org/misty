// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! The content index: what documents and code say, in one tantivy index under
//! `sources/content-index`, ranked by BM25. Every word of a search must appear; a phrase goes in
//! double quotes and a word ending in `*` matches what starts with it. A hit carries its source, its
//! path and a snippet around the best match. Only sources marked for contents (the folders lent to
//! agents and the ones the person asks for) are read into it. A recording's transcript goes in one
//! phrase at a time with its start (`put_spans`), so a hit on what was said carries the moment it was
//! said; a file's phrases share its key, so the file's hits come back once, at its best phrase.
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

use serde::Serialize;
use tantivy::{
    collector::TopDocs,
    doc,
    query::{BooleanQuery, FuzzyTermQuery, Occur, PhraseQuery, Query, TermQuery},
    schema::{Field, IndexRecordOption, Schema, Value, STORED, STRING, TEXT},
    snippet::SnippetGenerator,
    Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term,
};

use crate::{SourceError, SourceResult};

const WRITER_BUDGET: usize = 40_000_000;

#[derive(Clone, Copy)]
struct Fields {
    key: Field,
    source: Field,
    path: Field,
    name: Field,
    body: Field,
    at: Field,
}

fn schema() -> (Schema, Fields) {
    let mut builder = Schema::builder();
    let fields = Fields {
        key: builder.add_text_field("key", STRING),
        source: builder.add_text_field("source", STRING | STORED),
        path: builder.add_text_field("path", STRING | STORED),
        name: builder.add_text_field("name", TEXT | STORED),
        body: builder.add_text_field("body", TEXT | STORED),
        at: builder.add_u64_field("at", STORED),
    };
    (builder.build(), fields)
}

fn index_error(error: impl std::fmt::Display) -> SourceError {
    SourceError::Index(error.to_string())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub source: String,
    pub path: String,
    pub name: String,
    pub score: f32,
    pub snippet: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_ms: Option<u64>,
}

pub struct ContentIndex {
    pub fresh: bool,
    _index: Index,
    fields: Fields,
    reader: IndexReader,
    writer: Mutex<IndexWriter>,
}

fn key_of(source: &str, path: &str) -> String {
    format!("{source}\u{0}{path}")
}

impl ContentIndex {
    pub fn open(dir: &Path) -> SourceResult<Self> {
        let (schema, fields) = schema();
        file_access::fs::create_dir_all(dir)?;
        let (index, fresh) = match Index::open_in_dir(dir) {
            Ok(index) if index.schema() == schema => (index, false),
            _ => {
                let _ = file_access::fs::remove_dir_all(dir);
                file_access::fs::create_dir_all(dir)?;
                (
                    Index::create_in_dir(dir, schema).map_err(index_error)?,
                    true,
                )
            }
        };
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()
            .map_err(index_error)?;
        let writer = index
            .writer_with_num_threads(1, WRITER_BUDGET)
            .map_err(index_error)?;
        Ok(Self {
            fresh,
            _index: index,
            fields,
            reader,
            writer: Mutex::new(writer),
        })
    }

    fn writer(&self) -> MutexGuard<'_, IndexWriter> {
        self.writer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn put(&self, source: &str, path: &str, name: &str, body: &str) -> SourceResult<()> {
        let writer = self.writer();
        writer.delete_term(Term::from_field_text(
            self.fields.key,
            &key_of(source, path),
        ));
        writer
            .add_document(doc!(
                self.fields.key => key_of(source, path),
                self.fields.source => source.to_owned(),
                self.fields.path => path.to_owned(),
                self.fields.name => name.to_owned(),
                self.fields.body => body.to_owned(),
            ))
            .map_err(index_error)?;
        Ok(())
    }

    pub fn put_spans(
        &self,
        source: &str,
        path: &str,
        name: &str,
        spans: &[(u64, String)],
    ) -> SourceResult<()> {
        let writer = self.writer();
        writer.delete_term(Term::from_field_text(
            self.fields.key,
            &key_of(source, path),
        ));
        for (at, text) in spans {
            writer
                .add_document(doc!(
                    self.fields.key => key_of(source, path),
                    self.fields.source => source.to_owned(),
                    self.fields.path => path.to_owned(),
                    self.fields.name => name.to_owned(),
                    self.fields.body => text.to_owned(),
                    self.fields.at => *at,
                ))
                .map_err(index_error)?;
        }
        Ok(())
    }

    pub fn remove(&self, source: &str, path: &str) {
        self.writer().delete_term(Term::from_field_text(
            self.fields.key,
            &key_of(source, path),
        ));
    }

    pub fn remove_source(&self, source: &str) -> SourceResult<()> {
        let mut writer = self.writer();
        writer.delete_term(Term::from_field_text(self.fields.source, source));
        writer.commit().map_err(index_error)?;
        drop(writer);
        self.reader.reload().map_err(index_error)
    }

    pub fn commit(&self) -> SourceResult<()> {
        self.writer().commit().map_err(index_error)?;
        self.reader.reload().map_err(index_error)
    }

    fn word_query(&self, word: &str) -> Box<dyn Query> {
        let (word, prefix) = match word.strip_suffix('*') {
            Some(stem) => (stem, true),
            None => (word, false),
        };
        let word = word.to_lowercase();
        let either = |field: Field| -> Box<dyn Query> {
            let term = Term::from_field_text(field, &word);
            if prefix {
                Box::new(FuzzyTermQuery::new_prefix(term, 0, false))
            } else {
                Box::new(TermQuery::new(term, IndexRecordOption::WithFreqs))
            }
        };
        Box::new(BooleanQuery::new(vec![
            (Occur::Should, either(self.fields.body)),
            (Occur::Should, either(self.fields.name)),
        ]))
    }

    fn phrase_query(&self, phrase: &str) -> Option<Box<dyn Query>> {
        let words: Vec<String> = tokens(phrase);
        match words.len() {
            0 => None,
            1 => Some(self.word_query(&words[0])),
            _ => Some(Box::new(PhraseQuery::new(
                words
                    .iter()
                    .map(|word| Term::from_field_text(self.fields.body, word))
                    .collect(),
            ))),
        }
    }

    fn parse(&self, text: &str) -> Option<Box<dyn Query>> {
        let mut must: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('"') {
            for word in tokens_keeping_star(&rest[..open]) {
                must.push((Occur::Must, self.word_query(&word)));
            }
            let after = &rest[open + 1..];
            let close = after.find('"').unwrap_or(after.len());
            if let Some(phrase) = self.phrase_query(&after[..close]) {
                must.push((Occur::Must, phrase));
            }
            rest = after.get(close + 1..).unwrap_or("");
        }
        for word in tokens_keeping_star(rest) {
            must.push((Occur::Must, self.word_query(&word)));
        }
        (!must.is_empty()).then(|| Box::new(BooleanQuery::new(must)) as Box<dyn Query>)
    }

    pub fn search(
        &self,
        text: &str,
        sources: Option<&[String]>,
        under: Option<(&str, &str)>,
        limit: usize,
    ) -> SourceResult<Vec<Hit>> {
        let Some(mut query) = self.parse(text) else {
            return Ok(Vec::new());
        };
        if let Some(sources) = sources {
            let wanted: Vec<(Occur, Box<dyn Query>)> = sources
                .iter()
                .map(|source| {
                    let query: Box<dyn Query> = Box::new(TermQuery::new(
                        Term::from_field_text(self.fields.source, source),
                        IndexRecordOption::Basic,
                    ));
                    (Occur::Should, query)
                })
                .collect();
            query = Box::new(BooleanQuery::new(vec![
                (Occur::Must, query),
                (Occur::Must, Box::new(BooleanQuery::new(wanted))),
            ]));
        }
        let searcher = self.reader.searcher();
        let found = searcher
            .search(&*query, &TopDocs::with_limit(limit * 4).order_by_score())
            .map_err(index_error)?;
        let mut snippets =
            SnippetGenerator::create(&searcher, &*query, self.fields.body).map_err(index_error)?;
        snippets.set_max_num_chars(240);
        let mut hits: Vec<Hit> = Vec::new();
        for (score, address) in found {
            let document: TantivyDocument = searcher.doc(address).map_err(index_error)?;
            let text = |field: Field| {
                document
                    .get_first(field)
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_owned()
            };
            let source = text(self.fields.source);
            let path = text(self.fields.path);
            if let Some((in_source, prefix)) = under {
                let inside =
                    prefix.is_empty() || path == prefix || path.starts_with(&format!("{prefix}/"));
                if source != in_source || !inside {
                    continue;
                }
            }
            if hits
                .iter()
                .any(|hit| hit.source == source && hit.path == path)
            {
                continue;
            }
            let snippet = snippets.snippet_from_doc(&document);
            hits.push(Hit {
                source,
                name: text(self.fields.name),
                path,
                score,
                snippet: snippet.fragment().trim().to_owned(),
                at_ms: document
                    .get_first(self.fields.at)
                    .and_then(|value| value.as_u64()),
            });
            if hits.len() >= limit {
                break;
            }
        }
        Ok(hits)
    }
}

pub fn spans_of(phrases: &str) -> Vec<(u64, String)> {
    #[derive(serde::Deserialize)]
    struct Said {
        start: f64,
        text: String,
    }
    serde_json::from_str::<Vec<Said>>(phrases)
        .unwrap_or_default()
        .into_iter()
        .filter(|said| !said.text.trim().is_empty())
        .map(|said| ((said.start.max(0.0) * 1000.0) as u64, said.text))
        .collect()
}

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn tokens_keeping_star(text: &str) -> Vec<String> {
    text.split_whitespace()
        .flat_map(|chunk| {
            let star = chunk.ends_with('*');
            let mut words = tokens(chunk);
            if star {
                if let Some(last) = words.last_mut() {
                    last.push('*');
                }
            }
            words
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_and_phrase_must_match() {
        let dir = tempfile::tempdir().unwrap();
        let index = ContentIndex::open(dir.path()).unwrap();
        index
            .put(
                "s",
                "notes/kitchen.md",
                "kitchen.md",
                "The kitchen renovation budget is tight",
            )
            .unwrap();
        index
            .put(
                "s",
                "notes/garden.md",
                "garden.md",
                "The garden budget is generous",
            )
            .unwrap();
        index.commit().unwrap();
        let names = |query: &str| -> Vec<String> {
            index
                .search(query, None, None, 10)
                .unwrap()
                .into_iter()
                .map(|hit| hit.name)
                .collect()
        };
        assert_eq!(names("budget kitchen"), vec!["kitchen.md"]);
        assert_eq!(names("\"renovation budget\""), vec!["kitchen.md"]);
        assert_eq!(names("renov*"), vec!["kitchen.md"]);
        assert_eq!(names("budget").len(), 2);
        assert!(names("budget pool").is_empty());
        let under = index
            .search("budget", None, Some(("s", "notes")), 10)
            .unwrap();
        assert_eq!(under.len(), 2);
    }
}
