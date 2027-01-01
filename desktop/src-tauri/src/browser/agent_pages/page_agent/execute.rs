use super::*;

pub(in crate::browser) async fn execute(
    app: &AppHandle,
    state: &BrowserSessionState,
    id: &str,
    request: &BrowserAgentExecuteRequest,
) -> Result<Value, String> {
    let view = AgentPage::open(app, id)?;
    let host = TabHost {
        app,
        state,
        view: &view,
        request,
    };
    let observed_url = view.url()?;
    let target = {
        let sessions = state
            .sessions
            .lock()
            .map_err(|_| "Browser state is unavailable.")?;
        let session = sessions.get(id).ok_or("Browser tab is not running.")?;
        browser_target_observation(session, &observed_url)
    };
    let _ = (&host, &target, &request.input);
    Err("Page runtime removed; migrate browser actions to CDP browser-harness.".to_owned())
}

fn dismiss_later(view: AgentPage) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(180)).await;
        if view.answer_dialog(false, None).await.is_some() {
            let _ = call(&view, "acting", json!({"on": false})).await;
        }
    });
}
