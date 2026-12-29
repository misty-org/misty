use crate::browser::*;

pub(crate) fn close_account_views(app: &AppHandle) -> Result<(), String> {
    crate::browser::chat_pages::forget_all();
    let state = app.state::<BrowserSessionState>();
    let mut ids: HashSet<String> = state
        .sessions
        .lock()
        .map_err(|_| "Browser state is unavailable.")?
        .keys()
        .cloned()
        .collect();
    ids.extend(crate::browser::cef_bridge::previews_of(None));
    for id in ids {
        close_browser_webview(
            app.clone(),
            app.state::<BrowserSessionState>(),
            BrowserWebviewIdRequest { id },
        )?;
    }
    Ok(())
}
