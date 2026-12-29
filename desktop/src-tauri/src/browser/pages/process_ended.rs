use tauri::{Runtime, Webview};

/// Reloads a shell webview whose Chromium renderer process terminated.
/// Wired across macOS, Windows, and Linux via `tauri::Builder::on_web_content_process_terminate`.
pub fn page_process_ended<R: Runtime>(
    webview: &Webview<R>,
    _termination: &tauri::webview::WebContentProcessTermination,
) {
    let label = webview.label();
    eprintln!("[misty] the engine ended the content process of {label}; reloading it");
    if let Err(error) = webview.reload() {
        eprintln!("[misty] could not reload {label}: {error}");
    }
}
