//! Per-conversation Codex goals: queries and controls Codex's `thread/goal/*`
//! protocol over live engine sessions and persists goal state per conversation
//! so it survives restarts and updates live from Codex notifications.

use std::time::{SystemTime, UNIX_EPOCH};

use misty_agents::engine::hosted::Call;
use misty_agents::engine::providers::codex::protocol::{CodexGoalStatus, ThreadGoal};
use misty_core::protocol::{ClientMessage, EngineInfo, Reply};
use misty_core::storage::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{Emitter as _, State, Webview};

use crate::app::runtime::MistyRuntime;

use super::thread_turns;

const GOAL_FILE: &str = "codex_goal.json";
pub const CODEX_GOAL_EVENT: &str = "misty://codex-goal-updated";

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexGoalRecord {
    pub conversation_id: String,
    pub objective: String,
    pub status: CodexGoalStatus,
    pub token_budget: Option<u64>,
    pub tokens_used: u64,
    pub time_used_seconds: u64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    #[serde(default)]
    pub synced_with_codex: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredCodexGoal {
    account: String,
    goal: CodexGoalRecord,
}

fn read_persisted(db: &Store, account: &str, conversation_id: &str) -> Option<CodexGoalRecord> {
    let path = thread_turns::thread_dir(db, conversation_id)
        .ok()?
        .join(GOAL_FILE);
    let bytes = misty_core::files::fs::read(&path).ok()?;
    let stored: StoredCodexGoal = serde_json::from_slice(&bytes).ok()?;
    (stored.account == account).then_some(stored.goal)
}

fn write_persisted(
    db: &Store,
    account: &str,
    conversation_id: &str,
    goal: &CodexGoalRecord,
) -> Result<(), String> {
    let path = thread_turns::thread_dir(db, conversation_id)?.join(GOAL_FILE);
    thread_turns::write_json(
        &path,
        &StoredCodexGoal {
            account: account.to_owned(),
            goal: goal.clone(),
        },
    )
}

fn clear_persisted(db: &Store, conversation_id: &str) {
    if let Ok(dir) = thread_turns::thread_dir(db, conversation_id) {
        let _ = misty_core::files::fs::remove_file(dir.join(GOAL_FILE));
    }
}

fn emit_goal_updated(webview: &Webview, conversation_id: &str, goal: Option<&CodexGoalRecord>) {
    let _ = webview.emit(
        CODEX_GOAL_EVENT,
        json!({
            "conversationId": conversation_id,
            "goal": goal,
        }),
    );
}

fn matches_codex_conversation(info: &EngineInfo, account: &str, conversation_id: &str) -> bool {
    if info.engine != "codex" || info.account != account {
        return false;
    }
    let expected_live_key = format!("codex\n{account}\n{conversation_id}");
    super::tickets::thread_of(&info.session) == expected_live_key
        || info.session == conversation_id
        || info.run_id == conversation_id
}

async fn find_live_codex_session(account: &str, conversation_id: &str) -> Option<String> {
    let hub = crate::host::current().ok()?;
    let Reply::Engines(sessions) = hub.request(ClientMessage::EngineList).await.ok()? else {
        return None;
    };
    sessions
        .into_iter()
        .find(|info| matches_codex_conversation(info, account, conversation_id))
        .map(|info| info.session)
}

async fn call_live_codex(session: &str, call: Call) -> Result<Value, String> {
    let hub = crate::host::current()?;
    let raw = serde_json::to_string(&call).map_err(|error| error.to_string())?;
    let reply = hub
        .request(ClientMessage::EngineCall {
            session: session.to_owned(),
            call: raw,
        })
        .await
        .map_err(crate::host::failed)?;
    match reply {
        Reply::Engine(body) => serde_json::from_str(&body).map_err(|error| error.to_string()),
        other => Err(format!("Unexpected host reply for Codex goal: {other:?}")),
    }
}

fn is_fallback_error(message: &str) -> bool {
    message.starts_with("method_not_found:")
        || message.starts_with("no_session:")
        || message.contains("Method not found")
        || message.contains("-32601")
}

fn record_from_wire(
    conversation_id: &str,
    wire: ThreadGoal,
    previous: Option<&CodexGoalRecord>,
) -> CodexGoalRecord {
    let now = now_secs();
    let updated_at = if wire.updated_at > 0 {
        wire.updated_at
    } else {
        now
    };
    let started_at = if wire.status == CodexGoalStatus::Active {
        previous
            .filter(|prev| prev.status == CodexGoalStatus::Active)
            .and_then(|prev| prev.started_at)
            .or(Some(updated_at))
    } else {
        None
    };
    CodexGoalRecord {
        conversation_id: conversation_id.to_owned(),
        objective: wire.objective,
        status: wire.status,
        token_budget: wire.token_budget,
        tokens_used: wire.tokens_used,
        time_used_seconds: wire.time_used_seconds,
        updated_at,
        started_at,
        synced_with_codex: true,
    }
}

fn with_live_elapsed(mut record: CodexGoalRecord) -> CodexGoalRecord {
    if !record.synced_with_codex && record.status == CodexGoalStatus::Active {
        let now = now_secs();
        let anchor = record.started_at.unwrap_or(record.updated_at);
        if now > anchor {
            let delta = (now - anchor) as u64;
            record.time_used_seconds = record.time_used_seconds.saturating_add(delta);
            record.started_at = Some(now);
            record.updated_at = now;
        }
    }
    record
}

#[tauri::command]
pub async fn codex_goal_get(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
    refresh: Option<bool>,
) -> Result<Option<CodexGoalRecord>, String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;
    let db = state.environment.store();

    let persisted = {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let conv = conversation_id.clone();
        tokio::task::spawn_blocking(move || read_persisted(&db_clone, &account_clone, &conv))
            .await
            .map_err(|error| error.to_string())?
    };

    if let Some(session) = find_live_codex_session(&account, &conversation_id).await {
        if let Ok(value) = call_live_codex(
            &session,
            Call::CodexGoalGet {
                refresh: refresh.unwrap_or(false),
            },
        )
        .await
        {
            if value.is_null() {
                if persisted
                    .as_ref()
                    .is_some_and(|prev| prev.synced_with_codex)
                {
                    let db_clone = db.clone();
                    let conv = conversation_id.clone();
                    let _ = tokio::task::spawn_blocking(move || clear_persisted(&db_clone, &conv))
                        .await;
                    emit_goal_updated(&webview, &conversation_id, None);
                    return Ok(None);
                }
            } else if let Ok(wire) = serde_json::from_value::<ThreadGoal>(value) {
                let record = record_from_wire(&conversation_id, wire, persisted.as_ref());
                let changed = persisted.as_ref() != Some(&record);
                if changed {
                    let db_clone = db.clone();
                    let account_clone = account.clone();
                    let conv = conversation_id.clone();
                    let to_save = record.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        write_persisted(&db_clone, &account_clone, &conv, &to_save)
                    })
                    .await;
                    emit_goal_updated(&webview, &conversation_id, Some(&record));
                }
                return Ok(Some(record));
            }
        }
    }

    Ok(persisted.map(with_live_elapsed))
}

#[tauri::command]
pub async fn codex_goal_set(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
    objective: String,
    token_budget: Option<u64>,
) -> Result<CodexGoalRecord, String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;
    let trimmed = objective.trim().to_owned();
    if trimmed.is_empty() {
        return Err("Enter a goal before saving.".into());
    }
    let db = state.environment.store();

    let previous = {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let conv = conversation_id.clone();
        tokio::task::spawn_blocking(move || read_persisted(&db_clone, &account_clone, &conv))
            .await
            .map_err(|error| error.to_string())?
    };

    let effective_budget =
        token_budget.or_else(|| previous.as_ref().and_then(|prev| prev.token_budget));
    let mut record = None;

    if let Some(session) = find_live_codex_session(&account, &conversation_id).await {
        match call_live_codex(
            &session,
            Call::CodexGoalSet {
                objective: trimmed.clone(),
                token_budget: effective_budget,
                status: None,
            },
        )
        .await
        {
            Ok(value) => {
                if let Ok(wire) = serde_json::from_value::<ThreadGoal>(value) {
                    record = Some(record_from_wire(&conversation_id, wire, previous.as_ref()));
                }
            }
            Err(error) if is_fallback_error(&error) => {}
            Err(error) => return Err(error),
        }
    }

    let record = record.unwrap_or_else(|| {
        let now = now_secs();
        match previous {
            Some(prev) => {
                let prev = with_live_elapsed(prev);
                CodexGoalRecord {
                    conversation_id: conversation_id.clone(),
                    objective: trimmed,
                    status: prev.status,
                    token_budget: effective_budget,
                    tokens_used: prev.tokens_used,
                    time_used_seconds: prev.time_used_seconds,
                    updated_at: now,
                    started_at: if prev.status == CodexGoalStatus::Active {
                        Some(now)
                    } else {
                        None
                    },
                    synced_with_codex: false,
                }
            }
            None => CodexGoalRecord {
                conversation_id: conversation_id.clone(),
                objective: trimmed,
                status: CodexGoalStatus::Active,
                token_budget: effective_budget,
                tokens_used: 0,
                time_used_seconds: 0,
                updated_at: now,
                started_at: Some(now),
                synced_with_codex: false,
            },
        }
    });

    {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let conv = conversation_id.clone();
        let to_save = record.clone();
        tokio::task::spawn_blocking(move || {
            write_persisted(&db_clone, &account_clone, &conv, &to_save)
        })
        .await
        .map_err(|error| error.to_string())??;
    }

    if thread_turns::window_account(&webview)? != account {
        return Err("This thread isn't yours.".into());
    }
    emit_goal_updated(&webview, &conversation_id, Some(&record));
    Ok(record)
}

#[tauri::command]
pub async fn codex_goal_pause(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
) -> Result<CodexGoalRecord, String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;
    let db = state.environment.store();

    let previous = {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let conv = conversation_id.clone();
        tokio::task::spawn_blocking(move || read_persisted(&db_clone, &account_clone, &conv))
            .await
            .map_err(|error| error.to_string())?
    };

    let mut record = None;
    if let Some(session) = find_live_codex_session(&account, &conversation_id).await {
        match call_live_codex(&session, Call::CodexGoalPause).await {
            Ok(value) => {
                if let Ok(wire) = serde_json::from_value::<ThreadGoal>(value) {
                    record = Some(record_from_wire(&conversation_id, wire, previous.as_ref()));
                }
            }
            Err(error) if is_fallback_error(&error) || error.starts_with("no_goal:") => {}
            Err(error) => return Err(error),
        }
    }

    let record = match record {
        Some(record) => record,
        None => {
            let prev =
                previous.ok_or_else(|| "No goal is set for this conversation.".to_owned())?;
            let prev = with_live_elapsed(prev);
            CodexGoalRecord {
                status: CodexGoalStatus::Paused,
                updated_at: now_secs(),
                started_at: None,
                ..prev
            }
        }
    };

    {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let conv = conversation_id.clone();
        let to_save = record.clone();
        tokio::task::spawn_blocking(move || {
            write_persisted(&db_clone, &account_clone, &conv, &to_save)
        })
        .await
        .map_err(|error| error.to_string())??;
    }

    emit_goal_updated(&webview, &conversation_id, Some(&record));
    Ok(record)
}

#[tauri::command]
pub async fn codex_goal_resume(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
) -> Result<CodexGoalRecord, String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;
    let db = state.environment.store();

    let previous = {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let conv = conversation_id.clone();
        tokio::task::spawn_blocking(move || read_persisted(&db_clone, &account_clone, &conv))
            .await
            .map_err(|error| error.to_string())?
    };

    if previous
        .as_ref()
        .is_some_and(|prev| prev.status == CodexGoalStatus::Complete)
    {
        return Err("This goal is already complete.".into());
    }

    let mut record = None;
    if let Some(session) = find_live_codex_session(&account, &conversation_id).await {
        match call_live_codex(&session, Call::CodexGoalResume).await {
            Ok(value) => {
                if let Ok(wire) = serde_json::from_value::<ThreadGoal>(value) {
                    record = Some(record_from_wire(&conversation_id, wire, previous.as_ref()));
                }
            }
            Err(error) if is_fallback_error(&error) || error.starts_with("no_goal:") => {}
            Err(error) => return Err(error),
        }
    }

    let record = match record {
        Some(record) => record,
        None => {
            let prev =
                previous.ok_or_else(|| "No goal is set for this conversation.".to_owned())?;
            let now = now_secs();
            CodexGoalRecord {
                status: CodexGoalStatus::Active,
                updated_at: now,
                started_at: Some(now),
                ..prev
            }
        }
    };

    {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let conv = conversation_id.clone();
        let to_save = record.clone();
        tokio::task::spawn_blocking(move || {
            write_persisted(&db_clone, &account_clone, &conv, &to_save)
        })
        .await
        .map_err(|error| error.to_string())??;
    }

    emit_goal_updated(&webview, &conversation_id, Some(&record));
    Ok(record)
}

#[tauri::command]
pub async fn codex_goal_clear(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
) -> Result<(), String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;
    let db = state.environment.store();

    if let Some(session) = find_live_codex_session(&account, &conversation_id).await {
        match call_live_codex(&session, Call::CodexGoalClear).await {
            Ok(_) => {}
            Err(error) if is_fallback_error(&error) || error.starts_with("no_goal:") => {}
            Err(error) => return Err(error),
        }
    }

    {
        let db_clone = db.clone();
        let conv = conversation_id.clone();
        tokio::task::spawn_blocking(move || clear_persisted(&db_clone, &conv))
            .await
            .map_err(|error| error.to_string())?;
    }

    emit_goal_updated(&webview, &conversation_id, None);
    Ok(())
}
