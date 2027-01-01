//! Agents a Bot starts for parts of its job (`agents.list`, `agents.start`, and `agents.wait`).
//!
//! Each started agent runs as a REAL ordinary Work thread/session (with `started_by` pointing
//! back to the Bot conversation & run, and a child run registered with `parent_run_id`).
//! Started agents outlive the Bot's reply so the owner can open and continue them in Work;
//! they are stopped only if the owner explicitly cancels/stops the run family.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::engine::bot_lockdown::helper_run;
use crate::engine::EngineKind;
use misty_core::protocol::agent_runs::ChatAgent;
use misty_core::protocol::HostEvent;
use serde_json::{json, Map, Value};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::Notify;

use crate::host::bots::bot_jobs::RecordedFact;
use crate::host::bots::bot_turns::{Asked, InWork};
use crate::host::mcp::mcp_server::{ApprovalOutcome, HostMcpRun, OwnerQuestion};
use crate::host::remote::remote_control::{
    computer_name, lock, random_id, RemoteControl, RemoteTurnStartParams, RemoteTurnStartResult,
    REMOTE_ENGINE_CLIENT,
};
use crate::host::runs::run_family::{encoded, NewRun, RunGrant};
use crate::host::runs::wakes::WakeSources;
use misty_core::clock::now_ms_u64 as now_ms;
pub(crate) use misty_core::text::clip;

#[path = "agent_comms_host.rs"]
mod comms_host;

const PER_CALL: usize = 6;
const PER_JOB: usize = 16;
const TASK_CHARS: usize = 4_000;
const TITLE_CHARS: usize = 60;
const ANSWER_CHARS: usize = 6_000;
/// Wait up to a minute per `agents.wait` call; the Bot may call again or finish and let them work.
const HOLD: Duration = Duration::from_secs(60);
const LONGEST: Duration = Duration::from_secs(45 * 60);
/// How many finished agents a conversation still tells about.
const FINISHED_KEPT: usize = 12;
const STOPPED_ANSWER: &str = "It was stopped before it finished.";

fn agent_strength(id: &str) -> &'static str {
    match id {
        "claude" => "Strong at multi-file edits, careful reasoning, debugging, and writing tests.",
        "codex" => "Fast at focused code changes, refactors, shell checks, and repository search.",
        "gemini" => "Good at broad codebase reading, synthesis, and large-context analysis.",
        "grok" => "Good at quick iteration and concise technical answers.",
        _ => "General-purpose coding agent.",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HelperTask {
    pub(crate) engine: EngineKind,
    pub(crate) title: String,
    pub(crate) task: String,
    pub(crate) project_id: Option<String>,
    pub(crate) target_folder: Option<String>,
    pub(crate) target_host_id: Option<String>,
}

/// One planned agent start with its resolved folder, whether that folder is outside the current
/// chat's bound folder, and optional target host ID.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HelperPlanEntry {
    pub(crate) task: HelperTask,
    pub(crate) folder: PathBuf,
    pub(crate) outside_folder: bool,
    pub(crate) target_host_id: Option<String>,
}

/// What the owner is asked to approve, checked before they are asked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HelperPlan {
    pub(crate) entries: Vec<HelperPlanEntry>,
    nested_spawn: bool,
}

impl HelperPlan {
    fn folder_name(path: &Path) -> String {
        path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub(crate) fn outside_folder_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for entry in &self.entries {
            if entry.outside_folder {
                let shown = entry.folder.to_string_lossy().into_owned();
                if !names.contains(&shown) {
                    names.push(shown);
                }
            }
        }
        names
    }

    pub(crate) fn remote_host_ids(&self) -> Vec<String> {
        let mut hosts = Vec::new();
        for entry in &self.entries {
            if let Some(host) = entry.target_host_id.as_deref() {
                if !hosts.iter().any(|existing| existing == host) {
                    hosts.push(host.to_owned());
                }
            }
        }
        hosts
    }

    /// Returns a human-readable approval reason whenever starting this plan MUST ask the owner
    /// (folder outside the current chat's folder, remote computer target, or nested worker spawn).
    pub(crate) fn requires_owner_confirmation(&self) -> Option<String> {
        let mut reasons = Vec::new();
        if let Some(extra) = comms_host::format_plan_extra_confirmation(self) {
            reasons.push(extra);
        }
        if self.nested_spawn {
            reasons.push("A nested worker is asking to start child agents.".to_owned());
        }
        if reasons.is_empty() {
            None
        } else {
            Some(reasons.join(" "))
        }
    }

    pub(crate) fn question(&self) -> String {
        let mut unique_names: Vec<String> = Vec::new();
        for entry in &self.entries {
            let name = Self::folder_name(&entry.folder);
            if !unique_names.contains(&name) {
                unique_names.push(name);
            }
        }
        let place = if unique_names.len() == 1 {
            format!("“{}”", unique_names[0])
        } else {
            unique_names
                .iter()
                .map(|n| format!("“{n}”"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (agents, they) = match self.entries.len() {
            1 => ("1 agent".to_owned(), "It"),
            many => (format!("{many} agents"), "They"),
        };
        let mut prompt = format!(
            "Start {agents} in {place}? {they} will run as ordinary Work chats you can open and keep going after the Bot's reply."
        );
        if let Some(extra) = self.requires_owner_confirmation() {
            prompt.push(' ');
            prompt.push_str(&extra);
        }
        prompt
    }

    /// The exact tasks, one line for each agent (naming its folder and any remote computer).
    pub(crate) fn details(&self) -> Value {
        let mut details = Map::new();
        for entry in &self.entries {
            let name = entry.task.engine.display_name();
            let place = if let Some(host) = entry.target_host_id.as_deref() {
                format!("{} on {host}", Self::folder_name(&entry.folder))
            } else if entry.outside_folder {
                format!("{} — outside folder", entry.folder.to_string_lossy())
            } else {
                Self::folder_name(&entry.folder)
            };
            let mut label = format!("{name} ({place})");
            let mut number = 2;
            while details.contains_key(&label) {
                label = format!("{name} {number} ({place})");
                number += 1;
            }
            details.insert(label, json!(entry.task.task));
        }
        Value::Object(details)
    }
}

/// Reads the tasks. Each task may carry its own `projectId`, `targetFolder`, and `targetHostId`.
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
            let project_id = raw["projectId"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let target_folder = raw
                .get("targetFolder")
                .or_else(|| raw.get("target_folder"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let target_host_id = raw
                .get("targetHostId")
                .or_else(|| raw.get("target_host_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_ascii_lowercase());
            Ok(HelperTask {
                engine,
                title: clip(title, TITLE_CHARS),
                task: task.to_owned(),
                project_id,
                target_folder,
                target_host_id,
            })
        })
        .collect()
}

/// The names to try for a started agent's thread. A workspace has each name once, and two agents can have the same title.
fn thread_names(title: &str, thread_id: &str) -> impl Iterator<Item = String> {
    let title = title.to_owned();
    let mark: String = thread_id
        .chars()
        .rev()
        .filter(char::is_ascii_alphanumeric)
        .take(6)
        .collect();
    std::iter::once(title.clone())
        .chain((2..=5).map({
            let title = title.clone();
            move |number| format!("{title} {number}")
        }))
        .chain(std::iter::once(format!("{title} {mark}")))
}

fn helper_prompt(task: &str) -> String {
    format!(
        "You are doing one part of a larger job for the user. Finish it completely on your own; there is no one to \
         ask. Other agents may be changing other files in this folder at the same time, so change only what your part \
         needs and leave your changes uncommitted.\n\nYour part:\n{task}\n\nEnd with one or two plain sentences that \
         say what you did."
    )
}

/// What an agent that a Bot started may use of Misty: only what the Bot may use too. It has no card of its own to ask
/// for more, so it removes no worktree, changes no settings, and starts no agents that would be without these limits.
fn tools_of_a_bots_agent() -> Vec<String> {
    crate::tools::catalog()
        .iter()
        .filter(|tool| {
            tool.offered_to_caller(crate::tools::CallerKind::Bot)
                && tool.offered_to_caller(crate::tools::CallerKind::OrdinaryChat)
                && !matches!(
                    (tool.domain, tool.action),
                    ("worktree", "remove")
                        | ("agents", "start" | "send_message")
                        | ("app", "settings_update")
                )
        })
        .map(crate::tools::ActionSpec::full_name)
        .collect()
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
    job_id: String,
    family_id: String,
    bot_id: String,
    target_kind: crate::host::runs::wakes::WakeTargetKind,
    run_id: String,
    /// The Bot's conversation and the turn that started it, where its progress shows.
    thread: String,
    turn: String,
    session: String,
    workspace_id: String,
    project_name: String,
    engine: EngineKind,
    title: String,
    task: String,
    state: HelperState,
    answer: String,
    started_ms: u64,
    stop: Arc<Notify>,
}

impl Helper {
    fn wake_kind(&self) -> crate::host::runs::wakes::WakeKind {
        if self.state == HelperState::Completed {
            crate::host::runs::wakes::WakeKind::AgentFinished
        } else {
            crate::host::runs::wakes::WakeKind::AgentStuck
        }
    }

    fn wake_key(&self) -> String {
        format!("helper:{}:{}", self.id, self.state.word())
    }

    fn item_id(&self) -> String {
        format!("helper:{}", self.id)
    }

    fn told(&self) -> Value {
        json!({
            "id": self.id,
            "run_id": self.run_id,
            "session_id": self.session,
            "workspace_id": self.workspace_id,
            "project": self.project_name,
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

/// Where a started agent's chat in Work hears what the agent does. Nobody listens when it has no chat there.
struct Said(Option<UnboundedSender<HostEvent>>);

impl Said {
    fn hear(&self, helper: &Helper, output: &Value) {
        if let Some(said) = &self.0 {
            // Nobody listens anymore once the chat's turn has ended.
            let _ = said.send(HostEvent::EngineOutput {
                session: helper.session.clone(),
                seq: 0,
                output: output.to_string(),
            });
        }
    }

    fn end(&self, helper: &Helper, state: HelperState, why: &str) {
        let outcome = match state {
            HelperState::Completed => "completed",
            HelperState::Failed => "failed",
            _ => "interrupted",
        };
        self.hear(
            helper,
            &json!({ "type": "terminal", "data": {
                "turnId": helper.run_id,
                "outcome": outcome,
                "failure": { "message": why },
            } }),
        );
    }
}

/// The agents started in each Bot conversation (tracked by conversation `thread` so agents
/// outlive individual replies and can still be inspected or waited on in later turns).
#[derive(Default)]
pub(crate) struct BotHelpers {
    /// Keyed by conversation ID (`session_id`, falling back to `job_id` if empty).
    conversations: Mutex<HashMap<String, Vec<Helper>>>,
    /// Scopes currently blocked inside `agents.wait`, so finished helpers deliver there directly.
    waiting_scopes: Mutex<HashMap<String, usize>>,
    changed: Notify,
}

impl BotHelpers {
    pub(crate) fn nested_worker_max_depth(&self) -> u32 {
        crate::host::bots::bot_exchanges::MAX_DELEGATION_DEPTH
    }

    pub(crate) fn is_waiting(&self, scope: &str) -> bool {
        lock(&self.waiting_scopes).get(scope).copied().unwrap_or(0) > 0
    }

    fn enter_wait(&self, scope: &str) {
        *lock(&self.waiting_scopes)
            .entry(scope.to_owned())
            .or_insert(0) += 1;
    }

    fn leave_wait(&self, scope: &str) {
        let mut map = lock(&self.waiting_scopes);
        if let Some(count) = map.get_mut(scope) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                map.remove(scope);
            }
        }
    }
    fn scope_key(session_id: &str, job_id: &str) -> String {
        if !session_id.trim().is_empty() {
            session_id.trim().to_owned()
        } else {
            job_id.to_owned()
        }
    }

    fn of_scope(&self, scope: &str) -> Vec<Helper> {
        lock(&self.conversations)
            .get(scope)
            .cloned()
            .unwrap_or_default()
    }

    fn that(&self, wanted: impl Fn(&Helper) -> bool) -> Vec<Helper> {
        lock(&self.conversations)
            .values()
            .flatten()
            .filter(|helper| wanted(helper))
            .cloned()
            .collect()
    }

    fn of_job(&self, job_id: &str) -> Vec<Helper> {
        self.that(|helper| helper.job_id == job_id)
    }

    fn started_by_family(&self, family_id: &str) -> usize {
        self.that(|helper| helper.family_id == family_id).len()
    }

    /// The agents that still work, each with the run that started it.
    pub(crate) fn runs(&self) -> Vec<(String, String)> {
        self.that(|helper| !helper.state.over())
            .into_iter()
            .map(|helper| (helper.run_id, helper.job_id))
            .collect()
    }

    pub(crate) fn runs_of_family(&self, family_id: &str) -> Vec<String> {
        self.that(|helper| !helper.state.over() && helper.family_id == family_id)
            .into_iter()
            .map(|helper| helper.run_id)
            .collect()
    }

    pub(crate) fn runs_of_bots(&self) -> Vec<String> {
        self.that(|helper| {
            !helper.state.over()
                && helper.target_kind == crate::host::runs::wakes::WakeTargetKind::Bot
        })
        .into_iter()
        .map(|helper| helper.run_id)
        .collect()
    }

    pub(crate) fn working_for(&self, conversation: &str) -> Vec<ChatAgent> {
        self.that(|helper| !helper.state.over() && helper.thread == conversation)
            .into_iter()
            .map(|helper| ChatAgent {
                id: helper.run_id,
                title: helper.title,
                state: helper.state.status().to_owned(),
            })
            .collect()
    }

    pub(crate) fn family_works_for(&self, conversation: &str, family_id: &str) -> bool {
        !self
            .that(|helper| {
                !helper.state.over()
                    && helper.thread == conversation
                    && helper.family_id == family_id
            })
            .is_empty()
    }

    fn is_helper(&self, run_id: &str) -> bool {
        !self.that(|helper| helper.run_id == run_id).is_empty()
    }

    fn add(&self, scope: &str, helper: Helper) {
        let mut conversations = lock(&self.conversations);
        let all = conversations.entry(scope.to_owned()).or_default();
        all.push(helper);
        let mut too_many = all
            .iter()
            .filter(|helper| helper.state.over())
            .count()
            .saturating_sub(FINISHED_KEPT);
        all.retain(|helper| {
            let goes = too_many > 0 && helper.state.over();
            too_many -= usize::from(goes);
            !goes
        });
    }

    /// Ends one agent now. Only the first end of an agent counts, so this answers None the second time. `report` runs
    /// before anyone who waits can see that it is over.
    fn end(
        &self,
        run_id: &str,
        state: HelperState,
        answer: &str,
        report: impl FnOnce(&Helper),
    ) -> Option<Helper> {
        let ended = {
            let mut conversations = lock(&self.conversations);
            let helper = conversations
                .values_mut()
                .flatten()
                .find(|helper| helper.run_id == run_id && !helper.state.over())?;
            helper.state = state;
            helper.answer = clip(answer, ANSWER_CHARS);
            report(helper);
            helper.clone()
        };
        ended.stop.notify_one();
        self.changed.notify_waiters();
        Some(ended)
    }

    fn change(&self, scope: &str, id: &str, change: impl FnOnce(&mut Helper)) -> Option<Helper> {
        let changed = {
            let mut convs = lock(&self.conversations);
            let helper = convs
                .get_mut(scope)?
                .iter_mut()
                .find(|kept| kept.id == id)?;
            change(helper);
            helper.clone()
        };
        self.changed.notify_waiters();
        Some(changed)
    }

    /// Lets go of agents that were over long ago.
    pub(crate) fn tidy(&self, started_before_ms: u64) {
        lock(&self.conversations).retain(|_, helpers| {
            helpers.retain(|helper| !helper.state.over() || helper.started_ms >= started_before_ms);
            !helpers.is_empty()
        });
    }
}

pub(crate) fn cost_cents(usage: &Value) -> Option<i64> {
    ["total_cost_usd", "cost_usd", "costUsd"]
        .iter()
        .find_map(|name| usage[*name].as_f64())
        .map(|usd| (usd * 100.0).round() as i64)
}

impl RemoteControl {
    /// Lists installed coding agents on this computer with a plain description of what each
    /// is good at, plus the agents started in this conversation.
    pub(crate) fn list_agents_for_bot(&self, config: &HostMcpRun) -> Value {
        let probed = self.providers.probe(&computer_name(), false);
        let available: Vec<Value> = probed
            .into_iter()
            .filter(|p| p.installed)
            .filter_map(|p| {
                let kind = EngineKind::from_id(&p.id)?;
                let sandboxed = helper_run(kind).is_some();
                Some(json!({
                    "id": p.id,
                    "name": kind.display_name(),
                    "good_for": agent_strength(&p.id),
                    "sandboxed": sandboxed,
                    "signed_in": !matches!(
                        p.auth_state,
                        misty_core::protocol::AuthState::SignedOut | misty_core::protocol::AuthState::Expired
                    ),
                }))
            })
            .collect();
        let scope = BotHelpers::scope_key(&config.session_id, &config.job_id);
        let started: Vec<Value> = self
            .helpers
            .of_scope(&scope)
            .iter()
            .map(Helper::told)
            .collect();
        json!({
            "available": available,
            "started": started,
        })
    }

    /// Resolves the folder for a task. If omitted: uses the job's cloned project when one exists,
    /// otherwise auto-picks when exactly one allowed project fits (stating where it starts),
    /// and asks which project to use when more than one fits!
    fn resolve_agent_folder(
        &self,
        config: &HostMcpRun,
        asked: Option<&str>,
    ) -> Result<PathBuf, String> {
        if config.caller == crate::tools::CallerKind::OrdinaryChat {
            let granted: Vec<PathBuf> = config
                .card
                .allowed_projects
                .iter()
                .filter(|project| Path::new(project.as_str()).is_absolute())
                .filter_map(|project| std::fs::canonicalize(project).ok())
                .filter(|folder| folder.is_dir())
                .collect();
            if let Some(asked) = asked.map(str::trim).filter(|s| !s.is_empty()) {
                let named = |folder: &PathBuf| {
                    folder.as_path() == Path::new(asked)
                        || folder.file_name().is_some_and(|name| name == asked)
                        || std::fs::canonicalize(asked).is_ok_and(|real| real == *folder)
                };
                return granted.into_iter().find(named).ok_or_else(|| {
                    format!("“{asked}” isn't a folder this chat may start agents in.")
                });
            }
            return match granted.as_slice() {
                [] => Err("This chat has no working folder bound to start agents in.".to_owned()),
                [only] => Ok(only.clone()),
                many => {
                    let choices: Vec<String> = many
                        .iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    Err(format!(
                        "More than one folder fits ({}). Pass `projectId` on each task.",
                        choices.join(", ")
                    ))
                }
            };
        }

        let folders = &self.project_bridge.folders;
        let linked = folders.workspaces();
        let on_card: Vec<PathBuf> = config
            .card
            .allowed_projects
            .iter()
            .filter(|project| Path::new(project.as_str()).is_absolute())
            .filter_map(|project| folders.open(Path::new(project)).ok())
            .filter(|folder| linked.iter().any(|root| folder.starts_with(root)))
            .collect();

        if let Some(asked) = asked.map(str::trim).filter(|s| !s.is_empty()) {
            let named = |folder: &PathBuf| {
                folder.as_path() == Path::new(asked)
                    || folder.file_name().is_some_and(|name| name == asked)
                    || folders
                        .open(Path::new(asked))
                        .is_ok_and(|real| real == *folder)
            };
            return on_card
                .into_iter()
                .find(named)
                .ok_or_else(|| format!("“{asked}” isn't a project this Bot may start agents in."));
        }

        // Default to the project already cloned for this job if present.
        if let Some(job) = config.active_job.as_ref() {
            let cloned = lock(job).clone_project_id.clone();
            if let Some(ref cid) = cloned {
                if let Some(found) = on_card.iter().find(|f| {
                    f.as_path() == Path::new(cid)
                        || folders.open(Path::new(cid)).is_ok_and(|r| r == **f)
                }) {
                    return Ok(found.clone());
                }
            }
        }

        match on_card.as_slice() {
            [] => Err(
                "This Bot has no project folder it may start agents in. The owner can add one to the Bot's card, and it has to be a folder that is open in Misty on this computer."
                    .to_owned(),
            ),
            [only] => Ok(only.clone()),
            many => {
                let choices: Vec<String> = many
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
                Err(format!(
                    "More than one project fits ({}). Pass `projectId` on each task or ask the owner which project to start the agent in.",
                    choices.join(", ")
                ))
            }
        }
    }

    pub(crate) fn plan_agents(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<HelperPlan, String> {
        let tasks = parse_tasks(args)?;
        let max_depth = self.helpers.nested_worker_max_depth();
        let is_nested = self.helpers.is_helper(&config.job_id) || config.depth > 0;
        if config.depth >= max_depth || (is_nested && max_depth <= 1) {
            return Err(format!(
                "Worker nesting depth limit ({max_depth}) reached. Finish this part yourself."
            ));
        }
        if self.helpers.started_by_family(config.family()) + tasks.len() > PER_JOB {
            return Err(format!("One job can start up to {PER_JOB} agents."));
        }
        let fallback_folder = args
            .get("targetFolder")
            .or_else(|| args.get("target_folder"))
            .or_else(|| args.get("folder"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let fallback_host = args
            .get("targetHostId")
            .or_else(|| args.get("target_host_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase());
        let own_host = self.own_device_id().to_ascii_lowercase();
        let mut entries = Vec::with_capacity(tasks.len());
        for task in tasks {
            let asked_folder = task
                .target_folder
                .as_deref()
                .or(task.project_id.as_deref())
                .or(fallback_folder);
            let target_host = task
                .target_host_id
                .clone()
                .or_else(|| fallback_host.clone())
                .filter(|host| own_host.is_empty() || *host != own_host);
            let (folder, outside_folder) = if target_host.is_some() {
                // Remote host validates its own folder when it receives the spawn; show requested label to owner.
                let display = PathBuf::from(asked_folder.unwrap_or("remote-project"));
                (display, false)
            } else {
                let resolved = self.resolve_target_folder_for_spawn(config, asked_folder)?;
                (resolved.path, resolved.outside_current_folder)
            };
            entries.push(HelperPlanEntry {
                task,
                folder,
                outside_folder,
                target_host_id: target_host,
            });
        }
        Ok(HelperPlan {
            entries,
            nested_spawn: is_nested,
        })
    }

    /// Starts the approved coding agents as real ordinary Work chats/sessions with `started_by`
    /// and child run registration (`parent_run_id`). They outlive the Bot's or chat's reply!
    pub(crate) async fn start_agents(
        self: &Arc<Self>,
        config: &HostMcpRun,
        plan: HelperPlan,
    ) -> Result<Value, String> {
        let max_depth = self.helpers.nested_worker_max_depth();
        if config.depth >= max_depth {
            return Err(format!(
                "Agents can only start other agents {max_depth} levels deep at most."
            ));
        }
        self.build
            .swarms
            .may_start_agents(config.session_id.trim(), plan.entries.len())?;
        let (thread, turn, target_kind) = if let Some(job) = config.active_job.as_ref() {
            if self.active_jobs.get(&config.job_id).is_none() {
                return Err("The Bot's job has ended. No agent was started.".into());
            }
            let job = lock(job);
            (
                job.session_id.clone(),
                job.turn_id.clone(),
                crate::host::runs::wakes::WakeTargetKind::Bot,
            )
        } else {
            return Err("Only an active Bot job can start agents.".into());
        };
        let family_id = config.family().to_owned();
        let scope = BotHelpers::scope_key(&thread, &config.job_id);
        let mut started = Vec::new();
        let mut remote_started = Vec::new();
        for entry in plan.entries {
            if let Some(ref target_host) = entry.target_host_id {
                match self.verify_spawn_target_host(Some(target_host)).await? {
                    comms_host::TargetHostCheck::Local => {}
                    comms_host::TargetHostCheck::RemoteOnline { device_id, name } => {
                        let remote_entry = self
                            .spawn_agent_on_remote_host(config, &entry.task, &device_id, &name)
                            .await?;
                        remote_started.push(remote_entry);
                        continue;
                    }
                }
            }
            let (task, folder) = (entry.task, entry.folder);
            let id = random_id("bh_");
            let run_id = random_id("bhrun_");
            let session_id = format!("bot_agent_{id}");
            let workspace_id = self
                .project_bridge
                .folders
                .workspace_of(&folder)
                .unwrap_or_default();
            let project_name = HelperPlan::folder_name(&folder);
            let helper = Helper {
                id: id.clone(),
                job_id: config.job_id.clone(),
                family_id: family_id.clone(),
                bot_id: config.bot_id.clone(),
                target_kind,
                run_id: run_id.clone(),
                thread: thread.clone(),
                turn: turn.clone(),
                session: session_id.clone(),
                workspace_id: workspace_id.clone(),
                project_name: project_name.clone(),
                engine: task.engine,
                title: task.title.clone(),
                task: task.task.clone(),
                state: HelperState::Working,
                answer: String::new(),
                started_ms: now_ms(),
                stop: Arc::new(Notify::new()),
            };
            self.helpers.add(&scope, helper.clone());
            self.keep_helper(&helper);
            self.show_helper(&helper);
            started.push(helper.id.clone());

            let granted = self
                .begin_run(NewRun {
                    id: helper.run_id.clone(),
                    session_id: helper.session.clone(),
                    title: helper.title.clone(),
                    spaces: config.card.allowed_spaces.clone(),
                    parent_run_id: config.job_id.clone(),
                    family_id: family_id.clone(),
                    depth: config.depth + 1,
                    ..NewRun::default()
                })
                .await;
            let granted = match granted {
                Ok(granted) => granted,
                Err((_, why)) => {
                    self.end_helper(config, &helper.run_id, HelperState::Failed, why)
                        .await;
                    continue;
                }
            };
            // Record an `"agent"` fact so the chat renders the live agent card (`BotJobCards.tsx`).
            self.mcp_server.record_fact_public(
                config,
                RecordedFact {
                    id: String::new(),
                    at: crate::host::bots::cron::iso(now_ms()),
                    kind: "agent".into(),
                    summary: format!(
                        "Started {} in {project_name}: {}",
                        helper.engine.display_name(),
                        helper.title
                    ),
                    exit_code: None,
                    passed: Some(true),
                    url: None,
                    details: None,
                    data: Some(json!({
                        "run_id": helper.run_id,
                        "session_id": helper.session,
                        "engine_id": helper.engine.id(),
                        "title": helper.title,
                        "workspace_id": helper.workspace_id,
                        "project": helper.project_name,
                        "reason": helper.task,
                    })),
                },
            );

            if let Err(why) = self.start_helper(config, &helper, &folder, granted).await {
                self.end_helper(config, &helper.run_id, HelperState::Failed, why)
                    .await;
            }
            // The owner can have stopped the job meanwhile.
            let stopped = self.wakes.is_family_stopped(&family_id)
                || self.wakes.is_family_stopped(&config.job_id)
                || (target_kind == crate::host::runs::wakes::WakeTargetKind::Bot
                    && self.active_jobs.get(&config.job_id).is_none());
            if stopped {
                for run_id in self.helpers.of_job(&config.job_id) {
                    self.halt_helper(&run_id.run_id);
                }
                return Err("This job was stopped, and so were its agents.".into());
            }
        }
        let mut agents: Vec<Value> = self
            .helpers
            .of_scope(&scope)
            .iter()
            .filter(|helper| started.contains(&helper.id))
            .map(Helper::told)
            .collect();
        agents.extend(remote_started);
        Ok(json!({
            "agents": agents,
            "next": "Call agents_wait to wait up to a minute for results, or finish your reply and let them keep working in Work.",
        }))
    }

    /// Asks another computer of the same person to run a task. None when it is this computer after all.
    pub(crate) async fn send_task_to_host(
        &self,
        config: &HostMcpRun,
        task: &HelperTask,
        host: &str,
    ) -> Result<Option<Value>, String> {
        match self.verify_spawn_target_host(Some(host)).await? {
            comms_host::TargetHostCheck::Local => Ok(None),
            comms_host::TargetHostCheck::RemoteOnline { device_id, name } => self
                .spawn_agent_on_remote_host(config, task, &device_id, &name)
                .await
                .map(Some),
        }
    }

    /// Keeps what a started agent says as a chat of its own in Work, on every device of its owner. An agent in a folder
    /// that no workspace opens shows only where it was started.
    async fn keep_in_work(&self, config: &HostMcpRun, helper: &Helper, folder: &Path) -> Said {
        if helper.workspace_id.is_empty() {
            return Said(None);
        }
        let started_by = json!({
            "bot_id": config.bot_id,
            "conversation_id": helper.thread,
            "run_id": config.job_id,
        });
        let thread_id = random_id("thr_");
        let mut thread = Ok(Value::Null);
        for name in thread_names(&helper.title, &thread_id) {
            thread = self
                .realtime
                .put(
                    &format!("/me/workspaces/{}/threads", encoded(&helper.workspace_id)),
                    json!({
                        "id": thread_id,
                        "name": name,
                        "started_by": started_by,
                        "expected_revision": 0,
                    }),
                )
                .await;
            if !thread.as_ref().is_err_and(|why| why.status() == Some(409)) {
                break;
            }
        }
        if let Err(why) = &thread {
            tracing::warn!(helper = %helper.id, %why, "a started agent has no thread of its own in Work");
        }
        let asked = Asked {
            session: helper.session.clone(),
            bot_id: config.bot_id.clone(),
            run_id: helper.run_id.clone(),
            provider: helper.engine.id().to_owned(),
            prompt: helper.task.clone(),
            files: Vec::new(),
            in_work: Some(InWork {
                workspace_id: helper.workspace_id.clone(),
                thread_id: thread.is_ok().then_some(thread_id),
                title: helper.title.clone(),
                started_by,
            }),
        };
        let (said, hears) = tokio::sync::mpsc::unbounded_channel();
        let folder = folder.to_string_lossy().into_owned();
        self.runtime.spawn(self.bot_turns.clone().follow(
            asked,
            folder,
            self.own_device_id(),
            hears,
        ));
        Said(Some(said))
    }

    async fn start_helper(
        self: &Arc<Self>,
        config: &HostMcpRun,
        helper: &Helper,
        folder: &Path,
        granted: RunGrant,
    ) -> Result<(), String> {
        let run_id = helper.run_id.clone();
        let said = self.keep_in_work(config, helper, folder).await;
        let tools = self.tools_for_helper(config, helper, folder, granted).await;
        let (sink, hears) = self.hear_session(&helper.session);
        let started = self.start_remote_turn_with_tools(
            RemoteTurnStartParams {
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
                approved_here: true,
                verified_card: None,
                origin_kind: "bot".to_owned(),
            },
            tools,
        );
        let fut = match started {
            Ok(RemoteTurnStartResult::Dispatched { fut, .. }) => fut,
            Ok(RemoteTurnStartResult::Replayed) => {
                self.clients.remove_broadcast_sink(sink);
                return Err("This agent was already started.".into());
            }
            Err((_, why)) => {
                self.clients.remove_broadcast_sink(sink);
                said.end(helper, HelperState::Failed, &why);
                return Err(why);
            }
        };
        if let Err(error) = fut.await {
            self.clients.remove_broadcast_sink(sink);
            drop(self.engines.close(&helper.session).await);
            said.end(helper, HelperState::Failed, &error.to_string());
            return Err(error.to_string());
        }
        let (this, config, helper) = (self.clone(), config.clone(), helper.clone());
        self.runtime.spawn(async move {
            let (state, answer) = this
                .follow_helper(&config, &helper, &run_id, hears, &said)
                .await;
            said.end(&helper, state, &answer);
            this.clients.remove_broadcast_sink(sink);
            drop(this.engines.close(&helper.session).await);
            this.end_helper(&config, &run_id, state, answer).await;
        });
        Ok(())
    }

    /// Gives an agent Misty's tools, with no more rights than the run that started it.
    async fn tools_for_helper(
        &self,
        config: &HostMcpRun,
        helper: &Helper,
        folder: &Path,
        granted: RunGrant,
    ) -> Value {
        let Ok(port) = self
            .mcp_proxy
            .port(crate::host::mcp::mcp_proxy::USUAL_PORT)
            .await
        else {
            return Value::Null;
        };
        let token = random_id("hmcp_");
        self.mcp_server.register_run(HostMcpRun {
            run_token: token.clone(),
            job_id: helper.run_id.clone(),
            bot_id: String::new(),
            session_id: helper.session.clone(),
            provider: helper.engine.id().to_owned(),
            caller: crate::tools::CallerKind::OrdinaryChat,
            mode: config.mode,
            card: crate::tools::BotCardScope {
                allowed_spaces: granted.spaces,
                allowed_projects: vec![folder.to_string_lossy().into_owned()],
                ..Default::default()
            },
            daily_minutes_limit: 0,
            daily_usd_limit_cents: 0,
            run_pass_token: granted.pass,
            api_base: self.realtime.status().api_base,
            active_job: None,
            allowed_tools: (!config.bot_id.is_empty()).then(tools_of_a_bots_agent),
            script_is_approved: false,
            origin_kind: "agent".to_owned(),
            parent_job_id: config.job_id.clone(),
            family_id: granted.family_id,
            depth: granted.depth,
            inside_ask_turn: false,
        });
        self.mcp_server.carry_permit(&token, granted.permit);
        // Its task was written by an agent that had read all this.
        self.mcp_server
            .carry_sources(&token, &self.sources_of(config));
        crate::host::mcp::mcp_server::HostMcpServer::mcp_config_for(port, &token)
    }

    /// Everything a run has read so far.
    pub(crate) fn sources_of(&self, config: &HostMcpRun) -> WakeSources {
        self.mcp_server
            .taint_of_run(&config.run_token, &config.job_id)
            .or_else(|| {
                config
                    .active_job
                    .as_ref()
                    .map(|job| lock(job).taint.clone())
            })
            .map(|taint| WakeSources::from_taint(&taint))
            .unwrap_or_default()
    }

    /// Follows an agent to its end, and brings what it asks for to the owner.
    async fn follow_helper(
        self: &Arc<Self>,
        config: &HostMcpRun,
        helper: &Helper,
        run_id: &str,
        mut events: UnboundedReceiver<HostEvent>,
        said: &Said,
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
                    break (HelperState::Stopped, STOPPED_ANSWER.to_owned());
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
            // How it ended is told once, by whoever noticed it.
            if output["type"] != "terminal" {
                said.hear(helper, &output);
            }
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

    /// Asks the owner what an agent's own program wants to know. No answer in time counts as a no.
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
            kind: "approval".into(),
            action: "agents.permission".to_owned(),
            summary: format!("{name} needs your permission"),
            details: json!({
                "Agent": format!("{name}: {}", helper.title),
                "Wants to": clip(if wants.is_empty() { "Use a tool" } else { wants }, 2_000),
            }),
            audience: "owner".to_owned(),
            taint_sources: Vec::new(),
            page: "my_work".into(),
            rule: "commands".into(),
            space_id: String::new(),
            place: String::new(),
        };
        let scope = BotHelpers::scope_key(&helper.thread, &config.job_id);
        // It asks as itself: the reply that started it may be over, and nobody asks for a run that ended.
        let config = self
            .mcp_server
            .run_by_id(&helper.run_id)
            .unwrap_or_else(|| config.clone());
        let (this, helper) = (self.clone(), helper.clone());
        self.runtime.spawn(async move {
            this.turn_helper(&scope, &helper.id, HelperState::NeedsYou);
            let outcome = this
                .mcp_server
                .ask_owner(&config, &random_id("qcall_"), &question)
                .await;
            let decision = match outcome {
                ApprovalOutcome::AllowedOnce => "allow_once",
                ApprovalOutcome::AllowedRun => "allow_thread",
                ApprovalOutcome::Refused | ApprovalOutcome::TimedOut => "deny",
            };
            if let Ok(fut) = this.answer_remote_turn(
                &helper.session,
                request,
                &json!(decision),
                this.owner_actor_id("bot-helper"),
            ) {
                let _ = fut.await;
            }
            this.turn_helper(&scope, &helper.id, HelperState::Working);
        });
    }

    fn turn_helper(&self, scope: &str, id: &str, state: HelperState) {
        let changed = self.helpers.change(scope, id, |helper| {
            if !helper.state.over() {
                helper.state = state;
            }
        });
        if let Some(helper) = changed {
            self.show_helper(&helper);
        }
    }

    fn keep_helper(&self, helper: &Helper) {
        let state = if helper.state == HelperState::Working {
            "running"
        } else {
            helper.state.word()
        };
        let kept = self
            .wakes
            .upsert_chat_helper(&crate::host::runs::wakes::ChatHelperRecord {
                helper_id: helper.id.clone(),
                conversation_id: helper.thread.clone(),
                parent_run_id: helper.job_id.clone(),
                family_id: helper.family_id.clone(),
                goal: helper.task.clone(),
                engine: helper.engine.id().to_owned(),
                state: state.to_owned(),
                summary: clip(&helper.answer, 600),
                updated_at: (now_ms() / 1000) as i64,
                target_kind: Some(helper.target_kind),
                bot_id: helper.bot_id.clone(),
                run_id: helper.run_id.clone(),
                target_device_id: self.own_device_id(),
            });
        if let Err(why) = kept {
            tracing::warn!(helper = %helper.id, %why, "a started agent couldn't be written down");
        }
        self.tell_chat_agents(&helper.thread);
    }

    /// Stops an agent on this computer without telling the server, which knows or is told by the caller.
    pub(crate) fn halt_helper(&self, run_id: &str) {
        if let Some(helper) = self
            .helpers
            .end(run_id, HelperState::Stopped, STOPPED_ANSWER, |_| ())
        {
            self.keep_helper(&helper);
            self.show_helper(&helper);
        }
    }

    /// Ends an agent once, whoever notices first, and tells whoever waits for it.
    async fn end_helper(
        self: &Arc<Self>,
        config: &HostMcpRun,
        run_id: &str,
        state: HelperState,
        answer: String,
    ) {
        let mut sources = self.sources_of(config);
        if let Some(read) = self.mcp_server.taint_by_run(run_id) {
            sources.merge(&WakeSources::from_taint(&read));
        }
        self.mcp_server.unregister_by_job_id(run_id);
        let ended = self.helpers.end(run_id, state, &answer, |helper| {
            if state != HelperState::Stopped {
                self.save_helper_event(helper, sources);
            }
        });
        let Some(helper) = ended else { return };
        self.keep_helper(&helper);
        self.show_helper(&helper);
        if state == HelperState::Stopped {
            self.stop_run_on_server(run_id, true).await;
            return;
        }
        let elapsed = (now_ms().saturating_sub(helper.started_ms) / 1000) as i64;
        let ended = if state == HelperState::Failed {
            "failed"
        } else {
            "done"
        };
        self.end_run_on_server(run_id, ended, (elapsed, 0)).await;
        // Whoever waits in `agents.wait` gets it there. While the chat or Bot is busy it waits, so all that finished
        // meanwhile comes in one turn.
        if !self
            .helpers
            .is_waiting(&BotHelpers::scope_key(&helper.thread, &helper.job_id))
        {
            self.deliver_wakes_for(&helper.thread);
        }
    }

    fn save_helper_event(&self, helper: &Helper, mut sources: WakeSources) {
        let label = format!("agent:{}:{}", helper.engine.id(), helper.id);
        if !sources.labels.contains(&label) {
            sources.labels.push(label);
        }
        let facts = json!({
            "helper_id": helper.id,
            "run_id": helper.run_id,
            "session_id": helper.session,
            "agent": helper.engine.id(),
            "title": helper.title,
            "project": helper.project_name,
            "state": helper.state.word(),
            "summary": clip(&helper.answer, 600),
        })
        .to_string();
        let saved = self
            .wakes
            .save_event(crate::host::runs::wakes::NewWakeEvent {
                target: helper.thread.clone(),
                target_kind: helper.target_kind,
                bot_id: helper.bot_id.clone(),
                target_device_id: self.own_device_id(),
                kind: helper.wake_kind(),
                dedup_key: helper.wake_key(),
                facts,
                run: helper.run_id.clone(),
                family: helper.family_id.clone(),
                sources,
            });
        if let Err(why) = saved {
            tracing::warn!(helper = %helper.id, %why, "a finished agent's report couldn't be written down");
        }
    }

    /// Agents that were working when this program last ended are over. Whoever started them hears it once.
    pub(crate) fn report_lost_helpers(self: &Arc<Self>) {
        let lost = match self.wakes.take_lost_helpers(self.started_at) {
            Ok(lost) => lost,
            Err(why) => {
                tracing::warn!(%why, "agents of an earlier start couldn't be read");
                return;
            }
        };
        for helper in lost {
            let Some(target_kind) = helper.target_kind else {
                continue;
            };
            let facts = json!({
                "helper_id": helper.helper_id,
                "run_id": helper.run_id,
                "agent": helper.engine,
                "title": clip(helper.goal.lines().next().unwrap_or(""), TITLE_CHARS),
                "state": "failed",
                "summary": "Misty was closed or restarted before this agent finished. Its work may be half done.",
            })
            .to_string();
            let saved = self
                .wakes
                .save_event(crate::host::runs::wakes::NewWakeEvent {
                    target: helper.conversation_id.clone(),
                    target_kind,
                    bot_id: helper.bot_id.clone(),
                    target_device_id: helper.target_device_id.clone(),
                    kind: crate::host::runs::wakes::WakeKind::AgentStuck,
                    dedup_key: format!("helper:{}:failed", helper.helper_id),
                    facts,
                    run: helper.run_id.clone(),
                    family: helper.family_id.clone(),
                    sources: WakeSources {
                        labels: vec![format!("agent:{}:{}", helper.engine, helper.helper_id)],
                        ..WakeSources::default()
                    },
                });
            if let Err(why) = saved {
                tracing::warn!(helper = %helper.helper_id, %why, "a lost agent couldn't be reported");
            }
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

    /// Stops one live coding agent started by this conversation/run (verifying parent ownership).
    pub(crate) async fn stop_agent_for_run(
        self: &Arc<Self>,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let task_id = args["taskId"].as_str().unwrap_or("").trim();
        if task_id.is_empty() {
            return Err("agents.stop requires `taskId`.".into());
        }
        let scope = BotHelpers::scope_key(&config.session_id, &config.job_id);
        let target = self
            .helpers
            .of_scope(&scope)
            .into_iter()
            .find(|h| h.id == task_id || h.run_id == task_id || h.session == task_id)
            .ok_or_else(|| "No live agent belongs to this run with that taskId.".to_owned())?;
        if target.state.over() {
            return Ok(json!({
                "stopped": false,
                "taskId": target.id,
                "state": target.state.word(),
                "message": "That agent has already finished.",
            }));
        }
        self.end_helper(
            config,
            &target.run_id,
            HelperState::Stopped,
            "Stopped at parent's request.".to_owned(),
        )
        .await;
        let by = self.owner_actor_id("agent-stop");
        if let Ok(fut) = self.engines.stop(&target.session, by, false) {
            let _ = fut.await;
        }
        Ok(json!({
            "stopped": true,
            "taskId": target.id,
            "run_id": target.run_id,
        }))
    }

    /// Sends a private note or follow-up prompt to a helper started in this conversation.
    pub(crate) async fn message_agent_for_run(
        self: &Arc<Self>,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let to = args["to"].as_str().unwrap_or("").trim();
        let body = args["body"].as_str().unwrap_or("").trim();
        if to.is_empty() || body.is_empty() {
            return Err("agents.message requires both `to` and `body`.".into());
        }
        let scope = BotHelpers::scope_key(&config.session_id, &config.job_id);
        let helper = self
            .helpers
            .of_scope(&scope)
            .into_iter()
            .find(|h| h.id == to || h.run_id == to || h.session == to)
            .ok_or_else(|| format!("No agent started in this conversation matches '{to}'."))?;
        let turn_id = random_id("hmsg_");
        let input = crate::engine::harness::TurnInput {
            turn: crate::engine::TurnId::from(turn_id.as_str()),
            text: body.to_owned(),
            attachments: Vec::new(),
            sender: self.owner_actor_id("agent-message"),
            intent: crate::engine::items::InputIntent::TurnStart,
        };
        let raw_input = serde_json::to_string(&input).map_err(|e| e.to_string())?;
        let fut = self
            .engines
            .send(
                &helper.session,
                turn_id.clone(),
                &raw_input,
                turn_id.clone(),
                Vec::new(),
            )
            .map_err(|e| format!("Could not deliver message to agent '{to}': {e}"))?;
        fut.await
            .map_err(|e| format!("Could not deliver message to agent '{to}': {e}"))?;
        Ok(json!({
            "sent": true,
            "to": helper.id,
            "session_id": helper.session,
            "turn_id": turn_id,
        }))
    }

    /// Waits up to a minute for the agents started in this conversation, or returns once all finish.
    /// Delivers finished helper wake events directly here and marks them `done` in `WakeStore`
    /// so they do not trigger a duplicate woken turn.
    pub(crate) async fn wait_for_agents(&self, config: &HostMcpRun) -> Result<Value, String> {
        let scope = BotHelpers::scope_key(&config.session_id, &config.job_id);
        self.helpers.enter_wait(&scope);
        struct WaitGuard<'a> {
            helpers: &'a BotHelpers,
            scope: String,
        }
        impl Drop for WaitGuard<'_> {
            fn drop(&mut self) {
                self.helpers.leave_wait(&self.scope);
            }
        }
        let _guard = WaitGuard {
            helpers: &self.helpers,
            scope: scope.clone(),
        };
        let until = tokio::time::Instant::now() + HOLD;
        loop {
            let changed = self.helpers.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let helpers = self.helpers.of_scope(&scope);
            if helpers.is_empty() {
                return Err("This conversation has not started any agents.".into());
            }
            let finished = helpers.iter().all(|helper| helper.state.over());
            let late = tokio::time::Instant::now() >= until;
            if finished || late {
                let done_ids: Vec<String> = helpers
                    .iter()
                    .filter(|h| matches!(h.state, HelperState::Completed | HelperState::Failed))
                    .map(|h| {
                        crate::host::runs::wakes::WakeEvent::deterministic_id(
                            &h.thread,
                            h.wake_kind(),
                            &h.wake_key(),
                        )
                    })
                    .collect();
                if !done_ids.is_empty() {
                    // What those agents had read comes along with what they say.
                    for sources in self.wakes.sources_of(&done_ids).unwrap_or_default() {
                        self.mcp_server.carry_sources(&config.run_token, &sources);
                    }
                    let _ = self.wakes.mark_done(&done_ids);
                }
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
        let parsed = parse_tasks(&json!({ "tasks": tasks }))?;
        Ok(HelperPlan {
            entries: parsed
                .into_iter()
                .map(|t| HelperPlanEntry {
                    target_host_id: t.target_host_id.clone(),
                    task: t,
                    folder: PathBuf::from("/work/shop"),
                    outside_folder: false,
                })
                .collect(),
            nested_spawn: false,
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
        assert_eq!(details["Claude Code (shop)"], "Fix the cart total.");
        assert_eq!(details["Claude Code 2 (shop)"], "Fix the menu.");
        assert_eq!(details["Codex (shop)"], "Fix the card check.\nMore words.");
        assert_eq!(plan.entries[1].task.title, "Fix the card check.");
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
        assert!(plan(json!([one, one, one, one, one, one, one])).is_err());
    }

    #[test]
    fn an_agent_of_a_bot_has_only_what_the_bot_may_use() {
        let tools = tools_of_a_bots_agent();
        let has = |name: &str| tools.iter().any(|tool| tool == name);
        assert!(has("files.read") && has("agents.list"));
        for no in ["forge.pr_merge", "worktree.remove", "agents.start"] {
            assert!(!has(no), "{no}");
        }
    }

    fn helper() -> Helper {
        Helper {
            id: "h1".to_owned(),
            job_id: "job".to_owned(),
            family_id: "job".to_owned(),
            bot_id: "bot_1".to_owned(),
            target_kind: crate::host::runs::wakes::WakeTargetKind::Bot,
            run_id: "hrun_h1".to_owned(),
            thread: "bot_thread".to_owned(),
            turn: "bjob_1".to_owned(),
            session: "bot_agent_h1".to_owned(),
            workspace_id: "ws_1".to_owned(),
            project_name: "shop".to_owned(),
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
        let item: crate::engine::items::Item = serde_json::from_value(helper.item()).unwrap();
        assert_eq!(item.status, crate::engine::items::ItemStatus::Running);
        assert_eq!(item.title.as_deref(), Some("Codex: Card check"));
        helper.state = HelperState::Completed;
        helper.answer = "Fixed.".to_owned();
        let item: crate::engine::items::Item = serde_json::from_value(helper.item()).unwrap();
        assert_eq!(item.status, crate::engine::items::ItemStatus::Completed);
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
    fn a_stop_ends_an_agent_once_and_it_is_forgotten_later() {
        let helpers = BotHelpers::default();
        lock(&helpers.conversations).insert("bot_thread".to_owned(), vec![helper()]);
        assert!(helpers
            .change("bot_thread", "h1", |kept| kept.state =
                HelperState::NeedsYou)
            .is_some());
        assert!(helpers.change("other", "h1", |_| ()).is_none());
        let reported = std::cell::Cell::new(0);
        let count = |_: &Helper| reported.set(reported.get() + 1);
        let end = |state, answer| helpers.end("hrun_h1", state, answer, count);
        assert!(end(HelperState::Stopped, STOPPED_ANSWER).is_some());
        assert!(helpers.runs().is_empty(), "nothing of it goes on");
        // Its own turn ends a moment later. That isn't a second end.
        assert!(end(HelperState::Completed, "Fixed.").is_none());
        assert_eq!(reported.get(), 1);
        assert_eq!(helpers.of_scope("bot_thread")[0].answer, STOPPED_ANSWER);
        helpers.tidy(2);
        assert!(helpers.of_scope("bot_thread").is_empty());
    }

    #[test]
    fn finished_agents_do_not_pile_up_and_working_ones_stay() {
        let helpers = BotHelpers::default();
        for n in 0..FINISHED_KEPT + 20 {
            let id = format!("h{n}");
            helpers.add(
                "bot_thread",
                Helper {
                    run_id: format!("hrun_{id}"),
                    id,
                    ..helper()
                },
            );
            if n > 0 {
                helpers.end(
                    &format!("hrun_h{n}"),
                    HelperState::Completed,
                    "Done.",
                    |_| (),
                );
            }
        }
        let kept = helpers.of_scope("bot_thread");
        assert!(kept.len() <= FINISHED_KEPT + 2, "{}", kept.len());
        assert_eq!(kept[0].id, "h0", "it still works");
    }
}
