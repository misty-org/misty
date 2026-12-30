//! What the app tells the host about an agent's run, the checks of what the app does itself for an agent, and the news
//! that isn't a ticket's: questions, the agents of a thread and what they say to each other.

use std::time::Duration;

use misty_core::protocol::agent_runs::{
    read, write, AgentAnswer, AgentCall, AgentNotice, AgentRun,
};
use misty_core::protocol::{ClientMessage, HostError, Reply};
use serde_json::{json, Value};

use super::tickets;
use crate::agents::run_control::tool_policy::RunFacts;

/// The owner may be asked, and has ten minutes to answer.
const CALL_LIMIT: Duration = Duration::from_secs(11 * 60);
const MOST_TITLE: usize = 80;

const NOT_NOW: &str = "Space tools aren't available right now.";
const OLD_HOST: &str =
    "Misty's background program is an older version. Space tools come back once it restarts.";
const NOT_ANSWERING: &str =
    "Misty's background program isn't answering, so nothing in a Space can be read or changed now.";
const NO_ANSWER: &str =
    "Misty's background program stopped answering, so it isn't known whether this happened. \
Look before you try it again.";

/// Why a check has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Missed {
    /// The run has no Space tools now, and nothing was done. The text is for the agent.
    NotReady(String),
    /// It was asked, and what became of it isn't known.
    Unanswered(String),
}

/// Why, in words the agent can pass on, for a check that was sent.
fn missed(error: HostError) -> Missed {
    match error {
        HostError::NotFound(_) => Missed::NotReady(NOT_NOW.to_owned()),
        HostError::Incompatible(_) | HostError::Unsupported(_) | HostError::NoHello => {
            Missed::NotReady(OLD_HOST.to_owned())
        }
        HostError::Gone | HostError::Timeout => Missed::Unanswered(NO_ANSWER.to_owned()),
        refused => Missed::Unanswered(refused.to_string()),
    }
}

/// Asks whether the run may do something that the app then does itself.
pub(crate) async fn check(
    run_id: &str,
    call_id: &str,
    action: &str,
    arguments: Value,
    read_outside: Vec<String>,
) -> Result<AgentAnswer, Missed> {
    let call = AgentCall {
        run_id: run_id.to_owned(),
        call_id: call_id.to_owned(),
        action: action.to_owned(),
        arguments,
        read_outside,
    };
    let hub = crate::host::current().map_err(Missed::NotReady)?;
    let client = hub.client().await.map_err(|error| match error {
        HostError::Gone | HostError::Timeout => Missed::NotReady(NOT_ANSWERING.to_owned()),
        error => missed(error),
    })?;
    let call = ClientMessage::AgentRunCheck { call: write(&call) };
    match client.request_within(call, CALL_LIMIT).await {
        Ok(Reply::Json(answer)) => {
            read(&answer).map_err(|_| Missed::Unanswered(NO_ANSWER.to_owned()))
        }
        Ok(_) => Err(Missed::Unanswered(NO_ANSWER.to_owned())),
        Err(error) => Err(missed(error)),
    }
}

fn title_of(body: &Value) -> String {
    let named = |name: &str| body[name].as_str().map(str::trim).filter(|s| !s.is_empty());
    let first = named("title")
        .or_else(|| named("prompt"))
        .and_then(|text| text.lines().find(|line| !line.trim().is_empty()))
        .unwrap_or("");
    misty_agents::engine::redact::clip(
        &misty_agents::engine::redact::redact_secrets(first.trim()),
        MOST_TITLE,
    )
}

/// Where the memory a chat starts with came from, kept with its request.
pub(super) const MEMORY_FROM: &str = "memory_from";

/// The run as the host keeps it: with what its agent is started with, so a turn that begins by itself is the same agent.
pub(super) fn run_of(
    facts: &RunFacts,
    body: &Value,
    folder: Option<std::path::PathBuf>,
    instructions: String,
) -> AgentRun {
    let engine = |name: &str| body["engine"][name].as_str().unwrap_or("").to_owned();
    let parent = [&body["parent_run_id"], &body["delegated_from"]]
        .into_iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|id| !id.is_empty())
        .unwrap_or("");
    AgentRun {
        run_id: facts.run_id.clone(),
        account: facts.account.clone(),
        session_id: facts.conversation_id.clone(),
        title: title_of(body),
        engine: engine("id"),
        mode: if facts.planning {
            "ask"
        } else if facts.bypass {
            "bypass"
        } else if facts.accepts_edits {
            "approved_ahead"
        } else {
            "ask"
        }
        .to_owned(),
        folder: folder.filter(|folder| !folder.as_os_str().is_empty()),
        parent_run_id: parent.to_owned(),
        space_ids: Vec::new(),
        model: engine("model"),
        effort: engine("effort"),
        instructions,
        buddy: facts.buddy,
        planning: facts.planning,
        browser: body["browser"].as_bool() == Some(true),
        space_id: crate::artifacts::tools::space_of(body).unwrap_or_default(),
        memory: body[MEMORY_FROM].clone(),
    }
}

/// Who a run is for. Buddy starts its runs without a window, so they don't say whose they are: the person who is signed
/// in here.
pub(super) fn facts_of(
    run_id: &str,
    body: &Value,
    signed: impl FnOnce() -> Option<String>,
) -> RunFacts {
    let mut facts = RunFacts::of_request(run_id, body);
    if facts.buddy {
        facts.account = signed().unwrap_or_default();
    }
    facts
}

fn asker(run_id: &str, question: &Value) -> RunFacts {
    match super::runs::request_of(run_id) {
        Some(body) => facts_of(run_id, &body, crate::host::signed_account),
        None => RunFacts {
            run_id: run_id.to_owned(),
            account: crate::host::signed_account().unwrap_or_default(),
            conversation_id: question["session_id"].as_str().unwrap_or("").to_owned(),
            ..RunFacts::default()
        },
    }
}

/// What the host tells about runs and agents.
pub(crate) fn noticed(notice: &str) {
    use crate::browser::agent_pages::action_confirm;
    let (Ok(notice), Some(app)) = (read::<AgentNotice>(notice), super::runs::app()) else {
        return;
    };
    match notice {
        AgentNotice::Question { run_id, question } => {
            action_confirm::show_kept(&app, &asker(&run_id, &question), &question);
        }
        AgentNotice::QuestionClosed { run_id, id } => {
            action_confirm::close_kept(&app, &asker(&run_id, &Value::Null).account, &id);
        }
        AgentNotice::ChatAgents { session_id } => {
            tickets::tell(json!({ "type": "chat_agents", "thread": session_id }));
        }
        AgentNotice::WakeEnded {
            session_id,
            message,
        } => tickets::tell(json!({
            "type": "wake_ended", "thread": session_id, "message": message,
        })),
        AgentNotice::CommEvent { account, event } => {
            crate::agents::comm_events::record_from_host(&app, &account, event);
        }
    }
}

#[cfg(test)]
#[path = "agent_host_tests.rs"]
mod tests;
