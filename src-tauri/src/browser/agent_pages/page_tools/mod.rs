use crate::browser::*;
#[cfg(windows)]
use std::sync::Mutex;
#[cfg(windows)]
use std::time::Duration;

fn running_webview(app: &AppHandle, id: &str) -> Result<Webview, String> {
    app.get_webview(&webview_label(id)?)
        .ok_or_else(|| "Browser tab is not running.".to_owned())
}

#[tauri::command]
pub async fn browser_webview_stop(
    _caller: Webview,
    app: AppHandle,
    request: BrowserWebviewIdRequest,
) -> Result<(), String> {
    crate::browser::cef_bridge::stop(&app, request.id);
    Ok(())
}

// Incognito local previews have no page script. Match the live child and
// revalidate its owner and terminal grant on the UI thread, as for Find.
#[cfg(target_os = "macos")]
async fn stop_preview(webview: &Webview, owner: String, id: String) -> Result<(), String> {
    const CLOSED: &str = "The local preview is unavailable.";
    let (send, receive) = tokio::sync::oneshot::channel();
    webview
        .with_webview(move |platform| {
            if objc2_foundation::MainThreadMarker::new().is_none() || send.is_closed() {
                return;
            }
            // SAFETY: Tauri lends the live WKWebView on its owning thread.
            let view: &objc2_web_kit::WKWebView = unsafe { &*platform.inner().cast() };
            if !pages::create::can_find_preview(view, &owner, &id) {
                return;
            }
            // SAFETY: stopLoading is a void method on this WKWebView.
            unsafe {
                let _: () = objc2::msg_send![view, stopLoading];
            }
            let _ = send.send(());
        })
        .map_err(|_| CLOSED)?;
    tokio::time::timeout(Duration::from_secs(5), receive)
        .await
        .map_err(|_| CLOSED)?
        .map_err(|_| CLOSED.to_owned())
}

mod clear_data;
pub use clear_data::*;
