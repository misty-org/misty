#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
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

type Listener = Box<dyn Fn(ActivityEvent) + Send + Sync>;

static LISTENER: OnceLock<Mutex<Option<Listener>>> = OnceLock::new();
static ACTIVE: OnceLock<Mutex<HashMap<String, (TurnAttributes, TurnContent)>>> = OnceLock::new();

fn active_map() -> &'static Mutex<HashMap<String, (TurnAttributes, TurnContent)>> {
    ACTIVE.get_or_init(Default::default)
}

pub fn start(attributes: &TurnAttributes, content: &TurnContent) -> Result<(), String> {
    let mut map = active_map()
        .lock()
        .map_err(|_| "Live Activities state unavailable".to_owned())?;
    map.insert(
        attributes.thread_id.clone(),
        (attributes.clone(), content.clone()),
    );
    Ok(())
}

pub fn update(thread_id: &str, content: &TurnContent) -> Result<(), String> {
    let mut map = active_map()
        .lock()
        .map_err(|_| "Live Activities state unavailable".to_owned())?;
    if let Some((_, existing)) = map.get_mut(thread_id) {
        *existing = content.clone();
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
