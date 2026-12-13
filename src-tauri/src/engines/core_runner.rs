use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use engine::output::{Disposition, TerminalOutcome, TurnTerminal};
use engine::turn_runner::{Caps, StopOutcome, Wake, Waker, RESUME_AFTER_LIMIT_PROMPT};
use serde_json::Value;

#[derive(Clone, Default)]
pub(crate) struct RunnerOptions {
    pub(crate) caps: Caps,
    pub(crate) waker: Option<Waker>,
    pub(crate) limits: super::run_limits::RunLimits,
}

impl RunnerOptions {
    pub(crate) fn of(run_id: &str, body: &Value) -> Self {
        let caps =
            serde_json::from_value::<Caps>(body["engine"]["caps"].clone()).unwrap_or_default();
        let wants = body["engine"]["resume_after_limit"].as_bool() == Some(true);
        let in_thread = crate::host::process::place_of(body).1.is_some();
        let waker = (wants && !in_thread && !body["resumed_from"].is_string())
            .then(|| resume_waker(run_id.to_owned(), body.clone()));
        let limits = limits_of(body);
        Self {
            caps,
            waker,
            limits,
        }
    }
}

pub(crate) fn limits_of(body: &Value) -> super::run_limits::RunLimits {
    let parent = body["parent_run_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .and_then(super::runs::request_of);
    super::run_limits::RunLimits::of(body, parent.as_ref())
}

pub(crate) fn resume_body(run_id: &str, mut body: Value) -> Value {
    body["prompt"] = Value::String(RESUME_AFTER_LIMIT_PROMPT.into());
    body["attachments"] = Value::Array(Vec::new());
    if body["engine"].is_object() {
        body["engine"]["fresh"] = Value::Bool(false);
    }
    body["resumed_from"] = Value::String(run_id.to_owned());
    body
}

fn resume_waker(run_id: String, body: Value) -> Waker {
    Arc::new(move |wake: Wake| {
        let again = format!("{run_id}-resumed");
        let body = resume_body(&run_id, body.clone());
        let _ = wake;
        tauri::async_runtime::spawn(async move {
            if let Some(app) = super::runs::app() {
                if let Err(error) = super::runs::start(&app, again, body).await {
                    eprintln!("A turn couldn't start again after the usage limit reset: {error}");
                }
            }
        });
    })
}

pub(crate) fn keeps_session(terminal: &TurnTerminal) -> bool {
    terminal.disposition == Disposition::Reusable
        && !matches!(terminal.outcome, TerminalOutcome::Failed { .. })
}

type ForceStop = Box<dyn FnOnce() + Send>;

static UNRESPONSIVE: LazyLock<Mutex<HashMap<String, ForceStop>>> = LazyLock::new(Default::default);

pub(crate) const FORCE_STOP_AFTER: Duration = Duration::from_secs(60);

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) async fn stop_hosted(
    hosted: Arc<super::hosted::Hosted>,
    by: &str,
    run_id: &str,
) -> StopOutcome {
    let outcome = hosted.stop(by).await;
    if outcome == StopOutcome::Unresponsive {
        let by = by.to_owned();
        offer_force_stop(
            run_id,
            Box::new(move || {
                tauri::async_runtime::spawn(async move {
                    hosted.force_stop(&by).await;
                });
            }),
        );
    }
    outcome
}

fn offer_force_stop(run_id: &str, force: ForceStop) {
    held(&UNRESPONSIVE).insert(run_id.to_owned(), force);
    tell(run_id, true);
    let run = run_id.to_owned();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FORCE_STOP_AFTER).await;
        force_stop(&run);
    });
}

pub(crate) fn unresponsive(run_id: &str) -> bool {
    held(&UNRESPONSIVE).contains_key(run_id)
}

pub(crate) fn force_stop(run_id: &str) -> bool {
    let force = held(&UNRESPONSIVE).remove(run_id);
    let Some(force) = force else {
        return false;
    };
    force();
    tell(run_id, false);
    true
}

fn tell(run_id: &str, waiting: bool) {
    #[cfg(not(test))]
    if let Some(app) = super::runs::app() {
        use tauri::Emitter;
        let _ = app.emit(
            "engine-stop-unresponsive",
            serde_json::json!({ "runId": run_id, "waiting": waiting }),
        );
    }
    #[cfg(test)]
    let _ = (run_id, waiting);
}

#[cfg(test)]
#[path = "core_runner_tests.rs"]
mod tests;
