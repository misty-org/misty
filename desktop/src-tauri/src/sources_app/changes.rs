//! Following a cloud drive's own change feed, so its listing is read again only when something in
//! it changed. Dropbox holds a long poll open and answers the moment a change lands. Google Drive and
//! OneDrive push only to a public HTTPS webhook, which a computer at home can't offer, so their change
//! cursor (Drive's page token, OneDrive's delta link) is asked once a minute; that call is cheap and
//! returns nothing while nothing changed. A change queues the source's listing job. After a failure the
//! feed goes on from where it was, and when the service no longer knows that spot the place is listed
//! again. The feed ends when the source is removed.
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
    time::Duration,
};

use misty_core::sources::{Origin, SourceId, Sources};
use serde_json::{json, Value};

const ASK_EVERY: Duration = Duration::from_secs(60);
const AFTER_FAILURE: Duration = Duration::from_secs(300);

static FOLLOWING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn has_feed(service: &str) -> bool {
    matches!(service, "gdrive" | "onedrive" | "dropbox")
}

struct Hosts {
    dropbox_api: String,
    dropbox_notify: String,
    google: String,
    graph: String,
}

impl Hosts {
    fn real() -> Self {
        Self {
            dropbox_api: "https://api.dropboxapi.com".into(),
            dropbox_notify: "https://notify.dropboxapi.com".into(),
            google: "https://www.googleapis.com".into(),
            graph: "https://graph.microsoft.com".into(),
        }
    }
}

struct Feed<'a> {
    http: &'a reqwest::Client,
    hosts: &'a Hosts,
    every: Duration,
    token: &'a (dyn Fn() -> Result<String, String> + Sync),
    present: &'a (dyn Fn() -> bool + Sync),
    changed: &'a (dyn Fn() + Sync),
}

fn token(id: &SourceId) -> Result<String, String> {
    super::secrets_of(id, None)?
        .get("access_token")
        .cloned()
        .ok_or_else(|| "Sign in to that storage again.".to_owned())
}

/// The service a place is on and the folder of it that the place shows, while it is still there.
fn present(id: &SourceId) -> Option<(String, String)> {
    let source = Sources::get().ok()?.source(id).ok()?;
    match source.origin {
        Origin::Cloud { service, root, .. } => Some((service, root)),
        _ => None,
    }
}

fn changed(id: &SourceId) {
    if let Ok(source) = Sources::get().and_then(|sources| sources.source(id)) {
        let _ = misty_core::sources::index::changed(&source);
    }
}

/// How long Dropbox may hold a poll open. It adds up to 90 seconds of its own.
const HELD_FOR_S: u64 = 480;
const POLL_WAIT: Duration = Duration::from_secs(HELD_FOR_S + 90 + 30);
const CALL_WAIT: Duration = Duration::from_secs(60);

struct Refusal {
    why: String,
    /// The service doesn't know the mark it was asked about any more.
    lost: bool,
}

async fn json_call(request: reqwest::RequestBuilder, wait: Duration) -> Result<Value, Refusal> {
    let away = |error: reqwest::Error| Refusal {
        why: error.without_url().to_string(),
        lost: false,
    };
    let response = request.timeout(wait).send().await.map_err(away)?;
    let status = response.status();
    if !status.is_success() {
        return Err(Refusal {
            why: format!("The storage answered {status}."),
            lost: matches!(status.as_u16(), 400 | 404 | 409 | 410),
        });
    }
    let body = response.bytes().await.map_err(away)?;
    Ok(serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// Where a feed left off. It outlives a failure, so what changed meanwhile is heard of afterwards.
#[derive(Default)]
struct Mark {
    at: Option<String>,
    /// Something changed, or may have, that the place hasn't been listed for yet.
    missed: bool,
}

impl Mark {
    fn start(&mut self, feed: &Feed<'_>, fresh: Result<String, String>) -> Result<(), String> {
        match fresh {
            Ok(at) => {
                self.at = Some(at);
                // Only now, so a change made while the place is listed comes after the new mark.
                self.tell(feed);
                Ok(())
            }
            Err(why) => {
                self.missed = true;
                Err(why)
            }
        }
    }

    fn tell(&mut self, feed: &Feed<'_>) {
        if std::mem::take(&mut self.missed) {
            (feed.changed)();
        }
    }

    fn answered(&mut self, answer: Result<Value, Refusal>) -> Result<Value, String> {
        answer.map_err(|refusal| {
            if refusal.lost {
                self.at = None;
                self.missed = true;
            }
            refusal.why
        })
    }
}

async fn dropbox_mark(feed: &Feed<'_>, path: &str) -> Result<String, String> {
    let latest = json_call(
        feed.http
            .post(format!(
                "{}/2/files/list_folder/get_latest_cursor",
                feed.hosts.dropbox_api
            ))
            .bearer_auth((feed.token)()?)
            .json(&json!({ "path": path, "recursive": true })),
        CALL_WAIT,
    )
    .await
    .map_err(|refusal| refusal.why)?;
    Ok(latest["cursor"]
        .as_str()
        .ok_or("Dropbox sent no cursor.")?
        .to_owned())
}

async fn dropbox(feed: &Feed<'_>, root: &str, mark: &mut Mark) -> Result<(), String> {
    let path = if root.trim_matches('/').is_empty() {
        String::new()
    } else {
        format!("/{}", root.trim_matches('/'))
    };
    loop {
        let cursor = match &mark.at {
            Some(cursor) => cursor.clone(),
            None => {
                mark.start(feed, dropbox_mark(feed, &path).await)?;
                continue;
            }
        };
        if !(feed.present)() {
            return Ok(());
        }
        let answer = json_call(
            feed.http
                .post(format!(
                    "{}/2/files/list_folder/longpoll",
                    feed.hosts.dropbox_notify
                ))
                .json(&json!({ "cursor": cursor, "timeout": HELD_FOR_S })),
            POLL_WAIT,
        )
        .await;
        let answer = mark.answered(answer)?;
        if answer["changes"].as_bool() == Some(true) {
            mark.at = None;
            mark.missed = true;
        }
        if let Some(backoff) = answer["backoff"].as_u64() {
            tokio::time::sleep(Duration::from_secs(backoff)).await;
        }
    }
}

async fn google_mark(feed: &Feed<'_>) -> Result<String, String> {
    let start = json_call(
        feed.http
            .get(format!(
                "{}/drive/v3/changes/startPageToken",
                feed.hosts.google
            ))
            .bearer_auth((feed.token)()?),
        CALL_WAIT,
    )
    .await
    .map_err(|refusal| refusal.why)?;
    Ok(start["startPageToken"]
        .as_str()
        .ok_or("Google Drive sent no page token.")?
        .to_owned())
}

async fn gdrive(feed: &Feed<'_>, mark: &mut Mark) -> Result<(), String> {
    if mark.at.is_none() {
        mark.start(feed, google_mark(feed).await)?;
    }
    loop {
        tokio::time::sleep(feed.every).await;
        if !(feed.present)() {
            return Ok(());
        }
        loop {
            let page = mark.at.clone().unwrap_or_default();
            let answer = json_call(
                feed.http
                    .get(format!("{}/drive/v3/changes", feed.hosts.google))
                    .bearer_auth((feed.token)()?)
                    .query(&[
                        ("pageToken", page.as_str()),
                        ("fields", "newStartPageToken,nextPageToken,changes(fileId)"),
                        ("pageSize", "100"),
                    ]),
                CALL_WAIT,
            )
            .await;
            let answer = mark.answered(answer)?;
            mark.missed |= answer["changes"]
                .as_array()
                .is_some_and(|changes| !changes.is_empty());
            if let Some(next) = answer["nextPageToken"].as_str() {
                mark.at = Some(next.to_owned());
                continue;
            }
            if let Some(fresh) = answer["newStartPageToken"].as_str() {
                mark.at = Some(fresh.to_owned());
            }
            break;
        }
        mark.tell(feed);
    }
}

/// The next address OneDrive names, which gets the sign-in token too, so only one of its own.
fn next_link(answer: &Value, name: &str, graph: &str) -> Result<Option<String>, String> {
    let Some(link) = answer[name].as_str() else {
        return Ok(None);
    };
    if !link.starts_with(&format!("{graph}/")) {
        return Err("OneDrive named an address that isn't its own.".into());
    }
    Ok(Some(link.to_owned()))
}

async fn onedrive_mark(feed: &Feed<'_>) -> Result<String, String> {
    let start = json_call(
        feed.http
            .get(format!(
                "{}/v1.0/me/drive/root/delta?token=latest",
                feed.hosts.graph
            ))
            .bearer_auth((feed.token)()?),
        CALL_WAIT,
    )
    .await
    .map_err(|refusal| refusal.why)?;
    next_link(&start, "@odata.deltaLink", &feed.hosts.graph)?
        .ok_or_else(|| "OneDrive sent no delta link.".to_owned())
}

async fn onedrive(feed: &Feed<'_>, mark: &mut Mark) -> Result<(), String> {
    if mark.at.is_none() {
        mark.start(feed, onedrive_mark(feed).await)?;
    }
    let graph = &feed.hosts.graph;
    loop {
        tokio::time::sleep(feed.every).await;
        if !(feed.present)() {
            return Ok(());
        }
        loop {
            let link = mark.at.clone().unwrap_or_default();
            let asked = feed.http.get(&link).bearer_auth((feed.token)()?);
            let answer = mark.answered(json_call(asked, CALL_WAIT).await)?;
            mark.missed |= answer["value"]
                .as_array()
                .is_some_and(|value| !value.is_empty());
            if let Some(more) = next_link(&answer, "@odata.nextLink", graph)? {
                mark.at = Some(more);
                continue;
            }
            if let Some(fresh) = next_link(&answer, "@odata.deltaLink", graph)? {
                mark.at = Some(fresh);
            }
            break;
        }
        mark.tell(feed);
    }
}

pub(crate) fn follow(id: &SourceId) {
    let Some((service, _)) = present(id) else {
        return;
    };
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
        let Ok(http) = misty_core::sources::web::patient_client() else {
            return;
        };
        let hosts = Hosts::real();
        let mut mark = Mark::default();
        while let Some((service, root)) = present(&id) {
            let feed = Feed {
                http: &http,
                hosts: &hosts,
                every: ASK_EVERY,
                token: &|| token(&id),
                present: &|| present(&id).is_some(),
                changed: &|| changed(&id),
            };
            let followed = match service.as_str() {
                "dropbox" => dropbox(&feed, &root, &mut mark).await,
                "gdrive" => gdrive(&feed, &mut mark).await,
                "onedrive" => onedrive(&feed, &mut mark).await,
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

#[cfg(test)]
#[path = "changes_tests.rs"]
mod changes_tests;
