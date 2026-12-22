//! Native CEF C-API handler implementations (`Client`, `DisplayHandler`,
//! `LoadHandler`, `FindHandler`, `DownloadHandler`, `RequestHandler`,
//! `ResourceRequestHandler`, `LifeSpanHandler`, and `DevToolsMessageObserver`).
//!
//! Connects CEF's live browser callbacks directly into `CefBrowserManager`
//! so navigation, title, find, downloads, network-layer `SiteBlocks` / SSRF
//! enforcement, and in-process CDP messaging work end-to-end.

use crate::downloads::{DownloadRecord, DownloadState};
use crate::network_guard::BlockDecision;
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

wrap_display_handler! {
    pub struct MistyDisplayHandler {
        tab_id: String,
        manager: Arc<CefBrowserManager>,
    }

    impl DisplayHandler {
        #[cfg(target_os = "macos")]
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
                // A history.pushState or fragment change need not emit loading events.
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
            // A page that loads must not take the keyboard from what is being typed.
            i32::from(source == FocusSource::NAVIGATION)
        }

        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            self.manager.emit(BrowserEngineEvent::Focused {
                tab_id: self.tab_id.clone(),
            });
        }
    }
}

/// The system event behind a key press, which each platform passes in its own form.
#[cfg(windows)]
type OsKeyEvent<'a> = Option<&'a mut cef::sys::tagMSG>;
#[cfg(not(windows))]
type OsKeyEvent<'a> = *mut u8;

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

wrap_find_handler! {
    pub struct MistyFindHandler {
        tab_id: String,
        manager: Arc<CefBrowserManager>,
    }

    impl FindHandler {
        fn on_find_result(
            &self,
            _browser: Option<&mut Browser>,
            _identifier: ::std::os::raw::c_int,
            count: ::std::os::raw::c_int,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: ::std::os::raw::c_int,
            final_update: ::std::os::raw::c_int,
        ) {
            self.manager.emit(BrowserEngineEvent::FindResult {
                tab_id: self.tab_id.clone(),
                count,
                active_match_ordinal,
                final_update: final_update != 0,
            });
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
        manager: Arc<CefBrowserManager>,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else {
                return ReturnValue::CONTINUE;
            };
            let url = CefString::from(&request.url()).to_string();
            match self.manager.network_guard.check_url(&url, self.is_agent_tab) {
                BlockDecision::Allow => ReturnValue::CONTINUE,
                BlockDecision::Block { reason, .. } => {
                    self.manager.emit(BrowserEngineEvent::BlockedNavigation {
                        tab_id: self.tab_id.clone(),
                        url,
                        reason,
                    });
                    ReturnValue::CANCEL
                }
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
            let url = request
                .map(|request| CefString::from(&request.url()).to_string())
                .unwrap_or_default();
            if crate::previews::blocks(&self.tab_id, &url) {
                return 1;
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
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            Some(MistyResourceRequestHandler::new(
                self.tab_id.clone(),
                self.is_agent_tab,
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
            // A window the page opens on purpose, such as a sign-in, keeps its link to the
            // page so it can report back. Agents never get one.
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
            // Cancel unmanaged native popups so Misty opens them in its own tab strip.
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

        // Alloy's default is performClose: on the top-level NSWindow. Only the
        // embedded child belongs to this tab. Detaching it completes CEF teardown.
        #[cfg(target_os = "macos")]
        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            if let Some(host) = browser.and_then(|browser| browser.host()) {
                crate::macos_app::remove_child_ns_view(host.window_handle());
            }
            1
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            #[cfg(target_os = "macos")]
            let by_itself =
                crate::chrome::owns(&self.tab_id) && !crate::chrome::closing(&self.tab_id);
            #[cfg(not(target_os = "macos"))]
            let by_itself = false;
            let profile = self.manager.tabs.get(&self.tab_id).map(|tab| tab.profile_id);
            crate::site_data::drop_asks(&self.manager, &self.tab_id);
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

wrap_jsdialog_handler! {
    // An agent's page never opens a system dialog. It waits for the agent's answer instead.
    pub struct AgentDialogHandler {
        tab_id: String,
    }

    impl JsdialogHandler {
        fn on_jsdialog(
            &self,
            _browser: Option<&mut Browser>,
            _origin_url: Option<&CefString>,
            dialog_type: JsdialogType,
            message_text: Option<&CefString>,
            default_prompt_text: Option<&CefString>,
            callback: Option<&mut JsdialogCallback>,
            _suppress_message: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let kind = if dialog_type == JsdialogType::CONFIRM {
                "confirm"
            } else if dialog_type == JsdialogType::PROMPT {
                "prompt"
            } else {
                "alert"
            };
            let text = |value: Option<&CefString>| value.map(|v| v.to_string()).unwrap_or_default();
            let Some(callback) = callback else {
                return 0;
            };
            crate::live::hold_dialog(
                &self.tab_id,
                kind,
                text(message_text),
                (kind == "prompt").then(|| text(default_prompt_text)),
                callback.clone(),
            );
            1
        }

        fn on_before_unload_dialog(
            &self,
            _browser: Option<&mut Browser>,
            message_text: Option<&CefString>,
            _is_reload: ::std::os::raw::c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else {
                return 0;
            };
            let message = message_text.map(|v| v.to_string()).unwrap_or_default();
            crate::live::hold_dialog(&self.tab_id, "beforeunload", message, None, callback.clone());
            1
        }

        fn on_reset_dialog_state(&self, _browser: Option<&mut Browser>) {
            crate::live::drop_dialog(&self.tab_id);
        }
    }
}

fn is_chrome(_tab_id: &str) -> bool {
    #[cfg(target_os = "macos")]
    return crate::chrome::owns(_tab_id);
    #[cfg(not(target_os = "macos"))]
    false
}

wrap_jsdialog_handler! {
    // A person's page shows its own dialogs, except that one Misty is closing doesn't argue.
    pub struct ClosingDialogHandler {
        tab_id: String,
    }

    impl JsdialogHandler {
        fn on_before_unload_dialog(
            &self,
            _browser: Option<&mut Browser>,
            _message_text: Option<&CefString>,
            _is_reload: ::std::os::raw::c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> ::std::os::raw::c_int {
            #[cfg(target_os = "macos")]
            if let Some(callback) = callback.filter(|_| crate::chrome::closing(&self.tab_id)) {
                callback.cont(1, None);
                return 1;
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (callback, &self.tab_id);
            0
        }
    }
}

const MENU_ID_INSPECT: i32 = 26501;
const MENU_ID_OPEN_LINK: i32 = 26502;
const MENU_ID_COPY_LINK: i32 = 26503;
const MENU_ID_SAVE_LINK: i32 = 26504;
const MENU_ID_OPEN_IMAGE: i32 = 26505;
const MENU_ID_COPY_IMAGE: i32 = 26506;
const MENU_ID_SAVE_IMAGE: i32 = 26507;
const MENU_ID_SEARCH: i32 = 26508;

/// The links and text under a right-click.
struct Pointed {
    link: String,
    image: String,
    selection: String,
}

impl Pointed {
    fn at(params: Option<&mut ContextMenuParams>) -> Self {
        let Some(params) = params else {
            return Self {
                link: String::new(),
                image: String::new(),
                selection: String::new(),
            };
        };
        let web = |url: String| {
            (url.starts_with("https://") || url.starts_with("http://"))
                .then_some(url)
                .unwrap_or_default()
        };
        let source = CefString::from(&params.source_url()).to_string();
        Self {
            link: web(CefString::from(&params.link_url()).to_string()),
            image: if params.has_image_contents() != 0 {
                web(source)
            } else {
                String::new()
            },
            selection: CefString::from(&params.selection_text())
                .to_string()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

fn add_inspect(model: &MenuModel) {
    model.add_item(MENU_ID_INSPECT, Some(&CefString::from("Inspect")));
}

wrap_context_menu_handler! {
    pub struct MistyContextMenuHandler {
        tab_id: String,
        is_agent_tab: bool,
        manager: Arc<CefBrowserManager>,
    }

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            // Chrome's own menu already has every row a page needs.
            if self.is_agent_tab || is_chrome(&self.tab_id) {
                return;
            }
            let Some(model) = model else {
                return;
            };
            if model.count() > 0 {
                model.add_separator();
            }
            let add = |rows: &[(i32, &str)]| {
                for (id, label) in rows {
                    model.add_item(*id, Some(&CefString::from(*label)));
                }
                model.add_separator();
            };
            let pointed = Pointed::at(params);
            if !pointed.link.is_empty() {
                add(&[
                    (MENU_ID_OPEN_LINK, "Open Link in New Tab"),
                    (MENU_ID_COPY_LINK, "Copy Link"),
                    (MENU_ID_SAVE_LINK, "Download Linked File"),
                ]);
            }
            if !pointed.image.is_empty() {
                add(&[
                    (MENU_ID_OPEN_IMAGE, "Open Image in New Tab"),
                    (MENU_ID_COPY_IMAGE, "Copy Image Address"),
                    (MENU_ID_SAVE_IMAGE, "Save Image"),
                ]);
            }
            if !pointed.selection.is_empty() {
                let mut words: String = pointed.selection.chars().take(30).collect();
                if words.len() < pointed.selection.len() {
                    words.push('…');
                }
                add(&[(MENU_ID_SEARCH, &format!("Search for “{words}”"))]);
            }
            add_inspect(model);
        }

        fn on_context_menu_command(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            command_id: ::std::os::raw::c_int,
            _event_flags: EventFlags,
        ) -> ::std::os::raw::c_int {
            if self.is_agent_tab {
                return 0;
            }
            #[cfg(target_os = "macos")]
            if is_chrome(&self.tab_id) {
                use crate::chrome::MenuRow;
                let Some(row) = crate::chrome::menu_row(command_id) else {
                    return 0;
                };
                let pointed = Pointed::at(params);
                let open = |disposition: &str| BrowserEngineEvent::PopupRequested {
                    source_tab_id: self.tab_id.clone(),
                    target_url: pointed.link.clone(),
                    disposition: disposition.to_owned(),
                };
                self.manager.emit(match row {
                    MenuRow::OpenLink => open("NEW_BACKGROUND_TAB"),
                    MenuRow::OpenLinkPrivately => open("OFF_THE_RECORD"),
                    MenuRow::Search => BrowserEngineEvent::SearchRequested {
                        tab_id: self.tab_id.clone(),
                        text: pointed.selection.chars().take(1000).collect(),
                    },
                });
                return 1;
            }
            let Some(host) = browser.and_then(|b| b.host()) else {
                return 0;
            };
            if (MENU_ID_OPEN_LINK..=MENU_ID_SEARCH).contains(&command_id) {
                let pointed = Pointed::at(params);
                let open = |url: String| BrowserEngineEvent::PopupRequested {
                    source_tab_id: self.tab_id.clone(),
                    target_url: url,
                    disposition: "NEW_BACKGROUND_TAB".to_owned(),
                };
                let save = |url: &str| host.start_download(Some(&CefString::from(url)));
                match command_id {
                    MENU_ID_OPEN_LINK => self.manager.emit(open(pointed.link)),
                    MENU_ID_OPEN_IMAGE => self.manager.emit(open(pointed.image)),
                    MENU_ID_COPY_LINK => self
                        .manager
                        .emit(BrowserEngineEvent::CopyRequested { text: pointed.link }),
                    MENU_ID_COPY_IMAGE => self
                        .manager
                        .emit(BrowserEngineEvent::CopyRequested { text: pointed.image }),
                    MENU_ID_SAVE_LINK => save(&pointed.link),
                    MENU_ID_SAVE_IMAGE => save(&pointed.image),
                    _ => self.manager.emit(BrowserEngineEvent::SearchRequested {
                        tab_id: self.tab_id.clone(),
                        text: pointed.selection.chars().take(1000).collect(),
                    }),
                }
                return 1;
            }
            if command_id != MENU_ID_INSPECT {
                return 0;
            }
            let point = params.map(|p| Point {
                x: p.xcoord(),
                y: p.ycoord(),
            });
            let window = WindowInfo {
                runtime_style: RuntimeStyle::ALLOY,
                ..Default::default()
            };
            host.show_dev_tools(
                Some(&window),
                None,
                Some(&BrowserSettings::default()),
                point.as_ref(),
            );
            1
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

        fn find_handler(&self) -> Option<FindHandler> {
            Some(MistyFindHandler::new(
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

        // An agent's page has none, so Chromium refuses whatever it asks for.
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

        #[cfg(target_os = "macos")]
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
