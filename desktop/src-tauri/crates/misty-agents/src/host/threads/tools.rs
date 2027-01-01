//! Agents that give each other work. One makes a ticket for another, in a thread of that agent's own, and the result
//! comes back to the thread that asked. Every one of them works for the same person, with no more rights than the agent
//! that asked. What needs a yes goes to the person, never to another agent.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use misty_core::clock::now_ms;
use misty_core::protocol::agent_runs::AgentRun;
use misty_core::protocol::{Reply, WorktreeRequest};
use misty_core::text::clip;
use serde_json::{json, Value};

use super::bot_agents::{agent_item, StartedFor};
use super::bot_questions::Rests;
use super::lock;
use super::ticket::{Setup, State, Ticket, Work, WritingAgent, WrittenBy};
use super::worker::Tell;
use crate::engine::items::{Item, ItemBody, ItemStatus};
use crate::engine::{EngineKind, ThreadId, TurnId};
use crate::host::bots::bot_exchanges::mode_to_str;
use crate::host::bots::bot_helpers::{is_held, HelperPlan};
use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::remote::remote_control::{random_id, RemoteControl};
use crate::host::runs::wakes::{NewWakeEvent, WakeEvent, WakeKind, WakeTargetKind};
use crate::tools::CallerKind;

/// How many agents may be started for one message of the person.
const PER_JOB: usize = 16;
const ANSWER_CHARS: usize = 6_000;
pub(super) const SUMMARY_CHARS: usize = 2_000;
/// Longer than this no tool call waits. The agent can ask again, or finish and be told.
const HOLD: Duration = Duration::from_secs(60);
/// The longest an agent waits to hear that the one it stopped is over.
const STOP_TAKES: Duration = Duration::from_secs(5);

pub(super) fn task_for(task: &str, own_copy: bool) -> String {
    let place = if own_copy {
        "You work in a copy of the project of your own (a git worktree), so nobody else changes these files. Leave your \
changes uncommitted there."
    } else {
        "Other agents may be changing other files in this folder at the same time, so change only what your part needs and \
leave your changes uncommitted."
    };
    format!(
        "You are doing one part of a larger job. Finish it completely on your own; there is no one to ask. {place}\n\nYour \
part:\n{task}\n\nEnd with one or two plain sentences that say what you did."
    )
}

/// The word an agent reads.
pub(super) fn word(state: State) -> &'static str {
    match state {
        State::Waiting | State::Checking => "queued",
        State::Sending | State::Running => "working",
        State::NeedsYou => "waiting_for_owner",
        State::Done => "completed",
        State::Failed | State::Unknown => "failed",
        State::Stopped => "stopped",
    }
}

fn event_of(ticket: &Ticket) -> (WakeKind, String) {
    let kind = if ticket.state == State::Done {
        WakeKind::AgentFinished
    } else {
        WakeKind::AgentStuck
    };
    (kind, format!("ticket:{}", ticket.id))
}

/// The agent a report comes from.
pub(super) fn reporter(event: &WakeEvent) -> Option<WritingAgent> {
    if !matches!(event.kind, WakeKind::AgentFinished | WakeKind::AgentStuck) {
        return None;
    }
    let facts: Value = serde_json::from_str(&event.facts).ok()?;
    let said = |name: &str| facts[name].as_str().unwrap_or_default().to_owned();
    Some(WritingAgent {
        engine: said("agent"),
        name: said("title"),
        thread: said("session_id"),
        ticket: said("run_id"),
    })
    .filter(|agent| !agent.engine.is_empty())
}

struct Waits<'a> {
    control: &'a RemoteControl,
    run: String,
}

impl<'a> Waits<'a> {
    fn begin(control: &'a RemoteControl, run: &str) -> Self {
        *lock(&control.threads.waits)
            .entry(run.to_owned())
            .or_default() += 1;
        Self {
            control,
            run: run.to_owned(),
        }
    }
}

impl Drop for Waits<'_> {
    fn drop(&mut self) {
        let mut waits = lock(&self.control.threads.waits);
        if let Some(count) = waits.get_mut(&self.run) {
            *count -= 1;
            if *count == 0 {
                waits.remove(&self.run);
            }
        }
    }
}

impl RemoteControl {
    /// The agents this thread started since the person last wrote in it, or a Bot for the job it is on.
    fn started_agents(&self, config: &HostMcpRun) -> Result<Vec<Ticket>, String> {
        let store = self.threads.store()?;
        let account = self.threads_account();
        let mut agents = store.asked_by(&account, &config.session_id)?;
        // A Bot does one job after another in its chat, and only the agents of this one count.
        if config.caller != CallerKind::OrdinaryChat {
            agents.retain(|ticket| ticket.work.own_family == config.family());
            return Ok(agents);
        }
        let since = store.person_wrote_at(&account, &config.session_id)?;
        agents.retain(|ticket| ticket.created_at >= since || !ticket.state.is_over());
        Ok(agents)
    }

    fn told_to_agent(&self, ticket: &Ticket) -> Value {
        let answer = if ticket.state.is_over() {
            self.answer_of(ticket)
        } else {
            String::new()
        };
        json!({
            "id": ticket.id,
            "run_id": ticket.id,
            "session_id": ticket.thread,
            "agent": ticket.engine,
            "title": ticket.setup.run.title,
            "folder": ticket.folder,
            "state": word(ticket.state),
            "answer": clip(&answer, ANSWER_CHARS),
        })
    }

    pub(crate) fn list_ticket_agents(&self, config: &HostMcpRun) -> Result<Value, String> {
        let mut all = self.agents_here(config);
        all["started"] = self
            .started_agents(config)?
            .iter()
            .map(|ticket| self.told_to_agent(ticket))
            .collect();
        Ok(all)
    }

    /// Makes a ticket for each task. They run beside each other, each in a thread of its own.
    pub(crate) async fn start_ticket_agents(
        self: &Arc<Self>,
        config: &HostMcpRun,
        plan: HelperPlan,
    ) -> Result<Value, String> {
        let asker = config.session_id.trim();
        if asker.is_empty() {
            return Err("Only an agent in a thread can start others.".to_owned());
        }
        if self.wakes.is_family_stopped(config.family()) {
            return Err("This job was stopped.".to_owned());
        }
        self.build
            .swarms
            .may_start_agents(asker, plan.entries.len())?;
        if self.started_agents(config)?.len() + plan.entries.len() > PER_JOB {
            return Err(format!("One job can start up to {PER_JOB} agents."));
        }
        let started_for = self.started_for(config)?;
        // The agents of a Bot work in the folder its owner put on its card.
        let several = plan.entries.len() > 1 && started_for.is_none();
        let mut started = Vec::new();
        for entry in plan.entries {
            if let Some(host) = entry.target_host_id.as_deref() {
                if let Some(sent) = self.send_task_to_host(config, &entry.task, host).await? {
                    started.push(sent);
                    continue;
                }
            }
            let id = random_id("agent_");
            let own_copy = self
                .own_copy(&entry.folder, &entry.task.title, &id, several)
                .await;
            let folder = own_copy.clone().unwrap_or_else(|| entry.folder.clone());
            let empty = self.empty_ticket();
            let ticket = Ticket {
                thread: format!("chat_{id}"),
                engine: entry.task.engine.id().to_owned(),
                folder: folder.to_string_lossy().into_owned(),
                started_by: "ticket".to_owned(),
                parent: config.job_id.clone(),
                written_by: WrittenBy {
                    human: empty.account.clone(),
                    agent: Some(self.writer(config)),
                },
                work: Work {
                    text: task_for(&entry.task.task, own_copy.is_some()),
                    ..self.work_from(config, &entry.task.task)
                },
                setup: Setup {
                    run: AgentRun {
                        title: entry.task.title.clone(),
                        mode: mode_to_str(config.mode).to_owned(),
                        folder: Some(folder),
                        space_ids: config.card.allowed_spaces.clone(),
                        ..AgentRun::default()
                    },
                    locked: is_held(entry.task.engine),
                    started_for: started_for.clone(),
                    ..Setup::default()
                },
                id,
                ..empty
            };
            let ticket = self.add_ticket(ticket, &[], false)?;
            if started_for.is_some() {
                self.note_agent(config, &ticket);
            }
            started.push(self.told_to_agent(&ticket));
        }
        Ok(json!({
            "agents": started,
            "next": "Call agents_wait to wait up to a minute for results, or finish your reply. Each result comes back to \
        this chat by itself.",
        }))
    }

    /// What an agent gives another one to do, with everything that comes along from its own run.
    pub(super) fn work_from(&self, config: &HostMcpRun, text: &str) -> Work {
        Work {
            shown: text.to_owned(),
            text: text.to_owned(),
            sources: self.sources_of(config),
            own_family: config.family().to_owned(),
            hops: self.hops_of(config) + 1,
            ..Work::default()
        }
    }

    /// How far a run is from what its person wrote, in messages that agents sent each other.
    pub(super) fn hops_of(&self, config: &HostMcpRun) -> usize {
        let ticket = self
            .threads
            .store()
            .and_then(|store| store.get(&config.job_id));
        ticket.ok().flatten().map_or(0, |ticket| ticket.work.hops)
    }

    /// Who the message is from, as this computer knows it and not as the agent says.
    pub(super) fn writer(&self, config: &HostMcpRun) -> WritingAgent {
        let name = self
            .threads
            .store()
            .and_then(|store| store.get(&config.job_id))
            .ok()
            .flatten()
            .map(|ticket| ticket.setup.run.title)
            .unwrap_or_default();
        WritingAgent {
            engine: config.provider.clone(),
            name,
            thread: config.session_id.clone(),
            ticket: config.job_id.clone(),
        }
    }

    /// Agents that work on the same repository beside each other each get a worktree. One alone works in the folder
    /// itself, where the agent that asked sees its changes at once.
    async fn own_copy(
        self: &Arc<Self>,
        folder: &Path,
        title: &str,
        id: &str,
        several: bool,
    ) -> Option<PathBuf> {
        if !several {
            return None;
        }
        let mut slug: String = title
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|part| !part.is_empty())
            .take(5)
            .collect::<Vec<_>>()
            .join("-");
        if slug.is_empty() {
            "agent".clone_into(&mut slug);
        }
        let mark: String = id.chars().rev().take(6).collect();
        let (this, folder) = (self.clone(), folder.to_path_buf());
        let made = tokio::task::spawn_blocking(move || {
            let (root, _) = crate::host::projects::git::repository(&folder).ok()?;
            let name = format!("{slug}-{mark}");
            let made = this.threads.worktrees.handle(WorktreeRequest::Add {
                repo: root.clone(),
                branch: Some(name.clone()),
                new_branch: true,
                base: None,
                path: Some(root.join(".worktrees").join(&name)),
            });
            match made {
                Ok(Reply::Worktree(made)) => {
                    // The same place inside the copy.
                    let inside = folder.strip_prefix(&root).map(Path::to_path_buf);
                    Some(inside.map_or(made.path.clone(), |inside| made.path.join(inside)))
                }
                Ok(_) => None,
                Err(why) => {
                    tracing::info!(%why, "an agent works in the project's own folder, since no worktree could be made");
                    None
                }
            }
        })
        .await;
        made.ok().flatten()
    }

    /// The ticket this run may speak to: only agents its own thread started.
    fn started_agent(&self, config: &HostMcpRun, named: &str) -> Result<Ticket, String> {
        self.threads
            .store()?
            .asked_by(&self.threads_account(), &config.session_id)?
            .into_iter()
            .rev()
            .find(|ticket| ticket.id == named || ticket.thread == named)
            .ok_or_else(|| format!("No agent started in this conversation matches '{named}'."))
    }

    pub(crate) async fn stop_ticket_agent(
        self: &Arc<Self>,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let named = args["taskId"].as_str().unwrap_or("").trim();
        if named.is_empty() {
            return Err("agents.stop requires `taskId`.".into());
        }
        let ticket = self.started_agent(config, named)?;
        let stopped = !ticket.state.is_over() && self.stop_ticket(&ticket, false).await;
        if stopped {
            // Its program takes a moment to end.
            let _ = self.ticket_ends(&ticket.id, STOP_TAKES).await;
        }
        let now = self.threads.store()?.get(&ticket.id)?.unwrap_or(ticket);
        Ok(json!({ "stopped": stopped, "taskId": now.id, "state": word(now.state) }))
    }

    /// A message for an agent that was started here is its next ticket, in the same thread.
    pub(crate) fn message_ticket_agent(
        self: &Arc<Self>,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let to = args["to"].as_str().unwrap_or("").trim();
        let body = args["body"].as_str().unwrap_or("").trim();
        if to.is_empty() || body.is_empty() {
            return Err("agents.message requires both `to` and `body`.".into());
        }
        if self.started_agents(config)?.len() >= PER_JOB {
            return Err(format!("One job can start up to {PER_JOB} agents."));
        }
        let mut last = self.started_agent(config, to)?;
        let started_for = self.started_for(config)?;
        // One that holds itself never gets more than this chat has now.
        if started_for.is_some() || !last.setup.locked {
            mode_to_str(config.mode).clone_into(&mut last.setup.run.mode);
        }
        if started_for.is_some() {
            last.setup.started_for = started_for;
        }
        let empty = self.empty_ticket();
        let ticket = Ticket {
            id: random_id("agent_"),
            thread: last.thread,
            engine: last.engine,
            folder: last.folder,
            started_by: "ticket".to_owned(),
            parent: config.job_id.clone(),
            written_by: WrittenBy {
                human: empty.account.clone(),
                agent: Some(self.writer(config)),
            },
            work: self.work_from(config, body),
            setup: last.setup,
            ..empty
        };
        let ticket = self.add_ticket(ticket, &[], false)?;
        Ok(json!({
            "sent": true, "to": ticket.id, "session_id": ticket.thread, "turn_id": ticket.id,
        }))
    }

    /// Waits up to a minute for the agents this thread started. What is told here doesn't come back a second time.
    pub(crate) async fn wait_for_ticket_agents(
        &self,
        config: &HostMcpRun,
    ) -> Result<Value, String> {
        let _waits = Waits::begin(self, &config.session_id);
        let _rests = Rests::begin(self, &config.job_id);
        let until = tokio::time::Instant::now() + HOLD;
        loop {
            let changed = self.threads.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let agents = self.started_agents(config)?;
            if agents.is_empty() {
                return Err("This conversation has not started any agents.".into());
            }
            let finished = agents.iter().all(|ticket| ticket.state.is_over());
            if finished || tokio::time::Instant::now() >= until {
                let told: Vec<String> = agents
                    .iter()
                    .filter(|ticket| ticket.state.is_over() && ticket.state != State::Stopped)
                    .map(|ticket| {
                        let (kind, key) = event_of(ticket);
                        WakeEvent::deterministic_id(&config.session_id, kind, &key)
                    })
                    .collect();
                if !told.is_empty() {
                    // What those agents had read comes along with what they say.
                    for sources in self.wakes.sources_of(&told).unwrap_or_default() {
                        self.mcp_server.carry_sources(&config.run_token, &sources);
                    }
                    let _ = self.wakes.mark_done(&told);
                }
                return Ok(json!({
                    "agents": agents.iter().map(|ticket| self.told_to_agent(ticket)).collect::<Vec<_>>(),
                    "all_finished": finished,
                }));
            }
            let _ = tokio::time::timeout_at(until, changed).await;
        }
    }

    /// A ticket is over. When another agent made it, that agent's thread gets the result, as a ticket of its own.
    pub(super) async fn ticket_over(self: &Arc<Self>, ticket: &Ticket, reply: &str) {
        lock(&self.threads.on_pages).remove(&ticket.id);
        if !ticket.is_hidden() {
            self.tell_queue(&ticket.thread);
        }
        self.answer_relayed(ticket);
        self.question_over(ticket);
        let Some(asker) = ticket
            .written_by
            .agent
            .as_ref()
            .filter(|_| ticket.started_by == "ticket")
        else {
            return;
        };
        let started_for = ticket.setup.started_for.as_ref();
        if let Some(far) = started_for.filter(|started| started.is_far()) {
            self.send_far_result(ticket, asker, &far.bot, reply);
            return;
        }
        self.show_in_asker(ticket, asker, reply);
        // A Bot that is stopped goes on with nothing.
        if ticket
            .bot_over_it()
            .is_some_and(|started| self.device_trust.bot_halted(&started.bot))
        {
            self.threads.changed.notify_waiters();
            return;
        }
        // Whoever stopped it knows.
        if ticket.state == State::Stopped {
            self.threads.changed.notify_waiters();
            return;
        }
        let mut sources = ticket.work.sources.clone();
        if let Ok(Some(known)) = self.wakes.load_chat_wake_context(&ticket.thread) {
            sources.merge(&known.sources());
        }
        let label = format!("agent:{}:{}", ticket.engine, ticket.id);
        if !sources.labels.contains(&label) {
            sources.labels.push(label);
        }
        let (kind, dedup_key) = event_of(ticket);
        let summary = if reply.trim().is_empty() {
            ticket.why.as_str()
        } else {
            reply
        };
        let bot_id = started_for.map_or("", StartedFor::asker);
        let saved = self.wakes.save_event(NewWakeEvent {
            target: asker.thread.clone(),
            target_kind: WakeTargetKind::of_asker(bot_id),
            bot_id: bot_id.to_owned(),
            target_device_id: self.own_device_id(),
            kind,
            dedup_key,
            facts: json!({
                "run_id": ticket.id,
                "session_id": ticket.thread,
                "agent": ticket.engine,
                "title": ticket.setup.run.title,
                "folder": ticket.folder,
                "state": word(ticket.state),
                "summary": clip(summary, SUMMARY_CHARS),
            })
            .to_string(),
            run: ticket.id.clone(),
            family: ticket.work.own_family.clone(),
            sources,
        });
        if let Err(why) = saved {
            tracing::warn!(ticket = %ticket.id, %why, "an agent's result couldn't be written down");
        }
        self.threads.changed.notify_waiters();
        if !lock(&self.threads.waits).contains_key(&asker.thread) {
            self.deliver_wakes_for(&asker.thread);
        }
    }

    /// Shows the agent as a step in the turn that started it, while that turn goes on.
    pub(super) fn show_in_asker(&self, ticket: &Ticket, asker: &WritingAgent, reply: &str) {
        let mut item = Item::new(
            agent_item(&ticket.id),
            ThreadId::from(asker.thread.as_str()),
            TurnId::from(asker.ticket.as_str()),
            0,
            ItemBody::Subagent {
                subagent_id: ticket.id.clone(),
                prompt: ticket.work.shown.clone(),
                progress: None,
                result: ticket.state.is_over().then(|| clip(reply, ANSWER_CHARS)),
            },
        );
        item.status = match ticket.state {
            State::Done => ItemStatus::Completed,
            State::Failed | State::Unknown => ItemStatus::Failed,
            State::Stopped => ItemStatus::Cancelled,
            State::NeedsYou => ItemStatus::Waiting,
            _ => ItemStatus::Running,
        };
        let name = EngineKind::from_id(&ticket.engine)
            .map_or(ticket.engine.as_str(), |kind| kind.display_name());
        item.title = Some(format!("{name}: {}", ticket.setup.run.title));
        item.started_at_ms = Some(ticket.started_at.unwrap_or(ticket.created_at));
        item.completed_at_ms = ticket.state.is_over().then(now_ms);
        // What a Bot does isn't followed by a worker of the queue.
        if let Some(started) = &ticket.setup.started_for {
            if !started.is_far() {
                item.turn_id = TurnId::from(started.turn());
                self.show_in_turn(&asker.thread, &item);
            }
            return;
        }
        if let Some(worker) = lock(&self.threads.working).get(&asker.ticket) {
            let _ = worker.send(Tell::Show(Box::new(item)));
        }
    }
}
