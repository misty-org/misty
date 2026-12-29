//! Persistent Bots stored in `misty.db`.
//!
//! Each Bot references an optional `default_device_id` (`local` or `remote` device),
//! a monotonically versioned card (`card_version`), an optional location override,
//! a provider/model/instructions, and owns **one long-lived `AgentSessionId`** in
//! `SessionRegistry` (`agent_sessions`).

use rusqlite::params;
use serde::{Deserialize, Deserializer, Serialize};
use misty_core::storage::store::Store;
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

fn default_card_version() -> i64 {
    1
}

/// A Bot with no usual computer comes with `null` for it.
fn empty_for_null<'de, D: Deserializer<'de>>(value: D) -> Result<String, D::Error> {
    Ok(Option::deserialize(value)?.unwrap_or_default())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BotRecord {
    pub bot_id: String,
    pub account: String,
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default, deserialize_with = "empty_for_null")]
    pub device_id: String,
    #[serde(default)]
    pub default_device_id: Option<String>,
    #[serde(default = "default_card_version")]
    pub card_version: i64,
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
    if bot.card_version < 1 {
        return Err("Bot card version must be at least 1.".into());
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
            "SELECT bot_id, account, name, avatar, device_id, default_device_id, card_version,
                    device_name, location_override, provider, model, instructions, session_id,
                    archived, created_at, updated_at
             FROM bots
             WHERE account = ?1 AND archived = 0
             ORDER BY updated_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![account], |row| {
            let device_id: String = row.get(4)?;
            let default_device_id: Option<String> = row.get(5)?;
            Ok(BotRecord {
                bot_id: row.get(0)?,
                account: row.get(1)?,
                name: row.get(2)?,
                avatar: row.get(3)?,
                device_id,
                default_device_id: default_device_id.filter(|s| !s.trim().is_empty()),
                card_version: row.get::<_, i64>(6)?.max(1),
                device_name: row.get(7)?,
                location_override: row.get(8)?,
                provider: row.get(9)?,
                model: row.get(10)?,
                instructions: row.get(11)?,
                session_id: row.get(12)?,
                archived: row.get::<_, i64>(13)? != 0,
                created_at: row.get(14)?,
                updated_at: row.get(15)?,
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
    if bot.card_version == 0 {
        bot.card_version = 1;
    }
    bot.default_device_id = bot
        .default_device_id
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    bot.device_id = bot.device_id.trim().to_owned();
    if bot.device_id.is_empty() {
        if let Some(default_dev) = &bot.default_device_id {
            bot.device_id = default_dev.clone();
        }
    }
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
             bot_id, account, name, avatar, device_id, default_device_id, card_version,
             device_name, location_override, provider, model, instructions, session_id,
             archived, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
         ON CONFLICT(bot_id) DO UPDATE SET
             name = excluded.name,
             avatar = excluded.avatar,
             device_id = excluded.device_id,
             default_device_id = excluded.default_device_id,
             card_version = MAX(bots.card_version, excluded.card_version),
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
            bot.default_device_id,
            bot.card_version,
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
    let session_device = bot
        .default_device_id
        .as_deref()
        .unwrap_or(bot.device_id.as_str());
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
            session_device,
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
    fn a_bot_without_a_usual_computer_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));
        let bot = serde_json::from_value(serde_json::json!({
            "botId": "bot_1", "account": "acc_1", "name": "Kettle", "avatar": "amber-cloud",
            "deviceId": null, "deviceName": "", "locationOverride": null, "provider": "claude",
            "model": "", "instructions": "", "sessionId": "sess_1", "archived": false,
            "createdAt": 1, "updatedAt": 1,
        }))
        .unwrap();
        upsert_bot(&store, bot).unwrap();
        assert_eq!(list_bots(&store, "acc_1").unwrap()[0].device_id, "");
    }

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
                default_device_id: Some("homelab-1".into()),
                card_version: 2,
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
        assert_eq!(created.default_device_id.as_deref(), Some("homelab-1"));
        assert_eq!(created.card_version, 2);

        let list = list_bots(&store, "acc_1").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].session_id, "sess_bot_research");
        assert_eq!(list[0].default_device_id.as_deref(), Some("homelab-1"));
        assert_eq!(list[0].card_version, 2);

        // Nullable default_device_id works without failing validation.
        let unpinned = upsert_bot(
            &store,
            BotRecord {
                bot_id: "bot_unpinned".into(),
                account: "acc_1".into(),
                name: "Study Bot".into(),
                avatar: None,
                device_id: String::new(),
                default_device_id: None,
                card_version: 1,
                device_name: String::new(),
                location_override: None,
                provider: "claude".into(),
                model: String::new(),
                instructions: String::new(),
                session_id: "sess_unpinned".into(),
                archived: false,
                created_at: 0,
                updated_at: 0,
            },
        )
        .unwrap();
        assert_eq!(unpinned.default_device_id, None);
        assert_eq!(unpinned.card_version, 1);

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
        delete_bot(&store, "acc_1", "bot_unpinned").unwrap();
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
                default_device_id: Some("local".into()),
                card_version: 1,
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
