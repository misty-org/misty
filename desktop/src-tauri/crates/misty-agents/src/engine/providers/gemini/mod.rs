// Misty keeps this local adapter supervised and never writes GEMINI.md.
use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::engine::capabilities::Capabilities;
use crate::engine::capabilities::ACP;
use crate::engine::engine::EngineKind;
use crate::engine::harness::{AdapterError, OpenSession, RuntimePolicy, Selection, TurnInput};
use crate::engine::harness::{SteerError, SteerInput, Trust};
use crate::engine::items::Attachment;
use crate::engine::modes::MistyMode;
use crate::engine::modes::NativeMode;
use crate::engine::providers::acp::agent::{initialize_params, Agent, Chosen, Opened};
use crate::engine::providers::acp::prompt_blocks;
use crate::engine::providers::acp::{
    choices_of, lock, rpc, Shared, CALL_TIMEOUT, SESSION_LOAD_TIMEOUT, SESSION_NEW_TIMEOUT,
};
use crate::engine::transport::CommandSpec;
use futures_util::future::BoxFuture;
use misty_core::clock::now_ms;

const SIGN_IN: &str = "Sign in to Gemini CLI on this computer, then try again.";
const RATE_LIMIT: &str = "Gemini CLI reached its rate limit. Try again later.";
const SESSION: &str = "Gemini CLI could not resume this exact session.";
const MODE: &str = "Gemini CLI requires supervised mode.";
const MODEL: &str = "Choose the default model or a model listed by this Gemini CLI session.";

fn refused(message: &str) -> AdapterError {
    AdapterError::TurnStart {
        refused_before_prompt: true,
        message: message.to_owned(),
    }
}

fn check_mode(policy: &RuntimePolicy) -> Result<(), AdapterError> {
    if policy.mode() != MistyMode::Supervised {
        return Err(refused(MODE));
    }
    Ok(())
}

fn check_selection(selection: &Selection) -> Result<(), AdapterError> {
    if selection.effort.is_some() || selection.service_tier.is_some() {
        return Err(refused(
            "Gemini CLI does not accept effort or service tier overrides here.",
        ));
    }
    if let Some(id) = selection.model.as_deref() {
        if !id.starts_with(|c: char| c.is_ascii_alphanumeric())
            || id.len() > 200
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_:./".contains(&c))
        {
            return Err(refused(MODEL));
        }
    }
    Ok(())
}

// Gemini also accepts "latest" and numeric history positions. Never let a saved
// selector pick a different conversation after an account or workspace change.
fn session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && !id.eq_ignore_ascii_case("latest")
        && !id.bytes().all(|b| b.is_ascii_digit())
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

fn validate(open: &OpenSession) -> Result<(), AdapterError> {
    check_mode(&open.policy)?;
    check_selection(&open.selection)?;
    if !open.args.is_empty() {
        return Err(refused(
            "Gemini CLI does not accept extra launch arguments here.",
        ));
    }
    if open
        .resume
        .as_ref()
        .is_some_and(|r| !session_id(&r.session_id) || r.fork)
    {
        return Err(refused(SESSION));
    }
    Ok(())
}

fn command(open: &OpenSession) -> CommandSpec {
    let mut spec = EngineKind::GEMINI.command_spec(open.folder.clone(), &[]);
    spec.program = open.binary.clone();
    spec.env = open.env.clone();
    spec.env
        .retain(|(key, _)| !key.to_string_lossy().eq_ignore_ascii_case("NO_BROWSER"));
    spec.env.push(("NO_BROWSER".into(), "true".into()));
    spec
}

// When signed out, the CLI can write a manual OAuth URL and wait for a code
// on the ACP input stream. Never open it, forward it, or send any ACP frames as a code.
fn sign_in_required(line: &str) -> bool {
    line.starts_with("https://accounts.google.com/o/oauth2/v2/auth?")
}

fn refuse_sign_in(shared: &Shared, generation: u64) {
    if shared.generation.load(Ordering::SeqCst) != generation {
        return;
    }
    for (_, waiter) in lock(&shared.waiters).drain() {
        let _ = waiter.send(Err(rpc::RpcError::new(401, SIGN_IN)));
    }
    if lock(&shared.prompt).take().is_some() {
        shared.cancel_steer_pause();
        let result = Err(rpc::RpcError::new(401, SIGN_IN));
        shared.emit(shared.state(|state| state.prompt_ended(result, now_ms())));
    }
}

// Avoid retaining provider error payloads, sign-in URLs or server headers in
// the observer, the turn ledger or a message shown to the person.
fn sanitize_response(frame: &mut Value) {
    if let Some(error) = frame.get_mut("error") {
        let code = error["code"].as_i64().unwrap_or(rpc::INTERNAL_ERROR);
        let message = match code {
            401 => SIGN_IN,
            429 => RATE_LIMIT,
            _ => "Gemini CLI rejected the request.",
        };
        *error = json!({ "code": code, "message": message });
    }
}

fn can_load(agent: &Value) -> bool {
    agent["agentCapabilities"]["loadSession"] == true
}

fn restrict(caps: &mut Capabilities, agent: &Value) {
    caps.turns.supports_native_resume = can_load(agent);
    caps.sessions.supports_runtime_mode_switch_in_session = false;
    caps.sessions.supports_model_switch_in_session = false;
    caps.threads.can_fork_thread = false;
    caps.tools.supports_mcp_tools = agent["agentCapabilities"]["mcpCapabilities"]["http"] == true;
}

async fn attach(
    shared: &Arc<Shared>,
    open: &OpenSession,
    agent: &Value,
    servers: Value,
    known: Option<String>,
) -> Result<(String, Value, bool), AdapterError> {
    if open.mcp.get("misty").is_some()
        && !servers
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["name"] == "misty"))
    {
        return Err(refused(
            "This Gemini CLI cannot connect to Misty's scoped MCP server.",
        ));
    }
    let mut params = json!({ "cwd": open.folder, "mcpServers": servers });
    let (id, result, loaded) = if let Some(id) = known {
        if !can_load(agent) || !session_id(&id) {
            return Err(refused(SESSION));
        }
        params["sessionId"] = json!(id);
        // The CLI replays old turns before session/load returns. Do not append
        // them to the new turn. A failed resume never falls back to session/new.
        shared.state(|state| state.set_loading(true));
        let loaded = shared
            .call("session/load", params, SESSION_LOAD_TIMEOUT)
            .await;
        shared.state(|state| state.set_loading(false));
        (id, loaded?, true)
    } else {
        let result = shared
            .call("session/new", params, SESSION_NEW_TIMEOUT)
            .await?;
        let id = result["sessionId"]
            .as_str()
            .filter(|s| session_id(s))
            .ok_or_else(|| refused("Gemini CLI returned an invalid session ID."))?;
        (id.to_owned(), result, false)
    };
    if !result.is_object()
        || result
            .get("sessionId")
            .is_some_and(|value| value.as_str() != Some(id.as_str()))
    {
        return Err(refused(SESSION));
    }
    Ok((id, result, loaded))
}

fn valid_request(shared: &Shared, method: &str, params: &Value) -> bool {
    // A loaded transcript cannot authorize a live file operation.
    let Some(id) = params["sessionId"].as_str() else {
        return false;
    };
    if lock(&shared.prompt).is_none() || !shared.state(|state| state.native_session() == Some(id)) {
        return false;
    }
    if method != "session/request_permission" {
        return true;
    }
    let mut ids = std::collections::HashSet::new();
    params["toolCall"].is_object()
        && params["toolCall"]["kind"] != "switch_mode"
        && params["options"].as_array().is_some_and(|options| {
            !options.is_empty()
                && options.iter().all(|option| {
                    option["optionId"]
                        .as_str()
                        .is_some_and(|id| !id.trim().is_empty() && ids.insert(id))
                        && matches!(
                            option["kind"].as_str(),
                            Some("allow_once" | "allow_always" | "reject_once" | "reject_always")
                        )
                })
        })
}

fn check_response(result: &Value) -> Result<(), AdapterError> {
    if let Some(modes) = result.get("modes").filter(|value| !value.is_null()) {
        if modes["currentModeId"] != "default" {
            return Err(refused(MODE));
        }
    }
    for opt in result["configOptions"].as_array().into_iter().flatten() {
        if (opt["id"] == "mode" || opt["category"] == "mode") && opt["currentValue"] != "default" {
            return Err(refused(MODE));
        }
    }
    Ok(())
}

async fn apply_selection(
    shared: &Shared,
    open: &OpenSession,
    session: &str,
    result: &Value,
) -> Result<(Option<String>, Option<String>), AdapterError> {
    check_response(result)?;
    let current = choices_of(result).0.or_else(|| {
        result["models"]["currentModelId"]
            .as_str()
            .map(str::to_owned)
    });
    let Some(wanted) = open.selection.model.as_deref() else {
        return Ok((current, None));
    };
    if current.as_deref() == Some(wanted) {
        return Ok((current, None));
    }
    // Only inspect a real signed-in session. Gemini retains every session,
    // including any temporary sessions created just to discover its models.
    let listed = result["models"]["availableModels"]
        .as_array()
        .is_some_and(|models| models.iter().any(|model| model["modelId"] == wanted));
    if !listed {
        return Err(refused(MODEL));
    }
    let updated = shared
        .call(
            "session/set_model",
            json!({ "sessionId": session, "modelId": wanted }),
            CALL_TIMEOUT,
        )
        .await?;
    check_response(&updated)?;
    if !updated.is_object()
        || choices_of(&updated)
            .0
            .as_deref()
            .is_some_and(|model| model != wanted)
        || updated["models"]
            .get("currentModelId")
            .is_some_and(|model| model != wanted)
    {
        return Err(refused(MODEL));
    }
    Ok((Some(wanted.to_owned()), None))
}

fn prepare_prompt(
    shared: &Shared,
    attachments: &[Attachment],
    blocks: &mut Vec<Value>,
) -> Result<(), AdapterError> {
    if !attachments.is_empty()
        && (!lock(&shared.caps).tools.accepts_images || blocks.len() != attachments.len() + 1)
    {
        return Err(refused(
            "This Gemini CLI session cannot accept these attachments.",
        ));
    }
    // Keep instructions inside this session, without changing project files.
    let launch = lock(&shared.launch);
    if let Some(system) = launch
        .open
        .system
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        blocks.insert(
            0,
            json!({ "type": "text", "text": format!("{system}\n\n") }),
        );
    }
    Ok(())
}

pub struct Gemini;

impl Agent for Gemini {
    fn id(&self) -> &'static str {
        "gemini"
    }
    fn name(&self) -> &'static str {
        "Gemini CLI"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--acp", "--approval-mode", "default"]
    }
    fn capabilities(&self) -> Capabilities {
        let mut caps = ACP;
        caps.turns.supports_native_resume = true;
        caps.planning.supports_structured_questions = false;
        caps
    }
    fn usual_context(&self) -> u64 {
        1_000_000
    }
    fn misty_decides(&self) -> bool {
        false
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust {
            accept_edits: false,
            auto: false,
            full_access: false,
        }
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        (mode == MistyMode::Supervised).then(|| NativeMode::Acp {
            mode_id: Some("default".to_owned()),
        })
    }
    fn check(&self, open: &OpenSession) -> Result<(), AdapterError> {
        validate(open)
    }
    fn check_mode(&self, policy: &RuntimePolicy) -> Result<(), AdapterError> {
        check_mode(policy)
    }
    fn check_selection(&self, selection: &Selection) -> Result<(), AdapterError> {
        check_selection(selection)
    }
    fn command(&self, open: &OpenSession, _native: Option<&NativeMode>) -> CommandSpec {
        command(open)
    }
    fn initialize(&self) -> Value {
        initialize_params()
    }
    fn restrict(&self, caps: &mut Capabilities, agent: &Value) {
        restrict(caps, agent);
    }
    fn attach<'a>(
        &'a self,
        shared: &'a Arc<Shared>,
        open: &'a OpenSession,
        agent: &'a Value,
        servers: Value,
        known: Option<String>,
    ) -> BoxFuture<'a, Result<(String, Value, bool), AdapterError>> {
        Box::pin(attach(shared, open, agent, servers, known))
    }
    fn settle_in<'a>(&'a self, opened: Opened<'a>) -> BoxFuture<'a, Result<Chosen, AdapterError>> {
        let Opened {
            shared,
            open,
            session,
            result,
            ..
        } = opened;
        Box::pin(apply_selection(shared, open, session, result))
    }
    fn prepare_prompt(
        &self,
        shared: &Shared,
        input: &TurnInput,
        blocks: &mut Vec<Value>,
    ) -> Result<(), AdapterError> {
        prepare_prompt(shared, &input.attachments, blocks)
    }
    fn steer_blocks(&self, shared: &Shared, input: &SteerInput) -> Result<Vec<Value>, SteerError> {
        let mut blocks = prompt_blocks(&input.text, &input.attachments);
        prepare_prompt(shared, &input.attachments, &mut blocks)
            .map_err(|error| SteerError::Declined(error.to_string()))?;
        Ok(blocks)
    }
    fn gives_up(&self, shared: &Shared, generation: u64, line: &str) -> bool {
        let signs_in = sign_in_required(line);
        if signs_in {
            refuse_sign_in(shared, generation);
        }
        signs_in
    }
    fn clean(&self, frame: &mut Value) {
        sanitize_response(frame);
    }
    fn refuses_request(
        &self,
        shared: &Shared,
        method: &str,
        params: &Value,
    ) -> Option<&'static str> {
        (!valid_request(shared, method, params)).then_some("Unexpected Gemini CLI request.")
    }
}

#[cfg(test)]
mod tests;
