use super::*;

#[derive(Default)]
pub struct BrowserSessionState {
    pub(super) sessions: Mutex<HashMap<String, BrowserSession>>,
    pub(crate) shortcut_bindings: Mutex<Vec<BrowserShortcutBinding>>,
}

#[derive(Default)]
pub(super) struct BrowserSession {
    pub(super) agent_input_locked: bool,
    pub(super) agent_ring: bool,
    pub(super) ring_agent: Option<String>,
    pub(super) popup_parent: Option<String>,
    pub(super) origin_space_id: Option<String>,
    pub(super) store_id: Option<String>,
    pub(super) profile: Option<String>,
    pub(super) scope_id: String,
    pub(super) window: String,
    pub(super) downloads: Vec<BrowserDownload>,
    pub(super) agent_run_id: Option<String>,
    pub(super) loading: bool,
}

pub(crate) fn is_agent_page(id: &str) -> bool {
    id.starts_with("agent-")
}

pub(super) fn register_session(
    state: &BrowserSessionState,
    id: &str,
    scope_id: &str,
) -> Result<(), String> {
    let mut sessions = state
        .sessions
        .lock()
        .map_err(|_| "Browser state is unavailable.")?;
    let session = sessions.entry(id.to_owned()).or_default();
    if !scope_id.trim().is_empty() {
        session.scope_id = scope_id.trim().to_owned();
    } else if session.scope_id.is_empty() {
        session.scope_id = format!("browser-{id}");
    }
    Ok(())
}
