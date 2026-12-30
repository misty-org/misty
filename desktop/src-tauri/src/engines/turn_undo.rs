//! Undo a whole assistant turn: previews and restores every file changed in that turn (including
//! lent folders), reverts tracked Space Library artifacts, and rolls back native engine session
//! state when the engine supports it, persisting the undo record across restarts.

use std::path::Path;

use misty_agents::engine::adapter::{NativeSession, RollbackTarget};
use misty_agents::engine::TurnId;
use misty_core::storage::store::Store;
use reqwest::Method;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, State, Webview};

use crate::app::runtime::MistyRuntime;
use crate::server_api::{segment, ServerError};

use super::thread_turns::{self, ArtifactRecord, PendingNativeResume, TurnRecord, ARTIFACTS, TURN};
use super::{runs, store, tickets};

#[path = "turn_undo_files.rs"]
mod files;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnUndoStatusItem {
    pub run_id: String,
    pub turn_number: u64,
    pub file_count: usize,
    pub artifact_count: usize,
    pub reverted_at_ms: Option<i64>,
    pub engine_rolled_back: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnUndoFilePreview {
    pub path: String,
    pub relative: String,
    pub place: &'static str,
    pub action: &'static str,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub later_turns_affected: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnUndoArtifactPreview {
    pub id: String,
    pub space_id: String,
    pub before_version: u64,
    pub after_version: u64,
    pub action: &'static str,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnUndoPreview {
    pub conversation_id: String,
    pub run_id: String,
    pub turn_number: u64,
    pub folder: String,
    pub already_reverted: bool,
    pub reverted_at_ms: Option<i64>,
    pub can_undo: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,
    pub files: Vec<TurnUndoFilePreview>,
    pub artifacts: Vec<TurnUndoArtifactPreview>,
    pub can_rollback_engine: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnUndoItemFailure {
    pub path: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnUndoResult {
    pub conversation_id: String,
    pub run_id: String,
    pub turn_number: u64,
    pub folder: String,
    pub reverted_at_ms: i64,
    pub restored_files: Vec<String>,
    pub skipped_files: Vec<TurnUndoItemFailure>,
    pub failed_files: Vec<TurnUndoItemFailure>,
    pub reverted_artifacts: Vec<String>,
    pub failed_artifacts: Vec<TurnUndoItemFailure>,
    pub engine_rolled_back: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_rollback_note: Option<String>,
}

fn engine_rollback_info(
    db: &Store,
    dir: &Path,
    account: &str,
    conversation_id: &str,
    record: &TurnRecord,
) -> (bool, Option<String>) {
    let Some((engine, session_id, _)) =
        store::latest_session_for_chat(db, account, conversation_id)
    else {
        return (false, None);
    };
    if session_id.is_empty() {
        return (false, Some(engine));
    }
    if engine != "claude" && engine != "codex" {
        return (false, Some(engine));
    }
    if record.n <= 1 {
        return (true, Some(engine));
    }
    let supported = if engine == "codex" {
        record
            .native_turn_id
            .as_deref()
            .is_some_and(|id| !id.is_empty())
    } else {
        let prev: TurnRecord =
            thread_turns::read_json(&dir.join((record.n - 1).to_string()).join(TURN));
        prev.native_message_id
            .as_deref()
            .is_some_and(|id| !id.is_empty())
    };
    (supported, Some(engine))
}

#[tauri::command]
pub async fn turn_undo_status(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
) -> Result<Vec<TurnUndoStatusItem>, String> {
    let account = thread_turns::window_account(&webview)?;
    let db = state.environment.store();
    let dir = thread_turns::turns_dir(&db, &conversation_id)?;
    let owner = account.clone();
    let items = tokio::task::spawn_blocking(move || {
        let state = thread_turns::progress(&dir);
        if state.last == 0 {
            return Ok::<_, String>(Vec::new());
        }
        if !thread_turns::owned_by(&dir, &account, state.last) {
            return Err("This thread isn't yours.".into());
        }
        let mut out = Vec::new();
        for n in 1..=state.last {
            let turn_dir = dir.join(n.to_string());
            let record: TurnRecord = thread_turns::read_json(&turn_dir.join(TURN));
            if record.n != n || record.run_id.is_empty() {
                continue;
            }
            let artifacts: Vec<ArtifactRecord> = thread_turns::read_json(&turn_dir.join(ARTIFACTS));
            out.push(TurnUndoStatusItem {
                run_id: record.run_id,
                turn_number: n,
                file_count: record.files.len(),
                artifact_count: artifacts.len(),
                reverted_at_ms: record.reverted_at_ms,
                engine_rolled_back: record.engine_rolled_back,
            });
        }
        Ok(out)
    })
    .await
    .map_err(|error| error.to_string())??;
    if thread_turns::window_account(&webview)? != owner {
        return Err("This thread isn't yours.".into());
    }
    Ok(items)
}

#[tauri::command]
pub async fn turn_undo_preview(
    app: AppHandle,
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
    run_id: String,
) -> Result<TurnUndoPreview, String> {
    let account = thread_turns::window_account(&webview)?;
    let db = state.environment.store();
    let dir = thread_turns::turns_dir(&db, &conversation_id)?;
    let owner = account.clone();
    let lock = thread_turns::thread_lock(&conversation_id);
    let _held = lock.lock().await;
    let running = runs::has_live_turn(&account, &conversation_id);

    let preview = tokio::task::spawn_blocking(move || -> Result<TurnUndoPreview, String> {
        let progress = thread_turns::progress(&dir);
        if !thread_turns::owned_by(&dir, &account, progress.last) {
            return Err("This thread isn't yours.".into());
        }
        let Some((n, record)) = files::find_turn(&dir, &run_id) else {
            return Err("No pre-turn snapshot was captured for this turn on this computer.".into());
        };
        let turn_dir = dir.join(n.to_string());
        let file_previews = files::preview_files(
            &app,
            &db,
            &account,
            &conversation_id,
            &dir,
            n,
            progress.last,
            &record,
        );
        let artifacts: Vec<TurnUndoArtifactPreview> =
            thread_turns::read_json::<Vec<ArtifactRecord>>(&turn_dir.join(ARTIFACTS))
                .into_iter()
                .map(|artifact| TurnUndoArtifactPreview {
                    id: artifact.id,
                    space_id: artifact.space,
                    before_version: artifact.before,
                    after_version: artifact.after,
                    action: if artifact.before > 0 {
                        "restore_version"
                    } else {
                        "delete"
                    },
                })
                .collect();

        let (can_rollback_engine, engine) =
            engine_rollback_info(&db, &dir, &account, &conversation_id, &record);
        let ready_files = file_previews
            .iter()
            .filter(|item| item.status == "ready")
            .count();
        let has_anything = ready_files > 0 || !artifacts.is_empty() || can_rollback_engine;
        let already_reverted = record.reverted_at_ms.is_some();

        let blocked_reason = if running {
            Some("Wait for the current turn to finish before undoing.".into())
        } else if already_reverted {
            Some("This turn has already been undone.".into())
        } else if !has_anything {
            Some("There is nothing left from this turn to restore.".into())
        } else {
            None
        };

        Ok(TurnUndoPreview {
            conversation_id,
            run_id,
            turn_number: n,
            folder: record.folder,
            already_reverted,
            reverted_at_ms: record.reverted_at_ms,
            can_undo: blocked_reason.is_none(),
            blocked_reason,
            files: file_previews,
            artifacts,
            can_rollback_engine,
            engine,
        })
    })
    .await
    .map_err(|error| error.to_string())??;

    if thread_turns::window_account(&webview)? != owner {
        return Err("This thread isn't yours.".into());
    }
    Ok(preview)
}

#[tauri::command]
pub async fn turn_undo_apply(
    app: AppHandle,
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
    run_id: String,
    revert_artifacts: Option<bool>,
    rollback_engine: Option<bool>,
) -> Result<TurnUndoResult, String> {
    let account = thread_turns::window_account(&webview)?;
    let db = state.environment.store();
    let dir = thread_turns::turns_dir(&db, &conversation_id)?;
    let owner = account.clone();
    let lock = thread_turns::thread_lock(&conversation_id);
    let _held = lock.lock().await;

    if runs::has_live_turn(&account, &conversation_id) {
        return Err("Wait for the current turn to finish before undoing.".into());
    }

    let (
        turn_number,
        folder,
        restored_files,
        skipped_files,
        failed_files,
        artifacts_to_revert,
        rollback_plan,
    ) = {
        let app_clone = app.clone();
        let db_clone = db.clone();
        let dir_clone = dir.clone();
        let account_clone = account.clone();
        let conv_clone = conversation_id.clone();
        let run_clone = run_id.clone();
        tokio::task::spawn_blocking(move || -> Result<_, String> {
            let progress = thread_turns::progress(&dir_clone);
            if !thread_turns::owned_by(&dir_clone, &account_clone, progress.last) {
                return Err("This thread isn't yours.".into());
            }
            let Some((n, record)) = files::find_turn(&dir_clone, &run_clone) else {
                return Err(
                    "No pre-turn snapshot was captured for this turn on this computer.".into(),
                );
            };
            if record.reverted_at_ms.is_some() {
                return Err("This turn has already been undone.".into());
            }

            let turn_dir = dir_clone.join(n.to_string());
            let (restored, skipped, failed) = files::restore_turn_files(
                &app_clone,
                &db_clone,
                &account_clone,
                &conv_clone,
                &turn_dir,
                &record,
            );
            let artifacts: Vec<ArtifactRecord> = thread_turns::read_json(&turn_dir.join(ARTIFACTS));
            let prev_message_id = if n > 1 {
                let prev: TurnRecord =
                    thread_turns::read_json(&dir_clone.join((n - 1).to_string()).join(TURN));
                prev.native_message_id
            } else {
                None
            };
            let stored_session =
                store::latest_session_for_chat(&db_clone, &account_clone, &conv_clone);

            Ok((
                n,
                record.folder,
                restored,
                skipped,
                failed,
                artifacts,
                (record.native_turn_id, prev_message_id, stored_session),
            ))
        })
        .await
        .map_err(|error| error.to_string())??
    };

    let mut reverted_artifacts: Vec<String> = Vec::new();
    let mut failed_artifacts: Vec<TurnUndoItemFailure> = Vec::new();
    if revert_artifacts.unwrap_or(true) && !artifacts_to_revert.is_empty() {
        match crate::server_api::active() {
            Ok(server) => {
                for artifact in &artifacts_to_revert {
                    let result = if artifact.before > 0 {
                        let path = format!(
                            "/spaces/{}/artifacts/{}/versions/{}/restore",
                            segment(&artifact.space),
                            segment(&artifact.id),
                            artifact.before
                        );
                        server.request(Method::POST, &path, Some(json!({}))).await
                    } else {
                        let path = format!(
                            "/spaces/{}/artifacts/{}",
                            segment(&artifact.space),
                            segment(&artifact.id)
                        );
                        server.request(Method::DELETE, &path, None).await
                    };
                    match result {
                        Ok(answer) if (200..300).contains(&answer.status) => {
                            reverted_artifacts.push(artifact.id.clone());
                        }
                        Ok(answer) => {
                            let err = ServerError::of_answer(answer.status, &answer.body);
                            failed_artifacts.push(TurnUndoItemFailure {
                                path: artifact.id.clone(),
                                reason: err.message,
                            });
                        }
                        Err(error) => {
                            failed_artifacts.push(TurnUndoItemFailure {
                                path: artifact.id.clone(),
                                reason: error.message,
                            });
                        }
                    }
                }
            }
            Err(error) => {
                for artifact in &artifacts_to_revert {
                    failed_artifacts.push(TurnUndoItemFailure {
                        path: artifact.id.clone(),
                        reason: error.clone(),
                    });
                }
            }
        }
    }

    let mut engine_rolled_back = false;
    let mut engine_rollback_note: Option<String> = None;
    if rollback_engine.unwrap_or(true) {
        let (native_turn_id, prev_message_id, stored_session) = rollback_plan;
        let target = if turn_number <= 1 {
            RollbackTarget::ThreadStart
        } else {
            RollbackTarget::BeforeTurn {
                turn: TurnId::from(run_id.as_str()),
                native_turn: native_turn_id.clone(),
                native_message: prev_message_id.clone(),
            }
        };

        let rolled_back = match stored_session.as_ref() {
            Some((engine, _, _)) => {
                tickets::rollback(&account, &conversation_id, engine, target).await
            }
            None => None,
        };
        if let Some(result) = rolled_back {
            match result {
                Ok(snapshot) => {
                    engine_rolled_back = true;
                    let db_clone = db.clone();
                    let account_clone = account.clone();
                    let conv_clone = conversation_id.clone();
                    let folder_clone = folder.clone();
                    let engine_name = stored_session.as_ref().map(|(e, _, _)| e.clone());
                    let _ = tokio::task::spawn_blocking(move || match snapshot.native {
                        None => {
                            let _ = store::forget_session(&db_clone, &account_clone, &conv_clone);
                            thread_turns::clear_pending_resume(&db_clone, &conv_clone);
                        }
                        Some(native) => {
                            if let Some(engine) = engine_name {
                                let _ = store::keep_run_session(
                                    &db_clone,
                                    &account_clone,
                                    &conv_clone,
                                    &engine,
                                    &folder_clone,
                                    &native.session_id,
                                );
                                if engine == "claude" && native.last_message.is_some() {
                                    let _ = thread_turns::write_pending_resume(
                                        &db_clone,
                                        &conv_clone,
                                        &PendingNativeResume {
                                            account: account_clone,
                                            engine,
                                            folder: folder_clone,
                                            session: native,
                                            rollback_before_turn: None,
                                        },
                                    );
                                } else {
                                    thread_turns::clear_pending_resume(&db_clone, &conv_clone);
                                }
                            }
                        }
                    })
                    .await;
                }
                Err(error) => {
                    engine_rollback_note = Some(error);
                }
            }
        } else if let Some((engine, session_id, session_folder)) = stored_session {
            let target_folder = if session_folder.is_empty() {
                folder.clone()
            } else {
                session_folder
            };
            let db_clone = db.clone();
            let account_clone = account.clone();
            let conv_clone = conversation_id.clone();
            let persisted = tokio::task::spawn_blocking(move || -> Result<bool, String> {
                if turn_number <= 1 {
                    let _ = store::forget_session(&db_clone, &account_clone, &conv_clone);
                    thread_turns::clear_pending_resume(&db_clone, &conv_clone);
                    return Ok(true);
                }
                if engine == "claude" {
                    if let Some(prev_msg) = prev_message_id.filter(|id| !id.is_empty()) {
                        thread_turns::write_pending_resume(
                            &db_clone,
                            &conv_clone,
                            &PendingNativeResume {
                                account: account_clone,
                                engine,
                                folder: target_folder,
                                session: NativeSession {
                                    session_id,
                                    last_turn: None,
                                    last_message: Some(prev_msg),
                                    fork: false,
                                },
                                rollback_before_turn: None,
                            },
                        )?;
                        return Ok(true);
                    }
                } else if engine == "codex" {
                    if let Some(before_turn) = native_turn_id.filter(|id| !id.is_empty()) {
                        thread_turns::write_pending_resume(
                            &db_clone,
                            &conv_clone,
                            &PendingNativeResume {
                                account: account_clone,
                                engine,
                                folder: target_folder,
                                session: NativeSession {
                                    session_id,
                                    last_turn: None,
                                    last_message: None,
                                    fork: false,
                                },
                                rollback_before_turn: Some(before_turn),
                            },
                        )?;
                        return Ok(true);
                    }
                }
                Ok(false)
            })
            .await
            .map_err(|error| error.to_string())?;
            match persisted {
                Ok(true) => engine_rolled_back = true,
                Ok(false) => {}
                Err(error) => engine_rollback_note = Some(error),
            }
        }
    }

    let anything_changed =
        !restored_files.is_empty() || !reverted_artifacts.is_empty() || engine_rolled_back;
    let has_failures = !failed_files.is_empty() || !failed_artifacts.is_empty();
    if !anything_changed && has_failures {
        let mut details: Vec<String> = Vec::new();
        for item in failed_files.iter().chain(failed_artifacts.iter()).take(3) {
            details.push(format!("{}: {}", item.path, item.reason));
        }
        return Err(format!(
            "Couldn't restore this turn: {}",
            details.join("; ")
        ));
    }
    if !anything_changed && !has_failures {
        if let Some(note) = engine_rollback_note {
            return Err(format!("Couldn't roll back this turn: {note}"));
        }
        if !skipped_files.is_empty() {
            let first = &skipped_files[0];
            return Err(format!(
                "No files could be restored ({}: {}).",
                first.path, first.reason
            ));
        }
        return Err("Nothing from this turn could be restored.".into());
    }

    let reverted_at_ms = thread_turns::now_ms();
    {
        let dir_clone = dir.clone();
        let restored_clone = restored_files.clone();
        let reverted_artifacts_clone = reverted_artifacts.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let turn_path = dir_clone.join(turn_number.to_string()).join(TURN);
            let mut record: TurnRecord = thread_turns::read_json(&turn_path);
            if record.n == turn_number {
                record.reverted_at_ms = Some(reverted_at_ms);
                record.reverted_files = restored_clone;
                record.reverted_artifacts = reverted_artifacts_clone;
                record.engine_rolled_back = engine_rolled_back;
                thread_turns::write_json(&turn_path, &record)?;
            }
            Ok(())
        })
        .await
        .map_err(|error| error.to_string())??;
    }

    if thread_turns::window_account(&webview)? != owner {
        return Err("This thread isn't yours.".into());
    }

    Ok(TurnUndoResult {
        conversation_id,
        run_id,
        turn_number,
        folder,
        reverted_at_ms,
        restored_files,
        skipped_files,
        failed_files,
        reverted_artifacts,
        failed_artifacts,
        engine_rolled_back,
        engine_rollback_note,
    })
}
