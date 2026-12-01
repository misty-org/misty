//! Sources in the app: the places Files reaches beyond this computer's own folders (whole drives,
//! network shares, cloud storage, the person's other computers), each indexed on this computer by
//! the `sources` crate. This module opens them at launch, hands the crate the keychain's secrets,
//! keeps the person's other computers connected through the account's realtime link, and answers
//! the Files page and agents. Keys and sign-in tokens for cloud storage live only in the OS keychain
//! (`com.misty.sources`), are never synced or logged, and go only to their own storage service.
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sources::{
    bytes, cloud, content_index::Hit, peer, volumes, Availability, Origin, Source, SourceId,
    SourceKind, Sources,
};
use tauri::{AppHandle, Emitter, Manager};

pub mod albums;
pub mod archives;
pub mod changes;
pub mod copies;
pub mod meaning;
pub mod oauth;
pub mod peers;
pub mod captions;
pub mod remote;
pub mod search;
pub mod transcribe;
pub mod transfer;

pub(crate) use peers::{heard, link_up, me, start_peers};
pub(crate) use search::{agent_search_content, found_item};

pub const EVENT: &str = "sources://changed";
const SECRETS: &str = "com.misty.sources";
const OPENED_MOST: u64 = 2 * 1024 * 1024 * 1024;

static APP: OnceLock<AppHandle> = OnceLock::new();

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn sources() -> Result<&'static Sources, String> {
    Sources::get().map_err(text)
}

pub(crate) fn changed() {
    if let Some(app) = APP.get() {
        let _ = app.emit(EVENT, ());
    }
}

fn secrets_of(id: &SourceId) -> Result<BTreeMap<String, String>, String> {
    let stored = crate::account::credential_store::load(SECRETS, &id.0)
        .map_err(|error| format!("Misty couldn't read the keychain: {error}"))?;
    let mut secrets: BTreeMap<String, String> = stored
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    if secrets.contains_key("refresh_token") {
        oauth::keep_fresh(id, &mut secrets)?;
    }
    Ok(secrets)
}

pub(crate) fn save_secrets(
    id: &SourceId,
    secrets: &BTreeMap<String, String>,
) -> Result<(), String> {
    let text = serde_json::to_string(secrets).map_err(text)?;
    crate::account::credential_store::store(SECRETS, &id.0, &text)
        .map_err(|error| format!("Misty couldn't keep the key in the keychain: {error}"))
}

pub fn open(app: &AppHandle) {
    let _ = APP.set(app.clone());
    archives::apply_pending_restore(app);
    let Some(dir) = file_access::paths::misty_shared_dir("sources") else {
        return;
    };
    if let Err(error) = Sources::open(&dir) {
        eprintln!("Misty couldn't open its places: {error}");
        return;
    }
    cloud::set_credentials(secrets_of);
    sources::sftp::set_known_hosts(dir.join("known_hosts"));
    archives::follow_daily(app.clone());
    sources::media::set_transcriber(transcribe::ask);
    meaning::start(app);
    crate::files::versions::load_limit(
        &app.state::<crate::app::runtime::MistyRuntime>()
            .environment
            .store(),
    );
    if let Some(downloads) = dirs::download_dir() {
        peer::set_inbox(downloads, |from, path| {
            if let Some(app) = APP.get() {
                let _ = app.emit(
                    "misty://files-received",
                    json!({ "from": from, "path": path.display().to_string() }),
                );
            }
        });
    }
    sources::watch::set_version_keeper(|path| {
        let _ = crate::files::versions::keep(path, "saved");
    });
    sources::sync::set_local_trash(|path| {
        if crate::files::versions::keep(path, "sync").is_some()
            && file_access::fs::remove_file(path).is_ok()
        {
            return Ok(());
        }
        let (_, failures) = crate::files::trash::trash_paths(&[path.to_path_buf()]);
        match failures.into_iter().next() {
            Some(failure) => Err(failure.error),
            None => Ok(()),
        }
    });
}

pub fn start() {
    let Ok(opened) = Sources::get() else {
        return;
    };
    if let Ok(jobs) = crate::background::jobs() {
        sources::index::attach_queue(jobs);
    }
    let Ok(all) = opened.list() else {
        return;
    };
    for source in all {
        if source.kind.local() {
            sources::watch::start(opened, &source);
        }
        if source.indexed_at.is_none() || !source.kind.local() {
            let _ = sources::index::index_now(&source);
        }
        changes::follow(&source.id);
    }
    tauri::async_runtime::spawn(async {
        // S3, Google Cloud Storage, Azure, WebDAV, SFTP and other computers can't tell Misty when
        // something changed, so their listings are read again on a timer; a folder on this computer
        // is watched, and Google Drive, OneDrive and Dropbox follow their change feeds (changes.rs).
        let mut every = tokio::time::interval(Duration::from_secs(15 * 60));
        every.tick().await;
        loop {
            every.tick().await;
            let Ok(sources) = Sources::get() else {
                continue;
            };
            for source in sources.list().unwrap_or_default() {
                let fed = matches!(&source.origin, Origin::Cloud { service, .. } if changes::has_feed(service));
                if !source.kind.local() && !fed {
                    let _ = sources::index::index_now(&source);
                }
            }
        }
    });
}

pub(crate) fn ensure_contents_folder(root: &std::path::Path) {
    let Ok(sources) = sources() else {
        return;
    };
    let name = crate::files::display_name(root);
    let added = sources.add(
        SourceKind::Folder,
        &name,
        Origin::Local {
            path: root.to_path_buf(),
            volume: volumes::volume_of(root).map(|volume| volume.fingerprint),
        },
        true,
    );
    if let Ok(source) = added {
        let _ = sources.set_versions(&source.id, true);
        let _ = sources::index::index_now(&source);
        sources::watch::start(sources, &source);
        changed();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Places {
    sources: Vec<Source>,
    volumes: Vec<volumes::Volume>,
    computers: Vec<peer::Peer>,
}

#[tauri::command]
pub async fn sources_places(webview: tauri::Webview) -> Result<Places, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        Ok(Places {
            sources: sources()?.list().map_err(text)?,
            volumes: volumes::shown(),
            computers: peer::peers(),
        })
    })
    .await
}

#[tauri::command]
pub async fn sources_add_folder(
    webview: tauri::Webview,
    path: String,
    contents: bool,
) -> Result<Source, String> {
    crate::project::person_window(&webview)?;
    let path = crate::files::asked_path(&path)?;
    crate::files::blocking(move || {
        let root = crate::agents::canonical(&path).map_err(text)?;
        let volume = volumes::volume_of(&root);
        let kind = match &volume {
            Some(volume) if volume.mount == root && volume.kind == volumes::VolumeKind::Network => {
                SourceKind::Network
            }
            Some(volume) if volume.mount == root => SourceKind::Volume,
            Some(volume) if volume.kind == volumes::VolumeKind::Network => SourceKind::Network,
            _ => SourceKind::Folder,
        };
        let sources = sources()?;
        let source = sources
            .add(
                kind,
                &volume
                    .as_ref()
                    .filter(|volume| volume.mount == root)
                    .map(|volume| volume.name.clone())
                    .unwrap_or_else(|| crate::files::display_name(&root)),
                Origin::Local {
                    path: root,
                    volume: volume.map(|volume| volume.fingerprint),
                },
                contents,
            )
            .map_err(text)?;
        sources::index::index_now(&source)?;
        sources::watch::start(sources, &source);
        changed();
        Ok(source)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudRequest {
    service: String,
    name: String,
    #[serde(default)]
    root: String,
    #[serde(default)]
    options: BTreeMap<String, String>,
    #[serde(default)]
    secrets: BTreeMap<String, String>,
    #[serde(default)]
    contents: bool,
}

impl CloudRequest {
    pub(crate) fn from_sign_in(
        service: String,
        name: String,
        root: String,
        secrets: BTreeMap<String, String>,
        contents: bool,
    ) -> Self {
        Self {
            service,
            name,
            root,
            options: BTreeMap::new(),
            secrets,
            contents,
        }
    }
}

pub(crate) async fn add_cloud(request: CloudRequest) -> Result<Source, String> {
    if !cloud::SERVICES.contains(&request.service.as_str()) {
        return Err("Misty doesn't reach that storage.".into());
    }
    cloud::CloudProvider::from_parts(
        &request.service,
        &request.root,
        &request.options,
        &request.secrets,
    )
    .map_err(text)?
    .check()
    .await
    .map_err(text)?;
    let sources = sources()?;
    let kind = match request.service.as_str() {
        "gdrive" | "onedrive" | "dropbox" => SourceKind::CloudDrive,
        "webdav" | "sftp" => SourceKind::Network,
        _ => SourceKind::Bucket,
    };
    let account = request
        .options
        .get("bucket")
        .or_else(|| request.options.get("container"))
        .or_else(|| request.options.get("endpoint"))
        .or_else(|| request.options.get("account"))
        .cloned()
        .unwrap_or_default();
    let source = sources
        .add(
            kind,
            request.name.trim(),
            Origin::Cloud {
                service: request.service.clone(),
                account,
                root: request.root.clone(),
                options: request.options.clone(),
            },
            request.contents,
        )
        .map_err(text)?;
    save_secrets(&source.id, &request.secrets)?;
    sources::index::index_now(&source)?;
    changes::follow(&source.id);
    changed();
    Ok(source)
}

#[tauri::command]
pub async fn sources_add_cloud(
    webview: tauri::Webview,
    request: CloudRequest,
) -> Result<Source, String> {
    crate::project::person_window(&webview)?;
    add_cloud(request).await
}

#[tauri::command]
pub async fn sources_sftp_server_key(
    webview: tauri::Webview,
    endpoint: String,
) -> Result<sources::sftp::ServerKey, String> {
    crate::project::person_window(&webview)?;
    sources::sftp::server_key(&endpoint).await.map_err(text)
}

#[tauri::command]
pub async fn sources_sftp_trust(
    webview: tauri::Webview,
    host: String,
    port: u16,
    key: String,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || sources::sftp::trust(&host, port, &key).map_err(text)).await
}

#[tauri::command]
pub async fn sources_remove(webview: tauri::Webview, id: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let id = SourceId(id);
        sources()?.remove(&id).map_err(text)?;
        let _ = crate::account::credential_store::delete(SECRETS, &id.0);
        changed();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn sources_rescan(webview: tauri::Webview, id: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let source = sources()?.source(&SourceId(id)).map_err(text)?;
    sources::index::index_now(&source)
}

#[tauri::command]
pub async fn sources_set(
    webview: tauri::Webview,
    id: String,
    contents: Option<bool>,
    shared: Option<bool>,
    name: Option<String>,
    versions: Option<bool>,
    peer_writes: Option<bool>,
) -> Result<Source, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let sources = sources()?;
        let id = SourceId(id);
        if let Some(contents) = contents {
            sources.set_contents(&id, contents).map_err(text)?;
            if contents {
                let source = sources.source(&id).map_err(text)?;
                if let Ok(jobs) = sources::index::queue() {
                    let _ = jobs.dispatch(sources::index::ContentJob {
                        source: source.id.0.clone(),
                        name: source.name.clone(),
                    });
                }
            }
        }
        if let Some(shared) = shared {
            sources.set_shared(&id, shared).map_err(text)?;
        }
        if let Some(versions) = versions {
            sources.set_versions(&id, versions).map_err(text)?;
        }
        if let Some(peer_writes) = peer_writes {
            sources.set_peer_writes(&id, peer_writes).map_err(text)?;
        }
        if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
            sources.rename(&id, name.trim()).map_err(text)?;
        }
        changed();
        sources.source(&id).map_err(text)
    })
    .await
}

#[derive(Serialize)]
pub struct Listed {
    #[serde(flatten)]
    stat: bytes::Stat,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tags: Vec<sources::store::Tag>,
}

#[tauri::command]
pub async fn sources_list_dir(
    webview: tauri::Webview,
    id: String,
    path: String,
) -> Result<Vec<Listed>, String> {
    crate::project::person_window(&webview)?;
    let sources = sources()?;
    let source = sources.source(&SourceId(id)).map_err(text)?;
    let provider = bytes::provider_for(&source, &sources.dir().join("cache")).map_err(text)?;
    let store = sources.store(&source.id).map_err(text)?;
    let listed = match provider.list(&path).await {
        Ok(listed) => listed,
        Err(error) => {
            let kept = store.children(&path, 5000).map_err(text)?;
            if kept.is_empty() {
                return Err(error.to_string());
            }
            let _ = sources.set_availability(&source.id, Availability::Degraded);
            kept.into_iter()
                .map(|record| bytes::Stat {
                    path: record.path,
                    name: record.name,
                    folder: record.folder,
                    size: record.size,
                    modified: record.modified,
                    etag: None,
                })
                .collect()
        }
    };
    let mut tags: BTreeMap<String, Vec<sources::store::Tag>> = BTreeMap::new();
    for (path, tag) in store.tags_under(&path).unwrap_or_default() {
        tags.entry(path).or_default().push(tag);
    }
    Ok(listed
        .into_iter()
        .map(|stat| Listed {
            tags: tags.remove(&stat.path).unwrap_or_default(),
            stat,
        })
        .collect())
}

#[tauri::command]
pub async fn sources_media(
    webview: tauri::Webview,
    id: String,
    path: String,
) -> Result<Option<sources::media::Media>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        sources()?
            .store(&SourceId(id))
            .and_then(|store| store.media(&path))
            .map_err(text)
    })
    .await
}

#[tauri::command]
pub async fn sources_by_date(webview: tauri::Webview, id: String) -> Result<Vec<Listed>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let store = sources()?.store(&SourceId(id)).map_err(text)?;
        Ok(store
            .by_date(5000)
            .map_err(text)?
            .into_iter()
            .map(|(record, taken)| Listed {
                stat: bytes::Stat {
                    path: record.path,
                    name: record.name,
                    folder: false,
                    size: record.size,
                    modified: taken.unwrap_or(record.modified),
                    etag: None,
                },
                tags: Vec::new(),
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn sources_set_tags(
    webview: tauri::Webview,
    id: String,
    paths: Vec<String>,
    tags: Vec<sources::store::Tag>,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let store = sources()?.store(&SourceId(id)).map_err(text)?;
        for path in &paths {
            store.set_tags(path, &tags).map_err(text)?;
        }
        changed();
        Ok(())
    })
    .await
}

#[derive(Serialize)]
pub struct Tagged {
    source: String,
    writable: bool,
    #[serde(flatten)]
    listed: Listed,
}

#[tauri::command]
pub async fn sources_tagged(webview: tauri::Webview, name: String) -> Result<Vec<Tagged>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let sources = sources()?;
        let mut found = Vec::new();
        for source in sources.list().map_err(text)? {
            if matches!(source.origin, Origin::Local { .. }) {
                continue;
            }
            let store = sources.store(&source.id).map_err(text)?;
            for record in store.tagged(&name).map_err(text)? {
                let tags = store
                    .tags_under(&record.parent)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(path, _)| path == &record.path)
                    .map(|(_, tag)| tag)
                    .collect();
                found.push(Tagged {
                    source: source.id.0.clone(),
                    writable: matches!(source.origin, Origin::Cloud { .. }),
                    listed: Listed {
                        stat: bytes::Stat {
                            path: record.path,
                            name: record.name,
                            folder: record.folder,
                            size: record.size,
                            modified: record.modified,
                            etag: None,
                        },
                        tags,
                    },
                });
            }
        }
        Ok(found)
    })
    .await
}

#[tauri::command]
pub async fn sources_tag_names(
    webview: tauri::Webview,
) -> Result<Vec<sources::store::Tag>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let sources = sources()?;
        let mut names: BTreeMap<String, sources::store::Tag> = BTreeMap::new();
        for source in sources.list().map_err(text)? {
            for tag in sources
                .store(&source.id)
                .and_then(|store| store.tag_names())
                .unwrap_or_default()
            {
                names.entry(tag.name.clone()).or_insert(tag);
            }
        }
        Ok(names.into_values().collect())
    })
    .await
}

pub(crate) fn provider_for_preview(
    id: &str,
    path: &str,
) -> Result<(Arc<dyn bytes::ByteProvider>, bytes::Stat, Option<String>), String> {
    let sources = sources()?;
    let source = sources.source(&SourceId(id.to_owned())).map_err(text)?;
    let provider = bytes::provider_for(&source, &sources.dir().join("cache")).map_err(text)?;
    let stat = tauri::async_runtime::block_on(provider.stat(path)).map_err(text)?;
    let content = sources
        .store(&source.id)
        .ok()
        .and_then(|store| store.get(path).ok().flatten())
        .filter(|record| record.size == stat.size)
        .and_then(|record| record.content_id);
    Ok((provider, stat, content))
}

#[tauri::command]
pub async fn sources_read(
    webview: tauri::Webview,
    id: String,
    path: String,
    offset: u64,
    length: u64,
) -> Result<tauri::ipc::Response, String> {
    crate::project::person_window(&webview)?;
    let sources = sources()?;
    let source = sources.source(&SourceId(id)).map_err(text)?;
    let provider = bytes::provider_for(&source, &sources.dir().join("cache")).map_err(text)?;
    let bytes = provider
        .read_range(&path, offset, length)
        .await
        .map_err(text)?;
    Ok(tauri::ipc::Response::new(bytes))
}

pub(crate) enum Writer {
    Cloud(cloud::CloudProvider),
    Computer(peer::PeerProvider),
}

pub(crate) fn writer_of(id: &str) -> Result<(Source, Writer), String> {
    let source = sources()?.source(&SourceId(id.to_owned())).map_err(text)?;
    let writer = match &source.origin {
        Origin::Cloud { .. } => {
            Writer::Cloud(cloud::CloudProvider::for_source(&source).map_err(text)?)
        }
        Origin::Computer { .. } => {
            Writer::Computer(peer::PeerProvider::for_source(&source).map_err(text)?)
        }
        _ => return Err("That place is changed in Files' own folders, not here.".into()),
    };
    Ok((source, writer))
}

fn refreshed(source: &Source) {
    let _ = sources::index::index_now(source);
    changed();
}

#[tauri::command]
pub async fn sources_create(
    webview: tauri::Webview,
    id: String,
    folder: String,
    name: String,
    kind: String,
) -> Result<bytes::Stat, String> {
    crate::project::person_window(&webview)?;
    let (source, writer) = writer_of(&id)?;
    let made = match writer {
        Writer::Cloud(cloud) => cloud
            .create(&folder, &name, kind == "folder")
            .await
            .map_err(text)?,
        Writer::Computer(computer) => {
            if kind != "folder" {
                return Err(
                    "New files are made on that computer itself; folders can be made here.".into(),
                );
            }
            let path = computer.make_folder(&folder, &name).await.map_err(text)?;
            bytes::Stat {
                name: name.clone(),
                path,
                folder: true,
                size: 0,
                modified: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_millis() as i64)
                    .unwrap_or(0),
                etag: None,
            }
        }
    };
    refreshed(&source);
    Ok(made)
}

#[tauri::command]
pub async fn sources_rename(
    webview: tauri::Webview,
    id: String,
    path: String,
    name: String,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let (source, writer) = writer_of(&id)?;
    let renamed = match writer {
        Writer::Cloud(cloud) => cloud.rename(&path, &name).await.map_err(text)?,
        Writer::Computer(computer) => computer.rename(&path, &name).await.map_err(text)?,
    };
    refreshed(&source);
    Ok(renamed)
}

#[derive(Serialize)]
pub struct Failure {
    path: String,
    error: String,
}

#[tauri::command]
pub async fn sources_trash(
    webview: tauri::Webview,
    id: String,
    paths: Vec<String>,
) -> Result<Vec<Failure>, String> {
    crate::project::person_window(&webview)?;
    let (source, writer) = writer_of(&id)?;
    let mut failed = Vec::new();
    match writer {
        Writer::Cloud(cloud) => {
            for path in paths {
                if let Err(error) = cloud.trash(&path).await {
                    failed.push(Failure {
                        path,
                        error: error.to_string(),
                    });
                }
            }
        }
        Writer::Computer(computer) => {
            for path in paths {
                if let Err(error) = computer.trash(std::slice::from_ref(&path)).await {
                    failed.push(Failure {
                        path,
                        error: error.to_string(),
                    });
                }
            }
        }
    }
    refreshed(&source);
    Ok(failed)
}

#[tauri::command]
pub async fn sources_sync_rules(
    webview: tauri::Webview,
) -> Result<Vec<sources::sync::Rule>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || sources()?.rules().map_err(text)).await
}

#[tauri::command]
pub async fn sources_sync_add(
    webview: tauri::Webview,
    from: String,
    from_path: String,
    to: String,
    to_path: String,
) -> Result<sources::sync::Rule, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        sources::sync::add(&SourceId(from), &from_path, &SourceId(to), &to_path)
    })
    .await
}

#[tauri::command]
pub async fn sources_sync_run(webview: tauri::Webview, id: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || sources::sync::run(&id)).await
}

#[tauri::command]
pub async fn sources_sync_remove(webview: tauri::Webview, id: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || sources()?.remove_rule(&id).map_err(text)).await
}
