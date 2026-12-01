//! Copies across places: the copies of a file, a place's sizes by folder, duplicates everywhere
//! (checked byte for byte before any is trashed), and a local copy of a place's file to open.
use super::*;

#[tauri::command]
pub async fn sources_copies<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: Option<String>,
) -> Result<sources::copies::Redundancy, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        sources::copies::redundancy(id.map(SourceId).as_ref(), 500).map_err(text)
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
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
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let store = sources()?.store(&SourceId(id)).map_err(text)?;
        let folder = path.trim_matches('/').to_owned();
        let mut parts = Vec::new();
        for record in store.children(&folder, 10_000).map_err(text)? {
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
        parts.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        Ok(parts)
    })
    .await
}

#[tauri::command]
pub async fn sources_copies_of<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: Option<String>,
    path: String,
) -> Result<Vec<sources::copies::Copy>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let sources = sources()?;
        let (source, relative) = match id {
            Some(id) => (SourceId(id), path.trim_matches('/').to_owned()),
            None => {
                let full = std::path::PathBuf::from(&path);
                let Some(source) = sources.holding(&full).map_err(text)? else {
                    return Ok(Vec::new());
                };
                let Some(root) = source.local_root() else {
                    return Ok(Vec::new());
                };
                let Some(relative) = sources::store::relative(root, &full) else {
                    return Ok(Vec::new());
                };
                (source.id, relative)
            }
        };
        let store = sources.store(&source).map_err(text)?;
        let Some(content) = store
            .get(&relative)
            .map_err(text)?
            .and_then(|record| record.content_id)
        else {
            return Ok(Vec::new());
        };
        Ok(sources::copies::copies_of(&content)
            .map_err(text)?
            .into_iter()
            .filter(|copy| !(copy.source == source.0 && copy.path == relative))
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn sources_duplicates<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<Vec<sources::copies::DuplicateSet>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || sources::copies::duplicates(300).map_err(text)).await
}

#[derive(Deserialize)]
pub struct CopyAt {
    source: String,
    path: String,
}

pub(crate) async fn whole_hash(source: &Source, path: &str) -> Result<blake3::Hash, String> {
    let provider = bytes::direct_provider_for(source).map_err(text)?;
    let stat = provider.stat(path).await.map_err(text)?;
    let mut hasher = blake3::Hasher::new();
    let mut at = 0u64;
    while at < stat.size {
        let chunk = provider
            .read_range(path, at, (8 * 1024 * 1024).min(stat.size - at))
            .await
            .map_err(text)?;
        if chunk.is_empty() {
            break;
        }
        at += chunk.len() as u64;
        hasher.update(&chunk);
    }
    if at != stat.size {
        return Err("It changed while it was being read.".into());
    }
    Ok(hasher.finalize())
}

#[tauri::command]
pub async fn sources_trash_duplicates<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    keep: CopyAt,
    remove: Vec<CopyAt>,
) -> Result<Vec<Failure>, String> {
    crate::project::person_window(&webview)?;
    let sources = sources()?;
    let kept_source = sources
        .source(&SourceId(keep.source.clone()))
        .map_err(text)?;
    let kept = whole_hash(&kept_source, &keep.path).await?;
    let mut failed = Vec::new();
    for copy in remove {
        let shown = format!("{}/{}", copy.source, copy.path);
        let outcome: Result<(), String> = async {
            let source = sources
                .source(&SourceId(copy.source.clone()))
                .map_err(text)?;
            if whole_hash(&source, &copy.path).await? != kept {
                return Err(
                    "Its bytes differ from the copy you keep, so it was left alone.".into(),
                );
            }
            match &source.origin {
                Origin::Local { path: root, .. } => {
                    let full = sources::store::absolute(root, &copy.path);
                    let (_, failures) = crate::files::trash::trash_paths(&[full]);
                    match failures.into_iter().next() {
                        Some(failure) => Err(failure.error),
                        None => Ok(()),
                    }
                }
                Origin::Cloud { .. } => cloud::CloudProvider::for_source(&source)
                    .map_err(text)?
                    .trash(&copy.path)
                    .await
                    .map(drop)
                    .map_err(text),
                Origin::Computer { .. } => {
                    Err("Files on another computer are read from here, not changed.".into())
                }
            }
        }
        .await;
        if let Err(error) = outcome {
            failed.push(Failure { path: shown, error });
        }
    }
    changed();
    Ok(failed)
}

#[tauri::command]
pub async fn sources_open_copy<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: String,
    path: String,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let sources = sources()?;
    let source = sources.source(&SourceId(id)).map_err(text)?;
    let provider = bytes::provider_for(&source, &sources.dir().join("cache")).map_err(text)?;
    let stat = provider.stat(&path).await.map_err(text)?;
    if stat.folder {
        return Err("That's a folder.".into());
    }
    if stat.size > OPENED_MOST {
        return Err(
            "That file is too large to open from here. Copy it to this computer first.".into(),
        );
    }
    let target: PathBuf =
        sources::store::absolute(&sources.dir().join("opened").join(&source.id.0), &path);
    if let Some(parent) = target.parent() {
        file_access::fs::create_dir_all(parent).map_err(text)?;
    }
    let mut out = Vec::with_capacity(stat.size as usize);
    let mut at = 0u64;
    while at < stat.size {
        let chunk = provider
            .read_range(&path, at, bytes::READ_MOST)
            .await
            .map_err(text)?;
        if chunk.is_empty() {
            break;
        }
        at += chunk.len() as u64;
        out.extend_from_slice(&chunk);
    }
    file_access::fs::write(&target, &out).map_err(text)?;
    Ok(target.display().to_string())
}

#[cfg(test)]
#[path = "copies_tests.rs"]
mod tests;
