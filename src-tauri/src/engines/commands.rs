use tauri::State;

use crate::app::runtime::MistyRuntime;

use super::support::EngineState;
use super::{store, EngineInfo};

pub(super) fn person_window<R: tauri::Runtime>(webview: &tauri::Webview<R>) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only a profile's window can do this.".into())
    }
}

pub(super) fn space_key(space: &str) -> Result<String, String> {
    let key = space.trim();
    if key.is_empty() || key.len() > 200 || key.chars().any(char::is_control) {
        return Err("That Space can't have folders.".into());
    }
    Ok(key.to_string())
}

pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn engines_list(webview: tauri::Webview) -> Result<Vec<EngineInfo>, String> {
    person_window(&webview)?;
    Ok(super::list().await)
}

#[tauri::command]
pub async fn engine_models<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: String,
) -> Result<Vec<super::EngineModel>, String> {
    person_window(&webview)?;
    if !super::is_engine(&engine) {
        return Err("That engine has no adapter.".into());
    }
    Ok(super::models(&engine).await)
}

pub fn allow_linked_folders(db: &storage::store::Store) {
    for folder in store::all_folders(db).unwrap_or_default() {
        ::files::allow_linked_folder(&folder);
    }
}

#[tauri::command]
pub async fn engine_catalog<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    account: String,
    engine: String,
    folder: String,
) -> Result<super::catalog::Catalog, String> {
    person_window(&webview)?;
    if !super::is_engine(&engine) {
        return Err("That engine has no adapter.".into());
    }
    let db = state.environment.store();
    blocking(move || {
        let home = dirs::home_dir().ok_or("Misty can't find your home folder.")?;
        let folder = std::path::PathBuf::from(folder);
        let project = (!folder.as_os_str().is_empty()
            && folder.is_absolute()
            && store::is_linked(&db, &account, &folder).unwrap_or(false))
        .then_some(folder);
        Ok(super::catalog::catalog_for(
            &engine,
            &home,
            project.as_deref(),
        ))
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeConnector {
    engine: &'static str,
    id: String,
    name: String,
    on: bool,
}

async fn codex_apps() -> Result<Vec<NativeConnector>, String> {
    let command = super::codex_rpc::chat_command(None)
        .await
        .map_err(|error| error.to_string())?;
    let mut rpc =
        super::codex_rpc::Session::start(command, true, std::time::Duration::from_secs(60))
            .await
            .map_err(|error| error.to_string())?;
    let installed = rpc
        .call("app/installed", serde_json::json!({}))
        .await
        .map_err(|error| error.to_string());
    rpc.stop().await;
    Ok(installed?["apps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|app| {
            let id = app["id"].as_str()?.to_owned();
            let name = app["runtimeName"]
                .as_str()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or(&id)
                .to_owned();
            Some(NativeConnector {
                engine: "codex",
                id: format!("codex:{id}"),
                name,
                on: app["enabled"].as_bool().unwrap_or(true),
            })
        })
        .collect())
}

#[tauri::command]
pub async fn engine_native_connectors<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<Vec<NativeConnector>, String> {
    person_window(&webview)?;
    let (claude, codex) = tokio::join!(
        crate::config::engine_runs::claude_account_connectors(),
        codex_apps(),
    );
    let mut found: Vec<NativeConnector> = claude
        .unwrap_or_default()
        .into_iter()
        .map(|connector| NativeConnector {
            engine: "claude",
            id: format!("claude:{}", connector.name),
            on: connector.state != "off",
            name: connector.name,
        })
        .collect();
    found.extend(codex.unwrap_or_default());
    Ok(found)
}

#[tauri::command]
pub async fn engine_answer_question<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, EngineState>,
    run_id: String,
    request_id: String,
    answers: Option<serde_json::Value>,
) -> Result<(), String> {
    person_window(&webview)?;
    if !super::runs::is_live(&run_id) {
        return Err("That turn has ended.".into());
    }
    super::answer_question(state, run_id, request_id, answers).await
}

#[tauri::command]
pub async fn engine_answer_approval<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    run_id: String,
    request_id: String,
    decision: serde_json::Value,
    by_user: Option<String>,
) -> Result<(), String> {
    person_window(&webview)?;
    if !super::runs::is_live(&run_id) {
        return Err("That turn has ended.".into());
    }
    let by = answerer(by_user.as_deref());
    if super::acp_core::owns(&run_id) {
        return super::acp_core::answer_approval(&run_id, &request_id, decision, by).await;
    }
    if super::codex_core::owns(&run_id) {
        return super::codex_core::answer_approval(&run_id, &request_id, decision, by).await;
    }
    if !super::claude_core::owns(&run_id) {
        return Err("That turn has ended.".into());
    }
    super::claude_core::answer_approval(&run_id, &request_id, decision, by).await
}

pub(crate) fn answerer(by_user: Option<&str>) -> Option<&str> {
    by_user.map(str::trim).filter(|id| {
        !id.is_empty()
            && id.len() <= 128
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    })
}

#[tauri::command]
pub async fn engine_steer<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    run_id: String,
    text: String,
    message_id: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    let text = text.trim().to_owned();
    if text.is_empty() || !super::runs::is_live(&run_id) {
        return Ok(false);
    }
    if let Some(steered) = super::claude_core::steer(&run_id, text.clone(), &message_id).await {
        return steered;
    }
    if let Some(steered) = super::codex_core::steer(&run_id, text.clone(), &message_id).await {
        return steered;
    }
    super::acp_core::steer(&run_id, text, &message_id)
        .await
        .unwrap_or(Ok(false))
}

#[tauri::command]
pub async fn engine_force_stop<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    run_id: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    Ok(super::core_runner::force_stop(&run_id))
}

#[tauri::command]
pub async fn engine_stop_unresponsive<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    run_id: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    Ok(super::core_runner::unresponsive(&run_id))
}

#[tauri::command]
pub async fn engine_always_grants<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    channel: String,
) -> Result<Vec<super::always_grants::AlwaysGrant>, String> {
    person_window(&webview)?;
    Ok(super::always_grants::list(channel.trim(), account.trim()))
}

#[tauri::command]
pub async fn engine_always_grant_remove<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    channel: String,
    engine: String,
    kind: engine::approvals::RequestKind,
    rule: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    Ok(super::always_grants::remove(
        channel.trim(),
        account.trim(),
        &engine,
        kind,
        &rule,
    ))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDecided {
    pub review: super::PlanReview,
    pub native: bool,
    pub continue_in_auto: bool,
}

#[tauri::command]
pub async fn engine_plan_respond<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, EngineState>,
    plan_id: String,
    revision: Option<i64>,
    decision: super::plan_review::PlanDecision,
    feedback: Option<String>,
) -> Result<PlanDecided, String> {
    person_window(&webview)?;
    let revision = match revision {
        Some(revision) => revision,
        None => {
            super::plan_review::latest_revision(&state.db, &plan_id)?.ok_or("That plan is gone.")?
        }
    };
    let review = super::plan_review::get_review(&state.db, &plan_id, revision)?
        .ok_or("That plan is gone.")?;
    if review.review_kind == super::PlanReviewKind::NativeRequest {
        let outcome =
            super::respond_plan_review(state, plan_id, revision, decision, feedback).await?;
        let review = match outcome {
            super::PlanRespondOutcome::Applied { review }
            | super::PlanRespondOutcome::Conflict { review } => review,
        };
        return Ok(PlanDecided {
            review,
            native: true,
            continue_in_auto: false,
        });
    }
    let db = std::sync::Arc::clone(&state.db);
    let review = blocking(move || {
        match super::plan_review::submit_decision(
            &db,
            &plan_id,
            revision,
            decision,
            feedback.as_deref(),
        )? {
            super::plan_review::SubmitOutcome::Conflict(review) => return Ok(*review),
            super::plan_review::SubmitOutcome::Claimed { .. } => {}
        }
        super::plan_review::mark_applied(&db, &plan_id, revision, decision)?;
        super::plan_review::get_review(&db, &plan_id, revision)?
            .ok_or_else(|| "That plan is gone.".to_string())
    })
    .await?;
    Ok(PlanDecided {
        continue_in_auto: decision == super::plan_review::PlanDecision::Approve,
        review,
        native: false,
    })
}

#[tauri::command]
pub async fn engine_settings_get<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<super::support::settings::AppSettings, String> {
    person_window(&webview)?;
    blocking(super::support::settings::read_settings).await
}

#[tauri::command]
pub async fn engine_settings_set<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    settings: super::support::settings::AppSettings,
) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || super::support::settings::write_settings(&settings)).await
}

async fn chat_context(
    state: &State<'_, MistyRuntime>,
    account: String,
    conversation: String,
    engine: String,
    folder: String,
    args: String,
) -> Result<super::slash::Context, String> {
    let db = state.environment.store();
    let (folder, session) = {
        let db = db.clone();
        let (account, conversation, engine) =
            (account.clone(), conversation.clone(), engine.clone());
        blocking(move || {
            let folder = std::path::PathBuf::from(folder);
            let linked = !folder.as_os_str().is_empty()
                && folder.is_absolute()
                && store::is_linked(&db, &account, &folder).unwrap_or(false);
            let session = linked
                .then(|| {
                    store::session(
                        &db,
                        &account,
                        &conversation,
                        &engine,
                        &folder.to_string_lossy(),
                    )
                })
                .flatten();
            Ok((linked.then_some(folder), session))
        })
        .await?
    };
    Ok(super::slash::Context {
        engine,
        account,
        conversation,
        folder,
        session,
        args: args.trim().to_string(),
        db,
    })
}

#[tauri::command]
pub async fn engine_context_usage<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
    engine: String,
    folder: String,
) -> Result<Option<super::slash::claude::ContextBreakdown>, String> {
    person_window(&webview)?;
    if engine != "claude" {
        return Ok(None);
    }
    if let Some(answer) = super::claude_core::context_usage(&account, &conversation).await {
        return Ok(Some(super::slash::claude::breakdown_of(&answer)));
    }
    let context =
        chat_context(&state, account, conversation, engine, folder, String::new()).await?;
    super::slash::claude::context_breakdown(&context)
        .await
        .map(Some)
}

#[tauri::command]
pub async fn engine_chat_clear<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || store::forget_session(&db, &account, &conversation)).await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSession {
    pub engine: String,
    pub session_id: String,
}

#[tauri::command]
pub async fn engine_chat_session<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
) -> Result<Option<ChatSession>, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || {
        #[cfg(desktop)]
        if super::thread_workspace::is_native_bound(&db, &account, &conversation) {
            return Ok(None);
        }
        Ok(store::chat_session(&db, &account, &conversation)
            .map(|(engine, session_id)| ChatSession { engine, session_id }))
    })
    .await
}

#[tauri::command]
pub async fn engine_chat_adopt<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
    engine: String,
    session_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    if !super::is_engine(&engine) {
        return Err("That engine has no adapter.".into());
    }
    if session_id.is_empty() || session_id.len() > 512 || session_id.chars().any(char::is_control) {
        return Err("That engine session can't be used.".into());
    }
    let db = state.environment.store();
    blocking(move || {
        #[cfg(desktop)]
        let _guard = super::thread_workspace::reserve(&account, &conversation)?;
        #[cfg(desktop)]
        if !super::thread_workspace::allow_adoption(
            &db, &account, &conversation, &engine, &session_id,
        )? {
            return Ok(());
        }
        let folder = super::chat_folder::working_folder(&db, &conversation)?;
        store::forget_session(&db, &account, &conversation)?;
        store::keep_session(
            &db,
            &account,
            &conversation,
            &engine,
            &folder.to_string_lossy(),
            &session_id,
        )
    })
    .await
}

#[derive(serde::Serialize)]
pub struct ThreadFolder {
    pub native: bool,
}

#[tauri::command]
pub async fn thread_folder<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
    thread: String,
    turn: usize,
) -> Result<ThreadFolder, String> {
    person_window(&webview)?;
    if thread.trim().is_empty() || thread == conversation {
        return Err("A thread needs a conversation of its own.".into());
    }
    let db = state.environment.store();
    let found = {
        let (db, account, conversation, thread) = (
            db.clone(),
            account.clone(),
            conversation.clone(),
            thread.clone(),
        );
        blocking(move || {
            let parent = super::chat_folder::current(&db, &conversation);
            let folder = super::chat_folder::start_thread(&db, &account, &conversation, &thread)?;
            let Some(parent) = parent else {
                return Ok(None);
            };
            let parent = parent.to_string_lossy().into_owned();
            Ok(
                store::session(&db, &account, &conversation, "codex", &parent)
                    .map(|session| (parent, folder.to_string_lossy().into_owned(), session)),
            )
        })
        .await?
    };
    let Some((parent, folder, session)) = found else {
        return Ok(ThreadFolder { native: false });
    };
    let Ok(forked) =
        super::codex::fork::fork_at_turn(std::path::Path::new(&parent), &session, turn).await
    else {
        return Ok(ThreadFolder { native: false });
    };
    blocking(move || store::keep_session(&db, &account, &thread, "codex", &folder, &forked))
        .await?;
    Ok(ThreadFolder { native: true })
}

#[tauri::command]
pub async fn engine_thread_popout<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    thread_id: String,
    title: Option<String>,
    url_path: Option<String>,
) -> Result<String, String> {
    person_window(&webview)?;
    let clean_id = thread_id.trim();
    if clean_id.is_empty() || clean_id.len() > 200 || clean_id.chars().any(char::is_control) {
        return Err("Invalid thread ID for pop-out window.".into());
    }
    let slug: String = clean_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(48)
        .collect();
    let label = format!("thread-popout-{slug}");
    use tauri::Manager as _;
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.unminimize();
        let _ = existing.set_focus();
        return Ok(label);
    }
    let path = url_path
        .map(|p| p.trim().trim_start_matches('/').to_owned())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| format!("?popoutThread={clean_id}"));
    let window_title = title
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Misty Thread".into());
    tauri::WebviewWindowBuilder::new(&app, &label, tauri::WebviewUrl::App(path.into()))
        .title(window_title)
        .inner_size(960.0, 720.0)
        .min_inner_size(520.0, 420.0)
        .build()
        .map_err(|err| format!("Couldn't open pop-out thread window: {err}"))?;
    Ok(label)
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
