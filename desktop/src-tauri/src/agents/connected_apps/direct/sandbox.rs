use std::borrow::Cow;

use serde_json::Value;
use tauri::{
    http::{header, Request, Response, StatusCode},
    Runtime, UriSchemeContext, UriSchemeResponder,
};

use crate::app::trusted_windows::asset_protocol::app_origin;

pub const SCHEME: &str = "misty-view";
const PAGE_PATH: &str = "/sandbox";
const PAGE: &str = include_str!("sandbox.html");
const HOST_MARK: &str = "__MISTY_HOST__";
const MOST_SOURCES: usize = 32;

fn base() -> String {
    // tauri-runtime-cef always serves custom schemes over http://<scheme>.localhost on every OS.
    format!("http://{SCHEME}.localhost")
}

pub fn address(csp: &Value) -> String {
    let declared = if csp.is_object() {
        csp.to_string()
    } else {
        "{}".to_owned()
    };
    let query: String = url::form_urlencoded::byte_serialize(declared.as_bytes()).collect();
    format!("{}{PAGE_PATH}?csp={query}", base())
}

fn valid_source(source: &str) -> bool {
    let Some((scheme, rest)) = source.split_once("://") else {
        return false;
    };
    let scheme_ok = scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = authority.split_once(':').unwrap_or((authority, ""));
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '*'));
    let port_ok = port.is_empty()
        || port == "*"
        || (port.len() <= 5 && port.chars().all(|c| c.is_ascii_digit()));
    let path_ok = path
        .chars()
        .all(|c| !c.is_whitespace() && !matches!(c, ';' | ',' | '\'' | '"'));
    scheme_ok && host_ok && port_ok && path_ok && source.len() <= 256
}

fn sources(csp: &Value, key: &str) -> String {
    csp[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|source| valid_source(source))
        .take(MOST_SOURCES)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn policy(csp: &Value, frame_parent: &str) -> String {
    let resources = sources(csp, "resourceDomains");
    let and = if resources.is_empty() {
        String::new()
    } else {
        format!(" {resources}")
    };
    let or = |value: String, fallback: &str| {
        if value.is_empty() {
            fallback.to_owned()
        } else {
            value
        }
    };
    let connect = or(sources(csp, "connectDomains"), "'none'");
    let frames = or(sources(csp, "frameDomains"), "'none'");
    let base_uri = or(sources(csp, "baseUriDomains"), "'self'");
    format!(
        "default-src 'none'; script-src 'self' 'unsafe-inline'{and}; style-src 'self' 'unsafe-inline'{and}; \
         img-src 'self' data:{and}; font-src 'self' data:{and}; media-src 'self' data:{and}; \
         connect-src {connect}; frame-src {frames}; base-uri {base_uri}; object-src 'none'; \
         frame-ancestors {frame_parent}"
    )
}

pub fn page(host: &str) -> String {
    PAGE.replace(HOST_MARK, &Value::String(host.to_owned()).to_string())
}

pub fn declared_at(uri: &str, path: &str) -> Option<Value> {
    let url = url::Url::parse(uri).ok()?;
    if url.path() != path {
        return None;
    }
    let csp = url
        .query_pairs()
        .find(|(key, _)| key == "csp")
        .map(|(_, value)| value.into_owned())
        .unwrap_or_else(|| "{}".to_owned());
    serde_json::from_str::<Value>(&csp)
        .ok()
        .filter(Value::is_object)
}

fn refused(code: StatusCode) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(code)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Cow::Borrowed(&[][..]))
        .expect("static response")
}

pub fn handle<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    if !crate::browser::app_windows::is_person_window(context.webview_label()) {
        responder.respond(refused(StatusCode::FORBIDDEN));
        return;
    }
    if *request.method() != tauri::http::Method::GET {
        responder.respond(refused(StatusCode::METHOD_NOT_ALLOWED));
        return;
    }
    let Some(csp) = declared_at(&request.uri().to_string(), PAGE_PATH) else {
        responder.respond(refused(StatusCode::NOT_FOUND));
        return;
    };
    let host = app_origin(context.app_handle());
    let page = page(&host);
    let response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CONTENT_SECURITY_POLICY, policy(&csp, &host))
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .header("Referrer-Policy", "no-referrer")
        .body(Cow::Owned(page.into_bytes()))
        .unwrap_or_else(|_| refused(StatusCode::INTERNAL_SERVER_ERROR));
    responder.respond(response);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_declared_origins_reach_the_policy() {
        let csp = json!({
            "connectDomains": ["https://api.example.com", "https://x.com; script-src *"],
            "resourceDomains": ["https://*.cdn.example.com", "'unsafe-eval'"],
        });
        let policy = policy(&csp, "tauri://localhost");
        assert!(policy.contains("connect-src https://api.example.com;"));
        assert!(policy.contains("script-src 'self' 'unsafe-inline' https://*.cdn.example.com;"));
        assert!(!policy.contains("unsafe-eval"));
        assert!(!policy.contains("x.com"));
        assert!(policy.contains("frame-src 'none'"));
        assert!(policy.ends_with("frame-ancestors tauri://localhost"));
    }

    #[test]
    fn nothing_declared_keeps_the_strict_default() {
        let policy = policy(&json!({}), "tauri://localhost");
        assert!(policy.contains("connect-src 'none'"));
        assert!(policy.contains("base-uri 'self'"));
        assert!(policy.contains("img-src 'self' data:;"));
    }
}
