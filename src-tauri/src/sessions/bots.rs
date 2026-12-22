//! Persistent OpenMaus-style Bots stored in `misty.db`.
//!
//! Each Bot references a `local` or `remote` device, an optional location override,
//! a provider/model/instructions, and owns **one long-lived `AgentSessionId`** in
//! `SessionRegistry` (`agent_sessions`).

use rusqlite::params;
use serde::{Deserialize, Serialize};
use storage::store::Store;
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BotRecord {
    pub bot_id: String,
    pub account: String,
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
    pub device_id: String,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub location_override: Option<String>,
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub instructions: String,
    pub session_id: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn validate_bot(bot: &BotRecord) -> Result<(), String> {
    if bot.bot_id.trim().is_empty() {
        return Err("Bot ID cannot be empty.".into());
    }
    if bot.account.trim().is_empty() {
        return Err("Account cannot be empty.".into());
    }
    if bot.name.trim().is_empty() {
        return Err("Bot name cannot be empty.".into());
    }
    if bot.device_id.trim().is_empty() {
        return Err("Bot device cannot be empty.".into());
    }
    if bot.provider.trim().is_empty() {
        return Err("Bot provider cannot be empty.".into());
    }
    if bot.session_id.trim().is_empty() {
        return Err("Bot session ID cannot be empty.".into());
    }
    if let Some(loc) = bot.location_override.as_deref() {
        let trimmed = loc.trim();
        if trimmed.starts_with('-') || trimmed.split(['/', '\\']).any(|seg| seg == "..") {
            return Err("Bot location override must be a safe path without `..`.".into());
        }
    }
    Ok(())
}

pub fn list_bots(store: &Store, account: &str) -> Result<Vec<BotRecord>, String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT bot_id, account, name, avatar, device_id, device_name, location_override,
                    provider, model, instructions, session_id, archived, created_at, updated_at
             FROM bots
             WHERE account = ?1 AND archived = 0
             ORDER BY updated_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![account], |row| {
            Ok(BotRecord {
                bot_id: row.get(0)?,
                account: row.get(1)?,
                name: row.get(2)?,
                avatar: row.get(3)?,
                device_id: row.get(4)?,
                device_name: row.get(5)?,
                location_override: row.get(6)?,
                provider: row.get(7)?,
                model: row.get(8)?,
                instructions: row.get(9)?,
                session_id: row.get(10)?,
                archived: row.get::<_, i64>(11)? != 0,
                created_at: row.get(12)?,
                updated_at: row.get(13)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn upsert_bot(store: &Store, mut bot: BotRecord) -> Result<BotRecord, String> {
    validate_bot(&bot)?;
    let now = now_ms();
    if bot.created_at == 0 {
        bot.created_at = now;
    }
    bot.updated_at = now;
    bot.name = bot.name.trim().to_owned();
    bot.provider = bot.provider.trim().to_ascii_lowercase();
    bot.location_override = bot
        .location_override
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    tx.execute(
        "INSERT INTO bots (
             bot_id, account, name, avatar, device_id, device_name, location_override,
             provider, model, instructions, session_id, archived, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT(bot_id) DO UPDATE SET
             name = excluded.name,
             avatar = excluded.avatar,
             device_id = excluded.device_id,
             device_name = excluded.device_name,
             location_override = excluded.location_override,
             provider = excluded.provider,
             model = excluded.model,
             instructions = excluded.instructions,
             archived = excluded.archived,
             updated_at = excluded.updated_at",
        params![
            bot.bot_id,
            bot.account,
            bot.name,
            bot.avatar,
            bot.device_id,
            bot.device_name,
            bot.location_override,
            bot.provider,
            bot.model,
            bot.instructions,
            bot.session_id,
            i64::from(bot.archived),
            bot.created_at,
            bot.updated_at,
        ],
    )
    .map_err(|e| e.to_string())?;

    // Keep one long-lived AgentSession row synchronized inside SessionRegistry.
    let bot_workspace_id = format!("bot:{}", bot.bot_id);
    tx.execute(
        "INSERT INTO agent_sessions (
             session_id, account, workspace_id, checkout_id, active_device_id,
             owner_lease_epoch, agent_name, provider, model, status, status_detail,
             linked_task_id, linked_space_id, archived, created_at, last_activity_at
         ) VALUES (?1, ?2, ?3, 'bot', ?4, 1, ?5, ?6, ?7, 'idle', '', NULL, NULL, ?8, ?9, ?10)
         ON CONFLICT(session_id) DO UPDATE SET
             active_device_id = excluded.active_device_id,
             agent_name = excluded.agent_name,
             provider = excluded.provider,
             model = excluded.model,
             archived = excluded.archived,
             last_activity_at = excluded.last_activity_at",
        params![
            bot.session_id,
            bot.account,
            bot_workspace_id,
            bot.device_id,
            bot.name,
            bot.provider,
            bot.model,
            i64::from(bot.archived),
            bot.created_at,
            bot.updated_at,
        ],
    )
    .map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())?;
    Ok(bot)
}

pub fn delete_bot(store: &Store, account: &str, bot_id: &str) -> Result<(), String> {
    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_ms();
    let session_id: Option<String> = tx
        .query_row(
            "SELECT session_id FROM bots WHERE bot_id = ?1 AND account = ?2",
            params![bot_id, account],
            |row| row.get(0),
        )
        .ok();
    tx.execute(
        "UPDATE bots SET archived = 1, updated_at = ?3 WHERE bot_id = ?1 AND account = ?2",
        params![bot_id, account, now],
    )
    .map_err(|e| e.to_string())?;
    if let Some(session_id) = session_id {
        tx.execute(
            "UPDATE agent_sessions SET archived = 1, last_activity_at = ?3 WHERE session_id = ?1 AND account = ?2",
            params![session_id, account, now],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn bots_list(
    webview: tauri::Webview,
    runtime: State<'_, MistyRuntime>,
    account: String,
) -> Result<Vec<BotRecord>, String> {
    person_window(&webview)?;
    list_bots(&runtime.environment.store(), &account)
}

#[tauri::command]
pub async fn bots_upsert(
    webview: tauri::Webview,
    runtime: State<'_, MistyRuntime>,
    bot: BotRecord,
) -> Result<BotRecord, String> {
    person_window(&webview)?;
    upsert_bot(&runtime.environment.store(), bot)
}

#[tauri::command]
pub async fn bots_delete(
    webview: tauri::Webview,
    runtime: State<'_, MistyRuntime>,
    account: String,
    bot_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    delete_bot(&runtime.environment.store(), &account, &bot_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bot_crud_keeps_persistent_agent_session_in_sync() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));

        let created = upsert_bot(
            &store,
            BotRecord {
                bot_id: "bot_research".into(),
                account: "acc_1".into(),
                name: "Researcher".into(),
                avatar: None,
                device_id: "homelab-1".into(),
                device_name: "Homelab".into(),
                location_override: Some("/srv/work".into()),
                provider: "CLAUDE".into(),
                model: "claude-opus-4-6".into(),
                instructions: "Be concise.".into(),
                session_id: "sess_bot_research".into(),
                archived: false,
                created_at: 0,
                updated_at: 0,
            },
        )
        .unwrap();
        assert_eq!(created.provider, "claude");

        let list = list_bots(&store, "acc_1").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].session_id, "sess_bot_research");

        let conn = store.connect().unwrap();
        let sess_workspace: String = conn
            .query_row(
                "SELECT workspace_id FROM agent_sessions WHERE session_id = 'sess_bot_research'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sess_workspace, "bot:bot_research");

        delete_bot(&store, "acc_1", "bot_research").unwrap();
        assert!(list_bots(&store, "acc_1").unwrap().is_empty());
    }

    #[test]
    fn rejects_path_traversal_in_location_override() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));
        let res = upsert_bot(
            &store,
            BotRecord {
                bot_id: "bot_bad".into(),
                account: "acc_1".into(),
                name: "Bad".into(),
                avatar: None,
                device_id: "local".into(),
                device_name: "This Mac".into(),
                location_override: Some("/work/../../etc".into()),
                provider: "claude".into(),
                model: String::new(),
                instructions: String::new(),
                session_id: "sess_bad".into(),
                archived: false,
                created_at: 0,
                updated_at: 0,
            },
        );
        assert!(res.is_err());
    }
}
