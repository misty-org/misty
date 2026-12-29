use super::*;

pub(super) fn record_request(
    state: &BrowserSessionState,
    request: &BrowserWebviewCreateRequest,
    store_id: Option<String>,
    profile: &str,
    window: &str,
) -> Result<(), String> {
    if let Some(session) = state
        .sessions
        .lock()
        .map_err(|_| "Browser state is unavailable.")?
        .get_mut(&request.id)
    {
        session.origin_space_id = request.origin_space_id.clone();
        session.agent_run_id = request.agent_run_id.clone();
        // A chat's page is never lent the person's sign-ins.
        session.person_store = request
            .person_store
            .clone()
            .filter(|_| !crate::browser::chat_pages::is_scope(&request.scope_id));
        if store_id.is_some() {
            session.store_id = store_id;
        }
        session.profile = Some(profile.to_owned());
        session.window = window.to_owned();
    }
    Ok(())
}
