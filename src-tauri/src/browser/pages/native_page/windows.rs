


use tauri::Webview;
















pub(super) fn set_zoom(view: &Webview, zoom: f64) -> Result<(), String> {
    view.with_webview(move |platform| {
        // SAFETY: the live controller, on its UI thread.
        let _ = unsafe { platform.controller().SetZoomFactor(zoom) };
    })
    .map_err(|error| error.to_string())
}
