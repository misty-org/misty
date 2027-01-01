use crate::starts::modes::ModeKind;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunFacts {
    pub run_id: String,
    pub account: String,
    pub agent_id: String,
    pub task_id: String,
    pub mode_id: String,
    pub accepts_edits: bool,
    pub auto_judge: bool,
    pub bypass: bool,
    pub planning: bool,
    pub person_prompt: String,
    pub parent_run_id: String,
    pub nested_worker_max_depth: Option<usize>,
    pub engine: bool,
    pub buddy: bool,
    pub conversation_id: String,
    pub is_bot: bool,
}

impl RunFacts {
    pub fn of_request(run_id: &str, body: &Value) -> Self {
        let text = |name: &str| {
            body.get(name)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let delegated = !text("delegated_from").is_empty() || !text("parent_run_id").is_empty();
        let mode = super::engine_modes::of_request(body);
        let kind = mode.map(|mode| mode.kind);
        let is_bot = body["is_bot"].as_bool() == Some(true)
            || body["caller"].as_str() == Some("bot")
            || body["bot_id"]
                .as_str()
                .is_some_and(|id| !id.trim().is_empty())
            || matches!(
                body["trigger"].as_str(),
                Some("bot" | "bot_schedule" | "automation")
            );
        Self {
            run_id: run_id.to_owned(),
            account: text("account"),
            agent_id: text("agent_id"),
            task_id: text("task_id"),
            mode_id: mode.map(|mode| mode.id.to_owned()).unwrap_or_default(),
            // Auto (judge) mode must NOT set accepts_edits: true so MCP file writes/edits
            // always reach auto_judge::evaluate (enforcing guardrails & plain-language rules).
            accepts_edits: matches!(kind, Some(ModeKind::Edits | ModeKind::NoAsking)),
            auto_judge: kind == Some(ModeKind::Auto),
            bypass: kind == Some(ModeKind::NoAsking),
            planning: kind == Some(ModeKind::Plans),
            person_prompt: if delegated {
                String::new()
            } else {
                text("prompt")
            },
            parent_run_id: text("parent_run_id"),
            // Set by the local desktop when launching the CLI, never by a tool argument.
            nested_worker_max_depth: body["engine"]["nested_worker_max_depth"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n > 0),
            conversation_id: text("conversation_id"),
            engine: body["engine"]["id"]
                .as_str()
                .is_some_and(|id| !id.is_empty()),
            buddy: body["buddy"].as_bool() == Some(true),
            is_bot,
        }
    }

    pub fn mode_kind(&self) -> ModeKind {
        if self.planning {
            ModeKind::Plans
        } else if self.bypass {
            ModeKind::NoAsking
        } else if self.auto_judge {
            ModeKind::Auto
        } else if self.accepts_edits {
            ModeKind::Edits
        } else {
            ModeKind::Asks
        }
    }
}

pub fn text<'a>(input: &'a Value, name: &str) -> &'a str {
    input.get(name).and_then(Value::as_str).unwrap_or("")
}
