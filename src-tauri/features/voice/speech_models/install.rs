use std::sync::LazyLock;

use serde_json::json;
use tauri::{AppHandle, Emitter, Runtime, State, Webview};

use super::*;
use crate::models::install::{download_to, unpack};

#[tauri::command]
pub async fn speech_install(
    app: AppHandle,
    webview: Webview,
    state: State<'_, SpeechModelsState>,
    id: String,
) -> Result<(), String> {
    require_person(&webview)?;
    let package = package_of(&id).ok_or_else(|| "Misty doesn't know that model.".to_string())?;
    let key = package_key(&package);
    {
        let mut installing = state.installing.lock().map_err(|_| "Busy.".to_string())?;
        if installing.values().any(|busy| *busy == key) {
            return Ok(());
        }
        installing.insert(id.clone(), key);
    }
    let owner = webview.label().to_string();
    let result = install_all(&app, &owner, &id, &package).await;
    if let Ok(mut installing) = state.installing.lock() {
        installing.remove(&id);
    }
    let payload = match &result {
        Ok(()) => json!({ "id": id, "phase": "done" }),
        Err(error) => json!({ "id": id, "phase": "failed", "error": error }),
    };
    let _ = app.emit_to(owner.as_str(), INSTALL_EVENT, payload);
    result
}

static VAD_INSTALL: LazyLock<tokio::sync::Mutex<()>> =
    LazyLock::new(|| tokio::sync::Mutex::new(()));

async fn install_all<R: Runtime>(
    app: &AppHandle<R>,
    owner: &str,
    id: &str,
    package: &Package,
) -> Result<(), String> {
    if hearing(id).is_some() {
        if let Some(vad) = vad_entry() {
            let _held = VAD_INSTALL.lock().await;
            if !installed(&vad.package) {
                install_package(app, owner, &vad.id, &vad.package, false).await?;
            }
        }
    }
    let previous = pins().get(id).cloned();
    if !installed(package) {
        install_package(app, owner, id, package, true).await?;
    }
    for entry in entries_sharing(package) {
        set_pin(&entry, Some(&package.sha256));
    }
    set_pin(id, Some(&package.sha256));
    if let Some(previous) =
        previous.filter(|previous| !previous.eq_ignore_ascii_case(&package.sha256))
    {
        let still_used = pins()
            .values()
            .any(|pin| pin.eq_ignore_ascii_case(&previous));
        if !still_used {
            let old = Package {
                sha256: previous,
                ..package.clone()
            };
            if let Some(dir) = package_dir(&old) {
                let _ = file_access::fs::remove_dir_all(dir);
            }
        }
    }
    Ok(())
}

async fn install_package<R: Runtime>(
    app: &AppHandle<R>,
    owner: &str,
    id: &str,
    package: &Package,
    report: bool,
) -> Result<(), String> {
    let dir = package_dir(package).ok_or_else(|| "Misty has no folder for models.".to_string())?;
    let parent = dir
        .parent()
        .ok_or_else(|| "Misty has no folder for models.".to_string())?;
    file_access::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    if file_access::fs::exists(&dir) {
        file_access::fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
    }
    let file_name = package
        .url
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty() && !name.contains(".."))
        .ok_or_else(|| "That model's address isn't one Misty can use.".to_string())?
        .to_string();
    let download = parent.join(format!("{}.partial", package_key(package)));
    let progress = |received: u64, total: u64| {
        if report {
            let _ = app.emit_to(
                owner,
                INSTALL_EVENT,
                json!({ "id": id, "received": received, "total": total }),
            );
        }
    };
    let matched = download_to(package.download_url(), &download, package.size, &progress).await;
    let matched = match matched {
        Ok(hash) => hash.eq_ignore_ascii_case(&package.sha256),
        Err(error) => {
            let _ = file_access::fs::remove_file(&download);
            return Err(error);
        }
    };
    if !matched {
        let _ = file_access::fs::remove_file(&download);
        return Err(
            "The download didn't match its published checksum, so it was thrown away. Try again."
                .into(),
        );
    }
    if report {
        let _ = app.emit_to(
            owner,
            INSTALL_EVENT,
            json!({ "id": id, "phase": "unpacking" }),
        );
    }
    file_access::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let placed = if package.kind == "tar.bz2" {
        let unpacked = unpack(&download, &dir).await;
        let _ = file_access::fs::remove_file(&download);
        unpacked
    } else {
        file_access::fs::rename(&download, dir.join(&file_name)).map_err(|error| error.to_string())
    };
    if let Err(error) = placed {
        let _ = file_access::fs::remove_dir_all(&dir);
        return Err(error);
    }
    file_access::fs::write(dir.join(COMPLETE), package.sha256.as_bytes())
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
