//! How Muse's server is started, and what each request to it says.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use misty_core::clock::now_ms;
use serde_json::{json, Map, Value};

use crate::engine::capabilities::Capabilities;
use crate::engine::engine::EngineKind;
use crate::engine::harness::{OpenSession, Provider, RuntimePolicy};
use crate::engine::items::Attachment;
use crate::engine::modes::{self, MistyMode};
use crate::engine::providers::acp::client_policy::real_path;
use crate::engine::transport::CommandSpec;

use super::{wire, Muse};

/// Muse reads this one even when the person signed in with `muse login`, and it would then pay for the chat.
const API_KEY: &str = "META_API_KEY";
/// The key a person gave Misty for Muse.
const OWN_API_KEY: &str = "MUSE_API_KEY";
const NO_UPDATE: &str = "MUSE_NO_AUTO_UPDATE";

/// How Muse asks before it acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asks {
    pub approval: &'static str,
    pub profile: &'static str,
}

/// Muse asks Misty about everything, and Misty answers for the mode the person chose. Only full access, which
/// Misty offers in a sandbox alone, lets it go on without asking.
pub const ASKING: Asks = Asks {
    approval: "promptUnmatched",
    profile: ":ask-me",
};
pub const UNASKED: Asks = Asks {
    approval: "allowAll",
    profile: ":unrestricted",
};

pub fn mode_of(policy: &RuntimePolicy) -> MistyMode {
    let caps = Capabilities::for_engine(EngineKind::MUSE);
    modes::support(EngineKind::MUSE, &caps, policy.sandboxed, &[]).resolve(Some(policy.mode()))
}

pub fn asks(policy: &RuntimePolicy) -> Asks {
    if mode_of(policy) == MistyMode::FullAccess {
        UNASKED
    } else {
        ASKING
    }
}

fn is_named(key: &OsStr, name: &str) -> bool {
    key.to_string_lossy().eq_ignore_ascii_case(name)
}

pub fn own_env(given: &[(OsString, OsString)]) -> Vec<(OsString, OsString)> {
    let own = given
        .iter()
        .find(|(key, value)| is_named(key, OWN_API_KEY) && !value.is_empty())
        .map(|(_, value)| value.clone());
    let mut env: Vec<_> = given
        .iter()
        .filter(|(key, _)| {
            !is_named(key, API_KEY) && !is_named(key, OWN_API_KEY) && !is_named(key, NO_UPDATE)
        })
        .cloned()
        .collect();
    env.extend(own.map(|key| (API_KEY.into(), key)));
    env.push((NO_UPDATE.into(), "1".into()));
    env
}

fn folder_of(folder: &Path) -> PathBuf {
    real_path(folder).unwrap_or_else(|| folder.to_path_buf())
}

/// Muse compares folders as text, and on Windows it writes them in the long form.
fn root_text(folder: &Path) -> String {
    let text = folder_of(folder).to_string_lossy().into_owned();
    if !cfg!(windows) || text.starts_with(r"\\?\") {
        return text;
    }
    match text.strip_prefix(r"\\") {
        Some(share) => format!(r"\\?\UNC\{share}"),
        None => format!(r"\\?\{text}"),
    }
}

pub fn command(open: &OpenSession) -> CommandSpec {
    let mut args: Vec<OsString> = Muse.args().iter().map(OsString::from).collect();
    let disable = OsStr::new("--disable-sandbox");
    if mode_of(&open.policy) == MistyMode::FullAccess && !open.args.iter().any(|arg| arg == disable)
    {
        args.push(disable.to_os_string());
    }
    args.extend(open.args.iter().cloned());
    CommandSpec {
        program: open.binary.clone(),
        args,
        env: own_env(&open.env),
        cwd: folder_of(&open.folder),
    }
}

/// A server that only says which models there are. It can't write, run anything or keep a session.
pub const LIST_ARGS: [&str; 4] = [
    "serve",
    "--disable-shell",
    "--disable-write",
    "--no-session-log",
];

pub fn initialize(wants_mcp: bool) -> Value {
    let wanted: &[&str] = if wants_mcp { &[wire::SESSION_MCP] } else { &[] };
    json!({
        "clientInfo": {
            "name": "misty",
            "title": "Misty",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "capabilities": { "requestedCapabilities": wanted },
    })
}

/// Checks what Muse said to `initialize`, and gives back whether a session may have MCP servers.
pub fn greeted(answer: &Value) -> Result<bool, String> {
    if answer["schema"]["version"].as_u64() != Some(wire::SCHEMA_VERSION) {
        return Err(
            "This version of Muse speaks in a way Misty doesn't know yet. Update Misty and Muse, then try again."
                .to_owned(),
        );
    }
    Ok(answer["grantedCapabilities"]
        .as_array()
        .is_some_and(|granted| granted.iter().any(|one| one == wire::SESSION_MCP)))
}

/// The MCP servers a session can have, and the names of those Muse can't use. It only reaches servers by address.
pub fn mcp_servers(config: &Value) -> (Value, Vec<String>) {
    let mut servers = Map::new();
    let mut left = Vec::new();
    for (name, server) in config.as_object().into_iter().flatten() {
        match server["url"].as_str().filter(|_| server["type"] != "sse") {
            Some(url) => {
                let headers = server["headers"].as_object().cloned().unwrap_or_default();
                servers.insert(
                    name.clone(),
                    json!({
                        "transport": "streamableHttp",
                        "mode": "optional",
                        "url": url,
                        "headers": headers,
                    }),
                );
            }
            None => left.push(name.clone()),
        }
    }
    (Value::Object(servers), left)
}

fn with_servers(mut params: Value, servers: &Value) -> Value {
    if servers
        .as_object()
        .is_some_and(|servers| !servers.is_empty())
    {
        params["config"] = json!({ "mcpServers": servers });
    }
    params
}

pub fn session_start(open: &OpenSession, session: &str, servers: &Value) -> Value {
    let asks = asks(&open.policy);
    let mut params = json!({
        "sessionId": session,
        "workspaceRoot": root_text(&open.folder),
        "providerId": wire::PROVIDER_ID,
        "approvalMode": asks.approval,
        "permissionProfile": asks.profile,
    });
    if let Some(model) = &open.selection.model {
        params["modelId"] = json!(model);
    }
    with_servers(params, servers)
}

pub fn session_resume(open: &OpenSession, session: &str, servers: &Value) -> Value {
    with_servers(
        json!({
            "sessionId": session,
            "excludeItems": true,
            "permissionProfile": asks(&open.policy).profile,
        }),
        servers,
    )
}

fn is_picture(attachment: &Attachment) -> bool {
    attachment
        .mime
        .as_deref()
        .is_some_and(|mime| mime.starts_with("image/"))
}

/// A message in Muse's parts. It only takes pictures as they are, so a file is named with its place.
pub fn input(
    system: Option<&str>,
    text: &str,
    attachments: &[Attachment],
) -> Result<Value, String> {
    let mut parts = Vec::new();
    if let Some(system) = system {
        parts.push(json!({ "type": "text", "text": system }));
    }
    let mut said = text.to_owned();
    let mut pictures = Vec::new();
    for attachment in attachments {
        if is_picture(attachment) {
            let data = attachment
                .data
                .as_deref()
                .filter(|data| !data.is_empty())
                .ok_or_else(|| format!("The picture {} couldn't be read.", attachment.name))?;
            pictures.push(json!({
                "type": "image",
                "base64Data": data,
                "mediaType": attachment.mime,
            }));
        } else {
            let place = attachment.path.as_deref().unwrap_or(&attachment.name);
            if !said.is_empty() {
                said.push_str("\n\n");
            }
            said.push_str(&format!("Attached file: {place}"));
        }
    }
    if !said.trim().is_empty() {
        parts.push(json!({ "type": "text", "text": said }));
    }
    parts.extend(pictures);
    Ok(Value::Array(parts))
}

pub fn turn_start(open: &OpenSession, text: &str, input: Value) -> Value {
    let mut roots = vec![root_text(&open.folder)];
    for dir in &open.extra_dirs {
        let root = if dir.is_absolute() {
            root_text(dir)
        } else {
            root_text(&open.folder.join(dir))
        };
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    let shown = if text.trim().is_empty() {
        "Image attachment"
    } else {
        text
    };
    let mut params = json!({
        "input": input,
        "displayText": shown,
        "workspaceRoots": roots,
        "ifBusy": "queue",
    });
    if let Some(effort) = open
        .selection
        .effort
        .as_deref()
        .and_then(super::models::effort_named)
    {
        params["reasoningEffort"] = json!(effort);
    }
    params
}

pub fn set_model(model: &str) -> Value {
    json!({ "model": { "modelId": model, "providerId": wire::PROVIDER_ID } })
}

/// Misty's own instructions, told apart from what the person writes.
pub fn system_part(open: &OpenSession) -> Option<String> {
    open.system
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| format!("<misty_instructions>\n{text}\n</misty_instructions>"))
}

static LAST_ID: Mutex<(u64, u8)> = Mutex::new((0, 0));

/// A new ID in the form Muse makes its own: each sorts after the one before, also within a millisecond.
pub fn new_id() -> String {
    let now = u64::try_from(now_ms()).unwrap_or(0);
    let (at, count) = {
        let mut last = LAST_ID.lock().unwrap_or_else(PoisonError::into_inner);
        *last = if now > last.0 {
            (now, 0)
        } else if last.1 == u8::MAX {
            (last.0 + 1, 0)
        } else {
            (last.0, last.1 + 1)
        };
        *last
    };
    let mut rest = [0u8; 10];
    rest.copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[..10]);
    // The version takes the first half byte, so the count starts behind it.
    rest[0] = 0;
    rest[1] = count;
    uuid::Builder::from_unix_timestamp_millis(at, &rest)
        .into_uuid()
        .to_string()
}
