//! Codex's own helpers, each a thread beside the chat's, and what goes on after the turn that started it.

use crate::engine::redact::clip;

use super::*;

/// Messages of one turn's helpers kept until Codex says which step started them.
const MOST_EARLY: usize = 300;
const PROGRESS_CHARS: usize = 200;
const KINDS: &[&str] = &[
    "command",
    "tool",
    "file_change",
    "search",
    "file_read",
    "assistant_message",
];

#[derive(Default)]
pub(super) struct Agents {
    /// The step of each helper, by its thread.
    rows: HashMap<String, ItemId>,
    said: HashMap<String, String>,
    turns: HashMap<String, String>,
    announced: HashSet<String>,
    early: Vec<(String, String, Value)>,
}

fn doing(title: Option<&str>, body: &ItemBody) -> Option<String> {
    let words = match (title, body) {
        (Some(title), _) => title.to_owned(),
        (None, ItemBody::Command { command, .. }) => command.lines().next()?.to_owned(),
        (None, ItemBody::FileChange { path, .. }) => format!("Editing {path}"),
        (None, ItemBody::Search { queries, .. }) => queries.first()?.clone(),
        (None, ItemBody::Tool { name, .. }) => name.clone(),
        _ => return None,
    };
    let words = clip(words.trim(), PROGRESS_CHARS);
    (!words.is_empty()).then_some(words)
}

fn ended_as(params: &Value) -> ItemStatus {
    match params["turn"]["status"].as_str() {
        Some("failed") => ItemStatus::Failed,
        Some("interrupted") => ItemStatus::Interrupted,
        _ => ItemStatus::Completed,
    }
}

impl State {
    pub fn background_pending(&self) -> u32 {
        self.outlived.pending()
    }

    /// The helpers of the open turn that are at work, as their thread and turn.
    pub fn helper_turns(&self) -> Vec<(String, String)> {
        self.agents
            .turns
            .iter()
            .filter(|(thread, _)| {
                self.agents
                    .rows
                    .get(*thread)
                    .is_some_and(|row| self.outlived.get(row).is_none())
            })
            .map(|(thread, turn)| (thread.clone(), turn.clone()))
            .collect()
    }

    /// The commands of the open turn that still run, by their process. Those that outlived an earlier turn aren't of it.
    pub fn running_commands(&self) -> Vec<String> {
        self.commands
            .iter()
            .filter(|(id, _)| self.outlived.get(id).is_none())
            .filter_map(|(_, process)| process.clone())
            .collect()
    }

    /// The thread and turn of the helper that this step started, while it works.
    pub fn helper_named(&self, native: &str) -> Option<(String, String)> {
        let row = self
            .outlived
            .named("subagent", native)
            .map(|item| &item.id)
            .or_else(|| {
                self.book
                    .turn
                    .as_ref()?
                    .store
                    .id_for_native("subagent", native)
            })?;
        let thread = self
            .agents
            .rows
            .iter()
            .find(|(_, kept)| *kept == row)
            .map(|(thread, _)| thread)?;
        let turn = self.agents.turns.get(thread)?;
        Some((thread.clone(), turn.clone()))
    }

    pub(super) fn background(&mut self) -> Option<EngineOutput> {
        let pending = self.outlived.pending();
        if pending == self.told_background {
            return None;
        }
        self.told_background = pending;
        Some(EngineOutput::BackgroundWork { pending })
    }

    /// The program is gone, and all it still ran with it.
    pub fn end_background(&mut self, now: i64) -> Vec<EngineOutput> {
        self.agents = Agents::default();
        self.commands.clear();
        let mut out = self.outlived.settle(ItemStatus::Interrupted, now);
        out.extend(self.background());
        out
    }

    /// Hands over what goes on without its turn. A stop ends all of a turn's work, and a failed turn its commands.
    pub(super) fn keep_going(
        &mut self,
        store: &mut ItemStore,
        outcome: &TerminalOutcome,
        disposition: Disposition,
    ) {
        let commands = matches!(outcome, TerminalOutcome::Completed);
        let helpers = commands || matches!(outcome, TerminalOutcome::Failed { .. });
        if helpers && disposition == Disposition::Reusable {
            let rows: HashSet<ItemId> = self.agents.rows.values().cloned().collect();
            self.outlived.take_from(store, |item| match &item.body {
                ItemBody::Command { .. } => commands && item.parent_id.is_none(),
                ItemBody::Subagent { .. } => rows.contains(&item.id),
                _ => false,
            });
        }
        self.agents.announced.clear();
        self.agents.early.clear();
        self.commands
            .retain(|(id, _)| self.outlived.get(id).is_some());
        if !self.commands.is_empty() {
            self.check_commands = self.commands.iter().map(|(id, _)| id.clone()).collect();
        }
        self.forget_gone();
    }

    fn forget_gone(&mut self) {
        let agents = &mut self.agents;
        let outlived = &self.outlived;
        let store = self.book.turn.as_ref().map(|turn| &turn.store);
        agents.rows.retain(|_, row| {
            outlived.get(row).is_some() || store.is_some_and(|store| store.get(row).is_some())
        });
        let rows = &agents.rows;
        agents.turns.retain(|thread, _| rows.contains_key(thread));
        agents.said.retain(|thread, _| rows.contains_key(thread));
    }

    /// Codex can end a turn without saying that a command in it ended. `live` is what it still runs.
    pub fn settle_exited(
        &mut self,
        asked: &[ItemId],
        live: &HashSet<String>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let claimed: HashSet<&str> = self
            .commands
            .iter()
            .filter_map(|(_, process)| process.as_deref())
            .collect();
        let unclaimed = live.iter().any(|id| !claimed.contains(id.as_str()));
        let exited: Vec<ItemId> = self
            .commands
            .iter()
            .filter(|(id, process)| {
                asked.contains(id)
                    && match process {
                        Some(process) => !live.contains(process),
                        None => !unclaimed,
                    }
            })
            .map(|(id, _)| id.clone())
            .collect();
        let mut out = Vec::new();
        for id in &exited {
            out.extend(
                self.outlived
                    .update(id, |item| item.finish(ItemStatus::Cancelled, now)),
            );
        }
        self.commands.retain(|(id, _)| !exited.contains(id));
        out.extend(self.background());
        out
    }

    /// News of a step that outlived its turn. None when it isn't one.
    pub(super) fn late_item(
        &mut self,
        item: &Value,
        completed: bool,
        now: i64,
    ) -> Option<Vec<EngineOutput>> {
        let native = item["id"].as_str()?;
        let (id, kind) = KINDS
            .iter()
            .find_map(|kind| self.outlived.named(kind, native))
            .map(|kept| (kept.id.clone(), kept.kind()))?;
        if !completed {
            return Some(Vec::new());
        }
        let answer = shown(item, parse::<wire::ThreadItem>(item), true, None)
            .filter(|answer| answer.body.kind() == kind);
        let said = item["text"].as_str();
        let mut out: Vec<EngineOutput> = self
            .outlived
            .update(&id, |kept| {
                let finish = match answer {
                    Some(answer) => {
                        replace_body(kept, answer.body);
                        answer.finish
                    }
                    None => ItemStatus::Completed,
                };
                if let (ItemBody::AssistantMessage { text, .. }, Some(said)) =
                    (&mut kept.body, said)
                {
                    *text = said.to_owned();
                }
                kept.finish(finish, now);
            })
            .into_iter()
            .collect();
        self.commands.retain(|(kept, _)| *kept != id);
        out.extend(self.background());
        Some(out)
    }

    pub(super) fn late_output(&mut self, params: &Value) -> Option<Vec<EngineOutput>> {
        let native = params["itemId"].as_str()?;
        let id = self.outlived.named("command", native)?.id.clone();
        let chunk = params["delta"].as_str().unwrap_or("");
        Some(self.outlived.output(&id, chunk).into_iter().collect())
    }

    /// Codex names a new helper's thread before it says which step started it.
    pub(super) fn announce(&mut self, params: &Value) {
        let Some(started) = parse::<wire::ThreadStartedNotification>(params) else {
            return;
        };
        let thread = started.thread;
        if self.book.turn.is_none()
            || !matches!(thread.source, wire::SessionSource::SubAgent { .. })
        {
            return;
        }
        let ours = thread.parent_thread_id.as_ref().is_none_or(|parent| {
            self.native_thread.as_ref() == Some(parent)
                || self.agents.rows.contains_key(parent)
                || self.agents.announced.contains(parent)
        });
        if ours && !self.agents.rows.contains_key(&thread.id) {
            self.agents.announced.insert(thread.id);
        }
    }

    fn register(&mut self, thread: &str, row: ItemId, now: i64) -> Vec<EngineOutput> {
        self.agents.announced.remove(thread);
        self.agents.rows.insert(thread.to_owned(), row);
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.agents.early)
            .into_iter()
            .partition(|(from, _, _)| from == thread);
        self.agents.early = rest;
        let mut out = Vec::new();
        for (_, method, params) in mine {
            out.extend(self.on_child(&method, &params, thread, now));
        }
        out
    }

    fn helper_row(
        &mut self,
        key: String,
        thread: Option<&str>,
        title: Option<&str>,
        prompt: Option<&str>,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let (id, upsert) = turn.store.begin(
            ItemBody::Subagent {
                subagent_id: key.clone(),
                prompt: prompt.unwrap_or_default().to_owned(),
                progress: None,
                result: None,
            },
            Some(NativeRef::Strong(key)),
            parent,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        out.extend(self.name_row(&id, title, prompt, now));
        if let Some(thread) = thread {
            if self.agents.rows.get(thread) != Some(&id) {
                out.extend(self.register(thread, id, now));
            }
        }
        out
    }

    fn name_row(
        &mut self,
        row: &ItemId,
        title: Option<&str>,
        prompt: Option<&str>,
        now: i64,
    ) -> Option<EngineOutput> {
        let turn = self.book.turn.as_mut()?;
        let kept = turn.store.get(row)?;
        let same_prompt = match (&kept.body, prompt) {
            (ItemBody::Subagent { prompt: kept, .. }, Some(prompt)) => kept == prompt,
            _ => true,
        };
        if same_prompt && (title.is_none() || kept.title.as_deref() == title) {
            return None;
        }
        turn.store.update(row, now, |item| {
            if let Some(title) = title {
                item.title = Some(title.to_owned());
            }
            if let (ItemBody::Subagent { prompt: kept, .. }, Some(prompt)) =
                (&mut item.body, prompt)
            {
                *kept = prompt.to_owned();
            }
        })
    }

    pub(super) fn on_collab(
        &mut self,
        call: wire::ThreadItem,
        completed: bool,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let wire::ThreadItem::CollabAgentToolCall {
            agents_states,
            id: native,
            prompt,
            receiver_thread_ids,
            status,
            tool,
            ..
        } = call
        else {
            return Vec::new();
        };
        let failed = status == wire::CollabAgentToolCallStatus::Failed;
        let prompt = prompt.as_deref();
        let title = prompt.and_then(|prompt| prompt.lines().find(|line| !line.trim().is_empty()));
        let mut out = Vec::new();
        if tool == wire::CollabAgentTool::SpawnAgent {
            // The step keeps Codex's own name for the first helper. More of them get a row each.
            let mut keys: Vec<(String, Option<&str>)> = receiver_thread_ids
                .iter()
                .enumerate()
                .map(|(index, thread)| {
                    let key = if index == 0 {
                        native.clone()
                    } else {
                        format!("{native}:{thread}")
                    };
                    (key, Some(thread.as_str()))
                })
                .collect();
            if keys.is_empty() {
                keys.push((native.clone(), None));
            }
            for (key, thread) in keys {
                let own = self
                    .book
                    .turn
                    .as_ref()
                    .and_then(|turn| turn.store.id_for_native("subagent", &key))
                    .cloned();
                let known = thread
                    .and_then(|thread| self.agents.rows.get(thread))
                    .cloned();
                match known {
                    Some(row) if own.as_ref() != Some(&row) => {
                        out.extend(self.name_row(&row, title, prompt, now));
                    }
                    _ => {
                        out.extend(self.helper_row(
                            key.clone(),
                            thread,
                            title,
                            prompt,
                            parent.clone(),
                            now,
                        ));
                    }
                }
                if failed {
                    if let Some(turn) = self.book.turn.as_mut() {
                        if let Some(row) = turn.store.id_for_native("subagent", &key).cloned() {
                            out.extend(turn.store.complete(&row, ItemStatus::Failed, now));
                        }
                    }
                }
            }
        } else if !failed
            && matches!(
                tool,
                wire::CollabAgentTool::SendInput
                    | wire::CollabAgentTool::ResumeAgent
                    | wire::CollabAgentTool::FollowupTask
            )
        {
            // A helper from an earlier turn that is put to work again.
            for thread in &receiver_thread_ids {
                if !self.agents.rows.contains_key(thread)
                    && self.native_thread.as_ref() != Some(thread)
                {
                    out.extend(self.helper_row(
                        format!("agent:{thread}"),
                        Some(thread.as_str()),
                        title,
                        prompt,
                        parent.clone(),
                        now,
                    ));
                }
            }
        }
        if completed {
            for (thread, state) in &agents_states {
                out.extend(self.apply_state(thread, state, now));
            }
        }
        out
    }

    fn apply_state(
        &mut self,
        thread: &str,
        state: &wire::CollabAgentState,
        now: i64,
    ) -> Option<EngineOutput> {
        use wire::CollabAgentStatus as Told;
        let status = match state.status {
            Told::PendingInit | Told::Running => ItemStatus::Running,
            Told::Interrupted => ItemStatus::Interrupted,
            Told::Completed => ItemStatus::Completed,
            Told::Errored | Told::NotFound => ItemStatus::Failed,
            Told::Shutdown => ItemStatus::Cancelled,
            Told::Unknown => return None,
        };
        let row = self.agents.rows.get(thread)?.clone();
        let store = &mut self.book.turn.as_mut()?.store;
        let kept = store.get(&row)?;
        let over = kept.status.is_terminal();
        let ItemBody::Subagent {
            progress, result, ..
        } = &kept.body
        else {
            return None;
        };
        let message = state
            .message
            .as_deref()
            .map(str::trim)
            .filter(|message| !message.is_empty());
        // A helper that is over stays so. Its answer may still come with the state.
        let news = if over {
            status.is_terminal() && result.is_none() && message.is_some()
        } else {
            status != kept.status || (message.is_some() && progress.as_deref() != message)
        };
        if !news {
            return None;
        }
        store.update(&row, now, |item| {
            if let ItemBody::Subagent {
                progress, result, ..
            } = &mut item.body
            {
                if status.is_terminal() {
                    if result.is_none() {
                        *result = message.map(str::to_owned);
                    }
                } else if let Some(message) = message {
                    *progress = Some(message.to_owned());
                }
            }
            if !over {
                item.finish(status, now);
            }
        })
    }

    /// The first step of a helper that has no thread yet.
    fn unnamed_row(&self, parent: Option<&ItemId>) -> Option<ItemId> {
        self.book
            .turn
            .as_ref()?
            .store
            .items()
            .iter()
            .find(|item| {
                matches!(item.body, ItemBody::Subagent { .. })
                    && item.status == ItemStatus::Running
                    && item.parent_id.as_ref() == parent
                    && !self.agents.rows.values().any(|row| *row == item.id)
            })
            .map(|item| item.id.clone())
    }

    pub(super) fn on_activity(
        &mut self,
        activity: wire::ThreadItem,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        use wire::SubAgentActivityKind as Kind;
        let wire::ThreadItem::SubAgentActivity {
            agent_path,
            agent_thread_id: thread,
            kind,
            ..
        } = activity
        else {
            return Vec::new();
        };
        if self.native_thread.as_ref() == Some(&thread) {
            return Vec::new();
        }
        if let Some(row) = self.agents.rows.get(&thread).cloned() {
            let status = match kind {
                Kind::Interrupted => ItemStatus::Interrupted,
                Kind::Completed => ItemStatus::Completed,
                _ => return Vec::new(),
            };
            let Some(turn) = self.book.turn.as_mut() else {
                return Vec::new();
            };
            let open = turn
                .store
                .get(&row)
                .is_some_and(|item| !item.status.is_terminal());
            return open
                .then(|| turn.store.complete(&row, status, now))
                .flatten()
                .into_iter()
                .collect();
        }
        if !matches!(kind, Kind::Started | Kind::Interacted) {
            return Vec::new();
        }
        if let Some(row) = self.unnamed_row(parent.as_ref()) {
            return self.register(&thread, row, now);
        }
        let title = Some(agent_path.trim()).filter(|path| !path.is_empty());
        self.helper_row(
            format!("agent:{thread}"),
            Some(thread.as_str()),
            title,
            None,
            parent,
            now,
        )
    }

    fn note_said(&mut self, item: &Value, completed: bool, thread: &str) {
        if completed && item["type"].as_str() == Some("agentMessage") {
            if let Some(said) = item["text"].as_str().filter(|said| !said.trim().is_empty()) {
                self.agents.said.insert(thread.to_owned(), said.to_owned());
            }
        }
    }

    /// What a helper leaves behind: its last words, or why it failed.
    fn last_words(&mut self, params: &Value, thread: &str) -> Option<String> {
        let said = self.agents.said.remove(thread);
        params["turn"]["error"]["message"]
            .as_str()
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .map(str::to_owned)
            .or(said)
    }

    pub(super) fn on_child(
        &mut self,
        method: &str,
        params: &Value,
        thread: &str,
        now: i64,
    ) -> Vec<EngineOutput> {
        use wire::notification as n;
        let Some(row) = self.agents.rows.get(thread).cloned() else {
            if self.agents.announced.contains(thread) && self.agents.early.len() < MOST_EARLY {
                self.agents
                    .early
                    .push((thread.to_owned(), method.to_owned(), params.clone()));
            }
            return Vec::new();
        };
        if method == n::TURN_STARTED {
            if let Some(turn) = params["turn"]["id"].as_str() {
                self.agents.turns.insert(thread.to_owned(), turn.to_owned());
            }
        }
        if self.outlived.get(&row).is_some() {
            return self.on_late_child(method, params, thread, &row, now);
        }
        if let Some(out) = self.stream(method, params, Some(&row), now) {
            return out;
        }
        match method {
            n::TURN_STARTED => {
                self.agents.said.remove(thread);
                self.wake_row(&row, now).into_iter().collect()
            }
            n::ITEM_STARTED | n::ITEM_COMPLETED => {
                let item = &params["item"];
                let completed = method == n::ITEM_COMPLETED;
                self.note_said(item, completed, thread);
                let mut out = self.on_item(item, completed, Some(row.clone()), now);
                let step = (!completed)
                    .then(|| {
                        out.iter()
                            .rev()
                            .filter_map(EngineOutput::item)
                            .find_map(|item| {
                                (item.parent_id.as_ref() == Some(&row))
                                    .then(|| doing(item.title.as_deref(), &item.body))
                                    .flatten()
                            })
                    })
                    .flatten();
                out.extend(step.and_then(|step| self.row_progress(&row, step, now)));
                out
            }
            n::ERROR if params["willRetry"].as_bool() == Some(true) => params["error"]["message"]
                .as_str()
                .map(|message| clip(message, PROGRESS_CHARS))
                .and_then(|message| self.row_progress(&row, message, now))
                .into_iter()
                .collect(),
            n::TURN_COMPLETED => {
                let status = ended_as(params);
                let result = self.last_words(params, thread);
                self.agents.turns.remove(thread);
                let Some(turn) = self.book.turn.as_mut() else {
                    return Vec::new();
                };
                let mut out: Vec<EngineOutput> = turn
                    .store
                    .update(&row, now, |item| {
                        if let ItemBody::Subagent { result: kept, .. } = &mut item.body {
                            if result.is_some() {
                                *kept = result;
                            }
                        }
                        item.finish(status, now);
                    })
                    .into_iter()
                    .collect();
                let open: Vec<ItemId> = turn
                    .store
                    .items()
                    .iter()
                    .filter(|item| {
                        item.parent_id.as_ref() == Some(&row)
                            && !item.status.is_terminal()
                            && !item.body.is_request()
                            && !matches!(item.body, ItemBody::Subagent { .. })
                    })
                    .map(|item| item.id.clone())
                    .collect();
                for id in open {
                    out.extend(turn.store.update(&id, now, |item| {
                        let status = left_as(&item.body, status);
                        item.settle(status, now);
                    }));
                }
                out
            }
            _ => Vec::new(),
        }
    }

    /// A helper whose turn is over keeps its row there, and its new steps go under it.
    fn on_late_child(
        &mut self,
        method: &str,
        params: &Value,
        thread: &str,
        row: &ItemId,
        now: i64,
    ) -> Vec<EngineOutput> {
        use wire::notification as n;
        match method {
            n::ITEM_STARTED | n::ITEM_COMPLETED => {
                let item = &params["item"];
                let completed = method == n::ITEM_COMPLETED;
                self.note_said(item, completed, thread);
                if let Some(out) = self.late_item(item, completed, now) {
                    return out;
                }
                if completed {
                    return Vec::new();
                }
                let Some(step) = shown(item, parse::<wire::ThreadItem>(item), false, None) else {
                    return Vec::new();
                };
                let words = doing(step.title.as_deref(), &step.body);
                let mut out: Vec<EngineOutput> = item["id"]
                    .as_str()
                    .filter(|_| KINDS.contains(&step.body.kind()))
                    .and_then(|native| {
                        self.outlived
                            .begin_inside(row, step.body, native, step.title, now)
                    })
                    .into_iter()
                    .collect();
                out.extend(words.and_then(|words| {
                    self.outlived.update(row, |item| {
                        if let ItemBody::Subagent { progress, .. } = &mut item.body {
                            *progress = Some(words);
                        }
                    })
                }));
                out
            }
            n::ITEM_COMMAND_EXECUTION_OUTPUT_DELTA => self.late_output(params).unwrap_or_default(),
            n::TURN_COMPLETED => {
                let result = self.last_words(params, thread);
                let mut out: Vec<EngineOutput> = Vec::new();
                if result.is_some() {
                    out.extend(self.outlived.update(row, |item| {
                        if let ItemBody::Subagent { result: kept, .. } = &mut item.body {
                            *kept = result;
                        }
                    }));
                }
                out.extend(self.outlived.complete(row, ended_as(params), now));
                self.forget_gone();
                out.extend(self.background());
                out
            }
            _ => Vec::new(),
        }
    }

    fn wake_row(&mut self, row: &ItemId, now: i64) -> Option<EngineOutput> {
        let store = &mut self.book.turn.as_mut()?.store;
        if store.get(row)?.status == ItemStatus::Running {
            return None;
        }
        store.update(row, now, |item| {
            item.status = ItemStatus::Running;
            item.completed_at_ms = None;
            if let ItemBody::Subagent {
                progress, result, ..
            } = &mut item.body
            {
                *progress = None;
                *result = None;
            }
        })
    }

    fn row_progress(&mut self, row: &ItemId, words: String, now: i64) -> Option<EngineOutput> {
        let store = &mut self.book.turn.as_mut()?.store;
        match &store.get(row)?.body {
            ItemBody::Subagent { progress, .. } if progress.as_ref() != Some(&words) => {}
            _ => return None,
        }
        store.update(row, now, |item| {
            if let ItemBody::Subagent { progress, .. } = &mut item.body {
                *progress = Some(words);
            }
        })
    }
}
