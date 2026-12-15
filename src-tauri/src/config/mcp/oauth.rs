//! Shared MCP OAuth gateway credentials & sign-in flow for any HTTP/SSE MCP server in `config/mcp/`.
//!
//! Reuses `agents::connected_apps::direct::oauth` (RFC 9728 Protected Resource Metadata,
//! RFC 8414 Authorization Server Metadata, RFC 7591 Dynamic Client Registration, and S256 PKCE)
//! and seals OAuth credentials in the OS keychain via `config::support`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpOAuthStatus {
    pub server_id: String,
    pub server_name: String,
    pub url: String,
    pub connected: bool,
    pub needs_reauth: bool,
    pub expires_at: Option<i64>,
    pub has_refresh_token: bool,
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
    pub fn delete(account: &str) -> Result<(), String> {
        super::support::delete_secret(account)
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
    pub fn delete(account: &str) -> Result<(), String> {
        if let Some(map) = SECRETS.lock().as_mut() {
            map.remove(account);
        }
        Ok(())
    }
}

fn secret_account(server_id: &str) -> String {
    format!("mcp-oauth/{server_id}")
}

fn normalize_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_owned()
}

/// Deterministic, URL-path-safe server identifier derived from server name and upstream URL.
pub fn server_id_for(name: &str, url: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(24)
        .collect();
    let slug = if slug.is_empty() { "mcp" } else { &slug };
    let digest = Sha256::digest(normalize_url(url).as_bytes());
    let hex_hash = hex::encode(digest);
    format!("{slug}-{}", &hex_hash[..8])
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

pub fn delete_credentials(server_id: &str) -> Result<(), String> {
    let _guard = OAUTH_LOCK.lock();
    secret_store::delete(&secret_account(server_id))?;
    let mut index = load_index()?;
    index.remove(server_id);
    save_index(&index)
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

fn status_of(entry: &McpOAuthIndexEntry) -> McpOAuthStatus {
    let now = chrono::Utc::now().timestamp();
    let expired = entry.expires_at.is_some_and(|exp| exp <= now);
    McpOAuthStatus {
        server_id: entry.server_id.clone(),
        server_name: entry.server_name.clone(),
        url: entry.url.clone(),
        connected: true,
        needs_reauth: expired && !entry.has_refresh_token,
        expires_at: entry.expires_at,
        has_refresh_token: entry.has_refresh_token,
    }
}

pub fn list_statuses(filter: Option<&[String]>) -> Result<Vec<McpOAuthStatus>, String> {
    let _guard = OAUTH_LOCK.lock();
    let index = load_index()?;
    let statuses = match filter {
        Some(ids) => ids
            .iter()
            .map(|id| match index.get(id) {
                Some(entry) => status_of(entry),
                None => McpOAuthStatus {
                    server_id: id.clone(),
                    server_name: String::new(),
                    url: String::new(),
                    connected: false,
                    needs_reauth: false,
                    expires_at: None,
                    has_refresh_token: false,
                },
            })
            .collect(),
        None => index.values().map(status_of).collect(),
    };
    Ok(statuses)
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

#[tauri::command]
pub async fn engine_mcp_oauth_start(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    server_id: Option<String>,
    server_name: String,
    url: String,
) -> Result<McpOAuthStatus, String> {
    if !(crate::config::host::host().is_person_window)(webview.label()) {
        return Err("Only a profile's window can do this.".into());
    }
    let clean_url = url.trim().to_owned();
    let parsed = url::Url::parse(&clean_url)
        .map_err(|_| "MCP server URL must be a valid http(s) URL.".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("MCP OAuth only supports http:// or https:// servers.".into());
    }
    let resolved_id = server_id
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| server_id_for(&server_name, &clean_url));

    let http = support::http_client()?;
    let discovered = match direct_oauth::discover(&http, &clean_url).await {
        direct_oauth::Access::Keyless(found) => found,
        direct_oauth::Access::Open => {
            return Err("This MCP server does not require OAuth sign-in.".into());
        }
        direct_oauth::Access::NeedsApp => {
            return Err(
                "This MCP server requires a pre-registered OAuth client rather than dynamic client registration."
                    .into(),
            );
        }
        direct_oauth::Access::Unreachable => {
            return Err(
                "Misty couldn't discover OAuth endpoints for this MCP server. Check the URL and try again."
                    .into(),
            );
        }
    };

    let sign_in = direct_oauth::begin(&http, &discovered, None).await?;
    let registered = sign_in.registered.clone();
    {
        use tauri_plugin_opener::OpenerExt as _;
        app.opener()
            .open_url(&sign_in.authorize_url, None::<&str>)
            .map_err(|_| "Misty couldn't open the browser for OAuth sign-in.".to_owned())?;
    }
    let tokens = sign_in.finish(&http, &discovered).await?;

    let creds = McpOAuthCredentials {
        server_id: resolved_id.clone(),
        server_name: server_name.trim().to_owned(),
        url: clean_url.clone(),
        client_id: registered.client_id,
        client_secret: registered.client_secret,
        token_endpoint: discovered.token_endpoint,
        resource: discovered.resource,
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token.clone(),
        expires_at: tokens.expires_at,
        updated_at: support::now_ms(),
    };
    let status = McpOAuthStatus {
        server_id: resolved_id,
        server_name: creds.server_name.clone(),
        url: clean_url,
        connected: true,
        needs_reauth: false,
        expires_at: tokens.expires_at,
        has_refresh_token: tokens.refresh_token.is_some(),
    };
    tokio::task::spawn_blocking(move || save_credentials(&creds))
        .await
        .map_err(|e| e.to_string())??;
    Ok(status)
}

#[tauri::command]
pub async fn engine_mcp_oauth_status(
    webview: tauri::Webview,
    server_ids: Option<Vec<String>>,
) -> Result<Vec<McpOAuthStatus>, String> {
    if !(crate::config::host::host().is_person_window)(webview.label()) {
        return Err("Only a profile's window can do this.".into());
    }
    tokio::task::spawn_blocking(move || list_statuses(server_ids.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn engine_mcp_oauth_disconnect(
    webview: tauri::Webview,
    server_id: String,
) -> Result<(), String> {
    if !(crate::config::host::host().is_person_window)(webview.label()) {
        return Err("Only a profile's window can do this.".into());
    }
    tokio::task::spawn_blocking(move || delete_credentials(server_id.trim()))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_id_is_deterministic_and_url_safe() {
        let a = server_id_for("Linear MCP!", "https://mcp.linear.app/sse/");
        let b = server_id_for("Linear MCP!", "https://mcp.linear.app/sse");
        assert_eq!(a, b);
        assert!(a
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }

    #[test]
    fn credentials_round_trip_and_disconnect_clears_index() {
        let scratch = std::env::temp_dir().join(format!("misty-oauth-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&scratch).unwrap();
        let _home = support::TestHome::set(&scratch);
        let id = server_id_for("Notion", "https://mcp.notion.com/mcp");
        let creds = McpOAuthCredentials {
            server_id: id.clone(),
            server_name: "Notion".into(),
            url: "https://mcp.notion.com/mcp".into(),
            client_id: "cid".into(),
            client_secret: None,
            token_endpoint: "https://mcp.notion.com/token".into(),
            resource: "https://mcp.notion.com/mcp".into(),
            access_token: "tok-123".into(),
            refresh_token: Some("ref-456".into()),
            expires_at: Some(chrono::Utc::now().timestamp() + 3600),
            updated_at: support::now_ms(),
        };
        save_credentials(&creds).unwrap();
        let found = find_connection_for_url("https://mcp.notion.com/mcp/").unwrap();
        assert_eq!(found.server_id, id);
        let loaded = load_credentials(&id).unwrap().unwrap();
        assert_eq!(loaded.access_token, "tok-123");
        let statuses = list_statuses(Some(std::slice::from_ref(&id))).unwrap();
        assert!(statuses[0].connected);
        assert!(!statuses[0].needs_reauth);

        delete_credentials(&id).unwrap();
        assert!(load_credentials(&id).unwrap().is_none());
        assert!(find_connection_for_url("https://mcp.notion.com/mcp").is_none());
        let _ = std::fs::remove_dir_all(&scratch);
    }
}
