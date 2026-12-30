use serde_json::{json, Value};

use crate::engine::engine::AcpFlavor;
use crate::engine::items::Question;

use super::{agy, grok};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flavor(pub AcpFlavor);

pub enum Extension {
    Question {
        questions: Vec<Question>,
        context: Value,
    },
    Plan {
        markdown: String,
        native: String,
    },
    Decline(Value),
    None,
}

pub fn initialize_params() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "clientCapabilities": { "fs": { "readTextFile": true, "writeTextFile": true } },
    })
}

impl Flavor {
    pub fn initialize(self) -> Value {
        match self.0 {
            AcpFlavor::Agy | AcpFlavor::Omp => agy::initialization(initialize_params()),
            _ => initialize_params(),
        }
    }

    pub fn agent(self, initialized: &Value) -> Value {
        match self.0 {
            AcpFlavor::Agy => agy::mcp_capable(initialized),
            _ => initialized.clone(),
        }
    }

    pub fn advertises_steer(self, agent: &Value) -> bool {
        let caps = &agent["agentCapabilities"];
        let advertised = |value: &Value| !value.is_null() && value != &Value::Bool(false);
        advertised(&caps["sessionCapabilities"]["steer"])
            || advertised(&caps["promptCapabilities"]["steer"])
    }

    pub fn prefers_native_steer_rpc(self) -> bool {
        matches!(
            self.0,
            AcpFlavor::Devin
                | AcpFlavor::Agy
                | AcpFlavor::OpenCode
                | AcpFlavor::OpenRouter
                | AcpFlavor::HuggingFace
                | AcpFlavor::Generic
        )
    }

    pub fn resume_method(self, agent: &Value) -> &'static str {
        let agent = &agent["agentCapabilities"];
        let resumes = agent["sessionCapabilities"]["resume"].is_object();
        match self.0 {
            AcpFlavor::Agy => "session/resume",
            AcpFlavor::Droid | AcpFlavor::Dsh if resumes => "session/resume",
            _ if resumes && agent["loadSession"] != true => "session/resume",
            _ => "session/load",
        }
    }

    pub fn extension(self, method: &str, params: &Value) -> Extension {
        match (self.0, method) {
            (AcpFlavor::Grok, grok::ASK_METHOD) => {
                let questions = grok::questions(params);
                if questions.is_empty() {
                    Extension::Decline(json!({ "outcome": "cancelled" }))
                } else {
                    Extension::Question {
                        questions,
                        context: json!({ "kind": "grok" }),
                    }
                }
            }
            (AcpFlavor::Grok, method) if grok::is_exit_plan(method) => {
                let fallback = params["sessionId"].as_str().unwrap_or("plan").to_owned();
                let (markdown, native) = grok::plan_of(params, &fallback);
                Extension::Plan { markdown, native }
            }
            (AcpFlavor::Agy | AcpFlavor::Omp, "elicitation/create") => match agy::fields(params) {
                Some(fields) => Extension::Question {
                    questions: agy::questions(&fields),
                    context: json!({ "kind": "form", "fields": fields }),
                },
                None => Extension::Decline(json!({ "action": "decline" })),
            },
            // Qwen Code asks whether more messages are waiting. Misty keeps those in its own queue.
            (AcpFlavor::QwenCode, "craft/drainMidTurnQueue") => {
                Extension::Decline(json!({ "messages": [], "hasQueuedPrompt": false }))
            }
            (AcpFlavor::QwenCode, "_qwencode/start_turn") => {
                Extension::Decline(json!({ "accepted": true }))
            }
            (_, "elicitation/create") => Extension::Decline(json!({ "action": "decline" })),
            _ => Extension::None,
        }
    }

    pub fn question_answer(
        self,
        context: &Value,
        answers: Option<&Value>,
    ) -> Result<Value, &'static str> {
        match context["kind"].as_str() {
            Some("form") => agy::form_answer(&context["fields"], answers),
            _ => grok::question_answer(answers),
        }
    }

    pub fn plan_answer(self, approved: bool, note: Option<&str>) -> Value {
        grok::plan_answer(approved, note)
    }

    pub fn spawns_subagent(self, name: &str) -> bool {
        self.0 == AcpFlavor::Grok && grok::spawns_subagent(name)
    }

    pub fn subagent_runs_on(self, input: &Value) -> bool {
        self.0 == AcpFlavor::Grok && grok::subagent_in_background(input)
    }

    pub fn served(
        self,
        model: Option<String>,
        effort: Option<String>,
    ) -> (Option<String>, Option<String>) {
        match self.0 {
            AcpFlavor::Agy => agy::served(model, effort),
            _ => (model, effort),
        }
    }
}
