use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use serde::Serialize;
use tokio::sync::Notify;

use super::{
    checked_engine, developer_tools, engine_bin, engine_cli_status, probe_local_version, route_for,
    routes, support, upkeep, CliVersionStatus, ProgressReporter,
};

pub const BACKGROUND_UPDATE_EVENT: &str = "engine-cli://background-update";

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundUpdateState {
    engine: String,
    phase: &'static str,
    error: Option<String>,
    status: Option<CliVersionStatus>,
}

#[derive(Default)]
struct Gate {
    updating: bool,
    starting: usize,
}

static GATES: LazyLock<Mutex<HashMap<String, Gate>>> = LazyLock::new(Default::default);
static STATES: LazyLock<Mutex<HashMap<String, BackgroundUpdateState>>> =
    LazyLock::new(Default::default);
static CHANGED: LazyLock<Notify> = LazyLock::new(Notify::new);

fn gates() -> MutexGuard<'static, HashMap<String, Gate>> {
    GATES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn states() -> MutexGuard<'static, HashMap<String, BackgroundUpdateState>> {
    STATES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn runs_changed() {
    CHANGED.notify_waiters();
}

pub struct Starting(String);

impl Drop for Starting {
    fn drop(&mut self) {
        if let Some(gate) = gates().get_mut(&self.0) {
            gate.starting = gate.starting.saturating_sub(1);
        }
        runs_changed();
    }
}

pub async fn starting(engine: &str) -> Starting {
    loop {
        let mut changed = std::pin::pin!(CHANGED.notified());
        changed.as_mut().enable();
        {
            let mut held = gates();
            let gate = held.entry(engine.to_owned()).or_default();
            if !gate.updating {
                gate.starting += 1;
                return Starting(engine.to_owned());
            }
        }
        changed.await;
    }
}

struct Updating(String);

impl Drop for Updating {
    fn drop(&mut self) {
        if let Some(gate) = gates().get_mut(&self.0) {
            gate.updating = false;
        }
        runs_changed();
    }
}

async fn when_idle(engine: &str) -> Updating {
    loop {
        let mut changed = std::pin::pin!(CHANGED.notified());
        changed.as_mut().enable();
        {
            let mut held = gates();
            let gate = held.entry(engine.to_owned()).or_default();
            if !gate.updating && gate.starting == 0 && !crate::host::engine_busy(engine) {
                gate.updating = true;
                return Updating(engine.to_owned());
            }
        }
        changed.await;
    }
}

fn report(state: BackgroundUpdateState) {
    {
        let mut held = states();
        if state.phase == "done" {
            held.remove(&state.engine);
        } else {
            held.insert(state.engine.clone(), state.clone());
        }
    }
    if let (Some(app), Ok(json)) = (support::app(), serde_json::to_string(&state)) {
        support::Emit::emit_json(app, BACKGROUND_UPDATE_EVENT, &json);
    }
}

fn phase(
    engine: &str,
    phase: &'static str,
    error: Option<String>,
    status: Option<CliVersionStatus>,
) {
    report(BackgroundUpdateState {
        engine: engine.to_owned(),
        phase,
        error,
        status,
    });
}

pub fn settled(engine: &str, status: Option<CliVersionStatus>) {
    let held = states().get(engine).map(|state| state.phase);
    if held == Some("failed") {
        phase(engine, "done", None, status);
    }
}

async fn behind(engine: &str) -> Option<CliVersionStatus> {
    let status = engine_cli_status(engine.to_owned()).await.ok()?;
    (status.installed && status.update_available && status.update_kind.is_some()).then_some(status)
}

async fn update(engine: String) {
    let claimed = {
        let mut held = states();
        match held.get(&engine).map(|state| state.phase) {
            Some("waiting" | "updating") => false,
            _ => {
                held.insert(
                    engine.clone(),
                    BackgroundUpdateState {
                        engine: engine.clone(),
                        phase: "checking",
                        error: None,
                        status: None,
                    },
                );
                true
            }
        }
    };
    if !claimed {
        return;
    }
    let Some(status) = behind(&engine).await else {
        let status = engine_cli_status(engine.clone()).await.ok();
        phase(&engine, "done", None, status);
        return;
    };
    let bin = engine_bin(&engine);
    let Some(route) = route_for(&engine, &bin, true) else {
        phase(
            &engine,
            "failed",
            Some(format!("Misty can't update {engine} for you.")),
            Some(status),
        );
        return;
    };
    if developer_tools::needed(&engine, route).await {
        let reporter = ProgressReporter::new(format!("background-{engine}"), engine.clone());
        match developer_tools::open_installer(&reporter).await {
            Ok(()) => phase(&engine, "done", None, Some(status)),
            Err(error) => phase(&engine, "failed", Some(error), Some(status)),
        }
        return;
    }
    phase(&engine, "waiting", None, Some(status));
    let held = when_idle(&engine).await;
    let Some(status) = behind(&engine).await else {
        drop(held);
        let status = engine_cli_status(engine.clone()).await.ok();
        phase(&engine, "done", None, status);
        return;
    };
    let Some(_lock) = upkeep::UpdateLock::take(&engine) else {
        drop(held);
        phase(&engine, "done", None, Some(status));
        return;
    };
    phase(&engine, "updating", None, Some(status.clone()));
    let reporter = ProgressReporter::new(format!("background-{engine}"), engine.clone());
    let ran = routes::run(&engine, route, &bin, &reporter).await;
    upkeep::forget(&engine);
    let found = probe_local_version(&engine_bin(&engine)).await;
    drop(held);
    let fresh = engine_cli_status(engine.clone()).await.ok();
    match ran {
        Ok(()) if found.installed => phase(&engine, "done", None, fresh),
        Ok(()) => phase(
            &engine,
            "failed",
            Some(format!(
                "The update finished, but Misty can't find {engine} anymore."
            )),
            fresh.or(Some(status)),
        ),
        Err(error) => phase(&engine, "failed", Some(error), fresh.or(Some(status))),
    }
}

#[tauri::command]
pub async fn engine_cli_update_when_idle(engines: Vec<String>) -> Result<(), String> {
    for engine in engines {
        let engine = checked_engine(&engine)?;
        tauri::async_runtime::spawn(update(engine));
    }
    Ok(())
}

#[tauri::command]
pub fn engine_cli_update_states() -> Vec<BackgroundUpdateState> {
    states()
        .values()
        .filter(|state| state.phase != "checking")
        .cloned()
        .collect()
}
