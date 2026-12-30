//! The folder each Bot was given to work in, as an earlier Misty kept it on the Bot's own computer in
//! `<host-dir>/bot_controller_state.json`. Nothing changes it any more.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use serde::Deserialize;

const STATE_FILE: &str = "bot_controller_state.json";

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Default, Deserialize)]
struct PersistedBotWorkerState {
    /// The folder each Bot works in, by its thread. It never leaves this computer.
    #[serde(default)]
    folders: HashMap<String, String>,
}

pub(crate) struct BotWorker {
    state: Mutex<PersistedBotWorkerState>,
}

impl BotWorker {
    pub(crate) fn new(dir: &Path) -> Arc<Self> {
        let state_path = dir.join(STATE_FILE);
        let loaded: PersistedBotWorkerState =
            crate::host::terminal::persist::io::load_json(&state_path).unwrap_or_default();
        Arc::new(Self {
            state: Mutex::new(loaded),
        })
    }

    pub(crate) fn folder_of(&self, session: &str) -> Option<String> {
        lock(&self.state)
            .folders
            .get(session)
            .filter(|folder| !folder.is_empty())
            .cloned()
    }

    #[cfg(test)]
    pub(crate) fn set_folder(&self, session: &str, folder: &Path) {
        lock(&self.state)
            .folders
            .insert(session.to_owned(), folder.to_string_lossy().into_owned());
    }
}
