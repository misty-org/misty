//! What Misty and one language server know about each other, apart from the process itself.
//!
//! A server can only be set up once, but several pages may use it: another window, or the same one
//! after it was reloaded. This keeps the first setup and answers later ones from it, gives every
//! page's requests their own ids, and holds the text of open files, so a server that was stopped or
//! crashed picks up where it was without the pages noticing.
//!
//! Pages add `mistyClient` to their messages, as `window|page`. A new page in a window replaces the
//! one before it. Answers carry the same name back; anything without one is for every page.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use serde_json::{json, Value};

const CLIENT: &str = "mistyClient";
/// Sent by a page that is closing.
const BYE: &str = "$/misty/bye";
const NOT_FOUND: i64 = -32601;
const FAILED: i64 = -32803;

struct SharedText {
    language_id: String,
    text: String,
    version: i64,
    clients: BTreeSet<String>,
}

enum Waiting {
    Setup,
    Request { client: String, id: Value },
}

/// A request to lay out a file's text with a separate program.
#[derive(Debug, PartialEq)]
pub(crate) struct FormatJob {
    pub client: String,
    pub id: Value,
    pub uri: String,
    pub text: String,
}

/// What to do after a message was taken in.
#[derive(Default)]
pub(crate) struct Out {
    pub server: Vec<String>,
    pub clients: Vec<String>,
    pub format: Vec<FormatJob>,
}

impl Out {
    fn server(&mut self, message: Value) {
        self.server.push(message.to_string());
    }

    fn client(&mut self, client: &str, mut message: Value) {
        message[CLIENT] = json!(client);
        self.clients.push(message.to_string());
    }

    fn answer(&mut self, client: &str, id: &Value, result: Value) {
        self.client(
            client,
            json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        );
    }

    fn refuse(&mut self, client: &str, id: &Value, message: &str) {
        self.client(
            client,
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": FAILED, "message": message } }),
        );
    }
}

#[derive(Default)]
pub(crate) struct Session {
    root_uri: String,
    root_name: String,
    /// A separate program lays out files when the server can't.
    pub formats_files: bool,
    /// Whether the process runs.
    up: bool,
    ready: bool,
    setup: Option<Value>,
    setup_answer: Option<Value>,
    setup_waiting: Vec<(String, Value)>,
    docs: BTreeMap<String, SharedText>,
    clients: BTreeSet<String>,
    waiting: HashMap<u64, Waiting>,
    next_id: u64,
    /// Messages held until the server is set up.
    held: Vec<Value>,
    problems: BTreeMap<String, Value>,
}

/// A `file:` address for a path, on any system.
pub(crate) fn path_to_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    let (host, path) = match text.strip_prefix("//") {
        Some(share) => share.split_once('/').unwrap_or((share, "")),
        None => ("", text.trim_start_matches('/')),
    };
    let mut uri = format!("file://{host}/");
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                uri.push(byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// Where a text ends, the way servers count: lines, then UTF-16 units.
fn end_of(text: &str) -> Value {
    let last = text.rsplit('\n').next().unwrap_or_default();
    json!({ "line": text.matches('\n').count(), "character": last.encode_utf16().count() })
}

impl Session {
    pub fn new(root: &Path) -> Self {
        Self {
            root_uri: path_to_uri(root),
            root_name: root
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ..Self::default()
        }
    }

    /// The process started. Sets it up again if it had been before.
    pub fn began(&mut self) -> Out {
        let mut out = Out::default();
        self.up = true;
        if self.setup.is_some() {
            self.send_setup(&mut out);
        }
        out
    }

    /// The process ended. Whoever still waits for an answer is told.
    pub fn ended(&mut self) -> Out {
        let mut out = Out::default();
        self.up = false;
        self.ready = false;
        for (_, waiting) in self.waiting.drain() {
            if let Waiting::Request { client, id } = waiting {
                out.refuse(&client, &id, "Code help restarted. Try again.");
            }
        }
        for uri in std::mem::take(&mut self.problems).into_keys() {
            out.clients.push(
                json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/publishDiagnostics",
                    "params": { "uri": uri, "diagnostics": [] }
                })
                .to_string(),
            );
        }
        out
    }

    /// Code help won't come back by itself, so nobody should keep waiting.
    pub fn gave_up(&mut self) -> Out {
        let mut out = self.ended();
        const STOPPED: &str = "Code help stopped.";
        for (client, id) in std::mem::take(&mut self.setup_waiting) {
            out.refuse(&client, &id, STOPPED);
        }
        for message in std::mem::take(&mut self.held) {
            if !message["id"].is_null() {
                let client = message[CLIENT].as_str().unwrap_or_default().to_owned();
                out.refuse(&client, &message["id"], STOPPED);
            }
        }
        out
    }

    pub fn has_open_files(&self) -> bool {
        !self.docs.is_empty()
    }

    fn take_id(&mut self, waiting: Waiting) -> u64 {
        self.next_id += 1;
        self.waiting.insert(self.next_id, waiting);
        self.next_id
    }

    fn send_setup(&mut self, out: &mut Out) {
        let id = self.take_id(Waiting::Setup);
        out.server(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": self.setup,
        }));
    }

    fn open_message(uri: &str, doc: &SharedText) -> Value {
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": uri,
                "languageId": doc.language_id,
                "version": doc.version,
                "text": doc.text,
            } }
        })
    }

    fn change_text(&mut self, uri: &str, text: &str, out: &mut Out) {
        let ready = self.ready;
        let Some(doc) = self.docs.get_mut(uri) else {
            return;
        };
        if doc.text == text {
            return;
        }
        doc.text = text.to_owned();
        doc.version += 1;
        if ready {
            out.server(json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didChange",
                "params": {
                    "textDocument": { "uri": uri, "version": doc.version },
                    "contentChanges": [{ "text": text }]
                }
            }));
        }
    }

    fn close_doc(&mut self, uri: &str, client: &str, out: &mut Out) {
        let Some(doc) = self.docs.get_mut(uri) else {
            return;
        };
        doc.clients.remove(client);
        if !doc.clients.is_empty() {
            return;
        }
        self.docs.remove(uri);
        if self.ready {
            out.server(json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didClose",
                "params": { "textDocument": { "uri": uri } }
            }));
        }
    }

    fn forget(&mut self, client: &str, out: &mut Out) {
        if !self.clients.remove(client) {
            return;
        }
        let uris: Vec<String> = self.docs.keys().cloned().collect();
        for uri in uris {
            self.close_doc(&uri, client, out);
        }
        self.setup_waiting.retain(|(waiting, _)| waiting != client);
        self.held.retain(|message| message[CLIENT] != client);
    }

    /// Notes who sent a message. An earlier page of the same window is gone.
    fn meet(&mut self, client: &str, out: &mut Out) {
        if self.clients.contains(client) {
            return;
        }
        if let Some((window, _)) = client.split_once('|') {
            let earlier: Vec<String> = self
                .clients
                .iter()
                .filter(|it| it.split_once('|').is_some_and(|(other, _)| other == window))
                .cloned()
                .collect();
            for page in earlier {
                self.forget(&page, out);
            }
        }
        self.clients.insert(client.to_owned());
    }

    pub fn from_client(&mut self, payload: &str) -> Out {
        let mut out = Out::default();
        let Ok(mut message) = serde_json::from_str::<Value>(payload) else {
            return out;
        };
        let client = message[CLIENT].as_str().unwrap_or_default().to_owned();
        // An answer. Everything a server asks is answered here, so nobody waits for it.
        let Some(method) = message["method"].as_str().map(str::to_owned) else {
            return out;
        };
        if method == BYE {
            self.forget(&client, &mut out);
            return out;
        }
        self.meet(&client, &mut out);
        let id = message["id"].take();
        let uri = message["params"]["textDocument"]["uri"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        match method.as_str() {
            "initialize" => self.set_up(&client, id, message["params"].take(), &mut out),
            "initialized" | "exit" => {}
            "shutdown" => out.answer(&client, &id, Value::Null),
            "textDocument/didOpen" => {
                let opened = &message["params"]["textDocument"];
                let text = opened["text"].as_str().unwrap_or_default();
                if self.docs.contains_key(&uri) {
                    self.change_text(&uri, text, &mut out);
                } else {
                    let doc = SharedText {
                        language_id: opened["languageId"].as_str().unwrap_or_default().into(),
                        text: text.to_owned(),
                        version: 1,
                        clients: BTreeSet::new(),
                    };
                    if self.ready {
                        out.server(Self::open_message(&uri, &doc));
                    }
                    self.docs.insert(uri.clone(), doc);
                }
                if let Some(doc) = self.docs.get_mut(&uri) {
                    doc.clients.insert(client);
                }
            }
            "textDocument/didChange" => {
                // Pages are told to send whole texts, so a change without a range is the only kind.
                let whole = message["params"]["contentChanges"]
                    .as_array()
                    .and_then(|changes| changes.last())
                    .filter(|change| change["range"].is_null())
                    .and_then(|change| change["text"].as_str());
                if let Some(text) = whole {
                    self.change_text(&uri, text, &mut out);
                }
            }
            "textDocument/didClose" => self.close_doc(&uri, &client, &mut out),
            "textDocument/didSave" => {
                let Some(doc) = self.docs.get(&uri).filter(|_| self.ready) else {
                    return out;
                };
                let sync = &self.setup_answer.as_ref().unwrap_or(&Value::Null)["capabilities"]
                    ["textDocumentSync"]["save"];
                let mut params = json!({ "textDocument": { "uri": uri } });
                if sync["includeText"] == json!(true) {
                    params["text"] = json!(doc.text);
                }
                out.server(json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didSave",
                    "params": params
                }));
            }
            "$/cancelRequest" => {
                let wanted = &message["params"]["id"];
                let sent = self.waiting.iter().find_map(|(sent, waiting)| {
                    matches!(waiting, Waiting::Request { client: by, id } if *by == client && id == wanted)
                        .then_some(*sent)
                });
                if let Some(sent) = sent {
                    out.server(json!({
                        "jsonrpc": "2.0",
                        "method": "$/cancelRequest",
                        "params": { "id": sent }
                    }));
                } else {
                    self.held
                        .retain(|held| held[CLIENT] != client || held["id"] != *wanted);
                }
            }
            _ => {
                message["id"] = id;
                if self.ready {
                    self.pass_on(message, &mut out);
                } else {
                    self.held.push(message);
                }
            }
        }
        out
    }

    fn pass_on(&mut self, mut message: Value, out: &mut Out) {
        let client = message[CLIENT].as_str().unwrap_or_default().to_owned();
        let id = message["id"].take();
        if message["method"] == "textDocument/formatting" && self.formats_files {
            let uri = message["params"]["textDocument"]["uri"]
                .as_str()
                .unwrap_or_default();
            match self.docs.get(uri) {
                Some(doc) => out.format.push(FormatJob {
                    client,
                    id,
                    uri: uri.to_owned(),
                    text: doc.text.clone(),
                }),
                None => out.refuse(&client, &id, "Open this file first."),
            }
            return;
        }
        if let Some(fields) = message.as_object_mut() {
            fields.remove(CLIENT);
            fields.remove("id");
        }
        if !id.is_null() {
            message["id"] = json!(self.take_id(Waiting::Request { client, id }));
        }
        out.server(message);
    }

    fn set_up(&mut self, client: &str, id: Value, mut params: Value, out: &mut Out) {
        if let Some(answer) = self.setup_answer.clone().filter(|_| self.ready) {
            out.answer(client, &id, answer);
            // A new page has none of the problems found so far.
            for (uri, found) in &self.problems {
                out.client(
                    client,
                    json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/publishDiagnostics",
                        "params": { "uri": uri, "diagnostics": found }
                    }),
                );
            }
            return;
        }
        self.setup_waiting.push((client.to_owned(), id));
        if self.setup.is_some() {
            return;
        }
        params["processId"] = json!(std::process::id());
        params["clientInfo"] = json!({ "name": "Misty" });
        params["rootUri"] = json!(self.root_uri);
        params["workspaceFolders"] = json!([{ "uri": self.root_uri, "name": self.root_name }]);
        params["capabilities"]["workspace"]["workspaceFolders"] = json!(true);
        params["capabilities"]["workspace"]["configuration"] = json!(true);
        params["capabilities"]["workspace"]["workspaceEdit"] = json!({ "documentChanges": true });
        params["capabilities"]["textDocument"]["synchronization"] = json!({ "didSave": true });
        self.setup = Some(params);
        if self.up {
            self.send_setup(out);
        }
    }

    pub fn from_server(&mut self, payload: &str) -> Out {
        let mut out = Out::default();
        let Ok(mut message) = serde_json::from_str::<Value>(payload) else {
            return out;
        };
        let method = message["method"].as_str().map(str::to_owned);
        let asks = !message["id"].is_null();
        match method.as_deref() {
            Some(method) if asks => {
                let reply = match self.answer_server(method, &message["params"]) {
                    Some(result) => {
                        json!({ "jsonrpc": "2.0", "id": message["id"], "result": result })
                    }
                    None => json!({
                        "jsonrpc": "2.0",
                        "id": message["id"],
                        "error": { "code": NOT_FOUND, "message": "Not supported" }
                    }),
                };
                out.server(reply);
            }
            Some("textDocument/publishDiagnostics") => {
                let params = &message["params"];
                let uri = params["uri"].as_str().unwrap_or_default().to_owned();
                if params["diagnostics"].as_array().is_none_or(Vec::is_empty) {
                    self.problems.remove(&uri);
                } else {
                    self.problems.insert(uri, params["diagnostics"].clone());
                }
                out.clients.push(payload.to_owned());
            }
            Some("window/showMessage") => out.clients.push(payload.to_owned()),
            // Progress and logs, which no page shows.
            Some(_) => {}
            None => {
                let waiting = message["id"]
                    .as_u64()
                    .and_then(|id| self.waiting.remove(&id));
                match waiting {
                    Some(Waiting::Setup) => self.finish_setup(message, &mut out),
                    Some(Waiting::Request { client, id }) => {
                        message["id"] = id;
                        out.client(&client, message);
                    }
                    None => {}
                }
            }
        }
        out
    }

    fn finish_setup(&mut self, mut message: Value, out: &mut Out) {
        if !message["error"].is_null() {
            self.setup = None;
            for (client, id) in std::mem::take(&mut self.setup_waiting) {
                out.client(
                    &client,
                    json!({ "jsonrpc": "2.0", "id": id, "error": message["error"] }),
                );
            }
            return;
        }
        let mut answer = message["result"].take();
        if !answer.is_object() {
            answer = json!({});
        }
        let can = &mut answer["capabilities"];
        if !can.is_object() {
            *can = json!({});
        }
        // Servers may also give only a number here, which says nothing about saving.
        let save = can["textDocumentSync"].get("save").cloned();
        // Whole texts only: two pages may hold different versions of one file.
        can["textDocumentSync"] = json!({ "openClose": true, "change": 1, "save": save });
        let formats = &can["documentFormattingProvider"];
        if formats.is_object() || formats == &json!(true) {
            self.formats_files = false;
        } else if self.formats_files {
            can["documentFormattingProvider"] = json!(true);
        }
        self.ready = true;
        out.server(json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
        for (uri, doc) in &self.docs {
            out.server(Self::open_message(uri, doc));
        }
        for (client, id) in std::mem::take(&mut self.setup_waiting) {
            out.answer(&client, &id, answer.clone());
        }
        self.setup_answer = Some(answer);
        for held in std::mem::take(&mut self.held) {
            self.pass_on(held, out);
        }
    }

    /// Servers ask a few things of the editor. None of them needs a page.
    fn answer_server(&self, method: &str, params: &Value) -> Option<Value> {
        match method {
            "workspace/configuration" => {
                let count = params["items"].as_array().map_or(0, Vec::len);
                Some(Value::Array(vec![Value::Null; count]))
            }
            "workspace/workspaceFolders" => {
                Some(json!([{ "uri": self.root_uri, "name": self.root_name }]))
            }
            "workspace/applyEdit" => {
                Some(json!({ "applied": false, "failureReason": "Not supported" }))
            }
            "client/registerCapability"
            | "client/unregisterCapability"
            | "window/workDoneProgress/create"
            | "window/showMessageRequest"
            | "workspace/semanticTokens/refresh"
            | "workspace/inlayHint/refresh"
            | "workspace/codeLens/refresh"
            | "workspace/diagnostic/refresh" => Some(Value::Null),
            _ => None,
        }
    }

    /// Files changed on disk: 1 is new, 2 is changed, 3 is gone.
    pub fn files_changed(&mut self, changes: &[(String, u8)]) -> Out {
        let mut out = Out::default();
        if self.ready && !changes.is_empty() {
            let changes: Vec<Value> = changes
                .iter()
                .map(|(uri, kind)| json!({ "uri": uri, "type": kind }))
                .collect();
            out.server(json!({
                "jsonrpc": "2.0",
                "method": "workspace/didChangeWatchedFiles",
                "params": { "changes": changes }
            }));
        }
        out
    }

    pub fn formatted(&mut self, job: &FormatJob, result: Result<String, String>) -> Out {
        let mut out = Out::default();
        match result {
            Ok(text) if text == job.text => out.answer(&job.client, &job.id, json!([])),
            Ok(text) => out.answer(
                &job.client,
                &job.id,
                json!([{
                    "range": { "start": { "line": 0, "character": 0 }, "end": end_of(&job.text) },
                    "newText": text
                }]),
            ),
            Err(error) => out.refuse(&job.client, &job.id, &error),
        }
        out
    }
}

#[cfg(test)]
#[path = "lsp_session_tests.rs"]
mod tests;
