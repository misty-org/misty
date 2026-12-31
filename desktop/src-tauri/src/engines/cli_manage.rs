//! Managed agent CLI installation, version switching, and per-provider launch configuration
//! (extra arguments, environment variables with vault-sealed secrets, and model list timeout).
//!
//! Security invariants:
//! - Package names come exclusively from a fixed compile-time catalog (never user-supplied).
//! - Version strings are strictly validated against `^[0-9A-Za-z._+-]+$` (or `"latest"`), with no
//!   path traversal, leading dashes, or leading dots.
//! - Subprocesses always run with fixed argument arrays (`Command::new(...).args(...)`) and
//!   `GIT_TERMINAL_PROMPT=0` — never `sh -c` with interpolated strings.
//! - Blocked environment keys (`LD_*`, `DYLD_*`, `NODE_OPTIONS`, `PATH`, proxies, git hooks, etc.)
//!   are rejected unconditionally.
//! - Secret environment values are stored exclusively in the OS keychain / encrypted credential
//!   store and are never written to plaintext config, logs, or returned to the frontend.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "manages agent CLI installations under ~/.misty/shared/engines and probes installed binaries"
)]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Emitter;
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::config::channels::checked_engine;
use crate::config::engine_support::paths::InstallRoot;
use crate::config::engine_support::settings::read_settings;
use crate::config::provider_files::is_blocked_env_key;
use crate::config::support;

#[path = "cli_manage_config.rs"]
mod manage_config;
pub(crate) use manage_config::*;

#[path = "cli_manage_npm.rs"]
mod manage_npm;
use manage_npm::*;

const STORE_KEY: &str = "cli_manage_config_v1";
const PROGRESS_EVENT: &str = "engine-cli://manage-progress";
const DEFAULT_MODEL_LIST_TIMEOUT_SECS: u64 = 60;
const ALLOWED_MODEL_LIST_TIMEOUTS: &[u64] = &[60, 90, 120, 180];
const NPM_INSTALL_TIMEOUT: Duration = Duration::from_secs(180);
const NPM_REGISTRY_MAX_BYTES: usize = 8 * 1024 * 1024;
const CAPTURE_CAP_BYTES: usize = 512 * 1024;
const MAX_EXTRA_ARGS: usize = 64;
const MAX_EXTRA_ARG_LEN: usize = 512;
const MAX_ENV_ENTRIES: usize = 128;
const MAX_AVAILABLE_VERSIONS: usize = 24;

static MANAGE_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

#[derive(Clone, Copy, Debug)]
struct ManagedPackage {
    package: &'static str,
    binary: &'static str,
    storage_engine: &'static str,
}

fn managed_package(engine: &str) -> Option<ManagedPackage> {
    Some(match engine {
        "claude" => ManagedPackage {
            package: "@anthropic-ai/claude-code",
            binary: "claude",
            storage_engine: "claude",
        },
        "codex" => ManagedPackage {
            package: "@openai/codex",
            binary: "codex",
            storage_engine: "codex",
        },
        "gemini" => ManagedPackage {
            package: "@google/gemini-cli",
            binary: "gemini",
            storage_engine: "gemini",
        },
        "opencode" => ManagedPackage {
            package: "opencode-ai",
            binary: "opencode",
            storage_engine: "opencode",
        },
        "opencode2" => ManagedPackage {
            package: "opencode-ai",
            binary: "opencode",
            storage_engine: "opencode2",
        },
        // OpenRouter and Hugging Face run through the shared OpenCode CLI binary.
        "openrouter" | "huggingface" => ManagedPackage {
            package: "opencode-ai",
            binary: "opencode",
            storage_engine: "opencode",
        },
        "amp" => ManagedPackage {
            package: "@sourcegraph/amp",
            binary: "amp",
            storage_engine: "amp",
        },
        "reasonix" => ManagedPackage {
            package: "reasonix",
            binary: "reasonix",
            storage_engine: "reasonix",
        },
        "qwen-code" => ManagedPackage {
            package: "@qwen-code/qwen-code",
            binary: "qwen",
            storage_engine: "qwen-code",
        },
        "copilot" => ManagedPackage {
            package: "@github/copilot",
            binary: "copilot",
            storage_engine: "copilot",
        },
        "cline" => ManagedPackage {
            package: "cline",
            binary: "cline",
            storage_engine: "cline",
        },
        "kilo" => ManagedPackage {
            package: "@kilocode/cli",
            binary: "kilo",
            storage_engine: "kilo",
        },
        "pi" => ManagedPackage {
            package: "@mariozechner/pi-coding-agent",
            binary: "pi",
            storage_engine: "pi",
        },
        "omp" => ManagedPackage {
            package: "@oh-my-pi/pi-coding-agent",
            binary: "omp",
            storage_engine: "omp",
        },
        "aug" => ManagedPackage {
            package: "@augmentcode/auggie",
            binary: "auggie",
            storage_engine: "aug",
        },
        "codebuddy" => ManagedPackage {
            package: "@tencent-ai/codebuddy-code",
            binary: "codebuddy",
            storage_engine: "codebuddy",
        },
        "mimo-code" => ManagedPackage {
            package: "@xiaomi/mimo-code",
            binary: "mimo",
            storage_engine: "mimo-code",
        },
        "command-code" => ManagedPackage {
            package: "command-code",
            binary: "command-code",
            storage_engine: "command-code",
        },
        _ => return None,
    })
}

fn install_note(engine: &str) -> Option<&'static str> {
    match engine {
        "grok" => Some("Install Grok CLI from x.ai/cli, then set a custom path if needed."),
        "agy" => Some("Install Antigravity CLI from antigravity.google/docs/cli."),
        "cursor" => Some("Install Cursor CLI from cursor.com/cli."),
        "kiro" => Some("Install Kiro CLI from kiro.dev/docs/cli."),
        "droid" => Some("Install Droid CLI from docs.factory.com."),
        "kimi" => Some("Install Kimi Code CLI from kimi.com/code/docs."),
        "devin" => Some("Install Devin CLI from docs.devin.ai/cli."),
        "hermes" => Some("Install Hermes Agent from hermes-agent.nousresearch.com/docs."),
        "goose" => Some("Install Goose from github.com/aaif-goose/goose."),
        "muse" => Some("Install Muse Code from dev.meta.ai/docs/muse-code."),
        "openrouter" => Some("Uses the shared OpenCode CLI binary with your OpenRouter API key."),
        "huggingface" => Some("Uses the shared OpenCode CLI binary with your Hugging Face token."),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EnvEntryMode {
    Set,
    Unset,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoredEnvEntry {
    pub name: String,
    pub mode: EnvEntryMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default)]
    pub is_secret: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnvEntryView {
    pub name: String,
    pub mode: EnvEntryMode,
    pub value: Option<String>,
    pub is_secret: bool,
    pub has_value: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnvEntryInput {
    pub name: String,
    pub mode: EnvEntryMode,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub is_secret: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderLaunchConfig {
    /// `"managed"`, `"system"`, or `"custom"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary_source: Option<String>,
    /// `"latest"` or a concrete installed version such as `"1.0.24"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_version: Option<String>,
    #[serde(default)]
    pub auto_update: bool,
    #[serde(default)]
    pub extra_args: Vec<String>,
    #[serde(default)]
    pub env_vars: Vec<StoredEnvEntry>,
    /// `None` means follow `shared_model_list_timeout_secs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_list_timeout_secs: Option<u64>,
}

fn default_timeout_secs() -> u64 {
    DEFAULT_MODEL_LIST_TIMEOUT_SECS
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CliManageStore {
    #[serde(default = "default_timeout_secs")]
    pub shared_model_list_timeout_secs: u64,
    #[serde(default)]
    pub providers: BTreeMap<String, ProviderLaunchConfig>,
}

impl Default for CliManageStore {
    fn default() -> Self {
        Self {
            shared_model_list_timeout_secs: DEFAULT_MODEL_LIST_TIMEOUT_SECS,
            providers: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledVersion {
    pub version: String,
    pub binary_path: String,
    pub active: bool,
    pub installed_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CliManageInfo {
    pub engine: String,
    pub managed_supported: bool,
    pub package_name: Option<String>,
    pub binary_name: String,
    pub managed_binary_path: Option<String>,
    pub system_binary_path: Option<String>,
    pub custom_binary_path: Option<String>,
    pub binary_source: String,
    pub selected_version: String,
    pub active_version: Option<String>,
    pub installed_versions: Vec<InstalledVersion>,
    pub auto_update: bool,
    pub extra_args: Vec<String>,
    pub env_vars: Vec<EnvEntryView>,
    pub model_list_timeout_secs: Option<u64>,
    pub shared_model_list_timeout_secs: u64,
    pub effective_model_list_timeout_secs: u64,
    pub install_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AvailableVersions {
    pub engine: String,
    pub package_name: String,
    pub latest: Option<String>,
    pub versions: Vec<String>,
    pub installed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CliInstallResult {
    pub engine: String,
    pub version: String,
    pub binary_path: String,
    pub reported_version: Option<String>,
    pub info: CliManageInfo,
}

fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderLaunchConfigPatch {
    pub binary_source: Option<String>,
    pub auto_update: Option<bool>,
    pub extra_args: Option<Vec<String>>,
    pub env_vars: Option<Vec<EnvEntryInput>>,
    /// Outer Option = whether field is patched; inner Option = `None` to follow shared timeout.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub model_list_timeout_secs: Option<Option<u64>>,
    pub shared_model_list_timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionMeta {
    version: String,
    installed_at_ms: i64,
    reported_version: Option<String>,
}

// ---------------------------------------------------------------------------
// Keychain-backed secret storage for sensitive environment variables
// ---------------------------------------------------------------------------

type EnvSecrets = BTreeMap<String, String>;

fn secret_account(engine: &str) -> String {
    format!("cli-env/{engine}")
}

pub fn is_secret_env_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    // How many tokens a model may use is a number.
    let limit = upper.contains("MAX_") && upper.ends_with("_TOKENS");
    let upper = if limit {
        upper.trim_end_matches("_TOKENS")
    } else {
        &upper
    };
    [
        "KEY",
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "CREDENTIAL",
        "AUTH",
        "COOKIE",
        "PRIVATE",
    ]
    .iter()
    .any(|word| upper.contains(word))
        && !upper.ends_with("_FILE_DESCRIPTOR")
}

#[cfg(not(test))]
mod secret_store {
    pub fn load(account: &str) -> Result<Option<String>, String> {
        super::support::load_secret(account)
    }
    pub fn store(account: &str, value: &str) -> Result<(), String> {
        super::support::store_secret(account, value)
    }
    pub fn delete(account: &str) -> Result<(), String> {
        super::support::delete_secret(account)
    }
}

#[cfg(test)]
mod secret_store {
    use std::collections::HashMap;
    static SECRETS: parking_lot::Mutex<Option<HashMap<String, String>>> =
        parking_lot::Mutex::new(None);
    pub fn load(account: &str) -> Result<Option<String>, String> {
        Ok(SECRETS
            .lock()
            .as_ref()
            .and_then(|map| map.get(account).cloned()))
    }
    pub fn store(account: &str, value: &str) -> Result<(), String> {
        SECRETS
            .lock()
            .get_or_insert_with(HashMap::new)
            .insert(account.into(), value.into());
        Ok(())
    }
    pub fn delete(account: &str) -> Result<(), String> {
        if let Some(map) = SECRETS.lock().as_mut() {
            map.remove(account);
        }
        Ok(())
    }
}

fn load_env_secrets(engine: &str) -> Result<EnvSecrets, String> {
    match secret_store::load(&secret_account(engine))? {
        Some(raw) => serde_json::from_str(&raw)
            .map_err(|_| "Saved provider environment secrets couldn't be read.".into()),
        None => Ok(EnvSecrets::new()),
    }
}

fn save_env_secrets(engine: &str, secrets: &EnvSecrets) -> Result<(), String> {
    let account = secret_account(engine);
    if secrets.is_empty() {
        return secret_store::delete(&account);
    }
    let raw = serde_json::to_string(secrets).map_err(|e| e.to_string())?;
    secret_store::store(&account, &raw)
}

// ---------------------------------------------------------------------------
// Strict validation helpers
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Building Info view for Settings UI
// ---------------------------------------------------------------------------

fn build_manage_info(engine: &str) -> Result<CliManageInfo, String> {
    let engine = checked_engine(engine)?;
    let store = read_store()?;
    let cfg = store.providers.get(&engine).cloned().unwrap_or_default();
    let settings = read_settings().unwrap_or_default();
    let pkg = managed_package(&engine);
    let binary_name = super::cli_binary_name(&engine).to_string();
    let selected_version = cfg
        .selected_version
        .clone()
        .unwrap_or_else(|| "latest".to_string());
    let installed_versions = scan_installed_versions(&engine, &selected_version);
    let active_managed = installed_versions.iter().find(|v| v.active).cloned();
    let custom_binary_path = settings
        .bin_override(&engine)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let system_binary_path = super::resolve::find_cli_binary(&binary_name, None)
        .filter(|found| {
            let root = InstallRoot::here()
                .engine_dir(pkg.map(|p| p.storage_engine).unwrap_or(engine.as_str()));
            !found.starts_with(&root)
        })
        .map(|p| p.to_string_lossy().into_owned());
    let binary_source = if custom_binary_path.is_some()
        && cfg.binary_source.as_deref() != Some("managed")
        && cfg.binary_source.as_deref() != Some("system")
    {
        "custom".to_string()
    } else if let Some(source) = cfg.binary_source.clone() {
        source
    } else if active_managed.is_some() {
        "managed".to_string()
    } else {
        "system".to_string()
    };
    let secrets = load_env_secrets(&engine)?;
    let env_vars = cfg
        .env_vars
        .iter()
        .map(|entry| {
            let secret = entry.is_secret || is_secret_env_name(&entry.name);
            let has_value = match entry.mode {
                EnvEntryMode::Unset => false,
                EnvEntryMode::Set if secret => {
                    secrets.get(&entry.name).is_some_and(|v| !v.is_empty())
                }
                EnvEntryMode::Set => entry.value.as_deref().is_some_and(|v| !v.is_empty()),
            };
            EnvEntryView {
                name: entry.name.clone(),
                mode: entry.mode,
                value: if secret || entry.mode == EnvEntryMode::Unset {
                    None
                } else {
                    entry.value.clone()
                },
                is_secret: secret,
                has_value,
            }
        })
        .collect();
    let shared = store.shared_model_list_timeout_secs;
    let effective = cfg.model_list_timeout_secs.unwrap_or(shared);

    Ok(CliManageInfo {
        engine: engine.clone(),
        managed_supported: pkg.is_some(),
        package_name: pkg.map(|p| p.package.to_string()),
        binary_name,
        managed_binary_path: active_managed.as_ref().map(|v| v.binary_path.clone()),
        system_binary_path,
        custom_binary_path,
        binary_source,
        selected_version,
        active_version: active_managed.map(|v| v.version),
        installed_versions,
        auto_update: cfg.auto_update,
        extra_args: cfg.extra_args,
        env_vars,
        model_list_timeout_secs: cfg.model_list_timeout_secs,
        shared_model_list_timeout_secs: shared,
        effective_model_list_timeout_secs: effective,
        install_note: install_note(&engine).map(str::to_string),
    })
}

// ---------------------------------------------------------------------------
// npm registry lookup & safe subprocess install
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn engine_cli_manage_info<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: String,
) -> Result<CliManageInfo, String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || build_manage_info(&engine)).await
}

#[tauri::command]
pub async fn engine_cli_available_versions<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: String,
) -> Result<AvailableVersions, String> {
    super::commands::person_window(&webview)?;
    let engine = checked_engine(&engine)?;
    let pkg = managed_package(&engine)
        .ok_or_else(|| format!("{engine} is installed outside Misty's managed installer."))?;
    let (latest, versions) = fetch_npm_versions(pkg.package).await?;
    let installed_engine = engine.clone();
    let installed = super::commands::blocking(move || {
        Ok(scan_installed_versions(&installed_engine, "latest")
            .into_iter()
            .map(|item| item.version)
            .collect::<Vec<_>>())
    })
    .await?;
    Ok(AvailableVersions {
        engine,
        package_name: pkg.package.to_string(),
        latest,
        versions,
        installed,
    })
}

#[tauri::command]
pub async fn engine_cli_install<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    engine: String,
    version: Option<String>,
) -> Result<CliInstallResult, String> {
    super::commands::person_window(&webview)?;
    let window = webview.label().to_string();
    let engine = checked_engine(&engine)?;
    let pkg = managed_package(&engine)
        .ok_or_else(|| format!("{engine} is not managed by Misty's installer."))?;
    let requested = match version.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => validate_version(v)?,
        None => "latest".to_string(),
    };

    emit_progress(
        &app,
        &window,
        &engine,
        "resolving",
        Some(&requested),
        "Finding npm and resolving package version",
        10,
    );

    let npm_bin = super::resolve::find_program("npm").ok_or_else(|| {
        emit_progress(
            &app,
            &window,
            &engine,
            "error",
            Some(&requested),
            "npm was not found on PATH",
            0,
        );
        "Node.js and npm are required to install managed agent CLIs. Install Node.js first, then try again."
            .to_string()
    })?;

    let resolved_tag = if requested == "latest" {
        match fetch_npm_versions(pkg.package).await {
            Ok((Some(latest), _)) => latest,
            _ => "latest".to_string(),
        }
    } else {
        requested.clone()
    };

    let root = versions_root(&engine);
    std::fs::create_dir_all(&root).map_err(|e| {
        format!(
            "Couldn't create managed CLI directory {}: {e}",
            root.display()
        )
    })?;
    let stage_dir = root.join(format!(".staging-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Couldn't create staging directory: {e}"))?;

    emit_progress(
        &app,
        &window,
        &engine,
        "installing",
        Some(&resolved_tag),
        &format!("Installing {}@{}", pkg.package, resolved_tag),
        35,
    );

    let pkg_spec = format!("{}@{}", pkg.package, resolved_tag);
    let install_outcome = run_npm_install(&npm_bin, &stage_dir, &pkg_spec).await;
    let (ok, output) = match install_outcome {
        Ok(res) => res,
        Err(err) => {
            let _ = std::fs::remove_dir_all(&stage_dir);
            emit_progress(
                &app,
                &window,
                &engine,
                "error",
                Some(&resolved_tag),
                &err,
                0,
            );
            return Err(err);
        }
    };
    if !ok {
        let _ = std::fs::remove_dir_all(&stage_dir);
        let detail = if output.is_empty() {
            format!("npm install {} failed.", pkg_spec)
        } else {
            output.chars().take(1200).collect::<String>()
        };
        emit_progress(
            &app,
            &window,
            &engine,
            "error",
            Some(&resolved_tag),
            &detail,
            0,
        );
        return Err(detail);
    }

    let concrete_version = read_installed_package_version(&stage_dir, pkg.package)
        .and_then(|v| validate_version(&v).ok())
        .or_else(|| (resolved_tag != "latest").then_some(resolved_tag.clone()))
        .ok_or_else(|| {
            let _ = std::fs::remove_dir_all(&stage_dir);
            format!(
                "Installed {} but couldn't determine its version.",
                pkg.package
            )
        })?;

    emit_progress(
        &app,
        &window,
        &engine,
        "verifying",
        Some(&concrete_version),
        &format!("Verifying {} {}", pkg.binary, concrete_version),
        80,
    );

    let final_dir = version_dir(&engine, &concrete_version)?;
    if final_dir.exists() {
        let _ = std::fs::remove_dir_all(&final_dir);
    }
    if let Err(err) = std::fs::rename(&stage_dir, &final_dir) {
        let _ = std::fs::remove_dir_all(&stage_dir);
        let msg = format!("Couldn't move installed CLI into place: {err}");
        emit_progress(
            &app,
            &window,
            &engine,
            "error",
            Some(&concrete_version),
            &msg,
            0,
        );
        return Err(msg);
    }

    let Some(bin_path) = binary_in_prefix(&final_dir, pkg.binary) else {
        let _ = std::fs::remove_dir_all(&final_dir);
        let msg = format!(
            "Package {} installed, but executable '{}' was not found.",
            pkg.package, pkg.binary
        );
        emit_progress(
            &app,
            &window,
            &engine,
            "error",
            Some(&concrete_version),
            &msg,
            0,
        );
        return Err(msg);
    };

    let bin_text = bin_path.to_string_lossy().into_owned();
    let reported_version = super::resolve::version_of(&bin_text).await;
    let meta = VersionMeta {
        version: concrete_version.clone(),
        installed_at_ms: support::now_ms(),
        reported_version: reported_version.clone(),
    };
    if let Ok(raw) = serde_json::to_string_pretty(&meta) {
        let _ = std::fs::write(final_dir.join(".misty-version.json"), raw);
    }

    let engine_for_save = engine.clone();
    let requested_for_save = requested.clone();
    let concrete_for_save = concrete_version.clone();
    let info = super::commands::blocking(move || {
        let _guard = MANAGE_LOCK.lock();
        let mut store = read_store()?;
        let entry = store.providers.entry(engine_for_save.clone()).or_default();
        entry.binary_source = Some("managed".to_string());
        entry.selected_version = Some(if requested_for_save == "latest" {
            "latest".to_string()
        } else {
            concrete_for_save
        });
        write_store(&store)?;
        build_manage_info(&engine_for_save)
    })
    .await?;

    emit_progress(
        &app,
        &window,
        &engine,
        "done",
        Some(&concrete_version),
        &format!("Installed {} v{}", pkg.binary, concrete_version),
        100,
    );

    Ok(CliInstallResult {
        engine,
        version: concrete_version,
        binary_path: bin_text,
        reported_version,
        info,
    })
}

#[tauri::command]
pub async fn engine_cli_select_version<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: String,
    version: String,
) -> Result<CliManageInfo, String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || {
        let engine = checked_engine(&engine)?;
        let trimmed = version.trim();
        let _guard = MANAGE_LOCK.lock();
        let mut store = read_store()?;
        let entry = store.providers.entry(engine.clone()).or_default();
        if trimmed == "system" {
            entry.binary_source = Some("system".to_string());
        } else {
            let checked = validate_version(trimmed)?;
            if checked != "latest" {
                let installed = scan_installed_versions(&engine, &checked);
                if !installed.iter().any(|v| v.version == checked) {
                    return Err(format!("Version {checked} is not installed for {engine}."));
                }
            }
            entry.binary_source = Some("managed".to_string());
            entry.selected_version = Some(checked);
        }
        write_store(&store)?;
        build_manage_info(&engine)
    })
    .await
}

#[tauri::command]
pub async fn engine_cli_delete_version<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: String,
    version: String,
) -> Result<CliManageInfo, String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || {
        let engine = checked_engine(&engine)?;
        let checked = validate_version(&version)?;
        if checked == "latest" {
            return Err("Choose a specific installed version to delete.".into());
        }
        let _guard = MANAGE_LOCK.lock();
        let root = versions_root(&engine);
        let target = version_dir(&engine, &checked)?;
        if target.exists() {
            let canonical_root = std::fs::canonicalize(&root)
                .map_err(|e| format!("Couldn't verify versions root: {e}"))?;
            let canonical_target = std::fs::canonicalize(&target)
                .map_err(|e| format!("Couldn't verify version folder: {e}"))?;
            if !canonical_target.starts_with(&canonical_root) || canonical_target == canonical_root
            {
                return Err("Refusing to delete path outside Misty's managed CLI versions.".into());
            }
            std::fs::remove_dir_all(&canonical_target)
                .map_err(|e| format!("Couldn't delete version {checked}: {e}"))?;
        }
        let mut store = read_store()?;
        if let Some(entry) = store.providers.get_mut(&engine) {
            if entry.selected_version.as_deref() == Some(checked.as_str()) {
                entry.selected_version = Some("latest".to_string());
            }
        }
        write_store(&store)?;
        build_manage_info(&engine)
    })
    .await
}

#[tauri::command]
pub async fn engine_cli_launch_config_save<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: String,
    patch: ProviderLaunchConfigPatch,
) -> Result<CliManageInfo, String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || {
        let engine = checked_engine(&engine)?;
        let _guard = MANAGE_LOCK.lock();
        let mut store = read_store()?;

        if let Some(shared_secs) = patch.shared_model_list_timeout_secs {
            store.shared_model_list_timeout_secs = validate_timeout_secs(shared_secs)?;
        }

        let entry = store.providers.entry(engine.clone()).or_default();

        if let Some(source) = patch.binary_source {
            entry.binary_source = Some(validate_binary_source(&source)?);
        }
        if let Some(auto_update) = patch.auto_update {
            entry.auto_update = auto_update;
        }
        if let Some(extra_args) = patch.extra_args {
            entry.extra_args = validate_extra_args(&extra_args)?;
        }
        if let Some(timeout_patch) = patch.model_list_timeout_secs {
            entry.model_list_timeout_secs = match timeout_patch {
                Some(secs) => Some(validate_timeout_secs(secs)?),
                None => None,
            };
        }
        if let Some(env_inputs) = patch.env_vars {
            if env_inputs.len() > MAX_ENV_ENTRIES {
                return Err(format!(
                    "At most {MAX_ENV_ENTRIES} environment variables are allowed per provider."
                ));
            }
            let existing_secrets = load_env_secrets(&engine)?;
            let mut next_secrets = EnvSecrets::new();
            let mut next_entries = Vec::with_capacity(env_inputs.len());
            let mut seen_names = std::collections::HashSet::new();

            for input in env_inputs {
                let name = validate_env_name(&input.name)?;
                if !seen_names.insert(name.clone()) {
                    return Err(format!("Duplicate environment variable: {name}"));
                }
                let secret = input.is_secret || is_secret_env_name(&name);
                match input.mode {
                    EnvEntryMode::Unset => {
                        next_entries.push(StoredEnvEntry {
                            name,
                            mode: EnvEntryMode::Unset,
                            value: None,
                            is_secret: secret,
                        });
                    }
                    EnvEntryMode::Set => {
                        if secret {
                            if let Some(val) = input.value.filter(|v| !v.is_empty()) {
                                next_secrets.insert(name.clone(), val);
                            } else if let Some(prev) = existing_secrets.get(&name) {
                                next_secrets.insert(name.clone(), prev.clone());
                            }
                            next_entries.push(StoredEnvEntry {
                                name,
                                mode: EnvEntryMode::Set,
                                value: None,
                                is_secret: true,
                            });
                        } else {
                            let val = input.value.unwrap_or_default();
                            if val.contains('\0') {
                                return Err(format!(
                                    "Environment variable {name} cannot contain NUL bytes."
                                ));
                            }
                            next_entries.push(StoredEnvEntry {
                                name,
                                mode: EnvEntryMode::Set,
                                value: Some(val),
                                is_secret: false,
                            });
                        }
                    }
                }
            }
            save_env_secrets(&engine, &next_secrets)?;
            entry.env_vars = next_entries;
        }

        write_store(&store)?;
        build_manage_info(&engine)
    })
    .await
}

#[cfg(test)]
#[path = "cli_manage_tests.rs"]
mod tests;
