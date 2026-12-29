use super::*;

#[tauri::command]
pub fn browser_webview_hide(
    app: AppHandle,
    request: BrowserWebviewHideRequest,
) -> Result<(), String> {
    crate::browser::bot_pages::hidden(&request.id);
    crate::browser::cef_bridge::hide_tab(&app, request.id, request.replaced);
    Ok(())
}
