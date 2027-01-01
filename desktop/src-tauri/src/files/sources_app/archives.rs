//! Archives of what the person keeps, and backups of what Misty keeps. Export writes a folder from
//! any place into one `.zip` with `misty-export.json` beside its files, saying each file's tags and
//! modified time; Files' Extract reads that manifest back (`restore_manifest`). A backup is Misty's
//! own data, never the person's files and never a secret: the places, their stores and the albums,
//! the kept versions when asked, and Files' settings, each database copied whole with `VACUUM INTO`.
//! What the person has allowed Misty or an agent to do is never in one, so putting a backup back
//! can't allow anything. Restoring stages a backup and puts it in place the next time Misty starts,
//! before anything opens those files.
use std::{
    io::{self, Read, Seek, Write},
    path::PathBuf,
    sync::Arc,
};

use misty_core::files::{paths::misty_shared_dir, Access};
use misty_core::jobs::{Job, JobContext, JobError, JobFuture, Unit};
use misty_core::sources::store;
use serde_json::{json, Value};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use super::*;
use crate::files::entry::FinderTag;
use crate::files::files_gate::{self, Held};
use crate::files::tags::{files_read_tags, files_write_tags, COLOR_TAGS};
use crate::files::transfer::{Failure, TransferResult};

const MANIFEST: &str = "misty-export.json";
const MANIFEST_MOST: u64 = 64 * 1024 * 1024;
const BACKUP_FORMAT: u64 = 1;
const BACKUP_MANIFEST: &str = "misty-backup.json";
const BACKUP_SETTINGS: &str = "settings.json";
const KEEP_BACKUPS: usize = 7;
const CHUNK: u64 = 4 * 1024 * 1024;
const SETTINGS_SCOPE: &str = "files:backups";
/// The settings a backup carries. None of them lets anyone do anything.
const BACKED_UP: [&str; 3] = [
    SETTINGS_SCOPE,
    "files:cloud-clients",
    "files:versions-limit",
];
const PENDING: &str = "restore-pending";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn options(size: u64) -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(size >= u64::from(u32::MAX))
}

fn finished<W: Write + Seek>(zip: ZipWriter<io::BufWriter<W>>) -> Result<W, String> {
    let written = zip.finish().map_err(text)?;
    written.into_inner().map_err(text)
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

type Reader = Arc<dyn bytes::ByteProvider>;

/// What reads a folder to export, the folder's path for it, and its name.
fn reader_of(from: &ExportFrom) -> Result<(Reader, String, String), String> {
    match from {
        ExportFrom::Disk { path } => {
            let full = asked_path(path)?;
            let parent = full.parent().ok_or("A whole drive can't be exported.")?;
            let name = crate::files::display_name(&full);
            Ok((Arc::new(bytes::Local::new(parent)), name.clone(), name))
        }
        ExportFrom::Place { source, path } => {
            let source = source_named(source)?;
            let path = path.trim_matches('/').to_owned();
            let name = match store::name_of(&path) {
                "" => source.name.replace('/', "-"),
                name => name.to_owned(),
            };
            Ok((
                bytes::direct_provider_for(&source).map_err(text)?,
                path,
                name,
            ))
        }
    }
}

fn tags_of(from: &ExportFrom, relative: &str) -> Vec<String> {
    let names = |tags: Vec<FinderTag>| tags.into_iter().map(|tag| tag.name).collect();
    match from {
        ExportFrom::Disk { path } => Path::new(path)
            .parent()
            .and_then(|parent| store::absolute(parent, relative).ok())
            .map(|full| names(files_read_tags(&full)))
            .unwrap_or_default(),
        ExportFrom::Place { source, .. } => sources()
            .ok()
            .and_then(|sources| sources.store(&SourceId(source.clone())).ok())
            .and_then(|kept| kept.tags_of(relative).ok())
            .map(|tags| tags.into_iter().map(|tag| tag.name).collect())
            .unwrap_or_default(),
    }
}

/// Adds one file to a zip, or takes back what it had of it.
async fn add_read<W: Write + Seek>(
    cx: &JobContext,
    zip: &mut ZipWriter<W>,
    reader: &dyn bytes::ByteProvider,
    stat: &bytes::Stat,
    entry: &str,
) -> Result<(), JobError> {
    if stat.online_only {
        return Err(JobError::failed(
            "It's only online, so there's no file to copy.",
        ));
    }
    zip.start_file(entry, options(stat.size))
        .map_err(JobError::failed)?;
    let copied = async {
        let mut at = 0u64;
        while at < stat.size {
            cx.check()?;
            let chunk = reader
                .read_range(&stat.path, at, CHUNK.min(stat.size - at))
                .await
                .map_err(JobError::failed)?;
            if chunk.is_empty() {
                break;
            }
            zip.write_all(&chunk).map_err(JobError::failed)?;
            at += chunk.len() as u64;
            cx.advance(chunk.len() as u64, Some(&stat.name));
        }
        let now = reader.stat(&stat.path).await.map_err(JobError::failed)?;
        if at != stat.size || !now.same_version(stat) {
            return Err(JobError::failed("It changed while it was being copied."));
        }
        Ok(())
    }
    .await;
    if copied.is_err() {
        zip.abort_file().map_err(JobError::failed)?;
    }
    copied
}

/// The storage an export reads, which says what in it are links to other places.
fn server_of(from: &ExportFrom) -> Result<Option<cloud::CloudProvider>, String> {
    let ExportFrom::Place { source, .. } = from else {
        return Ok(None);
    };
    let source = source_named(source)?;
    if source.local_root().is_some() {
        return Ok(None);
    }
    cloud::CloudProvider::for_source(&source)
        .map(Some)
        .map_err(text)
}

fn left_out(path: &str, why: impl std::fmt::Display) -> Failure {
    Failure {
        path: path.to_owned(),
        error: why.to_string(),
        code: None,
    }
}

impl ExportJob {
    async fn work(&mut self, cx: &JobContext) -> Result<Value, JobError> {
        let (reader, root, name) = reader_of(&self.from).map_err(JobError::failed)?;
        let server = server_of(&self.from).map_err(JobError::failed)?;
        let mut files = Vec::new();
        let mut failed = Vec::new();
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            cx.check()?;
            let looked = async {
                let links = match &server {
                    Some(server) => server.links(&folder).await?,
                    None => Vec::new(),
                };
                Ok::<_, misty_core::sources::SourceError>((links, reader.list(&folder).await?))
            }
            .await;
            let (links, items) = match looked {
                Ok(found) => found,
                Err(error) if folder == root || error.stops_all() => {
                    return Err(JobError::failed(error));
                }
                Err(error) => {
                    failed.push(left_out(&folder, error));
                    continue;
                }
            };
            for stat in items {
                if stat.name.starts_with(".misty-") {
                    continue;
                }
                if links.contains(&stat.name) {
                    failed.push(left_out(&stat.path, "It only leads to another place."));
                    continue;
                }
                if stat.folder {
                    folders.push(stat.path);
                } else {
                    files.push(stat);
                }
            }
        }
        cx.set_total(files.iter().map(|stat| stat.size).sum(), Unit::Bytes);
        let (held, file) = Held::create(Path::new(&self.to)).map_err(JobError::failed)?;
        let mut zip = ZipWriter::new(io::BufWriter::new(file));
        let mut listed = Vec::new();
        let mut done = 0;
        for stat in &files {
            let inside = stat.path.strip_prefix(&root).unwrap_or(&stat.path);
            let entry = format!("{name}/{}", inside.trim_start_matches('/'));
            match add_read(cx, &mut zip, &*reader, stat, &entry).await {
                Ok(()) => listed.push(ManifestFile {
                    path: entry,
                    modified: stat.modified,
                    tags: tags_of(&self.from, &stat.path),
                }),
                Err(stop @ JobError::Interrupted(_)) => return Err(stop),
                Err(error) => failed.push(left_out(&stat.path, error)),
            }
            done += stat.size;
            cx.set_done(done, None);
        }
        let manifest = json!({ "format": 1, "madeBy": "Misty", "name": name, "files": listed });
        zip.start_file(MANIFEST, options(0))
            .map_err(JobError::failed)?;
        zip.write_all(manifest.to_string().as_bytes())
            .map_err(JobError::failed)?;
        let file = finished(zip).map_err(JobError::failed)?;
        let landed = held
            .land(file, &format!("{name}.zip"))
            .map_err(JobError::failed)?;
        let landed = Path::new(&self.to).join(landed);
        crate::files::search::note_added(&landed);
        serde_json::to_value(TransferResult {
            created: vec![landed.display().to_string()],
            failed,
            cancelled: false,
        })
        .map_err(JobError::failed)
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
    person_window(&webview)?;
    let (_, _, name) = reader_of(&from)?;
    let to = asked_path(&to)?.display().to_string();
    crate::files::jobs::run_transfer(&op_id, ExportJob { from, to, name }).await
}

fn finder_color(name: &str) -> u8 {
    COLOR_TAGS
        .iter()
        .find(|(color, _)| *color == name)
        .map_or(0, |(_, number)| *number)
}

fn read_manifest(path: &Path) -> Option<Value> {
    let file = files_gate::open_read(path).ok()?;
    let mut kept = String::new();
    file.take(MANIFEST_MOST).read_to_string(&mut kept).ok()?;
    serde_json::from_str(&kept).ok()
}

/// Puts back the times and tags an exported folder's manifest lists, and takes the manifest away.
pub(crate) fn restore_manifest(folder: &Path) {
    let path = folder.join(MANIFEST);
    // Anything else by that name is the person's own file.
    let ours = |manifest: &Value| manifest["format"] == 1 && manifest["files"].is_array();
    let Some(manifest) = read_manifest(&path).filter(ours) else {
        return;
    };
    for file in manifest["files"].as_array().into_iter().flatten() {
        let Some(relative) = file["path"]
            .as_str()
            .and_then(crate::files::archive::safe_relative)
        else {
            continue;
        };
        let full = folder.join(relative);
        if !files_gate::stat(&full).is_ok_and(|meta| meta.is_file()) {
            continue;
        }
        let tags: Vec<FinderTag> = file["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|name| FinderTag {
                color: finder_color(name),
                name: name.to_owned(),
            })
            .collect();
        if !tags.is_empty() {
            let _ = files_write_tags(&full, &tags);
        }
        if let Some(modified) = file["modified"].as_u64().filter(|ms| *ms > 0) {
            let _ = crate::files::arrange::set_modified(&full, modified);
        }
    }
    if let Ok((folder, name)) = files_gate::parent(&path, Access::Write) {
        let _ = folder.remove_file(&name);
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BackupSettings {
    folder: Option<String>,
    daily: bool,
    versions: bool,
    last_at: Option<i64>,
}

fn copy_database(from: &Path, to: &Path) -> Result<(), String> {
    misty_core::files::fs::open_sqlite(from)
        .map_err(text)?
        .execute("VACUUM INTO ?1", [to.to_string_lossy()])
        .map(drop)
        .map_err(text)
}

fn add_file<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    path: &Path,
) -> Result<(), String> {
    let mut file = misty_core::files::fs::File::open(path).map_err(text)?;
    let size = file.metadata().map_err(text)?.len();
    zip.start_file(name, options(size)).map_err(text)?;
    io::copy(&mut file, zip).map(drop).map_err(text)
}

/// Every file under one of Misty's own folders, by the name it has in a backup.
fn files_under(dir: &Path, prefix: &str, wanted: &dyn Fn(&str) -> bool) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut folders = vec![(dir.to_path_buf(), prefix.to_owned())];
    while let Some((folder, prefix)) = folders.pop() {
        let Ok(entries) = misty_core::files::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if misty_core::files::fs::is_dir(&path) {
                if name != "cache" && name != "content" {
                    folders.push((path, format!("{prefix}{name}/")));
                }
            } else if wanted(&name) {
                found.push((format!("{prefix}{name}"), path));
            }
        }
    }
    found
}

fn databases_under(dir: &Path, prefix: &str) -> Vec<(String, PathBuf)> {
    files_under(dir, prefix, &|name| name.ends_with(".db"))
}

/// What a backup is made from.
struct Kept {
    sources: PathBuf,
    versions: Option<PathBuf>,
    settings: misty_core::storage::store::Store,
}

impl Kept {
    fn write<W: Write + Seek>(&self, zip: &mut ZipWriter<W>, staging: &Path) -> Result<(), String> {
        let mut databases = databases_under(&self.sources, "sources/");
        if let Some(versions) = &self.versions {
            databases.extend(databases_under(versions, "versions/"));
        }
        for (index, (name, path)) in databases.iter().enumerate() {
            let copy = staging.join(format!("{index}.db"));
            copy_database(path, &copy)?;
            add_file(zip, name, &copy)?;
            let _ = misty_core::files::fs::remove_file(&copy);
        }
        if let Some(versions) = &self.versions {
            for (name, path) in files_under(&versions.join("blobs"), "versions/blobs/", &|_| true) {
                add_file(zip, &name, &path)?;
            }
        }
        let settings: serde_json::Map<String, Value> = BACKED_UP
            .iter()
            .filter_map(|scope| Some(((*scope).to_owned(), setting(&self.settings, scope)?)))
            .collect();
        let manifest = json!({
            "format": BACKUP_FORMAT,
            "madeAt": chrono::Utc::now().timestamp_millis(),
        });
        for (name, value) in [
            (BACKUP_SETTINGS, Value::Object(settings)),
            (BACKUP_MANIFEST, manifest),
        ] {
            zip.start_file(name, options(0)).map_err(text)?;
            zip.write_all(value.to_string().as_bytes()).map_err(text)?;
        }
        Ok(())
    }

    fn back_up(&self, folder: &Path) -> Result<PathBuf, String> {
        let staging = tempfile::Builder::new()
            .prefix("backup-")
            .tempdir_in(&self.sources)
            .map_err(text)?;
        let (held, file) = Held::create(folder).map_err(text)?;
        let mut zip = ZipWriter::new(io::BufWriter::new(file));
        self.write(&mut zip, staging.path())?;
        let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M");
        let name = format!("misty-backup-{stamp}.zip");
        let landed = held.land(finished(zip)?, &name).map_err(text)?;
        prune(folder);
        Ok(folder.join(landed))
    }
}

/// Moves all but the newest few backups to the Trash.
fn prune(folder: &Path) {
    let Ok(items) = files_gate::dir(folder, Access::Read).and_then(|dir| dir.read_dir()) else {
        return;
    };
    let mut backups: Vec<PathBuf> = items
        .into_iter()
        .filter(|item| {
            let name = item.name.to_string_lossy();
            name.starts_with("misty-backup-") && name.ends_with(".zip")
        })
        .map(|item| folder.join(item.name))
        .collect();
    backups.sort();
    backups.truncate(backups.len().saturating_sub(KEEP_BACKUPS));
    if !backups.is_empty() {
        let _ = crate::files::trash::put_away(&backups);
    }
}

fn run_backup(app: &AppHandle) -> Result<String, String> {
    static RUNNING: Mutex<()> = Mutex::new(());
    let _running = RUNNING
        .try_lock()
        .map_err(|_| "A backup is already being made.")?;
    let store = settings_of(app);
    let settings: BackupSettings = setting(&store, SETTINGS_SCOPE).unwrap_or_default();
    let folder = settings
        .folder
        .as_deref()
        .ok_or("Choose a folder for backups first.")?;
    let kept = Kept {
        sources: sources()?.dir().to_path_buf(),
        versions: settings
            .versions
            .then(|| misty_shared_dir("versions"))
            .flatten(),
        settings: store.clone(),
    };
    let made = kept.back_up(&asked_path(folder)?)?;
    // Read again, since the person may have changed the settings while it ran.
    let mut settings: BackupSettings = setting(&store, SETTINGS_SCOPE).unwrap_or_default();
    settings.last_at = Some(chrono::Utc::now().timestamp_millis());
    save_setting(&store, SETTINGS_SCOPE, &settings)?;
    Ok(made.display().to_string())
}

#[tauri::command]
pub async fn files_backup_settings(
    app: AppHandle,
    webview: tauri::Webview,
) -> Result<BackupSettings, String> {
    person_window(&webview)?;
    blocking(move || Ok(setting(&settings_of(&app), SETTINGS_SCOPE).unwrap_or_default())).await
}

#[tauri::command]
pub async fn files_set_backup_settings(
    app: AppHandle,
    webview: tauri::Webview,
    settings: BackupSettings,
) -> Result<BackupSettings, String> {
    person_window(&webview)?;
    blocking(move || {
        if let Some(folder) = &settings.folder {
            files_gate::dir(&asked_path(folder)?, Access::Write).map_err(text)?;
        }
        let store = settings_of(&app);
        let before: BackupSettings = setting(&store, SETTINGS_SCOPE).unwrap_or_default();
        let next = BackupSettings {
            last_at: before.last_at,
            ..settings
        };
        save_setting(&store, SETTINGS_SCOPE, &next)?;
        Ok(next)
    })
    .await
}

#[tauri::command]
pub async fn files_back_up_now(app: AppHandle, webview: tauri::Webview) -> Result<String, String> {
    person_window(&webview)?;
    blocking(move || run_backup(&app)).await
}

#[tauri::command]
pub async fn files_restore_backup(webview: tauri::Webview, path: String) -> Result<(), String> {
    person_window(&webview)?;
    let path = asked_path(&path)?;
    blocking(move || {
        let pending = misty_shared_dir(PENDING).ok_or("Misty has no data folder.")?;
        stage_restore(&path, &pending)
    })
    .await
}

/// Unpacks a backup beside where it will go. It counts as staged only once all of it is there.
fn stage_restore(backup: &Path, pending: &Path) -> Result<(), String> {
    let mut archive = ZipArchive::new(files_gate::open_read(backup).map_err(text)?)
        .map_err(|_| "That isn't a Misty backup.")?;
    let manifest: Value = {
        let entry = archive
            .by_name(BACKUP_MANIFEST)
            .map_err(|_| "That isn't a Misty backup.")?;
        serde_json::from_reader(entry.take(MANIFEST_MOST)).map_err(text)?
    };
    if manifest["format"].as_u64() != Some(BACKUP_FORMAT) {
        return Err("That backup was made by a different Misty.".into());
    }
    let home = pending.parent().ok_or("Misty has no data folder.")?;
    misty_core::files::fs::create_dir_all(home).map_err(text)?;
    let staging = tempfile::Builder::new()
        .prefix("restore-")
        .tempdir_in(home)
        .map_err(text)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(text)?;
        let Some(relative) = entry.enclosed_name().filter(|_| entry.is_file()) else {
            continue;
        };
        let out = staging.path().join(relative);
        if let Some(parent) = out.parent() {
            misty_core::files::fs::create_dir_all(parent).map_err(text)?;
        }
        let mut written = misty_core::files::fs::File::create(&out).map_err(text)?;
        io::copy(&mut entry, &mut written).map_err(text)?;
    }
    let _ = misty_core::files::fs::remove_dir_all(pending);
    misty_core::files::fs::rename(staging.path(), pending).map_err(text)
}

/// Puts one of Misty's folders in the place of another, which goes only once the new one is there.
fn swap_in(from: &Path, target: &Path) -> io::Result<()> {
    if !misty_core::files::fs::is_dir(from) {
        return Ok(());
    }
    let aside = target.with_extension("before-restore");
    let _ = misty_core::files::fs::remove_dir_all(&aside);
    let had = misty_core::files::fs::is_dir(target);
    if had {
        misty_core::files::fs::rename(target, &aside)?;
        // Which servers this computer trusts stays this computer's own.
        let hosts = aside.join("known_hosts");
        if misty_core::files::fs::is_file(&hosts) {
            let _ = misty_core::files::fs::copy(&hosts, from.join("known_hosts"));
        }
    }
    if let Err(error) = misty_core::files::fs::rename(from, target) {
        if had {
            misty_core::files::fs::rename(&aside, target)?;
        }
        return Err(error);
    }
    let _ = misty_core::files::fs::remove_dir_all(&aside);
    Ok(())
}

/// Where each place in a folder of places is, by its id.
fn origins_in(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let path = dir.join("sources.db");
    if !misty_core::files::fs::is_file(&path) {
        return Ok(BTreeMap::new());
    }
    let db = misty_core::files::fs::open_sqlite(path).map_err(text)?;
    let mut read = db.prepare("SELECT id, origin FROM source").map_err(text)?;
    let rows = read
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(text)?;
    rows.collect::<Result<_, _>>().map_err(text)
}

/// The sign-ins of the places. One is taken out before the places change, so a stop in between
/// costs a sign-in and never gives it to another place.
struct SignIns<'a> {
    take: &'a dyn Fn(&str) -> Result<Option<String>, String>,
    give: &'a dyn Fn(&str, &str) -> Result<(), String>,
}

fn put_back(
    pending: &Path,
    sources: &Path,
    versions: &Path,
    settings: &misty_core::storage::store::Store,
    sign_ins: &SignIns,
) -> Result<(), String> {
    let places = pending.join("sources");
    let _ = misty_core::files::fs::remove_file(places.join("known_hosts"));
    let mut taken = Vec::new();
    if misty_core::files::fs::is_dir(&places) {
        // A sign-in stays only with the very place it was given to: not when the backup lacks that
        // place, and not when the backup says it is somewhere else.
        let after = origins_in(&places)?;
        for (id, origin) in origins_in(sources)? {
            if after.get(&id) != Some(&origin) {
                match (sign_ins.take)(&id) {
                    Ok(secret) => taken.extend(secret.map(|secret| (id, secret))),
                    Err(error) => {
                        give_all(sign_ins, taken);
                        return Err(error);
                    }
                }
            }
        }
    }
    if let Err(error) = swap_in(&places, sources) {
        // The places are the ones they were.
        give_all(sign_ins, taken);
        return Err(text(error));
    }
    swap_in(&pending.join("versions"), versions).map_err(text)?;
    let saved =
        misty_core::files::fs::read_to_string(pending.join(BACKUP_SETTINGS)).map_err(text)?;
    let saved: BTreeMap<String, Value> = serde_json::from_str(&saved).map_err(text)?;
    for scope in BACKED_UP {
        if let Some(value) = saved.get(scope) {
            save_setting(settings, scope, value)?;
        }
    }
    Ok(())
}

fn give_all(sign_ins: &SignIns, taken: Vec<(String, String)>) {
    for (id, secret) in taken {
        if (sign_ins.give)(&id, &secret).is_err() {
            eprintln!("Misty couldn't keep the sign-in of a place, so it asks for it again.");
        }
    }
}

/// Puts a staged backup in place. Called at launch, before anything opens what it replaces.
pub(crate) fn apply_pending_restore(settings: &misty_core::storage::store::Store) {
    let folders = (
        misty_shared_dir(PENDING),
        misty_shared_dir("sources"),
        misty_shared_dir("versions"),
    );
    let (Some(pending), Some(sources), Some(versions)) = folders else {
        return;
    };
    if !misty_core::files::fs::is_file(pending.join(BACKUP_MANIFEST)) {
        return;
    }
    let sign_ins = SignIns {
        take: &|id| {
            let secret = credential_store::load(SECRETS, id).ok().flatten();
            credential_store::delete(SECRETS, id)
                .map_err(|_| "a sign-in couldn't be deleted".to_owned())?;
            Ok(secret)
        },
        give: &|id, secret| credential_store::store(SECRETS, id, secret).map_err(text),
    };
    if let Err(error) = put_back(&pending, &sources, &versions, settings, &sign_ins) {
        eprintln!("Misty couldn't put all of the backup back: {error}");
    }
    let _ = misty_core::files::fs::remove_dir_all(&pending);
}

pub(super) fn follow_daily(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let worker = app.clone();
            let made = blocking(move || {
                let settings: BackupSettings =
                    setting(&settings_of(&worker), SETTINGS_SCOPE).unwrap_or_default();
                let since = settings
                    .last_at
                    .map(|last| chrono::Utc::now().timestamp_millis() - last);
                let due = settings.daily
                    && settings.folder.is_some()
                    && since.is_none_or(|since| since >= DAY_MS);
                if due {
                    run_backup(&worker)?;
                }
                Ok(())
            })
            .await;
            if let Err(error) = made {
                eprintln!("Misty couldn't make its daily backup: {error}");
            }
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    });
}

#[cfg(test)]
#[path = "archives_tests.rs"]
mod archives_tests;
