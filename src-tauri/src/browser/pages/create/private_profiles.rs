//! Orca browser-profile-rpc-methods and browser-profiles, adapted for
//! session-only WebKit stores. MIT © 2026 Lovecast Inc. See NOTICE.
//! Names and non-persistent stores never enter the Misty profile registry.
use crate::browser::*;
use uuid::Uuid;

const CLOSED: &str = "The private browser profile is unavailable.";
#[derive(Clone, Deserialize, Eq, PartialEq)]
struct Scope(String, String, String, Option<String>, String);

#[derive(Clone, Eq, PartialEq)]
struct Owner {
    window: String,
    epoch: u64,
    scope: Scope,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct PrivateBinding {
    scope: String,
    id: String,
}

#[derive(Serialize, Clone)]
pub struct ProfileRow {
    id: String,
    name: String,
}
struct Entry<T> {
    owner: Owner,
    row: ProfileRow,
    store: T,
}

fn fresh_id(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix).is_some_and(|tail| {
        Uuid::parse_str(tail).is_ok_and(|v| v.get_version_num() == 4 && v.to_string() == tail)
    })
}

pub(super) fn verify(request: &BrowserWebviewCreateRequest) -> Result<(), &'static str> {
    if request.private_profile.is_none() {
        return if request.id.starts_with("agent-private-") {
            Err(CLOSED)
        } else {
            Ok(())
        };
    }
    if !cfg!(target_os = "macos")
        || !fresh_id(&request.id, "agent-private-")
        || !fresh_id(&request.scope_id, "person-")
        || request.local_preview.is_some()
        || request.agent_run_id.is_some()
        || request
            .origin_space_id
            .as_deref()
            .is_some_and(|v| !v.is_empty())
    {
        return Err(CLOSED);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use objc2::{rc::Retained, MainThreadMarker};
    use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};
    use std::cell::RefCell;

    thread_local! {
        static STORES: RefCell<Vec<Entry<Retained<WKWebsiteDataStore>>>> = const {RefCell::new(Vec::new())};
    }
    pub(super) fn drop_window(window: Option<&str>) {
        STORES.with(|stores| {
            stores
                .borrow_mut()
                .retain(|e| window.is_some_and(|v| e.owner.window != v))
        });
    }
}

pub(in crate::browser) fn drop_window<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    window: Option<&str>,
) {
    #[cfg(target_os = "macos")]
    {
        let window = window.map(str::to_owned);
        let _ = app.run_on_main_thread(move || macos::drop_window(window.as_deref()));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, window);
}

pub(super) fn reserve(
    state: &BrowserSessionState,
    request: &BrowserWebviewCreateRequest,
    binding: &PrivateBinding,
) -> Result<(), &'static str> {
    let mut sessions = state.sessions.lock().map_err(|_| CLOSED)?;
    if sessions.contains_key(&request.id)
        || sessions.values().any(|s| s.scope_id == request.scope_id)
    {
        return Err(CLOSED);
    }
    sessions.insert(
        request.id.clone(),
        BrowserSession {
            scope_id: request.scope_id.clone(),
            private_profile: Some(binding.id.clone()),
            ..Default::default()
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests;
