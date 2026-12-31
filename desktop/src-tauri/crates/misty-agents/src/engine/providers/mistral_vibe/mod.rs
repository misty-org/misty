//! Mistral Vibe says when it tries again after an error.

use serde_json::Value;

use crate::engine::output::{Failure, FailureClass, Retry};
use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::consent::Setting;
use crate::engine::providers::acp::dialect::{told, Dialect};
use crate::engine::providers::acp::rpc::RpcError;

use crate::engine::providers::acp::dialect::{text, Told};

pub const RETRYING: &str = "session/retrying";
/// The error a prompt ends with when the account has nothing left.
pub const LIMIT: i64 = -31001;

#[derive(Debug, Default)]
pub struct Attempts(pub u32);

impl Attempts {
    pub fn retrying(&mut self, params: &Value) -> Told {
        self.0 += 1;
        let (class, message) = match params["category"].as_str() {
            Some("rate_limited") => (
                FailureClass::UsageLimit,
                "Mistral\u{2019}s limit is reached.",
            ),
            Some("server_error") => (FailureClass::TransportError, "Mistral had an error."),
            Some("timed_out") => (
                FailureClass::TransportError,
                "Mistral took too long to answer.",
            ),
            Some("connection") => (
                FailureClass::TransportError,
                "Mistral can\u{2019}t be reached.",
            ),
            _ => (FailureClass::ProviderError, "Mistral didn\u{2019}t answer."),
        };
        let mut failure = Failure::new(class, text(params, "detail").unwrap_or(message));
        failure.retryable = Some(true);
        Told::Retry {
            failure,
            retry: Retry {
                attempt: self.0,
                max_attempts: None,
                at_ms: None,
            },
        }
    }
}

impl Dialect for Attempts {
    fn begin_turn(&mut self) {
        *self = Self::default();
    }

    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        if method == RETRYING {
            return vec![self.retrying(params)];
        }
        let read = told(method, params).map(|(session, update)| Told::Update {
            session,
            routed: false,
            update,
        });
        read.into_iter().collect()
    }
}

pub struct MistralVibe;

impl Agent for MistralVibe {
    fn id(&self) -> &'static str {
        "mistral-vibe"
    }
    fn name(&self) -> &'static str {
        "Mistral Vibe"
    }
    fn binary(&self) -> &'static str {
        "vibe-acp"
    }
    fn args(&self) -> &'static [&'static str] {
        &[]
    }
    // It starts by accepting edits.
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("ask", None, "auto-approve"))
    }
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::<Attempts>::default()
    }
    fn failure(&self, error: &RpcError) -> Option<Failure> {
        (error.code == LIMIT)
            .then(|| Failure::usage_limit(&error.message, None).with_code(error.code.to_string()))
    }
}
