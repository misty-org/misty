use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
    time::Duration,
};

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::oneshot;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LocalToolCall {
    pub(crate) run_id: String,
    pub(crate) call_id: String,
    pub(crate) turn: i64,
    pub(crate) name: String,
    pub(crate) input: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LocalToolOutcome {
    Result(Value),
    Rejected { code: String, message: String },
}

pub(crate) trait LocalToolHost: Send + Sync {
    fn call<'a>(&'a self, call: LocalToolCall) -> BoxFuture<'a, LocalToolOutcome>;
}

use super::{
    tool_gate::{self, Admission},
    tool_journal::{Begun, ToolJournal},
    tool_policy::RunFacts,
    untrusted::marked,
};
use storage::store::Store;

const CALL_LIMIT: Duration = Duration::from_secs(20 * 60);
const HOST_WAIT: Duration = Duration::from_secs(90);
const HOST_CHECK: Duration = Duration::from_millis(100);
const RECEIPT_LIMIT: Duration = Duration::from_secs(5);

pub(super) const READ_ONLY: &[&str] = &[
    "artifacts.list",
    "browser.snapshot",
    "browser.verify",
    "browser.highlight",
    "browser.console",
    "browser.network",
    "browser.find",
    "browser.extract",
    "browser.wait_for",
    "browser.inspect",
    "browser.visual",
    "browser.downloads.list",
    "browser.workspace.visual",
    "folder.list",
    "folder.read",
    "log.work.read",
    "integration.search",
    "integration.schemas",
    "integration.connected",
    "integration.connect",
    "browser.request_user_action",
    "screen.look",
    "agent.list",
    "agent.wait",
    "space.list",
    "space.member.list",
    "space.member.resolve",
    "file.read",
    "file.search",
    "files.glob",
    "files.grep",
    "files.history",
    "files.info",
    "files.list",
    "files.places",
    "files.read",
    "files.reveal",
    "files.search",
    "files.search_content",
    "files.stat",
    "message.search",
    "search.all",
    "thread.list",
    "thread.read",
    "team.list",
    "team.get",
    "project.list",
    "project.get",
    "label.list",
    "task.list",
    "task.get",
];

#[derive(Debug, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Answer {
    Done { result: Value },
    Failed { code: String, message: String },
    Uncertain { message: String },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Receipt {
    Received,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Reply {
    Received(Receipt),
    Answer(Answer),
}

#[derive(Clone, Debug, Serialize)]
struct Asked<'a> {
    id: &'a str,
    run_id: &'a str,
    call_id: &'a str,
    name: &'a str,
    input: &'a Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    nested_parent: Option<&'a str>,
}

struct PendingCall {
    send: oneshot::Sender<Answer>,
    replay: Option<Value>,
    label: String,
    routed: bool,
    received: bool,
}

fn pending() -> &'static Mutex<HashMap<String, PendingCall>> {
    static PENDING: OnceLock<Mutex<HashMap<String, PendingCall>>> = OnceLock::new();
    PENDING.get_or_init(Default::default)
}

fn repeats_safely(name: &str) -> bool {
    READ_ONLY.contains(&name) || name == "agent.delegate"
}

fn after_page_load(calls: &mut HashMap<String, PendingCall>, label: &str) -> Vec<Value> {
    calls.retain(|_, call| call.routed || call.replay.is_some());
    calls
        .values_mut()
        .filter(|call| !call.routed)
        .filter_map(|call| {
            call.label = label.to_owned();
            call.replay.clone()
        })
        .collect()
}

fn take_routed(calls: &mut HashMap<String, PendingCall>, label: &str) -> Vec<PendingCall> {
    let ids: Vec<String> = calls
        .iter()
        .filter(|(_, call)| call.routed && call.label == label)
        .map(|(id, _)| id.clone())
        .collect();
    ids.iter().filter_map(|id| calls.remove(id)).collect()
}

fn reloaded(received: bool) -> Answer {
    if received {
        Answer::Uncertain {
            message: APP_RELOADED.to_owned(),
        }
    } else {
        Answer::Failed {
            code: "app_unavailable".to_owned(),
            message: APP_RELOADED_UNSENT.to_owned(),
        }
    }
}

pub(crate) fn window_reloaded(label: &str) {
    let ended = take_routed(
        &mut pending().lock().unwrap_or_else(PoisonError::into_inner),
        label,
    );
    for call in ended {
        let _ = call.send.send(reloaded(call.received));
    }
    crate::engines::space_tools::close_window(label);
}

pub(crate) fn window_closed(label: &str) {
    crate::engines::space_tools::close_window(label);
    pending()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|_, call| call.label != label);
}

fn still_waiting(id: &str) -> bool {
    pending()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains_key(id)
}

fn take_unreceived(calls: &mut HashMap<String, PendingCall>, id: &str) -> bool {
    if calls.get(id).is_some_and(|call| !call.received) {
        calls.remove(id);
        return true;
    }
    false
}

fn mark_received(calls: &mut HashMap<String, PendingCall>, id: &str) {
    if let Some(call) = calls.get_mut(id) {
        call.received = true;
    }
}

async fn context_of_run(app: &AppHandle, run_id: &str) -> Option<Value> {
    let runtime = app.state::<crate::app::runtime::MistyRuntime>();
    let snapshot = runtime
        .settings
        .profile_state(RUN_CONTEXTS.to_owned(), None)
        .await
        .ok()?;
    snapshot
        .state?
        .get_mut("runs")?
        .get_mut(run_id)
        .map(Value::take)
}

pub(crate) async fn tools_window_label_of_run(app: &AppHandle, run_id: &str) -> Option<String> {
    if let Some(context) = context_of_run(app, run_id).await {
        for key in ["toolsWindowLabel", "windowLabel"] {
            if let Some(label) = context[key]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(label.to_owned());
            }
        }
    }
    if let Some(request) = crate::engines::runs::request_of(run_id) {
        for key in ["toolsWindowLabel", "window_label"] {
            if let Some(label) = request[key]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(label.to_owned());
            }
        }
    }
    None
}

pub(crate) async fn space_tools_of_run(
    app: &AppHandle,
    run_id: &str,
) -> Option<crate::engines::space_tools::RunTools> {
    let request = crate::engines::runs::request_of(run_id)?;
    let account = request["account"].as_str()?;
    let mut context = match context_of_run(app, run_id).await {
        Some(ctx) => ctx,
        None => {
            let mut synthesized = json!({
                "runId": run_id,
                "account": account,
                "spaceId": request["space_id"].as_str().unwrap_or(""),
                "toolsWindowLabel": request["toolsWindowLabel"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| request["window_label"].as_str())
                    .unwrap_or(""),
            });
            // Inherit parent's toolsWindowLabel for delegated workers when absent.
            if synthesized["toolsWindowLabel"]
                .as_str()
                .unwrap_or("")
                .is_empty()
            {
                if let Some(parent_id) = request["parent_run_id"].as_str().filter(|s| !s.is_empty())
                {
                    if let Some(parent_label) =
                        Box::pin(tools_window_label_of_run(app, parent_id)).await
                    {
                        synthesized["toolsWindowLabel"] = json!(parent_label);
                    }
                }
            }
            synthesized
        }
    };
    if context["toolsWindowLabel"]
        .as_str()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
    {
        if let Some(fallback) = request["toolsWindowLabel"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| request["window_label"].as_str().filter(|s| !s.is_empty()))
        {
            context["toolsWindowLabel"] = json!(fallback);
        } else if let Some(parent_id) = request["parent_run_id"].as_str().filter(|s| !s.is_empty())
        {
            if let Some(parent_label) = Box::pin(tools_window_label_of_run(app, parent_id)).await {
                context["toolsWindowLabel"] = json!(parent_label);
            }
        }
    }
    let profile = request["profile"]
        .as_str()
        .filter(|value| !value.is_empty());
    crate::engines::space_tools::for_run(run_id, account, &context, |label, account| {
        app.get_webview(label).is_some()
            && super::windows::account_of_window(label).as_deref() == Some(account)
            && crate::browser::app_windows::window_state(label)
                .is_some_and(|window| profile.is_none_or(|owner| window.profile == owner))
    })
}

static HOST: Mutex<Option<String>> = Mutex::new(None);

fn host() -> Option<String> {
    HOST.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn journal_key(call: &LocalToolCall) -> String {
    format!("{}:{}", call.turn, call.call_id)
}

fn uncertain(message: &str) -> LocalToolOutcome {
    LocalToolOutcome::Result(json!({ "status": "uncertain", "message": message }))
}

fn unavailable() -> LocalToolOutcome {
    LocalToolOutcome::Rejected {
        code: "device_unavailable".to_owned(),
        message: "Misty has no open window to do this in.".to_owned(),
    }
}

const INTERRUPTED: &str =
    "Misty closed while this was running, so it may or may not have happened. \
                           Check before doing it again.";

const APP_CLOSED: &str =
    "The app closed while this was running, so it may or may not have happened. \
                           Check before doing it again.";

const APP_RELOADED: &str =
    "The app's window reloaded before this finished, so it may or may not have happened. \
                           Check before doing it again.";

const APP_RELOADED_UNSENT: &str =
    "The app's window reloaded before this finished, so nothing was done.";

const APP_UNHEARD: &str =
    "The app's window didn't pick this up, so nothing was done. Try again once the app is open.";

const APP_SLOW: &str = "The app didn't finish this in time, so it may or may not have happened. \
                           Check before doing it again.";

const RUN_CONTEXTS: &str = "device:agent-run-contexts";
const NOT_SERVED: &str = "This Misty action is unavailable in the run's account, Space and window.";

struct Waiting<'a> {
    id: String,
    app: &'a AppHandle,
    answered: bool,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        tool_gate::end_active(&self.id);
        pending()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.id);
        if !self.answered {
            let _ = self
                .app
                .emit("misty://agent-tool-cancel", json!({ "id": self.id }));
        }
    }
}

pub(crate) struct AppToolHost {
    pub(crate) app: AppHandle,
}

impl AppToolHost {
    fn store(&self) -> Store {
        self.app
            .state::<crate::app::runtime::MistyRuntime>()
            .environment
            .store()
    }

    async fn open_host(&self) -> Option<String> {
        let deadline = tokio::time::Instant::now() + HOST_WAIT;
        loop {
            if let Some(label) = host().filter(|label| self.app.get_webview(label).is_some()) {
                return Some(label);
            }
            if tokio::time::Instant::now() >= deadline {
                return None;
            }
            tokio::time::sleep(HOST_CHECK).await;
        }
    }

    async fn ask(&self, call: &LocalToolCall, facts: &RunFacts) -> Option<Answer> {
        if call.name == "app.misty.help" {
            let catalog =
                crate::engines::domain_router::Catalog::for_run(&self.app, &call.run_id).await;
            if let Some(result) = catalog.window_help(&call.input) {
                return Some(Answer::Done { result });
            }
        }
        let routed = if call.name.starts_with("app.") {
            let route = space_tools_of_run(&self.app, &call.run_id)
                .await
                .and_then(|tools| tools.route(&call.name, &call.input))
                .ok_or_else(|| NOT_SERVED.to_owned());
            match route {
                Ok(route) => Some(route),
                Err(message) => {
                    return Some(Answer::Failed {
                        code: "app_unavailable".to_owned(),
                        message,
                    })
                }
            }
        } else {
            None
        };
        let label = match &routed {
            Some(window) => window.clone(),
            None => self.open_host().await?,
        };
        let id = uuid::Uuid::new_v4().to_string();
        let _placement = super::worker_target::pending(&id, facts, &call.name, &call.input);
        tool_gate::begin_active(&id, facts, &call.name);
        let (send, mut receive) = oneshot::channel();
        let asked = Asked {
            id: &id,
            run_id: &call.run_id,
            call_id: &call.call_id,
            name: &call.name,
            input: &call.input,
            // Only the native gate can attest that a nested launch was approved.
            nested_parent: (call.name == "agent.delegate" && !facts.parent_run_id.is_empty())
                .then_some(facts.parent_run_id.as_str()),
        };
        let replay = (routed.is_none() && repeats_safely(&call.name)).then(|| json!(asked));
        pending()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                id.clone(),
                PendingCall {
                    send,
                    replay,
                    label: label.clone(),
                    routed: routed.is_some(),
                    received: false,
                },
            );
        let mut waiting = Waiting {
            id: id.clone(),
            app: &self.app,
            answered: false,
        };
        let event = if routed.is_some() {
            "misty://agent-app-tool-call"
        } else {
            "misty://agent-tool-call"
        };
        let reachable = routed.is_none() || self.app.get_webview(&label).is_some();
        if !reachable
            || (still_waiting(&id) && self.app.emit_to(label.as_str(), event, asked).is_err())
        {
            if routed.is_some() {
                crate::engines::space_tools::close_window(&label);
            }
            return routed.map(|_| Answer::Failed {
                code: "app_unavailable".to_owned(),
                message: "The app isn't open in a window Misty can reach.".to_owned(),
            });
        }
        let gone = || Answer::Uncertain {
            message: APP_CLOSED.to_owned(),
        };
        let limit = tokio::time::sleep(CALL_LIMIT);
        tokio::pin!(limit);
        let receipt = tokio::time::sleep(RECEIPT_LIMIT);
        tokio::pin!(receipt);
        let mut awaiting_receipt = routed.is_some();
        loop {
            tokio::select! {
                biased;
                answer = &mut receive => {
                    waiting.answered = true;
                    return match answer {
                        Ok(answer) => Some(answer),
                        Err(_) => routed.as_ref().map(|_| gone()),
                    };
                }
                () = &mut receipt, if awaiting_receipt => {
                    awaiting_receipt = false;
                    let unheard = take_unreceived(
                        &mut pending().lock().unwrap_or_else(PoisonError::into_inner),
                        &id,
                    );
                    if unheard {
                        return Some(Answer::Failed {
                            code: "app_unavailable".to_owned(),
                            message: APP_UNHEARD.to_owned(),
                        });
                    }
                }
                () = &mut limit => {
                    return routed.as_ref().map(|_| Answer::Uncertain {
                        message: APP_SLOW.to_owned(),
                    });
                }
            }
        }
    }
}

impl AppToolHost {
    fn open_host_now(&self) -> Option<String> {
        host().filter(|label| self.app.get_webview(label).is_some())
    }
}

impl LocalToolHost for AppToolHost {
    fn call<'a>(&'a self, call: LocalToolCall) -> BoxFuture<'a, LocalToolOutcome> {
        Box::pin(async move {
            let read_only = READ_ONLY.contains(&call.name.as_str())
                || call.name.strip_prefix("app.misty.").is_some_and(|domain| {
                    use crate::engines::domain_router::{action_of, action_safety, ActionSafety};
                    action_safety(domain, action_of(&call.input)) == ActionSafety::Read
                });
            let store = self.store();
            let facts = tool_gate::facts_of_run(&self.app, &call.run_id).await;
            let journal = ToolJournal::new(store.clone(), &facts.account, Vec::new());
            let key = journal_key(&call);
            match journal.begin(&call.run_id, &key, &call.name).await {
                Begun::Replay(outcome) => return outcome,
                Begun::Conflict => {
                    return LocalToolOutcome::Rejected {
                        code: "tool_call_conflict".to_owned(),
                        message: "This run used that call id for another tool, so nothing was done. Call the tool again.".to_owned(),
                    }
                }
                Begun::Unavailable if !read_only => {
                    return LocalToolOutcome::Rejected {
                        code: "journal_unavailable".to_owned(),
                        message: "Misty couldn't record this change, so it was not attempted. Try again.".to_owned(),
                    }
                }
                Begun::Interrupted if !read_only => return uncertain(INTERRUPTED),
                Begun::Unavailable | Begun::Interrupted | Begun::New => {}
            }
            let native = crate::engines::native_domains::served(&call.name).is_some();
            if call.name.starts_with("app.misty.")
                && !native
                && space_tools_of_run(&self.app, &call.run_id)
                    .await
                    .and_then(|tools| tools.route(&call.name, &call.input))
                    .is_none()
            {
                let outcome = LocalToolOutcome::Rejected {
                    code: "app_unavailable".to_owned(),
                    message: NOT_SERVED.to_owned(),
                };
                journal.finish(&call.run_id, &key, &outcome).await;
                return outcome;
            }
            let input = match tool_gate::admit(&self.app, &store, &facts, &call).await {
                Admission::Run(input) => input,
                Admission::Done(outcome) => {
                    journal.finish(&call.run_id, &key, &outcome).await;
                    return outcome;
                }
            };
            let admitted = LocalToolCall {
                input,
                ..call.clone()
            };
            let files = call.name.starts_with("files.");
            let artifacts = call.name.starts_with("artifacts.");
            let answer = if artifacts {
                Some(
                    match crate::artifacts::tools::call(
                        &self.app,
                        &facts,
                        &call.name,
                        admitted.input.clone(),
                    )
                    .await
                    {
                        Ok(result) => Answer::Done { result },
                        Err((code, message)) => Answer::Failed { code, message },
                    },
                )
            } else if files {
                Some(
                    match crate::files::agent_paths::tools::call(
                        &self.app,
                        &facts.agent_id,
                        &facts.conversation_id,
                        &facts.run_id,
                        &call.name,
                        admitted.input.clone(),
                    )
                    .await
                    {
                        Ok(result) => Answer::Done { result },
                        Err(refused) => Answer::Failed {
                            code: refused.code.to_owned(),
                            message: refused.message,
                        },
                    },
                )
            } else if native {
                Some(
                    match crate::engines::native_domains::call(
                        &self.app,
                        &facts,
                        &call.name,
                        admitted.input.clone(),
                    )
                    .await
                    {
                        Ok(result) => Answer::Done { result },
                        Err(message) => Answer::Failed {
                            code: "not_done".to_owned(),
                            message,
                        },
                    },
                )
            } else {
                self.ask(&admitted, &facts).await
            };
            let outcome = match answer {
                Some(Answer::Done { result }) => {
                    if result.get("isError").and_then(Value::as_bool) == Some(true) {
                        LocalToolOutcome::Result(result)
                    } else {
                        tool_gate::note_result(&self.app, &store, &facts, &call).await;
                        LocalToolOutcome::Result(marked(&call.name, result))
                    }
                }
                Some(Answer::Failed { code, message }) => {
                    LocalToolOutcome::Rejected { code, message }
                }
                Some(Answer::Uncertain { message }) => uncertain(&message),
                None if read_only => unavailable(),
                None if self.open_host_now().is_none() => unavailable(),
                None => uncertain(INTERRUPTED),
            };
            journal.finish(&call.run_id, &key, &outcome).await;
            outcome
        })
    }
}

#[tauri::command]
pub fn agent_tool_host_ready(app: AppHandle, webview: tauri::Webview) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only a profile's window can run agent tools.".into());
    }
    let before = HOST
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .replace(webview.label().to_owned());
    let mut calls = pending().lock().unwrap_or_else(PoisonError::into_inner);
    let running = calls.values().filter(|call| !call.routed).count();
    let again = after_page_load(&mut calls, webview.label());
    drop(calls);
    if running > again.len() {
        eprintln!(
            "agent tool host: {} announced itself (was {}), ending {} running call(s) that can't be repeated",
            webview.label(),
            before.as_deref().unwrap_or("none"),
            running - again.len(),
        );
    }
    for asked in again {
        let _ = app.emit_to(webview.label(), "misty://agent-tool-call", asked);
    }
    Ok(())
}

#[tauri::command]
pub fn agent_tool_finish(webview: tauri::Webview, id: String, answer: Reply) -> Result<(), String> {
    let mut calls = pending().lock().unwrap_or_else(PoisonError::into_inner);
    match calls.get(&id) {
        None => return Err("That tool call is no longer waiting.".into()),
        Some(call) if call.label != webview.label() => {
            return Err("Only the window running agent tools can answer.".into())
        }
        Some(_) => {}
    }
    match answer {
        Reply::Received(Receipt::Received) => mark_received(&mut calls, &id),
        Reply::Answer(answer) => {
            if let Some(call) = calls.remove(&id) {
                let _ = call.send.send(answer);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "local_tools_tests.rs"]
mod tests;
