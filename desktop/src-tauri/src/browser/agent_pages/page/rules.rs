//! What an agent changed about how a page is loaded and shown: requests it stops or answers, and the device it acts as.

use super::{record::signs_in, AgentPage};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

#[derive(Clone)]
pub(in crate::browser) struct Rule {
    pub(in crate::browser) patterns: Vec<String>,
    /// A status and a body to answer with. Without one the request is stopped.
    pub(in crate::browser) answer: Option<(u16, String)>,
}

#[derive(Default)]
struct Changed {
    rules: Vec<Rule>,
    /// What watches for the requests that fit, while there are rules.
    watch: Option<tauri::async_runtime::JoinHandle<()>>,
    look: Map<String, Value>,
}

static CHANGED: LazyLock<Mutex<HashMap<String, Changed>>> = LazyLock::new(Mutex::default);

fn changed() -> MutexGuard<'static, HashMap<String, Changed>> {
    CHANGED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn forget(id: &str) {
    if let Some(watch) = changed().remove(id).and_then(|gone| gone.watch) {
        watch.abort();
    }
}

/// Whether an address fits a pattern, where `*` stands for anything.
pub(in crate::browser) fn fits(pattern: &str, address: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = address.strip_prefix(first) else {
        return false;
    };
    let mut last = None;
    for part in parts {
        if let Some(part) = last.replace(part) {
            match rest.find(part) {
                Some(at) => rest = &rest[at + part.len()..],
                None => return false,
            }
        }
    }
    last.map_or(rest.is_empty(), |end| rest.ends_with(end))
}

fn rule_for(id: &str, address: &str) -> Option<Rule> {
    changed()
        .get(id)?
        .rules
        .iter()
        .rev()
        .find(|rule| rule.patterns.iter().any(|pattern| fits(pattern, address)))
        .cloned()
}

pub(in crate::browser) fn list(id: &str) -> Value {
    let changed = changed();
    let rules: Vec<Value> = changed
        .get(id)
        .into_iter()
        .flat_map(|page| &page.rules)
        .map(|rule| match &rule.answer {
            Some((status, _)) => {
                json!({ "op": "answer", "patterns": rule.patterns, "status": status })
            }
            None => json!({ "op": "block", "patterns": rule.patterns }),
        })
        .collect();
    json!({ "rules": rules })
}

pub(in crate::browser) async fn add(page: &AgentPage, rule: Rule) -> Result<(), String> {
    let id = page.id().to_owned();
    let patterns: Vec<Value> = {
        let mut changed = changed();
        let kept = changed.entry(id.clone()).or_default();
        kept.rules.push(rule);
        if kept.watch.is_none() {
            kept.watch = Some(watch(page.clone()));
        }
        kept.rules
            .iter()
            .flat_map(|rule| &rule.patterns)
            .map(|pattern| json!({ "urlPattern": pattern }))
            .collect()
    };
    page.cdp("Fetch.enable", json!({ "patterns": patterns }))
        .await
        .map(|_| ())
}

pub(in crate::browser) async fn clear(page: &AgentPage) -> Result<(), String> {
    page.cdp("Fetch.disable", json!({})).await?;
    let watch = changed().get_mut(page.id()).and_then(|kept| {
        kept.rules.clear();
        kept.watch.take()
    });
    if let Some(watch) = watch {
        watch.abort();
    }
    Ok(())
}

fn watch(page: AgentPage) -> tauri::async_runtime::JoinHandle<()> {
    let mut paused = misty_cef::live::subscribe_cdp_events(page.id(), &["Fetch.requestPaused"]);
    tauri::async_runtime::spawn(async move {
        while let Some(event) = paused.recv().await {
            let id = event.params["requestId"].clone();
            let address = event.params["request"]["url"].as_str().unwrap_or("");
            let answered = match rule_for(page.id(), address) {
                Some(Rule {
                    answer: Some((status, body)),
                    ..
                }) => {
                    page.cdp("Fetch.fulfillRequest", filled(&id, status, &body))
                        .await
                }
                Some(_) => {
                    let stop = json!({ "requestId": id, "errorReason": "BlockedByClient" });
                    page.cdp("Fetch.failRequest", stop).await
                }
                None => {
                    page.cdp("Fetch.continueRequest", json!({ "requestId": id }))
                        .await
                }
            };
            if let Err(error) = answered {
                eprintln!("A page's request couldn't be answered: {error}");
            }
        }
    })
}

fn filled(id: &Value, status: u16, body: &str) -> Value {
    let kind = if serde_json::from_str::<Value>(body).is_ok() {
        "application/json"
    } else if body.trim_start().starts_with('<') {
        "text/html; charset=utf-8"
    } else {
        "text/plain; charset=utf-8"
    };
    json!({
        "requestId": id,
        "responseCode": status,
        "responseHeaders": [
            { "name": "content-type", "value": kind },
            { "name": "access-control-allow-origin", "value": "*" },
        ],
        "body": base64::engine::general_purpose::STANDARD.encode(body),
    })
}

const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Mobile/15E148 Safari/604.1";
const ANDROID: &str = "Mozilla/5.0 (Linux; Android 16; Pixel 10) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/144.0.0.0 Mobile Safari/537.36";

/// The screens `misty_agents::tools::DEVICES` names: width, height, scale, and how a phone names itself.
fn device(name: &str) -> Option<(u32, u32, f64, &'static str)> {
    Some(match name {
        "iphone" => (402, 874, 3.0, IPHONE),
        "iphone-max" => (440, 956, 3.0, IPHONE),
        "iphone-se" => (375, 667, 2.0, IPHONE),
        "ipad" => (820, 1180, 2.0, IPHONE),
        "pixel" => (412, 923, 2.625, ANDROID),
        "galaxy" => (384, 832, 2.8125, ANDROID),
        "laptop" => (1440, 900, 2.0, ""),
        "desktop" => (1920, 1080, 1.0, ""),
        _ => return None,
    })
}

/// Shows a page as another screen or device would. What isn't named stays as it was set before.
pub(in crate::browser) async fn emulate(page: &AgentPage, args: &Value) -> Result<Value, String> {
    let mut look = if args["reset"] == true {
        Map::new()
    } else {
        changed()
            .get(page.id())
            .map(|kept| kept.look.clone())
            .unwrap_or_default()
    };
    if let Some(name) = args["device"].as_str() {
        let (width, height, scale, agent) = device(name).ok_or("That device isn't known.")?;
        look.insert("device".into(), json!(name));
        look.insert("width".into(), json!(width));
        look.insert("height".into(), json!(height));
        look.insert("scale".into(), json!(scale));
        look.insert("mobile".into(), json!(!agent.is_empty()));
    }
    for name in [
        "width",
        "height",
        "scale",
        "mobile",
        "colorScheme",
        "reducedMotion",
        "latitude",
        "longitude",
        "offline",
        "headers",
    ] {
        if !args[name].is_null() {
            look.insert(name.into(), args[name].clone());
        }
    }
    if look.contains_key("latitude") != look.contains_key("longitude") {
        return Err("Say both latitude and longitude.".to_owned());
    }
    if let Some(name) = look
        .get("headers")
        .and_then(Value::as_object)
        .and_then(|headers| {
            headers.keys().find(|name| {
                signs_in(name) || ["host", "origin", "referer"].contains(&&*name.to_lowercase())
            })
        })
    {
        return Err(format!(
            "The header {name} can sign someone in or hide where a request comes from, so it can't be set."
        ));
    }
    apply(page, &look).await?;
    changed().entry(page.id().to_owned()).or_default().look = look.clone();
    Ok(json!({ "emulates": look }))
}

async fn apply(page: &AgentPage, look: &Map<String, Value>) -> Result<(), String> {
    let of = |name: &str| look.get(name).cloned().unwrap_or(Value::Null);
    let phone = of("mobile") == true;
    if look.contains_key("width") || look.contains_key("height") || look.contains_key("scale") {
        // Zero keeps what the page has.
        let size = |name: &str| of(name).as_f64().unwrap_or(0.0);
        let screen = json!({
            "width": size("width"), "height": size("height"),
            "deviceScaleFactor": size("scale"), "mobile": phone,
        });
        page.cdp("Emulation.setDeviceMetricsOverride", screen)
            .await?;
    } else {
        page.cdp("Emulation.clearDeviceMetricsOverride", json!({}))
            .await?;
    }
    page.cdp(
        "Emulation.setTouchEmulationEnabled",
        json!({ "enabled": phone }),
    )
    .await?;
    let agent = of("device")
        .as_str()
        .and_then(device)
        .map_or("", |(_, _, _, agent)| agent);
    // Nothing here is the browser's own name again.
    page.cdp(
        "Emulation.setUserAgentOverride",
        json!({ "userAgent": agent }),
    )
    .await?;
    let motion = if of("reducedMotion") == true {
        "reduce"
    } else {
        ""
    };
    page.cdp(
        "Emulation.setEmulatedMedia",
        json!({ "features": [
            { "name": "prefers-color-scheme", "value": of("colorScheme").as_str().unwrap_or("") },
            { "name": "prefers-reduced-motion", "value": motion },
        ] }),
    )
    .await?;
    if look.contains_key("latitude") {
        let origin = crate::browser::agent_pages::action_confirm::page_origin(page);
        page.cdp(
            "Browser.grantPermissions",
            json!({ "permissions": ["geolocation"], "origin": origin }),
        )
        .await?;
        let place = json!({
            "latitude": of("latitude"), "longitude": of("longitude"), "accuracy": 10,
        });
        page.cdp("Emulation.setGeolocationOverride", place).await?;
    } else {
        page.cdp("Emulation.clearGeolocationOverride", json!({}))
            .await?;
    }
    let network = json!({
        "offline": of("offline") == true, "latency": 0,
        "downloadThroughput": -1, "uploadThroughput": -1,
    });
    page.cdp("Network.emulateNetworkConditions", network)
        .await?;
    let headers = of("headers");
    let headers = if headers.is_object() {
        headers
    } else {
        json!({})
    };
    page.cdp("Network.setExtraHTTPHeaders", json!({ "headers": headers }))
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_star_stands_for_anything() {
        for (pattern, address, expected) in [
            ("*/api/users*", "https://a.example/api/users?page=2", true),
            ("*/api/users", "https://a.example/api/users?page=2", false),
            ("https://a.example/*.png", "https://a.example/x/y.png", true),
            ("https://a.example/", "https://a.example/x", false),
            ("https://a.example/x", "https://a.example/x", true),
            ("*", "https://a.example/", true),
        ] {
            assert_eq!(fits(pattern, address), expected, "{pattern} {address}");
        }
    }

    #[test]
    fn every_device_the_command_names_is_known() {
        for name in misty_agents::tools::page_keys::DEVICES {
            assert!(device(name).is_some(), "{name}");
        }
    }
}
