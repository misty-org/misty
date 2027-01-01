//! Managed MCP server configuration, live health/tool discovery, sealed local
//! secret storage, and per-tool enable/disable enforcement across engines.
//!
//! Security invariants:
//! - Bearer tokens, custom header values, and stdio environment variable values
//!   for Misty-managed servers are sealed locally in the OS keychain via
//!   `crate::account::credential_store`. They never enter SQLite plaintext,
//!   sync payloads, logs, or responses returned to the renderer.
//! - Stdio servers are always spawned with fixed argument arrays
//!   (`Command::new(command).args(&args)`), never through a shell (`sh -c`).
//! - Workspace-scoped CLI servers require an explicit confirmation fingerprint
//!   from `engine_mcp_probe_plan` before any command or network probe runs.

#[path = "mcp_cli_config.rs"]
pub mod cli_config;
#[path = "mcp_run_config.rs"]
pub mod run_config;
#[path = "mcp_servers.rs"]
pub mod servers;

use std::collections::{BTreeMap, BTreeSet};

use misty_core::storage::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use zeroize::Zeroizing;

use crate::starts::config::mcp::MISTY_SERVER_NAME;

pub use cli_config::*;
pub use run_config::*;
pub use servers::*;

pub const SECRET_SERVICE: &str = "com.mistysys.desktop";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SealedServerSecrets {
    pub bearer_token: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct ManagedServerRow {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env_keys: Vec<String>,
    pub header_keys: Vec<String>,
    pub auth_mode: String,
    pub engines: Vec<String>,
    pub enabled: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct DisabledToolRow {
    pub server_key: String,
    pub server_name: String,
    pub engine: String,
    pub tool_name: String,
}

/// A service the person connected in Misty, as its saved list has it.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Connected {
    url: String,
    access_token: String,
}

/// The token of a service the person connected, for a tool server at the same address.
pub async fn oauth_bearer_for_url(account: &str, target_url: &str) -> Option<String> {
    let entry = if account.is_empty() || account == "local" {
        "app-connections/local".to_owned()
    } else {
        format!("app-connections/account:{account}")
    };
    let raw =
        tokio::task::spawn_blocking(move || crate::starts::kept::secret(SECRET_SERVICE, &entry))
            .await
            .ok()?
            .ok()??;
    let connected: Vec<Connected> = serde_json::from_str(&raw).ok()?;
    let same = |url: &str| {
        url.trim_end_matches('/')
            .eq_ignore_ascii_case(target_url.trim_end_matches('/'))
    };
    connected
        .into_iter()
        .find(|one| same(&one.url))
        .map(|one| one.access_token)
        .filter(|token| !token.trim().is_empty())
}
