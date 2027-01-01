//! Pi has no approvals of its own. Misty loads a small extension that holds each tool until it hears
//! back, and answers it from here.

pub mod background;
pub mod steps;

use std::time::Duration;

use serde_json::{json, Value};

use crate::engine::approvals::{
    declined_message, once_only_options, only_once, ApprovalAnswer, ApprovalDecision,
    ApprovalOption, AskContext, Grant, GrantScope, OptionKind, RequestKind,
};
use crate::engine::capabilities::Capabilities;
use crate::engine::gate::{GateAsk, GateVerdict};
use crate::engine::harness::RequestAnswer;
use crate::engine::harness::{Provider, Trust};
use crate::engine::ids::{derive_request_id, ItemId, NativeRef, RequestId};
use crate::engine::items::{Item, ItemBody, ItemStatus, NoticeLevel, Question, QuestionOption};
use crate::engine::modes::{MistyMode, NativeMode};
use crate::engine::output::{EngineOutput, TurnRecord, TurnStatus};
use crate::engine::providers::acp::client_policy;
use crate::engine::providers::jsonl::translate::State;
use background::WAKE_WAIT;

pub const EXTENSION: &str = include_str!("approvals.ts");
/// The command the extension adds, which shows that Pi really loaded it.
pub const READY: &str = "misty-approvals";
const TITLE: &str = "misty-approval";
const ALLOW: &str = "allow";
const YES: &str = "Yes";
const NO: &str = "No";
const EMPTY: &str = "Empty value";
const AS_IS: &str = "Keep it as it is";

pub enum Effect {
    Out(EngineOutput),
    Write(String),
    Gate {
        native: String,
        ask: Box<GateAsk>,
        /// The person gave a lasting yes to this, so only the guard looks at it.
        granted: bool,
    },
    Granted(Grant),
    Abort,
    /// Pi stops waiting for this answer by itself.
    Expire {
        native: String,
        after: Duration,
    },
    /// Pi had this long to wake up after its last run in the background.
    NoWake {
        after: Duration,
    },
}

/// One tool Pi is holding, from its question until Misty answers.
#[derive(Clone, Debug)]
pub struct Held {
    call: Value,
    kind: RequestKind,
    rule: Option<String>,
    /// Why the guard holds it.
    wall: Option<String>,
}

/// What an extension asked the person, with the reply each choice stands for.
#[derive(Clone, Debug)]
pub struct Asked {
    question: String,
    choices: Vec<(String, Value)>,
    free_text: bool,
}

impl Asked {
    fn read(value: &Value) -> Option<(Self, Question)> {
        let text = |key: &str| value[key].as_str().unwrap_or("").trim();
        let option = |label: &str, preview: Option<&str>| QuestionOption {
            id: None,
            label: label.to_owned(),
            description: None,
            preview: preview.map(str::to_owned),
        };
        let method = value["method"].as_str()?;
        let (mut options, mut choices) = (Vec::new(), Vec::new());
        let mut detail = "";
        match method {
            "select" => {
                for raw in value["options"]
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_str)
                {
                    let label = if raw.trim().is_empty() { EMPTY } else { raw };
                    options.push(option(label, None));
                    choices.push((label.to_owned(), json!({ "value": raw })));
                }
                if options.is_empty() {
                    return None;
                }
            }
            "confirm" => {
                detail = text("message");
                for (label, confirmed) in [(YES, true), (NO, false)] {
                    options.push(option(label, None));
                    choices.push((label.to_owned(), json!({ "confirmed": confirmed })));
                }
            }
            "input" => detail = text("placeholder"),
            "editor" => {
                if let Some(before) = value["prefill"].as_str().filter(|text| !text.is_empty()) {
                    options.push(option(AS_IS, Some(before)));
                    choices.push((AS_IS.to_owned(), json!({ "value": before })));
                }
            }
            _ => return None,
        }
        let question = [text("title"), detail]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let question = if question.is_empty() {
            "Pi's extension is asking you something.".to_owned()
        } else {
            question
        };
        let free_text = matches!(method, "input" | "editor");
        let shown = Question {
            id: "answer".to_owned(),
            header: None,
            question: question.clone(),
            options,
            multiple: false,
            free_text,
        };
        let asked = Self {
            question,
            choices,
            free_text,
        };
        Some((asked, shown))
    }

    /// What to send Pi for the person's answer. `None` when they gave none.
    fn reply(&self, answers: &Value) -> Option<Value> {
        let answer = &answers[self.question.as_str()];
        let said = answer.as_str().or_else(|| answer[0].as_str())?;
        self.choices
            .iter()
            .find(|(label, _)| label == said)
            .map(|(_, reply)| reply.clone())
            .or_else(|| self.free_text.then(|| json!({ "value": said })))
    }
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
            kind: held.kind,
            rule: held.rule.clone(),
        }
    }

    /// A request from Pi. Only Misty's own extension asks to use a tool. What another one asks is a question
    /// for the person, and no answer to it lets a tool run.
    pub fn pi_asks(&mut self, value: &Value, now_ms: i64) -> Vec<Effect> {
        let native = value["id"].as_str().unwrap_or("");
        let method = value["method"].as_str().unwrap_or("");
        match method {
            "select" | "confirm" | "input" | "editor" => {}
            "notify" => {
                let level = match value["notifyType"].as_str() {
                    Some("warning") => NoticeLevel::Warning,
                    Some("error") => NoticeLevel::Error,
                    _ => NoticeLevel::Info,
                };
                let message = value["message"].as_str().unwrap_or("");
                let shown = self.pi_notice(level, message, now_ms);
                return shown.into_iter().map(Effect::Out).collect();
            }
            "setWidget" if value["widgetKey"] == "subagent-async" => {
                let (shown, may_wake) = self.pi_runs(&value["widgetLines"], now_ms);
                let mut effects: Vec<Effect> = shown.into_iter().map(Effect::Out).collect();
                if may_wake {
                    effects.push(Effect::NoWake { after: WAKE_WAIT });
                }
                return effects;
            }
            _ => return Vec::new(),
        }
        if method != "input" || value["title"] != TITLE {
            return self.pi_question(native, value, now_ms);
        }
        let asked = value["placeholder"]
            .as_str()
            .and_then(|text| serde_json::from_str::<Value>(text).ok());
        let (Some(asked), Some(turn)) = (asked, self.open_turn().cloned()) else {
            return vec![Effect::Write(cancelled(native))];
        };
        let call = call_of(&asked);
        let held = Held {
            kind: client_policy::request_kind(&call),
            rule: client_policy::rule_of(&call),
            call: call.clone(),
            wall: None,
        };
        let tool = asked["tool"].as_str().unwrap_or("tool").to_owned();
        let granted = self.grants.find(&self.ask_context(&held)).is_some();
        if granted && crate::engine::guard::gate::may_skip(held.kind, &tool, &call) {
            return vec![Effect::Write(reply(native, ALLOW))];
        }
        let ask = Box::new(GateAsk {
            engine: self.kind,
            thread: self.thread.clone(),
            turn,
            kind: held.kind,
            tool,
            input: call,
            rule: held.rule.clone(),
            plan_approved: false,
        });
        self.held.insert(native.to_owned(), held);
        vec![Effect::Gate {
            native: native.to_owned(),
            ask,
            granted,
        }]
    }

    pub fn pi_verdict(&mut self, native: &str, verdict: GateVerdict, now_ms: i64) -> Vec<Effect> {
        if let (GateVerdict::Hold(why), Some(held)) = (&verdict, self.held.get_mut(native)) {
            held.wall = Some(why.clone());
        }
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
            GateVerdict::Ask | GateVerdict::Hold(_) => self.show_card(native, &held, now_ms),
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
                reason: held.wall.clone(),
                options: match &held.wall {
                    Some(_) => once_only_options(),
                    None => options(),
                },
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

    fn pi_question(&mut self, native: &str, value: &Value, now_ms: i64) -> Vec<Effect> {
        let thread = self.thread.clone();
        let stopped = self.stopped;
        let turn = self
            .turn
            .as_mut()
            .filter(|turn| !turn.terminal_sent && !stopped);
        let (Some((asked, question)), Some(turn)) = (Asked::read(value), turn) else {
            return vec![Effect::Write(cancelled(native))];
        };
        let ordinal = turn.alloc_ordinal();
        let mut item = Item::new(
            ItemId::from(format!("{}:question:{native}", turn.id)),
            thread,
            turn.id.clone(),
            ordinal,
            ItemBody::InputRequest {
                request_id: derive_request_id(&turn.id, Some(native), ordinal),
                questions: vec![question],
                answers: None,
                by_user: None,
            },
        );
        item.native = Some(NativeRef::Weak(native.to_owned()));
        item.started_at_ms = Some(now_ms);
        let shown = EngineOutput::upserted(&item);
        turn.approvals.insert(native.to_owned(), item);
        self.asked.insert(native.to_owned(), asked);
        let mut out = vec![Effect::Out(shown), Effect::Out(self.waiting_record())];
        if let Some(wait) = value["timeout"].as_u64().filter(|wait| *wait > 0) {
            out.push(Effect::Expire {
                native: native.to_owned(),
                after: Duration::from_millis(wait),
            });
        }
        out
    }

    /// Closes a question Pi no longer waits for.
    pub fn pi_question_over(&mut self, native: &str, now_ms: i64) -> Vec<Effect> {
        if self.asked.remove(native).is_none() || self.open_turn().is_none() {
            return Vec::new();
        }
        let closed = self
            .turn
            .as_mut()
            .and_then(|turn| turn.approvals.get_mut(native))
            .filter(|item| !item.status.is_terminal())
            .map(|item| {
                item.finish(ItemStatus::Cancelled, now_ms);
                EngineOutput::upserted(item)
            });
        match closed {
            Some(closed) => vec![Effect::Out(closed), Effect::Out(self.waiting_record())],
            None => Vec::new(),
        }
    }

    fn answer_question(
        &mut self,
        native: &str,
        answer: RequestAnswer,
        by: &str,
        now_ms: i64,
    ) -> Option<Vec<Effect>> {
        let answers = match answer {
            RequestAnswer::Input(answers) => Some(answers),
            RequestAnswer::Approval(_) => None,
            RequestAnswer::Plan(_) => return None,
        };
        let asked = self.asked.remove(native)?;
        let turn = self.turn.as_mut()?;
        let item = turn.approvals.get_mut(native)?;
        let said = answers
            .as_ref()
            .and_then(|answers| asked.reply(answers))
            .map(|mut said| {
                said["type"] = json!("extension_ui_response");
                said["id"] = json!(native);
                said.to_string()
            });
        if let (
            Some(_),
            ItemBody::InputRequest {
                answers: kept,
                by_user,
                ..
            },
        ) = (&said, &mut item.body)
        {
            *kept = answers;
            *by_user = Some(by.to_owned());
        }
        let status = if said.is_some() {
            ItemStatus::Completed
        } else {
            ItemStatus::Cancelled
        };
        item.finish(status, now_ms);
        let shown = EngineOutput::upserted(item);
        Some(vec![
            Effect::Out(shown),
            Effect::Write(said.unwrap_or_else(|| cancelled(native))),
            Effect::Out(self.waiting_record()),
        ])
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
        by: &str,
        now_ms: i64,
    ) -> Option<Vec<Effect>> {
        let question = self.turn.as_ref().and_then(|turn| {
            turn.approvals
                .iter()
                .find(|(native, item)| {
                    self.asked.contains_key(*native)
                        && item.status == ItemStatus::Waiting
                        && item.body.request_id() == Some(request)
                })
                .map(|(native, _)| native.clone())
        });
        if let Some(native) = question {
            return self.answer_question(&native, answer, by, now_ms);
        }
        let RequestAnswer::Approval(decision) = answer else {
            return None;
        };
        let turn = self.turn.as_mut()?;
        let (native, item) = turn.approvals.iter_mut().find(|(_, item)| {
            item.status == ItemStatus::Waiting && item.body.request_id() == Some(request)
        })?;
        let native = native.clone();
        let decision = match self.held.get(&native).and_then(|held| held.wall.as_ref()) {
            Some(_) => only_once(decision),
            None => decision,
        };
        if let ItemBody::ApprovalRequest { answer, .. } = &mut item.body {
            *answer = Some(ApprovalAnswer {
                decision: decision.clone(),
                by_user: by.to_owned(),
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

    /// Lets go of every tool still held and every open question, so Pi can stop.
    pub fn pi_let_go(&mut self) -> Vec<String> {
        let held = self.held.drain().map(|(native, _)| native);
        let asked = self.asked.drain().map(|(native, _)| native);
        held.chain(asked).map(|native| cancelled(&native)).collect()
    }
}

pub struct Pi;

impl Provider for Pi {
    fn id(&self) -> &'static str {
        "pi"
    }
    fn name(&self) -> &'static str {
        "Pi"
    }
    fn binary(&self) -> &'static str {
        "pi"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--mode", "rpc"]
    }
    fn compacts(&self) -> bool {
        true
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            reports_cost: true,
            ..Default::default()
        }
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust {
            auto: false,
            ..Trust::EVERY
        }
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        Some(NativeMode::Asking {
            asks: mode != MistyMode::FullAccess,
            value: None,
        })
    }
}
