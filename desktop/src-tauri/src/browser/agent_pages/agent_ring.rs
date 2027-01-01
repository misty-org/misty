use crate::browser::*;
use tauri::Manager;

/// Draws the ring around a page that an agent works on.
const RING: &str = include_str!("agent_ring.js");

pub(in crate::browser) fn agent_controls_page(session: &BrowserSession) -> bool {
    session.agent_input_locked || session.agent_ring
}

fn ring_agent(app: &AppHandle, id: &str) -> Option<String> {
    let state = app.try_state::<BrowserSessionState>()?;
    let sessions = state.sessions.lock().ok()?;
    sessions.get(id)?.ring_agent.clone()
}

pub(in crate::browser) fn sync_agent_ring(app: &AppHandle, id: &str, active: bool) {
    let Ok(page) = AgentPage::open(app, id) else {
        return;
    };
    page.run(format!(
        "({RING})({active}, \"{}\")",
        super::agent_tone::agent_css(ring_agent(app, id).as_deref())
    ));
}
