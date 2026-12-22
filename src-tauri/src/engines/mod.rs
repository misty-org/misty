// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/mod.rs.
//! Outside agent engines: Claude Code, Codex, and Antigravity and Grok over the Agent Client
//! Protocol. Each is a program the person
//! installed and signed in to; Misty starts it in a linked folder and turns what it reports into
//! the same run events Misty's own agent produces, so one chat shows them all. Misty holds none of
//! their keys and never reads or reuses their sign-in.
//!
//! The engine layer and the session history are desktop-cc-gui's (MIT, Copyright (c) 2026
//! zhukunpenglinyutong), src-tauri/src/engine and src-tauri/src/history, adapted to Misty: its
//! storage lives in misty.db, its turns run on the engine layer (`engine`) and reach the chat
//! through `item_projection.rs` and `bridge.rs`, and what an engine may do is decided by the run's
//! mode in native code (`agents/run_control/engine_modes.rs`), with every ask the engine's own mode
//! doesn't settle passed or turned into a card by Misty's gate (`gate_policy.rs`). See NOTICE.

pub(crate) mod acp_core;
mod acp_session;
pub(crate) mod agent_mailbox;
pub(crate) mod agent_memory;
pub(crate) mod run_place;
pub(crate) mod space_claims;
pub mod agy;
mod always_grants;
mod app_gateway;
mod bridge;
pub mod catalog;
pub(crate) mod domain_router;
pub use crate::config::engine_channels as channels;
pub mod chat_folder;
pub mod chat_media;
pub mod claude;
mod claude_channel;
pub(crate) mod claude_core;
pub mod reported;

pub mod codex;
mod codex_app;
pub(crate) mod codex_core;
mod codex_provider_env;
mod codex_read_only;
pub(crate) mod codex_rpc;
pub mod commands;
mod core_runner;
#[cfg(all(test, unix))]
mod fake_acp;
pub mod folder_grant;
pub(crate) mod gate_policy;
pub(crate) mod hosted;
pub(crate) mod gemini;
pub mod grok;
pub mod images;
mod item_projection;
#[cfg(windows)]
pub(crate) mod job;
pub(crate) mod mcp;
pub mod models;
pub mod modes;
pub mod plan_review;
pub mod providers;
pub(crate) mod secret_request;
pub mod skill_manifest;
pub mod skills_secrets;
mod reader;
pub(crate) mod recall;
mod registry;
pub mod resolve;
pub(crate) mod run_limits;
mod run_prompt;
pub mod runs;
mod shell_env;
pub mod slash;
pub mod store;
pub mod support;
#[cfg(all(test, unix))]
mod test_support;
pub mod thread_turns;
#[cfg(desktop)]
pub(crate) mod thread_workspace;
pub(crate) mod transcripts;
pub mod turn;

pub(crate) use resolve::command_for_binary;

pub use plan_review::{PlanApproval, PlanReview, PlanReviewKind};
pub use reader::sweep_staging_dirs;
pub(crate) use reader::{
    cleanup_staged_files, read_line_capped, spawn_stderr_capture, LineRead, MAX_LINE_BYTES,
};
pub(crate) use registry::kill_process_group;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tokio::process::Command;

#[cfg(windows)]
pub(crate) fn hide_console(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PromptPlacement {
    SystemTail,
    RequestTail,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptContribution {
    pub id: String,
    pub content: String,
    pub placement: PromptPlacement,
    pub visibility: String,
    pub persistence: String,
}

fn effective_prompt(prompt: &str, contributions: Vec<PromptContribution>) -> String {
    let mut effective = prompt.to_string();
    for (placement, label) in [
        (PromptPlacement::SystemTail, "system-tail"),
        (PromptPlacement::RequestTail, "request-tail"),
    ] {
        for contribution in contributions.iter().filter(|contribution| {
            matches!(
                (&contribution.placement, &placement),
                (PromptPlacement::SystemTail, PromptPlacement::SystemTail)
                    | (PromptPlacement::RequestTail, PromptPlacement::RequestTail)
            )
        }) {
            if contribution.visibility != "internal" || contribution.content.trim().is_empty() {
                continue;
            }
            effective.push_str("\n\n[CCGUI internal ");
            effective.push_str(label);
            effective.push_str("]\n");
            effective.push_str(&contribution.content);
        }
    }
    effective
}

#[derive(Clone)]
pub struct SendRequest {
    pub session_id: Option<String>,
    pub workspace: PathBuf,
    pub prompt: String,
    pub prompt_contributions: Vec<PromptContribution>,
    pub images: Vec<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub service_tier: Option<String>,
    pub permission: Option<String>,
    pub additional_dirs: Vec<String>,
    pub provider_id: Option<String>,
    pub mcp_servers: Option<Value>,
    pub allowed_tools: Option<Vec<String>>,
    pub system: Option<String>,
}

#[cfg(test)]
impl SendRequest {
    pub(crate) fn for_test(workspace: impl Into<PathBuf>, prompt: &str) -> Self {
        Self {
            session_id: None,
            workspace: workspace.into(),
            prompt: prompt.into(),
            prompt_contributions: Vec::new(),
            images: Vec::new(),
            model: None,
            effort: None,
            service_tier: None,
            permission: None,
            additional_dirs: Vec::new(),
            provider_id: None,
            mcp_servers: None,
            allowed_tools: None,
            system: None,
        }
    }
}

pub struct BuiltCommand {
    pub command: Command,
    pub stdin_payload: Option<String>,
    pub keep_stdin_open: bool,
    pub cleanup_files: Vec<PathBuf>,
    pub preassigned_session_id: Option<String>,
}
pub trait Engine: Send + Sync {
    fn id(&self) -> &'static str;
    fn build_command(&self, _req: &SendRequest, _bin: &str) -> Result<BuiltCommand, String> {
        Err(format!(
            "{} runs over its own transport; it has no child command",
            self.id()
        ))
    }
    fn host_command(&self, _req: &SendRequest, _bin: &str) -> Result<BuiltCommand, String> {
        Ok(BuiltCommand {
            command: Command::new("unused-virtual-engine"),
            stdin_payload: None,
            keep_stdin_open: false,
            cleanup_files: Vec::new(),
            preassigned_session_id: None,
        })
    }
    fn reports_served(&self) -> bool {
        false
    }
    fn drives_own_transport(&self) -> bool {
        false
    }
    fn supports_images(&self) -> bool;
    fn supports_mcp(&self) -> bool {
        false
    }
    fn supports_web_search(&self) -> bool {
        false
    }
    fn supports_effort(&self) -> bool {
        false
    }
    fn supports_tool_constraints(&self) -> bool {
        false
    }
    fn modes(&self) -> &'static [modes::EngineMode];
    fn modes_help_flag(&self) -> Option<&'static str> {
        None
    }
    fn mode_values(&self, id: &'static str) -> Vec<&'static str> {
        vec![id]
    }
    fn folder_sandbox(&self) -> bool {
        false
    }
    fn supported_permissions(&self) -> Vec<&'static str> {
        modes::launch_levels(self.modes(), self.folder_sandbox())
    }
    fn resolve_permission(&self, requested: Option<&str>) -> &'static str {
        let supported = self.supported_permissions();
        requested
            .and_then(|mode| supported.iter().copied().find(|m| *m == mode))
            .or_else(|| supported.first().copied())
            .unwrap_or("auto")
    }
    fn plan_approval(&self) -> PlanApproval {
        PlanApproval::Legacy
    }
}
pub struct AcpEngine(pub engine::AcpFlavor);

impl Engine for AcpEngine {
    fn id(&self) -> &'static str {
        engine::EngineKind::Acp(self.0).id()
    }

    fn drives_own_transport(&self) -> bool {
        true
    }

    fn host_command(&self, _req: &SendRequest, bin: &str) -> Result<BuiltCommand, String> {
        let mut cmd = command_for_binary(bin);
        for arg in self.0.default_args() {
            cmd.arg(arg);
        }
        Ok(BuiltCommand {
            command: cmd,
            stdin_payload: None,
            keep_stdin_open: true,
            cleanup_files: Vec::new(),
            preassigned_session_id: None,
        })
    }

    fn supports_images(&self) -> bool {
        true
    }
    fn supports_effort(&self) -> bool {
        true
    }
    fn supports_mcp(&self) -> bool {
        true
    }
    fn supports_web_search(&self) -> bool {
        true
    }

    fn modes(&self) -> &'static [modes::EngineMode] {
        use modes::{mode, ModeKind::*};
        const MODES: &[modes::EngineMode] = &[
            mode("default", "Supervised", Asks, "manual"),
            mode("accept-edits", "Accept edits", Edits, "auto"),
            mode("plan", "Plan", Plans, "plan"),
        ];
        MODES
    }

    // The generic ACP command has no provider-specific folder sandbox flag.
    fn folder_sandbox(&self) -> bool {
        false
    }
}

pub fn engine_by_id(id: &str) -> Option<Box<dyn Engine>> {
    match id {
        "claude" => Some(Box::new(claude::ClaudeEngine::new())),
        "codex" => Some(Box::new(codex::CodexEngine)),
        "agy" => Some(Box::new(agy::AgyEngine)),
        "grok" => Some(Box::new(grok::GrokEngine)),
        "gemini" => Some(Box::new(gemini::GeminiEngine)),
        other => acp_core::flavor_of(other).map(|flavor| Box::new(AcpEngine(flavor)) as Box<dyn Engine>),
    }
}
pub(crate) fn engine_home(env_key: Option<&str>, default_dir: &str) -> PathBuf {
    if let Some(key) = env_key {
        if let Some(value) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            let text = value.to_string_lossy();
            if let Ok(expanded) = crate::engines::support::open_app::expand_user_path(&text) {
                return expanded;
            }
            return PathBuf::from(value);
        }
    }
    fallback_home().join(default_dir)
}
pub(crate) fn codex_home() -> PathBuf {
    #[cfg(not(test))]
    if let Some(path) = settings_codex_home() {
        return path;
    }
    engine_home(Some("CODEX_HOME"), ".codex")
}
#[cfg(not(test))]
fn settings_codex_home() -> Option<PathBuf> {
    let custom = crate::engines::support::settings::read_settings()
        .ok()?
        .codex_home?;
    let trimmed = custom.trim();
    if trimmed.is_empty() {
        return None;
    }
    crate::engines::support::open_app::expand_user_path(trimmed).ok()
}
fn fallback_home() -> PathBuf {
    #[cfg(test)]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home);
        }
        #[cfg(windows)]
        if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return PathBuf::from(profile);
        }
    }
    dirs::home_dir().unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendResult {
    pub run_id: String,
    pub session_id: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub id: String,
    pub name: &'static str,
    pub installed: bool,
    pub version: Option<String>,
    pub supports_images: bool,
    pub supports_private_attachments: bool,
    pub supports_private_worktrees: bool,
    pub supports_private_comparison_files: bool,
    pub supports_worker_worktrees: bool,
    pub supports_top_level_worker_worktrees: bool,
    pub supports_worker_repository_selection: bool,
    pub supports_private_scratch: bool,
    pub supports_mcp: bool,
    pub supports_effort: bool,
    pub supports_web_search: bool,
    pub modes: Vec<modes::NamedMode>,
    pub plan: PlanApproval,
}
#[allow(
    clippy::disallowed_methods,
    reason = "resolves Codex's installed program under the home the person set, which lives outside the gate"
)]
fn codex_bin_from_home(
    settings: &crate::engines::support::settings::AppSettings,
) -> Option<String> {
    let home = settings.codex_home.as_deref()?.trim();
    if home.is_empty() {
        return None;
    }
    let expanded = crate::engines::support::open_app::expand_user_path(home).ok()?;
    let candidate = expanded.join("bin").join("codex");
    candidate
        .exists()
        .then(|| resolve::resolve_launchable_cli_binary(&candidate.to_string_lossy()))
}
pub(crate) fn cli_binary_name(engine_id: &str) -> &str {
    engine::EngineKind::from_id(engine_id)
        .map(engine::EngineKind::binary_name)
        .unwrap_or(engine_id)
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

pub(crate) fn engine_bin(
    settings: &crate::engines::support::settings::AppSettings,
    engine_id: &str,
) -> String {
    if let Some(custom) = settings.bin_override(engine_id) {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            match crate::engines::support::settings::validate_bin_override(trimmed) {
                Ok(path) => return resolve::resolve_launchable_cli_binary(&path.to_string_lossy()),
                Err(reason) => {
                    eprintln!("[engine] ignoring invalid {engine_id} bin override: {reason}");
                }
            }
        }
    }
    if engine_id == "codex" {
        if let Some(from_home) = codex_bin_from_home(settings) {
            return from_home;
        }
    }
    resolve::resolve_launchable_cli_binary(cli_binary_name(engine_id))
}
type BinaryMark = (u64, Option<std::time::SystemTime>);

type Probed = HashMap<String, (BinaryMark, Option<String>)>;

static PROBED: std::sync::LazyLock<Mutex<Probed>> = std::sync::LazyLock::new(Mutex::default);

#[allow(clippy::disallowed_methods)]
fn binary_mark(bin: &str) -> Option<BinaryMark> {
    let path = if Path::new(bin).is_absolute() {
        PathBuf::from(bin)
    } else {
        resolve::find_cli_binary(bin, None)?
    };
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

fn probed(bin: &str, mark: Option<BinaryMark>) -> Option<Option<String>> {
    let mark = mark?;
    let known = PROBED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    known
        .get(bin)
        .filter(|(seen, _)| *seen == mark)
        .map(|(_, version)| version.clone())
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

fn list_engines_blocking() -> Vec<(EngineInfo, String)> {
    let settings = crate::engines::support::settings::read_settings().unwrap_or_default();
    crate::engines::support::config::ENGINES
        .iter()
        .map(|id| {
            let engine = engine_by_id(id).expect("known engine");
            let installed = match settings.bin_override(id) {
                Some(custom) if !custom.trim().is_empty() => {
                    crate::engines::support::settings::validate_bin_override(custom).is_ok()
                }
                _ if *id == "codex" && codex_bin_from_home(&settings).is_some() => true,
                _ => resolve::find_cli_binary(cli_binary_name(id), None).is_some(),
            };
            let info = EngineInfo {
                id: id.to_string(),
                name: engine_name(id),
                installed,
                version: None,
                supports_images: engine.supports_images(),
                supports_private_attachments: run_prompt::supports_private_attachments(id),
                supports_private_scratch: cfg!(desktop) && run_prompt::supports_private_scratch(id),
                supports_private_worktrees: cfg!(desktop) && matches!(*id, "codex" | "claude"),
                supports_private_comparison_files: cfg!(desktop)
                    && run_prompt::supports_private_attachments(id),
                supports_worker_worktrees: cfg!(desktop)
                    && matches!(*id, "codex" | "claude" | "gemini" | "grok" | "agy"),
                supports_top_level_worker_worktrees: cfg!(desktop) && matches!(*id, "codex" | "claude"),
                supports_worker_repository_selection: cfg!(desktop) && matches!(*id, "codex" | "claude"),
                supports_mcp: engine.supports_mcp(),
                supports_effort: engine.supports_effort(),
                supports_web_search: engine.supports_web_search(),
                modes: modes::named(engine.as_ref()),
                plan: engine.plan_approval(),
            };
            (info, engine_bin(&settings, id))
        })
        .collect()
}

pub fn engine_name(id: &str) -> &'static str {
    match id {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "agy" => "Antigravity",
        "grok" => "Grok CLI",
        "gemini" => "Gemini CLI",
        "opencode" => "OpenCode",
        "cursor" => "Cursor",
        "kiro" => "Kiro",
        "pi" => "Pi",
        "muse" => "Muse",
        "fx" => "fx",
        _ => "Engine",
    }
}

pub fn is_engine(id: &str) -> bool {
    crate::engines::support::config::ENGINES.contains(&id)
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

static INSTALL_ERROR: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub(crate) fn adopt_hosted(info: &protocol::EngineInfo) {
    let Some(body) = hosted::body_of(info) else {
        return;
    };
    let conversation = body["conversation_id"].as_str().unwrap_or("").to_owned();
    let folder = info
        .folder
        .as_ref()
        .map(|folder| folder.to_string_lossy().into_owned())
        .unwrap_or_default();
    let chat_run = info
        .open_turn
        .as_deref()
        .map(|turn| turn.split('+').next().unwrap_or(turn).to_owned())
        .unwrap_or_else(|| info.run_id.clone());
    runs::adopt(
        &chat_run,
        body,
        &info.engine,
        &info.account,
        &conversation,
        &folder,
    );
    if chat_run != info.run_id {
        bridge::redirect(&info.run_id, &chat_run);
    }
    bridge::open(&chat_run, true);
    match info.engine.as_str() {
        "claude" => claude_core::adopt(info, &chat_run, &conversation),
        "codex" => codex_core::adopt(info, &chat_run, &folder),
        other if acp_core::flavor_of(other).is_some() => acp_core::adopt(info, &chat_run, &folder),
        _ => return,
    }
    if let Some(app) = runs::app() {
        use tauri::Emitter as _;
        let _ = app.emit(
            "misty://host-run-adopted",
            serde_json::json!({
                "runId": chat_run,
                "engine": info.engine,
                "conversationId": conversation,
                "waiting": info.waiting,
            }),
        );
    }
}

pub(crate) fn not_ready() -> String {
    match INSTALL_ERROR.get() {
        Some(error) => format!("The engine layer could not open: {error}"),
        None => "The engines aren't ready yet.".to_string(),
    }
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
    crate::app::first_draw::after_first_draw(move || {
        tauri::async_runtime::spawn_blocking(move || {
            sweep_staging_dirs();
            images::sweep_pasted_images();
            run_prompt::sweep_attached_files();
        });
    });
}

pub async fn leave_running() {
    runs::stop_parked();
}

pub async fn shutdown() {
    runs::stop_all();
}

struct Launch {
    req: SendRequest,
    bin: String,
    built: BuiltCommand,
}
#[allow(clippy::too_many_arguments)]
fn prepare_launch(
    engine: &str,
    workspace_path: &str,
    session_id: Option<String>,
    prompt: String,
    prompt_contributions: Vec<PromptContribution>,
    image_paths: Option<Vec<String>>,
    model: Option<String>,
    effort: Option<String>,
    permission: Option<String>,
    additional_dirs: Vec<String>,
    provider_id: Option<String>,
    mcp_servers: Option<Value>,
    allowed_tools: Option<Vec<String>>,
    system: Option<String>,
) -> Result<Launch, String> {
    let engine_impl = engine_by_id(engine).ok_or_else(|| format!("unknown engine: {engine}"))?;
    crate::engines::support::config::ensure_engine_enabled(engine)?;
    if permission.as_deref() == Some("bypass")
        && !engine_impl.supported_permissions().contains(&"bypass")
    {
        return Err(format!(
            "{} can't work without asking inside its folder here. Choose another mode.",
            engine_name(engine)
        ));
    }
    let allowed_tools = match allowed_tools {
        Some(tools) if !tools.is_empty() => {
            if !engine_impl.supports_tool_constraints() {
                return Err(format!(
                    "engine {engine} does not support per-call tool constraints"
                ));
            }
            Some(
                tools
                    .into_iter()
                    .map(|tool| tool.trim().to_string())
                    .filter(|tool| !tool.is_empty())
                    .take(32)
                    .collect::<Vec<_>>(),
            )
        }
        Some(_) => return Err("tool constraints must not be empty".into()),
        None => None,
    };
    let provider_id = provider_id.filter(|s| !s.trim().is_empty());
    let provider =
        crate::engines::support::config::resolve_provider(engine, provider_id.as_deref())?;
    let mut channel_env = match provider.as_ref() {
        Some(p) => crate::engines::support::provider_files::channel_env(engine, p)?,
        None => HashMap::new(),
    };
    channel_env.extend(crate::engines::channels::env_for(engine));
    let settings = crate::engines::support::settings::read_settings().unwrap_or_default();
    let model = model
        .filter(|m| !m.trim().is_empty())
        .or_else(|| {
            provider
                .as_ref()
                .and_then(|p| crate::config::provider_files::channel_field(engine, p, "model"))
        })
        .or_else(|| settings.default_models.get(engine).filter(|_| engine != "gemini").cloned())
        .filter(|m| !m.trim().is_empty());
    let model = if engine == "claude" {
        claude_channel::resolve_model(model.as_deref(), provider.as_ref(), &channel_env)
    } else {
        model
    };
    let effort = effort
        .filter(|e| !e.trim().is_empty())
        .or_else(|| settings.default_efforts.get(engine).filter(|_| engine != "gemini").cloned())
        .filter(|e| !e.trim().is_empty());
    for choice in [model.as_deref(), effort.as_deref()].into_iter().flatten() {
        if !plain_choice(choice) {
            return Err(format!(
                "\"{choice}\" isn't a model or level this engine can take."
            ));
        }
    }
    let req = SendRequest {
        session_id: session_id.filter(|s| !s.trim().is_empty()),
        workspace: PathBuf::from(workspace_path),
        prompt: effective_prompt(&prompt, prompt_contributions),
        prompt_contributions: Vec::new(),
        images: image_paths.unwrap_or_default(),
        model,
        effort,
        service_tier: match engine {
            "codex" => settings.codex_service_tier.clone(),
            "claude" => (settings.claude_fast_mode == Some(true)).then(|| "fast".to_string()),
            _ => None,
        },
        permission: permission.filter(|p| !p.trim().is_empty()),
        additional_dirs: additional_dirs
            .into_iter()
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty() && Path::new(d).is_absolute())
            .take(32)
            .collect(),
        provider_id,
        mcp_servers: mcp_servers.filter(|_| engine_impl.supports_mcp()),
        allowed_tools,
        system: system.filter(|text| !text.trim().is_empty()),
    };
    let bin = engine_bin(&settings, engine);
    let mut built = if engine_impl.drives_own_transport() {
        let mut own = engine_impl.host_command(&req, &bin)?;
        own.command.current_dir(&req.workspace);
        own
    } else {
        engine_impl.build_command(&req, &bin)?
    };
    for (key, value) in &channel_env {
        built.command.env(key, value);
    }
    if engine == "codex" && codex_read_only::requested(&req) {
        codex_read_only::stage(
            &req,
            &mut built,
            &codex_home(),
            &crate::engines::support::paths::app_home().join("codex-plan-staging"),
        )?;
    }
    let configured = match (engine, provider.as_ref()) {
        ("claude", Some(provider)) => {
            claude_channel::apply(&mut built, provider, &channel_env, &req)
        }
        ("codex", Some(provider)) => {
            codex::apply_channel(&mut built.command, provider, &channel_env, &req)
        }
        ("grok", Some(provider)) => grok::isolate_channel(&mut built, provider, &req),
        _ => Ok(()),
    };
    if let Err(error) = configured {
        cleanup_staged_files(&built.cleanup_files);
        return Err(error);
    }
    Ok(Launch { req, bin, built })
}

pub(crate) struct CoreRequest {
    pub(crate) req: SendRequest,
    pub(crate) bin: String,
    pub(crate) env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn claude_core_request(
    state: &crate::engines::support::EngineState,
    run_id: &str,
    folder: &str,
    session_id: Option<String>,
    prompt: String,
    images: Vec<String>,
    model: Option<String>,
    effort: Option<String>,
    permission: &str,
    provider_id: Option<String>,
    mcp_servers: Option<Value>,
    allowed_tools: Option<Vec<String>>,
    system: Option<String>,
) -> Result<CoreRequest, String> {
    let launch = prepare_launch(
        "claude",
        folder,
        session_id,
        prompt,
        Vec::new(),
        Some(images),
        model,
        effort,
        Some(permission.to_owned()),
        launch_dirs(state, Some(run_id)),
        provider_id,
        mcp_servers,
        allowed_tools,
        system,
    )?;
    cleanup_staged_files(&launch.built.cleanup_files);
    let env = launch
        .built
        .command
        .as_std()
        .get_envs()
        .filter_map(|(key, value)| Some((key.to_owned(), value?.to_owned())))
        .collect();
    Ok(CoreRequest {
        req: launch.req,
        bin: launch.bin,
        env,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn acp_core_request(
    state: &crate::engines::support::EngineState,
    engine: &str,
    run_id: &str,
    folder: &str,
    session_id: Option<String>,
    prompt: String,
    images: Vec<String>,
    model: Option<String>,
    effort: Option<String>,
    permission: &str,
    provider_id: Option<String>,
    mcp_servers: Option<Value>,
    system: Option<String>,
) -> Result<(CoreRequest, Vec<PathBuf>), String> {
    let mut launch = prepare_launch(
        engine,
        folder,
        session_id,
        prompt,
        Vec::new(),
        Some(images),
        model,
        effort,
        Some(permission.to_owned()),
        launch_dirs(state, Some(run_id)),
        provider_id,
        mcp_servers,
        None,
        system,
    )?;
    let cleanup = std::mem::take(&mut launch.built.cleanup_files);
    let env = launch
        .built
        .command
        .as_std()
        .get_envs()
        .filter_map(|(key, value)| Some((key.to_owned(), value?.to_owned())))
        .filter(|(key, _)| {
            !matches!(
                key.to_str(),
                Some("GROK_SANDBOX" | "GROK_DISABLE_AUTOUPDATER" | "GROK_MEMORY")
            )
        })
        .collect();
    Ok((
        CoreRequest {
            req: launch.req,
            bin: launch.bin,
            env,
        },
        cleanup,
    ))
}

fn launch_dirs(state: &crate::engines::support::EngineState, run_id: Option<&str>) -> Vec<String> {
    let mut dirs = state.db.granted_roots().unwrap_or_default();
    if let Some(run_id) = run_id {
        dirs.extend(agent_memory::run_dirs(run_id));
    }
    if let Some(run_id) = run_id {
        let attached = run_prompt::attached_files_dir(run_id);
        if ::files::fs::is_dir(&attached) {
            dirs.push(attached.to_string_lossy().into_owned());
        }
    }
    dirs
}

#[tauri::command]
pub async fn answer_question(
    state: tauri::State<'_, crate::engines::support::EngineState>,
    session_id: String,
    request_id: String,
    answers: Option<Value>,
) -> Result<(), String> {
    if let Some(answered) =
        claude_core::answer_question(&session_id, &request_id, answers.clone()).await
    {
        return answered;
    }
    if let Some(answered) =
        acp_core::answer_question(&session_id, &request_id, answers.clone()).await
    {
        return answered;
    }
    if let Some(answered) =
        codex_core::answer_question(&session_id, &request_id, answers.clone()).await
    {
        return answered;
    }
    let _ = state;
    Err("This question is no longer waiting.".into())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "outcome")]
pub enum PlanRespondOutcome {
    Applied { review: PlanReview },
    Conflict { review: PlanReview },
}

#[tauri::command]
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
    let review = plan_review::get_review(&state.db, &plan_id, expected_revision)?
        .ok_or_else(|| "plan review vanished mid-decision".to_string())?;

    if decision == plan_review::PlanDecision::Defer {
        plan_review::mark_applied(&state.db, &plan_id, expected_revision, decision)?;
        let review = plan_review::get_review(&state.db, &plan_id, expected_revision)?
            .ok_or_else(|| "plan review vanished mid-decision".to_string())?;
        return Ok(PlanRespondOutcome::Applied { review });
    }

    let core_plan = (review.engine == "claude" && claude_core::holds_plan(&plan_id))
        || acp_core::holds_plan(&plan_id)
        || codex_core::holds_plan(&plan_id);
    if core_plan {
        let delivered = if acp_core::holds_plan(&plan_id) {
            acp_core::answer_plan(&plan_id, decision, feedback.clone()).await
        } else if codex_core::holds_plan(&plan_id) {
            codex_core::answer_plan(&plan_id, decision, feedback.clone()).await
        } else {
            claude_core::answer_plan(&plan_id, decision, feedback.clone()).await
        };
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

#[cfg(test)]
mod prompt_contribution_tests {
    use super::*;

    #[test]
    fn internal_contributions_append_after_the_visible_prompt_in_stable_order() {
        let prompt = effective_prompt(
            "visible",
            vec![
                PromptContribution {
                    id: "system".into(),
                    content: "system context".into(),
                    placement: PromptPlacement::SystemTail,
                    visibility: "internal".into(),
                    persistence: "turn".into(),
                },
                PromptContribution {
                    id: "request".into(),
                    content: "request context".into(),
                    placement: PromptPlacement::RequestTail,
                    visibility: "internal".into(),
                    persistence: "turn".into(),
                },
            ],
        );

        assert_eq!(
            prompt,
            "visible\n\n[CCGUI internal system-tail]\nsystem context\n\n[CCGUI internal request-tail]\nrequest context"
        );
    }
}

#[cfg(test)]
mod permission_tests {
    use super::*;

    #[test]
    fn every_registered_engine_has_an_adapter() {
        for id in crate::engines::support::config::ENGINES {
            assert!(engine_by_id(id).is_some(), "{id}");
        }
    }

    #[test]
    fn tool_constraint_support_is_explicit() {
        assert!(engine_by_id("claude").unwrap().supports_tool_constraints());
        for id in ["codex", "agy", "grok"] {
            assert!(
                !engine_by_id(id).unwrap().supports_tool_constraints(),
                "{id}"
            );
        }
    }

    fn req(permission: Option<&str>) -> SendRequest {
        SendRequest {
            permission: permission.map(str::to_string),
            ..SendRequest::for_test("/tmp", "hi")
        }
    }

    fn build(engine: &dyn Engine, req: &SendRequest) -> Result<BuiltCommand, String> {
        let _home = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        engine.build_command(req, "fake-bin")
    }

    fn argv(engine: &dyn Engine, req: &SendRequest) -> Vec<String> {
        let built = build(engine, req).unwrap();
        built
            .command
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect()
    }

    #[test]
    fn unsupported_mode_falls_back_to_first_supported() {
        let codex = codex::CodexEngine;
        assert_eq!(codex.resolve_permission(Some("plan")), "plan");
        assert_eq!(codex.resolve_permission(Some("read-only")), "read-only");
        assert_eq!(codex.resolve_permission(Some("manual")), "read-only");
        assert_eq!(codex.resolve_permission(None), "read-only");
        let grok = grok::GrokEngine;
        assert_eq!(grok.resolve_permission(Some("auto")), "manual");
        assert_eq!(grok.resolve_permission(Some("plan")), "plan");
        assert_eq!(grok.resolve_permission(Some("read-only")), "manual");
    }

    #[test]
    fn claude_maps_modes_to_permission_flags() {
        let e = claude::ClaudeEngine::new();
        let auto = argv(&e, &req(Some("auto")));
        assert!(auto.contains(&"--permission-mode".to_string()));
        assert!(auto.contains(&"acceptEdits".to_string()));
        assert!(!auto.contains(&"--dangerously-skip-permissions".to_string()));
        assert!(auto
            .windows(3)
            .any(|w| w == ["--allowedTools", "WebSearch", "WebFetch"]));

        let manual = argv(&e, &req(Some("manual")));
        assert!(manual.contains(&"default".to_string()));
        assert!(!manual.contains(&"--allowedTools".to_string()));

        let plan = argv(&e, &req(Some("plan")));
        assert!(plan.contains(&"plan".to_string()));

        let bypass = argv(&e, &req(Some("bypass")));
        if e.supported_permissions().contains(&"bypass") {
            assert!(bypass.contains(&"--dangerously-skip-permissions".to_string()));
            assert!(bypass.contains(&"--settings".to_string()));
            assert!(!bypass.contains(&"--permission-mode".to_string()));
        } else {
            assert!(!bypass.contains(&"--dangerously-skip-permissions".to_string()));
        }
    }

    #[test]
    fn plan_capability_matrix_matches_the_adapter_evidence() {
        let typed: Vec<(Box<dyn Engine>, plan_review::PlanReviewKind)> = vec![
            (
                Box::new(codex::CodexEngine),
                plan_review::PlanReviewKind::NextTurn,
            ),
            (
                Box::new(grok::GrokEngine),
                plan_review::PlanReviewKind::NativeRequest,
            ),
        ];
        for (engine, kind) in typed {
            let id = engine.id().to_string();
            match engine.plan_approval() {
                PlanApproval::Typed { review_kind, .. } => assert_eq!(review_kind, kind, "{id}"),
                other => panic!("{id} must be Typed, got {other:?}"),
            }
            assert!(
                engine.supported_permissions().contains(&"plan"),
                "{id} picker must offer plan"
            );
        }
    }

    #[test]
    fn claude_passes_granted_dirs_as_add_dir() {
        let e = claude::ClaudeEngine::new();
        let mut r = req(Some("auto"));
        r.additional_dirs = vec![
            "/data/shared".to_string(),
            "/tmp".to_string(),
            "   ".to_string(),
            "/data/shared".to_string(),
        ];
        let args = argv(&e, &r);
        let pairs: Vec<&[String]> = args.windows(2).filter(|w| w[0] == "--add-dir").collect();
        assert_eq!(pairs.len(), 1, "{args:?}");
        assert_eq!(pairs[0][1], "/data/shared");
    }
}
#[cfg(test)]
mod codex_home_bin_tests {
    use super::*;

    #[test]
    fn engine_bin_prefers_codex_home_bin() {
        let dir =
            std::env::temp_dir().join(format!("ccgui-codex-home-bin-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let candidate = dir.join("bin").join("codex");
        std::fs::write(&candidate, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&candidate, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut settings = crate::engines::support::settings::AppSettings {
            codex_home: Some(dir.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let resolved = engine_bin(&settings, "codex");
        assert_eq!(PathBuf::from(&resolved), candidate);

        #[cfg(unix)]
        {
            settings.bin_overrides.insert(
                "codexBin".to_string(),
                serde_json::Value::String("/bin/sh".to_string()),
            );
            assert_eq!(engine_bin(&settings, "codex"), "/bin/sh");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
pub(crate) fn plain_choice(name: &str) -> bool {
    name.len() <= 200
        && name
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:/@+-[]~".contains(c))
}

#[cfg(test)]
mod plain_choice_tests {
    use super::plain_choice;

    #[test]
    fn a_model_from_the_space_is_a_plain_name_never_an_option() {
        for name in [
            "gemini-2.5-pro",
            "claude-opus-4[1m]",
            "grok-code-fast-1:beta",
            "openai/gpt-5",
            "high",
        ] {
            assert!(plain_choice(name), "{name}");
        }
        for name in ["--yolo", "-y", "x --yolo", "x\n--yolo", "", "x;rm", "$(id)"] {
            assert!(!plain_choice(name), "{name}");
        }
    }
}
