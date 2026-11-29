use std::path::Path;

use file_access::fs;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::bundle::{self, AddFile};
use crate::registry::files::RegistryFile;

fn pinned(id: &str, version: &str) -> Option<Vec<(String, RegistryFile)>> {
    let entry = crate::registry::current().app(id)?;
    if entry.get("version").and_then(Value::as_str) != Some(version) {
        return None;
    }
    let listed = entry
        .get("add_files")
        .cloned()
        .unwrap_or(Value::Array(Vec::new()));
    let files: Vec<AddFile> = serde_json::from_value(listed).ok()?;
    Some(
        files
            .into_iter()
            .filter(|file| bundle::added_script_path(&file.path))
            .filter_map(|file| Some((file.path, file.source?)))
            .collect(),
    )
}

fn matches(file: &RegistryFile, bytes: &[u8]) -> bool {
    bytes.len() as u64 == file.size
        && file
            .sha256
            .eq_ignore_ascii_case(&hex::encode(Sha256::digest(bytes)))
}

fn in_place(dir: &Path, path: &str, file: &RegistryFile) -> bool {
    fs::read(dir.join(path)).is_ok_and(|bytes| matches(file, &bytes))
}

fn put(dir: &Path, path: &str, bytes: &[u8]) -> Result<(), String> {
    let target = dir.join(path);
    let parent = target
        .parent()
        .ok_or_else(|| "A file Misty adds to an app has no folder.".to_owned())?;
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "A file Misty adds to an app has no name.".to_owned())?;
    fs::create_dir_all(parent).map_err(|error| format!("Couldn't save the app: {error}"))?;
    let part = parent.join(format!(".{name}.{}.part", uuid::Uuid::new_v4()));
    let written = fs::write(&part, bytes).and_then(|()| fs::rename(&part, &target));
    if let Err(error) = written {
        let _ = fs::remove_file(&part);
        return Err(format!("Couldn't save the app: {error}"));
    }
    Ok(())
}

pub async fn refresh(id: &str, version: &str) -> Result<(), String> {
    let Some(files) = pinned(id, version).filter(|files| !files.is_empty()) else {
        return Ok(());
    };
    let dir = bundle::locate(id, version)?;
    let stale = {
        let dir = dir.clone();
        tauri::async_runtime::spawn_blocking(move || {
            files
                .into_iter()
                .filter(|(path, file)| !in_place(&dir, path, file))
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|error| error.to_string())?
    };
    for (path, file) in stale {
        let text = crate::registry::files::script(&file).await.map_err(|_| {
            "Couldn't get the app's integration from the registry. Check your connection and try again."
                .to_owned()
        })?;
        let dir = dir.clone();
        tauri::async_runtime::spawn_blocking(move || put(&dir, &path, text.as_bytes()))
            .await
            .map_err(|error| error.to_string())??;
    }
    Ok(())
}

pub fn refused(id: &str, version: &str, path: &str, bytes: &[u8]) -> bool {
    if !path.starts_with("misty/") {
        return false;
    }
    pinned(id, version).is_some_and(|files| {
        files
            .iter()
            .any(|(pinned, file)| pinned == path && !matches(file, bytes))
    })
}
