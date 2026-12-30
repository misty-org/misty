pub mod commands;
pub(crate) mod storage;
#[cfg(test)]
mod tests;

use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use rusqlite::OptionalExtension;

const KINDS: &[&str] = &[
    "conversation",
    "folder",
    "collaboration",
    "notebook",
    "run",
    "agent",
    "attachment",
    "artifact",
    "composer",
];
const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;

fn valid_key(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

fn check(account: &str, kind: &str, id: &str) -> Result<(), String> {
    if !valid_key(account) || !valid_key(id) || !KINDS.contains(&kind) {
        return Err("invalid_agent_chat".into());
    }
    Ok(())
}

fn check_document(document: &str) -> Result<(), String> {
    if document.len() > MAX_DOCUMENT_BYTES
        || serde_json::from_str::<serde_json::Value>(document).is_err()
    {
        return Err("invalid_agent_chat".into());
    }
    Ok(())
}

#[derive(Clone)]
pub struct AgentChatsService {
    store: Store,
}

impl AgentChatsService {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    pub async fn list(&self, account: String, kind: String) -> Result<Vec<String>, String> {
        check(&account, &kind, "list")?;
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let connection = store.connect().map_err(|e| e.to_string())?;
            let mut statement = connection
                .prepare(
                    "SELECT document FROM agent_chats WHERE account = ?1 AND kind = ?2
                     ORDER BY updated_at DESC",
                )
                .map_err(|e| e.to_string())?;
            let rows = statement
                .query_map(rusqlite::params![account, kind], |row| row.get(0))
                .map_err(|e| e.to_string())?;
            let documents = rows
                .collect::<Result<Vec<String>, _>>()
                .map_err(|e| e.to_string())?;
            Ok(documents)
        })
        .await
        .map_err(|e| e.to_string())?
    }

    pub async fn get(
        &self,
        account: String,
        kind: String,
        id: String,
    ) -> Result<Option<String>, String> {
        check(&account, &kind, &id)?;
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let connection = store.connect().map_err(|e| e.to_string())?;
            connection
                .query_row(
                    "SELECT document FROM agent_chats WHERE account = ?1 AND kind = ?2 AND id = ?3",
                    rusqlite::params![account, kind, id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    pub async fn swap(
        &self,
        account: String,
        kind: String,
        id: String,
        expected: Option<String>,
        document: String,
    ) -> Result<bool, String> {
        check(&account, &kind, &id)?;
        check_document(&document)?;
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let connection = store.connect().map_err(|e| e.to_string())?;
            let now = now_ms();
            let changed = match expected {
                Some(expected) => connection.execute(
                    "UPDATE agent_chats SET document = ?1, updated_at = ?2
                     WHERE account = ?3 AND kind = ?4 AND id = ?5 AND document = ?6",
                    rusqlite::params![document, now, account, kind, id, expected],
                ),
                None => connection.execute(
                    "INSERT INTO agent_chats (account, kind, id, document, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (account, kind, id) DO NOTHING",
                    rusqlite::params![account, kind, id, document, now],
                ),
            };
            let changed = changed.map(|rows| rows == 1).map_err(|e| e.to_string())?;
            Ok(changed)
        })
        .await
        .map_err(|e| e.to_string())?
    }

    pub async fn put(
        &self,
        account: String,
        kind: String,
        id: String,
        document: String,
    ) -> Result<(), String> {
        check(&account, &kind, &id)?;
        check_document(&document)?;
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let connection = store.connect().map_err(|e| e.to_string())?;
            let now = now_ms();
            connection
                .execute(
                    "INSERT INTO agent_chats (account, kind, id, document, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (account, kind, id)
                     DO UPDATE SET document = excluded.document, updated_at = excluded.updated_at",
                    rusqlite::params![account, kind, id, document, now],
                )
                .map_err(|e| e.to_string())?;
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    pub async fn delete(&self, account: String, kind: String, id: String) -> Result<(), String> {
        check(&account, &kind, &id)?;
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let mut connection = store.connect().map_err(|e| e.to_string())?;
            let transaction = connection
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| e.to_string())?;
            if kind == "conversation" {
                // Coordination history is private to this account and conversation,
                // including any Space or agent bindings used before the chat moved.
                transaction
                    .execute(
                        "DELETE FROM agent_chats WHERE account = ?1 AND kind = 'run'
                         AND id GLOB 'orchestration:*'
                         AND json_extract(document, '$.conversationId') = ?2",
                        rusqlite::params![account, id],
                    )
                    .map_err(|e| e.to_string())?;
                transaction
                    .execute(
                        "DELETE FROM chat_recall WHERE rowid IN (
                             SELECT recall_rowid FROM chat_recall_seen
                             WHERE account = ?1 AND conversation = ?2
                         )",
                        rusqlite::params![account, id],
                    )
                    .map_err(|e| e.to_string())?;
                transaction
                    .execute(
                        "DELETE FROM chat_recall_seen WHERE account = ?1 AND conversation = ?2",
                        rusqlite::params![account, id],
                    )
                    .map_err(|e| e.to_string())?;
                transaction
                    .execute(
                        "DELETE FROM agent_chat_messages WHERE account = ?1 AND conversation = ?2",
                        rusqlite::params![account, id],
                    )
                    .map_err(|e| e.to_string())?;
            }
            transaction
                .execute(
                    "DELETE FROM agent_chats WHERE account = ?1 AND kind = ?2 AND id = ?3",
                    rusqlite::params![account, kind, id],
                )
                .map_err(|e| e.to_string())?;
            transaction.commit().map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }
}
