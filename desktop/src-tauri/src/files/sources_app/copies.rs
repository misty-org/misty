//! Copies across places: the copies of a file, a place's sizes by folder, duplicates everywhere
//! (checked byte for byte before any goes), and a local copy of a place's file to open.
use std::path::PathBuf;

use misty_core::files::Access;
use misty_core::sources::copies::{self, spot, Copy, DuplicateSet, Redundancy};

use super::*;
use crate::files::files_gate;
use crate::files::transfer::Failure;

const CHUNK: u64 = bytes::READ_MOST;
const ONLY_COPIES_MOST: usize = 500;
const SETS_MOST: usize = 300;
const PARTS_MOST: usize = 10_000;

#[tauri::command]
pub async fn sources_copies<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: Option<String>,
) -> Result<Redundancy, String> {
    person_window(&webview)?;
    blocking(move || copies::redundancy(id.map(SourceId).as_ref(), ONLY_COPIES_MOST).map_err(text))
        .await
}

#[derive(Serialize)]
pub struct SizePart {
    name: String,
    path: String,
    folder: bool,
    bytes: u64,
    items: u64,
}

#[tauri::command]
pub async fn sources_size_tree<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: String,
    path: String,
) -> Result<Vec<SizePart>, String> {
    person_window(&webview)?;
    blocking(move || {
        let store = sources()?.store(&SourceId(id)).map_err(text)?;
        let mut parts = Vec::new();
        for record in store
            .children(path.trim_matches('/'), PARTS_MOST)
            .map_err(text)?
        {
            let (bytes, items) = if record.folder {
                store.size_under(&record.path).map_err(text)?
            } else {
                (record.size, 1)
            };
            parts.push(SizePart {
                name: record.name,
                path: record.path,
                folder: record.folder,
                bytes,
                items,
            });
        }
        parts.sort_by_key(|part| std::cmp::Reverse(part.bytes));
        Ok(parts)
    })
    .await
}

fn copies_of(id: Option<String>, path: &str) -> Result<Vec<Copy>, String> {
    let sources = sources()?;
    let named = match id {
        Some(id) => Some((source_named(&id)?, path.trim_matches('/').to_owned())),
        None => {
            let full = asked_path(path)?;
            sources.holding(&full).map_err(text)?.and_then(|source| {
                let relative = misty_core::sources::store::relative(source.local_root()?, &full)?;
                Some((source, relative))
            })
        }
    };
    let Some((source, relative)) = named else {
        return Ok(Vec::new());
    };
    let store = sources.store(&source.id).map_err(text)?;
    let record = store.get(&relative).map_err(text)?;
    let Some(content) = record.and_then(|record| record.content_id) else {
        return Ok(Vec::new());
    };
    let own = spot(&source, &relative);
    Ok(copies::copies_of(&content)
        .map_err(text)?
        .into_iter()
        .filter(|copy| {
            source_named(&copy.source).is_ok_and(|place| spot(&place, &copy.path) != own)
        })
        .collect())
}

#[tauri::command]
pub async fn sources_copies_of<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: Option<String>,
    path: String,
) -> Result<Vec<Copy>, String> {
    person_window(&webview)?;
    blocking(move || copies_of(id, &path)).await
}

#[tauri::command]
pub async fn sources_duplicates<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<Vec<DuplicateSet>, String> {
    person_window(&webview)?;
    blocking(move || copies::duplicates(SETS_MOST).map_err(text)).await
}

#[derive(Deserialize)]
pub struct CopyAt {
    source: String,
    path: String,
}

/// A hash of every byte of a file, with the version of it that was read.
async fn whole_hash(source: &Source, path: &str) -> Result<(blake3::Hash, bytes::Stat), String> {
    let provider = bytes::direct_provider_for(source).map_err(text)?;
    let stat = provider.stat(path).await.map_err(text)?;
    if stat.folder || stat.online_only {
        return Err("Only a file with its own bytes can be compared.".into());
    }
    let mut hasher = blake3::Hasher::new();
    let mut at = 0u64;
    while at < stat.size {
        let chunk = provider
            .read_range(path, at, CHUNK.min(stat.size - at))
            .await
            .map_err(text)?;
        if chunk.is_empty() {
            break;
        }
        at += chunk.len() as u64;
        hasher.update(&chunk);
    }
    let now = provider.stat(path).await.map_err(text)?;
    if at != stat.size || !now.same_version(&stat) {
        return Err("It changed while it was being read.".into());
    }
    Ok((hasher.finalize(), stat))
}

/// What names one file on this computer, however it was reached, so a hard link or another place
/// that holds the same folder is never taken for a copy.
fn on_disk(source: &Source, path: &str) -> Result<Option<PathBuf>, String> {
    source
        .local_root()
        .map(|root| {
            let full = misty_core::sources::store::absolute(root, path).map_err(text)?;
            files_gate::real_path(&full).map_err(text)
        })
        .transpose()
}

const SAME_FILE: &str = "That's the copy you keep, reached another way, so it was left alone.";

/// The file that stays, as it was when its bytes were read.
struct Keeping<'a> {
    source: &'a Source,
    path: &'a str,
    hash: blake3::Hash,
    stat: bytes::Stat,
}

impl Keeping<'_> {
    async fn still_there(&self) -> Result<(), String> {
        let provider = bytes::direct_provider_for(self.source).map_err(text)?;
        match provider.stat(self.path).await {
            Ok(now) if now.same_version(&self.stat) => Ok(()),
            Ok(_) => Err("The copy you keep changed, so this one was left alone.".into()),
            Err(error) if error.missing() => Err(SAME_FILE.into()),
            Err(error) => Err(text(error)),
        }
    }
}

/// The name a copy has for the moment it is out of its place. Listings show it, so a copy isn't
/// lost from sight if Misty stops right then.
fn aside(name: &str) -> String {
    let id = uuid::Uuid::new_v4().simple().to_string();
    format!(".{name}.misty-{}", &id[..8])
}

fn not_put_back(name: &str, error: impl std::fmt::Display) -> String {
    format!("Its name couldn't be given back, so it's called {name} now. {error}")
}

/// Trashes a copy, once moving it out of its place has shown that the other file is another one.
async fn trash_after_proof(path: PathBuf, keep: &Keeping<'_>) -> Result<(), String> {
    let (folder, name) = files_gate::parent(&path, Access::Write).map_err(text)?;
    let away = aside(&name.to_string_lossy());
    files_gate::rename(&folder, &name, away.as_ref()).map_err(text)?;
    let proof = keep.still_there().await;
    files_gate::rename(&folder, away.as_ref(), &name)
        .map_err(|error| not_put_back(&away, error))?;
    proof?;
    blocking(move || trash_local(&path)).await
}

/// Whether a copy that stepped aside is still what was read under its own name. A storage may give
/// it a new time when it moves, and then its bytes are read again.
async fn as_it_was(
    source: &Source,
    away: &str,
    (hash, stat): &(blake3::Hash, bytes::Stat),
) -> Result<(), String> {
    let provider = bytes::direct_provider_for(source).map_err(text)?;
    let now = provider.stat(away).await.map_err(text)?;
    if now.same_version(stat) || whole_hash(source, away).await?.0 == *hash {
        return Ok(());
    }
    Err("It changed a moment ago, so it was left alone.".into())
}

async fn delete_after_proof(
    storage: &cloud::CloudProvider,
    (source, path): (&Source, &str),
    seen: &(blake3::Hash, bytes::Stat),
    keep: &Keeping<'_>,
) -> Result<(), String> {
    let path = path.trim_matches('/');
    let name = misty_core::sources::store::name_of(path);
    let away = format!("{}{}", &path[..path.len() - name.len()], aside(name));
    storage.carry(path, &away).await.map_err(text)?;
    let mut gone = keep.still_there().await;
    if gone.is_ok() && !storage.keeps_trash() {
        gone = as_it_was(source, &away, seen).await;
    }
    if gone.is_ok() && !storage.keeps_trash() {
        gone = storage.delete(&away).await.map_err(text);
        if gone.is_ok() {
            return Ok(());
        }
    }
    storage
        .carry(&away, path)
        .await
        .map_err(|error| not_put_back(&away, error))?;
    gone?;
    // The storage's own trash keeps it under the name it had.
    storage.delete(path).await.map_err(text)
}

async fn trash_copy(copy: &CopyAt, keep: &Keeping<'_>) -> Result<(), String> {
    let source = source_named(&copy.source)?;
    let local = on_disk(&source, &copy.path)?;
    if spot(&source, &copy.path) == spot(keep.source, keep.path)
        || (local.is_some() && local == on_disk(keep.source, keep.path)?)
    {
        return Err(SAME_FILE.into());
    }
    let seen = whole_hash(&source, &copy.path).await?;
    if seen.0 != keep.hash {
        return Err("Its bytes differ from the copy you keep, so it was left alone.".into());
    }
    match local {
        Some(path) => trash_after_proof(path, keep).await,
        None => {
            let storage = cloud::CloudProvider::for_source(&source).map_err(text)?;
            delete_after_proof(&storage, (&source, &copy.path), &seen, keep).await
        }
    }
}

#[tauri::command]
pub async fn sources_trash_duplicates<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    keep: CopyAt,
    remove: Vec<CopyAt>,
) -> Result<Vec<Failure>, String> {
    person_window(&webview)?;
    let kept_source = source_named(&keep.source)?;
    let mut for_good: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for copy in &remove {
        let source = source_named(&copy.source)?;
        if source.local_root().is_none()
            && !cloud::CloudProvider::for_source(&source)
                .map_err(text)?
                .keeps_trash()
        {
            let (_, paths) = for_good
                .entry(source.id.0)
                .or_insert((source.name, Vec::new()));
            paths.push(copy.path.clone());
        }
    }
    for (place, paths) in for_good.values() {
        items::agreed_for_good(paths, place).await?;
    }
    let (hash, stat) = whole_hash(&kept_source, &keep.path).await?;
    let keeping = Keeping {
        source: &kept_source,
        path: &keep.path,
        hash,
        stat,
    };
    let mut failed = Vec::new();
    for copy in remove {
        if let Err(error) = trash_copy(&copy, &keeping).await {
            failed.push(Failure {
                path: format!("{}/{}", copy.source, copy.path),
                error,
                code: None,
            });
        }
    }
    changed();
    Ok(failed)
}

/// Where a place's files are kept while the person has them open in other apps: the system's own
/// temporary folder, which those apps may read and the system clears.
pub(super) fn opened_dir(id: &SourceId) -> PathBuf {
    std::env::temp_dir().join("misty-opened").join(&id.0)
}

#[tauri::command]
pub async fn sources_open_copy<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: String,
    path: String,
) -> Result<String, String> {
    person_window(&webview)?;
    let source = source_named(&id)?;
    let provider = bytes::direct_provider_for(&source).map_err(text)?;
    let stat = provider.stat(&path).await.map_err(text)?;
    if stat.folder {
        return Err("That's a folder.".into());
    }
    if stat.online_only {
        return Err("It's only online, so there's no file to open.".into());
    }
    // A folder of its own each time, so a copy with changes in it is never written over.
    let folder = opened_dir(&source.id).join(uuid::Uuid::new_v4().simple().to_string());
    let target = misty_core::sources::store::absolute(&folder, &stat.name).map_err(text)?;
    misty_core::files::fs::create_dir_all(&folder).map_err(text)?;
    let fetched = async {
        let mut file = misty_core::files::fs::File::create(&target).map_err(text)?;
        let mut at = 0u64;
        while at < stat.size {
            let chunk = provider
                .read_range(&path, at, CHUNK.min(stat.size - at))
                .await
                .map_err(text)?;
            if chunk.is_empty() {
                break;
            }
            std::io::Write::write_all(&mut file, &chunk).map_err(text)?;
            at += chunk.len() as u64;
        }
        let now = provider.stat(&path).await.map_err(text)?;
        if at != stat.size || !now.same_version(&stat) {
            return Err("It changed while it was being read. Try again.".to_owned());
        }
        Ok(())
    }
    .await;
    if let Err(error) = fetched {
        let _ = misty_core::files::fs::remove_dir_all(&folder);
        return Err(error);
    }
    Ok(target.display().to_string())
}

#[cfg(test)]
#[path = "copies_tests.rs"]
mod tests;
