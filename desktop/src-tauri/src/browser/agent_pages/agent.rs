use crate::browser::*;

pub(crate) async fn execute_agent_request(
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    mut request: BrowserAgentExecuteRequest,
) -> Result<Value, String> {
    let store = app
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    request.policy =
        crate::agents::run_control::tool_gate::page_policy(&store, request.policy_call.as_deref());
    let (id, _) = resolve_agent_page(&app, &state, &request)?;
    let url = AgentPage::open(&app, &id)?.url()?;
    if let Some(reason) = crate::browser::agent_pages::page_agent::site_blocked(&url) {
        return Err(reason);
    }
    crate::browser::agent_pages::page_agent::execute(&app, &state, &id, &request).await
}
