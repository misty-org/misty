//! OMP asks twice about a command: first the usual way, then with a form of its own. For everything
//! else it sends only the form, and it says no by itself to a client that can't show one.

use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::agent::{set, Agent, Env};
use crate::engine::providers::acp::dialect::{
    command_told, exit_line, said, shown, text, told, Dialect, Told,
};
use crate::engine::providers::acp::failures;
use crate::engine::providers::acp::forms::Asks;
use crate::engine::providers::acp::rpc::RpcError;
use serde_json::{json, Value};

/// What the choices of a form are called here, so an answer can be told from an ordinary one.
const FORM: &str = "form:";
const APPROVE: &str = "Approve";
const DENY: &str = "Deny";

/// OMP's question about a tool as an ordinary permission question, or nothing for any other form.
pub fn permission(params: &Value) -> Option<Value> {
    let (tool, about) = params["message"]
        .as_str()?
        .strip_prefix("Allow tool: ")
        .map(|asked| asked.split_once('\n').unwrap_or((asked, "")))?;
    if params["requestedSchema"]["properties"]["value"]["enum"] != json!([APPROVE, DENY]) {
        return None;
    }
    let tool = tool.trim();
    // Only these two name everything they touch. The rest are asked about without a path.
    let path = || about.lines().next()?.strip_prefix("Path: ");
    let (kind, input, title) = match tool {
        "bash" => {
            let command = about.strip_prefix("Command: ").unwrap_or(about);
            ("execute", json!({ "command": command }), command.to_owned())
        }
        "write" | "read" => {
            let kind = if tool == "write" { "edit" } else { "read" };
            let input = path().map_or(Value::Null, |path| json!({ "path": path }));
            let title = path().map_or_else(|| tool.to_owned(), |path| format!("{tool} {path}"));
            (kind, input, title)
        }
        "edit" => ("edit", Value::Null, format!("{tool} {about}")),
        _ => ("other", Value::Null, format!("{tool} {about}")),
    };
    Some(json!({
        "toolCall": { "title": title.trim(), "kind": kind, "rawInput": input },
        "options": [
            { "optionId": format!("{FORM}{APPROVE}"), "name": APPROVE, "kind": "allow_once" },
            { "optionId": format!("{FORM}{DENY}"), "name": DENY, "kind": "reject_once" },
        ],
    }))
}

/// The reply to the form, if this choice came from one.
pub fn reply(option: &str) -> Option<Value> {
    let value = option.strip_prefix(FORM)?;
    Some(json!({ "action": "accept", "content": { "value": value } }))
}

pub fn approved() -> Value {
    json!({ "action": "accept", "content": { "value": APPROVE } })
}

/// How an error of the model's service starts when OMP writes it as if it were the answer.
const LIMIT_WORDS: [&str; 3] = [
    "429",
    "You have hit your ChatGPT usage limit",
    "ChatGPT rate limit exceeded",
];
const FAILED: &str = "Provider request failed: ";
const WAIT: &str = " retry-after-ms=";
const NO_KEY: &str = "No API key found for ";
/// Longer words are an answer.
const LONGEST_NOTICE: usize = 2_048;

/// Why the model's service failed, without the wait OMP adds at the end for programs.
fn provider_failure(words: &str) -> Failure {
    let words = words.trim();
    let mut failure = failures::from_words(words);
    if let Some((told, _)) = words.rsplit_once(WAIT) {
        failure.message = told.trim_end().to_owned();
    }
    failure
}

fn limit_told(said: &str) -> Option<Failure> {
    let line = said.trim();
    let tells = line.len() <= LONGEST_NOTICE
        && !line.contains('\n')
        && LIMIT_WORDS.iter().any(|start| line.starts_with(start));
    tells.then(|| provider_failure(line))
}

struct Notices;

impl Dialect for Notices {
    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        if method == "omp/retry/end" {
            let error = text(params, "finalError").filter(|_| params["success"] == false);
            let failure = error.map(provider_failure);
            return failure.map(Told::Failed).into_iter().collect();
        }
        let Some((session, update)) = told(method, params) else {
            return Vec::new();
        };
        // The model can write the same words itself, so they count only once the turn fails.
        let hint = said(&update).and_then(limit_told).map(Told::Hint);
        let update = Told::Update {
            session,
            routed: false,
            update,
        };
        hint.into_iter().chain([update]).collect()
    }
}

/// OMP repeats the command before what it printed. The output alone is in the raw answer.
fn tidy(update: &mut Value) {
    let Some(echo) = shown(update).filter(|said| said.starts_with("$ ")) else {
        return;
    };
    let output = &update["rawOutput"];
    let told: Vec<&str> = output["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .collect();
    if output["content"].is_null() || told.contains(&echo) {
        return;
    }
    let details = output["details"].clone();
    let mut words = told.join("\n");
    let mut code = details["exitCode"].as_i64();
    if let Some((before, told)) = exit_line(&words, "Command exited with code ", "") {
        code = code.or(Some(told));
        words = before.to_owned();
    }
    let timed = words
        .rsplit_once("\n\nWall time: ")
        .filter(|(_, time)| !time.contains('\n') && time.ends_with(" seconds"))
        .map(|(before, _)| before.to_owned());
    command_told(update, &timed.unwrap_or(words), code);
    update["rawOutput"]["details"] = details;
}

pub struct Omp;

impl Agent for Omp {
    fn id(&self) -> &'static str {
        "omp"
    }
    fn name(&self) -> &'static str {
        "OMP"
    }
    fn asking_args(&self, asks: bool) -> &'static [&'static str] {
        if asks {
            &["--approval-mode", "always-ask"]
        } else {
            &["--approval-mode", "yolo"]
        }
    }
    fn asking_env(&self, _asks: bool, env: &mut Env) {
        set(env, "PI_NO_PTY", "1");
    }
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::new(Notices)
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    fn failure(&self, error: &RpcError) -> Option<Failure> {
        let code = error.code.to_string();
        if let Some((_, words)) = error.message.split_once(FAILED) {
            return Some(provider_failure(words).with_code(code));
        }
        let why = text(&error.data, "details").filter(|why| why.starts_with(NO_KEY))?;
        Some(Failure::new(FailureClass::SignInNeeded, why).with_code(code))
    }
    fn asks(&self) -> Asks {
        Asks::TitleUnderDescription
    }
    fn permission_form(&self, params: &Value) -> Option<Value> {
        permission(params)
    }
    fn form_reply(&self, option: &str) -> Option<Value> {
        reply(option)
    }
    fn asks_again(&self) -> Option<Value> {
        Some(approved())
    }
}

#[cfg(test)]
mod tests;
