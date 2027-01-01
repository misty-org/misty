//! Outside agent engines: Claude Code, Codex, and Antigravity and Grok over the Agent Client
//! Protocol. Each is a program the person
//! installed and signed in to; Misty starts it in a linked folder and turns what it reports into
//! the same run events Misty's own agent produces, so one chat shows them all. Misty holds none of
//! their keys and never reads or reuses their sign-in.

pub mod account_profiles;
pub(crate) mod acp_core;
mod acp_session;
pub(crate) mod agent_host;
pub mod background_work;
mod bridge;
pub mod catalog;
pub mod cli_manage;
pub mod extension_repos;
pub(crate) use crate::config::engine_channels as channels;
pub(crate) use misty_agents::starts::*;
pub mod chat_folder;
pub mod chat_media;
pub mod claude;
pub(crate) mod claude_core;
mod codex_app;
pub(crate) mod codex_core;
pub mod codex_goals;
pub(crate) mod codex_rpc;
pub mod commands;
mod folder_answers;
pub mod folder_grant;
pub(crate) mod gate_policy;
pub mod images;
mod item_projection;
#[cfg(windows)]
pub(crate) mod job;
pub mod mcp_apps;
pub mod mcp_manage;
pub mod modes;
pub mod plan_review;
mod reader;
pub mod reported;
pub mod resolve;
mod run_prompt;
pub mod runs;
pub mod skills_secrets;
pub mod slash;
pub(crate) mod space_tools;
pub mod store;
pub mod support;
pub mod thread_fork;
pub mod thread_turns;
pub(crate) mod ticket_start;
pub(crate) mod tickets;
pub mod turn;
pub mod turn_undo;

pub(crate) use misty_agents::starts::registry::kill_process_group;
pub use plan_review::PlanReview;
pub(crate) use plan_review::{PlanApproval, PlanReviewKind};
pub(crate) use reader::{cleanup_staged_files, read_line_capped, LineRead};
pub(crate) use resolve::command_for_binary;

use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub id: String,
    pub name: &'static str,
    pub installed: bool,
    pub version: Option<String>,
    pub supports_images: bool,
    pub supports_worker_worktrees: bool,
    pub supports_top_level_worker_worktrees: bool,
    pub supports_worker_repository_selection: bool,
    pub supports_mcp: bool,
    pub supports_effort: bool,
    pub supports_web_search: bool,
    pub modes: Vec<modes::NamedMode>,
    pub plan: PlanApproval,
}
#[allow(
    clippy::disallowed_methods,
    reason = "resolves an engine's installed program, which lives outside the gate"
)]
pub fn installed(engine_id: &str) -> bool {
    let settings = crate::engines::support::settings::read_settings().unwrap_or_default();
    let bin = engine_bin(&settings, engine_id);
    let path = Path::new(&bin);
    (path.is_absolute() && path.is_file()) || resolve::find_program(&bin).is_some()
}

pub async fn list() -> Vec<EngineInfo> {
    let found = tauri::async_runtime::spawn_blocking(|| {
        list_engines_blocking()
            .into_iter()
            .map(|(info, bin)| {
                let mark = info.installed.then(|| binary_mark(&bin)).flatten();
                (info, bin, mark)
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    futures_util::future::join_all(found.into_iter().map(|(mut info, bin, mark)| async move {
        if info.installed {
            let engine = engine_by_id(&info.id);
            if let Some(version) = probed(&bin, mark) {
                info.version = version;
            } else {
                info.version = resolve::version_of(&bin).await;
                if let Some(engine) = &engine {
                    modes::learn_reported(engine.as_ref(), &bin).await;
                }
                if let Some(mark) = mark {
                    PROBED
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(bin.clone(), (mark, info.version.clone()));
                }
            }
            if let Some(engine) = &engine {
                info.modes = modes::named(engine.as_ref());
            }
        }
        info
    }))
    .await
}

#[allow(
    clippy::disallowed_methods,
    reason = "resolves configured engine binary paths, which live outside the file gate"
)]
fn list_engines_blocking() -> Vec<(EngineInfo, String)> {
    let settings = crate::engines::support::settings::read_settings().unwrap_or_default();
    crate::engines::support::config::ENGINES
        .iter()
        .map(|id| {
            let engine = engine_by_id(id).expect("known engine");
            let bin = engine_bin(&settings, id);
            let path = Path::new(&bin);
            let installed =
                (path.is_absolute() && path.is_file()) || resolve::find_program(&bin).is_some();
            let info = EngineInfo {
                id: id.to_string(),
                name: engine_name(id),
                installed,
                version: None,
                supports_images: engine.supports_images(),
                supports_worker_worktrees: cfg!(desktop)
                    && matches!(*id, "codex" | "claude" | "gemini" | "grok" | "agy"),
                supports_top_level_worker_worktrees: cfg!(desktop)
                    && matches!(*id, "codex" | "claude"),
                supports_worker_repository_selection: cfg!(desktop)
                    && matches!(*id, "codex" | "claude"),
                supports_mcp: engine.supports_mcp(),
                supports_effort: engine.supports_effort(),
                supports_web_search: engine.supports_web_search(),
                modes: modes::named(engine.as_ref()),
                plan: engine.plan_approval(),
            };
            (info, bin)
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineModel {
    pub id: String,
    pub label: String,
    pub detail: Option<String>,
    pub runs: Option<String>,
    pub efforts: Option<Vec<models::EffortLevel>>,
    pub default_effort: Option<String>,
    pub context_window: Option<u64>,
    pub section: Option<String>,
    pub fast: Option<models::FastMode>,
    pub notice: Option<String>,
    pub default: bool,
}

pub async fn models(engine: &str) -> Vec<EngineModel> {
    if support::state().is_none() {
        return Vec::new();
    }
    let catalog = match models::list_engine_models(engine.to_string()).await {
        Ok(catalog) => catalog,
        Err(_) => return Vec::new(),
    };
    let details = catalog.details;
    catalog
        .models
        .into_iter()
        .map(|model| {
            let facts = details.get(&model.id);
            let named = facts
                .and_then(|facts| facts.name.clone())
                .or_else(|| model.name.clone());
            let label = if model.id == "default" {
                "Default".to_string()
            } else {
                named.clone().unwrap_or_else(|| model.id.clone())
            };
            let detail = facts
                .and_then(|facts| facts.detail.clone())
                .or_else(|| model.description.clone())
                .or_else(|| (label != model.id).then(|| model.id.clone()));
            EngineModel {
                default: model.id == "default" || facts.is_some_and(|facts| facts.current),
                label,
                detail,
                runs: named,
                efforts: facts.and_then(|facts| facts.efforts.clone()),
                default_effort: facts.and_then(|facts| facts.default_effort.clone()),
                context_window: facts
                    .and_then(|facts| facts.context_window)
                    .or(model.context_window),
                section: facts.and_then(|facts| facts.section.clone()),
                fast: facts.and_then(|facts| facts.fast.clone()),
                notice: facts.and_then(|facts| facts.notice.clone()),
                id: model.id,
            }
        })
        .collect()
}

pub fn start(app: &tauri::App) {
    let state = match runs::install(app.handle()) {
        Ok(state) => state,
        Err(error) => {
            eprintln!("[engines] the engine layer could not open: {error}");
            let _ = INSTALL_ERROR.set(error);
            return;
        }
    };
    tauri::Manager::manage(app, state);
}

pub async fn leave_running() {
    tickets::rest(None).await;
}

pub async fn shutdown() {
    runs::stop_all().await;
}

pub async fn answer_question(
    session_id: String,
    request_id: String,
    answers: Option<Value>,
) -> Result<(), String> {
    tickets::answer_question(&session_id, &request_id, answers).await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "outcome")]
pub enum PlanRespondOutcome {
    Applied { review: PlanReview },
    Conflict { review: PlanReview },
}

pub async fn respond_plan_review(
    state: tauri::State<'_, crate::engines::support::EngineState>,
    plan_id: String,
    expected_revision: i64,
    decision: plan_review::PlanDecision,
    feedback: Option<String>,
) -> Result<PlanRespondOutcome, String> {
    let claimed = match plan_review::submit_decision(
        &state.db,
        &plan_id,
        expected_revision,
        decision,
        feedback.as_deref(),
    )? {
        plan_review::SubmitOutcome::Conflict(review) => {
            return Ok(PlanRespondOutcome::Conflict { review: *review });
        }
        plan_review::SubmitOutcome::Claimed { previous } => previous,
    };
    let fail = |message: String| -> Result<PlanRespondOutcome, String> {
        plan_review::revert_submission(&state.db, &plan_id, expected_revision, claimed)?;
        Err(message)
    };
    plan_review::get_review(&state.db, &plan_id, expected_revision)?
        .ok_or_else(|| "plan review vanished mid-decision".to_string())?;

    if decision == plan_review::PlanDecision::Defer {
        plan_review::mark_applied(&state.db, &plan_id, expected_revision, decision)?;
        let review = plan_review::get_review(&state.db, &plan_id, expected_revision)?
            .ok_or_else(|| "plan review vanished mid-decision".to_string())?;
        return Ok(PlanRespondOutcome::Applied { review });
    }

    if tickets::holds_plan(&plan_id) {
        let delivered = tickets::answer_plan(&plan_id, decision, feedback.clone()).await;
        if let Err(message) = delivered {
            return fail(format!("plan decision was NOT delivered: {message}"));
        }
        plan_review::mark_applied(&state.db, &plan_id, expected_revision, decision)?;
        if decision == plan_review::PlanDecision::Approve {
            plan_review::mark_execution(
                &state.db,
                &plan_id,
                expected_revision,
                plan_review::PlanExecution::Starting,
            )?;
        }
        let review = plan_review::get_review(&state.db, &plan_id, expected_revision)?
            .ok_or_else(|| "plan review vanished mid-decision".to_string())?;
        return Ok(PlanRespondOutcome::Applied { review });
    }

    fail("Nothing holds this plan any more.".into())
}
