//! What a site may use, what it has stored, and saving its page as a PDF. Chromium keeps every
//! answer in the profile; Misty only asks the person. Everything here runs on Chromium's UI
//! thread, and a held callback is always taken out of `ASKS` before it is answered.

use crate::downloads::{DownloadManager, DownloadRecord, DownloadState};
use crate::{BrowserEngineEvent, CefBrowserManager};
use cef::rc::Rc;
use cef::*;
use chrono::Utc;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const MICROPHONE: u32 = 1 << 0;
const CAMERA: u32 = 1 << 1;
const SCREEN: u32 = (1 << 2) | (1 << 3);

/// Requests Misty can name to the person. Chromium ignores the rest.
const PROMPTS: [(u32, &str); 8] = [
    (1 << 2, "camera"),
    (1 << 4, "clipboard"),
    (1 << 8, "location"),
    (1 << 12, "microphone"),
    (1 << 13, "midi"),
    (1 << 14, "downloads"),
    (1 << 15, "notifications"),
    (1 << 20, "storage"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Allow,
    Block,
    /// Closed without choosing, so the site may ask again.
    Dismiss,
}

enum Held {
    Media {
        callback: MediaAccessCallback,
        wanted: u32,
        origin: String,
        context: Option<RequestContext>,
    },
    Prompt(PermissionPromptCallback),
}

thread_local! {
    static ASKS: RefCell<HashMap<String, (String, Held)>> = RefCell::new(HashMap::new());
}

fn hold(
    manager: &CefBrowserManager,
    tab_id: &str,
    ask_id: String,
    origin: String,
    wants: Vec<String>,
    held: Held,
) {
    ASKS.with(|asks| {
        asks.borrow_mut()
            .insert(ask_id.clone(), (tab_id.to_owned(), held))
    });
    manager.emit(BrowserEngineEvent::PermissionAsked {
        tab_id: tab_id.to_owned(),
        ask_id,
        origin,
        wants,
    });
}

fn settle(held: Held, answer: Answer) {
    match held {
        Held::Prompt(callback) => callback.cont(match answer {
            Answer::Allow => PermissionRequestResult::ACCEPT,
            Answer::Block => PermissionRequestResult::DENY,
            Answer::Dismiss => PermissionRequestResult::DISMISS,
        }),
        Held::Media {
            callback,
            wanted,
            origin,
            context,
        } => {
            let remembered = match answer {
                Answer::Allow => Some(ContentSettingValues::ALLOW),
                Answer::Block => Some(ContentSettingValues::BLOCK),
                Answer::Dismiss => None,
            };
            if let Some((context, value)) = context.zip(remembered) {
                let site = CefString::from(origin.as_str());
                for (bit, name) in [(MICROPHONE, "microphone"), (CAMERA, "camera")] {
                    if let Some(kind) = setting(name).filter(|_| wanted & bit != 0) {
                        context.set_content_setting(Some(&site), Some(&site), kind, value.clone());
                    }
                }
            }
            if answer == Answer::Allow {
                callback.cont(wanted);
            } else {
                callback.cancel();
            }
        }
    }
}

pub fn answer_on_ui_thread(ask_id: &str, answer: Answer) -> bool {
    let Some((_, held)) = ASKS.with(|asks| asks.borrow_mut().remove(ask_id)) else {
        return false;
    };
    settle(held, answer);
    true
}

/// The page went elsewhere or closed, so what it asked for no longer matters.
pub(crate) fn drop_asks(manager: &CefBrowserManager, tab_id: &str) {
    let dropped: Vec<_> = ASKS.with(|asks| {
        let mut asks = asks.borrow_mut();
        let ids: Vec<String> = asks
            .iter()
            .filter(|(_, (tab, _))| tab == tab_id)
            .map(|(id, _)| id.clone())
            .collect();
        ids.into_iter()
            .filter_map(|id| asks.remove(&id).map(|(_, held)| (id, held)))
            .collect()
    });
    for (ask_id, held) in dropped {
        settle(held, Answer::Dismiss);
        manager.emit(BrowserEngineEvent::PermissionEnded { ask_id });
    }
}

wrap_permission_handler! {
    pub struct MistyPermissionHandler {
        tab_id: String,
        manager: Arc<CefBrowserManager>,
    }

    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(origin), Some(callback)) = (requesting_origin, callback) else {
                return 0;
            };
            // Chrome's own picker lets the person choose a tab, a window or a screen.
            #[cfg(target_os = "macos")]
            if requested_permissions & SCREEN != 0 && crate::chrome::owns(&self.tab_id) {
                return 0;
            }
            let context = browser
                .and_then(|browser| browser.host())
                .and_then(|host| host.request_context());
            let known = |name: &str| {
                context
                    .as_ref()
                    .zip(setting(name))
                    .map(|(context, kind)| context.content_setting(Some(origin), Some(origin), kind))
            };
            let devices: Vec<&str> = [(MICROPHONE, "microphone"), (CAMERA, "camera")]
                .into_iter()
                .filter(|(bit, _)| requested_permissions & bit != 0)
                .map(|(_, name)| name)
                .collect();
            if devices
                .iter()
                .any(|name| known(name) == Some(ContentSettingValues::BLOCK))
            {
                callback.cancel();
                return 1;
            }
            let screen = requested_permissions & SCREEN != 0;
            if !screen
                && !devices.is_empty()
                && devices
                    .iter()
                    .all(|name| known(name) == Some(ContentSettingValues::ALLOW))
            {
                callback.cont(requested_permissions);
                return 1;
            }
            let wants: Vec<String> = devices
                .into_iter()
                .chain(screen.then_some("screen"))
                .map(str::to_owned)
                .collect();
            if wants.is_empty() {
                return 0;
            }
            hold(
                &self.manager,
                &self.tab_id,
                format!("media-{}", uuid::Uuid::new_v4()),
                origin.to_string(),
                wants,
                Held::Media {
                    callback: callback.clone(),
                    wanted: requested_permissions,
                    origin: origin.to_string(),
                    context,
                },
            );
            1
        }

        fn on_show_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(origin), Some(callback)) = (requesting_origin, callback) else {
                return 0;
            };
            let named = PROMPTS.iter().fold(0, |all, (bit, _)| all | bit);
            if requested_permissions == 0 || requested_permissions & !named != 0 {
                return 0;
            }
            let wants = PROMPTS
                .iter()
                .filter(|(bit, _)| requested_permissions & bit != 0)
                .map(|(_, name)| (*name).to_owned())
                .collect();
            hold(
                &self.manager,
                &self.tab_id,
                prompt_name(&self.tab_id, prompt_id),
                origin.to_string(),
                wants,
                Held::Prompt(callback.clone()),
            );
            1
        }

        fn on_dismiss_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            _result: PermissionRequestResult,
        ) {
            let ask_id = prompt_name(&self.tab_id, prompt_id);
            let held = ASKS.with(|asks| asks.borrow_mut().remove(&ask_id));
            if held.is_some() {
                self.manager.emit(BrowserEngineEvent::PermissionEnded { ask_id });
            }
        }
    }
}

fn prompt_name(tab_id: &str, prompt_id: u64) -> String {
    format!("prompt-{tab_id}-{prompt_id}")
}

/// The permissions a person can change for a site.
pub const SITE_SETTINGS: [&str; 4] = ["camera", "microphone", "location", "notifications"];

fn setting(name: &str) -> Option<ContentSettingTypes> {
    Some(match name {
        "camera" => ContentSettingTypes::MEDIASTREAM_CAMERA,
        "microphone" => ContentSettingTypes::MEDIASTREAM_MIC,
        "location" => ContentSettingTypes::GEOLOCATION,
        "notifications" => ContentSettingTypes::NOTIFICATIONS,
        _ => return None,
    })
}

/// Each setting of the site open in a tab: `allow`, `block` or `ask`.
pub fn site_settings_on_ui_thread(
    tab_id: &str,
    origin: &str,
) -> Option<Vec<(&'static str, &'static str)>> {
    let context = crate::live::context_of_tab(tab_id)?;
    let site = CefString::from(origin);
    Some(
        SITE_SETTINGS
            .into_iter()
            .filter_map(|name| {
                let value = context.content_setting(Some(&site), Some(&site), setting(name)?);
                let value = if value == ContentSettingValues::ALLOW {
                    "allow"
                } else if value == ContentSettingValues::BLOCK {
                    "block"
                } else {
                    "ask"
                };
                Some((name, value))
            })
            .collect(),
    )
}

pub fn set_site_setting_on_ui_thread(
    tab_id: &str,
    origin: &str,
    name: &str,
    value: &str,
) -> Result<(), String> {
    let kind = setting(name).ok_or("That isn't a site setting.")?;
    let value = match value {
        "allow" => ContentSettingValues::ALLOW,
        "block" => ContentSettingValues::BLOCK,
        "ask" => ContentSettingValues::DEFAULT,
        _ => return Err("Choose Ask, Allow or Block.".to_owned()),
    };
    let context = crate::live::context_of_tab(tab_id).ok_or("This page is closed.")?;
    let site = CefString::from(origin);
    context.set_content_setting(Some(&site), Some(&site), kind, value);
    Ok(())
}

type Done = Mutex<Option<Box<dyn FnOnce() + Send>>>;

wrap_completion_callback! {
    struct Finished {
        done: Arc<Done>,
    }

    impl CompletionCallback {
        fn on_complete(&self) {
            if let Some(done) = self.done.lock().ok().and_then(|mut done| done.take()) {
                done();
            }
        }
    }
}

/// Empties a profile's cached files.
pub fn clear_cache_on_ui_thread(
    manager: &CefBrowserManager,
    profile_id: &str,
    done: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    let profile =
        manager
            .profiles
            .ensure_profile(profile_id, None, crate::profile::in_memory(profile_id))?;
    let context = crate::live::context_of(manager, &profile)
        .ok_or("This profile's files are unavailable.")?;
    let done: Arc<Done> = Arc::new(Mutex::new(Some(Box::new(done))));
    let mut finished = Finished::new(done);
    context.clear_http_cache(Some(&mut finished));
    Ok(())
}

wrap_pdf_print_callback! {
    struct SavedPdf {
        record: DownloadRecord,
        manager: Arc<CefBrowserManager>,
    }

    impl PdfPrintCallback {
        fn on_pdf_print_finished(
            &self,
            _path: Option<&CefString>,
            ok: ::std::os::raw::c_int,
        ) {
            let mut record = self.record.clone();
            let size = std::fs::metadata(&record.destination_path)
                .map(|file| file.len())
                .unwrap_or_default();
            record.received_bytes = size;
            record.total_bytes = Some(size);
            record.updated_at = Utc::now();
            record.state = if ok != 0 {
                DownloadState::Completed
            } else {
                DownloadState::Interrupted
            };
            record.percent_complete = if ok != 0 { 100 } else { 0 };
            let saved = self.manager.downloads.upsert(record);
            self.manager.emit(BrowserEngineEvent::DownloadUpdated(saved));
        }
    }
}

/// Writes the open page to the downloads folder. It shows up among the downloads when it is done.
pub fn save_pdf_on_ui_thread(
    manager: Arc<CefBrowserManager>,
    tab_id: &str,
    downloads_dir: &Path,
) -> bool {
    let (Some(tab), Some(host)) = (manager.tabs.get(tab_id), crate::live::host_of_tab(tab_id))
    else {
        return false;
    };
    let title = tab.title.replace(['/', '\\'], "-");
    let title: String = title.trim().chars().take(120).collect();
    let name = format!(
        "{}.pdf",
        if title.is_empty() {
            "Page"
        } else {
            title.as_str()
        }
    );
    let _ = std::fs::create_dir_all(downloads_dir);
    let destination: PathBuf = DownloadManager::reserve_path(downloads_dir, &name);
    let path = CefString::from(destination.to_string_lossy().as_ref());
    let now = Utc::now();
    let record = DownloadRecord {
        id: format!("pdf-{}", uuid::Uuid::new_v4()),
        tab_id: tab_id.to_owned(),
        profile_id: tab.profile_id,
        url: tab.url,
        suggested_name: destination
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or(name),
        destination_path: destination,
        mime_type: "application/pdf".to_owned(),
        received_bytes: 0,
        total_bytes: None,
        percent_complete: 0,
        state: DownloadState::InProgress,
        started_at: now,
        updated_at: now,
        task_id: None,
        agent_id: None,
    };
    let settings = PdfPrintSettings {
        print_background: 1,
        ..Default::default()
    };
    let mut callback = SavedPdf::new(record, manager);
    host.print_to_pdf(Some(&path), Some(&settings), Some(&mut callback));
    true
}
