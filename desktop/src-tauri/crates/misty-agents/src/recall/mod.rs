//! What this computer remembers for a chat: what was said in the chats of its project, and the notes its agent's own
//! program keeps. Misty's server has the rest. The app shows the notes, and the background program searches both.

#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_types))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

mod chats;
mod notes;
#[cfg(test)]
mod tests;
pub mod workspace;
pub use chats::app_database;
use notes::*;

const MAX_HITS: usize = 8;
const CHUNK_CHARS: usize = 400;
const MAX_NOTE_BYTES: u64 = 256 * 1024;
const MAX_NOTE_FILES: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemoryNote {
    pub id: String,
    pub title: String,
    pub source: String,
    pub content: String,
    pub deletable: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemoryNotes {
    pub notes: Vec<MemoryNote>,
    pub errors: Vec<String>,
}

/// The chat that asks.
#[derive(Clone, Copy, Debug)]
pub struct Chat<'a> {
    pub account: &'a str,
    pub id: &'a str,
    pub engine: &'a str,
    pub folder: &'a Path,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hit {
    /// Who said it and when, or which note it is in.
    pub from: String,
    pub text: String,
    /// Others may have written it, so it isn't the person's word.
    pub outside: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub hits: Vec<Hit>,
    /// What couldn't be looked through.
    pub problems: Vec<String>,
}

struct Chunk(Hit);

impl AsRef<str> for Chunk {
    fn as_ref(&self) -> &str {
        &self.0.text
    }
}

fn chunks(source: &str, text: &str, outside: bool, into: &mut Vec<Chunk>) {
    let mut keep = |text: String| {
        into.push(Chunk(Hit {
            from: source.to_owned(),
            text,
            outside,
        }));
    };
    for paragraph in text.split("\n\n") {
        let paragraph = paragraph.trim();
        if paragraph.is_empty() {
            continue;
        }
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            if !current.is_empty() && current.chars().count() + word.chars().count() >= CHUNK_CHARS
            {
                keep(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        if !current.is_empty() {
            keep(current);
        }
    }
}

/// Every three letters in a row of a query.
fn pieces(query: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in query.split(|c: char| !c.is_alphanumeric()) {
        let letters: Vec<char> = word.to_lowercase().chars().collect();
        for window in letters.windows(3) {
            let piece: String = window.iter().collect();
            if !found.contains(&piece) {
                found.push(piece);
            }
        }
    }
    found.truncate(40);
    found
}

/// Keeps what holds at least three letters of the query in a row. Letters spread over a long text match anything.
fn keep_likely(query: &str, all: &mut Vec<Chunk>) {
    let mut wanted = pieces(query);
    if wanted.is_empty() {
        wanted.push(query.to_lowercase());
    }
    all.retain(|chunk| {
        let text = chunk.as_ref().to_lowercase();
        wanted.iter().any(|piece| text.contains(piece))
    });
}

/// Looks through the chats of this chat's project and its agent's own notes. Finds nothing for a chat that isn't kept on
/// this computer, and for a Bot's.
pub fn search(db: &Path, chat: &Chat<'_>, query: &str, limit: usize) -> Result<Found, String> {
    let query = query.trim();
    if chat.account.is_empty() || chat.id.is_empty() || query.is_empty() {
        return Ok(Found::default());
    }
    let told = |error: rusqlite::Error| error.to_string();
    let Some(connection) = chats::open(db).map_err(told)? else {
        return Ok(Found::default());
    };
    let Some(workspace) = chats::workspace_of(&connection, chat).map_err(told)? else {
        return Ok(Found::default());
    };
    let mut all = Vec::new();
    let notes = notes_for(chat.engine, chat.folder);
    for note in notes.notes {
        chunks(
            &format!("note: {} · {}", note.source, note.title),
            &note.content,
            // An agent also writes down what it read, and a project's files can be anyone's.
            true,
            &mut all,
        );
    }
    let mut problems = notes.errors;
    if chats::chat_chunks(&connection, chat.account, &workspace, &mut all).is_err() {
        problems.push("Couldn't read the earlier chats on this computer.".into());
    }
    keep_likely(query, &mut all);
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut hits = pattern.match_list(all, &mut matcher);
    hits.sort_by(|(a, x), (b, y)| {
        let boost = |chunk: &Chunk, score: u32| {
            score
                + if chunk.0.from.starts_with("note") {
                    score / 5
                } else {
                    0
                }
        };
        boost(b, *y).cmp(&boost(a, *x))
    });
    let limit = if limit == 0 { MAX_HITS } else { limit.min(20) };
    Ok(Found {
        hits: hits
            .into_iter()
            .take(limit)
            .map(|(chunk, _)| chunk.0)
            .collect(),
        problems,
    })
}
