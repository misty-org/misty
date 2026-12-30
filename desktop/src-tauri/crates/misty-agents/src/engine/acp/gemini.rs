// Misty keeps this local adapter supervised and never writes GEMINI.md.
use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{
    choices_of, lock, now_ms, rpc, AdapterError, Capabilities, CommandSpec, EngineKind,
    OpenSession, RuntimePolicy, Selection, Shared, TurnInput, CALL_TIMEOUT, SESSION_LOAD_TIMEOUT,
    SESSION_NEW_TIMEOUT,
};
use crate::engine::modes::MistyMode;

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

pub(super) fn check_mode(policy: &RuntimePolicy) -> Result<(), AdapterError> {
    if policy.mode() != MistyMode::Supervised {
        return Err(refused(MODE));
    }
    Ok(())
}

pub(super) fn check_selection(selection: &Selection) -> Result<(), AdapterError> {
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

pub(super) fn validate(open: &OpenSession) -> Result<(), AdapterError> {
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

pub(super) fn command(open: &OpenSession) -> CommandSpec {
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
pub(super) fn sign_in_required(line: &str) -> bool {
    line.starts_with("https://accounts.google.com/o/oauth2/v2/auth?")
}

pub(super) fn refuse_sign_in(shared: &Shared, generation: u64) {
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
pub(super) fn sanitize_response(frame: &mut Value) {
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

pub(super) fn restrict(caps: &mut Capabilities, agent: &Value) {
    caps.turns.supports_native_resume = can_load(agent);
    caps.sessions.supports_runtime_mode_switch_in_session = false;
    caps.sessions.supports_model_switch_in_session = false;
    caps.threads.can_fork_thread = false;
    caps.tools.supports_mcp_tools = agent["agentCapabilities"]["mcpCapabilities"]["http"] == true;
}

pub(super) async fn attach(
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

pub(super) fn valid_request(shared: &Shared, method: &str, params: &Value) -> bool {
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

pub(super) async fn apply_selection(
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

pub(super) fn prepare_prompt(
    shared: &Shared,
    input: &TurnInput,
    blocks: &mut Vec<Value>,
) -> Result<(), AdapterError> {
    if !input.attachments.is_empty()
        && (!lock(&shared.caps).tools.accepts_images || blocks.len() != input.attachments.len() + 1)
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

pub(super) fn prepare_steer_prompt(
    shared: &Shared,
    attachments: &[crate::engine::items::Attachment],
    blocks: &mut Vec<Value>,
) -> Result<(), AdapterError> {
    if !attachments.is_empty()
        && (!lock(&shared.caps).tools.accepts_images || blocks.len() != attachments.len() + 1)
    {
        return Err(refused(
            "This Gemini CLI session cannot accept these attachments.",
        ));
    }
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

#[cfg(test)]
#[path = "gemini_tests.rs"]
mod tests;
