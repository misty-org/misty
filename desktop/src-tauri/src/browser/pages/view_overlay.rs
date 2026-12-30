use crate::browser::*;

/// Puts a window's pages behind Misty's own view while a menu or dialog is open over them.
#[tauri::command]
pub async fn browser_webviews_set_overlay_active(
    caller: Webview,
    app: AppHandle,
    active: bool,
) -> Result<(), String> {
    remember_main_macos_webview(&app, caller.window().label()).await?;
    if let Ok(mut map) = renderers().lock() {
        map.entry(caller.window().label().to_owned())
            .or_default()
            .overlay = active;
    }
    crate::browser::cef_bridge::set_overlay(&app, caller.window().label()).await
}
