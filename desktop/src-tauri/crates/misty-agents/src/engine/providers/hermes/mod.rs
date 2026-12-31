//! Hermes. It goes on talking by itself, and never says when such a reply is over.

use serde_json::{json, Value};

use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::agent::{choice, form_extension, Agent, Env, Extension};
use crate::engine::providers::acp::consent::unset;
use crate::engine::providers::acp::consent::Setting;
use crate::engine::providers::acp::dialect::{
    command_told, has_ended, parts_mut, shown, text, Dialect, Refusals,
};

/// What Hermes answers when nobody signed in, in place of an answer.
const NOT_CONNECTED: &str = "Hermes is not connected to any AI provider yet.";
const RESULT: &str = "terminal result\n";
const EXIT: &str = "- **exit_code:** ";

fn not_connected(said: &str) -> Option<Failure> {
    let words = said.trim_start_matches(['\u{26A0}', '\u{FE0F}', ' ']);
    words
        .starts_with(NOT_CONNECTED)
        .then(|| Failure::new(FailureClass::SignInNeeded, words.trim()))
}

/// The output and the exit code of a command, which come as a list. Nothing if the output could be mistaken for it.
fn result(said: &str) -> Option<(String, i64)> {
    let list = said.strip_prefix(RESULT)?;
    let at = list
        .find(EXIT)
        .filter(|at| *at == 0 || list[..*at].ends_with('\n'))?;
    let (output, rest) = (&list[..at], &list[at + EXIT.len()..]);
    let (code, notes) = rest.split_once('\n').unwrap_or((rest, ""));
    let known = |line: &str| {
        line.is_empty() || line.starts_with("- **approval:** ") || line.starts_with("- **error:** ")
    };
    if !notes.lines().all(known) {
        return None;
    }
    let output = match output.strip_prefix("- **output:** ") {
        Some(output) => output.strip_suffix('\n').unwrap_or(output),
        None if output.is_empty() => "",
        None => return None,
    };
    Some((output.to_owned(), code.trim().parse().ok()?))
}

/// A command is told only as what the call shows.
fn shown_command(update: &mut Value) {
    let Some(said) = shown(update).map(str::to_owned) else {
        return;
    };
    let command = said
        .strip_prefix("$ ")
        .filter(|_| update["kind"] == "execute");
    if let (Some(command), true) = (command, update["rawInput"].is_null()) {
        update["rawInput"] = json!({ "command": command });
        if let Some(parts) = parts_mut(update) {
            parts.retain(|part| part["content"]["text"] != said.as_str());
        }
    }
}

fn tidy(update: &mut Value) {
    let named = update["title"].as_str().and_then(|title| {
        let name = title.split_once(": ").map_or(title, |(name, _)| name);
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        let tool = name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(plain);
        tool.then(|| name.to_owned())
    });
    if let Some(name) = named {
        update["name"] = json!(name);
    }
    let Some(said) = shown(update).map(str::to_owned) else {
        return;
    };
    if has_ended(update) {
        if let Some((output, code)) = result(&said) {
            command_told(update, &output, Some(code));
        }
        return;
    }
    shown_command(update);
}

pub struct Hermes;

impl Agent for Hermes {
    fn id(&self) -> &'static str {
        "hermes"
    }
    fn name(&self) -> &'static str {
        "Hermes"
    }
    fn does_unasked(&self) -> Option<&'static str> {
        Some("runs some commands")
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("ask", None, "session"))
    }
    fn asking_env(&self, _asks: bool, env: &mut Env) {
        unset(env, "HERMES_YOLO_MODE");
    }
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::new(Refusals(not_connected))
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    fn name_command(&self, call: &mut Value) {
        shown_command(call);
    }
    /// Its questions and its asks about another model come as asks for permission.
    fn extension(&self, method: &str, params: &Value) -> Extension {
        let call = &params["toolCall"];
        let id = call["toolCallId"].as_str().unwrap_or("");
        let asks = id.starts_with("clarify-") || id.starts_with("model-confirm-");
        if asks && method == "session/request_permission" {
            let question = shown(call).or_else(|| text(call, "title"));
            return choice(
                params,
                question.unwrap_or("Hermes has a question").to_owned(),
            );
        }
        form_extension(method, params, self.asks())
    }
    fn speaks_by_itself(&self) -> bool {
        true
    }
    fn replies_whole(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_and_its_result_are_read_from_what_hermes_shows() {
        let mut call = json!({ "title": "terminal: ls", "kind": "execute", "status": "pending",
            "content": [{ "type": "content", "content": { "type": "text", "text": "$ ls" } }] });
        tidy(&mut call);
        assert_eq!(call["name"], "terminal");
        assert_eq!(call["rawInput"]["command"], "ls");
        assert_eq!(call["content"], json!([]));
        let told = "terminal result\n- **output:** a\nb\n- **exit_code:** 2\n- **error:** no";
        assert_eq!(result(told), Some(("a\nb".to_owned(), 2)));
        assert_eq!(
            result("terminal result\n- **exit_code:** 0"),
            Some((String::new(), 0))
        );
        assert_eq!(result("done"), None);
    }
}
