//! The agents a Bot starts for parts of its job, and agents that were started from another computer of the same person.
//! Each is a ticket in a thread of its own, like an agent that a chat started. It gets no more rights than whoever
//! started it: an agent of a Bot counts as that Bot everywhere, goes by the Bot's card, and asks its owner on every
//! device. Its chat is kept on the server too, so the owner can read it there.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use misty_core::protocol::agent_runs::AgentRun;
use misty_core::protocol::HostEvent;
use misty_core::text::clip;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use super::ticket::{Setup, State, Ticket, Work, WritingAgent, WrittenBy};
use super::tools::task_for;
use super::worker::NoStart;
use super::{is_id, lock};
use crate::engine::harness::RequestAnswer;
use crate::engine::items::{Item, ItemBody};
use crate::engine::output::EngineOutput;
use crate::engine::{EngineKind, ItemId, TurnId};
use crate::host::bots::bot_card::{parse_permission_mode, CardError, VerifiedBotCard};
use crate::host::bots::bot_exchanges::mode_to_str;
use crate::host::bots::bot_helpers::HelperPlan;
use crate::host::bots::bot_jobs::{today_day_key, RecordedFact};
use crate::host::bots::bot_turns::{Asked, InWork};
use crate::host::mcp::mcp_server::{ApprovalOutcome, HostMcpRun, OwnerQuestion};
use crate::host::remote::remote_control::queued::Problem;
use crate::host::remote::remote_control::{normalize_request_answer, random_id, RemoteControl};
use crate::host::runs::run_family::{encoded, narrow_spaces};
use crate::host::runs::wakes::WakeSources;
use crate::tools::{BotCardScope, CallerKind, PermissionMode};

/// How long an agent of a Bot may work. Nobody may be there to notice one that never ends.
pub(super) const LONGEST: Duration = if cfg!(test) {
    Duration::from_secs(10)
} else {
    Duration::from_secs(45 * 60)
};
pub(super) const TOO_LONG: &str = "It worked for too long and was stopped.";
const CARD_AGAIN_MS: i64 = 5_000;
const NOBODY_ANSWERS: &str =
    "The agent stopped to ask a question, and there is no one to answer it here. Give it a task \
that says everything it needs.";

/// What an agent goes by that a Bot started, or that was started from another computer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct StartedFor {
    /// The Bot it counts as. Empty for the agent of a chat on another computer.
    pub(super) bot: String,
    card: BotCardScope,
    /// The Bot on this computer whose job goes on with the result, and the turn it shows in. Empty for one that was
    /// started from another computer.
    asker: String,
    turn: String,
    depth: u32,
}

/// What another computer asks to have done here, once it is checked.
pub(crate) struct FarTask {
    /// The message that asked for it. Also the ticket, so that one that arrives twice starts nothing twice.
    pub id: String,
    pub device: String,
    pub engine: EngineKind,
    pub title: String,
    pub task: String,
    pub folder: std::path::PathBuf,
    /// The Bot it works for, as its owner signed it.
    pub bot: Option<VerifiedBotCard>,
    pub spaces: Vec<String>,
    pub sources: WakeSources,
    pub parent: WritingAgent,
    pub depth: u32,
}

/// What an agent that a Bot started may use of Misty: only what the Bot may use too. It has no card of its own to ask
/// for more, so it removes no worktree, changes no settings, and starts no agents that would be without these limits.
fn tools_of_a_bots_agent() -> Vec<String> {
    crate::tools::catalog()
        .iter()
        .filter(|tool| {
            tool.offered_to_caller(CallerKind::Bot)
                && tool.offered_to_caller(CallerKind::OrdinaryChat)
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

impl StartedFor {
    /// Whether the result goes to nobody on this computer.
    pub(super) fn is_far(&self) -> bool {
        self.asker.is_empty()
    }

    pub(super) fn asker(&self) -> &str {
        &self.asker
    }

    pub(super) fn turn(&self) -> &str {
        &self.turn
    }

    pub(crate) fn depth(&self) -> u32 {
        self.depth
    }

    /// What the card lets it reach. An empty list is every Space.
    pub(crate) fn spaces(&self) -> &[String] {
        &self.card.allowed_spaces
    }

    /// What its tools go by. None for the agent of a chat, which has what any chat has.
    pub(crate) fn limits(
        &self,
        spaces: &[String],
        folder: &str,
    ) -> Option<(BotCardScope, Vec<String>)> {
        (!self.bot.is_empty()).then(|| {
            let card = self
                .card
                .for_helper(&self.bot, spaces.to_vec(), folder.to_owned());
            (card, tools_of_a_bots_agent())
        })
    }
}

impl Ticket {
    /// Whose turn shows this agent's steps. A message from another chat isn't part of the turn that started the agent.
    pub(super) fn shown_in(&self) -> Option<&WritingAgent> {
        let started = self.setup.started_for.as_ref()?;
        let agent = self.written_by.agent.as_ref();
        agent.filter(|_| self.started_by == "ticket" && !started.is_far())
    }

    /// Whether a Bot started this agent, or is asked something here. `Stop all Bots` ends it like a Bot's job.
    pub(crate) fn is_done_for_a_bot(&self) -> bool {
        self.bot_over_it().is_some() || self.setup.question.is_some()
    }

    /// The Bot that started the agent of this ticket, here or on another computer.
    pub(crate) fn bot_over_it(&self) -> Option<&StartedFor> {
        let started = self.setup.started_for.as_ref();
        started.filter(|started| !started.bot.is_empty())
    }
}

/// The names to try for an agent's thread. A workspace has each name once, and two agents can have the same title.
fn thread_names(title: &str, id: &str) -> impl Iterator<Item = String> {
    let title = title.to_owned();
    let mark: String = id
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

/// What the server's copy of an agent's chat hears while the agent works.
#[derive(Default)]
pub(super) struct Said {
    copy: Option<UnboundedSender<HostEvent>>,
    asked: HashSet<String>,
}

impl Said {
    /// Nobody listens anymore once the turn has ended there.
    pub(super) fn hear(&self, ticket: &Ticket, output: &str) {
        if let Some(copy) = &self.copy {
            let _ = copy.send(HostEvent::EngineOutput {
                session: ticket.thread.clone(),
                seq: 0,
                output: output.to_owned(),
            });
        }
    }

    /// Misty can end a turn that the agent's program says nothing about.
    pub(super) fn end(&self, ticket: &Ticket) {
        let outcome = match ticket.state {
            State::Done => "completed",
            State::Stopped => "interrupted",
            _ => "failed",
        };
        let end = json!({ "type": "terminal", "data": {
            "turnId": ticket.id, "outcome": outcome, "failure": { "message": ticket.why },
        } });
        self.hear(ticket, &end.to_string());
    }
}

/// One of an agent's steps, shown under it in the turn of the Bot that started it.
fn step_under(
    ticket: &Ticket,
    started: &StartedFor,
    asker: &WritingAgent,
    item: &Item,
) -> Option<Item> {
    if !matches!(
        item.body,
        ItemBody::Command { .. }
            | ItemBody::FileChange { .. }
            | ItemBody::FileRead { .. }
            | ItemBody::Search { .. }
            | ItemBody::Tool { .. }
    ) {
        return None;
    }
    let agent = agent_item(&ticket.id);
    let mut step = item.clone();
    step.id = ItemId::new(format!("{}:{}", agent.as_str(), item.id.as_str()));
    step.thread_id = crate::engine::ThreadId::from(asker.thread.as_str());
    step.turn_id = TurnId::from(started.turn.as_str());
    step.parent_id = Some(agent);
    step.native = None;
    Some(step)
}

/// The step that stands for an agent in the turn that started it.
pub(super) fn agent_item(id: &str) -> ItemId {
    ItemId::new(format!("agent:{id}"))
}

impl RemoteControl {
    /// What the agents go by that this run starts. None for a chat, whose agents are chats like it.
    pub(super) fn started_for(&self, config: &HostMcpRun) -> Result<Option<StartedFor>, String> {
        if config.caller == CallerKind::OrdinaryChat {
            if config.bot_over_it().is_empty() {
                return Ok(None);
            }
            return Err("An agent that a Bot started can't start others.".to_owned());
        }
        let job = config
            .active_job
            .as_ref()
            .filter(|_| self.active_jobs.get(&config.job_id).is_some())
            .ok_or("Only a Bot that is working on a job can start agents.")?;
        Ok(Some(StartedFor {
            bot: config.bot_id.clone(),
            card: config.card.clone(),
            asker: config.bot_id.clone(),
            turn: lock(job).turn_id.clone(),
            depth: config.depth + 1,
        }))
    }

    /// Saves what another computer of this person asks for. It waits its turn here like everything else.
    pub(crate) fn add_far_agent(&self, far: FarTask) -> Result<Ticket, String> {
        if !is_id(&far.id) {
            return Err("This request has no proper name.".to_owned());
        }
        let (bot, card) = far
            .bot
            .map(|bot| (bot.bot_id, bot.scope))
            .unwrap_or_default();
        let empty = self.empty_ticket();
        let family = far.parent.ticket.clone();
        let ticket = Ticket {
            thread: format!("remote_spawn_{}", far.id),
            engine: far.engine.id().to_owned(),
            folder: far.folder.to_string_lossy().into_owned(),
            device: far.device,
            started_by: "ticket".to_owned(),
            parent: family.clone(),
            written_by: WrittenBy {
                human: empty.account.clone(),
                agent: Some(far.parent),
            },
            work: Work {
                shown: far.task.clone(),
                text: task_for(&far.task, false),
                sources: far.sources,
                own_family: family,
                ..Work::default()
            },
            setup: Setup {
                run: AgentRun {
                    title: far.title,
                    // What the other computer's agent may do isn't known here, so this one asks for everything.
                    mode: mode_to_str(PermissionMode::Ask).to_owned(),
                    folder: Some(far.folder),
                    space_ids: far.spaces,
                    ..AgentRun::default()
                },
                locked: true,
                started_for: Some(StartedFor {
                    bot,
                    card,
                    depth: far.depth,
                    ..StartedFor::default()
                }),
                ..Setup::default()
            },
            id: far.id,
            ..empty
        };
        self.add_ticket(ticket, &[], false)
    }

    /// Everything in the queue that isn't over.
    pub(crate) fn open_tickets(&self) -> Vec<Ticket> {
        let open = self
            .threads
            .store()
            .and_then(|store| store.open(&self.threads_account(), None));
        open.unwrap_or_default()
    }

    /// The agents of Bots, and those of other computers, that aren't done yet.
    pub(crate) fn open_bot_agents(&self) -> Vec<Ticket> {
        let mut open = self.open_tickets();
        open.retain(|ticket| ticket.setup.started_for.is_some());
        open
    }

    /// Whether an agent still works for a Bot's job, which goes on once it is done.
    pub(crate) fn agents_work_for(&self, conversation: &str, family: &str) -> bool {
        self.open_bot_agents().iter().any(|ticket| {
            let asker = ticket.written_by.agent.as_ref();
            ticket.work.own_family == family
                && asker.is_some_and(|asker| asker.thread == conversation)
        })
    }

    /// Reads the Bot's card again when its agent's turn comes. What its owner took off it meanwhile, the agent doesn't
    /// get either.
    pub(super) async fn read_card_again(&self, ticket: &mut Ticket) -> Result<(), NoStart> {
        let Some(started) = ticket.setup.started_for.as_mut() else {
            return Ok(());
        };
        if started.bot.is_empty() {
            return Ok(());
        }
        let card = self
            .fetch_verified_card("", Some(&started.bot), None)
            .await
            .map_err(|problem| match problem {
                Problem::Later(why) => NoStart::later(why, CARD_AGAIN_MS),
                Problem::Refused(why) => NoStart::failed(why),
            })?;
        // One that another computer asked for works in a folder that was checked when it came.
        let folders = &self.project_bridge.folders;
        let may_work_there = started.is_far()
            || card.scope.allowed_projects.iter().any(|project| {
                let project = folders.open(Path::new(project));
                project.is_ok_and(|project| Path::new(&ticket.folder).starts_with(project))
            });
        if !may_work_there {
            return Err(NoStart::failed(
                "This folder isn't on the Bot's card anymore.",
            ));
        }
        let mode = parse_permission_mode(&ticket.setup.run.mode).stricter(card.permission_mode);
        mode_to_str(mode).clone_into(&mut ticket.setup.run.mode);
        started.card = BotCardScope {
            allowed_spaces: narrow_spaces(started.spaces(), &card.scope.allowed_spaces),
            ..card.scope
        };
        Ok(())
    }

    /// Looks again, right before an agent is started, at what can have changed while it waited.
    pub(super) fn may_start_for_bot(&self, ticket: &Ticket) -> Result<(), String> {
        let Some(started) = &ticket.setup.started_for else {
            return Ok(());
        };
        if started.is_far() && self.device_trust.is_removed(&ticket.device) {
            return Err(
                "The computer that asked for this was removed from your account.".to_owned(),
            );
        }
        if !started.bot.is_empty() && self.device_trust.bot_halted(&started.bot) {
            return Err(CardError::BotsHalted.to_string());
        }
        self.can_start_agent(
            &crate::host::remote::remote_control::computer_name(),
            &ticket.engine,
        )
        .map_err(|(_, why)| why)
    }

    /// Shows the agent as a card in the Bot's chat.
    pub(super) fn note_agent(&self, config: &HostMcpRun, ticket: &Ticket) {
        let folder = Path::new(&ticket.folder);
        let project = HelperPlan::folder_name(folder);
        let name = EngineKind::from_id(&ticket.engine)
            .map_or(ticket.engine.as_str(), |kind| kind.display_name());
        let title = &ticket.setup.run.title;
        let workspace = self.project_bridge.folders.workspace_of(folder);
        self.mcp_server.record_fact_public(
            config,
            RecordedFact {
                id: String::new(),
                at: crate::host::bots::cron::iso(misty_core::clock::now_ms_u64()),
                kind: "agent".into(),
                summary: format!("Started {name} in {project}: {title}"),
                exit_code: None,
                passed: Some(true),
                url: None,
                details: None,
                data: Some(json!({
                    "run_id": ticket.id,
                    "session_id": ticket.thread,
                    "engine_id": ticket.engine,
                    "title": title,
                    "workspace_id": workspace.unwrap_or_default(),
                    "project": project,
                    "reason": ticket.work.shown,
                })),
            },
        );
    }

    /// Keeps a copy of the agent's chat on the server, in the workspace it works in. An agent in a folder that no
    /// workspace opens shows only where it was started.
    pub(super) fn copy_to_server(&self, ticket: &Ticket) -> Said {
        let folder = Path::new(&ticket.folder);
        let workspace = self.project_bridge.folders.workspace_of(folder);
        let (Some(started), Some(workspace_id)) = (&ticket.setup.started_for, workspace) else {
            return Said::default();
        };
        if workspace_id.is_empty() {
            return Said::default();
        }
        let asker = ticket.written_by.agent.clone().unwrap_or_default();
        let started_by = json!({
            "bot_id": started.bot, "conversation_id": asker.thread, "run_id": asker.ticket,
        });
        let (copy, hears) = tokio::sync::mpsc::unbounded_channel();
        let (realtime, turns, device) = (
            self.realtime.clone(),
            self.bot_turns.clone(),
            self.own_device_id(),
        );
        let (ticket, bot_id) = (ticket.clone(), started.bot.clone());
        self.runtime.spawn(async move {
            // Its first turn makes the thread. The server answers a second one with the thread that is there.
            let is_first = ticket.thread.ends_with(&ticket.id);
            let thread_id = format!("thr_{}", ticket.id);
            let title = ticket.setup.run.title.clone();
            let mut made = false;
            for name in thread_names(&title, &thread_id) {
                if !is_first {
                    break;
                }
                let thread = realtime
                    .put(
                        &format!("/me/workspaces/{}/threads", encoded(&workspace_id)),
                        json!({
                            "id": thread_id, "name": name, "started_by": started_by, "expected_revision": 0,
                        }),
                    )
                    .await;
                made = thread.is_ok();
                if !thread.as_ref().is_err_and(|why| why.status() == Some(409)) {
                    if let Err(why) = thread {
                        tracing::warn!(ticket = %ticket.id, %why, "a started agent has no thread of its own on the server");
                    }
                    break;
                }
            }
            let asked = Asked {
                session: ticket.thread,
                bot_id,
                run_id: ticket.id,
                provider: ticket.engine,
                prompt: ticket.work.shown,
                files: Vec::new(),
                in_work: Some(InWork {
                    workspace_id,
                    thread_id: made.then_some(thread_id),
                    title,
                    started_by,
                }),
            };
            turns.follow(asked, ticket.folder, device, hears).await;
        });
        Said {
            copy: Some(copy),
            asked: HashSet::new(),
        }
    }

    /// Passes on what an agent of a Bot does, and brings what it asks for to the owner. Says why it has to end, when it
    /// can't go on.
    pub(super) fn hear_bots_agent(
        self: &Arc<Self>,
        ticket: &Ticket,
        said: &mut Said,
        output: &EngineOutput,
        raw: &str,
    ) -> Option<&'static str> {
        said.hear(ticket, raw);
        let started = ticket.setup.started_for.as_ref()?;
        let EngineOutput::ItemUpserted(item) = output else {
            return None;
        };
        if let Some(asker) = ticket.shown_in() {
            if let Some(step) = step_under(ticket, started, asker, item) {
                self.show_in_turn(&asker.thread, &step);
            }
        }
        match &item.body {
            ItemBody::ApprovalRequest {
                request_id,
                prompt,
                answer: None,
                ..
            } => {
                let request = request_id.as_str().to_owned();
                if !request.is_empty() && said.asked.insert(request.clone()) {
                    self.ask_for_agent(ticket, request, prompt);
                }
                None
            }
            ItemBody::InputRequest { answers: None, .. } => Some(NOBODY_ANSWERS),
            _ => None,
        }
    }

    /// Asks the owner on every device what an agent's own program wants to know. No answer in time counts as a no.
    fn ask_for_agent(self: &Arc<Self>, ticket: &Ticket, request: String, wants: &str) {
        let name = EngineKind::from_id(&ticket.engine)
            .map_or(ticket.engine.as_str(), |kind| kind.display_name());
        let wants = wants.trim();
        let question = OwnerQuestion {
            kind: "approval".into(),
            action: "agents.permission".to_owned(),
            summary: format!("{name} needs your permission"),
            details: json!({
                "Agent": format!("{name}: {}", ticket.setup.run.title),
                "Wants to": clip(if wants.is_empty() { "Use a tool" } else { wants }, 2_000),
            }),
            audience: "owner".to_owned(),
            taint_sources: Vec::new(),
            page: "my_work".into(),
            rule: "commands".into(),
            space_id: String::new(),
            place: String::new(),
        };
        let config = self.mcp_server.run_by_id(&ticket.id);
        let (this, key) = (self.clone(), ticket.session_key());
        self.runtime.spawn(async move {
            // It asks as itself. One whose run has ended has nothing left to ask for.
            let outcome = match &config {
                Some(config) => {
                    let call = random_id("qcall_");
                    this.mcp_server.ask_owner(config, &call, &question).await
                }
                None => ApprovalOutcome::Refused,
            };
            let decision = match outcome {
                ApprovalOutcome::AllowedOnce => "allow_once",
                ApprovalOutcome::AllowedRun => "allow_thread",
                ApprovalOutcome::Refused | ApprovalOutcome::TimedOut => "deny",
            };
            let Ok(answer) = normalize_request_answer(&json!(decision)) else {
                return;
            };
            this.answer_agent(&key, &request, &answer).await;
        });
    }

    async fn answer_agent(&self, key: &str, request: &str, answer: &RequestAnswer) {
        let by = self.owner_actor_id("bot-helper");
        if let Err(why) = self.threads.runner.answer(key, request, answer, &by).await {
            tracing::debug!(%why, "an agent's question was over before its answer");
        }
    }

    /// Adds an item to a Bot's own turn, so every device that shows the turn shows it.
    pub(super) fn show_in_turn(&self, thread: &str, item: &Item) {
        let output = EngineOutput::ItemUpserted(Box::new(item.clone()));
        self.clients.broadcast_sinks(HostEvent::EngineOutput {
            session: thread.to_owned(),
            seq: 0,
            output: serde_json::to_string(&output).unwrap_or_default(),
        });
    }

    /// What an agent of a Bot used counts for the Bot's job, and so for its daily limit. Once that job is over, it counts
    /// for the limit by itself.
    pub(super) fn charge_to_bot(&self, ticket: &Ticket, used: (i64, i64)) -> (i64, i64) {
        let Some(started) = ticket.bot_over_it() else {
            return used;
        };
        let Some(job) = self.active_jobs.get(&ticket.parent) else {
            let day = today_day_key();
            let kept = self.local_db.add_daily_usage(&started.bot, &day, 0, used.1);
            if let Err(why) = kept {
                tracing::warn!(ticket = %ticket.id, %why, "what a Bot's agent used couldn't be counted");
            }
            return used;
        };
        let mut job = lock(&job);
        job.cost_cents = job.cost_cents.saturating_add(used.1);
        (used.0, 0)
    }

    /// An agent in a chat writes to one that a Bot started. That hands the Bot's agent work, so it takes the permission
    /// that handing the Bot itself a job takes, and the agent does no more for it than whoever wrote could.
    pub(super) async fn may_write_to_bots_agent(
        &self,
        config: &HostMcpRun,
        ticket: &Ticket,
        body: &str,
    ) -> Result<(), String> {
        let Some(started) = ticket.bot_over_it() else {
            return Ok(());
        };
        self.mcp_server
            .may_give_to_bot(config, &started.bot, &started.card, body)
            .await
    }
}

/// The card and depth of an agent stay, and the message goes on for the one that wrote it.
pub(super) fn write_for(ticket: &mut Ticket, config: &HostMcpRun) {
    let Some(started) = ticket.setup.started_for.as_mut() else {
        return;
    };
    let mode = parse_permission_mode(&ticket.setup.run.mode);
    mode_to_str(mode.stricter(config.mode)).clone_into(&mut ticket.setup.run.mode);
    started.depth = started.depth.max(config.depth + 1);
    ticket.parent.clone_from(&config.job_id);
    config.family().clone_into(&mut ticket.work.own_family);
}

/// What another computer said of itself, for the run that works for it. Without that, it counts as outside text.
pub(crate) fn sources_from_far(said: &Value) -> WakeSources {
    serde_json::from_value(said.clone()).unwrap_or_else(|_| WakeSources {
        taint_outside: true,
        labels: vec!["another computer".into()],
        outside: vec!["another computer".into()],
        ..WakeSources::default()
    })
}

#[cfg(all(test, unix))]
#[path = "bot_agents_tests.rs"]
mod tests;
