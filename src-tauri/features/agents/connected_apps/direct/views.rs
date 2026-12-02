use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Serialize;
use serde_json::{Map, Value};

use super::super::policy::{self, Kind};
use super::super::tools::{rejected, Failure};
use super::client;
use super::store::Connection;
use super::tools::{self, DirectTool};

pub const MIME_TYPE: &str = "text/html;profile=mcp-app";
const VIEWS_KEPT: Duration = Duration::from_secs(10 * 60);
const RESULTS_KEPT: usize = 64;
const RESULT_LIMIT: usize = 512 << 10;
const HTML_LIMIT: usize = 2 << 20;

pub fn resource_of(tool: &Value) -> Option<String> {
    let meta = &tool["_meta"];
    meta["ui"]["resourceUri"]
        .as_str()
        .or_else(|| meta["ui/resourceUri"].as_str())
        .filter(|uri| uri.starts_with("ui://"))
        .map(str::to_owned)
}

pub fn visible_to(tool: &Value, who: &str) -> bool {
    match tool["_meta"]["ui"]["visibility"].as_array() {
        Some(list) => list.iter().any(|item| item.as_str() == Some(who)),
        None => true,
    }
}

fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut sorted = Map::new();
            for key in keys {
                sorted.insert(key.clone(), canonical(&map[key]));
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        _ => value.clone(),
    }
}

fn result_key(connection: &str, tool: &str, arguments: &Value) -> String {
    format!("{connection}\n{tool}\n{}", canonical(arguments))
}

type Results = Mutex<Vec<(String, Value)>>;

fn results() -> &'static Results {
    static RESULTS: OnceLock<Results> = OnceLock::new();
    RESULTS.get_or_init(Default::default)
}

pub fn remember(connection: &str, tool: &str, arguments: &Value, result: &Value) {
    if result.to_string().len() > RESULT_LIMIT {
        return;
    }
    let key = result_key(connection, tool, arguments);
    let mut held = results().lock().unwrap_or_else(PoisonError::into_inner);
    held.retain(|(seen, _)| seen != &key);
    held.push((key, result.clone()));
    if held.len() > RESULTS_KEPT {
        held.remove(0);
    }
}

fn recall(connection: &str, tool: &str, arguments: &Value) -> Option<Value> {
    let key = result_key(connection, tool, arguments);
    results()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .rev()
        .find(|(seen, _)| seen == &key)
        .map(|(_, result)| result.clone())
}

#[derive(Clone)]
struct Resource {
    html: String,
    meta: Value,
}

type Resources = Mutex<HashMap<String, (Resource, Instant)>>;

fn resources() -> &'static Resources {
    static RESOURCES: OnceLock<Resources> = OnceLock::new();
    RESOURCES.get_or_init(Default::default)
}

fn same_mime(value: &str) -> bool {
    value
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .eq_ignore_ascii_case(MIME_TYPE)
}

fn unreadable(message: &str) -> Failure {
    rejected("apps_view_unreadable", message)
}

fn resource_in(uri: &str, read: &Value) -> Result<Resource, Failure> {
    let contents = read["contents"].as_array().cloned().unwrap_or_default();
    let content = contents
        .iter()
        .find(|item| item["uri"].as_str() == Some(uri))
        .or_else(|| contents.first())
        .ok_or_else(|| unreadable("The app sent no view."))?;
    if !same_mime(content["mimeType"].as_str().unwrap_or_default()) {
        return Err(unreadable("The app's view isn't one Misty can show."));
    }
    let html = match (content["text"].as_str(), content["blob"].as_str()) {
        (Some(text), _) => text.to_owned(),
        (None, Some(blob)) => base64::engine::general_purpose::STANDARD
            .decode(blob)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(|| unreadable("The app's view couldn't be read."))?,
        (None, None) => return Err(unreadable("The app's view is empty.")),
    };
    if html.len() > HTML_LIMIT {
        return Err(unreadable("The app's view is too large to show."));
    }
    Ok(Resource {
        html,
        meta: content["_meta"]["ui"].clone(),
    })
}

async fn read_raw(account: &str, connection: &Connection, uri: &str) -> Result<Value, Failure> {
    let http = tools::http()?;
    tools::with_token(account, connection, |token| {
        let (http, url, uri) = (http.clone(), connection.url.clone(), uri.to_owned());
        async move { client::read_resource(&http, &url, &token, &uri).await }
    })
    .await
}

async fn resource(account: &str, connection: &Connection, uri: &str) -> Result<Resource, Failure> {
    let key = format!("{}\n{uri}", connection.id);
    if let Some((kept, at)) = resources()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .cloned()
    {
        if at.elapsed() < VIEWS_KEPT {
            return Ok(kept);
        }
    }
    let read = resource_in(uri, &read_raw(account, connection, uri).await?)?;
    resources()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key, (read.clone(), Instant::now()));
    Ok(read)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewOpened {
    pub connection: String,
    pub uri: String,
    pub html: String,
    pub meta: Value,
    pub sandbox: String,
    pub tool: Value,
    pub result: Option<Value>,
}

pub async fn open(
    account: &str,
    slug: &str,
    arguments: &Value,
    requested: &str,
) -> Result<Option<ViewOpened>, Failure> {
    let Ok((connection, tool)) = tools::resolve(account, slug, requested).await else {
        return Ok(None);
    };
    let Some(uri) = tool.ui.clone() else {
        return Ok(None);
    };
    let found = resource(account, &connection, &uri).await?;
    Ok(Some(ViewOpened {
        sandbox: super::sandbox::address(&found.meta["csp"]),
        result: recall(&connection.id, &tool.name, arguments),
        connection: connection.id,
        tool: tool.definition,
        uri,
        html: found.html,
        meta: found.meta,
    }))
}

async fn connection_of(account: &str, id: &str) -> Result<Connection, Failure> {
    tools::connections(account)
        .await?
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| rejected("not_found", "That app isn't connected anymore."))
}

fn kind_of(connection: &Connection, tool: &DirectTool) -> Kind {
    let mut tags = Vec::new();
    if tool.read_only {
        tags.push("readOnlyHint".to_owned());
    }
    if tool.destructive {
        tags.push("destructiveHint".to_owned());
    }
    let slug = format!(
        "{}_{}",
        tools::upper(&connection.app),
        tools::upper(&tool.name)
    );
    policy::classify(&slug, &tags)
}

pub async fn call(
    account: &str,
    connection_id: &str,
    name: &str,
    arguments: &Value,
) -> Result<Value, Failure> {
    let connection = connection_of(account, connection_id).await?;
    let tool = tools::tools_of(account, &connection)
        .await?
        .into_iter()
        .find(|tool| tool.name == name)
        .ok_or_else(|| {
            rejected(
                "not_found",
                format!("{name} isn't one of this app's tools."),
            )
        })?;
    if !tool.for_app {
        return Err(rejected(
            "not_allowed",
            format!("{name} isn't open to the app's view."),
        ));
    }
    if matches!(
        kind_of(&connection, &tool),
        Kind::Consequential | Kind::Destructive
    ) {
        return Err(rejected(
            "apps_view_needs_approval",
            "Misty asks before anything is sent, shared or deleted, so this can't run from the app's view. Ask the agent to do it.",
        ));
    }
    let http = tools::http()?;
    tools::with_token(account, &connection, |token| {
        let (http, url, name) = (http.clone(), connection.url.clone(), tool.name.clone());
        let arguments = arguments.clone();
        async move { client::call(&http, &url, &token, &name, &arguments).await }
    })
    .await
}

pub async fn read(account: &str, connection_id: &str, uri: &str) -> Result<Value, Failure> {
    let connection = connection_of(account, connection_id).await?;
    read_raw(account, &connection, uri).await
}

fn person(webview: &tauri::Webview) -> Result<String, Failure> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(super::super::window_account(webview.label()))
    } else {
        Err(rejected(
            "not_allowed",
            "Only a profile's window can show an app's view.",
        ))
    }
}

#[tauri::command]
pub async fn apps_view_open(
    webview: tauri::Webview,
    tool_slug: String,
    arguments: Value,
    account: String,
) -> Result<Option<ViewOpened>, Failure> {
    let owner = person(&webview)?;
    if !tools::is_direct(&tool_slug) {
        return Ok(None);
    }
    open(&owner, &tool_slug, &arguments, &account).await
}

#[tauri::command]
pub async fn apps_view_call(
    webview: tauri::Webview,
    connection: String,
    name: String,
    arguments: Value,
) -> Result<Value, Failure> {
    let owner = person(&webview)?;
    call(&owner, &connection, &name, &arguments).await
}

#[tauri::command]
pub async fn apps_view_read(
    webview: tauri::Webview,
    connection: String,
    uri: String,
) -> Result<Value, Failure> {
    let owner = person(&webview)?;
    read(&owner, &connection, &uri).await
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
