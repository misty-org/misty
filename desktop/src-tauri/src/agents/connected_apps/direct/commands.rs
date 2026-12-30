use serde::Serialize;
use serde_json::json;
use tauri::{Emitter, Manager};

use super::super::tools::{rejected, Failure};
use super::{oauth, store, tools};

pub const CHANGED_EVENT: &str = "direct-apps://changed";

fn person(webview: &tauri::Webview) -> Result<String, Failure> {
    person_of(webview.label())
}

fn person_of(label: &str) -> Result<String, Failure> {
    if crate::browser::app_windows::is_person_window(label) {
        Ok(super::super::window_account(label))
    } else {
        Err(rejected(
            "not_allowed",
            "Only a profile's window can connect apps.",
        ))
    }
}

fn http() -> Result<reqwest::Client, Failure> {
    crate::config::support::http_client()
        .map_err(|_| rejected("apps_unreachable", "Misty couldn't reach the internet."))
}

fn storage(message: String) -> Failure {
    rejected("apps_storage", message)
}

#[tauri::command]
pub async fn direct_apps_list(
    webview: tauri::Webview,
) -> Result<Vec<store::ConnectionView>, Failure> {
    let account = person(&webview)?;
    let list = tools::connections(&account).await?;
    Ok(list.iter().map(store::Connection::view).collect())
}

pub fn app_key(url: &str) -> String {
    let host = url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_lowercase))
        .unwrap_or_default();
    let labels: Vec<&str> = host.split('.').collect();
    let key = match labels.as_slice() {
        [.., name, "co" | "com", _] if name.len() > 2 && labels.len() >= 3 => name,
        [.., name, _] => name,
        _ => host.as_str(),
    };
    let key: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if key.is_empty() {
        "app".to_owned()
    } else {
        key
    }
}

#[derive(Serialize)]
pub struct Started {
    url: String,
}

fn plain_page(address: &str) -> Option<String> {
    let page = url::Url::parse(address).ok()?;
    let local = matches!(page.host_str(), Some("localhost" | "127.0.0.1"));
    let allowed = page.scheme() == "https" || (page.scheme() == "http" && local);
    (allowed && page.query().is_none() && page.fragment().is_none() && page.username().is_empty())
        .then(|| page.into())
}

fn connect_request(
    url: &str,
    name: &str,
    done_page: Option<&str>,
) -> Result<(String, Option<String>), Failure> {
    let done_page = done_page.and_then(plain_page);
    let name = name.trim().chars().take(60).collect::<String>();
    if !url.starts_with("https://") || name.is_empty() {
        return Err(rejected("invalid_request", "That app can't be connected."));
    }
    Ok((name, done_page))
}

#[tauri::command]
pub async fn direct_apps_connect(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    url: String,
    name: String,
    done_page: Option<String>,
) -> Result<Started, Failure> {
    let account = person(&webview)?;
    let (name, done_page) = connect_request(&url, &name, done_page.as_deref())?;
    let http = http()?;
    let found = match oauth::discover(&http, &url).await {
        oauth::Access::Keyless(found) => found,
        oauth::Access::Open => {
            return Err(rejected(
                "invalid_request",
                format!("{name} doesn't need a sign-in."),
            ))
        }
        oauth::Access::NeedsApp => {
            return Err(rejected(
                "invalid_request",
                format!("{name} only lets apps it approved ahead of time sign in, so Misty can't connect it directly."),
            ))
        }
        oauth::Access::Unreachable => {
            return Err(rejected(
                "apps_unreachable",
                format!("{name} didn't answer. Try again."),
            ))
        }
    };
    let sign_in = oauth::begin(&http, &found, done_page)
        .await
        .map_err(|message| rejected("apps_rejected", message))?;
    let authorize_url = sign_in.authorize_url.clone();
    let label = webview.label().to_owned();
    tauri::async_runtime::spawn(async move {
        let registered = sign_in.registered.clone();
        let outcome = match sign_in.finish(&http, &found).await {
            Ok(tokens) => {
                let account_key = account.clone();
                let (url, name) = (url.clone(), name.clone());
                store::blocking(move || {
                    store::update(&account_key, |items| {
                        let wanted = app_key(&url);
                        let app_name = store::unique_app(items, &wanted, &url);
                        let connection = store::Connection {
                            id: format!("direct_{}", uuid::Uuid::new_v4().simple()),
                            app: app_name,
                            name,
                            url,
                            client_id: registered.client_id,
                            client_secret: registered.client_secret,
                            token_endpoint: found.token_endpoint.clone(),
                            resource: found.resource.clone(),
                            access_token: tokens.access_token,
                            refresh_token: tokens.refresh_token,
                            expires_at: tokens.expires_at,
                            created_at: chrono::Utc::now().to_rfc3339(),
                        };
                        items.push(connection);
                    })
                })
                .await
                .map(|_| ())
            }
            Err(message) => Err(message),
        };
        let event = match outcome {
            Ok(()) => json!({ "ok": true }),
            Err(message) => json!({ "ok": false, "message": message }),
        };
        if app.get_webview(&label).is_some() {
            let _ = app.emit_to(label.as_str(), CHANGED_EVENT, event);
        }
    });
    Ok(Started { url: authorize_url })
}

#[tauri::command]
pub async fn direct_apps_disconnect(webview: tauri::Webview, id: String) -> Result<(), Failure> {
    let account = person(&webview)?;
    let gone = id.clone();
    store::blocking(move || store::update(&account, |items| items.retain(|item| item.id != gone)))
        .await
        .map_err(storage)?;
    tools::forget_tools(&id);
    Ok(())
}

#[cfg(test)]
pub(super) fn test_plain_page(address: &str) -> Option<String> {
    plain_page(address)
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod seam_tests;
