//! What the app does itself and a page has a say about: the person's files and projects, starting agents, and the look
//! of Misty. The background program holds the permissions documents, so it decides, and asks the owner when it has to.

use serde_json::{json, Value};

use super::{
    local_tools::LocalToolOutcome,
    tool_gate::rejected,
    tool_policy::{action_of, gate_params, text, RunFacts, MOST_CHECKED},
};
use crate::engines::agent_host::{self, Missed};
use misty_agents::tools::Page;
use misty_core::protocol::agent_runs::{AgentAnswer, AgentReads};

const NOT_CHECKED: &str =
    "Misty couldn't check whether the owner allows this, so nothing was done. Try it again.";

/// A step of the app's own, as the shared catalog names it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Step {
    pub(super) action: String,
    pub(super) arguments: Value,
    /// The page that has a say.
    pub(super) page: Page,
}

pub(super) enum Checked {
    /// No page has a say, or no account is signed in so no permissions document applies. The app decides.
    Here,
    Refused(LocalToolOutcome, AgentReads),
    /// `approved` when the owner was asked and said yes to this.
    Allowed {
        approved: bool,
        reads: AgentReads,
    },
}

/// The paths a files tool is about, as one text for the owner to read.
fn paths(input: &Value) -> String {
    input["paths"].as_array().map_or_else(
        || text(input, "path").to_owned(),
        |paths| {
            let paths: Vec<_> = paths.iter().filter_map(Value::as_str).collect();
            paths.join(", ")
        },
    )
}

fn files(action: &str, input: &Value) -> (&'static str, Value) {
    match action {
        "places" => ("places", json!({})),
        "list" => ("list", json!({ "path": paths(input) })),
        "search" | "search_content" => ("read", json!({ "path": text(input, "folder") })),
        "info" | "stat" | "read" | "glob" | "grep" | "reveal" | "history" => {
            ("read", json!({ "path": paths(input) }))
        }
        "move" => (
            "move",
            json!({ "from": text(input, "from"), "to": text(input, "to") }),
        ),
        "copy" => (
            "move",
            json!({ "from": paths(input), "to": text(input, "to") }),
        ),
        "rename" => (
            "move",
            json!({ "from": paths(input), "to": text(input, "name") }),
        ),
        "trash" | "delete" => ("trash", json!({ "path": paths(input) })),
        "zip" | "extract" if !text(input, "to").is_empty() => {
            ("write", json!({ "path": text(input, "to"), "content": "" }))
        }
        "edit" => (
            "write",
            json!({ "path": text(input, "path"), "content": text(input, "newText") }),
        ),
        _ => (
            "write",
            json!({ "path": paths(input), "content": text(input, "content") }),
        ),
    }
}

fn shown(text: &str) -> String {
    misty_agents::engine::redact::clip(
        &misty_agents::engine::redact::redact_secrets(text.trim()),
        MOST_CHECKED,
    )
}

/// The agents a call starts. `why` is the app's own question about it, so that the owner reads both in one.
fn agents(input: &Value, why: &str) -> Value {
    let one = std::slice::from_ref(input);
    let tasks = input["tasks"].as_array().map_or(one, Vec::as_slice);
    let first = |task: &Value, names: &[&str]| {
        names
            .iter()
            .map(|name| text(task, name).trim().to_owned())
            .find(|found| !found.is_empty())
            .unwrap_or_default()
    };
    let tasks: Vec<_> = tasks
        .iter()
        .take(3)
        .map(|task| {
            let goal = first(task, &["goal", "spec", "body", "task"]);
            let context = text(task, "context").trim();
            let title = if why.is_empty() {
                first(task, &["taskTitle", "displayName"])
            } else {
                why.to_owned()
            };
            let title = if title.is_empty() {
                misty_agents::engine::redact::clip(shown(&goal).lines().next().unwrap_or(""), 120)
            } else {
                title
            };
            json!({
                "agent": first(task, &["engine"]),
                "title": title,
                "task": shown(&format!("{goal}\n\n{context}")),
            })
        })
        .collect();
    json!({ "tasks": tasks })
}

/// The step in the shared catalog that a tool of the app's own stands for, when a page has a say about it.
pub(super) fn step_of(name: &str, input: &Value, folder: &str, why: &str) -> Option<Step> {
    let starts_agents = || ("agents", "start", agents(input, why));
    let (domain, action, given) = if let Some(action) = name.strip_prefix("files.") {
        let (action, given) = files(action, input);
        ("files", action, given)
    } else if name == "agent.delegate" {
        starts_agents()
    } else if name == "agent.orchestration" {
        match action_of(input) {
            "dispatch" | "worker-start" => starts_agents(),
            "send" if input["followUp"] == true => starts_agents(),
            _ => return None,
        }
    } else {
        let domain = name.strip_prefix("app.misty.")?;
        let action = match (domain, action_of(input)) {
            ("forge", "pr_create") => "pr_create_draft",
            ("forge", "pr_review") => "issue_comment",
            ("worktree", "settle") => "create",
            (_, action) => action,
        };
        (domain, action, input.clone())
    };
    let spec = misty_agents::tools::lookup(domain, action)?;
    let arguments = gate_params(spec, &given, folder);
    let page = misty_agents::tools::need_of(domain, action, &arguments)?.page;
    Some(Step {
        action: spec.full_name(),
        arguments,
        page,
    })
}

pub(super) fn answered(answer: Result<AgentAnswer, Missed>, signed_in: bool) -> Checked {
    match answer {
        Ok(answer) if answer.allowed => Checked::Allowed {
            approved: answer.approved,
            reads: answer.reads,
        },
        Ok(answer) => {
            let why = answer.result["content"][0]["text"]
                .as_str()
                .filter(|why| !why.trim().is_empty())
                .unwrap_or("The owner's permissions don't allow this.");
            Checked::Refused(rejected("not_allowed", why.to_owned()), answer.reads)
        }
        Err(Missed::NotReady(_)) if !signed_in => Checked::Here,
        Err(Missed::NotReady(_) | Missed::Unanswered(_)) => Checked::Refused(
            rejected("not_checked", NOT_CHECKED.to_owned()),
            AgentReads::default(),
        ),
    }
}

/// Asks the background program about a step, with what the run read from outside in the app.
pub(super) async fn check(
    facts: &RunFacts,
    call_id: &str,
    step: Option<&Step>,
    read_outside: Vec<String>,
) -> Checked {
    let Some(step) = step else {
        return Checked::Here;
    };
    let signed_in = !facts.account.trim().is_empty()
        || crate::host::signed_account().is_some_and(|account| !account.trim().is_empty());
    answered(
        agent_host::check(
            &facts.run_id,
            call_id,
            &step.action,
            step.arguments.clone(),
            read_outside,
        )
        .await,
        signed_in,
    )
}

#[cfg(test)]
#[path = "page_check_tests.rs"]
mod tests;
