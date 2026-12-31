//! Goose.

use serde_json::{json, Value};

use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::consent::Setting;
use crate::engine::providers::acp::dialect::{command_told, shown, text};
use crate::engine::providers::acp::rpc::RpcError;

const NOT_SET_UP: &str = "Configuration value not found: ";

fn tidy(update: &mut Value) {
    let name = text(&update["_meta"]["goose"]["toolCall"], "toolName").map(str::to_owned);
    if let Some(name) = name {
        update["name"] = json!(name);
    }
    let output = &update["rawOutput"];
    let printed = [&output["stdout"], &output["stderr"]].map(Value::as_str);
    let ([Some(out), Some(err)], Some(code)) = (printed, output["exit_code"].as_i64()) else {
        return;
    };
    // The text has both in the order they came, and at the end the exit code again.
    let end = format!("\n\nCommand exited with code {code}");
    let told = shown(update).map_or_else(
        || [out, err].concat(),
        |said| said.strip_suffix(&end).unwrap_or(said).to_owned(),
    );
    command_told(update, &told, Some(code));
}

pub struct Goose;

impl Agent for Goose {
    fn id(&self) -> &'static str {
        "goose"
    }
    fn name(&self) -> &'static str {
        "Goose"
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    fn failure(&self, error: &RpcError) -> Option<Failure> {
        let why = error.data.as_str()?;
        why.contains(NOT_SET_UP).then(|| {
            Failure::new(FailureClass::SignInNeeded, why).with_code(error.code.to_string())
        })
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("approve", Some("smart_approve"), "auto"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_keeps_its_output_in_the_order_it_came() {
        let said = "err\nout\n\nCommand exited with code 1";
        let mut update = json!({
            "content": [{ "type": "content", "content": { "type": "text", "text": said } }],
            "rawOutput": { "stdout": "out", "stderr": "err", "exit_code": 1 },
        });
        tidy(&mut update);
        assert_eq!(
            update["rawOutput"],
            json!({ "stdout": "err\nout", "exitCode": 1 })
        );
    }
}
