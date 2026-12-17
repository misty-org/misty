use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{LazyLock, Mutex, MutexGuard};

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};

const PATH_SEGMENT_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Webview;

use super::protocol;
use crate::project::person_window;

const MAX_OPERATIONS: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorOperation {
    pub name: String,
    pub method: String,
    pub path_template: String,
    pub summary: String,
    pub safety: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorSpec {
    #[serde(default)]
    pub install_id: String,
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub allowed_hosts: Vec<String>,
    pub auth_secret_key: Option<String>,
    pub auth_header: String,
    pub auth_scheme: String,
    pub operations: Vec<ConnectorOperation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

static CONNECTORS: LazyLock<Mutex<HashMap<String, ConnectorSpec>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn connectors() -> MutexGuard<'static, HashMap<String, ConnectorSpec>> {
    CONNECTORS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn is_private_or_loopback_host(host: &str) -> bool {
    let lower = host.trim().trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return true;
    }
    if let Ok(ip) = lower.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
    }
    false
}

fn extract_pattern_host(pattern: &str) -> String {
    let trimmed = pattern.trim();
    if let Ok(parsed) = url::Url::parse(trimmed) {
        if let Some(host) = parsed.host_str() {
            return host.to_ascii_lowercase();
        }
    }
    trimmed
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn host_allowed(url: &url::Url, allowed_hosts: &[String]) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    if is_private_or_loopback_host(host) {
        return false;
    }
    let host_lower = host.to_ascii_lowercase();
    allowed_hosts.iter().any(|pattern| {
        let p = extract_pattern_host(pattern);
        if let Some(suffix) = p.strip_prefix("*.") {
            host_lower.ends_with(&format!(".{suffix}"))
        } else {
            !p.is_empty() && host_lower == p
        }
    })
}

pub fn parse_openapi_subset(
    id: &str,
    name: &str,
    allowed_hosts: Vec<String>,
    auth_secret_key: Option<String>,
    raw: &Value,
) -> Result<ConnectorSpec, String> {
    let clean_id = protocol::sanitize_install_id(id)
        .ok_or_else(|| "Invalid connector id.".to_owned())?;
    let base_url = raw["servers"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|s| s["url"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "OpenAPI spec requires servers[0].url.".to_owned())?;
    let parsed_base = url::Url::parse(base_url)
        .map_err(|_| "OpenAPI servers[0].url is not a valid URL.".to_owned())?;
    if !host_allowed(&parsed_base, &allowed_hosts) {
        return Err(format!(
            "Connector base URL {base_url} is not permitted by allowedHosts or HTTPS policy."
        ));
    }

    let paths = raw["paths"]
        .as_object()
        .ok_or_else(|| "OpenAPI spec requires a paths object.".to_owned())?;
    let mut operations = Vec::new();
    for (path_template, methods) in paths {
        let Some(methods_obj) = methods.as_object() else {
            continue;
        };
        for (method_key, op) in methods_obj {
            let method = method_key.to_ascii_uppercase();
            if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
                continue;
            }
            if operations.len() >= MAX_OPERATIONS {
                return Err(format!("Connector exceeds {MAX_OPERATIONS} operations."));
            }
            let op_name = op["operationId"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    format!(
                        "{}_{}",
                        method.to_ascii_lowercase(),
                        path_template
                            .trim_matches('/')
                            .replace(['/', '{', '}', '-'], "_")
                    )
                });
            let summary = op["summary"]
                .as_str()
                .or_else(|| op["description"].as_str())
                .unwrap_or(&op_name)
                .trim()
                .to_owned();
            let safety = match method.as_str() {
                "GET" => "read",
                "DELETE" => "destructive",
                _ => "write",
            }
            .to_owned();
            operations.push(ConnectorOperation {
                name: op_name,
                method,
                path_template: path_template.clone(),
                summary,
                safety,
            });
        }
    }

    Ok(ConnectorSpec {
        install_id: String::new(),
        id: clean_id,
        name: name.trim().to_owned(),
        base_url: base_url.trim_end_matches('/').to_owned(),
        allowed_hosts,
        auth_secret_key,
        auth_header: "Authorization".into(),
        auth_scheme: "Bearer".into(),
        operations,
    })
}

pub fn build_operation_request(
    spec: &ConnectorSpec,
    op_name: &str,
    params: &Value,
    secret: Option<&str>,
) -> Result<PreparedRequest, String> {
    let op = spec
        .operations
        .iter()
        .find(|o| o.name == op_name)
        .ok_or_else(|| format!("Unknown connector operation {op_name:?}."))?;
    let param_map = params.as_object();

    let mut resolved_path = String::new();
    let mut consumed = Vec::new();
    for segment in op.path_template.split('/') {
        if segment.is_empty() {
            continue;
        }
        resolved_path.push('/');
        if let Some(var) = segment.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            let raw_val = param_map
                .and_then(|m| m.get(var))
                .and_then(|v| v.as_str().map(str::to_owned).or_else(|| v.as_i64().map(|n| n.to_string())))
                .ok_or_else(|| format!("Missing required path parameter {var:?}."))?;
            if raw_val.contains('/')
                || raw_val.contains('\\')
                || raw_val.contains('\0')
                || raw_val == ".."
                || raw_val == "."
                || raw_val.contains("..")
            {
                return Err(format!("Unsafe path parameter value for {var:?}."));
            }
            consumed.push(var.to_owned());
            let encoded = utf8_percent_encode(&raw_val, PATH_SEGMENT_SET).to_string();
            resolved_path.push_str(&encoded);
        } else {
            resolved_path.push_str(segment);
        }
    }

    let full_str = format!("{}{}", spec.base_url.trim_end_matches('/'), resolved_path);
    let mut url = url::Url::parse(&full_str).map_err(|_| "Invalid resolved request URL.".to_owned())?;

    let mut body = None;
    if let Some(map) = param_map {
        if matches!(op.method.as_str(), "GET" | "DELETE") {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in map {
                if consumed.iter().any(|c| c == k) {
                    continue;
                }
                if let Some(s) = v.as_str() {
                    pairs.append_pair(k, s);
                } else if v.is_number() || v.is_boolean() {
                    pairs.append_pair(k, &v.to_string());
                }
            }
        } else {
            let mut rest = serde_json::Map::new();
            for (k, v) in map {
                if !consumed.iter().any(|c| c == k) {
                    rest.insert(k.clone(), v.clone());
                }
            }
            if !rest.is_empty() {
                body = Some(Value::Object(rest).to_string());
            }
        }
    }

    if !host_allowed(&url, &spec.allowed_hosts) {
        return Err("Resolved connector URL violates host allowlist or SSRF policy.".into());
    }

    let mut headers = vec![("Accept".into(), "application/json".into())];
    if body.is_some() {
        headers.push(("Content-Type".into(), "application/json".into()));
    }
    if let Some(token) = secret.filter(|s| !s.trim().is_empty()) {
        let value = if spec.auth_scheme.is_empty() {
            token.to_owned()
        } else {
            format!("{} {token}", spec.auth_scheme)
        };
        headers.push((spec.auth_header.clone(), value));
    }

    Ok(PreparedRequest {
        method: op.method.clone(),
        url: url.to_string(),
        headers,
        body,
    })
}

#[tauri::command]
pub fn ext_connector_register(
    webview: Webview,
    install_id: String,
    id: String,
    name: String,
    allowed_hosts: Vec<String>,
    auth_secret_key: Option<String>,
    openapi: Value,
) -> Result<Value, String> {
    person_window(&webview)?;
    let clean_install = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    let mut spec = parse_openapi_subset(&id, &name, allowed_hosts, auth_secret_key, &openapi)?;
    spec.install_id = clean_install;
    let summary = json!({
        "id": spec.id,
        "name": spec.name,
        "baseUrl": spec.base_url,
        "operations": spec.operations.len(),
    });
    connectors().insert(spec.id.clone(), spec);
    Ok(summary)
}

#[tauri::command]
pub fn ext_connector_list(webview: Webview) -> Result<Vec<Value>, String> {
    person_window(&webview)?;
    Ok(connectors()
        .values()
        .map(|spec| {
            json!({
                "id": spec.id,
                "name": spec.name,
                "baseUrl": spec.base_url,
                "operations": spec.operations,
            })
        })
        .collect())
}

#[tauri::command]
pub fn ext_connector_remove(webview: Webview, id: String) -> Result<(), String> {
    person_window(&webview)?;
    if let Some(clean) = protocol::sanitize_install_id(&id) {
        connectors().remove(&clean);
    }
    Ok(())
}

pub fn get_connector(id: &str) -> Option<ConnectorSpec> {
    let map = connectors();
    map.get(id)
        .cloned()
        .or_else(|| protocol::sanitize_install_id(id).and_then(|clean| map.get(&clean).cloned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openapi_injects_auth_and_blocks_ssrf_and_traversal() {
        let openapi = json!({
            "openapi": "3.0.0",
            "servers": [{ "url": "https://api.example.com/v1" }],
            "paths": {
                "/issues/{issueId}": {
                    "get": { "operationId": "getIssue", "summary": "Read issue" },
                    "delete": { "operationId": "deleteIssue", "summary": "Delete issue" }
                }
            }
        });
        let spec = parse_openapi_subset(
            "example-api",
            "Example",
            vec!["https://api.example.com/*".into()],
            Some("api_key".into()),
            &openapi,
        )
        .unwrap();
        assert_eq!(spec.operations.len(), 2);

        let req = build_operation_request(
            &spec,
            "getIssue",
            &json!({"issueId": "ISS-42", "expand": "comments"}),
            Some("sec_123"),
        )
        .unwrap();
        assert_eq!(req.method, "GET");
        assert_eq!(req.url, "https://api.example.com/v1/issues/ISS-42?expand=comments");
        assert!(req
            .headers
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "Bearer sec_123"));

        // Path traversal blocked
        assert!(build_operation_request(
            &spec,
            "getIssue",
            &json!({"issueId": "../admin"}),
            None
        )
        .is_err());

        // Non-HTTPS and SSRF blocked
        for bad in [
            "http://api.example.com/v1",
            "https://127.0.0.1/v1",
            "https://169.254.169.254/latest",
            "https://10.0.0.1/internal",
            "https://localhost/v1",
            "https://[::1]/v1",
            "https://evil.other.com/v1",
        ] {
            let parsed = url::Url::parse(bad).unwrap();
            assert!(
                !host_allowed(&parsed, &["api.example.com".into(), "127.0.0.1".into()]),
                "expected {bad} to be blocked"
            );
        }
    }
}
