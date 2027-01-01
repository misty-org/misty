use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::engine::bot_lockdown::verify_reported_tools;
use crate::engine::harness::{NativeSession, Snapshot};
use crate::engine::items::Attachment;
use crate::engine::lock;

use super::args;
use super::guarded;
use super::protocol as wire;
use super::{
    read_output, to_value, typed, Proc, Shared, CALL_TIMEOUT, CLOSE_TIMEOUT, HANDSHAKE_TIMEOUT,
    THREAD_TIMEOUT,
};

const LIMITS_TIMEOUT: Duration = Duration::from_secs(20);

pub(super) async fn ensure_process(shared: &Arc<Shared>) -> Result<(), String> {
    let mut proc = shared.proc.lock().await;
    if proc.is_some() {
        return Ok(());
    }
    let mut spec =
        args::command_with_lockdown(&lock(&shared.launch).open, shared.bot_lockdown.as_ref());
    let link = guarded::open(shared, &mut spec);
    let spawned = shared
        .spawner
        .spawn(spec)
        .await
        .map_err(|error| format!("Codex couldn't start: {error}"))?;
    let generation = shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
    shared.next_id.store(0, Ordering::SeqCst);
    let reader = tokio::spawn(read_output(
        Arc::clone(shared),
        spawned.stdout,
        Arc::clone(&spawned.control),
        generation,
    ));
    shared.lines.open(spawned.stdin);
    *proc = Some(Proc {
        control: spawned.control,
        generation,
        reader,
        link,
    });
    let hook = proc
        .as_ref()
        .and_then(|proc| Some(proc.link.as_ref()?.command()));
    drop(proc);
    if let Err(error) = handshake(shared, hook.as_deref()).await {
        shut(shared).await;
        return Err(error);
    }
    Ok(())
}

fn reported_tool_names(response: &Value) -> Vec<String> {
    let mut tools = Vec::new();
    for path in [&response["tools"], &response["thread"]["tools"]] {
        if let Some(list) = path.as_array() {
            for item in list {
                if let Some(name) = item
                    .as_str()
                    .or_else(|| item.get("name").and_then(Value::as_str))
                {
                    if !tools.iter().any(|existing| existing == name) {
                        tools.push(name.to_owned());
                    }
                }
            }
        }
    }
    tools
}

pub(super) async fn handshake(shared: &Arc<Shared>, hook: Option<&str>) -> Result<(), String> {
    let init = shared
        .call(
            wire::client_request::INITIALIZE,
            to_value(&args::initialize(&shared.client_version)),
            Some(HANDSHAKE_TIMEOUT),
        )
        .await
        .map_err(|error| error.to_string())?;
    if let Some(lockdown) = shared.bot_lockdown.as_ref() {
        verify_reported_tools(&reported_tool_names(&init), lockdown)?;
    }
    shared.notify("initialized").await?;
    let config = guarded::trusted(shared, hook).await;
    let native = shared.state(|state| state.native_thread().map(str::to_owned));
    let (method, params) = {
        let mut launch = lock(&shared.launch);
        if let Some(fork) = launch.pending_fork.take() {
            (
                wire::client_request::THREAD_FORK,
                to_value(&args::thread_fork(
                    &launch.open,
                    &config,
                    &fork.session_id,
                    fork.last_turn,
                    None,
                )),
            )
        } else {
            match native.as_deref() {
                Some(thread) => (
                    wire::client_request::THREAD_RESUME,
                    to_value(&args::thread_resume(&launch.open, &config, thread)),
                ),
                None => (
                    wire::client_request::THREAD_START,
                    to_value(&args::thread_start(&launch.open, &config)),
                ),
            }
        }
    };
    let opened = shared
        .call(method, params, Some(THREAD_TIMEOUT))
        .await
        .map_err(|error| error.to_string())?;
    if let Some(lockdown) = shared.bot_lockdown.as_ref() {
        verify_reported_tools(&reported_tool_names(&opened), lockdown)?;
    }
    // A version that doesn't know the rules, or a setting that counts before them, would open
    // folders that are closed to the agent.
    if let Some(wanted) = args::profile_name(&shared.thread_config) {
        if opened["activePermissionProfile"]["id"].as_str() != Some(wanted) {
            return Err(
                "Codex started without Misty's rules for folders, so Misty stopped it. Update \
                 Codex and try again."
                    .into(),
            );
        }
    }
    let thread = opened["thread"]["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .or(native)
        .ok_or_else(|| "Codex opened no thread.".to_owned())?;
    let pending_rollback = lock(&shared.launch).pending_rollback_before_turn.take();
    if let Some(before_turn_id) = pending_rollback {
        shared
            .call(
                wire::client_request::THREAD_REVERT,
                to_value(&wire::ThreadRevertParams {
                    before_turn_id,
                    thread_id: thread.clone(),
                }),
                Some(CALL_TIMEOUT),
            )
            .await
            .map_err(|error| error.to_string())?;
    }
    let outputs = shared.state(|state| {
        state.opened(
            &thread,
            opened["model"].as_str().map(str::to_owned),
            opened["reasoningEffort"].as_str().map(str::to_owned),
        )
    });
    shared.emit(outputs);
    read_limits(shared);
    Ok(())
}

/// Codex tells its limits only when they change. This way the first turn that hits one knows when it ends.
fn read_limits(shared: &Arc<Shared>) {
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        let answer = shared
            .call(
                wire::client_request::ACCOUNT_RATE_LIMITS_READ,
                Value::Null,
                Some(LIMITS_TIMEOUT),
            )
            .await;
        if let Ok(answer) = answer {
            shared.state(|state| state.limits_read(&answer));
        }
    });
}

pub(super) async fn shut(shared: &Arc<Shared>) {
    let proc = {
        let mut proc = shared.proc.lock().await;
        shared.lines.close();
        proc.take()
    };
    if let Some(proc) = proc {
        let reader = proc.reader;
        tokio::pin!(reader);
        if tokio::time::timeout(CLOSE_TIMEOUT, &mut reader)
            .await
            .is_err()
        {
            proc.control.kill().await;
            let _ = reader.await;
        }
    }
}

pub(super) async fn send_turn(
    shared: &Arc<Shared>,
    text: &str,
    attachments: &[Attachment],
    plan: Option<bool>,
) -> Result<(), String> {
    let thread = shared
        .state(|state| state.native_thread().map(str::to_owned))
        .ok_or_else(|| "Codex opened no thread.".to_owned())?;
    if let Some((method, params)) = args::native_call(text, &thread, !attachments.is_empty()) {
        return shared
            .call(method, params, Some(CALL_TIMEOUT))
            .await
            .map(|_| ())
            .map_err(|error| error.to_string());
    }
    let skills = shared
        .skills
        .as_ref()
        .map(|skills| skills(text))
        .unwrap_or_default();
    let input = args::user_input(text, attachments, &skills);
    start_native(shared, &thread, input, plan).await
}

/// Codex keeps what it did in a turn that failed. It goes on from there when it is asked with nothing new.
pub(super) async fn ask_again(shared: &Arc<Shared>, plan: bool) -> Result<(), String> {
    let thread = shared
        .state(|state| state.native_thread().map(str::to_owned))
        .ok_or_else(|| "Codex opened no thread.".to_owned())?;
    let usual = args::native_mode(&lock(&shared.launch).open.policy).plan;
    let plan = (plan != usual).then_some(plan);
    start_native(shared, &thread, Vec::new(), plan).await
}

async fn start_native(
    shared: &Arc<Shared>,
    thread: &str,
    input: Vec<wire::UserInput>,
    plan: Option<bool>,
) -> Result<(), String> {
    let served = shared.state(|state| state.model().map(str::to_owned));
    let params = {
        let launch = lock(&shared.launch);
        args::turn_start(args::TurnParts {
            thread,
            input,
            policy: &launch.open.policy,
            selection: &launch.open.selection,
            served_model: served.as_deref(),
            plan,
        })?
    };
    let started = shared
        .call(
            wire::client_request::TURN_START,
            to_value(&params),
            Some(CALL_TIMEOUT),
        )
        .await
        .map_err(|error| error.to_string())?;
    if let Some(turn) = typed::<wire::TurnStartResponse>(&started)
        .map(|response| response.turn.id)
        .or_else(|| started["turn"]["id"].as_str().map(str::to_owned))
    {
        let output = shared.state(|state| state.turn_started(&turn));
        shared.emit(output.into_iter().collect());
    }
    Ok(())
}

pub(super) fn snapshot_of(thread: &str, response: &Value) -> Snapshot {
    let native_turns = response["thread"]["turns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|turn| turn["id"].as_str())
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    Snapshot {
        native: Some(NativeSession {
            session_id: thread.to_owned(),
            last_turn: native_turns.last().cloned(),
            last_message: None,
            fork: false,
        }),
        native_turns,
        items: Vec::new(),
    }
}
