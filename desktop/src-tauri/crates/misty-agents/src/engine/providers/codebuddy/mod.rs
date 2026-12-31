//! CodeBuddy.

use serde_json::{json, Value};

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::consent::Setting;
use crate::engine::providers::acp::dialect::{command_told, text};

const TOOL: &str = "codebuddy.ai/toolName";
const ANSWER: &str = "codebuddy.ai/rawResponse";

fn stream(text: &str) -> &str {
    match text.trim_end() {
        "(empty)" => "",
        text => text,
    }
}

/// What a command printed, out of the one text CodeBuddy makes of it.
fn printed(told: &str) -> Option<String> {
    let told = told.replace("\r\n", "\n");
    let (head, _) = told.rsplit_once("\nExit Code: ")?;
    let (out, err) = head.strip_prefix("Stdout: ")?.rsplit_once("\nStderr: ")?;
    let both = [stream(out), stream(err)];
    let both: Vec<&str> = both.into_iter().filter(|text| !text.is_empty()).collect();
    Some(both.join("\n"))
}

fn tidy(update: &mut Value) {
    if let Some(name) = text(&update["_meta"], TOOL).map(str::to_owned) {
        update["name"] = json!(name);
    }
    // Until the call runs, its text is only its input as it is being written.
    if update["status"].is_null() && update["rawOutput"].is_null() {
        if let Some(fields) = update.as_object_mut() {
            fields.remove("content");
        }
        return;
    }
    let code = update["_meta"][ANSWER]["exitCode"].as_i64();
    let output = update["rawOutput"]["text"].as_str().and_then(printed);
    if let (Some(code), Some(output)) = (code, output) {
        command_told(update, &output, Some(code));
        if code != 0 {
            update["status"] = json!("failed");
        }
    }
}

pub struct Codebuddy;

impl Agent for Codebuddy {
    fn id(&self) -> &'static str {
        "codebuddy"
    }
    fn name(&self) -> &'static str {
        "CodeBuddy"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--acp"]
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    /// A command that still runs when its turn ends goes on, and the agent begins to talk again once it is over.
    fn goes_on(&self, _call: &Call, _held: bool) -> bool {
        true
    }
    fn speaks_by_itself(&self) -> bool {
        true
    }
    fn replies_whole(&self) -> bool {
        true
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("default", Some("auto"), "fullAccess"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_command_printed_is_shown_without_the_labels() {
        let told = "Stdout: a\nStderr: (empty)\nExit Code: 0\nSignal: (none)";
        assert_eq!(printed(told).as_deref(), Some("a"));
        assert_eq!(printed("a"), None);
    }
}
