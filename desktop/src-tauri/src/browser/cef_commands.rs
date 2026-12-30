//! What Misty's windows ask of Chromium: extensions, downloads and tab controls.

use misty_cef::downloads::{DownloadRecord, DownloadState};
use misty_cef::extensions::InstalledExtension;
use misty_cef::tab::TabSnapshot;
use misty_cef::{BrowserEngineEvent, CefBrowserManager};
use serde::Deserialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::browser::{bot_browser, bot_pages, chat_pages};

fn resolve_profile_id(profile_id: Option<String>) -> String {
    profile_id
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "default".to_owned())
}

#[tauri::command]
pub async fn browser_extensions_list(
    cef: State<'_, Arc<CefBrowserManager>>,
    profile_id: Option<String>,
) -> Result<Vec<crate::browser::extension_pages::ExtensionView>, String> {
    let profile = resolve_profile_id(profile_id);
    let manager = Arc::clone(cef.inner());
    tokio::task::spawn_blocking(move || crate::browser::extension_pages::views(&manager, &profile))
        .await
        .map_err(|e| format!("Failed to list extensions: {e}"))
}

#[tauri::command]
pub async fn browser_extension_install_web_store(
    app: AppHandle,
    cef: State<'_, Arc<CefBrowserManager>>,
    profile_id: Option<String>,
    id_or_url: String,
) -> Result<InstalledExtension, String> {
    let profile = resolve_profile_id(profile_id);
    cef.profiles.ensure_profile(&profile, None, false)?;
    let installed = cef
        .extensions
        .install_from_web_store(&profile, &id_or_url)
        .await?;
    let all = cef.extensions.list(&profile);
    let _ = app.emit(
        "misty://browser-extensions",
        serde_json::json!({ "profileId": profile, "extensions": all }),
    );
    Ok(installed)
}

#[tauri::command]
pub async fn browser_extension_set_enabled(
    app: AppHandle,
    cef: State<'_, Arc<CefBrowserManager>>,
    profile_id: Option<String>,
    extension_id: String,
    enabled: bool,
) -> Result<InstalledExtension, String> {
    let profile = resolve_profile_id(profile_id);
    let updated = cef
        .extensions
        .set_enabled(&profile, &extension_id, enabled)?;
    cef.extensions.set_owner(&profile)?;
    let all = cef.extensions.list(&profile);
    let _ = app.emit(
        "misty://browser-extensions",
        serde_json::json!({ "profileId": profile, "extensions": all }),
    );
    Ok(updated)
}

#[tauri::command]
pub async fn browser_extension_set_pinned(
    app: AppHandle,
    cef: State<'_, Arc<CefBrowserManager>>,
    profile_id: Option<String>,
    extension_id: String,
    pinned: bool,
) -> Result<InstalledExtension, String> {
    let profile = resolve_profile_id(profile_id);
    let updated = cef.extensions.set_pinned(&profile, &extension_id, pinned)?;
    let all = cef.extensions.list(&profile);
    let _ = app.emit(
        "misty://browser-extensions",
        serde_json::json!({ "profileId": profile, "extensions": all }),
    );
    Ok(updated)
}

#[tauri::command]
pub async fn browser_extension_uninstall(
    app: AppHandle,
    cef: State<'_, Arc<CefBrowserManager>>,
    profile_id: Option<String>,
    extension_id: String,
) -> Result<(), String> {
    let profile = resolve_profile_id(profile_id);
    let extensions = Arc::clone(&cef.extensions);
    let store = profile.clone();
    tokio::task::spawn_blocking(move || extensions.uninstall(&store, &extension_id))
        .await
        .map_err(|e| format!("Extension removal stopped: {e}"))??;
    let all = cef.extensions.list(&profile);
    let _ = app.emit(
        "misty://browser-extensions",
        serde_json::json!({ "profileId": profile, "extensions": all }),
    );
    Ok(())
}

#[tauri::command]
pub fn browser_webstore_sync_state(
    app: AppHandle,
    tab_id: String,
    installed: Vec<String>,
    adding: Option<String>,
) {
    crate::browser::cef_bridge::sync_webstore_state(&app, tab_id, installed, adding);
}

#[tauri::command]
pub fn browser_downloads_list(
    cef: State<'_, Arc<CefBrowserManager>>,
    store: String,
) -> Vec<DownloadRecord> {
    downloads_of(&cef, &store)
}

/// One person's downloads: their own, their private tabs', and their agents'.
fn downloads_of(cef: &CefBrowserManager, store: &str) -> Vec<DownloadRecord> {
    let agents = crate::browser::signins::agents_profile(Some(store));
    cef.downloads
        .list()
        .into_iter()
        .filter(|record| {
            record.profile_id == store
                || record.profile_id == agents
                || record
                    .profile_id
                    .starts_with(misty_cef::profile::PRIVATE_TABS)
        })
        .collect()
}

#[tauri::command]
pub async fn browser_download_control(
    app: AppHandle,
    cef: State<'_, Arc<CefBrowserManager>>,
    store: String,
    id: Option<String>,
    action: String,
) -> Result<Vec<DownloadRecord>, String> {
    let mine = |id: &str| {
        downloads_of(&cef, &store)
            .iter()
            .any(|record| record.id == id)
    };
    let (action, state) = match action.as_str() {
        "pause" => ("pause", DownloadState::Paused),
        "resume" => ("resume", DownloadState::InProgress),
        "cancel" => ("cancel", DownloadState::Cancelled),
        "clear_completed" => {
            let ended: Vec<String> = downloads_of(&cef, &store)
                .into_iter()
                .map(|record| record.id)
                .collect();
            cef.downloads.forget(|record| ended.contains(&record.id));
            return Ok(downloads_of(&cef, &store));
        }
        "remove" => {
            if let Some(id) = id.filter(|id| mine(id)) {
                cef.downloads.remove(&id);
            }
            return Ok(downloads_of(&cef, &store));
        }
        other => return Err(format!("Unsupported download control action `{other}`.")),
    };
    let id = id.filter(|id| mine(id)).ok_or("Choose a download first.")?;
    if !crate::browser::cef_bridge::control_download(&app, id.clone(), action).await? {
        return Err("This download has already ended.".to_owned());
    }
    if let Some(record) = cef.downloads.set_state(&id, state) {
        let _ = app.emit("misty://browser-download-progress", record);
    }
    Ok(downloads_of(&cef, &store))
}

#[tauri::command]
pub async fn browser_devtools_toggle(
    app: AppHandle,
    cef: State<'_, Arc<CefBrowserManager>>,
    tab_id: String,
    open: Option<bool>,
) -> Result<TabSnapshot, String> {
    use misty_cef::live::TabControl;
    let action = match open {
        Some(value) => TabControl::DevTools(value),
        None => TabControl::ToggleDevTools,
    };
    if !crate::browser::cef_bridge::control(&app, tab_id.clone(), action).await? {
        return Err("This page is closed.".to_owned());
    }
    let next_open = open.unwrap_or_else(|| {
        cef.tabs
            .get(&tab_id)
            .map(|snap| !snap.devtools_open)
            .unwrap_or(true)
    });
    cef.tabs.set_devtools_open(&tab_id, next_open)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", content = "value", rename_all = "camelCase")]
pub enum BrowserTabAction {
    Zoom(f64),
    Mute(bool),
    Print,
    Focus,
    /// Saves an address, signed in as the tab is.
    Download(String),
    SavePdf,
}

#[tauri::command]
pub async fn browser_tab_control(
    app: AppHandle,
    cef: State<'_, Arc<CefBrowserManager>>,
    tab_id: String,
    control: BrowserTabAction,
) -> Result<(), String> {
    use misty_cef::live::TabControl;
    let action = match control {
        BrowserTabAction::Download(url) => {
            let web =
                url::Url::parse(&url).is_ok_and(|url| matches!(url.scheme(), "http" | "https"));
            if !web {
                return Err("That address can't be downloaded.".to_owned());
            }
            return crate::browser::cef_bridge::on_page(&app, move || {
                misty_cef::live::download_on_ui_thread(&tab_id, &url)
            })
            .await;
        }
        BrowserTabAction::SavePdf => {
            let manager = Arc::clone(cef.inner());
            let folder = crate::browser::cef_bridge::downloads_dir();
            return crate::browser::cef_bridge::on_page(&app, move || {
                misty_cef::site_data::save_pdf_on_ui_thread(manager, &tab_id, &folder)
            })
            .await;
        }
        BrowserTabAction::Zoom(factor) if factor.is_finite() => TabControl::Zoom(factor),
        BrowserTabAction::Zoom(_) => return Err("That zoom isn't a number.".to_owned()),
        BrowserTabAction::Mute(muted) => {
            cef.tabs.set_muted(&tab_id, muted)?;
            TabControl::Mute(muted)
        }
        BrowserTabAction::Print => TabControl::Print,
        BrowserTabAction::Focus => TabControl::Focus,
    };
    if crate::browser::cef_bridge::control(&app, tab_id, action).await? {
        Ok(())
    } else {
        Err("This page is closed.".to_owned())
    }
}

pub fn attach_tauri_event_sink(app: AppHandle, manager: &CefBrowserManager) {
    manager.set_event_sink(Arc::new(move |event| {
        if crate::browser::pages::create::take_preview_event(&app, &event) {
            return;
        }
        if let BrowserEngineEvent::DownloadUpdated(record) = &event {
            crate::browser::agent_downloads::note(&app, record);
        }
        deliver(&app, event);
    }));
}

fn deliver(app: &AppHandle, event: BrowserEngineEvent) {
    match event {
        BrowserEngineEvent::PageState {
            tab_id,
            url,
            title,
            loading,
            can_go_back,
            can_go_forward,
        } => {
            crate::browser::agent_pages::page::note_load(app, &tab_id, loading);
            if !loading && tab_id.starts_with("page-") {
                let id = tab_id.clone();
                let _ = app.run_on_main_thread(move || {
                    crate::browser::pages::create::reapply_preview_display_on_main(&id);
                });
            }
            let _ = app.emit(
                "misty://browser-page",
                serde_json::json!({
                    "id": tab_id,
                    "url": url,
                    "title": title,
                    "loading": loading,
                    "phase": if loading { "started" } else { "finished" },
                    "canGoBack": can_go_back,
                    "canGoForward": can_go_forward,
                }),
            );
        }
        BrowserEngineEvent::TitleChanged { tab_id, title } => {
            let _ = app.emit(
                "misty://browser-title",
                serde_json::json!({ "id": tab_id, "title": title }),
            );
        }
        BrowserEngineEvent::FaviconChanged { tab_id, urls } => {
            if let Some(first) = urls.first() {
                let _ = app.emit(
                    "misty://browser-favicon",
                    serde_json::json!({ "id": tab_id, "url": first }),
                );
            }
        }
        BrowserEngineEvent::DownloadUpdated(rec) => {
            let _ = app.emit("misty://browser-download-progress", rec);
        }
        BrowserEngineEvent::ExtensionChanged {
            profile_id,
            extensions,
        } => {
            let _ = app.emit(
                "misty://browser-extensions",
                serde_json::json!({ "profileId": profile_id, "extensions": extensions }),
            );
        }
        BrowserEngineEvent::PageFailed {
            tab_id,
            url,
            offline,
            crashed,
            message,
        } => {
            let _ = app.emit(
                "misty://browser-page-failed",
                serde_json::json!({
                    "id": tab_id,
                    "url": url,
                    "offline": offline,
                    "crashed": crashed,
                    "message": message,
                }),
            );
        }
        BrowserEngineEvent::Focused { tab_id } => {
            let _ = app.emit("misty://browser-focus", serde_json::json!({ "id": tab_id }));
        }
        BrowserEngineEvent::PopupRequested {
            source_tab_id,
            target_url,
            disposition,
        } => {
            // A Bot's pages never open one among the person's own tabs.
            if bot_pages::is_bot_page(&source_tab_id) {
                bot_pages::follow_popup(app, &source_tab_id, &target_url);
                return;
            }
            if chat_pages::follow_popup(app, &source_tab_id, &target_url) {
                return;
            }
            if bot_browser::is_signin_tab(&source_tab_id) {
                bot_browser::signin_follows(app, &source_tab_id, &target_url);
                return;
            }
            let _ = app.emit(
                "misty://browser-popup",
                serde_json::json!({
                    "sourceTabId": source_tab_id,
                    "url": target_url,
                    "disposition": disposition,
                }),
            );
        }
        BrowserEngineEvent::PermissionAsked {
            tab_id,
            ask_id,
            origin,
            wants,
        } => {
            let _ = app.emit(
                "misty://browser-permission",
                serde_json::json!({
                    "id": tab_id,
                    "askId": ask_id,
                    "origin": origin,
                    "wants": wants,
                }),
            );
        }
        BrowserEngineEvent::PermissionEnded { ask_id } => {
            let _ = app.emit(
                "misty://browser-permission-ended",
                serde_json::json!({ "askId": ask_id }),
            );
        }
        BrowserEngineEvent::SearchRequested { tab_id, text } => {
            let _ = app.emit(
                "misty://browser-search",
                serde_json::json!({ "id": tab_id, "text": text }),
            );
        }
        BrowserEngineEvent::CopyRequested { text } => {
            if let Err(error) =
                arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text))
            {
                eprintln!("The address couldn't be copied: {error}");
            }
        }
        BrowserEngineEvent::CdpReady { tab_id, target_id } => {
            let _ = app.emit(
                "misty://browser-cdp-ready",
                serde_json::json!({ "id": tab_id, "targetId": target_id }),
            );
        }
        BrowserEngineEvent::DialogHeld { tab_id } => {
            let _ = crate::browser::agent_pages::page::dialogs_held().send(());
            bot_pages::answer_dialog(app, &tab_id);
        }
        BrowserEngineEvent::WebStoreAction {
            tab_id,
            action,
            store_id,
        } => {
            let _ = app.emit(
                "misty://browser-webstore-action",
                serde_json::json!({
                    "id": tab_id,
                    "action": action,
                    "storeId": store_id,
                }),
            );
        }
        BrowserEngineEvent::Activated { tab_id } => {
            let _ = app.emit(
                "misty://browser-activated",
                serde_json::json!({ "id": tab_id }),
            );
        }
        BrowserEngineEvent::PageMedia { tab_id, raw } => {
            crate::browser::page_media::receive(app, &tab_id, &raw);
        }
        BrowserEngineEvent::Closed { tab_id, by_itself } => {
            bot_browser::signin_tab_closed(app, &tab_id);
            bot_pages::closed(&tab_id);
            chat_pages::view_closed(app, &tab_id, by_itself);
            crate::browser::page_media::forget(app, &tab_id);
            crate::browser::agent_pages::page::forget(&tab_id);
            crate::browser::pages::create::forget_preview_display(&tab_id);
            crate::browser::pages::view_ops::cancel_picker_tab(&tab_id);
            crate::browser::cef_bridge::forget_page(&tab_id);
            let _ = app.emit(
                "misty://browser-closed",
                serde_json::json!({ "id": tab_id, "byItself": by_itself }),
            );
        }
    }
}
