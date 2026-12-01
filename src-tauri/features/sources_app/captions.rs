//! Descriptions of pictures, on this computer only. With a captions model in use, each picture a
//! place reads gets a short description, kept in the place's `meaning.db` and its content index so
//! search finds it, and shown in the inspector.
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use sources::{SourceId, Sources};

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(crate) fn tables(db: &Connection) {
    let _ = db.execute_batch(
        "CREATE TABLE IF NOT EXISTS caption (
            path TEXT NOT NULL, model TEXT NOT NULL, content_id TEXT, text TEXT NOT NULL,
            PRIMARY KEY (path, model));",
    );
}

pub(crate) fn describe(
    db: &Connection,
    client: &mut models_runtime::ModelsClient,
    model: &str,
    source: &SourceId,
    path: &str,
    name: &str,
    content_id: Option<&str>,
    staged: &Path,
) -> Option<()> {
    let said = client.caption(staged).ok()?;
    let said = said.trim();
    if said.is_empty() {
        return None;
    }
    db.execute(
        "INSERT OR REPLACE INTO caption (path, model, content_id, text) VALUES (?1, ?2, ?3, ?4)",
        params![path, model, content_id, said],
    )
    .ok()?;
    let sources = Sources::get().ok()?;
    sources.content().put(&source.0, path, name, said).ok()?;
    let _ = sources.content().commit();
    Some(())
}

#[tauri::command]
pub async fn picture_caption(
    webview: tauri::Webview,
    path: String,
    source: Option<String>,
) -> Result<Option<String>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let sources = Sources::get().map_err(text)?;
        let found = match source {
            Some(source) => Some((SourceId(source), path)),
            None => {
                let full = std::path::PathBuf::from(&path);
                sources.list().map_err(text)?.iter().find_map(|place| {
                    let root = place.local_root()?;
                    let relative = sources::store::relative(root, &full)?;
                    Some((place.id.clone(), relative))
                })
            }
        };
        let Some((source, relative)) = found else {
            return Ok(None);
        };
        let file = sources.dir().join(&source.0).join("meaning.db");
        if !file_access::fs::is_file(&file) {
            return Ok(None);
        }
        let db = file_access::fs::open_sqlite(file).map_err(text)?;
        tables(&db);
        db.query_row(
            "SELECT text FROM caption WHERE path = ?1 ORDER BY rowid DESC LIMIT 1",
            [relative],
            |row| row.get(0),
        )
        .optional()
        .map_err(text)
    })
    .await
}
