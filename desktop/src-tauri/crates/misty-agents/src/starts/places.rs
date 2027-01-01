//! The places the background program may open for a start: what the person linked, lent to an agent or keeps a copy in.
//! The app opens the same ones for itself and says what is linked, in the data both share.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};

use misty_core::files::{allow_shared_folder, revoke_shared_folder, Access};
use misty_core::storage::store::Store;

static OPEN: LazyLock<Mutex<HashMap<PathBuf, Access>>> = LazyLock::new(Default::default);

fn listed(store: &Store) -> Result<HashMap<PathBuf, Access>, String> {
    let text = |error: rusqlite::Error| format!("Misty's data couldn't be opened: {error}");
    let connection = store.connect().map_err(text)?;
    let mut places = HashMap::new();
    // What may be written in comes last, so it wins for a folder that is in both.
    for (query, access) in [
        ("SELECT path FROM repository_clones", Access::Read),
        ("SELECT local_path FROM local_agent_scopes", Access::Read),
        ("SELECT path FROM project_folders", Access::Write),
    ] {
        let mut statement = connection.prepare(query).map_err(text)?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(text)?;
        for path in rows {
            places.insert(PathBuf::from(path.map_err(text)?), access);
        }
    }
    for grant in super::file_grants::listed_on(&connection, None, false)? {
        places.insert(grant.root, Access::Write);
    }
    Ok(places)
}

/// Opens what is linked now and closes what no longer is. Called before each start, since the person can change it at any
/// time.
pub fn refresh(store: &Store) -> Result<(), String> {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    let now = listed(store)?;
    for gone in open.keys().filter(|folder| !now.contains_key(*folder)) {
        revoke_shared_folder(gone);
    }
    for (folder, access) in &now {
        allow_shared_folder(folder, *access);
    }
    *open = now;
    Ok(())
}
