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

#[path = "cli_manage_config.rs"]
pub mod manage_config;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::starts::config::engine_support::paths::InstallRoot;
use crate::starts::config::provider_files::is_blocked_env_key;
use crate::starts::config::support;

pub use manage_config::*;

pub const STORE_KEY: &str = "cli_manage_config_v1";

pub const DEFAULT_MODEL_LIST_TIMEOUT_SECS: u64 = 60;

pub const ALLOWED_MODEL_LIST_TIMEOUTS: &[u64] = &[60, 90, 120, 180];

#[derive(Clone, Copy, Debug)]
pub struct ManagedPackage {
    pub package: &'static str,
    pub binary: &'static str,
    pub storage_engine: &'static str,
}

pub fn managed_package(engine: &str) -> Option<ManagedPackage> {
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

pub fn default_timeout_secs() -> u64 {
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionMeta {
    pub version: String,
    pub installed_at_ms: i64,
    pub reported_version: Option<String>,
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

pub fn load_env_secrets(engine: &str) -> Result<EnvSecrets, String> {
    match support::load_secret(&secret_account(engine))? {
        Some(raw) => serde_json::from_str(&raw)
            .map_err(|_| "Saved provider environment secrets couldn't be read.".into()),
        None => Ok(EnvSecrets::new()),
    }
}

pub type EnvSecrets = BTreeMap<String, String>;

pub fn secret_account(engine: &str) -> String {
    format!("cli-env/{engine}")
}
