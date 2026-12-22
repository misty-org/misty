//! Tauri commands bridging Misty's desktop UI and agents to `misty-cef`
//! (CEF Chrome Runtime, MV3 Chrome extensions + Web Store, downloads,
//! DevTools, Scoped CDP Proxy grants for `browser-harness-js`, and Take Control).

use misty_cef::cdp_proxy::ScopedCdpGrant;
use misty_cef::downloads::{DownloadRecord, DownloadState};
use misty_cef::extensions::InstalledExtension;
use misty_cef::tab::{TabBounds, TabCreateSpec, TabSnapshot};
use misty_cef::{cef_framework_available, BrowserEngineEvent, CefBrowserManager};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CefRuntimeStatus {
    pub initialized: bool,
    pub framework_available: bool,
    pub cdp_proxy_addr: Option<String>,
    pub active_tabs: usize,
    pub profiles_root: String,
}

#[tauri::command]
pub fn browser_cef_status(cef: State<'_, Arc<CefBrowserManager>>) -> CefRuntimeStatus {
    CefRuntimeStatus {
        initialized: cef.is_initialized(),
        framework_available: cef_framework_available(cef.config().framework_dir.as_deref())
            .is_some(),
        cdp_proxy_addr: cef.cdp_proxy.listen_addr().map(|a| a.to_string()),
        active_tabs: cef.tabs.list().len(),
        profiles_root: cef.config().profiles_root.to_string_lossy().into_owned(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CefTabRegisterRequest {
    pub id: String,
    pub url: String,
    #[serde(default = "default_profile_id")]
    pub profile_id: String,
    #[serde(default)]
    pub scope_id: String,
    #[serde(default)]
    pub bounds: TabBounds,
    #[serde(default)]
    pub is_agent_tab: bool,
}

fn default_profile_id() -> String {
    "default".to_owned()
}

fn resolve_profile_id(profile_id: Option<String>) -> String {
    profile_id
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(default_profile_id)
}

#[tauri::command]
pub fn browser_cef_tab_register(
    cef: State<'_, Arc<CefBrowserManager>>,
    request: CefTabRegisterRequest,
) -> Result<TabSnapshot, String> {
    cef.profiles
        .ensure_profile(&request.profile_id, None, false)?;
    cef.tabs.register(TabCreateSpec {
        id: request.id,
        url: request.url,
        profile_id: request.profile_id,
        bounds: request.bounds,
        scope_id: request.scope_id,
        headless: false,
        is_agent_tab: request.is_agent_tab,
        start_script: String::new(),
    })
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
pub async fn browser_extension_install_unpacked(
    app: AppHandle,
    cef: State<'_, Arc<CefBrowserManager>>,
    profile_id: Option<String>,
    folder_path: String,
) -> Result<InstalledExtension, String> {
    let profile = resolve_profile_id(profile_id);
    let manager = Arc::clone(cef.inner());
    let store = profile.clone();
    let installed = tokio::task::spawn_blocking(move || {
        manager.profiles.ensure_profile(&store, None, false)?;
        manager.extensions.install_unpacked(&store, &PathBuf::from(folder_path))
    })
    .await
    .map_err(|e| format!("Extension installer stopped: {e}"))??;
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
    let mine = |id: &str| downloads_of(&cef, &store).iter().any(|record| record.id == id);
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
    let id = id
        .filter(|id| mine(id))
        .ok_or("Choose a download first.")?;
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
            let web = url::Url::parse(&url).is_ok_and(|url| matches!(url.scheme(), "http" | "https"));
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

#[tauri::command]
pub async fn browser_cdp_grant_create(
    cef: State<'_, Arc<CefBrowserManager>>,
    agent_id: String,
    run_id: String,
    allowed_tab_ids: Vec<String>,
) -> Result<ScopedCdpGrant, String> {
    let _ = cef.cdp_proxy.start().await?;
    cef.cdp_proxy
        .issue_grant(&agent_id, &run_id, allowed_tab_ids)
}

#[tauri::command]
pub fn browser_cdp_grant_revoke(cef: State<'_, Arc<CefBrowserManager>>, token: String) {
    cef.cdp_proxy.revoke_grant(&token);
}

#[tauri::command]
pub fn browser_agent_take_control(
    app: AppHandle,
    cef: State<'_, Arc<CefBrowserManager>>,
    tab_id: String,
    human_in_control: bool,
) -> Result<TabSnapshot, String> {
    let updated = cef.tabs.set_human_in_control(&tab_id, human_in_control)?;
    let _ = app.emit(
        "misty://browser-agent-control",
        serde_json::json!({
            "tabId": tab_id,
            "humanInControl": human_in_control,
        }),
    );
    Ok(updated)
}

/// Forward `misty-cef` engine events onto Tauri's event bus so React UI stays live.
pub fn attach_tauri_event_sink(app: AppHandle, manager: &CefBrowserManager) {
    manager.set_event_sink(Arc::new(move |event| match event {
        BrowserEngineEvent::PageState {
            tab_id,
            url,
            title,
            loading,
            can_go_back,
            can_go_forward,
        } => {
            crate::browser::agent_pages::page::note_load(&app, &tab_id, loading);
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
        BrowserEngineEvent::FindResult {
            tab_id,
            count,
            active_match_ordinal,
            final_update,
        } => {
            let _ = app.emit(
                "misty://browser-find",
                serde_json::json!({
                    "id": tab_id,
                    "count": count,
                    "activeMatchOrdinal": active_match_ordinal,
                    "finalUpdate": final_update,
                }),
            );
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
        BrowserEngineEvent::BlockedNavigation {
            tab_id,
            url,
            reason,
        } => {
            let _ = app.emit(
                "misty://browser-blocked",
                serde_json::json!({ "id": tab_id, "url": url, "reason": reason }),
            );
        }
        BrowserEngineEvent::PopupRequested {
            source_tab_id,
            target_url,
            disposition,
        } => {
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
        BrowserEngineEvent::DialogHeld { .. } => {
            let _ = crate::browser::agent_pages::page::dialogs_held().send(());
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
            crate::browser::page_media::receive_cef(&app, &tab_id, &raw);
        }
        BrowserEngineEvent::Closed { tab_id, by_itself } => {
            crate::browser::page_media::forget_cef(&app, &tab_id);
            crate::browser::agent_pages::page::forget(&tab_id);
            crate::browser::cef_bridge::forget_page(&tab_id);
            let _ = app.emit(
                "misty://browser-closed",
                serde_json::json!({ "id": tab_id, "byItself": by_itself }),
            );
        }
    }));
}
