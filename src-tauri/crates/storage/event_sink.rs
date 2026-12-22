//! T3 Code-style atomic SQLite EventSink for `misty.db`.
//!
//! Commits domain events, materialized projection updates, outbox effects, and
//! idempotent `command_receipts` inside one `IMMEDIATE` WAL transaction.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NewDomainEvent {
    pub aggregate_kind: String,
    pub aggregate_id: String,
    pub event_kind: String,
    pub payload_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoredDomainEvent {
    pub seq: i64,
    pub account: String,
    pub aggregate_kind: String,
    pub aggregate_id: String,
    pub event_kind: String,
    pub payload_json: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NewOutboxEffect {
    pub effect_kind: String,
    pub payload_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutboxEffectRow {
    pub id: i64,
    pub account: String,
    pub seq: i64,
    pub effect_kind: String,
    pub payload_json: String,
    pub status: String,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommitReceipt {
    pub command_id: String,
    pub result_seq: i64,
    pub deduplicated: bool,
    pub status: String,
    pub response_json: String,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Atomically commits `events`, `outbox`, `apply_projections`, and `command_receipts`
/// in one SQLite `IMMEDIATE` transaction. If `command_id` was already committed,
/// returns the cached receipt with `deduplicated: true` without re-applying.
pub fn commit<F>(
    conn: &mut Connection,
    command_id: &str,
    account: &str,
    events: &[NewDomainEvent],
    outbox: &[NewOutboxEffect],
    response_json: &str,
    apply_projections: F,
) -> rusqlite::Result<CommitReceipt>
where
    F: FnOnce(&Transaction<'_>, i64) -> rusqlite::Result<()>,
{
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !command_id.is_empty() {
        let existing: Option<(i64, String, String)> = tx
            .query_row(
                "SELECT result_seq, status, response_json
                 FROM command_receipts
                 WHERE command_id = ?1",
                params![command_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        if let Some((result_seq, status, cached_response)) = existing {
            tx.commit()?;
            return Ok(CommitReceipt {
                command_id: command_id.to_owned(),
                result_seq,
                deduplicated: true,
                status,
                response_json: cached_response,
            });
        }
    }

    let ts = now_ms();
    let mut last_seq: i64 = 0;
    for ev in events {
        tx.execute(
            "INSERT INTO event_store (account, aggregate_kind, aggregate_id, event_kind, payload_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                account,
                ev.aggregate_kind,
                ev.aggregate_id,
                ev.event_kind,
                ev.payload_json,
                ts,
            ],
        )?;
        last_seq = tx.last_insert_rowid();
    }

    apply_projections(&tx, last_seq)?;

    for eff in outbox {
        tx.execute(
            "INSERT INTO outbox_effects (account, seq, effect_kind, payload_json, status, attempts, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'pending', 0, ?5, ?5)",
            params![account, last_seq, eff.effect_kind, eff.payload_json, ts],
        )?;
    }

    if !command_id.is_empty() {
        tx.execute(
            "INSERT INTO command_receipts (command_id, account, result_seq, status, response_json, created_at)
             VALUES (?1, ?2, ?3, 'committed', ?4, ?5)",
            params![command_id, account, last_seq, response_json, ts],
        )?;
    }

    tx.commit()?;
    Ok(CommitReceipt {
        command_id: command_id.to_owned(),
        result_seq: last_seq,
        deduplicated: false,
        status: "committed".to_owned(),
        response_json: response_json.to_owned(),
    })
}

/// Reads ordered events for `account` strictly after `since_seq` (replay cursor).
pub fn events_since(
    conn: &Connection,
    account: &str,
    since_seq: i64,
    limit: i64,
) -> rusqlite::Result<Vec<StoredDomainEvent>> {
    let mut stmt = conn.prepare(
        "SELECT seq, account, aggregate_kind, aggregate_id, event_kind, payload_json, created_at
         FROM event_store
         WHERE account = ?1 AND seq > ?2
         ORDER BY seq ASC
         LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![account, since_seq, limit.clamp(1, 1000)], |row| {
        Ok(StoredDomainEvent {
            seq: row.get(0)?,
            account: row.get(1)?,
            aggregate_kind: row.get(2)?,
            aggregate_id: row.get(3)?,
            event_kind: row.get(4)?,
            payload_json: row.get(5)?,
            created_at: row.get(6)?,
        })
    })?;
    rows.collect()
}

pub fn pending_outbox(
    conn: &Connection,
    account: &str,
    limit: i64,
) -> rusqlite::Result<Vec<OutboxEffectRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, account, seq, effect_kind, payload_json, status, attempts, last_error, created_at, updated_at
         FROM outbox_effects
         WHERE account = ?1 AND status = 'pending'
         ORDER BY id ASC
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![account, limit.clamp(1, 200)], |row| {
        Ok(OutboxEffectRow {
            id: row.get(0)?,
            account: row.get(1)?,
            seq: row.get(2)?,
            effect_kind: row.get(3)?,
            payload_json: row.get(4)?,
            status: row.get(5)?,
            attempts: row.get(6)?,
            last_error: row.get(7)?,
            created_at: row.get(8)?,
            updated_at: row.get(9)?,
        })
    })?;
    rows.collect()
}

pub fn mark_outbox_done(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE outbox_effects SET status = 'done', updated_at = ?2 WHERE id = ?1",
        params![id, now_ms()],
    )?;
    Ok(())
}

pub fn mark_outbox_failed(conn: &Connection, id: i64, error: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE outbox_effects
         SET attempts = attempts + 1, last_error = ?2, updated_at = ?3
         WHERE id = ?1",
        params![id, error, now_ms()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn commits_atomically_deduplicates_receipts_and_replays_cursors() {
        let dir = std::env::temp_dir().join(format!("misty-eventsink-{}", uuid::Uuid::new_v4()));
        let store = Store::at(dir.join("misty.db"));
        let mut conn = store.connect().expect("connect");

        let ev = NewDomainEvent {
            aggregate_kind: "session".into(),
            aggregate_id: "sess_1".into(),
            event_kind: "SessionCreated".into(),
            payload_json: r#"{"workspaceId":"local-1"}"#.into(),
        };
        let eff = NewOutboxEffect {
            effect_kind: "sync_projection".into(),
            payload_json: r#"{"sessionId":"sess_1"}"#.into(),
        };

        let first = commit(
            &mut conn,
            "cmd_001",
            "acc_1",
            &[ev.clone()],
            &[eff.clone()],
            r#"{"ok":true}"#,
            |tx, _seq| {
                tx.execute(
                    "INSERT INTO agent_sessions (session_id, account, workspace_id, checkout_id, active_device_id, agent_name, provider, created_at, last_activity_at)
                     VALUES ('sess_1', 'acc_1', 'local-1', 'main', 'dev_1', 'Claude', 'claude', 1, 1)",
                    [],
                )?;
                Ok(())
            },
        )
        .expect("first commit");
        assert!(!first.deduplicated);
        assert_eq!(first.result_seq, 1);

        // Duplicate command_id returns cached receipt without re-running projection
        let second = commit(
            &mut conn,
            "cmd_001",
            "acc_1",
            &[ev],
            &[eff],
            r#"{"ok":false}"#,
            |_tx, _seq| Err(rusqlite::Error::InvalidQuery),
        )
        .expect("dedup commit");
        assert!(second.deduplicated);
        assert_eq!(second.result_seq, 1);
        assert_eq!(second.response_json, r#"{"ok":true}"#);

        // Replay cursor since_seq = 0 returns 1 event; since_seq = 1 returns 0
        let replayed = events_since(&conn, "acc_1", 0, 10).expect("replay");
        assert_eq!(replayed.len(), 1);
        assert_eq!(replayed[0].event_kind, "SessionCreated");
        assert!(events_since(&conn, "acc_1", 1, 10).expect("empty").is_empty());

        // Outbox effect recorded and completable
        let outbox = pending_outbox(&conn, "acc_1", 10).expect("outbox");
        assert_eq!(outbox.len(), 1);
        mark_outbox_done(&conn, outbox[0].id).expect("done");
        assert!(pending_outbox(&conn, "acc_1", 10).expect("empty outbox").is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
