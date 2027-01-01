//! Messages between agents of one person that work in different chats, on this computer or on another one of theirs.
//! A message is a ticket in the chat it is for. It waits its turn there, says which agent wrote it, and brings along
//! what that agent had read.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::bot_agents::{sources_from_far, write_for};
use super::bot_questions::Rests;
use super::jobs::{brings, chat_of};
use super::ticket::{State, Ticket, WritingAgent};
use super::{is_id, switching, ticket};
use crate::host::bots::bot_exchanges::relay::{
    post_relay_reply, AgentRelayMessage, MAX_AGENT_MESSAGE_HOPS,
};
use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::remote::remote_control::{random_id, RemoteControl};

/// What started a ticket that holds a message from an agent in another chat.
pub(super) const BY_MESSAGE: &str = "message";
/// How often agents may pass messages on before their person has to write something.
pub(super) const MOST_HOPS: usize = 24;
/// A message from another computer later than this after the last one in its chat begins a new conversation.
const TALKING_MS: i64 = 60 * 60 * 1000;

impl RemoteControl {
    /// The chat an agent means: one of this person's here, by its own name or that of one of its messages. One that is
    /// open also goes by its session.
    fn open_chat(&self, named: &[&str]) -> Result<Option<String>, String> {
        let store = self.threads.store()?;
        let account = self.threads_account();
        let is_named = |name: &str| !name.is_empty() && named.contains(&name);
        // A chat of an agent that was started here is known by the agent.
        let by_ticket = named
            .iter()
            .find_map(|name| store.get(name).ok().flatten())
            .filter(|ticket| ticket.account == account && !ticket.is_hidden())
            .map(|ticket| ticket.thread);
        let is_meant =
            |thread: &str| is_named(thread) || by_ticket.as_deref().is_some_and(|by| by == thread);
        if let Some(waiting) = store
            .open(&account, None)?
            .into_iter()
            .find(|ticket| !ticket.is_hidden() && is_meant(&ticket.thread))
        {
            return Ok(Some(waiting.thread));
        }
        let opened = self.engines.list().into_iter().find_map(|open| {
            let (owner, thread) = ticket::of_session_key(&open.session)?;
            let is_it = is_meant(thread)
                || is_named(&open.session)
                || is_named(&open.run_id)
                || open.native_session.as_deref().is_some_and(is_named);
            (owner == account && is_it).then(|| thread.to_owned())
        });
        if opened.is_some() {
            return Ok(opened);
        }
        // Nothing of it is open after a restart, for one.
        for thread in named.iter().copied().chain(by_ticket.as_deref()) {
            if let Some(last) = store.newest(&account, thread)? {
                if !last.is_hidden() && last.setup.shared.is_none() {
                    return Ok(Some(last.thread));
                }
            }
        }
        Ok(None)
    }

    /// Saves a message for a chat, which works on it with the agent, folder, rights and settings it has itself.
    fn add_message(
        &self,
        thread: &str,
        text: &str,
        fill: impl FnOnce(&mut Ticket),
    ) -> Result<Ticket, String> {
        let mut next = self.next_in_thread(thread, text)?;
        BY_MESSAGE.clone_into(&mut next.started_by);
        next.work.by_itself = false;
        fill(&mut next);
        // An agent doesn't wake a chat that the person stopped.
        let was_stopped = self
            .newest_in(thread)?
            .is_some_and(|last| last.state == State::Stopped && last.started_at.is_some());
        let open = self.threads.store()?.open(&next.account, Some(thread))?;
        if was_stopped || open.iter().any(|other| other.held == "paused") {
            "paused".clone_into(&mut next.held);
        }
        self.add_ticket(next, &[], false)
    }

    /// Refuses one more message when agents have passed on too many without their person.
    pub(crate) fn may_pass_on(&self, config: &HostMcpRun) -> Result<(), String> {
        if self.hops_of(config) < MOST_HOPS {
            return Ok(());
        }
        Err(format!(
            "Agents have passed on {MOST_HOPS} messages here without their person. Finish your reply and say what is \
still needed."
        ))
    }

    /// Sends a message to another chat on this computer, and waits for its answer when `wait` says how long.
    pub(crate) async fn message_chat(
        self: &Arc<Self>,
        config: &HostMcpRun,
        named: &[&str],
        body: &str,
        wait: Option<Duration>,
    ) -> Result<Value, String> {
        self.may_pass_on(config)?;
        let (mut shared, mut bot) = (None, None);
        let thread = if let Some(thread) = self.open_chat(named)? {
            thread
        } else if let Some(chat) = self.shared_chat_named(named).await? {
            shared.insert(chat).id.clone()
        } else if let Some(card) = self.bot_named(named).await? {
            chat_of(bot.insert(card))
        } else {
            return Err(format!(
                "No open chat and no Bot of yours on this computer matches '{}'.",
                named.first().copied().unwrap_or_default()
            ));
        };
        // Held while this waits, so two agents never wait for each other.
        let _hop = self.exchanges.message_cycles().enter(
            &config.session_id,
            &thread,
            MAX_AGENT_MESSAGE_HOPS,
        )?;
        let _rests = wait.map(|_| Rests::begin(self, &config.job_id));
        let sent = match (&shared, &bot) {
            (_, Some(card)) => self.write_to_bot(config, card, body).await?,
            (Some(chat), _) => {
                if wait.is_some() && self.works_in_shared(config, chat) {
                    return Err("Turns in this shared workspace run one after another, so yours would wait for itself. \
Send it without waiting for the answer."
                        .to_owned());
                }
                self.write_in_shared(config, chat, body).await?
            }
            _ => {
                if let Some(last) = self.newest_in(&thread)? {
                    self.may_write_to_bots_agent(config, &last, body).await?;
                }
                self.add_message(&thread, body, |ticket| {
                    ticket.id = random_id("msg_");
                    ticket.written_by.agent = Some(self.writer(config));
                    ticket.work.sources = self.sources_of(config);
                    ticket.work.hops = self.hops_of(config) + 1;
                    write_for(ticket, config);
                })?
            }
        };
        let told = |status: &str| {
            json!({
                "sent": true, "relayed": false, "exchange_id": sent.id, "turn_id": sent.id,
                "target_conversation_id": thread, "status": status,
            })
        };
        let Some(wait) = wait else {
            return Ok(told("queued"));
        };
        let Some(over) = self.ticket_ends(&sent.id, wait).await? else {
            return Ok(told("timed_out"));
        };
        // What the other agent had read comes along with its answer.
        if let Some(chat) = &shared {
            self.mcp_server
                .record_outside_read(&config.run_token, &chat.label());
        }
        if let Some(job) = &over.setup.job {
            self.mcp_server
                .carry_sources(&config.run_token, &brings(&job.read, &job.bot));
        }
        if let Ok(Some(known)) = self.wakes.load_chat_wake_context(&over.conversation()) {
            self.mcp_server
                .carry_sources(&config.run_token, &known.sources());
        }
        let mut told = told(match over.state {
            State::Done => "replied",
            State::Stopped => "stopped",
            _ => "failed",
        });
        told["reply_body"] = json!(self.answer_of(&over));
        Ok(told)
    }

    pub(super) fn newest_in(&self, thread: &str) -> Result<Option<Ticket>, String> {
        let account = self.threads_account();
        self.threads.store()?.newest(&account, thread)
    }

    /// Saves a message that an agent on another computer of this person sent, and that computer's server passed on.
    pub(crate) fn take_relayed_message(
        &self,
        message: &AgentRelayMessage,
    ) -> Result<Ticket, String> {
        if !is_id(&message.id) {
            return Err("This message has no proper name.".to_owned());
        }
        let thread = self
            .open_chat(&[message.to_conversation_id.trim()])?
            .ok_or("No open chat on this computer matches the one this message is for.")?;
        let last = self.newest_in(&thread)?;
        // How far the other agent is from its person isn't said along, so this chat counts what comes in by itself.
        let hops = last
            .as_ref()
            .filter(|last| chrono::Utc::now().timestamp_millis() - last.created_at < TALKING_MS)
            .map_or(0, |last| last.work.hops);
        // What the one that wrote it may do isn't known here.
        if last.is_some_and(|last| last.bot_over_it().is_some()) {
            return Err(
                "An agent that a Bot started takes no messages from other computers.".to_owned(),
            );
        }
        self.add_message(&thread, &message.body, |ticket| {
            message.id.clone_into(&mut ticket.id);
            message.from_device_id.clone_into(&mut ticket.device);
            ticket.work.sources = sources_from_far(&Value::Null);
            ticket.work.hops = hops + 1;
            ticket.written_by.agent = Some(WritingAgent {
                engine: message.from_label.clone(),
                name: String::new(),
                thread: message.from_conversation_id.clone(),
                ticket: String::new(),
            });
            if message.wait_for_reply {
                message.id.clone_into(&mut ticket.work.answers);
            }
        })
    }

    /// Waits until a ticket is over. None when that takes too long.
    pub(super) async fn ticket_ends(
        &self,
        id: &str,
        longest: Duration,
    ) -> Result<Option<Ticket>, String> {
        let until = tokio::time::Instant::now() + longest;
        loop {
            let changed = self.threads.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let ticket = self.threads.store()?.get(id)?;
            match ticket {
                Some(ticket) if ticket.state.is_over() => return Ok(Some(ticket)),
                Some(_) => {}
                None => return Err("This message isn't there anymore.".to_owned()),
            }
            if tokio::time::timeout_at(until, changed).await.is_err() {
                return Ok(None);
            }
        }
    }

    /// What the agent said in the end, or why it couldn't.
    pub(super) fn answer_of(&self, ticket: &Ticket) -> String {
        if let Some(shared) = &ticket.setup.shared {
            let said = Some(&shared.reply).filter(|reply| !reply.is_empty());
            return said.unwrap_or(&ticket.why).clone();
        }
        if let Some(job) = &ticket.setup.job {
            return job.reply.clone();
        }
        self.threads
            .store()
            .and_then(|store| store.document(ticket))
            .ok()
            .flatten()
            .map(|document| switching::reply_of(&document))
            .filter(|reply| !reply.is_empty())
            .unwrap_or_else(|| ticket.why.clone())
    }

    /// Sends the answer to the computer whose agent waits for it.
    pub(super) fn answer_relayed(self: &Arc<Self>, ticket: &Ticket) {
        if ticket.work.answers.is_empty() {
            return;
        }
        let (this, ticket) = (self.clone(), ticket.clone());
        self.runtime.spawn(async move {
            let sent = post_relay_reply(
                &this.realtime,
                &ticket.work.answers,
                &this.own_device_id(),
                &this.answer_of(&ticket),
                ticket.state != State::Done,
            )
            .await;
            if let Err(why) = sent {
                tracing::warn!(ticket = %ticket.id, %why, "an answer didn't reach the other computer");
            }
        });
    }
}
