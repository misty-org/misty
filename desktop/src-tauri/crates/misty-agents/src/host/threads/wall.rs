//! The permission wall, as a worker meets it. The Space's rules are on the server, which looks at the run first, then at
//! the person and then at the agent (`begin_run`). What concerns only this computer is looked at here: spending limits,
//! and work that was stopped.
//!
//! When the server can't be reached, private work goes on with what it may do on this computer, and nothing of a Space.

use std::sync::Arc;

use misty_core::protocol::agent_runs::AgentRun;

use super::ticket::Ticket;
use super::worker::NoStart;
use crate::host::remote::remote_control::RemoteControl;
use crate::host::runs::agent_runs::{Handed, TrackedRun};

const LOOK_AGAIN_MS: i64 = 60_000;

/// The limits a person set for the thread, and stops.
pub(crate) fn on_this_computer(control: &RemoteControl, ticket: &Ticket) -> Result<(), NoStart> {
    let families = [
        &ticket.work.own_family,
        &ticket.work.continues,
        &ticket.parent,
    ];
    if families
        .into_iter()
        .any(|family| !family.is_empty() && control.wakes.is_family_stopped(family))
    {
        return Err(NoStart::stopped());
    }
    if control.device_trust.is_removed(&ticket.device) {
        return Err(NoStart::failed(
            "The computer that sent this isn't one of yours anymore.",
        ));
    }
    control.may_start_for_bot(ticket).map_err(NoStart::failed)?;
    if let Some(from) = &ticket.setup.elsewhere {
        control
            .may_from_elsewhere(ticket, from)
            .map_err(NoStart::failed)?;
    }
    crate::host::build::chats::may_take_turn(control, &ticket.thread)
        .and_then(|()| {
            control
                .build
                .swarms
                .may_take_turn(&ticket.thread, ticket.work.by_itself)
        })
        .map_err(|why| {
            if ticket.work.by_itself {
                NoStart::later(why, LOOK_AGAIN_MS)
            } else {
                NoStart::failed(why)
            }
        })
}

/// Asks whether the run may happen, and gets the pass its tools use. Unclear means no.
pub(crate) async fn ask(
    control: &Arc<RemoteControl>,
    ticket: &Ticket,
    run: &AgentRun,
) -> Result<TrackedRun, NoStart> {
    // A Bot answers in one turn, and nothing of it goes on afterwards.
    if ticket.setup.question.is_some() {
        return Err(NoStart::stopped());
    }
    let mut run = run.clone();
    run.run_id.clone_from(&ticket.id);
    run.account.clone_from(&ticket.account);
    run.session_id = ticket.conversation();
    run.engine.clone_from(&ticket.engine);
    run.parent_run_id.clone_from(&ticket.parent);
    if run.title.trim().is_empty() {
        run.title = ticket.work.shown.chars().take(120).collect();
    }
    let handed = ticket.work.by_itself.then(|| Handed {
        sources: ticket.work.sources.clone(),
        continues_run_id: ticket.work.continues.clone(),
        own_family: ticket.work.own_family.clone(),
    });
    let run = control
        .start_chat_run(
            &run,
            &ticket.account,
            ticket.begun_by(),
            handed,
            ticket.setup.started_for.as_ref(),
            ticket.setup.shared.is_some() || ticket.work.sources.others,
        )
        .await
        .map_err(|(code, why)| match code {
            "stopped" => NoStart::stopped(),
            "busy" => NoStart::later(why, 3_000),
            _ => NoStart::failed(why),
        })?;
    // Whoever wrote it may be done by now, but what they had read is in their words.
    control
        .mcp_server
        .carry_sources(&run.mcp_token, &ticket.work.sources);
    Ok(run)
}
