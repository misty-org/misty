//! Messages between agents of one person that work in different chats, on this computer or on another one of theirs.
//! A message is a ticket in the chat it is for. It waits its turn there, says which agent wrote it, and brings along
//! what that agent had read.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::ticket::{State, Ticket, WritingAgent};
use super::{is_id, switching, ticket};
use crate::host::bots::bot_exchanges::relay::{
    post_relay_reply, AgentRelayMessage, MAX_AGENT_MESSAGE_HOPS,
};
use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::remote::remote_control::{random_id, RemoteControl};

/// What started a ticket that holds a message from an agent in another chat.
pub(super) const BY_MESSAGE: &str = "message";

impl RemoteControl {
    /// The chat an agent means: one of this person's that is open here, by its own name or that of one of its messages
    /// or sessions.
    fn open_chat(&self, named: &[&str]) -> Result<Option<String>, String> {
        let store = self.threads.store()?;
        let account = self.threads_account();
        let is_named = |name: &str| !name.is_empty() && named.contains(&name);
        // A chat of an agent that was started here is known by the agent.
        let by_ticket = named
            .iter()
            .find_map(|name| store.get(name).ok().flatten())
            .filter(|ticket| ticket.account == account)
            .map(|ticket| ticket.thread);
        let is_meant =
            |thread: &str| is_named(thread) || by_ticket.as_deref().is_some_and(|by| by == thread);
        if let Some(waiting) = store
            .open(&account, None)?
            .into_iter()
            .find(|ticket| is_meant(&ticket.thread))
        {
            return Ok(Some(waiting.thread));
        }
        Ok(self.engines.list().into_iter().find_map(|open| {
            let (owner, thread) = ticket::of_session_key(&open.session)?;
            let is_it = is_meant(thread)
                || is_named(&open.session)
                || is_named(&open.run_id)
                || open.native_session.as_deref().is_some_and(is_named);
            (owner == account && is_it).then(|| thread.to_owned())
        }))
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
        if self
            .threads
            .store()?
            .open(&next.account, Some(thread))?
            .iter()
            .any(|other| other.held == "paused")
        {
            "paused".clone_into(&mut next.held);
        }
        self.add_ticket(next, &[], false)
    }

    /// Sends a message to another chat on this computer, and waits for its answer when `wait` says how long.
    pub(crate) async fn message_chat(
        &self,
        config: &HostMcpRun,
        named: &[&str],
        body: &str,
        wait: Option<Duration>,
    ) -> Result<Value, String> {
        let thread = self.open_chat(named)?.ok_or_else(|| {
            format!(
                "No open chat of yours on this computer matches '{}'. A Bot, and an agent that a Bot started, can't be \
written to this way.",
                named.first().copied().unwrap_or_default()
            )
        })?;
        // Held while this waits, so two agents never wait for each other.
        let _hop = self.exchanges.message_cycles().enter(
            &config.session_id,
            &thread,
            MAX_AGENT_MESSAGE_HOPS,
        )?;
        let sent = self.add_message(&thread, body, |ticket| {
            ticket.id = random_id("msg_");
            ticket.written_by.agent = Some(self.writer(config));
            ticket.work.sources = self.sources_of(config);
        })?;
        let told = |status: &str| {
            json!({
                "sent": true, "relayed": false, "exchange_id": sent.id, "turn_id": sent.id,
                "target_conversation_id": sent.thread, "status": status,
            })
        };
        let Some(wait) = wait else {
            return Ok(told("queued"));
        };
        let Some(over) = self.ticket_ends(&sent.id, wait).await? else {
            return Ok(told("timed_out"));
        };
        // What the other agent had read comes along with its answer.
        if let Ok(Some(known)) = self.wakes.load_chat_wake_context(&over.thread) {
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
        self.add_message(&thread, &message.body, |ticket| {
            message.id.clone_into(&mut ticket.id);
            message.from_device_id.clone_into(&mut ticket.device);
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
    async fn ticket_ends(&self, id: &str, longest: Duration) -> Result<Option<Ticket>, String> {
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
