//! Search by meaning over places marked for content, on the text and picture models the person
//! turned on in Explore (`crate::models`). The content job hands each text it reads and each picture
//! (`sources::meaning`); one worker thread cuts a text into passages and embeds them, and embeds a
//! picture once per content id, in the `misty-models` helper, keeping the vectors in the place's own
//! `meaning.db` beside its `source.db`, under the model they came from. Search embeds what was
//! typed and ranks by cosine over every vector, brute force; a model turned off or changed leaves
//! its vectors unread, and they are dropped when the place is read again. Placeholders never reach
//! here: the content job skips them.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex, OnceLock};

use rusqlite::{params, Connection};
use serde_json::Value;
use sources::{content_index::Hit, meaning, SourceId, Sources};

use super::people;
use crate::models::{self, Group};

const PASSAGE: usize = 900;
const MOST_PASSAGES: usize = 200;
const BATCH: usize = 16;
const SNIPPET: usize = 180;
const LABELS: &[&str] = &[
    "person",
    "people",
    "child",
    "baby",
    "dog",
    "cat",
    "bird",
    "horse",
    "beach",
    "sea",
    "lake",
    "river",
    "mountain",
    "forest",
    "tree",
    "flower",
    "garden",
    "snow",
    "sunset",
    "sky",
    "city",
    "street",
    "building",
    "house",
    "room",
    "kitchen",
    "food",
    "drink",
    "car",
    "bicycle",
    "boat",
    "airplane",
    "train",
    "road",
    "bridge",
    "park",
    "party",
    "wedding",
    "concert",
    "sport",
    "game",
    "screenshot",
    "document",
    "receipt",
    "whiteboard",
    "drawing",
    "map",
    "chart",
    "text",
    "computer",
    "phone",
    "book",
    "painting",
    "night",
    "selfie",
    "group photo",
    "landscape",
    "animal",
    "toy",
];

enum Work {
    Text {
        source: SourceId,
        path: String,
        content_id: Option<String>,
        text: String,
    },
    Picture {
        source: SourceId,
        path: String,
        name: String,
        content_id: Option<String>,
        bytes: Vec<u8>,
    },
    Changed,
}

static WORK: OnceLock<Mutex<mpsc::Sender<Work>>> = OnceLock::new();
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

fn send(work: Work) {
    if let Some(sender) = WORK.get() {
        if let Ok(sender) = sender.lock() {
            let _ = sender.send(work);
        }
    }
}

pub fn start(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
    let (sender, receiver) = mpsc::channel();
    if WORK.set(Mutex::new(sender)).is_err() {
        return;
    }
    let worker = app.clone();
    std::thread::spawn(move || work(&worker, receiver));
    meaning::set_embedder(|found| match found.read {
        meaning::Read::Text(text) => send(Work::Text {
            source: found.source.clone(),
            path: found.path.to_owned(),
            content_id: found.content_id.map(str::to_owned),
            text: text.to_owned(),
        }),
        meaning::Read::Picture(bytes) => send(Work::Picture {
            source: found.source.clone(),
            path: found.path.to_owned(),
            name: found.name.to_owned(),
            content_id: found.content_id.map(str::to_owned),
            bytes: bytes.to_vec(),
        }),
    });
    note_reading(app);
}

fn note_reading(app: &tauri::AppHandle) {
    let pictures = [Group::Picture, Group::Faces, Group::Captions]
        .into_iter()
        .any(|group| models::in_use(app, group).is_some());
    meaning::set_reading(models::in_use(app, Group::Text).is_some(), pictures);
}

pub fn models_changed() {
    let Some(app) = APP.get() else {
        return;
    };
    note_reading(app);
    send(Work::Changed);
    std::thread::spawn(meaning::read_again);
}

struct Loaded {
    key: String,
    same: f32,
    client: models_runtime::ModelsClient,
}

fn load(app: &tauri::AppHandle, group: Group, kept: &mut Option<Loaded>) -> Option<()> {
    let Some(chosen) = models::in_use(app, group) else {
        *kept = None;
        return None;
    };
    let key = chosen.entry.id.clone();
    if kept.as_ref().is_some_and(|loaded| loaded.key == key) {
        return Some(());
    }
    let client =
        models_runtime::ModelsClient::start(&chosen.dir, &chosen.entry.recipe, &chosen.entry.files)
            .ok()?;
    let same = chosen
        .entry
        .recipe
        .faces
        .as_ref()
        .map_or(0.363, |faces| faces.same);
    *kept = Some(Loaded { key, same, client });
    Some(())
}

fn work(app: &tauri::AppHandle, receiver: mpsc::Receiver<Work>) {
    let mut text: Option<Loaded> = None;
    let mut pictures: Option<Loaded> = None;
    let mut faces: Option<Loaded> = None;
    let mut captions: Option<Loaded> = None;
    while let Ok(next) = receiver.recv() {
        match next {
            Work::Changed => {
                text = None;
                pictures = None;
                faces = None;
                captions = None;
            }
            Work::Text {
                source,
                path,
                content_id,
                text: body,
            } => {
                if load(app, Group::Text, &mut text).is_none() {
                    continue;
                }
                if let Some(loaded) = text.as_mut() {
                    let _ = embed_text(loaded, &source, &path, content_id.as_deref(), &body);
                }
            }
            Work::Picture {
                source,
                path,
                name,
                content_id,
                bytes,
            } => {
                let seen = load(app, Group::Picture, &mut pictures).is_some();
                let describe = load(app, Group::Captions, &mut captions).is_some();
                let find = load(app, Group::Faces, &mut faces).is_some();
                if !seen && !describe && !find {
                    continue;
                }
                let Some(db) = open(&source) else {
                    continue;
                };
                people::tables(&db);
                let Some(staged) = stage(&name, &bytes) else {
                    continue;
                };
                let content_id = content_id.as_deref();
                if let Some(loaded) = pictures.as_mut() {
                    let _ = embed_picture(loaded, &db, &path, content_id, &staged);
                }
                if let Some(loaded) = captions.as_mut() {
                    let key = loaded.key.clone();
                    let _ = people::describe(
                        &db,
                        &mut loaded.client,
                        &key,
                        &source,
                        &path,
                        &name,
                        content_id,
                        &staged,
                    );
                }
                if let Some(loaded) = faces.as_mut() {
                    let key = loaded.key.clone();
                    let same = loaded.same;
                    let _ = people::find_faces(
                        &db,
                        &mut loaded.client,
                        &key,
                        same,
                        &source,
                        &path,
                        content_id,
                        &staged,
                    );
                }
                let _ = file_access::fs::remove_file(&staged);
            }
        }
    }
}

fn open(source: &SourceId) -> Option<Connection> {
    let sources = Sources::get().ok()?;
    let db = file_access::fs::open_sqlite(sources.dir().join(&source.0).join("meaning.db")).ok()?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS passage (
            path TEXT NOT NULL, part INTEGER NOT NULL, model TEXT NOT NULL,
            content_id TEXT, snippet TEXT NOT NULL, vector BLOB NOT NULL,
            PRIMARY KEY (path, part, model));
         CREATE TABLE IF NOT EXISTS picture (
            path TEXT NOT NULL, model TEXT NOT NULL, content_id TEXT,
            labels TEXT NOT NULL DEFAULT '[]', vector BLOB NOT NULL,
            PRIMARY KEY (path, model));
         CREATE INDEX IF NOT EXISTS picture_content ON picture (content_id, model);",
    )
    .ok()?;
    Some(db)
}

fn passages(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for paragraph in text
        .split("\n\n")
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        if !current.is_empty() && current.len() + paragraph.len() > PASSAGE {
            parts.push(std::mem::take(&mut current));
        }
        if paragraph.len() > PASSAGE {
            let mut rest = paragraph;
            while !rest.is_empty() {
                let mut cut = rest.len().min(PASSAGE);
                while !rest.is_char_boundary(cut) {
                    cut -= 1;
                }
                parts.push(rest[..cut].to_owned());
                rest = &rest[cut..];
            }
            continue;
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(paragraph);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts.truncate(MOST_PASSAGES);
    parts
}

fn snippet(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(SNIPPET).collect()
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

fn embed_text(
    loaded: &mut Loaded,
    source: &SourceId,
    path: &str,
    content_id: Option<&str>,
    text: &str,
) -> Option<()> {
    let parts = passages(text);
    let mut vectors = Vec::with_capacity(parts.len());
    for batch in parts.chunks(BATCH) {
        vectors.extend(loaded.client.embed_text(batch, false).ok()?);
    }
    let mut db = open(source)?;
    let writing = db.transaction().ok()?;
    writing
        .execute(
            "DELETE FROM passage WHERE path = ?1 AND model = ?2",
            params![path, loaded.key],
        )
        .ok()?;
    for (part, (body, vector)) in parts.iter().zip(vectors).enumerate() {
        writing
            .execute(
                "INSERT INTO passage (path, part, model, content_id, snippet, vector)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    path,
                    part as i64,
                    loaded.key,
                    content_id,
                    snippet(body),
                    blob(&vector)
                ],
            )
            .ok()?;
    }
    writing.commit().ok()
}

fn staging() -> Option<PathBuf> {
    let dir = Sources::get().ok()?.dir().join("meaning-staging");
    file_access::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn stage(name: &str, bytes: &[u8]) -> Option<PathBuf> {
    let extension = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("img");
    let staged = staging()?.join(format!("{}.{extension}", uuid::Uuid::new_v4().simple()));
    file_access::fs::write(&staged, bytes).ok()?;
    Some(staged)
}

fn embed_picture(
    loaded: &mut Loaded,
    db: &Connection,
    path: &str,
    content_id: Option<&str>,
    staged: &Path,
) -> Option<()> {
    if let Some(content_id) = content_id {
        let copied = db
            .execute(
                "INSERT OR REPLACE INTO picture (path, model, content_id, labels, vector)
                 SELECT ?1, model, content_id, labels, vector FROM picture
                 WHERE content_id = ?2 AND model = ?3 AND path != ?1 LIMIT 1",
                params![path, content_id, loaded.key],
            )
            .ok()?;
        if copied > 0 {
            return Some(());
        }
    }
    let vector = loaded.client.embed_picture(staged);
    let labels: Vec<String> = LABELS.iter().map(|label| (*label).to_owned()).collect();
    let named = loaded.client.label(staged, &labels, 3).unwrap_or_default();
    let vector = vector.ok()?;
    let labels: Vec<&str> = named.iter().map(|(label, _)| label.as_str()).collect();
    db.execute(
        "INSERT OR REPLACE INTO picture (path, model, content_id, labels, vector)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            path,
            loaded.key,
            content_id,
            serde_json::to_string(&labels).unwrap_or_else(|_| "[]".into()),
            blob(&vector)
        ],
    )
    .ok()?;
    Some(())
}

fn dot(left: &[f32], right: &[f32]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

fn ranked(
    source: &SourceId,
    model: &str,
    query: &[f32],
    pictures: bool,
    limit: usize,
) -> Vec<(f32, String, String)> {
    let Some(db) = open(source) else {
        return Vec::new();
    };
    let sql = if pictures {
        "SELECT path, labels, vector FROM picture WHERE model = ?1"
    } else {
        "SELECT path, snippet, vector FROM passage WHERE model = ?1"
    };
    let Ok(mut statement) = db.prepare(sql) else {
        return Vec::new();
    };
    let rows = statement.query_map([model], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Vec<u8>>(2)?,
        ))
    });
    let Ok(rows) = rows else {
        return Vec::new();
    };
    let mut best: BTreeMap<String, (f32, String)> = BTreeMap::new();
    for (path, text, vector) in rows.flatten() {
        let score = dot(query, &unblob(&vector));
        let text = if pictures {
            serde_json::from_str::<Vec<String>>(&text)
                .map(|labels| labels.join(", "))
                .unwrap_or_default()
        } else {
            text
        };
        let keep = best.get(&path).is_none_or(|(kept, _)| score > *kept);
        if keep {
            best.insert(path, (score, text));
        }
    }
    let mut found: Vec<(f32, String, String)> = best
        .into_iter()
        .map(|(path, (score, text))| (score, path, text))
        .collect();
    found.sort_by(|left, right| right.0.total_cmp(&left.0));
    found.truncate(limit);
    found
}

fn embed_query(app: &tauri::AppHandle, group: Group, query: &str) -> Option<(String, Vec<f32>)> {
    let mut loaded = None;
    load(app, group, &mut loaded)?;
    let mut loaded = loaded?;
    let vector = loaded
        .client
        .embed_text(&[query.to_owned()], true)
        .ok()?
        .into_iter()
        .next()?;
    Some((loaded.key, vector))
}

pub fn hits(
    app: &tauri::AppHandle,
    query: &str,
    source: Option<&str>,
    limit: usize,
) -> Result<Vec<Hit>, String> {
    let sources = Sources::get().map_err(|error| error.to_string())?;
    let all = sources.list().map_err(|error| error.to_string())?;
    let places: Vec<SourceId> = all
        .iter()
        .filter(|place| place.contents && source.is_none_or(|only| only == place.id.0))
        .map(|place| place.id.clone())
        .collect();
    let mut hits: Vec<(bool, f32, SourceId, String, String)> = Vec::new();
    for (group, pictures) in [(Group::Text, false), (Group::Picture, true)] {
        let Some((model, vector)) = embed_query(app, group, query) else {
            continue;
        };
        for place in &places {
            for (score, path, text) in ranked(place, &model, &vector, pictures, limit) {
                hits.push((pictures, score, place.clone(), path, text));
            }
        }
    }
    hits.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| right.1.total_cmp(&left.1))
    });
    Ok(hits
        .into_iter()
        .take(limit)
        .map(|(_, score, place, path, text)| Hit {
            name: path.rsplit('/').next().unwrap_or(&path).to_owned(),
            source: place.0,
            path,
            score,
            snippet: text,
            at_ms: None,
        })
        .collect())
}

pub fn search(
    app: &tauri::AppHandle,
    query: &str,
    source: Option<&str>,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let sources = Sources::get().map_err(|error| error.to_string())?;
    let all = sources.list().map_err(|error| error.to_string())?;
    Ok(hits(app, query, source, limit)?
        .into_iter()
        .filter_map(|hit| super::found_item(sources, &all, hit))
        .collect())
}

fn labels_of(source: &SourceId, path: &str, model: &str) -> Vec<String> {
    let Some(db) = open(source) else {
        return Vec::new();
    };
    db.query_row(
        "SELECT labels FROM picture WHERE path = ?1 AND model = ?2",
        params![path, model],
        |row| row.get::<_, String>(0),
    )
    .ok()
    .and_then(|text| serde_json::from_str(&text).ok())
    .unwrap_or_default()
}

#[tauri::command]
pub async fn sources_picture_labels(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    path: String,
    source: Option<String>,
) -> Result<Vec<String>, String> {
    crate::project::person_window(&webview)?;
    let Some(model) = models::in_use(&app, Group::Picture).map(|chosen| chosen.entry.id) else {
        return Ok(Vec::new());
    };
    tauri::async_runtime::spawn_blocking(move || {
        let sources = Sources::get().map_err(|error| error.to_string())?;
        let found = match source {
            Some(source) => Some((SourceId(source), path)),
            None => {
                let full = PathBuf::from(&path);
                sources
                    .list()
                    .map_err(|error| error.to_string())?
                    .iter()
                    .find_map(|place| {
                        let root = place.local_root()?;
                        let relative = sources::store::relative(root, &full)?;
                        Some((place.id.clone(), relative))
                    })
            }
        };
        Ok(found
            .map(|(source, path)| labels_of(&source, &path, &model))
            .unwrap_or_default())
    })
    .await
    .map_err(|_| "The labels couldn't be read.".to_string())?
}

pub fn app() -> Option<&'static tauri::AppHandle> {
    APP.get()
}

#[tauri::command]
pub async fn sources_meaning_search(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    query: String,
    source: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    crate::project::person_window(&webview)?;
    let limit = limit.unwrap_or(30).clamp(1, 100);
    tauri::async_runtime::spawn_blocking(move || search(&app, &query, source.as_deref(), limit))
        .await
        .map_err(|_| "The search stopped.".to_string())?
}
