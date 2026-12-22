#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
#[cfg(mobile)]
use tauri::Manager;
use tokio::sync::{Mutex as AsyncMutex, Notify};

mod activity;
mod callkit;
mod device;
mod device_key;
#[cfg(target_os = "android")]
mod jni_util;
mod push;
mod transport;
mod secrets;
mod session_store;
mod touch;
mod widget;

use session_store::*;
use transport::*;

static SESSIONS: OnceLock<Mutex<SessionStore>> = OnceLock::new();
fn sessions() -> &'static Mutex<SessionStore> {
    SESSIONS.get_or_init(Default::default)
}

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
fn http_client() -> &'static reqwest::Client {
    HTTP_CLIENT.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::Client::builder()
            .cookie_store(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .expect("failed to build HTTP client")
    })
}

enum Answer {
    Remote(reqwest::Response),
    Local(Option<Vec<u8>>),
}

struct RequestSlot {
    cancel: Notify,
    response: AsyncMutex<Option<Answer>>,
    device_wait_origin: Option<String>,
}

#[derive(Default)]
struct RequestRegistry {
    active: HashMap<String, Arc<RequestSlot>>,
    canceled: HashSet<String>,
}

static REQUESTS: OnceLock<Mutex<RequestRegistry>> = OnceLock::new();
fn requests() -> &'static Mutex<RequestRegistry> {
    REQUESTS.get_or_init(Default::default)
}

fn forget_request(id: &str) {
    if let Ok(mut map) = requests().lock() {
        map.active.remove(id);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestHead {
    request_id: String,
    url: String,
    method: String,
    headers: Vec<(String, String)>,
    has_body: bool,
    #[allow(dead_code)]
    progress: tauri::ipc::JavaScriptChannelId,
}

#[derive(Serialize)]
pub struct ResponseHead {
    status: u16,
    headers: Vec<(String, String)>,
    url: String,
}

#[tauri::command]
async fn auth_http_start(request: tauri::ipc::Request<'_>) -> Result<ResponseHead, String> {
    let meta = request
        .headers()
        .get("x-misty-request")
        .and_then(|v| v.to_str().ok())
        .ok_or("Missing request metadata")?;
    if meta.len() > 65536 {
        return Err("Request metadata too large".into());
    }
    let meta = percent_encoding::percent_decode_str(meta)
        .decode_utf8()
        .map_err(|_| "Invalid request metadata")?;
    let RequestHead {
        request_id,
        url: raw_url,
        method,
        headers,
        has_body,
        ..
    } = serde_json::from_str(&meta).map_err(|_| "Invalid request metadata")?;
    let body = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.clone(),
        tauri::ipc::InvokeBody::Json(value) => body_from_json(value)?,
    };
    uuid::Uuid::parse_str(&request_id).map_err(|_| "Invalid request ID")?;
    let parsed_url = url::Url::parse(&raw_url).map_err(|_| "Invalid URL")?;
    if !matches!(parsed_url.scheme(), "http" | "https")
        || parsed_url.host_str().is_none()
        || !parsed_url.username().is_empty()
        || parsed_url.password().is_some()
    {
        return Err("Invalid URL".into());
    }
    let method =
        reqwest::Method::from_bytes(method.as_bytes()).map_err(|_| "Invalid HTTP method")?;
    let origin = SessionStore::origin_key(&raw_url);
    let posted = |path: &str| method == reqwest::Method::POST && parsed_url.path().ends_with(path);
    let is_login = LOGIN_PATHS.iter().any(|p| posted(p));
    let is_device_wait = method == reqwest::Method::GET
        && parsed_url.path().contains("/auth/device/")
        && !parsed_url.path().ends_with("/lookup");
    let is_refresh = posted("/auth/refresh");
    let is_logout = posted("/logout");
    let token = if is_login || is_device_wait {
        Token::Neither
    } else if is_refresh || (is_logout && has_refresh(&origin)) {
        Token::Refresh
    } else {
        Token::Access
    };
    let used_access = access_token(&origin);
    let outgoing = Outgoing {
        method,
        url: parsed_url.clone(),
        origin: origin.clone(),
        headers,
        body: has_body.then_some(body),
        token,
    };

    let slot = Arc::new(RequestSlot {
        cancel: Notify::new(),
        response: AsyncMutex::new(None),
        device_wait_origin: is_device_wait.then(|| origin.clone()),
    });
    {
        let mut map = requests()
            .lock()
            .map_err(|_| "HTTP request registry unavailable")?;
        if map.canceled.remove(&request_id) {
            return Err("Request aborted".into());
        }
        if map.active.contains_key(&request_id) {
            return Err("Request ID already in use".into());
        }
        map.active.insert(request_id.clone(), slot.clone());
    }

    let outcome = async {
        if is_refresh {
            let (status, body) = refresh(&outgoing, &slot, used_access).await?;
            *slot.response.lock().await = Some(Answer::Local(body));
            return Ok(ResponseHead {
                status,
                url: parsed_url.to_string(),
                headers: Vec::new(),
            });
        }
        let mut response = send(&outgoing, Some(&slot.cancel)).await?;
        if is_login && response.status() == reqwest::StatusCode::CONFLICT {
            let status = response.status().as_u16();
            let resp_url = response.url().to_string();
            let resp_headers = renderer_headers(response.headers());
            let body = read_limited(response).await;
            let is_device_mismatch = serde_json::from_slice::<Value>(&body)
                .ok()
                .and_then(|v| v.get("code")?.as_str().map(|s| s == "device_mismatch"))
                .unwrap_or(false);
            if is_device_mismatch && device::rotate_id().is_some() {
                response = send(&outgoing, Some(&slot.cancel)).await?;
            } else {
                *slot.response.lock().await = Some(Answer::Local(Some(body)));
                return Ok(ResponseHead {
                    status,
                    url: resp_url,
                    headers: resp_headers,
                });
            }
        }
        capture(&origin, response.headers());
        let head = ResponseHead {
            status: response.status().as_u16(),
            url: response.url().to_string(),
            headers: renderer_headers(response.headers()),
        };
        *slot.response.lock().await = Some(Answer::Remote(response));
        Ok(head)
    }
    .await;

    if outcome.is_err() {
        forget_request(&request_id);
    }
    outcome
}

#[tauri::command]
async fn auth_http_read(request_id: String) -> Result<tauri::ipc::Response, String> {
    let slot = requests()
        .lock()
        .map_err(|_| "HTTP request registry unavailable")?
        .active
        .get(&request_id)
        .cloned()
        .ok_or("Request aborted")?;
    let outcome: Result<Option<Vec<u8>>, String> = async {
        let mut response = slot.response.lock().await;
        let resp = match response.as_mut().ok_or("Response is not ready")? {
            Answer::Local(body) => return Ok(body.take().filter(|body| !body.is_empty())),
            Answer::Remote(resp) => resp,
        };
        loop {
            let next = tokio::select! {
                chunk = resp.chunk() => chunk.map_err(|_| "Could not read the Misty response".to_owned())?,
                _ = slot.cancel.notified() => return Err("Request aborted".to_owned()),
            };
            match next {
                Some(bytes) if bytes.is_empty() => continue,
                Some(bytes) => {
                    let out = match slot.device_wait_origin.as_deref() {
                        Some(origin) => filter_device_wait_chunk(origin, bytes.to_vec()),
                        None => bytes.to_vec(),
                    };
                    return Ok(Some(out));
                }
                None => return Ok(None),
            }
        }
    }
    .await;
    if !matches!(outcome, Ok(Some(_))) {
        forget_request(&request_id);
    }
    outcome.map(|chunk| tauri::ipc::Response::new(chunk.unwrap_or_default()))
}

#[tauri::command]
async fn auth_http_cancel(request_id: String) -> Result<(), String> {
    let mut map = requests()
        .lock()
        .map_err(|_| "HTTP request registry unavailable")?;
    if let Some(slot) = map.active.remove(&request_id) {
        slot.cancel.notify_one();
    } else {
        if map.canceled.len() > 4096 {
            map.canceled.clear();
        }
        map.canceled.insert(request_id);
    }
    Ok(())
}

#[tauri::command]
async fn auth_session_capture(
    #[allow(unused_variables)] api_base: String,
    #[allow(unused_variables)] account_id: Option<String>,
) -> Result<(), String> {
    if let Ok(store) = sessions().lock() {
        store.save_secret(Secret::Tokens);
    }
    Ok(())
}

#[tauri::command]
async fn auth_session_restore(
    api_base: String,
    #[allow(unused_variables)] account_id: Option<String>,
) -> Result<bool, String> {
    let origin = SessionStore::origin_key(&api_base);
    let has_tokens = sessions()
        .lock()
        .map(|s| {
            s.tokens
                .get(&origin)
                .map(|t| t.access.is_some() || t.refresh.is_some())
                .unwrap_or(false)
        })
        .unwrap_or(false);
    Ok(has_tokens)
}

#[tauri::command]
async fn auth_session_forget(
    api_base: String,
    #[allow(unused_variables)] account_id: String,
) -> Result<(), String> {
    let origin = SessionStore::origin_key(&api_base);
    if let Ok(mut store) = sessions().lock() {
        store.tokens.remove(&origin);
        store.save_secret(Secret::Tokens);
    }
    Ok(())
}

#[tauri::command]
async fn check_system() -> Result<NativeSession, String> {
    let current_user = sessions()
        .lock()
        .map(|s| s.state.current_user.clone())
        .unwrap_or(None);
    Ok(NativeSession { current_user })
}

#[tauri::command]
async fn save_authenticated_user(user: CurrentUser) -> Result<NativeSession, String> {
    if let Ok(mut store) = sessions().lock() {
        store.state.current_user = Some(user.clone());
        store.save_settings();
    }
    Ok(NativeSession {
        current_user: Some(user),
    })
}

#[tauri::command]
async fn sign_out_misty() -> Result<NativeSession, String> {
    if let Ok(mut store) = sessions().lock() {
        store.state.current_user = None;
        store.tokens.clear();
        store.save_settings();
        store.save_secret(Secret::Tokens);
    }
    Ok(NativeSession { current_user: None })
}

#[tauri::command]
async fn vault_retrieve() -> Result<Option<String>, String> {
    let store = sessions().lock().map_err(|_| "Session store unavailable")?;
    if !store.readable(Secret::Vault) {
        return Err(KEYCHAIN_UNAVAILABLE.into());
    }
    Ok(store.vault.clone())
}

#[tauri::command]
async fn vault_store(value: String) -> Result<(), String> {
    let mut store = sessions().lock().map_err(|_| "Session store unavailable")?;
    if !store.readable(Secret::Vault) {
        return Err(KEYCHAIN_UNAVAILABLE.into());
    }
    let previous = store.vault.replace(value);
    if !store.save_secret(Secret::Vault) {
        store.vault = previous;
        return Err(KEYCHAIN_UNAVAILABLE.into());
    }
    Ok(())
}

#[tauri::command]
async fn vault_remove() -> Result<(), String> {
    let mut store = sessions().lock().map_err(|_| "Session store unavailable")?;
    if !store.readable(Secret::Vault) {
        return Err(KEYCHAIN_UNAVAILABLE.into());
    }
    let previous = store.vault.take();
    if !store.save_secret(Secret::Vault) {
        store.vault = previous;
        return Err(KEYCHAIN_UNAVAILABLE.into());
    }
    Ok(())
}

#[derive(Serialize)]
struct DeviceView {
    id: String,
    name: String,
}

#[tauri::command]
async fn server_device() -> Result<Option<DeviceView>, String> {
    Ok(device::id().map(|id| DeviceView {
        id,
        name: device::name(),
    }))
}

#[tauri::command]
async fn server_configured_url() -> Result<Option<String>, String> {
    Ok(sessions()
        .lock()
        .ok()
        .and_then(|store| store.state.configured_url.clone()))
}

#[tauri::command]
async fn server_set_url(url: Option<String>) -> Result<Option<String>, String> {
    let cleaned = url
        .map(|raw| raw.trim().to_owned())
        .filter(|raw| !raw.is_empty());
    if let Some(ref candidate) = cleaned {
        let parsed = url::Url::parse(candidate).map_err(|_| "Invalid server URL")?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("Server URL must use http or https".into());
        }
    }
    if let Ok(mut store) = sessions().lock() {
        store.state.configured_url = cleaned.clone();
        store.save_settings();
    }
    Ok(cleaned)
}

#[tauri::command]
async fn push_capability() -> Result<push::Capability, String> {
    Ok(push::capability())
}

#[tauri::command]
async fn push_request<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<push::Capability, String> {
    Ok(push::request(&app).await)
}

#[tauri::command]
async fn push_take_opening() -> Option<String> {
    push::take_opening()
}

#[tauri::command]
async fn push_targets() -> Result<Vec<push::Target>, String> {
    Ok(push::targets())
}

#[tauri::command]
async fn push_set_badge(count: u32) -> Result<(), String> {
    push::set_badge(count);
    Ok(())
}

#[tauri::command]
async fn push_remove_delivered(thread: String) -> Result<(), String> {
    push::remove_delivered(&thread);
    Ok(())
}

#[tauri::command]
async fn widget_publish(snapshot: widget::WidgetSnapshot) -> Result<(), String> {
    widget::publish(&snapshot)
}

#[tauri::command]
async fn activity_start(
    attributes: activity::TurnAttributes,
    content: activity::TurnContent,
) -> Result<(), String> {
    activity::start(&attributes, &content)
}

#[tauri::command]
async fn activity_update(thread_id: String, content: activity::TurnContent) -> Result<(), String> {
    activity::update(&thread_id, &content)
}

#[tauri::command]
async fn activity_end(
    thread_id: String,
    content: activity::TurnContent,
    dismiss_after_secs: Option<u64>,
) -> Result<(), String> {
    activity::end(
        &thread_id,
        &content,
        Duration::from_secs(dismiss_after_secs.unwrap_or(5)),
    )
}

#[tauri::command]
async fn mobile_callkit_report(
    action: callkit::CallKitAction,
    call_id: String,
    title: String,
    has_video: Option<bool>,
) -> Result<(), String> {
    callkit::report(action, &call_id, &title, has_video.unwrap_or(false))
}

#[derive(Serialize)]
struct SettingsSnapshot {
    revision: u64,
    state: Option<Value>,
}

#[tauri::command]
async fn settings_session_state(scope: String) -> Result<SettingsSnapshot, String> {
    let store = sessions().lock().map_err(|_| "Settings unavailable")?;
    let (revision, state) = store
        .state
        .settings
        .get(&scope)
        .map(|(rev, val)| (*rev, Some(val.clone())))
        .unwrap_or((0, None));
    Ok(SettingsSnapshot { revision, state })
}

#[tauri::command]
async fn settings_session_commit(
    scope: String,
    revision: u64,
    document: Value,
) -> Result<SettingsSnapshot, String> {
    let mut store = sessions().lock().map_err(|_| "Settings unavailable")?;
    let next_rev = revision + 1;
    store
        .state
        .settings
        .insert(scope, (next_rev, document.clone()));
    store.save_settings();
    Ok(SettingsSnapshot {
        revision: next_rev,
        state: Some(document),
    })
}

#[derive(Serialize)]
struct RecoveryOpen {
    session_id: String,
    pending: Vec<String>,
}

#[derive(Serialize)]
struct RecoveryRecord {
    revision: u64,
    value: String,
    pending: bool,
}

fn recovery_prefix(account_id: &str) -> String {
    format!("mobile:{account_id}\u{0}")
}

fn recovery_slot(session_id: &str, key: &str) -> Result<String, String> {
    if !session_id.starts_with("mobile:") {
        return Err("The workspace account changed".to_owned());
    }
    Ok(format!("{session_id}\u{0}{key}"))
}

#[tauri::command]
async fn browser_recovery_open(
    #[allow(unused_variables)] api_base: String,
    account_id: String,
) -> Result<RecoveryOpen, String> {
    Ok(RecoveryOpen {
        session_id: format!("mobile:{account_id}"),
        pending: Vec::new(),
    })
}

#[tauri::command]
async fn browser_recovery_read(
    session_id: String,
    key: String,
) -> Result<Option<RecoveryRecord>, String> {
    let slot = recovery_slot(&session_id, &key)?;
    let store = sessions()
        .lock()
        .map_err(|_| "Workspace recovery is unavailable")?;
    if !store.readable(Secret::Recovery) {
        return Err("Workspace recovery is unavailable".to_owned());
    }
    Ok(store
        .recovery
        .get(&slot)
        .map(|(revision, value)| RecoveryRecord {
            revision: *revision,
            value: value.clone(),
            pending: false,
        }))
}

#[tauri::command]
async fn browser_recovery_write(
    session_id: String,
    key: String,
    revision: u64,
    value: String,
) -> Result<RecoveryRecord, String> {
    let slot = recovery_slot(&session_id, &key)?;
    let mut store = sessions()
        .lock()
        .map_err(|_| "Workspace recovery is unavailable")?;
    if !store.readable(Secret::Recovery) {
        return Err("Workspace recovery is unavailable".to_owned());
    }
    let current = store.recovery.get(&slot).map(|(r, _)| *r).unwrap_or(0);
    if current != revision {
        return Err("Workspace recovery changed".to_owned());
    }
    let next = current + 1;
    let previous = store.recovery.insert(slot.clone(), (next, value.clone()));
    if !store.save_secret(Secret::Recovery) {
        match previous {
            Some(record) => store.recovery.insert(slot, record),
            None => store.recovery.remove(&slot),
        };
        return Err("Workspace recovery is unavailable".to_owned());
    }
    Ok(RecoveryRecord {
        revision: next,
        value,
        pending: false,
    })
}

#[tauri::command]
async fn browser_recovery_forget(
    #[allow(unused_variables)] api_base: String,
    account_id: String,
) -> Result<(), String> {
    let prefix = recovery_prefix(&account_id);
    let mut store = sessions()
        .lock()
        .map_err(|_| "Workspace recovery is unavailable")?;
    store.recovery.retain(|slot, _| !slot.starts_with(&prefix));
    store.save_secret(Secret::Recovery);
    Ok(())
}

#[tauri::command]
async fn auth_room_ticket(api_base: String, fresh: Option<bool>) -> Result<String, String> {
    let _ = fresh;
    let base = api_base.trim().trim_end_matches('/');
    let endpoint = url::Url::parse(&format!("{base}/rooms/tickets"))
        .map_err(|_| "The Misty server address is not valid")?;
    let origin = SessionStore::origin_key(endpoint.as_str());
    let outgoing = Outgoing {
        method: reqwest::Method::POST,
        url: endpoint,
        origin: origin.clone(),
        headers: Vec::new(),
        body: None,
        token: Token::Access,
    };
    let response = send(&outgoing, None).await?;
    let status = response.status().as_u16();
    capture(&origin, response.headers());
    if status == 401 {
        return Err("signed_out".to_owned());
    }
    if !(200..300).contains(&status) {
        return Err(format!("Could not open room ({status})"));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|_| "Invalid room ticket response".to_owned())?;
    body.get("ticket")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "Missing room ticket".to_owned())
}

#[tauri::command]
fn auth_host_proof(
    api_base: String,
    request_id: String,
    target_device_id: String,
    op: String,
    args: String,
) -> Result<String, String> {
    let url =
        url::Url::parse(api_base.trim()).map_err(|_| "The Misty server address is not valid")?;
    let origin = url.origin().ascii_serialization();
    device_key::host_proof(
        &origin,
        &request_id,
        &target_device_id,
        &op,
        args.as_bytes(),
    )
}

#[cfg(mobile)]
pub fn run() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    tauri::Builder::default()
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_auth_session::init())
        .plugin(touch::init())
        .plugin(push::init())
        .setup(|app| {
            device::learn_name();
            if let Ok(dir) = app.path().app_data_dir() {
                widget::set_storage_dir(dir.clone());
                activity::set_storage_dir(dir.clone());
                if let Ok(mut store) = sessions().lock() {
                    store.disk_path = Some(dir.join("mobile-session.json"));
                    store.load();
                }
            }
            let window = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("The window is missing from the config")?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), &window)?
                .initialization_script(touch::initial_script())
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            auth_http_start,
            auth_http_read,
            auth_http_cancel,
            auth_host_proof,
            auth_room_ticket,
            auth_session_capture,
            auth_session_restore,
            auth_session_forget,
            check_system,
            save_authenticated_user,
            sign_out_misty,
            vault_retrieve,
            vault_store,
            vault_remove,
            server_configured_url,
            server_set_url,
            server_device,
            push_capability,
            push_request,
            push_take_opening,
            push_targets,
            push_set_badge,
            push_remove_delivered,
            widget_publish,
            activity_start,
            activity_update,
            activity_end,
            mobile_callkit_report,
            settings_session_state,
            settings_session_commit,
            browser_recovery_open,
            browser_recovery_read,
            browser_recovery_write,
            browser_recovery_forget,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Misty mobile")
        .run(|_app, event| {
            #[cfg(mobile)]
            if let tauri::RunEvent::WindowEvent { event, .. } = &event {
                match event {
                    tauri::WindowEvent::Suspended => touch::report_app_state(false),
                    tauri::WindowEvent::Resumed => touch::report_app_state(true),
                    _ => {}
                }
            }
            #[cfg(not(mobile))]
            let _ = event;
        });
}

#[cfg(all(test, any(target_os = "ios", target_os = "macos")))]
mod tests;
