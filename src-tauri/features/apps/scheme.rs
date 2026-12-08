use std::borrow::Cow;

use tauri::{
    http::{header, Request, Response, StatusCode},
    UriSchemeContext, UriSchemeResponder, Wry,
};

use super::bundle::{self, FileError};
use super::frames;
use super::manifest::Permission;

pub const SCHEME: &str = "misty-app";

const OWN_SOURCES: &str = if cfg!(windows) {
    "'self'"
} else {
    "'self' misty-app:"
};

#[cfg(test)]
fn policy(frame_parent: &str, inline_scripts: bool, hosts: &[String]) -> String {
    scripts_policy(frame_parent, inline_scripts, false, hosts, &[])
}

fn scripts_policy(
    frame_parent: &str,
    inline_scripts: bool,
    eval_scripts: bool,
    hosts: &[String],
    local_ports: &[u16],
) -> String {
    let inline = match (inline_scripts, eval_scripts) {
        (true, true) => " 'unsafe-inline' 'unsafe-eval'",
        (true, false) => " 'unsafe-inline'",
        (false, true) => " 'unsafe-eval'",
        (false, false) => "",
    };
    let network: String = hosts
        .iter()
        .filter(|host| super::manifest::valid_host(host))
        .map(|host| format!(" https://{host} wss://{host}"))
        .chain(local_ports.iter().map(|port| {
            format!(" http://127.0.0.1:{port} ws://127.0.0.1:{port} http://localhost:{port} ws://localhost:{port}")
        }))
        .collect();
    format!(
        "default-src 'none'; script-src {own} 'wasm-unsafe-eval'{inline}; style-src {own} 'unsafe-inline'; \
         img-src {own} data: blob:{network}; font-src {own} data:; manifest-src {own}; media-src {own} blob: data:{network}; \
         connect-src {own} data: blob:{network}; worker-src {own} blob:; child-src blob:; frame-src 'none'; \
         object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors {frame_parent}",
        own = OWN_SOURCES
    )
}

const VIEW_PATH: &str = "/__misty/mcp-view";

fn with_tag(html: &[u8], tag: &str) -> Vec<u8> {
    let lower = html.to_ascii_lowercase();
    let at = lower
        .windows(5)
        .position(|window| window == b"<head")
        .and_then(|start| {
            lower[start..]
                .iter()
                .position(|byte| *byte == b'>')
                .map(|end| start + end + 1)
        })
        .unwrap_or(0);
    let mut out = Vec::with_capacity(html.len() + tag.len());
    out.extend_from_slice(&html[..at]);
    out.extend_from_slice(tag.as_bytes());
    out.extend_from_slice(&html[at..]);
    out
}

pub fn handle(
    context: UriSchemeContext<'_, Wry>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let label = context.webview_label().to_owned();
    if !frames::is_app_page(&label) {
        responder.respond(status(StatusCode::FORBIDDEN));
        return;
    }
    let app = context.app_handle().clone();
    tauri::async_runtime::spawn(async move {
        let response = serve_page(&app, &request, &label, NOT_FRAMED).await;
        responder.respond(response.unwrap_or_else(status));
    });
}

const NOT_FRAMED: &str = "'none'";

async fn serve_page(
    app: &tauri::AppHandle,
    request: &Request<Vec<u8>>,
    label: &str,
    frame_parent: &str,
) -> Result<Response<Cow<'static, [u8]>>, StatusCode> {
    let mount = frames::mount_of(label).ok_or(StatusCode::FORBIDDEN)?;
    match from_root(mount, requested(request.uri()).ok_or(StatusCode::FORBIDDEN)?) {
        Target::Bytes(reference) => page_bytes(request, mount, &reference),
        Target::View if frames::serves(label, None) => {
            serve_target(request, Target::View, frame_parent, &[]).await
        }
        Target::App { id, version, file } if frames::runs(mount, &id, &version) => {
            let app = app.clone();
            let app_id = id.clone();
            let local_approved = tokio::task::spawn_blocking(move || {
                super::installed::find(&app, &app_id)
                    .ok()
                    .flatten()
                    .is_some_and(|installed| installed.permissions.contains(&Permission::Local))
            })
            .await
            .unwrap_or(false);
            let local_ports = if local_approved {
                super::servers::running_ports(&id)
            } else {
                Vec::new()
            };
            serve_target(
                request,
                Target::App { id, version, file },
                frame_parent,
                &local_ports,
            )
            .await
        }
        _ => Err(StatusCode::FORBIDDEN),
    }
}

fn from_root(mount: &str, target: Target) -> Target {
    let Target::App { id, version, file } = target else {
        return target;
    };
    let running = frames::version_of(mount).filter(|running| {
        *running != version && frames::app_of(mount).as_deref() == Some(id.as_str())
    });
    let Some(running) = running else {
        return Target::App { id, version, file };
    };
    let Ok(first) = percent_encoding::percent_decode_str(&version).decode_utf8() else {
        return Target::App { id, version, file };
    };
    let file = if file.is_empty() {
        first.into_owned()
    } else {
        format!("{first}/{file}")
    };
    Target::App {
        id,
        version: running,
        file,
    }
}

fn page_bytes(
    request: &Request<Vec<u8>>,
    mount: &str,
    reference: &str,
) -> Result<Response<Cow<'static, [u8]>>, StatusCode> {
    let token = request
        .headers()
        .get(frames::TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .filter(|token| frames::page_token(mount, token))
        .ok_or(StatusCode::FORBIDDEN)?;
    let quiet = |code: StatusCode, body: Vec<u8>| {
        Response::builder()
            .status(code)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header(header::CONTENT_LENGTH, body.len())
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CACHE_CONTROL, "no-store")
            .body(Cow::Owned(body))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    };
    match *request.method() {
        tauri::http::Method::GET => frames::take_bytes(mount, Some(token), reference)
            .ok_or(StatusCode::NOT_FOUND)
            .and_then(|body| quiet(StatusCode::OK, body)),
        tauri::http::Method::POST => {
            frames::put_bytes(mount, Some(token), reference, request.body().clone())
                .map_err(|_| StatusCode::FORBIDDEN)?;
            quiet(StatusCode::NO_CONTENT, Vec::new())
        }
        tauri::http::Method::DELETE => {
            frames::take_bytes(mount, Some(token), reference);
            quiet(StatusCode::NO_CONTENT, Vec::new())
        }
        _ => Err(StatusCode::METHOD_NOT_ALLOWED),
    }
}

fn status(code: StatusCode) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(code)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Cow::Borrowed(&[][..]))
        .expect("static response")
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Target {
    View,
    Bytes(String),
    App {
        id: String,
        version: String,
        file: String,
    },
}

pub(crate) fn requested(uri: &tauri::http::Uri) -> Option<Target> {
    let path = uri.path();
    if path == VIEW_PATH {
        return Some(Target::View);
    }
    if let Some(reference) = path.strip_prefix(frames::BYTES_PATH) {
        return Some(Target::Bytes(reference.to_owned()));
    }
    let rest = path.strip_prefix('/')?;
    let (id, rest) = match uri.host() {
        Some("localhost" | "misty-app.localhost") | None => {
            rest.split_once('/').unwrap_or((rest, ""))
        }
        Some(host) => (app_host(host), rest),
    };
    let (version, file) = rest.split_once('/').unwrap_or((rest, ""));
    if id.is_empty() || id.starts_with("__") || version.is_empty() {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(file)
        .decode_utf8()
        .ok()?;
    Some(Target::App {
        id: id.to_owned(),
        version: version.to_owned(),
        file: decoded.into_owned(),
    })
}

fn app_host(host: &str) -> &str {
    let host = host.strip_prefix("misty-app.").unwrap_or(host);
    host.strip_suffix(".localhost").unwrap_or(host)
}

pub(crate) fn mime_of(path: &str) -> &'static str {
    let extension = path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("txt") => "text/plain; charset=utf-8",
        Some("mp3") => "audio/mpeg",
        Some("ogg") => "audio/ogg",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
async fn serve(
    request: &Request<Vec<u8>>,
    frame_parent: &str,
    local_ports: &[u16],
) -> Result<Response<Cow<'static, [u8]>>, StatusCode> {
    let target = requested(request.uri()).ok_or(StatusCode::FORBIDDEN)?;
    serve_target(request, target, frame_parent, local_ports).await
}

async fn serve_target(
    request: &Request<Vec<u8>>,
    target: Target,
    frame_parent: &str,
    local_ports: &[u16],
) -> Result<Response<Cow<'static, [u8]>>, StatusCode> {
    let (id, version, requested_file) = match target {
        Target::View => return view_page(request),
        Target::Bytes(_) => return Err(StatusCode::FORBIDDEN),
        Target::App { id, version, file } => (id, version, file),
    };
    let (mime, body, scripts, hosts, views) = tokio::task::spawn_blocking(move || {
        let dir = bundle::locate(&id, &version).map_err(|_| StatusCode::NOT_FOUND)?;
        let manifest = bundle::manifest_in(&dir, &id, &version)
            .ok()
            .flatten()
            .ok_or(StatusCode::NOT_FOUND)?;
        let file = if requested_file.is_empty() {
            manifest.entry.clone()
        } else {
            requested_file
        };
        let path = bundle::resolve_file_in(&dir, &file).map_err(|error| match error {
            FileError::Invalid => StatusCode::FORBIDDEN,
            FileError::NotFound => StatusCode::NOT_FOUND,
        })?;
        let mut body = file_access::fs::read(&path).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
            _ => StatusCode::FORBIDDEN,
        })?;
        if super::added_files::refused(&id, &version, &file, &body) {
            return Err(StatusCode::NOT_FOUND);
        }
        if file == manifest.entry {
            let integrated = manifest.mcp == Some(super::manifest::McpKind::Integration)
                || manifest.collab == Some(super::manifest::CollabKind::Integration);
            if let (true, Some(integration)) = (integrated, manifest.integration.as_deref()) {
                let up = "../".repeat(manifest.entry.matches('/').count());
                body = with_tag(
                    &body,
                    &format!(r#"<script src="{up}{integration}"></script>"#),
                );
            }
        }
        let hosts: Vec<String> = manifest
            .network
            .iter()
            .map(|entry| entry.host.clone())
            .collect();
        Ok::<_, StatusCode>((
            mime_of(&file),
            body,
            (manifest.inline_scripts, manifest.eval_scripts),
            hosts,
            manifest.mcp == Some(super::manifest::McpKind::McpApps),
        ))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
    let policy = scripts_policy(frame_parent, scripts.0, scripts.1, &hosts, local_ports);
    let policy = if views {
        policy.replace("frame-src 'none'", &format!("frame-src {OWN_SOURCES}"))
    } else {
        policy
    };
    reply(body, mime, policy)
}

fn view_page(request: &Request<Vec<u8>>) -> Result<Response<Cow<'static, [u8]>>, StatusCode> {
    let uri = request.uri();
    let host = match (uri.scheme_str(), uri.host()) {
        (Some(scheme), Some(host)) => format!("{scheme}://{host}"),
        _ => return Err(StatusCode::FORBIDDEN),
    };
    let declared =
        crate::agents::connected_apps::direct::sandbox::declared_at(&uri.to_string(), VIEW_PATH)
            .ok_or(StatusCode::NOT_FOUND)?;
    let policy = crate::agents::connected_apps::direct::sandbox::policy(&declared, OWN_SOURCES);
    let body = crate::agents::connected_apps::direct::sandbox::page(&host).into_bytes();
    Response::builder()
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CONTENT_LENGTH, body.len())
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, policy)
        .header(header::CACHE_CONTROL, "no-store")
        .body(Cow::Owned(body))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

fn reply(
    body: Vec<u8>,
    mime: &'static str,
    policy: String,
) -> Result<Response<Cow<'static, [u8]>>, StatusCode> {
    Response::builder()
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, body.len())
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, policy)
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Cow::Owned(body))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

#[cfg(test)]
mod tests;
