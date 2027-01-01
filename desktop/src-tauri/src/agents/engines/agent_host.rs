//! What the app tells the host about an agent's run, and the news that isn't a ticket's: questions, the agents of a
//! thread and what they say to each other.

pub(crate) use misty_agents::starts::agent_host::*;
use misty_core::protocol::agent_runs::{read, AgentNotice};
use serde_json::{json, Value};

use super::tickets;
use crate::agents::run_control::tool_policy::RunFacts;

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
