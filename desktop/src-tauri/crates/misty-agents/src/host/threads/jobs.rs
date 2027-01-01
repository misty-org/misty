//! What a Bot is asked to do: by its owner, by another agent, by a workflow, or by news that its job waited for. Each is
//! a ticket in the Bot's conversation, so a Bot does one job at a time in its chat and in each of its groups. When its
//! turn comes the Bot's card is read again, and the job itself is done by `start_bot_job`.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{oneshot, OwnedSemaphorePermit};

use super::bot_questions::Hears;
use super::messages::BY_MESSAGE;
use super::ticket::{Setup, State, Ticket, Work, WrittenBy};
use super::worker::NoStart;
use super::{lock, wall};
use crate::host::bots::bot_card::VerifiedBotCard;
use crate::host::bots::bot_exchanges::MAX_DELEGATION_DEPTH;
use crate::host::bots::bot_helpers::clip;
use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::remote::remote_control::queued::{delegated, Problem, Queued};
use crate::host::remote::remote_control::{
    computer_name, random_id, BotTurnExtra, JobEnd, RemoteControl, RemoteTurnStartParams,
    REMOTE_ENGINE_CLIENT,
};
use crate::host::runs::run_family::NoRun;
use crate::host::runs::wakes::WakeSources;
use crate::tools::PermissionMode;

const TRY_AGAIN_MS: i64 = 3_000;
const OFFLINE_MS: i64 = 5_000;
/// News waits for what its owner has to put right first, such as an agent that isn't signed in.
const NEWS_AGAIN_MS: i64 = 60_000;
const ANSWER_CHARS: usize = 8_000;
/// How long a workflow waits for its Bot to be done with other work.
const LONGEST_WAIT: Duration = Duration::from_secs(6 * 60 * 60);
const CRASHED: &str =
    "Misty stopped while the Bot was working on this, so nobody knows how far it got.";

/// A Bot's job, as its ticket keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BotJob {
    /// The Bot. Its card says everything else about it when the ticket's turn comes.
    pub(super) bot: String,
    from: Asker,
    /// What the Bot said in the end, and everything it had read for that.
    #[serde(default)]
    pub(super) reply: String,
    #[serde(default)]
    pub(super) read: WakeSources,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Asker {
    /// What a device of the owner signed, or the computer of another Bot. It is checked again before it runs.
    Message(Box<Queued>),
    News,
    /// A run of a workflow, which waits for the answer.
    Workflow(String),
    /// Another agent on this computer, which the Bot may do no more than.
    Agent {
        mode: PermissionMode,
        depth: u32,
    },
}

/// The conversation a Bot has with its owner.
pub(super) fn chat_of(card: &VerifiedBotCard) -> String {
    match card.thread_id.trim() {
        "" => format!("bot:{}", card.bot_id),
        thread => thread.to_owned(),
    }
}

fn policy_of(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Bypass => "full_access",
        PermissionMode::ApprovedAhead => "accept_edits",
        PermissionMode::Ask => "supervised",
    }
}

/// Why a job can't start now, and whether it is tried again.
fn no_start(job: &BotJob, code: &str, why: String) -> NoStart {
    match code {
        "stopped" => NoStart::stopped(),
        "busy" | "bot_busy" => NoStart::later(why, TRY_AGAIN_MS),
        "unavailable" | "card_unavailable" => NoStart::later(why, OFFLINE_MS),
        "started_before" => NoStart::Over {
            state: State::Unknown,
            why,
        },
        // For news only what trying again can't help ends the job.
        code if job.from == Asker::News
            && !matches!(
                code,
                "limit_reached" | "daily_limit" | "too_deep" | "refused"
            ) =>
        {
            NoStart::later(why, NEWS_AGAIN_MS)
        }
        _ => NoStart::failed(why),
    }
}

fn no_run(problem: Problem) -> NoRun {
    match problem {
        Problem::Later(why) => ("unavailable", why),
        Problem::Refused(why) => ("refused", why),
    }
}

impl RemoteControl {
    fn job_ticket(&self, id: &str, thread: &str, bot: &str, from: Asker, text: &str) -> Ticket {
        Ticket {
            id: id.to_owned(),
            thread: thread.to_owned(),
            work: Work {
                shown: text.to_owned(),
                text: text.to_owned(),
                ..Work::default()
            },
            setup: Setup {
                job: Some(BotJob {
                    bot: bot.to_owned(),
                    from,
                    reply: String::new(),
                    read: WakeSources::default(),
                }),
                ..Setup::default()
            },
            ..self.empty_ticket()
        }
    }

    /// The ticket of a message that was taken from the server's queue.
    pub(crate) fn has_ticket(&self, id: &str) -> Option<bool> {
        let ticket = self.threads.store().and_then(|store| store.get(id));
        ticket.ok().flatten().map(|ticket| ticket.state.is_over())
    }

    /// Whether a Bot has something to do in this conversation, or is doing it.
    pub(crate) fn has_job(&self, thread: &str) -> bool {
        self.threads
            .store()
            .and_then(|store| store.open(&self.threads_account(), Some(thread)))
            .is_ok_and(|open| open.iter().any(|ticket| ticket.setup.job.is_some()))
    }

    /// Saves what the server's queue holds for a Bot, once its signature is checked.
    pub(crate) fn add_message_job(
        &self,
        id: &str,
        bot: &str,
        message: Queued,
        family: &str,
        parent: &str,
    ) -> Result<(), String> {
        let (thread, device) = (message.session_id.clone(), message.from_device_id.clone());
        let mut ticket = self.job_ticket(id, &thread, bot, Asker::Message(Box::new(message)), "");
        ticket.device = device;
        ticket.started_by = "person".to_owned();
        ticket.work.own_family = family.to_owned();
        ticket.parent = parent.to_owned();
        self.add_ticket(ticket, &[], false).map(|_| ())
    }

    /// Saves the news a Bot's job goes on with.
    pub(crate) fn add_news_job(
        &self,
        id: &str,
        thread: &str,
        bot: &str,
        family: &str,
        text: &str,
        sources: WakeSources,
    ) -> Result<(), String> {
        let mut ticket = self.job_ticket(id, thread, bot, Asker::News, text);
        ticket.started_by = "wake".to_owned();
        ticket.work.by_itself = true;
        ticket.work.own_family = family.to_owned();
        ticket.work.sources = sources;
        ticket.work.hops = self.newest_in(thread)?.map_or(0, |last| last.work.hops);
        self.add_ticket(ticket, &[], false).map(|_| ())
    }

    /// The card of a Bot that lives here. Its computer is the one its owner picked, and no other does its work.
    fn lives_here(&self, card: &VerifiedBotCard) -> Result<(), &'static str> {
        let elsewhere = card.default_device_id.as_deref().is_some_and(|home| {
            !home.is_empty() && !home.eq_ignore_ascii_case(&self.own_device_id())
        });
        if elsewhere {
            return Err("This Bot lives on another computer.");
        }
        Ok(())
    }

    /// Has a Bot do something for a workflow, and waits until it is done.
    pub(crate) async fn work_for_workflow(
        self: &Arc<Self>,
        card: &VerifiedBotCard,
        run: &str,
        text: &str,
        outside: bool,
    ) -> Result<(String, String), String> {
        self.lives_here(card)?;
        let (id, thread) = (random_id("job"), chat_of(card));
        let from = Asker::Workflow(run.to_owned());
        let mut ticket = self.job_ticket(&id, &thread, &card.bot_id, from, text);
        ticket.started_by = "workflow".to_owned();
        if outside {
            ticket.work.sources = WakeSources {
                taint_outside: true,
                labels: vec!["workflow".into()],
                outside: vec!["workflow".into()],
                ..WakeSources::default()
            };
        }
        // When the workflow is stopped or Misty closes, what hasn't begun by then is given up.
        let mut hears = Hears::begin(self, &id);
        self.add_ticket(ticket, &[], false)?;
        let over = loop {
            if let Some(over) = self.ticket_ends(&id, LONGEST_WAIT).await? {
                break over;
            }
            let ticket = self.threads.store()?.get(&id)?;
            if let Some(waits) = ticket.filter(|ticket| ticket.state == State::Waiting) {
                self.stop_ticket(&waits, false).await;
                return Err("The Bot was busy with other work for too long.".into());
            }
        };
        hears.over = true;
        let said = self.answer_of(&over);
        match over.state {
            State::Done => Ok((said, thread)),
            State::Stopped => Err("The Bot run was stopped.".into()),
            _ if said.is_empty() => Err("The Bot run failed.".into()),
            _ => Err(said),
        }
    }

    /// The jobs a run of a workflow gave to Bots, as `bots.job_history` knows them.
    pub(crate) fn jobs_of_workflow_run(&self, run: &str) -> Result<Vec<Value>, String> {
        let found = self
            .threads
            .store()?
            .asked_by_workflow(&self.threads_account(), run)?;
        Ok(found
            .into_iter()
            .filter_map(|ticket| {
                let bot = ticket.setup.job.as_ref()?.bot.clone();
                Some(serde_json::json!({ "botId": bot, "jobId": ticket.id, "state": ticket.state.name() }))
            })
            .collect())
    }

    /// The Bot of this person that an agent means, by its own name or that of its conversation.
    pub(super) async fn bot_named(
        &self,
        named: &[&str],
    ) -> Result<Option<VerifiedBotCard>, String> {
        let Ok(known) = self.realtime.get("/me/bots").await else {
            return Ok(None);
        };
        let is_named = |id: &Value| {
            id.as_str()
                .is_some_and(|id| !id.is_empty() && named.contains(&id))
        };
        let Some(bot) = known["bots"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|bot| is_named(&bot["id"]) || is_named(&bot["thread_id"]))
            .and_then(|bot| bot["id"].as_str())
        else {
            return Ok(None);
        };
        match self.fetch_verified_card("", Some(bot), None).await {
            Ok(card) => Ok(Some(card)),
            Err(Problem::Later(why) | Problem::Refused(why)) => Err(why),
        }
    }

    /// Saves what an agent on this computer writes to a Bot. It takes the same permission as handing the Bot a job, and
    /// the Bot may do no more for it than the agent could itself.
    pub(super) async fn write_to_bot(
        &self,
        config: &HostMcpRun,
        card: &VerifiedBotCard,
        body: &str,
    ) -> Result<Ticket, String> {
        if card.bot_id == config.bot_id {
            return Err("A Bot can't write to itself.".to_owned());
        }
        if self.lives_here(card).is_err() {
            return Err(
                "This Bot lives on another computer. Hand it the work with bots.delegate instead."
                    .to_owned(),
            );
        }
        let from_an_agent = config.origin_kind == "bot" || !config.parent_job_id.trim().is_empty();
        let depth = config.depth.max(u32::from(from_an_agent)) + 1;
        if depth > MAX_DELEGATION_DEPTH {
            return Err("Agents can only start other agents two levels deep.".to_owned());
        }
        self.mcp_server
            .may_give_to_bot(config, &card.bot_id, &card.scope, body)
            .await?;
        let from = Asker::Agent {
            mode: config.mode,
            depth,
        };
        let mut ticket =
            self.job_ticket(&random_id("msg_"), &chat_of(card), &card.bot_id, from, body);
        ticket.started_by = BY_MESSAGE.to_owned();
        ticket.parent.clone_from(&config.job_id);
        ticket.work = self.work_from(config, body);
        ticket.written_by = WrittenBy {
            human: ticket.account.clone(),
            agent: Some(self.writer(config)),
        };
        self.add_ticket(ticket, &[], false)
    }

    /// One worker has a job to its end. The place it takes among the workers is free again once the Bot works.
    pub(super) async fn work_on_job(
        self: &Arc<Self>,
        mut ticket: Ticket,
        job: BotJob,
        permit: OwnedSemaphorePermit,
    ) {
        let began = match self.begin_job(&mut ticket, &job).await {
            Ok(began) => began,
            Err(no @ NoStart::Later { .. }) => return self.not_started(ticket, no).await,
            Err(NoStart::Over { state, why }) => {
                let end = JobEnd {
                    state,
                    said: why,
                    ..JobEnd::default()
                };
                return self.job_over(ticket, &job, end, false).await;
            }
        };
        drop(permit);
        self.threads.poke();
        let end = began.await.unwrap_or_else(|_| JobEnd {
            state: State::Unknown,
            said: CRASHED.to_owned(),
            ..JobEnd::default()
        });
        self.job_over(ticket, &job, end, true).await;
    }

    async fn begin_job(
        self: &Arc<Self>,
        ticket: &mut Ticket,
        job: &BotJob,
    ) -> Result<oneshot::Receiver<JobEnd>, NoStart> {
        let store = self.threads.store().map_err(NoStart::failed)?;
        wall::on_this_computer(self, ticket)?;
        if matches!(job.from, Asker::Workflow(_)) && !lock(&self.threads.heard).contains(&ticket.id)
        {
            return Err(NoStart::failed("The workflow that asked for this is over."));
        }
        // It wasn't started from the queue, such as by a Bot that is being stopped.
        if self.turn_is_open(&ticket.thread)
            || self.active_jobs.for_session(&ticket.thread).is_some()
        {
            return Err(NoStart::later(
                "The Bot is busy with other work.",
                TRY_AGAIN_MS,
            ));
        }
        let (stop, stopped) = oneshot::channel();
        lock(&self.threads.preparing).insert(ticket.id.clone(), stop);
        let made = tokio::select! {
            made = self.start_of_job(ticket, job) => made,
            Ok(()) = stopped => Err(("stopped", String::new())),
        };
        lock(&self.threads.preparing).remove(&ticket.id);
        let started = match made {
            Ok((params, extra)) => {
                let before_send = || {
                    if self.was_stopped(ticket) {
                        return Err(("stopped", String::new()));
                    }
                    // Saved before it is sent, so after a crash it is known that it may have arrived.
                    let saved = store.set_state(&ticket.id, State::Sending, "");
                    saved.map(|_| ()).map_err(|why| ("unavailable", why))
                };
                // Boxed, since it is big and every worker would hold a copy of it.
                Box::pin(self.start_bot_job(params, extra, before_send)).await
            }
            Err(no) => Err(no),
        };
        let ended = started.map_err(|(code, why)| {
            if self.was_stopped(ticket) {
                return NoStart::stopped();
            }
            if let (Asker::News, "limit_reached" | "daily_limit" | "too_deep" | "refused") =
                (&job.from, code)
            {
                let _ = self.wakes.stop_family(&ticket.work.own_family, code);
            }
            no_start(job, code, why)
        })?;
        if let Err(why) = store.set_state(&ticket.id, State::Running, "") {
            tracing::warn!(ticket = %ticket.id, %why, "a job's state couldn't be saved");
        }
        ticket.state = State::Running;
        self.tell_ticket(ticket);
        if let Asker::Message(message) = &job.from {
            self.finish_message(&message.id, None).await;
        }
        // The stop came while the message was on its way.
        if self.was_stopped(ticket) {
            self.stop_job(&ticket.id, "owner_stop").await;
            self.stop_session(&ticket.thread).await;
        }
        Ok(ended)
    }

    /// Everything the Bot is started with, from its card as it is now.
    async fn start_of_job(
        &self,
        ticket: &Ticket,
        job: &BotJob,
    ) -> Result<(RemoteTurnStartParams, BotTurnExtra), NoRun> {
        let version = match &job.from {
            Asker::Message(message) => message.version(),
            _ => None,
        };
        let card = self
            .fetch_verified_card(&ticket.thread, Some(&job.bot), version)
            .await
            .map_err(no_run)?;
        self.lives_here(&card)
            .map_err(|why| ("refused", why.to_owned()))?;
        self.local_db
            .check_daily_cap(
                &card.bot_id,
                &card.provider,
                card.daily_minutes_limit,
                card.daily_usd_limit_cents,
            )
            .map_err(|why| ("daily_limit", why))?;
        let mut params = RemoteTurnStartParams {
            session: ticket.thread.clone(),
            run_id: ticket.id.clone(),
            request_id: ticket.id.clone(),
            client_message_id: ticket.id.clone(),
            provider: card.provider.clone(),
            model: card.model.clone(),
            effort: None,
            location: None,
            instructions: card.instructions.clone(),
            approval_policy: None,
            prompt: ticket.work.text.clone(),
            prompt_prefix: None,
            attachments: Vec::new(),
            files: Vec::new(),
            sender: String::new(),
            owner_client: REMOTE_ENGINE_CLIENT,
            host_label: computer_name(),
            verified_card: None,
            origin_kind: "bot".to_owned(),
        };
        let mut extra = BotTurnExtra {
            initial_sources: Some(ticket.work.sources.clone()),
            parent_job_id: ticket.parent.clone(),
            family_id: ticket.work.own_family.clone(),
            ..BotTurnExtra::default()
        };
        match &job.from {
            Asker::Message(message) => {
                self.fill_from_message(message, &card, &mut params, &mut extra)
                    .await
                    .map_err(no_run)?;
            }
            Asker::News => {
                // A turn that goes on by itself may do no more than the one that started the job.
                let family = &ticket.work.own_family;
                let known = self.wakes.bot_context(&ticket.thread, family);
                let known = known
                    .map_err(|why| ("unavailable", why))?
                    .unwrap_or_default();
                params.sender = self.owner_actor_id("wake");
                extra.mode_ceiling = known.mode_ceiling;
                extra.parent_job_id = known.parent_job_id;
                extra.depth = known.depth;
                extra.delegate_reply = serde_json::from_str(&known.delegate_reply).ok();
                extra.continues_run_id = if known.run_id.is_empty() {
                    family.clone()
                } else {
                    known.run_id
                };
            }
            Asker::Workflow(run) => {
                params.sender = format!("workflow:{run}");
                params.origin_kind = "automation".to_owned();
            }
            Asker::Agent { mode, depth } => {
                let writer = ticket.written_by.agent.clone().unwrap_or_default();
                let who = format!(
                    "{} IN ANOTHER CHAT",
                    super::switching::name_of(&writer.engine)
                );
                params.prompt = delegated(&who, &ticket.id, &ticket.work.text);
                params.sender = self.owner_actor_id("agent");
                extra.mode_ceiling = Some(*mode);
                extra.depth = *depth;
            }
        }
        let mode = extra.mode_ceiling.map_or(card.permission_mode, |most| {
            card.permission_mode.stricter(most)
        });
        params.approval_policy = Some(policy_of(mode).to_owned());
        params.verified_card = Some(card);
        Ok((params, extra))
    }

    /// The job is over, or never began. Whoever asked hears it, and then the Bot goes on with what waits for it.
    pub(super) async fn job_over(
        self: &Arc<Self>,
        mut ticket: Ticket,
        job: &BotJob,
        end: JobEnd,
        began: bool,
    ) {
        let JobEnd {
            state,
            said,
            words,
            read,
        } = end;
        ticket.state = state;
        if state != State::Done {
            ticket.why.clone_from(&said);
        }
        if let Some(job) = &mut ticket.setup.job {
            // The next blocks of a workflow read the answer as it is.
            let is_plain = matches!(job.from, Asker::Workflow(_)) && state == State::Done;
            job.reply = clip(if is_plain { &words } else { &said }, ANSWER_CHARS);
            job.read = read;
        }
        let saved = self.threads.store().and_then(|store| {
            store.keep_setup(&ticket)?;
            store.set_state(&ticket.id, state, &ticket.why)
        });
        if let Err(why) = saved {
            tracing::warn!(ticket = %ticket.id, %why, "the end of a job couldn't be saved");
        }
        self.tell_ticket(&ticket);
        self.ticket_over(&ticket, "").await;
        if !began {
            self.job_never_began(&ticket, job).await;
        }
        self.go_on_after_turn(&ticket.thread);
        self.read_queue();
    }

    async fn job_never_began(self: &Arc<Self>, ticket: &Ticket, job: &BotJob) {
        let stopped = ticket.state == State::Stopped;
        match &job.from {
            Asker::Message(message) => {
                let why = if ticket.why.is_empty() {
                    "This was stopped before it began."
                } else {
                    &ticket.why
                };
                self.finish_message(&message.id, Some(why)).await;
                self.answer_unbegun(message, stopped, why).await;
            }
            Asker::News if !stopped => {
                self.tell_wake_ended(&ticket.thread, &ticket.work.own_family, &ticket.why)
                    .await;
                return;
            }
            _ => {}
        }
        if stopped {
            self.stop_run_on_server(&ticket.id, true).await;
        } else {
            self.end_failed_start(&job.bot, &ticket.id, &ticket.why)
                .await;
        }
    }

    /// A job this program was in the middle of when it last ended. It is never done twice, and `end_lost_runs` tells the
    /// server and whoever asked.
    pub(super) async fn cut_off_job(self: &Arc<Self>, ticket: Ticket, job: &BotJob) {
        if let Asker::Message(message) = &job.from {
            self.finish_message(&message.id, None).await;
        }
        let end = JobEnd {
            state: State::Unknown,
            said: CRASHED.to_owned(),
            ..JobEnd::default()
        };
        self.job_over(ticket, job, end, true).await;
    }

    /// Stops what an agent's program does in a conversation that isn't one of the queue's own.
    pub(super) async fn stop_session(&self, session: &str) -> bool {
        match self
            .engines
            .stop(session, self.owner_actor_id("stopped"), false)
        {
            Ok(stopping) => stopping.await.is_ok(),
            Err(_) => false,
        }
    }

    /// Nothing that waits for a Bot or for an agent it started, or is being started for one, begins anymore.
    pub(crate) async fn stop_waiting_jobs(self: &Arc<Self>) {
        for ticket in self.open_tickets() {
            if (ticket.setup.job.is_some() || ticket.is_done_for_a_bot())
                && !matches!(ticket.state, State::Running | State::NeedsYou)
            {
                self.stop_ticket(&ticket, false).await;
            }
        }
    }
}

/// What an agent has read that reads a Bot's answer.
pub(super) fn brings(read: &WakeSources, bot: &str) -> WakeSources {
    let mut sources = read.clone();
    let label = format!("bot:{bot}");
    if !sources.labels.contains(&label) {
        sources.labels.push(label);
    }
    sources
}

#[cfg(all(test, unix))]
#[path = "jobs_tests.rs"]
mod tests;
