use super::{OpenWindow, ProfileEntry};
use misty_core::storage::store::Store;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Saved {
    #[serde(default)]
    pub(super) scope: Option<String>,
    #[serde(default)]
    pub(super) legacy_owner: Option<String>,
    #[serde(default)]
    pub(super) profiles: BTreeMap<String, BTreeMap<String, ProfileEntry>>,
    #[serde(default)]
    pub(super) open: Vec<OpenWindow>,
    #[serde(default)]
    pub(super) orphans: BTreeMap<String, Vec<String>>,
}

static WRITTEN: Mutex<Option<String>> = Mutex::new(None);

struct Place {
    store: Store,
    row: String,
}

fn place_in(home: &Path) -> Place {
    Place {
        store: Store::in_home(home),
        row: "profile-registry".to_owned(),
    }
}

fn place() -> Option<Place> {
    Some(place_in(&misty_core::files::paths::misty_home_dir()?))
}

pub(super) fn read() -> Result<Saved, String> {
    match place() {
        Some(place) => read_from(&place),
        None => Ok(Saved::default()),
    }
}

fn read_from(place: &Place) -> Result<Saved, String> {
    let connection = place.store.connect().map_err(|error| error.to_string())?;
    let row: Option<String> = connection
        .query_row(
            "SELECT document FROM settings_state WHERE scope = ?1",
            [&place.row],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(row.map_or_else(Saved::default, |document| {
        serde_json::from_str(&document).unwrap_or_else(|_| {
            eprintln!("The saved profile list is damaged; starting a new one.");
            Saved::default()
        })
    }))
}

fn write_row(connection: &Connection, row: &str, document: &str) -> rusqlite::Result<()> {
    connection.execute(
        "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
         ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
        params![row, document],
    )?;
    Ok(())
}

pub(super) fn write(saved: &Saved) {
    let Ok(document) = serde_json::to_string(saved) else {
        return;
    };
    let Ok(mut written) = WRITTEN.lock() else {
        return;
    };
    if written.as_deref() == Some(document.as_str()) {
        return;
    }
    let Some(place) = place() else { return };
    let result = place
        .store
        .connect()
        .and_then(|connection| write_row(&connection, &place.row, &document));
    match result {
        Ok(()) => *written = Some(document),
        Err(error) => eprintln!("Could not save the profile list: {error}"),
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;

    fn home() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn a_new_computer_starts_with_an_empty_list() {
        let home = home();
        let saved = read_from(&place_in(home.path())).unwrap();
        assert!(saved.legacy_owner.is_none() && saved.profiles.is_empty());
    }

    #[test]
    fn saving_again_replaces_the_row() {
        let home = home();
        let place = place_in(home.path());
        let connection = place.store.connect().unwrap();
        write_row(&connection, &place.row, r#"{"scope": "first"}"#).unwrap();
        write_row(&connection, &place.row, r#"{"scope": "second"}"#).unwrap();
        assert_eq!(read_from(&place).unwrap().scope.as_deref(), Some("second"));
    }
}
