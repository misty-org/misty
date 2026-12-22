// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
//! Programs the person added to "Open in", kept natively and opened by id.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomProgram {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Programs {
    #[serde(default)]
    pub(super) programs: Vec<CustomProgram>,
}

pub(super) const PROGRAMS_SCOPE: &str = "grant:open-in-programs";

pub(super) fn read_programs(store: &storage::store::Store) -> Result<Programs, String> {
    use rusqlite::OptionalExtension;
    let connection = store.connect().map_err(|error| error.to_string())?;
    let row: Option<String> = connection
        .query_row(
            "SELECT document FROM settings_state WHERE scope = ?1",
            [PROGRAMS_SCOPE],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(row
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

