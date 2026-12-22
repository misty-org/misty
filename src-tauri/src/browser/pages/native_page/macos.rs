
use tauri::Webview;



pub(super) fn set_zoom(view: &Webview, zoom: f64) -> Result<(), String> {
    view.with_webview(move |platform| {
        // SAFETY: `inner` is the page's live WKWebView, and this runs on the main thread.
        let view = unsafe { &*platform.inner().cast::<objc2_web_kit::WKWebView>() };
        misty_page_runtime::macos::set_scale(view, zoom);
    })
    .map_err(|error| error.to_string())
}

