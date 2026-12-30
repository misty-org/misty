//! Build chats that the background program starts by itself: for a swarm, or for something that happened in a connected
//! service. The chat works at once. A window puts it in the Build list the next time one is open.

use std::sync::Arc;

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{now, OwnTurn, RemoteControl};
use crate::host::runs::wakes::{ChatWakeContext, WakeKind, WakeSources};

const TABLES: &str = "CREATE TABLE IF NOT EXISTS build_new_chats (
    account TEXT NOT NULL, id TEXT NOT NULL, chat TEXT NOT NULL, created_at INTEGER NOT NULL,
    shown INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (account, id));";

/// Who started a chat, so the Build list can say so and hide or group it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StartedBy {
    Swarm,
    Automation,
    Command,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct NewChat {
    pub id: String,
    pub title: String,
    pub engine: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub effort: String,
    /// `ask`, `approved_ahead` or `bypass`.
    pub mode: String,
    /// The repository's own folder, and where this chat works: that folder or a worktree of it.
    pub folder: String,
    pub checkout: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub base_branch: String,
    #[serde(default)]
    pub parent: String,
    pub started_by: StartedBy,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub space_ids: Vec<String>,
}

impl RemoteControl {
    /// Makes a chat and gives it its first turn. The same `key` never makes a second one.
    pub(crate) fn start_build_chat(
        self: &Arc<Self>,
        chat: &NewChat,
        kind: WakeKind,
        key: &str,
        work: &str,
        sources: WakeSources,
    ) -> Result<(), String> {
        if !std::path::Path::new(&chat.checkout).is_dir() {
            return Err(format!("{} isn't there any more.", chat.checkout));
        }
        self.rebind_account_from_realtime();
        let db = self.build.open(TABLES)?;
        db.execute(
            "INSERT OR IGNORE INTO build_new_chats (account, id, chat, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                self.account_id(),
                chat.id,
                serde_json::to_string(chat).map_err(|error| error.to_string())?,
                now()
            ],
        )
        .map_err(|error| error.to_string())?;
        if self.wakes.load_chat_wake_context(&chat.id)?.is_none() {
            self.wakes.save_chat_wake_context(&ChatWakeContext {
                conversation_id: chat.id.clone(),
                engine: chat.engine.clone(),
                folder: chat.checkout.clone(),
                mode: chat.mode.clone(),
                space_ids: chat.space_ids.clone(),
                target_device_id: self.own_device_id(),
                model: chat.model.clone(),
                effort: chat.effort.clone(),
                instructions: chat.instructions.clone(),
                ..ChatWakeContext::default()
            })?;
        }
        self.tell_build("chats", json!({ "type": "new_chat", "chat": chat }));
        self.give_turn(OwnTurn {
            conversation: chat.id.clone(),
            kind,
            key: key.to_owned(),
            facts: work.to_owned(),
            sources,
        })?;
        Ok(())
    }

    /// The chats no window has put in its list yet.
    pub(crate) fn new_build_chats(&self) -> Result<Value, String> {
        let db = self.build.open(TABLES)?;
        let mut read = db
            .prepare(
                "SELECT chat FROM build_new_chats WHERE account = ?1 AND shown = 0
                 ORDER BY created_at LIMIT 500",
            )
            .map_err(|error| error.to_string())?;
        let rows = read
            .query_map(params![self.account_id()], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        let mut chats = Vec::new();
        for row in rows {
            let chat: Value = serde_json::from_str(&row.map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
            chats.push(chat);
        }
        Ok(json!({ "chats": chats }))
    }

    pub(crate) fn build_chats_shown(&self, ids: &[String]) -> Result<Value, String> {
        let db = self.build.open(TABLES)?;
        for id in ids {
            db.execute(
                "UPDATE build_new_chats SET shown = 1 WHERE account = ?1 AND id = ?2",
                params![self.account_id(), id],
            )
            .map_err(|error| error.to_string())?;
        }
        Ok(json!({ "ok": true }))
    }
}
