//! Droid, by Factory.

use serde_json::Value;

use crate::engine::capabilities::{named_acp, with_helpers, Capabilities};
use crate::engine::providers::acp;
use crate::engine::providers::acp::agent::{set, Agent, Env};
use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::consent::Setting;
use crate::engine::providers::acp::dialect::{command_told, exit_line, has_ended, text, Helper};

const QUIET: &str = "Command completed successfully";
const STOPPED: [&str; 2] = [
    "Tool execution cancelled by user",
    "Tool execution was interrupted",
];

/// The output and the exit code of a command, out of the one text Droid makes of them.
fn printed(told: &str) -> Option<(&str, i64)> {
    let (output, code) = exit_line(told, "[Process exited with code ", "]")?;
    let first = output.split('\n').next().unwrap_or_default();
    let output = if first.starts_with("Error: Command failed (exit code: ") {
        output[first.len()..].trim_start_matches('\n')
    } else {
        output
    };
    Some((if output == QUIET { "" } else { output }, code))
}

fn tidy(update: &mut Value) {
    if !has_ended(update) {
        return;
    }
    let told = update["rawOutput"]
        .as_str()
        .and_then(printed)
        .map(|(output, code)| (output.to_owned(), code));
    if let Some((output, code)) = told {
        command_told(update, &output, Some(code));
    }
}

/// Droid tells a helper only by the call that started it.
fn helper(call: &Call) -> Option<Helper> {
    let input = call.input();
    let kind = text(input, "subagent_type");
    if call.name() != "Task" && kind.is_none() {
        return None;
    }
    let title = text(input, "description").or(kind).map(str::to_owned);
    Some(Helper {
        title,
        prompt: text(input, "prompt").map(str::to_owned),
        answer: text(call.get("rawOutput"), "text").map(str::to_owned),
        ..Helper::default()
    })
}

pub struct Droid;

impl Agent for Droid {
    fn id(&self) -> &'static str {
        "droid"
    }
    fn name(&self) -> &'static str {
        "Droid"
    }
    fn args(&self) -> &'static [&'static str] {
        &["exec", "--output-format", "acp"]
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    fn capabilities(&self) -> Capabilities {
        with_helpers(named_acp(false, false))
    }
    fn helper(&self, _native: &str, call: &Call) -> Option<Helper> {
        helper(call)
    }
    fn stopped(&self, call: &Call) -> bool {
        let said = text(call.get("rawOutput"), "text");
        said.is_some_and(|said| STOPPED.contains(&said))
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("normal", Some("auto-medium"), "auto-high"))
    }
    fn asking_env(&self, _asks: bool, env: &mut Env) {
        set(env, "DROID_DISABLE_AUTO_UPDATE", "true");
        set(env, "FACTORY_DROID_AUTO_UPDATE_ENABLED", "false");
    }
    fn resume_method(&self, agent: &Value) -> &'static str {
        acp::resumes_first(agent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_read_out_of_droid_s_text() {
        let failed = "Error: Command failed (exit code: 2)\nno\n\n[Process exited with code 2]";
        assert_eq!(printed(failed), Some(("no", 2)));
        let quiet = "Command completed successfully\n[Process exited with code 0]";
        assert_eq!(printed(quiet), Some(("", 0)));
        assert_eq!(printed("no"), None);
    }
}
