//! What sites may do and keep, where Misty has no Chromium: nothing.

use crate::CefBrowserManager;
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Allow,
    Block,
    /// Closed without choosing, so the site may ask again.
    Dismiss,
}

pub const SITE_SETTINGS: [&str; 4] = ["camera", "microphone", "location", "notifications"];

pub fn answer_on_ui_thread(_ask_id: &str, _answer: Answer) -> bool {
    false
}

pub fn site_settings_on_ui_thread(
    _tab_id: &str,
    _origin: &str,
) -> Option<Vec<(&'static str, &'static str)>> {
    None
}

pub fn set_site_setting_on_ui_thread(
    _tab_id: &str,
    _origin: &str,
    _name: &str,
    _value: &str,
) -> Result<(), String> {
    Err(crate::UNAVAILABLE.to_owned())
}

pub fn clear_cache_on_ui_thread(
    _manager: &CefBrowserManager,
    _profile_id: &str,
    _done: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    Err(crate::UNAVAILABLE.to_owned())
}

pub fn save_pdf_on_ui_thread(
    _manager: Arc<CefBrowserManager>,
    _tab_id: &str,
    _downloads_dir: &Path,
) -> bool {
    false
}
