use base64::Engine;
use tauri::{AppHandle, Manager};

use crate::browser::agent_pages::page::AgentPage;
use crate::browser::BrowserSessionState;

pub(crate) async fn picture_of_run(app: &AppHandle, run_ids: &[String]) -> Option<Vec<u8>> {
    let id = {
        let state = app.try_state::<BrowserSessionState>()?;
        let sessions = state.sessions.lock().ok()?;
        sessions
            .iter()
            .find(|(_, session)| {
                session
                    .agent_run_id
                    .as_ref()
                    .is_some_and(|run| run_ids.contains(run))
            })
            .map(|(id, _)| id.clone())?
    };
    let page = AgentPage::open(app, &id).ok()?;
    let picture = page.picture(None).await.ok()?;
    let (head, body) = picture.split_once(',')?;
    if !head.starts_with("data:image/") {
        return None;
    }
    base64::engine::general_purpose::STANDARD.decode(body).ok()
}
