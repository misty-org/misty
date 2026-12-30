//! Truncate a conversation from a target turn onward in SQLite, trim turn snapshots, and roll back
//! or reset the native engine session so edited or deleted turns stay gone across reloads and
//! never linger in agent memory.

use std::collections::HashSet;

use misty_agents::engine::adapter::{NativeSession, RollbackTarget};
use misty_agents::engine::TurnId;
use misty_core::storage::store::Store;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use tauri::{State, Webview};

use crate::app::runtime::MistyRuntime;
use crate::engines::thread_turns::{self, PendingNativeResume, TurnRecord, STATE, TURN};
use crate::engines::{live_runs, runs, store as engine_store};
use crate::project::person_window;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationTruncateResult {
    pub conversation_id: String,
    pub removed_turns: usize,
    pub remaining_turns: usize,
    pub engine_rolled_back: bool,
    pub engine_reset: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn known(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

fn truncate_sqlite_turns(
    store: &Store,
    account: &str,
    conversation: &str,
    from_run_id: &str,
    remove_run_ids: &[String],
) -> rusqlite::Result<(usize, usize)> {
    let mut connection = store.connect()?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    let mut removed = 0usize;
    let pivot: Option<(i64, String)> = tx
        .query_row(
            "SELECT started_at, id FROM conversation_turns
             WHERE account = ?1 AND conversation = ?2 AND id = ?3",
            params![account, conversation, from_run_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;

    if let Some((started_at, pivot_id)) = pivot {
        removed += tx.execute(
            "DELETE FROM conversation_turns
             WHERE account = ?1 AND conversation = ?2 AND (started_at, id) >= (?3, ?4)",
            params![account, conversation, started_at, pivot_id],
        )?;
    }

    for run_id in remove_run_ids {
        if !known(run_id) {
            continue;
        }
        removed += tx.execute(
            "DELETE FROM conversation_turns
             WHERE account = ?1 AND conversation = ?2 AND id = ?3",
            params![account, conversation, run_id],
        )?;
    }

    let remaining: i64 = tx.query_row(
        "SELECT COUNT(*) FROM conversation_turns WHERE account = ?1 AND conversation = ?2",
        params![account, conversation],
        |row| row.get(0),
    )?;

    // Mark metadata dirty so follow-up saves/syncs reflect the truncated conversation cleanly.
    let _ = tx.execute(
        "UPDATE conversations SET sent_as = '' WHERE account = ?1 AND id = ?2",
        params![account, conversation],
    );

    tx.commit()?;
    Ok((removed, remaining.max(0) as usize))
}

struct SnapshotCutoff {
    cut_n: Option<u64>,
    native_turn_id: Option<String>,
    prev_message_id: Option<String>,
    folder: String,
    stored_session: Option<(String, String, String)>,
}

fn inspect_and_trim_snapshots(
    db: &Store,
    account: &str,
    native_conversation: &str,
    from_run_id: &str,
    remove_set: &HashSet<String>,
    remaining_in_db: usize,
) -> Result<SnapshotCutoff, String> {
    let stored_session = engine_store::latest_session_for_chat(db, account, native_conversation);
    let Ok(dir) = thread_turns::turns_dir(db, native_conversation) else {
        return Ok(SnapshotCutoff {
            cut_n: if remaining_in_db == 0 { Some(1) } else { None },
            native_turn_id: None,
            prev_message_id: None,
            folder: String::new(),
            stored_session,
        });
    };

    let mut state = thread_turns::progress(&dir);
    if state.last == 0 {
        return Ok(SnapshotCutoff {
            cut_n: if remaining_in_db == 0 { Some(1) } else { None },
            native_turn_id: None,
            prev_message_id: None,
            folder: String::new(),
            stored_session,
        });
    }

    if !thread_turns::owned_by(&dir, account, state.last) {
        return Err("This thread isn't yours.".into());
    }

    let mut cut_n: Option<u64> = None;
    let mut native_turn_id: Option<String> = None;
    let mut folder = String::new();

    for n in 1..=state.last {
        let record: TurnRecord = thread_turns::read_json(&dir.join(n.to_string()).join(TURN));
        if record.n != n {
            continue;
        }
        if record.run_id == from_run_id || remove_set.contains(&record.run_id) {
            cut_n = Some(n);
            native_turn_id = record.native_turn_id;
            folder = record.folder;
            break;
        }
    }

    if cut_n.is_none() && remaining_in_db == 0 {
        cut_n = Some(1);
    }

    let prev_message_id = match cut_n {
        Some(n) if n > 1 => {
            let prev: TurnRecord =
                thread_turns::read_json(&dir.join((n - 1).to_string()).join(TURN));
            prev.native_message_id
        }
        _ => None,
    };

    if let Some(n) = cut_n {
        for dropped in n..=state.last {
            let _ = misty_core::files::fs::remove_dir_all(dir.join(dropped.to_string()));
        }
        let next_last = n.saturating_sub(1);
        state.current = next_last;
        state.last = next_last;
        let _ = thread_turns::write_json(&dir.join(STATE), &state);
    }

    Ok(SnapshotCutoff {
        cut_n,
        native_turn_id,
        prev_message_id,
        folder,
        stored_session,
    })
}

fn close_live_for_removed(remove_run_ids: &[String], from_run_id: &str) {
    for run_id in remove_run_ids.iter().rev() {
        if !run_id.is_empty() {
            live_runs::end(run_id);
        }
    }
    if !from_run_id.is_empty() {
        live_runs::end(from_run_id);
    }
}

/// Removes `from_run_id` and every later turn from local SQLite persistence, trims turn snapshot
/// records, and rolls back (or cleanly resets) the native engine session so deleted/edited turns
/// do not come back on reload or remain in the agent's context.
#[tauri::command]
pub async fn conversation_turns_truncate(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
    native_conversation_id: Option<String>,
    from_run_id: String,
    remove_run_ids: Option<Vec<String>>,
    rollback_engine: Option<bool>,
) -> Result<ConversationTruncateResult, String> {
    person_window(&webview)?;
    if !known(&account) || !known(&conversation) || !known(&from_run_id) {
        return Err("This conversation can't be updated.".into());
    }

    let window_acct = thread_turns::window_account(&webview).ok();
    if let Some(ref acct) = window_acct {
        if !acct.is_empty() && acct != &account {
            return Err("This thread isn't yours.".into());
        }
    }
    let engine_account = window_acct
        .filter(|acct| !acct.is_empty())
        .unwrap_or_else(|| account.clone());
    let native_conv = native_conversation_id
        .filter(|id| known(id))
        .unwrap_or_else(|| conversation.clone());

    let db = state.environment.store();
    let lock = thread_turns::thread_lock(&native_conv);
    let _held = lock.lock().await;

    if runs::has_live_turn(&engine_account, &native_conv) {
        return Err("Wait for the current turn to finish before changing earlier messages.".into());
    }

    let extra_ids: Vec<String> = remove_run_ids
        .unwrap_or_default()
        .into_iter()
        .filter(|id| known(id))
        .collect();
    let mut remove_set: HashSet<String> = extra_ids.iter().cloned().collect();
    remove_set.insert(from_run_id.clone());

    let (removed_turns, remaining_turns) = {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let conv_clone = conversation.clone();
        let from_clone = from_run_id.clone();
        let extras_clone = extra_ids.clone();
        tokio::task::spawn_blocking(move || {
            truncate_sqlite_turns(
                &db_clone,
                &account_clone,
                &conv_clone,
                &from_clone,
                &extras_clone,
            )
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?
    };

    let cutoff = {
        let db_clone = db.clone();
        let acct_clone = engine_account.clone();
        let native_clone = native_conv.clone();
        let from_clone = from_run_id.clone();
        let set_clone = remove_set.clone();
        tokio::task::spawn_blocking(move || {
            inspect_and_trim_snapshots(
                &db_clone,
                &acct_clone,
                &native_clone,
                &from_clone,
                &set_clone,
                remaining_turns,
            )
        })
        .await
        .map_err(|error| error.to_string())??
    };

    let mut engine_rolled_back = false;
    let mut engine_reset = false;
    let mut note: Option<String> = None;

    if rollback_engine.unwrap_or(true) {
        let cut_start = remaining_turns == 0 || cutoff.cut_n.is_some_and(|n| n <= 1);
        let target = if cut_start {
            RollbackTarget::ThreadStart
        } else {
            RollbackTarget::BeforeTurn {
                turn: TurnId::from(from_run_id.as_str()),
                native_turn: cutoff.native_turn_id.clone(),
                native_message: cutoff.prev_message_id.clone(),
            }
        };

        let warm_result = live_runs::rollback(&engine_account, &native_conv, target).await;
        match warm_result {
            Some(Ok(snapshot)) => {
                engine_rolled_back = true;
                let db_clone = db.clone();
                let acct_clone = engine_account.clone();
                let native_clone = native_conv.clone();
                let folder_clone = cutoff.folder.clone();
                let engine_name = cutoff.stored_session.as_ref().map(|(e, _, _)| e.clone());
                let _ = tokio::task::spawn_blocking(move || match snapshot.native {
                    None => {
                        let _ = engine_store::forget_session(&db_clone, &acct_clone, &native_clone);
                        thread_turns::clear_pending_resume(&db_clone, &native_clone);
                    }
                    Some(native) => {
                        if let Some(engine) = engine_name {
                            let _ = engine_store::keep_run_session(
                                &db_clone,
                                &acct_clone,
                                &native_clone,
                                &engine,
                                &folder_clone,
                                &native.session_id,
                            );
                            if engine == "claude" && native.last_message.is_some() {
                                let _ = thread_turns::write_pending_resume(
                                    &db_clone,
                                    &native_clone,
                                    &PendingNativeResume {
                                        account: acct_clone,
                                        engine,
                                        folder: folder_clone,
                                        session: native,
                                        rollback_before_turn: None,
                                    },
                                );
                            } else {
                                thread_turns::clear_pending_resume(&db_clone, &native_clone);
                            }
                        }
                    }
                })
                .await;
            }
            Some(Err(err)) => {
                // Warm session does not support native rollback (e.g. ACP engine): close it and
                // reset stored session so the next turn starts cleanly from the kept transcript.
                close_live_for_removed(&extra_ids, &from_run_id);
                let db_clone = db.clone();
                let acct_clone = engine_account.clone();
                let native_clone = native_conv.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = engine_store::forget_session(&db_clone, &acct_clone, &native_clone);
                    thread_turns::clear_pending_resume(&db_clone, &native_clone);
                })
                .await;
                engine_reset = true;
                note = Some(format!(
                    "Engine context reset to remaining messages ({err})."
                ));
            }
            None => {
                if let Some((engine, session_id, session_folder)) = cutoff.stored_session {
                    let target_folder = if session_folder.is_empty() {
                        cutoff.folder.clone()
                    } else {
                        session_folder
                    };
                    let db_clone = db.clone();
                    let acct_clone = engine_account.clone();
                    let native_clone = native_conv.clone();
                    let prev_msg = cutoff.prev_message_id.clone();
                    let before_turn = cutoff.native_turn_id.clone();
                    let outcome =
                        tokio::task::spawn_blocking(move || -> Result<(bool, bool), String> {
                            if cut_start {
                                let _ = engine_store::forget_session(
                                    &db_clone,
                                    &acct_clone,
                                    &native_clone,
                                );
                                thread_turns::clear_pending_resume(&db_clone, &native_clone);
                                return Ok((true, false));
                            }
                            if engine == "claude" {
                                if let Some(msg_id) = prev_msg.filter(|id| !id.is_empty()) {
                                    thread_turns::write_pending_resume(
                                        &db_clone,
                                        &native_clone,
                                        &PendingNativeResume {
                                            account: acct_clone,
                                            engine,
                                            folder: target_folder,
                                            session: NativeSession {
                                                session_id,
                                                last_turn: None,
                                                last_message: Some(msg_id),
                                                fork: false,
                                            },
                                            rollback_before_turn: None,
                                        },
                                    )?;
                                    return Ok((true, false));
                                }
                            } else if engine == "codex" {
                                if let Some(turn_id) = before_turn.filter(|id| !id.is_empty()) {
                                    thread_turns::write_pending_resume(
                                        &db_clone,
                                        &native_clone,
                                        &PendingNativeResume {
                                            account: acct_clone,
                                            engine,
                                            folder: target_folder,
                                            session: NativeSession {
                                                session_id,
                                                last_turn: None,
                                                last_message: None,
                                                fork: false,
                                            },
                                            rollback_before_turn: Some(turn_id),
                                        },
                                    )?;
                                    return Ok((true, false));
                                }
                            }
                            // Fallback for non-rollback engines or turns without native checkpoints:
                            // drop stored session so the next turn seeds cleanly from kept history.
                            let _ =
                                engine_store::forget_session(&db_clone, &acct_clone, &native_clone);
                            thread_turns::clear_pending_resume(&db_clone, &native_clone);
                            Ok((false, true))
                        })
                        .await
                        .map_err(|error| error.to_string())??;
                    engine_rolled_back = outcome.0;
                    engine_reset = outcome.1;
                }
            }
        }
    }

    Ok(ConversationTruncateResult {
        conversation_id: conversation,
        removed_turns,
        remaining_turns,
        engine_rolled_back,
        engine_reset,
        note,
    })
}
