//! People and descriptions in pictures, on this computer only. With a captions model in use, each
//! picture a place reads gets a short description, kept in the place's `meaning.db` and its
//! content index so search finds it. With a faces model in use (off until the person turns it on,
//! after Misty says what it does), the faces in each picture are found and compared here and
//! grouped into people in `people.db` beside the places' stores: never sent anywhere or synced,
//! and gone for good with "Delete face data".
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use sources::{SourceId, Sources};

use super::albums::{shown, ItemRef};

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn people_db() -> Result<Connection, String> {
    let dir = Sources::get().map_err(text)?.dir().to_path_buf();
    let db = file_access::fs::open_sqlite(dir.join("people.db")).map_err(text)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS person (
            id TEXT PRIMARY KEY, name TEXT NOT NULL DEFAULT '', hidden INTEGER NOT NULL DEFAULT 0,
            centroid BLOB NOT NULL, count INTEGER NOT NULL DEFAULT 0,
            cover_source TEXT NOT NULL DEFAULT '', cover_path TEXT NOT NULL DEFAULT '',
            cover_box TEXT NOT NULL DEFAULT '[]');",
    )
    .map_err(text)?;
    Ok(db)
}

pub(crate) fn tables(db: &Connection) {
    let _ = db.execute_batch(
        "CREATE TABLE IF NOT EXISTS caption (
            path TEXT NOT NULL, model TEXT NOT NULL, content_id TEXT, text TEXT NOT NULL,
            PRIMARY KEY (path, model));
         CREATE TABLE IF NOT EXISTS face (
            path TEXT NOT NULL, model TEXT NOT NULL, part INTEGER NOT NULL, content_id TEXT,
            x REAL NOT NULL, y REAL NOT NULL, w REAL NOT NULL, h REAL NOT NULL,
            score REAL NOT NULL, vector BLOB NOT NULL, person TEXT,
            PRIMARY KEY (path, model, part));
         CREATE INDEX IF NOT EXISTS face_person ON face (person);",
    );
}

fn blob(vector: &[f32]) -> Vec<u8> {
    vector
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn unblob(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

fn unit(mut vector: Vec<f32>) -> Vec<f32> {
    let length = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if length > f32::EPSILON {
        vector.iter_mut().for_each(|value| *value /= length);
    }
    vector
}

fn dot(left: &[f32], right: &[f32]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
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

fn assign(
    people: &Connection,
    vector: &[f32],
    same: f32,
    cover: (&SourceId, &str, &str),
) -> Option<String> {
    let mut statement = people
        .prepare("SELECT id, centroid, count FROM person")
        .ok()?;
    let known: Vec<(String, Vec<f32>, i64)> = statement
        .query_map([], |row| {
            Ok((row.get(0)?, unblob(&row.get::<_, Vec<u8>>(1)?), row.get(2)?))
        })
        .ok()?
        .flatten()
        .collect();
    let best = known
        .iter()
        .map(|(id, centroid, count)| (dot(centroid, vector), id, centroid, *count))
        .filter(|(score, ..)| *score >= same)
        .max_by(|left, right| left.0.total_cmp(&right.0));
    if let Some((_, id, centroid, count)) = best {
        let weight = count.max(1) as f32;
        let merged: Vec<f32> = centroid
            .iter()
            .zip(vector)
            .map(|(old, new)| old * weight + new)
            .collect();
        people
            .execute(
                "UPDATE person SET centroid = ?2, count = count + 1 WHERE id = ?1",
                params![id, blob(&unit(merged))],
            )
            .ok()?;
        return Some(id.clone());
    }
    let id = format!("per_{}", uuid::Uuid::new_v4().simple());
    people
        .execute(
            "INSERT INTO person (id, centroid, count, cover_source, cover_path, cover_box)
             VALUES (?1, ?2, 1, ?3, ?4, ?5)",
            params![id, blob(vector), cover.0 .0, cover.1, cover.2],
        )
        .ok()?;
    Some(id)
}

pub(crate) fn find_faces(
    db: &Connection,
    client: &mut models_runtime::ModelsClient,
    model: &str,
    same: f32,
    source: &SourceId,
    path: &str,
    content_id: Option<&str>,
    staged: &Path,
) -> Option<()> {
    let faces = client.faces(staged).ok()?;
    let people = people_db().ok()?;
    db.execute(
        "DELETE FROM face WHERE path = ?1 AND model = ?2",
        params![path, model],
    )
    .ok()?;
    for (part, face) in faces.iter().enumerate() {
        let area = serde_json::to_string(&[face.x, face.y, face.w, face.h]).unwrap_or_default();
        let person = assign(&people, &face.vector, same, (source, path, &area));
        db.execute(
            "INSERT INTO face (path, model, part, content_id, x, y, w, h, score, vector, person)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                path,
                model,
                part as i64,
                content_id,
                face.x as f64,
                face.y as f64,
                face.w as f64,
                face.h as f64,
                face.score as f64,
                blob(&face.vector),
                person
            ],
        )
        .ok()?;
    }
    Some(())
}

fn meaning_dbs() -> Vec<(SourceId, Connection)> {
    let Ok(sources) = Sources::get() else {
        return Vec::new();
    };
    sources
        .list()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|place| {
            let path = sources.dir().join(&place.id.0).join("meaning.db");
            if !file_access::fs::is_file(&path) {
                return None;
            }
            let db = file_access::fs::open_sqlite(path).ok()?;
            tables(&db);
            Some((place.id, db))
        })
        .collect()
}

fn item_at(source: &SourceId, path: &str) -> Option<ItemRef> {
    let place = Sources::get().ok()?.source(source).ok()?;
    Some(match place.local_root() {
        Some(root) => ItemRef::Disk {
            path: sources::store::absolute(root, path).display().to_string(),
        },
        None => ItemRef::Place {
            source: source.0.clone(),
            path: path.to_owned(),
        },
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    id: String,
    name: String,
    hidden: bool,
    count: i64,
    cover: Option<Value>,
    cover_box: Vec<f32>,
}

#[tauri::command]
pub async fn people_list(webview: tauri::Webview) -> Result<Vec<Person>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(|| {
        let people = people_db()?;
        let mut statement = people
            .prepare(
                "SELECT id, name, hidden, count, cover_source, cover_path, cover_box FROM person
                 WHERE count > 0 ORDER BY (name = '') ASC, count DESC",
            )
            .map_err(text)?;
        let rows: Vec<Person> = statement
            .query_map([], |row| {
                let source: String = row.get(4)?;
                let path: String = row.get(5)?;
                let area: String = row.get(6)?;
                Ok(Person {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    hidden: row.get::<_, i64>(2)? != 0,
                    count: row.get(3)?,
                    cover: item_at(&SourceId(source), &path).and_then(|item| shown(&item)),
                    cover_box: serde_json::from_str(&area).unwrap_or_default(),
                })
            })
            .map_err(text)?
            .flatten()
            .collect();
        Ok(rows)
    })
    .await
}

#[tauri::command]
pub async fn people_rename(
    webview: tauri::Webview,
    id: String,
    name: String,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        people_db()?
            .execute(
                "UPDATE person SET name = ?2 WHERE id = ?1",
                params![id, name.trim()],
            )
            .map_err(text)?;
        super::changed();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn people_hide(webview: tauri::Webview, id: String, hidden: bool) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        people_db()?
            .execute(
                "UPDATE person SET hidden = ?2 WHERE id = ?1",
                params![id, hidden as i64],
            )
            .map_err(text)?;
        super::changed();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn people_merge(
    webview: tauri::Webview,
    into: String,
    from: Vec<String>,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let people = people_db()?;
        for other in from.iter().filter(|other| **other != into) {
            for (_, db) in meaning_dbs() {
                let _ = db.execute(
                    "UPDATE face SET person = ?1 WHERE person = ?2",
                    params![into, other],
                );
            }
            let moved: i64 = people
                .query_row("SELECT count FROM person WHERE id = ?1", [other], |row| {
                    row.get(0)
                })
                .optional()
                .map_err(text)?
                .unwrap_or(0);
            people
                .execute(
                    "UPDATE person SET count = count + ?2 WHERE id = ?1",
                    params![into, moved],
                )
                .map_err(text)?;
            people
                .execute("DELETE FROM person WHERE id = ?1", [other])
                .map_err(text)?;
        }
        super::changed();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn people_photos(webview: tauri::Webview, id: String) -> Result<Vec<Value>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let mut out = Vec::new();
        for (source, db) in meaning_dbs() {
            let Ok(mut statement) = db.prepare("SELECT DISTINCT path FROM face WHERE person = ?1")
            else {
                continue;
            };
            let paths: Vec<String> = statement
                .query_map([&id], |row| row.get(0))
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default();
            for path in paths {
                if let Some(found) = item_at(&source, &path).and_then(|item| shown(&item)) {
                    out.push(found);
                }
            }
        }
        Ok(out)
    })
    .await
}

#[tauri::command]
pub async fn faces_delete_all(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::models::turn_off(&app, crate::models::Group::Faces)?;
    crate::files::blocking(|| {
        for (_, db) in meaning_dbs() {
            let _ = db.execute("DELETE FROM face", []);
            let _ = db.execute("VACUUM", []);
        }
        let dir = Sources::get().map_err(text)?.dir().to_path_buf();
        for name in ["people.db", "people.db-wal", "people.db-shm"] {
            let _ = file_access::fs::remove_file(dir.join(name));
        }
        super::changed();
        Ok(())
    })
    .await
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
