//! Runs of threads and of the agents they start. All get the same pass, tools, permits and Stop as a Bot's
//! run.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use crate::tools::{BotCardScope, CallerKind, PermissionMode};
use misty_core::protocol::agent_runs::{self, AgentNotice, AgentRun};
use misty_core::protocol::HostEvent;

use crate::host::bots::bot_card::parse_permission_mode;
use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::remote::remote_control::RemoteControl;
use crate::host::runs::run_family::{given_to, narrow_spaces, NewRun};
use crate::host::runs::wakes::{ChatWakeContext, WakeSources};
use crate::host::threads::StartedFor;
use crate::permits::{Given, Mode, StartedBy};

/// How many runs that ended are remembered, for an agent that one of them starts a moment later.
const ENDED_KEPT: usize = 200;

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

#[derive(Clone, Debug, Default)]
pub(crate) struct TrackedRun {
    pub run_id: String,
    pub mcp_token: String,
    pub session_id: String,
    pub family_id: String,
    /// What Misty started it for, when nobody wrote anything. Empty otherwise.
    pub own_family: String,
    pub parent_run_id: String,
    /// The conversation of the run that started it.
    pub parent_session: String,
    pub mode: PermissionMode,
    pub space_ids: Vec<String>,
}

#[derive(Default)]
pub(crate) struct AgentRuns {
    active: Mutex<HashMap<String, TrackedRun>>,
    ended: Mutex<VecDeque<TrackedRun>>,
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

    /// Leaves a run the Spaces it was given in the end.
    pub(super) fn hold_to(&self, run_id: &str, spaces: &[String]) {
        if let Some(run) = lock(&self.active).get_mut(run_id) {
            run.space_ids = narrow_spaces(spaces, &run.space_ids);
        }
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
}

impl RemoteControl {
    /// Registers a chat's run, or an agent's that a chat started, and gives it its tools.
    pub(crate) async fn start_chat_run(
        self: &Arc<Self>,
        run: &AgentRun,
        account: &str,
        started_by: StartedBy,
        handed: Option<Handed>,
        started_for: Option<&StartedFor>,
        for_others: bool,
    ) -> Result<TrackedRun, crate::host::runs::run_family::NoRun> {
        let run_id = run.run_id.trim();
        let session = run.session_id.trim();
        let parent_id = run.parent_run_id.trim();
        let mut mode = parse_permission_mode(&run.mode);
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
            if started_by.is_none() && config.is_none() {
                // What it may do isn't known here anymore, so it asks for everything.
                mode = PermissionMode::Ask;
            }
            // While it works, its owner may have taken something back since it started.
            if let Some(parent) = &config {
                mode = mode.stricter(parent.mode);
                spaces = narrow_spaces(&parent.card.allowed_spaces, &spaces);
                parent_session.clone_from(&parent.session_id);
            }
            if let Some(parent) = started_by {
                mode = mode.stricter(parent.mode);
                spaces = narrow_spaces(&parent.space_ids, &spaces);
                parent_session = parent.session_id;
            }
            inherited = config.and_then(|parent| self.mcp_server.taint_of(&parent.run_token));
        }
        if let Some(started) = started_for {
            depth = depth.max(started.depth());
            spaces = narrow_spaces(started.spaces(), &spaces);
        }

        // What the chat read in its earlier turns is still in front of its agent.
        let earlier = self.wakes.load_chat_wake_context(session).ok().flatten();
        let mut sources = WakeSources {
            others: for_others,
            ..WakeSources::default()
        };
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

        let is_own = matches!(started_by, StartedBy::Person)
            && parent_id.is_empty()
            && handed.is_none()
            && started_for.is_none()
            && !sources.others;
        let begins = NewRun {
            id: run_id.to_owned(),
            session_id: session.to_owned(),
            title: run.title.clone(),
            given: Given {
                engine: run.engine.clone(),
                model: run.model.clone(),
                asked_by: if sources.others { "others" } else { "" }.to_owned(),
                ..given_to(
                    if run.planning {
                        Mode::Plan
                    } else {
                        mode.into()
                    },
                    &spaces,
                    started_by,
                )
            },
            parent_run_id: parent_id.to_owned(),
            continues_run_id: handed
                .as_ref()
                .map(|handed| handed.continues_run_id.clone())
                .unwrap_or_default(),
            family_id,
            depth,
            bot: None,
        };
        let (granted, answer) = if is_own {
            self.begin_own_chat_run(begins).await?
        } else {
            (self.begin_run(begins).await?, None)
        };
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
        let limits = started_for.and_then(|started| started.limits(&granted.spaces, &folder));
        let (card, allowed_tools) = match limits {
            Some((card, tools)) => (card, Some(tools)),
            None => (
                BotCardScope {
                    allowed_spaces: granted.spaces.clone(),
                    allowed_projects: Some(folder.clone())
                        .filter(|folder| !folder.is_empty())
                        .into_iter()
                        .collect(),
                    ..BotCardScope::default()
                },
                None,
            ),
        };
        self.mcp_server.register_run(HostMcpRun {
            run_token: mcp_token.clone(),
            job_id: run_id.to_owned(),
            bot_id: String::new(),
            session_id: session.to_owned(),
            provider: run.engine.clone(),
            caller: CallerKind::OrdinaryChat,
            mode,
            card,
            daily_minutes_limit: 0,
            daily_usd_limit_cents: 0,
            run_pass_token: granted.pass,
            api_base: self.realtime.status().api_base,
            active_job: None,
            allowed_tools,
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
        self.mcp_server.carry_sources(&mcp_token, &sources);
        self.mcp_server.configure_chat_run(
            &mcp_token,
            run.planning,
            run.browser,
            run.space_id.clone(),
        );
        self.mcp_server.carry_permit(&mcp_token, granted.permit);
        if !parent_id.is_empty() {
            self.mcp_server
                .work_for(&mcp_token, parent_id, &parent_session);
        }
        if self.build.swarms.has(session) {
            self.mcp_server.join_swarm(&mcp_token);
        }

        let tracked = TrackedRun {
            run_id: run_id.to_owned(),
            mcp_token,
            session_id: session.to_owned(),
            family_id: granted.family_id.clone(),
            parent_run_id: parent_id.to_owned(),
            parent_session,
            own_family: handed
                .as_ref()
                .map(|handed| handed.own_family.clone())
                .unwrap_or_default(),
            mode,
            space_ids: granted.spaces.clone(),
        };
        self.agent_runs.insert(tracked.clone());
        if let Some(answer) = answer {
            self.take_answer_later(tracked.mcp_token.clone(), run_id.to_owned(), answer);
        }
        self.tell_chat_agents(&tracked.parent_session);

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
            // Written down first, so the server hears of it also when Misty closes before it answers.
            if let Err(why) = self.wakes.save_unsent_stop(run_id, branch_only) {
                tracing::warn!(%run_id, %why, "a run's stop couldn't be written down");
            }
            let (control, run) = (Arc::clone(self), run_id.to_owned());
            tokio::spawn(async move { control.stop_run_on_server(&run, branch_only).await });
        } else {
            // The person sees the end at once. The server hears of it meanwhile.
            let (control, run, state) = (Arc::clone(self), run_id.to_owned(), state.to_owned());
            tokio::spawn(async move { control.end_run_on_server(&run, &state, used).await });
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
        assert_eq!(parse_permission_mode("bypass"), PermissionMode::Bypass);
        assert_eq!(
            parse_permission_mode("approved_ahead"),
            PermissionMode::ApprovedAhead
        );
        assert_eq!(parse_permission_mode("ask"), PermissionMode::Ask);
        assert_eq!(parse_permission_mode("unknown"), PermissionMode::Ask);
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
