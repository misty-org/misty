//! Agents a Bot starts for parts of its job (`helpers.start` and `helpers.wait`).
//!
//! A Bot has no shell and no file tools of its own, so real project work goes to an ordinary agent. The owner
//! approves each start on a signed card that shows every task. Agents work only in a folder that is on the Bot's
//! signed card and linked in Misty on this computer. They may change its files; anything else they ask for reaches
//! the owner as one more signed question of the Bot's job. They stop when the Bot's turn ends.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::bot_lockdown::helper_run;
use engine::EngineKind;
use protocol::HostEvent;
use serde_json::{json, Map, Value};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::Notify;

use crate::bot_worker::now_ms;
use crate::mcp_server::{ApprovalOutcome, HostMcpRun, OwnerQuestion};
use crate::remote_control::{
    computer_name, lock, random_id, RemoteControl, RemoteTurnStartParams, RemoteTurnStartResult,
    REMOTE_ENGINE_CLIENT,
};

const PER_CALL: usize = 3;
const PER_JOB: usize = 6;
const TASK_CHARS: usize = 4_000;
const TITLE_CHARS: usize = 60;
const ANSWER_CHARS: usize = 6_000;
/// Shorter than the time an agent waits for one tool call.
const HOLD: Duration = Duration::from_secs(240);
const LONGEST: Duration = Duration::from_secs(45 * 60);

fn clip(text: &str, limit: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let kept: String = text.chars().take(limit.saturating_sub(1)).collect();
    format!("{kept}…")
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HelperTask {
    engine: EngineKind,
    title: String,
    task: String,
}

/// What the owner is asked to approve, checked before they are asked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HelperPlan {
    folder: PathBuf,
    tasks: Vec<HelperTask>,
}

impl HelperPlan {
    fn folder_name(&self) -> String {
        self.folder.file_name().map_or_else(
            || self.folder.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub(crate) fn question(&self) -> String {
        let (agents, they, them) = match self.tasks.len() {
            1 => ("1 agent".to_owned(), "It", "it"),
            many => (format!("{many} agents"), "They", "them"),
        };
        format!(
            "Start {agents} in “{}”? {they} can change its files and run sandboxed commands. Changes anywhere else ask you first or are blocked. Stopping the Bot stops {them} too.",
            self.folder_name()
        )
    }

    /// The exact tasks, one line for each agent.
    pub(crate) fn details(&self) -> Value {
        let mut details = Map::new();
        for task in &self.tasks {
            let name = task.engine.display_name();
            let mut label = name.to_owned();
            let mut number = 2;
            while details.contains_key(&label) {
                label = format!("{name} {number}");
                number += 1;
            }
            details.insert(label, json!(task.task));
        }
        Value::Object(details)
    }
}

/// Reads the tasks. The folder is checked by the caller, because it depends on this computer.
fn parse_tasks(args: &Value) -> Result<Vec<HelperTask>, String> {
    let given = args["tasks"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if given.is_empty() || given.len() > PER_CALL {
        return Err(format!("Give 1 to {PER_CALL} tasks."));
    }
    given
        .iter()
        .enumerate()
        .map(|(index, raw)| {
            let number = index + 1;
            let agent = raw["agent"].as_str().unwrap_or("").trim().to_lowercase();
            let engine = EngineKind::from_id(&agent)
                .ok_or_else(|| format!("Task {number} names an unknown agent \"{agent}\"."))?;
            if helper_run(engine).is_none() {
                return Err(format!(
                    "{} has no sandbox Misty can use here, so a Bot can't start it.",
                    engine.display_name()
                ));
            }
            let task = raw["task"].as_str().unwrap_or("").trim();
            if task.is_empty() || task.chars().count() > TASK_CHARS {
                return Err(format!(
                    "Task {number} needs instructions of up to {TASK_CHARS} characters."
                ));
            }
            let title = raw["title"]
                .as_str()
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| task.lines().next().unwrap_or(task));
            Ok(HelperTask {
                engine,
                title: clip(title, TITLE_CHARS),
                task: task.to_owned(),
            })
        })
        .collect()
}

fn helper_prompt(task: &str) -> String {
    format!(
        "You are doing one part of a larger job for the user. Finish it completely on your own; there is no one to \
         ask. Other agents may be changing other files in this folder at the same time, so change only what your part \
         needs and leave your changes uncommitted.\n\nYour part:\n{task}\n\nEnd with one or two plain sentences that \
         say what you did."
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HelperState {
    Working,
    NeedsYou,
    Completed,
    Failed,
    Stopped,
}

impl HelperState {
    fn over(self) -> bool {
        !matches!(self, Self::Working | Self::NeedsYou)
    }

    /// The word the Bot reads.
    fn word(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::NeedsYou => "waiting_for_owner",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
        }
    }

    /// The status of its item in the Bot's turn.
    fn status(self) -> &'static str {
        match self {
            Self::Working => "running",
            Self::NeedsYou => "waiting",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Stopped => "cancelled",
        }
    }
}

#[derive(Clone)]
struct Helper {
    id: String,
    /// The Bot's thread and the turn that started it, where its progress shows.
    thread: String,
    turn: String,
    session: String,
    engine: EngineKind,
    title: String,
    task: String,
    state: HelperState,
    answer: String,
    started_ms: u64,
    stop: Arc<Notify>,
}

impl Helper {
    fn item_id(&self) -> String {
        format!("helper:{}", self.id)
    }

    fn told(&self) -> Value {
        json!({
            "id": self.id,
            "agent": self.engine.id(),
            "title": self.title,
            "state": self.state.word(),
            "answer": self.answer,
        })
    }

    fn item(&self) -> Value {
        json!({
            "id": self.item_id(),
            "threadId": self.thread,
            "turnId": self.turn,
            "parentId": null,
            "ordinal": 0,
            "status": self.state.status(),
            "title": format!("{}: {}", self.engine.display_name(), self.title),
            "startedAtMs": self.started_ms,
            "completedAtMs": self.state.over().then(now_ms),
            "native": null,
            "type": "subagent",
            "subagentId": self.id,
            "prompt": self.task,
            "progress": null,
            "result": self.state.over().then_some(&self.answer),
        })
    }

    /// One of its steps, shown under it in the Bot's turn.
    fn step(&self, step: &Value) -> Option<Value> {
        if !matches!(
            step["type"].as_str(),
            Some("command" | "command_execution" | "file_change" | "file_read" | "search" | "tool")
        ) {
            return None;
        }
        let mut step = step.clone();
        step["id"] = json!(format!(
            "{}:{}",
            self.item_id(),
            step["id"].as_str().unwrap_or_default()
        ));
        step["threadId"] = json!(self.thread);
        step["turnId"] = json!(self.turn);
        step["parentId"] = json!(self.item_id());
        step["native"] = Value::Null;
        Some(step)
    }
}

/// The agents each running Bot job started.
#[derive(Default)]
pub(crate) struct BotHelpers {
    jobs: Mutex<HashMap<String, Vec<Helper>>>,
    changed: Notify,
}

impl BotHelpers {
    fn of(&self, job: &str) -> Vec<Helper> {
        lock(&self.jobs).get(job).cloned().unwrap_or_default()
    }

    fn change(&self, job: &str, id: &str, change: impl FnOnce(&mut Helper)) -> Option<Helper> {
        let changed = {
            let mut jobs = lock(&self.jobs);
            let helper = jobs.get_mut(job)?.iter_mut().find(|kept| kept.id == id)?;
            change(helper);
            helper.clone()
        };
        self.changed.notify_waiters();
        Some(changed)
    }

    /// Stops what still works for a job. Each one closes its own session.
    pub(crate) fn stop_all(&self, job: &str) {
        for helper in self.of(job).iter().filter(|helper| !helper.state.over()) {
            helper.stop.notify_one();
        }
    }

    /// Ends a job. Its agents are stopped and forgotten.
    pub(crate) fn forget(&self, job: &str) {
        self.stop_all(job);
        lock(&self.jobs).remove(job);
        self.changed.notify_waiters();
    }
}

fn cost_cents(usage: &Value) -> Option<i64> {
    ["total_cost_usd", "cost_usd", "costUsd"]
        .iter()
        .find_map(|name| usage[*name].as_f64())
        .map(|usd| (usd * 100.0).round() as i64)
}

impl RemoteControl {
    /// The folder on the Bot's signed card where its agents may work. It also has to be linked in Misty here.
    fn helper_folder(&self, config: &HostMcpRun, asked: &str) -> Result<PathBuf, String> {
        let folders = &self.project_bridge.folders;
        let linked = folders.workspaces();
        let mut on_card = config
            .card
            .allowed_projects
            .iter()
            .filter(|project| Path::new(project.as_str()).is_absolute())
            .filter_map(|project| folders.open(Path::new(project)).ok())
            .filter(|folder| linked.iter().any(|root| folder.starts_with(root)));
        if asked.is_empty() {
            return on_card.next().ok_or_else(|| {
                "This Bot has no project folder it may start agents in. The owner can add one to the Bot's card, and it has to be a folder that is open in Misty on this computer.".to_owned()
            });
        }
        let named = |folder: &PathBuf| {
            folder.as_path() == Path::new(asked)
                || folder.file_name().is_some_and(|name| name == asked)
                || folders
                    .open(Path::new(asked))
                    .is_ok_and(|real| real == *folder)
        };
        on_card
            .find(named)
            .ok_or_else(|| format!("“{asked}” isn't a project this Bot may start agents in."))
    }

    pub(crate) fn plan_helpers(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<HelperPlan, String> {
        let tasks = parse_tasks(args)?;
        if self.helpers.of(&config.job_id).len() + tasks.len() > PER_JOB {
            return Err(format!("One job can start up to {PER_JOB} agents."));
        }
        let folder = self.helper_folder(config, args["folder"].as_str().unwrap_or("").trim())?;
        Ok(HelperPlan { folder, tasks })
    }

    /// Starts the agents the owner approved. One that can't start says why and doesn't hold back the others.
    pub(crate) async fn start_helpers(
        self: &Arc<Self>,
        config: &HostMcpRun,
        plan: HelperPlan,
    ) -> Result<Value, String> {
        let Some(job) = config.active_job.as_ref() else {
            return Err("Only a running Bot job can start agents.".into());
        };
        let (thread, turn) = {
            let job = lock(job);
            (job.session_id.clone(), job.turn_id.clone())
        };
        if self.active_jobs.get(&config.job_id).is_none() {
            return Err("The Bot's job has ended. No agent was started.".into());
        }
        let mut started = Vec::new();
        for task in plan.tasks {
            let id = random_id("bh_");
            let helper = Helper {
                session: format!("bot_helper_{id}"),
                id,
                thread: thread.clone(),
                turn: turn.clone(),
                engine: task.engine,
                title: task.title,
                task: task.task,
                state: HelperState::Working,
                answer: String::new(),
                started_ms: now_ms(),
                stop: Arc::new(Notify::new()),
            };
            lock(&self.helpers.jobs)
                .entry(config.job_id.clone())
                .or_default()
                .push(helper.clone());
            self.show_helper(&helper);
            started.push(helper.id.clone());
            if let Err(why) = self.start_helper(config, &helper, &plan.folder).await {
                self.end_helper(config, &helper.id, HelperState::Failed, why);
            }
            // The owner may have stopped the Bot meanwhile.
            if self.active_jobs.get(&config.job_id).is_none() {
                helper.stop.notify_one();
                self.helpers.forget(&config.job_id);
                return Err("The Bot's job has ended, so its agents were stopped.".into());
            }
        }
        let agents: Vec<Value> = self
            .helpers
            .of(&config.job_id)
            .iter()
            .filter(|helper| started.contains(&helper.id))
            .map(Helper::told)
            .collect();
        Ok(json!({
            "agents": agents,
            "next": "Call helpers_wait until every agent has finished. Agents still working when your turn ends are stopped.",
        }))
    }

    async fn start_helper(
        self: &Arc<Self>,
        config: &HostMcpRun,
        helper: &Helper,
        folder: &Path,
    ) -> Result<(), String> {
        let run_id = random_id("bhrun_");
        let (sink, hears) = self.hear_session(&helper.session);
        let started = self.start_remote_turn(RemoteTurnStartParams {
            session: helper.session.clone(),
            run_id: run_id.clone(),
            request_id: run_id.clone(),
            client_message_id: run_id.clone(),
            provider: helper.engine.id().to_owned(),
            model: None,
            effort: None,
            location: Some(folder.to_string_lossy().into_owned()),
            instructions: None,
            // `approved_here` chooses the mode and the sandbox.
            approval_policy: None,
            prompt: helper_prompt(&helper.task),
            prompt_prefix: None,
            attachments: Vec::new(),
            files: Vec::new(),
            sender: self.owner_actor_id("bot-helper"),
            owner_client: REMOTE_ENGINE_CLIENT,
            host_label: computer_name(),
            // `helper_folder` checked it against the signed card and the linked folders.
            project: true,
            approved_here: true,
            verified_card: None,
            origin_kind: "bot".to_owned(),
        });
        let fut = match started {
            Ok(RemoteTurnStartResult::Dispatched { fut, .. }) => fut,
            Ok(RemoteTurnStartResult::Replayed(_)) => {
                self.clients.remove_broadcast_sink(sink);
                return Err("This agent was already started.".into());
            }
            Err((_, why)) => {
                self.clients.remove_broadcast_sink(sink);
                return Err(why);
            }
        };
        if let Err(error) = fut.await {
            self.clients.remove_broadcast_sink(sink);
            drop(self.engines.close(&helper.session).await);
            return Err(error.to_string());
        }
        let (this, config, helper) = (self.clone(), config.clone(), helper.clone());
        self.runtime.spawn(async move {
            let (state, answer) = this.follow_helper(&config, &helper, &run_id, hears).await;
            this.clients.remove_broadcast_sink(sink);
            drop(this.engines.close(&helper.session).await);
            this.end_helper(&config, &helper.id, state, answer);
        });
        Ok(())
    }

    /// Follows an agent to its end, and brings what it asks for to the owner.
    async fn follow_helper(
        self: &Arc<Self>,
        config: &HostMcpRun,
        helper: &Helper,
        run_id: &str,
        mut events: UnboundedReceiver<HostEvent>,
    ) -> (HelperState, String) {
        let mut answer = String::new();
        let mut asked = HashSet::new();
        let mut cost = 0;
        let limit = tokio::time::sleep(LONGEST);
        tokio::pin!(limit);
        let ended = loop {
            let event = tokio::select! {
                event = events.recv() => event,
                () = helper.stop.notified() => {
                    break (HelperState::Stopped, "It was stopped before it finished.".to_owned());
                }
                () = &mut limit => {
                    break (HelperState::Stopped, "It worked for too long and was stopped.".to_owned());
                }
            };
            let Some(HostEvent::EngineOutput { output, .. }) = event else {
                break (
                    HelperState::Failed,
                    "The agent closed before it finished.".to_owned(),
                );
            };
            let Ok(output) = serde_json::from_str::<Value>(&output) else {
                continue;
            };
            let data = &output["data"];
            match output["type"].as_str() {
                Some("usage_updated") => cost = cost_cents(data).unwrap_or(cost),
                Some("terminal") if data["turnId"] == run_id => {
                    break match data["outcome"].as_str() {
                        Some("completed") => (HelperState::Completed, answer),
                        Some("failed") => (
                            HelperState::Failed,
                            data["failure"]["message"]
                                .as_str()
                                .unwrap_or("The agent failed.")
                                .to_owned(),
                        ),
                        _ => (HelperState::Stopped, answer),
                    };
                }
                Some("item_upserted") if data["turnId"] == run_id => match data["type"].as_str() {
                    Some("assistant_message") if data["parentId"].is_null() => {
                        if let Some(text) =
                            data["text"].as_str().filter(|text| !text.trim().is_empty())
                        {
                            answer = text.to_owned();
                        }
                    }
                    Some("approval_request") if data["answer"].is_null() => {
                        let request = data["requestId"].as_str().unwrap_or("").to_owned();
                        if !request.is_empty() && asked.insert(request.clone()) {
                            self.ask_for_helper(config, helper, request, data);
                        }
                    }
                    Some("input_request") if data["answers"].is_null() => {
                        break (
                                HelperState::Failed,
                                "The agent stopped to ask a question, and there is no one to answer it here. Give it a task that says everything it needs.".to_owned(),
                            );
                    }
                    _ => {
                        if let Some(step) = helper.step(data) {
                            self.show_in_turn(&helper.thread, &step);
                        }
                    }
                },
                _ => {}
            }
        };
        if let Some(job) = config.active_job.as_ref() {
            let mut job = lock(job);
            job.cost_cents = job.cost_cents.saturating_add(cost);
        }
        ended
    }

    /// Asks the owner in the Bot's own chat. No answer in time counts as a no.
    fn ask_for_helper(
        self: &Arc<Self>,
        config: &HostMcpRun,
        helper: &Helper,
        request: String,
        item: &Value,
    ) {
        let name = helper.engine.display_name();
        let wants = item["prompt"].as_str().unwrap_or("").trim();
        let question = OwnerQuestion {
            action: "helpers.permission".to_owned(),
            summary: format!("{name} needs your permission"),
            details: json!({
                "Agent": format!("{name}: {}", helper.title),
                "Wants to": clip(if wants.is_empty() { "Use a tool" } else { wants }, 2_000),
            }),
            audience: "owneronly".to_owned(),
            taint_sources: Vec::new(),
        };
        let (this, config, helper) = (self.clone(), config.clone(), helper.clone());
        self.runtime.spawn(async move {
            this.turn_helper(&config, &helper.id, HelperState::NeedsYou);
            let outcome = this
                .mcp_server
                .ask_owner(&config, &random_id("qcall_"), &question)
                .await;
            let decision = match outcome {
                ApprovalOutcome::AllowedOnce => "allow_once",
                ApprovalOutcome::AllowedRun => "allow_thread",
                ApprovalOutcome::Refused(_) | ApprovalOutcome::TimedOut => "deny",
            };
            if let Ok(fut) = this.answer_remote_turn(
                &helper.session,
                request,
                &json!(decision),
                this.owner_actor_id("bot-helper"),
            ) {
                let _ = fut.await;
            }
            this.turn_helper(&config, &helper.id, HelperState::Working);
        });
    }

    fn turn_helper(&self, config: &HostMcpRun, id: &str, state: HelperState) {
        let changed = self.helpers.change(&config.job_id, id, |helper| {
            if !helper.state.over() {
                helper.state = state;
            }
        });
        if let Some(helper) = changed {
            self.show_helper(&helper);
        }
    }

    fn end_helper(&self, config: &HostMcpRun, id: &str, state: HelperState, answer: String) {
        let changed = self.helpers.change(&config.job_id, id, |helper| {
            helper.state = state;
            helper.answer = clip(&answer, ANSWER_CHARS);
        });
        if let Some(helper) = changed {
            self.show_helper(&helper);
        }
    }

    fn show_helper(&self, helper: &Helper) {
        self.show_in_turn(&helper.thread, &helper.item());
    }

    /// Adds an item to the Bot's own turn, so every device that shows the turn shows it.
    fn show_in_turn(&self, thread: &str, item: &Value) {
        self.clients.broadcast_sinks(HostEvent::EngineOutput {
            session: thread.to_owned(),
            seq: 0,
            output: json!({ "type": "item_upserted", "data": item }).to_string(),
        });
    }

    /// Waits until every agent of the job has finished, or for as long as one tool call may take.
    pub(crate) async fn wait_for_helpers(&self, config: &HostMcpRun) -> Result<Value, String> {
        let until = tokio::time::Instant::now() + HOLD;
        loop {
            let changed = self.helpers.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let helpers = self.helpers.of(&config.job_id);
            if helpers.is_empty() {
                return Err("This job has not started any agents.".into());
            }
            let finished = helpers.iter().all(|helper| helper.state.over());
            let late = tokio::time::Instant::now() >= until;
            if finished || late {
                return Ok(json!({
                    "agents": helpers.iter().map(Helper::told).collect::<Vec<_>>(),
                    "all_finished": finished,
                }));
            }
            let _ = tokio::time::timeout_at(until, changed).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(tasks: Value) -> Result<HelperPlan, String> {
        Ok(HelperPlan {
            folder: PathBuf::from("/work/shop"),
            tasks: parse_tasks(&json!({ "tasks": tasks }))?,
        })
    }

    #[test]
    fn the_owner_sees_every_task_before_an_agent_starts() {
        let plan = plan(json!([
            { "agent": "claude", "title": "Cart", "task": "Fix the cart total." },
            { "agent": "codex", "task": "Fix the card check.\nMore words." },
            { "agent": "claude", "task": "Fix the menu." },
        ]))
        .unwrap();
        assert!(plan.question().starts_with("Start 3 agents in “shop”?"));
        let details = plan.details();
        assert_eq!(details["Claude Code"], "Fix the cart total.");
        assert_eq!(details["Claude Code 2"], "Fix the menu.");
        assert_eq!(details["Codex"], "Fix the card check.\nMore words.");
        assert_eq!(plan.tasks[1].title, "Fix the card check.");
    }

    #[test]
    fn bad_tasks_are_refused_before_the_owner_is_asked() {
        assert!(plan(json!([])).is_err());
        assert!(plan(json!([{ "agent": "claude", "task": " " }])).is_err());
        assert!(plan(json!([{ "agent": "nobody", "task": "Do it" }])).is_err());
        // Misty has no sandbox to hold these in.
        assert!(plan(json!([{ "agent": "hermes", "task": "Do it" }])).is_err());
        assert!(plan(json!([{ "agent": "gemini", "task": "Do it" }])).is_err());
        let one = json!({ "agent": "claude", "task": "Do it" });
        assert!(plan(json!([one, one, one, one])).is_err());
    }

    fn helper() -> Helper {
        Helper {
            id: "h1".to_owned(),
            thread: "bot_thread".to_owned(),
            turn: "bjob_1".to_owned(),
            session: "bot_helper_h1".to_owned(),
            engine: EngineKind::Codex,
            title: "Card check".to_owned(),
            task: "Fix the card check.".to_owned(),
            state: HelperState::Working,
            answer: String::new(),
            started_ms: 1,
            stop: Arc::new(Notify::new()),
        }
    }

    #[test]
    fn progress_is_an_item_of_the_bots_own_turn() {
        let mut helper = helper();
        let item: engine::items::Item = serde_json::from_value(helper.item()).unwrap();
        assert_eq!(item.status, engine::items::ItemStatus::Running);
        assert_eq!(item.title.as_deref(), Some("Codex: Card check"));
        helper.state = HelperState::Completed;
        helper.answer = "Fixed.".to_owned();
        let item: engine::items::Item = serde_json::from_value(helper.item()).unwrap();
        assert_eq!(item.status, engine::items::ItemStatus::Completed);
        let step = helper
            .step(
                &json!({ "type": "file_change", "id": "i1", "turnId": "x", "status": "completed" }),
            )
            .unwrap();
        assert_eq!(step["parentId"], "helper:h1");
        assert_eq!(step["turnId"], "bjob_1");
        assert!(helper
            .step(&json!({ "type": "reasoning", "id": "i2" }))
            .is_none());
    }

    #[test]
    fn a_job_that_ends_stops_and_forgets_its_agents() {
        let helpers = BotHelpers::default();
        lock(&helpers.jobs).insert("job".to_owned(), vec![helper()]);
        assert!(helpers
            .change("job", "h1", |kept| kept.state = HelperState::NeedsYou)
            .is_some());
        assert!(helpers.change("other", "h1", |_| ()).is_none());
        helpers.forget("job");
        assert!(helpers.of("job").is_empty());
    }
}
