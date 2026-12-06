#![allow(dead_code)]

mod artifact_specs;
mod capabilities;
mod catalog;
mod catalog_schemas;
mod collaboration;
mod go_text;
mod history;
mod request;
mod request_parts;
mod system;
mod user_prompt;

#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub(crate) use catalog::{run_catalog, CatalogInputs};
#[allow(unused_imports)]
pub(crate) use history::kept_notes;
#[allow(unused_imports)]
pub(crate) use request::{AgentIdentity, PlanState, ResolvedContext, RunRequest};

use go_text::single_spaced;
use history::summary_request;
use system::invocation_system;
use user_prompt::user_prompt;

const DEFAULT_CONTEXT_WINDOW: i64 = 128_000;
const ORDINARY_TURN_LIMIT: i64 = 20;
const AGENT_TURN_LIMIT: i64 = 120;
const MAX_EVAL_TURN_LIMIT: i64 = 200;
const NEW_CONVERSATION_TITLE: &str = "New conversation";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BuiltPrompt {
    pub(crate) system: String,
    pub(crate) prompt: String,
    pub(crate) title_prompt: String,
    pub(crate) summary_request: Option<(String, String)>,
    pub(crate) model_turn_limit: Option<i64>,
    pub(crate) context_window_tokens: Option<i64>,
}

fn opening_title(prompt: &str) -> String {
    let title = single_spaced(prompt);
    if title.is_empty() {
        return NEW_CONVERSATION_TITLE.to_owned();
    }
    const MAX_TITLE: usize = 64;
    if title.chars().count() > MAX_TITLE {
        return format!("{}…", title.chars().take(MAX_TITLE).collect::<String>());
    }
    title
}

fn title_prompt(request: &RunRequest) -> String {
    if request.conversation_id.is_empty()
        || request.prompt.is_empty()
        || (request.trigger != "message" && request.trigger != "selection")
    {
        return String::new();
    }
    let keeps_placeholder = request.conversation_title.as_ref().map_or(true, |title| {
        title == NEW_CONVERSATION_TITLE || *title == opening_title(&request.prompt)
    });
    if keeps_placeholder {
        request.prompt.clone()
    } else {
        String::new()
    }
}

fn turn_limit(request: &RunRequest) -> i64 {
    if matches!(request.execution_mode.as_str(), "agent" | "auto" | "team")
        && !request.task_id.is_empty()
        && !request.window_label.is_empty()
    {
        return AGENT_TURN_LIMIT;
    }
    if cfg!(debug_assertions) && request.eval_turn_limit > ORDINARY_TURN_LIMIT {
        return request.eval_turn_limit.min(MAX_EVAL_TURN_LIMIT);
    }
    ORDINARY_TURN_LIMIT
}

pub(crate) fn build_prompt(
    request: &RunRequest,
    tools: &[String],
    now_rfc3339: &str,
) -> BuiltPrompt {
    BuiltPrompt {
        system: format!(
            "{}{}",
            invocation_system(request, tools, now_rfc3339),
            collaboration::collaboration_instructions(request)
        ),
        prompt: user_prompt(request, DEFAULT_CONTEXT_WINDOW),
        title_prompt: title_prompt(request),
        summary_request: summary_request(request, DEFAULT_CONTEXT_WINDOW),
        model_turn_limit: Some(turn_limit(request)),
        context_window_tokens: Some(DEFAULT_CONTEXT_WINDOW),
    }
}
