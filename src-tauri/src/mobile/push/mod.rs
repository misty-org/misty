
#[cfg(target_os = "ios")]
pub(crate) mod ios;

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{
    plugin::{Builder, TauriPlugin},
    AppHandle, Runtime,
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
}

static TARGETS: Mutex<Vec<Target>> = Mutex::new(Vec::new());

#[cfg(target_os = "ios")]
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
    return Capability::NeedsDistributor;
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    Capability::Denied
}

pub async fn request<R: Runtime>(app: &AppHandle<R>) -> Capability {
    #[cfg(target_os = "ios")]
    return ios::request(app).await;
    #[cfg(target_os = "android")]
    {
        let _ = app;
        Capability::NeedsDistributor
    }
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

#[cfg(target_os = "ios")]
pub(crate) fn learned(target: Target) {
    let Ok(mut targets) = TARGETS.lock() else {
        return;
    };
    *targets = vec![target];
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("push")
        .setup(|_app, _api| {
            #[cfg(target_os = "ios")]
            ios::install()?;
            Ok(())
        })
        .build()
}
