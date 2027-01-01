//! Where Misty keeps what a start is made from. The app and the background program each say once which data is theirs.

use std::path::PathBuf;
use std::sync::OnceLock;

use misty_core::storage::store::Store;

static STORE: OnceLock<Store> = OnceLock::new();

/// Opens the data for this program. Only the first call counts.
pub fn open(store: &Store) {
    if STORE.set(store.clone()).is_err() {
        return;
    }
    super::config::support::allow_engine_config_locations();
    if let Some(root) = misty_core::files::paths::misty_root_dir() {
        super::config::engine_support::paths::init(&root);
    }
    if super::config::engine_support::db::global().is_none() {
        match super::config::engine_support::db::Db::open_store(store) {
            Ok(db) => super::config::engine_support::db::set_global(std::sync::Arc::new(db)),
            Err(error) => tracing::warn!(%error, "the agents' settings couldn't be opened"),
        }
    }
}

pub fn store() -> Option<Store> {
    STORE.get().cloned()
}

/// A key or sign-in the person saved in the app for their agents. The background program keeps its own secrets elsewhere.
/// Blocking.
pub fn secret(service: &str, account: &str) -> std::io::Result<Option<String>> {
    match STORE.get().and_then(|store| store.path().parent()) {
        Some(folder) => misty_core::storage::keychain::load_at(folder, service, account),
        None => misty_core::storage::keychain::load(service, account),
    }
}

/// The folder of this Misty's own data. The background program isn't told which version of the app it works for, so it
/// goes by where the data is.
pub fn home() -> Option<PathBuf> {
    STORE
        .get()
        .and_then(super::chat_folder::data_dir)
        .or_else(misty_core::files::paths::misty_home_dir)
}
