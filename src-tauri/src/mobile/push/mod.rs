#![allow(dead_code)]

#[cfg(target_os = "android")]
pub(crate) mod android;
#[cfg(target_os = "ios")]
pub(crate) mod ios;

use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use tauri::{
    plugin::{Builder, TauriPlugin},
    AppHandle, Emitter, Runtime,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    NotAsked,
    Ready,
    NeedsDistributor,
    Denied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Environment {
    Sandbox,
    Production,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    Apns {
        environment: Environment,
        token: String,
    },
    ApnsStart {
        environment: Environment,
        token: String,
    },
    ApnsActivity {
        environment: Environment,
        thread: String,
        token: String,
    },
    Webpush {
        endpoint: String,
        p256dh: String,
        auth: String,
    },
}

// A notification tap may precede WebView creation. Keep the latest intent
// in memory only. Both startup and live wakeups consume the same slot.
static OPENING: Mutex<Option<String>> = Mutex::new(None);

pub fn take_opening() -> Option<String> {
    OPENING.lock().ok()?.take()
}

static TARGETS: Mutex<Vec<Target>> = Mutex::new(Vec::new());
type EventEmitter = Box<dyn Fn(&str, &str) + Send + Sync>;
static EMITTER: OnceLock<Mutex<Option<EventEmitter>>> = OnceLock::new();

pub const PUSH_OPENED_EVENT: &str = "misty://push-opened";
pub const PUSH_TOKEN_EVENT: &str = "misty://push-token";

fn emit_event(event: &str, payload: &str) {
    if let Ok(guard) = EMITTER.get_or_init(Default::default).lock() {
        if let Some(emitter) = guard.as_ref() {
            emitter(event, payload);
        }
    }
}

pub fn environment() -> Environment {
    if cfg!(debug_assertions) {
        Environment::Sandbox
    } else {
        Environment::Production
    }
}

pub fn capability() -> Capability {
    #[cfg(target_os = "ios")]
    return ios::capability();
    #[cfg(target_os = "android")]
    return android::capability();
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    Capability::Denied
}

pub async fn request<R: Runtime>(app: &AppHandle<R>) -> Capability {
    #[cfg(target_os = "ios")]
    return ios::request(app).await;
    #[cfg(target_os = "android")]
    return android::request(app).await;
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let _ = app;
        Capability::Denied
    }
}

pub fn targets() -> Vec<Target> {
    TARGETS
        .lock()
        .map(|targets| targets.clone())
        .unwrap_or_default()
}

pub(crate) fn learned(target: Target) {
    let Ok(mut targets) = TARGETS.lock() else {
        return;
    };
    targets.retain(|known| !same_slot(known, &target));
    targets.push(target);
    drop(targets);
    emit_event(PUSH_TOKEN_EVENT, "updated");
}

pub(crate) fn forgotten(target: &Target) {
    if let Ok(mut targets) = TARGETS.lock() {
        targets.retain(|known| !same_slot(known, target));
    }
}

pub(crate) fn opened(route: &str) {
    let trimmed = route.trim();
    if !trimmed.is_empty() && trimmed.len() <= 2048 {
        if let Ok(mut slot) = OPENING.lock() {
            *slot = Some(trimmed.to_owned());
        }
        emit_event(PUSH_OPENED_EVENT, trimmed);
    }
}

pub fn set_badge(count: u32) {
    #[cfg(target_os = "ios")]
    ios::set_badge(count);
    #[cfg(not(target_os = "ios"))]
    let _ = count;
}

pub fn remove_delivered(thread: &str) {
    #[cfg(target_os = "ios")]
    ios::remove_delivered(thread);
    #[cfg(target_os = "android")]
    android::remove_delivered(thread);
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let _ = thread;
}

fn same_slot(a: &Target, b: &Target) -> bool {
    match (a, b) {
        (Target::Apns { .. }, Target::Apns { .. })
        | (Target::ApnsStart { .. }, Target::ApnsStart { .. })
        | (Target::Webpush { .. }, Target::Webpush { .. }) => true,
        (Target::ApnsActivity { thread: a, .. }, Target::ApnsActivity { thread: b, .. }) => a == b,
        _ => false,
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("push")
        .setup(|app, _api| {
            let handle = app.clone();
            if let Ok(mut slot) = EMITTER.get_or_init(Default::default).lock() {
                *slot = Some(Box::new(move |event, payload| {
                    let _ = handle.emit(event, payload.to_owned());
                }));
            }
            #[cfg(target_os = "ios")]
            ios::install()?;
            Ok(())
        })
        .build()
}
