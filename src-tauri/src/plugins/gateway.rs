use axum::{
    body::Body,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};

use serde_json::{json, Value};
use sha2::Digest;
use tauri::Webview;

use super::{connectors, secrets};
use crate::project::person_window;

pub fn byo_service(provider: &str) -> Result<String, String> {
    let clean = provider.trim().to_ascii_lowercase();
    let bytes = clean.as_bytes();
    if !(1..=32).contains(&bytes.len())
        || !bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
    {
        return Err(format!("Invalid OAuth provider identifier {provider:?}."));
    }
    Ok(format!("com.mistysys.oauth.byo.{clean}"))
}

pub fn resolve_connector_request(
    spec: &connectors::ConnectorSpec,
    rest: Option<&str>,
    query: Option<&str>,
    secret: Option<&str>,
) -> Result<(String, Option<(String, String)>), String> {
    let mut url_str = spec.base_url.trim_end_matches('/').to_owned();
    if let Some(path_rest) = rest.filter(|r| !r.is_empty()) {
        if path_rest.contains('\\') || path_rest.contains('\0') {
            return Err("Invalid connector request path.".into());
        }
        for seg in path_rest.split('/') {
            if seg == ".." {
                return Err("Path traversal is not permitted in connector requests.".into());
            }
        }
        url_str.push('/');
        url_str.push_str(path_rest.trim_start_matches('/'));
    }
    if let Some(q) = query.filter(|q| !q.is_empty()) {
        if url_str.contains('?') {
            url_str.push('&');
        } else {
            url_str.push('?');
        }
        url_str.push_str(q);
    }
    let parsed = url::Url::parse(&url_str).map_err(|_| "Invalid connector upstream URL.".to_owned())?;
    if !connectors::host_allowed(&parsed, &spec.allowed_hosts) {
        return Err("Connector target violates host allowlist or SSRF policy.".into());
    }
    let auth = secret.filter(|s| !s.trim().is_empty()).map(|tok| {
        let val = if spec.auth_scheme.is_empty() {
            tok.to_owned()
        } else {
            format!("{} {tok}", spec.auth_scheme)
        };
        (spec.auth_header.clone(), val)
    });
    Ok((parsed.to_string(), auth))
}

pub async fn try_forward_connector(
    server_id: &str,
    rest: Option<&str>,
    query: Option<&str>,
    method: &reqwest::Method,
    headers: &HeaderMap,
    body_bytes: &[u8],
    http: &reqwest::Client,
) -> Option<Response> {
    let spec = connectors::get_connector(server_id)?;
    let secret = if let Some(key) = spec.auth_secret_key.clone() {
        let install_id = spec.install_id.clone();
        tokio::task::spawn_blocking(move || {
            let service = secrets::secret_service(&install_id).ok()?;
            storage::keychain::load(&service, &key).ok().flatten()
        })
        .await
        .ok()
        .flatten()
    } else {
        None
    };

    let (target_url, auth_header) =
        match resolve_connector_request(&spec, rest, query, secret.as_deref()) {
            Ok(resolved) => resolved,
            Err(message) => return Some((StatusCode::FORBIDDEN, message).into_response()),
        };

    let mut req = http.request(method.clone(), &target_url);
    if let Some((hname, hval)) = auth_header {
        req = req.header(hname, hval);
    }
    for (name, value) in headers {
        let lower = name.as_str().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "host" | "authorization" | "content-length" | "connection" | "transfer-encoding"
        ) {
            continue;
        }
        if let (Ok(hname), Ok(hval)) = (
            reqwest::header::HeaderName::from_bytes(name.as_str().as_bytes()),
            reqwest::header::HeaderValue::from_bytes(value.as_bytes()),
        ) {
            req = req.header(hname, hval);
        }
    }
    if !body_bytes.is_empty() {
        req = req.body(body_bytes.to_vec());
    }
    let upstream_resp = match req.send().await {
        Ok(resp) => resp,
        Err(err) => {
            return Some((StatusCode::BAD_GATEWAY, format!("Connector upstream error: {err}")).into_response());
        }
    };
    let status = StatusCode::from_u16(upstream_resp.status().as_u16())
        .unwrap_or(StatusCode::BAD_GATEWAY);
    let mut builder = Response::builder().status(status);
    for (name, value) in upstream_resp.headers() {
        let lower = name.as_str().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "transfer-encoding" | "connection" | "keep-alive" | "content-length"
        ) {
            continue;
        }
        if let (Ok(hname), Ok(hval)) = (
            axum::http::header::HeaderName::from_bytes(name.as_str().as_bytes()),
            axum::http::header::HeaderValue::from_bytes(value.as_bytes()),
        ) {
            builder = builder.header(hname, hval);
        }
    }
    Some(
        builder
            .body(Body::from_stream(upstream_resp.bytes_stream()))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
    )
}

#[tauri::command]
pub fn ext_oauth_provider_set_token(
    webview: Webview,
    provider: String,
    access_token: String,
    refresh_token: Option<String>,
) -> Result<Value, String> {
    person_window(&webview)?;
    if access_token.trim().is_empty() {
        return Err("Access token cannot be empty.".into());
    }
    let service = byo_service(&provider)?;
    let payload = json!({
        "accessToken": access_token.trim(),
        "refreshToken": refresh_token.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
    })
    .to_string();
    storage::keychain::store(&service, "token", &payload)
        .map_err(|_| "Could not store OAuth token in OS keyring.".to_owned())?;
    Ok(json!({
        "provider": provider.trim().to_ascii_lowercase(),
        "connected": true,
        "mode": "byo",
        "protection": "os-keyring",
    }))
}

#[tauri::command]
pub fn ext_oauth_provider_status(webview: Webview, provider: String) -> Result<Value, String> {
    person_window(&webview)?;
    let service = byo_service(&provider)?;
    let prov = provider.trim().to_ascii_lowercase();
    match storage::keychain::load(&service, "token") {
        Ok(Some(_)) => Ok(json!({
            "provider": prov,
            "connected": true,
            "mode": "byo",
            "protection": "os-keyring",
        })),
        Ok(None) => Ok(json!({
            "provider": prov,
            "connected": false,
            "mode": "none",
            "protection": "os-keyring",
        })),
        Err(_) => Ok(json!({
            "provider": prov,
            "connected": false,
            "mode": "none",
            "protection": "unavailable",
        })),
    }
}

#[tauri::command]
pub fn ext_oauth_provider_disconnect(webview: Webview, provider: String) -> Result<(), String> {
    person_window(&webview)?;
    let service = byo_service(&provider)?;
    storage::keychain::delete(&service, "token")
        .map_err(|_| "Could not remove OAuth token from OS keyring.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_connector_upstream_and_blocks_traversal_and_ssrf() {
        let spec = connectors::ConnectorSpec {
            install_id: "file-demo".into(),
            id: "demo".into(),
            name: "Demo".into(),
            base_url: "https://api.example.com/v1".into(),
            allowed_hosts: vec!["api.example.com".into()],
            auth_secret_key: Some("tok".into()),
            auth_header: "Authorization".into(),
            auth_scheme: "Bearer".into(),
            operations: vec![],
        };
        let (url, auth) =
            resolve_connector_request(&spec, Some("issues/42"), Some("expand=1"), Some("sec-1"))
                .unwrap();
        assert_eq!(url, "https://api.example.com/v1/issues/42?expand=1");
        assert_eq!(auth, Some(("Authorization".into(), "Bearer sec-1".into())));

        assert!(resolve_connector_request(&spec, Some("../admin"), None, None).is_err());

        let ssrf = connectors::ConnectorSpec {
            base_url: "https://127.0.0.1/v1".into(),
            allowed_hosts: vec!["127.0.0.1".into()],
            ..spec
        };
        assert!(resolve_connector_request(&ssrf, Some("secret"), None, None).is_err());
    }
}
