//! Chats that go on by themselves, after an agent they started ended or the owner answered late. A window that shows
//! Misty runs the turn like any other message. When none does, this program runs it, and a window shows it later.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use misty_core::protocol::agent_runs::{
    self, AgentNotice, AgentRun, ChatAgent, ChatTurnAsk, OwnChatTurn, WaitingChatTurn,
};
use misty_core::protocol::{HostError, HostEvent, Reply};
use serde_json::{json, Value};
use tokio::sync::Notify;

use crate::host::mcp::mcp_server::HostMcpServer;
use crate::host::remote::remote_control::{
    computer_name, RemoteControl, RemoteTurnStartParams, RemoteTurnStartResult,
    REMOTE_ENGINE_CLIENT,
};
use crate::host::runs::wakes::{ChatWakeContext, WakeSources};

/// How long a window has to take a turn, to say which run it is, and to start that run.
#[cfg(not(test))]
const WAITS: [Duration; 3] = [
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(60),
];
#[cfg(test)]
const WAITS: [Duration; 3] = [Duration::from_millis(300); 3];

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a turn that goes on by itself brings with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Handed {
    pub sources: WakeSources,
    /// The run whose job it goes on with.
    pub continues_run_id: String,
    /// What Misty started it for, when it goes on with no earlier run. Empty otherwise.
    pub own_family: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Waiting,
    Taken,
    /// The window said which run it is, and that run may start.
    Named(String),
    Started,
    GivenBack,
}

struct Offer {
    turn: String,
    prompt: String,
    handed: Handed,
    step: Step,
    moved: Arc<Notify>,
}

#[derive(Default)]
pub(crate) struct ChatTurns {
    /// By conversation. One at a time waits for each.
    offers: Mutex<HashMap<String, Offer>>,
}

impl ChatTurns {
    fn offer(&self, session: &str, turn: &str, prompt: &str, handed: Handed) -> Arc<Notify> {
        let moved = Arc::new(Notify::new());
        lock(&self.offers).insert(
            session.to_owned(),
            Offer {
                turn: turn.to_owned(),
                prompt: prompt.to_owned(),
                handed,
                step: Step::Waiting,
                moved: moved.clone(),
            },
        );
        moved
    }

    fn step(&self, session: &str) -> Option<Step> {
        lock(&self.offers)
            .get(session)
            .map(|offer| offer.step.clone())
    }

    fn take(&self, session: &str) -> Option<WaitingChatTurn> {
        let mut offers = lock(&self.offers);
        let offer = offers.get_mut(session)?;
        if offer.step != Step::Waiting {
            return None;
        }
        offer.step = Step::Taken;
        offer.moved.notify_one();
        Some(WaitingChatTurn {
            turn: offer.turn.clone(),
            session_id: session.to_owned(),
            prompt: offer.prompt.clone(),
        })
    }

    /// The window says which run the turn is, or gives it back. Answers whether it may go ahead.
    fn name(&self, turn: &str, run_id: &str) -> bool {
        let mut offers = lock(&self.offers);
        let Some(offer) = offers.values_mut().find(|offer| offer.turn == turn) else {
            return false;
        };
        if offer.step != Step::Taken {
            return false;
        }
        offer.step = if run_id.is_empty() {
            Step::GivenBack
        } else {
            Step::Named(run_id.to_owned())
        };
        offer.moved.notify_one();
        true
    }

    /// The run a window named starts now.
    pub(crate) fn began(&self, run_id: &str) -> Option<Handed> {
        let mut offers = lock(&self.offers);
        let offer = offers
            .values_mut()
            .find(|offer| offer.step == Step::Named(run_id.to_owned()))?;
        offer.step = Step::Started;
        offer.moved.notify_one();
        Some(offer.handed.clone())
    }

    /// Waits until a window runs the turn. False when none does, and then none can anymore.
    async fn started_in_a_window(&self, session: &str, moved: &Notify) -> bool {
        let _gone = Withdrawn { all: self, session };
        for wait in WAITS {
            let before = self.step(session);
            let _ = tokio::time::timeout(wait, async {
                while self.step(session) == before {
                    moved.notified().await;
                }
            })
            .await;
            match self.step(session) {
                Some(Step::Started) => return true,
                Some(Step::GivenBack) | None => return false,
                after if after == before => return false,
                _ => {}
            }
        }
        self.step(session) == Some(Step::Started)
    }
}

struct Withdrawn<'a> {
    all: &'a ChatTurns,
    session: &'a str,
}

impl Drop for Withdrawn<'_> {
    fn drop(&mut self) {
        lock(&self.all.offers).remove(self.session);
    }
}

impl RemoteControl {
    /// Gives a chat's next turn to an open window. False when this program has to run it.
    pub(crate) async fn give_turn_to_a_window(
        &self,
        session: &str,
        turn: &str,
        prompt: &str,
        handed: Handed,
    ) -> bool {
        if self.clients.apps() == 0 {
            return false;
        }
        let moved = self.chat_turns.offer(session, turn, prompt, handed);
        self.clients.tell_apps(&HostEvent::AgentNotice {
            notice: agent_runs::write(&AgentNotice::ChatWaiting {
                session_id: session.to_owned(),
            }),
        });
        self.chat_turns.started_in_a_window(session, &moved).await
    }

    pub(crate) fn handle_chat_turns(&self, raw: &str) -> Result<Reply, HostError> {
        let ask: ChatTurnAsk = agent_runs::read(raw).map_err(HostError::Failed)?;
        let answer = match ask {
            ChatTurnAsk::Take { session_id } => json!(self.chat_turns.take(session_id.trim())),
            ChatTurnAsk::Run { turn, run_id } => {
                json!(self.chat_turns.name(turn.trim(), run_id.trim()))
            }
            ChatTurnAsk::Own => json!(self.wakes.own_turns().map_err(HostError::Failed)?),
            ChatTurnAsk::Shown { run_ids } => {
                self.wakes
                    .own_turns_shown(&run_ids)
                    .map_err(HostError::Failed)?;
                Value::Null
            }
            ChatTurnAsk::Agents { session_id } => json!(self.chat_agents(session_id.trim())),
        };
        Ok(Reply::Json(answer.to_string()))
    }

    fn chat_agents(&self, session: &str) -> Vec<ChatAgent> {
        let of_the_app = self
            .agent_runs
            .all()
            .into_iter()
            .filter(|run| run.parent_session == session)
            .map(|run| ChatAgent {
                id: run.run_id,
                title: run.title,
                state: "running".to_owned(),
            });
        let mut agents: Vec<ChatAgent> = self
            .helpers
            .working_for(session)
            .into_iter()
            .chain(of_the_app)
            .collect();
        agents.sort_by(|a, b| a.id.cmp(&b.id));
        agents
    }

    /// Runs a chat's turn in this program, with the agent, model, folder, rights and tools it had, so it is the same
    /// agent going on.
    pub(crate) async fn start_chat_woken_turn(
        self: &Arc<Self>,
        context: &ChatWakeContext,
        prompt: String,
        handed: Handed,
        request_id: &str,
    ) -> Result<RemoteTurnStartResult, (&'static str, String)> {
        let session = context.conversation_id.trim().to_owned();
        if session.is_empty() {
            return Err(("invalid", "Missing chat conversation ID.".into()));
        }
        if self.wakes.is_family_stopped(&context.family_id) {
            return Err(("stopped", "This chat was stopped.".into()));
        }
        let folder = context.folder.trim().to_owned();
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            return Err((
                "denied",
                "The chat's working folder is no longer available on this computer.".into(),
            ));
        }
        let engine = match context.engine.trim() {
            "" => "claude".to_owned(),
            named => named.to_owned(),
        };
        // An agent of the app can still be open for this chat without doing anything. Two can't go on with one chat.
        for idle in self.engines.of_conversation(&session) {
            if idle.open_turn.is_some() {
                return Err(("busy", "This chat is working on something else.".into()));
            }
            drop(self.engines.close(&idle.session).await);
        }

        let account = self.account_id();
        let run = AgentRun {
            run_id: request_id.to_owned(),
            account: account.clone(),
            session_id: session.clone(),
            title: "Went on by itself".to_owned(),
            engine: engine.clone(),
            mode: context.mode.clone(),
            folder: Some(folder.clone().into()),
            space_ids: context.space_ids.clone(),
            model: context.model.clone(),
            effort: context.effort.clone(),
            instructions: context.instructions.clone(),
            planning: context.planning,
            browser: context.browser,
            space_id: context.space_id.clone(),
            ..AgentRun::default()
        };
        let tracked = self
            .start_chat_run(&run, &account, Some(handed), true)
            .await?;
        let mcp = self
            .mcp_proxy
            .port(crate::host::mcp::mcp_proxy::USUAL_PORT)
            .await
            .ok()
            .map_or(Value::Null, |port| {
                HostMcpServer::mcp_config_for(port, &tracked.mcp_token)
            });
        let filled = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
        let approval_policy = if context.planning {
            "plan"
        } else {
            match tracked.mode {
                crate::tools::PermissionMode::Bypass => "full_access",
                crate::tools::PermissionMode::ApprovedAhead => "accept_edits",
                crate::tools::PermissionMode::Ask => "supervised",
            }
        };
        let own = OwnChatTurn {
            run_id: request_id.to_owned(),
            session_id: session.clone(),
            engine: engine.clone(),
            prompt: prompt.clone(),
            folder: folder.clone(),
            started_at: unix_now(),
            state: "running".to_owned(),
        };
        let (sink, mut hears) = self.hear_session(&session);
        let started = self.start_remote_turn_with_opts(
            RemoteTurnStartParams {
                session: session.clone(),
                run_id: request_id.to_owned(),
                request_id: request_id.to_owned(),
                client_message_id: request_id.to_owned(),
                provider: engine,
                model: filled(&context.model),
                effort: filled(&context.effort),
                location: Some(folder),
                instructions: filled(&context.instructions),
                approval_policy: Some(approval_policy.to_owned()),
                prompt,
                prompt_prefix: None,
                reset_session: false,
                attachments: Vec::new(),
                files: Vec::new(),
                sender: self.owner_actor_id("chat-wake"),
                owner_client: REMOTE_ENGINE_CLIENT,
                host_label: computer_name(),
                project: true,
                approved_here: false,
                verified_card: None,
                bot_id: None,
                origin_kind: "chat_wake".to_owned(),
            },
            None,
            Some(mcp),
        );
        let (request_id, fut) = match started {
            Ok(RemoteTurnStartResult::Dispatched {
                request_id, fut, ..
            }) => (request_id, fut),
            other => {
                self.clients.remove_broadcast_sink(sink);
                if other.is_err() {
                    self.give_up_chat_run(&tracked.run_id).await;
                } else {
                    // It ran before this program restarted, and its run is over already.
                    self.finish_agent_run(&tracked.run_id, "done", (0, 0)).await;
                }
                return other;
            }
        };
        if let Err(why) = self.wakes.save_own_turn(&own) {
            tracing::warn!(%session, %why, "a chat's own turn couldn't be kept for its window");
        }
        self.tell_own_turn(&own);

        let this = self.clone();
        let run_id = tracked.run_id.clone();
        let accepted = Box::pin(async move {
            let accepted = fut.await;
            if accepted.is_err() {
                this.clients.remove_broadcast_sink(sink);
                // It never ran and is tried again under the same name, so no window may show it as failed.
                if let Err(why) = this
                    .wakes
                    .own_turns_shown(std::slice::from_ref(&own.run_id))
                {
                    tracing::warn!(run_id = %own.run_id, %why, "a turn that never began couldn't be forgotten");
                }
                this.tell_own_turn(&own);
                drop(this.engines.close(&own.session_id).await);
                this.give_up_chat_run(&own.run_id).await;
                return accepted;
            }
            let runtime = this.runtime.clone();
            runtime.spawn(async move {
                let began = std::time::Instant::now();
                let (outcome, _, _) =
                    crate::host::remote::remote_control::turn_end(&own.run_id, &mut hears).await;
                let state = match outcome {
                    "completed" => "done",
                    "canceled" => "stopped",
                    _ => "failed",
                };
                this.clients.remove_broadcast_sink(sink);
                // A window opens its own agent for this chat, which goes on from here.
                drop(this.engines.close(&own.session_id).await);
                this.end_own_turn(&own, state);
                let used = i64::try_from(began.elapsed().as_secs()).unwrap_or(i64::MAX);
                this.finish_agent_run(&own.run_id, state, (used, 0)).await;
            });
            accepted
        });
        Ok(RemoteTurnStartResult::Dispatched {
            session,
            run_id,
            request_id,
            fut: accepted,
        })
    }

    /// The turn never began, so it is tried again later under the same name.
    async fn give_up_chat_run(&self, run_id: &str) {
        if let Some(run) = self.agent_runs.remove(run_id) {
            self.mcp_server.end_run(&run.mcp_token, run_id);
        }
    }

    fn end_own_turn(&self, turn: &OwnChatTurn, state: &str) {
        let ended = OwnChatTurn {
            state: state.to_owned(),
            ..turn.clone()
        };
        if let Err(why) = self.wakes.save_own_turn(&ended) {
            tracing::warn!(run_id = %turn.run_id, %why, "the end of a chat's own turn couldn't be kept");
        }
        self.tell_own_turn(&ended);
    }

    fn tell_own_turn(&self, turn: &OwnChatTurn) {
        self.clients.tell_apps(&HostEvent::AgentNotice {
            notice: agent_runs::write(&AgentNotice::ChatTurn {
                session_id: turn.session_id.clone(),
                run_id: turn.run_id.clone(),
            }),
        });
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|now| now.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handed() -> Handed {
        Handed {
            continues_run_id: "run_1".to_owned(),
            ..Handed::default()
        }
    }

    #[tokio::test]
    async fn one_window_gets_the_turn_and_only_its_named_run_starts_it() {
        let turns = Arc::new(ChatTurns::default());
        let moved = turns.offer("chat", "turn_1", "Go on", handed());
        let window = {
            let turns = turns.clone();
            tokio::spawn(async move {
                let taken = turns.take("chat").unwrap();
                assert_eq!(
                    (taken.turn.as_str(), taken.prompt.as_str()),
                    ("turn_1", "Go on")
                );
                assert!(
                    turns.take("chat").is_none(),
                    "another window can't have it too"
                );
                assert!(!turns.name("turn_9", "run_2"));
                assert!(turns.began("run_2").is_none(), "it isn't named yet");
                assert!(turns.name("turn_1", "run_2"));
                assert!(!turns.name("turn_1", "run_3"), "it has a run already");
                assert!(turns.began("run_3").is_none());
                assert_eq!(turns.began("run_2"), Some(handed()));
                assert!(turns.began("run_2").is_none(), "it starts once");
            })
        };
        assert!(turns.started_in_a_window("chat", &moved).await);
        window.await.unwrap();
        assert!(lock(&turns.offers).is_empty());
    }

    #[tokio::test]
    async fn a_turn_no_window_runs_comes_back_and_cannot_start_there_later() {
        let turns = ChatTurns::default();
        // Nobody takes it.
        let moved = turns.offer("chat", "turn_1", "Go on", handed());
        assert!(!turns.started_in_a_window("chat", &moved).await);
        assert!(turns.take("chat").is_none());
        // A window takes it and says nothing more.
        let moved = turns.offer("chat", "turn_1", "Go on", handed());
        assert!(turns.take("chat").is_some());
        assert!(!turns.started_in_a_window("chat", &moved).await);
        assert!(!turns.name("turn_1", "run_2"));
        // A window gives it back.
        let moved = turns.offer("chat", "turn_1", "Go on", handed());
        assert!(turns.take("chat").is_some());
        assert!(turns.name("turn_1", ""));
        assert!(!turns.started_in_a_window("chat", &moved).await);
        // A window names a run that never starts.
        let moved = turns.offer("chat", "turn_1", "Go on", handed());
        assert!(turns.take("chat").is_some());
        assert!(turns.name("turn_1", "run_2"));
        assert!(!turns.started_in_a_window("chat", &moved).await);
        assert!(turns.began("run_2").is_none());
    }
}
