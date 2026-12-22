use crate::browser::*;

/// Pages outlive a reload of Misty's own view, so each window closes the ones it no longer knows.
fn orphans(caller: &Webview, app: &AppHandle, keep: &[String]) -> Vec<String> {
    let window = caller.window().label().to_owned();
    let mut ids: Vec<String> = app
        .state::<BrowserSessionState>()
        .sessions
        .lock()
        .map(|sessions| {
            sessions
                .iter()
                .filter(|(_, session)| session.window == window)
                .map(|(id, _)| id.clone())
                .collect()
        })
        .unwrap_or_default();
    ids.extend(crate::browser::cef_bridge::previews_of(Some(&window)));
    ids.retain(|id| !keep.contains(id));
    ids
}

#[derive(Debug, Deserialize)]
pub struct BrowserWebviewsCloseExceptRequest {
    pub keep: Vec<String>,
}

#[tauri::command]
pub async fn browser_webviews_close_except(
    caller: Webview,
    app: AppHandle,
    request: BrowserWebviewsCloseExceptRequest,
) -> Result<(), String> {
    let errors: Vec<String> = orphans(&caller, &app, &request.keep)
        .into_iter()
        .filter_map(|id| {
            close_browser_webview(
                app.clone(),
                app.state::<BrowserSessionState>(),
                BrowserWebviewIdRequest { id },
            )
            .err()
        })
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
