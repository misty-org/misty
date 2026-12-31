//! Antigravity speaks ACP. What it leaves out about its helpers, its commands in the background and how a turn ended is
//! read from the files it keeps of the chat, which Misty never writes.

pub mod calls;
mod edits;
mod files;
mod helpers;
mod notices;
mod outcome;
mod speech;
mod steer;
mod story;
mod watch;

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use crate::engine::capabilities::{Capabilities, Enforcement, ACP};
use crate::engine::harness::{AdapterError, OpenSession, Trust, TurnInput};
use crate::engine::items::ItemBody;
use crate::engine::modes::{MistyMode, NativeMode};
use crate::engine::output::Failure;
use crate::engine::providers::acp::agent::{
    choice, form_extension, Agent, Chosen, Diary, Extension, Opened,
};
use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::{Card, Dialect, Helper};
use crate::engine::providers::acp::forms::Asks;
use crate::engine::providers::acp::{
    choices_of, lock, rpc, switch_session_mode, Shared, CALL_TIMEOUT,
};
use crate::engine::transport::CommandSpec;
use futures_util::future::BoxFuture;
use serde_json::{json, Value};

const LEVELS: &[&str] = &["minimal", "low", "medium", "high", "xhigh", "max", "ultra"];

pub fn mcp_capable(agent: &Value) -> Value {
    let mut agent = agent.clone();
    if agent.get("agentCapabilities").is_some_and(Value::is_object) {
        agent["agentCapabilities"]["mcpCapabilities"]["http"] = json!(true);
    }
    agent
}

pub fn args(sandbox: bool, dirs: &[PathBuf], extra: &[OsString]) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["acp".into(), "--process-per-session".into()];
    if sandbox {
        args.push("--sandbox".into());
    }
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        if dir.as_os_str().is_empty() || !seen.insert(dir.clone()) {
            continue;
        }
        args.push("--add-dir".into());
        args.push(dir.clone().into_os_string());
    }
    args.extend(extra.iter().cloned());
    args
}

pub fn encodes_effort(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    ["-minimal", "-low", "-medium", "-high", "-xhigh", "-max"]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

pub fn nearest_level(requested: &str, options: &Value) -> Option<String> {
    let choices: Vec<&str> = options
        .as_array()?
        .iter()
        .find(|option| option["id"] == "thought_level" || option["category"] == "thought_level")?
        .get("options")?
        .as_array()?
        .iter()
        .filter_map(|choice| choice["value"].as_str())
        .collect();
    if let Some(same) = choices
        .iter()
        .find(|choice| choice.eq_ignore_ascii_case(requested))
    {
        return Some((*same).to_owned());
    }
    let rank = |value: &str| {
        LEVELS
            .iter()
            .position(|level| level.eq_ignore_ascii_case(value))
    };
    let wanted = rank(requested)?;
    choices
        .iter()
        .filter_map(|choice| Some((rank(choice)?.abs_diff(wanted), *choice)))
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, choice)| choice.to_owned())
}

pub fn served(model: Option<String>, effort: Option<String>) -> (Option<String>, Option<String>) {
    match (model, effort) {
        (Some(model), Some(level)) if !encodes_effort(&model) => {
            (Some(format!("{model}-{level}")), None)
        }
        other => other,
    }
}

const LIMIT: &str = "You have reached your Antigravity quota for this period.";

pub struct Antigravity;

impl Agent for Antigravity {
    fn id(&self) -> &'static str {
        "agy"
    }
    fn name(&self) -> &'static str {
        "Antigravity"
    }
    fn capabilities(&self) -> Capabilities {
        let mut caps = ACP;
        caps.sessions.supports_model_switch_in_session = true;
        caps.sessions.supports_runtime_mode_switch_in_session = true;
        caps.turns.supports_native_resume = true;
        caps.turns.supports_active_steering = true;
        caps.turns.active_steering_interrupts_tools = false;
        caps.turns.active_steering_accepts_attachments = true;
        caps.subagents.supports_subagents = true;
        caps.subagents.emits_subagent_lifecycle = true;
        caps.runtime_policy.enforcement = Enforcement::Native;
        caps
    }
    fn usual_context(&self) -> u64 {
        1_000_000
    }
    fn misty_decides(&self) -> bool {
        false
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust::EVERY
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        let id = match mode {
            MistyMode::Supervised => "default",
            MistyMode::AcceptEdits => "accept-edits",
            MistyMode::Auto | MistyMode::FullAccess => "auto",
            MistyMode::Plan => "plan",
        };
        Some(NativeMode::Agy {
            mode_id: id.to_owned(),
            sandbox: mode == MistyMode::FullAccess,
        })
    }
    fn command(&self, open: &OpenSession, native: Option<&NativeMode>) -> CommandSpec {
        let sandbox = matches!(native, Some(NativeMode::Agy { sandbox: true, .. }));
        CommandSpec {
            program: open.binary.clone(),
            args: args(sandbox, &open.extra_dirs, &open.args),
            env: open.env.clone(),
            cwd: open.folder.clone(),
        }
    }
    fn introduced(&self, initialized: &Value) -> Value {
        mcp_capable(initialized)
    }
    fn resume_method(&self, _agent: &Value) -> &'static str {
        "session/resume"
    }
    fn settle_in<'a>(&'a self, opened: Opened<'a>) -> BoxFuture<'a, Result<Chosen, AdapterError>> {
        Box::pin(settle_in(opened))
    }
    fn switch_mode<'a>(
        &'a self,
        shared: &'a Arc<Shared>,
        session: &'a str,
        before: Option<&'a NativeMode>,
        after: Option<&'a NativeMode>,
    ) -> BoxFuture<'a, Result<bool, AdapterError>> {
        Box::pin(async move {
            let (
                Some(NativeMode::Agy { sandbox: was, .. }),
                Some(NativeMode::Agy {
                    sandbox: now,
                    mode_id,
                }),
            ) = (before, after)
            else {
                return switch_session_mode(shared, session, before, after).await;
            };
            Ok(was == now && set_mode(shared, session, mode_id).await.is_ok())
        })
    }
    fn served(&self, model: Option<String>, effort: Option<String>) -> Chosen {
        served(model, effort)
    }
    /// Remembers where its files are before this prompt, so it can be read afterwards how the prompt ended.
    fn prepare_prompt(
        &self,
        shared: &Shared,
        _input: &TurnInput,
        _blocks: &mut Vec<Value>,
    ) -> Result<(), AdapterError> {
        let session = shared.state(|state| state.native_session().map(str::to_owned));
        let steps = home_of(shared)
            .zip(session)
            .and_then(|(home, session)| outcome::Steps::mark(home, &session));
        *lock(&shared.diary) = steps.map(|steps| Box::new(steps) as Box<dyn Diary>);
        lock(&shared.steer_prompt).take();
        Ok(())
    }
    fn steer<'a>(
        &'a self,
        shared: &'a Shared,
        session: &'a str,
        _text: &'a str,
        blocks: &'a [Value],
    ) -> BoxFuture<'a, bool> {
        Box::pin(steer::steer(shared, session, blocks))
    }
    fn goes_again(
        &self,
        shared: &Arc<Shared>,
        key: &str,
        result: &Result<Value, rpc::RpcError>,
    ) -> bool {
        steer::goes_on(shared, key, result)
    }
    fn prefers_native_steer_rpc(&self) -> bool {
        true
    }
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::<speech::Speech>::default()
    }
    fn asks(&self) -> Asks {
        Asks::Title
    }
    fn extension(&self, method: &str, params: &Value) -> Extension {
        let call = &params["toolCall"];
        match calls::asks_person(call) {
            Some(question) if method == "session/request_permission" => choice(params, question),
            _ => form_extension(method, params, self.asks()),
        }
    }
    fn name_command(&self, call: &mut Value) {
        calls::name_command(call);
    }
    fn card(&self, _params: &Value, call: &Value) -> Card {
        calls::card(call)
    }
    fn row(&self, call: &Call) -> (ItemBody, Option<String>) {
        calls::row(call)
    }
    fn picture(&self, call: &Call) -> Option<String> {
        calls::picture(call)
    }
    fn waits(&self, call: &Call) -> bool {
        calls::waits(call)
    }
    fn goes_on(&self, call: &Call, _held: bool) -> bool {
        calls::goes_on(call)
    }
    fn helper(&self, native: &str, call: &Call) -> Option<Helper> {
        helpers::helper(native, call)
    }
    fn helpers_have_helpers(&self) -> bool {
        false
    }
    fn tells_helpers_end(&self) -> bool {
        true
    }
    fn speaks_by_itself(&self) -> bool {
        true
    }
    fn stop_ends_background(&self) -> bool {
        true
    }
    fn counts_cache_apart(&self) -> bool {
        true
    }
    /// It ends a turn this way when its quota is used up.
    fn refused(&self) -> Option<Failure> {
        Some(Failure::usage_limit(LIMIT, None).with_code("QUOTA_EXHAUSTED"))
    }
    fn failure(&self, error: &rpc::RpcError) -> Option<Failure> {
        notices::explain(&error.message)
    }
}

fn home_of(shared: &Shared) -> Option<files::Home> {
    let launch = lock(&shared.launch);
    files::Home::of(&launch.open.env, &launch.open.args)
}

async fn set_mode(shared: &Arc<Shared>, session: &str, mode: &str) -> Result<Value, AdapterError> {
    let params = json!({ "sessionId": session, "modeId": mode });
    shared.call("session/set_mode", params, CALL_TIMEOUT).await
}

async fn settle_in(opened: Opened<'_>) -> Result<Chosen, AdapterError> {
    let Opened {
        shared,
        open,
        native,
        session,
        result,
        ..
    } = opened;
    let (mut model, mut effort) = choices_of(result);
    let mut options = result.get("configOptions").cloned().unwrap_or(Value::Null);
    if let Some(wanted) = open.selection.model.as_deref() {
        let params = json!({ "sessionId": session, "modelId": wanted });
        let set = shared
            .call("session/set_model", params, CALL_TIMEOUT)
            .await?;
        if let Some(updated) = set.get("configOptions").filter(|o| !o.is_null()) {
            *lock(&shared.options) = updated.clone();
            options = updated.clone();
        }
        model = Some(wanted.to_owned());
    }
    let level = open
        .selection
        .effort
        .as_deref()
        .filter(|_| !model.as_deref().is_some_and(encodes_effort))
        .and_then(|wanted| nearest_level(wanted, &options));
    if let Some(level) = level {
        let params = json!({ "sessionId": session, "configId": "thought_level", "value": level });
        shared
            .call("session/set_config_option", params, CALL_TIMEOUT)
            .await?;
        effort = Some(level);
    }
    if let Some(NativeMode::Agy { mode_id, .. }) = native {
        set_mode(shared, session, mode_id).await?;
    }
    if let Some(home) = files::Home::of(&open.env, &open.args) {
        watch::over(shared, home, session);
    }
    Ok((model, effort))
}

#[cfg(test)]
mod tests;
