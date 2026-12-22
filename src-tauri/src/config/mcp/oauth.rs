//! Shared MCP OAuth gateway credentials & sign-in flow for any HTTP/SSE MCP server in `config/mcp/`.
//!
//! Reuses `agents::connected_apps::direct::oauth` (RFC 9728 Protected Resource Metadata,
//! RFC 8414 Authorization Server Metadata, RFC 7591 Dynamic Client Registration, and S256 PKCE)
//! and seals OAuth credentials in the OS keychain via `config::support`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::Digest;

use crate::agents::connected_apps::direct::oauth as direct_oauth;
use crate::config::support;

const INDEX_KEY: &str = "mcp_oauth_servers";
const REFRESH_EARLY_SECS: i64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpOAuthIndexEntry {
    pub server_id: String,
    pub server_name: String,
    pub url: String,
    pub expires_at: Option<i64>,
    pub has_refresh_token: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpOAuthCredentials {
    pub server_id: String,
    pub server_name: String,
    pub url: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub token_endpoint: String,
    pub resource: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
    pub updated_at: i64,
}

static OAUTH_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

#[cfg(not(test))]
mod secret_store {
    pub fn load(account: &str) -> Result<Option<String>, String> {
        super::support::load_secret(account)
    }
    pub fn store(account: &str, value: &str) -> Result<(), String> {
        super::support::store_secret(account, value)
    }
}

#[cfg(test)]
pub mod secret_store {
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
}

fn secret_account(server_id: &str) -> String {
    format!("mcp-oauth/{server_id}")
}

fn normalize_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_owned()
}

fn load_index() -> Result<BTreeMap<String, McpOAuthIndexEntry>, String> {
    Ok(support::load_value::<BTreeMap<String, McpOAuthIndexEntry>>(INDEX_KEY)?.unwrap_or_default())
}

fn save_index(index: &BTreeMap<String, McpOAuthIndexEntry>) -> Result<(), String> {
    support::save_value(INDEX_KEY, index)
}

pub fn save_credentials(creds: &McpOAuthCredentials) -> Result<(), String> {
    let _guard = OAUTH_LOCK.lock();
    let raw = serde_json::to_string(creds).map_err(|e| e.to_string())?;
    secret_store::store(&secret_account(&creds.server_id), &raw)?;
    let mut index = load_index()?;
    index.insert(
        creds.server_id.clone(),
        McpOAuthIndexEntry {
            server_id: creds.server_id.clone(),
            server_name: creds.server_name.clone(),
            url: creds.url.clone(),
            expires_at: creds.expires_at,
            has_refresh_token: creds.refresh_token.is_some(),
            updated_at: creds.updated_at,
        },
    );
    save_index(&index)
}

pub fn load_credentials(server_id: &str) -> Result<Option<McpOAuthCredentials>, String> {
    let _guard = OAUTH_LOCK.lock();
    match secret_store::load(&secret_account(server_id))? {
        Some(raw) => serde_json::from_str(&raw)
            .map(Some)
            .map_err(|_| "Saved MCP OAuth credentials couldn't be read.".into()),
        None => Ok(None),
    }
}

pub fn find_connection_for_url(url: &str) -> Option<McpOAuthIndexEntry> {
    let target = normalize_url(url);
    if target.is_empty() {
        return None;
    }
    let _guard = OAUTH_LOCK.lock();
    let index = load_index().ok()?;
    index
        .into_values()
        .find(|entry| normalize_url(&entry.url) == target)
}

/// Returns `(upstream_url, access_token)` for a connected MCP server, automatically refreshing
/// the OAuth token if it is near expiry or `force_refresh` is set.
pub async fn fresh_token(server_id: &str, force_refresh: bool) -> Result<(String, String), String> {
    let id = server_id.trim().to_owned();
    let creds = tokio::task::spawn_blocking(move || load_credentials(&id))
        .await
        .map_err(|e| e.to_string())??
        .ok_or_else(|| format!("MCP OAuth server `{server_id}` is not signed in."))?;

    let near_end = creds
        .expires_at
        .is_some_and(|end| end - REFRESH_EARLY_SECS <= chrono::Utc::now().timestamp());
    if !force_refresh && !near_end {
        return Ok((creds.url, creds.access_token));
    }

    let Some(refresh_token) = creds.refresh_token.clone() else {
        return Err(format!(
            "Sign-in expired for {}. Reconnect it in Settings.",
            creds.server_name
        ));
    };

    let http = support::http_client()?;
    let refreshed = direct_oauth::refresh(
        &http,
        &creds.token_endpoint,
        &creds.client_id,
        creds.client_secret.as_deref(),
        &creds.resource,
        &refresh_token,
    )
    .await?;

    let mut updated = creds;
    updated.access_token = refreshed.access_token.clone();
    updated.expires_at = refreshed.expires_at;
    if refreshed.refresh_token.is_some() {
        updated.refresh_token = refreshed.refresh_token;
    }
    updated.updated_at = support::now_ms();
    let url = updated.url.clone();
    let token = updated.access_token.clone();
    tokio::task::spawn_blocking(move || save_credentials(&updated))
        .await
        .map_err(|e| e.to_string())??;
    Ok((url, token))
}

#[cfg(test)]
mod tests {
    

}
