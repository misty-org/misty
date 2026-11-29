use std::borrow::Cow;

use tauri::{
    http::{header, Request, Response, StatusCode},
    UriSchemeContext, UriSchemeResponder, Wry,
};

use super::bundle::{self, FileError};
use super::frames;

pub const SCHEME: &str = "misty-app";

const OWN_SOURCES: &str = if cfg!(windows) {
    "'self'"
} else {
    "'self' misty-app:"
};

fn policy(frame_parent: &str, inline_scripts: bool, hosts: &[String]) -> String {
    server_policy(frame_parent, inline_scripts, false, hosts, None)
}

fn local_server(url: &str) -> bool {
    url.strip_prefix("http://127.0.0.1:")
        .and_then(|port| port.parse::<u16>().ok())
        .is_some_and(|port| port > 0)
}

fn server_policy(
    frame_parent: &str,
    inline_scripts: bool,
    eval_scripts: bool,
    hosts: &[String],
    server: Option<&str>,
) -> String {
    let inline = match (inline_scripts, eval_scripts) {
        (true, true) => " 'unsafe-inline' 'unsafe-eval'",
        (true, false) => " 'unsafe-inline'",
        (false, true) => " 'unsafe-eval'",
        (false, false) => "",
    };
    let mut network: String = hosts
        .iter()
        .filter(|host| super::manifest::valid_host(host))
        .map(|host| format!(" https://{host} wss://{host}"))
        .collect();
    if let Some(url) = server.filter(|url| local_server(url)) {
        network.push_str(&format!(" {url}"));
    }
    format!(
        "default-src 'none'; script-src {own} 'wasm-unsafe-eval'{inline}; style-src {own} 'unsafe-inline'; \
         img-src {own} data: blob:{network}; font-src {own} data:; media-src {own} blob: data:{network}; \
         connect-src {own} data: blob:{network}; worker-src {own} blob:; child-src blob:; frame-src 'none'; \
         object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors {frame_parent}",
        own = OWN_SOURCES
    )
}

const SHIM: &str = include_str!("shim.js");
const SHIM_PATH: &str = "/__misty/shim.js";
const SHIM_TAG: &str = r#"<script src="/__misty/shim.js"></script>"#;

const SCREEN: &str = include_str!("screen.js");
const SCREEN_PATH: &str = "/__misty/screen.js";
const VIEW_PATH: &str = "/__misty/mcp-view";
const SERVER_FILE: &str = "__misty/server.js";
const SCREEN_TAG: &str = r#"<script src="/__misty/screen.js"></script>"#;

pub(crate) fn with_shim(html: &[u8]) -> Vec<u8> {
    with_tag(html, SHIM_TAG)
}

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
    tauri::async_runtime::spawn(async move {
        let response = serve_page(&request, &label, NOT_FRAMED).await;
        responder.respond(response.unwrap_or_else(status));
    });
}

const NOT_FRAMED: &str = "'none'";

async fn serve_page(
    request: &Request<Vec<u8>>,
    label: &str,
    frame_parent: &str,
) -> Result<Response<Cow<'static, [u8]>>, StatusCode> {
    let mount = frames::mount_of(label).ok_or(StatusCode::FORBIDDEN)?;
    match requested(request.uri()).ok_or(StatusCode::FORBIDDEN)? {
        Target::Bytes(reference) => page_bytes(request, mount, &reference),
        Target::Shim | Target::Screen | Target::View if frames::serves(label, None) => {
            serve(request, frame_parent).await
        }
        Target::App { id, version, .. } if frames::runs(mount, &id, &version) => {
            serve(request, frame_parent).await
        }
        _ => Err(StatusCode::FORBIDDEN),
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
    Shim,
    Screen,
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
    if path == SHIM_PATH {
        return Some(Target::Shim);
    }
    if path == SCREEN_PATH {
        return Some(Target::Screen);
    }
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
    if id.is_empty() || version.is_empty() {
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

async fn serve(
    request: &Request<Vec<u8>>,
    frame_parent: &str,
) -> Result<Response<Cow<'static, [u8]>>, StatusCode> {
    let target = requested(request.uri()).ok_or(StatusCode::FORBIDDEN)?;
    let (id, version, requested_file) = match target {
        Target::Shim => {
            return reply(
                SHIM.as_bytes().to_vec(),
                "text/javascript; charset=utf-8",
                policy(frame_parent, false, &[]),
            )
        }
        Target::Screen => {
            return reply(
                SCREEN.as_bytes().to_vec(),
                "text/javascript; charset=utf-8",
                policy(frame_parent, false, &[]),
            )
        }
        Target::View => return view_page(request),
        Target::Bytes(_) => return Err(StatusCode::FORBIDDEN),
        Target::App { id, version, file } => (id, version, file),
    };
    let (mime, body, scripts, hosts, server, views) = tokio::task::spawn_blocking(move || {
        let dir = bundle::locate(&id, &version).map_err(|_| StatusCode::NOT_FOUND)?;
        let manifest = bundle::manifest_in(&dir, &id, &version)
            .ok()
            .flatten()
            .ok_or(StatusCode::NOT_FOUND)?;
        let server = if manifest.server {
            super::app_server::current_url(&id).filter(|url| local_server(url))
        } else {
            None
        };
        if manifest.server && requested_file == SERVER_FILE {
            let script = format!(
                "window.__MISTY_APP_SERVER__ = {};\n",
                serde_json::to_string(&server.clone().unwrap_or_default())
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            );
            return Ok::<_, StatusCode>((
                "text/javascript; charset=utf-8",
                script.into_bytes(),
                (false, false),
                Vec::new(),
                server,
                false,
            ));
        }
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
        if manifest.shim && file == manifest.entry {
            body = with_shim(&body);
        }
        if file == manifest.entry {
            let adapts = manifest.mcp == Some(super::manifest::McpKind::Adapter)
                || manifest.collab == Some(super::manifest::CollabKind::Adapter);
            if let (true, Some(adapter)) = (adapts, manifest.adapter.as_deref()) {
                let up = "../".repeat(manifest.entry.matches('/').count());
                body = with_tag(&body, &format!(r#"<script src="{up}{adapter}"></script>"#));
            }
            body = with_tag(&body, SCREEN_TAG);
            if manifest.server {
                let up = "../".repeat(manifest.entry.matches('/').count());
                body = with_tag(
                    &body,
                    &format!(r#"<script src="{up}{SERVER_FILE}"></script>"#),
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
            server,
            manifest.mcp == Some(super::manifest::McpKind::McpApps),
        ))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
    let policy = server_policy(
        frame_parent,
        scripts.0,
        scripts.1,
        &hosts,
        server.as_deref(),
    );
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
    let declared = crate::agents::connected_apps::direct::sandbox::declared_at(
        &uri.to_string(),
        VIEW_PATH,
    )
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
