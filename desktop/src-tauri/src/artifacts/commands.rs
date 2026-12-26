use std::sync::Arc;

use serde_json::Value;

use super::{Artifact, Filter, Place, Source, Tags, Wire};

const MOST_BYTES: u64 = 2 * 1024 * 1024 * 1024;

fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own windows can do that.".into())
    }
}

fn safe(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn checked<S: AsRef<str>>(ids: &[S]) -> Result<(), String> {
    if ids.iter().all(|id| safe(id.as_ref())) {
        Ok(())
    } else {
        Err("That artifact isn't available.".into())
    }
}

fn header(request: &tauri::ipc::Request<'_>, name: &str) -> String {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| {
            percent_encoding::percent_decode_str(value)
                .decode_utf8()
                .ok()
        })
        .map(|value| value.into_owned())
        .unwrap_or_default()
}

fn body(request: &tauri::ipc::Request<'_>) -> Result<Arc<Vec<u8>>, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("The file didn't arrive.".into());
    };
    if bytes.is_empty() {
        return Err("An empty file can't be saved.".into());
    }
    if bytes.len() as u64 > MOST_BYTES {
        return Err("That file is larger than Misty saves as an artifact (2 GB).".into());
    }
    Ok(Arc::new(bytes.clone()))
}

#[tauri::command]
pub async fn project_artifacts_list(
    webview: tauri::Webview,
    space_id: String,
    agent_id: Option<String>,
    thread_id: Option<String>,
    trash: Option<bool>,
) -> Result<Vec<Artifact>, String> {
    person_window(&webview)?;
    checked(&[&space_id])?;
    for tag in [&agent_id, &thread_id].into_iter().flatten() {
        checked(&[tag])?;
    }
    let server = crate::server_api::active()?;
    let filter = Filter {
        agent_id: agent_id.as_deref(),
        thread_id: thread_id.as_deref(),
        trash: trash == Some(true),
    };
    Ok(super::list(&server, &space_id, &filter).await?)
}

#[tauri::command]
pub async fn project_artifact_get(
    webview: tauri::Webview,
    space_id: String,
    artifact_id: String,
) -> Result<Artifact, String> {
    person_window(&webview)?;
    checked(&[&space_id, &artifact_id])?;
    let server = crate::server_api::active()?;
    Ok(super::get(&server, &space_id, &artifact_id).await?)
}

#[tauri::command]
pub async fn project_artifact_open(
    webview: tauri::Webview,
    artifact: Value,
) -> Result<Artifact, String> {
    person_window(&webview)?;
    let wire: Wire =
        serde_json::from_value(artifact).map_err(|_| "That artifact can't be read.".to_string())?;
    checked(&[&wire.id])?;
    super::open_wire(wire)
}

#[tauri::command]
pub async fn project_artifact_content(
    webview: tauri::Webview,
    space_id: String,
    artifact_id: String,
    version: Option<u64>,
) -> Result<tauri::ipc::Response, String> {
    person_window(&webview)?;
    checked(&[&space_id, &artifact_id])?;
    let server = crate::server_api::active()?;
    let bytes = super::content(&server, &space_id, &artifact_id, version, MOST_BYTES).await?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn project_artifact_create(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
) -> Result<Artifact, String> {
    person_window(&webview)?;
    let bytes = body(&request)?;
    let space = header(&request, "x-space");
    let path = header(&request, "x-path");
    let name = header(&request, "x-name");
    let mime = header(&request, "x-mime");
    let place = header(&request, "x-place");
    let place: Place = if place.is_empty() {
        Place::default()
    } else {
        serde_json::from_str(&place).map_err(|_| "That artifact can't be saved.".to_string())?
    };
    checked(&[&space])?;
    if !place.notebook_id.is_empty() {
        checked(&[&place.notebook_id])?;
    }
    if path.len() > 4096 || path.chars().any(char::is_control) || mime.len() > 255 {
        return Err("That artifact can't be saved.".into());
    }
    let server = crate::server_api::active()?;
    let tags = Tags {
        agent_id: "",
        thread_id: "",
        path: &path,
        place,
    };
    super::create(
        &server,
        &space,
        &Source::Bytes(bytes),
        name.trim(),
        &mime,
        &tags,
    )
    .await
}

#[tauri::command]
pub async fn project_artifact_save_version(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
) -> Result<Artifact, String> {
    person_window(&webview)?;
    let bytes = body(&request)?;
    let space = header(&request, "x-space");
    let artifact = header(&request, "x-artifact");
    let base_version = header(&request, "x-base-version")
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|v| *v > 0);
    checked(&[&space, &artifact])?;
    let server = crate::server_api::active()?;
    super::add_version(
        &server,
        &space,
        &artifact,
        &Source::Bytes(bytes),
        base_version,
    )
    .await
}

#[tauri::command]
pub async fn project_artifact_rename(
    webview: tauri::Webview,
    space_id: String,
    artifact_id: String,
    name: String,
) -> Result<Artifact, String> {
    person_window(&webview)?;
    checked(&[&space_id, &artifact_id])?;
    let server = crate::server_api::active()?;
    super::rename(&server, &space_id, &artifact_id, &name).await
}
