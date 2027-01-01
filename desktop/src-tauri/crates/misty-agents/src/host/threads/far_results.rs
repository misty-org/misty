//! What an agent on another computer did, brought back to the chat that started it there. It comes as the same event an
//! agent on this computer leaves, so it wakes that chat once.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::bot_agents::sources_from_far;
use super::ticket::{State, Ticket, WritingAgent};
use super::tools::{word, SUMMARY_CHARS};
use crate::engine::redact::clip;
use crate::host::bots::bot_exchanges::relay::{
    poll_relay_reply, send_via_relay, AgentRelayMessage, AgentRelaySendParams,
};
use crate::host::remote::remote_control::RemoteControl;
use crate::host::runs::wakes::{NewWakeEvent, WakeKind, WakeTargetKind};

/// How often a computer without a connection tries to send a result, and how long it waits in between.
const TRIES: u32 = 30;
const PAUSE: Duration = Duration::from_secs(20);

impl RemoteControl {
    /// Sends what the agent did to the computer that asked for it. It waits there when that computer is off.
    pub(super) fn send_far_result(
        self: &Arc<Self>,
        ticket: &Ticket,
        asker: &WritingAgent,
        bot: &str,
        reply: &str,
    ) {
        let said = if reply.trim().is_empty() {
            &ticket.why
        } else {
            reply
        };
        let mut sources = ticket.work.sources.clone();
        if let Ok(Some(known)) = self.wakes.load_chat_wake_context(&ticket.thread) {
            sources.merge(&known.sources());
        }
        let message = AgentRelaySendParams {
            id: format!("result_{}", ticket.id),
            from_device_id: self.own_device_id(),
            from_conversation_id: ticket.thread.clone(),
            from_label: ticket.engine.clone(),
            to_device_id: ticket.device.clone(),
            to_conversation_id: asker.thread.clone(),
            to_label: ticket.setup.run.title.clone(),
            body: json!({
                "kind": "agent_result",
                "spawn": ticket.id,
                "bot_id": bot,
                "done": ticket.state == State::Done,
                "family": ticket.work.own_family,
                "sources": sources,
                "facts": {
                    "run_id": ticket.id,
                    "session_id": ticket.thread,
                    "agent": ticket.engine,
                    "title": ticket.setup.run.title,
                    "folder": ticket.folder,
                    "state": word(ticket.state),
                    "summary": clip(said, SUMMARY_CHARS),
                },
            })
            .to_string(),
            reply_to_id: None,
            wait_for_reply: false,
        };
        let this = self.clone();
        self.runtime.spawn(async move {
            for _ in 0..TRIES {
                match send_via_relay(&this.realtime, &message).await {
                    Ok(_) => return,
                    Err(why) => tracing::warn!(%why, "a result didn't reach the other computer"),
                }
                tokio::time::sleep(PAUSE).await;
            }
        });
    }

    /// Takes a result from another computer, when this one did ask that computer for it from that chat.
    pub(crate) async fn take_far_result(
        self: &Arc<Self>,
        message: &AgentRelayMessage,
        said: &Value,
    ) -> Result<(), String> {
        let spawn = said["spawn"].as_str().unwrap_or_default();
        let asked = poll_relay_reply(&self.realtime, spawn, Duration::ZERO).await?;
        let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
        if !same(&asked.from_device_id, &self.own_device_id())
            || !same(&asked.to_device_id, &message.from_device_id)
            || asked.from_conversation_id != message.to_conversation_id
        {
            return Err("This computer didn't ask for that.".to_owned());
        }
        let text = |name: &str| said[name].as_str().unwrap_or_default().to_owned();
        let mut sources = sources_from_far(&said["sources"]);
        sources
            .labels
            .push(format!("agent:{}:{spawn}", message.from_label));
        let bot = text("bot_id");
        self.wakes.save_event(NewWakeEvent {
            target: message.to_conversation_id.clone(),
            target_kind: WakeTargetKind::of_asker(&bot),
            bot_id: bot,
            target_device_id: self.own_device_id(),
            kind: if said["done"] == true {
                WakeKind::AgentFinished
            } else {
                WakeKind::AgentStuck
            },
            dedup_key: format!("ticket:{spawn}"),
            facts: said["facts"].to_string(),
            run: spawn.to_owned(),
            family: text("family"),
            sources,
        })?;
        self.threads.changed.notify_waiters();
        self.deliver_wakes_for(&message.to_conversation_id);
        Ok(())
    }
}
