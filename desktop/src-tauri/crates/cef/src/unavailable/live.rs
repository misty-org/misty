//! Pages where Misty has no Chromium. None opens, so every change to one answers that it is closed.

use crate::tab::{TabBounds, TabCreateSpec};
use crate::CefBrowserManager;
use std::path::PathBuf;
use std::sync::Arc;

pub const POPUP: &str = "extension-popup-";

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

type CdpAnswer = tokio::sync::oneshot::Receiver<Result<serde_json::Value, String>>;

pub fn set_media_script(_script: &str) {}

pub fn create_child_browser_on_ui_thread(
    _manager: Arc<CefBrowserManager>,
    _parent_handle: crate::NativeWindowHandle,
    _spec: TabCreateSpec,
    _downloads_dir: PathBuf,
) -> Result<bool, String> {
    Err(crate::UNAVAILABLE.to_owned())
}

pub fn held_dialog_on_ui_thread(_tab_id: &str) -> Option<serde_json::Value> {
    None
}

pub fn answer_dialog_on_ui_thread(
    _tab_id: &str,
    _accept: bool,
    _text: Option<String>,
) -> Option<serde_json::Value> {
    None
}

pub fn frame_sessions_on_ui_thread(_tab_id: &str) -> Vec<String> {
    Vec::new()
}

pub fn identifier_on_ui_thread(_tab_id: &str) -> Option<i32> {
    None
}

pub fn send_cdp_on_ui_thread(
    _tab_id: &str,
    _session: Option<&str>,
    _method: &str,
    _params: &serde_json::Value,
) -> Option<CdpAnswer> {
    None
}

pub fn has_live_browser(_tab_id: &str) -> bool {
    false
}

pub fn control_download_on_ui_thread(_id: &str, _action: &str) -> bool {
    false
}

pub fn control_on_ui_thread(_tab_id: &str, _control: TabControl) -> bool {
    false
}

pub fn download_on_ui_thread(_tab_id: &str, _url: &str) -> bool {
    false
}

pub fn reconcile_bounds_on_ui_thread(_tab_id: &str, _bounds: TabBounds, _visible: bool) -> bool {
    false
}

pub fn hide_on_ui_thread(_tab_id: &str) -> bool {
    false
}

pub fn navigate_on_ui_thread(_tab_id: &str, _url: &str) -> bool {
    false
}

pub fn go_back_on_ui_thread(_tab_id: &str) -> bool {
    false
}

pub fn go_forward_on_ui_thread(_tab_id: &str) -> bool {
    false
}

pub fn reload_on_ui_thread(_tab_id: &str, _ignore_cache: bool) -> bool {
    false
}

pub fn stop_on_ui_thread(_tab_id: &str) -> bool {
    false
}

pub fn find_on_ui_thread(
    _tab_id: &str,
    _query: &str,
    _forward: bool,
    _find_next: bool,
    _stop: bool,
) -> bool {
    false
}

pub fn close_on_ui_thread(_tab_id: &str) -> bool {
    false
}

pub fn sync_webstore_state_on_ui_thread(
    _tab_id: &str,
    _installed: &[String],
    _adding: Option<&str>,
) -> bool {
    false
}
