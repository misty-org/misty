use super::{
    activate, credential_io, current, has_active_account, install, key, restore_preserves_scope,
    server, set_account, AccountClient, Captured, Token,
};
use crate::browser::profiles;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::Manager;

const ROOM_TICKET_LASTING: Duration = Duration::from_secs(20);
const SIGNED_OUT: &str = "signed_out";

#[derive(serde::Deserialize)]
struct RoomTicket {
    ticket: String,
    #[serde(default)]
    expires_in: u64,
}

fn tickets_endpoint(base: &url::Url) -> url::Url {
    let mut endpoint = base.clone();
    endpoint.set_path(&format!(
        "{}/rooms/tickets",
        base.path().trim_end_matches('/')
    ));
    endpoint.set_query(None);
    endpoint
}

#[tauri::command]
pub async fn auth_room_ticket(
    webview: tauri::Webview,
    api_base: String,
    fresh: Option<bool>,
) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the trusted Misty shell can open a live room.".into());
    }
    let url = server(&api_base)?;
    let client = current(&url)?;
    if !fresh.unwrap_or(false) {
        if let Some(ticket) = client.kept_ticket(ROOM_TICKET_LASTING) {
            return Ok(ticket);
        }
    }
    let endpoint = tickets_endpoint(&url);
    let mut refreshed = false;
    for _ in 0..3 {
        let used = client.access_header();
        let builder = client
            .http
            .post(endpoint.clone())
            .header(super::TOKEN_TRANSPORT.0, super::TOKEN_TRANSPORT.1)
            .header("X-Misty-CSRF", "1")
            .header("X-Misty-App-Version", env!("CARGO_PKG_VERSION"));
        let response = client
            .authorize(builder, &reqwest::Method::POST, &endpoint, Token::Access)?
            .send()
            .await
            .map_err(|_| "Could not reach the Misty server".to_owned())?;
        let status = response.status().as_u16();
        if client.heard(status, response.headers()) {
            continue;
        }
        if let Captured::Ended = client.capture(&url, response.headers())? {
            crate::account::http::session_ended(webview.app_handle(), &url).await?;
            return Err(SIGNED_OUT.into());
        }
        if status == 401 && !refreshed {
            refreshed = true;
            let answer = client
                .rotate(super::refresh::refresh_endpoint(&url), used)
                .await?;
            if answer.ended {
                crate::account::http::session_ended(webview.app_handle(), &url).await?;
                return Err(SIGNED_OUT.into());
            }
            if !(200..300).contains(&answer.status) {
                return Err("Could not refresh the Misty session".into());
            }
            continue;
        }
        if status == 401 {
            return Err(SIGNED_OUT.into());
        }
        if !(200..300).contains(&status) {
            return Err("Misty couldn't open this room. Try again.".into());
        }
        let answer: RoomTicket = response
            .json()
            .await
            .map_err(|_| "The server sent an answer Misty can't read.".to_owned())?;
        if answer.ticket.is_empty() {
            return Err("The server sent an answer Misty can't read.".into());
        }
        client.keep_ticket(&answer.ticket, answer.expires_in);
        return Ok(answer.ticket);
    }
    Err("Misty couldn't open this room. Try again.".into())
}

#[tauri::command]
pub async fn auth_session_capture(
    api_base: String,
    account_id: Option<String>,
) -> Result<String, String> {
    let url = server(&api_base)?;
    let client = current(&url)?;
    let saved = client
        .snapshot(&url)?
        .ok_or("The Misty session is unavailable. Sign in again.")?;
    if account_id
        .as_deref()
        .is_some_and(|expected| expected != saved.account_id)
    {
        return Err("Session account changed during sign-in".into());
    }
    client.persist(&url)?;
    crate::server_api::account_changed(&url, Some(&saved.account_id));
    Ok(saved.account_id.clone())
}

#[tauri::command]
pub async fn auth_session_restore(
    app: tauri::AppHandle,
    api_base: String,
    account_id: Option<String>,
) -> Result<bool, String> {
    let url = server(&api_base)?;
    profiles::change_account_if(
        Some(&app),
        |scope| !restore_preserves_scope(&url, account_id.as_deref(), scope),
        || {
            if has_active_account(&url, account_id.as_deref()) {
                set_account(&url, account_id.as_deref());
                return Ok(true);
            }
            install(&url, AccountClient::new()?)?;
            let Some(account_id) = account_id.as_deref().filter(|id| !id.is_empty()) else {
                set_account(&url, None);
                return Ok(false);
            };
            let value = credential_io(|| storage::keychain::account::load(&key(&url, account_id)))?;
            set_account(&url, Some(account_id));
            let Some(value) = value else {
                return Ok(false);
            };
            let value = zeroize::Zeroizing::new(value);
            let Some(client) = AccountClient::restore(&url, account_id, &value)? else {
                return Ok(false);
            };
            activate(&url, client)?;
            Ok(true)
        },
    )
    .await
}
#[tauri::command]
pub async fn auth_session_forget(
    app: tauri::AppHandle,
    api_base: String,
    account_id: String,
) -> Result<(), String> {
    let url = server(&api_base)?;
    let active = AtomicBool::new(false);
    profiles::change_account_if(
        Some(&app),
        |scope| {
            let is_active = scope == profiles::account_scope(&url, Some(&account_id))
                || current(&url)
                    .is_ok_and(|client| client.require_account(&url, &account_id).is_ok());
            active.store(is_active, Ordering::Relaxed);
            is_active
        },
        || {
            credential_io(|| storage::keychain::account::delete(&key(&url, &account_id)))?;
            let client = current(&url)?;
            if client.require_account(&url, &account_id).is_ok() {
                client.clear()?;
            }
            if active.load(Ordering::Relaxed) {
                set_account(&url, None);
            }
            Ok(())
        },
    )
    .await
}

#[tauri::command]
pub async fn auth_host_proof(
    webview: tauri::Webview,
    api_base: String,
    request_id: String,
    target_device_id: String,
    op: String,
    args: String,
) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the trusted Misty shell can sign a remote control request.".into());
    }
    let url = server(&api_base)?;
    let key = super::proof::key_for(&url)?;
    let issued_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    key.host_proof(&session::HostRequest {
        request_id: &request_id,
        target_device_id: &target_device_id,
        op: &op,
        args: args.as_bytes(),
        issued_at,
    })
    .map_err(|error| error.to_string())
}
