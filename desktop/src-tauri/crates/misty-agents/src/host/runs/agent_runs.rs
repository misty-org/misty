//! Runs of ordinary chats and of the agents they start. The app starts most of them; a chat that goes on by itself while
//! no window shows it runs here. All get the same pass, tools, permission documents and Stop as a Bot's run.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::tools::{BotCardScope, CallerKind, PermissionMode};
use misty_core::protocol::agent_runs::{
    self, AgentAnswer, AgentCall, AgentNotice, AgentRun, AgentRunEnded,
};
use misty_core::protocol::{HostError, HostEvent, Reply};
use serde_json::json;

use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::remote::remote_control::RemoteControl;
use crate::host::runs::run_family::{narrow_spaces, NewRun};
use crate::host::runs::wakes::{ChatWakeContext, WakeSources};

/// How many runs that ended are remembered, for an agent that one of them starts a moment later.
const ENDED_KEPT: usize = 200;
#[cfg(not(test))]
const LEFT_CHECK: Duration = Duration::from_secs(3);
#[cfg(test)]
const LEFT_CHECK: Duration = Duration::from_millis(50);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn parse_mode(raw: &str) -> PermissionMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "bypass" | "full_access" | "full-access" => PermissionMode::Bypass,
        "approved_ahead" | "approved-ahead" | "accept_edits" | "accept-edits" => {
            PermissionMode::ApprovedAhead
        }
        _ => PermissionMode::Ask,
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TrackedRun {
    pub run_id: String,
    pub mcp_token: String,
    pub session_id: String,
    pub title: String,
    pub family_id: String,
    /// What Misty started it for, when nobody wrote anything. Empty otherwise.
    pub own_family: String,
    pub parent_run_id: String,
    /// The conversation of the run that started it.
    pub parent_session: String,
    pub mode: PermissionMode,
    pub space_ids: Vec<String>,
    /// Misty's background program runs it itself, instead of the app.
    pub runs_here: bool,
    /// The window that started it closed.
    pub left: bool,
}

#[derive(Default)]
pub(crate) struct AgentRuns {
    active: Mutex<HashMap<String, TrackedRun>>,
    ended: Mutex<VecDeque<TrackedRun>>,
    looking: crate::host::runs::run_family::OneAtATime,
}

impl AgentRuns {
    pub(crate) fn get(&self, run_id: &str) -> Option<TrackedRun> {
        lock(&self.active).get(run_id).cloned()
    }

    /// A run that is going on, or that ended a moment ago.
    fn known(&self, run_id: &str) -> Option<TrackedRun> {
        self.get(run_id).or_else(|| {
            lock(&self.ended)
                .iter()
                .find(|run| run.run_id == run_id)
                .cloned()
        })
    }

    pub(crate) fn insert(&self, run: TrackedRun) {
        lock(&self.active).insert(run.run_id.clone(), run);
    }

    pub(crate) fn remove(&self, run_id: &str) -> Option<TrackedRun> {
        let run = lock(&self.active).remove(run_id)?;
        let mut ended = lock(&self.ended);
        if ended.len() >= ENDED_KEPT {
            ended.pop_front();
        }
        ended.push_back(run.clone());
        Some(run)
    }

    pub(crate) fn all(&self) -> Vec<TrackedRun> {
        lock(&self.active).values().cloned().collect()
    }

    pub(crate) fn works_on(&self, session: &str) -> bool {
        lock(&self.active)
            .values()
            .any(|run| run.session_id == session)
    }

    fn leave_all(&self) {
        for run in lock(&self.active).values_mut() {
            run.left |= !run.runs_here;
        }
    }
}

fn not_ready(code: &str, why: impl Into<String>) -> Result<Reply, HostError> {
    Ok(Reply::Json(
        json!({ "ready": false, "code": code, "why": why.into() }).to_string(),
    ))
}

impl RemoteControl {
    pub(crate) async fn handle_agent_run_start(&self, raw: &str) -> Result<Reply, HostError> {
        let run: AgentRun = agent_runs::read(raw).map_err(HostError::Failed)?;
        let run_id = run.run_id.trim();
        if run_id.is_empty() {
            return Err(HostError::Failed("run_id is required".into()));
        }
        // This turn is what a waiting chat goes on with. It is running from here on, whatever tools it gets.
        let handed = self.chat_turns.began(run_id);

        let status = self.realtime.status();
        let account = if status.signed_in {
            status.account.unwrap_or_default()
        } else {
            String::new()
        };
        let asked_account = run.account.trim();
        if !asked_account.is_empty() && (!status.signed_in || asked_account != account) {
            return not_ready("signed_out", "Sign in to Misty to use Space tools.");
        }
        let mcp_port = self
            .mcp_proxy
            .port(crate::host::mcp::mcp_proxy::USUAL_PORT)
            .await
            .ok();
        let ready = |token: &str| {
            Ok(Reply::Json(
                json!({ "ready": true, "why": "", "mcp_port": mcp_port, "mcp_token": token })
                    .to_string(),
            ))
        };
        if let Some(existing) = self.agent_runs.get(run_id) {
            if self
                .mcp_server
                .run_config(&existing.mcp_token)
                .is_some_and(|config| config.job_id == run_id)
            {
                return ready(&existing.mcp_token);
            }
        }

        let started = self.start_chat_run(&run, &account, handed, false).await;
        match started {
            Ok(run) => ready(&run.mcp_token),
            Err((code, why)) => not_ready(code, why),
        }
    }

    /// Registers a chat's run, or an agent's that a chat started, and gives it its tools.
    pub(crate) async fn start_chat_run(
        &self,
        run: &AgentRun,
        account: &str,
        handed: Option<crate::host::runs::chat_turns::Handed>,
        runs_here: bool,
    ) -> Result<TrackedRun, crate::host::runs::run_family::NoRun> {
        let run_id = run.run_id.trim();
        let session = run.session_id.trim();
        let parent_id = run.parent_run_id.trim();
        let mut mode = parse_mode(&run.mode);
        let mut spaces = run.space_ids.clone();
        let mut parent_session = String::new();
        let mut family_id = String::new();
        let mut depth = 0;
        let mut inherited = None;
        if !parent_id.is_empty() {
            let started_by = self.agent_runs.known(parent_id);
            let config = self
                .mcp_server
                .active_runs()
                .into_iter()
                .find(|config| config.job_id == parent_id);
            if let Some(parent) = &config {
                parent.family().clone_into(&mut family_id);
                depth = parent.depth;
            } else if let Some(parent) = &started_by {
                family_id.clone_from(&parent.family_id);
            }
            depth += 1;
            if let Some(parent) = started_by {
                mode = mode.stricter(parent.mode);
                spaces = narrow_spaces(&parent.space_ids, &spaces);
                parent_session = parent.session_id;
            } else if let Some(parent) = &config {
                mode = mode.stricter(parent.mode);
                spaces = narrow_spaces(&parent.card.allowed_spaces, &spaces);
                parent_session.clone_from(&parent.session_id);
            } else {
                // What it may do isn't known here anymore, so it asks for everything.
                mode = PermissionMode::Ask;
            }
            inherited = config.and_then(|parent| self.mcp_server.taint_of(&parent.run_token));
        }

        let granted = self
            .begin_run(NewRun {
                id: run_id.to_owned(),
                session_id: session.to_owned(),
                title: run.title.clone(),
                spaces,
                parent_run_id: parent_id.to_owned(),
                continues_run_id: handed
                    .as_ref()
                    .map(|handed| handed.continues_run_id.clone())
                    .unwrap_or_default(),
                family_id,
                depth,
                bot: None,
            })
            .await?;
        if granted.depth > crate::host::bots::bot_exchanges::MAX_DELEGATION_DEPTH {
            return Err((
                "too_deep",
                "Agents can only start other agents two levels deep.".into(),
            ));
        }

        let keeps_token = parent_id.is_empty() && !session.is_empty();
        let mcp_token = if keeps_token {
            self.mcp_server
                .conversation_token(account, session, &run.engine)
        } else {
            crate::host::remote::remote_control::random_id("hmcp_")
        };
        let folder = run
            .folder
            .as_ref()
            .map(|folder| folder.to_string_lossy().into_owned())
            .unwrap_or_default();
        // What the chat read in its earlier turns is still in front of its agent.
        let earlier = self.wakes.load_chat_wake_context(session).ok().flatten();
        self.mcp_server.register_run(HostMcpRun {
            run_token: mcp_token.clone(),
            job_id: run_id.to_owned(),
            bot_id: String::new(),
            session_id: session.to_owned(),
            provider: run.engine.clone(),
            caller: CallerKind::OrdinaryChat,
            mode,
            card: BotCardScope {
                allowed_spaces: granted.spaces.clone(),
                allowed_projects: {
                    let mut all: Vec<String> = Some(folder.clone())
                        .filter(|folder| !folder.is_empty())
                        .into_iter()
                        .collect();
                    // The other repositories of a chat with its own computer.
                    for one in crate::host::build::machines::folders(self, session) {
                        if !all.contains(&one) {
                            all.push(one);
                        }
                    }
                    all
                },
                own_computer: self.build.machines.has(session),
                ..BotCardScope::default()
            },
            daily_minutes_limit: 0,
            daily_usd_limit_cents: 0,
            run_pass_token: granted.pass,
            api_base: self.realtime.status().api_base,
            active_job: None,
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: match (parent_id.is_empty(), handed.is_some()) {
                (_, true) => "wake",
                (true, false) => "user",
                (false, false) => "agent",
            }
            .to_owned(),
            parent_job_id: granted.parent_run_id.clone(),
            family_id: granted.family_id.clone(),
            depth: granted.depth,
            inside_ask_turn: false,
        });
        let mut sources = WakeSources::default();
        if let Some(earlier) = &earlier {
            sources.merge(&earlier.sources());
        }
        if let Some(handed) = &handed {
            sources.merge(&handed.sources);
        }
        if let Some(taint) = &inherited {
            sources.merge(&WakeSources::from_taint(taint));
        }
        let mut remembered = crate::tools::TaintState::default();
        crate::host::memory::memory_brief::mark(&run.memory, &mut remembered);
        sources.merge(&WakeSources::from_taint(&remembered));
        self.mcp_server.carry_sources(&mcp_token, &sources);
        self.mcp_server.configure_chat_run(
            &mcp_token,
            run.planning,
            run.browser,
            run.space_id.clone(),
        );
        if run.buddy {
            self.mcp_server.allow_computer(&mcp_token);
        }
        if self.build.swarms.has(session) {
            self.mcp_server.join_swarm(&mcp_token);
        }

        let tracked = TrackedRun {
            run_id: run_id.to_owned(),
            mcp_token,
            session_id: session.to_owned(),
            title: run.title.clone(),
            family_id: granted.family_id.clone(),
            parent_run_id: parent_id.to_owned(),
            parent_session,
            own_family: handed
                .as_ref()
                .map(|handed| handed.own_family.clone())
                .unwrap_or_default(),
            mode,
            space_ids: granted.spaces.clone(),
            runs_here,
            left: false,
        };
        self.agent_runs.insert(tracked.clone());
        self.tell_chat_agents(&tracked.parent_session);
        if !tracked.own_family.is_empty() {
            self.own_turn_began(session, run_id, &tracked.own_family);
        }

        if !session.is_empty() {
            let saved = self.wakes.save_chat_wake_context(&ChatWakeContext {
                conversation_id: session.to_owned(),
                run_id: run_id.to_owned(),
                family_id: granted.family_id,
                engine: run.engine.clone(),
                folder,
                mode: run.mode.clone(),
                space_ids: granted.spaces,
                space_id: run.space_id.clone(),
                target_device_id: self.own_device_id(),
                planning: run.planning,
                browser: run.browser,
                model: run.model.clone(),
                effort: run.effort.clone(),
                instructions: run.instructions.clone(),
                // Kept at once, so what the chat knows is still known after a crash.
                reads: sources,
                ..ChatWakeContext::default()
            });
            if let Err(why) = saved {
                tracing::warn!(%session, %why, "a chat's settings couldn't be kept, so it can't go on by itself");
            }
        }
        Ok(tracked)
    }

    fn resolve_run_token(&self, run_id: &str) -> Result<String, HostError> {
        self.agent_runs
            .get(run_id)
            .map(|run| run.mcp_token)
            .filter(|token| {
                self.mcp_server
                    .run_config(token)
                    .is_some_and(|config| config.job_id == run_id)
            })
            .ok_or_else(|| HostError::NotFound(format!("Agent run '{run_id}' is not registered.")))
    }

    /// Whether a run may do something the app does itself. It may ask the owner.
    pub(crate) async fn handle_agent_run_check(&self, raw: &str) -> Result<Reply, HostError> {
        let call: AgentCall = agent_runs::read(raw).map_err(HostError::Failed)?;
        let token = self.resolve_run_token(&call.run_id)?;
        self.mcp_server.absorb_outside(&token, &call.read_outside);
        let out = self
            .mcp_server
            .check_local_action(&token, &call.action, &call.arguments, Some(&call.call_id))
            .await;
        Ok(Reply::Json(agent_runs::write(&AgentAnswer {
            allowed: out.allowed,
            approved: out.approved,
            result: out.result,
            reads: out.reads,
        })))
    }

    pub(crate) async fn handle_agent_run_end(
        self: &Arc<Self>,
        raw: &str,
    ) -> Result<Reply, HostError> {
        let ended: AgentRunEnded = agent_runs::read(raw).map_err(HostError::Failed)?;
        let run_id = ended.run_id.trim();
        if run_id.is_empty() {
            return Err(HostError::Failed("run_id is required".into()));
        }
        let state = match ended.state.to_ascii_lowercase().as_str() {
            "stopped" => "stopped",
            "failed" => "failed",
            _ => "done",
        };
        let used = (
            i64::try_from(ended.seconds_used).unwrap_or(i64::MAX),
            ended.cents_used,
        );
        self.finish_agent_run(run_id, state, used).await;
        Ok(Reply::Done)
    }

    /// Ends a chat's run. Stop on a chat stops everything it started; Stop on one agent stops only that branch.
    pub(crate) async fn finish_agent_run(
        self: &Arc<Self>,
        run_id: &str,
        state: &str,
        used: (i64, i64),
    ) {
        let tracked = self.agent_runs.remove(run_id);
        if let Some(run) = &tracked {
            if let Some(read) = self.mcp_server.taint_of_run(&run.mcp_token, run_id) {
                if let Err(why) = self.wakes.update_chat_wake_taint(&run.session_id, &read) {
                    tracing::warn!(%why, "what a chat read couldn't be kept");
                }
            }
            self.mcp_server.end_run(&run.mcp_token, run_id);
        }
        self.mcp_server.unregister_by_job_id(run_id);
        if state == "stopped" {
            let branch_only = tracked
                .as_ref()
                .is_some_and(|run| !run.parent_run_id.is_empty());
            if branch_only {
                self.stop_run_branch(run_id, "owner_stopped").await;
            } else {
                let family = tracked
                    .as_ref()
                    .map(|run| run.family_id.as_str())
                    .filter(|family| !family.is_empty())
                    .unwrap_or(run_id);
                self.stop_run_family(family, "owner_stopped").await;
            }
            self.stop_run_on_server(run_id, branch_only).await;
        } else {
            self.end_run_on_server(run_id, state, used).await;
        }
        if let Some(run) = tracked {
            self.tell_chat_agents(&run.parent_session);
            if run.parent_run_id.is_empty() {
                let family = if run.own_family.is_empty() {
                    &run.family_id
                } else {
                    &run.own_family
                };
                self.build_turn_ended(&run.session_id, run_id, family, state);
            }
            // What waited because the chat was busy can go on now.
            self.deliver_wakes_for(&run.session_id);
        }
    }

    /// The last window closed. Its agents go on, so what they finish is ended here.
    pub(crate) fn follow_left_runs(self: &Arc<Self>) {
        self.agent_runs.leave_all();
        let this = Arc::downgrade(self);
        self.runtime.spawn(async move {
            let Some(control) = this.upgrade() else {
                return;
            };
            control
                .agent_runs
                .looking
                .run(|| {
                    let this = this.clone();
                    async move {
                        let mut quiet: HashSet<String> = HashSet::new();
                        loop {
                            tokio::time::sleep(LEFT_CHECK).await;
                            let Some(this) = this.upgrade() else { return };
                            let left: Vec<TrackedRun> = this
                                .agent_runs
                                .all()
                                .into_iter()
                                .filter(|run| run.left)
                                .collect();
                            if left.is_empty() {
                                return;
                            }
                            for run in left {
                                if this.turn_is_open(&run.session_id) {
                                    quiet.remove(&run.run_id);
                                } else if !quiet.insert(run.run_id.clone()) {
                                    this.finish_agent_run(&run.run_id, "done", (0, 0)).await;
                                }
                            }
                        }
                    }
                })
                .await;
        });
    }

    /// Whether an agent is answering in this conversation right now, in a session of the app or of this program.
    pub(crate) fn turn_is_open(&self, conversation: &str) -> bool {
        self.engines
            .of_conversation(conversation)
            .iter()
            .any(|info| info.open_turn.is_some())
    }

    pub(crate) fn tell_chat_agents(&self, conversation: &str) {
        if !conversation.is_empty() {
            self.clients.tell_apps(&HostEvent::AgentNotice {
                notice: agent_runs::write(&AgentNotice::ChatAgents {
                    session_id: conversation.to_owned(),
                }),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_permission_modes_conservatively() {
        assert_eq!(parse_mode("bypass"), PermissionMode::Bypass);
        assert_eq!(parse_mode("approved_ahead"), PermissionMode::ApprovedAhead);
        assert_eq!(parse_mode("ask"), PermissionMode::Ask);
        assert_eq!(parse_mode("unknown"), PermissionMode::Ask);
    }

    #[test]
    fn a_run_that_just_ended_is_still_known_and_old_ones_are_let_go() {
        let runs = AgentRuns::default();
        for n in 0..ENDED_KEPT + 5 {
            runs.insert(TrackedRun {
                run_id: format!("run_{n}"),
                ..TrackedRun::default()
            });
            runs.remove(&format!("run_{n}"));
        }
        assert!(runs.all().is_empty());
        assert!(runs.known("run_0").is_none());
        assert!(runs.known(&format!("run_{}", ENDED_KEPT + 4)).is_some());
        assert_eq!(lock(&runs.ended).len(), ENDED_KEPT);
    }
}
