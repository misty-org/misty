use std::path::{Path, PathBuf};

use rusqlite::params;
use tauri::AppHandle;

use super::db::{now_ms, with};
use super::entry::{files_entry_for, FileEntry};

const RECENT_SHOWN: usize = 50;
const RECENT_KEPT: i64 = 200;

fn db_error(error: rusqlite::Error) -> String {
    format!("Misty's data couldn't be read: {error}")
}

fn entries(paths: Vec<String>, most: usize) -> (Vec<FileEntry>, Vec<String>) {
    let mut found = Vec::new();
    let mut gone = Vec::new();
    for path in paths {
        if found.len() >= most {
            break;
        }
        match files_entry_for(Path::new(&path)) {
            Ok(entry) => found.push(entry),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => gone.push(path),
            Err(_) => {}
        }
    }
    (found, gone)
}

fn forget(connection: &rusqlite::Connection, table: &str, paths: &[String]) -> Result<(), String> {
    let mut statement = connection
        .prepare(&format!("DELETE FROM {table} WHERE path = ?1"))
        .map_err(db_error)?;
    for path in paths {
        statement.execute(params![path]).map_err(db_error)?;
    }
    Ok(())
}

fn paths_in(connection: &rusqlite::Connection, sql: &str) -> Result<Vec<String>, String> {
    let mut statement = connection.prepare(sql).map_err(db_error)?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(db_error)?;
    rows.collect::<Result<_, _>>().map_err(db_error)
}

pub fn note_recent_path(app: &AppHandle, path: &Path) {
    if let Err(error) = note_recent(app, path) {
        eprintln!("Files couldn't note a recent item: {error}");
    }
}

fn note_recent(app: &AppHandle, path: &Path) -> Result<(), String> {
    with(app, |connection| {
        let transaction = connection.transaction().map_err(db_error)?;
        transaction
            .execute(
                "INSERT INTO files_recent (path, opened_at) VALUES (?1, ?2)
                 ON CONFLICT(path) DO UPDATE SET opened_at = excluded.opened_at",
                params![path.display().to_string(), now_ms()],
            )
            .map_err(db_error)?;
        transaction
            .execute(
                "DELETE FROM files_recent WHERE path NOT IN
                 (SELECT path FROM files_recent ORDER BY opened_at DESC LIMIT ?1)",
                params![RECENT_KEPT],
            )
            .map_err(db_error)?;
        transaction.commit().map_err(db_error)
    })
}

pub(crate) fn starred() -> Result<Vec<FileEntry>, String> {
    let app = super::app()?;
    let paths = with(app, |connection| {
        paths_in(
            connection,
            "SELECT path FROM files_starred ORDER BY starred_at DESC",
        )
    })?;
    let (found, _gone) = entries(paths, usize::MAX);
    Ok(found)
}

pub(crate) fn star(paths: &[PathBuf], on: bool) -> Result<(), String> {
    with(super::app()?, |connection| {
        let transaction = connection.transaction().map_err(db_error)?;
        let at = now_ms();
        for path in paths {
            let path = path.display().to_string();
            if on {
                transaction
                    .execute(
                        "INSERT INTO files_starred (path, starred_at) VALUES (?1, ?2)
                     ON CONFLICT(path) DO NOTHING",
                        params![path, at],
                    )
                    .map_err(db_error)?;
            } else {
                transaction
                    .execute("DELETE FROM files_starred WHERE path = ?1", params![path])
                    .map_err(db_error)?;
            }
        }
        transaction.commit().map_err(db_error)
    })
}

pub(crate) fn recent() -> Result<Vec<FileEntry>, String> {
    let app = super::app()?;
    let paths = with(app, |connection| {
        paths_in(
            connection,
            "SELECT path FROM files_recent ORDER BY opened_at DESC",
        )
    })?;
    let (found, gone) = entries(paths, RECENT_SHOWN);
    with(app, |connection| {
        let transaction = connection.transaction().map_err(db_error)?;
        forget(&transaction, "files_recent", &gone)?;
        transaction.commit().map_err(db_error)
    })?;
    Ok(found)
}

pub(crate) fn note_recent_now(path: &Path) -> Result<(), String> {
    note_recent(super::app()?, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_paths_that_are_gone_are_forgotten() {
        let dir = tempfile::Builder::new()
            .prefix("misty-starred-")
            .tempdir()
            .unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::write(root.join("here.txt"), b"x").unwrap();
        std::fs::write(root.join("also.txt"), b"x").unwrap();
        let here = root.join("here.txt").display().to_string();
        let also = root.join("also.txt").display().to_string();
        let gone = root.join("gone.txt").display().to_string();

        let connection = rusqlite::Connection::open_in_memory().unwrap();
        connection
            .execute_batch("CREATE TABLE files_recent (path TEXT PRIMARY KEY, opened_at INTEGER);")
            .unwrap();
        for (at, path) in [&here, &gone, &also].into_iter().enumerate() {
            connection
                .execute(
                    "INSERT INTO files_recent (path, opened_at) VALUES (?1, ?2)",
                    params![path, at as i64],
                )
                .unwrap();
        }
        let paths = paths_in(
            &connection,
            "SELECT path FROM files_recent ORDER BY opened_at",
        )
        .unwrap();
        assert_eq!(paths, vec![here.clone(), gone.clone(), also.clone()]);

        let (found, missing) = entries(paths.clone(), usize::MAX);
        assert_eq!(found.len(), 2);
        assert_eq!(missing, vec![gone.clone()]);
        let (first, _) = entries(paths, 1);
        assert_eq!(first[0].name, "here.txt");

        forget(&connection, "files_recent", &missing).unwrap();
        assert_eq!(
            paths_in(
                &connection,
                "SELECT path FROM files_recent ORDER BY opened_at"
            )
            .unwrap(),
            vec![here, also]
        );
        assert!(paths_in(&connection, "SELECT path FROM nowhere").is_err());
        assert!(forget(&connection, "nowhere", &[gone]).is_err());
        assert!(db_error(rusqlite::Error::InvalidQuery).starts_with("Misty's data"));
    }
}
