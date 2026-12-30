//! The conversations this computer runs: saved here first, then sent to the server for the owner's other devices.

use misty_agents::engine::clean_turn::clean_own_turn;
use misty_core::storage::store::Store;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

const PAGE: usize = 30;
/// The server takes 2 MiB at a time.
const BATCH_TURNS: usize = 20;
const BATCH_BYTES: usize = 1_500 * 1024;
const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub workspace_id: String,
    pub engine_id: String,
    pub title: String,
    #[serde(default)]
    pub folder: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub id: String,
    pub state: String,
    pub started_at: i64,
    pub document: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnPage {
    pub turns: Vec<String>,
    pub has_older: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnfinishedTurn {
    pub conversation: String,
    pub workspace_id: String,
    pub engine_id: String,
    pub title: String,
    pub folder: String,
    pub document: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsentTurn {
    pub id: String,
    pub state: String,
    pub started_at: i64,
    pub change: i64,
    /// None when the turn cannot be sent.
    pub document: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unsent {
    pub conversation: String,
    pub workspace_id: String,
    pub engine_id: String,
    pub title: String,
    pub revision: i64,
    /// What the server was last told about the conversation.
    pub sent_as: String,
    /// The newest turn, when it is not over.
    pub open_turn: Option<String>,
    pub open_state: Option<String>,
    pub turns: Vec<UnsentTurn>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SentTurn {
    pub id: String,
    pub change: i64,
}

fn known(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

fn write<T>(
    store: &Store,
    work: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
    let mut connection = store.connect()?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = work(&transaction)?;
    transaction.commit()?;
    Ok(result)
}

fn save(
    store: &Store,
    account: &str,
    about: &Conversation,
    turns: &[Turn],
) -> rusqlite::Result<bool> {
    write(store, |db| {
        let forgotten = db
            .query_row(
                "SELECT forgotten FROM conversations WHERE account = ?1 AND id = ?2",
                params![account, about.id],
                |row| row.get::<_, bool>(0),
            )
            .optional()?;
        if forgotten == Some(true) {
            return Ok(false);
        }
        db.execute(
            "INSERT INTO conversations (account, id, workspace_id, engine_id, title, folder)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(account, id) DO UPDATE SET workspace_id = excluded.workspace_id,
                engine_id = excluded.engine_id, title = excluded.title, folder = excluded.folder",
            params![
                account,
                about.id,
                about.workspace_id,
                about.engine_id,
                about.title,
                about.folder
            ],
        )?;
        for turn in turns {
            // The turns this computer runs are written by its background program only.
            let runs_here = db.query_row(
                "SELECT EXISTS (SELECT 1 FROM tickets WHERE id = ?1)",
                [&turn.id],
                |row| row.get::<_, bool>(0),
            )?;
            if runs_here {
                continue;
            }
            db.execute(
                "INSERT INTO conversation_turns (account, conversation, id, state, started_at, document)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(account, conversation, id) DO UPDATE SET state = excluded.state,
                    document = excluded.document, change = conversation_turns.change + 1
                 WHERE conversation_turns.document <> excluded.document",
                params![account, about.id, turn.id, turn.state, turn.started_at, turn.document],
            )?;
        }
        Ok(true)
    })
}

fn page(
    store: &Store,
    account: &str,
    conversation: &str,
    before: Option<&str>,
) -> rusqlite::Result<TurnPage> {
    let connection = store.connect()?;
    let mut statement = connection.prepare(
        "SELECT document FROM conversation_turns
         WHERE account = ?1 AND conversation = ?2 AND (?3 IS NULL OR (started_at, id) < (
            SELECT started_at, id FROM conversation_turns WHERE account = ?1 AND conversation = ?2 AND id = ?3))
         ORDER BY started_at DESC, id DESC LIMIT ?4",
    )?;
    let mut turns = statement
        .query_map(
            params![account, conversation, before, PAGE as i64 + 1],
            |row| row.get(0),
        )?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    let has_older = turns.len() > PAGE;
    turns.truncate(PAGE);
    turns.reverse();
    Ok(TurnPage { turns, has_older })
}

/// A whole conversation for a shared workspace, oldest turn first. Turns that still run are left out.
pub(crate) struct WholeConversation {
    pub title: String,
    pub folder: String,
    /// When each turn began, in milliseconds, and what it holds.
    pub turns: Vec<(i64, String)>,
}

pub(crate) fn whole(
    store: &Store,
    account: &str,
    conversation: &str,
) -> rusqlite::Result<Option<WholeConversation>> {
    let connection = store.connect()?;
    let about = connection
        .query_row(
            "SELECT title, folder FROM conversations WHERE account = ?1 AND id = ?2 AND forgotten = 0",
            params![account, conversation],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((title, folder)) = about else {
        return Ok(None);
    };
    let mut statement = connection.prepare(
        "SELECT started_at, document FROM conversation_turns
         WHERE account = ?1 AND conversation = ?2 AND state NOT IN ('running', 'needs_you')
         ORDER BY started_at, id",
    )?;
    let turns = statement
        .query_map(params![account, conversation], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<Vec<(i64, String)>>>()?;
    Ok(Some(WholeConversation {
        title,
        folder,
        turns,
    }))
}

fn unfinished(store: &Store, account: &str) -> rusqlite::Result<Vec<UnfinishedTurn>> {
    let connection = store.connect()?;
    let mut statement = connection.prepare(
        "SELECT c.id, c.workspace_id, c.engine_id, c.title, c.folder, t.document
         FROM conversation_turns t JOIN conversations c ON c.account = t.account AND c.id = t.conversation
         WHERE t.account = ?1 AND t.state IN ('running', 'needs_you') AND c.forgotten = 0",
    )?;
    let turns = statement.query_map([account], |row| {
        Ok(UnfinishedTurn {
            conversation: row.get(0)?,
            workspace_id: row.get(1)?,
            engine_id: row.get(2)?,
            title: row.get(3)?,
            folder: row.get(4)?,
            document: row.get(5)?,
        })
    })?;
    turns.collect()
}

fn unsent(store: &Store, account: &str) -> rusqlite::Result<Option<Unsent>> {
    let connection = store.connect()?;
    let Some((mut next, folder)) = next_unsent(&connection, account)? else {
        return Ok(None);
    };
    let mut statement = connection.prepare(
        "SELECT id, state, started_at, change, document FROM conversation_turns
         WHERE account = ?1 AND conversation = ?2 AND sent < change ORDER BY started_at, id LIMIT ?3",
    )?;
    let mut rows = statement.query(params![account, next.conversation, BATCH_TURNS as i64])?;
    let mut bytes = 0;
    while let Some(row) = rows.next()? {
        let document = clean_own_turn(&row.get::<_, String>(4)?, &folder);
        bytes += document.as_ref().map_or(0, String::len);
        if bytes > BATCH_BYTES && !next.turns.is_empty() {
            break;
        }
        next.turns.push(UnsentTurn {
            id: row.get(0)?,
            state: row.get(1)?,
            started_at: row.get(2)?,
            change: row.get(3)?,
            document,
        });
    }
    Ok(Some(next))
}

fn next_unsent(db: &Connection, account: &str) -> rusqlite::Result<Option<(Unsent, String)>> {
    let found = db
        .query_row(
            "SELECT c.id, c.workspace_id, c.engine_id, c.title, c.revision, c.sent_as, c.folder
             FROM conversation_turns t JOIN conversations c ON c.account = t.account AND c.id = t.conversation
             WHERE t.account = ?1 AND t.sent < t.change AND c.forgotten = 0 AND c.workspace_id <> ''
             ORDER BY t.started_at LIMIT 1",
            [account],
            |row| {
                let unsent = Unsent {
                    conversation: row.get(0)?,
                    workspace_id: row.get(1)?,
                    engine_id: row.get(2)?,
                    title: row.get(3)?,
                    revision: row.get(4)?,
                    sent_as: row.get(5)?,
                    open_turn: None,
                    open_state: None,
                    turns: Vec::new(),
                };
                Ok((unsent, row.get::<_, String>(6)?))
            },
        )
        .optional()?;
    let Some((mut unsent, folder)) = found else {
        return Ok(None);
    };
    let newest: Option<(String, String)> = db
        .query_row(
            "SELECT id, state FROM conversation_turns WHERE account = ?1 AND conversation = ?2
             ORDER BY started_at DESC, id DESC LIMIT 1",
            params![account, unsent.conversation],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((id, state)) = newest {
        if matches!(state.as_str(), "running" | "needs_you") {
            unsent.open_turn = Some(id);
            unsent.open_state = Some(state);
        }
    }
    Ok(Some((unsent, folder)))
}

fn sent(
    store: &Store,
    account: &str,
    conversation: &str,
    revision: i64,
    sent_as: &str,
    turns: &[SentTurn],
) -> rusqlite::Result<()> {
    write(store, |db| {
        db.execute(
            "UPDATE conversations SET revision = ?3, sent_as = ?4 WHERE account = ?1 AND id = ?2",
            params![account, conversation, revision, sent_as],
        )?;
        for turn in turns {
            db.execute(
                "UPDATE conversation_turns SET sent = MAX(sent, ?4)
                 WHERE account = ?1 AND conversation = ?2 AND id = ?3",
                params![account, conversation, turn.id, turn.change],
            )?;
        }
        Ok(())
    })
}

/// A new conversation gets its lasting ID only after its agent starts, so its turns move to it.
fn move_to(store: &Store, account: &str, from: &str, to: &str) -> rusqlite::Result<()> {
    write(store, |db| {
        let taken = db.query_row(
            "SELECT EXISTS (SELECT 1 FROM conversations WHERE account = ?1 AND id = ?2)",
            params![account, to],
            |row| row.get::<_, bool>(0),
        )?;
        if taken {
            db.execute(
                "UPDATE OR IGNORE conversation_turns SET conversation = ?3, sent = 0
                 WHERE account = ?1 AND conversation = ?2",
                params![account, from, to],
            )?;
            db.execute(
                "DELETE FROM conversations WHERE account = ?1 AND id = ?2",
                params![account, from],
            )?;
        } else {
            db.execute(
                "UPDATE conversations SET id = ?3, revision = 0, sent_as = '' WHERE account = ?1 AND id = ?2",
                params![account, from, to],
            )?;
            db.execute(
                "UPDATE conversation_turns SET sent = 0 WHERE account = ?1 AND conversation = ?2",
                params![account, to],
            )?;
        }
        Ok(())
    })
}

/// Drops a deleted conversation's turns, and remembers it so a run that is still ending does not bring it back.
fn forget(store: &Store, account: &str, conversation: &str) -> rusqlite::Result<()> {
    write(store, |db| {
        db.execute(
            "DELETE FROM conversation_turns WHERE account = ?1 AND conversation = ?2",
            params![account, conversation],
        )?;
        db.execute(
            "INSERT INTO conversations (account, id, workspace_id, engine_id, title, forgotten)
             VALUES (?1, ?2, '', '', '', 1)
             ON CONFLICT(account, id) DO UPDATE SET title = '', folder = '', forgotten = 1",
            params![account, conversation],
        )?;
        Ok(())
    })
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SentConversation {
    pub id: String,
    /// Deleted here, and maybe not on the server yet.
    pub forgotten: bool,
}

fn sent_conversations(store: &Store, account: &str) -> rusqlite::Result<Vec<SentConversation>> {
    let connection = store.connect()?;
    let mut statement = connection
        .prepare("SELECT id, forgotten FROM conversations WHERE account = ?1 AND revision > 0")?;
    let rows = statement.query_map([account], |row| {
        Ok(SentConversation {
            id: row.get(0)?,
            forgotten: row.get(1)?,
        })
    })?;
    rows.collect()
}

async fn blocking<T: Send + 'static>(
    state: &MistyRuntime,
    work: impl FnOnce(&Store) -> rusqlite::Result<T> + Send + 'static,
) -> Result<T, String> {
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || work(&store))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

/// Answers false when the conversation was deleted.
#[tauri::command]
pub async fn conversation_turns_save(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: Conversation,
    turns: Vec<Turn>,
) -> Result<bool, String> {
    person_window(&webview)?;
    let bad = !known(&account)
        || !known(&conversation.id)
        || turns
            .iter()
            .any(|turn| !known(&turn.id) || turn.document.len() > MAX_DOCUMENT_BYTES);
    if bad {
        return Err("This conversation can't be saved.".into());
    }
    blocking(&state, move |store| {
        save(store, &account, &conversation, &turns)
    })
    .await
}

#[tauri::command]
pub async fn conversation_turns_page(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
    before: Option<String>,
) -> Result<TurnPage, String> {
    person_window(&webview)?;
    blocking(&state, move |store| {
        page(store, &account, &conversation, before.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn conversation_turns_unfinished(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<Vec<UnfinishedTurn>, String> {
    person_window(&webview)?;
    blocking(&state, move |store| unfinished(store, &account)).await
}

#[tauri::command]
pub async fn conversation_turns_unsent(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<Option<Unsent>, String> {
    person_window(&webview)?;
    blocking(&state, move |store| unsent(store, &account)).await
}

/// The conversations the server was told about.
#[tauri::command]
pub async fn conversation_sent_ids(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<Vec<SentConversation>, String> {
    person_window(&webview)?;
    blocking(&state, move |store| sent_conversations(store, &account)).await
}

#[tauri::command]
pub async fn conversation_turns_sent(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
    revision: i64,
    sent_as: String,
    turns: Vec<SentTurn>,
) -> Result<(), String> {
    person_window(&webview)?;
    blocking(&state, move |store| {
        sent(store, &account, &conversation, revision, &sent_as, &turns)
    })
    .await
}

#[tauri::command]
pub async fn conversation_move(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    from: String,
    to: String,
) -> Result<(), String> {
    person_window(&webview)?;
    if !known(&to) {
        return Err("This conversation can't be saved.".into());
    }
    blocking(&state, move |store| move_to(store, &account, &from, &to)).await
}

#[tauri::command]
pub async fn conversation_forget(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
) -> Result<(), String> {
    person_window(&webview)?;
    blocking(&state, move |store| forget(store, &account, &conversation)).await
}

#[cfg(test)]
#[path = "conversations_tests.rs"]
mod tests;
