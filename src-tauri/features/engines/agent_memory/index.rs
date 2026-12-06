use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use database::store::Store;

use super::topics::{self, INDEX};
use crate::engines::recall::MemoryNote;

const MOST_INDEXED_BYTES: usize = 256 * 1024;
const FRESH_WAIT: Duration = Duration::from_secs(4);
const SETTLE: Duration = Duration::from_millis(400);
pub(crate) const SOURCE: &str = "Space memory";
pub(crate) const PROJECT_SOURCE: &str = "Project memory";
pub(crate) const NOTE_PREFIX: &str = "space:";

static REFRESHING: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));
static WAITING: LazyLock<Mutex<HashSet<(String, String)>>> = LazyLock::new(Default::default);

pub(crate) fn refresh_soon(store: Store, space: &str, agent: &str) {
    let key = (space.to_string(), agent.to_string());
    let fresh = WAITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(key.clone());
    if !fresh {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE).await;
        WAITING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&key);
        if let Err(error) = refresh(&store, &key.0, &key.1).await {
            eprintln!("[memory] couldn't index an agent's memory: {error}");
        }
    });
}

pub(crate) async fn fresh(store: &Store, space: &str, agent: &str) {
    let _ = tokio::time::timeout(FRESH_WAIT, refresh(store, space, agent)).await;
}

fn key_of(file: &super::MemoryFile) -> String {
    format!("{}/{}", file.person, file.name)
}

fn stamp_of(file: &super::MemoryFile) -> String {
    format!("{}:{}", file.updated_at, file.content.len())
}

fn known_stamps(
    store: &Store,
    space: &str,
    agent: &str,
) -> Result<HashMap<String, String>, String> {
    let connection = store.connect().map_err(|error| error.to_string())?;
    let mut statement = connection
        .prepare(
            "SELECT file, stamp FROM agent_memory_recall WHERE space_id = ?1 AND agent_id = ?2",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(rusqlite::params![space, agent], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?;
    Ok(rows.flatten().collect())
}

struct Indexed {
    file: String,
    title: String,
    text: String,
    stamp: String,
}

fn save(
    store: &Store,
    space: &str,
    agent: &str,
    gone: &[String],
    read: &[Indexed],
) -> Result<(), String> {
    let mut connection = store.connect().map_err(|error| error.to_string())?;
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    for file in gone.iter().chain(read.iter().map(|topic| &topic.file)) {
        transaction
            .execute(
                "DELETE FROM agent_memory_recall WHERE space_id = ?1 AND agent_id = ?2 AND file = ?3",
                rusqlite::params![space, agent, file],
            )
            .map_err(|error| error.to_string())?;
    }
    for topic in read {
        transaction
            .execute(
                "INSERT INTO agent_memory_recall (text, title, space_id, agent_id, file, stamp)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    topic.text,
                    topic.title,
                    space,
                    agent,
                    topic.file,
                    topic.stamp
                ],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

pub(crate) async fn refresh(store: &Store, space: &str, agent: &str) -> Result<(), String> {
    let _held = REFRESHING.lock().await;
    let place = super::Place {
        project: space.to_string(),
        space: String::new(),
        agent: agent.to_string(),
        by: String::new(),
        run: String::new(),
        person: String::new(),
        conversation: String::new(),
    };
    let files: Vec<super::MemoryFile> = super::files_of(&place)
        .await?
        .into_iter()
        .filter(|file| file.content.len() <= MOST_INDEXED_BYTES)
        .collect();
    let known = {
        let (store, space, agent) = (store.clone(), space.to_string(), agent.to_string());
        tokio::task::spawn_blocking(move || known_stamps(&store, &space, &agent))
            .await
            .map_err(|error| error.to_string())??
    };
    let read: Vec<Indexed> = files
        .iter()
        .filter(|file| known.get(&key_of(file)) != Some(&stamp_of(file)))
        .map(|file| {
            let topic = topics::split(&file.content);
            Indexed {
                title: topics::title_of(&topic.front, &file.name),
                file: key_of(file),
                text: file.content.clone(),
                stamp: stamp_of(file),
            }
        })
        .collect();
    let listed: HashSet<String> = files.iter().map(key_of).collect();
    let gone: Vec<String> = known
        .keys()
        .filter(|file| !listed.contains(file.as_str()))
        .cloned()
        .collect();
    if read.is_empty() && gone.is_empty() {
        return Ok(());
    }
    let (store, space, agent) = (store.clone(), space.to_string(), agent.to_string());
    tokio::task::spawn_blocking(move || save(&store, &space, &agent, &gone, &read))
        .await
        .map_err(|error| error.to_string())?
}

pub(crate) fn notes(store: &Store, space: &str, agent: &str) -> Result<Vec<MemoryNote>, String> {
    let connection = store.connect().map_err(|error| error.to_string())?;
    let mut statement = connection
        .prepare(
            "SELECT file, title, text FROM agent_memory_recall
             WHERE space_id = ?1 AND agent_id = ?2",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(rusqlite::params![space, agent], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut notes: Vec<MemoryNote> = rows
        .flatten()
        .filter(|(file, _, _)| file != INDEX && !file.ends_with(&format!("/{INDEX}")))
        .map(|(file, title, text)| MemoryNote {
            id: format!("{NOTE_PREFIX}{file}"),
            title,
            source: SOURCE.into(),
            content: text,
            deletable: true,
        })
        .collect();
    notes.sort_by_key(|note| note.title.to_lowercase());
    Ok(notes)
}

pub(crate) struct Hit {
    pub(crate) title: String,
    pub(crate) text: String,
}

pub(crate) fn matching(
    store: &Store,
    space: &str,
    agent: &str,
    matched: &str,
    query: &str,
    most: usize,
) -> Result<Vec<Hit>, String> {
    let connection = store.connect().map_err(|error| error.to_string())?;
    let (sql, term) = if matched.is_empty() {
        (
            "SELECT title, text FROM agent_memory_recall
             WHERE space_id = ?1 AND agent_id = ?2 AND text LIKE ?3 LIMIT ?4",
            format!("%{}%", query.trim()),
        )
    } else {
        (
            "SELECT title, text FROM agent_memory_recall
             WHERE agent_memory_recall MATCH ?3 AND space_id = ?1 AND agent_id = ?2
             ORDER BY rank LIMIT ?4",
            matched.to_string(),
        )
    };
    let mut statement = connection.prepare(sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(rusqlite::params![space, agent, term, most as i64], |row| {
            Ok(Hit {
                title: row.get(0)?,
                text: row.get(1)?,
            })
        })
        .map_err(|error| error.to_string())?;
    Ok(rows.flatten().collect())
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
