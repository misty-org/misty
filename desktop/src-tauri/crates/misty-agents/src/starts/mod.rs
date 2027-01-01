//! What it takes to start each agent's program with the person's own settings: which program, model, account, keys,
//! servers, skills and folders. The background program makes every start with it. The app uses the same code to show and
//! change those settings.

pub mod account_profiles;
pub mod acp_core;
pub mod agent_host;
pub mod agy;
pub mod catalog;
pub mod chat_folder;
pub mod claude;
pub mod claude_channel;
pub mod claude_core;
pub mod cli_manage;
pub mod codex;
pub mod codex_app;
pub mod codex_core;
pub mod codex_provider_env;
pub mod codex_read_only;
pub mod extension_repos;
pub mod folder_answers;
pub mod gate_policy;
pub mod gemini;
pub mod grok;
pub mod images;
pub mod job;
pub mod kept;
pub mod kept_out;
pub mod mcp_manage;
pub mod models;
pub mod modes;
pub mod on_page;
pub mod places;
pub mod plan_review;
pub mod reader;
pub mod registry;
pub mod reported;
pub mod resolve;
pub mod run_prompt;
pub mod runs;
pub mod shell_env;
pub mod skills_secrets;
pub mod store;
pub mod thread_turns;
pub mod ticket_start;
pub mod transcripts;

pub mod config;
pub mod file_grants;
pub mod files;
pub mod model_guide;
pub mod run_control;

use crate::starts::config::engine_channels as channels;
use plan_review::PlanApproval;
use reader::cleanup_staged_files;
use resolve::command_for_binary;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tokio::process::Command;

#[cfg(windows)]
pub fn hide_console(command: &mut Command) {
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
    pub content: String,
    pub placement: PromptPlacement,
    pub visibility: String,
}

pub fn effective_prompt(prompt: &str, contributions: Vec<PromptContribution>) -> String {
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
            effective.push_str("\n\n[Misty internal ");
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
    pub images: Vec<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub service_tier: Option<String>,
    pub permission: Option<String>,
    pub additional_dirs: Vec<String>,
    pub closed_folders: Vec<folder_answers::ClosedFolder>,
    pub mcp_servers: Option<Value>,
    pub system: Option<String>,
}

#[cfg(any(test, feature = "test-fixtures"))]
impl SendRequest {
    pub fn for_test(workspace: impl Into<PathBuf>, prompt: &str) -> Self {
        Self {
            session_id: None,
            workspace: workspace.into(),
            prompt: prompt.into(),
            images: Vec::new(),
            model: None,
            effort: None,
            service_tier: None,
            permission: None,
            additional_dirs: Vec::new(),
            closed_folders: Vec::new(),
            mcp_servers: None,
            system: None,
        }
    }
}

pub struct BuiltCommand {
    pub command: Command,
    pub cleanup_files: Vec<PathBuf>,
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
            cleanup_files: Vec::new(),
        })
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

pub struct AcpEngine(pub crate::engine::AcpFlavor);

impl Engine for AcpEngine {
    fn id(&self) -> &'static str {
        crate::engine::EngineKind::Acp(self.0).id()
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
            cleanup_files: Vec::new(),
        })
    }

    fn supports_images(&self) -> bool {
        true
    }
    fn supports_effort(&self) -> bool {
        true
    }
    fn supports_mcp(&self) -> bool {
        // Ante takes no tools from the app that runs it.
        !matches!(
            self.0,
            crate::engine::AcpFlavor::Pi | crate::engine::AcpFlavor::Ante
        )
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
        other => match ticket_start::kind_of(other)? {
            crate::engine::EngineKind::Acp(flavor) => Some(Box::new(AcpEngine(flavor))),
            _ => None,
        },
    }
}

pub fn engine_home(env_key: Option<&str>, default_dir: &str) -> PathBuf {
    if let Some(key) = env_key {
        if let Some(value) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            let text = value.to_string_lossy();
            if let Ok(expanded) =
                crate::starts::config::engine_support::open_app::expand_user_path(&text)
            {
                return expanded;
            }
            return PathBuf::from(value);
        }
    }
    fallback_home().join(default_dir)
}

pub fn codex_home() -> PathBuf {
    #[cfg(not(any(test, feature = "test-fixtures")))]
    if let Some(path) = settings_codex_home() {
        return path;
    }
    engine_home(Some("CODEX_HOME"), ".codex")
}

#[cfg(not(any(test, feature = "test-fixtures")))]
pub fn settings_codex_home() -> Option<PathBuf> {
    let custom = crate::starts::config::engine_support::settings::read_settings()
        .ok()?
        .codex_home?;
    let trimmed = custom.trim();
    if trimmed.is_empty() {
        return None;
    }
    crate::starts::config::engine_support::open_app::expand_user_path(trimmed).ok()
}

pub fn fallback_home() -> PathBuf {
    #[cfg(any(test, feature = "test-fixtures"))]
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

#[allow(
    clippy::disallowed_methods,
    reason = "resolves Codex's installed program under the home the person set, which lives outside the gate"
)]
pub fn codex_bin_from_home(
    settings: &crate::starts::config::engine_support::settings::AppSettings,
) -> Option<String> {
    let home = settings.codex_home.as_deref()?.trim();
    if home.is_empty() {
        return None;
    }
    let expanded = crate::starts::config::engine_support::open_app::expand_user_path(home).ok()?;
    let candidate = expanded.join("bin").join("codex");
    candidate
        .exists()
        .then(|| resolve::resolve_launchable_cli_binary(&candidate.to_string_lossy()))
}

pub fn cli_binary_name(engine_id: &str) -> &str {
    crate::engine::EngineKind::from_id(engine_id)
        .map(crate::engine::EngineKind::binary_name)
        .unwrap_or(engine_id)
}

pub fn valid_custom_bin(
    settings: &crate::starts::config::engine_support::settings::AppSettings,
    engine_id: &str,
) -> Option<String> {
    let custom = settings.bin_override(engine_id)?;
    let trimmed = custom.trim();
    if trimmed.is_empty() {
        return None;
    }
    match crate::starts::config::engine_support::settings::validate_bin_override(trimmed) {
        Ok(path) => Some(resolve::resolve_launchable_cli_binary(
            &path.to_string_lossy(),
        )),
        Err(reason) => {
            eprintln!("[engine] ignoring invalid {engine_id} bin override: {reason}");
            None
        }
    }
}

pub fn engine_bin(
    settings: &crate::starts::config::engine_support::settings::AppSettings,
    engine_id: &str,
) -> String {
    match cli_manage::binary_source_for(engine_id).as_deref() {
        Some("managed") => {
            if let Some(managed) = cli_manage::managed_binary_path(engine_id) {
                return resolve::resolve_launchable_cli_binary(&managed.to_string_lossy());
            }
            if engine_id == "codex" {
                if let Some(from_home) = codex_bin_from_home(settings) {
                    return from_home;
                }
            }
            resolve::resolve_launchable_cli_binary(cli_binary_name(engine_id))
        }
        Some("system") => {
            if engine_id == "codex" {
                if let Some(from_home) = codex_bin_from_home(settings) {
                    return from_home;
                }
            }
            resolve::resolve_launchable_cli_binary(cli_binary_name(engine_id))
        }
        Some("custom") => {
            if let Some(custom) = valid_custom_bin(settings, engine_id) {
                return custom;
            }
            if engine_id == "codex" {
                if let Some(from_home) = codex_bin_from_home(settings) {
                    return from_home;
                }
            }
            resolve::resolve_launchable_cli_binary(cli_binary_name(engine_id))
        }
        _ => {
            if let Some(custom) = valid_custom_bin(settings, engine_id) {
                return custom;
            }
            if engine_id == "codex" {
                if let Some(from_home) = codex_bin_from_home(settings) {
                    return from_home;
                }
            }
            if let Some(managed) = cli_manage::managed_binary_path(engine_id) {
                return resolve::resolve_launchable_cli_binary(&managed.to_string_lossy());
            }
            resolve::resolve_launchable_cli_binary(cli_binary_name(engine_id))
        }
    }
}

pub type BinaryMark = (u64, Option<std::time::SystemTime>);

pub type Probed = HashMap<String, (BinaryMark, Option<String>)>;

pub static PROBED: std::sync::LazyLock<Mutex<Probed>> = std::sync::LazyLock::new(Mutex::default);

#[allow(clippy::disallowed_methods)]
pub fn binary_mark(bin: &str) -> Option<BinaryMark> {
    let path = if Path::new(bin).is_absolute() {
        PathBuf::from(bin)
    } else {
        resolve::find_cli_binary(bin, None)?
    };
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

pub fn probed(bin: &str, mark: Option<BinaryMark>) -> Option<Option<String>> {
    let mark = mark?;
    let known = PROBED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    known
        .get(bin)
        .filter(|(seen, _)| *seen == mark)
        .map(|(_, version)| version.clone())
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
        other => crate::engine::EngineKind::from_id(other)
            .map_or("Engine", crate::engine::EngineKind::display_name),
    }
}

pub fn is_engine(id: &str) -> bool {
    crate::starts::config::engine_support::config::ENGINES.contains(&id)
}

pub static INSTALL_ERROR: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn not_ready() -> String {
    match INSTALL_ERROR.get() {
        Some(error) => format!("The engine layer could not open: {error}"),
        None => "The engines aren't ready yet.".to_string(),
    }
}

pub struct Launch {
    pub req: SendRequest,
    pub bin: String,
    pub built: BuiltCommand,
}

#[allow(clippy::too_many_arguments)]
pub fn prepare_launch(
    engine: &str,
    workspace_path: &str,
    session_id: Option<String>,
    prompt: String,
    prompt_contributions: Vec<PromptContribution>,
    image_paths: Option<Vec<String>>,
    model: Option<String>,
    effort: Option<String>,
    permission: Option<String>,
    folders: folder_answers::Folders,
    provider_id: Option<String>,
    mcp_servers: Option<Value>,
    system: Option<String>,
) -> Result<Launch, String> {
    let engine_impl = engine_by_id(engine).ok_or_else(|| format!("unknown engine: {engine}"))?;
    crate::starts::config::engine_support::config::ensure_engine_enabled(engine)?;
    if permission.as_deref() == Some("bypass")
        && !engine_impl.supported_permissions().contains(&"bypass")
    {
        return Err(format!(
            "{} can't work without asking inside its folder here. Choose another mode.",
            engine_name(engine)
        ));
    }
    let provider_id = provider_id.filter(|s| !s.trim().is_empty());
    let is_account_profile = provider_id.as_deref().is_some_and(|pid| {
        account_profiles::resolve_profile_env(engine, pid)
            .ok()
            .flatten()
            .is_some()
    });
    let provider = if is_account_profile {
        None
    } else {
        crate::starts::config::engine_support::config::resolve_provider(
            engine,
            provider_id.as_deref(),
        )?
    };
    let mut channel_env = match provider.as_ref() {
        Some(p) => crate::starts::config::engine_support::provider_files::channel_env(engine, p)?,
        None => HashMap::new(),
    };
    channel_env.extend(crate::starts::channels::env_for(engine));
    let settings =
        crate::starts::config::engine_support::settings::read_settings().unwrap_or_default();
    let model = model
        .filter(|m| !m.trim().is_empty())
        .or_else(|| {
            provider.as_ref().and_then(|p| {
                crate::starts::config::provider_files::channel_field(engine, p, "model")
            })
        })
        .or_else(|| {
            settings
                .default_models
                .get(engine)
                .filter(|_| engine != "gemini")
                .cloned()
        })
        .filter(|m| !m.trim().is_empty());
    let model = if engine == "claude" {
        claude_channel::resolve_model(model.as_deref(), provider.as_ref(), &channel_env)
    } else {
        model
    };
    let effort = effort
        .filter(|e| !e.trim().is_empty())
        .or_else(|| {
            settings
                .default_efforts
                .get(engine)
                .filter(|_| engine != "gemini")
                .cloned()
        })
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
        images: image_paths.unwrap_or_default(),
        model,
        effort,
        service_tier: match engine {
            "codex" => settings.codex_service_tier.clone(),
            "claude" => (settings.claude_fast_mode == Some(true)).then(|| "fast".to_string()),
            _ => None,
        },
        permission: permission.filter(|p| !p.trim().is_empty()),
        additional_dirs: folders
            .dirs
            .into_iter()
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty() && Path::new(d).is_absolute())
            .take(32)
            .collect(),
        closed_folders: folders.closed,
        mcp_servers: mcp_servers.filter(|_| engine_impl.supports_mcp()),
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
            &crate::starts::config::engine_support::paths::app_home().join("codex-plan-staging"),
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

pub fn plain_choice(name: &str) -> bool {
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
#[path = "mod_tests.rs"]
mod tests;
