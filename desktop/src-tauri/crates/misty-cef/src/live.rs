//! Live UI-thread CEF `Browser` registry & operations.
//!
//! All functions in this module MUST be called on the platform main UI thread
//! (Tauri's `app.run_on_main_thread(...)`), which is also CEF's `TID_UI` thread
//! when running with `external_message_pump = true`.

use crate::CefBrowserManager;
use crate::handlers::{MistyClient, MistyDevToolsObserver, PendingCdpCalls};
use crate::tab::{TabBounds, TabCreateSpec};
use cef::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

// CEF creates its child asynchronously. Until OnAfterCreated, keep all
// placement and lifecycle requests together, including cancellation.
#[derive(Default)]
struct PendingBrowser {
    parent: usize,
    bounds: TabBounds,
    visible: bool,
    corners: [f64; 4],
    script: Option<String>,
    navigate: Option<String>,
    closing: bool,
}

struct LiveBrowserEntry {
    parent: usize,
    browser: Browser,
    bounds: TabBounds,
    visible: bool,
    corners: [f64; 4],
    pending_cdp: Arc<PendingCdpCalls>,
    frame_sessions: Vec<String>,
    _cdp_reg: Option<Registration>,
}

thread_local! {
    static LIVE_BROWSERS: RefCell<HashMap<String, LiveBrowserEntry>> = RefCell::new(HashMap::new());
    static PENDING: RefCell<HashMap<String, PendingBrowser>> = RefCell::new(HashMap::new());
    static CONTEXTS: RefCell<HashMap<String, RequestContext>> = RefCell::new(HashMap::new());
    static DIALOGS: RefCell<HashMap<String, HeldDialog>> = RefCell::new(HashMap::new());
}

struct HeldDialog {
    kind: &'static str,
    message: String,
    default_text: Option<String>,
    callback: JsdialogCallback,
}

pub(crate) fn hold_dialog(
    tab_id: &str,
    kind: &'static str,
    message: String,
    default_text: Option<String>,
    callback: JsdialogCallback,
) {
    DIALOGS.with(|map| {
        map.borrow_mut().insert(
            tab_id.to_owned(),
            HeldDialog {
                kind,
                message,
                default_text,
                callback,
            },
        )
    });
    if let Some(manager) = CefBrowserManager::global() {
        manager.emit(crate::BrowserEngineEvent::DialogHeld {
            tab_id: tab_id.to_owned(),
        });
    }
}

pub(crate) fn drop_dialog(tab_id: &str) {
    DIALOGS.with(|map| map.borrow_mut().remove(tab_id));
}

/// The dialog an agent's page is waiting on.
pub fn held_dialog_on_ui_thread(tab_id: &str) -> Option<serde_json::Value> {
    DIALOGS.with(|map| {
        let map = map.borrow();
        let held = map.get(tab_id)?;
        let mut dialog =
            serde_json::json!({"kind": held.kind, "message": held.message, "held": true});
        if let Some(text) = &held.default_text {
            dialog["defaultText"] = text.as_str().into();
        }
        Some(dialog)
    })
}

pub fn answer_dialog_on_ui_thread(
    tab_id: &str,
    accept: bool,
    text: Option<String>,
) -> Option<serde_json::Value> {
    let held = DIALOGS.with(|map| map.borrow_mut().remove(tab_id))?;
    let accepted = accept || held.kind == "alert";
    let mut answer = serde_json::json!({
        "kind": held.kind, "message": held.message, "accepted": accepted,
    });
    let given =
        (held.kind == "prompt" && accept).then(|| text.or(held.default_text).unwrap_or_default());
    if let Some(given) = &given {
        answer["text"] = given.as_str().into();
    }
    let given = given.map(|text| CefString::from(text.as_str()));
    held.callback.cont(i32::from(accepted), given.as_ref());
    Some(answer)
}

const FRAMES: &str = r#"{"autoAttach":true,"waitForDebuggerOnStart":false,"flatten":true,"filter":[{"type":"iframe"}]}"#;

fn watch_frames(tab_id: &str, session: Option<&str>) {
    if let Ok(params) = serde_json::from_str(FRAMES) {
        let _ = send_cdp_on_ui_thread(tab_id, session, "Target.setAutoAttach", &params);
    }
}

static MEDIA_SCRIPT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
const MEDIA_BINDING: &str = "__mistyMediaPost";

/// The script that reports a page's media session. The app sets it once, before pages open.
pub fn set_media_script(script: &str) {
    let shim = format!(
        "(() => {{ if (window !== window.top || window.webkit) return; Object.defineProperty(window, 'webkit', {{ value: {{ messageHandlers: {{ mistyMedia: {{ postMessage: (message) => window.{MEDIA_BINDING}(String(message)) }} }} }}, configurable: true }}); }})();\n"
    );
    let _ = MEDIA_SCRIPT.set(format!("{shim}{script}"));
}

fn watch_media(tab_id: &str) {
    let Some(script) = MEDIA_SCRIPT.get() else {
        return;
    };
    let empty = serde_json::json!({});
    let _ = send_cdp_on_ui_thread(tab_id, None, "Page.enable", &empty);
    let _ = send_cdp_on_ui_thread(tab_id, None, "Runtime.enable", &empty);
    let _ = send_cdp_on_ui_thread(
        tab_id,
        None,
        "Runtime.addBinding",
        &serde_json::json!({ "name": MEDIA_BINDING }),
    );
    let _ = send_cdp_on_ui_thread(
        tab_id,
        None,
        "Page.addScriptToEvaluateOnNewDocument",
        &serde_json::json!({ "source": script, "runImmediately": true }),
    );
}

fn handle_media_binding(tab_id: &str, params: Option<&[u8]>) {
    let Some(params) =
        params.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
    else {
        return;
    };
    if params["name"].as_str() != Some(MEDIA_BINDING) {
        return;
    }
    let (Some(raw), Some(manager)) = (params["payload"].as_str(), CefBrowserManager::global())
    else {
        return;
    };
    manager.emit(crate::BrowserEngineEvent::PageMedia {
        tab_id: tab_id.to_owned(),
        raw: raw.to_owned(),
    });
}

/// Frames from other sites run in processes of their own, each with its own CDP session.
/// A raw CDP event observed on a live CEF tab.
#[derive(Clone, Debug)]
pub struct CdpEvent {
    pub tab_id: String,
    pub method: String,
    pub params: serde_json::Value,
}

static CDP_EVENTS: std::sync::OnceLock<tokio::sync::broadcast::Sender<CdpEvent>> =
    std::sync::OnceLock::new();

fn cdp_events_tx() -> &'static tokio::sync::broadcast::Sender<CdpEvent> {
    CDP_EVENTS.get_or_init(|| tokio::sync::broadcast::channel(512).0)
}

/// Subscribe to raw CDP events observed on live CEF tabs.
/// Callers must filter by their own authorized `tab_id`s before forwarding.
pub fn subscribe_cdp_events() -> tokio::sync::broadcast::Receiver<CdpEvent> {
    cdp_events_tx().subscribe()
}

pub(crate) fn note_cdp_event(tab_id: &str, method: &str, params: Option<&[u8]>) {
    let parsed_params =
        params.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok());
    if let Some(tx) = CDP_EVENTS.get() {
        let _ = tx.send(CdpEvent {
            tab_id: tab_id.to_owned(),
            method: method.to_owned(),
            params: parsed_params
                .clone()
                .unwrap_or_else(|| serde_json::json!({})),
        });
    }
    if method == "Runtime.bindingCalled" {
        handle_media_binding(tab_id, params);
        handle_webstore_binding(tab_id, params);
        return;
    }
    if !matches!(
        method,
        "Target.attachedToTarget" | "Target.detachedFromTarget"
    ) {
        return;
    }
    let Some(params) = parsed_params else {
        return;
    };
    let Some(session) = params["sessionId"].as_str().map(str::to_owned) else {
        return;
    };
    let attached = method == "Target.attachedToTarget";
    LIVE_BROWSERS.with(|map| {
        if let Some(entry) = map.borrow_mut().get_mut(tab_id) {
            entry.frame_sessions.retain(|known| *known != session);
            if attached {
                entry.frame_sessions.push(session.clone());
            }
        }
    });
    if attached {
        watch_frames(tab_id, Some(&session));
    }
}

fn handle_webstore_binding(tab_id: &str, params: Option<&[u8]>) {
    let Some(params) =
        params.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
    else {
        return;
    };
    if params["name"].as_str() != Some("__mistyWebStoreAction") {
        return;
    }
    let Some(raw) = params["payload"].as_str() else {
        return;
    };
    let Ok(payload) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };
    let Some(action) = payload["action"]
        .as_str()
        .filter(|a| matches!(*a, "install" | "uninstall"))
    else {
        return;
    };
    let Some(requested_id) = payload["storeId"]
        .as_str()
        .map(|s| s.to_ascii_lowercase())
        .filter(|id| crate::extensions::is_chrome_extension_id(id))
    else {
        return;
    };
    let Some(manager) = CefBrowserManager::global() else {
        return;
    };
    let Some(tab) = manager.tabs.get(tab_id) else {
        return;
    };
    if tab.is_agent_tab {
        return;
    }
    let Ok(page_store_id) = crate::extensions::ExtensionManager::parse_web_store_id(&tab.url)
    else {
        return;
    };
    if page_store_id != requested_id {
        return;
    }
    manager.emit(crate::BrowserEngineEvent::WebStoreAction {
        tab_id: tab_id.to_owned(),
        action: action.to_owned(),
        store_id: page_store_id,
    });
}

pub fn frame_sessions_on_ui_thread(tab_id: &str) -> Vec<String> {
    LIVE_BROWSERS.with(|map| {
        map.borrow()
            .get(tab_id)
            .map(|entry| entry.frame_sessions.clone())
            .unwrap_or_default()
    })
}

/// One in-memory context stays alive for every tab that shares it; contexts on disk are found
/// again by their folder.
pub(crate) fn context_of(
    manager: &CefBrowserManager,
    profile: &crate::profile::BrowserProfileInfo,
) -> Option<RequestContext> {
    if let Some(context) = crate::chrome::context(&profile.id) {
        return Some(context);
    }
    let settings = manager.profiles.cef_request_context_settings(profile);
    if !profile.incognito {
        return request_context_create_context(Some(&settings), None);
    }
    CONTEXTS.with(|map| {
        if let Some(context) = map.borrow().get(&profile.id) {
            return Some(context.clone());
        }
        let context = request_context_create_context(Some(&settings), None)?;
        map.borrow_mut().insert(profile.id.clone(), context.clone());
        Some(context)
    })
}

/// The cookies of one profile, whether or not a tab of it is open.
pub fn cookies_on_ui_thread(
    manager: &CefBrowserManager,
    profile_id: &str,
) -> Result<CookieManager, String> {
    let profile =
        manager
            .profiles
            .ensure_profile(profile_id, None, crate::profile::in_memory(profile_id))?;
    context_of(manager, &profile)
        .and_then(|context| context.cookie_manager(None))
        .ok_or_else(|| "This profile's cookies are unavailable.".to_owned())
}

thread_local! {
    static DOWNLOADS: RefCell<HashMap<String, DownloadItemCallback>> = RefCell::new(HashMap::new());
}

pub(crate) fn remember_download(id: &str, callback: DownloadItemCallback) {
    DOWNLOADS.with(|map| map.borrow_mut().insert(id.to_owned(), callback));
}

pub(crate) fn forget_download(id: &str) {
    DOWNLOADS.with(|map| map.borrow_mut().remove(id));
}

pub fn control_download_on_ui_thread(id: &str, action: &str) -> bool {
    DOWNLOADS.with(|map| {
        let map = map.borrow();
        let Some(callback) = map.get(id) else {
            return false;
        };
        match action {
            "pause" => callback.pause(),
            "resume" => callback.resume(),
            "cancel" => callback.cancel(),
            _ => return false,
        }
        true
    })
}

#[derive(Debug, Clone, Copy)]
pub enum TabControl {
    /// A factor where 1.0 is the page's own size.
    Zoom(f64),
    Mute(bool),
    Print,
    Focus,
    DevTools(bool),
    ToggleDevTools,
}

pub fn control_on_ui_thread(tab_id: &str, control: TabControl) -> bool {
    let host = LIVE_BROWSERS.with(|map| map.borrow().get(tab_id).and_then(|e| e.browser.host()));
    let Some(host) = host else {
        return false;
    };
    if crate::chrome::owns(tab_id) {
        match control {
            TabControl::DevTools(open) => {
                crate::chrome::toggle_dev_tools(&host, Some(open));
                return true;
            }
            TabControl::ToggleDevTools => {
                crate::chrome::toggle_dev_tools(&host, None);
                return true;
            }
            TabControl::Focus => crate::chrome::focus(tab_id),
            _ => {}
        }
    }
    match control {
        // Chromium's zoom levels are powers of 1.2.
        TabControl::Zoom(factor) => {
            host.set_zoom_level(factor.clamp(0.25, 5.0).ln() / 1.2_f64.ln())
        }
        TabControl::Mute(muted) => host.set_audio_muted(i32::from(muted)),
        TabControl::Print => host.print(),
        TabControl::Focus => host.set_focus(1),
        TabControl::DevTools(true) => {
            let window = WindowInfo {
                runtime_style: RuntimeStyle::ALLOY,
                ..Default::default()
            };
            host.show_dev_tools(Some(&window), None, Some(&BrowserSettings::default()), None);
        }
        TabControl::DevTools(false) => host.close_dev_tools(),
        TabControl::ToggleDevTools => {
            if host.has_dev_tools() != 0 {
                host.close_dev_tools();
            } else {
                let window = WindowInfo {
                    runtime_style: RuntimeStyle::ALLOY,
                    ..Default::default()
                };
                host.show_dev_tools(Some(&window), None, Some(&BrowserSettings::default()), None);
            }
        }
    }
    true
}

pub(crate) fn host_of_tab(tab_id: &str) -> Option<BrowserHost> {
    LIVE_BROWSERS.with(|map| map.borrow().get(tab_id).and_then(|e| e.browser.host()))
}

pub(crate) fn context_of_tab(tab_id: &str) -> Option<RequestContext> {
    host_of_tab(tab_id)?.request_context()
}

/// Saves an address to the downloads folder, signed in as the tab is.
pub fn download_on_ui_thread(tab_id: &str, url: &str) -> bool {
    let Some(host) = host_of_tab(tab_id) else {
        return false;
    };
    host.start_download(Some(&CefString::from(url)));
    true
}

/// Private tabs share one profile in memory. It goes with the last of them.
pub(crate) fn forget_private_tabs(manager: &CefBrowserManager, profile: &str) {
    let short_lived = profile.starts_with(crate::profile::PRIVATE_TABS)
        || profile.starts_with(crate::profile::OPEN_WEB_PREFIX)
        || profile.starts_with(crate::profile::AGENT_CHAT_PREFIX);
    if !short_lived
        || manager
            .tabs
            .list()
            .iter()
            .any(|tab| tab.profile_id == profile)
    {
        return;
    }
    crate::chrome::forget_profile(profile);
    let _context = CONTEXTS.with(|map| map.borrow_mut().remove(profile));
}

/// Chromium's own number for a tab. It counts up as tabs are made.
/// The native views of pages embedded in Misty's window, which are not windows of their own.
#[cfg(target_os = "macos")]
pub(crate) fn embedded_views_on_ui_thread() -> Vec<*mut std::ffi::c_void> {
    LIVE_BROWSERS.with(|map| {
        map.borrow()
            .iter()
            .filter(|(id, _)| !crate::chrome::owns(id))
            .filter_map(|(_, entry)| entry.browser.host())
            .map(|host| host.window_handle())
            .filter(|handle| !handle.is_null())
            .collect()
    })
}

pub fn identifier_on_ui_thread(tab_id: &str) -> Option<i32> {
    LIVE_BROWSERS.with(|map| {
        map.borrow()
            .get(tab_id)
            .map(|entry| entry.browser.identifier())
    })
}

/// An extension's popup. It is always drawn over the page it was opened from.
pub const POPUP: &str = "extension-popup-";

/// Place every shown page of one window above or below Misty's own view.
pub fn stack_on_ui_thread(renderer: usize, below: bool) {
    crate::chrome::stack(renderer, below);
    #[cfg(target_os = "macos")]
    LIVE_BROWSERS.with(|map| {
        let map = map.borrow();
        let (popups, pages): (Vec<_>, Vec<_>) =
            map.iter().partition(|(id, _)| id.starts_with(POPUP));
        // Each one lands next to Misty's view, so above it the last placed is on top, and below
        // it the first.
        let order = if below {
            popups.into_iter().chain(pages)
        } else {
            pages.into_iter().chain(popups)
        };
        for (_, entry) in order {
            if !entry.visible {
                continue;
            }
            // Stacked above, as windows.
            if let Some(host) = entry
                .browser
                .host()
                .filter(|host| host.runtime_style() != RuntimeStyle::CHROME)
            {
                crate::macos_app::stack_child_ns_view(
                    host.window_handle(),
                    renderer as *mut std::ffi::c_void,
                    below,
                );
            }
        }
    });
}

pub fn round_corners_on_ui_thread(tab_id: &str, radii: [f64; 4]) {
    if crate::chrome::owns(tab_id) {
        LIVE_BROWSERS.with(|map| {
            if let Some(entry) = map.borrow_mut().get_mut(tab_id) {
                entry.corners = radii;
            }
        });
        PENDING.with(|map| {
            if let Some(entry) = map.borrow_mut().get_mut(tab_id) {
                entry.corners = radii;
            }
        });
        crate::chrome::round(tab_id, radii);
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let applied = LIVE_BROWSERS.with(|map| {
            if let Some(host) = map
                .borrow()
                .get(tab_id)
                .and_then(|entry| entry.browser.host())
            {
                crate::macos_app::round_child_ns_view(host.window_handle(), radii);
                true
            } else {
                false
            }
        });
        if !applied {
            PENDING.with(|map| {
                if let Some(entry) = map.borrow_mut().get_mut(tab_id) {
                    entry.corners = radii;
                }
            });
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (tab_id, radii);
}

/// Called by `MistyLifeSpanHandler::on_after_created` on the CEF UI thread once
/// Chromium finishes creating the native child browser view.
pub(crate) fn on_browser_created(
    tab_id: String,
    browser: Browser,
    manager: Arc<CefBrowserManager>,
) {
    let pending = PENDING.with(|map| map.borrow_mut().remove(&tab_id));
    if pending.as_ref().is_none_or(|entry| entry.closing) && crate::chrome::owns(&tab_id) {
        crate::chrome::close(&tab_id);
        return;
    }
    let Some(PendingBrowser {
        parent,
        bounds,
        visible,
        corners,
        script: start_script,
        navigate,
        closing: false,
    }) = pending
    else {
        if let Some(host) = browser.host() {
            host.close_browser(1);
        }
        return;
    };

    let pending_cdp = Arc::new(PendingCdpCalls::default());
    let mut observer = MistyDevToolsObserver::new(tab_id.clone(), pending_cdp.clone());
    let cdp_reg = browser
        .host()
        .and_then(|host| host.add_dev_tools_message_observer(Some(&mut observer)));

    if let Some(host) = browser.host().filter(|_| !crate::chrome::owns(&tab_id)) {
        let handle = host.window_handle();
        #[cfg(target_os = "macos")]
        {
            crate::macos_app::position_child_ns_view(handle, bounds, visible);
            crate::macos_app::round_child_ns_view(handle, corners);
        }
        #[cfg(not(target_os = "macos"))]
        crate::platform_views::position_child_view(handle, bounds, visible);
        host.was_hidden(i32::from(!visible));
    }

    let identifier = browser.identifier();
    let agent = manager
        .tabs
        .get(&tab_id)
        .is_some_and(|tab| tab.is_agent_tab);
    LIVE_BROWSERS.with(|map| {
        map.borrow_mut().insert(
            tab_id.clone(),
            LiveBrowserEntry {
                parent,
                browser,
                bounds,
                visible,
                corners,
                pending_cdp,
                frame_sessions: Vec::new(),
                _cdp_reg: cdp_reg,
            },
        );
    });

    if agent || start_script.is_some() {
        let empty = serde_json::json!({});
        let _ = send_cdp_on_ui_thread(&tab_id, None, "Page.enable", &empty);
    }
    if !agent && !tab_id.starts_with(POPUP) && start_script.is_some() {
        let empty = serde_json::json!({});
        let _ = send_cdp_on_ui_thread(&tab_id, None, "Runtime.enable", &empty);
        let _ = send_cdp_on_ui_thread(
            &tab_id,
            None,
            "Runtime.addBinding",
            &serde_json::json!({ "name": "__mistyWebStoreAction" }),
        );
    }
    if let Some(source) = start_script {
        let source = source.replace("__MISTY_TAB_IDENTIFIER__", &identifier.to_string());
        let _ = send_cdp_on_ui_thread(
            &tab_id,
            None,
            "Page.addScriptToEvaluateOnNewDocument",
            &serde_json::json!({ "source": source, "runImmediately": true }),
        );
    }
    if !tab_id.starts_with(POPUP) {
        watch_media(&tab_id);
    }
    if agent {
        watch_frames(&tab_id, None);
    }

    if let Some(url) = navigate {
        navigate_on_ui_thread(&tab_id, &url);
    }
    if let Some(snap) = manager.tabs.get(&tab_id) {
        manager.emit(crate::BrowserEngineEvent::CdpReady {
            tab_id,
            target_id: snap.target_id,
        });
    }
}

type Placement = (TabBounds, bool, [f64; 4]);

/// Where a page that is still opening belongs. `None` once it was closed.
pub(crate) fn pending_placement(tab_id: &str) -> Option<Placement> {
    PENDING.with(|map| {
        map.borrow()
            .get(tab_id)
            .filter(|entry| !entry.closing)
            .map(|entry| (entry.bounds, entry.visible, entry.corners))
    })
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn placement(tab_id: &str) -> Option<Placement> {
    pending_placement(tab_id).or_else(|| {
        LIVE_BROWSERS.with(|map| {
            map.borrow()
                .get(tab_id)
                .map(|entry| (entry.bounds, entry.visible, entry.corners))
        })
    })
}

/// Called by `MistyLifeSpanHandler::on_before_close`.
pub(crate) fn on_browser_closed(tab_id: &str) {
    // Drop CEF handles outside the registry borrow. CEF may re-enter us.
    let _entry = LIVE_BROWSERS.with(|map| map.borrow_mut().remove(tab_id));
    PENDING.with(|map| map.borrow_mut().remove(tab_id));
    drop_dialog(tab_id);
}

/// Create a live CEF Chrome-runtime child browser attached to `parent_handle`
/// (`NSView*` on macOS, `HWND` on Windows) on the main UI thread.
pub fn create_child_browser_on_ui_thread(
    manager: Arc<CefBrowserManager>,
    parent_handle: cef::sys::cef_window_handle_t,
    spec: TabCreateSpec,
    downloads_dir: PathBuf,
) -> Result<bool, String> {
    // Never start Chromium from here: this runs inside the app's event loop.
    if !manager.is_initialized() {
        return Ok(false);
    }

    let profile = manager.profiles.ensure_profile(
        &spec.profile_id,
        None,
        crate::profile::in_memory(&spec.profile_id),
    )?;
    if has_live_browser(&spec.id) || PENDING.with(|map| map.borrow().contains_key(&spec.id)) {
        return Err("This browser tab is already open.".to_owned());
    }
    manager.tabs.register(spec.clone())?;
    PENDING.with(|map| {
        map.borrow_mut().insert(
            spec.id.clone(),
            PendingBrowser {
                #[cfg(not(windows))]
                parent: parent_handle as usize,
                #[cfg(windows)]
                parent: parent_handle.0 as usize,
                bounds: spec.bounds,
                visible: !spec.headless,
                script: (!spec.start_script.is_empty()).then(|| spec.start_script.clone()),
                ..Default::default()
            },
        );
    });

    if crate::chrome::takes(&spec) {
        let tab_id = spec.id.clone();
        return crate::chrome::open(manager.clone(), parent_handle, spec, downloads_dir)
            .map(|()| true)
            .inspect_err(|_| {
                PENDING.with(|map| map.borrow_mut().remove(&tab_id));
                manager.tabs.close(&tab_id);
            });
    }

    let Some(mut request_context) = context_of(&manager, &profile) else {
        PENDING.with(|map| map.borrow_mut().remove(&spec.id));
        manager.tabs.close(&spec.id);
        return Err("Could not create the browser profile.".to_owned());
    };

    #[cfg(target_os = "macos")]
    let rect = crate::macos_app::cef_rect_for_parent_ns_view(parent_handle, spec.bounds);
    #[cfg(not(target_os = "macos"))]
    let rect = cef::Rect {
        x: spec.bounds.x.round() as i32,
        y: spec.bounds.y.round() as i32,
        width: spec.bounds.width.max(1.0).round() as i32,
        height: spec.bounds.height.max(1.0).round() as i32,
    };

    let window_info = WindowInfo {
        runtime_style: RuntimeStyle::ALLOY,
        ..Default::default()
    }
    .set_as_child(parent_handle, &rect);

    let mut client = MistyClient::new(
        spec.id.clone(),
        spec.is_agent_tab,
        downloads_dir,
        manager.clone(),
    );
    let url = CefString::from(spec.url.as_str());
    let settings = BrowserSettings::default();

    let ok = browser_host_create_browser(
        Some(&window_info),
        Some(&mut client),
        Some(&url),
        Some(&settings),
        None,
        Some(&mut request_context),
    );

    if ok != 1 {
        PENDING.with(|map| map.borrow_mut().remove(&spec.id));
        manager.tabs.close(&spec.id);
        return Err(format!(
            "cef::browser_host_create_browser failed for tab `{}`",
            spec.id
        ));
    }
    Ok(true)
}

pub fn has_live_browser(tab_id: &str) -> bool {
    LIVE_BROWSERS.with(|map| map.borrow().contains_key(tab_id))
}

pub fn reconcile_bounds_on_ui_thread(tab_id: &str, bounds: TabBounds, visible: bool) -> bool {
    let mut leaving = Vec::new();
    let placed = reconcile(tab_id, bounds, visible, &mut leaving);
    // The new page is up before the old one goes, so nothing shows between them.
    let leaving = if visible {
        crate::chrome::hand_over(tab_id, leaving)
    } else {
        leaving
    };
    for id in leaving {
        hide_on_ui_thread(&id);
    }
    placed
}

fn reconcile(tab_id: &str, bounds: TabBounds, visible: bool, leaving: &mut Vec<String>) -> bool {
    // A window has one selected personal Browser tab. Agent panes, extension
    // popups and other windows have their own independent placements.
    if visible && tab_id.starts_with("page-") {
        let parent = PENDING
            .with(|map| {
                map.borrow()
                    .get(tab_id)
                    .filter(|e| !e.closing)
                    .map(|e| e.parent)
            })
            .or_else(|| LIVE_BROWSERS.with(|map| map.borrow().get(tab_id).map(|e| e.parent)));
        let Some(parent) = parent else { return false };
        let other =
            |id: &str, window: usize| window == parent && id != tab_id && id.starts_with("page-");
        PENDING.with(|map| {
            for (id, entry) in map.borrow_mut().iter_mut() {
                if other(id, entry.parent) {
                    entry.visible = false;
                }
            }
        });
        *leaving = LIVE_BROWSERS.with(|map| {
            map.borrow()
                .iter()
                .filter(|(id, entry)| entry.visible && other(id, entry.parent))
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>()
        });
    }
    if PENDING.with(|map| {
        let mut map = map.borrow_mut();
        let Some(entry) = map.get_mut(tab_id) else {
            return false;
        };
        if entry.closing {
            return false;
        }
        entry.bounds = bounds;
        entry.visible = visible;
        true
    }) {
        crate::chrome::place(tab_id, bounds, visible);
        return true;
    }
    let browser = LIVE_BROWSERS.with(|map| {
        let mut map = map.borrow_mut();
        let entry = map.get_mut(tab_id)?;
        entry.bounds = bounds;
        entry.visible = visible;
        Some(entry.browser.clone())
    });
    let Some(host) = browser.and_then(|b| b.host()) else {
        return false;
    };
    if crate::chrome::owns(tab_id) {
        crate::chrome::place(tab_id, bounds, visible);
        return true;
    }
    #[cfg(target_os = "macos")]
    crate::macos_app::position_child_ns_view(host.window_handle(), bounds, visible);
    #[cfg(not(target_os = "macos"))]
    crate::platform_views::position_child_view(host.window_handle(), bounds, visible);
    host.was_hidden(i32::from(!visible));
    host.was_resized();
    true
}

pub fn hide_on_ui_thread(tab_id: &str) -> bool {
    let bounds = PENDING
        .with(|map| map.borrow().get(tab_id).map(|e| e.bounds))
        .or_else(|| LIVE_BROWSERS.with(|map| map.borrow().get(tab_id).map(|e| e.bounds)));
    bounds.is_some_and(|bounds| reconcile_bounds_on_ui_thread(tab_id, bounds, false))
}

pub fn navigate_on_ui_thread(tab_id: &str, url: &str) -> bool {
    let browser = LIVE_BROWSERS.with(|map| map.borrow().get(tab_id).map(|e| e.browser.clone()));
    if let Some(frame) = browser.and_then(|b| b.main_frame()) {
        frame.load_url(Some(&CefString::from(url)));
        return true;
    }
    PENDING.with(|map| {
        let mut map = map.borrow_mut();
        let Some(entry) = map.get_mut(tab_id) else {
            return false;
        };
        if entry.closing {
            return false;
        }
        entry.navigate = Some(url.to_owned());
        true
    })
}

pub fn go_back_on_ui_thread(tab_id: &str) -> bool {
    LIVE_BROWSERS.with(|map| {
        map.borrow()
            .get(tab_id)
            .map(|e| {
                e.browser.go_back();
                true
            })
            .unwrap_or(false)
    })
}

pub fn go_forward_on_ui_thread(tab_id: &str) -> bool {
    LIVE_BROWSERS.with(|map| {
        map.borrow()
            .get(tab_id)
            .map(|e| {
                e.browser.go_forward();
                true
            })
            .unwrap_or(false)
    })
}

pub fn reload_on_ui_thread(tab_id: &str, ignore_cache: bool) -> bool {
    LIVE_BROWSERS.with(|map| {
        map.borrow()
            .get(tab_id)
            .map(|e| {
                if ignore_cache {
                    e.browser.reload_ignore_cache();
                } else {
                    e.browser.reload();
                }
                true
            })
            .unwrap_or(false)
    })
}

pub fn stop_on_ui_thread(tab_id: &str) -> bool {
    LIVE_BROWSERS.with(|map| {
        map.borrow()
            .get(tab_id)
            .map(|e| {
                e.browser.stop_load();
                true
            })
            .unwrap_or(false)
    })
}

pub fn find_on_ui_thread(
    tab_id: &str,
    query: &str,
    forward: bool,
    find_next: bool,
    stop: bool,
) -> bool {
    LIVE_BROWSERS.with(|map| {
        let map = map.borrow();
        let Some(entry) = map.get(tab_id) else {
            return false;
        };
        let Some(host) = entry.browser.host() else {
            return false;
        };
        if stop {
            host.stop_finding(1);
        } else {
            let text = CefString::from(query);
            host.find(
                Some(&text),
                if forward { 1 } else { 0 },
                0,
                if find_next { 1 } else { 0 },
            );
        }
        true
    })
}

pub fn close_on_ui_thread(tab_id: &str) -> bool {
    if PENDING.with(|map| {
        let mut map = map.borrow_mut();
        let Some(entry) = map.get_mut(tab_id) else {
            return false;
        };
        entry.closing = true;
        entry.visible = false;
        true
    }) {
        return true;
    }
    let browser = LIVE_BROWSERS.with(|map| map.borrow().get(tab_id).map(|e| e.browser.clone()));
    let Some(host) = browser.and_then(|b| b.host()) else {
        return false;
    };
    if crate::chrome::owns(tab_id) {
        crate::chrome::close(tab_id);
        return true;
    }
    hide_on_ui_thread(tab_id);
    host.close_browser(1);
    true
}

/// Push Misty's installed/adding extension IDs into a Chrome Web Store page so its
/// in-page button immediately reflects "Add to Misty" / "Adding to Misty..." / "Remove from Misty".
pub fn sync_webstore_state_on_ui_thread(
    tab_id: &str,
    installed: &[String],
    adding: Option<&str>,
) -> bool {
    let payload = serde_json::json!({
        "installed": installed,
        "adding": adding.unwrap_or(""),
    });
    let expr =
        format!("globalThis.__mistySyncWebStore && globalThis.__mistySyncWebStore({payload})");
    send_cdp_on_ui_thread(
        tab_id,
        None,
        "Runtime.evaluate",
        &serde_json::json!({ "expression": expr }),
    )
    .is_some()
}

/// Send an in-process CDP JSON message directly to a live CEF tab on the UI thread.
pub fn send_cdp_on_ui_thread(
    tab_id: &str,
    session: Option<&str>,
    method: &str,
    params: &serde_json::Value,
) -> Option<tokio::sync::oneshot::Receiver<Result<serde_json::Value, String>>> {
    LIVE_BROWSERS.with(|map| {
        let map = map.borrow();
        let entry = map.get(tab_id)?;
        let host = entry.browser.host()?;
        let id = crate::tauri_runtime::allocate_devtools_message_id().ok()?;
        let rx = entry.pending_cdp.register(id);
        let mut payload = serde_json::json!({
            "id": id,
            "method": method,
            "params": params,
        });
        if let Some(session) = session {
            payload["sessionId"] = session.into();
        }
        let bytes = serde_json::to_vec(&payload).ok()?;
        let sent = host.send_dev_tools_message(Some(&bytes));
        if sent == 0 {
            entry
                .pending_cdp
                .resolve(id, Err("CEF send_dev_tools_message returned 0".to_owned()));
        }
        Some(rx)
    })
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    #[test]
    fn pending_tabs_honor_the_last_selection_and_close() {
        PENDING.with(|map| {
            for (id, parent) in [("page-a", 1), ("page-b", 1), ("agent-a", 1), ("page-c", 2)] {
                map.borrow_mut().insert(
                    id.into(),
                    PendingBrowser {
                        parent,
                        visible: true,
                        ..Default::default()
                    },
                );
            }
        });
        assert!(reconcile_bounds_on_ui_thread(
            "page-b",
            TabBounds::default(),
            true
        ));
        assert!(navigate_on_ui_thread("page-b", "https://example.org/"));
        assert!(navigate_on_ui_thread("page-b", "https://example.com/"));
        assert!(close_on_ui_thread("page-a"));
        assert!(!reconcile_bounds_on_ui_thread(
            "page-a",
            TabBounds::default(),
            true
        ));
        PENDING.with(|map| {
            let tabs = map.take();
            assert!(!tabs["page-a"].visible);
            assert!(tabs["page-a"].closing);
            assert!(tabs["page-b"].visible);
            assert_eq!(
                tabs["page-b"].navigate.as_deref(),
                Some("https://example.com/")
            );
            assert!(tabs["agent-a"].visible);
            assert!(tabs["page-c"].visible);
        });
    }
}
