use crate::browser::*;

mod find;
pub use find::*;
mod navigation;
mod pick;
pub use navigation::*;

mod visibility;
pub use visibility::*;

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

