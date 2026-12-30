use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use misty_agents::engine::output::{Disposition, TerminalOutcome, TurnTerminal};
use misty_agents::engine::turn_runner::{
    Caps, StopOutcome, Wake, Waker, RESUME_AFTER_LIMIT_PROMPT,
};
use misty_core::clock::now_ms;
use serde_json::Value;

/// Shortest allowed wait cap when waiting for a usage limit to reset (1 minute).
pub(crate) const MIN_RESUME_WAIT_MS: u64 = 60 * 1000;
/// Maximum supported wait for a usage limit to reset (7 days).
pub(crate) const MAX_RESUME_WAIT_MS: u64 = 7 * 24 * 60 * 60 * 1000;

pub(crate) fn clamp_resume_wait_ms(raw: Option<u64>) -> u64 {
    match raw {
        Some(ms) if ms > 0 => ms.clamp(MIN_RESUME_WAIT_MS, MAX_RESUME_WAIT_MS),
        _ => MAX_RESUME_WAIT_MS,
    }
}

#[derive(Clone)]
pub(crate) struct RunnerOptions {
    pub(crate) caps: Caps,
    pub(crate) waker: Option<Waker>,
    pub(crate) max_resume_wait_ms: u64,
}

impl Default for RunnerOptions {
    fn default() -> Self {
        Self {
            caps: Caps::default(),
            waker: None,
            max_resume_wait_ms: MAX_RESUME_WAIT_MS,
        }
    }
}

impl RunnerOptions {
    pub(crate) fn of(run_id: &str, body: &Value) -> Self {
        let caps =
            serde_json::from_value::<Caps>(body["engine"]["caps"].clone()).unwrap_or_default();
        let max_resume_wait_ms =
            clamp_resume_wait_ms(body["engine"]["max_resume_wait_ms"].as_u64());
        let wants = body["engine"]["resume_after_limit"].as_bool() == Some(true);
        let waker = (wants && !body["resumed_from"].is_string()).then(|| {
            resume_waker(
                run_id.to_owned(),
                body.clone(),
                now_ms(),
                max_resume_wait_ms,
            )
        });
        Self {
            caps,
            waker,
            max_resume_wait_ms,
        }
    }
}

pub(crate) fn resume_body(run_id: &str, mut body: Value) -> Value {
    let custom_prompt = body["engine"]["resume_after_limit_prompt"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    body["prompt"] =
        Value::String(custom_prompt.unwrap_or_else(|| RESUME_AFTER_LIMIT_PROMPT.into()));
    body["attachments"] = Value::Array(Vec::new());
    if body["engine"].is_object() {
        body["engine"]["fresh"] = Value::Bool(false);
    }
    if body.get("fresh").is_some() {
        body["fresh"] = Value::Bool(false);
    }
    body["resumed_from"] = Value::String(run_id.to_owned());
    body
}

fn resume_waker(run_id: String, body: Value, armed_at_ms: i64, max_wait_ms: u64) -> Waker {
    let bounded_max = max_wait_ms.min(MAX_RESUME_WAIT_MS);
    Arc::new(move |wake: Wake| {
        let wait_span_ms = wake.at_ms.saturating_sub(armed_at_ms).max(0) as u64;
        if wait_span_ms > bounded_max {
            eprintln!(
                "Skipping automatic limit resume for {run_id}: wait span ({wait_span_ms}ms) exceeds configured cap ({bounded_max}ms)."
            );
            return;
        }
        let again = format!("{run_id}-resumed");
        let body = resume_body(&run_id, body.clone());
        let reset_at_ms = wake.at_ms;
        let source_run_id = run_id.clone();
        tauri::async_runtime::spawn(async move {
            #[cfg(not(test))]
            if let Some(app) = super::runs::app() {
                use tauri::Emitter;
                let _ = app.emit(
                    "engine-limit-resuming",
                    serde_json::json!({
                        "runId": source_run_id,
                        "resumedRunId": again,
                        "resetAtMs": reset_at_ms,
                    }),
                );
                if let Err(error) = super::runs::start(&app, again, body).await {
                    eprintln!("A turn couldn't start again after the usage limit reset: {error}");
                }
            }
            #[cfg(test)]
            let _ = (again, body, reset_at_ms, source_run_id);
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
    super::agent_host::end(run_id, true);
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
