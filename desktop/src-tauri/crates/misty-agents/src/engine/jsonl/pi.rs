//! Pi has no approvals of its own. Misty loads a small extension that holds each tool until it hears
//! back, and answers it from here.

use serde_json::{json, Value};

use super::State;
use crate::engine::acp::client_policy;
use crate::engine::adapter::RequestAnswer;
use crate::engine::approvals::{
    declined_message, ApprovalAnswer, ApprovalDecision, ApprovalOption, AskContext, Grant,
    GrantScope, OptionKind, RequestKind,
};
use crate::engine::gate::{GateAsk, GateVerdict};
use crate::engine::ids::{derive_request_id, ItemId, RequestId};
use crate::engine::items::{Item, ItemBody, ItemStatus};
use crate::engine::output::{EngineOutput, TurnRecord, TurnStatus};

pub const EXTENSION: &str = include_str!("pi_approvals.ts");
/// The command the extension adds, which shows that Pi really loaded it.
pub const READY: &str = "misty-approvals";
const TITLE: &str = "misty-approval";
const ALLOW: &str = "allow";

pub enum Effect {
    Out(EngineOutput),
    Write(String),
    Gate { native: String, ask: Box<GateAsk> },
    Granted(Grant),
    Abort,
}

/// One tool Pi is holding, from its question until Misty answers.
#[derive(Clone, Debug)]
pub struct Held {
    call: Value,
    kind: RequestKind,
    rule: Option<String>,
}

fn reply(native: &str, answer: &str) -> String {
    json!({ "type": "extension_ui_response", "id": native, "value": answer }).to_string()
}

fn cancelled(native: &str) -> String {
    json!({ "type": "extension_ui_response", "id": native, "cancelled": true }).to_string()
}

/// Describes a Pi tool the way the shared folder checks read one.
fn call_of(asked: &Value) -> Value {
    let tool = asked["tool"].as_str().unwrap_or("tool");
    let mut input = asked["input"].clone();
    let kind = match tool {
        "read" => "read",
        "grep" | "find" | "ls" => "search",
        "edit" | "write" => "edit",
        "bash" => "execute",
        _ => "other",
    };
    // Without a path these look through the chat's own folder.
    if kind == "search" && input.is_object() && input["path"].is_null() {
        input["path"] = json!(".");
    }
    let detail = match kind {
        "execute" => input["command"].as_str(),
        "read" | "edit" => input["path"].as_str(),
        _ => None,
    };
    let title = match (kind, detail) {
        ("execute", Some(command)) => command.to_owned(),
        (_, Some(path)) => format!("{tool} {path}"),
        _ => tool.to_owned(),
    };
    json!({ "toolCallId": asked["id"], "title": title, "kind": kind, "rawInput": input })
}

fn options() -> Vec<ApprovalOption> {
    let option = |id: &str, label: &str, kind| ApprovalOption {
        id: id.to_owned(),
        label: label.to_owned(),
        kind,
        warning: None,
    };
    vec![
        option("allow", "Allow", OptionKind::AllowOnce),
        option("deny", "Deny", OptionKind::RejectOnce),
    ]
}

impl State {
    fn ask_context(&self, held: &Held) -> AskContext {
        AskContext {
            engine: self.kind,
            thread: self.thread.clone(),
            channel: String::new(),
            member: String::new(),
            kind: held.kind,
            rule: held.rule.clone(),
            misty_tool: false,
        }
    }

    /// A question from Pi. Only Misty's own extension is answered; the rest are turned down.
    pub fn pi_asks(&mut self, value: &Value) -> Vec<Effect> {
        let native = value["id"].as_str().unwrap_or("");
        let method = value["method"].as_str().unwrap_or("");
        if !matches!(method, "select" | "confirm" | "input" | "editor") {
            return Vec::new();
        }
        let asked = value["placeholder"]
            .as_str()
            .filter(|_| method == "input" && value["title"] == TITLE)
            .and_then(|text| serde_json::from_str::<Value>(text).ok());
        let (Some(asked), Some(turn)) = (asked, self.open_turn().cloned()) else {
            return vec![Effect::Write(cancelled(native))];
        };
        let call = call_of(&asked);
        let held = Held {
            kind: client_policy::request_kind(&call),
            rule: client_policy::rule_of(&call),
            call: call.clone(),
        };
        if self.grants.find(&self.ask_context(&held)).is_some() {
            return vec![Effect::Write(reply(native, ALLOW))];
        }
        let ask = Box::new(GateAsk {
            engine: self.kind,
            thread: self.thread.clone(),
            turn,
            kind: held.kind,
            tool: asked["tool"].as_str().unwrap_or("tool").to_owned(),
            input: call,
            rule: held.rule.clone(),
            plan_approved: false,
        });
        self.held.insert(native.to_owned(), held);
        vec![Effect::Gate {
            native: native.to_owned(),
            ask,
        }]
    }

    pub fn pi_verdict(&mut self, native: &str, verdict: GateVerdict, now_ms: i64) -> Vec<Effect> {
        let Some(held) = self.held.get(native).cloned() else {
            return Vec::new();
        };
        match verdict {
            GateVerdict::Allow => {
                self.held.remove(native);
                vec![Effect::Write(reply(native, ALLOW))]
            }
            GateVerdict::Deny(message) => {
                self.held.remove(native);
                vec![Effect::Write(reply(native, &message))]
            }
            GateVerdict::Ask => self.show_card(native, &held, now_ms),
        }
    }

    fn show_card(&mut self, native: &str, held: &Held, now_ms: i64) -> Vec<Effect> {
        let thread = self.thread.clone();
        let Some(turn) = self.turn.as_mut().filter(|turn| !turn.terminal_sent) else {
            self.held.remove(native);
            return vec![Effect::Write(cancelled(native))];
        };
        let ordinal = turn.alloc_ordinal();
        let request = derive_request_id(&turn.id, Some(native), ordinal);
        let target = held.call["toolCallId"]
            .as_str()
            .and_then(|tool| turn.tools.get(tool))
            .map(|item| item.id.clone());
        let mut item = Item::new(
            ItemId::from(format!("{}:approval:{native}", turn.id)),
            thread,
            turn.id.clone(),
            ordinal,
            ItemBody::ApprovalRequest {
                request_id: request.clone(),
                kind: held.kind,
                prompt: held.call["title"]
                    .as_str()
                    .unwrap_or("Use a tool")
                    .to_owned(),
                reason: None,
                options: options(),
                target_item: target,
                action: None,
                answer: None,
            },
        );
        item.status = ItemStatus::Waiting;
        item.started_at_ms = Some(now_ms);
        let shown = EngineOutput::upserted(&item);
        turn.approvals.insert(native.to_owned(), item);
        vec![Effect::Out(shown), Effect::Out(self.waiting_record())]
    }

    /// The turn as it stands: waiting while a card is open, running once none is.
    fn waiting_record(&self) -> EngineOutput {
        let turn = self.turn.as_ref().expect("a card belongs to a turn");
        let open = turn
            .approvals
            .values()
            .find(|item| item.status == ItemStatus::Waiting)
            .and_then(|item| item.body.request_id())
            .cloned();
        let mut record = TurnRecord::new(
            self.thread.clone(),
            turn.id.clone(),
            Some(turn.sender.clone()),
        );
        record.status = if open.is_some() {
            TurnStatus::Waiting
        } else {
            TurnStatus::Running
        };
        record.waiting_on = open;
        record.started_at_ms = Some(turn.started_at_ms);
        EngineOutput::TurnUpdated(record)
    }

    pub fn pi_answer(
        &mut self,
        request: &RequestId,
        answer: RequestAnswer,
        now_ms: i64,
    ) -> Option<Vec<Effect>> {
        let RequestAnswer::Approval(decision) = answer else {
            return None;
        };
        let turn = self.turn.as_mut()?;
        let by_user = turn.sender.clone();
        let (native, item) = turn.approvals.iter_mut().find(|(_, item)| {
            item.status == ItemStatus::Waiting && item.body.request_id() == Some(request)
        })?;
        let native = native.clone();
        if let ItemBody::ApprovalRequest { answer, .. } = &mut item.body {
            *answer = Some(ApprovalAnswer {
                decision: decision.clone(),
                by_user,
                at_ms: now_ms,
            });
        }
        item.finish(ItemStatus::Completed, now_ms);
        let mut out = vec![Effect::Out(EngineOutput::upserted(item))];
        let held = self.held.remove(&native)?;
        let said = if decision.allows() {
            ALLOW.to_owned()
        } else {
            declined_message(decision.note())
        };
        out.push(Effect::Write(reply(&native, &said)));
        let context = self.ask_context(&held);
        if let Some(grant) = self.grants.record(&context, &decision, now_ms) {
            if grant.scope == GrantScope::Always {
                out.push(Effect::Granted(grant));
            }
        }
        if decision == ApprovalDecision::Cancel {
            self.mark_stopped();
            out.push(Effect::Abort);
        }
        out.push(Effect::Out(self.waiting_record()));
        Some(out)
    }

    /// Lets go of every tool still held, so Pi can stop.
    pub fn pi_let_go(&mut self) -> Vec<String> {
        self.held
            .drain()
            .map(|(native, _)| cancelled(&native))
            .collect()
    }
}
