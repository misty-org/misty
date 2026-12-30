//! Decides what an agent may do, from the person's mode, rules and folders. When it can't say, the agent asks the person.

use misty_agents::engine::gate::{GateAsk, GateVerdict};
use serde_json::{json, Value};

use super::{ask_later, shown, Shown};
use crate::agents::run_control::tool_policy::RunFacts;
use crate::engines::ticket_start::{runtime_store, writable_roots};
use crate::engines::{acp_core, claude_core, codex_core, folder_answers, gate_policy, runs};
use misty_agents::engine::EngineKind;

pub(super) fn decide(ticket: &str, number: u64, raw: &str) {
    let (ticket, asked) = (ticket.to_owned(), serde_json::from_str::<GateAsk>(raw).ok());
    tauri::async_runtime::spawn(async move {
        let verdict = match (shown(&ticket), asked) {
            (Some(one), Some(asked)) => verdict(&one, asked).await,
            _ => GateVerdict::Ask,
        };
        ask_later(json!({
            "ask": "verdict",
            "id": ticket,
            "number": number,
            "verdict": verdict,
        }));
    });
}

fn closed_server(kind: EngineKind, ask: &GateAsk) -> Option<String> {
    let hint = ask
        .input
        .pointer("/_meta/serverName")
        .or_else(|| ask.input.pointer("/_meta/mcpServer"))
        .and_then(Value::as_str);
    crate::engines::mcp_manage::check_disabled_mcp_tool(
        &runtime_store()?,
        kind.id(),
        &ask.tool,
        hint,
    )
}

async fn judged(
    facts: &RunFacts,
    one: &Shown,
    ask: &GateAsk,
    touches: gate_policy::Touches,
) -> GateVerdict {
    let Some(db) = runtime_store() else {
        return GateVerdict::Ask;
    };
    let paths = match touches {
        gate_policy::Touches::Paths(paths) => paths,
        gate_policy::Touches::Unknown => Vec::new(),
    };
    crate::agents::run_control::auto_judge::evaluate_engine_gate(
        &db,
        facts,
        &one.folder,
        one.kind.id(),
        ask,
        paths,
    )
    .await
}

/// A turn that began before this app did is still being read when its agent asks.
async fn request_of(ticket: &str) -> Option<Value> {
    for _ in 0..50 {
        if let Some(body) = runs::request_of(ticket) {
            return Some(body);
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    None
}

async fn verdict(one: &Shown, ask: GateAsk) -> GateVerdict {
    let Some(body) = request_of(&one.ticket).await else {
        return GateVerdict::Ask;
    };
    let own_roots = writable_roots(&one.ticket, Some(one.folder.clone().into()));
    let facts = RunFacts::of_request(&one.ticket, &body);
    let folder = std::path::Path::new(&one.folder);
    let (reach, roots) = match folder_answers::now(&one.ticket, folder, &own_roots) {
        Ok(answers) => answers,
        Err(error) => return GateVerdict::Deny(error),
    };
    let (kind, touches) = match one.kind {
        EngineKind::Claude => claude_core::touches(&ask),
        EngineKind::Codex => codex_core::touches(&ask),
        EngineKind::Acp(_) => acp_core::touches(&ask),
    };
    if let Some(why) = folder_answers::refusal(&reach, kind, &touches, folder) {
        return GateVerdict::Deny(why);
    }
    if let Some(reason) = closed_server(one.kind, &ask) {
        return GateVerdict::Deny(reason);
    }
    let verdict = match one.kind {
        EngineKind::Claude => claude_core::decide(&ask, &facts, &one.ticket),
        EngineKind::Codex => codex_core::verdict(facts.mode_kind(), facts.planning, &ask, &roots),
        EngineKind::Acp(_) => acp_core::verdict(&ask, &roots, facts.planning),
    };
    if verdict == GateVerdict::Ask && facts.auto_judge && !facts.planning && !facts.is_bot {
        return judged(&facts, one, &ask, touches).await;
    }
    verdict
}
