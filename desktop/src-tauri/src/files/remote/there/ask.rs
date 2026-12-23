//! One request to one other computer, and the words for each way it can go wrong. A long list of
//! paths goes in several requests, since one may not pass 12 KiB.
use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::within;
use crate::files::person_window;
use crate::server_api::{Refused, Server};

/// The server takes arguments up to 12 KiB.
const MOST_ARGS: usize = 12 * 1024 - 1;
const NAMES_LAST: Duration = Duration::from_secs(60);
const NAME_WAIT: Duration = Duration::from_secs(5);
/// How often one that was turned away for haste is sent again.
const AGAIN_MOST: u32 = 5;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AskError {
    pub code: String,
    pub message: String,
}

impl AskError {
    pub(super) fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
        }
    }

    /// The other computer answered, and said no to this one thing.
    pub(super) fn of_item(&self) -> bool {
        matches!(
            self.code.as_str(),
            "failed" | "agent_not_allowed" | "changed"
        )
    }

    /// It may get better by itself in a moment.
    pub(super) fn passing(&self) -> bool {
        matches!(
            self.code.as_str(),
            "offline" | "asleep" | "gone" | "timeout" | "lost" | "stopping" | "internal_error"
        ) || self.hasty()
    }

    /// Nobody can say whether it was done.
    pub(super) fn unsure(&self) -> bool {
        self.passing() && !self.hasty()
    }

    /// Nothing was done, because too much was asked at once.
    fn hasty(&self) -> bool {
        matches!(self.code.as_str(), "busy" | "rate_limited")
    }
}

impl From<AskError> for String {
    fn from(error: AskError) -> Self {
        error.message
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(crate) struct Computer {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) platform: String,
    #[serde(default)]
    pub(crate) online: bool,
    #[serde(default)]
    pub(crate) remote_control: bool,
}

impl Computer {
    fn has_files(&self) -> bool {
        matches!(
            self.platform.to_lowercase().as_str(),
            "macos" | "windows" | "linux"
        )
    }
}

struct Known {
    scope: String,
    at: Instant,
    list: Vec<Computer>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

fn known(server: &Server, lasts: Duration) -> Option<Vec<Computer>> {
    KNOWN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .filter(|known| known.scope == server.scope() && known.at.elapsed() < lasts)
        .map(|known| known.list.clone())
}

/// The person's computers as the server lists them now, this one among them.
pub(super) async fn computers(server: &Server) -> Result<Vec<Computer>, String> {
    #[derive(Deserialize)]
    struct Rows {
        devices: Vec<Computer>,
    }
    let rows: Rows = server
        .json(reqwest::Method::GET, "/me/devices", None)
        .await?;
    let list: Vec<Computer> = rows
        .devices
        .into_iter()
        .filter(Computer::has_files)
        .collect();
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Known {
        scope: server.scope(),
        at: Instant::now(),
        list: list.clone(),
    });
    Ok(list)
}

const SOME_COMPUTER: &str = "that computer";

pub(super) async fn name_of(server: &Server, device: &str) -> String {
    let named = |list: Vec<Computer>| {
        list.into_iter()
            .find(|computer| computer.id == device)
            .map(|computer| computer.name)
            .filter(|name| !name.trim().is_empty())
    };
    if let Some(name) = known(server, NAMES_LAST).and_then(named) {
        return name;
    }
    within(NAME_WAIT, computers(server))
        .await
        .and_then(Result::ok)
        .and_then(named)
        .unwrap_or_else(|| SOME_COMPUTER.to_owned())
}

fn capital(text: String) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => text,
    }
}

/// What a person reads for each code. The rest say what the other computer said.
pub(super) fn sentence(refused: &Refused, name: &str) -> String {
    let text = match refused.code.as_str() {
        "asleep" | "gone" => format!("{name} is asleep or offline."),
        "off" | "remote_control_off" => {
            format!("Remote control is off on {name}. Turn it on in its Settings.")
        }
        "app_closed" => format!("Open Misty on {name}."),
        "files_off" => {
            format!("Files is off on {name}. Turn it on in its Settings, under Files.")
        }
        "device_waiting" => format!("Say yes on {name} to open its files here."),
        "device_refused" => format!(
            "{name} doesn't let this device open its files. You can change that in its Settings, \
under Files."
        ),
        "two_factor_required" => {
            "Turn on two-factor authentication to reach your other computers' files.".to_owned()
        }
        "timeout" => format!("{name} didn't answer."),
        "lost" => {
            format!(
                "{name} stopped answering. Look there whether it was done before you try again."
            )
        }
        "no_device" | "unknown_device" => format!("{name} isn't one of your devices any more."),
        "op_not_allowed" | "unsupported" => format!("Update Misty on {name} to do that."),
        "busy" | "rate_limited" | "too_many_transfers" => {
            "Too much is going on at once. Try again in a moment.".to_owned()
        }
        "stopping" => "Your Misty server is restarting. Try again in a moment.".to_owned(),
        "invalid_proof" => {
            format!("{name} couldn't check that this is your device. Sign in to Misty again.")
        }
        "too_large" => format!("That is too much for {name} to send at once."),
        "offline" | "signed_out" => refused.message.clone(),
        "failed" | "agent_not_allowed" | "changed" if !refused.message.is_empty() => {
            refused.message.clone()
        }
        _ => format!("{name} couldn't do that. Try again."),
    };
    if name == SOME_COMPUTER {
        capital(text)
    } else {
        text
    }
}

/// The argument that may be long, and may go in pieces.
fn list_key(op: &str) -> Option<&'static str> {
    match op {
        "files.trash" | "files.duplicate" | "files.transfer" | "files.marks" => Some("paths"),
        "files.put_back" | "files.jobs" | "files.job_stop" => Some("ids"),
        "files.conflicts" => Some("sources"),
        _ => None,
    }
}

/// The arguments as they go out, each under the limit. None when even one path is too long.
pub(super) fn pieces(op: &str, args: Value) -> Option<Vec<Value>> {
    if args.to_string().len() <= MOST_ARGS {
        return Some(vec![args]);
    }
    let key = list_key(op)?;
    let items = args[key].as_array()?.clone();
    let mut empty = args;
    empty[key] = json!([]);
    let base = empty.to_string().len();
    let (mut pieces, mut piece, mut size) = (Vec::new(), Vec::new(), base);
    for item in items {
        // The comma counts too.
        let more = item.to_string().len() + 1;
        if base + more > MOST_ARGS {
            return None;
        }
        if size + more > MOST_ARGS {
            let mut full = empty.clone();
            full[key] = Value::Array(std::mem::take(&mut piece));
            pieces.push(full);
            size = base;
        }
        size += more;
        piece.push(item);
    }
    empty[key] = Value::Array(piece);
    pieces.push(empty);
    Some(pieces)
}

pub(super) fn merge(all: &mut Value, more: Value) {
    match (all, more) {
        (Value::Array(all), Value::Array(more)) => all.extend(more),
        (Value::Object(all), Value::Object(more)) => {
            for (key, value) in more {
                match all.get_mut(&key) {
                    Some(held) if held.is_array() => merge(held, value),
                    _ => {
                        all.insert(key, value);
                    }
                }
            }
        }
        (all, more) if all.is_null() => *all = more,
        _ => {}
    }
}

/// The one computer that requests go to, and for whom.
#[derive(Clone)]
pub(super) struct Ask {
    pub(super) server: Server,
    pub(super) device: String,
    agent: Option<String>,
}

impl Ask {
    pub(super) fn person(server: Server, device: &str) -> Self {
        Self {
            server,
            device: device.to_owned(),
            agent: None,
        }
    }

    pub(super) fn agent(server: Server, device: &str, agent: Option<&str>) -> Self {
        Self {
            agent: agent.map(str::to_owned),
            ..Self::person(server, device)
        }
    }

    pub(super) async fn name(&self) -> String {
        name_of(&self.server, &self.device).await
    }

    pub(super) async fn said(&self, refused: Refused) -> AskError {
        let message = sentence(&refused, &self.name().await);
        AskError::new(&refused.code, message)
    }

    async fn one(&self, op: &str, args: &Value) -> Result<Value, AskError> {
        let mut tried = 0;
        loop {
            let refused = match self.server.ask_device(&self.device, op, args).await {
                Ok(result) => return Ok(result),
                Err(refused) => refused,
            };
            let error = AskError::new(&refused.code, "");
            if !error.hasty() || tried == AGAIN_MOST {
                return Err(self.said(refused).await);
            }
            tried += 1;
            tokio::time::sleep(Duration::from_millis(300 * u64::from(tried))).await;
        }
    }

    /// Everything that was done, and what stopped the rest of a long list, if anything did.
    pub(super) async fn as_far(&self, op: &str, mut args: Value) -> (Value, Option<AskError>) {
        if let (Some(agent), Some(fields)) = (&self.agent, args.as_object_mut()) {
            fields.insert("agent".to_owned(), json!(agent));
        }
        let Some(pieces) = pieces(op, args) else {
            let long = "That name or path is too long to send to another computer.";
            return (Value::Null, Some(AskError::new("too_large", long)));
        };
        let mut all = Value::Null;
        for piece in pieces {
            match self.one(op, &piece).await {
                Ok(result) => merge(&mut all, result),
                Err(error) => return (all, Some(error)),
            }
        }
        (all, None)
    }

    pub(super) async fn call(&self, op: &str, args: Value) -> Result<Value, AskError> {
        match self.as_far(op, args).await {
            (result, None) => Ok(result),
            (_, Some(error)) => Err(error),
        }
    }
}

/// What a window may ask another computer for. Copies and what agents may reach have ways of their
/// own.
const FOR_WINDOWS: &[&str] = &[
    "files.hello",
    "files.list",
    "files.info",
    "files.read_head",
    "files.folder_size",
    "files.thumbnail",
    "files.find",
    "files.create_folder",
    "files.rename",
    "files.duplicate",
    "files.trash",
    "files.put_back",
    "files.forget_agent",
];

pub(super) fn signed_in() -> Result<Server, String> {
    crate::server_api::active()
        .map_err(|_| "Sign in to Misty to reach your other computers.".to_owned())
}

fn here(message: impl Into<String>) -> AskError {
    AskError::new("refused", message)
}

/// Asks one of the person's other computers to do one thing with its files.
#[tauri::command]
pub async fn files_op_on(
    webview: tauri::Webview,
    device: String,
    name: String,
    input: Value,
) -> Result<Value, AskError> {
    person_window(&webview).map_err(here)?;
    if !FOR_WINDOWS.contains(&name.as_str()) {
        return Err(here("Another computer can't be asked for that."));
    }
    let server = signed_in().map_err(|error| AskError::new("signed_out", error))?;
    let ask = Ask::person(server, &device);
    let (result, error) = ask.as_far(&name, input.clone()).await;
    // What was done can be undone, even when the rest of it failed.
    super::undo::note(webview.label(), &ask, &name, &input, &result).await;
    in_all(&name, &input, result, error)
}

/// The answer a page gets. Once some of a list is done it hears of that, and of the rest as failed,
/// instead of only the error.
pub(super) fn in_all(
    op: &str,
    input: &Value,
    mut result: Value,
    error: Option<AskError>,
) -> Result<Value, AskError> {
    let Some(error) = error else {
        return Ok(result);
    };
    let (done, path) = match op {
        "files.trash" => ("trashed", "originalPath"),
        // A copy doesn't say what it is a copy of, so nothing more is said of those.
        "files.duplicate" => ("created", ""),
        _ => return Err(error),
    };
    let list = |key: &str| result[key].as_array().cloned().unwrap_or_default();
    let (done, mut failed) = (list(done), list("failed"));
    if done.is_empty() {
        return Err(error);
    }
    let known = |asked: &Value| {
        failed.iter().any(|one| one["path"] == *asked)
            || done.iter().any(|one| one.get(path) == Some(asked))
    };
    let rest: Vec<Value> = if path.is_empty() {
        vec![json!({ "path": "", "error": error.message, "code": error.code })]
    } else {
        let asked = input["paths"].as_array().into_iter().flatten();
        asked
            .filter(|asked| !known(asked))
            .map(|asked| json!({ "path": asked, "error": error.message, "code": error.code }))
            .collect()
    };
    failed.extend(rest);
    result["failed"] = Value::Array(failed);
    Ok(result)
}
