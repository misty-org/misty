//! Durable idempotent `task_execution_queue` backed by `misty.db` `EventSink`.
//!
//! Guarantees:
//! - Never conflates thread/terminal creation with execution start (`queued` -> `claimed`
//!   -> `session_bound` -> `invoked` -> `running`).
//! - Deduplicates repeated dispatches via `idempotency_key` + `command_receipts`.
//! - Supports multiple concurrent agents on the same task & checkout.

use rusqlite::params;
use serde::{Deserialize, Serialize};
use storage::event_sink::{self, NewDomainEvent, NewOutboxEffect};
use storage::store::Store;
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TaskExecutionRecord {
    pub execution_id: String,
    pub account: String,
    pub space_id: String,
    pub task_id: String,
    #[serde(default)]
    pub session_id: Option<String>,
    pub workspace_id: String,
    pub checkout_id: String,
    pub target_device_id: String,
    pub mode: String,
    #[serde(default = "default_policy")]
    pub completion_policy: String,
    #[serde(default = "default_queued")]
    pub state: String,
    pub idempotency_key: String,
    #[serde(default)]
    pub progress_summary: String,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

fn default_policy() -> String {
    "human_review".into()
}

fn default_queued() -> String {
    "queued".into()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_valid_state(s: &str) -> bool {
    matches!(
        s,
        "queued"
            | "claimed"
            | "session_bound"
            | "invoked"
            | "running"
            | "needs_you"
            | "pending_review"
            | "completed"
            | "failed"
            | "canceled"
    )
}

pub fn enqueue_task_execution(
    store: &Store,
    account: &str,
    command_id: &str,
    mut rec: TaskExecutionRecord,
) -> Result<TaskExecutionRecord, String> {
    if rec.execution_id.trim().is_empty()
        || rec.task_id.trim().is_empty()
        || rec.idempotency_key.trim().is_empty()
    {
        return Err("execution_id, task_id, and idempotency_key are required.".into());
    }
    // Always start in `queued` — never conflate enqueue/thread creation with `running`.
    rec.state = "queued".into();
    if rec.completion_policy != "auto_complete" {
        rec.completion_policy = "human_review".into();
    }
    let ts = now_ms();
    rec.account = account.to_owned();
    rec.created_at = ts;
    rec.updated_at = ts;

    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let payload = serde_json::to_string(&rec).map_err(|e| e.to_string())?;
    let ev = NewDomainEvent {
        aggregate_kind: "task_execution".into(),
        aggregate_id: rec.execution_id.clone(),
        event_kind: "TaskExecutionQueued".into(),
        payload_json: payload.clone(),
    };
    let eff = NewOutboxEffect {
        effect_kind: "publish_sanitized_task_execution".into(),
        payload_json: payload.clone(),
    };

    event_sink::commit(&mut conn, command_id, account, &[ev], &[eff], &payload, |tx, _| {
        tx.execute(
            "INSERT INTO task_execution_queue (
                execution_id, account, space_id, task_id, session_id, workspace_id,
                checkout_id, target_device_id, mode, completion_policy, state,
                idempotency_key, progress_summary, last_error, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'queued', ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(idempotency_key) DO NOTHING",
            params![
                rec.execution_id,
                account,
                rec.space_id,
                rec.task_id,
                rec.session_id,
                rec.workspace_id,
                rec.checkout_id,
                rec.target_device_id,
                rec.mode,
                rec.completion_policy,
                rec.idempotency_key,
                rec.progress_summary,
                rec.last_error,
                ts,
                ts,
            ],
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;

    Ok(rec)
}

pub fn transition_task_execution(
    store: &Store,
    account: &str,
    command_id: &str,
    execution_id: &str,
    next_state: &str,
    session_id: Option<&str>,
    progress_summary: Option<&str>,
    last_error: Option<&str>,
) -> Result<i64, String> {
    if !is_valid_state(next_state) {
        return Err(format!("Invalid task execution state `{next_state}`."));
    }
    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let ts = now_ms();
    let payload = serde_json::json!({
        "executionId": execution_id,
        "state": next_state,
        "sessionId": session_id,
        "progressSummary": progress_summary,
        "lastError": last_error,
    })
    .to_string();
    let ev = NewDomainEvent {
        aggregate_kind: "task_execution".into(),
        aggregate_id: execution_id.to_owned(),
        event_kind: "TaskExecutionTransitioned".into(),
        payload_json: payload.clone(),
    };
    let eff = NewOutboxEffect {
        effect_kind: "publish_sanitized_task_execution".into(),
        payload_json: payload,
    };

    let receipt = event_sink::commit(&mut conn, command_id, account, &[ev], &[eff], "{}", |tx, _| {
        tx.execute(
            "UPDATE task_execution_queue
             SET state = ?2,
                 session_id = COALESCE(?3, session_id),
                 progress_summary = COALESCE(?4, progress_summary),
                 last_error = COALESCE(?5, last_error),
                 updated_at = ?6
             WHERE execution_id = ?1 AND account = ?7",
            params![
                execution_id,
                next_state,
                session_id,
                progress_summary,
                last_error,
                ts,
                account,
            ],
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(receipt.result_seq)
}

pub fn list_task_executions(
    store: &Store,
    account: &str,
    space_id: Option<&str>,
    task_id: Option<&str>,
) -> Result<Vec<TaskExecutionRecord>, String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT execution_id, account, space_id, task_id, session_id, workspace_id,
                    checkout_id, target_device_id, mode, completion_policy, state,
                    idempotency_key, progress_summary, last_error, created_at, updated_at
             FROM task_execution_queue
             WHERE account = ?1
               AND (?2 IS NULL OR space_id = ?2)
               AND (?3 IS NULL OR task_id = ?3)
             ORDER BY updated_at DESC
             LIMIT 100",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![account, space_id, task_id], |row| {
            Ok(TaskExecutionRecord {
                execution_id: row.get(0)?,
                account: row.get(1)?,
                space_id: row.get(2)?,
                task_id: row.get(3)?,
                session_id: row.get(4)?,
                workspace_id: row.get(5)?,
                checkout_id: row.get(6)?,
                target_device_id: row.get(7)?,
                mode: row.get(8)?,
                completion_policy: row.get(9)?,
                state: row.get(10)?,
                idempotency_key: row.get(11)?,
                progress_summary: row.get(12)?,
                last_error: row.get(13)?,
                created_at: row.get(14)?,
                updated_at: row.get(15)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn task_exec_enqueue(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    command_id: String,
    record: TaskExecutionRecord,
) -> Result<TaskExecutionRecord, String> {
    person_window(&webview)?;
    enqueue_task_execution(&state.environment.store(), &account, &command_id, record)
}

#[tauri::command]
pub fn task_exec_transition(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    command_id: String,
    execution_id: String,
    next_state: String,
    session_id: Option<String>,
    progress_summary: Option<String>,
    last_error: Option<String>,
) -> Result<i64, String> {
    person_window(&webview)?;
    transition_task_execution(
        &state.environment.store(),
        &account,
        &command_id,
        &execution_id,
        &next_state,
        session_id.as_deref(),
        progress_summary.as_deref(),
        last_error.as_deref(),
    )
}

#[tauri::command]
pub fn task_exec_list(
    state: State<'_, MistyRuntime>,
    account: String,
    space_id: Option<String>,
    task_id: Option<String>,
) -> Result<Vec<TaskExecutionRecord>, String> {
    list_task_executions(
        &state.environment.store(),
        &account,
        space_id.as_deref(),
        task_id.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_multiple_concurrent_agents_per_task_and_deduplicates_idempotency_key() {
        let dir = std::env::temp_dir().join(format!("misty-taskq-{}", uuid::Uuid::new_v4()));
        let store = Store::at(dir.join("misty.db"));

        let base = TaskExecutionRecord {
            execution_id: "exec_1".into(),
            account: "acc_1".into(),
            space_id: "sp_1".into(),
            task_id: "task_42".into(),
            session_id: Some("sess_1".into()),
            workspace_id: "local-1".into(),
            checkout_id: "feat-auth".into(),
            target_device_id: "local".into(),
            mode: "run_in_work".into(),
            completion_policy: "human_review".into(),
            state: "running".into(), // Must be forced back to `queued` on enqueue
            idempotency_key: "idem_1".into(),
            progress_summary: "Queued".into(),
            last_error: None,
            created_at: 0,
            updated_at: 0,
        };
        let saved = enqueue_task_execution(&store, "acc_1", "cmd_1", base.clone()).unwrap();
        assert_eq!(saved.state, "queued");

        // Duplicate idempotency key does not create a second row
        enqueue_task_execution(&store, "acc_1", "cmd_1_dup", base).unwrap();

        // Second concurrent agent on the SAME task and SAME checkout succeeds
        enqueue_task_execution(
            &store,
            "acc_1",
            "cmd_2",
            TaskExecutionRecord {
                execution_id: "exec_2".into(),
                account: "acc_1".into(),
                space_id: "sp_1".into(),
                task_id: "task_42".into(),
                session_id: Some("sess_2".into()),
                workspace_id: "local-1".into(),
                checkout_id: "feat-auth".into(),
                target_device_id: "device:studio".into(),
                mode: "assign_agent".into(),
                completion_policy: "human_review".into(),
                state: "queued".into(),
                idempotency_key: "idem_2".into(),
                progress_summary: "Queued".into(),
                last_error: None,
                created_at: 0,
                updated_at: 0,
            },
        )
        .unwrap();

        transition_task_execution(
            &store,
            "acc_1",
            "cmd_tr1",
            "exec_1",
            "running",
            None,
            Some("Running unit tests"),
            None,
        )
        .unwrap();

        let listed = list_task_executions(&store, "acc_1", Some("sp_1"), Some("task_42")).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().any(|r| r.execution_id == "exec_1" && r.state == "running"));
        assert!(listed.iter().any(|r| r.execution_id == "exec_2" && r.state == "queued"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
