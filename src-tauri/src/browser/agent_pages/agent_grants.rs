use crate::browser::*;
use tauri::Manager;

pub(in crate::browser) fn agent_controls_page(session: &BrowserSession) -> bool {
    session.agent_input_locked || session.agent_ring || session.grants.values().any(grant_acts)
}

pub(in crate::browser) fn grant_acts(grant: &BrowserGrant) -> bool {
    [
        "browser.interact",
        "browser.click",
        "browser.type",
        "browser.upload",
        "browser.navigate",
        "browser.steps",
        "browser.fill_form",
        "browser.skill",
    ]
    .iter()
    .any(|capability| grant.capabilities.contains(*capability))
}

pub(in crate::browser) fn ring_agent(app: &AppHandle, id: &str) -> Option<String> {
    let state = app.try_state::<BrowserSessionState>()?;
    let sessions = state.sessions.lock().ok()?;
    let session = sessions.get(id)?;
    session.ring_agent.clone().or_else(|| {
        session
            .grants
            .values()
            .filter(|grant| grant_acts(grant))
            .map(|grant| grant.agent_id.clone())
            .next()
    })
}

pub(in crate::browser) fn sync_agent_ring(app: &AppHandle, id: &str, active: bool) {
    let Ok(page) = AgentPage::open(app, id) else {
        return;
    };
    page.run(format!(
        "({})({active}, \"{}\")",
        misty_page_runtime::browser::AGENT_RING,
        super::agent_tone::agent_css(ring_agent(app, id).as_deref())
    ));
}

#[tauri::command]
pub fn browser_agent_grant_register(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    request: BrowserAgentGrantRequest,
) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(caller.label()) {
        return Err("Only a profile's window can run agents.".to_owned());
    }
    register_agent_grant(app, state, request)
}

pub(crate) fn register_agent_grant(
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    request: BrowserAgentGrantRequest,
) -> Result<(), String> {
    let expires_at = DateTime::parse_from_rfc3339(&request.expires_at)
        .map_err(|_| "Browser grant expiry is invalid.".to_owned())?
        .with_timezone(&Utc);
    if expires_at <= Utc::now()
        || request.scope_id.trim().is_empty()
        || request.grant_id.trim().is_empty()
    {
        return Err("Browser grant is invalid or expired.".to_owned());
    }
    let capabilities = request.capabilities.into_iter().collect::<HashSet<_>>();
    if capabilities.is_empty()
        || capabilities
            .iter()
            .any(|value| !is_browser_capability(value))
    {
        return Err("Browser grant contains an unsupported capability.".to_owned());
    }
    let mut sessions = state
        .sessions
        .lock()
        .map_err(|_| "Browser state is unavailable.")?;
    let session = sessions
        .get_mut(&request.id)
        .ok_or_else(|| "Browser tab is not running.".to_owned())?;
    if session.private_profile.is_some() || session.scope_id != request.scope_id {
        return Err("Browser grant does not match this tab.".to_owned());
    }
    session.grants.insert(
        request.grant_id,
        BrowserGrant {
            agent_id: request.agent_id,
            capabilities,
            expires_at,
        },
    );
    let acting = agent_controls_page(session);
    drop(sessions);
    sync_agent_ring(&app, &request.id, acting);
    Ok(())
}

#[tauri::command]
pub fn browser_agent_grant_revoke(
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    request: BrowserAgentGrantRevokeRequest,
) -> Result<(), String> {
    let mut sessions = state
        .sessions
        .lock()
        .map_err(|_| "Browser state is unavailable.")?;
    let Some(session) = sessions.get_mut(&request.id) else {
        return Ok(());
    };
    session.grants.remove(&request.grant_id);
    let acting = agent_controls_page(session);
    drop(sessions);
    sync_agent_ring(&app, &request.id, acting);
    Ok(())
}

pub(crate) fn revoke_execution_grant(
    app: &AppHandle,
    state: &BrowserSessionState,
    scope: &str,
    grant: &str,
) -> Result<(), String> {
    let mut sessions = state
        .sessions
        .lock()
        .map_err(|_| "Browser state is unavailable.")?;
    let mut rings = Vec::new();
    for (id, session) in sessions
        .iter_mut()
        .filter(|(_, session)| session.scope_id == scope)
    {
        session.grants.remove(grant);
        rings.push((id.clone(), agent_controls_page(session)));
    }
    drop(sessions);
    for (id, acting) in rings {
        sync_agent_ring(app, &id, acting);
    }
    Ok(())
}

pub(in crate::browser) fn is_browser_capability(value: &str) -> bool {
    matches!(
        value,
        "browser.workspace.visual"
            | "browser.workspace.interact"
            | "browser.inspect"
            | "browser.visual"
            | "browser.navigate"
            | "browser.click"
            | "browser.type"
            | "browser.interact"
            | "browser.upload"
            | "browser.downloads.list"
            | "browser.snapshot"
            | "browser.console"
            | "browser.network"
            | "browser.storage"
            | "browser.verify"
            | "browser.highlight"
            | "browser.emulate"
            | "browser.pdf"
            | "browser.page_tools"
            | "browser.signins"
            | "browser.find"
            | "browser.extract"
            | "browser.wait_for"
            | "browser.steps"
            | "browser.fill_form"
            | "browser.skill"
    )
}

pub(in crate::browser) fn resolve_agent_page(
    app: &AppHandle,
    state: &BrowserSessionState,
    request: &BrowserAgentExecuteRequest,
) -> Result<(String, String), String> {
    let mut sessions = state
        .sessions
        .lock()
        .map_err(|_| "Browser state is unavailable.")?;
    let (id, session) = sessions
        .iter_mut()
        .find(|(_, session)| session.scope_id == request.scope_id)
        .ok_or_else(|| "The granted browser tab is not open.".to_owned())?;
    let agent_id = validate_browser_grant(session, request)?;
    AgentPage::open(app, id)?;
    Ok((id.clone(), agent_id))
}

pub(in crate::browser) fn validate_browser_grant(
    session: &mut BrowserSession,
    request: &BrowserAgentExecuteRequest,
) -> Result<String, String> {
    session
        .grants
        .retain(|_, grant| grant.expires_at > Utc::now());
    session
        .grants
        .get(&request.grant_id)
        .filter(|grant| {
            grant.agent_id == request.agent_id && grant.capabilities.contains(&request.operation)
        })
        .map(|grant| grant.agent_id.clone())
        .ok_or_else(|| "Browser agent access is not active for this operation.".to_owned())
}

#[cfg(test)]
#[path = "agent_grants_tests.rs"]
mod tests;
