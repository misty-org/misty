//! What an import made, so that one action can take all of it back.
//!
//! Every chat, folder, skill, instruction and MCP server is written down before or right after it is
//! made, with enough to tell later whether the person changed it. Undo removes what is still as the
//! import left it and leaves everything else, saying which and why. No contents are kept here.

use misty_core::files::fs;
use misty_core::storage::store::Store;
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tauri::State;

use super::parse::now_ms;
use super::setup::{failure, instructions_file, read_text};
use crate::app::runtime::MistyRuntime;
use crate::config::mcp::add::remove_server;
use crate::config::mcp::engine_mcp_inventory;
use crate::engines::extension_repos::skills_delete_managed;

const MOST_FILE_BYTES: u64 = 24 << 20;
const MOST_FOLDERS: usize = 200;
const LISTED: usize = 10;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub(super) enum Made {
    Chat {
        conversation: String,
        turns: usize,
        name: String,
    },
    /// A folder the import added to Build. The window keeps that list, so it takes it back.
    Folder {
        path: String,
        /// Access was given during the import too.
        allowed: bool,
    },
    Skill {
        skill_id: String,
        slug: String,
        sha256: String,
        name: String,
    },
    Instructions {
        path: String,
        created: bool,
        added_bytes: usize,
        /// The blank space that ended the file before.
        tail: String,
        after_sha256: String,
        name: String,
    },
    Mcp {
        engine: String,
        name: String,
        url: Option<String>,
        command: Option<String>,
        args: usize,
    },
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub id: String,
    pub at: i64,
    pub chats: usize,
    pub skills: usize,
    pub instructions: usize,
    pub servers: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct LeftBehind {
    pub name: String,
    pub why: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct UndoneFolder {
    pub path: String,
    pub allowed: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportUndone {
    /// The conversations that are gone, for the window to drop their rows.
    pub chats: Vec<String>,
    pub folders: Vec<UndoneFolder>,
    pub removed: usize,
    pub left: Vec<LeftBehind>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddedFolder {
    pub path: String,
    #[serde(default)]
    pub allowed: bool,
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(super) fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(super) fn check_id(id: &str) -> Result<(), String> {
    uuid::Uuid::parse_str(id)
        .map(drop)
        .map_err(|_| "This import can't be recorded.".into())
}

fn connect(store: &Store) -> Result<rusqlite::Connection, String> {
    let db = store.connect().map_err(text)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS agent_imports (
            row INTEGER PRIMARY KEY,
            account TEXT NOT NULL,
            import TEXT NOT NULL,
            made TEXT NOT NULL,
            at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS agent_imports_of ON agent_imports (account, import);",
    )
    .map_err(text)?;
    Ok(db)
}

pub(super) fn add(store: &Store, account: &str, import: &str, made: &Made) -> Result<i64, String> {
    let db = connect(store)?;
    let document = serde_json::to_string(made).map_err(text)?;
    db.execute(
        "INSERT INTO agent_imports (account, import, made, at) VALUES (?1, ?2, ?3, ?4)",
        params![account, import, document, now_ms()],
    )
    .map_err(text)?;
    Ok(db.last_insert_rowid())
}

pub(super) fn drop_row(store: &Store, row: i64) -> Result<(), String> {
    connect(store)?
        .execute("DELETE FROM agent_imports WHERE row = ?1", [row])
        .map(drop)
        .map_err(text)
}

fn rows_of(store: &Store, account: &str, import: &str) -> Result<Vec<(i64, Made)>, String> {
    let db = connect(store)?;
    // Newest first, so two additions to one file come off in the order that fits.
    let mut statement = db
        .prepare(
            "SELECT row, made FROM agent_imports
             WHERE account = ?1 AND import = ?2 ORDER BY row DESC",
        )
        .map_err(text)?;
    let rows = statement
        .query_map([account, import], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(text)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(text)?;
    Ok(rows
        .into_iter()
        .filter_map(|(row, made)| Some((row, serde_json::from_str(&made).ok()?)))
        .collect())
}

fn summaries(store: &Store, account: &str) -> Result<Vec<ImportSummary>, String> {
    let db = connect(store)?;
    let mut statement = db
        .prepare("SELECT import, made, at FROM agent_imports WHERE account = ?1 ORDER BY row DESC")
        .map_err(text)?;
    let rows = statement
        .query_map([account], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(text)?;
    let mut list: Vec<ImportSummary> = Vec::new();
    for row in rows {
        let (import, made, at) = row.map_err(text)?;
        let index = match list.iter().position(|item| item.id == import) {
            Some(index) => index,
            None if list.len() < LISTED => {
                list.push(ImportSummary {
                    id: import,
                    at,
                    ..ImportSummary::default()
                });
                list.len() - 1
            }
            None => continue,
        };
        let item = &mut list[index];
        match serde_json::from_str::<Made>(&made) {
            Ok(Made::Chat { .. }) => item.chats += 1,
            Ok(Made::Skill { .. }) => item.skills += 1,
            Ok(Made::Instructions { .. }) => item.instructions += 1,
            Ok(Made::Mcp { .. }) => item.servers += 1,
            Ok(Made::Folder { .. }) | Err(_) => {}
        }
    }
    list.retain(|item| item.chats + item.skills + item.instructions + item.servers > 0);
    Ok(list)
}

pub(super) fn add_chat(
    store: &Store,
    account: &str,
    import: &str,
    conversation: &str,
    name: &str,
    turns: usize,
) -> Result<(), String> {
    let made = Made::Chat {
        conversation: conversation.to_owned(),
        turns,
        name: name.to_owned(),
    };
    add(store, account, import, &made).map(drop)
}

/// What became of one item.
enum Undone {
    Removed,
    /// The person had removed it already.
    Gone,
    Left(&'static str),
}

/// Removes an imported chat nobody wrote in since. It stays marked as deleted, as when a person
/// deletes one, so an answer still being saved or synced can't bring it back.
fn undo_chat(
    store: &Store,
    account: &str,
    conversation: &str,
    turns: usize,
) -> Result<Undone, String> {
    let mut db = store.connect().map_err(text)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(text)?;
    let kept: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM conversations WHERE account = ?1 AND id = ?2 AND forgotten = 0",
            [account, conversation],
            |row| row.get(0),
        )
        .map_err(text)?;
    if kept == 0 {
        return Ok(Undone::Gone);
    }
    let now: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM conversation_turns WHERE account = ?1 AND conversation = ?2",
            [account, conversation],
            |row| row.get(0),
        )
        .map_err(text)?;
    if now > turns as i64 {
        return Ok(Undone::Left("You wrote in it since."));
    }
    for statement in [
        "DELETE FROM conversation_turns WHERE account = ?1 AND conversation = ?2",
        "DELETE FROM engine_sessions WHERE account = ?1 AND conversation_id = ?2",
        "UPDATE conversations SET title = '', folder = '', forgotten = 1
         WHERE account = ?1 AND id = ?2",
    ] {
        tx.execute(statement, [account, conversation])
            .map_err(text)?;
    }
    tx.commit().map_err(text)?;
    Ok(Undone::Removed)
}

fn undo_instructions(
    path: &str,
    created: bool,
    added_bytes: usize,
    tail: &str,
    after: &str,
) -> Result<Undone, String> {
    // The record is a row in a database, so the path is checked against the two files Misty adds to.
    let known = ["claude", "codex"]
        .iter()
        .filter_map(|target| instructions_file(target))
        .find(|known| known.to_string_lossy() == path);
    let Some(path) = known else {
        return Ok(Undone::Left("Its file is somewhere else now."));
    };
    let Some(now) = read_text(&path, MOST_FILE_BYTES).map_err(|why| format!("The file {why}."))?
    else {
        return Ok(Undone::Gone);
    };
    if sha256(now.as_bytes()) != after {
        return Ok(Undone::Left("You changed the file since."));
    }
    let Some(kept) = now
        .len()
        .checked_sub(added_bytes)
        .and_then(|end| now.get(..end))
    else {
        return Ok(Undone::Left("You changed the file since."));
    };
    if created && kept.is_empty() {
        fs::remove_file(&path).map_err(text)?;
    } else {
        crate::config::support::atomic_write(&path, &format!("{kept}{tail}"))?;
    }
    Ok(Undone::Removed)
}

/// Whether the skill's folder still holds only the file the import wrote.
fn skill_state(slug: &str, sha: &str) -> Undone {
    let folder = misty_core::files::paths::misty_shared_dir("skills").map(|root| root.join(slug));
    let Some(folder) = folder.filter(|folder| fs::is_dir(folder)) else {
        return Undone::Gone;
    };
    let only_file = fs::read_dir(&folder).is_ok_and(|entries| {
        entries
            .flatten()
            .all(|entry| entry.file_name() == "SKILL.md")
    });
    let same = fs::read(folder.join("SKILL.md")).is_ok_and(|bytes| sha256(&bytes) == sha);
    if only_file && same {
        Undone::Removed
    } else {
        Undone::Left("You changed it since.")
    }
}

async fn undo_server(
    webview: &tauri::Webview,
    engine: &str,
    name: &str,
    url: Option<&str>,
    command: Option<&str>,
    args: usize,
) -> Result<Undone, String> {
    let inventory = engine_mcp_inventory(webview.clone(), None)
        .await
        .map_err(failure)?;
    let Some(section) = inventory.engines.iter().find(|item| item.id == engine) else {
        return Ok(Undone::Left("That agent isn't here now."));
    };
    let Some(entry) = section
        .config
        .entries
        .iter()
        .find(|entry| entry.name == name && entry.scope == "user")
    else {
        return if section.config.errors.is_empty() {
            Ok(Undone::Gone)
        } else {
            Ok(Undone::Left("The agent's settings couldn't be read."))
        };
    };
    let same_url = entry.url.as_deref().map(|url| url.trim_end_matches('/'))
        == url.map(|url| url.trim_end_matches('/'));
    let same = same_url
        && entry.command.as_deref() == command
        && entry.args_count == args
        && entry.env_keys.is_empty()
        && entry.header_keys.is_empty();
    if !same {
        return Ok(Undone::Left("You changed it since."));
    }
    remove_server(engine, name).await.map_err(failure)?;
    Ok(Undone::Removed)
}

/// The imports that can still be undone, newest first.
#[tauri::command]
pub async fn agent_imports_list(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
) -> Result<Vec<ImportSummary>, String> {
    let account = super::resolve_window_account(&webview, account)?;
    let store = state.environment.store();
    crate::files::blocking(move || summaries(&store, &account)).await
}

/// Writes down the folders the window added to Build for an import.
#[tauri::command]
pub async fn agent_import_folders(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    import_id: String,
    folders: Vec<AddedFolder>,
) -> Result<(), String> {
    let account = super::resolve_window_account(&webview, account)?;
    check_id(&import_id)?;
    let store = state.environment.store();
    crate::files::blocking(move || {
        for folder in folders.into_iter().take(MOST_FOLDERS) {
            let made = Made::Folder {
                path: folder.path,
                allowed: folder.allowed,
            };
            add(&store, &account, &import_id, &made)?;
        }
        Ok(())
    })
    .await
}

/// Takes back a whole import. What the person changed since stays, and is named in the answer.
#[tauri::command]
pub async fn agent_import_undo(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    import_id: String,
) -> Result<ImportUndone, String> {
    let account = super::resolve_window_account(&webview, account)?;
    check_id(&import_id)?;
    let store = state.environment.store();
    let rows = {
        let (store, account) = (store.clone(), account.clone());
        crate::files::blocking(move || rows_of(&store, &account, &import_id)).await?
    };
    let mut answer = ImportUndone::default();
    for (row, made) in rows {
        let name = match &made {
            Made::Chat { name, .. }
            | Made::Skill { name, .. }
            | Made::Instructions { name, .. }
            | Made::Mcp { name, .. } => name.clone(),
            Made::Folder { path, .. } => path.clone(),
        };
        let result = match made {
            Made::Chat {
                conversation,
                turns,
                ..
            } => {
                let (store, account) = (store.clone(), account.clone());
                let id = conversation.clone();
                let result =
                    crate::files::blocking(move || undo_chat(&store, &account, &id, turns)).await;
                if matches!(result, Ok(Undone::Removed | Undone::Gone)) {
                    answer.chats.push(conversation);
                }
                result
            }
            Made::Folder { path, allowed } => {
                answer.folders.push(UndoneFolder { path, allowed });
                Ok(Undone::Gone)
            }
            Made::Skill {
                skill_id,
                slug,
                sha256,
                ..
            } => {
                let found = crate::files::blocking(move || Ok(skill_state(&slug, &sha256))).await;
                match found {
                    Ok(Undone::Removed) => {
                        skills_delete_managed(webview.clone(), state.clone(), skill_id)
                            .await
                            .map(|()| Undone::Removed)
                    }
                    other => other,
                }
            }
            Made::Instructions {
                path,
                created,
                added_bytes,
                tail,
                after_sha256,
                ..
            } => {
                crate::files::blocking(move || {
                    undo_instructions(&path, created, added_bytes, &tail, &after_sha256)
                })
                .await
            }
            Made::Mcp {
                engine,
                name,
                url,
                command,
                args,
            } => {
                undo_server(
                    &webview,
                    &engine,
                    &name,
                    url.as_deref(),
                    command.as_deref(),
                    args,
                )
                .await
            }
        };
        match result {
            Ok(Undone::Removed) => answer.removed += 1,
            Ok(Undone::Gone) => {}
            Ok(Undone::Left(why)) => answer.left.push(LeftBehind {
                name,
                why: why.into(),
            }),
            // Something in the way for now, such as an agent's settings being open. Its record stays,
            // so undoing again finishes the job.
            Err(why) => {
                answer.left.push(LeftBehind { name, why });
                continue;
            }
        }
        let store = store.clone();
        crate::files::blocking(move || drop_row(&store, row)).await?;
    }
    Ok(answer)
}
