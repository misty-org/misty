use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde_json::Value;

use crate::engine::adapter::{NativeSession, Snapshot};
use crate::engine::bot_lockdown::verify_reported_tools;
use crate::engine::items::Attachment;

use super::args;
use super::protocol as wire;
use super::{
    lock, read_output, to_value, typed, Proc, Shared, CALL_TIMEOUT, CLOSE_TIMEOUT,
    HANDSHAKE_TIMEOUT, THREAD_TIMEOUT,
};

pub(super) async fn ensure_process(shared: &Arc<Shared>) -> Result<(), String> {
    let mut proc = shared.proc.lock().await;
    let relaunch = lock(&shared.launch).relaunch;
    if proc.is_some() && !relaunch {
        return Ok(());
    }
    if let Some(old) = proc.take() {
        drop(old.stdin);
        if tokio::time::timeout(CLOSE_TIMEOUT, old.control.wait())
            .await
            .is_err()
        {
            old.control.kill().await;
        }
    }
    let spec = {
        let mut launch = lock(&shared.launch);
        launch.relaunch = false;
        args::command_with_lockdown(&launch.open, shared.bot_lockdown.as_ref())
    };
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
    *proc = Some(Proc {
        stdin: Some(spawned.stdin),
        control: spawned.control,
        generation,
        reader,
    });
    drop(proc);
    if let Err(error) = handshake(shared).await {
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

pub(super) async fn handshake(shared: &Arc<Shared>) -> Result<(), String> {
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
    let native = shared.state(|state| state.native_thread().map(str::to_owned));
    let (method, params, sandbox) = {
        let mut launch = lock(&shared.launch);
        let sandbox = args::native_mode(&launch.open.policy).sandbox;
        if let Some(fork) = launch.pending_fork.take() {
            (
                wire::client_request::THREAD_FORK,
                to_value(&args::thread_fork(
                    &launch.open,
                    &shared.thread_config,
                    &fork.session_id,
                    fork.last_turn,
                    None,
                )),
                sandbox,
            )
        } else {
            match native.as_deref() {
                Some(thread) => (
                    wire::client_request::THREAD_RESUME,
                    to_value(&args::thread_resume(
                        &launch.open,
                        &shared.thread_config,
                        thread,
                    )),
                    sandbox,
                ),
                None => (
                    wire::client_request::THREAD_START,
                    to_value(&args::thread_start(&launch.open, &shared.thread_config)),
                    sandbox,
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
    lock(&shared.launch).opened_sandbox = Some(sandbox);
    let outputs = shared.state(|state| {
        state.opened(
            &thread,
            opened["model"].as_str().map(str::to_owned),
            opened["reasoningEffort"].as_str().map(str::to_owned),
        )
    });
    shared.emit(outputs);
    Ok(())
}

pub(super) async fn shut(shared: &Arc<Shared>) {
    let proc = shared.proc.lock().await.take();
    if let Some(proc) = proc {
        drop(proc.stdin);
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
    let (thread, served) = shared.state(|state| {
        (
            state.native_thread().map(str::to_owned),
            state.model().map(str::to_owned),
        )
    });
    let thread = thread.ok_or_else(|| "Codex opened no thread.".to_owned())?;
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
    let params = {
        let launch = lock(&shared.launch);
        args::turn_start(args::TurnParts {
            thread: &thread,
            input: args::user_input(text, attachments, &skills),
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
