//! Auggie, by Augment.

use serde_json::Value;

use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::dialect::{command_told, exit_line, shown, text};
use crate::engine::providers::acp::rpc::RpcError;

const NO_KEY: &str = "No API key found for ";

/// A command that failed says its exit code in its last line.
fn tidy(update: &mut Value) {
    if update["status"] != "failed" {
        return;
    }
    let told = shown(update)
        .and_then(|said| exit_line(said, "Command exited with code ", ""))
        .map(|(output, code)| (output.to_owned(), code));
    if let Some((output, code)) = told {
        command_told(update, &output, Some(code));
    }
}

pub struct Auggie;

impl Agent for Auggie {
    fn id(&self) -> &'static str {
        "aug"
    }
    fn name(&self) -> &'static str {
        "Auggie"
    }
    fn binary(&self) -> &'static str {
        "auggie"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--acp"]
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    fn failure(&self, error: &RpcError) -> Option<Failure> {
        let why = text(&error.data, "details").filter(|why| why.starts_with(NO_KEY))?;
        Some(Failure::new(FailureClass::SignInNeeded, why).with_code(error.code.to_string()))
    }
    fn asking_args(&self, asks: bool) -> &'static [&'static str] {
        // Its strictest matching rule wins, so the person's own settings can't loosen these.
        if asks {
            &[
                "--permission",
                "bash:ask-user",
                "--permission",
                "edit:ask-user",
                "--permission",
                "write:ask-user",
                "--permission",
                "web-fetch:ask-user",
            ]
        } else {
            &[]
        }
    }
}
