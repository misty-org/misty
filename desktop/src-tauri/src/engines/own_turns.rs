//! Turns that went on or ended while no window was open: those a chat ran by itself, and those that were still at work
//! when Misty closed. A window follows one that still runs, and gets one that is over from what the background program
//! wrote down. Both then look like any other run.

use std::collections::HashMap;

use misty_agents::engine::output::{EngineOutput, TerminalOutcome, TurnStatus};
use misty_agents::engine::{ItemId, TurnId};
use misty_core::protocol::agent_runs::OwnChatTurn;
use misty_core::protocol::{ClientMessage, EngineInfo, Reply};
use serde::Serialize;
use serde_json::json;

use super::item_projection::{Payload, Projector};
use super::{bridge, live_runs, runs};

#[derive(Debug, Serialize)]
pub(crate) struct Shown {
    #[serde(flatten)]
    turn: OwnChatTurn,
    /// Whether a window can follow it now. One that only just started can't be followed yet.
    ready: bool,
}

/// An agent that goes on after its background work ended calls that part of the turn `run+1`.
fn base(turn: &str) -> &str {
    turn.split('+').next().unwrap_or(turn)
}

/// What one turn said, out of everything its agent said. A step that changed many times is only there as it was in the
/// end.
fn said_in(raw: &[String], run: &str) -> Vec<EngineOutput> {
    let mut kept: Vec<Option<EngineOutput>> = Vec::new();
    let mut steps: HashMap<ItemId, usize> = HashMap::new();
    let mut open = false;
    for output in raw
        .iter()
        .filter_map(|line| serde_json::from_str::<EngineOutput>(line).ok())
    {
        match &output {
            EngineOutput::ItemUpserted(item) => {
                if base(item.turn_id.as_str()) != run {
                    continue;
                }
                open = true;
                if let Some(&at) = steps.get(&item.id) {
                    let step = item.id.clone();
                    // The whole step holds what was added to it before.
                    for later in &mut kept[at + 1..] {
                        if matches!(later, Some(EngineOutput::ItemDelta(delta)) if delta.item_id == step)
                        {
                            *later = None;
                        }
                    }
                    kept[at] = Some(output);
                    continue;
                }
                steps.insert(item.id.clone(), kept.len());
            }
            EngineOutput::ItemDelta(delta) if !steps.contains_key(&delta.item_id) => continue,
            EngineOutput::ItemDelta(_) => {}
            EngineOutput::TurnUpdated(turn) => {
                let own = base(turn.turn_id.as_str()) == run;
                open = own && turn.status != TurnStatus::Starting;
                if !own {
                    continue;
                }
            }
            EngineOutput::Terminal(end) => {
                if base(end.turn_id.as_str()) != run {
                    continue;
                }
                open = false;
            }
            _ if !open => continue,
            _ => {}
        }
        kept.push(Some(output));
    }
    kept.into_iter().flatten().collect()
}

#[derive(Debug, PartialEq)]
enum End {
    Done,
    Failed(String),
    Stopped,
}

fn end_in(said: &[EngineOutput]) -> Option<End> {
    said.iter().rev().find_map(|output| match output {
        EngineOutput::Terminal(end) => Some(match &end.outcome {
            TerminalOutcome::Completed => End::Done,
            TerminalOutcome::Failed { failure } => End::Failed(failure.message.clone()),
            TerminalOutcome::Interrupted | TerminalOutcome::Cancelled => End::Stopped,
        }),
        _ => None,
    })
}

/// How a turn ended when it was cut off before its agent said so.
fn end_of(state: &str) -> Option<End> {
    match state {
        "done" => Some(End::Done),
        "failed" => Some(End::Failed("The agent stopped before it finished.".into())),
        "stopped" => Some(End::Stopped),
        _ => None,
    }
}

/// When its agent said the last thing with a time on it.
fn ended_at(said: &[EngineOutput]) -> Option<i64> {
    said.iter()
        .filter_map(|output| match output {
            EngineOutput::TurnUpdated(turn) => turn.ended_at_ms,
            EngineOutput::ItemUpserted(item) => item.completed_at_ms.or(item.started_at_ms),
            _ => None,
        })
        .max()
}

fn steps_of(said: &[EngineOutput], run: &str) -> Vec<Payload> {
    let mut projector = Projector::default();
    projector.expect_turn(&TurnId::from(run));
    said.iter()
        .flat_map(|output| projector.project_with_items(output))
        // How it ended is said once, at the end.
        .filter(|step| !matches!(step.kind, "done" | "error"))
        .collect()
}

fn hold(turn: &OwnChatTurn, engine: &str, account: &str, folder: &str) {
    let body = json!({
        "account": account,
        "conversation_id": turn.session_id,
        "prompt": turn.prompt,
        "engine": { "id": engine },
    });
    runs::adopt(
        &turn.run_id,
        body,
        engine,
        account,
        &turn.session_id,
        folder,
    );
}

/// Its run was registered by the background program, which also answers its tools, so the app never registers it again.
fn follow(info: &EngineInfo, turn: &OwnChatTurn, account: &str) {
    let folder = info
        .folder
        .as_ref()
        .map_or_else(|| turn.folder.clone(), |at| at.to_string_lossy().into());
    hold(turn, &info.engine, account, &folder);
    if info.run_id != turn.run_id {
        bridge::redirect(&info.run_id, &turn.run_id);
    }
    bridge::open_theirs(&turn.run_id);
    let info = EngineInfo {
        account: account.to_owned(),
        ..info.clone()
    };
    live_runs::adopt(&info, &turn.run_id, &turn.session_id, &folder, true);
}

/// Tells a run what was said in it, and that it is over.
fn replay(run: &str, said: &[EngineOutput], end: End) {
    bridge::tell(run, steps_of(said, run));
    let at = ended_at(said);
    match end {
        End::Done => bridge::was_over(run, Ok(()), false, at),
        End::Failed(why) => bridge::was_over(run, Err(why), false, at),
        End::Stopped => bridge::was_over(run, Ok(()), true, at),
    }
}

fn known(run_id: &str) -> bool {
    let follow = crate::agents::run_control::local_runs::read_follow(run_id);
    serde_json::to_value(follow).is_ok_and(|follow| follow["state"] != "missing")
}

async fn request(message: ClientMessage) -> Option<Reply> {
    crate::host::current().ok()?.request(message).await.ok()
}

/// Closes an agent that waits for nothing. It would answer the chat's next turn without what a window adds to the chat
/// meanwhile. One that still works on something in the background stays.
async fn close_idle(session: &str) {
    let Ok(call) = serde_json::to_string(&misty_agents::engine::hosted::Call::Background) else {
        return;
    };
    let session = session.to_owned();
    let asked = ClientMessage::EngineCall {
        session: session.clone(),
        call,
    };
    if let Some(Reply::Engine(pending)) = request(asked).await {
        if pending == "0" {
            request(ClientMessage::EngineClose { session }).await;
        }
    }
}

/// Makes these turns ready for a window to follow by their run, and says which are.
pub(crate) async fn show(turns: Vec<OwnChatTurn>, account: &str) -> Vec<Shown> {
    if turns.is_empty() {
        return Vec::new();
    }
    // Two windows may ask at once, and a turn is only told once.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let open = match request(ClientMessage::EngineList).await {
        Some(Reply::Engines(open)) => open,
        _ => Vec::new(),
    };
    let mut shown = Vec::with_capacity(turns.len());
    for turn in turns {
        let running = open
            .iter()
            .find(|info| info.open_turn.as_deref().map(base) == Some(turn.run_id.as_str()));
        let ready = if let Some(info) = running {
            if !known(&turn.run_id) {
                follow(info, &turn, account);
            }
            true
        } else if known(&turn.run_id) {
            true
        } else {
            let raw = crate::host::journal::outputs_of(&turn.run_id).await;
            let said = said_in(&raw, &turn.run_id);
            let end = end_in(&said).or_else(|| end_of(&turn.state));
            end.is_some_and(|end| {
                hold(&turn, &turn.engine, account, &turn.folder);
                bridge::open_theirs(&turn.run_id);
                replay(&turn.run_id, &said, end);
                true
            })
        };
        for idle in open.iter().filter(|info| {
            info.open_turn.is_none()
                && (info.session == turn.session_id || info.run_id == turn.run_id)
        }) {
            close_idle(&idle.session).await;
        }
        shown.push(Shown { turn, ready });
    }
    shown
}

/// The last turn of everything an agent said, when it ended.
fn last_ended(raw: &[String]) -> Option<String> {
    raw.iter().rev().find_map(
        |line| match serde_json::from_str::<EngineOutput>(line).ok()? {
            EngineOutput::Terminal(end) => Some(base(end.turn_id.as_str()).to_owned()),
            _ => None,
        },
    )
}

/// Shows the turn an agent ended while Misty was closed. Its window would otherwise take it for one that was cut off.
pub(crate) async fn show_ended(info: &EngineInfo) {
    let Some(body) = super::hosted::body_of(info) else {
        return;
    };
    let raw = crate::host::journal::outputs_of(&info.run_id).await;
    let Some(run) = last_ended(&raw).filter(|run| !known(run)) else {
        return;
    };
    let said = said_in(&raw, &run);
    let Some(end) = end_in(&said) else {
        return;
    };
    let folder = info
        .folder
        .as_ref()
        .map(|at| at.to_string_lossy().into_owned())
        .unwrap_or_default();
    let conversation = body["conversation_id"].as_str().unwrap_or("").to_owned();
    runs::adopt(
        &run,
        body,
        &info.engine,
        &info.account,
        &conversation,
        &folder,
    );
    if info.run_id != run {
        bridge::redirect(&info.run_id, &run);
    }
    bridge::open(&run, false);
    replay(&run, &said, end);
}

#[cfg(test)]
#[path = "own_turns_tests.rs"]
mod tests;
