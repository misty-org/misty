//! Persisted inter-agent communication event log (`agent_comm_events`) shared by
//! agent spawning, messaging, cross-host relays, chat role changes, and live Graph/Office/Replay views.
//!
//! Retains the newest 5,000 events per account in SQLite, redacts obvious credentials before
//! persisting, and broadcasts every recorded event on `"misty://agent-comm-event"`.

use misty_agents::engine::redact::{clip, redact_secrets};
use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime, State, Webview};

use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

pub const AGENT_COMM_EVENT_NAME: &str = "misty://agent-comm-event";
pub const MAX_COMM_EVENTS_PER_ACCOUNT: usize = 5_000;
pub const DEFAULT_COMM_EVENTS_LIMIT: usize = 500;

const MAX_KEY_CHARS: usize = 256;
const MAX_LABEL_CHARS: usize = 160;
const MAX_ROLE_CHARS: usize = 64;
const MAX_SUMMARY_CHARS: usize = 500;
const MAX_BODY_CHARS: usize = 16_000;
const MAX_STATUS_CHARS: usize = 64;

pub const VALID_COMM_EVENT_KINDS: &[&str] = &[
    "spawn",
    "message",
    "reply",
    "status",
    "role_change",
    "host_relay",
];

fn db_err(error: rusqlite::Error) -> String {
    error.to_string()
}

fn valid_account_key(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed.len() <= MAX_KEY_CHARS && !trimmed.chars().any(char::is_control)
}

fn clean_single_line(raw: &str, max_chars: usize) -> String {
    let stripped: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let redacted = redact_secrets(&stripped);
    clip(redacted.trim(), max_chars)
}

fn clean_multiline(raw: &str, max_chars: usize) -> String {
    let stripped: String = raw
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .collect();
    let redacted = redact_secrets(&stripped);
    clip(redacted.trim(), max_chars)
}

fn clean_opt_single(raw: Option<&str>, max_chars: usize) -> Option<String> {
    raw.map(|value| clean_single_line(value, max_chars))
        .filter(|value| !value.is_empty())
}

fn clean_opt_multiline(raw: Option<&str>, max_chars: usize) -> Option<String> {
    raw.map(|value| clean_multiline(value, max_chars))
        .filter(|value| !value.is_empty())
}

fn normalize_kind(raw: &str) -> Result<String, String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if VALID_COMM_EVENT_KINDS.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(format!(
            "Unsupported agent comm event kind “{}”. Expected one of: {}.",
            raw.trim(),
            VALID_COMM_EVENT_KINDS.join(", ")
        ))
    }
}

pub(crate) fn ensure_schema(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS agent_comm_events (
            id TEXT PRIMARY KEY,
            account TEXT NOT NULL,
            at_ms INTEGER NOT NULL,
            kind TEXT NOT NULL,
            from_agent_id TEXT NOT NULL,
            from_label TEXT NOT NULL,
            from_host_id TEXT NOT NULL,
            from_role TEXT,
            to_agent_id TEXT,
            to_label TEXT,
            to_host_id TEXT,
            to_role TEXT,
            conversation_id TEXT,
            parent_conversation_id TEXT,
            summary TEXT NOT NULL,
            body TEXT,
            status TEXT,
            exchange_id TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_agent_comm_events_account_at
            ON agent_comm_events (account, at_ms DESC);",
    )
}

/// Persisted and live-streamed inter-agent communication event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCommEvent {
    pub id: String,
    pub at_ms: i64,
    pub kind: String,
    pub from_agent_id: String,
    pub from_label: String,
    pub from_host_id: String,
    pub from_role: Option<String>,
    pub to_agent_id: Option<String>,
    pub to_label: Option<String>,
    pub to_host_id: Option<String>,
    pub to_role: Option<String>,
    pub conversation_id: Option<String>,
    pub parent_conversation_id: Option<String>,
    pub summary: String,
    pub body: Option<String>,
    pub status: Option<String>,
    pub exchange_id: Option<String>,
}

/// Input payload accepted when recording a new inter-agent communication event.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCommEventInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub at_ms: Option<i64>,
    pub kind: String,
    pub from_agent_id: String,
    pub from_label: String,
    pub from_host_id: String,
    #[serde(default)]
    pub from_role: Option<String>,
    #[serde(default)]
    pub to_agent_id: Option<String>,
    #[serde(default)]
    pub to_label: Option<String>,
    #[serde(default)]
    pub to_host_id: Option<String>,
    #[serde(default)]
    pub to_role: Option<String>,
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub parent_conversation_id: Option<String>,
    pub summary: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub exchange_id: Option<String>,
}

fn sanitize_event(input: AgentCommEventInput) -> Result<AgentCommEvent, String> {
    let kind = normalize_kind(&input.kind)?;
    let id = clean_opt_single(input.id.as_deref(), MAX_KEY_CHARS)
        .unwrap_or_else(|| format!("cev_{}", uuid::Uuid::new_v4().simple()));
    let at_ms = input.at_ms.filter(|&ts| ts > 0).unwrap_or_else(now_ms);
    let from_agent_id = clean_single_line(&input.from_agent_id, MAX_KEY_CHARS);
    if from_agent_id.is_empty() {
        return Err("Agent comm event requires `fromAgentId`.".into());
    }
    let from_label = {
        let cleaned = clean_single_line(&input.from_label, MAX_LABEL_CHARS);
        if cleaned.is_empty() {
            from_agent_id.clone()
        } else {
            cleaned
        }
    };
    let from_host_id = {
        let cleaned = clean_single_line(&input.from_host_id, MAX_KEY_CHARS);
        if cleaned.is_empty() {
            "local".to_owned()
        } else {
            cleaned
        }
    };
    let summary = clean_single_line(&input.summary, MAX_SUMMARY_CHARS);
    if summary.is_empty() {
        return Err("Agent comm event requires a non-empty `summary`.".into());
    }
    Ok(AgentCommEvent {
        id,
        at_ms,
        kind,
        from_agent_id,
        from_label,
        from_host_id,
        from_role: clean_opt_single(input.from_role.as_deref(), MAX_ROLE_CHARS),
        to_agent_id: clean_opt_single(input.to_agent_id.as_deref(), MAX_KEY_CHARS),
        to_label: clean_opt_single(input.to_label.as_deref(), MAX_LABEL_CHARS),
        to_host_id: clean_opt_single(input.to_host_id.as_deref(), MAX_KEY_CHARS),
        to_role: clean_opt_single(input.to_role.as_deref(), MAX_ROLE_CHARS),
        conversation_id: clean_opt_single(input.conversation_id.as_deref(), MAX_KEY_CHARS),
        parent_conversation_id: clean_opt_single(
            input.parent_conversation_id.as_deref(),
            MAX_KEY_CHARS,
        ),
        summary,
        body: clean_opt_multiline(input.body.as_deref(), MAX_BODY_CHARS),
        status: clean_opt_single(input.status.as_deref(), MAX_STATUS_CHARS),
        exchange_id: clean_opt_single(input.exchange_id.as_deref(), MAX_KEY_CHARS),
    })
}

/// Inserts an inter-agent communication event into SQLite and prunes oldest rows beyond 5,000 per account.
pub fn persist_comm_event(
    store: &Store,
    account: &str,
    input: AgentCommEventInput,
) -> Result<AgentCommEvent, String> {
    let account = account.trim();
    if !valid_account_key(account) {
        return Err("Invalid account identifier for agent comm event.".into());
    }
    let event = sanitize_event(input)?;
    let mut conn = store.connect().map_err(db_err)?;
    ensure_schema(&conn).map_err(db_err)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_err)?;
    tx.execute(
        "INSERT OR REPLACE INTO agent_comm_events (
            id, account, at_ms, kind,
            from_agent_id, from_label, from_host_id, from_role,
            to_agent_id, to_label, to_host_id, to_role,
            conversation_id, parent_conversation_id,
            summary, body, status, exchange_id
        ) VALUES (
            ?1, ?2, ?3, ?4,
            ?5, ?6, ?7, ?8,
            ?9, ?10, ?11, ?12,
            ?13, ?14,
            ?15, ?16, ?17, ?18
        )",
        params![
            event.id,
            account,
            event.at_ms,
            event.kind,
            event.from_agent_id,
            event.from_label,
            event.from_host_id,
            event.from_role,
            event.to_agent_id,
            event.to_label,
            event.to_host_id,
            event.to_role,
            event.conversation_id,
            event.parent_conversation_id,
            event.summary,
            event.body,
            event.status,
            event.exchange_id,
        ],
    )
    .map_err(db_err)?;
    tx.execute(
        "DELETE FROM agent_comm_events
         WHERE account = ?1
           AND id NOT IN (
               SELECT id FROM agent_comm_events
               WHERE account = ?1
               ORDER BY at_ms DESC, id DESC
               LIMIT ?2
           )",
        params![account, MAX_COMM_EVENTS_PER_ACCOUNT as i64],
    )
    .map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    Ok(event)
}

/// Inserts an inter-agent communication event into SQLite AND emits `"misty://agent-comm-event"`.
pub fn record_comm_event<R: Runtime>(
    store: &Store,
    app: &AppHandle<R>,
    account: &str,
    event: AgentCommEventInput,
) -> Result<AgentCommEvent, String> {
    let recorded = persist_comm_event(store, account, event)?;
    let _ = app.emit(AGENT_COMM_EVENT_NAME, &recorded);
    Ok(recorded)
}

/// Lists persisted inter-agent communication events for `account`, newest first.
pub fn list_comm_events(
    store: &Store,
    account: &str,
    since_ms: Option<i64>,
    limit: Option<usize>,
) -> Result<Vec<AgentCommEvent>, String> {
    let account = account.trim();
    if !valid_account_key(account) {
        return Err("Invalid account identifier for agent comm events.".into());
    }
    let cap = limit
        .unwrap_or(DEFAULT_COMM_EVENTS_LIMIT)
        .clamp(1, MAX_COMM_EVENTS_PER_ACCOUNT);
    let conn = store.connect().map_err(db_err)?;
    ensure_schema(&conn).map_err(db_err)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, at_ms, kind,
                    from_agent_id, from_label, from_host_id, from_role,
                    to_agent_id, to_label, to_host_id, to_role,
                    conversation_id, parent_conversation_id,
                    summary, body, status, exchange_id
             FROM agent_comm_events
             WHERE account = ?1
               AND (?2 IS NULL OR at_ms >= ?2)
             ORDER BY at_ms DESC, id DESC
             LIMIT ?3",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map(params![account, since_ms, cap as i64], |row| {
            Ok(AgentCommEvent {
                id: row.get(0)?,
                at_ms: row.get(1)?,
                kind: row.get(2)?,
                from_agent_id: row.get(3)?,
                from_label: row.get(4)?,
                from_host_id: row.get(5)?,
                from_role: row.get(6)?,
                to_agent_id: row.get(7)?,
                to_label: row.get(8)?,
                to_host_id: row.get(9)?,
                to_role: row.get(10)?,
                conversation_id: row.get(11)?,
                parent_conversation_id: row.get(12)?,
                summary: row.get(13)?,
                body: row.get(14)?,
                status: row.get(15)?,
                exchange_id: row.get(16)?,
            })
        })
        .map_err(db_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
}

/// Records an inter-agent comm event forwarded from the `misty-agents` background host.
pub(crate) fn record_from_host(app: &AppHandle, account: &str, raw_event: serde_json::Value) {
    let Ok(input) = serde_json::from_value::<AgentCommEventInput>(raw_event) else {
        return;
    };
    let resolved_account = if valid_account_key(account) {
        account.trim().to_owned()
    } else {
        crate::host::signed_account().unwrap_or_else(|| "local".to_owned())
    };
    let store = app.state::<MistyRuntime>().environment.store();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = record_comm_event(&store, &app_handle, &resolved_account, input);
    });
}

fn verify_window_account<R: Runtime>(
    webview: &Webview<R>,
    requested: &str,
) -> Result<String, String> {
    person_window(webview)?;
    let trimmed = requested.trim();
    if !valid_account_key(trimmed) {
        return Err("Invalid account identifier.".into());
    }
    if let Some(bound) = account_of_window(webview.label())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        if bound != trimmed {
            return Err("That account does not match this window.".into());
        }
    }
    Ok(trimmed.to_owned())
}

#[tauri::command]
pub async fn agent_comm_events_list<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, MistyRuntime>,
    account: String,
    since_ms: Option<i64>,
    limit: Option<usize>,
) -> Result<Vec<AgentCommEvent>, String> {
    let account = verify_window_account(&webview, &account)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || list_comm_events(&store, &account, since_ms, limit))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_input(kind: &str, at_ms: i64, summary: &str) -> AgentCommEventInput {
        AgentCommEventInput {
            at_ms: Some(at_ms),
            kind: kind.into(),
            from_agent_id: "agent_a".into(),
            from_label: "Planner".into(),
            from_host_id: "dev_mac".into(),
            from_role: Some("thread".into()),
            to_agent_id: Some("agent_b".into()),
            to_label: Some("Worker".into()),
            to_host_id: Some("dev_mac".into()),
            to_role: Some("worker".into()),
            conversation_id: Some("conv_1".into()),
            parent_conversation_id: Some("conv_root".into()),
            summary: summary.into(),
            body: Some("Investigate failing migration".into()),
            status: Some("delivered".into()),
            exchange_id: Some("ex_1".into()),
            ..Default::default()
        }
    }

    #[test]
    fn persists_filters_by_since_and_isolates_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));

        let first = persist_comm_event(
            &store,
            "acct-1",
            sample_input("spawn", 1_000, "Started worker"),
        )
        .unwrap();
        let second = persist_comm_event(
            &store,
            "acct-1",
            sample_input("message", 2_000, "Sent note"),
        )
        .unwrap();
        persist_comm_event(
            &store,
            "acct-2",
            sample_input("reply", 3_000, "Other owner"),
        )
        .unwrap();

        let all = list_comm_events(&store, "acct-1", None, Some(10)).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, second.id);
        assert_eq!(all[1].id, first.id);

        let recent = list_comm_events(&store, "acct-1", Some(1_500), Some(10)).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].id, second.id);

        let other = list_comm_events(&store, "acct-2", None, Some(10)).unwrap();
        assert_eq!(other.len(), 1);
        assert_eq!(other[0].kind, "reply");
    }

    #[test]
    fn rejects_unknown_kind_and_redacts_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));

        assert!(persist_comm_event(&store, "acct-1", sample_input("bogus", 100, "Bad")).is_err());

        let token = ["sk-", "live-secret-999999"].concat();
        let mut input = sample_input("host_relay", 200, &format!("Relayed key {token}"));
        input.body = Some(format!("Authorization: Bearer {token}"));
        let saved = persist_comm_event(&store, "acct-1", input).unwrap();
        assert!(!saved.summary.contains("secret-999999"));
        assert!(!saved
            .body
            .as_deref()
            .unwrap_or("")
            .contains("secret-999999"));
    }

    #[test]
    fn prunes_oldest_rows_beyond_5000_per_account() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));
        {
            let conn = store.connect().unwrap();
            ensure_schema(&conn).unwrap();
            let tx = conn.unchecked_transaction().unwrap();
            for i in 0..5_005_i64 {
                tx.execute(
                    "INSERT INTO agent_comm_events (
                        id, account, at_ms, kind, from_agent_id, from_label, from_host_id, summary
                    ) VALUES (?1, 'acct-1', ?2, 'status', 'a', 'A', 'h', 'tick')",
                    params![format!("cev_{i:05}"), i + 1],
                )
                .unwrap();
            }
            tx.commit().unwrap();
        }
        persist_comm_event(&store, "acct-1", sample_input("status", 9_999, "latest")).unwrap();
        let rows = list_comm_events(&store, "acct-1", None, Some(5_000)).unwrap();
        assert_eq!(rows.len(), MAX_COMM_EVENTS_PER_ACCOUNT);
        assert_eq!(rows[0].at_ms, 9_999);
        assert_eq!(rows.last().unwrap().at_ms, 7);
    }
}
