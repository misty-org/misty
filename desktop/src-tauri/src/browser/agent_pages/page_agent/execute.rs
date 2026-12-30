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
    let input = &request.input;
    let steps = match misty_page_runtime::parse_steps(input) {
        Ok(steps) => steps,
        Err(error) => return Ok(rejected("browser_step_invalid", error)),
    };
    let mut result = misty_page_runtime::run_steps(&host, input, &steps).await?;
    if result["heldDialog"].is_object() {
        dismiss_later(view.clone());
        return Ok(result);
    }
    result["contentTrust"] = json!("untrusted-web-page");
    result["target"] = target;
    if let Some(object) = result.as_object_mut() {
        object.remove("ok");
    }
    Ok(result)
}

fn dismiss_later(view: AgentPage) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(180)).await;
        if view.answer_dialog(false, None).await.is_some() {
            let _ = call(&view, "acting", json!({"on": false})).await;
        }
    });
}
