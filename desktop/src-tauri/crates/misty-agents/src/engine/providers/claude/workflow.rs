//! A workflow of Claude Code's: one helper that runs others in phases. Claude tells about them in snapshots, and what
//! each of them says is only in a file of its own.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::Value;

use crate::engine::ids::{ItemId, NativeRef};
use crate::engine::items::{ItemBody, ItemStatus};
use crate::engine::output::EngineOutput;

use super::super::members::{Said, Wanted};
use super::{text_of, words_of, Effect, State};

const TASK_TYPE: &str = "local_workflow";

/// What the result of the call that started a workflow says: that it goes on, and where its helpers' words are.
pub(super) fn launched(said: Option<&Value>) -> bool {
    said.is_some_and(|said| said["taskType"].as_str() == Some(TASK_TYPE))
}

pub(super) fn name_of(value: &Value) -> Option<String> {
    (value["task_type"].as_str() == Some(TASK_TYPE))
        .then(|| text_of(value, "workflow_name"))
        .flatten()
        .map(|name| format!("Workflow: {name}"))
}

/// What Claude last said about one of the helpers.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    label: String,
    /// `None` while it waits for its turn.
    status: Option<ItemStatus>,
    attempt: Option<u64>,
    agent: Option<String>,
    phase: Option<u64>,
    prompt: Option<String>,
    result: Option<String>,
    /// Taken over from an earlier run.
    cached: bool,
}

impl Seen {
    fn read(entry: &Value) -> Option<(u64, Self)> {
        let begun = entry["startedAt"].as_u64().is_some();
        let status = match entry["state"].as_str().unwrap_or("") {
            "queued" => None,
            // Claude says this as soon as it is planned.
            "start" if !begun => None,
            "done" => Some(ItemStatus::Completed),
            // One that ended because the whole run was stopped says the same.
            "error" if entry["endedWithRun"].as_str() == Some("stopped") => {
                Some(ItemStatus::Cancelled)
            }
            "error" => Some(ItemStatus::Failed),
            _ => Some(ItemStatus::Running),
        };
        let seen = Self {
            label: text_of(entry, "label")?,
            status,
            attempt: entry["attempt"].as_u64(),
            agent: text_of(entry, "agentId"),
            phase: entry["phaseIndex"].as_u64(),
            prompt: text_of(entry, "promptPreview"),
            result: text_of(entry, "resultPreview"),
            cached: entry["cached"].as_bool() == Some(true),
        };
        Some((entry["index"].as_u64()?, seen))
    }

    fn over(&self) -> bool {
        self.status.is_some_and(ItemStatus::is_terminal)
    }

    /// Fills in what this one leaves out.
    fn with(mut self, other: Self) -> Self {
        self.attempt = self.attempt.or(other.attempt);
        self.agent = self.agent.or(other.agent);
        self.phase = self.phase.or(other.phase);
        self.prompt = self.prompt.or(other.prompt);
        self.result = self.result.or(other.result);
        self.cached |= other.cached;
        self
    }

    /// Snapshots can come late. One of an earlier try says nothing new, and what is over stays over until the next try.
    fn then(self, next: Self) -> Self {
        let (tried, tries) = (
            self.attempt.unwrap_or(1),
            next.attempt.or(self.attempt).unwrap_or(1),
        );
        if tries < tried {
            return self;
        }
        if tries > tried {
            return next.with(Self {
                phase: self.phase,
                ..Self::default()
            });
        }
        // Claude can say only later that it was the stop that ended it.
        if self.status == Some(ItemStatus::Failed) && next.status == Some(ItemStatus::Cancelled) {
            return next.with(self);
        }
        let back = (self.over() && next.status != self.status)
            || (self.status.is_some() && next.status.is_none());
        if back {
            self.with(next)
        } else {
            next.with(self)
        }
    }
}

#[derive(Default)]
struct Phase {
    title: String,
    item: Option<ItemId>,
    shown: Option<ItemStatus>,
}

#[derive(Default)]
struct Member {
    seen: Seen,
    item: Option<ItemId>,
    shown: Option<Seen>,
    /// Whose words are read, and what ends the reading.
    read: Option<(String, Arc<AtomicBool>)>,
    /// The message it writes now, and its last whole answer.
    message: (String, String),
    answer: Option<String>,
}

impl Member {
    fn stop_reading(&self) {
        if let Some((_, stop)) = &self.read {
            stop.store(true, Ordering::SeqCst);
        }
    }

    /// Keeps what it says. True when that was its answer.
    fn hear(&mut self, line: &Value) -> bool {
        if line["type"].as_str() != Some("assistant") {
            return false;
        }
        let message = &line["message"];
        let id = message["id"].as_str().unwrap_or("");
        if self.message.0 != id {
            self.message = (id.to_owned(), String::new());
        }
        let words = words_of(&message["content"]);
        let text = &mut self.message.1;
        if !words.trim().is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(words.trim());
        }
        let ends = message["stop_reason"]
            .as_str()
            .is_some_and(|why| why != "tool_use");
        if !ends || text.is_empty() {
            return false;
        }
        self.answer = Some(text.clone());
        true
    }

    fn result(&self) -> Option<String> {
        self.answer.clone().or_else(|| self.seen.result.clone())
    }
}

#[derive(Default)]
pub(super) struct Workflow {
    /// Its own row, once Claude said that it started.
    run: Option<ItemId>,
    phases: BTreeMap<u64, Phase>,
    members: BTreeMap<u64, Member>,
    /// Where the words of its helpers are.
    folder: Option<PathBuf>,
}

impl Workflow {
    /// `stopped` when this snapshot tells that the whole run was stopped. Older versions then call its helpers failed.
    fn take(&mut self, progress: &Value, stopped: bool) {
        for entry in progress.as_array().into_iter().flatten() {
            match entry["type"].as_str() {
                Some("workflow_phase") => {
                    if let (Some(index), Some(title)) =
                        (entry["index"].as_u64(), text_of(entry, "title"))
                    {
                        self.phases.entry(index).or_default().title = title;
                    }
                }
                Some("workflow_agent") => {
                    let Some((index, mut seen)) = Seen::read(entry) else {
                        continue;
                    };
                    if let Some(phase) = seen.phase {
                        let phase = self.phases.entry(phase).or_default();
                        if phase.title.is_empty() {
                            phase.title = text_of(entry, "phaseTitle").unwrap_or_default();
                        }
                    }
                    let known = self.members.get(&index).map(|member| &member.seen);
                    let failed_before = known.is_some_and(|known| {
                        known.status == Some(ItemStatus::Failed)
                            && seen.attempt.unwrap_or(1) <= known.attempt.unwrap_or(1)
                    });
                    if stopped && seen.status == Some(ItemStatus::Failed) && !failed_before {
                        seen.status = Some(ItemStatus::Cancelled);
                    }
                    let known = known.cloned();
                    let agent = known.as_ref().and_then(|known| known.agent.clone());
                    let member = self.members.entry(index).or_default();
                    member.seen = match known {
                        Some(known) => known.then(seen),
                        None => seen,
                    };
                    if member.seen.agent != agent {
                        member.answer = None;
                    }
                }
                _ => {}
            }
        }
    }

    fn stop_reading(&self) {
        self.members.values().for_each(Member::stop_reading);
    }

    /// How a phase stands. The last one with helpers can still get more, so it goes on until the workflow ends.
    fn standing(&self, phase: u64, ended: Option<ItemStatus>) -> ItemStatus {
        let states: Vec<Option<ItemStatus>> = self
            .members
            .values()
            .filter(|member| member.seen.phase == Some(phase))
            .map(|member| member.seen.status)
            .collect();
        let over = |state: &Option<ItemStatus>| state.is_some_and(ItemStatus::is_terminal);
        if states.iter().all(Option::is_none) {
            return ended.unwrap_or(ItemStatus::Pending);
        }
        let later = self
            .members
            .values()
            .any(|member| member.seen.phase > Some(phase));
        if !states.iter().all(over) || (!later && ended.is_none()) {
            ItemStatus::Running
        } else if states.contains(&Some(ItemStatus::Cancelled)) {
            ItemStatus::Cancelled
        } else if states
            .iter()
            .all(|state| *state == Some(ItemStatus::Failed))
        {
            ItemStatus::Failed
        } else {
            ItemStatus::Completed
        }
    }
}

fn stand(item: &mut crate::engine::items::Item, status: ItemStatus, now: i64) {
    if item.status == ItemStatus::Pending && status != ItemStatus::Pending {
        item.started_at_ms = Some(now);
    }
    if !status.is_terminal() {
        // It can be tried again.
        item.completed_at_ms = None;
    }
    item.finish(status, now);
}

impl State {
    /// What Claude tells about a task, if that is a workflow. Call it before the workflow's own row ends.
    pub(super) fn on_workflow(
        &mut self,
        native: &str,
        value: &Value,
        ended: Option<ItemStatus>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let progress = &value["workflow_progress"];
        let known = self.workflows.contains_key(native)
            || value["task_type"].as_str() == Some(TASK_TYPE)
            || progress.as_array().is_some_and(|list| !list.is_empty());
        let Some(run) = self.subagents.get(native).cloned().filter(|_| known) else {
            return Vec::new();
        };
        if self.step(&run).is_none_or(|item| item.status.is_terminal()) {
            return Vec::new();
        }
        let flow = self.workflows.entry(native.to_owned()).or_default();
        if flow.run.as_ref().is_some_and(|before| *before != run) {
            flow.stop_reading();
            *flow = Workflow::default();
        }
        flow.run = Some(run);
        flow.take(progress, ended == Some(ItemStatus::Cancelled));
        self.show_workflow(native, ended, now)
    }

    /// The call that started the workflow said that it goes on.
    pub(super) fn workflow_launched(
        &mut self,
        native: &str,
        said: Option<&Value>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let flow = self.workflows.entry(native.to_owned()).or_default();
        if let Some(folder) = said.and_then(|said| text_of(said, "transcriptDir")) {
            flow.folder = Some(PathBuf::from(folder));
        }
        self.show_workflow(native, None, now)
    }

    /// Shows the phases and helpers as they stand. `ended` is how the workflow ended, and everything still open with it.
    pub(super) fn show_workflow(
        &mut self,
        native: &str,
        ended: Option<ItemStatus>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(mut flow) = self.workflows.remove(native) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        // Once it is over, only what its helpers still say can come.
        let run = flow.run.clone().filter(|run| {
            ended.is_some()
                || self
                    .step(run)
                    .is_some_and(|item| !item.status.is_terminal())
        });
        if let Some(run) = run {
            out = self.show_inside(native, &run, &mut flow, ended, now);
        }
        self.workflows.insert(native.to_owned(), flow);
        out
    }

    fn show_inside(
        &mut self,
        native: &str,
        run: &ItemId,
        flow: &mut Workflow,
        ended: Option<ItemStatus>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        for (index, phase) in &mut flow.phases {
            if phase.title.is_empty() {
                phase.title = index.to_string();
            }
            if phase.item.is_none() {
                let title = format!("Phase: {}", phase.title);
                let name = format!("{native}:phase:{index}");
                let (item, begun) = self.begin_inside(run, run, &name, &title, &phase.title, now);
                out.extend(begun);
                phase.item = item;
            }
        }
        for (index, member) in &mut flow.members {
            if let Some(status) = ended.filter(|_| !member.seen.over()) {
                member.seen.status = Some(status);
            }
            let phase = member.seen.phase.and_then(|phase| flow.phases.get(&phase));
            if member.item.is_none() {
                let label = &member.seen.label;
                let title = match phase {
                    Some(phase) if !label.starts_with(&phase.title) => {
                        format!("{}: {label}", phase.title)
                    }
                    _ => label.clone(),
                };
                let parent = phase.and_then(|phase| phase.item.as_ref()).unwrap_or(run);
                let prompt = member.seen.prompt.as_ref().unwrap_or(label);
                let name = format!("{native}:agent:{index}");
                let (item, begun) = self.begin_inside(run, parent, &name, &title, prompt, now);
                out.extend(begun);
                member.item = item;
            }
            let Some(item) = member.item.clone() else {
                continue;
            };
            if member.shown.as_ref() != Some(&member.seen) {
                let status = member.seen.status.unwrap_or(ItemStatus::Pending);
                let answer = member.result().filter(|_| status.is_terminal());
                let asked = member.seen.prompt.clone();
                out.extend(self.change(&item, now, |item| {
                    if let ItemBody::Subagent { prompt, result, .. } = &mut item.body {
                        *result = answer;
                        if let Some(asked) = asked {
                            *prompt = asked;
                        }
                    }
                    stand(item, status, now);
                }));
                member.shown = Some(member.seen.clone());
            }
            self.read_member(native, *index, flow.folder.as_ref(), member);
        }
        let standing: Vec<(u64, ItemStatus)> = flow
            .phases
            .keys()
            .map(|index| (*index, flow.standing(*index, ended)))
            .collect();
        for (index, status) in standing {
            let Some(phase) = flow.phases.get_mut(&index) else {
                continue;
            };
            if let Some(item) = phase.item.as_ref().filter(|_| phase.shown != Some(status)) {
                out.extend(self.change(item, now, |item| stand(item, status, now)));
                phase.shown = Some(status);
            }
        }
        out
    }

    /// Reads along with what a helper says. What one from an earlier run said isn't part of this chat.
    fn read_member(
        &mut self,
        native: &str,
        index: u64,
        folder: Option<&PathBuf>,
        member: &mut Member,
    ) {
        let (Some(folder), Some(agent)) = (folder, member.seen.agent.clone()) else {
            return;
        };
        if member.seen.cached || member.seen.status.is_none() {
            return;
        }
        if member.read.as_ref().is_none_or(|(read, _)| *read != agent) {
            member.stop_reading();
            let stop = Arc::new(AtomicBool::new(false));
            self.effects.push(Effect::Read(Wanted {
                workflow: native.to_owned(),
                index,
                agent: agent.clone(),
                folder: folder.clone(),
                stop: Arc::clone(&stop),
            }));
            member.read = Some((agent, stop));
        }
        if member.seen.over() {
            member.stop_reading();
        }
    }

    /// Adds a row to the turn the workflow is in, which can have ended before.
    fn begin_inside(
        &mut self,
        run: &ItemId,
        parent: &ItemId,
        native: &str,
        title: &str,
        prompt: &str,
        now: i64,
    ) -> (Option<ItemId>, Vec<EngineOutput>) {
        let Some(store) = self.store_of(run) else {
            return (None, Vec::new());
        };
        let (id, upsert) = store.begin(
            ItemBody::Subagent {
                subagent_id: native.to_owned(),
                prompt: prompt.to_owned(),
                progress: None,
                result: None,
            },
            Some(NativeRef::Strong(native.to_owned())),
            Some(parent.clone()),
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        out.extend(store.update(&id, now, |item| {
            item.title = Some(title.to_owned());
            item.status = ItemStatus::Pending;
        }));
        self.subagents.insert(native.to_owned(), id.clone());
        (Some(id), out)
    }

    /// A line from the file of one of a workflow's helpers.
    pub fn member_said(&mut self, said: &Said, now: i64) -> Vec<Effect> {
        let member = self
            .workflows
            .get_mut(&said.workflow)
            .and_then(|flow| flow.members.get_mut(&said.index))
            .filter(|member| member.seen.agent.as_deref() == Some(said.agent.as_str()));
        let Some(member) = member else {
            return Vec::new();
        };
        let Some(item) = member.item.clone() else {
            return Vec::new();
        };
        let over = member.seen.status.filter(|status| status.is_terminal());
        let Some(line) = &said.line else {
            // Nothing more comes, so what it left open is over with it.
            let mut out = Vec::new();
            if let Some(status) = over {
                for id in self.open_inside(&item) {
                    out.extend(self.change(&id, now, |item| item.finish(status, now)));
                }
            }
            return out.into_iter().map(Effect::Out).collect();
        };
        let answered = member.hear(line).then(|| member.answer.clone()).flatten();
        let mut frame = line.clone();
        frame["parent_tool_use_id"] =
            Value::from(format!("{}:agent:{}", said.workflow, said.index));
        let mut effects = self.on_frame(&frame, now);
        if let Some(answer) = answered.filter(|_| over.is_some()) {
            let out = self.change(&item, now, |item| {
                if let ItemBody::Subagent { result, .. } = &mut item.body {
                    *result = Some(answer);
                }
            });
            effects.extend(out.into_iter().map(Effect::Out));
        }
        effects
    }

    /// Forgets the workflows that are over. `all` when the program is gone and so are they.
    pub(super) fn drop_workflows(&mut self, all: bool) {
        let mut flows = std::mem::take(&mut self.workflows);
        flows.retain(|_, flow| {
            let goes_on = !all
                && flow
                    .run
                    .as_ref()
                    .and_then(|run| self.step(run))
                    .is_some_and(|item| !item.status.is_terminal());
            if !goes_on {
                flow.stop_reading();
            }
            goes_on
        });
        self.workflows = flows;
    }
}

#[cfg(test)]
#[path = "workflow_tests.rs"]
mod tests;
