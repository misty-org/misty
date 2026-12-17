use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Runtime, Webview};

use super::windows::{account_of_window, emit_to_account, note_window};

const KEPT_RUNS: usize = 64;
const KEPT_EVENTS: usize = 20_000;

const TERMINAL: [&str; 3] = [
    "invocation.completed",
    "invocation.failed",
    "invocation.canceled",
];

#[derive(Default)]
struct Log {
    events: HashMap<String, Vec<Value>>,
    accounts: HashMap<String, String>,
    order: VecDeque<String>,
}

fn log() -> MutexGuard<'static, Log> {
    static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
    LOG.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn keep(run_id: &str, event: &Value) {
    let mut log = log();
    if !log.events.contains_key(run_id) {
        log.order.push_back(run_id.to_owned());
        while log.order.len() > KEPT_RUNS {
            if let Some(oldest) = log.order.pop_front() {
                log.events.remove(&oldest);
                log.accounts.remove(&oldest);
            }
        }
    }
    let events = log.events.entry(run_id.to_owned()).or_default();
    events.push(event.clone());
    if events.len() > KEPT_EVENTS {
        events.drain(..events.len() - KEPT_EVENTS);
    }
}

fn ended_state(events: &[Value]) -> Option<&str> {
    events.iter().rev().find_map(|event| {
        let kind = event.get("type")?.as_str()?;
        TERMINAL
            .contains(&kind)
            .then(|| event.get("state")?.as_str())?
    })
}

fn follow_state(events: &[Value], live: bool) -> String {
    let proposing = || {
        events
            .iter()
            .any(|event| event["type"] == "local.artifact_answer")
    };
    match ended_state(events) {
        Some(state) => state.to_owned(),
        None if live || proposing() => "running".to_owned(),
        None => "missing".to_owned(),
    }
}

pub(super) fn is_going(run_id: &str) -> bool {
    crate::engines::runs::is_live(run_id)
}

fn account_of_run(run_id: &str) -> Option<String> {
    log().accounts.get(run_id).cloned()
}

pub(crate) fn publish_native(app: &AppHandle, run_id: &str, event: &Value) {
    keep(run_id, event);
    super::run_ledger::note_event(app, run_id, event);
    super::turn_rewind::after_run(app, run_id, event);
    emit_to_account(
        app,
        &account_of_run(run_id).unwrap_or_default(),
        "misty://agent-run-event",
        json!({ "runId": run_id, "from": "native", "event": event }),
    );
}

fn person_window<R: Runtime>(webview: &Webview<R>) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only a profile's window can run agents.".into())
    }
}

pub(super) fn window_of_run<R: Runtime>(webview: &Webview<R>, run_id: &str) -> Result<(), String> {
    person_window(webview)?;
    match (account_of_run(run_id), account_of_window(webview.label())) {
        (Some(run), Some(window)) if run != window => {
            Err("That run belongs to another account.".into())
        }
        _ => Ok(()),
    }
}

fn publishable(kind: &str) -> bool {
    !kind.starts_with("invocation.") && !kind.starts_with("app.")
}

fn may_end_proposal(events: &[Value], kind: &str) -> bool {
    matches!(kind, "invocation.completed" | "invocation.failed")
        && events
            .iter()
            .any(|event| event["type"] == "local.artifact_answer")
        && ended_state(events).is_none()
}

#[tauri::command]
pub async fn agent_run_start(
    app: AppHandle,
    webview: Webview,
    run_id: String,
    body: Value,
) -> Result<(), String> {
    person_window(&webview)?;
    if log().events.contains_key(&run_id) {
        return Ok(());
    }
    if let Some(account) = body["account"].as_str() {
        note_window(webview.label(), account);
        log().accounts.insert(run_id.clone(), account.to_owned());
    }
    super::run_ledger::note_start(&app, &run_id, &body);
    super::turn_rewind::before_run(&app, &run_id, &body).await;
    let started = if crate::engines::runs::wants(&body) {
        crate::engines::runs::start_from(&app, run_id.clone(), body, Some(webview.label())).await
    } else {
        Err("Pick a default engine in Settings › Agents.".to_owned())
    };
    if started.is_err() {
        super::run_ledger::note_event(&app, &run_id, &json!({ "type": "invocation.failed" }));
    }
    started
}

#[tauri::command]
pub async fn agent_run_pause(
    webview: Webview,
    run_id: String,
    paused: bool,
) -> Result<bool, String> {
    window_of_run(&webview, &run_id)?;
    if !paused {
        super::take_over::release(&run_id);
    }
    if crate::engines::runs::is_live(&run_id) {
        super::take_over::hold(&run_id, paused);
        return Ok(true);
    }
    Ok(false)
}

#[tauri::command]
pub async fn agent_run_cancel(webview: Webview, run_id: String) -> Result<(), String> {
    window_of_run(&webview, &run_id)?;
    crate::engines::runs::cancel(&run_id);
    Ok(())
}

#[tauri::command]
pub async fn agent_run_receipts<R: Runtime>(
    app: AppHandle<R>,
    webview: Webview<R>,
    run_ids: Vec<String>,
) -> Result<Vec<Value>, String> {
    person_window(&webview)?;
    let store = app
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let account = account_of_window(webview.label()).unwrap_or_default();
    tokio::task::spawn_blocking(move || {
        super::tool_journal::write_receipts(&store, &account, &run_ids)
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn agent_run_publish<R: Runtime>(
    app: AppHandle<R>,
    webview: Webview<R>,
    run_id: String,
    event: Value,
) -> Result<(), String> {
    window_of_run(&webview, &run_id)?;
    if !publishable(event["type"].as_str().unwrap_or("")) {
        return Err("A window can't say that about a run.".into());
    }
    keep(&run_id, &event);
    let account = account_of_run(&run_id)
        .or_else(|| account_of_window(webview.label()))
        .unwrap_or_default();
    emit_to_account(
        &app,
        &account,
        "misty://agent-run-event",
        json!({ "runId": run_id, "from": webview.label(), "event": event }),
    );
    Ok(())
}

#[tauri::command]
pub fn agent_run_end_proposal(
    app: AppHandle,
    webview: Webview,
    run_id: String,
    event: Value,
) -> Result<(), String> {
    window_of_run(&webview, &run_id)?;
    let known = log().events.get(&run_id).cloned().unwrap_or_default();
    if !may_end_proposal(&known, event["type"].as_str().unwrap_or("")) {
        return Err("That run isn't waiting for a proposal.".into());
    }
    publish_native(&app, &run_id, &event);
    Ok(())
}

#[derive(Serialize)]
pub struct RunFollow {
    state: String,
    events: Vec<Value>,
}

pub(crate) fn read_follow(run_id: &str) -> RunFollow {
    let live = crate::engines::runs::is_live(run_id);
    let events = log().events.get(run_id).cloned().unwrap_or_default();
    let state = follow_state(&events, live);
    RunFollow { state, events }
}

#[tauri::command]
pub async fn agent_run_follow(
    webview: Webview,
    run_id: String,
    state_only: Option<bool>,
) -> Result<RunFollow, String> {
    window_of_run(&webview, &run_id)?;
    let mut follow = read_follow(&run_id);
    if state_only == Some(true) {
        follow.events.clear();
    }
    Ok(follow)
}

#[cfg(debug_assertions)]
pub(crate) fn cancel_run(run_id: &str) {
    crate::engines::runs::cancel(run_id);
}

#[cfg(test)]
#[path = "local_runs_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "local_runs_command_tests.rs"]
mod command_tests;
