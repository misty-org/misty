use super::*;

pub(super) fn merge_ingress(
    current: &Value,
    host: &str,
    service: &str,
) -> Result<serde_json::Map<String, Value>> {
    let mut config = current["config"].as_object().cloned().unwrap_or_default();
    let ingress = config.entry("ingress").or_insert(json!([]));
    let rules = ingress
        .as_array_mut()
        .context("invalid ingress configuration")?;
    if let Some(rule) = rules
        .iter()
        .find(|r| r["hostname"] == host && r.get("path").is_none())
    {
        if rule["service"] != service {
            bail!("existing tunnel route conflicts; other routes were preserved");
        }
    } else {
        let position = rules
            .iter()
            .position(|r| r.get("hostname").is_none())
            .unwrap_or(rules.len());
        rules.insert(position, json!({"hostname":host,"service":service}));
        if !rules.iter().any(|r| r.get("hostname").is_none()) {
            rules.push(json!({"service":"http_status:404"}));
        }
    }
    Ok(config)
}

const RETIRED_ROOMS_PATH: &str = "^/v1/collab(/|$)";

pub(super) fn drop_retired_routes(config: &mut serde_json::Map<String, Value>, host: &str) {
    let calls_host = retired_calls_hostname(host);
    if let Some(rules) = config.get_mut("ingress").and_then(Value::as_array_mut) {
        rules.retain(|rule| {
            let rooms = rule["hostname"] == host && rule["path"] == RETIRED_ROOMS_PATH;
            let calls = rule["hostname"] == calls_host.as_str();
            !(rooms || calls)
        });
    }
}

pub(super) fn selected_hostname(
    options: &Options,
    values: &BTreeMap<String, String>,
) -> Result<String> {
    if let Some(host) = &options.hostname {
        return Ok(host.to_ascii_lowercase());
    }
    values
        .get("MISTY_URL")
        .map(|host| host.trim().to_lowercase())
        .filter(|host| !host.is_empty())
        .context("supply --hostname for the development API hostname")
}

pub(super) fn service() -> String {
    "http://misty-api:8080".to_owned()
}

fn retired_calls_hostname(host: &str) -> String {
    match host.split_once('.') {
        Some((first, rest)) if rest.contains('.') => format!("{first}-calls.{rest}"),
        _ => format!("calls.{host}"),
    }
}
