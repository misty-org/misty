pub use misty_core::project::path::within;
use misty_core::storage::store::Store;
use std::path::Path;

pub fn text(error: rusqlite::Error) -> String {
    error.to_string()
}

pub fn is_linked(store: &Store, account: &str, folder: &Path) -> Result<bool, String> {
    if super::chat_folder::is_scratch(store, folder) {
        return Ok(true);
    }
    let connection = store.connect().map_err(text)?;
    Ok(in_linked_project(&connection, account, folder)? || is_lent(&connection, folder))
}

pub fn in_linked_project(
    connection: &rusqlite::Connection,
    account: &str,
    folder: &Path,
) -> Result<bool, String> {
    let mut statement = connection
        .prepare("SELECT path FROM project_folders WHERE account = ?1")
        .map_err(text)?;
    let rows = statement
        .query_map([account], |row| row.get::<_, String>(0))
        .map_err(text)?;
    for row in rows {
        if within(folder, Path::new(&row.map_err(text)?)) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn is_lent(connection: &rusqlite::Connection, folder: &Path) -> bool {
    let Ok(mut statement) =
        connection.prepare("SELECT root FROM agent_file_grants WHERE revoked_at IS NULL")
    else {
        return false;
    };
    let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
        return false;
    };
    let granted = rows.flatten().any(|root| within(folder, Path::new(&root)));
    granted
}

pub fn session(
    store: &Store,
    account: &str,
    conversation: &str,
    engine: &str,
    folder: &str,
) -> Option<String> {
    store
        .connect()
        .ok()?
        .query_row(
            "SELECT session_id FROM engine_sessions
             WHERE account = ?1 AND conversation_id = ?2 AND engine = ?3 AND folder = ?4",
            [account, conversation, engine, folder],
            |row| row.get::<_, String>(0),
        )
        .ok()
}
