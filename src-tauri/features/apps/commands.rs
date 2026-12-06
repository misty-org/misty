use std::time::Duration;

use futures_util::StreamExt;
use tauri::{AppHandle, Webview};

use super::added_files;
use super::bundle;
use super::installed;
use super::manifest::{AppManifest, Permission};
use super::mcp;
use super::permissions::{self, Kind};
use crate::project::person_window;

const MAX_DOWNLOAD_BYTES: u64 = 256 << 20;

#[tauri::command]
pub async fn space_app_bundle_manifest(
    webview: Webview,
    app_id: String,
    version: String,
) -> Result<Option<AppManifest>, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || bundle::installed_manifest(&app_id, &version))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn space_app_bundle_install(
    webview: Webview,
    app_id: String,
    version: String,
    url: String,
    sha256: String,
    wrap: Option<bundle::Wrap>,
) -> Result<AppManifest, String> {
    person_window(&webview)?;
    install_bundle(app_id, version, url, sha256, wrap, |_, _| {}, None).await
}

pub(crate) async fn install_bundle(
    app_id: String,
    version: String,
    url: String,
    sha256: String,
    wrap: Option<bundle::Wrap>,
    progress: impl FnMut(u64, u64) + Send,
    control: Option<&crate::registry::download::Control>,
) -> Result<AppManifest, String> {
    let mut wrap = wrap;
    if let Some(wrap) = wrap.as_mut() {
        for file in &mut wrap.add_files {
            if let Some(source) = &file.source {
                file.content = crate::registry::files::script(source).await?;
            }
        }
    }
    let bytes = match control {
        Some(control) => {
            let partial = partial_bundle(&app_id, &version)?;
            download_kept(&url, MAX_DOWNLOAD_BYTES, &partial, progress, control).await?
        }
        None => download_with(&url, MAX_DOWNLOAD_BYTES, progress).await?,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let root = bundle::cache_root()?;
        match &wrap {
            Some(wrap) => bundle::install_wrapped(&root, &app_id, &version, &bytes, &sha256, wrap),
            None => bundle::install_zip(&root, &app_id, &version, &bytes, &sha256),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) fn partial_bundle(app_id: &str, version: &str) -> Result<std::path::PathBuf, String> {
    Ok(bundle::cache_root()?.join(format!("{app_id}@{version}.partial")))
}

async fn download_kept(
    url: &str,
    max: u64,
    partial: &std::path::Path,
    mut progress: impl FnMut(u64, u64) + Send,
    control: &crate::registry::download::Control,
) -> Result<Vec<u8>, String> {
    use crate::registry::download::{PAUSED, STOPPED};
    let parsed = url::Url::parse(url).map_err(|_| "That isn't an address.".to_owned())?;
    #[cfg(debug_assertions)]
    if parsed.scheme() == "file" {
        return crate::registry::local::read_build(&parsed, max);
    }
    if parsed.scheme() != "https" {
        return Err("Apps download only over https.".into());
    }
    let mut bytes = file_access::fs::read(partial).unwrap_or_default();
    if bytes.len() as u64 >= max {
        bytes.clear();
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|error| error.to_string())?;
    let mut request = client.get(parsed);
    if !bytes.is_empty() {
        request = request.header(reqwest::header::RANGE, format!("bytes={}-", bytes.len()));
    }
    let response = request
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|_| {
            "Couldn't download the app. Check your connection and try again.".to_owned()
        })?;
    if response.url().scheme() != "https" {
        return Err("Apps download only over https.".into());
    }
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        bytes.clear();
    }
    let kept = bytes.len() as u64;
    let total = response.content_length().map_or(0, |length| length + kept);
    if total > max {
        return Err("The app is larger than a bundle may be.".into());
    }
    let mut stream = response.bytes_stream();
    progress(kept, total);
    loop {
        if control.wants_stop() {
            let _ = file_access::fs::remove_file(partial);
            return Err(STOPPED.into());
        }
        if control.wants_pause() {
            file_access::fs::write(partial, &bytes).map_err(|error| error.to_string())?;
            return Err(PAUSED.into());
        }
        let Some(chunk) = stream.next().await else {
            break;
        };
        let chunk = chunk.map_err(|_| {
            "Couldn't download the app. Check your connection and try again.".to_owned()
        })?;
        if (bytes.len() + chunk.len()) as u64 > max {
            return Err("The app is larger than a bundle may be.".into());
        }
        bytes.extend_from_slice(&chunk);
        progress(bytes.len() as u64, total);
    }
    let _ = file_access::fs::remove_file(partial);
    Ok(bytes)
}

pub(crate) async fn download(url: &str, max: u64) -> Result<Vec<u8>, String> {
    download_with(url, max, |_, _| {}).await
}

pub(crate) async fn download_with(
    url: &str,
    max: u64,
    mut progress: impl FnMut(u64, u64) + Send,
) -> Result<Vec<u8>, String> {
    let parsed = url::Url::parse(url).map_err(|_| "That isn't an address.".to_owned())?;
    #[cfg(debug_assertions)]
    if parsed.scheme() == "file" {
        return crate::registry::local::read_build(&parsed, max);
    }
    if parsed.scheme() != "https" {
        return Err("Apps download only over https.".into());
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(parsed)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|_| {
            "Couldn't download the app. Check your connection and try again.".to_owned()
        })?;
    if response.url().scheme() != "https" {
        return Err("Apps download only over https.".into());
    }
    if response.content_length().is_some_and(|length| length > max) {
        return Err("The app is larger than a bundle may be.".into());
    }
    let total = response.content_length().unwrap_or(0);
    let mut bytes = Vec::with_capacity(total.min(max) as usize);
    let mut stream = response.bytes_stream();
    progress(0, total);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| {
            "Couldn't download the app. Check your connection and try again.".to_owned()
        })?;
        if (bytes.len() + chunk.len()) as u64 > max {
            return Err("The app is larger than a bundle may be.".into());
        }
        bytes.extend_from_slice(&chunk);
        progress(bytes.len() as u64, total);
    }
    Ok(bytes)
}

#[tauri::command]
pub async fn space_app_session_open(
    webview: Webview,
    app: AppHandle,
    space_id: String,
    app_id: String,
    version: String,
) -> Result<String, String> {
    person_window(&webview)?;
    let installed = installed::find(&app, &app_id)?
        .ok_or_else(|| "That app isn't on this computer.".to_owned())?;
    if installed.version != version {
        return Err("This computer has another version of the app. Open it again.".into());
    }
    let approved: Vec<Permission> = installed.permissions;
    added_files::refresh(&app_id, &version).await?;
    let label = webview.label().to_owned();
    let generation = permissions::window_generation(&label);
    tauri::async_runtime::spawn_blocking(move || {
        let manifest = bundle::read_manifest(&app_id, &version)?;
        if !manifest.runs_here() {
            return Err(format!("{} isn't made for this computer.", manifest.name));
        }
        permissions::open_since(&manifest, &space_id, &label, &approved, generation)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(serde::Serialize)]
pub struct Refusal {
    denied: bool,
    message: String,
}

fn refused(message: String) -> Refusal {
    Refusal {
        denied: true,
        message,
    }
}

#[tauri::command]
pub fn space_app_session_check(
    webview: Webview,
    session: String,
    kind: String,
    name: String,
) -> Result<(), Refusal> {
    person_window(&webview).map_err(refused)?;
    let kind = match kind.as_str() {
        "call" => Kind::Call,
        "subscribe" => Kind::Subscribe,
        _ => return Err(refused("That isn't a kind of call.".into())),
    };
    permissions::check(&session, webview.label(), kind, &name).map_err(refused)
}

#[tauri::command]
pub fn space_app_mcp_register(
    webview: Webview,
    session: String,
    tools: Vec<serde_json::Value>,
) -> Result<usize, String> {
    person_window(&webview)?;
    mcp::register(&session, webview.label(), &tools)
}

#[tauri::command]
pub fn space_app_tools_standby(
    webview: Webview,
    app_id: String,
    space_id: Option<String>,
    tools: Vec<serde_json::Value>,
) -> Result<usize, String> {
    person_window(&webview)?;
    mcp::register_standby(webview.label(), &app_id, space_id.as_deref(), &tools)
}

#[tauri::command]
pub fn space_app_tools_withdraw(webview: Webview, app_id: String) -> Result<(), String> {
    person_window(&webview)?;
    mcp::unregister_standby(webview.label(), &app_id);
    Ok(())
}

#[derive(serde::Deserialize)]
pub struct AppAbout {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    brief: Option<String>,
    #[serde(default)]
    category: Option<String>,
}

#[tauri::command]
pub fn space_apps_describe(webview: Webview, apps: Vec<AppAbout>) -> Result<(), String> {
    person_window(&webview)?;
    mcp::describe(
        apps.into_iter()
            .map(|app| {
                (
                    app.id,
                    mcp::About {
                        name: app.name,
                        description: app.description,
                        brief: app.brief.filter(|brief| !brief.trim().is_empty()),
                        category: app.category.and_then(|category| {
                            serde_json::from_value(serde_json::Value::String(category)).ok()
                        }),
                    },
                )
            })
            .collect(),
    );
    Ok(())
}

#[tauri::command]
pub fn space_app_mcp_unregister(webview: Webview, session: String) -> Result<(), String> {
    person_window(&webview)?;
    mcp::unregister(&session, webview.label());
    Ok(())
}

#[tauri::command]
pub fn space_app_session_close(webview: Webview, session: String) -> Result<(), String> {
    person_window(&webview)?;
    mcp::unregister(&session, webview.label());
    permissions::close(&session, webview.label());
    Ok(())
}
