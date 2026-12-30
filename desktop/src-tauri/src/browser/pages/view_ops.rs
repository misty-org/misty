use crate::browser::*;

mod find;
pub use find::*;
mod navigation;
pub use navigation::*;
mod page_text;
pub use page_text::*;
mod picker;
pub(in crate::browser) use picker::cancel_picker_tab;
pub use picker::{
    __cmd__browser_picker_cancel, __cmd__browser_picker_pick,
    __tauri_command_name_browser_picker_cancel, __tauri_command_name_browser_picker_pick,
    browser_picker_cancel, browser_picker_pick, PickerPickResponse, PickerRequest,
};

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
    let presentation = request
        .presentation
        .filter(|_| misty_cef::previews::is(&request.id) || request.id.starts_with("page-"));
    let (bounds, scale) = presentation.map_or((bounds, 1.0), |shown| shown.fit(bounds));
    let id = request.id.clone();
    if !crate::browser::bot_pages::may_show(&id, caller.window().label()) {
        return Ok(false);
    }
    let placed = crate::browser::cef_bridge::reconcile_tab(
        &app,
        caller.window().label(),
        request.id,
        bounds,
        request.corner_radii.unwrap_or_default(),
    )
    .await?;
    if let Some(shown) = presentation.filter(|_| placed) {
        app.run_on_main_thread(move || {
            crate::browser::pages::create::show_preview_on_main(&id, shown, scale);
        })
        .map_err(|error| error.to_string())?;
    }
    Ok(placed)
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
