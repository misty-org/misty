//! Tool calls as rows, and the helpers some of them start. Both can still be told about after their turn ended.

use super::*;
use crate::engine::pictures;

/// The row a call is, and what the agent calls it when the row doesn't say that already.
fn row_of(flavor: Flavor, call: &Call) -> (ItemBody, Option<String>) {
    let (body, title) = flavor.row(call);
    let title = title.filter(|title| match &body {
        ItemBody::Command { command, .. } => !title.contains(command.as_str()),
        _ => true,
    });
    (body, title)
}

/// The pictures in a call's answer, kept in `folder` under `name`.
fn pictures_of(
    flavor: Flavor,
    folder: Option<&std::path::Path>,
    name: &str,
    call: &Call,
) -> Vec<String> {
    if let Some(path) = flavor.picture(call) {
        let copy = folder.and_then(|folder| pictures::viewed(folder, name, &path));
        return copy.into_iter().collect();
    }
    let parts: Vec<Value> = call
        .get("content")
        .as_array()
        .into_iter()
        .flatten()
        .map(|part| &part["content"])
        .filter(|part| part["type"] == "image")
        .cloned()
        .collect();
    pictures::answered(folder, name, &parts)
}

/// Where a call stands. Some agents tell a stopped tool as one that failed.
fn state_of(flavor: Flavor, call: &Call) -> Option<CallState> {
    match call.state() {
        Some(CallState::Failed) if flavor.stopped(call) => Some(CallState::Stopped),
        state => state,
    }
}

/// How a call ended, if it did.
fn end_of(state: Option<CallState>) -> Option<ItemStatus> {
    match state? {
        CallState::Completed => Some(ItemStatus::Completed),
        CallState::Failed => Some(ItemStatus::Failed),
        CallState::Stopped => Some(ItemStatus::Interrupted),
        CallState::Pending | CallState::Running | CallState::Waiting => None,
    }
}

impl State {
    /// The helper whose session this is, or nothing for the agent itself. Fails for a session nobody knows.
    pub(super) fn helper_of(
        &mut self,
        session: Option<&str>,
        routed: bool,
    ) -> Result<Option<String>, ()> {
        let Some(session) = session else {
            return Ok(None);
        };
        if let Some(helper) = self.children.get(session) {
            return Ok(Some(helper.clone()));
        }
        if routed || self.session.as_deref().is_none_or(|main| main == session) {
            return Ok(None);
        }
        if self.waiting_helpers.is_empty() {
            return Err(());
        }
        let helper = self.waiting_helpers.remove(0);
        self.children.insert(session.to_owned(), helper.clone());
        Ok(Some(helper))
    }

    /// Links a helper's session to the waiting helper of that name, or to the oldest one.
    pub(super) fn child_told(&mut self, session: &str, title: Option<&str>) {
        if self.children.contains_key(session) {
            return;
        }
        let store = self.book.turn.as_ref().map(|turn| &turn.store);
        let named = self.waiting_helpers.iter().position(|helper| {
            let item = store
                .zip(self.helpers.get(helper))
                .and_then(|(store, id)| store.get(id));
            title.is_some() && item.is_some_and(|item| item.title.as_deref() == title)
        });
        if !self.waiting_helpers.is_empty() {
            let helper = self.waiting_helpers.remove(named.unwrap_or(0));
            self.children.insert(session.to_owned(), helper);
        }
    }

    /// Whether a helper goes on although its turn ended.
    pub(super) fn helper_outlived(&self, helper: &str) -> bool {
        self.helpers
            .get(helper)
            .is_some_and(|id| self.outlived.get(id).is_some())
    }

    pub(super) fn call_outlived(&self, update: &Value) -> bool {
        tool_call_id(update)
            .and_then(|native| self.tools.get(&native))
            .is_some_and(|id| self.outlived.get(id).is_some())
    }

    /// Changes a helper where it stands, in its turn or after it.
    fn change_helper(
        &mut self,
        helper: &str,
        now: i64,
        change: impl FnOnce(&mut Item),
    ) -> Option<EngineOutput> {
        let id = self.helpers.get(helper)?;
        if self.outlived.get(id).is_some() {
            return self.outlived.update(id, change);
        }
        self.book.turn.as_mut()?.store.update(id, now, change)
    }

    fn progress(&mut self, helper: &str, said: &str, now: i64) -> Option<EngineOutput> {
        self.change_helper(helper, now, |item| {
            if let ItemBody::Subagent { progress, .. } = &mut item.body {
                *progress = Some(said.trim().to_owned());
            }
        })
    }

    /// Shows a helper's latest words under it.
    pub(super) fn helper_said(&mut self, helper: &str, now: i64) -> Vec<EngineOutput> {
        let words = self
            .helper_words
            .remove(helper)
            .filter(|words| !words.trim().is_empty());
        words
            .and_then(|words| self.progress(helper, &words, now))
            .into_iter()
            .collect()
    }

    /// A new step of a helper whose turn ended.
    fn step_inside(&mut self, helper: &str, update: &Value, now: i64) -> Vec<EngineOutput> {
        let (Some(native), Some(parent)) = (tool_call_id(update), self.helpers.get(helper)) else {
            return Vec::new();
        };
        let call = self.calls.entry(native.clone()).or_default();
        call.learn(update);
        let (body, title) = row_of(self.flavor, call);
        let begun = self
            .outlived
            .begin_inside(parent, body, &native, title, now);
        let Some(EngineOutput::ItemUpserted(item)) = begun else {
            return Vec::new();
        };
        self.tools.insert(native, item.id.clone());
        let mut out = vec![EngineOutput::ItemUpserted(item)];
        out.extend(self.tool(update, None, now));
        out
    }

    /// What a helper does after its turn ended.
    pub(super) fn outlived_child(
        &mut self,
        helper: &str,
        kind: &str,
        update: &Value,
        now: i64,
    ) -> Vec<EngineOutput> {
        self.outlived_heard = now;
        match kind {
            "agent_message_chunk" => {
                let text = calls::message_text(&update["content"]);
                self.helper_words
                    .entry(helper.to_owned())
                    .or_default()
                    .push_str(&text);
                Vec::new()
            }
            "agent_message" => {
                let text = calls::message_text(&update["content"]);
                self.helper_words.insert(helper.to_owned(), text);
                Vec::new()
            }
            "tool_call" | "tool_call_update" | "tool_call_content_chunk" => {
                let mut out = self.helper_said(helper, now);
                if self.call_outlived(update) {
                    out.extend(match kind {
                        "tool_call_content_chunk" => self.tool_piece(update, None, now),
                        _ => self.tool(update, None, now),
                    });
                } else if kind == "tool_call" {
                    out.extend(self.step_inside(helper, update, now));
                }
                out
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn tool_piece(
        &mut self,
        update: &Value,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(call) = tool_call_id(update) else {
            return Vec::new();
        };
        self.calls
            .entry(call.clone())
            .or_default()
            .add(&update["content"]);
        self.tool(&json!({ "toolCallId": call }), parent, now)
    }

    /// More about a command whose turn ended.
    fn outlived_tool(
        &mut self,
        native: String,
        id: &ItemId,
        update: &Value,
        now: i64,
    ) -> Vec<EngineOutput> {
        self.outlived_heard = now;
        let call = self.calls.entry(native).or_default();
        call.learn(update);
        let (body, title) = row_of(self.flavor, call);
        let end = end_of(state_of(self.flavor, call));
        let shown = self.outlived.get(id).map(|item| &item.body);
        if let (None, Some(more)) = (end, grown_output(shown, &body)) {
            return self.outlived.output(id, &more).into_iter().collect();
        }
        let mut out = Vec::new();
        if shown != Some(&body) {
            out.extend(self.outlived.update(id, |item| {
                item.body = body;
                if title.is_some() {
                    item.title = title;
                }
            }));
        }
        if let Some(status) = end {
            out.extend(self.outlived.complete(id, status, now));
        }
        out
    }

    pub(super) fn tool(
        &mut self,
        update: &Value,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(native) = tool_call_id(update) else {
            return Vec::new();
        };
        if dialect::has_ended(update) {
            self.timers.remove(&native);
        }
        let outlived = self
            .tools
            .get(&native)
            .filter(|id| self.outlived.get(id).is_some())
            .cloned();
        if let Some(id) = outlived {
            return self.outlived_tool(native, &id, update, now);
        }
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        // An agent can use an ID again in a later turn, or tell more about a call of an earlier one.
        let past = self
            .tools
            .get(&native)
            .is_some_and(|id| turn.store.get(id).is_none());
        if past {
            if update["sessionUpdate"] != "tool_call" {
                return Vec::new();
            }
            self.tools.remove(&native);
            self.helpers.remove(&native);
        }
        let call = self.calls.entry(native.clone()).or_default();
        call.learn(update);
        let (mut body, title) = row_of(self.flavor, call);
        let state = state_of(self.flavor, call);
        let end = end_of(state);
        let helper = self.flavor.helper(&native, call);
        if end.is_none() && self.flavor.waits(call) {
            self.timers.insert(native.clone());
        }
        if let (Some(ItemStatus::Completed), ItemBody::Tool { pictures, .. }) = (end, &mut body) {
            let name = format!("{}/{}/{native}", self.engine.id(), self.book.thread);
            *pictures = pictures_of(self.flavor, self.pictures.as_deref(), &name, call);
        }
        let mut out = Vec::new();
        let id = match self.tools.get(&native).cloned() {
            Some(id) => id,
            None => {
                if parent.is_none() {
                    out.extend(Self::close_text(turn, now));
                }
                let (id, upsert) = turn.store.begin(
                    body.clone(),
                    Some(NativeRef::Strong(native.clone())),
                    parent.clone(),
                    now,
                );
                out.extend(upsert);
                self.tools.insert(native.clone(), id.clone());
                id
            }
        };
        if let Some(helper) = &helper {
            out.extend(self.helper_told(&native, helper, parent, now));
        }
        let Some(turn) = self.book.turn.as_mut() else {
            return out;
        };
        match grown_output(turn.store.get(&id).map(|item| &item.body), &body) {
            Some(more) if end.is_none() => {
                out.extend(turn.store.delta(&id, DeltaField::Output, &more, now));
            }
            _ => out.extend(turn.store.update(&id, now, |item| {
                item.body = body;
                if title.is_some() {
                    item.title = title;
                }
                match end {
                    Some(status) => item.finish(status, now),
                    None if state == Some(CallState::Waiting) => item.status = ItemStatus::Waiting,
                    None => item.status = ItemStatus::Running,
                }
            })),
        }
        if end == Some(ItemStatus::Completed) {
            out.extend(crate::engine::rich_items::emit_rich_items(
                &mut turn.store,
                &id,
                now,
            ));
        }
        if let Some(status) = end {
            out.extend(self.helper_call_ended(&native, helper, status, now));
        }
        out
    }

    /// Shows a helper, or what else is known of it now.
    fn helper_told(
        &mut self,
        native: &str,
        helper: &Helper,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        if parent.is_some() && !self.flavor.helpers_have_helpers() {
            return Vec::new();
        }
        if let Some(child) = &helper.child {
            self.children.insert(child.clone(), native.to_owned());
            self.waiting_helpers.retain(|waiting| waiting != native);
        }
        if helper.background {
            self.background.insert(native.to_owned());
        }
        let prompt = helper.prompt.as_deref().unwrap_or("");
        let known = self
            .helpers
            .get(native)
            .and_then(|id| turn.store.get(id))
            .cloned();
        let Some(known) = known else {
            let (id, upsert) = turn.store.begin(
                ItemBody::Subagent {
                    subagent_id: native.to_owned(),
                    prompt: prompt.to_owned(),
                    progress: None,
                    result: None,
                },
                Some(NativeRef::Strong(native.to_owned())),
                parent,
                now,
            );
            let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
            out.extend(turn.store.update(&id, now, |item| {
                item.title = helper.title.clone();
                item.status = ItemStatus::Running;
            }));
            self.helpers.insert(native.to_owned(), id);
            if helper.child.is_none() && self.flavor.guesses_children() {
                self.waiting_helpers.push(native.to_owned());
            }
            return out;
        };
        let asked = match &known.body {
            ItemBody::Subagent { prompt, .. } => prompt.as_str(),
            _ => "",
        };
        let new_prompt = !prompt.is_empty() && asked != prompt;
        let new_title = helper.title.is_some() && known.title != helper.title;
        if !new_prompt && !new_title {
            return Vec::new();
        }
        turn.store
            .update(&known.id, now, |item| {
                if let (true, ItemBody::Subagent { prompt: kept, .. }) =
                    (new_prompt, &mut item.body)
                {
                    *kept = prompt.to_owned();
                }
                if new_title {
                    item.title = helper.title.clone();
                }
            })
            .into_iter()
            .collect()
    }

    /// The call that started a helper is over. A helper in the background goes on after it.
    fn helper_call_ended(
        &mut self,
        native: &str,
        helper: Option<Helper>,
        status: ItemStatus,
        now: i64,
    ) -> Vec<EngineOutput> {
        let done = status == ItemStatus::Completed;
        if !self.helpers.contains_key(native) || (done && self.background.contains(native)) {
            return Vec::new();
        }
        let failed = helper.as_ref().is_some_and(|helper| helper.failed);
        let status = if done && failed {
            ItemStatus::Failed
        } else {
            status
        };
        let answer = helper.and_then(|helper| helper.answer).or_else(|| {
            self.calls
                .get(native)
                .filter(|_| !done)
                .and_then(Call::answer)
        });
        self.helper_ended(native, status, answer, now)
    }

    /// A helper is over. Its own session and the call that started it can both say so.
    pub(super) fn helper_ended(
        &mut self,
        native: &str,
        status: ItemStatus,
        answer: Option<String>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(id) = self.helpers.get(native).cloned() else {
            return Vec::new();
        };
        self.waiting_helpers.retain(|waiting| waiting != native);
        self.background.remove(native);
        let said = self
            .helper_words
            .remove(native)
            .map(|words| words.trim().to_owned())
            .filter(|words| !words.is_empty());
        let answered = |item: &mut Item| {
            if let (ItemBody::Subagent { result, .. }, Some(answer)) =
                (&mut item.body, answer.or(said))
            {
                *result = Some(answer);
            }
        };
        if self.outlived.get(&id).is_some() {
            let mut out: Vec<EngineOutput> =
                self.outlived.update(&id, answered).into_iter().collect();
            out.extend(self.outlived.complete(&id, status, now));
            return out;
        }
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        turn.store
            .update(&id, now, |item| {
                answered(item);
                if status != ItemStatus::Completed || !item.status.is_terminal() {
                    item.finish(status, now);
                }
            })
            .into_iter()
            .collect()
    }
}
