use crate::browser::*;

mod find;
pub use find::*;
mod navigation;
mod pick;
pub use navigation::*;
pub use pick::*;
mod visibility;
pub use visibility::*;

#[cfg(windows)]
fn hex_color(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |start: usize| u8::from_str_radix(&hex[start..start + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

#[tauri::command]
pub async fn browser_webview_reconcile(
    caller: Webview,
    app: AppHandle,
    request: BrowserWebviewBoundsRequest,
) -> Result<bool, String> {
    let (position, size) = logical_bounds(request.x, request.y, request.width, request.height);
    let bounds = misty_cef::tab::TabBounds {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    crate::browser::cef_bridge::reconcile_tab(
        &app,
        caller.window().label(),
        request.id,
        bounds,
        request.corner_radii.unwrap_or_default(),
    )
    .await
}

#[tauri::command]
pub async fn browser_webview_navigate(
    app: AppHandle,
    request: BrowserNavigateRequest,
) -> Result<(), String> {
    let url = external_url(&request.url)?;
    let ok = crate::browser::cef_bridge::navigate_tab(&app, request.id, url.to_string()).await?;
    if ok {
        Ok(())
    } else {
        Err("Browser tab is not running.".to_owned())
    }
}

pub(in crate::browser) fn with_webview(
    app: &AppHandle,
    id: &str,
    action: impl FnOnce(Webview) -> Result<(), String>,
) -> Result<(), String> {
    let webview = app
        .get_webview(&webview_label(id)?)
        .ok_or_else(|| "Browser tab is not running.".to_owned())?;
    action(webview)
}
