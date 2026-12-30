//! Fork a conversation from any finished reply: invokes the native engine fork path for Claude
//! and Codex when eligible (persisting deferred native fork metadata so forks survive restarts),
//! and cleanly reports seeded-history fallback when switching engines, hosts, or using engines
//! without native session fork.

use std::path::Path;

use misty_agents::engine::adapter::{ForkInput, NativeSession};
use misty_agents::engine::{ThreadId, TurnId};
use serde::{Deserialize, Serialize};
use tauri::{State, Webview};

use crate::app::runtime::MistyRuntime;

use super::thread_turns::{self, PendingNativeResume};
use super::{live_runs, store};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadForkRequest {
    pub source_conversation_id: String,
    pub target_conversation_id: String,
    pub source_engine: String,
    pub target_engine: String,
    pub source_folder: String,
    pub target_folder: String,
    pub at_run_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadForkResult {
    /// `"native_immediate"` (Codex forked immediately into `engine_sessions`),
    /// `"native_on_next_turn"` (Claude or cold Codex deferred fork persisted to `native_resume.json`),
    /// or `"seeded"` (transcript history will seed the new engine session on its first message).
    pub mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_turn_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadForkCapabilities {
    pub has_native_session: bool,
    pub supports_native_fork: bool,
    pub supports_cross_folder_native_fork: bool,
}

fn is_remote_folder(folder: &str) -> bool {
    folder.starts_with("device:") || folder.starts_with("ssh:")
}

#[tauri::command]
pub async fn thread_fork_capabilities(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
    engine: String,
    folder: String,
) -> Result<ThreadForkCapabilities, String> {
    let account = thread_turns::window_account(&webview)?;
    let _ = super::chat_folder::folder_name(&conversation_id)?;
    let supports_native_fork = engine == "claude" || engine == "codex";
    let supports_cross_folder_native_fork = engine == "codex";
    if !supports_native_fork || is_remote_folder(&folder) {
        return Ok(ThreadForkCapabilities {
            has_native_session: false,
            supports_native_fork,
            supports_cross_folder_native_fork,
        });
    }
    if live_runs::native_session_of(&account, &conversation_id, &engine).is_some() {
        return Ok(ThreadForkCapabilities {
            has_native_session: true,
            supports_native_fork,
            supports_cross_folder_native_fork,
        });
    }
    let db = state.environment.store();
    let has_native_session = tokio::task::spawn_blocking(move || {
        store::session(&db, &account, &conversation_id, &engine, &folder).is_some()
            || store::session_for_chat(&db, &account, &conversation_id, &engine).is_some()
    })
    .await
    .map_err(|error| error.to_string())?;
    Ok(ThreadForkCapabilities {
        has_native_session,
        supports_native_fork,
        supports_cross_folder_native_fork,
    })
}

#[tauri::command]
pub async fn thread_fork_prepare(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    request: ThreadForkRequest,
) -> Result<ThreadForkResult, String> {
    let account = thread_turns::window_account(&webview)?;
    let owner = account.clone();
    let _ = super::chat_folder::folder_name(&request.source_conversation_id)?;
    let _ = super::chat_folder::folder_name(&request.target_conversation_id)?;
    if request.source_conversation_id == request.target_conversation_id {
        return Err("A forked conversation must have its own ID.".into());
    }

    let db = state.environment.store();
    let source_remote = is_remote_folder(&request.source_folder);
    let target_remote = is_remote_folder(&request.target_folder);

    // Clear any stale native resume metadata on the target before deciding fork mode.
    {
        let db_clone = db.clone();
        let target_conv = request.target_conversation_id.clone();
        let _ = tokio::task::spawn_blocking(move || {
            thread_turns::clear_pending_resume(&db_clone, &target_conv);
        })
        .await;
    }

    if source_remote || target_remote {
        return Ok(ThreadForkResult {
            mode: "seeded",
            native_session_id: None,
            native_turn_id: None,
            native_message_id: None,
            note: Some("Cross-computer forks continue from the copied transcript history.".into()),
        });
    }

    // Verify both folders belong to this account's linked projects when provided.
    {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let source_folder = request.source_folder.clone();
        let target_folder = request.target_folder.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            for folder in [&source_folder, &target_folder] {
                if folder.is_empty() {
                    continue;
                }
                let path = Path::new(folder);
                if !path.is_absolute()
                    || !store::is_linked(&db_clone, &account_clone, path).unwrap_or(false)
                {
                    return Err("Only linked folders can be used for a forked thread.".into());
                }
            }
            Ok(())
        })
        .await
        .map_err(|error| error.to_string())??;
    }

    let same_engine = request.source_engine == request.target_engine;
    let engine = request.target_engine.as_str();
    if !same_engine || (engine != "claude" && engine != "codex") {
        return Ok(ThreadForkResult {
            mode: "seeded",
            native_session_id: None,
            native_turn_id: None,
            native_message_id: None,
            note: Some(if !same_engine {
                "Switching engines seeds the new conversation with the transcript up to this reply."
                    .into()
            } else {
                "This engine doesn't support native session fork; continuing from copied transcript history.".into()
            }),
        });
    }

    // Claude resolves --resume session files by working directory, so native Claude fork requires
    // the same checkout folder; a new worktree cleanly uses seeded transcript history instead.
    let same_folder = thread_turns::folders_match(&request.source_folder, &request.target_folder);
    if engine == "claude" && !same_folder {
        return Ok(ThreadForkResult {
            mode: "seeded",
            native_session_id: None,
            native_turn_id: None,
            native_message_id: None,
            note: Some(
                "Forking Claude into a new worktree seeds the new session with the transcript up to this reply.".into(),
            ),
        });
    }

    // Resolve source native session ID and checkpoint IDs for `at_run_id`.
    let warm_session = live_runs::native_session_of(
        &account,
        &request.source_conversation_id,
        &request.source_engine,
    );
    let (stored_session, native_turn_id, native_message_id) = {
        let db_clone = db.clone();
        let account_clone = account.clone();
        let source_conv = request.source_conversation_id.clone();
        let source_engine = request.source_engine.clone();
        let source_folder = request.source_folder.clone();
        let at_run_id = request.at_run_id.clone();
        tokio::task::spawn_blocking(move || {
            let stored = store::session(
                &db_clone,
                &account_clone,
                &source_conv,
                &source_engine,
                &source_folder,
            )
            .or_else(|| {
                store::session_for_chat(&db_clone, &account_clone, &source_conv, &source_engine)
                    .map(|(id, _)| id)
            });
            let ids = at_run_id.as_deref().and_then(|run_id| {
                thread_turns::native_ids_for_run(&db_clone, &source_conv, run_id)
            });
            let (native_turn, native_message) = match ids {
                Some((_, turn_id, msg_id)) => (turn_id, msg_id),
                None => (None, None),
            };
            (stored, native_turn, native_message)
        })
        .await
        .map_err(|error| error.to_string())?
    };

    let Some(source_session_id) = warm_session.or(stored_session).filter(|id| !id.is_empty())
    else {
        return Ok(ThreadForkResult {
            mode: "seeded",
            native_session_id: None,
            native_turn_id: None,
            native_message_id: None,
            note: Some(
                "No native engine session was saved for this thread yet; continuing from transcript history.".into(),
            ),
        });
    };

    if engine == "codex" {
        let fork_input = ForkInput {
            at: request.at_run_id.as_deref().map(TurnId::from),
            native_turn: native_turn_id.clone(),
            target_thread: ThreadId::from(request.target_conversation_id.as_str()),
            target_folder: Some(request.target_folder.clone()),
        };
        if let Some(forked) = live_runs::fork(
            &account,
            &request.source_conversation_id,
            "codex",
            fork_input,
        )
        .await
        {
            match forked {
                Ok(native) => {
                    let db_clone = db.clone();
                    let account_clone = account.clone();
                    let target_conv = request.target_conversation_id.clone();
                    let target_folder = request.target_folder.clone();
                    let new_id = native.session_id.clone();
                    tokio::task::spawn_blocking(move || {
                        store::keep_run_session(
                            &db_clone,
                            &account_clone,
                            &target_conv,
                            "codex",
                            &target_folder,
                            &new_id,
                        )
                    })
                    .await
                    .map_err(|error| error.to_string())??;

                    if thread_turns::window_account(&webview)? != owner {
                        return Err("This thread isn't yours.".into());
                    }
                    return Ok(ThreadForkResult {
                        mode: "native_immediate",
                        native_session_id: Some(native.session_id),
                        native_turn_id,
                        native_message_id: None,
                        note: None,
                    });
                }
                Err(error) => {
                    return Err(format!("Codex couldn't fork this session: {error}"));
                }
            }
        }

        // Cold Codex session (e.g. after app restart): persist deferred native fork so the
        // Codex adapter calls `thread/fork` during handshake on the forked thread's first turn.
        let pending = PendingNativeResume {
            account: account.clone(),
            engine: "codex".into(),
            folder: request.target_folder.clone(),
            session: NativeSession {
                session_id: source_session_id.clone(),
                last_turn: native_turn_id.clone(),
                last_message: None,
                fork: true,
            },
            rollback_before_turn: None,
        };
        let db_clone = db.clone();
        let target_conv = request.target_conversation_id.clone();
        tokio::task::spawn_blocking(move || {
            thread_turns::write_pending_resume(&db_clone, &target_conv, &pending)
        })
        .await
        .map_err(|error| error.to_string())??;

        if thread_turns::window_account(&webview)? != owner {
            return Err("This thread isn't yours.".into());
        }
        return Ok(ThreadForkResult {
            mode: "native_on_next_turn",
            native_session_id: Some(source_session_id),
            native_turn_id,
            native_message_id: None,
            note: None,
        });
    }

    // Claude native fork: uses warm adapter `fork` when available, otherwise constructs the exact
    // same `NativeSession { fork: true, last_message }` and persists it so it survives restart.
    let fork_input = ForkInput {
        at: request.at_run_id.as_deref().map(TurnId::from),
        native_turn: native_message_id.clone(),
        target_thread: ThreadId::from(request.target_conversation_id.as_str()),
        target_folder: Some(request.target_folder.clone()),
    };
    let native = match live_runs::fork(
        &account,
        &request.source_conversation_id,
        "claude",
        fork_input,
    )
    .await
    {
        Some(Ok(native)) => native,
        Some(Err(error)) => {
            return Err(format!("Claude couldn't fork this session: {error}"));
        }
        None => NativeSession {
            session_id: source_session_id,
            last_turn: request.at_run_id.clone(),
            last_message: native_message_id.clone(),
            fork: true,
        },
    };
    let native_session_id = native.session_id.clone();
    let pending = PendingNativeResume {
        account: account.clone(),
        engine: "claude".into(),
        folder: request.target_folder.clone(),
        session: native,
        rollback_before_turn: None,
    };
    let db_clone = db.clone();
    let target_conv = request.target_conversation_id.clone();
    tokio::task::spawn_blocking(move || {
        thread_turns::write_pending_resume(&db_clone, &target_conv, &pending)
    })
    .await
    .map_err(|error| error.to_string())??;

    if thread_turns::window_account(&webview)? != owner {
        return Err("This thread isn't yours.".into());
    }
    Ok(ThreadForkResult {
        mode: "native_on_next_turn",
        native_session_id: Some(native_session_id),
        native_turn_id,
        native_message_id,
        note: None,
    })
}
