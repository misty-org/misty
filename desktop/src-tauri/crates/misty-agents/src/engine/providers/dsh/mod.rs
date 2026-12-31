//! DeepSeek Harness.

use serde_json::Value;

use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp;
use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::agent::Env;
use crate::engine::providers::acp::consent::unset;
use crate::engine::providers::acp::dialect::text;
use crate::engine::providers::acp::failures;
use crate::engine::providers::acp::rpc::RpcError;

/// What it puts before its own words.
const BEFORE: [&str; 3] = ["internal error:", "turn failed:", "invalid params:"];
const SIGNED_OUT: [&str; 6] = [
    "no api key for provider route",
    "deepseek_api_key",
    "unauthorized",
    "authentication required",
    "invalid api key",
    "not signed in",
];

fn plain(error: &RpcError) -> String {
    let more = error.data.as_str().or_else(|| text(&error.data, "message"));
    let whole = more.map_or_else(
        || error.message.clone(),
        |more| format!("{}: {more}", error.message),
    );
    let mut words = whole.trim();
    for before in BEFORE {
        let starts = words
            .get(..before.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(before));
        if starts {
            words = words[before.len()..].trim_start();
        }
    }
    words.to_owned()
}

pub struct Dsh;

impl Agent for Dsh {
    fn id(&self) -> &'static str {
        "dsh"
    }
    fn name(&self) -> &'static str {
        "DeepSeek Harness"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--profile", "acp"]
    }
    fn asking_env(&self, _asks: bool, env: &mut Env) {
        unset(env, "DSH_PERMISSION_MODE");
    }
    fn failure(&self, error: &RpcError) -> Option<Failure> {
        let words = plain(error);
        let lower = words.to_ascii_lowercase();
        let failure = if SIGNED_OUT.iter().any(|told| lower.contains(told)) {
            Failure::new(FailureClass::SignInNeeded, &words)
        } else {
            failures::from_words(&words)
        };
        Some(failure.with_code(error.code.to_string()))
    }
    fn resume_method(&self, agent: &Value) -> &'static str {
        acp::resumes_first(agent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_own_words_come_without_what_it_puts_before_them() {
        let error = RpcError::new(-32603, "Internal error: turn failed: no more tokens");
        assert_eq!(plain(&error), "no more tokens");
    }
}
