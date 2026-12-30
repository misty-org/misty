//! Persisted chat role conversions (thread <-> worker <-> bot) with atomic undo (TEAM-39).
//!
//! Stores each conversation's current role and its previous role snapshot in SQLite so converting
//! a chat between standalone thread, nested worker, and Bot records a real `"role_change"` event
//! in `agent_comm_events` and supports clean one-click undo.

use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use tauri::{AppHandle, State, Webview};
use uuid::Uuid;

use crate::agents::comm_events::{record_comm_event, AgentCommEventInput};
use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

const VALID_ROLES: &[&str] = &["thread", "worker", "bot"];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatRoleRecord {
    pub conversation_id: String,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_conversation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_parent_conversation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_bot_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo_token: Option<String>,
    pub updated_at_ms: i64,
}

fn valid_id(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty() && trimmed.len() <= 160 && !trimmed.chars().any(char::is_control)
}

fn clean_opt_id(raw: Option<String>) -> Option<String> {
    raw.map(|v| v.trim().to_string()).filter(|v| valid_id(v))
}

fn normalize_role(raw: &str) -> Result<String, String> {
    let role = raw.trim().to_ascii_lowercase();
    if VALID_ROLES.contains(&role.as_str()) {
        Ok(role)
    } else {
        Err(format!(
            "Unsupported chat role “{}”. Expected thread, worker, or bot.",
            raw.trim()
        ))
    }
}

fn ensure_schema(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS agent_chat_roles (
            account TEXT NOT NULL,
            conversation_id TEXT NOT NULL,
            role TEXT NOT NULL DEFAULT 'thread',
            parent_conversation_id TEXT,
            bot_id TEXT,
            previous_role TEXT,
            previous_parent_conversation_id TEXT,
            previous_bot_id TEXT,
            undo_token TEXT,
            updated_at_ms INTEGER NOT NULL,
            PRIMARY KEY (account, conversation_id)
        );
        CREATE INDEX IF NOT EXISTS agent_chat_roles_parent_idx
            ON agent_chat_roles(account, parent_conversation_id)
            WHERE parent_conversation_id IS NOT NULL;",
    )
}

fn load_role(
    conn: &rusqlite::Connection,
    account: &str,
    conversation_id: &str,
) -> rusqlite::Result<Option<ChatRoleRecord>> {
    conn.query_row(
        "SELECT conversation_id, role, parent_conversation_id, bot_id,
                previous_role, previous_parent_conversation_id, previous_bot_id,
                undo_token, updated_at_ms
         FROM agent_chat_roles
         WHERE account = ?1 AND conversation_id = ?2",
        params![account, conversation_id],
        |row| {
            Ok(ChatRoleRecord {
                conversation_id: row.get(0)?,
                role: row.get(1)?,
                parent_conversation_id: row.get(2)?,
                bot_id: row.get(3)?,
                previous_role: row.get(4)?,
                previous_parent_conversation_id: row.get(5)?,
                previous_bot_id: row.get(6)?,
                undo_token: row.get(7)?,
                updated_at_ms: row.get(8)?,
            })
        },
    )
    .optional()
}

fn has_parent_cycle(
    conn: &rusqlite::Connection,
    account: &str,
    conversation_id: &str,
    candidate_parent: &str,
) -> rusqlite::Result<bool> {
    let mut cursor = Some(candidate_parent.to_string());
    let mut steps = 0usize;
    while let Some(current) = cursor {
        if current == conversation_id {
            return Ok(true);
        }
        steps += 1;
        if steps > 32 {
            return Ok(true);
        }
        cursor = conn
            .query_row(
                "SELECT parent_conversation_id FROM agent_chat_roles
                 WHERE account = ?1 AND conversation_id = ?2",
                params![account, current],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
    }
    Ok(false)
}

fn resolve_account(webview: &Webview, account: &str) -> Result<String, String> {
    let trimmed = account.trim();
    if !valid_id(trimmed) {
        return Err("Invalid account.".into());
    }
    if let Some(window_acct) = account_of_window(webview.label()) {
        if !window_acct.is_empty() && window_acct != trimmed {
            return Err("This chat belongs to another account.".into());
        }
    }
    Ok(trimmed.to_string())
}

#[tauri::command]
pub async fn agent_chat_role_get(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation_id: String,
) -> Result<ChatRoleRecord, String> {
    person_window(&webview)?;
    let account = resolve_account(&webview, &account)?;
    if !valid_id(&conversation_id) {
        return Err("Invalid conversation ID.".into());
    }
    let db = state.environment.store();
    let conv_id = conversation_id.trim().to_string();
    tokio::task::spawn_blocking(move || {
        let conn = db.connect().map_err(|e| e.to_string())?;
        ensure_schema(&conn).map_err(|e| e.to_string())?;
        Ok(load_role(&conn, &account, &conv_id)
            .map_err(|e| e.to_string())?
            .unwrap_or(ChatRoleRecord {
                conversation_id: conv_id,
                role: "thread".into(),
                parent_conversation_id: None,
                bot_id: None,
                previous_role: None,
                previous_parent_conversation_id: None,
                previous_bot_id: None,
                undo_token: None,
                updated_at_ms: 0,
            }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn agent_chat_role_change(
    webview: Webview,
    app: AppHandle,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation_id: String,
    target_role: String,
    parent_conversation_id: Option<String>,
    bot_id: Option<String>,
    label: Option<String>,
) -> Result<ChatRoleRecord, String> {
    person_window(&webview)?;
    let account = resolve_account(&webview, &account)?;
    if !valid_id(&conversation_id) {
        return Err("Invalid conversation ID.".into());
    }
    let conv_id = conversation_id.trim().to_string();
    let next_role = normalize_role(&target_role)?;
    let next_parent = if next_role == "worker" {
        let parent = clean_opt_id(parent_conversation_id)
            .ok_or_else(|| "Choose a parent thread when converting to a worker.".to_string())?;
        if parent == conv_id {
            return Err("A thread can't be a worker of itself.".into());
        }
        Some(parent)
    } else {
        None
    };
    let next_bot_id = if next_role == "bot" {
        clean_opt_id(bot_id)
    } else {
        None
    };

    let db = state.environment.store();
    let db_clone = db.clone();
    let acct_clone = account.clone();
    let conv_clone = conv_id.clone();
    let role_clone = next_role.clone();
    let parent_clone = next_parent.clone();
    let bot_clone = next_bot_id.clone();

    let (record, prev_role) =
        tokio::task::spawn_blocking(move || -> Result<(ChatRoleRecord, String), String> {
            let mut conn = db_clone.connect().map_err(|e| e.to_string())?;
            ensure_schema(&conn).map_err(|e| e.to_string())?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| e.to_string())?;

            if let Some(ref parent) = parent_clone {
                if has_parent_cycle(&tx, &acct_clone, &conv_clone, parent)
                    .map_err(|e| e.to_string())?
                {
                    return Err("That parent would create a loop between worker threads.".into());
                }
            }

            let existing = load_role(&tx, &acct_clone, &conv_clone).map_err(|e| e.to_string())?;
            let prev_role = existing
                .as_ref()
                .map(|r| r.role.clone())
                .unwrap_or_else(|| "thread".into());
            let prev_parent = existing
                .as_ref()
                .and_then(|r| r.parent_conversation_id.clone());
            let prev_bot = existing.as_ref().and_then(|r| r.bot_id.clone());
            let token = format!("role_{}", Uuid::new_v4().simple());
            let updated = now_ms();

            tx.execute(
                "INSERT INTO agent_chat_roles(
                account, conversation_id, role, parent_conversation_id, bot_id,
                previous_role, previous_parent_conversation_id, previous_bot_id,
                undo_token, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT (account, conversation_id) DO UPDATE SET
                role = excluded.role,
                parent_conversation_id = excluded.parent_conversation_id,
                bot_id = excluded.bot_id,
                previous_role = excluded.previous_role,
                previous_parent_conversation_id = excluded.previous_parent_conversation_id,
                previous_bot_id = excluded.previous_bot_id,
                undo_token = excluded.undo_token,
                updated_at_ms = excluded.updated_at_ms",
                params![
                    acct_clone,
                    conv_clone,
                    role_clone,
                    parent_clone,
                    bot_clone,
                    prev_role,
                    prev_parent,
                    prev_bot,
                    token,
                    updated
                ],
            )
            .map_err(|e| e.to_string())?;

            tx.commit().map_err(|e| e.to_string())?;

            Ok((
                ChatRoleRecord {
                    conversation_id: conv_clone,
                    role: role_clone,
                    parent_conversation_id: parent_clone,
                    bot_id: bot_clone,
                    previous_role: Some(prev_role.clone()),
                    previous_parent_conversation_id: prev_parent,
                    previous_bot_id: prev_bot,
                    undo_token: Some(token),
                    updated_at_ms: updated,
                },
                prev_role,
            ))
        })
        .await
        .map_err(|e| e.to_string())??;

    let display_label = label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| conv_id.clone());
    let summary = format!("Changed {display_label} from {prev_role} to {next_role}");
    let _ = emit_role_event(
        &db,
        &app,
        &account,
        &conv_id,
        &display_label,
        &next_role,
        next_parent,
        summary,
    )
    .await;

    Ok(record)
}

#[tauri::command]
pub async fn agent_chat_role_undo(
    webview: Webview,
    app: AppHandle,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation_id: String,
    undo_token: String,
    label: Option<String>,
) -> Result<ChatRoleRecord, String> {
    person_window(&webview)?;
    let account = resolve_account(&webview, &account)?;
    if !valid_id(&conversation_id) || !valid_id(&undo_token) {
        return Err("Nothing to undo for this chat role.".into());
    }
    let conv_id = conversation_id.trim().to_string();
    let token = undo_token.trim().to_string();

    let db = state.environment.store();
    let db_clone = db.clone();
    let acct_clone = account.clone();
    let conv_clone = conv_id.clone();

    let record = tokio::task::spawn_blocking(move || -> Result<ChatRoleRecord, String> {
        let mut conn = db_clone.connect().map_err(|e| e.to_string())?;
        ensure_schema(&conn).map_err(|e| e.to_string())?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;

        let existing = load_role(&tx, &acct_clone, &conv_clone)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "No role change recorded for this chat.".to_string())?;

        if existing.undo_token.as_deref() != Some(token.as_str()) {
            return Err("That role change was already superseded or undone.".into());
        }
        let restored_role = existing
            .previous_role
            .clone()
            .unwrap_or_else(|| "thread".into());
        let restored_parent = existing.previous_parent_conversation_id.clone();
        let restored_bot = existing.previous_bot_id.clone();
        let updated = now_ms();

        tx.execute(
            "UPDATE agent_chat_roles
             SET role = ?3,
                 parent_conversation_id = ?4,
                 bot_id = ?5,
                 previous_role = NULL,
                 previous_parent_conversation_id = NULL,
                 previous_bot_id = NULL,
                 undo_token = NULL,
                 updated_at_ms = ?6
             WHERE account = ?1 AND conversation_id = ?2",
            params![
                acct_clone,
                conv_clone,
                restored_role,
                restored_parent,
                restored_bot,
                updated
            ],
        )
        .map_err(|e| e.to_string())?;

        tx.commit().map_err(|e| e.to_string())?;

        Ok(ChatRoleRecord {
            conversation_id: conv_clone,
            role: restored_role,
            parent_conversation_id: restored_parent,
            bot_id: restored_bot,
            previous_role: None,
            previous_parent_conversation_id: None,
            previous_bot_id: None,
            undo_token: None,
            updated_at_ms: updated,
        })
    })
    .await
    .map_err(|e| e.to_string())??;

    let display_label = label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| conv_id.clone());
    let summary = format!("Restored {display_label} back to {}", record.role);
    let _ = emit_role_event(
        &db,
        &app,
        &account,
        &conv_id,
        &display_label,
        &record.role,
        record.parent_conversation_id.clone(),
        summary,
    )
    .await;

    Ok(record)
}

#[allow(clippy::too_many_arguments)]
async fn emit_role_event(
    db: &Store,
    app: &AppHandle,
    account: &str,
    conversation_id: &str,
    label: &str,
    role: &str,
    parent_conversation_id: Option<String>,
    summary: String,
) -> Result<(), String> {
    let db_clone = db.clone();
    let app_clone = app.clone();
    let acct = account.to_string();
    let input = AgentCommEventInput {
        id: None,
        at_ms: Some(now_ms()),
        kind: "role_change".into(),
        from_agent_id: conversation_id.to_string(),
        from_label: label.to_string(),
        from_host_id: "local".into(),
        from_role: Some(role.to_string()),
        to_agent_id: parent_conversation_id.clone(),
        to_label: None,
        to_host_id: None,
        to_role: if parent_conversation_id.is_some() {
            Some("thread".into())
        } else {
            None
        },
        conversation_id: Some(conversation_id.to_string()),
        parent_conversation_id,
        summary,
        body: None,
        status: None,
        exchange_id: None,
    };
    tokio::task::spawn_blocking(move || {
        let _ = record_comm_event(&db_clone, &app_clone, &acct, input);
    })
    .await
    .map_err(|e| e.to_string())
}
