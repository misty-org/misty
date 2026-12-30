use crate::browser::*;

pub(in crate::browser) fn apply_agent_input_lock(page: &AgentPage, locked: bool) {
    page.set_locked(locked);
    if !locked {
        page.run("window[Symbol.for('misty.browser.agent.cursor')]?.hide()");
    }
    page.run(format!(
        "({})({locked}, window, 0, true)",
        misty_page_runtime::browser::AGENT_INPUT_GUARD,
    ));
}
#[tauri::command]
pub fn browser_agent_set_locked(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    request: BrowserWebviewIdRequest,
    locked: bool,
    ring: Option<bool>,
    agent: Option<String>,
) -> Result<(), String> {
    let view = AgentPage::open(&app, &request.id)?;
    if view.window() != caller.window().label() {
        return Err("browser_window_mismatch".into());
    }
    let controlled = {
        let mut sessions = state
            .sessions
            .lock()
            .map_err(|_| "browser_state_unavailable")?;
        sessions.get_mut(&request.id).map(|session| {
            session.agent_input_locked = locked;
            if let Some(ring) = ring {
                session.agent_ring = ring;
            }
            session.ring_agent = if locked {
                agent.filter(|agent| !agent.is_empty())
            } else {
                None
            };
            agent_controls_page(session)
        })
    };
    sync_agent_ring(&app, &request.id, controlled.unwrap_or(locked));
    apply_agent_input_lock(&view, locked);
    Ok(())
}
