use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::super::tools::{rejected, Failure};
use super::client::{self, CallError};
use super::oauth;
use super::store::{self, Connection};

pub const SLUG_PREFIX: &str = "MCP_";
const TOOLS_KEPT: Duration = Duration::from_secs(10 * 60);
const REFRESH_EARLY: i64 = 60;

#[derive(Clone, Debug)]
pub struct DirectTool {
    pub slug: String,
    pub name: String,
    pub read_only: bool,
    pub destructive: bool,
    pub ui: Option<String>,
    pub for_model: bool,
    pub for_app: bool,
    pub definition: Value,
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

pub fn slug_of(app: &str, tool: &str) -> String {
    let mut slug = format!("{SLUG_PREFIX}{}_{}", upper(app), upper(tool));
    slug.truncate(128);
    slug
}

pub fn is_direct(slug: &str) -> bool {
    slug.starts_with(SLUG_PREFIX)
}

pub fn tool_of(app: &str, tool: &Value) -> Option<DirectTool> {
    let name = tool["name"].as_str()?.to_owned();
    let hint = |key: &str| tool["annotations"][key].as_bool() == Some(true);
    Some(DirectTool {
        slug: slug_of(app, &name),
        read_only: hint("readOnlyHint"),
        destructive: hint("destructiveHint"),
        ui: super::views::resource_of(tool),
        for_model: super::views::visible_to(tool, "model"),
        for_app: super::views::visible_to(tool, "app"),
        definition: tool.clone(),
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
    let tools: Vec<DirectTool> = listed
        .iter()
        .filter_map(|tool| tool_of(&connection.app, tool))
        .collect();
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

pub(super) async fn resolve(
    account: &str,
    slug: &str,
    requested: &str,
) -> Result<(Connection, DirectTool), Failure> {
    let list = connections(account).await?;
    let mut matches = Vec::new();
    for connection in &list {
        if !slug.starts_with(&format!("{SLUG_PREFIX}{}_", upper(&connection.app))) {
            continue;
        }
        if let Some(tool) = tools_of(account, connection)
            .await?
            .into_iter()
            .find(|tool| tool.for_model && tool.slug == slug)
        {
            matches.push((connection.clone(), tool));
        }
    }
    let requested = requested.trim();
    if !requested.is_empty() {
        return matches
            .into_iter()
            .find(|(connection, _)| connection.id == requested)
            .ok_or_else(|| {
                rejected(
                    "invalid_request",
                    "That account isn't one of the user's for this app.",
                )
            });
    }
    match matches.len() {
        0 => Err(rejected(
            "invalid_request",
            format!("Unknown app tool {slug}."),
        )),
        1 => Ok(matches.remove(0)),
        _ => Err(rejected(
            "invalid_request",
            format!(
                "Several connections have this tool. Pass account as one of: {}.",
                matches
                    .iter()
                    .map(|(connection, _)| connection.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
