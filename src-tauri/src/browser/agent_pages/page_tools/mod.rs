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
    caller: Webview,
    app: AppHandle,
    request: BrowserWebviewIdRequest,
) -> Result<(), String> {
    let webview = running_webview(&app, &request.id)?;
    if request.id.starts_with("preview-") {
        let owner = caller.label().to_owned();
        if !app_windows::is_person_window(&owner) || webview.window().label() != owner {
            return Err("The local preview is unavailable.".into());
        }
        #[cfg(target_os = "macos")]
        return stop_preview(&webview, owner, request.id).await;
        #[cfg(not(target_os = "macos"))]
        return Err("The local preview is unavailable.".into());
    }
    #[cfg(target_os = "macos")]
    webview
        .with_webview(|platform_webview| unsafe {
            let view: &objc2::runtime::AnyObject = &*platform_webview.inner().cast();
            let _: () = objc2::msg_send![view, stopLoading];
        })
        .map_err(|error| error.to_string())?;
    #[cfg(not(target_os = "macos"))]
    webview
        .eval("window.stop();")
        .map_err(|error| error.to_string())?;
    let _ = webview.eval(browser_status_update_script(&json!({ "loading": false })));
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
