use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;

use super::rooms::{ring, safe};
use super::seal::{open_agent_thread, seal_agent_thread, AgentThreadPart, SealError};

const MOST_PLAIN: usize = 9 * 1024 * 1024;
const MOST_SEALED: usize = MOST_PLAIN + 64;

#[derive(Serialize)]
pub struct SealedThreadPart {
    epoch: u64,
    sealed: String,
}

fn checked(project_id: &str, channel_id: &str, thread_id: &str) -> Result<(), String> {
    if !safe(project_id) || !safe(channel_id) || !safe(thread_id) {
        return Err("That agent thread isn't available.".into());
    }
    Ok(())
}

fn version_text(version: &str) -> bool {
    version.parse::<u64>().is_ok_and(|parsed| parsed.to_string() == version)
}

fn part_of<'a>(part: &str, nonce: Option<&'a str>) -> Result<AgentThreadPart<'a>, String> {
    let refused = || "That isn't a part of an agent thread.".to_string();
    match (part, nonce) {
        ("meta", None) => Ok(AgentThreadPart::Meta),
        ("session", Some(version)) if version_text(version) => Ok(AgentThreadPart::Session(version)),
        ("live", Some(nonce)) if safe(nonce) => Ok(AgentThreadPart::Live(nonce)),
        ("message", Some(nonce)) if safe(nonce) => Ok(AgentThreadPart::Message(nonce)),
        ("turn", Some(nonce)) if safe(nonce) => Ok(AgentThreadPart::Turn(nonce)),
        ("queue", Some(nonce)) if safe(nonce) => Ok(AgentThreadPart::Queue(nonce)),
        _ => Err(refused()),
    }
}

fn seal_one(
    project_id: &str,
    channel_id: &str,
    thread_id: &str,
    part: AgentThreadPart<'_>,
    plain: &[u8],
    fresh: bool,
) -> Result<SealedThreadPart, String> {
    let keys = ring(project_id, fresh)?;
    let key = keys.newest().ok_or("This computer has no key for the Project yet.")?;
    let sealed = seal_agent_thread(&key, project_id, channel_id, thread_id, part, plain).map_err(|error| error.to_string())?;
    Ok(SealedThreadPart {
        epoch: key.epoch,
        sealed: STANDARD.encode(sealed),
    })
}

fn open_one(project_id: &str, channel_id: &str, thread_id: &str, part: AgentThreadPart<'_>, sealed: &[u8]) -> Result<String, String> {
    let keys = ring(project_id, false)?;
    let mut opened = open_agent_thread(&*keys, project_id, channel_id, thread_id, part, sealed);
    if opened.as_ref().err() == Some(&SealError::UnknownEpoch) {
        let keys = ring(project_id, true)?;
        opened = open_agent_thread(&*keys, project_id, channel_id, thread_id, part, sealed);
    }
    opened
        .map(|plain| STANDARD.encode(plain.as_slice()))
        .map_err(|error| error.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn agent_thread_seal(
    webview: tauri::Webview,
    project_id: String,
    channel_id: String,
    thread_id: String,
    part: String,
    nonce: Option<String>,
    plain: String,
    fresh: Option<bool>,
) -> Result<SealedThreadPart, String> {
    super::service::person_window(&webview)?;
    checked(&project_id, &channel_id, &thread_id)?;
    part_of(&part, nonce.as_deref())?;
    let plain = STANDARD.decode(plain).map_err(|_| "The thread's message was damaged.".to_string())?;
    if plain.len() > MOST_PLAIN {
        return Err("That is too large for an agent thread.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let part = part_of(&part, nonce.as_deref())?;
        seal_one(&project_id, &channel_id, &thread_id, part, &plain, fresh.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn agent_thread_open(
    webview: tauri::Webview,
    project_id: String,
    channel_id: String,
    thread_id: String,
    part: String,
    nonce: Option<String>,
    sealed: String,
) -> Result<String, String> {
    super::service::person_window(&webview)?;
    checked(&project_id, &channel_id, &thread_id)?;
    part_of(&part, nonce.as_deref())?;
    let sealed = STANDARD.decode(sealed).map_err(|_| "The server sent a damaged part of the thread.".to_string())?;
    if sealed.len() > MOST_SEALED {
        return Err("Too much arrived from the thread at once.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let part = part_of(&part, nonce.as_deref())?;
        open_one(&project_id, &channel_id, &thread_id, part, &sealed)
    })
    .await
    .map_err(|error| error.to_string())?
}
