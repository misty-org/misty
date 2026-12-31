//! What each agent says in its own way, told the same way for all of them. How to read one is in its own folder.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use crate::engine::approvals::RequestKind;
use crate::engine::items::ItemStatus;
use crate::engine::output::{Failure, Retry};

/// One thing an agent told.
#[derive(Debug)]
pub enum Told {
    /// A `session/update`. `routed` when the agent told a helper's step in its own session.
    Update {
        session: Option<String>,
        routed: bool,
        update: Value,
    },
    /// A helper has a session of its own.
    Child {
        session: String,
        title: Option<String>,
    },
    /// The helper of this session is over.
    Ended {
        session: String,
        status: ItemStatus,
        answer: Option<String>,
    },
    Retry {
        failure: Failure,
        retry: Retry,
    },
    RetryOver,
    /// Why the turn fails, for an agent that then ends it as if it were done.
    Failed(Failure),
    /// What the agent said that tells why its turn fails, if it does fail.
    Hint(Failure),
    /// The agent began to work, or is done although its prompt stays open.
    Working,
    Idle,
}

/// A helper, as the call that started it tells about it.
#[derive(Debug, Default, PartialEq)]
pub struct Helper {
    pub title: Option<String>,
    pub prompt: Option<String>,
    /// The session its steps are told in.
    pub child: Option<String>,
    /// It goes on after its call ended.
    pub background: bool,
    pub answer: Option<String>,
    pub failed: bool,
}

/// How an approval is shown, where the call alone doesn't say it well. What is checked stays the call.
#[derive(Clone, Debug, Default)]
pub struct Card {
    pub prompt: Option<String>,
    pub kind: Option<RequestKind>,
}

/// The text in a field, if there is any.
pub fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

pub fn has_ended(update: &Value) -> bool {
    matches!(
        update["status"].as_str(),
        Some("completed" | "failed" | "cancelled")
    )
}

pub fn is_tool(update: &Value) -> bool {
    matches!(
        update["sessionUpdate"].as_str(),
        Some("tool_call" | "tool_call_update" | "tool_call_content_chunk")
    )
}

/// The piece of the answer an update is.
pub fn said(update: &Value) -> Option<&str> {
    let chunk = update["sessionUpdate"] == "agent_message_chunk";
    update["content"]["text"].as_str().filter(|_| chunk)
}

/// The text an update shows first.
pub fn shown(update: &Value) -> Option<&str> {
    update["content"]
        .as_array()?
        .iter()
        .find_map(|part| part["content"]["text"].as_str())
}

/// What an update shows, to change it. An update that shows nothing must stay without the field, because an empty
/// one takes back what the call showed before.
pub fn parts_mut(update: &mut Value) -> Option<&mut Vec<Value>> {
    update.get_mut("content")?.as_array_mut()
}

/// Puts a command's output and exit code where they are always read, in place of the text that told them.
pub fn command_told(update: &mut Value, output: &str, code: Option<i64>) {
    update["rawOutput"] = json!({ "stdout": output, "exitCode": code });
    if let Some(parts) = parts_mut(update) {
        parts.retain(|part| part["content"]["type"] != "text");
    }
}

/// Splits a text at the last line that tells an exit code, written as `before` the number and `after` it.
pub fn exit_line<'a>(text: &'a str, before: &str, after: &str) -> Option<(&'a str, i64)> {
    let (output, last) = text.rsplit_once('\n').unwrap_or(("", text));
    let code = last
        .strip_prefix(before)?
        .strip_suffix(after)?
        .parse()
        .ok()?;
    Some((output.trim_end_matches('\n'), code))
}

/// A path that comes as a `file://` address.
pub fn plain_path(path: &str) -> String {
    let Some(rest) = path.strip_prefix("file://") else {
        return path.to_owned();
    };
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let mut bytes = Vec::with_capacity(rest.len());
    let mut left = rest.as_bytes();
    while let Some((first, more)) = left.split_first() {
        let hex = (*first == b'%')
            .then(|| more.get(..2))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(hex.unwrap_or(*first));
        left = if hex.is_some() { &more[2..] } else { more };
    }
    String::from_utf8(bytes).unwrap_or_else(|_| path.to_owned())
}

/// Commands in the background, for an agent that says a command is done as soon as it started and tells the rest
/// under another ID.
#[derive(Debug, Default)]
pub struct Tasks {
    calls: HashMap<String, String>,
    over: HashSet<String>,
}

impl Tasks {
    /// Puts the call that started one back to running, unless it is already over.
    pub fn started(&mut self, task: &str, update: &mut Value) {
        let Some(call) = text(update, "toolCallId").filter(|_| !self.over.contains(task)) else {
            return;
        };
        self.calls.insert(task.to_owned(), call.to_owned());
        update["status"] = json!("in_progress");
        update["content"] = json!([]);
    }

    pub fn ended(
        &mut self,
        task: &str,
        status: &str,
        output: Option<&str>,
        code: Option<i64>,
    ) -> Option<Told> {
        self.over.insert(task.to_owned());
        let call = self.calls.remove(task)?;
        Some(Told::Update {
            session: None,
            routed: false,
            update: json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": call,
                "status": status,
                "rawOutput": { "stdout": output, "exitCode": code },
            }),
        })
    }
}

/// Something the person should read once, beside the answer.
pub fn notice(severity: &str, title: &str, more: Option<&str>) -> Told {
    Told::Update {
        session: None,
        routed: false,
        update: json!({
            "sessionUpdate": "notice",
            "severity": severity,
            "title": title,
            "description": more,
        }),
    }
}

/// The goal an agent keeps by itself, told when it changes.
#[derive(Debug, Default)]
pub struct Goal(Option<(String, String)>);

impl Goal {
    pub fn told(&mut self, id: &str, objective: &str, status: &str) -> Option<Told> {
        let now = (id.to_owned(), status.to_owned());
        if self.0.as_ref() == Some(&now) {
            return None;
        }
        self.0 = Some(now);
        let title = match status {
            "active" => "The agent works on its goal",
            "blocked" => "The agent can\u{2019}t go on with its goal",
            "budget_limited" => "The agent used up what its goal may cost",
            "complete" => "The agent reached its goal",
            "cleared" => "The agent let go of its goal",
            paused if paused.ends_with("paused") => "The agent paused its goal",
            _ => return None,
        };
        Some(notice("info", title, Some(objective)))
    }

    pub fn cleared(&mut self) -> Option<Told> {
        let (id, _) = self.0.take()?;
        let told = self.told(&id, "", "cleared");
        self.0 = None;
        told
    }
}

/// A `session/update` as it came: its session and what it tells.
pub fn told(method: &str, params: &Value) -> Option<(Option<String>, Value)> {
    (method == "session/update").then(|| {
        (
            params["sessionId"].as_str().map(str::to_owned),
            params.get("update").unwrap_or(params).clone(),
        )
    })
}

/// Reads what an agent says, and remembers what that needs from one message to the next.
pub trait Dialect: Send {
    fn begin_turn(&mut self) {}

    /// `method` comes without the `_` that marks an extension.
    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        let read = told(method, params).map(|(session, update)| Told::Update {
            session,
            routed: false,
            update,
        });
        read.into_iter().collect()
    }

    /// Misty answered a request for a file. Returns the call that is done with it, if the agent never says so.
    fn file_asked(&mut self, _path: &str, _served: bool) -> Option<String> {
        None
    }

    /// Whether the agent has begun with the prompt, so a stop sent now is heard.
    fn began(&self) -> bool {
        true
    }

    /// It took a message for the running turn, which it reads later.
    fn took(&mut self, _message: &str) {}

    /// What to tell the person when the turn ended before it read such a message.
    fn unread(&self) -> Option<&'static str> {
        None
    }

    /// Why the turn failed, for an agent that ends it as if it were done, when nothing came after it said so.
    fn failed(&mut self) -> Option<Failure> {
        None
    }

    /// Words it held back, which turned out to be part of the answer.
    fn rest(&mut self) -> String {
        String::new()
    }
}

/// An agent that says it can't go on as if that were its answer. The function knows those words.
pub struct Refusals(pub fn(&str) -> Option<Failure>);

impl Dialect for Refusals {
    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        let Some((session, update)) = told(method, params) else {
            return Vec::new();
        };
        vec![match said(&update).and_then(self.0) {
            Some(failure) => Told::Failed(failure),
            None => Told::Update {
                session,
                routed: false,
                update,
            },
        }]
    }
}

/// An agent that says everything the ordinary way.
pub struct Plain;

impl Dialect for Plain {}
