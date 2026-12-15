#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

pub const VERSION: u32 = 1;
pub const MAX_ROWS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowState {
    Working,
    Waiting,
    Results,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetRow {
    pub agent: String,
    pub mark: String,
    pub state: RowState,
    pub doing: String,
    pub title: String,
    pub route: String,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetSnapshot {
    pub v: u32,
    pub at: i64,
    pub rows: Vec<WidgetRow>,
}

static SNAPSHOT_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
static LATEST: OnceLock<Mutex<Option<WidgetSnapshot>>> = OnceLock::new();

pub fn set_storage_dir(dir: PathBuf) {
    if let Ok(mut slot) = SNAPSHOT_PATH.get_or_init(Default::default).lock() {
        *slot = Some(dir.join("widget-snapshot.json"));
    }
}

pub fn latest() -> Option<WidgetSnapshot> {
    LATEST
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|s| s.clone())
}

pub fn publish(snapshot: &WidgetSnapshot) -> Result<(), String> {
    let mut trimmed = snapshot.clone();
    trimmed.v = VERSION;
    trimmed.rows.truncate(MAX_ROWS);

    if let Ok(mut slot) = LATEST.get_or_init(Default::default).lock() {
        *slot = Some(trimmed.clone());
    }

    let json = serde_json::to_vec(&trimmed).map_err(|e| e.to_string())?;
    if let Some(path) = SNAPSHOT_PATH
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|p| p.clone())
    {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&path, &json).map_err(|e| format!("Could not write widget snapshot: {e}"))?;
    }
    #[cfg(target_os = "ios")]
    ios_publish_widget(&json);
    Ok(())
}

#[cfg(target_os = "ios")]
fn ios_publish_widget(json: &[u8]) {
    if let Ok(text) = std::str::from_utf8(json) {
        if let Some(cls) = objc2::runtime::AnyClass::get(c"MistyNativeBridges") {
            let ns = objc2_foundation::NSString::from_str(text);
            let _: () = unsafe { objc2::msg_send![cls, publishWidgetJson: &*ns] };
        }
    }
}

#[cfg(target_os = "android")]
pub fn on_update(
    _env: &mut jni::JNIEnv,
    _context: &jni::objects::JObject,
    _ids: &[i32],
) -> Result<(), String> {
    if let Some(snapshot) = latest() {
        publish(&snapshot)?;
    }
    Ok(())
}
