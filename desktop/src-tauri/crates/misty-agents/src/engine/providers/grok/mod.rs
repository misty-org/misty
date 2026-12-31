//! Grok Build.

mod events;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::engine::capabilities::{with_helpers, Capabilities, Enforcement, ACP};
use crate::engine::harness::{AdapterError, OpenSession, Trust};
use crate::engine::items::{Question, QuestionOption};
use crate::engine::modes::{MistyMode, NativeMode};
use crate::engine::output::Failure;
use crate::engine::providers::acp::agent::{
    answer_question, form_extension, picks, Agent, Chosen, Extension, Opened,
};
use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::{text, Dialect, Helper};
use crate::engine::providers::acp::rpc::RpcError;
use crate::engine::providers::acp::{choices_of, lock, switch_session_mode, Shared};
use crate::engine::providers::acp::{failures, forms};
use crate::engine::transport::CommandSpec;
use futures_util::future::BoxFuture;
use std::sync::Arc;

pub const ASK_METHOD: &str = "x.ai/ask_user_question";
/// Another server's question to the person, which Grok passes on.
const ELICIT_METHOD: &str = "x.ai/mcp/elicit";
/// Grok's code for a limit of the account.
const LIMIT: i64 = -32003;
pub const EXIT_PLAN_METHOD: &str = "x.ai/exit_plan_mode";
pub const TOGGLE_PLAN_METHOD: &str = "_x.ai/toggle_plan_mode";
pub const NO_PLAN: &str = "No plan written yet.";

/// Lets Grok and what it starts write only in its folder, its own data folder and the temporary folders.
pub const SANDBOX_ARGS: [&str; 2] = ["--sandbox", "workspace"];

pub fn is_sandboxed(args: &[OsString]) -> bool {
    args.windows(2).any(|pair| pair == SANDBOX_ARGS)
}

pub fn is_exit_plan(method: &str) -> bool {
    method.trim_start_matches('_') == EXIT_PLAN_METHOD
}

pub fn spawns_subagent(name: &str) -> bool {
    let name = name.to_ascii_lowercase().replace([' ', '-'], "_");
    name.contains("spawn_subagent") || name.contains("invoke_subagent")
}

/// Grok says it at first in the call's notes, and then with the name its older versions use too.
pub fn subagent_in_background(input: &Value, notes: &Value) -> bool {
    ["run_in_background", "background"]
        .iter()
        .find_map(|key| input[*key].as_bool())
        .or_else(|| notes["subagentBackground"].as_bool())
        .unwrap_or(true)
}

pub fn args(
    always_approve: bool,
    model: Option<&str>,
    effort: Option<&str>,
    extra: &[OsString],
) -> Vec<OsString> {
    let mut args: Vec<OsString> = extra.to_vec();
    args.extend(["agent".into(), "--no-leader".into()]);
    if always_approve {
        args.push("--always-approve".into());
    }
    if let Some(model) = model {
        args.push("-m".into());
        args.push(model.into());
    }
    if let Some(effort) = effort {
        args.push("--effort".into());
        args.push(effort.into());
    }
    args.push("stdio".into());
    args
}

pub fn env(always_approve: bool) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = vec![
        ("GROK_DISABLE_AUTOUPDATER".into(), "1".into()),
        ("GROK_MEMORY".into(), "0".into()),
    ];
    if always_approve {
        env.push(("GROK_SANDBOX".into(), "workspace".into()));
    }
    env
}

pub fn questions(params: &Value) -> Vec<Question> {
    params["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(at, question)| {
            let header = question["header"]
                .as_str()
                .map(str::trim)
                .filter(|header| !header.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Q{}", at + 1));
            Question {
                id: format!("{at}"),
                header: Some(header),
                question: question["question"].as_str().unwrap_or("").to_owned(),
                options: question["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|option| {
                        Some(QuestionOption {
                            id: None,
                            label: option["label"].as_str()?.to_owned(),
                            description: option["description"].as_str().map(str::to_owned),
                            preview: None,
                        })
                    })
                    .collect(),
                multiple: question["multiSelect"].as_bool().unwrap_or(false),
                free_text: true,
            }
        })
        .collect()
}

/// `asked` are the questions with the labels they offer. An answer of the person's own goes beside them.
pub fn question_answer(asked: &Value, answers: Option<&Value>) -> Result<Value, &'static str> {
    let Some(answers) = answers else {
        return Ok(json!({ "outcome": "cancelled" }));
    };
    let map = answers
        .as_object()
        .ok_or("answers must be keyed by question")?;
    for choice in map.values() {
        let label = choice.is_string();
        let labels = matches!(choice, Value::Array(list) if list.iter().all(Value::is_string));
        if !label && !labels {
            return Err("an answer must be a label or a list of labels");
        }
    }
    let (mut chosen, mut own) = (Map::new(), Map::new());
    for question in asked.as_array().into_iter().flatten() {
        let name = question["question"].as_str().unwrap_or_default();
        let offered: Vec<&str> = question["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let (picked, typed) = picks(map.get(name).unwrap_or(&Value::Null), &offered);
        let mut labels: Vec<&str> = picked;
        if !typed.is_empty() {
            own.insert(name.to_owned(), json!({ "notes": typed.join("\n") }));
            if labels.is_empty() {
                labels.push("Other");
            }
        }
        if let Some(first) = labels.first() {
            let given = if question["multiple"] == true {
                json!(labels)
            } else {
                json!(first)
            };
            chosen.insert(name.to_owned(), given);
        }
    }
    let mut reply = json!({ "outcome": "accepted", "answers": chosen });
    if !own.is_empty() {
        reply["annotations"] = Value::Object(own);
    }
    Ok(reply)
}

/// Another server's question as an ordinary form, under the server's name.
fn elicited(params: &Value) -> Option<Vec<Value>> {
    let mut form = params.clone();
    if form["mode"].is_null() {
        form["mode"] = json!("form");
    }
    if let (Some(server), Some(message)) = (text(params, "serverName"), text(params, "message")) {
        form["message"] = json!(format!("{server}: {message}"));
    }
    forms::fields(&form, forms::Asks::Plain)
}

pub fn plan_answer(approved: bool, note: Option<&str>) -> Value {
    if approved {
        json!({ "outcome": "approved" })
    } else {
        json!({ "outcome": "revise", "feedback": note.unwrap_or("") })
    }
}

pub fn plan_of(params: &Value, fallback: &str) -> (String, String) {
    let plan = params["planContent"]
        .as_str()
        .map(str::trim)
        .filter(|plan| !plan.is_empty())
        .unwrap_or(NO_PLAN)
        .to_owned();
    let native = params["toolCallId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .unwrap_or(fallback)
        .to_owned();
    (plan, native)
}

pub fn home(env: &[(OsString, OsString)]) -> Option<PathBuf> {
    let get = |key: &str| {
        env.iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| PathBuf::from(value))
    };
    get("GROK_HOME").or_else(|| get("HOME").map(|home| home.join(".grok")))
}

fn active(state: &Value) -> bool {
    match state {
        Value::String(text) => {
            text.eq_ignore_ascii_case("active") || text.eq_ignore_ascii_case("pending")
        }
        Value::Object(map) => map.iter().any(|(key, value)| match value {
            Value::Bool(on) => {
                *on && matches!(
                    key.as_str(),
                    "active" | "isActive" | "is_active" | "enabled"
                )
            }
            other => active(other),
        }),
        _ => false,
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads only Grok's own plan_mode.json flag for one session, in Grok's home"
)]
pub fn saved_plan_on(home: &Path, session: &str) -> bool {
    if session.is_empty() || session.contains(['/', '\\']) || session.contains("..") {
        return false;
    }
    let Ok(folders) = std::fs::read_dir(home.join("sessions")) else {
        return false;
    };
    folders.flatten().any(|folder| {
        std::fs::read_to_string(folder.path().join(session).join("plan_mode.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .is_some_and(|state| active(&state))
    })
}

pub struct Grok;

impl Agent for Grok {
    fn id(&self) -> &'static str {
        "grok"
    }
    fn name(&self) -> &'static str {
        "Grok Build"
    }
    fn capabilities(&self) -> Capabilities {
        let mut caps = with_helpers(ACP);
        caps.planning.emits_proposed_plan = true;
        caps.runtime_policy.enforcement = Enforcement::Native;
        caps
    }
    fn usual_context(&self) -> u64 {
        256_000
    }
    fn misty_decides(&self) -> bool {
        false
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust {
            accept_edits: false,
            auto: false,
            full_access: true,
        }
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        Some(NativeMode::Grok {
            always_approve: mode == MistyMode::FullAccess,
            plan: mode == MistyMode::Plan,
        })
    }
    /// It has no mode of its own for edits, so one a Bot starts in the sandbox gets Misty's answer.
    fn is_boxed(&self, args: &[OsString]) -> bool {
        is_sandboxed(args)
    }
    fn command(&self, open: &OpenSession, native: Option<&NativeMode>) -> CommandSpec {
        let always = matches!(
            native,
            Some(NativeMode::Grok {
                always_approve: true,
                ..
            })
        );
        let mut env = open.env.clone();
        env.extend(self::env(always));
        CommandSpec {
            program: open.binary.clone(),
            args: args(
                always,
                open.selection.model.as_deref(),
                open.selection.effort.as_deref(),
                &open.args,
            ),
            env,
            cwd: open.folder.clone(),
        }
    }
    fn new_session(&self, open: &OpenSession, params: &mut Value) {
        if let Some(rules) = open.system.as_deref().filter(|rules| !rules.is_empty()) {
            params["_meta"] = json!({ "rules": rules });
        }
    }
    fn settle_in<'a>(&'a self, opened: Opened<'a>) -> BoxFuture<'a, Result<Chosen, AdapterError>> {
        Box::pin(async move {
            let Opened {
                shared,
                open,
                native,
                session,
                result,
                loaded,
            } = opened;
            let on = loaded && home(&open.env).is_some_and(|home| saved_plan_on(&home, session));
            let plan = matches!(native, Some(NativeMode::Grok { plan: true, .. }));
            lock(&shared.plan_on).insert(session.to_owned(), on);
            if plan != on {
                toggle_plan(shared, session, plan).await?;
            }
            Ok(choices_of(result))
        })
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
                Some(NativeMode::Grok {
                    always_approve: was,
                    ..
                }),
                Some(NativeMode::Grok {
                    always_approve: now,
                    plan,
                }),
            ) = (before, after)
            else {
                return switch_session_mode(shared, session, before, after).await;
            };
            if was != now {
                return Ok(false);
            }
            let on = lock(&shared.plan_on).get(session).copied();
            if on != Some(*plan) {
                toggle_plan(shared, session, *plan).await?;
            }
            Ok(true)
        })
    }
    fn extension(&self, method: &str, params: &Value) -> Extension {
        if method.trim_start_matches('_') == ELICIT_METHOD {
            return match elicited(params) {
                Some(fields) => Extension::Question {
                    questions: forms::questions(&fields),
                    context: json!({ "kind": "grok-form", "fields": fields }),
                },
                None => Extension::Answer(json!({ "outcome": "decline" })),
            };
        }
        if method.trim_start_matches('_') == ASK_METHOD {
            let questions = questions(params);
            return if questions.is_empty() {
                Extension::Answer(json!({ "outcome": "cancelled" }))
            } else {
                let asked: Vec<Value> = questions
                    .iter()
                    .map(|question| {
                        let labels: Vec<&str> =
                            question.options.iter().map(|o| o.label.as_str()).collect();
                        json!({
                            "question": question.question,
                            "options": labels,
                            "multiple": question.multiple,
                        })
                    })
                    .collect();
                Extension::Question {
                    questions,
                    context: json!({ "kind": "grok", "asked": asked }),
                }
            };
        }
        if is_exit_plan(method) {
            let fallback = params["sessionId"].as_str().unwrap_or("plan").to_owned();
            let (markdown, native) = plan_of(params, &fallback);
            return Extension::Plan { markdown, native };
        }
        form_extension(method, params, self.asks())
    }
    fn question_answer(
        &self,
        context: &Value,
        answers: Option<&Value>,
    ) -> Result<Value, &'static str> {
        if context["kind"] == "grok" {
            return question_answer(&context["asked"], answers);
        }
        if context["kind"] == "grok-form" {
            // It reads the same answer under another name.
            let reply = forms::form_answer(&context["fields"], answers)?;
            let mut told = json!({ "outcome": reply["action"] });
            if !reply["content"].is_null() {
                told["content"] = reply["content"].clone();
            }
            return Ok(told);
        }
        answer_question(context, answers)
    }
    fn plan_answer(&self, approved: bool, note: Option<&str>) -> Value {
        plan_answer(approved, note)
    }
    fn helper(&self, _native: &str, call: &Call) -> Option<Helper> {
        events::helper(call)
    }
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::<events::Events>::default()
    }
    fn tidy(&self, update: &mut Value) {
        events::tidy(update);
    }
    fn goes_on(&self, call: &Call, _held: bool) -> bool {
        events::runs_on(call)
    }
    fn tells_helpers_end(&self) -> bool {
        true
    }
    /// It begins to talk again once a command in the background is over.
    fn speaks_by_itself(&self) -> bool {
        true
    }
    fn failure(&self, error: &RpcError) -> Option<Failure> {
        let words = text(&error.data, "message").unwrap_or(&error.message);
        if error.code == LIMIT {
            return Some(failures::limit(words).with_code(error.code.to_string()));
        }
        let told = RpcError {
            message: words.to_owned(),
            ..error.clone()
        };
        Some(failures::of(&told))
    }
    fn helpers_have_helpers(&self) -> bool {
        false
    }
    fn guesses_children(&self) -> bool {
        true
    }
}

async fn toggle_plan(shared: &Shared, session: &str, on: bool) -> Result<(), AdapterError> {
    shared
        .notify(TOGGLE_PLAN_METHOD, json!({ "sessionId": session }))
        .await
        .map_err(AdapterError::Transport)?;
    lock(&shared.plan_on).insert(session.to_owned(), on);
    Ok(())
}

#[cfg(test)]
mod tests;
