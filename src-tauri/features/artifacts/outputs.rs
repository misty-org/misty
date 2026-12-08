use database::store::Store;
use rusqlite::{params, OptionalExtension};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub space: String,
    pub id: String,
    pub version: u64,
}

fn text(error: rusqlite::Error) -> String {
    error.to_string()
}

pub(crate) fn link_of(db: &Store, account: &str, chat: &str, path: &str) -> Option<Link> {
    if chat.is_empty() {
        return None;
    }
    db.connect()
        .ok()?
        .query_row(
            "SELECT space_id, artifact_id, version FROM chat_outputs
             WHERE account = ?1 AND conversation = ?2 AND path = ?3",
            params![account, chat, path],
            |row| {
                Ok(Link {
                    space: row.get(0)?,
                    id: row.get(1)?,
                    version: row.get::<_, i64>(2)?.max(0) as u64,
                })
            },
        )
        .optional()
        .ok()
        .flatten()
}

pub(crate) fn path_of(db: &Store, account: &str, chat: &str, id: &str) -> Option<String> {
    if chat.is_empty() {
        return None;
    }
    db.connect()
        .ok()?
        .query_row(
            "SELECT path FROM chat_outputs WHERE account = ?1 AND conversation = ?2 AND artifact_id = ?3",
            params![account, chat, id],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten()
}

pub(crate) fn remember(db: &Store, account: &str, chat: &str, path: &str, link: &Link) -> Result<(), String> {
    if chat.is_empty() {
        return Ok(());
    }
    db.connect()
        .map_err(text)?
        .execute(
            "INSERT INTO chat_outputs (account, conversation, path, space_id, artifact_id, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (account, conversation, path) DO UPDATE SET
                 space_id = excluded.space_id, artifact_id = excluded.artifact_id, version = excluded.version",
            params![account, chat, path, link.space, link.id, link.version as i64],
        )
        .map(drop)
        .map_err(text)
}

pub(crate) fn forget(db: &Store, account: &str, chat: &str, path: &str) {
    if let Ok(connection) = db.connect() {
        let _ = connection.execute(
            "DELETE FROM chat_outputs WHERE account = ?1 AND conversation = ?2 AND path = ?3",
            params![account, chat, path],
        );
    }
}

pub(crate) fn forget_chat(db: &Store, account: &str, chat: &str) -> Result<(), String> {
    db.connect()
        .map_err(text)?
        .execute(
            "DELETE FROM chat_outputs WHERE account = ?1 AND conversation = ?2",
            params![account, chat],
        )
        .map(drop)
        .map_err(text)
}

pub(crate) fn copy_links(db: &Store, account: &str, from: &str, to: &str) -> Result<(), String> {
    db.connect()
        .map_err(text)?
        .execute(
            "INSERT OR REPLACE INTO chat_outputs (account, conversation, path, space_id, artifact_id, version)
             SELECT account, ?3, path, space_id, artifact_id, version FROM chat_outputs
             WHERE account = ?1 AND conversation = ?2",
            params![account, from, to],
        )
        .map(drop)
        .map_err(text)
}

const MOST_OUTPUTS: usize = 500;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputView {
    path: String,
    absolute: String,
    name: String,
    size: u64,
    modified_ms: i64,
    artifact: Option<String>,
    version: Option<u64>,
}

fn walk(dir: &std::path::Path, depth: usize, found: &mut Vec<std::path::PathBuf>) {
    if depth > 6 || found.len() >= MOST_OUTPUTS {
        return;
    }
    let Ok(entries) = file_access::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        let hidden = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_none_or(|name| name.starts_with('.'));
        if hidden {
            continue;
        }
        if file_access::fs::is_dir(&path) {
            walk(&path, depth + 1, found);
        } else if file_access::fs::is_file(&path) {
            found.push(path);
        }
        if found.len() >= MOST_OUTPUTS {
            return;
        }
    }
}

pub(crate) fn listed(db: &Store, account: &str, chat: &str) -> Vec<OutputView> {
    let Some(folder) = crate::engines::chat_folder::current(db, chat) else {
        return Vec::new();
    };
    let outputs = crate::engines::chat_folder::outputs_of(&folder);
    let mut found = Vec::new();
    walk(&outputs, 0, &mut found);
    found
        .into_iter()
        .filter_map(|file| {
            let metadata = file_access::fs::metadata(&file).ok()?;
            let path = file
                .strip_prefix(&outputs)
                .ok()?
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let link = link_of(db, account, chat, &path);
            let modified_ms = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_millis() as i64)
                .unwrap_or(0);
            Some(OutputView {
                name: file.file_name()?.to_string_lossy().into_owned(),
                absolute: file.to_string_lossy().into_owned(),
                path,
                size: metadata.len(),
                modified_ms,
                artifact: link.as_ref().map(|link| link.id.clone()),
                version: link.map(|link| link.version),
            })
        })
        .collect()
}

#[tauri::command]
pub async fn chat_outputs(
    webview: tauri::Webview,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    account: String,
    conversation: String,
) -> Result<Vec<OutputView>, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own windows can do that.".into());
    }
    let db = state.environment.store();
    tokio::task::spawn_blocking(move || listed(&db, &account, &conversation))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_output_remembers_its_artifact_per_chat() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::at(dir.path().join("misty.db"));
        let link = Link { space: "sp".into(), id: "art_1".into(), version: 2 };
        assert_eq!(link_of(&db, "ana", "c1", "deck.pdf"), None);
        remember(&db, "ana", "c1", "deck.pdf", &link).unwrap();
        assert_eq!(link_of(&db, "ana", "c1", "deck.pdf"), Some(link.clone()));
        assert_eq!(path_of(&db, "ana", "c1", "art_1").as_deref(), Some("deck.pdf"));
        assert_eq!(link_of(&db, "lee", "c1", "deck.pdf"), None);
        assert_eq!(link_of(&db, "ana", "c2", "deck.pdf"), None);
        remember(&db, "ana", "", "deck.pdf", &link).unwrap();
        assert_eq!(link_of(&db, "ana", "", "deck.pdf"), None);

        copy_links(&db, "ana", "c1", "t1").unwrap();
        assert_eq!(link_of(&db, "ana", "t1", "deck.pdf"), Some(link.clone()));
        let newer = Link { version: 3, ..link.clone() };
        remember(&db, "ana", "t1", "deck.pdf", &newer).unwrap();
        assert_eq!(link_of(&db, "ana", "t1", "deck.pdf"), Some(newer));
        assert_eq!(link_of(&db, "ana", "c1", "deck.pdf"), Some(link));

        forget(&db, "ana", "t1", "deck.pdf");
        assert_eq!(link_of(&db, "ana", "t1", "deck.pdf"), None);
        forget_chat(&db, "ana", "c1").unwrap();
        assert_eq!(link_of(&db, "ana", "c1", "deck.pdf"), None);
    }
}
