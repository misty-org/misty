//! How a ticket's start is made, which `misty-agents` does. The app asks it only what goes for a run that is going on.

use std::path::PathBuf;

pub(crate) use misty_agents::starts::ticket_start::*;

pub(super) fn runtime_store() -> Option<misty_core::storage::store::Store> {
    super::runs::app().and_then(|app| {
        tauri::Manager::try_state::<crate::app::runtime::MistyRuntime>(&app)
            .map(|runtime| runtime.environment.store())
    })
}

/// The folders a run may write in: its own, and those lent to its agent.
pub(super) fn roots_of_run(run_id: &str, folder: Option<PathBuf>) -> Vec<PathBuf> {
    writable_roots(&super::folder_answers::agent_of(run_id), folder)
}
