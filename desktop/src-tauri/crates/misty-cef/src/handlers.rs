//! Native CEF C-API handler implementations (`Client`, `DisplayHandler`,
//! `LoadHandler`, `DownloadHandler`, `RequestHandler`,
//! `ResourceRequestHandler`, `LifeSpanHandler`, and `DevToolsMessageObserver`).
//!
//! Connects CEF's live browser callbacks directly into `CefBrowserManager`
//! so navigation, title, downloads, network-layer `SiteBlocks` / SSRF / DNS
//! rebinding / Bot Network Lock enforcement, and in-process CDP messaging work
//! end-to-end.

use crate::bot_network_lock::{
    BotNetworkDecision, BotRequestContext, BotResourceKind, RequestBodyState,
};
use crate::downloads::{DownloadRecord, DownloadState};
pub use crate::handlers_ui::{AgentDialogHandler, ClosingDialogHandler, MistyContextMenuHandler};
use crate::network_guard::{BlockDecision, is_local_server, may_reach_local};
use crate::{BrowserEngineEvent, CefBrowserManager, KeyPress};
use cef::*;
use chrono::Utc;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

/// Pending in-process CDP method calls correlated by integer `message_id`.
#[derive(Default)]
pub struct PendingCdpCalls {
    pending: Mutex<HashMap<i32, oneshot::Sender<Result<serde_json::Value, String>>>>,
}

impl PendingCdpCalls {
    pub fn register(&self, id: i32) -> oneshot::Receiver<Result<serde_json::Value, String>> {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, tx);
        }
        rx
    }

    pub fn resolve(&self, id: i32, result: Result<serde_json::Value, String>) {
        if let Ok(mut map) = self.pending.lock() {
            if let Some(tx) = map.remove(&id) {
                let _ = tx.send(result);
            }
        }
    }
}

/// Chromium counts downloads from one again each time it starts.
fn download_id(id: u32) -> String {
    static RUN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let run = RUN.get_or_init(|| uuid::Uuid::new_v4().simple().to_string());
    format!("cef-dl-{run}-{id}")
}

/// A sign-in window shares its opener's handlers, so check whose browser this is.
fn is_the_tab(tab_id: &str, browser: Option<&mut Browser>) -> bool {
    browser.is_some_and(|browser| {
        crate::live::identifier_on_ui_thread(tab_id) == Some(browser.identifier())
    })
}

/// Maximum POST body bytes inspected for GraphQL query-only verification (512 KiB).
const MAX_INSPECTED_BODY_BYTES: usize = 512 * 1024;

fn extract_request_body(request: &Request) -> RequestBodyState {
    let Some(post_data) = request.post_data() else {
        return RequestBodyState::Empty;
    };
    let mut elements: Vec<Option<PostDataElement>> = Vec::new();
    post_data.elements(Some(&mut elements));
    if elements.is_empty() {
        return RequestBodyState::Empty;
    }
    let mut combined = Vec::new();
    for elem in elements.into_iter().flatten() {
        if elem.get_type() != PostdataelementType::BYTES {
            // File-backed or unknown post-data elements fail closed.
            return RequestBodyState::Unreadable;
        }
        let count = elem.bytes_count();
        if count == 0 {
            continue;
        }
        if combined.len().saturating_add(count) > MAX_INSPECTED_BODY_BYTES {
            return RequestBodyState::Unreadable;
        }
        let mut chunk = vec![0u8; count];
        let copied = elem.bytes(count, chunk.as_mut_ptr());
        if copied != count {
            return RequestBodyState::Unreadable;
        }
        combined.extend_from_slice(&chunk);
    }
    if combined.is_empty() {
        RequestBodyState::Empty
    } else {
        match String::from_utf8(combined) {
            Ok(text) => RequestBodyState::Utf8(text),
            Err(_) => RequestBodyState::Unreadable,
        }
    }
}

pub(crate) fn owner_has(manager: &CefBrowserManager, tab_id: &str) -> bool {
    manager
        .tabs
        .get(tab_id)
        .is_some_and(|tab| tab.human_in_control)
}

fn is_form_submit_transition(tt: TransitionType) -> bool {
    let raw = (*tt.as_ref()) as u32;
    let source = raw & (cef::sys::cef_transition_type_t::TT_SOURCE_MASK as u32);
    source == (cef::sys::cef_transition_type_t::TT_FORM_SUBMIT as u32)
}

fn classify_resource_kind(rt: ResourceType) -> BotResourceKind {
    if rt == ResourceType::MAIN_FRAME {
        BotResourceKind::MainFrame
    } else if rt == ResourceType::SUB_FRAME {
        BotResourceKind::SubFrame
    } else if rt == ResourceType::XHR {
        BotResourceKind::XhrOrFetch
    } else if rt == ResourceType::PING {
        BotResourceKind::PingOrBeacon
    } else {
        BotResourceKind::SubResource
    }
}

wrap_display_handler! {
    pub struct MistyDisplayHandler {
        tab_id: String,
        manager: Arc<CefBrowserManager>,
    }

    impl DisplayHandler {
        fn on_fullscreen_mode_change(
            &self,
            _browser: Option<&mut Browser>,
            fullscreen: ::std::os::raw::c_int,
        ) {
            if fullscreen != 0 {
                crate::chrome::enter_full_screen(&self.tab_id);
            }
        }

        fn on_address_change(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if let Some(frame) = frame {
                if frame.is_main() == 0 {
                    return;
                }
            }
            if let Some(url) = url {
                let url_str = url.to_string();
                let prev_url = self
                    .manager
                    .tabs
                    .get(&self.tab_id)
                    .map(|snap| snap.url)
                    .unwrap_or_default();
                if !prev_url.is_empty() && prev_url != url_str {
                    let _ = self.manager.bot_network_lock.record_auth_check(
                        &self.tab_id,
                        &prev_url,
                        &url_str,
                        None,
                        false,
                    );
                }
                self.manager.bot_network_lock.on_navigation(&self.tab_id, &url_str);
                let history = browser.map(|b| (b.can_go_back() != 0, b.can_go_forward() != 0));
                if let Ok(snap) = self.manager.tabs.set_address(&self.tab_id, url_str.clone(), history) {
                    self.manager.emit(BrowserEngineEvent::PageState {
                        tab_id: self.tab_id.clone(),
                        url: url_str,
                        title: snap.title,
                        loading: snap.loading,
                        can_go_back: snap.can_go_back,
                        can_go_forward: snap.can_go_forward,
                    });
                }
            }
        }

        fn on_favicon_urlchange(
            &self,
            _browser: Option<&mut Browser>,
            icon_urls: Option<&mut CefStringList>,
        ) {
            let urls: Vec<String> = icon_urls
                .map(|urls| std::mem::take(urls).into_iter().collect())
                .unwrap_or_default();
            if !urls.is_empty() {
                self.manager.emit(BrowserEngineEvent::FaviconChanged {
                    tab_id: self.tab_id.clone(),
                    urls,
                });
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(title) = title {
                let title_str = title.to_string();
                if let Some(snap) = self.manager.tabs.get(&self.tab_id) {
                    let _ = self.manager.tabs.set_page_state(
                        &self.tab_id,
                        snap.url,
                        title_str.clone(),
                        snap.loading,
                        snap.can_go_back,
                        snap.can_go_forward,
                    );
                }
                self.manager.emit(BrowserEngineEvent::TitleChanged {
                    tab_id: self.tab_id.clone(),
                    title: title_str,
                });
            }
        }
    }
}

wrap_load_handler! {
    pub struct MistyLoadHandler {
        tab_id: String,
        manager: Arc<CefBrowserManager>,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            if let Some(snap) = self.manager.tabs.get(&self.tab_id) {
                let loading = is_loading != 0;
                let back = can_go_back != 0;
                let forward = can_go_forward != 0;
                let _ = self.manager.tabs.set_page_state(
                    &self.tab_id,
                    snap.url.clone(),
                    snap.title.clone(),
                    loading,
                    back,
                    forward,
                );
                self.manager.emit(BrowserEngineEvent::PageState {
                    tab_id: self.tab_id.clone(),
                    url: snap.url,
                    title: snap.title,
                    loading,
                    can_go_back: back,
                    can_go_forward: forward,
                });
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            let aborted = error_code == Errorcode::from(cef::sys::cef_errorcode_t::ERR_ABORTED);
            if aborted || frame.is_some_and(|frame| frame.is_main() == 0) {
                return;
            }
            let offline = error_code
                == Errorcode::from(cef::sys::cef_errorcode_t::ERR_INTERNET_DISCONNECTED);
            self.manager.emit(BrowserEngineEvent::PageFailed {
                tab_id: self.tab_id.clone(),
                url: failed_url.map(|url| url.to_string()).unwrap_or_default(),
                offline,
                crashed: false,
                message: error_text.map(|text| text.to_string()).unwrap_or_default(),
            });
        }
    }
}

wrap_focus_handler! {
    pub struct MistyFocusHandler {
        tab_id: String,
        manager: Arc<CefBrowserManager>,
    }

    impl FocusHandler {
        fn on_set_focus(
            &self,
            _browser: Option<&mut Browser>,
            source: FocusSource,
        ) -> ::std::os::raw::c_int {
            i32::from(source == FocusSource::NAVIGATION)
        }

        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            self.manager.emit(BrowserEngineEvent::Focused {
                tab_id: self.tab_id.clone(),
            });
        }
    }
}

#[cfg(target_os = "linux")]
type OsKeyEvent<'a> = Option<&'a mut cef::sys::XEvent>;
#[cfg(target_os = "macos")]
type OsKeyEvent<'a> = *mut u8;
#[cfg(windows)]
type OsKeyEvent<'a> = Option<&'a mut cef::sys::MSG>;

wrap_keyboard_handler! {
    pub struct MistyKeyboardHandler {
        tab_id: String,
        manager: Arc<CefBrowserManager>,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: OsKeyEvent<'_>,
            _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(event) = event else { return 0 };
            if event.type_ != KeyEventType::RAWKEYDOWN && event.type_ != KeyEventType::KEYDOWN {
                return 0;
            }
            let held = |flag: u32| event.modifiers & flag != 0;
            i32::from(self.manager.take_key(KeyPress {
                tab_id: self.tab_id.clone(),
                windows_key_code: event.windows_key_code,
                character: char::from_u32(u32::from(event.unmodified_character)),
                shift: held(1 << 1),
                ctrl: held(1 << 2),
                alt: held(1 << 3),
                meta: held(1 << 7),
                repeat: held(1 << 13),
                editable: event.focus_on_editable_field != 0,
            }))
        }
    }
}

wrap_client! {
    pub struct MistyPopupClient {
        tab_id: String,
        manager: Arc<CefBrowserManager>,
    }

    impl Client {
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(MistyRequestHandler::new(
                self.tab_id.clone(),
                false,
                self.manager.clone(),
            ))
        }
    }
}

wrap_download_handler! {
    pub struct MistyDownloadHandler {
        tab_id: String,
        downloads_dir: PathBuf,
        manager: Arc<CefBrowserManager>,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            i32::from(!crate::previews::is(&self.tab_id))
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let name = suggested_name
                .map(|s| s.to_string())
                .unwrap_or_else(|| "download".to_owned());
            let _ = std::fs::create_dir_all(&self.downloads_dir);
            let dest = crate::downloads::DownloadManager::reserve_path(&self.downloads_dir, &name);

            if let Some(item) = download_item {
                let now = Utc::now();
                let id = download_id(item.id());
                let total = item.total_bytes();
                let rec = DownloadRecord {
                    id,
                    tab_id: self.tab_id.clone(),
                    profile_id: self
                        .manager
                        .tabs
                        .get(&self.tab_id)
                        .map(|tab| tab.profile_id)
                        .unwrap_or_default(),
                    url: CefString::from(&item.url()).to_string(),
                    suggested_name: crate::downloads::DownloadManager::sanitize_filename(&name),
                    destination_path: dest.clone(),
                    mime_type: CefString::from(&item.mime_type()).to_string(),
                    received_bytes: item.received_bytes().max(0) as u64,
                    total_bytes: if total > 0 { Some(total as u64) } else { None },
                    percent_complete: item.percent_complete(),
                    state: DownloadState::InProgress,
                    started_at: now,
                    updated_at: now,
                    task_id: None,
                    agent_id: None,
                };
                let saved = self.manager.downloads.upsert(rec);
                self.manager.emit(BrowserEngineEvent::DownloadUpdated(saved));
            }

            if let Some(cb) = callback {
                let dest_str = CefString::from(dest.to_string_lossy().as_ref());
                cb.cont(Some(&dest_str), 0);
            }
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else {
                return;
            };
            let id = download_id(item.id());
            let state = if item.is_complete() != 0 {
                DownloadState::Completed
            } else if item.is_canceled() != 0 {
                DownloadState::Cancelled
            } else if item.is_interrupted() != 0 {
                DownloadState::Interrupted
            } else if item.is_paused() != 0 {
                DownloadState::Paused
            } else {
                DownloadState::InProgress
            };

            match (&state, callback) {
                (DownloadState::InProgress | DownloadState::Paused, Some(callback)) => {
                    crate::live::remember_download(&id, callback.clone());
                }
                _ => crate::live::forget_download(&id),
            }

            let existing = self.manager.downloads.get(&id);
            let now = Utc::now();
            let total = item.total_bytes();
            let record = DownloadRecord {
                id,
                tab_id: self.tab_id.clone(),
                profile_id: existing
                    .as_ref()
                    .map(|e| e.profile_id.clone())
                    .or_else(|| self.manager.tabs.get(&self.tab_id).map(|tab| tab.profile_id))
                    .unwrap_or_default(),
                url: CefString::from(&item.url()).to_string(),
                suggested_name: existing
                    .as_ref()
                    .map(|e| e.suggested_name.clone())
                    .unwrap_or_else(|| "download".to_owned()),
                destination_path: existing
                    .as_ref()
                    .map(|e| e.destination_path.clone())
                    .unwrap_or_else(|| PathBuf::from(CefString::from(&item.full_path()).to_string())),
                mime_type: CefString::from(&item.mime_type()).to_string(),
                received_bytes: item.received_bytes().max(0) as u64,
                total_bytes: if total > 0 { Some(total as u64) } else { None },
                percent_complete: item.percent_complete(),
                state,
                started_at: existing.as_ref().map(|e| e.started_at).unwrap_or(now),
                updated_at: now,
                task_id: existing.as_ref().and_then(|e| e.task_id.clone()),
                agent_id: existing.as_ref().and_then(|e| e.agent_id.clone()),
            };
            let saved = self.manager.downloads.upsert(record);
            self.manager.emit(BrowserEngineEvent::DownloadUpdated(saved));
        }
    }
}

wrap_resource_request_handler! {
    pub struct MistyResourceRequestHandler {
        tab_id: String,
        is_agent_tab: bool,
        is_navigation: bool,
        // The website that asks, or nothing when it is the browser itself, for the person or the agent.
        initiator: String,
        manager: Arc<CefBrowserManager>,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else {
                return if self.is_agent_tab {
                    ReturnValue::CANCEL
                } else {
                    ReturnValue::CONTINUE
                };
            };
            let url = CefString::from(&request.url()).to_string();

            // 1. Live DNS-rebinding & sensitive/SSRF network guard for every agent tab.
            if self.is_agent_tab {
                // Bots stay away from this computer's own servers.
                let is_local = is_local_server(&url)
                    && may_reach_local(&self.initiator, self.is_navigation)
                    && self.manager.bot_network_lock.get_policy(&self.tab_id).is_none();
                if is_local {
                    return ReturnValue::CONTINUE;
                }
                if let BlockDecision::Block { .. } =
                    self.manager.network_guard.check_url_with_dns(&url, true)
                {
                    return ReturnValue::CANCEL;
                }
            } else if let BlockDecision::Block { .. } =
                self.manager.network_guard.check_url(&url, false)
            {
                return ReturnValue::CANCEL;
            }

            // 2. Enforce Bot Network Lock policy (form POST blocks, GET action blocks,
            //    look-only, per-site post-interaction lock, GraphQL query-only verification).
            //    It holds the Bot, not the owner who took the page over.
            if self.is_agent_tab && !owner_has(&self.manager, &self.tab_id) {
                if let Some(policy) = self.manager.bot_network_lock.get_policy(&self.tab_id) {
                    let method = CefString::from(&request.method()).to_string();
                    let rt = request.resource_type();
                    let is_form_submit = is_form_submit_transition(request.transition_type());
                    let is_main_frame = frame
                        .as_ref()
                        .map(|f| f.is_main() != 0)
                        .unwrap_or(rt == ResourceType::MAIN_FRAME);
                    let body = if method.eq_ignore_ascii_case("GET")
                        || method.eq_ignore_ascii_case("HEAD")
                    {
                        RequestBodyState::Empty
                    } else {
                        extract_request_body(request)
                    };
                    let ctx = BotRequestContext {
                        url,
                        method,
                        is_navigation: self.is_navigation,
                        is_main_frame,
                        is_form_submission: is_form_submit,
                        resource_kind: classify_resource_kind(rt),
                        body,
                        initiator_known: true,
                    };
                    if let BotNetworkDecision::Block { .. } =
                        policy.evaluate(&self.manager.network_guard, &ctx)
                    {
                        return ReturnValue::CANCEL;
                    }
                }
            }

            ReturnValue::CONTINUE
        }

        fn on_resource_redirect(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            response: Option<&mut Response>,
            new_url: Option<&mut CefString>,
        ) {
            if !self.is_agent_tab {
                return;
            }
            let original = request
                .map(|r| CefString::from(&r.url()).to_string())
                .unwrap_or_default();
            // A public website can't send an agent's page on to what runs on this computer.
            let new_url = match new_url {
                Some(next) if is_local_server(&next.to_string()) && !is_local_server(&original) => {
                    next.try_set("about:blank");
                    return;
                }
                other => other,
            };
            let is_main = frame.as_ref().is_some_and(|f| f.is_main() != 0);
            if !is_main {
                return;
            }
            let redirected = new_url.as_ref().map(|u| u.to_string()).unwrap_or_default();
            let status = response.map(|r| r.status() as u16);
            if !original.is_empty() && !redirected.is_empty() {
                self.manager
                    .bot_network_lock
                    .record_redirect(&self.tab_id, &original, &redirected);
                let _ = self.manager.bot_network_lock.record_auth_check(
                    &self.tab_id,
                    &original,
                    &redirected,
                    status,
                    false,
                );
            }
        }
    }
}

wrap_request_handler! {
    pub struct MistyRequestHandler {
        tab_id: String,
        is_agent_tab: bool,
        manager: Arc<CefBrowserManager>,
    }

    impl RequestHandler {
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: ::std::os::raw::c_int,
            _is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let (url, method, is_form_submit) = match request {
                Some(req) => {
                    let url = CefString::from(&req.url()).to_string();
                    let method = CefString::from(&req.method()).to_string();
                    let is_form = is_form_submit_transition(req.transition_type());
                    (url, method, is_form)
                }
                None => (String::new(), String::new(), false),
            };
            if crate::previews::blocks(&self.tab_id, &url) {
                return 1;
            }
            if self.is_agent_tab && !owner_has(&self.manager, &self.tab_id) {
                if let Some(policy) = self.manager.bot_network_lock.get_policy(&self.tab_id) {
                    let is_main = frame.as_ref().is_some_and(|f| f.is_main() != 0);
                    let ctx = BotRequestContext {
                        url: url.clone(),
                        method,
                        is_navigation: true,
                        is_main_frame: is_main,
                        is_form_submission: is_form_submit,
                        resource_kind: if is_main {
                            BotResourceKind::MainFrame
                        } else {
                            BotResourceKind::SubFrame
                        },
                        body: RequestBodyState::Empty,
                        initiator_known: true,
                    };
                    if let BotNetworkDecision::Block { .. } =
                        policy.evaluate(&self.manager.network_guard, &ctx)
                    {
                        return 1;
                    }
                    if is_main {
                        self.manager.bot_network_lock.on_navigation(&self.tab_id, &url);
                    }
                }
            }
            if frame.is_some_and(|frame| frame.is_main() != 0) && is_the_tab(&self.tab_id, browser) {
                crate::site_data::drop_asks(&self.manager, &self.tab_id);
            }
            0
        }

        fn on_render_process_terminated(
            &self,
            browser: Option<&mut Browser>,
            _status: TerminationStatus,
            _error_code: ::std::os::raw::c_int,
            error_string: Option<&CefString>,
        ) {
            if !is_the_tab(&self.tab_id, browser) {
                return;
            }
            crate::site_data::drop_asks(&self.manager, &self.tab_id);
            if let Some(tab) = self.manager.tabs.get(&self.tab_id) {
                self.manager.emit(BrowserEngineEvent::PageFailed {
                    tab_id: self.tab_id.clone(),
                    url: tab.url,
                    offline: false,
                    crashed: true,
                    message: error_string.map(|text| text.to_string()).unwrap_or_default(),
                });
            }
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            Some(MistyResourceRequestHandler::new(
                self.tab_id.clone(),
                self.is_agent_tab,
                is_navigation != 0,
                request_initiator.map(ToString::to_string).unwrap_or_default(),
                self.manager.clone(),
            ))
        }
    }
}

wrap_life_span_handler! {
    pub struct MistyLifeSpanHandler {
        tab_id: String,
        is_agent_tab: bool,
        manager: Arc<CefBrowserManager>,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if crate::previews::is(&self.tab_id) {
                return 1;
            }
            if !self.is_agent_tab && target_disposition == WindowOpenDisposition::NEW_POPUP {
                if let (Some(window_info), Some(client)) = (window_info, client) {
                    window_info.runtime_style = RuntimeStyle::ALLOY;
                    *client = Some(MistyPopupClient::new(
                        self.tab_id.clone(),
                        self.manager.clone(),
                    ));
                    return 0;
                }
            }
            if let Some(url) = target_url {
                self.manager.emit(BrowserEngineEvent::PopupRequested {
                    source_tab_id: self.tab_id.clone(),
                    target_url: url.to_string(),
                    disposition: format!("{target_disposition:?}"),
                });
            }
            1
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                crate::live::on_browser_created(
                    self.tab_id.clone(),
                    browser.clone(),
                    self.manager.clone(),
                );
            }
        }

        #[cfg(target_os = "macos")]
        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            if let Some(host) = browser.and_then(|browser| browser.host()) {
                crate::macos_app::remove_child_ns_view(host.window_handle());
            }
            1
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            let by_itself =
                crate::chrome::owns(&self.tab_id) && !crate::chrome::closing(&self.tab_id);
            let profile = self.manager.tabs.get(&self.tab_id).map(|tab| tab.profile_id);
            crate::site_data::drop_asks(&self.manager, &self.tab_id);
            self.manager.bot_network_lock.unregister_tab(&self.tab_id);
            crate::live::on_browser_closed(&self.tab_id);
            crate::previews::forget(&self.tab_id);
            self.manager.tabs.close(&self.tab_id);
            if let Some(profile) = profile {
                crate::live::forget_private_tabs(&self.manager, &profile);
            }
            self.manager.emit(BrowserEngineEvent::Closed {
                tab_id: self.tab_id.clone(),
                by_itself,
            });
        }
    }
}

wrap_dev_tools_message_observer! {
    pub struct MistyDevToolsObserver {
        tab_id: String,
        pending: Arc<PendingCdpCalls>,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_message(
            &self,
            _browser: Option<&mut Browser>,
            message: Option<&[u8]>,
        ) -> ::std::os::raw::c_int {
            if let Some(message) = message {
                crate::live::cdp_events::deliver(&self.tab_id, message);
            }
            0
        }

        fn on_dev_tools_event(
            &self,
            _browser: Option<&mut Browser>,
            method: Option<&CefString>,
            params: Option<&[u8]>,
        ) {
            if let Some(method) = method {
                crate::live::note_cdp_event(&self.tab_id, &method.to_string(), params);
            }
        }

        fn on_dev_tools_method_result(
            &self,
            _browser: Option<&mut Browser>,
            message_id: ::std::os::raw::c_int,
            success: ::std::os::raw::c_int,
            result: Option<&[u8]>,
        ) {
            let parsed = result
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            if success != 0 {
                self.pending.resolve(message_id, Ok(parsed));
            } else {
                let msg = parsed
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("CDP method failed")
                    .to_owned();
                self.pending.resolve(message_id, Err(msg));
            }
        }
    }
}

wrap_client! {
    pub struct MistyClient {
        tab_id: String,
        is_agent_tab: bool,
        downloads_dir: PathBuf,
        manager: Arc<CefBrowserManager>,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(MistyDisplayHandler::new(
                self.tab_id.clone(),
                self.manager.clone(),
            ))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(MistyLoadHandler::new(
                self.tab_id.clone(),
                self.manager.clone(),
            ))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(MistyDownloadHandler::new(
                self.tab_id.clone(),
                self.downloads_dir.clone(),
                self.manager.clone(),
            ))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(MistyRequestHandler::new(
                self.tab_id.clone(),
                self.is_agent_tab,
                self.manager.clone(),
            ))
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(MistyFocusHandler::new(
                self.tab_id.clone(),
                self.manager.clone(),
            ))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(MistyKeyboardHandler::new(
                self.tab_id.clone(),
                self.manager.clone(),
            ))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            (!self.is_agent_tab).then(|| {
                MistyContextMenuHandler::new(
                    self.tab_id.clone(),
                    self.is_agent_tab,
                    self.manager.clone(),
                )
            })
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            (!self.is_agent_tab).then(|| {
                crate::site_data::MistyPermissionHandler::new(
                    self.tab_id.clone(),
                    self.manager.clone(),
                )
            })
        }

        fn jsdialog_handler(&self) -> Option<JsdialogHandler> {
            Some(if self.is_agent_tab {
                AgentDialogHandler::new(self.tab_id.clone())
            } else {
                ClosingDialogHandler::new(self.tab_id.clone())
            })
        }

        fn command_handler(&self) -> Option<CommandHandler> {
            (!self.is_agent_tab).then(crate::chrome::Commands::new)
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(MistyLifeSpanHandler::new(
                self.tab_id.clone(),
                self.is_agent_tab,
                self.manager.clone(),
            ))
        }
    }
}
