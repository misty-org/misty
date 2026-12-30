//! What an agent changed in the folders lent to it, for its chat's Changes: every write it made
//! there is in `agent_file_audit`, and the bytes each write replaced are a version
//! (`files/versions.rs`). A file's state before the chat (or the turn) is the version its first
//! write kept; after is the version the next write kept, or the file as it is now. Reverting a hunk
//! writes the person's own file, keeping the bytes it replaces as a version first.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use misty_core::storage::store::Store;
use rusqlite::params;
use tauri::{AppHandle, State, Webview};

use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;
use crate::engines::thread_turns::{file_change, FileChange};

struct Write {
    path: String,
    replaced: Option<String>,
    at: i64,
}

pub(crate) fn agent_of_chat(db: &Store, account: &str, chat: &str) -> String {
    db.connect()
        .ok()
        .and_then(|connection| {
            connection
                .query_row(
                    "SELECT json_extract(document, '$.agentId') FROM agent_chats
                     WHERE account = ?1 AND kind = 'conversation' AND id = ?2",
                    params![account, chat],
                    |row| row.get::<_, Option<String>>(0),
                )
                .ok()
                .flatten()
        })
        .unwrap_or_default()
}

fn writes(db: &Store, chat: &str) -> Vec<Write> {
    let Ok(connection) = db.connect() else {
        return Vec::new();
    };
    let Ok(mut statement) = connection.prepare(
        "SELECT path, replaced, at FROM agent_file_audit
         WHERE chat_id = ?1 AND op IN ('files.write', 'files.edit') AND result = 'ok'
           AND content_hash IS NOT NULL
         ORDER BY at ASC, id ASC",
    ) else {
        return Vec::new();
    };
    statement
        .query_map(params![chat], |row| {
            Ok(Write {
                path: row.get(0)?,
                replaced: row.get(1)?,
                at: row.get(2)?,
            })
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

fn version_id(replaced: &Option<String>) -> Option<i64> {
    replaced.as_deref()?.strip_prefix("version:")?.parse().ok()
}

fn lent_roots(app: &AppHandle, db: &Store, account: &str, chat: &str) -> Vec<PathBuf> {
    let agent = agent_of_chat(db, account, chat);
    if agent.is_empty() {
        return Vec::new();
    }
    crate::agents::file_grants::listed(app, Some(&agent), true)
        .unwrap_or_default()
        .into_iter()
        .map(|grant| grant.root)
        .collect()
}

fn root_of<'a>(roots: &'a [PathBuf], path: &Path) -> Option<&'a PathBuf> {
    roots
        .iter()
        .filter(|root| crate::engines::store::within(path, root))
        .max_by_key(|root| root.as_os_str().len())
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn changes(
    app: &AppHandle,
    db: &Store,
    account: &str,
    chat: &str,
    from: i64,
    until: i64,
) -> Vec<(String, Vec<FileChange>)> {
    let roots = lent_roots(app, db, account, chat);
    if roots.is_empty() {
        return Vec::new();
    }
    let all = writes(db, chat);
    let mut order: Vec<String> = Vec::new();
    let mut by_path: HashMap<String, Vec<&Write>> = HashMap::new();
    for write in &all {
        if !by_path.contains_key(&write.path) {
            order.push(write.path.clone());
        }
        by_path.entry(write.path.clone()).or_default().push(write);
    }
    let mut places: Vec<(String, Vec<FileChange>)> = Vec::new();
    for path_text in order {
        let path = PathBuf::from(&path_text);
        let Some(root) = root_of(&roots, &path) else {
            continue;
        };
        let rows = &by_path[&path_text];
        let Some(first) = rows
            .iter()
            .position(|write| write.at >= from && write.at <= until)
        else {
            continue;
        };
        let was = version_id(&rows[first].replaced)
            .and_then(|id| crate::files::versions::bytes_of(&path, id));
        let is = match rows.iter().find(|write| write.at > until) {
            Some(next) => version_id(&next.replaced)
                .and_then(|id| crate::files::versions::bytes_of(&path, id)),
            None => misty_core::files::fs::read(&path).ok(),
        };
        let Some(change) = file_change(&path, relative(root, &path), was, is) else {
            continue;
        };
        let key = root.to_string_lossy().into_owned();
        match places.iter_mut().find(|(place, _)| *place == key) {
            Some((_, files)) => files.push(change),
            None => places.push((key, vec![change])),
        }
    }
    places
}

#[tauri::command]
pub async fn chat_change_revert(
    app: AppHandle,
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
    path: String,
    content: String,
) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own windows can do that.".into());
    }
    let account = account_of_window(webview.label()).ok_or("This window has no account.")?;
    let db = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let path = PathBuf::from(&path);
        let roots = lent_roots(&app, &db, &account, &conversation_id);
        if !path.is_absolute() || root_of(&roots, &path).is_none() {
            return Err(
                "Only a file in a folder this agent can reach can be reverted here.".to_string(),
            );
        }
        if misty_core::files::fs::is_file(&path) {
            crate::files::versions::keep(&path, "person")
                .ok_or("Misty couldn't keep the current version first.")?;
        }
        misty_core::files::fs::write(&path, content).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}
