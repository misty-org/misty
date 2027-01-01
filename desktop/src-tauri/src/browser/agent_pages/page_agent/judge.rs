use super::{AgentPage, BrowserSessionState};
use tauri::{AppHandle, Manager};

fn view_of_scope(app: &AppHandle, scope: &str) -> Option<AgentPage> {
    let state = app.state::<BrowserSessionState>();
    let id = state
        .sessions
        .lock()
        .ok()?
        .iter()
        .find(|(_, session)| session.scope_id == scope)
        .map(|(id, _)| id.clone())?;
    AgentPage::open(app, &id).ok()
}

pub(crate) fn scope_site(app: &AppHandle, scope: &str) -> String {
    view_of_scope(app, scope)
        .and_then(|view| view.url().ok())
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default()
}
