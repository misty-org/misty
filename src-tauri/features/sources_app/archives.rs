//! Archives of what the person keeps, and backups of what Misty keeps. Export writes a folder from
//! any place (this computer, a drive, cloud storage, another computer) into one `.zip` with
//! `misty-export.json` beside its files, saying each file's tags and modified time; Files'
//! Extract reads that manifest back (`restore_manifest`). A backup is Misty's own data, never the
//! person's files and never a secret: the places and their stores (`sources.db`, each place's
//! `source.db` and `meaning.db`, albums and people), the version store when asked, and this
//! device's settings rows, each database copied whole with `VACUUM INTO`. Restoring stages a
//! backup and puts it in place the next time Misty starts, before anything opens those files.
use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use jobs::{Job, JobContext, JobError, JobFuture, Unit};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sources::{bytes, store, SourceId, Sources};
use tauri::Manager;
use zip::write::SimpleFileOptions;

use crate::files::transfer::{Failure, TransferResult};

pub(crate) const MANIFEST: &str = "misty-export.json";
const BACKUP_FORMAT: u64 = 1;
const BACKUP_MANIFEST: &str = "misty-backup.json";
const KEEP_BACKUPS: usize = 7;
const CHUNK: u64 = 4 * 1024 * 1024;
const SETTINGS_SCOPE: &str = "files:backups";
const PENDING: &str = "restore-pending";

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H.%M").to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ExportFrom {
    Disk { path: String },
    Place { source: String, path: String },
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ExportJob {
    from: ExportFrom,
    to: String,
    name: String,
}

#[derive(Serialize)]
struct ManifestFile {
    path: String,
    modified: i64,
    tags: Vec<String>,
}

fn reader_of(
    from: &ExportFrom,
) -> Result<(std::sync::Arc<dyn bytes::ByteProvider>, String, String), String> {
    match from {
        ExportFrom::Disk { path } => {
            let full = crate::files::asked_path(path)?;
            let parent = full
                .parent()
                .ok_or("That folder has no parent.")?
                .to_path_buf();
            let name = crate::files::display_name(&full);
            Ok((
                std::sync::Arc::new(bytes::Local::new(&parent)),
                name.clone(),
                name,
            ))
        }
        ExportFrom::Place { source, path } => {
            let sources = Sources::get().map_err(text)?;
            let kept = sources.source(&SourceId(source.clone())).map_err(text)?;
            let provider =
                bytes::provider_for(&kept, &sources.dir().join("cache")).map_err(text)?;
            let clean = path.trim_matches('/').to_owned();
            let name = if clean.is_empty() {
                kept.name.clone()
            } else {
                store::name_of(&clean).to_owned()
            };
            Ok((provider, clean, name))
        }
    }
}

fn tags_of(from: &ExportFrom, relative: &str) -> Vec<String> {
    match from {
        ExportFrom::Disk { path } => {
            let full = Path::new(path)
                .parent()
                .map(|parent| store::absolute(parent, relative))
                .unwrap_or_default();
            crate::files::tags::read_tags(&full)
                .into_iter()
                .map(|tag| tag.name)
                .collect()
        }
        ExportFrom::Place { source, .. } => Sources::get()
            .ok()
            .and_then(|sources| sources.store(&SourceId(source.clone())).ok())
            .and_then(|kept| kept.tags_under(store::parent_of(relative)).ok())
            .map(|tags| {
                tags.into_iter()
                    .filter(|(path, _)| path == relative)
                    .map(|(_, tag)| tag.name)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

impl ExportJob {
    async fn work(&mut self, cx: &JobContext) -> Result<Value, JobError> {
        let fail = |error: String| JobError::failed(error);
        let (reader, root, name) = reader_of(&self.from).map_err(fail)?;
        let mut files = Vec::new();
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            cx.check()?;
            for stat in reader
                .list(&folder)
                .await
                .map_err(|error| fail(text(error)))?
            {
                if stat.name.starts_with(".misty-") {
                    continue;
                }
                if stat.folder {
                    folders.push(stat.path.clone());
                } else {
                    files.push(stat);
                }
            }
        }
        cx.set_total(files.iter().map(|stat| stat.size).sum(), Unit::Bytes);
        let to = crate::files::asked_path(&self.to).map_err(fail)?;
        let target = crate::files::archive::free_name(&to, &format!("{name}.zip"));
        let file = file_access::fs::File::create(&target).map_err(|error| fail(text(error)))?;
        let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let strip = |path: &str| -> String {
            let inside = path
                .strip_prefix(&root)
                .unwrap_or(path)
                .trim_start_matches('/')
                .to_owned();
            format!("{name}/{inside}")
        };
        let mut listed = Vec::new();
        let mut failed = Vec::new();
        for stat in &files {
            cx.check()?;
            let entry = strip(&stat.path);
            let copied: Result<(), String> = async {
                zip.start_file(entry.clone(), options).map_err(text)?;
                let mut at = 0u64;
                while at < stat.size {
                    let chunk = reader
                        .read_range(&stat.path, at, CHUNK.min(stat.size - at))
                        .await
                        .map_err(text)?;
                    if chunk.is_empty() {
                        break;
                    }
                    zip.write_all(&chunk).map_err(text)?;
                    at += chunk.len() as u64;
                    cx.advance(chunk.len() as u64, Some(&stat.name));
                }
                Ok(())
            }
            .await;
            match copied {
                Ok(()) => listed.push(ManifestFile {
                    path: entry,
                    modified: stat.modified,
                    tags: tags_of(&self.from, &stat.path),
                }),
                Err(error) => failed.push(Failure {
                    path: stat.path.clone(),
                    error,
                }),
            }
        }
        let manifest = json!({ "format": 1, "madeBy": "Misty", "name": name, "files": listed });
        zip.start_file(MANIFEST, options)
            .map_err(|error| fail(text(error)))?;
        zip.write_all(manifest.to_string().as_bytes())
            .map_err(|error| fail(text(error)))?;
        zip.finish().map_err(|error| fail(text(error)))?;
        let result = TransferResult {
            created: vec![target.display().to_string()],
            failed,
            cancelled: false,
        };
        serde_json::to_value(&result).map_err(JobError::failed)
    }
}

impl Job for ExportJob {
    const KIND: &'static str = "files.export";
    const RESUMABLE: bool = false;
    const MAX_RUNNING: usize = 2;

    fn label(&self) -> String {
        format!("Exporting \u{201c}{}\u{201d}", self.name)
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(self.work(cx))
    }
}

#[tauri::command]
pub async fn files_export(
    webview: tauri::Webview,
    from: ExportFrom,
    to: String,
    op_id: String,
) -> Result<TransferResult, String> {
    crate::project::person_window(&webview)?;
    let (_, _, name) = reader_of(&from)?;
    crate::files::asked_path(&to)?;
    crate::files::jobs::run_transfer(&op_id, ExportJob { from, to, name }).await
}

fn finder_color(name: &str) -> u8 {
    match name {
        "Gray" => 1,
        "Green" => 2,
        "Purple" => 3,
        "Blue" => 4,
        "Yellow" => 5,
        "Red" => 6,
        "Orange" => 7,
        _ => 0,
    }
}

fn set_modified(path: &Path, ms: i64) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("no name"))?;
    let dir = file_access::disk::CheckedDir::open(parent, file_access::Access::Write)?;
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms.max(0) as u64);
    dir.set_attributes(
        name,
        &file_access::disk::Attributes {
            mode: None,
            modified: Some(at),
            hidden: None,
        },
    )
}

pub(crate) fn restore_manifest(folder: &Path) {
    let manifest = folder.join(MANIFEST);
    let Ok(text) = file_access::fs::read_to_string(&manifest) else {
        return;
    };
    let Ok(read) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    for file in read["files"].as_array().into_iter().flatten() {
        let Some(path) = file["path"].as_str() else {
            continue;
        };
        let Some(relative) = crate::files::archive::safe_relative(path) else {
            continue;
        };
        let full = folder.join(relative);
        if !file_access::fs::is_file(&full) {
            continue;
        }
        if let Some(modified) = file["modified"].as_i64().filter(|ms| *ms > 0) {
            let _ = set_modified(&full, modified);
        }
        let tags: Vec<crate::files::entry::FinderTag> = file["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|name| crate::files::entry::FinderTag {
                color: finder_color(name),
                name: name.to_owned(),
            })
            .collect();
        if !tags.is_empty() {
            let _ = crate::files::tags::write_tags(&full, &tags);
        }
    }
    let _ = file_access::fs::remove_file(&manifest);
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSettings {
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub daily: bool,
    #[serde(default)]
    pub versions: bool,
    #[serde(default)]
    pub last_at: Option<i64>,
}

fn store_of(app: &tauri::AppHandle) -> database::store::Store {
    app.state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store()
}

pub(crate) fn backup_settings(app: &tauri::AppHandle) -> BackupSettings {
    store_of(app)
        .connect()
        .ok()
        .and_then(|connection| {
            connection
                .query_row(
                    "SELECT document FROM settings_state WHERE scope = ?1",
                    [SETTINGS_SCOPE],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .ok()
                .flatten()
        })
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_backup_settings(app: &tauri::AppHandle, settings: &BackupSettings) -> Result<(), String> {
    let connection = store_of(app)
        .connect()
        .map_err(|_| "Misty couldn't read its settings.".to_string())?;
    connection
        .execute(
            "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
             ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
            params![SETTINGS_SCOPE, serde_json::to_string(settings).map_err(text)?],
        )
        .map(|_| ())
        .map_err(|_| "Misty couldn't save its settings.".to_string())
}

fn copy_database(from: &Path, to: &Path) -> Result<(), String> {
    let db = file_access::fs::open_sqlite(from).map_err(text)?;
    db.execute("VACUUM INTO ?1", [to.to_string_lossy()])
        .map(|_| ())
        .map_err(text)
}

fn add_file(
    zip: &mut zip::ZipWriter<io::BufWriter<file_access::fs::File>>,
    name: &str,
    path: &Path,
) -> Result<(), String> {
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file(name, options).map_err(text)?;
    let mut file = file_access::fs::File::open(path).map_err(text)?;
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(text)?;
        if read == 0 {
            break;
        }
        zip.write_all(&buffer[..read]).map_err(text)?;
    }
    Ok(())
}

fn databases_under(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = file_access::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "cache" && name != "content" && name != "meaning-staging" {
                databases_under(&path, &format!("{prefix}{name}/"), out);
            }
        } else if name.ends_with(".db") {
            out.push((format!("{prefix}{name}"), path));
        }
    }
}

fn back_up(app: &tauri::AppHandle, settings: &BackupSettings) -> Result<PathBuf, String> {
    let folder = settings
        .folder
        .as_deref()
        .ok_or("Choose a folder for backups first.")?;
    let folder = crate::files::asked_path(folder)?;
    let sources_dir = Sources::get().map_err(text)?.dir().to_path_buf();
    let staging = sources_dir.join("backup-staging");
    let _ = file_access::fs::remove_dir_all(&staging);
    file_access::fs::create_dir_all(&staging).map_err(text)?;
    let target =
        crate::files::archive::free_name(&folder, &format!("misty-backup-{}.zip", stamp()));
    let made = (|| -> Result<(), String> {
        let file = file_access::fs::File::create(&target).map_err(text)?;
        let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
        let mut databases = Vec::new();
        databases_under(&sources_dir, "sources/", &mut databases);
        if settings.versions {
            if let Some(versions) = file_access::paths::misty_shared_dir("versions") {
                databases_under(&versions, "versions/", &mut databases);
            }
        }
        for (index, (name, path)) in databases.iter().enumerate() {
            let copy = staging.join(format!("{index}.db"));
            if copy_database(path, &copy).is_ok() {
                add_file(&mut zip, name, &copy)?;
            }
            let _ = file_access::fs::remove_file(&copy);
        }
        if settings.versions {
            if let Some(blobs) =
                file_access::paths::misty_shared_dir("versions").map(|dir| dir.join("blobs"))
            {
                let mut stack = vec![(blobs, "versions/blobs/".to_owned())];
                while let Some((dir, prefix)) = stack.pop() {
                    for entry in file_access::fs::read_dir(&dir).map_err(text)?.flatten() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let path = entry.path();
                        if path.is_dir() {
                            stack.push((path, format!("{prefix}{name}/")));
                        } else {
                            add_file(&mut zip, &format!("{prefix}{name}"), &path)?;
                        }
                    }
                }
            }
        }
        let rows: Vec<Value> = store_of(app)
            .connect()
            .ok()
            .and_then(|connection| {
                let mut statement = connection
                    .prepare("SELECT scope, document FROM settings_state")
                    .ok()?;
                let rows = statement
                    .query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .ok()?
                    .flatten()
                    .map(|(scope, document)| json!({ "scope": scope, "document": document }))
                    .collect();
                Some(rows)
            })
            .unwrap_or_default();
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("settings.json", options).map_err(text)?;
        zip.write_all(Value::Array(rows).to_string().as_bytes())
            .map_err(text)?;
        zip.start_file(BACKUP_MANIFEST, options).map_err(text)?;
        let manifest = json!({
            "format": BACKUP_FORMAT,
            "madeAt": chrono::Utc::now().timestamp_millis(),
            "computer": crate::sources_app::me(),
            "versions": settings.versions,
        });
        zip.write_all(manifest.to_string().as_bytes())
            .map_err(text)?;
        zip.finish().map_err(text)?;
        Ok(())
    })();
    let _ = file_access::fs::remove_dir_all(&staging);
    if let Err(error) = made {
        let _ = file_access::fs::remove_file(&target);
        return Err(error);
    }
    prune(&folder);
    Ok(target)
}

fn prune(folder: &Path) {
    let Ok(entries) = file_access::fs::read_dir(folder) else {
        return;
    };
    let mut backups: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("misty-backup-") && name.ends_with(".zip"))
        })
        .collect();
    backups.sort();
    if backups.len() > KEEP_BACKUPS {
        let old: Vec<PathBuf> = backups[..backups.len() - KEEP_BACKUPS].to_vec();
        let _ = crate::files::trash::trash_paths(&old);
    }
}

fn run_backup(app: &tauri::AppHandle) -> Result<String, String> {
    let mut settings = backup_settings(app);
    let made = back_up(app, &settings)?;
    settings.last_at = Some(chrono::Utc::now().timestamp_millis());
    save_backup_settings(app, &settings)?;
    Ok(made.display().to_string())
}

#[tauri::command]
pub fn files_backup_settings(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<BackupSettings, String> {
    crate::project::person_window(&webview)?;
    Ok(backup_settings(&app))
}

#[tauri::command]
pub fn files_set_backup_settings(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    settings: BackupSettings,
) -> Result<BackupSettings, String> {
    crate::project::person_window(&webview)?;
    if let Some(folder) = &settings.folder {
        crate::files::asked_path(folder)?;
    }
    let mut kept = backup_settings(&app);
    kept.folder = settings.folder;
    kept.daily = settings.daily;
    kept.versions = settings.versions;
    save_backup_settings(&app, &kept)?;
    Ok(kept)
}

#[tauri::command]
pub async fn files_back_up_now(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || run_backup(&app))
        .await
        .map_err(|_| "The backup stopped.".to_string())?
}

#[tauri::command]
pub async fn files_restore_backup(webview: tauri::Webview, path: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let path = crate::files::asked_path(&path)?;
    tauri::async_runtime::spawn_blocking(move || stage_restore(&path))
        .await
        .map_err(|_| "The restore stopped.".to_string())?
}

fn pending_dir() -> Option<PathBuf> {
    file_access::paths::misty_shared_dir(PENDING)
}

fn stage_restore(backup: &Path) -> Result<(), String> {
    let pending = pending_dir().ok_or("Misty has no data folder.")?;
    let _ = file_access::fs::remove_dir_all(&pending);
    file_access::fs::create_dir_all(&pending).map_err(text)?;
    let file = file_access::fs::File::open(backup).map_err(text)?;
    let mut archive = zip::ZipArchive::new(file).map_err(text)?;
    let manifest: Value = {
        let mut entry = archive
            .by_name(BACKUP_MANIFEST)
            .map_err(|_| "That isn't a Misty backup.".to_string())?;
        let mut text_read = String::new();
        entry.read_to_string(&mut text_read).map_err(text)?;
        serde_json::from_str(&text_read).map_err(text)?
    };
    if manifest["format"].as_u64() != Some(BACKUP_FORMAT) {
        return Err("That backup was made by a different Misty.".into());
    }
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(text)?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let out = pending.join(relative);
        if entry.is_dir() {
            file_access::fs::create_dir_all(&out).map_err(text)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            file_access::fs::create_dir_all(parent).map_err(text)?;
        }
        let mut written = file_access::fs::File::create(&out).map_err(text)?;
        io::copy(&mut entry, &mut written).map_err(text)?;
    }
    Ok(())
}

pub(crate) fn apply_pending_restore(app: &tauri::AppHandle) {
    let Some(pending) = pending_dir() else {
        return;
    };
    if !file_access::fs::is_file(pending.join(BACKUP_MANIFEST)) {
        return;
    }
    let places = [
        ("sources", file_access::paths::misty_shared_dir("sources")),
        ("versions", file_access::paths::misty_shared_dir("versions")),
    ];
    for (name, target) in places {
        let (from, Some(target)) = (pending.join(name), target) else {
            continue;
        };
        if !file_access::fs::is_dir(&from) {
            continue;
        }
        let mut stack = vec![from.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = file_access::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let Ok(relative) = path.strip_prefix(&from) else {
                    continue;
                };
                let out = target.join(relative);
                if let Some(parent) = out.parent() {
                    let _ = file_access::fs::create_dir_all(parent);
                }
                for side in ["-wal", "-shm"] {
                    let _ = file_access::fs::remove_file(format!("{}{side}", out.display()));
                }
                let _ = file_access::fs::copy(&path, &out);
            }
        }
    }
    if let Ok(text_read) = file_access::fs::read_to_string(pending.join("settings.json")) {
        if let (Ok(rows), Ok(connection)) = (
            serde_json::from_str::<Vec<Value>>(&text_read),
            store_of(app).connect(),
        ) {
            for row in rows {
                if let (Some(scope), Some(document)) =
                    (row["scope"].as_str(), row["document"].as_str())
                {
                    let _ = connection.execute(
                        "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
                         ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
                        params![scope, document],
                    );
                }
            }
        }
    }
    let _ = file_access::fs::remove_dir_all(&pending);
}

pub(crate) fn follow_daily(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let settings = backup_settings(&app);
            let now = chrono::Utc::now().timestamp_millis();
            let due = settings.daily
                && settings.folder.is_some()
                && settings
                    .last_at
                    .is_none_or(|last| now - last >= 24 * 60 * 60 * 1000);
            if due {
                let worker = app.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || run_backup(&worker)).await;
            }
            let midnight = chrono::Local::now()
                .date_naive()
                .succ_opt()
                .and_then(|day| day.and_hms_opt(0, 5, 0))
                .and_then(|at| at.and_local_timezone(chrono::Local).single());
            let wait = midnight
                .map(|at| (at - chrono::Local::now()).num_seconds().max(60) as u64)
                .unwrap_or(24 * 60 * 60);
            tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        }
    });
}

#[cfg(test)]
#[path = "archives_tests.rs"]
mod archives_tests;
