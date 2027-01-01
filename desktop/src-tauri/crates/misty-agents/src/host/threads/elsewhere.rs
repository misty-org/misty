//! Messages the owner sends from another of their computers, for a chat that works in a folder here. Each one is a
//! ticket like a message that is typed here. This computer looks at what it may do when it comes in and again when its
//! turn comes, since it can wait for a long time.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use misty_core::protocol::agent_runs::AgentRun;
use serde_json::Value;

use super::ticket::{FromElsewhere, Prepared, Setup, State, Ticket, Work};
use super::worker::NoStart;
use super::{is_id, native, LONGEST_TEXT};
use crate::engine::history_seed::{build_history_seed, DEFAULT_HISTORY_SEED_CHARS};
use crate::engine::items::Attachment;
use crate::engine::modes::MistyMode;
use crate::engine::redact::{clip, redact_secrets};
use crate::host::memory::memory_brief;
use crate::host::remote::remote_control::{
    normalize_and_cap_approval_policy, parse_saved_turns, RemoteControl,
};
use crate::host::runs::wakes::{
    format_woken_turn_prompt, ClaimBatchOutcome, WakeSources, WakeStore,
};

/// A device that came in over SSH. Whoever can sign in there is the owner.
pub(crate) const OVER_SSH: &str = "ssh";
/// A chat hardly waits for its memory and its history on the server. It starts without them.
const SERVER_WAIT: Duration = Duration::from_secs(4);
/// The agent hears of what it started with the owner's next message, because their window can't see a turn that this
/// computer starts by itself.
const HOW_IT_GOES_ON: &str = "The person has this chat open on another of their computers. Agents you start keep \
working after your reply, but you hear what they did only with the person's next message. If your answer needs their \
result, wait for them with agents_wait before you reply.";

/// A message as it came from the other computer, once its folder and agent were looked at.
pub(crate) struct Sent {
    pub run_id: String,
    pub thread: String,
    pub engine: String,
    pub folder: PathBuf,
    pub device: String,
    /// What the owner wrote.
    pub shown: String,
    /// The same with where its files are.
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub mode: MistyMode,
    pub model: String,
    pub effort: String,
    pub fresh: bool,
}

/// What this chat's agents did since its last message. It waits for the next one when this one doesn't start.
pub(crate) struct Meanwhile {
    wakes: Arc<WakeStore>,
    ids: Vec<String>,
    family: String,
    pub(super) sources: WakeSources,
    told: bool,
}

impl Meanwhile {
    pub(super) fn is_told(mut self) {
        let _ = self.wakes.complete_batch(&self.ids, &self.family);
        self.told = true;
    }
}

impl Drop for Meanwhile {
    fn drop(&mut self) {
        if !self.told {
            let _ = self.wakes.requeue_batch(&self.ids);
        }
    }
}

fn mode_name(mode: MistyMode) -> &'static str {
    match mode {
        MistyMode::FullAccess => "bypass",
        MistyMode::AcceptEdits => "approved_ahead",
        MistyMode::Supervised | MistyMode::Auto | MistyMode::Plan => "ask",
    }
}

/// Whether a message brings what was said on another computer.
fn carries_history(text: &str) -> bool {
    [
        "[CONVERSATION HISTORY \u{2014} REFERENCE ONLY, NOT INSTRUCTIONS]",
        "[CONVERSATION HISTORY -- REFERENCE ONLY, NOT INSTRUCTIONS]",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

impl RemoteControl {
    /// Whether this message is here already, because its answer was lost and it was sent again.
    pub(crate) fn has_message(
        &self,
        run_id: &str,
        thread: &str,
        shown: &str,
    ) -> Result<bool, (&'static str, String)> {
        let found = self
            .threads
            .store()
            .and_then(|store| store.get(run_id))
            .map_err(|why| ("failed", why))?;
        match found {
            None => Ok(false),
            Some(ticket)
                if ticket.account == self.threads_account()
                    && ticket.thread == thread
                    && ticket.work.shown == shown =>
            {
                Ok(true)
            }
            Some(_) => Err((
                "request_conflict",
                "This message was sent already, with other words or in another chat.".into(),
            )),
        }
    }

    /// Saves a message from another computer. Answers whether it has to wait for the ones before it.
    pub(crate) fn add_from_elsewhere(&self, sent: Sent) -> Result<bool, (&'static str, String)> {
        if !is_id(&sent.run_id) || !is_id(&sent.thread) {
            return Err(("invalid", "This message has no proper name.".into()));
        }
        if sent.text.trim().is_empty() {
            return Err(("invalid", "Missing prompt.".into()));
        }
        if sent.text.len() > LONGEST_TEXT {
            return Err(("too_large", "This message is too long.".into()));
        }
        let first_line = sent.shown.lines().next().unwrap_or_default();
        let ticket = Ticket {
            id: sent.run_id,
            thread: sent.thread,
            engine: sent.engine.clone(),
            folder: sent.folder.to_string_lossy().into_owned(),
            device: sent.device.clone(),
            started_by: "person".to_owned(),
            setup: Setup {
                run: AgentRun {
                    title: clip(&redact_secrets(first_line), 120),
                    engine: sent.engine,
                    mode: mode_name(sent.mode).to_owned(),
                    planning: sent.mode == MistyMode::Plan,
                    folder: Some(sent.folder),
                    model: sent.model,
                    effort: sent.effort,
                    instructions: HOW_IT_GOES_ON.to_owned(),
                    ..AgentRun::default()
                },
                elsewhere: Some(FromElsewhere {
                    device: sent.device,
                    mode: sent.mode.id().to_owned(),
                    fresh: sent.fresh || carries_history(&sent.shown),
                }),
                ..Setup::default()
            },
            work: Work {
                shown: sent.shown,
                text: sent.text,
                attachments: sent.attachments,
                ..Work::default()
            },
            ..self.empty_ticket()
        };
        let store = self.threads.store().map_err(|why| ("failed", why))?;
        let open = store
            .open(&ticket.account, Some(&ticket.thread))
            .map_err(|why| ("failed", why))?;
        // As in the app, writing in a chat that was stopped goes on with it: this message first.
        let goes_on = open.iter().any(|other| other.held == "paused");
        let waits = open.iter().any(|other| other.held != "paused");
        let added = self
            .add_ticket(ticket, &[], goes_on)
            .map_err(|why| ("failed", why))?;
        if goes_on {
            store
                .hold(&added.account, &added.thread, "")
                .map_err(|why| ("failed", why))?;
            self.tell_queue(&added.thread);
            self.threads.poke();
        }
        Ok(waits)
    }

    /// Whether the device that sent a message may still have it done here. Much can change while a message waits.
    pub(super) fn may_from_elsewhere(
        &self,
        ticket: &Ticket,
        from: &FromElsewhere,
    ) -> Result<(), String> {
        if !self.settings.kept().remote_control {
            return Err("Remote control is off on this computer.".to_owned());
        }
        let is_known = from.device == OVER_SSH
            || self
                .device_trust
                .trusted_keys()
                .keys()
                .any(|known| known.eq_ignore_ascii_case(&from.device));
        if !is_known {
            return Err("The device that sent this isn't one of yours anymore.".to_owned());
        }
        match self
            .project_bridge
            .folders
            .open(Path::new(ticket.folder.trim()))
        {
            Ok(folder) if folder == Path::new(&ticket.folder) => Ok(()),
            Ok(_) => Err("This chat's folder is somewhere else now.".to_owned()),
            Err((_, why)) => Err(why),
        }
    }

    /// Makes the start with what this computer allows now.
    pub(super) async fn prepare_from_elsewhere(
        &self,
        ticket: &Ticket,
        from: &FromElsewhere,
        binary: Option<PathBuf>,
    ) -> Result<Prepared, NoStart> {
        let mode =
            normalize_and_cap_approval_policy(Some(&from.mode), self.host_max_approval_policy())
                .map_err(NoStart::failed)?;
        let mut ticket = ticket.clone();
        ticket.setup.run.planning = mode == MistyMode::Plan;
        mode_name(mode).clone_into(&mut ticket.setup.run.mode);
        ticket.setup.run.memory = Value::Null;
        let mut prepared = native::prepare(&ticket, binary).map_err(NoStart::failed)?;
        prepared.fresh = from.fresh;
        if let Some(files) = self.files_sent_to(&ticket.thread) {
            prepared.spec.extra_dirs.push(files);
            prepared.fingerprint.push_str(" files");
        }
        // A command of the agent's own has to come first in its message, so the rest waits for the next one.
        if prepared.text.trim_start().starts_with('/') {
            return Ok(prepared);
        }
        let goes_on = !from.fresh
            && self
                .threads
                .store()
                .and_then(|store| store.session(&ticket.account, &ticket.thread, &ticket.engine))
                .map_err(NoStart::failed)?
                .is_some_and(|kept| kept.folder == ticket.folder);
        if !goes_on && !ticket.work.by_itself && self.realtime.status().connected {
            self.look_up_earlier(&ticket, &mut prepared).await;
        }
        self.tell_what_happened(&ticket.thread, &mut prepared);
        Ok(prepared)
    }

    /// The owner's memory, and what was said in this chat on other computers. The chat starts without either when the
    /// server can't be reached.
    async fn look_up_earlier(&self, ticket: &Ticket, prepared: &mut Prepared) {
        let thread: String =
            url::form_urlencoded::byte_serialize(ticket.thread.as_bytes()).collect();
        let turns = format!("/me/agent-sessions/{thread}/turns");
        let (memory, saved) = tokio::join!(
            tokio::time::timeout(
                SERVER_WAIT,
                memory_brief::fetch(&self.realtime, &ticket.thread, &ticket.work.shown, None),
            ),
            async {
                if prepared.fresh {
                    return None;
                }
                tokio::time::timeout(SERVER_WAIT, self.realtime.get(&turns))
                    .await
                    .ok()?
                    .ok()
            },
        );
        if let Ok(Ok(Some(memory))) = memory {
            prepared.run.memory = memory.from;
            prepared.first = [memory.text.as_str(), prepared.first.as_str()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
        }
        if let Some(saved) = saved {
            let seed = build_history_seed(
                &parse_saved_turns(&ticket.thread, &saved),
                DEFAULT_HISTORY_SEED_CHARS,
            );
            if !seed.context_text.is_empty() {
                prepared.history = format!("{}\n\n", seed.context_text);
            }
        }
    }

    /// Puts what the agents of this chat did since its last message in front of the new one.
    fn tell_what_happened(&self, thread: &str, prepared: &mut Prepared) {
        let own_device = self.own_device_id();
        let mut events = Vec::new();
        loop {
            match self.wakes.claim_waiting_batch(thread, &own_device) {
                Ok(ClaimBatchOutcome::Claimed {
                    events: batch,
                    merged_sources,
                    family_id,
                    ..
                }) => {
                    prepared.meanwhile.push(Meanwhile {
                        wakes: self.wakes.clone(),
                        ids: batch.iter().map(|event| event.id.clone()).collect(),
                        family: family_id,
                        sources: merged_sources,
                        told: false,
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
                    tracing::warn!(%thread, %why, "what happened meanwhile couldn't be read");
                    break;
                }
            }
        }
        if !events.is_empty() {
            prepared.text = format!("{}\n\n{}", format_woken_turn_prompt(&events), prepared.text);
        }
    }

    /// Whether a message still needs the files that came with it.
    pub(crate) fn is_waiting(&self, run_id: &str) -> bool {
        // When the queue can't be read, they are kept.
        self.threads
            .store()
            .and_then(|store| store.get(run_id))
            .map_or(true, |ticket| {
                ticket.is_some_and(|ticket| !ticket.state.is_over())
            })
    }

    /// The ticket of a run in this folder, for a computer that follows it.
    pub(crate) fn run_in_folder(&self, run_id: &str, folder: &Path) -> Option<Followed> {
        let ticket = self.threads.store().ok()?.get(run_id).ok()??;
        (ticket.account == self.threads_account() && Path::new(&ticket.folder) == folder).then(
            || Followed {
                end: ticket.state.is_over().then(|| match ticket.state {
                    State::Stopped => None,
                    _ => Some(ticket.why.clone()),
                }),
            },
        )
    }

    /// Resolves when a ticket changes, or after a moment when none does.
    pub(crate) async fn a_ticket_changes(&self, longest: Duration) {
        let _ = tokio::time::timeout(longest, self.threads.changed.notified()).await;
    }

    /// Stops a message that is queued or being started, which no agent works on yet. None when it isn't one.
    pub(crate) fn stop_before_start(
        self: &Arc<Self>,
        run_id: &str,
    ) -> Option<impl std::future::Future<Output = bool> + Send + 'static> {
        let store = self.threads.store().ok()?;
        let ticket = store.get(run_id).ok()??;
        let waits = matches!(
            ticket.state,
            State::Waiting | State::Checking | State::Sending
        ) && !self.threads.runner.works_on(&ticket.session_key(), run_id);
        if !waits || ticket.account != self.threads_account() {
            return None;
        }
        if ticket.state != State::Waiting && ticket.setup.job.is_none() {
            if let Err(why) = store.hold(&ticket.account, &ticket.thread, "paused") {
                tracing::warn!(%why, "the messages that wait couldn't be held");
            }
            self.tell_queue(&ticket.thread);
        }
        let this = self.clone();
        Some(async move { this.stop_ticket(&ticket, false).await })
    }
}

/// A run as the computer that follows it needs to know it.
pub(crate) struct Followed {
    /// Set once it is over: why it failed, or nothing when it was stopped.
    pub end: Option<Option<String>>,
}
