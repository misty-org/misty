use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::super::tools::{rejected, Failure};
use super::client::{self, CallError};
use super::oauth;
use super::store::{self, Connection};

const TOOLS_KEPT: Duration = Duration::from_secs(10 * 60);
const REFRESH_EARLY: i64 = 60;

#[derive(Clone, Debug)]
pub struct DirectTool {
    pub name: String,
    pub read_only: bool,
    pub destructive: bool,
    pub for_app: bool,
}

pub(super) fn upper(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

pub fn tool_of(tool: &Value) -> Option<DirectTool> {
    let name = tool["name"].as_str()?.to_owned();
    let hint = |key: &str| tool["annotations"][key].as_bool() == Some(true);
    Some(DirectTool {
        read_only: hint("readOnlyHint"),
        destructive: hint("destructiveHint"),
        for_app: super::views::visible_to(tool, "app"),
        name,
    })
}

type ToolCache = Mutex<HashMap<String, (Vec<DirectTool>, Instant)>>;

fn tool_cache() -> &'static ToolCache {
    static CACHE: std::sync::OnceLock<ToolCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

pub(super) fn http() -> Result<reqwest::Client, Failure> {
    crate::config::support::http_client().map_err(|_| {
        rejected(
            "apps_unreachable",
            "Misty couldn't reach this app. Try again.",
        )
    })
}

fn storage(message: String) -> Failure {
    rejected("apps_storage", message)
}

pub async fn connections(account: &str) -> Result<Vec<Connection>, Failure> {
    let account = account.to_owned();
    store::blocking(move || store::list(&account))
        .await
        .map_err(storage)
}

async fn fresh_token(
    account: &str,
    connection: &Connection,
    force: bool,
) -> Result<String, Failure> {
    let near_end = connection
        .expires_at
        .is_some_and(|end| end - REFRESH_EARLY <= chrono::Utc::now().timestamp());
    if !force && !near_end {
        return Ok(connection.access_token.clone());
    }
    let Some(refresh_token) = connection.refresh_token.clone() else {
        return Err(signed_out(connection));
    };
    let tokens = oauth::refresh(
        &http()?,
        &connection.token_endpoint,
        &connection.client_id,
        connection.client_secret.as_deref(),
        &connection.resource,
        &refresh_token,
    )
    .await
    .map_err(|_| signed_out(connection))?;
    let (account, id, saved) = (account.to_owned(), connection.id.clone(), tokens.clone());
    store::blocking(move || {
        store::update(&account, |items| {
            if let Some(item) = items.iter_mut().find(|item| item.id == id) {
                item.access_token = saved.access_token.clone();
                item.expires_at = saved.expires_at;
                if saved.refresh_token.is_some() {
                    item.refresh_token = saved.refresh_token.clone();
                }
            }
        })
    })
    .await
    .map_err(storage)?;
    Ok(tokens.access_token)
}

fn signed_out(connection: &Connection) -> Failure {
    rejected(
        "apps_not_connected",
        format!(
            "The user's sign-in to {} has ended. Ask them to connect it again in Misty's Apps.",
            connection.name
        ),
    )
}

pub(super) async fn with_token<T, F, Fut>(
    account: &str,
    connection: &Connection,
    work: F,
) -> Result<T, Failure>
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Result<T, CallError>>,
{
    let token = fresh_token(account, connection, false).await?;
    match work(token).await {
        Err(CallError::Unauthorized) => {
            let token = fresh_token(account, connection, true).await?;
            match work(token).await {
                Err(CallError::Unauthorized) => Err(signed_out(connection)),
                Err(CallError::Failed(message)) => Err(rejected("apps_rejected", message)),
                Ok(value) => Ok(value),
            }
        }
        Err(CallError::Failed(message)) => Err(rejected("apps_rejected", message)),
        Ok(value) => Ok(value),
    }
}

pub async fn tools_of(account: &str, connection: &Connection) -> Result<Vec<DirectTool>, Failure> {
    if let Some((tools, at)) = tool_cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&connection.id)
        .cloned()
    {
        if at.elapsed() < TOOLS_KEPT {
            return Ok(tools);
        }
    }
    let http = http()?;
    let url = connection.url.clone();
    let listed = with_token(account, connection, |token| {
        let (http, url) = (http.clone(), url.clone());
        async move { client::tools(&http, &url, &token).await }
    })
    .await?;
    let tools: Vec<DirectTool> = listed.iter().filter_map(tool_of).collect();
    tool_cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(connection.id.clone(), (tools.clone(), Instant::now()));
    Ok(tools)
}

pub fn forget_tools(connection_id: &str) {
    tool_cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(connection_id);
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
