use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde_json::Value;
use tauri::{
    http::{header, Request, Response, StatusCode},
    UriSchemeContext, UriSchemeResponder, Wry,
};

use crate::app::trusted_windows::asset_protocol::app_origin;

pub const SCHEME: &str = "misty-plugin";
pub const MAX_BUNDLE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_FILES: usize = 256;

const SANDBOX_PATH: &str = "/sandbox";
pub const ORCA_RUNTIME_PATH: &str = "/__orca/orca-runtime.mjs";
pub const ORCA_DECLARATIVE_HOST_PATH: &str = "/__orca/declarative-host.html";
const SANDBOX_HTML: &str = include_str!("sandbox.html");
const ORCA_RUNTIME_JS: &str = include_str!("orca_runtime.mjs");
const DECLARATIVE_HOST_HTML: &str = include_str!("declarative_host.html");
const HOST_MARK: &str = "__MISTY_HOST__";
const ENTRY_MARK: &str = "__MISTY_ENTRY__";
const DOCUMENT_MARK: &str = "__MISTY_DOCUMENT__";

const WINDOWS_RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

struct StagedBundle {
    owner_label: String,
    files: HashMap<String, (String, Vec<u8>)>,
}

static BUNDLES: LazyLock<Mutex<HashMap<String, StagedBundle>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn bundles() -> MutexGuard<'static, HashMap<String, StagedBundle>> {
    BUNDLES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn sanitize_install_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let normalized: String = trimmed
        .chars()
        .map(|ch| {
            if ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let clean = normalized.trim_matches('-').to_owned();
    if crate::apps::manifest::valid_id(&clean) {
        Some(clean)
    } else {
        None
    }
}

pub fn is_safe_asset_path(path: &str) -> bool {
    if path.is_empty()
        || path.len() > 512
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains('\0')
    {
        return false;
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return false;
        }
        let stem = segment.split('.').next().unwrap_or(segment);
        if WINDOWS_RESERVED_NAMES
            .iter()
            .any(|reserved| stem.eq_ignore_ascii_case(reserved))
        {
            return false;
        }
    }
    true
}

pub fn base_origin(install_id: &str) -> String {
    if cfg!(windows) {
        format!("http://{SCHEME}.{install_id}.localhost")
    } else {
        format!("{SCHEME}://{install_id}")
    }
}

pub fn sandbox_url(install_id: &str) -> String {
    format!("{}{SANDBOX_PATH}", base_origin(install_id))
}

pub fn entry_url(install_id: &str, entry: &str) -> Result<String, String> {
    if !is_safe_asset_path(entry) {
        return Err("Plugin entry path is unsafe.".into());
    }
    Ok(format!("{}/{entry}", base_origin(install_id)))
}

fn script_json(value: &str) -> String {
    Value::String(value.to_owned())
        .to_string()
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

pub fn declarative_host_url(
    install_id: &str,
    entry: &str,
    document_id: &str,
) -> Result<String, String> {
    if !is_safe_asset_path(entry) {
        return Err("Plugin entry path is unsafe.".into());
    }
    let base = format!("{}{ORCA_DECLARATIVE_HOST_PATH}", base_origin(install_id));
    let mut url = url::Url::parse(&base).map_err(|_| "Invalid declarative host URL.".to_owned())?;
    let doc: String = document_id.chars().take(256).collect();
    url.query_pairs_mut()
        .append_pair("entry", entry)
        .append_pair("document", if doc.is_empty() { "doc" } else { &doc });
    Ok(url.into())
}

pub fn render_declarative_host_html(entry: &str, document_id: &str) -> Result<String, String> {
    if !is_safe_asset_path(entry) {
        return Err("Plugin entry path is unsafe.".into());
    }
    let encoded_entry = format!(
        "/{}",
        entry
            .split('/')
            .map(|seg| url::form_urlencoded::byte_serialize(seg.as_bytes()).collect::<String>())
            .collect::<Vec<_>>()
            .join("/")
    );
    let doc: String = document_id.chars().take(256).collect();
    let doc = if doc.is_empty() { "doc" } else { doc.as_str() };
    Ok(DECLARATIVE_HOST_HTML
        .replace(ENTRY_MARK, &script_json(&encoded_entry))
        .replace(DOCUMENT_MARK, &script_json(doc)))
}

pub fn csp_header(frame_parent: Option<&str>) -> String {
    let base = "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; \
         img-src 'self' data: blob:; font-src 'self' data:; media-src 'self' data:; \
         connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'self'; form-action 'none'";
    match frame_parent {
        Some(parent) => format!("{base}; frame-ancestors {parent}"),
        None => base.to_owned(),
    }
}

fn content_type_for(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".html") || lower.ends_with(".htm") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else if lower.ends_with(".woff") {
        "font/woff"
    } else {
        "application/octet-stream"
    }
}

fn decode_asset_value(path: &str, value: &str) -> Result<(String, Vec<u8>), String> {
    if let Some(rest) = value.strip_prefix("data:") {
        if let Some((meta, encoded)) = rest.split_once(";base64,") {
            let bytes = BASE64
                .decode(encoded.as_bytes())
                .map_err(|_| format!("Invalid base64 asset for {path}."))?;
            let mime = if meta.is_empty() {
                content_type_for(path).to_owned()
            } else {
                meta.to_owned()
            };
            return Ok((mime, bytes));
        }
    }
    Ok((content_type_for(path).to_owned(), value.as_bytes().to_vec()))
}

pub fn stage_bundle(
    owner_label: &str,
    install_id: &str,
    assets: &HashMap<String, String>,
) -> Result<String, String> {
    let id = sanitize_install_id(install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    if assets.len() > MAX_FILES {
        return Err(format!("Plugin bundle exceeds {MAX_FILES} files."));
    }
    let mut files = HashMap::with_capacity(assets.len());
    let mut total_bytes: usize = 0;
    for (raw_path, value) in assets {
        let path = raw_path.replace('\\', "/");
        if !is_safe_asset_path(&path) {
            return Err(format!("Unsafe plugin asset path: {raw_path}"));
        }
        let (mime, bytes) = decode_asset_value(&path, value)?;
        if bytes.len() > MAX_FILE_BYTES {
            return Err(format!("Plugin asset {path} exceeds 2 MB."));
        }
        total_bytes = total_bytes
            .checked_add(bytes.len())
            .ok_or_else(|| "Plugin bundle size overflow.".to_owned())?;
        if total_bytes > MAX_BUNDLE_BYTES {
            return Err("Plugin bundle exceeds 16 MB.".to_owned());
        }
        files.insert(path, (mime, bytes));
    }
    bundles().insert(
        id.clone(),
        StagedBundle {
            owner_label: owner_label.to_owned(),
            files,
        },
    );
    Ok(id)
}

pub fn unstage_bundle(owner_label: &str, install_id: &str) {
    let Some(id) = sanitize_install_id(install_id) else {
        return;
    };
    let mut map = bundles();
    if map
        .get(&id)
        .is_some_and(|bundle| bundle.owner_label == owner_label)
    {
        map.remove(&id);
    }
}

pub fn unstage_window(owner_label: &str) {
    bundles().retain(|_, bundle| bundle.owner_label != owner_label);
}

fn extract_install_id(uri: &str) -> Option<(String, String)> {
    let parsed = url::Url::parse(uri).ok()?;
    let host = parsed.host_str()?;
    let id = if parsed.scheme() == SCHEME {
        host.to_owned()
    } else if parsed.scheme() == "http" {
        host.strip_prefix(&format!("{SCHEME}."))?
            .strip_suffix(".localhost")?
            .to_owned()
    } else {
        return None;
    };
    if !crate::apps::manifest::valid_id(&id) {
        return None;
    }
    Some((id, parsed.path().to_owned()))
}

fn refused(code: StatusCode) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(code)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Cow::Borrowed(&[][..]))
        .expect("static response")
}

pub fn handle(
    context: UriSchemeContext<'_, Wry>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    if *request.method() != tauri::http::Method::GET {
        responder.respond(refused(StatusCode::METHOD_NOT_ALLOWED));
        return;
    }
    let Some((install_id, path)) = extract_install_id(&request.uri().to_string()) else {
        responder.respond(refused(StatusCode::NOT_FOUND));
        return;
    };
    let label = context.webview_label();
    let is_person = crate::browser::app_windows::is_person_window(label);
    let is_bound_frame = super::frames::frame_matches_install(label, &install_id);

    let host = app_origin(context.app_handle());
    if path == SANDBOX_PATH {
        if !is_person {
            responder.respond(refused(StatusCode::FORBIDDEN));
            return;
        }
        let html = SANDBOX_HTML.replace(HOST_MARK, &Value::String(host.clone()).to_string());
        let response = Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CONTENT_SECURITY_POLICY, csp_header(Some(&host)))
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CACHE_CONTROL, "no-store")
            .header("Referrer-Policy", "no-referrer")
            .body(Cow::Owned(html.into_bytes()))
            .unwrap_or_else(|_| refused(StatusCode::INTERNAL_SERVER_ERROR));
        responder.respond(response);
        return;
    }

    if path == ORCA_RUNTIME_PATH {
        if !(is_person || is_bound_frame) {
            responder.respond(refused(StatusCode::FORBIDDEN));
            return;
        }
        let csp = if is_person {
            csp_header(Some(&host))
        } else {
            csp_header(None)
        };
        let response = Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/javascript; charset=utf-8")
            .header(header::CONTENT_SECURITY_POLICY, csp)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CACHE_CONTROL, "no-store")
            .header("Referrer-Policy", "no-referrer")
            .body(Cow::Borrowed(ORCA_RUNTIME_JS.as_bytes()))
            .unwrap_or_else(|_| refused(StatusCode::INTERNAL_SERVER_ERROR));
        responder.respond(response);
        return;
    }

    if path == ORCA_DECLARATIVE_HOST_PATH {
        if !(is_person || is_bound_frame) {
            responder.respond(refused(StatusCode::FORBIDDEN));
            return;
        }
        let parsed = url::Url::parse(&request.uri().to_string()).ok();
        let entry = parsed
            .as_ref()
            .and_then(|u| u.query_pairs().find(|(k, _)| k == "entry").map(|(_, v)| v.into_owned()))
            .unwrap_or_default();
        let document = parsed
            .as_ref()
            .and_then(|u| u.query_pairs().find(|(k, _)| k == "document").map(|(_, v)| v.into_owned()))
            .unwrap_or_else(|| "doc".to_owned());
        let Ok(html) = render_declarative_host_html(&entry, &document) else {
            responder.respond(refused(StatusCode::BAD_REQUEST));
            return;
        };
        let csp = if is_person {
            csp_header(Some(&host))
        } else {
            csp_header(None)
        };
        let response = Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CONTENT_SECURITY_POLICY, csp)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CACHE_CONTROL, "no-store")
            .header("Referrer-Policy", "no-referrer")
            .body(Cow::Owned(html.into_bytes()))
            .unwrap_or_else(|_| refused(StatusCode::INTERNAL_SERVER_ERROR));
        responder.respond(response);
        return;
    }

    let rel = path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if !is_safe_asset_path(rel) {
        responder.respond(refused(StatusCode::BAD_REQUEST));
        return;
    }

    let asset = {
        let map = bundles();
        let Some(bundle) = map.get(&install_id) else {
            responder.respond(refused(StatusCode::NOT_FOUND));
            return;
        };
        let allowed = (is_person && bundle.owner_label == label) || is_bound_frame;
        if !allowed {
            responder.respond(refused(StatusCode::FORBIDDEN));
            return;
        }
        bundle.files.get(rel).cloned()
    };

    let Some((mime, bytes)) = asset else {
        responder.respond(refused(StatusCode::NOT_FOUND));
        return;
    };
    let csp = if is_person {
        csp_header(Some(&host))
    } else {
        csp_header(None)
    };
    let response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_SECURITY_POLICY, csp)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .header("Referrer-Policy", "no-referrer")
        .body(Cow::Owned(bytes))
        .unwrap_or_else(|_| refused(StatusCode::INTERNAL_SERVER_ERROR));
    responder.respond(response);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_and_windows_reserved_names() {
        assert!(is_safe_asset_path("dist/panel.html"));
        assert!(is_safe_asset_path("assets/icon.png"));
        for bad in [
            "",
            "/etc/passwd",
            "../secret.txt",
            "a/../b.html",
            "a\\b.html",
            "CON",
            "dist/nul.html",
            "COM1.js",
            "lpt9.css",
            "bad\0name.html",
        ] {
            assert!(!is_safe_asset_path(bad), "expected {bad:?} to be rejected");
        }
    }

    #[test]
    fn stages_and_enforces_bundle_size_caps() {
        let mut assets = HashMap::new();
        assets.insert("dist/index.html".into(), "<h1>ok</h1>".into());
        let id = stage_bundle("window-1", "file.pr-radar", &assets).unwrap();
        assert_eq!(id, "file-pr-radar");
        unstage_bundle("window-1", &id);

        let mut huge = HashMap::new();
        huge.insert("big.js".into(), "a".repeat(MAX_FILE_BYTES + 1));
        assert!(stage_bundle("window-1", "huge-ext", &huge).is_err());
    }

    #[test]
    fn csp_blocks_network_and_objects() {
        let header = csp_header(Some("tauri://localhost"));
        assert!(header.contains("connect-src 'none'"));
        assert!(header.contains("object-src 'none'"));
        assert!(header.contains("frame-ancestors tauri://localhost"));
    }

    #[test]
    fn declarative_host_validates_entry_and_escapes_script_breakouts() {
        let url = declarative_host_url("demo-ext", "dist/panel.mjs", "doc:1").unwrap();
        assert!(url.contains("/__orca/declarative-host.html?"));
        assert!(url.contains("entry=dist%2Fpanel.mjs"));
        assert!(declarative_host_url("demo-ext", "../evil.mjs", "doc:1").is_err());

        let html = render_declarative_host_html("dist/panel.mjs", "doc</script><img").unwrap();
        assert!(html.contains("\"orca\":\"/__orca/orca-runtime.mjs\""));
        assert!(!html.contains("doc</script>"));
        assert!(html.contains("doc\\u003c/script>"));
        assert!(render_declarative_host_html("../secret.mjs", "doc").is_err());
    }
}
