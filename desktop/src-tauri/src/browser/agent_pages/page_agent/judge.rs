use super::{call_at, frames::frame_of, AgentPage, BrowserSessionState};
use crate::agents::run_control::tool_question::{Control, Controls};
use serde_json::json;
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

pub(crate) async fn page_controls(app: &AppHandle, scope: &str, refs: &[String]) -> Controls {
    let mut controls = Controls::new();
    let Some(view) = view_of_scope(app, scope) else {
        return controls;
    };
    for reference in refs {
        let frame = frame_of(view.id(), reference).map(|(frame, _)| frame);
        let Ok(found) = call_at(&view, frame, "describeRef", json!({"ref": reference})).await
        else {
            continue;
        };
        let name = found["name"].as_str().unwrap_or("");
        if !name.is_empty() {
            controls.insert(
                reference.clone(),
                Control {
                    name: name.to_owned(),
                    password: found["password"] == true,
                },
            );
        }
    }
    controls
}
