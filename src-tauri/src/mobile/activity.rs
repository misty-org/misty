#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnAttributes {
    pub agent: String,
    pub thread: String,
    pub thread_id: String,
    pub space_id: String,
    pub channel_id: String,
    pub mark: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TurnPhase {
    Working,
    Waiting,
    Finished,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnContent {
    pub state: TurnPhase,
    pub doing: String,
    pub started_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActivityEvent {
    StartToken { token: String },
    UpdateToken { thread_id: String, token: String },
    Dismissed { thread_id: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivitySnapshotEntry {
    attributes: TurnAttributes,
    content: TurnContent,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivitySnapshotFile {
    v: u32,
    activities: Vec<ActivitySnapshotEntry>,
}

type Listener = Box<dyn Fn(ActivityEvent) + Send + Sync>;

static LISTENER: OnceLock<Mutex<Option<Listener>>> = OnceLock::new();
static ACTIVE: OnceLock<Mutex<HashMap<String, (TurnAttributes, TurnContent)>>> = OnceLock::new();
static SNAPSHOT_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn active_map() -> &'static Mutex<HashMap<String, (TurnAttributes, TurnContent)>> {
    ACTIVE.get_or_init(Default::default)
}

pub fn set_storage_dir(dir: PathBuf) {
    if let Ok(mut slot) = SNAPSHOT_PATH.get_or_init(Default::default).lock() {
        *slot = Some(dir.join("live-activities.json"));
    }
}

fn persist_snapshot(entries: &HashMap<String, (TurnAttributes, TurnContent)>) {
    let payload = ActivitySnapshotFile {
        v: 1,
        activities: entries
            .values()
            .map(|(attributes, content)| ActivitySnapshotEntry {
                attributes: attributes.clone(),
                content: content.clone(),
            })
            .collect(),
    };
    let Ok(json) = serde_json::to_vec(&payload) else {
        return;
    };
    if let Some(path) = SNAPSHOT_PATH
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|p| p.clone())
    {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, &json);
    }
    #[cfg(target_os = "ios")]
    ios_sync_activities(&json);
}

#[cfg(target_os = "ios")]
fn ios_sync_activities(json: &[u8]) {
    if let Ok(text) = std::str::from_utf8(json) {
        if let Some(cls) = objc2::runtime::AnyClass::get(c"MistyNativeBridges") {
            let ns = objc2_foundation::NSString::from_str(text);
            let _: () = unsafe { objc2::msg_send![cls, syncActivitiesJson: &*ns] };
        }
    }
}

pub fn start(attributes: &TurnAttributes, content: &TurnContent) -> Result<(), String> {
    let mut map = active_map()
        .lock()
        .map_err(|_| "Live Activities state unavailable".to_owned())?;
    map.insert(
        attributes.thread_id.clone(),
        (attributes.clone(), content.clone()),
    );
    persist_snapshot(&map);
    Ok(())
}

pub fn update(thread_id: &str, content: &TurnContent) -> Result<(), String> {
    let mut map = active_map()
        .lock()
        .map_err(|_| "Live Activities state unavailable".to_owned())?;
    if let Some((_, existing)) = map.get_mut(thread_id) {
        *existing = content.clone();
        persist_snapshot(&map);
        Ok(())
    } else {
        Err("Live Activity not found".into())
    }
}

pub fn end(thread_id: &str, content: &TurnContent, _dismiss_after: Duration) -> Result<(), String> {
    let mut map = active_map()
        .lock()
        .map_err(|_| "Live Activities state unavailable".to_owned())?;
    if let Some((_, existing)) = map.get_mut(thread_id) {
        *existing = content.clone();
    }
    map.remove(thread_id);
    #[cfg(target_os = "ios")]
    super::push::forgotten(&super::push::Target::ApnsActivity {
        environment: super::push::environment(),
        thread: thread_id.to_owned(),
        token: String::new(),
    });
    persist_snapshot(&map);
    if let Ok(guard) = LISTENER.get_or_init(Default::default).lock() {
        if let Some(listener) = guard.as_ref() {
            listener(ActivityEvent::Dismissed {
                thread_id: thread_id.to_owned(),
            });
        }
    }
    Ok(())
}

pub fn active() -> Vec<(TurnAttributes, TurnContent)> {
    active_map()
        .lock()
        .map(|m| m.values().cloned().collect())
        .unwrap_or_default()
}

pub fn observe(listener: impl Fn(ActivityEvent) + Send + Sync + 'static) {
    if let Ok(mut slot) = LISTENER.get_or_init(Default::default).lock() {
        *slot = Some(Box::new(listener));
    }
}
