//! CLI built-in tool lockdown for Bot runs (Milestone 6).
//!
//! Ensures Bot runs invoke Claude Code / Codex with ALL built-in shell, file,
//! WebFetch, WebSearch, hook, and personal MCP capabilities disabled, isolated
//! from user/project config directories, and verifies the exact startup tool
//! list reported by the CLI — failing closed if any unexpected tool appears.

use std::ffi::OsString;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::engine::{AcpFlavor, EngineKind};
use crate::engine::hosted::HostedSpec;
use crate::engine::modes::MistyMode;
use crate::engine::providers::grok;
use crate::engine::transport::CommandSpec;

/// Complete list of built-in CLI tools that must be disabled for Bot runs so
/// every Bot action routes strictly through Misty's audited MCP tool server.
pub const BUILTIN_DISALLOWED_TOOLS: &[&str] = &[
    "Bash",
    "Read",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "Glob",
    "Grep",
    "LS",
    "WebFetch",
    "WebSearch",
    "Task",
    "TaskStop",
    "Agent",
    "Artifact",
    "ArtifactComments",
    "ArtifactData",
    "SavePlugin",
    "TodoWrite",
    "TodoRead",
    "Skill",
    "SlashCommand",
    "EnterWorktree",
    "ExitWorktree",
    "CronCreate",
    "CronDelete",
    "CronList",
    "RemoteTrigger",
    "ScheduleWakeup",
    "SendMessage",
    "SendToProject",
    "SendToProjectContext",
    "PushNotification",
    "Monitor",
    "Workflow",
    "McpTaskCheck",
    "ToolSearch",
    "ListAgents",
    "DesignSync",
    "ReportFindings",
    "AskUserQuestion",
    "EnterPlanMode",
    "ExitPlanMode",
    "shell",
    "local_shell",
    "apply_patch",
    "computer",
    "web_search",
    "view_image",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotLockdownConfig {
    pub enabled: bool,
    /// For a Build chat with a computer of its own instead of a Bot: the CLI keeps the owner's own config folder and
    /// sign-in, and `own_computer` closes everything else.
    #[serde(default)]
    pub chat: bool,
    /// Bot permission mode: `"ask"`, `"approved_ahead"`, or `"bypass"`.
    pub permission_mode: String,
    /// Per-Bot isolated config directory (`CLAUDE_CONFIG_DIR` / `CODEX_HOME`).
    pub isolated_config_dir: PathBuf,
    /// MCP server name Misty registers (default `"misty"`).
    #[serde(default = "default_mcp_server")]
    pub allowed_mcp_server: String,
    /// Additional MCP server names explicitly authorized for this Bot on both its signed card
    /// and the Hub's enabled-for-bot state.
    #[serde(default)]
    pub extra_mcp_servers: Vec<String>,
    /// Whether skills explicitly assigned to this Bot are enabled. When false, the `Skill`
    /// built-in tool remains strictly disallowed.
    #[serde(default)]
    pub skills_enabled: bool,
    /// Optional explicit allowlist of tool names in addition to `mcp__<server>__*`.
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    /// Built-in tools to pass to `--disallowedTools`.
    #[serde(default = "default_disallowed_tools")]
    pub disallowed_tools: Vec<String>,
}

/// Validates an MCP server key used in CLI `--allowedTools` / `mcp__<server>__*` patterns.
/// Rejects empty strings, overly long names, special characters, and Misty's reserved name.
pub fn is_valid_extra_mcp_server(name: &str, reserved_primary: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name != reserved_primary
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn default_mcp_server() -> String {
    "misty".to_owned()
}

fn default_disallowed_tools() -> Vec<String> {
    BUILTIN_DISALLOWED_TOOLS
        .iter()
        .map(|tool| (*tool).to_owned())
        .collect()
}

impl BotLockdownConfig {
    /// Only these agents let Misty switch off their own shell and file tools for a Bot.
    pub fn supports(engine: EngineKind) -> bool {
        matches!(engine, EngineKind::Claude | EngineKind::Codex)
    }

    pub fn for_bot(permission_mode: impl Into<String>, isolated_config_dir: PathBuf) -> Self {
        Self {
            enabled: true,
            chat: false,
            permission_mode: permission_mode.into(),
            isolated_config_dir,
            allowed_mcp_server: default_mcp_server(),
            extra_mcp_servers: Vec::new(),
            skills_enabled: false,
            allowed_tools: Vec::new(),
            disallowed_tools: default_disallowed_tools(),
        }
    }

    /// Authorizes specific validated extra MCP server names in addition to Misty's own server.
    /// Invalid names or duplicates are ignored so lockdown always fails closed.
    pub fn with_extra_mcp_servers(mut self, servers: Vec<String>) -> Self {
        self.extra_mcp_servers.clear();
        for server in servers {
            if is_valid_extra_mcp_server(&server, &self.allowed_mcp_server)
                && !self.extra_mcp_servers.iter().any(|seen| seen == &server)
            {
                self.extra_mcp_servers.push(server);
            }
        }
        self
    }

    /// Enables or disables the CLI `Skill` tool strictly for skills assigned to this Bot.
    /// All other built-in tools (`Bash`, `Read`, `Write`, `WebFetch`, etc.) remain disallowed.
    pub fn with_skills_enabled(mut self, enabled: bool) -> Self {
        self.skills_enabled = enabled;
        if enabled {
            self.disallowed_tools.retain(|tool| tool != "Skill");
        } else if !self.disallowed_tools.iter().any(|tool| tool == "Skill") {
            self.disallowed_tools.push("Skill".to_owned());
        }
        self
    }

    pub fn is_ask_mode(&self) -> bool {
        matches!(
            self.permission_mode.trim().to_ascii_lowercase().as_str(),
            "" | "ask" | "supervised" | "plan"
        )
    }

    /// Reads `BotLockdownConfig` from `HostedSpec::thread_config["bot_lockdown"]`.
    pub fn from_thread_config(thread_config: &Value) -> Option<Self> {
        let raw = thread_config.get("bot_lockdown")?;
        if raw.is_null() {
            return None;
        }
        serde_json::from_value::<Self>(raw.clone())
            .ok()
            .filter(|cfg| cfg.enabled)
    }
}

/// Attaches Bot lockdown and same-owner stop/steer rules to a `HostedSpec`.
pub fn apply_to_hosted_spec(spec: &mut HostedSpec, config: &BotLockdownConfig) {
    if !spec.thread_config.is_object() {
        spec.thread_config = json!({});
    }
    if let Some(obj) = spec.thread_config.as_object_mut() {
        obj.insert("bot_lockdown".to_owned(), json!(config));
        obj.insert("same_owner_control".to_owned(), json!(true));
    }
}

/// Builds Claude sandbox/hook settings for a given permission mode.
///
/// Crucially, `autoAllowBashIfSandboxed` is ALWAYS `false` in Ask / Supervised / Plan mode
/// and project hooks are disabled for Bot runs.
pub fn claude_settings_for_mode(
    permission_mode: &str,
    extra_dirs: &[String],
    bot_run: bool,
) -> Value {
    let ask_mode = matches!(
        permission_mode.trim().to_ascii_lowercase().as_str(),
        "" | "ask" | "supervised" | "plan"
    );
    let auto_allow_bash = !bot_run && !ask_mode;
    let mut settings = json!({
        "sandbox": {
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "autoAllowBashIfSandboxed": auto_allow_bash,
            "filesystem": {
                "allowWrite": extra_dirs,
                "denyRead": [crate::engine::private_files::home()],
            },
        },
        "permissions": {
            "blockWritesOutsideWorkingDirectories": true,
        },
    });
    if bot_run {
        settings["disableAllHooks"] = json!(true);
        settings["enableAllProjectMcpServers"] = json!(false);
    }
    settings
}

/// How an agent that a Bot starts works in its folder: the CLI's own sandbox holds every command, edits there need no
/// further answer, and what the sandbox doesn't let through asks the owner. `None` for an agent Misty can't hold.
pub fn helper_run(engine: EngineKind) -> Option<(MistyMode, Vec<String>)> {
    match engine {
        EngineKind::Claude if cfg!(windows) => None,
        EngineKind::Claude => {
            let settings = claude_settings_for_mode("accept_edits", &[], false);
            Some((
                MistyMode::AcceptEdits,
                vec!["--settings".to_owned(), settings.to_string()],
            ))
        }
        // Its Auto runs commands in the sandbox and asks before one leaves it.
        EngineKind::Codex => Some((MistyMode::Auto, Vec::new())),
        // Its sandbox doesn't hold back the internet on macOS, so it keeps asking before commands.
        EngineKind::Acp(AcpFlavor::Grok) if !cfg!(windows) => Some((
            MistyMode::AcceptEdits,
            grok::SANDBOX_ARGS.map(str::to_owned).to_vec(),
        )),
        _ => None,
    }
}

/// Applies strict Claude CLI lockdown flags and isolated config directory.
pub fn apply_claude_lockdown(spec: &mut CommandSpec, config: &BotLockdownConfig) {
    if !config.enabled {
        return;
    }
    let has_strict_mcp = spec.args.iter().any(|arg| arg == "--strict-mcp-config");
    let has_disallowed = spec.args.iter().any(|arg| arg == "--disallowedTools");
    let has_setting_sources = spec.args.iter().any(|arg| arg == "--setting-sources");
    let has_settings = spec.args.iter().any(|arg| arg == "--settings");
    if !has_strict_mcp {
        spec.arg("--strict-mcp-config");
    }
    let disallowed: Vec<&str> = config
        .disallowed_tools
        .iter()
        .map(String::as_str)
        .filter(|tool| !(config.skills_enabled && *tool == "Skill"))
        .collect();
    if !has_disallowed && !disallowed.is_empty() {
        spec.arg("--disallowedTools").arg(disallowed.join(","));
    }
    // Misty's own tool server checks every call and asks the owner for a signed answer when one is needed, so Claude
    // Code doesn't ask a second, unsigned time. Extra MCP servers appear here ONLY when authorized on the Bot's
    // signed card and enabled for this Bot in the Hub.
    if !spec.args.iter().any(|arg| arg == "--allowedTools") {
        let mut allowed = vec![format!("mcp__{}", config.allowed_mcp_server)];
        // A chat's other servers go on asking, as they do in every chat.
        let without_asking = if config.chat {
            &[]
        } else {
            config.extra_mcp_servers.as_slice()
        };
        for server in without_asking {
            if is_valid_extra_mcp_server(server, &config.allowed_mcp_server) {
                allowed.push(format!("mcp__{server}"));
            }
        }
        if config.skills_enabled {
            allowed.push("Skill".to_owned());
        }
        spec.arg("--allowedTools").arg(allowed.join(","));
    }
    if !has_setting_sources {
        // Ignore user, project, and local `.claude/settings.json` hooks & personal MCP servers.
        spec.arg("--setting-sources").arg("");
    }
    let settings = claude_settings_for_mode(&config.permission_mode, &[], true);
    if !has_settings {
        spec.arg("--settings").arg(settings.to_string());
    }
    if config.chat {
        return;
    }
    set_env(
        &mut spec.env,
        "CLAUDE_CONFIG_DIR",
        config.isolated_config_dir.as_os_str(),
    );
    // On a Mac, Claude Code keeps its sign-in in the keychain under a name made from its folder. This lets it find
    // the person's own sign-in itself, while its settings, memory and hooks stay in the Bot's folder.
    #[cfg(target_os = "macos")]
    set_env(
        &mut spec.env,
        "CLAUDE_SECURESTORAGE_CONFIG_DIR",
        std::env::var_os("CLAUDE_CONFIG_DIR").unwrap_or_default(),
    );
    set_env(
        &mut spec.env,
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
        "1",
    );
    set_env(&mut spec.env, "CLAUDE_CODE_ENABLE_TELEMETRY", "0");
    set_env(&mut spec.env, "MISTY_BOT_RUN", "1");
}

/// Applies Codex CLI lockdown flags and isolated `CODEX_HOME` directory.
pub fn apply_codex_lockdown(spec: &mut CommandSpec, config: &BotLockdownConfig) {
    if !config.enabled {
        return;
    }
    if config.chat {
        // The chat's own list of what is off is among the arguments already. Nothing may be written here in any mode.
        spec.arg("-c").arg("sandbox_mode=\"read-only\"");
        return;
    }
    set_env(
        &mut spec.env,
        "CODEX_HOME",
        config.isolated_config_dir.as_os_str(),
    );
    set_env(&mut spec.env, "MISTY_BOT_RUN", "1");
    let overrides = [
        "features.shell_tool=false",
        "features.web_search_request=false",
        "features.apply_patch_freeform=false",
        "project_doc_max_bytes=0",
        "sandbox_mode=\"read-only\"",
    ];
    for item in overrides {
        spec.arg("-c").arg(item);
    }
    if config.is_ask_mode() {
        spec.arg("-c").arg("approval_policy=\"untrusted\"");
    }
}

/// Injects Bot lockdown constraints into Codex `thread/start` config JSON.
pub fn apply_codex_thread_config(
    config_map: &mut serde_json::Map<String, Value>,
    lockdown: &BotLockdownConfig,
) {
    if !lockdown.enabled {
        return;
    }
    config_map.remove("bot_lockdown");
    config_map.remove("same_owner_control");
    config_map.insert("features.shell_tool".to_owned(), json!(false));
    config_map.insert("features.web_search_request".to_owned(), json!(false));
    config_map.insert("features.apply_patch_freeform".to_owned(), json!(false));
    if !lockdown.chat {
        config_map.insert("project_doc_max_bytes".to_owned(), json!(0));
    }
    if lockdown.is_ask_mode() {
        config_map.insert("autoAllowBashIfSandboxed".to_owned(), json!(false));
    }
}

/// Verifies the exact startup tool list reported by the CLI and fails closed
/// if ANY unexpected built-in or non-Misty tool is exposed.
pub fn verify_reported_tools(
    reported_tools: &[String],
    config: &BotLockdownConfig,
) -> Result<(), String> {
    if !config.enabled {
        return Ok(());
    }
    let primary_prefix = format!("mcp__{}__", config.allowed_mcp_server);
    let extra_prefixes: Vec<String> = config
        .extra_mcp_servers
        .iter()
        .filter(|srv| is_valid_extra_mcp_server(srv, &config.allowed_mcp_server))
        .map(|srv| format!("mcp__{srv}__"))
        .collect();
    let unexpected: Vec<&str> = reported_tools
        .iter()
        .map(String::as_str)
        .filter(|tool| {
            !tool.starts_with(&primary_prefix)
                && !extra_prefixes.iter().any(|prefix| tool.starts_with(prefix))
                && !(config.skills_enabled && *tool == "Skill")
                && !config.allowed_tools.iter().any(|allowed| allowed == tool)
        })
        .collect();
    if unexpected.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{}: {}",
            if config.chat {
                "This chat has its own computer, and the agent still had tools that work on yours, so it was stopped"
            } else {
                "Refused Bot run: CLI exposed unexpected tool(s) outside authorized MCP servers"
            },
            unexpected.join(", ")
        ))
    }
}

fn set_env(env: &mut Vec<(OsString, OsString)>, key: &str, value: impl Into<OsString>) {
    let key_os = OsString::from(key);
    let val_os = value.into();
    if let Some((_, existing)) = env.iter_mut().find(|(k, _)| *k == key_os) {
        *existing = val_os;
    } else {
        env.push((key_os, val_os));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn an_agent_a_bot_starts_is_held_in_its_sandbox() {
        let (mode, args) = helper_run(EngineKind::Claude).unwrap();
        assert_eq!(mode, MistyMode::AcceptEdits);
        assert_eq!(args[0], "--settings");
        let settings: Value = serde_json::from_str(&args[1]).unwrap();
        assert_eq!(settings["sandbox"]["enabled"], true);
        assert_eq!(settings["sandbox"]["failIfUnavailable"], true);
        assert_eq!(settings["sandbox"]["allowUnsandboxedCommands"], false);
        assert_eq!(
            settings["sandbox"]["filesystem"]["denyRead"],
            json!([crate::engine::private_files::home()])
        );
        let (_, args) = helper_run(EngineKind::GROK).unwrap();
        assert_eq!(args, grok::SANDBOX_ARGS);
        assert_eq!(helper_run(EngineKind::Codex).unwrap().0, MistyMode::Auto);
        for unheld in [EngineKind::GEMINI, EngineKind::AGY, EngineKind::HERMES] {
            assert!(helper_run(unheld).is_none());
        }
    }

    fn test_config(mode: &str) -> BotLockdownConfig {
        BotLockdownConfig::for_bot(mode, PathBuf::from("/tmp/misty-bot-isolated"))
    }

    #[test]
    fn claude_settings_never_auto_allows_bash_in_ask_mode_or_bot_runs() {
        for mode in ["ask", "supervised", "plan"] {
            let ordinary = claude_settings_for_mode(mode, &[], false);
            assert_eq!(
                ordinary["sandbox"]["autoAllowBashIfSandboxed"], false,
                "{mode}"
            );
        }
        let bot_bypass = claude_settings_for_mode("bypass", &[], true);
        assert_eq!(bot_bypass["sandbox"]["autoAllowBashIfSandboxed"], false);
        assert_eq!(bot_bypass["disableAllHooks"], true);
        assert_eq!(bot_bypass["enableAllProjectMcpServers"], false);
    }

    #[test]
    fn claude_lockdown_sets_strict_mcp_disallowed_tools_and_isolated_config_dir() {
        let mut spec = CommandSpec {
            program: PathBuf::from("claude"),
            args: Vec::new(),
            env: Vec::new(),
            cwd: PathBuf::from("/tmp/job"),
        };
        let cfg = test_config("ask");
        apply_claude_lockdown(&mut spec, &cfg);
        let args: Vec<String> = spec
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--strict-mcp-config".to_owned()));
        assert!(args
            .windows(2)
            .any(|w| w[0] == "--allowedTools" && w[1] == "mcp__misty"));
        assert!(args.contains(&"--disallowedTools".to_owned()));
        assert!(args.contains(&"--setting-sources".to_owned()));
        let disallowed = args
            .windows(2)
            .find(|w| w[0] == "--disallowedTools")
            .unwrap()[1]
            .as_str();
        for tool in ["Bash", "Read", "Write", "WebFetch", "WebSearch"] {
            assert!(disallowed.contains(tool), "missing {tool}");
        }
        assert!(spec
            .env
            .iter()
            .any(|(k, v)| k == "CLAUDE_CONFIG_DIR" && v == "/tmp/misty-bot-isolated"));
    }

    #[test]
    fn codex_lockdown_isolates_codex_home_and_disables_builtins() {
        let mut spec = CommandSpec {
            program: PathBuf::from("codex"),
            args: vec!["app-server".into()],
            env: Vec::new(),
            cwd: PathBuf::from("/tmp/job"),
        };
        let cfg = test_config("ask");
        apply_codex_lockdown(&mut spec, &cfg);
        let args: Vec<String> = spec
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"features.shell_tool=false".to_owned()));
        assert!(args.contains(&"features.web_search_request=false".to_owned()));
        assert!(args.contains(&"approval_policy=\"untrusted\"".to_owned()));
        assert!(spec
            .env
            .iter()
            .any(|(k, v)| k == "CODEX_HOME" && v == "/tmp/misty-bot-isolated"));
    }

    #[test]
    fn verify_reported_tools_allows_misty_mcp_and_fails_closed_on_unexpected_tools() {
        let cfg = test_config("ask");
        assert!(verify_reported_tools(&[], &cfg).is_ok());
        assert!(verify_reported_tools(
            &[
                "mcp__misty__memory_recall".into(),
                "mcp__misty__calendar_read".into(),
            ],
            &cfg
        )
        .is_ok());
        let err = verify_reported_tools(
            &[
                "mcp__misty__memory_recall".into(),
                "Bash".into(),
                "WebFetch".into(),
            ],
            &cfg,
        )
        .unwrap_err();
        assert!(err.contains("Bash") && err.contains("WebFetch"), "{err}");
        let foreign = verify_reported_tools(&["mcp__personal__ssh".into()], &cfg).unwrap_err();
        assert!(foreign.contains("mcp__personal__ssh"), "{foreign}");
        let unallowed_skill = verify_reported_tools(&["Skill".into()], &cfg).unwrap_err();
        assert!(unallowed_skill.contains("Skill"), "{unallowed_skill}");
    }

    #[test]
    fn extra_authorized_mcp_servers_and_skills_are_scoped_strictly() {
        let cfg = test_config("ask")
            .with_extra_mcp_servers(vec![
                "linear".into(),
                "misty".into(),
                "../evil".into(),
                "linear".into(),
            ])
            .with_skills_enabled(true);
        assert_eq!(cfg.extra_mcp_servers, vec!["linear".to_owned()]);
        assert!(cfg.skills_enabled);
        assert!(!cfg.disallowed_tools.iter().any(|t| t == "Skill"));
        assert!(cfg.disallowed_tools.iter().any(|t| t == "Bash"));

        let mut spec = CommandSpec {
            program: PathBuf::from("claude"),
            args: Vec::new(),
            env: Vec::new(),
            cwd: PathBuf::from("/tmp/job"),
        };
        apply_claude_lockdown(&mut spec, &cfg);
        let args: Vec<String> = spec
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args
            .windows(2)
            .any(|w| w[0] == "--allowedTools" && w[1] == "mcp__misty,mcp__linear,Skill"));
        let disallowed = args
            .windows(2)
            .find(|w| w[0] == "--disallowedTools")
            .unwrap()[1]
            .as_str();
        assert!(!disallowed.split(',').any(|t| t == "Skill"));
        assert!(disallowed.split(',').any(|t| t == "Bash"));

        assert!(verify_reported_tools(
            &[
                "mcp__misty__memory_recall".into(),
                "mcp__linear__list_issues".into(),
                "Skill".into(),
            ],
            &cfg
        )
        .is_ok());
        assert!(verify_reported_tools(&["mcp__notion__search".into()], &cfg).is_err());
        assert!(verify_reported_tools(&["Bash".into()], &cfg).is_err());
    }
}
