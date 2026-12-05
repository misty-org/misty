//! The open models Misty runs on this computer (`models` in the signed registry): text and picture
//! models for search (multilingual-e5-small finds notes and documents by what they mean, SigLIP finds
//! photos by words and names what they show), a captions model, and the voice model everything Misty
//! says aloud is spoken in. None comes with Misty: the person gets one in Explore, which
//! downloads its pinned files from their makers' releases (or the registry's mirror) and checks each
//! against its checksum, and turns it on for its kind. The choice is the device's (`settings_state`,
//! `search:text-model`, `search:picture-model`, `search:captions-model` and `speech:voice-model`). They run in the `misty-agents` worker
//! (`models_runtime`), confined, and never act or chat.
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, Webview};

use crate::app::runtime::MistyRuntime;
use crate::voice::speech::require_person;
use install::download_to;

pub(crate) mod install;

const INSTALL_EVENT: &str = "misty://models-install";
const CHANGED_EVENT: &str = "misty://models-changed";
const COMPLETE: &str = ".complete";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Text,
    Picture,
    Captions,
    Voice,
}

impl Group {
    fn scope(self) -> &'static str {
        match self {
            Group::Text => "search:text-model",
            Group::Picture => "search:picture-model",
            Group::Captions => "search:captions-model",
            Group::Voice => "speech:voice-model",
        }
    }

    const ALL: [(Group, &'static str); 4] = [
        (Group::Text, "text"),
        (Group::Picture, "picture"),
        (Group::Captions, "captions"),
        (Group::Voice, "voice"),
    ];

    fn fits(self, recipe: &models_runtime::Recipe) -> bool {
        match self {
            Group::Text => recipe.text.is_some(),
            Group::Picture => recipe.picture.is_some(),
            Group::Captions => recipe.caption.is_some(),
            Group::Voice => recipe.speech.is_some(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct File {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub mirror: Option<String>,
}

impl File {
    fn download_url(&self) -> &str {
        self.mirror
            .as_deref()
            .filter(|mirror| {
                *mirror == format!("https://registry.mistysys.com/blobs/{}", self.sha256)
            })
            .unwrap_or(&self.url)
    }

    fn name(&self) -> Option<&str> {
        self.url
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty() && !name.contains("..") && !name.contains('\\'))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub source: String,
    pub license: String,
    pub description: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub tasks: Vec<String>,
    pub recipe: models_runtime::Recipe,
    pub package: Vec<File>,
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub dimensions: usize,
    #[serde(default)]
    pub languages: Vec<String>,
    pub disk_mb: u64,
    pub memory_mb: u64,
    #[serde(skip)]
    pub group: Option<Group>,
}

impl Entry {
    fn key(&self) -> String {
        use sha2::{Digest as _, Sha256};
        let mut hasher = Sha256::new();
        for file in &self.package {
            hasher.update(file.sha256.to_ascii_lowercase().as_bytes());
        }
        hex::encode(hasher.finalize()).chars().take(16).collect()
    }

    pub fn dir(&self) -> Option<PathBuf> {
        file_access::paths::misty_shared_dir("models").map(|dir| dir.join(self.key()))
    }

    pub fn installed(&self) -> bool {
        self.dir()
            .is_some_and(|dir| file_access::fs::is_file(dir.join(COMPLETE)))
    }
}

pub const RUNS_HERE: bool = !cfg!(all(target_os = "macos", target_arch = "x86_64"));

pub fn catalog() -> Vec<Entry> {
    if !RUNS_HERE {
        return Vec::new();
    }
    let models = crate::registry::current().models();
    let mut all = Vec::new();
    for (group, name) in Group::ALL {
        let Some(entries) = models.get(name).and_then(serde_json::Value::as_array) else {
            continue;
        };
        all.extend(
            entries
                .iter()
                .filter_map(|entry| serde_json::from_value::<Entry>(entry.clone()).ok())
                .filter(|entry| entry.recipe.problem().is_none() && group.fits(&entry.recipe))
                .map(|mut entry| {
                    entry.group = Some(group);
                    entry
                }),
        );
    }
    all
}

fn entry(id: &str) -> Option<Entry> {
    catalog().into_iter().find(|entry| entry.id == id)
}

fn store(app: &AppHandle) -> database::store::Store {
    app.state::<MistyRuntime>().environment.store()
}

fn read_choice(store: &database::store::Store, group: Group) -> Option<String> {
    let connection = store.connect().ok()?;
    let text: Option<String> = connection
        .query_row(
            "SELECT document FROM settings_state WHERE scope = ?1",
            [group.scope()],
            |row| row.get(0),
        )
        .optional()
        .ok()?;
    serde_json::from_str::<Value>(&text?)
        .ok()?
        .as_str()
        .map(str::to_owned)
}

fn write_choice(
    store: &database::store::Store,
    group: Group,
    id: Option<&str>,
) -> Result<(), String> {
    let connection = store
        .connect()
        .map_err(|_| "Misty couldn't read its settings.".to_string())?;
    let value = id.map_or(Value::Null, |id| Value::String(id.to_owned()));
    connection
        .execute(
            "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
             ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
            params![group.scope(), value.to_string()],
        )
        .map(|_| ())
        .map_err(|_| "Misty couldn't save its settings.".to_string())
}

pub fn in_use_any(app: &AppHandle) -> bool {
    Group::ALL
        .iter()
        .filter(|(group, _)| *group != Group::Voice)
        .any(|(group, _)| in_use(app, *group).is_some())
}

pub struct InUse {
    pub entry: Entry,
    pub dir: PathBuf,
}

pub fn in_use(app: &AppHandle, group: Group) -> Option<InUse> {
    let id = read_choice(&store(app), group)?;
    let entry = entry(&id).filter(|entry| entry.group == Some(group) && entry.installed())?;
    let dir = entry.dir()?;
    Some(InUse { entry, dir })
}

#[derive(Default)]
pub struct ModelsState {
    installing: Mutex<HashMap<String, ()>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelView {
    id: String,
    group: Group,
    name: String,
    maker: String,
    source: String,
    license: String,
    description: String,
    languages: Vec<String>,
    disk_mb: u64,
    memory_mb: u64,
    installed: bool,
    in_use: bool,
    installing: bool,
}

#[tauri::command]
pub fn models_list(app: AppHandle, webview: Webview) -> Result<Vec<ModelView>, String> {
    require_person(&webview)?;
    let store = store(&app);
    let chosen: Vec<Option<String>> = Group::ALL
        .iter()
        .map(|(group, _)| read_choice(&store, *group))
        .collect();
    let installing: Vec<String> = app
        .state::<ModelsState>()
        .installing
        .lock()
        .map(|running| running.keys().cloned().collect())
        .unwrap_or_default();
    Ok(catalog()
        .into_iter()
        .map(|entry| {
            let installed = entry.installed();
            ModelView {
                in_use: installed && chosen.iter().flatten().any(|id| *id == entry.id),
                installing: installing.contains(&entry.id),
                installed,
                group: entry.group.unwrap_or(Group::Text),
                id: entry.id,
                name: entry.name,
                maker: entry.maker,
                source: entry.source,
                license: entry.license,
                description: entry.description,
                languages: entry.languages,
                disk_mb: entry.disk_mb,
                memory_mb: entry.memory_mb,
            }
        })
        .collect())
}

#[tauri::command]
pub async fn models_install(app: AppHandle, webview: Webview, id: String) -> Result<(), String> {
    require_person(&webview)?;
    let entry = entry(&id).ok_or_else(|| "Misty doesn't know that model.".to_string())?;
    {
        let state = app.state::<ModelsState>();
        let mut installing = state.installing.lock().map_err(|_| "Busy.".to_string())?;
        if installing.contains_key(&id) {
            return Ok(());
        }
        installing.insert(id.clone(), ());
    }
    let owner = webview.label().to_string();
    let result = if entry.installed() {
        Ok(())
    } else {
        install(&app, &owner, &entry).await
    };
    if let Ok(mut installing) = app.state::<ModelsState>().installing.lock() {
        installing.remove(&id);
    }
    if result.is_ok() {
        if let Some(group) = entry.group {
            if read_choice(&store(&app), group).is_none() {
                let _ = write_choice(&store(&app), group, Some(&id));
            }
        }
    }
    let payload = match &result {
        Ok(()) => json!({ "id": id, "phase": "done" }),
        Err(error) => json!({ "id": id, "phase": "failed", "error": error }),
    };
    let _ = app.emit_to(owner.as_str(), INSTALL_EVENT, payload);
    let _ = app.emit(CHANGED_EVENT, ());
    if result.is_ok() {
        crate::sources_app::meaning::models_changed();
    }
    result
}

async fn install(app: &AppHandle, owner: &str, entry: &Entry) -> Result<(), String> {
    let dir = entry
        .dir()
        .ok_or_else(|| "Misty has no folder for models.".to_string())?;
    if file_access::fs::exists(&dir) {
        file_access::fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
    }
    file_access::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let total: u64 = entry.package.iter().map(|file| file.size).sum();
    let mut done = 0u64;
    let mut fetched: HashMap<String, PathBuf> = HashMap::new();
    for file in &entry.package {
        let name = file
            .name()
            .ok_or_else(|| "That model's address isn't one Misty can use.".to_string())?;
        let checksum = file.sha256.to_ascii_lowercase();
        if let Some(same) = fetched.get(&checksum) {
            let target = dir.join(name);
            if file_access::fs::hard_link(same, &target).is_err() {
                file_access::fs::copy(same, &target).map_err(|error| error.to_string())?;
            }
            done += file.size;
            continue;
        }
        let partial = dir.join(format!("{name}.partial"));
        let before = done;
        let progress = |received: u64, _: u64| {
            let _ = app.emit_to(
                owner,
                INSTALL_EVENT,
                json!({ "id": entry.id, "received": before + received, "total": total }),
            );
        };
        let hash = match download_to(file.download_url(), &partial, file.size, &progress).await {
            Ok(hash) => hash,
            Err(error) => {
                let _ = file_access::fs::remove_dir_all(&dir);
                return Err(error);
            }
        };
        if !hash.eq_ignore_ascii_case(&file.sha256) {
            let _ = file_access::fs::remove_dir_all(&dir);
            return Err(
                "The download didn't match its published checksum, so it was thrown away. Try again."
                    .into(),
            );
        }
        file_access::fs::rename(&partial, dir.join(name)).map_err(|error| error.to_string())?;
        fetched.insert(checksum, dir.join(name));
        done += file.size;
    }
    file_access::fs::write(dir.join(COMPLETE), entry.key().as_bytes())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn models_remove(app: AppHandle, webview: Webview, id: String) -> Result<(), String> {
    require_person(&webview)?;
    let entry = entry(&id).ok_or_else(|| "Misty doesn't know that model.".to_string())?;
    if let Some(group) = entry.group {
        if read_choice(&store(&app), group).as_deref() == Some(id.as_str()) {
            write_choice(&store(&app), group, None)?;
        }
    }
    if let Some(dir) = entry.dir().filter(|dir| file_access::fs::exists(dir)) {
        file_access::fs::remove_dir_all(dir).map_err(|error| error.to_string())?;
    }
    let _ = app.emit(CHANGED_EVENT, ());
    crate::sources_app::meaning::models_changed();
    Ok(())
}

#[tauri::command]
pub fn models_use(
    app: AppHandle,
    webview: Webview,
    group: Group,
    id: Option<String>,
) -> Result<(), String> {
    require_person(&webview)?;
    if let Some(id) = &id {
        let entry = entry(id).ok_or_else(|| "Misty doesn't know that model.".to_string())?;
        if entry.group != Some(group) {
            return Err("That model isn't for this kind of search.".into());
        }
        if !entry.installed() {
            return Err("Get the model first.".into());
        }
    }
    write_choice(&store(&app), group, id.as_deref())?;
    let _ = app.emit(CHANGED_EVENT, ());
    crate::sources_app::meaning::models_changed();
    Ok(())
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
