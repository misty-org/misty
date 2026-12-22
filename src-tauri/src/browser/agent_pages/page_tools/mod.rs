use crate::browser::*;
#[cfg(windows)]
use std::sync::Mutex;
#[cfg(windows)]
use std::time::Duration;

#[tauri::command]
pub async fn browser_webview_stop(
    _caller: Webview,
    app: AppHandle,
    request: BrowserWebviewIdRequest,
) -> Result<(), String> {
    crate::browser::cef_bridge::stop(&app, request.id);
    Ok(())
}

mod clear_data;
pub use clear_data::*;
