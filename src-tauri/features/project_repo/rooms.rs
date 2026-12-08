use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;

use super::seal::{open_room, seal_room, RoomPart, SealError};
use super::vault::EpochKeys;

const MOST_PLAIN: usize = 9 * 1024 * 1024;
const MOST_ITEMS: usize = 5000;
const MOST_ROOM: usize = 256;

type Rings = HashMap<(String, String), Arc<EpochKeys>>;

static RINGS: LazyLock<Mutex<Rings>> = LazyLock::new(Default::default);

#[derive(Deserialize)]
pub struct SealedItem {
    part: String,
    #[serde(default)]
    covers: Option<u64>,
    sealed: String,
}

pub(super) fn safe(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn checked(project_id: &str, artifact_id: &str, room: &str) -> Result<(), String> {
    if !safe(project_id) || !safe(artifact_id) {
        return Err("That artifact isn't available.".into());
    }
    if room.is_empty() || room.len() > MOST_ROOM || room.chars().any(char::is_control) {
        return Err("That isn't a room.".into());
    }
    Ok(())
}

fn part_of(part: &str, covers: Option<u64>) -> Result<RoomPart, String> {
    match (part, covers) {
        ("update", _) => Ok(RoomPart::Update),
        ("awareness", _) => Ok(RoomPart::Awareness),
        ("snapshot", Some(covers)) => Ok(RoomPart::Snapshot(covers)),
        _ => Err("That isn't a part of a room.".into()),
    }
}

pub(super) fn ring(project_id: &str, fresh: bool) -> Result<Arc<EpochKeys>, String> {
    let account = crate::server_api::active()?.account().to_owned();
    let held = (account, project_id.to_owned());
    if !fresh {
        if let Some(found) = RINGS.lock().map_err(|_| "The Project's keys are busy.")?.get(&held) {
            return Ok(found.clone());
        }
    }
    let synced = super::service::sync_project_keys(project_id);
    let keys = Arc::new(super::service::project_key_ring(project_id).map_err(|missing| synced.err().unwrap_or(missing))?);
    if let Ok(mut rings) = RINGS.lock() {
        rings.insert(held, keys.clone());
    }
    Ok(keys)
}

fn seal_one(project_id: &str, artifact_id: &str, room: &str, part: RoomPart, plain: &[u8], fresh: bool) -> Result<String, String> {
    let keys = ring(project_id, fresh)?;
    let key = keys.newest().ok_or("This computer has no key for the Project yet.")?;
    let sealed = seal_room(&key, project_id, artifact_id, room, part, plain).map_err(|error| error.to_string())?;
    Ok(STANDARD.encode(sealed))
}

fn open_all(project_id: &str, artifact_id: &str, room: &str, items: &[(RoomPart, Vec<u8>)]) -> Result<Vec<Option<String>>, String> {
    let mut keys = ring(project_id, false)?;
    let mut refreshed = false;
    let mut out = Vec::with_capacity(items.len());
    for (part, sealed) in items {
        let mut opened = open_room(&*keys, project_id, artifact_id, room, *part, sealed);
        if opened.as_ref().err() == Some(&SealError::UnknownEpoch) && !refreshed {
            refreshed = true;
            keys = ring(project_id, true)?;
            opened = open_room(&*keys, project_id, artifact_id, room, *part, sealed);
        }
        out.push(opened.ok().map(|plain| STANDARD.encode(plain.as_slice())));
    }
    Ok(out)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn project_room_seal(
    webview: tauri::Webview,
    project_id: String,
    artifact_id: String,
    room: String,
    part: String,
    covers: Option<u64>,
    plain: String,
    fresh: Option<bool>,
) -> Result<String, String> {
    super::service::person_window(&webview)?;
    checked(&project_id, &artifact_id, &room)?;
    let part = part_of(&part, covers)?;
    let plain = STANDARD.decode(plain).map_err(|_| "The room's change was damaged.".to_string())?;
    if plain.is_empty() || plain.len() > MOST_PLAIN {
        return Err("That change is too large for a live room.".into());
    }
    tauri::async_runtime::spawn_blocking(move || seal_one(&project_id, &artifact_id, &room, part, &plain, fresh.unwrap_or(false)))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_room_open(
    webview: tauri::Webview,
    project_id: String,
    artifact_id: String,
    room: String,
    items: Vec<SealedItem>,
) -> Result<Vec<Option<String>>, String> {
    super::service::person_window(&webview)?;
    checked(&project_id, &artifact_id, &room)?;
    if items.len() > MOST_ITEMS {
        return Err("Too much arrived from the room at once.".into());
    }
    let items = items
        .into_iter()
        .map(|item| {
            let part = part_of(&item.part, item.covers)?;
            let sealed = STANDARD.decode(item.sealed).map_err(|_| "The room sent a damaged change.".to_string())?;
            Ok((part, sealed))
        })
        .collect::<Result<Vec<_>, String>>()?;
    tauri::async_runtime::spawn_blocking(move || open_all(&project_id, &artifact_id, &room, &items))
        .await
        .map_err(|error| error.to_string())?
}
