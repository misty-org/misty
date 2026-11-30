// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/grok_acp.rs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{json, Map, Value};
use tokio::process::Command;

use super::acp_session::{
    initialize_params, jsonrpc_id_key, jsonrpc_result_response, session_update_from_notification,
    spawn_piped_acp, teardown, AcpLine, AcpProcess, AcpUpdate, KILL_POLL, PROMPT_TIMEOUT,
    RPC_HANDSHAKE_TIMEOUT, SESSION_NEW_TIMEOUT, SESSION_RESUME_TIMEOUT,
};
use super::{BuiltCommand, EngineEvent, SendRequest, TurnCore, TurnState, VirtualRunGuard};

const ASK_METHOD: &str = "_x.ai/ask_user_question";
const ACCEPTED_OUTCOME: &str = "accepted";
const DISMISS_OUTCOME: &str = "cancelled";

#[derive(Default)]
struct TurnView {
    last_usage: Option<Value>,
    tool_names: HashMap<String, String>,
    subagents: Option<super::agy::Subagents>,
    session: Option<String>,
    helpers: HashMap<String, bool>,
    waiting_helpers: Vec<String>,
    child_sessions: HashMap<String, String>,
}

fn spawns_helper(name: &str) -> bool {
    let name = name.to_ascii_lowercase().replace([' ', '-'], "_");
    name.contains("spawn_subagent") || name.contains("invoke_subagent")
}

impl TurnView {
    fn child_scope(&mut self, params: &Value) -> Option<String> {
        let session = params.get("sessionId").and_then(Value::as_str)?;
        if self.session.as_deref().is_none_or(|main| main == session) {
            return None;
        }
        if let Some(helper) = self.child_sessions.get(session) {
            return Some(helper.clone());
        }
        let helper = if self.waiting_helpers.is_empty() {
            None
        } else {
            Some(self.waiting_helpers.remove(0))
        }?;
        self.child_sessions
            .insert(session.to_string(), helper.clone());
        Some(helper)
    }
}

fn follow_subagents(
    core: &TurnCore,
    state: &mut TurnState,
    view: &mut TurnView,
    now: bool,
) -> bool {
    let events = view
        .subagents
        .as_mut()
        .map(|subagents| subagents.follow(now))
        .unwrap_or_default();
    let moved = !events.is_empty();
    for event in events {
        core.dispatch_event(state, event);
    }
    moved
}

pub(super) async fn run_acp_turn(
    core: TurnCore,
    mut req: SendRequest,
    built: BuiltCommand,
    killed: Arc<AtomicBool>,
    virtual_pid: u32,
) {
    let BuiltCommand {
        mut command,
        cleanup_files,
        ..
    } = built;
    if core.engine_id == "kimi" {
        req.model = super::kimi_acp::selected_model(req.model.as_deref(), &command);
    }
    let mut state = TurnState::new(req.session_id.clone());
    let mut view = TurnView::default();
    let preassigned_session_id = req.session_id.clone();
    let _registry_guard =
        VirtualRunGuard::new(Arc::clone(&core.registry), core.run_id.clone(), virtual_pid);
    let mut cleanup_files = cleanup_files;
    let result = turn_inner(
        &core,
        &mut state,
        &mut view,
        &req,
        &mut command,
        &killed,
        &mut cleanup_files,
    )
    .await;
    let parked_keys = [
        state.native_session_id.clone(),
        Some(core.run_id.clone()),
        preassigned_session_id.clone(),
    ];
    settle_parked(&core, &mut state, parked_keys);
    if let Err(error) = result {
        if !killed.load(Ordering::SeqCst) {
            core.dispatch_event(&mut state, EngineEvent::Error(error));
        }
    }
    if !state.saw_done && !state.saw_error {
        let usage = if killed.load(Ordering::SeqCst) {
            None
        } else {
            view.last_usage.clone()
        };
        let session_id = state.native_session_id.clone();
        core.dispatch_event(&mut state, EngineEvent::Done { session_id, usage });
    }
    core.registry.remove_if_pid(&core.run_id, virtual_pid);
    if let Some(session_id) = state.native_session_id.clone() {
        core.registry.remove_if_pid(&session_id, virtual_pid);
    }
    if let Some(session_id) = preassigned_session_id {
        core.registry.remove_if_pid(&session_id, virtual_pid);
    }
    core.sink.flush();
    super::cleanup_staged_files(&cleanup_files);
}

fn settle_parked(core: &TurnCore, state: &mut TurnState, keys: [Option<String>; 3]) {
    for key in keys.into_iter().flatten() {
        for request_id in core.registry.take_questions(&key) {
            core.dispatch_event(state, EngineEvent::QuestionSettled { request_id });
        }
        super::reader::expire_parked_plans(core, state, &key);
    }
}

async fn turn_inner(
    core: &TurnCore,
    state: &mut TurnState,
    view: &mut TurnView,
    req: &SendRequest,
    command: &mut Command,
    killed: &Arc<AtomicBool>,
    cleanup_files: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let fingerprint = super::warm::claim(&core.run_id);
    let mut warm = match super::warm::take_acp(core, req, fingerprint) {
        Some(warm) => warm,
        None => {
            let mut spawned = spawn_piped_acp(command, &core.engine_id, &req.workspace)?;
            spawned.acp.reports_as = Some(core.engine_id.clone());
            core.registry
                .set_stdin(&core.run_id, Arc::clone(&spawned.acp.stdin));
            let (session_id, effort) = match handshake(&mut spawned.acp, core, req, killed).await {
                Ok(opened) => opened,
                Err(error) => {
                    teardown(&mut spawned.child).await;
                    return Err(terminal_message(error, &spawned.stderr_buf));
                }
            };
            super::warm::Warm {
                item: super::warm::WarmAcp {
                    spawned,
                    session_id,
                    effort,
                    known: Default::default(),
                },
                token: None,
                cleanup: std::mem::take(cleanup_files),
            }
        }
    };
    let session_id = warm.item.session_id.clone();
    let effort = warm.item.effort.clone();
    let result = prompt(
        &mut warm.item.spawned.acp,
        core,
        state,
        view,
        req,
        killed,
        &session_id,
        effort,
    )
    .await
    .map_err(|error| terminal_message(error, &warm.item.spawned.stderr_buf));
    let clean = result.is_ok() && !killed.load(Ordering::SeqCst);
    super::warm::park_acp(core, req, fingerprint, clean, warm);
    result
}

async fn handshake(
    acp: &mut AcpProcess,
    core: &TurnCore,
    req: &SendRequest,
    killed: &AtomicBool,
) -> Result<(String, Option<String>), String> {
    let agent = acp
        .routed(
            "initialize",
            match core.engine_id.as_str() {
                "kimi" => super::kimi_acp::initialization(),
                "agy" => super::agy::initialization(),
                _ => initialize_params(),
            },
            RPC_HANDSHAKE_TIMEOUT,
            killed,
            None,
            &mut |_| None,
        )
        .await?;
    let agent = match core.engine_id.as_str() {
        "agy" => super::agy::mcp_capable(&agent),
        _ => agent,
    };
    let servers = crate::engines::gate::acp_mcp_servers(req, &agent);
    let (session_id, effort) = match core.engine_id.as_str() {
        "kimi" => super::kimi_acp::attach_session(acp, req, servers, killed).await?,
        "agy" => super::agy::attach_session(acp, req, servers, killed).await?,
        _ => (attach_session(acp, req, servers, killed).await?, None),
    };
    if let Some(model) = req.model.as_deref().filter(|_| core.engine_id == "hermes") {
        super::hermes::set_model(acp, &session_id, model, killed).await?;
    }
    if core.engine_id == "hermes" {
        super::hermes::set_mode(acp, &session_id, req.permission.as_deref(), killed).await?;
    }
    Ok((session_id, effort))
}

#[allow(clippy::too_many_arguments)]
async fn prompt(
    acp: &mut AcpProcess,
    core: &TurnCore,
    state: &mut TurnState,
    view: &mut TurnView,
    req: &SendRequest,
    killed: &AtomicBool,
    session_id: &str,
    effort: Option<String>,
) -> Result<(), String> {
    let gate = crate::engines::gate::AcpGate::of(core, req);
    if let Some(effort) = effort {
        core.dispatch_event(state, EngineEvent::Effort(effort));
    }
    core.dispatch_event(state, EngineEvent::SessionId(session_id.to_string()));
    view.session = Some(session_id.to_string());
    if core.engine_id == "agy" {
        view.subagents = Some(super::agy::Subagents::of(session_id));
    }
    let expanded = (core.engine_id == "gemini")
        .then(|| super::gemini::expand_custom_command(&req.prompt, &req.workspace))
        .flatten();
    let blocks = prompt_blocks(
        expanded.as_deref().unwrap_or(&req.prompt),
        &req.images,
        &req.workspace,
    )?;
    if core.engine_id == "grok" {
        super::grok_plan::sync_plan_mode(
            acp,
            session_id,
            super::grok_plan::planning(req.permission.as_deref()),
        )
        .await?;
    }
    let workspace = req.workspace.clone();
    let result = {
        let mut router = |line: &AcpLine| route(core, state, view, &gate, &workspace, line);
        let mut prompt = json!({ "sessionId": session_id, "prompt": blocks });
        if let Some(mode) =
            super::grok::prompt_mode(req.permission.as_deref()).filter(|_| core.engine_id == "grok")
        {
            prompt["_meta"] = json!({ "mode": mode });
        }
        acp.routed(
            "session/prompt",
            prompt,
            PROMPT_TIMEOUT,
            killed,
            Some(session_id),
            &mut router,
        )
        .await?
    };
    follow_on(acp, core, state, view, &gate, &workspace, killed).await;
    if let Some(usage) = prompt_usage(&result) {
        view.last_usage = Some(usage.clone());
        core.dispatch_event(state, EngineEvent::Usage(usage));
    }
    Ok(())
}

fn route(
    core: &TurnCore,
    state: &mut TurnState,
    view: &mut TurnView,
    gate: &crate::engines::gate::AcpGate,
    workspace: &Path,
    line: &AcpLine,
) -> Option<Value> {
    follow_subagents(core, state, view, false);
    match line {
        AcpLine::Notification { method, params } if method == "session/update" => {
            let followed = view
                .subagents
                .as_mut()
                .and_then(|subagents| subagents.update(params));
            let params = followed.as_ref().unwrap_or(params);
            if let Some(usage) = usage_update(params) {
                view.last_usage = Some(usage.clone());
                core.dispatch_event(state, EngineEvent::Usage(usage));
            }
            if core.engine_id == "agy" {
                super::agy::report_session_state(core, state, params);
            } else if let Some(helper) = view.child_scope(params) {
                handle_child_update(core, state, view, &helper, params);
                return None;
            } else {
                super::acp_session::report_session_state(core, state, params);
            }
            handle_session_update(core, state, view, params);
            None
        }
        AcpLine::AgentRequest { id, method, params }
            if core.engine_id == "kimi" && method == "elicitation/create" =>
        {
            super::kimi_acp::park_question(core, state, id, params)
        }
        AcpLine::AgentRequest { id, method, params }
            if core.engine_id == "agy" && method == "elicitation/create" =>
        {
            super::agy::park_question(core, state, id, params)
        }
        AcpLine::AgentRequest { id, method, params }
            if core.engine_id == "grok" && super::grok_plan::is_exit_request(method) =>
        {
            core.dispatch_event(state, super::grok_plan::plan_request(id, params));
            None
        }
        AcpLine::AgentRequest { id, method, params } if method == ASK_METHOD => {
            park_question(core, state, id, params)
        }
        AcpLine::AgentRequest { id, method, params } => {
            crate::engines::gate::acp_agent_request(Some(gate), workspace, id, method, params)
        }
        _ => None,
    }
}

async fn follow_on(
    acp: &mut AcpProcess,
    core: &TurnCore,
    state: &mut TurnState,
    view: &mut TurnView,
    gate: &crate::engines::gate::AcpGate,
    workspace: &Path,
    killed: &AtomicBool,
) {
    let mut heard = Instant::now();
    loop {
        if follow_subagents(core, state, view, false) {
            heard = Instant::now();
        }
        let Some(subagents) = view.subagents.as_ref().filter(|s| s.started_any()) else {
            return;
        };
        if killed.load(Ordering::SeqCst) || heard.elapsed() >= subagents.quiet_after() {
            return;
        }
        let mut router = |line: &AcpLine| route(core, state, view, gate, workspace, line);
        match acp.listen(KILL_POLL, &mut router).await {
            Ok(true) => heard = Instant::now(),
            Ok(false) => {}
            Err(_) => return,
        }
    }
}

fn usage_update(params: &Value) -> Option<Value> {
    let update = &params["update"];
    if update["sessionUpdate"] != "usage_update" {
        return None;
    }
    let used = update["used"].as_u64()?;
    let mut usage = json!({ "input_tokens": used });
    if used > 0 {
        usage["used"] = json!(used);
    }
    if let Some(size) = update["size"].as_u64() {
        usage["model_context_window"] = json!(size);
    }
    Some(usage)
}

async fn attach_session(
    acp: &mut AcpProcess,
    req: &SendRequest,
    servers: Value,
    killed: &AtomicBool,
) -> Result<String, String> {
    let cwd = req.workspace.to_string_lossy().to_string();
    let mut loaded = None;
    if let Some(session_id) = req.session_id.as_deref() {
        let load = acp
            .routed(
                "session/load",
                json!({ "cwd": cwd, "mcpServers": servers.clone(), "sessionId": session_id }),
                SESSION_RESUME_TIMEOUT,
                killed,
                None,
                &mut |_| None,
            )
            .await;
        match load {
            Ok(result) => loaded = Some(result),
            Err(error) => {
                if killed.load(Ordering::SeqCst) {
                    return Err(error);
                }
            }
        }
    }
    let session_result = match loaded {
        Some(result) => result,
        None => {
            acp.routed(
                "session/new",
                json!({ "cwd": cwd, "mcpServers": servers }),
                SESSION_NEW_TIMEOUT,
                killed,
                None,
                &mut |_| None,
            )
            .await?
        }
    };
    extract_session_id(&session_result)
        .or_else(|| req.session_id.clone())
        .ok_or_else(|| "the ACP session handshake returned no sessionId".to_string())
}

fn extract_session_id(value: &Value) -> Option<String> {
    value
        .get("sessionId")
        .or_else(|| value.get("session_id"))
        .or_else(|| value.get("id"))
        .or_else(|| value.get("_meta").and_then(|meta| meta.get("sessionId")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn prompt_blocks(text: &str, images: &[String], workspace: &Path) -> Result<Vec<Value>, String> {
    let mut blocks = vec![json!({ "type": "text", "text": text })];
    for raw in images {
        let (mime, base64) = super::images::load_image(raw, workspace)?;
        blocks.push(json!({
            "type": "image",
            "data": base64,
            "mimeType": mime,
        }));
    }
    Ok(blocks)
}

fn handle_child_update(
    core: &TurnCore,
    state: &mut TurnState,
    view: &mut TurnView,
    helper: &str,
    params: &Value,
) {
    let update = session_update_from_notification(params);
    if !matches!(
        update,
        AcpUpdate::ToolStarted { .. } | AcpUpdate::ToolCompleted { .. }
    ) {
        return;
    }
    core.dispatch_event(
        state,
        EngineEvent::Scope {
            parent: Some(helper.to_string()),
        },
    );
    apply_update(core, state, view, update, false);
    core.dispatch_event(state, EngineEvent::Scope { parent: None });
}

fn handle_session_update(
    core: &TurnCore,
    state: &mut TurnState,
    view: &mut TurnView,
    params: &Value,
) {
    let update = session_update_from_notification(params);
    apply_update(core, state, view, update, true);
}

fn apply_update(
    core: &TurnCore,
    state: &mut TurnState,
    view: &mut TurnView,
    update: AcpUpdate,
    main: bool,
) {
    match update {
        AcpUpdate::AgentMessageChunk { text } => {
            core.dispatch_event(state, EngineEvent::Delta(text));
        }
        AcpUpdate::AgentThoughtChunk { text } => {
            core.dispatch_event(state, EngineEvent::Thinking(text));
        }
        AcpUpdate::ToolStarted {
            tool_id,
            tool_name,
            input,
        } => {
            let spawn = main
                && (spawns_helper(&tool_name)
                    || view
                        .subagents
                        .as_ref()
                        .is_some_and(|subagents| subagents.is_row(&tool_id)))
                && !view.helpers.contains_key(&tool_id);
            let id = (view.subagents.is_some() || spawn || !main).then_some(tool_id.as_str());
            let event = super::tool_call_message_with_id(tool_name.clone(), input.as_ref(), id);
            core.dispatch_event(state, event);
            if spawn {
                let background = core.engine_id == "agy"
                    || input
                        .as_ref()
                        .and_then(|input| input.get("run_in_background"))
                        .and_then(Value::as_bool)
                        != Some(false);
                view.helpers.insert(tool_id.clone(), background);
                view.waiting_helpers.push(tool_id.clone());
                let title = input.as_ref().and_then(super::events::helper_title);
                core.dispatch_event(
                    state,
                    super::events::HelperEvent::started(
                        tool_id.clone(),
                        super::events::HelperKind::Agent,
                        title,
                    ),
                );
            }
            view.tool_names.insert(tool_id, tool_name);
        }
        AcpUpdate::ToolCompleted {
            tool_id,
            tool_name,
            output,
            error,
        } => {
            let name = tool_name
                .or_else(|| view.tool_names.get(&tool_id).cloned())
                .unwrap_or_else(|| "tool".to_string());
            let result = match (output, error) {
                (Some(output), _) => output,
                (None, Some(error)) => json!({ "text": error, "isError": true }),
                (None, None) => Value::Null,
            };
            let helper = main.then(|| view.helpers.get(&tool_id).copied()).flatten();
            let id =
                (view.subagents.is_some() || helper.is_some() || !main).then_some(tool_id.as_str());
            core.dispatch_event(
                state,
                super::tool_result_patch_with_id(name, Some(&result), id),
            );
            if let Some(background) = helper {
                use super::events::{HelperEvent, HelperKind, HelperState};
                let failed = super::events::result_failed(&result);
                let event = if failed {
                    HelperEvent::ended(
                        tool_id,
                        HelperKind::Agent,
                        HelperState::Failed,
                        Some(super::events::result_text(&result)),
                    )
                } else if background {
                    HelperEvent::updated(tool_id, HelperKind::Agent, HelperState::Working, None)
                } else {
                    HelperEvent::ended(
                        tool_id,
                        HelperKind::Agent,
                        HelperState::Done,
                        Some(super::events::result_text(&result)),
                    )
                };
                core.dispatch_event(state, event);
            }
        }
        AcpUpdate::Plan { items } => {
            if main {
                core.dispatch_event(state, super::acp_session::plan_event(items));
            }
        }
        AcpUpdate::Ignore => {}
    }
}

fn park_question(
    core: &TurnCore,
    state: &mut TurnState,
    rpc_id: &Value,
    params: &Value,
) -> Option<Value> {
    let questions = normalize_questions(params);
    if questions.is_empty() {
        return Some(jsonrpc_result_response(
            rpc_id,
            json!({ "outcome": DISMISS_OUTCOME }),
        ));
    }
    let request_id = jsonrpc_id_key(rpc_id).unwrap_or_else(|| rpc_id.to_string());
    core.dispatch_event(
        state,
        EngineEvent::Question {
            request_id,
            tool_use_id: params
                .get("toolCallId")
                .and_then(Value::as_str)
                .map(str::to_string),
            input: json!({
                "questions": questions,
                "acp": { "rpcId": rpc_id },
            }),
        },
    );
    None
}

pub(super) fn answer_frame(parked: &Value, answers: Option<&Value>) -> Result<Value, String> {
    let id = parked
        .get("rpcId")
        .filter(|id| !id.is_null())
        .ok_or_else(|| "the question's answer context is missing the request id".to_string())?;
    if let Some(fields) = parked.get("agyForm") {
        return super::agy::answer_frame(id, fields, answers);
    }
    Ok(jsonrpc_result_response(id, answer_outcome(answers)?))
}

fn answer_outcome(answers: Option<&Value>) -> Result<Value, String> {
    let Some(answers) = answers else {
        return Ok(json!({ "outcome": DISMISS_OUTCOME }));
    };
    let map = answers
        .as_object()
        .ok_or_else(|| "the answers must be an object keyed by the question text".to_string())?;
    for (question, choice) in map {
        let is_label = matches!(choice, Value::String(_));
        let is_labels =
            matches!(choice, Value::Array(labels) if labels.iter().all(Value::is_string));
        if !is_label && !is_labels {
            return Err(format!(
                "the answer for question `{question}` must be a label or an array of labels"
            ));
        }
    }
    Ok(json!({ "outcome": ACCEPTED_OUTCOME, "answers": Value::Object(map.clone()) }))
}

fn normalize_questions(params: &Value) -> Vec<Value> {
    params
        .get("questions")
        .and_then(Value::as_array)
        .map(|questions| {
            questions
                .iter()
                .enumerate()
                .map(|(index, question)| {
                    let header = question
                        .get("header")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|header| !header.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("Q{}", index + 1));
                    json!({
                        "question": question
                            .get("question")
                            .and_then(Value::as_str)
                            .unwrap_or_default(),
                        "header": header,
                        "multiSelect": question
                            .get("multiSelect")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        "options": question
                            .get("options")
                            .filter(|options| options.is_array())
                            .cloned()
                            .unwrap_or_else(|| json!([])),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn prompt_usage(result: &Value) -> Option<Value> {
    if let Some(usage) = turn_usage(result) {
        return Some(usage);
    }
    let meta = result.get("_meta").filter(|meta| meta.is_object())?;
    let input = meta.get("inputTokens").and_then(Value::as_u64);
    let output = meta.get("outputTokens").and_then(Value::as_u64);
    let total = match meta.get("totalTokens").and_then(Value::as_u64) {
        Some(total) => total,
        None => input? + output?,
    };
    let mut usage = Map::new();
    usage.insert("totalTokens".to_string(), json!(total));
    if let Some(input) = input {
        usage.insert("inputTokens".to_string(), json!(input));
    }
    if let Some(output) = output {
        usage.insert("outputTokens".to_string(), json!(output));
    }
    if let Some(cached) = meta.get("cachedReadTokens").and_then(Value::as_u64) {
        usage.insert("cacheRead".to_string(), json!(cached));
    }
    Some(Value::Object(usage))
}

fn turn_usage(result: &Value) -> Option<Value> {
    let usage = result.get("usage").filter(|usage| usage.is_object())?;
    let number = |name: &str| usage.get(name).and_then(Value::as_u64);
    let cached = number("cachedReadTokens");
    let mut out = Map::new();
    if let Some(input) = number("inputTokens") {
        out.insert(
            "inputTokens".to_string(),
            json!(input.saturating_sub(cached.unwrap_or(0))),
        );
    }
    if let Some(cached) = cached {
        out.insert("cacheRead".to_string(), json!(cached));
    }
    if let Some(output) = number("outputTokens") {
        out.insert("outputTokens".to_string(), json!(output));
    }
    if let Some(thought) = number("thoughtTokens") {
        out.insert("thoughtTokens".to_string(), json!(thought));
    }
    (!out.is_empty()).then_some(Value::Object(out))
}

fn terminal_message(raw: String, stderr_buf: &Arc<Mutex<String>>) -> String {
    let bare = raw
        .strip_prefix("rpc:")
        .and_then(|rest| rest.split_once(':'))
        .map(|(_, message)| message.trim())
        .filter(|message| !message.is_empty());
    if let Some(message) = bare {
        return message.to_string();
    }
    let stderr_tail = stderr_buf
        .lock()
        .map(|tail| tail.trim().to_string())
        .unwrap_or_default();
    if !stderr_tail.is_empty() {
        return stderr_tail;
    }
    raw
}

#[cfg(test)]
#[path = "acp_turn_tests.rs"]
mod tests;
