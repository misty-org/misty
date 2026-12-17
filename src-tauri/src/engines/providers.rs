use std::collections::BTreeMap;
pub(crate) mod session_history;
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineProviderStatus {
    pub id: String,
    pub name: String,
    pub binary: String,
    pub installed: bool,
    pub resolved_path: Option<String>,
    pub install_program: Option<String>,
    pub install_args: Vec<String>,
    pub uninstall_program: Option<String>,
    pub uninstall_args: Vec<String>,
    pub supports_session_import: bool,
    pub scoped_session_import_version: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AcpCustomServer {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default = "default_protocol")]
    pub protocol: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_protocol() -> String {
    "acp".to_owned()
}

fn default_enabled() -> bool {
    true
}

const ACP_REGISTRY_KEY: &str = "acp_custom_servers";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredNativeSession {
    pub engine: String,
    pub id: String,
    pub title: String,
    pub modified_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound: Option<BoundSession>,
    #[serde(skip)]
    pub(crate) native_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoundSession {
    pub thread_id: String,
    pub channel_id: String,
    pub agent_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedSessionMessage {
    pub role: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedNativeSession {
    pub engine: String,
    pub id: String,
    pub title: String,
    pub messages: Vec<ImportedSessionMessage>,
    #[serde(default)]
    pub can_resume: bool,
}

struct BuiltinSpec {
    id: &'static str,
    name: &'static str,
    binary: &'static str,
    install: Option<(&'static str, &'static [&'static str])>,
    uninstall: Option<(&'static str, &'static [&'static str])>,
    import: bool,
}

const BUILTIN_PROVIDERS: &[BuiltinSpec] = &[
    BuiltinSpec {
        id: "claude",
        name: "Claude Code",
        binary: "claude",
        install: Some(("npm", &["install", "-g", "@anthropic-ai/claude-code"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@anthropic-ai/claude-code"])),
        import: true,
    },
    BuiltinSpec {
        id: "codex",
        name: "Codex",
        binary: "codex",
        install: Some(("npm", &["install", "-g", "@openai/codex"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@openai/codex"])),
        import: true,
    },
    BuiltinSpec {
        id: "grok",
        name: "Grok Build",
        binary: "grok",
        install: Some(("npm", &["install", "-g", "@xai-org/grok-cli"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@xai-org/grok-cli"])),
        import: false,
    },
    BuiltinSpec {
        id: "agy",
        name: "Antigravity",
        binary: "agy",
        install: Some(("brew", &["install", "antigravity"])),
        uninstall: Some(("brew", &["uninstall", "antigravity"])),
        import: false,
    },
    BuiltinSpec {
        id: "opencode",
        name: "OpenCode",
        binary: "opencode",
        install: Some(("npm", &["install", "-g", "opencode-ai"])),
        uninstall: Some(("npm", &["uninstall", "-g", "opencode-ai"])),
        import: false,
    },
    BuiltinSpec {
        id: "cursor",
        name: "Cursor",
        binary: "cursor-agent",
        install: Some(("brew", &["install", "cursor-cli"])),
        uninstall: Some(("brew", &["uninstall", "cursor-cli"])),
        import: false,
    },
    BuiltinSpec {
        id: "kiro",
        name: "Kiro",
        binary: "kiro-cli",
        install: Some(("brew", &["install", "kiro-cli"])),
        uninstall: Some(("brew", &["uninstall", "kiro-cli"])),
        import: false,
    },
    BuiltinSpec {
        id: "pi",
        name: "Pi",
        binary: "pi",
        install: Some(("npm", &["install", "-g", "@mariozechner/pi-coding-agent"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@mariozechner/pi-coding-agent"])),
        import: true,
    },
    BuiltinSpec {
        id: "muse",
        name: "Muse",
        binary: "muse",
        install: Some(("npm", &["install", "-g", "@muse-ai/cli"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@muse-ai/cli"])),
        import: false,
    },
    BuiltinSpec {
        id: "fx",
        name: "fx",
        binary: "fx",
        install: Some(("cargo", &["install", "fx-agent"])),
        uninstall: Some(("cargo", &["uninstall", "fx-agent"])),
        import: false,
    },
    // Additional Herdr-detected agent CLIs
    BuiltinSpec {
        id: "amp",
        name: "Amp",
        binary: "amp",
        install: Some(("npm", &["install", "-g", "@sourcegraph/amp"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@sourcegraph/amp"])),
        import: false,
    },
    BuiltinSpec {
        id: "cline",
        name: "Cline",
        binary: "cline",
        install: Some(("npm", &["install", "-g", "cline"])),
        uninstall: Some(("npm", &["uninstall", "-g", "cline"])),
        import: false,
    },
    BuiltinSpec {
        id: "devin",
        name: "Devin CLI",
        binary: "devin",
        install: Some(("npm", &["install", "-g", "@cognition-ai/devin-cli"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@cognition-ai/devin-cli"])),
        import: false,
    },
    BuiltinSpec {
        id: "droid",
        name: "Factory Droid",
        binary: "droid",
        install: Some(("npm", &["install", "-g", "@factory-ai/droid"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@factory-ai/droid"])),
        import: false,
    },
    BuiltinSpec {
        id: "gemini",
        name: "Gemini CLI",
        binary: "gemini",
        install: Some(("npm", &["install", "-g", "@google/gemini-cli"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@google/gemini-cli"])),
        import: false,
    },
    BuiltinSpec {
        id: "github-copilot",
        name: "GitHub Copilot",
        binary: "copilot",
        install: Some(("npm", &["install", "-g", "@github/copilot"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@github/copilot"])),
        import: false,
    },
    BuiltinSpec {
        id: "hermes",
        name: "Hermes",
        binary: "hermes",
        install: Some(("npm", &["install", "-g", "hermes-agent"])),
        uninstall: Some(("npm", &["uninstall", "-g", "hermes-agent"])),
        import: false,
    },
    BuiltinSpec {
        id: "kilo",
        name: "Kilo Code",
        binary: "kilo",
        install: Some(("npm", &["install", "-g", "@kilocode/cli"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@kilocode/cli"])),
        import: false,
    },
    BuiltinSpec {
        id: "kimi",
        name: "Kimi CLI",
        binary: "kimi",
        install: Some(("pipx", &["install", "kimi-cli"])),
        uninstall: Some(("pipx", &["uninstall", "kimi-cli"])),
        import: false,
    },
    BuiltinSpec {
        id: "letta",
        name: "Letta Code",
        binary: "letta",
        install: Some(("npm", &["install", "-g", "@letta-ai/letta-code"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@letta-ai/letta-code"])),
        import: false,
    },
    BuiltinSpec {
        id: "maki",
        name: "Maki",
        binary: "maki",
        install: Some(("cargo", &["install", "maki-cli"])),
        uninstall: Some(("cargo", &["uninstall", "maki-cli"])),
        import: false,
    },
    BuiltinSpec {
        id: "qodercli",
        name: "Qoder CLI",
        binary: "qodercli",
        install: Some(("npm", &["install", "-g", "@qoder-ai/qodercli"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@qoder-ai/qodercli"])),
        import: false,
    },
    BuiltinSpec {
        id: "qwen",
        name: "Qwen Code",
        binary: "qwen",
        install: Some(("npm", &["install", "-g", "@qwen-code/qwen-code"])),
        uninstall: Some(("npm", &["uninstall", "-g", "@qwen-code/qwen-code"])),
        import: false,
    },
];

#[tauri::command]
pub async fn engine_providers_list() -> Result<Vec<EngineProviderStatus>, String> {
    tokio::task::spawn_blocking(|| {
        let mut out = Vec::with_capacity(BUILTIN_PROVIDERS.len());
        for spec in BUILTIN_PROVIDERS {
            let resolved = which::which(spec.binary)
                .ok()
                .map(|p| p.to_string_lossy().into_owned());
            out.push(EngineProviderStatus {
                id: spec.id.to_owned(),
                name: spec.name.to_owned(),
                binary: spec.binary.to_owned(),
                installed: resolved.is_some(),
                resolved_path: resolved,
                install_program: spec.install.map(|(p, _)| p.to_owned()),
                install_args: spec
                    .install
                    .map(|(_, args)| args.iter().map(|s| (*s).to_owned()).collect())
                    .unwrap_or_default(),
                uninstall_program: spec.uninstall.map(|(p, _)| p.to_owned()),
                uninstall_args: spec
                    .uninstall
                    .map(|(_, args)| args.iter().map(|s| (*s).to_owned()).collect())
                    .unwrap_or_default(),
                supports_session_import: spec.import,
                scoped_session_import_version: spec.import.then_some(1),
            });
        }
        Ok(out)
    })
    .await
    .map_err(|err| err.to_string())?
}

fn run_pkg_command(program: &str, args: &[&str], verb: &str) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|err| format!("Couldn't run `{program}`: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("{verb} exited with {}", output.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[tauri::command]
pub async fn engine_provider_install(provider_id: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let spec = BUILTIN_PROVIDERS
            .iter()
            .find(|s| s.id == provider_id)
            .ok_or_else(|| format!("Unknown engine provider: {provider_id}"))?;
        let (program, args) = spec
            .install
            .ok_or_else(|| format!("{} has no automatic installer.", spec.name))?;
        run_pkg_command(program, args, "Installer")
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn engine_provider_uninstall(provider_id: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let spec = BUILTIN_PROVIDERS
            .iter()
            .find(|s| s.id == provider_id)
            .ok_or_else(|| format!("Unknown engine provider: {provider_id}"))?;
        let (program, args) = spec
            .uninstall
            .ok_or_else(|| format!("{} has no automatic uninstaller.", spec.name))?;
        run_pkg_command(program, args, "Uninstaller")
    })
    .await
    .map_err(|err| err.to_string())?
}

pub fn load_acp_custom_servers() -> Result<Vec<AcpCustomServer>, String> {
    Ok(
        crate::config::support::load_value::<Vec<AcpCustomServer>>(ACP_REGISTRY_KEY)?
            .unwrap_or_default(),
    )
}

fn save_acp_custom_servers(servers: &[AcpCustomServer]) -> Result<(), String> {
    crate::config::support::save_value(ACP_REGISTRY_KEY, servers)
}

#[tauri::command]
pub async fn engine_acp_servers_list() -> Result<Vec<AcpCustomServer>, String> {
    tokio::task::spawn_blocking(load_acp_custom_servers)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn engine_acp_servers_upsert(
    mut server: AcpCustomServer,
) -> Result<Vec<AcpCustomServer>, String> {
    tokio::task::spawn_blocking(move || {
        server.id = server.id.trim().to_owned();
        server.name = server.name.trim().to_owned();
        server.command = server.command.trim().to_owned();
        if server.id.is_empty() {
            server.id = format!("acp_{}", uuid::Uuid::new_v4().simple());
        }
        if server.name.is_empty() || server.command.is_empty() {
            return Err("Custom ACP server requires a name and command.".into());
        }
        if !matches!(
            server.protocol.as_str(),
            "acp" | "stream_json" | "pi_rpc" | "generic_jsonl"
        ) {
            server.protocol = "acp".to_owned();
        }
        let mut list = load_acp_custom_servers()?;
        if let Some(existing) = list.iter_mut().find(|item| item.id == server.id) {
            *existing = server;
        } else {
            list.push(server);
        }
        save_acp_custom_servers(&list)?;
        Ok(list)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn engine_acp_servers_delete(id: String) -> Result<Vec<AcpCustomServer>, String> {
    tokio::task::spawn_blocking(move || {
        let mut list = load_acp_custom_servers()?;
        list.retain(|item| item.id != id.trim());
        save_acp_custom_servers(&list)?;
        Ok(list)
    })
    .await
    .map_err(|err| err.to_string())?
}

// T3 scan/import are bound to a linked project. The renderer cannot name a transcript path.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn engine_sessions_discover<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    profile: String,
    window_id: String,
    space_id: String,
    folder: String,
    remote_key: String,
    validate_only: Option<bool>,
    project_id: Option<String>,
) -> Result<session_history::Listing, String> {
    let scope = session_history::Scope {
        account,
        profile,
        window_id,
        space_id,
        folder,
        remote_key,
    };
    let result = scope
        .read(&webview, None, validate_only.unwrap_or(false))
        .await?;
    #[cfg(desktop)]
    let result = if let Some(project) = project_id.filter(|_| !result.rows.is_empty()) {
        crate::engines::thread_workspace::discover_bound(&webview, &scope, &project, result).await?
    } else {
        result
    };
    #[cfg(not(desktop))]
    let _ = project_id;
    Ok(session_history::Listing {
        version: 1,
        sessions: result.rows,
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn engine_session_import<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    profile: String,
    window_id: String,
    space_id: String,
    folder: String,
    remote_key: String,
    engine: String,
    id: String,
) -> Result<ImportedNativeSession, String> {
    let scope = session_history::Scope {
        account,
        profile,
        window_id,
        space_id,
        folder,
        remote_key,
    };
    scope
        .read(&webview, Some((engine, id)), false)
        .await?
        .selected
        .ok_or_else(|| session_history::CHANGED.into())
}

#[cfg(test)]
mod tests;
