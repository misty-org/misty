//! Background work aggregation and control for a chat thread:
//! - Live subagents/helpers, background commands, monitors, and Claude scheduled jobs
//!   tracked in `misty-agents` (`Call::BackgroundSnapshot` / `StopBackground` / `StopAllBackground`)
//! - What the chat waits for and its loop, kept by the background program (`host::build::chats`)
//! - Active Misty wakes stored in `<host_dir>/misty.db` (`local_wake_events`)
//! - Running workflows linked to this conversation via `ClientMessage::Workflows`
//! - Native subagent continuation (`subagent_continue_prepare`) using captured child
//!   session/thread IDs when available.

use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use misty_agents::engine::adapter::NativeSession;
use misty_agents::engine::hosted::{
    Call, HostedBackgroundSnapshot, TrackedBackgroundTask, TrackedScheduledJob,
    TrackedSubagentSession,
};
use misty_core::protocol::{ClientMessage, EngineInfo, Reply};
use misty_core::storage::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager as _, State, Webview};

use crate::app::runtime::MistyRuntime;

use super::store;
use super::thread_turns::{self, PendingNativeResume};

#[path = "managed_commands.rs"]
mod managed_commands;

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundCommandItem {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    /// `"command"` or `"monitor"`.
    pub kind: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// `"running"`, `"completed"`, `"failed"`, or `"stopped"`.
    pub status: String,
    pub output_tail: String,
    pub started_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<i64>,
    pub stoppable: bool,
    #[serde(default)]
    pub managed: bool,
    #[serde(default)]
    pub notify_on_output: bool,
    #[serde(default)]
    pub notify_on_exit: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundSubagentItem {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    pub label: String,
    pub status: String,
    pub output_tail: String,
    pub started_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_session_id: Option<String>,
    pub stoppable: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundScheduledJobItem {
    pub id: String,
    pub cron: String,
    pub prompt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub recurring: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    pub created_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_run_at_ms: Option<i64>,
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWakeItem {
    pub id: String,
    pub kind: String,
    pub facts: String,
    pub state: String,
    pub family: String,
    pub run_id: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkflowItem {
    pub id: String,
    pub workflow_id: String,
    pub workflow_name: String,
    pub trigger: String,
    pub status: String,
    pub started_at_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkSnapshot {
    pub conversation_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    pub live_session: bool,
    pub commands: Vec<BackgroundCommandItem>,
    pub subagents: Vec<BackgroundSubagentItem>,
    pub scheduled_jobs: Vec<BackgroundScheduledJobItem>,
    pub wakes: Vec<BackgroundWakeItem>,
    pub workflows: Vec<BackgroundWorkflowItem>,
    pub subagent_sessions: HashMap<String, String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopAllBackgroundResult {
    pub stopped_commands: usize,
    pub stopped_subagents: usize,
    pub cancelled_jobs: usize,
    pub cancelled_wakes: usize,
    pub stopped_workflows: usize,
    pub total_stopped: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentContinueRequest {
    pub source_conversation_id: String,
    pub target_conversation_id: String,
    pub engine: String,
    pub folder: String,
    pub subagent_id: String,
    #[serde(default)]
    pub subagent_session_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentContinueResult {
    /// `"subagent_native_fork"` when a child subagent session/thread ID was captured and persisted
    /// as a deferred native fork on `target_conversation_id`, or `"fallback"` when the caller
    /// should fall back to parent `thread_fork_prepare` / seeded transcript continuation.
    pub mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn matches_conversation(info: &EngineInfo, account: &str, conversation_id: &str) -> bool {
    if info.account != account {
        return false;
    }
    let live_key = super::hosted::live_key_of(&info.session);
    let expected = format!("{}\n{}\n{}", info.engine, account, conversation_id);
    live_key == expected || info.session == conversation_id || info.run_id == conversation_id
}

async fn find_live_sessions(account: &str, conversation_id: &str) -> Vec<EngineInfo> {
    let Ok(hub) = crate::host::current() else {
        return Vec::new();
    };
    let Ok(Reply::Engines(sessions)) = hub.request(ClientMessage::EngineList).await else {
        return Vec::new();
    };
    sessions
        .into_iter()
        .filter(|info| matches_conversation(info, account, conversation_id))
        .collect()
}

async fn engine_call(session: &str, call: Call) -> Result<Value, String> {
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
        other => Err(format!("Unexpected host reply: {other:?}")),
    }
}

fn read_active_wakes(account: &str, conversation_id: &str) -> Vec<BackgroundWakeItem> {
    let Ok(paths) = crate::host::current_paths() else {
        return Vec::new();
    };
    let db_path = paths.dir.join("misty.db");
    if !db_path.is_file() {
        return Vec::new();
    }
    let Ok(conn) = Store::at(db_path).connect() else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT id, kind, facts, state, family_id, run_id, created_at
         FROM local_wake_events
         WHERE account = ?1 AND target = ?2 AND state IN ('waiting', 'started')
         ORDER BY created_at ASC, id ASC",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map(rusqlite::params![account, conversation_id], |row| {
        let created_secs: i64 = row.get(6)?;
        Ok(BackgroundWakeItem {
            id: row.get(0)?,
            kind: row.get(1)?,
            facts: row.get(2)?,
            state: row.get(3)?,
            family: row.get(4)?,
            run_id: row.get(5)?,
            created_at_ms: created_secs.saturating_mul(1000),
        })
    }) else {
        return Vec::new();
    };
    rows.flatten().collect()
}

fn cancel_wake_in_db(
    account: &str,
    conversation_id: &str,
    wake_id: Option<&str>,
) -> Result<usize, String> {
    let paths = crate::host::current_paths()?;
    let db_path = paths.dir.join("misty.db");
    if !db_path.is_file() {
        return Ok(0);
    }
    let mut conn = Store::at(db_path)
        .connect()
        .map_err(|error| error.to_string())?;
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|error| error.to_string())?;
    let now = now_secs();
    let changed = match wake_id {
        Some(id) => tx
            .execute(
                "UPDATE local_wake_events SET state = 'cancelled', updated_at = ?3
                 WHERE account = ?1 AND target = ?2 AND id = ?4 AND state IN ('waiting', 'started')",
                rusqlite::params![account, conversation_id, now, id],
            )
            .unwrap_or(0),
        None => tx
            .execute(
                "UPDATE local_wake_events SET state = 'cancelled', updated_at = ?3
                 WHERE account = ?1 AND target = ?2 AND state IN ('waiting', 'started')",
                rusqlite::params![account, conversation_id, now],
            )
            .unwrap_or(0),
    };
    tx.commit().map_err(|error| error.to_string())?;
    Ok(changed)
}

/// Asks the background program what goes on by itself in a chat, or changes it.
async fn ask_chats(ask: Value) -> Result<Value, String> {
    let hub = crate::host::current()?;
    let reply = hub
        .request(ClientMessage::Build {
            area: "chats".into(),
            ask: ask.to_string(),
        })
        .await
        .map_err(crate::host::failed)?;
    match reply {
        Reply::Json(raw) => serde_json::from_str(&raw).map_err(|error| error.to_string()),
        other => Err(format!("Unexpected host reply: {other:?}")),
    }
}

/// The id a loop has among what a chat waits for. A chat has one loop at most.
const LOOP_ID: &str = "loop";

fn local_time(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%-d %b, %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// The times, commands and chats a chat waits for, and its loop.
async fn read_chat_waits(conversation_id: &str) -> Vec<BackgroundWakeItem> {
    let ask = json!({ "ask": "state", "conversation": conversation_id });
    let Ok(state) = ask_chats(ask).await else {
        return Vec::new();
    };
    let item = |id: &str, kind: &str, facts: String, created_at: i64| BackgroundWakeItem {
        id: id.to_owned(),
        kind: kind.to_owned(),
        facts,
        state: "waiting".into(),
        family: String::new(),
        run_id: String::new(),
        created_at_ms: created_at.saturating_mul(1000),
    };
    let mut waits: Vec<BackgroundWakeItem> = state["waits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|wait| {
            let id = wait["id"].as_str()?;
            let note = wait["note"].as_str().unwrap_or_default();
            let created_at = wait["created_at"].as_i64().unwrap_or(0);
            Some(match wait["kind"].as_str()? {
                "time" => {
                    let at = local_time(wait["due_at"].as_i64().unwrap_or(0));
                    item(id, "timer", format!("{at}. {note}"), created_at)
                }
                "command" => {
                    let command = wait["command"].as_str().unwrap_or_default();
                    item(
                        id,
                        "command_ended",
                        format!("{command}. {note}"),
                        created_at,
                    )
                }
                _ => item(id, "chat_finished", note.to_owned(), created_at),
            })
        })
        .collect();
    let round = &state["loop"];
    if round["state"] == "running" {
        let prompt = round["prompt"].as_str().unwrap_or_default();
        let facts = match round["next_at"].as_i64() {
            Some(at) => format!("Next at {}. {prompt}", local_time(at)),
            None => prompt.to_owned(),
        };
        waits.push(item(LOOP_ID, "loop", facts, now_secs()));
    }
    waits
}

async fn cancel_chat_wait(conversation_id: &str, id: &str) -> Result<(), String> {
    let ask = if id == LOOP_ID {
        json!({ "ask": "loop_stop", "conversation": conversation_id })
    } else {
        json!({ "ask": "wake_cancel", "conversation": conversation_id, "id": id })
    };
    ask_chats(ask).await.map(drop)
}

async fn read_running_workflows(conversation_id: &str) -> Vec<BackgroundWorkflowItem> {
    let Ok(hub) = crate::host::current() else {
        return Vec::new();
    };
    let ask = json!({
        "action": "runs",
        "status": "running",
        "limit": 50,
    })
    .to_string();
    let Ok(Reply::Json(raw)) = hub.request(ClientMessage::Workflows { ask }).await else {
        return Vec::new();
    };
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    rows.into_iter()
        .filter_map(|row| {
            let conv = row["conversation"].as_str().unwrap_or("");
            if conv != conversation_id {
                return None;
            }
            let id = row["id"].as_str()?.to_owned();
            Some(BackgroundWorkflowItem {
                id,
                workflow_id: row["workflowId"].as_str().unwrap_or_default().to_owned(),
                workflow_name: row["workflowName"]
                    .as_str()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or("Workflow")
                    .to_owned(),
                trigger: row["trigger"].as_str().unwrap_or("manual").to_owned(),
                status: row["status"].as_str().unwrap_or("running").to_owned(),
                started_at_ms: row["startedAt"].as_i64().unwrap_or(0),
            })
        })
        .collect()
}

async fn cancel_workflow_run(run_id: &str) -> Result<(), String> {
    let hub = crate::host::current()?;
    let ask = json!({
        "action": "cancel",
        "run": run_id,
    })
    .to_string();
    match hub
        .request(ClientMessage::Workflows { ask })
        .await
        .map_err(crate::host::failed)?
    {
        Reply::Json(_) | Reply::Done => Ok(()),
        other => Err(format!(
            "Unexpected host reply cancelling workflow: {other:?}"
        )),
    }
}

fn push_tracked_task(
    task: TrackedBackgroundTask,
    stoppable_engine: bool,
    commands: &mut Vec<BackgroundCommandItem>,
    subagents: &mut Vec<BackgroundSubagentItem>,
) {
    let is_running = task.status == "running";
    if task.kind == "subagent" {
        subagents.push(BackgroundSubagentItem {
            id: task.id,
            tool_use_id: task.tool_use_id,
            label: task.label,
            status: task.status,
            output_tail: task.output_tail,
            started_at_ms: task.started_at_ms,
            ended_at_ms: task.ended_at_ms,
            agent_type: task.agent_type,
            child_session_id: task.child_session_id,
            stoppable: is_running && stoppable_engine,
        });
    } else {
        commands.push(BackgroundCommandItem {
            id: task.id,
            tool_use_id: task.tool_use_id,
            kind: if task.kind == "monitor" {
                "monitor".into()
            } else {
                "command".into()
            },
            label: task.label,
            command: task.command,
            cwd: None,
            pid: task.pid,
            status: task.status,
            output_tail: task.output_tail,
            started_at_ms: task.started_at_ms,
            ended_at_ms: task.ended_at_ms,
            stoppable: is_running && stoppable_engine,
            managed: false,
            notify_on_output: false,
            notify_on_exit: false,
        });
    }
}

fn map_scheduled_job(job: TrackedScheduledJob) -> BackgroundScheduledJobItem {
    BackgroundScheduledJobItem {
        id: job.id,
        cron: job.cron,
        prompt: job.prompt,
        description: job.description,
        recurring: job.recurring,
        timezone: job.timezone,
        created_at_ms: job.created_at_ms,
        next_run_at_ms: job.next_run_at_ms,
        status: job.status,
    }
}

#[tauri::command]
pub async fn background_work_list(
    webview: Webview,
    _state: State<'_, MistyRuntime>,
    conversation_id: String,
) -> Result<BackgroundWorkSnapshot, String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;

    let sessions = find_live_sessions(&account, &conversation_id).await;
    let mut snapshot = BackgroundWorkSnapshot {
        conversation_id: conversation_id.clone(),
        engine: sessions.first().map(|s| s.engine.clone()),
        live_session: !sessions.is_empty(),
        ..BackgroundWorkSnapshot::default()
    };

    for info in &sessions {
        let stoppable_engine = info.engine == "claude" || info.engine == "codex";
        if let Ok(value) = engine_call(&info.session, Call::BackgroundSnapshot).await {
            if let Ok(hosted) = serde_json::from_value::<HostedBackgroundSnapshot>(value) {
                for task in hosted.tasks {
                    push_tracked_task(
                        task,
                        stoppable_engine,
                        &mut snapshot.commands,
                        &mut snapshot.subagents,
                    );
                }
                for job in hosted.scheduled_jobs {
                    snapshot.scheduled_jobs.push(map_scheduled_job(job));
                }
                for (sub_id, entry) in hosted.subagent_sessions {
                    if !entry.session_id.is_empty() {
                        snapshot.subagent_sessions.insert(sub_id, entry.session_id);
                    }
                }
            }
        }
    }

    let wakes_account = account.clone();
    let wakes_conv = conversation_id.clone();
    snapshot.wakes =
        tokio::task::spawn_blocking(move || read_active_wakes(&wakes_account, &wakes_conv))
            .await
            .unwrap_or_default();
    snapshot
        .wakes
        .extend(read_chat_waits(&conversation_id).await);
    snapshot.workflows = read_running_workflows(&conversation_id).await;

    snapshot
        .commands
        .retain(|cmd| !managed_commands::is_dismissed(&account, &conversation_id, &cmd.id));
    for cmd in &mut snapshot.commands {
        let (on_out, on_exit) =
            managed_commands::notify_prefs_for(&account, &conversation_id, &cmd.id);
        cmd.notify_on_output = on_out;
        cmd.notify_on_exit = on_exit;
    }
    let managed = managed_commands::list_for_conversation(&account, &conversation_id);
    for item in managed {
        if !snapshot
            .commands
            .iter()
            .any(|existing| existing.id == item.id)
        {
            snapshot.commands.push(item);
        }
    }

    Ok(snapshot)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn background_command_start(
    app: AppHandle,
    webview: Webview,
    conversation_id: String,
    folder: String,
    command: String,
    label: Option<String>,
    monitor: Option<bool>,
    notify_on_output: Option<bool>,
    notify_on_exit: Option<bool>,
) -> Result<BackgroundCommandItem, String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;
    let linked = crate::project::linked_path(webview.app_handle(), &account, &folder).await?;
    managed_commands::start_managed(
        app,
        account,
        conversation_id,
        linked.to_string_lossy().into_owned(),
        command,
        label,
        monitor.unwrap_or(false),
        notify_on_output.unwrap_or(false),
        notify_on_exit.unwrap_or(true),
        None,
    )
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn background_command_action(
    app: AppHandle,
    webview: Webview,
    conversation_id: String,
    id: String,
    action: String,
    folder: Option<String>,
    command: Option<String>,
    label: Option<String>,
    notify_on_output: Option<bool>,
    notify_on_exit: Option<bool>,
) -> Result<Option<BackgroundCommandItem>, String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err("Missing command ID.".into());
    }
    match action.as_str() {
        "stop" => {
            let _ = managed_commands::stop_managed(&account, &conversation_id, trimmed)?;
            Ok(None)
        }
        "delete" => {
            managed_commands::delete_command(&account, &conversation_id, trimmed)?;
            Ok(None)
        }
        "update_notify" => {
            managed_commands::update_notify(
                &account,
                &conversation_id,
                trimmed,
                notify_on_output,
                notify_on_exit,
            )?;
            Ok(None)
        }
        "restart" => {
            if let Some(meta) =
                managed_commands::get_managed_meta(&account, &conversation_id, trimmed)?
            {
                let linked =
                    crate::project::linked_path(webview.app_handle(), &account, &meta.cwd).await?;
                let restarted = managed_commands::start_managed(
                    app,
                    account,
                    conversation_id,
                    linked.to_string_lossy().into_owned(),
                    meta.command,
                    Some(meta.label),
                    meta.kind == "monitor",
                    notify_on_output.unwrap_or(meta.notify_on_output),
                    notify_on_exit.unwrap_or(meta.notify_on_exit),
                    Some(meta.id),
                )?;
                return Ok(Some(restarted));
            }
            let cmd_text = command
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("No command string available to restart.")?
                .to_owned();
            let dir = folder
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("No working folder available to restart this command.")?
                .to_owned();
            let linked = crate::project::linked_path(webview.app_handle(), &account, &dir).await?;
            let restarted = managed_commands::start_managed(
                app,
                account,
                conversation_id,
                linked.to_string_lossy().into_owned(),
                cmd_text,
                label,
                false,
                notify_on_output.unwrap_or(false),
                notify_on_exit.unwrap_or(true),
                None,
            )?;
            Ok(Some(restarted))
        }
        other => Err(format!("Unsupported managed command action: {other}")),
    }
}

#[tauri::command]
pub async fn background_work_stop(
    webview: Webview,
    _state: State<'_, MistyRuntime>,
    conversation_id: String,
    kind: String,
    id: String,
) -> Result<(), String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;
    let trimmed_id = id.trim().to_owned();
    if trimmed_id.is_empty() {
        return Err("Missing background item ID.".into());
    }

    match kind.as_str() {
        "wake" if trimmed_id == LOOP_ID || trimmed_id.starts_with("wait_") => {
            cancel_chat_wait(&conversation_id, &trimmed_id).await
        }
        "wake" => {
            let acct = account.clone();
            let conv = conversation_id.clone();
            let wake_id = trimmed_id.clone();
            tokio::task::spawn_blocking(move || cancel_wake_in_db(&acct, &conv, Some(&wake_id)))
                .await
                .map_err(|error| error.to_string())??;
            Ok(())
        }
        "workflow" => cancel_workflow_run(&trimmed_id).await,
        "scheduled_job" => {
            let sessions = find_live_sessions(&account, &conversation_id).await;
            let Some(info) = sessions.first() else {
                return Err("No live session is running for this chat.".into());
            };
            engine_call(&info.session, Call::CancelScheduledJob { id: trimmed_id }).await?;
            Ok(())
        }
        "command" | "monitor" | "subagent" | "task" => {
            if managed_commands::stop_managed(&account, &conversation_id, &trimmed_id)? {
                return Ok(());
            }
            let sessions = find_live_sessions(&account, &conversation_id).await;
            if sessions.is_empty() {
                return Err("No live session is running for this chat.".into());
            }
            let mut last_error = None;
            for info in &sessions {
                match engine_call(
                    &info.session,
                    Call::StopBackground {
                        id: trimmed_id.clone(),
                        kind: Some(kind.clone()),
                    },
                )
                .await
                {
                    Ok(_) => return Ok(()),
                    Err(error) => last_error = Some(error),
                }
            }
            Err(last_error.unwrap_or_else(|| "Couldn't stop that background task.".into()))
        }
        other => Err(format!("Unsupported background work kind: {other}")),
    }
}

#[tauri::command]
pub async fn background_work_stop_all(
    webview: Webview,
    _state: State<'_, MistyRuntime>,
    conversation_id: String,
) -> Result<StopAllBackgroundResult, String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;

    let mut result = StopAllBackgroundResult::default();
    let sessions = find_live_sessions(&account, &conversation_id).await;

    for info in &sessions {
        if let Ok(value) = engine_call(&info.session, Call::BackgroundSnapshot).await {
            if let Ok(hosted) = serde_json::from_value::<HostedBackgroundSnapshot>(value) {
                for task in &hosted.tasks {
                    if task.status == "running" {
                        if task.kind == "subagent" {
                            result.stopped_subagents += 1;
                        } else {
                            result.stopped_commands += 1;
                        }
                    }
                }
                for job in &hosted.scheduled_jobs {
                    if job.status == "active" {
                        let _ = engine_call(
                            &info.session,
                            Call::CancelScheduledJob { id: job.id.clone() },
                        )
                        .await;
                        result.cancelled_jobs += 1;
                    }
                }
            }
        }
        let _ = engine_call(&info.session, Call::StopAllBackground).await;
    }

    {
        let acct = account.clone();
        let conv = conversation_id.clone();
        result.cancelled_wakes =
            tokio::task::spawn_blocking(move || cancel_wake_in_db(&acct, &conv, None))
                .await
                .map_err(|error| error.to_string())??;
    }

    for wait in read_chat_waits(&conversation_id).await {
        if cancel_chat_wait(&conversation_id, &wait.id).await.is_ok() {
            result.cancelled_wakes += 1;
        }
    }

    let running_workflows = read_running_workflows(&conversation_id).await;
    for wf in running_workflows {
        if cancel_workflow_run(&wf.id).await.is_ok() {
            result.stopped_workflows += 1;
        }
    }

    result.stopped_commands +=
        managed_commands::stop_all_for_conversation(&account, &conversation_id);

    result.total_stopped = result.stopped_commands
        + result.stopped_subagents
        + result.cancelled_jobs
        + result.cancelled_wakes
        + result.stopped_workflows;

    Ok(result)
}

fn is_remote_folder(folder: &str) -> bool {
    folder.starts_with("device:") || folder.starts_with("ssh:")
}

#[tauri::command]
pub async fn subagent_continue_prepare(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    request: SubagentContinueRequest,
) -> Result<SubagentContinueResult, String> {
    let account = thread_turns::window_account(&webview)?;
    let owner = account.clone();
    let _ = super::chat_folder::folder_name(&request.source_conversation_id)?;
    let _ = super::chat_folder::folder_name(&request.target_conversation_id)?;
    if request.source_conversation_id == request.target_conversation_id {
        return Err("A continued subagent chat must have its own ID.".into());
    }

    let engine = request.engine.trim().to_owned();
    if engine != "claude" && engine != "codex" {
        return Ok(SubagentContinueResult {
            mode: "fallback",
            native_session_id: None,
            note: Some(
                "Only Claude and Codex subagents support native session continuation.".into(),
            ),
        });
    }

    if is_remote_folder(&request.folder) {
        return Ok(SubagentContinueResult {
            mode: "fallback",
            native_session_id: None,
            note: Some(
                "Continuing subagent from its captured transcript on remote folders.".into(),
            ),
        });
    }

    let db = state.environment.store();
    {
        let db_clone = db.clone();
        let target_conv = request.target_conversation_id.clone();
        let _ = tokio::task::spawn_blocking(move || {
            thread_turns::clear_pending_resume(&db_clone, &target_conv);
        })
        .await;
    }

    if !request.folder.is_empty() {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let folder = request.folder.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let path = Path::new(&folder);
            if !path.is_absolute()
                || !store::is_linked(&db_clone, &account_clone, path).unwrap_or(false)
            {
                return Err("Only linked folders can be used to continue a subagent.".into());
            }
            Ok(())
        })
        .await
        .map_err(|error| error.to_string())??;
    }

    let mut captured_session = request
        .subagent_session_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned);

    if captured_session.is_none() && !request.subagent_id.trim().is_empty() {
        let sessions = find_live_sessions(&account, &request.source_conversation_id).await;
        for info in sessions.into_iter().filter(|info| info.engine == engine) {
            if let Ok(value) = engine_call(
                &info.session,
                Call::SubagentSession {
                    subagent_id: request.subagent_id.clone(),
                },
            )
            .await
            {
                if let Ok(Some(found)) =
                    serde_json::from_value::<Option<TrackedSubagentSession>>(value)
                {
                    if !found.session_id.trim().is_empty() {
                        captured_session = Some(found.session_id);
                        break;
                    }
                }
            }
        }
    }

    let Some(child_session_id) = captured_session else {
        return Ok(SubagentContinueResult {
            mode: "fallback",
            native_session_id: None,
            note: None,
        });
    };

    let pending = PendingNativeResume {
        account: account.clone(),
        engine,
        folder: request.folder.clone(),
        session: NativeSession {
            session_id: child_session_id.clone(),
            last_turn: None,
            last_message: None,
            fork: true,
        },
        rollback_before_turn: None,
    };

    {
        let db_clone = db.clone();
        let target_conv = request.target_conversation_id.clone();
        tokio::task::spawn_blocking(move || {
            thread_turns::write_pending_resume(&db_clone, &target_conv, &pending)
        })
        .await
        .map_err(|error| error.to_string())??;
    }

    if thread_turns::window_account(&webview)? != owner {
        return Err("This thread isn't yours.".into());
    }

    Ok(SubagentContinueResult {
        mode: "subagent_native_fork",
        native_session_id: Some(child_session_id),
        note: None,
    })
}
