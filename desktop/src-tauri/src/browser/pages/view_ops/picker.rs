//! Interactive element picker for personal browser tabs (`page-*`).
//!
//! Only a tab the person opened in their own window and a kept profile may be picked from:
//! never a private tab, an agent's page, or a page asking for a sign-in, password, or one-time code.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, LazyLock,
};

use misty_agents::engine::redact::redact_secrets;
use misty_cef::picker::{
    disable_inspect_mode_command, format_element_for_composer, picker_cleanup_script,
    picker_poll_script, picker_start_script, PickedElement,
};

use crate::browser::agent_pages::page::AgentPage;
use crate::browser::bot_pages::sign_in;
use crate::browser::*;

const UNAVAILABLE: &str = "Element picking isn't available on this page.";
const SIGN_IN_BLOCKED: &str = "Sign-in and password pages can't be picked for chat.";
const SENSITIVE_BLOCKED: &str = "Password and security fields can't be picked for chat.";
const POLL_INTERVAL: Duration = Duration::from_millis(120);
const MAX_WAIT: Duration = Duration::from_secs(300);

static ACTIVE_PICKERS: LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> =
    LazyLock::new(Mutex::default);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PickerRequest {
    id: String,
    scope_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickerPickResponse {
    pub cancelled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<PickedElement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formatted: Option<String>,
}

/// Only the person's own non-private browser tabs (`page-*` with a persistent store).
fn pickable(request: &PickerRequest, profile: &str, session: Option<&BrowserSession>) -> bool {
    request.id.starts_with("page-")
        && super::find::eligible_page(&request.id, Some(&request.scope_id), profile, session)
        && session.is_some_and(|session| session.store_id.is_some())
}

fn permitted(app: &AppHandle, owner: &str, request: &PickerRequest) -> bool {
    let Some(profile) = app_windows::profile_for_owner(owner) else {
        return false;
    };
    let state = app.state::<BrowserSessionState>();
    let Ok(sessions) = state.sessions.lock() else {
        return false;
    };
    pickable(request, &profile, sessions.get(&request.id))
}

fn web_url(page: &AgentPage) -> Result<Url, String> {
    let mut url = page.url()?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(UNAVAILABLE.into());
    }
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Ok(url)
}

fn register_picker(id: &str) -> Arc<AtomicBool> {
    let token = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = ACTIVE_PICKERS.lock() {
        if let Some(previous) = map.insert(id.to_owned(), Arc::clone(&token)) {
            previous.store(true, Ordering::SeqCst);
        }
    }
    token
}

fn finish_picker(id: &str, token: &Arc<AtomicBool>) {
    if let Ok(mut map) = ACTIVE_PICKERS.lock() {
        if map.get(id).is_some_and(|active| Arc::ptr_eq(active, token)) {
            map.remove(id);
        }
    }
}

pub(in crate::browser) fn cancel_picker_tab(id: &str) {
    if let Ok(mut map) = ACTIVE_PICKERS.lock() {
        if let Some(token) = map.remove(id) {
            token.store(true, Ordering::SeqCst);
        }
    }
}

async fn cleanup_page(page: &AgentPage) {
    let _ = page.beside(None, picker_cleanup_script().to_owned()).await;
    let disable = disable_inspect_mode_command(0);
    let _ = page
        .cdp("Overlay.setInspectMode", disable["params"].clone())
        .await;
}

fn redact_picked(mut element: PickedElement, url: &Url) -> PickedElement {
    element.url = redact_secrets(url.as_str());
    element.selector = redact_secrets(&element.selector);
    element.outer_html = redact_secrets(&element.outer_html);
    element.text_preview = redact_secrets(&element.text_preview);
    element.computed_styles = element
        .computed_styles
        .into_iter()
        .map(|(k, v)| (k, redact_secrets(&v)))
        .collect();
    element
}

#[tauri::command]
pub async fn browser_picker_pick(
    caller: Webview,
    app: AppHandle,
    request: PickerRequest,
) -> Result<PickerPickResponse, String> {
    let owner = caller.label().to_owned();
    if !app_windows::is_person_window(&owner) || !permitted(&app, &owner, &request) {
        return Err(UNAVAILABLE.into());
    }
    let page = AgentPage::open(&app, &request.id)?;
    let initial_url = web_url(&page)?;
    if sign_in::asks(&page, &initial_url).await? {
        return Err(SIGN_IN_BLOCKED.into());
    }

    let cancel = register_picker(&request.id);
    let _ = crate::browser::cef_bridge::control(
        &app,
        request.id.clone(),
        misty_cef::live::TabControl::Focus,
    )
    .await;

    if let Err(err) = page.beside(None, picker_start_script().to_owned()).await {
        finish_picker(&request.id, &cancel);
        return Err(err);
    }

    let started = std::time::Instant::now();
    let outcome = loop {
        if cancel.load(Ordering::SeqCst) || started.elapsed() >= MAX_WAIT {
            cleanup_page(&page).await;
            break Ok(PickerPickResponse {
                cancelled: true,
                element: None,
                formatted: None,
            });
        }
        let Ok(current_url) = web_url(&page) else {
            cleanup_page(&page).await;
            break Ok(PickerPickResponse {
                cancelled: true,
                element: None,
                formatted: None,
            });
        };
        if current_url != initial_url {
            cleanup_page(&page).await;
            break Ok(PickerPickResponse {
                cancelled: true,
                element: None,
                formatted: None,
            });
        }
        let raw = match page.beside(None, picker_poll_script().to_owned()).await {
            Ok(raw) => raw,
            Err(_) => {
                break Ok(PickerPickResponse {
                    cancelled: true,
                    element: None,
                    formatted: None,
                });
            }
        };
        let parsed: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
        match parsed["status"].as_str() {
            Some("pending") => {
                tokio::time::sleep(POLL_INTERVAL).await;
            }
            Some("blocked") => {
                cleanup_page(&page).await;
                break Err(SENSITIVE_BLOCKED.to_owned());
            }
            Some("picked") => {
                cleanup_page(&page).await;
                let now_url = web_url(&page)?;
                if now_url != initial_url {
                    break Ok(PickerPickResponse {
                        cancelled: true,
                        element: None,
                        formatted: None,
                    });
                }
                if sign_in::asks(&page, &now_url).await? {
                    break Err(SIGN_IN_BLOCKED.to_owned());
                }
                let picked: PickedElement = serde_json::from_value(parsed["element"].clone())
                    .map_err(|_| UNAVAILABLE.to_owned())?;
                let element = redact_picked(picked, &now_url);
                let formatted = format_element_for_composer(&element);
                break Ok(PickerPickResponse {
                    cancelled: false,
                    element: Some(element),
                    formatted: Some(formatted),
                });
            }
            _ => {
                cleanup_page(&page).await;
                break Ok(PickerPickResponse {
                    cancelled: true,
                    element: None,
                    formatted: None,
                });
            }
        }
    };

    finish_picker(&request.id, &cancel);
    outcome
}

#[tauri::command]
pub async fn browser_picker_cancel(
    caller: Webview,
    app: AppHandle,
    request: PickerRequest,
) -> Result<(), String> {
    let owner = caller.label().to_owned();
    if !app_windows::is_person_window(&owner) || !permitted(&app, &owner, &request) {
        return Ok(());
    }
    cancel_picker_tab(&request.id);
    if let Ok(page) = AgentPage::open(&app, &request.id) {
        cleanup_page(&page).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(id: &str) -> PickerRequest {
        PickerRequest {
            id: id.to_owned(),
            scope_id: format!("web-{id}"),
        }
    }

    fn session(id: &str, store: Option<&str>) -> BrowserSession {
        BrowserSession {
            scope_id: format!("web-{id}"),
            profile: Some("mine".to_owned()),
            store_id: store.map(str::to_owned),
            ..BrowserSession::default()
        }
    }

    #[test]
    fn only_non_private_person_tabs_are_pickable() {
        let kept = session("page-1", Some("store-abc"));
        assert!(pickable(&req("page-1"), "mine", Some(&kept)));
        assert!(!pickable(&req("page-1"), "other", Some(&kept)));
        let private = session("page-1", None);
        assert!(!pickable(&req("page-1"), "mine", Some(&private)));
        let agent = session("agent-1", Some("store-abc"));
        assert!(!pickable(&req("agent-1"), "mine", Some(&agent)));
    }
}
