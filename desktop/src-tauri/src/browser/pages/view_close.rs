use crate::browser::*;

#[tauri::command]
pub async fn browser_webview_close(
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    request: BrowserWebviewIdRequest,
) -> Result<(), String> {
    crate::browser::chat_pages::closed_by_person(&request.id);
    close_browser_webview(app, state, request)
}

pub fn close_browser_webview(
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    request: BrowserWebviewIdRequest,
) -> Result<(), String> {
    let children = {
        let mut sessions = state
            .sessions
            .lock()
            .map_err(|_| "Browser state is unavailable.")?;
        sessions.remove(&request.id);
        let children = sessions
            .iter()
            .filter(|(_, session)| session.popup_parent.as_deref() == Some(&request.id))
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        children
    };
    for id in children {
        close_browser_webview(
            app.clone(),
            app.state::<BrowserSessionState>(),
            BrowserWebviewIdRequest { id },
        )?;
    }
    if misty_cef::previews::is(&request.id) {
        crate::browser::cef_bridge::forget_page(&request.id);
    }
    crate::browser::pages::create::forget_preview_display(&request.id);
    crate::browser::pages::view_ops::cancel_picker_tab(&request.id);
    crate::browser::cef_bridge::close_tab(&app, request.id);
    Ok(())
}

pub fn close_window_pages(app: &AppHandle, window: &str) {
    let chromium: Vec<String> = app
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
    for id in chromium {
        let _ = close_browser_webview(
            app.clone(),
            app.state::<BrowserSessionState>(),
            BrowserWebviewIdRequest { id },
        );
    }
    crate::browser::cef_bridge::close_window(app, window);
    forget_closed_pages(app);
}

pub(crate) fn forget_closed_pages(app: &AppHandle) {
    crate::engines::space_tools::forget_closed(|label| app.get_webview(label).is_some());
    if let Some(state) = app.try_state::<BrowserSessionState>() {
        if let Ok(mut sessions) = state.sessions.lock() {
            let chromium = misty_cef::CefBrowserManager::global();
            sessions.retain(|id, _| {
                chromium
                    .as_ref()
                    .is_some_and(|cef| cef.tabs.get(id).is_some())
            });
        }
    }
}
