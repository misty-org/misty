//! Misty's tools for a chat whose owner sits at another of their computers. Its agent gets them the way every other
//! agent does: as a run of its own, with a pass from the server and the owner's rules.

use std::path::Path;
use std::sync::Arc;

use crate::engine::modes::MistyMode;
use misty_core::protocol::agent_runs::AgentRun;
use serde_json::Value;

use super::{RemoteControl, RemoteTurnStartParams, RemoteTurnStartResult};
use crate::host::mcp::mcp_server::HostMcpServer;
use crate::host::runs::wakes::{format_woken_turn_prompt, ClaimBatchOutcome};

/// The agent hears of what it started with the owner's next message, because their window can't see a turn that this
/// computer starts by itself.
const HOW_IT_GOES_ON: &str = "The person has this chat open on another of their computers. Agents you start keep \
working after your reply, but you hear what they did only with the person's next message. If your answer needs their \
result, wait for them with agents_wait before you reply.";

/// What happened between the owner's messages, taken out of the queue for this one.
struct Meanwhile {
    ids: Vec<String>,
    family_id: String,
}

pub(super) struct ProjectTools {
    run_id: String,
    pub(super) mcp: Value,
    meanwhile: Vec<Meanwhile>,
}

impl RemoteControl {
    /// None when this computer isn't signed in to Misty, as an SSH server isn't, or the server can't be reached. The
    /// agent then works in the folder without Misty's tools, as it does in a chat on the owner's own computer.
    pub(super) async fn project_tools(
        self: &Arc<Self>,
        params: &mut RemoteTurnStartParams,
        folder: &Path,
        mode: MistyMode,
        memory: Value,
    ) -> Option<ProjectTools> {
        if !self.realtime.status().signed_in {
            return None;
        }
        let account = self.account_id();
        let session = params.session.trim().to_owned();
        let instructions = match params.instructions.as_deref().map(str::trim) {
            Some(own) if !own.is_empty() => format!("{own}\n\n{HOW_IT_GOES_ON}"),
            _ => HOW_IT_GOES_ON.to_owned(),
        };
        let run = AgentRun {
            run_id: params.run_id.trim().to_owned(),
            account: account.clone(),
            session_id: session.clone(),
            title: crate::engine::redact::clip(
                &crate::engine::redact::redact_secrets(
                    params.prompt.lines().next().unwrap_or_default(),
                ),
                120,
            ),
            engine: params.provider.trim().to_ascii_lowercase(),
            mode: match mode {
                MistyMode::FullAccess => "bypass",
                MistyMode::AcceptEdits => "approved_ahead",
                MistyMode::Supervised | MistyMode::Auto | MistyMode::Plan => "ask",
            }
            .to_owned(),
            folder: Some(folder.to_path_buf()),
            model: params.model.clone().unwrap_or_default(),
            effort: params.effort.clone().unwrap_or_default(),
            instructions: instructions.clone(),
            planning: mode == MistyMode::Plan,
            memory,
            ..AgentRun::default()
        };
        let tracked = match self.start_chat_run(&run, &account, None, true).await {
            Ok(tracked) => tracked,
            Err((code, why)) => {
                tracing::warn!(%session, %code, %why, "a chat started from another computer has no Misty tools");
                return None;
            }
        };
        let Ok(port) = self
            .mcp_proxy
            .port(crate::host::mcp::mcp_proxy::USUAL_PORT)
            .await
        else {
            self.finish_agent_run(&tracked.run_id, "failed", (0, 0))
                .await;
            return None;
        };
        if let Err(why) = self.wakes.go_on_with_messages(&session) {
            tracing::warn!(%session, %why, "a chat on another computer may go on here by itself");
        }
        params.instructions = Some(instructions);
        Some(ProjectTools {
            run_id: tracked.run_id,
            mcp: HostMcpServer::mcp_config_for(port, &tracked.mcp_token),
            meanwhile: self.tell_what_happened(params, &tracked.mcp_token),
        })
    }

    /// Puts what the agents of this chat did since its last message in front of the new one.
    fn tell_what_happened(
        &self,
        params: &mut RemoteTurnStartParams,
        mcp_token: &str,
    ) -> Vec<Meanwhile> {
        let session = params.session.trim().to_owned();
        let own_device = self.own_device_id();
        let mut told = Vec::new();
        let mut events = Vec::new();
        loop {
            match self.wakes.claim_waiting_batch(&session, &own_device) {
                Ok(ClaimBatchOutcome::Claimed {
                    events: batch,
                    merged_sources,
                    family_id,
                    ..
                }) => {
                    self.mcp_server.carry_sources(mcp_token, &merged_sources);
                    told.push(Meanwhile {
                        ids: batch.iter().map(|event| event.id.clone()).collect(),
                        family_id,
                    });
                    events.extend(batch);
                }
                // Its events are canceled, so the next job's can come.
                Ok(
                    ClaimBatchOutcome::FamilyStopped { .. }
                    | ClaimBatchOutcome::WakeLimitReached { .. },
                ) => {}
                Ok(ClaimBatchOutcome::Empty | ClaimBatchOutcome::WrongComputer { .. }) => break,
                Err(why) => {
                    tracing::warn!(%session, %why, "what happened meanwhile couldn't be read");
                    break;
                }
            }
        }
        if !events.is_empty() {
            let before = params.prompt_prefix.take().unwrap_or_default();
            params.prompt_prefix =
                Some(format!("{before}{}\n\n", format_woken_turn_prompt(&events)));
        }
        told
    }

    /// Ends the run with its turn. When the agent never took the message, what happened meanwhile waits for the next.
    pub(super) async fn follow_project_run(
        self: &Arc<Self>,
        tools: ProjectTools,
        started: Result<RemoteTurnStartResult, (&'static str, String)>,
    ) -> Result<RemoteTurnStartResult, (&'static str, String)> {
        let (session, run_id, request_id, fut) = match started {
            Ok(RemoteTurnStartResult::Dispatched {
                session,
                run_id,
                request_id,
                fut,
            }) => (session, run_id, request_id, fut),
            other => {
                self.forget_project_run(&tools).await;
                return other;
            }
        };
        let (sink, mut hears) = self.hear_session(&session);
        let this = self.clone();
        let fut = Box::pin(async move {
            let accepted = fut.await;
            let queued = matches!(&accepted, Ok(misty_core::protocol::Reply::Engine(raw))
                if super::extract_outcome(raw).0 == "queue");
            if accepted.is_err() || queued {
                this.clients.remove_broadcast_sink(sink);
                this.forget_project_run(&tools).await;
                return accepted;
            }
            for told in &tools.meanwhile {
                let _ = this.wakes.complete_batch(&told.ids, &told.family_id);
            }
            let runtime = this.runtime.clone();
            runtime.spawn(async move {
                let began = std::time::Instant::now();
                let (outcome, _, _) = super::turn_end(&tools.run_id, &mut hears).await;
                this.clients.remove_broadcast_sink(sink);
                let state = match outcome {
                    "completed" => "done",
                    "canceled" => "stopped",
                    _ => "failed",
                };
                let used = i64::try_from(began.elapsed().as_secs()).unwrap_or(i64::MAX);
                this.finish_agent_run(&tools.run_id, state, (used, 0)).await;
            });
            accepted
        });
        Ok(RemoteTurnStartResult::Dispatched {
            session,
            run_id,
            request_id,
            fut,
        })
    }

    async fn forget_project_run(self: &Arc<Self>, tools: &ProjectTools) {
        for told in &tools.meanwhile {
            let _ = self.wakes.requeue_batch(&told.ids);
        }
        self.finish_agent_run(&tools.run_id, "failed", (0, 0)).await;
    }
}
