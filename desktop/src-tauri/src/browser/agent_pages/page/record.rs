//! What a page wrote to its console and asked the network for, from the moment an agent opened it.
//!
//! Headers that sign someone in are dropped as they come in. Bodies are only ever asked for on pages that this
//! computer serves itself.

use super::AgentPage;
use misty_cef::live::CdpEvent;
use serde_json::{json, Map, Value};
use std::{
    collections::{HashMap, VecDeque},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

const LINES: usize = 300;
const REQUESTS: usize = 500;
const LINE: usize = 1_000;
const BODY: usize = 40_000;
const EVENTS: [&str; 7] = [
    "Runtime.consoleAPICalled",
    "Runtime.exceptionThrown",
    "Log.entryAdded",
    "Network.requestWillBeSent",
    "Network.responseReceived",
    "Network.loadingFinished",
    "Network.loadingFailed",
];

#[derive(Default)]
struct Record {
    console: VecDeque<Line>,
    requests: VecDeque<Request>,
}

struct Line {
    level: &'static str,
    text: String,
    at: String,
}

#[derive(Default)]
struct Request {
    id: String,
    method: String,
    url: String,
    kind: String,
    status: Option<u64>,
    mime: String,
    bytes: Option<u64>,
    /// Seconds on Chromium's own clock.
    began: f64,
    ms: Option<u64>,
    failed: String,
    sent: Map<String, Value>,
    got: Map<String, Value>,
}

static RECORDS: LazyLock<Mutex<HashMap<String, Record>>> = LazyLock::new(Mutex::default);

fn records() -> MutexGuard<'static, HashMap<String, Record>> {
    RECORDS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn forget(id: &str) {
    records().remove(id);
}

/// Starts to record a page. Once is enough.
pub(in crate::browser) async fn start(page: &AgentPage) -> Result<(), String> {
    let id = page.id().to_owned();
    if records().contains_key(&id) {
        return Ok(());
    }
    records().insert(id.clone(), Record::default());
    let mut events = misty_cef::live::subscribe_cdp_events(&id, &EVENTS);
    tauri::async_runtime::spawn(async move {
        while let Some(event) = events.recv().await {
            let mut records = records();
            let Some(record) = records.get_mut(&id) else {
                return;
            };
            record.note(event);
        }
    });
    page.cdp("Runtime.enable", json!({})).await?;
    page.cdp("Log.enable", json!({})).await?;
    page.cdp(
        "Network.enable",
        json!({ "maxTotalBufferSize": 10_000_000, "maxResourceBufferSize": 2_000_000 }),
    )
    .await
    .map(|_| ())
}

fn words(value: &Value) -> String {
    value.as_str().unwrap_or("").to_owned()
}

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn level(named: &str) -> &'static str {
    match named {
        "error" | "assert" => "error",
        "warning" => "warning",
        "info" => "info",
        "debug" | "verbose" => "debug",
        _ => "log",
    }
}

/// What a logged value looks like in words.
fn shown(value: &Value) -> String {
    match &value["value"] {
        Value::Null => {}
        Value::String(text) => return text.clone(),
        other => return other.to_string(),
    }
    let preview = value["preview"]["properties"].as_array();
    match preview {
        Some(parts) if value["subtype"] != "error" => parts
            .iter()
            .map(|part| format!("{}: {}", words(&part["name"]), words(&part["value"])))
            .collect::<Vec<_>>()
            .join(", "),
        _ => value["description"]
            .as_str()
            .or_else(|| value["type"].as_str())
            .unwrap_or("")
            .to_owned(),
    }
}

/// Whether a header can sign someone in, by its name.
pub(super) fn signs_in(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "auth", "cookie", "token", "secret", "session", "key", "csrf", "xsrf",
    ]
    .iter()
    .any(|part| name.contains(part))
}

fn headers(given: &Value) -> Map<String, Value> {
    given
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| !signs_in(name))
        .take(60)
        .map(|(name, value)| (name.clone(), json!(cut(&words(value), 300))))
        .collect()
}

impl Record {
    fn line(&mut self, level: &'static str, text: &str, at: String) {
        if self.console.len() == LINES {
            self.console.pop_front();
        }
        self.console.push_back(Line {
            level,
            text: cut(text, LINE),
            at,
        });
    }

    fn request(&mut self, id: &Value) -> Option<&mut Request> {
        let id = id.as_str()?;
        self.requests.iter_mut().rev().find(|one| one.id == id)
    }

    fn note(&mut self, event: CdpEvent) {
        let given = event.params;
        let place = |at: &Value| match at["url"].as_str().filter(|url| !url.is_empty()) {
            Some(url) => format!(
                "{}:{}",
                address(url),
                at["lineNumber"].as_u64().unwrap_or(0) + 1
            ),
            None => String::new(),
        };
        match event.method.as_str() {
            "Runtime.consoleAPICalled" => {
                let text = given["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(shown)
                    .collect::<Vec<_>>()
                    .join(" ");
                let at = place(&given["stackTrace"]["callFrames"][0]);
                self.line(level(&words(&given["type"])), &text, at);
            }
            "Runtime.exceptionThrown" => {
                let thrown = &given["exceptionDetails"];
                let said = shown(&thrown["exception"]);
                let text = if said.is_empty() {
                    words(&thrown["text"])
                } else {
                    said
                };
                self.line("error", &text, place(thrown));
            }
            "Log.entryAdded" => {
                let entry = &given["entry"];
                self.line(
                    level(&words(&entry["level"])),
                    &words(&entry["text"]),
                    place(entry),
                );
            }
            "Network.requestWillBeSent" => self.sent(&given),
            "Network.responseReceived" => {
                let answer = &given["response"];
                if let Some(request) = self.request(&given["requestId"]) {
                    request.status = answer["status"].as_u64();
                    request.mime = words(&answer["mimeType"]);
                    request.got = headers(&answer["headers"]);
                }
            }
            "Network.loadingFinished" | "Network.loadingFailed" => {
                let ended = given["timestamp"].as_f64().unwrap_or(0.0);
                if let Some(request) = self.request(&given["requestId"]) {
                    request.ms = Some(((ended - request.began).max(0.0) * 1000.0) as u64);
                    request.bytes = given["encodedDataLength"].as_f64().map(|size| size as u64);
                    request.failed = words(&given["errorText"]);
                }
            }
            _ => {}
        }
    }

    fn sent(&mut self, given: &Value) {
        let asked = &given["request"];
        let began = given["timestamp"].as_f64().unwrap_or(0.0);
        // A redirect keeps the ID of the request that led to it.
        let status = given["redirectResponse"]["status"].as_u64();
        if let (Some(status), Some(earlier)) = (status, self.request(&given["requestId"])) {
            earlier.status = Some(status);
            earlier.id.push_str("-redirected");
        }
        if self.requests.len() == REQUESTS {
            self.requests.pop_front();
        }
        self.requests.push_back(Request {
            id: words(&given["requestId"]),
            method: words(&asked["method"]),
            url: words(&asked["url"]),
            kind: words(&given["type"]).to_lowercase(),
            began,
            sent: headers(&asked["headers"]),
            ..Request::default()
        });
    }
}

/// Whether this computer serves an address itself.
pub(in crate::browser) fn served_here(address: &str) -> bool {
    url::Url::parse(address).is_ok_and(|url| {
        url.host_str().is_some_and(|host| {
            matches!(host, "localhost" | "127.0.0.1" | "[::1]") || host.ends_with(".localhost")
        })
    })
}

/// An address as an agent sees it. What comes after the question mark can sign someone in.
fn address(url: &str) -> String {
    if served_here(url) {
        return cut(url, 500);
    }
    if url.starts_with("data:") || url.starts_with("blob:") {
        return cut(url, 60);
    }
    match url.split_once(['?', '#']) {
        Some((before, _)) => format!("{}?…", cut(before, 500)),
        None => cut(url, 500),
    }
}

fn holds(text: &str, query: &str) -> bool {
    query.is_empty() || text.to_lowercase().contains(&query.to_lowercase())
}

pub(in crate::browser) fn console(id: &str, query: &str, level: &str, most: usize) -> Value {
    let records = records();
    let lines: Vec<Value> = records
        .get(id)
        .into_iter()
        .flat_map(|record| record.console.iter().rev())
        .filter(|line| (level.is_empty() || line.level == level) && holds(&line.text, query))
        .take(most)
        .map(|line| json!({ "level": line.level, "text": line.text, "at": line.at }))
        .collect();
    json!({ "lines": lines.into_iter().rev().collect::<Vec<_>>() })
}

pub(in crate::browser) fn requests(id: &str, query: &str, most: usize) -> Value {
    let records = records();
    let found: Vec<Value> = records
        .get(id)
        .into_iter()
        .flat_map(|record| record.requests.iter().rev())
        .filter(|one| holds(&one.url, query))
        .take(most)
        .map(|one| {
            let mut row = json!({
                "requestId": one.id,
                "method": one.method,
                "url": address(&one.url),
                "type": one.kind,
                "status": one.status,
                "mime": one.mime,
                "bytes": one.bytes,
                "ms": one.ms,
            });
            if !one.failed.is_empty() {
                row["failed"] = json!(one.failed);
            }
            row
        })
        .collect();
    json!({ "requests": found.into_iter().rev().collect::<Vec<_>>() })
}

/// One request whole. Its bodies come along only when this computer serves the page and answered the request.
pub(in crate::browser) async fn request(page: &AgentPage, wanted: &str) -> Result<Value, String> {
    let (mut found, here) = {
        let records = records();
        let one = records
            .get(page.id())
            .and_then(|record| record.requests.iter().find(|one| one.id == wanted))
            .ok_or("That request isn't known. browser_network lists them.")?;
        let found = json!({
            "requestId": one.id,
            "method": one.method,
            "url": address(&one.url),
            "type": one.kind,
            "status": one.status,
            "mime": one.mime,
            "bytes": one.bytes,
            "ms": one.ms,
            "failed": one.failed,
            "requestHeaders": one.sent,
            "responseHeaders": one.got,
        });
        (found, served_here(&one.url))
    };
    if !here || !page.url().is_ok_and(|url| served_here(url.as_str())) {
        found["note"] = json!("Bodies are given only for pages this computer serves.");
        return Ok(found);
    }
    let asked = json!({ "requestId": wanted });
    if let Ok(sent) = page.cdp("Network.getRequestPostData", asked.clone()).await {
        found["requestBody"] = json!(cut(&words(&sent["postData"]), BODY));
    }
    if let Ok(body) = page.cdp("Network.getResponseBody", asked).await {
        if body["base64Encoded"] != true {
            found["responseBody"] = json!(cut(&words(&body["body"]), BODY));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(method: &str, params: Value) -> CdpEvent {
        CdpEvent {
            method: method.to_owned(),
            session: None,
            params,
        }
    }

    #[test]
    fn headers_that_sign_someone_in_are_never_kept() {
        let kept = headers(&json!({
            "Authorization": "Bearer x", "Cookie": "a=b", "X-Api-Key": "x", "X-CSRF-Token": "x",
            "Set-Cookie": "a=b", "Accept": "text/html",
        }));
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["Accept"]);
    }

    #[test]
    fn an_address_elsewhere_loses_what_follows_the_question_mark() {
        assert_eq!(
            address("https://a.example/x?code=1"),
            "https://a.example/x?…"
        );
        assert_eq!(
            address("http://localhost:3000/x?code=1"),
            "http://localhost:3000/x?code=1"
        );
        assert!(!served_here("https://localhost.example.com/"));
    }

    #[test]
    fn a_request_is_followed_to_its_end() {
        let mut record = Record::default();
        record.note(event(
            "Network.requestWillBeSent",
            json!({
                "requestId": "1", "timestamp": 10.0, "type": "Fetch",
                "request": { "method": "GET", "url": "https://a.example/x", "headers": {} },
            }),
        ));
        record.note(event("Network.responseReceived", json!({
            "requestId": "1", "response": { "status": 404, "mimeType": "text/html", "headers": {} },
        })));
        record.note(event(
            "Network.loadingFinished",
            json!({
                "requestId": "1", "timestamp": 10.25, "encodedDataLength": 12.0,
            }),
        ));
        let one = &record.requests[0];
        assert_eq!(
            (one.status, one.ms, one.bytes),
            (Some(404), Some(250), Some(12))
        );
    }

    #[test]
    fn a_page_error_reads_as_an_error() {
        let mut record = Record::default();
        record.note(event("Runtime.exceptionThrown", json!({
            "exceptionDetails": { "text": "Uncaught", "exception": {
                "subtype": "error", "description": "TypeError: no", "preview": { "properties": [] } } },
        })));
        assert_eq!(
            (record.console[0].level, record.console[0].text.as_str()),
            ("error", "TypeError: no")
        );
    }
}
