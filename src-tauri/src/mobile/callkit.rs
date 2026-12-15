#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CallKitAction {
    Start,
    Connected,
    Ended,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveCallRecord {
    pub call_id: String,
    pub title: String,
    pub has_video: bool,
    pub connected: bool,
}

static CALLS: OnceLock<Mutex<HashMap<String, ActiveCallRecord>>> = OnceLock::new();

fn calls() -> &'static Mutex<HashMap<String, ActiveCallRecord>> {
    CALLS.get_or_init(Default::default)
}

pub fn report(
    action: CallKitAction,
    call_id: &str,
    title: &str,
    has_video: bool,
) -> Result<(), String> {
    let trimmed = call_id.trim();
    if trimmed.is_empty() {
        return Err("Missing call ID".into());
    }
    let mut map = calls()
        .lock()
        .map_err(|_| "CallKit state unavailable".to_owned())?;
    match action {
        CallKitAction::Start => {
            map.insert(
                trimmed.to_owned(),
                ActiveCallRecord {
                    call_id: trimmed.to_owned(),
                    title: title.to_owned(),
                    has_video,
                    connected: false,
                },
            );
        }
        CallKitAction::Connected => {
            map.entry(trimmed.to_owned())
                .and_modify(|entry| entry.connected = true)
                .or_insert_with(|| ActiveCallRecord {
                    call_id: trimmed.to_owned(),
                    title: title.to_owned(),
                    has_video,
                    connected: true,
                });
        }
        CallKitAction::Ended => {
            map.remove(trimmed);
        }
    }
    drop(map);

    #[cfg(target_os = "ios")]
    ios_report(action, trimmed, title, has_video);

    Ok(())
}

pub fn active_calls() -> Vec<ActiveCallRecord> {
    calls()
        .lock()
        .map(|map| map.values().cloned().collect())
        .unwrap_or_default()
}

#[cfg(target_os = "ios")]
fn ios_report(action: CallKitAction, call_id: &str, title: &str, has_video: bool) {
    let Some(cls) = objc2::runtime::AnyClass::get(c"MistyCallKitBridge") else {
        return;
    };
    let action_str = match action {
        CallKitAction::Start => "start",
        CallKitAction::Connected => "connected",
        CallKitAction::Ended => "ended",
    };
    let ns_action = objc2_foundation::NSString::from_str(action_str);
    let ns_id = objc2_foundation::NSString::from_str(call_id);
    let ns_title = objc2_foundation::NSString::from_str(title);
    let _: () = unsafe {
        objc2::msg_send![
            cls,
            reportAction: &*ns_action,
            callId: &*ns_id,
            title: &*ns_title,
            hasVideo: has_video
        ]
    };
}
