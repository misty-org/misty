use super::*;

pub(super) async fn visual_browser(
    app: &AppHandle,
    state: &BrowserSessionState,
    id: &str,
    request: &BrowserAgentExecuteRequest,
) -> Result<Value, String> {
    let mut observed = inspect_browser(app, state, id, request).await?;
    if observed["target"]["authentication"] == "required" {
        return Ok(observed);
    }
    let picture = crate::browser::agent_pages::page_agent::picture(app, state, request).await?;
    if picture["dataUrl"].is_string() {
        observed["viewport"] = picture["view"].clone();
        observed["image"] = picture;
        return Ok(observed);
    }
    Ok(picture)
}

pub(super) async fn type_browser(
    app: &AppHandle,
    state: &BrowserSessionState,
    id: &str,
    request: &BrowserAgentExecuteRequest,
) -> Result<Value, String> {
    let target = {
        let sessions = state
            .sessions
            .lock()
            .map_err(|_| "Browser state is unavailable.")?;
        sessions
            .get(id)
            .and_then(|session| {
                request
                    .input
                    .get("elementRef")
                    .and_then(Value::as_str)
                    .and_then(|key| session.element_targets.get(key))
            })
            .cloned()
            .ok_or("The page changed; inspect it again before typing.")?
    };
    let text = request
        .input
        .get("text")
        .and_then(Value::as_str)
        .filter(|text| text.len() <= 80000)
        .ok_or("Draft text is missing or too long.")?;
    let script = format!(
        "({})({}, {})",
        misty_page_runtime::browser::INSPECTION_TYPE,
        serde_json::to_string(&target).unwrap(),
        serde_json::to_string(text).unwrap()
    );
    let result = eval_json(&AgentPage::open(app, id)?, script)
    .await?;
    resolve_agent_page(app, state, request)?;
    if result.get("ok").and_then(Value::as_bool) != Some(true) {
        if result.get("errorCode").and_then(Value::as_str) == Some("browser_snapshot_stale") {
            return Err("browser_snapshot_stale: inspected content changed before dispatch".into());
        }
        return Err(result
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Draft preparation failed.")
            .into());
    }
    if let Some(session) = state
        .sessions
        .lock()
        .map_err(|_| "Browser state is unavailable.")?
        .get_mut(id)
    {
        session.element_targets.clear();
    }
    Ok(json!({"prepared": true}))
}
