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
    let Some(webview) = app.get_webview(&webview_label(&request.id)?) else {
        return Ok(false);
    };
    let (position, size) = logical_bounds(request.x, request.y, request.width, request.height);
    let display = match request.presentation {
        Some(settings) => {
            super::presentation::permitted(&app, &webview, &caller, &request.id, settings)?
        }
        None => None,
    };
    let (position, size, zoom) = super::presentation::layout(display, position, size);
    configure_browser_webview(&webview, request.native_live_resize)?;
    set_webview_bounds_if_changed(&app, &webview, position, size)?;
    #[cfg(target_os = "macos")]
    round_macos_webview_corners(&webview, request.corner_radii.unwrap_or_default())?;
    #[cfg(windows)]
    crate::browser::pages::windows::page_frame::set_corners(
        &webview,
        request.corner_radii.unwrap_or_default(),
        request.corner_color.as_deref().and_then(hex_color),
    )?;
    if let (Some(display), Some(zoom)) = (display, zoom) {
        super::presentation::apply(&webview, display, zoom).await?;
    }
    present_macos_webview(&webview)?;
    #[cfg(target_os = "macos")]
    crate::browser::web_api_link::host_messages::replay_page_background(&app, &request.id);
    Ok(true)
}

#[tauri::command]
pub async fn browser_webview_navigate(
    app: AppHandle,
    request: BrowserNavigateRequest,
) -> Result<(), String> {
    let url = external_url(&request.url)?;
    with_webview(&app, &request.id, |webview| {
        webview.navigate(url).map_err(|e| e.to_string())
    })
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
