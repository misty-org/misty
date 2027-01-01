//! Messages that an agent here writes in a chat of a shared workspace. Everyone in the workspace reads them, and they wait
//! in its queue like the ones its people write. They run on this computer only, as messages of the agent's own person.

use std::sync::Arc;

use misty_core::project::shared_workspace::{Known, Place};
use serde_json::{json, Value};

use super::shared_turn::Shared;
use super::shared_workspaces::{inner, path_of, text_of, thread_of, FOR_ITS_TURN};
use super::ticket::{Setup, Ticket, Work, WritingAgent};
use crate::host::mcp::mcp_server::{ApprovalOutcome, HostMcpRun, OwnerQuestion};
use crate::host::remote::remote_control::{random_id, RemoteControl};
use crate::tools::{CallerKind, Page, RuleValue};

/// A chat of a shared workspace that this person has the project of here.
pub(super) struct SharedChat {
    known: Known,
    pub(super) id: String,
    title: String,
    workspace: String,
}

/// The others see that an agent wrote it, and whose.
fn told_by(writer: &WritingAgent, body: &str) -> String {
    let agent = json!({ "agent": writer });
    format!(
        "{body}\n\n(Written by {}.)",
        super::switching::writer_of(&agent)
    )
}

impl RemoteControl {
    /// The shared chat an agent means. None when this computer knows none with that name.
    pub(super) async fn shared_chat_named(
        &self,
        named: &[&str],
    ) -> Result<Option<SharedChat>, String> {
        for known in Place::all(&self.host_dir) {
            // One that this person can't open anymore isn't meant.
            let Ok(chats) = self
                .realtime
                .get(&format!("{}/chats", path_of(&known)))
                .await
            else {
                continue;
            };
            let chats = chats["chats"].as_array().into_iter().flatten();
            let Some(chat) = chats
                .into_iter()
                .find(|chat| chat["id"].as_str().is_some_and(|id| named.contains(&id)))
            else {
                continue;
            };
            let answer = self
                .realtime
                .get(&path_of(&known))
                .await
                .map_err(|why| format!("The shared workspace couldn't be read ({why})."))?;
            let workspace = inner(&answer, "workspace");
            let (account, device) = (self.threads_account(), self.own_device_id());
            let is_here = workspace["members"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|member| {
                    member["user_id"] == account.as_str()
                        && member["device_id"]
                            .as_str()
                            .is_some_and(|there| there.eq_ignore_ascii_case(&device))
                });
            if !is_here {
                return Err(
                    "This person's agent in that shared workspace runs on another of their computers, so only an agent \
there can write in it."
                        .to_owned(),
                );
            }
            return Ok(Some(SharedChat {
                id: text_of(chat, "id"),
                title: text_of(chat, "title"),
                workspace: text_of(workspace, "name"),
                known,
            }));
        }
        Ok(None)
    }

    /// Whether the agent works on a turn of the same workspace right now.
    pub(super) fn works_in_shared(&self, config: &HostMcpRun, chat: &SharedChat) -> bool {
        self.threads
            .store()
            .and_then(|store| store.get(&config.job_id))
            .ok()
            .flatten()
            .is_some_and(|ticket| ticket.thread == thread_of(&chat.known.id))
    }

    /// Whether the agent may write there. The Space's rules decide first, and its person is asked before anything that came
    /// from somewhere else could reach the others with it.
    async fn may_write_in_shared(
        &self,
        config: &HostMcpRun,
        chat: &SharedChat,
        body: &str,
    ) -> Result<(), String> {
        if self.load_work_policy(&chat.known).await?.run == RuleValue::No {
            return Err(
                "Running agents is turned off in this Space's work permissions.".to_owned(),
            );
        }
        let read = self
            .mcp_server
            .taint_of(&config.run_token)
            .ok_or("This run is over.")?;
        let brings_more = read.from_outside
            || read
                .sources
                .iter()
                .any(|source| source.private || source.space_id != chat.known.space_id);
        let is_bots = config.caller != CallerKind::OrdinaryChat || !config.bot_id.is_empty();
        if !brings_more && !is_bots {
            return Ok(());
        }
        let question = OwnerQuestion {
            kind: "approval".into(),
            action: "agents.send_message".into(),
            summary: format!(
                "Let {} write in “{}”? Everyone in “{}” reads it.",
                super::switching::name_of(&config.provider),
                chat.title,
                chat.workspace
            ),
            details: json!({
                "message": body, "space_id": chat.known.space_id, "workspace_id": chat.known.id,
            }),
            audience: "space".into(),
            taint_sources: read.labels(),
            page: Page::Work.as_str().to_owned(),
            rule: "run".into(),
            space_id: chat.known.space_id.clone(),
            place: format!("workspace:{}", chat.known.id),
        };
        match self
            .mcp_server
            .ask_owner(config, &random_id("qsw_"), &question)
            .await
        {
            ApprovalOutcome::AllowedOnce | ApprovalOutcome::AllowedRun => Ok(()),
            _ => Err("The owner didn't say yes, so nothing was sent.".to_owned()),
        }
    }

    /// Puts an agent's message in a shared workspace's queue. It is saved here first, with what the agent had read.
    pub(super) async fn write_in_shared(
        self: &Arc<Self>,
        config: &HostMcpRun,
        chat: &SharedChat,
        body: &str,
    ) -> Result<Ticket, String> {
        self.may_write_in_shared(config, chat, body).await?;
        let writer = self.writer(config);
        let text = told_by(&writer, body);
        let store = self.threads.store()?;
        let ticket = self.add_ticket(
            Ticket {
                id: random_id("msg_"),
                thread: thread_of(&chat.known.id),
                started_by: super::messages::BY_MESSAGE.to_owned(),
                held: FOR_ITS_TURN.to_owned(),
                work: Work {
                    shown: text.clone(),
                    text: text.clone(),
                    sources: self.sources_of(config),
                    ..Work::default()
                },
                setup: Setup {
                    shared: Some(Shared {
                        space: chat.known.space_id.clone(),
                        workspace: chat.known.id.clone(),
                        chat: chat.id.clone(),
                        ..Shared::default()
                    }),
                    ..Setup::default()
                },
                written_by: super::ticket::WrittenBy {
                    human: self.threads_account(),
                    agent: Some(writer),
                },
                ..self.empty_ticket()
            },
            &[],
            false,
        )?;
        let asked: Value = json!({ "id": ticket.id, "chat_id": chat.id, "text": text });
        let sent = self
            .realtime
            .call(&format!("{}/turns", path_of(&chat.known)), asked)
            .await;
        if let Err(why) = sent {
            // Without a clear no it may have arrived. Then it runs, or is forgotten after a while.
            if why.is_final() {
                store.remove_waiting(&ticket.id)?;
            }
            return Err(format!(
                "The shared workspace didn't take the message ({why})."
            ));
        }
        store.change_waiting(&ticket.id, |ticket| {
            if let Some(shared) = &mut ticket.setup.shared {
                shared.asked = true;
            }
        })?;
        self.threads.shared.ask_for(&chat.known.id);
        Ok(ticket)
    }
}

impl SharedChat {
    /// What an agent has read that reads an answer from there.
    pub(super) fn label(&self) -> String {
        format!("shared workspace {}", self.workspace)
    }
}
