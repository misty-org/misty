//! What the engine layer needs from the app around it, reduced to what Misty keeps: its tables in
//! misty.db, its event sink, its few settings, and the paths it stages files in.

pub(crate) use crate::config::engine_support::{config, provider_files};
pub use crate::config::engine_support::{db, event_sink, mcp, paths, settings};

use std::sync::{Arc, OnceLock};

#[derive(Clone)]
pub struct EngineState {
    pub db: Arc<db::Db>,
    pub sink: Arc<event_sink::EventSink>,
}

static STATE: OnceLock<EngineState> = OnceLock::new();

pub fn state() -> Option<&'static EngineState> {
    STATE.get()
}

impl EngineState {
    pub fn open(
        store: &misty_core::storage::store::Store,
        misty_root: &std::path::Path,
        emit: Arc<dyn event_sink::Emit>,
    ) -> Result<Self, String> {
        paths::init(misty_root);
        paths::ensure_dirs().map_err(|error| error.to_string())?;
        let db = Arc::new(db::Db::open_store(store).map_err(|error| error.to_string())?);
        db::set_global(Arc::clone(&db));
        let state = Self {
            db,
            sink: event_sink::EventSink::new(emit),
        };
        let _ = STATE.set(state.clone());
        Ok(state)
    }
}
