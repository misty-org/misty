//! An extension's own page, its popup or its options, opened over the Browser at its real address.

use crate::browser::AgentPage;
use misty_cef::extensions::{is_chrome_extension_id, ExtensionSource, InstalledExtension};
use misty_cef::live::{self, POPUP};
use misty_cef::tab::{TabBounds, TabCreateSpec};
use misty_cef::CefBrowserManager;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Webview};

const SCRIPT: &str = include_str!("extension_page.js");
/// Chrome's own limits for a popup.
const LARGEST: (f64, f64) = (800.0, 600.0);
const SMALLEST: f64 = 25.0;

/// What the page would like to be, measured as Chrome does: as wide as its content wants.
const MEASURE: &str = r#"(() => {
  const html = document.documentElement, body = document.body;
  if (!body) return null;
  const was = html.style.width;
  html.style.width = "max-content";
  const width = Math.ceil(Math.max(html.offsetWidth, body.scrollWidth));
  html.style.width = was;
  return [width, Math.ceil(Math.max(html.offsetHeight, body.scrollHeight))];
})()"#;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionView {
    #[serde(flatten)]
    extension: InstalledExtension,
    icon: Option<String>,
    /// Chromium loaded this version when Misty started.
    running: bool,
    missing: bool,
    can_reinstall: bool,
    has_action: bool,
}

pub(super) fn views(chromium: &CefBrowserManager, profile: &str) -> Vec<ExtensionView> {
    chromium
        .extensions
        .list(profile)
        .into_iter()
        .map(|extension| ExtensionView {
            missing: !extension.files_ready(),
            can_reinstall: matches!(&extension.source, ExtensionSource::ChromeWebStore { store_id }
                if *store_id == extension.id && is_chrome_extension_id(store_id)),
            has_action: extension.has_action(),
            icon: chromium.extensions.icon(&extension),
            running: chromium.extensions.is_running(&extension),
            extension,
        })
        .collect()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenExtensionRequest {
    store: String,
    extension_id: String,
    /// The Browser's page the popup is about.
    page: Option<String>,
    #[serde(default)]
    options: bool,
    bounds: Option<TabBounds>,
    /// The button that was clicked. Chrome's popup opens beside it.
    #[cfg(target_os = "macos")]
    #[serde(default)]
    button: Option<TabBounds>,
}

#[tauri::command]
pub async fn browser_extension_open(
    caller: Webview,
    app: AppHandle,
    request: OpenExtensionRequest,
) -> Result<Option<String>, String> {
    crate::project::person_window(&caller)?;
    let chromium = CefBrowserManager::global().ok_or("The Browser isn't running.")?;
    if misty_cef::profile::in_memory(&request.store)
        || chromium.extensions.owner().as_deref() != Some(request.store.as_str())
        || !is_chrome_extension_id(&request.extension_id)
    {
        return Err("This extension is unavailable in this profile.".into());
    }
    let extension = chromium
        .extensions
        .list(&request.store)
        .into_iter()
        .find(|extension| extension.id == request.extension_id && extension.enabled)
        .ok_or("This extension isn't on.")?;
    if !extension.files_ready() {
        return Err("Extension files are missing. Reinstall the extension.".into());
    }
    if !chromium.extensions.is_running(&extension) {
        return Err("Restart Misty to use this extension.".to_owned());
    }
    #[cfg(target_os = "macos")]
    if !request.options {
        if let Some(key) = chromium.extensions.action_key(&extension.id) {
            let page = request
                .page
                .as_ref()
                .filter(|id| {
                    chromium
                        .tabs
                        .get(id)
                        .is_some_and(|tab| !tab.is_agent_tab && tab.profile_id == request.store)
                })
                .cloned()
                .ok_or("Open a page first, then use the extension on it.")?;
            let popup = extension.popup_path.is_some();
            let button = request.button.filter(|_| popup);
            if press(&app, page, key, popup, button).await? || !popup {
                return Ok(None);
            }
        }
    }
    let url = if request.options {
        extension.options_url()
    } else {
        extension.popup_url()
    }
    .ok_or("This extension has nothing to open.")?;
    let page = match request.page {
        None => Value::Null,
        Some(id) => {
            let shown = chromium
                .tabs
                .get(&id)
                .filter(|tab| !tab.is_agent_tab && tab.profile_id == request.store)
                .map(|tab| tab.url);
            let (send, receive) = tokio::sync::oneshot::channel();
            app.run_on_main_thread(move || {
                let _ = send.send(live::identifier_on_ui_thread(&id));
            })
            .map_err(|error| error.to_string())?;
            let identifier = receive.await.ok().flatten();
            shown.zip(identifier).map_or(
                Value::Null,
                |(url, identifier)| json!({"url": url, "identifier": identifier}),
            )
        }
    };
    let id = format!("{POPUP}{}", uuid::Uuid::new_v4());
    let owner = caller.window().label().to_owned();
    let started = crate::browser::cef_bridge::window_start(&owner);
    let created = crate::browser::cef_bridge::create_tab(
        &app,
        caller.window(),
        TabCreateSpec {
            id: id.clone(),
            url,
            profile_id: request.store,
            bounds: request.bounds.ok_or("Missing popup bounds.")?,
            scope_id: String::new(),
            headless: false,
            is_agent_tab: false,
            start_script: SCRIPT.replace("__PAGE__", &page.to_string()),
        },
    )
    .await?;
    if !created {
        return Err("The Browser isn't running.".to_owned());
    }
    if crate::browser::cef_bridge::window_start(&owner) != started {
        crate::browser::cef_bridge::close_tab(&app, id);
        return Ok(None);
    }
    let window = caller.label().to_owned();
    let measured = id.clone();
    tauri::async_runtime::spawn(async move { follow_size(app, window, measured).await });
    Ok(Some(id))
}

/// Runs the extension's action on a page. Answers whether its popup came up, if it has one.
#[cfg(target_os = "macos")]
async fn press(
    app: &AppHandle,
    page: String,
    key: misty_cef::extensions::ActionKey,
    popup: bool,
    button: Option<TabBounds>,
) -> Result<bool, String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = send.send(misty_cef::chrome::press_on_ui_thread(&page, &key, button));
    })
    .map_err(|error| error.to_string())?;
    let before = receive
        .await
        .ok()
        .flatten()
        .ok_or("Open a page first, then use the extension on it.")?;
    if !popup {
        return Ok(true);
    }
    for _ in 0..15 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (send, receive) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let _ = send.send(misty_cef::chrome::opened_since_on_ui_thread(before));
        })
        .map_err(|error| error.to_string())?;
        if receive.await.unwrap_or(false) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Popups fill in late and grow as they are used, so Misty keeps fitting them while one is open.
async fn follow_size(app: AppHandle, window: String, id: String) {
    let mut last = (0.0, 0.0);
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let Ok(page) = AgentPage::open(&app, &id) else {
            return;
        };
        let Ok(size) = page.evaluate(MEASURE.to_owned()).await else {
            continue;
        };
        let (Some(width), Some(height)) = (size[0].as_f64(), size[1].as_f64()) else {
            continue;
        };
        let size = (
            width.clamp(SMALLEST, LARGEST.0),
            height.clamp(SMALLEST, LARGEST.1),
        );
        if size != last {
            last = size;
            let _ = app.emit_to(
                window.as_str(),
                "misty://extension-size",
                json!({"id": id, "width": size.0, "height": size.1}),
            );
        }
    }
}

fn popup(id: &str) -> Result<(), String> {
    id.starts_with(POPUP)
        .then_some(())
        .ok_or_else(|| "That isn't an extension's page.".to_owned())
}

#[tauri::command]
pub async fn browser_extension_place(
    caller: Webview,
    app: AppHandle,
    id: String,
    bounds: TabBounds,
) -> Result<bool, String> {
    crate::project::person_window(&caller)?;
    popup(&id)?;
    crate::browser::cef_bridge::reconcile_tab(&app, caller.label(), id, bounds, [10.0; 4]).await
}

#[tauri::command]
pub fn browser_extension_close(caller: Webview, app: AppHandle, id: String) -> Result<(), String> {
    crate::project::person_window(&caller)?;
    popup(&id)?;
    crate::browser::cef_bridge::close_tab(&app, id);
    Ok(())
}
