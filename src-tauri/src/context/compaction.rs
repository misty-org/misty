//! Misty-managed, provider-independent, private per-thread context continuity.
//!
//! Stores durable turns (`thread_turns`) and incremental versioned `ContextCheckpoint`s
//! (`context_checkpoints`) in the owning host's `misty.db` via atomic `EventSink` commits.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompactionTrigger {
    None,
    SoftBackground,
    HardSynchronous,
}

pub fn assess_budget(used_tokens: u64, window_tokens: u64) -> CompactionTrigger {
    if window_tokens == 0 {
        return CompactionTrigger::None;
    }
    let pct = (used_tokens.saturating_mul(100)) / window_tokens;
    if pct >= 85 {
        CompactionTrigger::HardSynchronous
    } else if pct >= 70 {
        CompactionTrigger::SoftBackground
    } else {
        CompactionTrigger::None
    }
}

pub fn checkpoint_digest(
    session_id: &str,
    version: i64,
    from_turn_seq: i64,
    to_turn_seq: i64,
    summary_markdown: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(session_id.as_bytes());
    hasher.update(b":");
    hasher.update(version.to_string().as_bytes());
    hasher.update(b":");
    hasher.update(from_turn_seq.to_string().as_bytes());
    hasher.update(b"..");
    hasher.update(to_turn_seq.to_string().as_bytes());
    hasher.update(b":");
    hasher.update(summary_markdown.as_bytes());
    hex::encode(hasher.finalize())
}

/// Deterministic local fallback summary builder when a provider emits `summary: None`.
pub fn build_fallback_checkpoint_markdown(
    previous_summary: Option<&str>,
    turns: &[ThreadTurnRecord],
) -> String {
    let mut out = String::new();
    if let Some(prev) = previous_summary.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str("## Prior Checkpoint\n");
        out.push_str(prev);
        out.push_str("\n\n");
    }
    out.push_str("## Compacted Turns\n");
    let mut files = std::collections::BTreeSet::new();
    let mut tasks = std::collections::BTreeSet::new();
    for turn in turns {
        let prompt_line = turn
            .user_prompt
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(180)
            .collect::<String>();
        let reply_line = turn
            .assistant_reply
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(180)
            .collect::<String>();
        out.push_str(&format!("- Turn {}: User: {}", turn.turn_seq, prompt_line));
        if !reply_line.is_empty() {
            out.push_str(&format!(" | Agent: {}", reply_line));
        }
        out.push('\n');
        for f in &turn.touched_files {
            files.insert(f.clone());
        }
        for t in &turn.task_refs {
            tasks.insert(t.clone());
        }
    }
    if !files.is_empty() {
        out.push_str("\n## Touched Files\n");
        for f in files {
            out.push_str(&format!("- {f}\n"));
        }
    }
    if !tasks.is_empty() {
        out.push_str("\n## Linked Tasks\n");
        for t in tasks {
            out.push_str(&format!("- {t}\n"));
        }
    }
    out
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

pub fn commit_checkpoint(
    store: &Store,
    account: &str,
    command_id: &str,
    mut cp: ContextCheckpointRecord,
) -> Result<ContextCheckpointRecord, String> {
    if cp.from_turn_seq < 1 || cp.to_turn_seq < cp.from_turn_seq {
        return Err("Invalid checkpoint turn range.".into());
    }
    let mut conn = store.connect().map_err(|e| e.to_string())?;
    let ts = if cp.created_at > 0 { cp.created_at } else { now_ms() };
    cp.created_at = ts;
    cp.sha256 = checkpoint_digest(
        &cp.session_id,
        cp.version,
        cp.from_turn_seq,
        cp.to_turn_seq,
        &cp.summary_markdown,
    );
    let payload = serde_json::to_string(&cp).map_err(|e| e.to_string())?;
    let ev = NewDomainEvent {
        aggregate_kind: "thread_context".into(),
        aggregate_id: cp.session_id.clone(),
        event_kind: "ContextCheckpointCommitted".into(),
        payload_json: payload,
    };
    event_sink::commit(&mut conn, command_id, account, &[ev], &[], "{}", |tx, _| {
        tx.execute(
            "INSERT INTO context_checkpoints (
                checkpoint_id, session_id, version, parent_checkpoint_id,
                from_turn_seq, to_turn_seq, sha256, source, summary_markdown,
                structured_json, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(checkpoint_id) DO NOTHING",
            params![
                cp.checkpoint_id,
                cp.session_id,
                cp.version,
                cp.parent_checkpoint_id,
                cp.from_turn_seq,
                cp.to_turn_seq,
                cp.sha256,
                cp.source,
                cp.summary_markdown,
                cp.structured_json,
                cp.created_at,
            ],
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(cp)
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
pub fn context_commit_checkpoint(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    command_id: String,
    checkpoint: ContextCheckpointRecord,
) -> Result<ContextCheckpointRecord, String> {
    person_window(&webview)?;
    commit_checkpoint(&state.environment.store(), &account, &command_id, checkpoint)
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
    use super::*;

    #[test]
    fn hydrates_checkpoint_plus_uncompacted_tail_without_duplicating_covered_turns() {
        let dir = std::env::temp_dir().join(format!("misty-ctx-{}", uuid::Uuid::new_v4()));
        let store = Store::at(dir.join("misty.db"));

        for i in 1..=4 {
            record_turn(
                &store,
                "acc_1",
                &format!("cmd_t{i}"),
                &ThreadTurnRecord {
                    session_id: "sess_1".into(),
                    turn_seq: i,
                    user_prompt: format!("prompt {i}"),
                    assistant_reply: format!("reply {i}"),
                    tool_summaries: vec![],
                    touched_files: vec![format!("src/file_{i}.rs")],
                    diff_stat: String::new(),
                    attachment_refs: vec![],
                    task_refs: vec!["MISTY-42".into()],
                    input_tokens: 100,
                    output_tokens: 50,
                    created_at: i * 1000,
                },
            )
            .unwrap();
        }

        let summary = build_fallback_checkpoint_markdown(
            None,
            &[ThreadTurnRecord {
                session_id: "sess_1".into(),
                turn_seq: 1,
                user_prompt: "prompt 1".into(),
                assistant_reply: "reply 1".into(),
                tool_summaries: vec![],
                touched_files: vec!["src/file_1.rs".into()],
                diff_stat: String::new(),
                attachment_refs: vec![],
                task_refs: vec!["MISTY-42".into()],
                input_tokens: 100,
                output_tokens: 50,
                created_at: 1000,
            }],
        );
        let cp = commit_checkpoint(
            &store,
            "acc_1",
            "cmd_cp1",
            ContextCheckpointRecord {
                checkpoint_id: "cp_1".into(),
                session_id: "sess_1".into(),
                version: 1,
                parent_checkpoint_id: None,
                from_turn_seq: 1,
                to_turn_seq: 2,
                sha256: String::new(),
                source: "misty_summarizer".into(),
                summary_markdown: summary,
                structured_json: "{}".into(),
                created_at: 0,
            },
        )
        .unwrap();
        assert_eq!(cp.sha256.len(), 64);

        let hydrated = hydrate_context(&store, "sess_1", 120_000).unwrap();
        assert_eq!(hydrated.latest_turn_seq, 4);
        assert_eq!(hydrated.uncompacted_turns.len(), 2);
        assert_eq!(hydrated.uncompacted_turns[0].turn_seq, 3);
        assert_eq!(hydrated.uncompacted_turns[1].turn_seq, 4);
        assert!(hydrated.prompt_block.contains("turns 1–2"));
        assert!(hydrated.prompt_block.contains("prompt 3"));
        assert!(!hydrated.prompt_block.contains("The person: prompt 2"));

        assert_eq!(assess_budget(60_000, 100_000), CompactionTrigger::None);
        assert_eq!(assess_budget(75_000, 100_000), CompactionTrigger::SoftBackground);
        assert_eq!(assess_budget(90_000, 100_000), CompactionTrigger::HardSynchronous);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
