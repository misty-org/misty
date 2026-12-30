//! Places in Files beyond this computer's own folders: drives and network shares macOS has mounted,
//! cloud storage and servers, each indexed on this computer by the `sources` crate. This module
//! opens them at launch, hands the crate the credentials it asks for, and answers the Files page.
//! Agents reach none of it. Keys and sign-in tokens stay in Misty's keychain-backed store under
//! `com.misty.sources`, are never synced or logged, and go only to their own service.
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use misty_core::sources::{
    bytes, cloud, index, volumes, watch, Availability, Origin, Source, SourceId, SourceKind,
    Sources,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::account::credential_store;
use crate::files::{asked_path, blocking, person_window};

mod accounts;
pub mod albums;
pub mod archives;
pub mod changes;
pub mod copies;
pub mod items;
pub mod oauth;
pub mod search;
#[cfg(test)]
mod testing;
pub mod transfer;

const EVENT: &str = "sources://changed";
const SECRETS: &str = "com.misty.sources";
const LOOK_AGAIN: Duration = Duration::from_secs(15 * 60);

type Secrets = BTreeMap<String, String>;

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn sources() -> Result<&'static Sources, String> {
    Sources::get().map_err(text)
}

fn source_named(id: &str) -> Result<Source, String> {
    sources()?.source(&SourceId(id.to_owned())).map_err(text)
}

fn settings_of(app: &AppHandle) -> misty_core::storage::store::Store {
    app.state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store()
}

fn setting<T: serde::de::DeserializeOwned>(
    store: &misty_core::storage::store::Store,
    scope: &str,
) -> Option<T> {
    let kept: String = store
        .connect()
        .ok()?
        .query_row(
            "SELECT document FROM settings_state WHERE scope = ?1",
            [scope],
            |row| row.get(0),
        )
        .ok()?;
    serde_json::from_str(&kept).ok()
}

fn save_setting(
    store: &misty_core::storage::store::Store,
    scope: &str,
    value: &impl Serialize,
) -> Result<(), String> {
    let document = serde_json::to_string(value).map_err(text)?;
    store
        .connect()
        .map_err(text)
        .and_then(|connection| {
            connection
                .execute(
                    "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
                     ON CONFLICT(scope) DO UPDATE
                     SET revision = revision + 1, document = excluded.document",
                    [scope, &document],
                )
                .map_err(text)
        })
        .map(drop)
        .map_err(|_| "Misty couldn't save its settings.".to_owned())
}

fn emit(event: &str, payload: impl Serialize + Clone) {
    if let Ok(app) = crate::files::app() {
        let _ = app.emit(event, payload);
    }
}

pub(crate) fn changed() {
    emit(EVENT, ());
}

/// Held while credentials change, so a token refreshed as its place is removed isn't kept again.
fn secrets_turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn saved_secrets(id: &SourceId) -> Result<Secrets, String> {
    let kept = credential_store::load(SECRETS, &id.0)
        .map_err(|_| "Misty couldn't read the sign-in for this place.".to_owned())?
        .ok_or("Sign in to that storage again.")?;
    serde_json::from_str(&kept).map_err(|_| "Sign in to that storage again.".to_owned())
}

/// What signs in to a place, its token still good for a while and never the one just `refused`.
fn secrets_of(id: &SourceId, refused: Option<&str>) -> Result<Secrets, String> {
    let secrets = saved_secrets(id)?;
    if misty_core::sources::sign_in::is_usable(&secrets, refused) {
        return Ok(secrets);
    }
    let _turn = secrets_turn();
    let mut secrets = saved_secrets(id)?;
    if !misty_core::sources::sign_in::is_usable(&secrets, refused) {
        oauth::refresh(&mut secrets)?;
        save_secrets(id, &secrets)?;
    }
    Ok(secrets)
}

fn save_secrets(id: &SourceId, secrets: &Secrets) -> Result<(), String> {
    let kept = serde_json::to_string(secrets).map_err(text)?;
    credential_store::store(SECRETS, &id.0, &kept)
        .map_err(|_| "Misty couldn't keep the sign-in for this place.".to_owned())
}

/// Opens the list of places, before any background work that may need one is picked up again.
pub fn open() {
    let Some(dir) = misty_core::files::paths::misty_shared_dir("sources") else {
        return;
    };
    if let Err(error) = Sources::open(&dir) {
        eprintln!("Misty couldn't open its places: {error}");
        return;
    }
    misty_core::sources::web::set_tuner(crate::config::proxy::apply_to_client);
    cloud::set_credentials(secrets_of);
    index::set_announcer(changed);
    misty_core::sources::sftp::set_known_hosts(dir.join("known_hosts"));
    misty_core::sources::text::set_reader(|name, bytes| {
        Box::pin(async move {
            misty_agents::documents::document_text(&name, bytes, crate::app::workers::read_document)
                .await
                .ok()
        })
    });
    watch::set_version_keeper(|path| {
        let _ = crate::files::versions::keep_for_files(path, "saved");
    });
    misty_core::sources::sync::set_local_trash(trash_local);
}

fn trash_local(path: &Path) -> Result<(), String> {
    crate::files::trash::put_away(&[path.to_path_buf()])
}

/// Follows every place, once Misty has drawn its window.
pub fn start(app: &AppHandle) {
    archives::follow_daily(app.clone());
    follow_local();
    tauri::async_runtime::spawn_blocking(|| {
        let Ok(all) = sources().and_then(|sources| sources.list().map_err(text)) else {
            return;
        };
        for source in all.iter().filter(|source| source.local_root().is_none()) {
            let _ = index::index_now(source);
            changes::follow(&source.id);
        }
    });
    tauri::async_runtime::spawn(async {
        // S3, WebDAV and SFTP can't say when something changed, so they are listed again on a timer.
        // Drives have their change feeds. A folder on this computer is watched, and a disk that was
        // unplugged and came back is found here.
        let mut every = tokio::time::interval(LOOK_AGAIN);
        every.tick().await;
        loop {
            every.tick().await;
            follow_local();
            let _ = blocking(|| {
                for source in sources()?.list().map_err(text)? {
                    let fed = matches!(&source.origin, Origin::Cloud { service, .. } if changes::has_feed(service));
                    if source.local_root().is_none() && !fed {
                        let _ = index::index_now(&source);
                    }
                }
                Ok(())
            })
            .await;
        }
    });
}

/// Watches the places on this computer, as far as the person lets Files reach them, and looks
/// through each it wasn't watching, since it may have changed meanwhile.
pub(crate) fn follow_local() {
    tauri::async_runtime::spawn_blocking(|| {
        let Ok(sources) = sources() else {
            return;
        };
        for source in sources.list().unwrap_or_default() {
            if watch::start(sources, &source) {
                let _ = index::index_now(&source);
            }
        }
    });
}

pub(crate) fn stop_following_local() {
    if let Ok(sources) = sources() {
        watch::stop_all(sources);
    }
}

#[derive(Serialize)]
pub struct Places {
    sources: Vec<Source>,
    volumes: Vec<volumes::Volume>,
}

#[tauri::command]
pub async fn sources_places(webview: tauri::Webview) -> Result<Places, String> {
    person_window(&webview)?;
    blocking(move || {
        Ok(Places {
            sources: sources()?.list().map_err(text)?,
            volumes: volumes::shown(),
        })
    })
    .await
}

fn add_folder(path: &Path, contents: bool) -> Result<Source, String> {
    let root = crate::files::files_gate::real_path(path).map_err(text)?;
    crate::files::files_gate::dir(&root, misty_core::files::Access::Read).map_err(text)?;
    let volume = volumes::volume_of(&root);
    let whole = volume.as_ref().filter(|volume| volume.mount == root);
    let kind = match &volume {
        Some(volume) if volume.kind == volumes::VolumeKind::Network => SourceKind::Network,
        _ if whole.is_some() => SourceKind::Volume,
        _ => SourceKind::Folder,
    };
    let name = whole
        .map(|volume| volume.name.clone())
        .unwrap_or_else(|| crate::files::display_name(&root));
    let sources = sources()?;
    let source = sources
        .add(
            kind,
            &name,
            Origin::Local {
                path: root,
                volume: volume.map(|volume| volume.fingerprint),
            },
            contents,
        )
        .map_err(text)?;
    index::index_now(&source)?;
    watch::start(sources, &source);
    changed();
    Ok(source)
}

#[tauri::command]
pub async fn sources_add_folder(
    webview: tauri::Webview,
    path: String,
    contents: bool,
) -> Result<Source, String> {
    person_window(&webview)?;
    let path = asked_path(&path)?;
    blocking(move || add_folder(&path, contents)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudRequest {
    /// The place to change. Without one, a place is added.
    #[serde(default)]
    id: Option<String>,
    service: String,
    name: String,
    #[serde(default)]
    root: String,
    #[serde(default)]
    options: BTreeMap<String, String>,
    #[serde(default)]
    secrets: Secrets,
    #[serde(default)]
    contents: bool,
}

/// Signs in with a request, and answers with what tells the account from another at its address.
async fn signed_in(request: &mut CloudRequest) -> Result<String, String> {
    if !cloud::SERVICES.contains(&request.service.as_str()) {
        return Err("Misty doesn't reach that storage.".into());
    }
    let options = std::mem::take(&mut request.options);
    request.options = cloud::plain_options(options).map_err(text)?;
    let storage = cloud::CloudProvider::from_parts(
        &request.service,
        &request.root,
        &request.options,
        &request.secrets,
    )
    .map_err(text)?;
    storage.check().await.map_err(text)?;
    // Signing in to a second account never takes the place of the first.
    let options = &request.options;
    Ok(match storage.account().await.map_err(text)? {
        Some(account) => account,
        None => options
            .get("bucket")
            .or_else(|| request.secrets.get("username"))
            .or_else(|| options.get("endpoint"))
            .cloned()
            .unwrap_or_default(),
    })
}

async fn add_cloud(mut request: CloudRequest) -> Result<Source, String> {
    let account = signed_in(&mut request).await?;
    let kind = match request.service.as_str() {
        "s3" => SourceKind::Bucket,
        "webdav" | "sftp" => SourceKind::Network,
        _ => SourceKind::CloudDrive,
    };
    let source = blocking(move || {
        let sources = sources()?;
        let known = sources.list().map_err(text)?;
        let source = sources
            .add(
                kind,
                request.name.trim(),
                Origin::Cloud {
                    service: request.service,
                    account,
                    root: request.root,
                    options: request.options,
                },
                request.contents,
            )
            .map_err(text)?;
        let _turn = secrets_turn();
        if let Err(error) = save_secrets(&source.id, &request.secrets) {
            if !known.iter().any(|known| known.id == source.id) {
                let _ = sources.remove(&source.id);
            }
            return Err(error);
        }
        Ok(source)
    })
    .await?;
    index::index_now(&source)?;
    changes::follow(&source.id);
    changed();
    Ok(source)
}

#[tauri::command]
pub async fn sources_add_cloud(
    webview: tauri::Webview,
    mut request: CloudRequest,
) -> Result<Source, String> {
    person_window(&webview)?;
    if misty_core::sources::sign_in::is_known(&request.service) {
        return Err("Sign in to that storage in your browser.".into());
    }
    match request.id.take() {
        Some(id) => accounts::change(SourceId(id), request).await,
        None => add_cloud(request).await,
    }
}

#[tauri::command]
pub async fn sources_sftp_server_key(
    webview: tauri::Webview,
    endpoint: String,
) -> Result<misty_core::sources::sftp::ServerKey, String> {
    person_window(&webview)?;
    misty_core::sources::sftp::server_key(&endpoint)
        .await
        .map_err(text)
}

#[tauri::command]
pub async fn sources_sftp_trust(
    webview: tauri::Webview,
    host: String,
    port: u16,
    key: String,
) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || misty_core::sources::sftp::trust(&host, port, &key).map_err(text)).await
}

/// Forgets a place. Its credentials go first, so a failure never leaves them behind unseen.
fn remove(id: &SourceId) -> Result<(), String> {
    let sources = sources()?;
    let source = sources.source(id).map_err(text)?;
    if matches!(source.origin, Origin::Cloud { .. }) {
        let _turn = secrets_turn();
        credential_store::delete(SECRETS, &id.0)
            .map_err(|_| "Misty couldn't delete the sign-in for this place. Try again.")?;
    }
    sources.remove(id).map_err(text)?;
    let _ = misty_core::files::fs::remove_dir_all(copies::opened_dir(id));
    changed();
    Ok(())
}

#[tauri::command]
pub async fn sources_remove(webview: tauri::Webview, id: String) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || remove(&SourceId(id))).await
}

#[tauri::command]
pub async fn sources_rescan(webview: tauri::Webview, id: String) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || {
        let source = source_named(&id)?;
        // A drive that was away when Misty started is followed from here on.
        watch::start(sources()?, &source);
        index::index_now(&source)
    })
    .await
}

#[tauri::command]
pub async fn sources_set(
    webview: tauri::Webview,
    id: String,
    contents: Option<bool>,
    name: Option<String>,
    versions: Option<bool>,
) -> Result<Source, String> {
    person_window(&webview)?;
    blocking(move || {
        let sources = sources()?;
        let id = SourceId(id);
        if let Some(contents) = contents {
            sources.set_contents(&id, contents).map_err(text)?;
            if contents {
                let source = sources.source(&id).map_err(text)?;
                index::queue()?
                    .dispatch(index::ContentJob {
                        source: source.id.0,
                        name: source.name,
                    })
                    .map_err(text)?;
            }
        }
        if let Some(versions) = versions {
            sources.set_versions(&id, versions).map_err(text)?;
        }
        if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
            sources.rename(&id, name.trim()).map_err(text)?;
        }
        changed();
        sources.source(&id).map_err(text)
    })
    .await
}

#[tauri::command]
pub async fn sources_sync_rules(
    webview: tauri::Webview,
) -> Result<Vec<misty_core::sources::sync::Rule>, String> {
    person_window(&webview)?;
    blocking(move || sources()?.rules().map_err(text)).await
}

#[tauri::command]
pub async fn sources_sync_add(
    webview: tauri::Webview,
    from: String,
    from_path: String,
    to: String,
    to_path: String,
) -> Result<misty_core::sources::sync::Rule, String> {
    person_window(&webview)?;
    blocking(move || {
        misty_core::sources::sync::add(&SourceId(from), &from_path, &SourceId(to), &to_path)
    })
    .await
}

#[tauri::command]
pub async fn sources_sync_run(webview: tauri::Webview, id: String) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || misty_core::sources::sync::run(&id)).await
}

#[tauri::command]
pub async fn sources_sync_remove(webview: tauri::Webview, id: String) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || sources()?.remove_rule(&id).map_err(text)).await
}
