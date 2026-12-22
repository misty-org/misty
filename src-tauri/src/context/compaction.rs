//! Misty-managed, provider-independent, private per-thread context continuity.
//!
//! Stores durable turns (`thread_turns`) and incremental versioned `ContextCheckpoint`s
//! (`context_checkpoints`) in the owning host's `misty.db` via atomic `EventSink` commits.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use storage::event_sink::{self, NewDomainEvent};
use storage::store::Store;
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThreadTurnRecord {
    pub session_id: String,
    pub turn_seq: i64,
    pub user_prompt: String,
    #[serde(default)]
    pub assistant_reply: String,
    #[serde(default)]
    pub tool_summaries: Vec<String>,
    #[serde(default)]
    pub touched_files: Vec<String>,
    #[serde(default)]
    pub diff_stat: String,
    #[serde(default)]
    pub attachment_refs: Vec<String>,
    #[serde(default)]
    pub task_refs: Vec<String>,
    #[serde(default)]
    pub input_tokens: i64,
    #[serde(default)]
    pub output_tokens: i64,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContextCheckpointRecord {
    pub checkpoint_id: String,
    pub session_id: String,
    pub version: i64,
    #[serde(default)]
    pub parent_checkpoint_id: Option<String>,
    pub from_turn_seq: i64,
    pub to_turn_seq: i64,
    pub sha256: String,
    pub source: String,
    pub summary_markdown: String,
    #[serde(default)]
    pub structured_json: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HydratedThreadContext {
    pub session_id: String,
    pub checkpoint: Option<ContextCheckpointRecord>,
    pub uncompacted_turns: Vec<ThreadTurnRecord>,
    pub latest_turn_seq: i64,
    pub prompt_block: String,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn record_turn(
    store: &Store,
    account: &str,
    command_id: &str,
    turn: &ThreadTurnRecord,
) -> Result<i64, String> {
    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let ts = if turn.created_at > 0 { turn.created_at } else { now_ms() };
    let payload = serde_json::to_string(turn).map_err(|e| e.to_string())?;
    let ev = NewDomainEvent {
        aggregate_kind: "thread_context".into(),
        aggregate_id: turn.session_id.clone(),
        event_kind: "TurnRecorded".into(),
        payload_json: payload,
    };
    let tools_json = serde_json::to_string(&turn.tool_summaries).unwrap_or_else(|_| "[]".into());
    let files_json = serde_json::to_string(&turn.touched_files).unwrap_or_else(|_| "[]".into());
    let att_json = serde_json::to_string(&turn.attachment_refs).unwrap_or_else(|_| "[]".into());
    let tasks_json = serde_json::to_string(&turn.task_refs).unwrap_or_else(|_| "[]".into());

    let receipt = event_sink::commit(&mut conn, command_id, account, &[ev], &[], "{}", |tx, _| {
        tx.execute(
            "INSERT INTO thread_turns (
                session_id, turn_seq, user_prompt, assistant_reply, tool_summaries_json,
                touched_files_json, diff_stat, attachment_refs_json, task_refs_json,
                input_tokens, output_tokens, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(session_id, turn_seq) DO UPDATE SET
                user_prompt = excluded.user_prompt,
                assistant_reply = excluded.assistant_reply,
                tool_summaries_json = excluded.tool_summaries_json,
                touched_files_json = excluded.touched_files_json,
                diff_stat = excluded.diff_stat,
                attachment_refs_json = excluded.attachment_refs_json,
                task_refs_json = excluded.task_refs_json,
                input_tokens = excluded.input_tokens,
                output_tokens = excluded.output_tokens",
            params![
                turn.session_id,
                turn.turn_seq,
                turn.user_prompt,
                turn.assistant_reply,
                tools_json,
                files_json,
                turn.diff_stat,
                att_json,
                tasks_json,
                turn.input_tokens,
                turn.output_tokens,
                ts,
            ],
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(receipt.result_seq)
}

/// Assembles `Latest ContextCheckpoint(1..N) + Verbatim Uncompacted Tail(N+1..M)`
/// without duplicating covered turns.
pub fn hydrate_context(
    store: &Store,
    session_id: &str,
    max_chars: usize,
) -> Result<HydratedThreadContext, String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let checkpoint: Option<ContextCheckpointRecord> = conn
        .query_row(
            "SELECT checkpoint_id, session_id, version, parent_checkpoint_id,
                    from_turn_seq, to_turn_seq, sha256, source, summary_markdown,
                    structured_json, created_at
             FROM context_checkpoints
             WHERE session_id = ?1
             ORDER BY version DESC
             LIMIT 1",
            params![session_id],
            |row| {
                Ok(ContextCheckpointRecord {
                    checkpoint_id: row.get(0)?,
                    session_id: row.get(1)?,
                    version: row.get(2)?,
                    parent_checkpoint_id: row.get(3)?,
                    from_turn_seq: row.get(4)?,
                    to_turn_seq: row.get(5)?,
                    sha256: row.get(6)?,
                    source: row.get(7)?,
                    summary_markdown: row.get(8)?,
                    structured_json: row.get(9)?,
                    created_at: row.get(10)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;

    let covered_up_to = checkpoint.as_ref().map(|c| c.to_turn_seq).unwrap_or(0);
    let mut stmt = conn
        .prepare(
            "SELECT session_id, turn_seq, user_prompt, assistant_reply, tool_summaries_json,
                    touched_files_json, diff_stat, attachment_refs_json, task_refs_json,
                    input_tokens, output_tokens, created_at
             FROM thread_turns
             WHERE session_id = ?1 AND turn_seq > ?2
             ORDER BY turn_seq ASC",
        )
        .map_err(|e| e.to_string())?;
    let uncompacted_turns: Vec<ThreadTurnRecord> = stmt
        .query_map(params![session_id, covered_up_to], |row| {
            let tools: String = row.get(4)?;
            let files: String = row.get(5)?;
            let atts: String = row.get(7)?;
            let tasks: String = row.get(8)?;
            Ok(ThreadTurnRecord {
                session_id: row.get(0)?,
                turn_seq: row.get(1)?,
                user_prompt: row.get(2)?,
                assistant_reply: row.get(3)?,
                tool_summaries: serde_json::from_str(&tools).unwrap_or_default(),
                touched_files: serde_json::from_str(&files).unwrap_or_default(),
                diff_stat: row.get(6)?,
                attachment_refs: serde_json::from_str(&atts).unwrap_or_default(),
                task_refs: serde_json::from_str(&tasks).unwrap_or_default(),
                input_tokens: row.get(9)?,
                output_tokens: row.get(10)?,
                created_at: row.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;

    let latest_turn_seq = uncompacted_turns
        .last()
        .map(|t| t.turn_seq)
        .unwrap_or(covered_up_to);

    let mut prompt_block = String::new();
    if let Some(cp) = &checkpoint {
        prompt_block.push_str(&format!(
            "# Compacted Thread Context (v{}, turns {}–{})\n{}\n\n",
            cp.version, cp.from_turn_seq, cp.to_turn_seq, cp.summary_markdown
        ));
    }
    if !uncompacted_turns.is_empty() {
        prompt_block.push_str("# Recent Uncompacted Turns\n");
        for turn in &uncompacted_turns {
            let chunk = format!(
                "The person: {}\n\nYou: {}\n\n",
                turn.user_prompt, turn.assistant_reply
            );
            if max_chars > 0 && prompt_block.len() + chunk.len() > max_chars {
                break;
            }
            prompt_block.push_str(&chunk);
        }
    }

    Ok(HydratedThreadContext {
        session_id: session_id.to_owned(),
        checkpoint,
        uncompacted_turns,
        latest_turn_seq,
        prompt_block,
    })
}

#[tauri::command]
pub fn context_record_turn(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    command_id: String,
    turn: ThreadTurnRecord,
) -> Result<i64, String> {
    person_window(&webview)?;
    record_turn(&state.environment.store(), &account, &command_id, &turn)
}

#[tauri::command]
pub fn context_hydrate(
    state: State<'_, MistyRuntime>,
    session_id: String,
    max_chars: Option<usize>,
) -> Result<HydratedThreadContext, String> {
    hydrate_context(&state.environment.store(), &session_id, max_chars.unwrap_or(120_000))
}

#[cfg(test)]
mod tests {
    

}
