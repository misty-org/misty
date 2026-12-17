//! Orca browser-profile-rpc-methods and browser-profiles, adapted for
//! session-only WebKit stores. MIT © 2026 Lovecast Inc. See NOTICE.
//! Names and non-persistent stores never enter the Misty profile registry.
use crate::browser::*;
use uuid::Uuid;

const CLOSED: &str = "The private browser profile is unavailable.";
const IN_USE: &str = "Close this profile’s tabs before removing it.";
const LIMIT: usize = 12;
#[derive(Clone, Deserialize, Eq, PartialEq)]
struct Scope(String, String, String, Option<String>, String);

#[derive(Clone, Eq, PartialEq)]
struct Owner {
    window: String,
    epoch: u64,
    scope: Scope,
}

impl Owner {
    fn checked(label: &str, scope: &str) -> Result<Self, &'static str> {
        let current = Self {
            window: label.into(),
            epoch: profiles::account_epoch(),
            scope: serde_json::from_str(scope).map_err(|_| CLOSED)?,
        };
        current.valid().then_some(current).ok_or(CLOSED)
    }

    fn valid(&self) -> bool {
        let Scope(account, profile, window, space, conversation) = &self.scope;
        app_windows::is_person_window(&self.window)
            && !account.is_empty()
            && !profile.is_empty()
            && !window.is_empty()
            && !conversation.is_empty()
            && conversation.len() <= 256
            && !conversation.chars().any(char::is_control)
            && profiles::account_epoch() == self.epoch
            && crate::agents::run_control::windows::account_of_window(&self.window).as_ref()
                == Some(account)
            && app_windows::window_state(&self.window).is_some_and(|s| {
                let current = s
                    .space
                    .as_deref()
                    .filter(|k| !matches!(*k, "none" | "personal"));
                s.profile == *profile && s.window_id == *window && current == space.as_deref()
            })
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct PrivateBinding {
    scope: String,
    id: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum ProfileAction {
    List,
    Create { name: String },
    Remove { id: String },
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

fn manage<T>(
    entries: &mut Vec<Entry<T>>,
    owner: Owner,
    action: ProfileAction,
    in_use: impl FnOnce(&str) -> bool,
    create: impl FnOnce() -> Result<T, &'static str>,
) -> Result<Vec<ProfileRow>, &'static str> {
    match action {
        ProfileAction::List => (),
        ProfileAction::Create { name } => {
            let names = entries.iter().filter(|e| e.owner == owner);
            if name.trim() != name
                || name.is_empty()
                || name.chars().count() > 48
                || name.chars().any(|c| {
                    c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                })
                || names.clone().count() >= LIMIT
                || entries.len() >= 64
                || names
                    .into_iter()
                    .any(|e| e.row.name.to_lowercase() == name.to_lowercase())
            {
                return Err("Choose a unique name or remove an unused profile.");
            }
            entries.push(Entry {
                owner: owner.clone(),
                row: ProfileRow {
                    id: Uuid::new_v4().to_string(),
                    name,
                },
                store: create()?,
            });
        }
        ProfileAction::Remove { id } => {
            let index = entries
                .iter()
                .position(|e| e.owner == owner && e.row.id == id)
                .ok_or(CLOSED)?;
            if in_use(&id) {
                return Err(IN_USE);
            }
            entries.remove(index);
        }
    }
    Ok(entries
        .iter()
        .filter(|e| e.owner == owner)
        .map(|e| e.row.clone())
        .collect())
}

fn find<'a, T>(entries: &'a [Entry<T>], owner: &Owner, id: &str) -> Result<&'a T, &'static str> {
    entries
        .iter()
        .find(|e| &e.owner == owner && e.row.id == id)
        .map(|e| &e.store)
        .ok_or(CLOSED)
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
    pub(super) fn profiles(
        owner: Owner,
        action: ProfileAction,
        sessions: &BrowserSessionState,
    ) -> Result<Vec<ProfileRow>, &'static str> {
        let mtm = MainThreadMarker::new().ok_or(CLOSED)?;
        if !owner.valid() {
            return Err(CLOSED);
        }
        let sessions = sessions.sessions.lock().map_err(|_| CLOSED)?;
        STORES.with(|cell| {
            let mut entries = cell.borrow_mut();
            entries.retain(|e| {
                e.owner.epoch == owner.epoch && app_windows::window_state(&e.owner.window).is_some()
            });
            manage(
                &mut entries,
                owner,
                action,
                |id| {
                    sessions
                        .values()
                        .any(|s| s.private_profile.as_deref() == Some(id))
                },
                || {
                    // SAFETY: run on the main thread. No persistent store, URL,
                    // cookie data, app profile or existing configuration is read.
                    let store = unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) };
                    if unsafe { store.isPersistent() } {
                        return Err(CLOSED);
                    }
                    Ok(store)
                },
            )
        })
    }

    pub(super) fn configure(
        owner: Owner,
        id: &str,
        builder: WebviewBuilder<tauri::Wry>,
    ) -> Result<WebviewBuilder<tauri::Wry>, &'static str> {
        let mtm = MainThreadMarker::new().ok_or(CLOSED)?;
        if !owner.valid() {
            return Err(CLOSED);
        }
        STORES.with(|cell| {
            let stores = cell.borrow();
            let store = find(&stores, &owner, id)?;
            // SAFETY: WKWebViewConfiguration is created on the main thread.
            // Reuse only the ephemeral store, never another page's scripts.
            let config = unsafe {
                let config = WKWebViewConfiguration::new(mtm);
                config.setWebsiteDataStore(store);
                let selected = config.websiteDataStore();
                if selected.isPersistent() || !std::ptr::eq(&*selected, &**store) {
                    return Err(CLOSED);
                }
                config
            };
            Ok(builder.with_webview_configuration(config))
        })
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

#[tauri::command]
pub async fn browser_private_profiles(
    caller: Webview,
    app: AppHandle,
    scope: String,
    action: ProfileAction,
) -> Result<Vec<ProfileRow>, String> {
    crate::project::person_window(&caller)?;
    let owner = Owner::checked(caller.label(), &scope)?;
    #[cfg(target_os = "macos")]
    {
        let (send, recv) = tokio::sync::oneshot::channel();
        let browser = app.clone();
        app.run_on_main_thread(move || {
            let _ = send.send(macos::profiles(
                owner,
                action,
                &browser.state::<BrowserSessionState>(),
            ));
        })
        .map_err(|_| CLOSED)?;
        recv.await.map_err(|_| CLOSED)?.map_err(String::from)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (owner, action, app);
        Err(CLOSED.into())
    }
}

pub(super) async fn configure(
    app: &AppHandle,
    owner: &str,
    binding: &PrivateBinding,
    builder: WebviewBuilder<tauri::Wry>,
) -> Result<WebviewBuilder<tauri::Wry>, String> {
    #[cfg(target_os = "macos")]
    {
        let owner = Owner::checked(owner, &binding.scope)?;
        let id = binding.id.clone();
        let (send, recv) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let _ = send.send(macos::configure(owner, &id, builder));
        })
        .map_err(|_| CLOSED)?;
        recv.await.map_err(|_| CLOSED)?.map_err(String::from)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (owner, binding, app, builder);
        Err(CLOSED.into())
    }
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
