//! Albums: pictures and videos the person gathers from any place (this computer, drives, cloud
//! storage, other computers) under one name, kept on this computer in `albums.db` beside the
//! places' stores, so a backup carries them. An item is its place and path, with its content id
//! when one is known, so an item that moved or was renamed is found again by its content. The map
//! lists every picture and video whose place read a location for it.
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sources::{SourceId, Sources};

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn open() -> Result<Connection, String> {
    let dir = Sources::get().map_err(text)?.dir().to_path_buf();
    let db = file_access::fs::open_sqlite(dir.join("albums.db")).map_err(text)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS album (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, created_at INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS item (
            album TEXT NOT NULL, kind TEXT NOT NULL, source TEXT NOT NULL DEFAULT '',
            path TEXT NOT NULL, content_id TEXT, added_at INTEGER NOT NULL,
            PRIMARY KEY (album, kind, source, path));",
    )
    .map_err(text)?;
    Ok(db)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ItemRef {
    Disk { path: String },
    Place { source: String, path: String },
}

impl ItemRef {
    fn parts(&self) -> (&'static str, &str, &str) {
        match self {
            ItemRef::Disk { path } => ("disk", "", path),
            ItemRef::Place { source, path } => ("place", source, path),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumView {
    id: String,
    name: String,
    count: u64,
    cover: Option<ItemRef>,
}

fn content_id_of(item: &ItemRef) -> Option<String> {
    let sources = Sources::get().ok()?;
    let (source, path) = match item {
        ItemRef::Place { source, path } => (SourceId(source.clone()), path.clone()),
        ItemRef::Disk { path } => {
            let full = std::path::PathBuf::from(path);
            sources.list().ok()?.into_iter().find_map(|place| {
                let root = place.local_root()?;
                let relative = sources::store::relative(root, &full)?;
                Some((place.id.clone(), relative))
            })?
        }
    };
    sources.store(&source).ok()?.get(&path).ok()??.content_id
}

fn item_of(kind: &str, source: String, path: String) -> ItemRef {
    if kind == "disk" {
        ItemRef::Disk { path }
    } else {
        ItemRef::Place { source, path }
    }
}

fn views(db: &Connection) -> Result<Vec<AlbumView>, String> {
    let mut statement = db
        .prepare(
            "SELECT album.id, album.name, COUNT(item.path),
                (SELECT kind FROM item i WHERE i.album = album.id ORDER BY added_at DESC LIMIT 1),
                (SELECT source FROM item i WHERE i.album = album.id ORDER BY added_at DESC LIMIT 1),
                (SELECT path FROM item i WHERE i.album = album.id ORDER BY added_at DESC LIMIT 1)
             FROM album LEFT JOIN item ON item.album = album.id
             GROUP BY album.id ORDER BY album.name COLLATE NOCASE",
        )
        .map_err(text)?;
    let rows = statement
        .query_map([], |row| {
            let kind: Option<String> = row.get(3)?;
            let cover = kind.map(|kind| {
                item_of(
                    &kind,
                    row.get::<_, Option<String>>(4)
                        .ok()
                        .flatten()
                        .unwrap_or_default(),
                    row.get::<_, Option<String>>(5)
                        .ok()
                        .flatten()
                        .unwrap_or_default(),
                )
            });
            Ok(AlbumView {
                id: row.get(0)?,
                name: row.get(1)?,
                count: row.get::<_, i64>(2)?.max(0) as u64,
                cover,
            })
        })
        .map_err(text)?;
    Ok(rows.flatten().collect())
}

#[tauri::command]
pub async fn albums_list(webview: tauri::Webview) -> Result<Vec<AlbumView>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(list).await
}

pub(crate) fn list() -> Result<Vec<AlbumView>, String> {
    views(&open()?)
}

fn clean_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err("An album's name is 1 to 100 characters.".into());
    }
    Ok(name.to_owned())
}

#[tauri::command]
pub async fn albums_create(webview: tauri::Webview, name: String) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let name = clean_name(&name)?;
    crate::files::blocking(move || create(name)).await
}

pub(crate) fn create(name: String) -> Result<String, String> {
    let id = format!("alb_{}", uuid::Uuid::new_v4().simple());
    open()?
        .execute(
            "INSERT INTO album (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![id, name, now_ms()],
        )
        .map_err(text)?;
    super::changed();
    Ok(id)
}

#[tauri::command]
pub async fn albums_rename(
    webview: tauri::Webview,
    id: String,
    name: String,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let name = clean_name(&name)?;
    crate::files::blocking(move || rename(id, name)).await
}

pub(crate) fn rename(id: String, name: String) -> Result<(), String> {
    open()?
        .execute(
            "UPDATE album SET name = ?2 WHERE id = ?1",
            params![id, name],
        )
        .map_err(text)?;
    super::changed();
    Ok(())
}

#[tauri::command]
pub async fn albums_delete(webview: tauri::Webview, id: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || delete(id)).await
}

pub(crate) fn delete(id: String) -> Result<(), String> {
    let mut db = open()?;
    let deleting = db.transaction().map_err(text)?;
    deleting
        .execute("DELETE FROM item WHERE album = ?1", [&id])
        .map_err(text)?;
    deleting
        .execute("DELETE FROM album WHERE id = ?1", [&id])
        .map_err(text)?;
    deleting.commit().map_err(text)?;
    super::changed();
    Ok(())
}

#[tauri::command]
pub async fn albums_add(
    webview: tauri::Webview,
    id: String,
    items: Vec<ItemRef>,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || add(id, items)).await
}

pub(crate) fn add(id: String, items: Vec<ItemRef>) -> Result<(), String> {
    let db = open()?;
    let known: Option<String> = db
        .query_row("SELECT id FROM album WHERE id = ?1", [&id], |row| {
            row.get(0)
        })
        .optional()
        .map_err(text)?;
    if known.is_none() {
        return Err("That album isn't there any more.".into());
    }
    for item in &items {
        let (kind, source, path) = item.parts();
        db.execute(
            "INSERT OR IGNORE INTO item (album, kind, source, path, content_id, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, kind, source, path, content_id_of(item), now_ms()],
        )
        .map_err(text)?;
    }
    super::changed();
    Ok(())
}

#[tauri::command]
pub async fn albums_remove(
    webview: tauri::Webview,
    id: String,
    items: Vec<ItemRef>,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || remove(id, items)).await
}

pub(crate) fn remove(id: String, items: Vec<ItemRef>) -> Result<(), String> {
    let db = open()?;
    for item in &items {
        let (kind, source, path) = item.parts();
        db.execute(
            "DELETE FROM item WHERE album = ?1 AND kind = ?2 AND source = ?3 AND path = ?4",
            params![id, kind, source, path],
        )
        .map_err(text)?;
    }
    super::changed();
    Ok(())
}

pub(crate) fn shown(item: &ItemRef) -> Option<Value> {
    match item {
        ItemRef::Disk { path } => {
            let entry = crate::files::entry::entry_for(std::path::Path::new(path)).ok()?;
            Some(json!({ "kind": "disk", "entry": entry }))
        }
        ItemRef::Place { source, path } => {
            let sources = Sources::get().ok()?;
            let kept = sources.source(&SourceId(source.clone())).ok()?;
            let record = sources.store(&kept.id).ok()?.get(path).ok()??;
            Some(json!({
                "kind": "source",
                "source": source,
                "writable": matches!(kept.origin, sources::Origin::Cloud { .. } | sources::Origin::Computer { .. }),
                "stat": {
                    "path": record.path,
                    "name": record.name,
                    "folder": record.folder,
                    "size": record.size,
                    "modified": record.modified,
                },
            }))
        }
    }
}

fn found_again(content_id: &str) -> Option<ItemRef> {
    let copies = sources::copies::copies_of(content_id).ok()?;
    let sources = Sources::get().ok()?;
    copies.into_iter().find_map(|copy| {
        let place = sources.source(&SourceId(copy.source.clone())).ok()?;
        Some(match place.local_root() {
            Some(root) => ItemRef::Disk {
                path: sources::store::absolute(root, &copy.path)
                    .display()
                    .to_string(),
            },
            None => ItemRef::Place {
                source: copy.source,
                path: copy.path,
            },
        })
    })
}

#[tauri::command]
pub async fn albums_items(webview: tauri::Webview, id: String) -> Result<Vec<Value>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || items(id)).await
}

pub(crate) fn items(id: String) -> Result<Vec<Value>, String> {
    let db = open()?;
    let mut statement = db
        .prepare(
            "SELECT kind, source, path, content_id FROM item WHERE album = ?1
             ORDER BY added_at DESC",
        )
        .map_err(text)?;
    let rows: Vec<(String, String, String, Option<String>)> = statement
        .query_map([&id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .map_err(text)?
        .flatten()
        .collect();
    let mut out = Vec::new();
    for (kind, source, path, content_id) in rows {
        let item = item_of(&kind, source, path);
        if let Some(found) = shown(&item) {
            out.push(found);
            continue;
        }
        let Some(moved) = content_id.as_deref().and_then(found_again) else {
            continue;
        };
        if let Some(found) = shown(&moved) {
            let (old_kind, old_source, old_path) = item.parts();
            let (kind, source, path) = moved.parts();
            let _ = db.execute(
                "UPDATE OR IGNORE item SET kind = ?5, source = ?6, path = ?7
                 WHERE album = ?1 AND kind = ?2 AND source = ?3 AND path = ?4",
                params![id, old_kind, old_source, old_path, kind, source, path],
            );
            out.push(found);
        }
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Located {
    item: Value,
    latitude: f64,
    longitude: f64,
    taken: Option<i64>,
}

#[tauri::command]
pub async fn photos_on_map(webview: tauri::Webview) -> Result<Vec<Located>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(on_map).await
}

pub(crate) fn on_map() -> Result<Vec<Located>, String> {
    let sources = Sources::get().map_err(text)?;
    let mut out = Vec::new();
    for place in sources.list().map_err(text)? {
        let Ok(store) = sources.store(&place.id) else {
            continue;
        };
        for (record, latitude, longitude, taken) in store.located(20_000).unwrap_or_default() {
            let item = match place.local_root() {
                Some(root) => ItemRef::Disk {
                    path: sources::store::absolute(root, &record.path)
                        .display()
                        .to_string(),
                },
                None => ItemRef::Place {
                    source: place.id.0.clone(),
                    path: record.path.clone(),
                },
            };
            if let Some(item) = shown(&item) {
                out.push(Located {
                    item,
                    latitude,
                    longitude,
                    taken,
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "albums_tests.rs"]
mod albums_tests;
