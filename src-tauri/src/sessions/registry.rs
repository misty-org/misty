//! Authoritative SQLite-backed `SessionRegistry` using T3-style `EventSink`.
//!
//! Replaces volatile `sessionStorage` workspace session associations with durable
//! event-sourced projections in `misty.db`.

use rusqlite::params;
use serde::{Deserialize, Serialize};
use storage::event_sink::{self, NewDomainEvent, StoredDomainEvent};
use storage::store::Store;
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeBindingRecord {
    pub binding_id: String,
    pub session_id: String,
    pub device_id: String,
    pub kind: String,
    #[serde(default)]
    pub native_session_id: Option<String>,
    #[serde(default)]
    pub pty_id: Option<String>,
    #[serde(default = "default_true")]
    pub alive: bool,
    #[serde(default)]
    pub updated_at: i64,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionRecord {
    pub session_id: String,
    pub account: String,
    pub workspace_id: String,
    pub checkout_id: String,
    pub active_device_id: String,
    #[serde(default = "default_epoch")]
    pub owner_lease_epoch: i64,
    pub agent_name: String,
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_idle")]
    pub status: String,
    #[serde(default)]
    pub status_detail: String,
    #[serde(default)]
    pub linked_task_id: Option<String>,
    #[serde(default)]
    pub linked_space_id: Option<String>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_activity_at: i64,
    #[serde(default)]
    pub bindings: Vec<RuntimeBindingRecord>,
}

fn default_epoch() -> i64 {
    1
}

fn default_idle() -> String {
    "idle".into()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn normalize_status(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "needs_you" | "needs-you" | "needs_input" | "blocked" | "approval" | "error" => "needs_you",
        "working" | "running" | "queued" | "starting" | "compacting" | "handing_off" => "working",
        _ => "idle",
    }
}

pub fn list_sessions(store: &Store, account: &str) -> Result<Vec<AgentSessionRecord>, String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT session_id, account, workspace_id, checkout_id, active_device_id,
                    owner_lease_epoch, agent_name, provider, model, status, status_detail,
                    linked_task_id, linked_space_id, archived, created_at, last_activity_at
             FROM agent_sessions
             WHERE account = ?1 AND archived = 0
             ORDER BY last_activity_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![account], |row| {
            Ok(AgentSessionRecord {
                session_id: row.get(0)?,
                account: row.get(1)?,
                workspace_id: row.get(2)?,
                checkout_id: row.get(3)?,
                active_device_id: row.get(4)?,
                owner_lease_epoch: row.get(5)?,
                agent_name: row.get(6)?,
                provider: row.get(7)?,
                model: row.get(8)?,
                status: row.get(9)?,
                status_detail: row.get(10)?,
                linked_task_id: row.get(11)?,
                linked_space_id: row.get(12)?,
                archived: row.get::<_, i64>(13)? != 0,
                created_at: row.get(14)?,
                last_activity_at: row.get(15)?,
                bindings: Vec::new(),
            })
        })
        .map_err(|e| e.to_string())?;

    let mut sessions: Vec<AgentSessionRecord> = rows.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    let mut b_stmt = conn
        .prepare(
            "SELECT binding_id, session_id, device_id, kind, native_session_id, pty_id, alive, updated_at
             FROM runtime_bindings
             WHERE session_id = ?1",
        )
        .map_err(|e| e.to_string())?;
    for sess in &mut sessions {
        let bindings = b_stmt
            .query_map(params![&sess.session_id], |row| {
                Ok(RuntimeBindingRecord {
                    binding_id: row.get(0)?,
                    session_id: row.get(1)?,
                    device_id: row.get(2)?,
                    kind: row.get(3)?,
                    native_session_id: row.get(4)?,
                    pty_id: row.get(5)?,
                    alive: row.get::<_, i64>(6)? != 0,
                    updated_at: row.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        sess.bindings = bindings;
    }
    Ok(sessions)
}

pub fn upsert_session(
    store: &Store,
    account: &str,
    command_id: &str,
    session: &AgentSessionRecord,
) -> Result<i64, String> {
    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let ts = now_ms();
    let status = normalize_status(&session.status);
    let payload = serde_json::to_string(session).map_err(|e| e.to_string())?;
    let ev = NewDomainEvent {
        aggregate_kind: "session".into(),
        aggregate_id: session.session_id.clone(),
        event_kind: "SessionUpserted".into(),
        payload_json: payload,
    };
    let receipt = event_sink::commit(&mut conn, command_id, account, &[ev], &[], "{}", |tx, _| {
        tx.execute(
            "INSERT INTO agent_sessions (
                session_id, account, workspace_id, checkout_id, active_device_id,
                owner_lease_epoch, agent_name, provider, model, status, status_detail,
                linked_task_id, linked_space_id, archived, created_at, last_activity_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(session_id) DO UPDATE SET
                workspace_id = excluded.workspace_id,
                checkout_id = excluded.checkout_id,
                active_device_id = excluded.active_device_id,
                owner_lease_epoch = MAX(agent_sessions.owner_lease_epoch, excluded.owner_lease_epoch),
                agent_name = excluded.agent_name,
                provider = excluded.provider,
                model = excluded.model,
                status = excluded.status,
                status_detail = excluded.status_detail,
                linked_task_id = excluded.linked_task_id,
                linked_space_id = excluded.linked_space_id,
                archived = excluded.archived,
                last_activity_at = excluded.last_activity_at",
            params![
                session.session_id,
                account,
                session.workspace_id,
                session.checkout_id,
                session.active_device_id,
                session.owner_lease_epoch.max(1),
                session.agent_name,
                session.provider,
                session.model,
                status,
                session.status_detail,
                session.linked_task_id,
                session.linked_space_id,
                if session.archived { 1 } else { 0 },
                if session.created_at > 0 { session.created_at } else { ts },
                ts,
            ],
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(receipt.result_seq)
}

pub fn bind_runtime(
    store: &Store,
    account: &str,
    command_id: &str,
    binding: &RuntimeBindingRecord,
) -> Result<i64, String> {
    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let ts = now_ms();
    let payload = serde_json::to_string(binding).map_err(|e| e.to_string())?;
    let ev = NewDomainEvent {
        aggregate_kind: "session".into(),
        aggregate_id: binding.session_id.clone(),
        event_kind: "RuntimeBound".into(),
        payload_json: payload,
    };
    let receipt = event_sink::commit(&mut conn, command_id, account, &[ev], &[], "{}", |tx, _| {
        tx.execute(
            "INSERT INTO runtime_bindings (binding_id, session_id, device_id, kind, native_session_id, pty_id, alive, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(binding_id) DO UPDATE SET
                device_id = excluded.device_id,
                kind = excluded.kind,
                native_session_id = excluded.native_session_id,
                pty_id = excluded.pty_id,
                alive = excluded.alive,
                updated_at = excluded.updated_at",
            params![
                binding.binding_id,
                binding.session_id,
                binding.device_id,
                binding.kind,
                binding.native_session_id,
                binding.pty_id,
                if binding.alive { 1 } else { 0 },
                ts,
            ],
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(receipt.result_seq)
}

pub fn update_status(
    store: &Store,
    account: &str,
    command_id: &str,
    session_id: &str,
    status: &str,
    status_detail: &str,
) -> Result<i64, String> {
    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let ts = now_ms();
    let norm = normalize_status(status);
    let ev = NewDomainEvent {
        aggregate_kind: "session".into(),
        aggregate_id: session_id.to_owned(),
        event_kind: "SessionStatusChanged".into(),
        payload_json: serde_json::json!({ "status": norm, "statusDetail": status_detail }).to_string(),
    };
    let receipt = event_sink::commit(&mut conn, command_id, account, &[ev], &[], "{}", |tx, _| {
        tx.execute(
            "UPDATE agent_sessions SET status = ?2, status_detail = ?3, last_activity_at = ?4
             WHERE session_id = ?1 AND account = ?5",
            params![session_id, norm, status_detail, ts, account],
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(receipt.result_seq)
}

pub fn switch_device(
    store: &Store,
    account: &str,
    command_id: &str,
    session_id: &str,
    target_device_id: &str,
    expected_epoch: i64,
) -> Result<i64, String> {
    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let ts = now_ms();
    let ev = NewDomainEvent {
        aggregate_kind: "session".into(),
        aggregate_id: session_id.to_owned(),
        event_kind: "SessionDeviceSwitched".into(),
        payload_json: serde_json::json!({
            "targetDeviceId": target_device_id,
            "expectedEpoch": expected_epoch,
            "nextEpoch": expected_epoch + 1,
        })
        .to_string(),
    };
    let receipt = event_sink::commit(&mut conn, command_id, account, &[ev], &[], "{}", |tx, _| {
        let updated = tx.execute(
            "UPDATE agent_sessions
             SET active_device_id = ?2, owner_lease_epoch = owner_lease_epoch + 1, last_activity_at = ?3
             WHERE session_id = ?1 AND account = ?4 AND owner_lease_epoch = ?5",
            params![session_id, target_device_id, ts, account, expected_epoch],
        )?;
        if updated == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    })
    .map_err(|e| format!("Device switch lease conflict or missing session: {e}"))?;
    Ok(receipt.result_seq)
}

pub fn archive_session(
    store: &Store,
    account: &str,
    command_id: &str,
    session_id: &str,
) -> Result<i64, String> {
    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let ts = now_ms();
    let ev = NewDomainEvent {
        aggregate_kind: "session".into(),
        aggregate_id: session_id.to_owned(),
        event_kind: "SessionArchived".into(),
        payload_json: "{}".into(),
    };
    let receipt = event_sink::commit(&mut conn, command_id, account, &[ev], &[], "{}", |tx, _| {
        tx.execute(
            "UPDATE agent_sessions SET archived = 1, last_activity_at = ?2 WHERE session_id = ?1 AND account = ?3",
            params![session_id, ts, account],
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(receipt.result_seq)
}

#[tauri::command]
pub fn sessions_list(state: State<'_, MistyRuntime>, account: String) -> Result<Vec<AgentSessionRecord>, String> {
    list_sessions(&state.environment.store(), &account)
}

#[tauri::command]
pub fn sessions_upsert(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    command_id: String,
    session: AgentSessionRecord,
) -> Result<i64, String> {
    person_window(&webview)?;
    upsert_session(&state.environment.store(), &account, &command_id, &session)
}

#[tauri::command]
pub fn sessions_bind_runtime(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    command_id: String,
    binding: RuntimeBindingRecord,
) -> Result<i64, String> {
    person_window(&webview)?;
    bind_runtime(&state.environment.store(), &account, &command_id, &binding)
}

#[tauri::command]
pub fn sessions_update_status(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    command_id: String,
    session_id: String,
    status: String,
    status_detail: String,
) -> Result<i64, String> {
    person_window(&webview)?;
    update_status(
        &state.environment.store(),
        &account,
        &command_id,
        &session_id,
        &status,
        &status_detail,
    )
}

#[tauri::command]
pub fn sessions_switch_device(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    command_id: String,
    session_id: String,
    target_device_id: String,
    expected_epoch: i64,
) -> Result<i64, String> {
    person_window(&webview)?;
    switch_device(
        &state.environment.store(),
        &account,
        &command_id,
        &session_id,
        &target_device_id,
        expected_epoch,
    )
}

#[tauri::command]
pub fn sessions_archive(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    command_id: String,
    session_id: String,
) -> Result<i64, String> {
    person_window(&webview)?;
    archive_session(&state.environment.store(), &account, &command_id, &session_id)
}

#[tauri::command]
pub fn sessions_events_since(
    state: State<'_, MistyRuntime>,
    account: String,
    since_seq: i64,
    limit: Option<i64>,
) -> Result<Vec<StoredDomainEvent>, String> {
    let conn = state.environment.store().connect().map_err(|e| e.to_string())?;
    event_sink::events_since(&conn, &account, since_seq, limit.unwrap_or(200))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_sessions_bindings_and_enforces_lease_epoch_on_device_switch() {
        let dir = std::env::temp_dir().join(format!("misty-sessions-{}", uuid::Uuid::new_v4()));
        let store = Store::at(dir.join("misty.db"));
        let sess = AgentSessionRecord {
            session_id: "sess_1".into(),
            account: "acc_1".into(),
            workspace_id: "local-1".into(),
            checkout_id: "main".into(),
            active_device_id: "local".into(),
            owner_lease_epoch: 1,
            agent_name: "Claude".into(),
            provider: "claude".into(),
            model: "claude-opus-4-6".into(),
            status: "working".into(),
            status_detail: "Editing".into(),
            linked_task_id: None,
            linked_space_id: None,
            archived: false,
            created_at: 100,
            last_activity_at: 100,
            bindings: vec![],
        };
        upsert_session(&store, "acc_1", "cmd_u1", &sess).unwrap();
        bind_runtime(
            &store,
            "acc_1",
            "cmd_b1",
            &RuntimeBindingRecord {
                binding_id: "mode-terminal-agent-1".into(),
                session_id: "sess_1".into(),
                device_id: "local".into(),
                kind: "herdr_pty".into(),
                native_session_id: None,
                pty_id: Some("mode-terminal-agent-1".into()),
                alive: true,
                updated_at: 101,
            },
        )
        .unwrap();

        // Stale epoch must fail
        assert!(switch_device(&store, "acc_1", "cmd_sw_bad", "sess_1", "ssh:studio", 99).is_err());
        // Valid epoch succeeds and increments lease epoch to 2
        switch_device(&store, "acc_1", "cmd_sw_ok", "sess_1", "ssh:studio", 1).unwrap();

        let listed = list_sessions(&store, "acc_1").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].active_device_id, "ssh:studio");
        assert_eq!(listed[0].owner_lease_epoch, 2);
        assert_eq!(listed[0].bindings.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
