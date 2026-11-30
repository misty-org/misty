//! Following a cloud drive's own change feed, so its listing is read again only when something in
//! it changed. Dropbox holds a long poll open and answers the moment a change lands. Google Drive and
//! OneDrive push only to a public HTTPS webhook, which a computer at home can't offer, so their change
//! cursor (Drive's page token, OneDrive's delta link) is asked once a minute; that call is cheap and
//! returns nothing while nothing changed. A change queues the source's listing job. The feed ends when
//! the source is removed.
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
    time::Duration,
};

use serde_json::{json, Value};
use sources::{Origin, SourceId, Sources};

const ASK_EVERY: Duration = Duration::from_secs(60);
const AFTER_FAILURE: Duration = Duration::from_secs(300);

static FOLLOWING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn has_feed(service: &str) -> bool {
    matches!(service, "gdrive" | "onedrive" | "dropbox")
}

fn token(id: &SourceId) -> Result<String, String> {
    super::secrets_of(id)?
        .get("access_token")
        .cloned()
        .ok_or_else(|| "Sign in to that storage again.".to_owned())
}

fn present(id: &SourceId) -> Option<String> {
    let source = Sources::get().ok()?.source(id).ok()?;
    match source.origin {
        Origin::Cloud { service, .. } => Some(service),
        _ => None,
    }
}

fn changed(id: &SourceId) {
    if let Ok(source) = Sources::get().and_then(|sources| sources.source(id)) {
        let _ = sources::index::index_now(&source);
    }
}

async fn json_call(
    http: &reqwest::Client,
    request: reqwest::RequestBuilder,
) -> Result<Value, String> {
    let _ = http;
    let response = request.send().await.map_err(|error| error.to_string())?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        return Err(format!("The storage answered {status}."));
    }
    Ok(body)
}

async fn dropbox(http: &reqwest::Client, id: &SourceId, root: &str) -> Result<(), String> {
    let path = if root.trim_matches('/').is_empty() {
        String::new()
    } else {
        format!("/{}", root.trim_matches('/'))
    };
    loop {
        let latest = json_call(
            http,
            http.post("https://api.dropboxapi.com/2/files/list_folder/get_latest_cursor")
                .bearer_auth(token(id)?)
                .json(&json!({ "path": path, "recursive": true })),
        )
        .await?;
        let cursor = latest["cursor"]
            .as_str()
            .ok_or("Dropbox sent no cursor.")?
            .to_owned();
        loop {
            if present(id).is_none() {
                return Ok(());
            }
            let answer = json_call(
                http,
                http.post("https://notify.dropboxapi.com/2/files/list_folder/longpoll")
                    .json(&json!({ "cursor": cursor, "timeout": 480 })),
            )
            .await?;
            if let Some(backoff) = answer["backoff"].as_u64() {
                tokio::time::sleep(Duration::from_secs(backoff)).await;
            }
            if answer["changes"].as_bool() == Some(true) {
                changed(id);
                break;
            }
        }
    }
}

async fn gdrive(http: &reqwest::Client, id: &SourceId) -> Result<(), String> {
    let start = json_call(
        http,
        http.get("https://www.googleapis.com/drive/v3/changes/startPageToken")
            .bearer_auth(token(id)?),
    )
    .await?;
    let mut page = start["startPageToken"]
        .as_str()
        .ok_or("Google Drive sent no page token.")?
        .to_owned();
    loop {
        tokio::time::sleep(ASK_EVERY).await;
        if present(id).is_none() {
            return Ok(());
        }
        let mut any = false;
        loop {
            let answer = json_call(
                http,
                http.get("https://www.googleapis.com/drive/v3/changes")
                    .bearer_auth(token(id)?)
                    .query(&[
                        ("pageToken", page.as_str()),
                        ("fields", "newStartPageToken,nextPageToken,changes(fileId)"),
                        ("pageSize", "100"),
                    ]),
            )
            .await?;
            any |= answer["changes"]
                .as_array()
                .is_some_and(|changes| !changes.is_empty());
            if let Some(next) = answer["nextPageToken"].as_str() {
                page = next.to_owned();
                continue;
            }
            if let Some(fresh) = answer["newStartPageToken"].as_str() {
                page = fresh.to_owned();
            }
            break;
        }
        if any {
            changed(id);
        }
    }
}

async fn onedrive(http: &reqwest::Client, id: &SourceId) -> Result<(), String> {
    let start = json_call(
        http,
        http.get("https://graph.microsoft.com/v1.0/me/drive/root/delta?token=latest")
            .bearer_auth(token(id)?),
    )
    .await?;
    let mut link = start["@odata.deltaLink"]
        .as_str()
        .ok_or("OneDrive sent no delta link.")?
        .to_owned();
    loop {
        tokio::time::sleep(ASK_EVERY).await;
        if present(id).is_none() {
            return Ok(());
        }
        let mut any = false;
        let mut next = link.clone();
        loop {
            let answer = json_call(http, http.get(&next).bearer_auth(token(id)?)).await?;
            any |= answer["value"]
                .as_array()
                .is_some_and(|value| !value.is_empty());
            if let Some(more) = answer["@odata.nextLink"].as_str() {
                next = more.to_owned();
                continue;
            }
            if let Some(fresh) = answer["@odata.deltaLink"].as_str() {
                link = fresh.to_owned();
            }
            break;
        }
        if any {
            changed(id);
        }
    }
}

pub(crate) fn follow(id: &SourceId) {
    let Some(service) = present(id) else { return };
    if !has_feed(&service) {
        return;
    }
    if !FOLLOWING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(id.0.clone())
    {
        return;
    }
    let id = id.clone();
    tauri::async_runtime::spawn(async move {
        let Ok(http) = crate::engine_config::support::http_client() else {
            return;
        };
        loop {
            let Some(service) = present(&id) else { break };
            let root = Sources::get()
                .ok()
                .and_then(|sources| sources.source(&id).ok())
                .and_then(|source| match source.origin {
                    Origin::Cloud { root, .. } => Some(root),
                    _ => None,
                })
                .unwrap_or_default();
            let followed = match service.as_str() {
                "dropbox" => dropbox(&http, &id, &root).await,
                "gdrive" => gdrive(&http, &id).await,
                "onedrive" => onedrive(&http, &id).await,
                _ => break,
            };
            match followed {
                Ok(()) => break,
                Err(_) => tokio::time::sleep(AFTER_FAILURE).await,
            }
        }
        FOLLOWING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&id.0);
    });
}
