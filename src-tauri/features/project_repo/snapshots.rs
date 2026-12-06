use std::sync::{LazyLock, Mutex};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use rand::Rng;
use regex::Regex;
use reqwest::Method;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::repo_commands::{ctx, person_window};
use super::seal::{open_with, seal_with, KeyRing, ProjectKey};

pub const SNAPSHOT_MAGIC: &[u8; 4] = b"MSS1";
pub const HEAD_LABEL: &str = "misty snapshot head";
pub const BODY_LABEL: &str = "misty snapshot";
const MOST_MESSAGES: usize = 400;
const MOST_TEXT_CHARS: usize = 20_000;
const MOST_STEPS: usize = 200;
const MOST_TITLE_CHARS: usize = 120;
const MOST_NAME_CHARS: usize = 80;
const MOST_PREVIEWS: usize = 16;
const HIDDEN: &str = "[hidden]";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SnapshotHead {
    pub title: String,
    pub agent_id: String,
    pub agent_name: String,
    pub branch: String,
    pub shared_by: String,
    pub messages: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SnapshotMessage {
    pub role: String,
    pub text: String,
    pub at: String,
    #[serde(default)]
    pub steps: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SnapshotBody {
    pub messages: Vec<SnapshotMessage>,
}

struct Prepared {
    account: String,
    project_id: String,
    head: SnapshotHead,
    body: SnapshotBody,
}

static PREPARED: LazyLock<Mutex<Vec<(String, Prepared)>>> = LazyLock::new(Default::default);

fn one_line(text: &str, most: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

static SECRETS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(-----END [A-Z ]*PRIVATE KEY-----|$)",
        r"\bsk-(?:ant-|proj-)?[A-Za-z0-9_\-]{20,}",
        r"\b(?:ghp|gho|ghs|ghu|ghr)_[A-Za-z0-9]{20,}",
        r"\bgithub_pat_[A-Za-z0-9_]{20,}",
        r"\bglpat-[A-Za-z0-9_\-]{20,}",
        r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
        r"\bAIza[0-9A-Za-z_\-]{35}",
        r"\bxox[abprs]-[A-Za-z0-9\-]{10,}",
        r"\b(?:sk|rk|pk)_(?:live|test)_[A-Za-z0-9]{16,}",
        r"\beyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}",
        r#"(?i)\b((?:api[_-]?key|secret|token|password|passwd)\s*[:=]\s*)["']?[^\s"'`]{8,}"#,
    ]
    .iter()
    .filter_map(|pattern| Regex::new(pattern).ok())
    .collect()
});

pub fn without_secrets(text: &str) -> String {
    let mut out = text.to_owned();
    for (index, pattern) in SECRETS.iter().enumerate() {
        out = if index + 1 == SECRETS.len() {
            pattern.replace_all(&out, format!("${{1}}{HIDDEN}")).into_owned()
        } else {
            pattern.replace_all(&out, HIDDEN).into_owned()
        };
    }
    out
}

fn capped(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= MOST_TEXT_CHARS {
        return trimmed.to_owned();
    }
    let mut cut: String = trimmed.chars().take(MOST_TEXT_CHARS).collect();
    cut.push_str("\n\n…");
    cut
}

const ENGINE_TOOLS: &[(&str, &str, &str)] = &[
    ("bash", "Ran", "a command"),
    ("shell", "Ran", "a command"),
    ("local_shell", "Ran", "a command"),
    ("exec_command", "Ran", "a command"),
    ("command", "Ran", "a command"),
    ("bashoutput", "Read", "command output"),
    ("killshell", "Stopped", "a command"),
    ("read", "Read", "a file"),
    ("view", "Read", "a file"),
    ("ls", "Listed", "files"),
    ("glob", "Found", "files"),
    ("grep", "Searched", "code"),
    ("edit", "Edited", "a file"),
    ("multiedit", "Edited", "a file"),
    ("apply_patch", "Edited", "files"),
    ("patch", "Edited", "files"),
    ("write", "Wrote", "a file"),
    ("notebookedit", "Edited", "a notebook"),
    ("webfetch", "Fetched", "a page"),
    ("websearch", "Searched", "the web"),
    ("todowrite", "Updated", "tasks"),
    ("todoread", "Read", "tasks"),
    ("task", "Ran", "a sub-agent"),
    ("agent", "Ran", "a sub-agent"),
    ("skill", "Used", "a skill"),
    ("toolsearch", "Loaded", "tools"),
    ("exitplanmode", "Proposed", "a plan"),
];

const VERBS: &[(&str, &str)] = &[
    ("list", "Listed"),
    ("search", "Searched"),
    ("find", "Found"),
    ("query", "Checked"),
    ("read", "Read"),
    ("get", "Read"),
    ("open", "Opened"),
    ("navigate", "Opened"),
    ("inspect", "Inspected"),
    ("create", "Created"),
    ("add", "Added"),
    ("write", "Wrote"),
    ("update", "Updated"),
    ("edit", "Edited"),
    ("rename", "Renamed"),
    ("move", "Moved"),
    ("delete", "Deleted"),
    ("remove", "Removed"),
    ("click", "Clicked in"),
    ("type", "Typed in"),
    ("send", "Sent"),
    ("plan", "Planned"),
    ("fetch", "Fetched"),
    ("run", "Ran"),
    ("execute", "Ran"),
    ("insert", "Inserted"),
    ("set", "Set"),
    ("change", "Changed"),
    ("save", "Saved"),
    ("forget", "Forgot"),
    ("message", "Messaged"),
    ("inbox", "Checked"),
];

fn plain_word(word: &str) -> Option<String> {
    let word: String = word.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    (!word.is_empty() && word.len() <= 24).then_some(word)
}

fn file_name(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).find(|part| !part.is_empty())?;
    let name = one_line(name, 80);
    (!name.is_empty()).then_some(name)
}

pub fn step_line(name: &str, path: Option<&str>, failed: bool) -> String {
    let lower = name.trim().to_ascii_lowercase();
    let tool = match lower.strip_prefix("mcp__").and_then(|rest| rest.split_once("__")) {
        Some((_, tool)) => tool.to_owned(),
        None => lower.clone(),
    };
    let (verb, subject) = if let Some((_, verb, subject)) = ENGINE_TOOLS.iter().find(|(id, _, _)| *id == tool) {
        (verb.to_string(), subject.to_string())
    } else {
        let parts: Vec<String> = tool
            .trim_start_matches("misty.")
            .trim_start_matches("misty_")
            .split(['.', '_', '-'])
            .filter_map(plain_word)
            .take(5)
            .collect();
        match parts.iter().position(|part| VERBS.iter().any(|(word, _)| word == part)) {
            Some(at) => {
                let verb = VERBS.iter().find(|(word, _)| *word == parts[at]).map(|(_, done)| *done).unwrap_or("Used");
                let rest: Vec<&str> = parts.iter().enumerate().filter(|(index, _)| *index != at).map(|(_, part)| part.as_str()).collect();
                (verb.to_owned(), rest.join(" "))
            }
            None if parts.is_empty() => ("Used".to_owned(), "a tool".to_owned()),
            None => ("Used".to_owned(), parts.join(" ")),
        }
    };
    let target = path.and_then(file_name).unwrap_or(subject);
    let line = [verb, target].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    let line = one_line(&line, 120);
    if failed {
        format!("{line} (failed)")
    } else {
        line
    }
}

fn steps_of(message: &Value) -> Vec<String> {
    message["progress"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"].as_str() == Some("tool"))
        .filter_map(|item| {
            let name = item["name"].as_str()?;
            let failed = item["state"].as_str() == Some("failed");
            Some(step_line(name, item["path"].as_str(), failed))
        })
        .take(MOST_STEPS)
        .collect()
}

pub fn snapshot_messages(messages: &[Value]) -> Vec<SnapshotMessage> {
    let mut out: Vec<SnapshotMessage> = messages
        .iter()
        .filter_map(|message| {
            let state = message["state"].as_str().unwrap_or("completed");
            if state != "completed" {
                return None;
            }
            let at = message["createdAt"].as_str().map(|at| one_line(at, 40)).unwrap_or_default();
            match message["role"].as_str()? {
                "user" => {
                    if message.get("source").is_some_and(|source| !source.is_null()) {
                        return None;
                    }
                    let text = without_secrets(&capped(message["content"].as_str().unwrap_or("")));
                    (!text.trim().is_empty()).then(|| SnapshotMessage { role: "person".into(), text, at, steps: Vec::new() })
                }
                "assistant" => {
                    let text = without_secrets(&capped(message["content"].as_str().unwrap_or("")));
                    let steps = steps_of(message);
                    (!text.trim().is_empty() || !steps.is_empty()).then(|| SnapshotMessage { role: "agent".into(), text, at, steps })
                }
                _ => None,
            }
        })
        .collect();
    if out.len() > MOST_MESSAGES {
        out.drain(..out.len() - MOST_MESSAGES);
    }
    out
}

fn context(snapshot_id: &str) -> Vec<u8> {
    snapshot_id.as_bytes().to_vec()
}

pub fn new_snapshot_id() -> String {
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn good_id(id: &str) -> bool {
    id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub fn seal_snapshot(key: &ProjectKey, project_id: &str, snapshot_id: &str, head: &SnapshotHead, body: &SnapshotBody) -> Result<(Vec<u8>, Vec<u8>), String> {
    if !good_id(snapshot_id) {
        return Err("That shared chat can't be kept.".into());
    }
    let head = serde_json::to_vec(head).map_err(|error| error.to_string())?;
    let body = serde_json::to_vec(body).map_err(|error| error.to_string())?;
    let sealed_head = seal_with(SNAPSHOT_MAGIC, key, HEAD_LABEL, project_id, &context(snapshot_id), &head).map_err(|error| error.to_string())?;
    let sealed_body = seal_with(SNAPSHOT_MAGIC, key, BODY_LABEL, project_id, &context(snapshot_id), &body).map_err(|error| error.to_string())?;
    if sealed_head.len() > 8192 || sealed_body.len() > 1 << 20 {
        return Err("This chat is too long to share. Share a shorter one.".into());
    }
    Ok((sealed_head, sealed_body))
}

pub fn open_head(keys: &impl KeyRing, project_id: &str, snapshot_id: &str, sealed: &[u8]) -> Option<SnapshotHead> {
    let plain = open_with(SNAPSHOT_MAGIC, keys, HEAD_LABEL, project_id, &context(snapshot_id), sealed).ok()?;
    serde_json::from_slice(&plain).ok()
}

pub fn open_body(keys: &impl KeyRing, project_id: &str, snapshot_id: &str, sealed: &[u8]) -> Option<SnapshotBody> {
    let plain = open_with(SNAPSHOT_MAGIC, keys, BODY_LABEL, project_id, &context(snapshot_id), sealed).ok()?;
    serde_json::from_slice(&plain).ok()
}

fn chat_of(store: &database::store::Store, account: &str, conversation: &str) -> Result<(Value, Vec<Value>), String> {
    let connection = store.connect().map_err(|error| error.to_string())?;
    let chat = connection
        .query_row(
            "SELECT document FROM agent_chats WHERE account = ?1 AND kind = 'conversation' AND id = ?2",
            params![account, conversation],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .ok_or("This chat is no longer available.")?;
    let chat: Value = serde_json::from_str(&chat).map_err(|_| "This chat can't be read.")?;
    let mut statement = connection
        .prepare("SELECT document FROM agent_chat_messages WHERE account = ?1 AND conversation = ?2 ORDER BY seq")
        .map_err(|error| error.to_string())?;
    let messages = statement
        .query_map(params![account, conversation], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .flatten()
        .filter_map(|document| serde_json::from_str::<Value>(&document).ok())
        .collect();
    Ok((chat, messages))
}

#[derive(Serialize)]
pub struct SnapshotPreview {
    token: String,
    project_id: String,
    head: SnapshotHead,
    messages: Vec<SnapshotMessage>,
}

fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[tauri::command]
pub async fn project_snapshot_preview(webview: tauri::Webview, conversation: String, agent_name: String) -> Result<SnapshotPreview, String> {
    person_window(&webview)?;
    if !safe_id(&conversation) {
        return Err("This chat can't be shared.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let place = super::branches::chat_branch(&ctx.store, &ctx.account, &conversation)
            .ok_or("Only a chat in a Project can be shared there.")?;
        let (chat, messages) = chat_of(&ctx.store, &ctx.account, &conversation)?;
        let body = SnapshotBody { messages: snapshot_messages(&messages) };
        if body.messages.is_empty() {
            return Err("This chat has nothing to share yet.".into());
        }
        let agent_name = one_line(&agent_name, MOST_NAME_CHARS);
        let title = one_line(chat["title"].as_str().unwrap_or(""), MOST_TITLE_CHARS);
        let head = SnapshotHead {
            title: if title.is_empty() { agent_name.clone() } else { title },
            agent_id: chat["agentId"].as_str().filter(|id| safe_id(id)).unwrap_or("").to_owned(),
            agent_name,
            branch: place.branch.clone(),
            shared_by: ctx.username()?,
            messages: body.messages.len(),
        };
        let token = new_snapshot_id();
        let mut prepared = PREPARED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        prepared.retain(|(_, kept)| kept.account == ctx.account);
        if prepared.len() >= MOST_PREVIEWS {
            prepared.remove(0);
        }
        prepared.push((
            token.clone(),
            Prepared { account: ctx.account.clone(), project_id: place.project_id.clone(), head: head.clone(), body: body.clone() },
        ));
        Ok(SnapshotPreview { token, project_id: place.project_id, head, messages: body.messages })
    })
    .await
    .map_err(|error| error.to_string())?
}

fn snapshots_path(project_id: &str) -> String {
    format!("/projects/{}/snapshots", crate::server_api::segment(project_id))
}

fn key_ring(project_id: &str) -> Result<super::vault::EpochKeys, String> {
    super::service::sync_project_keys(project_id)?;
    super::service::project_key_ring(project_id)
}

#[derive(Serialize)]
pub struct SnapshotSummary {
    id: String,
    author_user_id: String,
    created_at: String,
    mine: bool,
    #[serde(flatten)]
    head: SnapshotHead,
}

#[tauri::command]
pub async fn project_snapshot_share(webview: tauri::Webview, token: String) -> Result<String, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let prepared = {
            let mut prepared = PREPARED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let at = prepared
                .iter()
                .position(|(kept, item)| *kept == token && item.account == ctx.account)
                .ok_or("Open Share again to see what goes.")?;
            prepared.remove(at).1
        };
        let keys = key_ring(&prepared.project_id)?;
        let key = keys.newest().ok_or("This computer has no key for the Project yet.")?;
        let id = new_snapshot_id();
        let (head, body) = seal_snapshot(&key, &prepared.project_id, &id, &prepared.head, &prepared.body)?;
        let wire = serde_json::json!({ "id": id, "head": STANDARD.encode(head), "body": STANDARD.encode(body) });
        tauri::async_runtime::block_on(ctx.server.send(Method::POST, &snapshots_path(&prepared.project_id), Some(wire))).map_err(String::from)?;
        Ok(id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Deserialize)]
struct WireSnapshot {
    id: String,
    author_user_id: String,
    head: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    created_at: String,
}

#[derive(Deserialize)]
struct WireSnapshots {
    #[serde(default)]
    snapshots: Vec<WireSnapshot>,
}

#[tauri::command]
pub async fn project_snapshots_list(webview: tauri::Webview, project_id: String) -> Result<Vec<SnapshotSummary>, String> {
    person_window(&webview)?;
    if !safe_id(&project_id) {
        return Err("That Project isn't available.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let listed: WireSnapshots = tauri::async_runtime::block_on(ctx.server.json(Method::GET, &snapshots_path(&project_id), None)).map_err(String::from)?;
        let keys = key_ring(&project_id)?;
        Ok(listed
            .snapshots
            .into_iter()
            .filter(|wire| good_id(&wire.id))
            .filter_map(|wire| {
                let sealed = STANDARD.decode(&wire.head).ok()?;
                let head = open_head(&keys, &project_id, &wire.id, &sealed)?;
                Some(SnapshotSummary { mine: wire.author_user_id == ctx.account, id: wire.id, author_user_id: wire.author_user_id, created_at: wire.created_at, head })
            })
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Serialize)]
pub struct SnapshotView {
    #[serde(flatten)]
    summary: SnapshotSummary,
    body: SnapshotBody,
}

#[tauri::command]
pub async fn project_snapshot_get(webview: tauri::Webview, project_id: String, snapshot_id: String) -> Result<SnapshotView, String> {
    person_window(&webview)?;
    if !safe_id(&project_id) || !good_id(&snapshot_id) {
        return Err("That shared chat isn't available.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let path = format!("{}/{}", snapshots_path(&project_id), snapshot_id);
        let wire: WireSnapshot = tauri::async_runtime::block_on(ctx.server.json(Method::GET, &path, None)).map_err(String::from)?;
        if wire.id != snapshot_id {
            return Err("That shared chat isn't available.".into());
        }
        let keys = key_ring(&project_id)?;
        let unreadable = || "This shared chat can't be read on this computer.".to_string();
        let head = STANDARD.decode(&wire.head).ok().and_then(|sealed| open_head(&keys, &project_id, &snapshot_id, &sealed)).ok_or_else(unreadable)?;
        let body = wire
            .body
            .as_deref()
            .and_then(|body| STANDARD.decode(body).ok())
            .and_then(|sealed| open_body(&keys, &project_id, &snapshot_id, &sealed))
            .ok_or_else(unreadable)?;
        Ok(SnapshotView {
            summary: SnapshotSummary { mine: wire.author_user_id == ctx.account, id: wire.id, author_user_id: wire.author_user_id, created_at: wire.created_at, head },
            body,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_snapshot_delete(webview: tauri::Webview, project_id: String, snapshot_id: String) -> Result<(), String> {
    person_window(&webview)?;
    if !safe_id(&project_id) || !good_id(&snapshot_id) {
        return Err("That shared chat isn't available.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let path = format!("{}/{}", snapshots_path(&project_id), snapshot_id);
        match tauri::async_runtime::block_on(ctx.server.send(Method::DELETE, &path, None)) {
            Ok(()) => Ok(()),
            Err(error) if error.status == 404 => Ok(()),
            Err(error) if error.status == 403 => Err("Only whoever shared this chat or a Project admin can remove it.".into()),
            Err(error) => Err(error.message),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
#[path = "snapshots_tests.rs"]
mod tests;
