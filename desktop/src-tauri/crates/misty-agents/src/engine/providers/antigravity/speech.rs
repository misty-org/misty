//! What Antigravity says, put together with what its files say about its helpers and its commands in the background.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use super::calls::{swarm, Reads};
use super::files::plain_id;
use super::notices::{self, Notice};
use super::watch::{self, Desk, News, Order};
use super::{edits, helpers, story};
use crate::engine::output::{Failure, FailureClass, Retry};
use crate::engine::providers::acp::calls::{message_text, words_in, Call};
use crate::engine::providers::acp::dialect::{has_ended, is_tool, told, Dialect, Told};

/// One helper that was started.
#[derive(Debug)]
struct Helper {
    native: String,
    child: Option<String>,
    over: bool,
}

/// A call that started helpers.
#[derive(Debug)]
struct Launch {
    helpers: Vec<Helper>,
    ended: bool,
}

#[derive(Debug, Default)]
pub struct Speech {
    reads: Reads,
    /// What is known of the calls of this turn that start helpers, run commands or change files.
    calls: HashMap<String, Call>,
    launches: HashMap<String, Launch>,
    commands: HashSet<String>,
    /// The helper each chat belongs to.
    children: HashMap<String, String>,
    /// Chats whose tools Antigravity tells itself, so they aren't told again from its files.
    live: HashSet<String>,
    /// The tools that were told from its files.
    shown: HashSet<String>,
    desk: Option<Desk>,
    /// Why the turn fails, as long as nothing comes after it.
    failed: Option<Failure>,
    retries: u32,
    /// A prompt of Misty's has no answer yet.
    asked: bool,
    replied: bool,
}

fn main_update(update: Value) -> Told {
    Told::Update {
        session: None,
        routed: false,
        update,
    }
}

/// The chat in front of the ID of a helper's call.
fn chat_of(call: &str) -> Option<&str> {
    let (chat, rest) = call.split_once(':')?;
    let uuid = chat.len() == 36
        && chat.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        });
    (uuid && !rest.is_empty()).then_some(chat)
}

impl Speech {
    fn order(&self, order: Order) {
        if let Some(desk) = &self.desk {
            desk.order(order);
        }
    }

    fn linked(&mut self, child: &str, native: &str) {
        self.children.insert(child.to_owned(), native.to_owned());
        let helper = self
            .launches
            .values_mut()
            .flat_map(|launch| &mut launch.helpers)
            .find(|helper| helper.native == native);
        if let Some(helper) = helper {
            helper.child = Some(child.to_owned());
        }
    }

    /// The helper a chat belongs to. When only one helper waits for its chat, a new one is its.
    fn helper_of(&mut self, chat: &str) -> Option<String> {
        if let Some(native) = self.children.get(chat) {
            return Some(native.clone());
        }
        if !plain_id(chat) {
            return None;
        }
        let mut waiting = self
            .launches
            .values()
            .flat_map(|launch| &launch.helpers)
            .filter(|helper| !helper.over && helper.child.is_none());
        let native = waiting.next()?.native.clone();
        if waiting.next().is_some() {
            return None;
        }
        self.linked(chat, &native);
        self.order(Order::Child {
            native: native.clone(),
            child: chat.to_owned(),
        });
        Some(native)
    }

    fn child_update(&mut self, native: &str, chat: &str, update: Value) -> Vec<Told> {
        if is_tool(&update) {
            self.live.insert(chat.to_owned());
        }
        let update = self.reads.one(update);
        let told = |update| Told::Update {
            session: Some(helpers::session_of(native)),
            routed: false,
            update,
        };
        update.map(told).into_iter().collect()
    }

    /// Everything the chat's own update means.
    fn own_update(&mut self, mut update: Value) -> Vec<Told> {
        let kind = update["sessionUpdate"].as_str().unwrap_or("").to_owned();
        match kind.as_str() {
            "agent_message_chunk" => {
                let said = message_text(&update["content"]);
                let named = update["messageId"].is_string();
                match notices::read(&said, named) {
                    Some(Notice::Retry(why)) => return vec![self.retry(&why)],
                    Some(Notice::Failed(failure)) if self.asked => {
                        self.failed = Some(failure);
                        return Vec::new();
                    }
                    // Without a prompt no turn fails, so this is told as what it said.
                    Some(Notice::Failed(failure)) => {
                        update["content"] = json!({ "type": "text", "text": failure.message });
                    }
                    None if said.trim().is_empty() => return vec![main_update(update)],
                    None => self.goes_on(),
                }
            }
            "agent_thought_chunk" | "tool_call" => self.goes_on(),
            "usage_update" => {
                if self.asked && !self.replied {
                    self.replied = true;
                    self.order(Order::Replied);
                }
                return vec![main_update(update)];
            }
            _ => {}
        }
        if !is_tool(&update) {
            return vec![main_update(update)];
        }
        let Some(update) = self.reads.one(update) else {
            return Vec::new();
        };
        if !is_tool(&update) {
            return vec![main_update(update)];
        }
        let more = self.about_call(update);
        more.into_iter().map(main_update).collect()
    }

    /// It does something after all, so an error before that was not the end.
    fn goes_on(&mut self) {
        self.failed = None;
        if std::mem::take(&mut self.replied) {
            self.order(Order::Busy);
        }
    }

    fn retry(&mut self, why: &str) -> Told {
        self.retries += 1;
        self.failed = None;
        Told::Retry {
            failure: Failure::new(FailureClass::ProviderError, why),
            retry: Retry {
                attempt: self.retries,
                max_attempts: None,
                at_ms: None,
            },
        }
    }

    fn about_call(&mut self, mut update: Value) -> Vec<Value> {
        let Some(native) = update["toolCallId"].as_str().map(str::to_owned) else {
            return vec![update];
        };
        let first = !self.calls.contains_key(&native);
        // What Misty noted down has to stay when Antigravity tells the rest.
        let noted = self
            .calls
            .get(&native)
            .map(|call| call.get("_meta")["misty"].clone())
            .filter(Value::is_object);
        if let Some(noted) = noted {
            match update.get_mut("_meta") {
                Some(Value::Object(meta)) => {
                    meta.insert("misty".to_owned(), noted);
                }
                Some(Value::Null) => {
                    update["_meta"] = json!({ "misty": noted });
                }
                _ => {}
            }
        }
        let mut call = self.calls.remove(&native).unwrap_or_default();
        if update["sessionUpdate"] == "tool_call_content_chunk" {
            self.calls.insert(native, call);
            return vec![update];
        }
        call.learn(&update);
        let out = match call.kind() {
            Some("edit") => {
                self.about_edit(&call, first, &mut update);
                vec![update]
            }
            Some("execute") => {
                self.about_command(&native, &call, &mut update);
                vec![update]
            }
            _ if self.commands.contains(&native) => {
                self.about_command(&native, &call, &mut update);
                vec![update]
            }
            None | Some("other") => self.about_launch(&native, &call, update),
            _ => vec![update],
        };
        // What was added counts for the next update too.
        if let Some(own) = out.first() {
            call.learn(own);
        }
        self.calls.insert(native, call);
        out
    }

    fn about_edit(&self, call: &Call, first: bool, update: &mut Value) {
        let meta = call.get("_meta");
        let known = meta["misty"]["lines"].is_array();
        if known || !first || has_ended(update) || !(meta.is_null() || meta.is_object()) {
            return;
        }
        if let Some(lines) = edits::places(call.input()) {
            let mut meta = if meta.is_object() {
                meta.clone()
            } else {
                json!({})
            };
            meta["misty"] = json!({ "lines": lines });
            update["_meta"] = meta;
        }
    }

    fn about_command(&mut self, native: &str, call: &Call, update: &mut Value) {
        if self.desk.is_none() || call.input()["IsDaemon"] == true {
            return;
        }
        let line = ["CommandLine", "command_line", "commandLine", "command"]
            .iter()
            .find_map(|key| call.input()[*key].as_str())
            .unwrap_or("");
        let words = words_in(&update["rawOutput"])
            .or_else(|| words_in(&update["content"]))
            .unwrap_or_default();
        let task = story::task_begun(&words).map(str::to_owned);
        let over = has_ended(update);
        if (!over || task.is_some()) && self.commands.insert(native.to_owned()) {
            self.order(Order::Command {
                native: native.to_owned(),
                line: line.to_owned(),
            });
        }
        if let Some(task) = task {
            self.order(Order::Task {
                native: native.to_owned(),
                task,
            });
            // It says a command is done once that went to the background.
            if update["status"] == "completed" {
                update["status"] = json!("in_progress");
                update["rawOutput"] = Value::Null;
                update["content"] = json!([]);
            }
        } else if over && self.commands.remove(native) {
            self.order(Order::Over(native.to_owned()));
        }
    }

    fn about_launch(&mut self, native: &str, call: &Call, mut update: Value) -> Vec<Value> {
        let mut more = Vec::new();
        if !self.launches.contains_key(native) {
            // The input can come after the call itself.
            let told = call
                .input()
                .as_object()
                .is_some_and(|input| !input.is_empty());
            let Some(workers) = helpers::workers(native, call).filter(|_| told) else {
                return vec![update];
            };
            let started = workers.iter().map(|(worker, _)| Helper {
                native: worker.native.clone(),
                child: None,
                over: false,
            });
            let launch = Launch {
                helpers: started.collect(),
                ended: false,
            };
            if workers.len() > 1 {
                for (worker, input) in &workers {
                    more.push(json!({
                        "sessionUpdate": "tool_call",
                        "toolCallId": worker.native,
                        "title": call.title(),
                        "kind": "other",
                        "status": "in_progress",
                        "rawInput": input,
                        "_meta": call.get("_meta"),
                    }));
                }
            }
            self.launches.insert(native.to_owned(), launch);
            let workers = workers.into_iter().map(|(worker, _)| worker).collect();
            self.order(Order::Launch(workers));
        }
        let ended = has_ended(&update);
        let Some(launch) = self
            .launches
            .get_mut(native)
            .filter(|launch| ended && !launch.ended)
        else {
            return [vec![update], more].concat();
        };
        launch.ended = true;
        let done = update["status"] == "completed";
        let begun = helpers::begun(call);
        let begun = if swarm(call).is_some() {
            Some(begun.unwrap_or_default())
        } else {
            begun
        };
        let watched = self.desk.is_some();
        let begun = begun.filter(|_| done && watched);
        let natives: Vec<String> = launch
            .helpers
            .iter()
            .map(|helper| helper.native.clone())
            .collect();
        for helper in &mut launch.helpers {
            helper.over |= begun.is_none();
        }
        let alone = natives.len() == 1;
        if let (true, Some(_)) = (alone, &begun) {
            helpers::let_go(call, &mut update);
        }
        for (nth, one) in natives.iter().enumerate() {
            if !alone {
                let mut told = json!({
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": one,
                    "status": update["status"],
                });
                if begun.is_some() {
                    helpers::let_go(call, &mut told);
                }
                more.push(told);
            }
            let Some(children) = &begun else {
                self.order(Order::Over(one.clone()));
                continue;
            };
            self.order(Order::Detached(one.clone()));
            let child = children
                .get(nth)
                .filter(|child| children.len() == natives.len() && plain_id(child));
            if let Some(child) = child {
                self.linked(child, one);
                self.order(Order::Child {
                    native: one.clone(),
                    child: child.clone(),
                });
            }
        }
        [vec![update], more].concat()
    }

    /// What the files told since the last time.
    fn news(&mut self) -> Vec<Told> {
        let news = self.desk.as_ref().map(Desk::news).unwrap_or_default();
        news.into_iter()
            .flat_map(|news| self.one_of_the_news(news))
            .collect()
    }

    fn one_of_the_news(&mut self, news: News) -> Vec<Told> {
        match news {
            News::Linked { child, native } => {
                self.linked(&child, &native);
                Vec::new()
            }
            News::Step { native, update } => {
                if is_tool(&update) && !self.is_new(&native, &update) {
                    return Vec::new();
                }
                vec![Told::Update {
                    session: Some(helpers::session_of(&native)),
                    routed: false,
                    update,
                }]
            }
            News::Command(update) => {
                let native = update["toolCallId"].as_str().unwrap_or("");
                if self.commands.remove(native) {
                    vec![main_update(update)]
                } else {
                    Vec::new()
                }
            }
            News::Ended {
                native,
                status,
                answer,
            } => {
                for launch in self.launches.values_mut() {
                    for helper in &mut launch.helpers {
                        helper.over |= helper.native == native;
                    }
                }
                vec![Told::Ended {
                    session: helpers::session_of(&native),
                    status,
                    answer,
                }]
            }
            News::Idle(error) => {
                if !self.asked || !self.replied {
                    return Vec::new();
                }
                self.asked = false;
                let failed = self.failed.take().or_else(|| {
                    let error = error?;
                    Some(notices::explain(&error).unwrap_or_else(|| {
                        Failure::new(FailureClass::ProviderError, notices::FAILED)
                    }))
                });
                let why = failed.map(Told::Failed);
                why.into_iter().chain([Told::Working, Told::Idle]).collect()
            }
            News::Model(model) => vec![main_update(json!({
                "sessionUpdate": "config_option_update",
                "configOptions": [{ "id": "model", "category": "model", "currentValue": model }],
            }))],
        }
    }

    /// Whether a tool from the files is one Antigravity doesn't tell itself.
    fn is_new(&mut self, native: &str, update: &Value) -> bool {
        let Some(id) = update["toolCallId"].as_str() else {
            return false;
        };
        if update["sessionUpdate"] != "tool_call" {
            return self.shown.contains(id);
        }
        let live = self
            .children
            .iter()
            .any(|(child, helper)| helper == native && self.live.contains(child));
        !live && self.shown.insert(id.to_owned())
    }
}

impl Dialect for Speech {
    fn begin_turn(&mut self) {
        self.reads = Reads::default();
        self.calls.clear();
        self.launches
            .retain(|_, launch| launch.helpers.iter().any(|helper| !helper.over));
        self.failed = None;
        self.retries = 0;
        self.asked = true;
        self.replied = false;
    }

    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        if method == watch::DESK {
            if let Some(ticket) = params["ticket"].as_u64() {
                self.desk = watch::collect(ticket).or_else(|| self.desk.take());
            }
            return self.news();
        }
        let Some((session, update)) = told(method, params) else {
            return Vec::new();
        };
        let root = self
            .desk
            .as_ref()
            .map(|desk| desk.root.clone())
            .or_else(|| session.clone());
        let other = session
            .clone()
            .filter(|session| Some(session) != root.as_ref());
        let chat = update["toolCallId"]
            .as_str()
            .filter(|_| is_tool(&update))
            .and_then(chat_of)
            .filter(|chat| root.as_deref() != Some(chat))
            .map(str::to_owned)
            .or_else(|| other.clone());
        if let Some(chat) = chat {
            if let Some(native) = self.helper_of(&chat) {
                return self.child_update(&native, &chat, update);
            }
        }
        if other.is_some() {
            // Nobody knows whose this is.
            return vec![Told::Update {
                session,
                routed: false,
                update,
            }];
        }
        self.own_update(update)
            .into_iter()
            .map(|told| match told {
                Told::Update {
                    session: None,
                    routed,
                    update,
                } => Told::Update {
                    session: session.clone(),
                    routed,
                    update,
                },
                told => told,
            })
            .collect()
    }

    fn file_asked(&mut self, path: &str, served: bool) -> Option<String> {
        self.reads.asked_file(path, served)
    }

    fn rest(&mut self) -> String {
        self.asked = false;
        String::new()
    }

    fn failed(&mut self) -> Option<Failure> {
        self.failed.take()
    }
}

#[cfg(test)]
#[path = "speech_tests.rs"]
mod tests;
