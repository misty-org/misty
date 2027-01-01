//! Agents the owner starts in a project here from another computer, in Work.
//!
//! The other computer keeps the conversation. This one runs the agent, checks that the folder is
//! open to the owner's devices, and can say again what a run did after a connection was lost.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::engine::items::Attachment;
use crate::engine::output::{
    Disposition, EngineOutput, Failure, FailureClass, TerminalOutcome, TurnStatus, TurnTerminal,
};
use crate::engine::{ThreadId, TurnId};
use misty_core::protocol::HostEvent;
use serde_json::{json, Value};

use super::queued::{is_image, is_plain_id, write_file};
use super::{
    computer_name, lock, normalize_and_cap_approval_policy, pieces, random_id, str_arg,
    ActiveStream, DispatchOutcome, IncomingRequest, Ordering, RemoteControl, StreamKind,
};
use crate::host::projects::project_folders::Refusal;
use crate::host::remote::remote_control::remote_projects;
use crate::host::runs::journal::RunJournal;
use crate::host::threads::{Sent, OVER_SSH};

/// How often a run that is followed is looked at when nothing is heard of it.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
const MOST_FILES: usize = 10;
const MOST_FILE_BYTES: usize = 10 * 1024 * 1024;

/// A file that goes with a message. Its content came before the message, in one or more transfers.
#[derive(serde::Deserialize)]
pub(super) struct SentFile {
    name: String,
    mime: String,
    transfers: Vec<String>,
}

/// What another device may ask for over SSH, where nothing goes through Misty's server.
pub(super) fn is_run_op(op: &str, args: &Value) -> bool {
    match op {
        "remote.turn.start" => args["project"] == true,
        "project.subscribe" => args["run_id"].is_string(),
        "remote.turn.answer" | "turn.steer" | "turn.stop" | "providers.probe" | "project.part" => {
            true
        }
        _ => false,
    }
}

/// The parts of a session's output that belong to one run.
struct OneRun {
    run: String,
    items: HashSet<String>,
    open: bool,
    ended: bool,
}

impl OneRun {
    fn new(run: &str) -> Self {
        Self {
            run: run.to_owned(),
            items: HashSet::new(),
            open: false,
            ended: false,
        }
    }

    fn holds(&mut self, output: &EngineOutput) -> bool {
        match output {
            EngineOutput::ItemUpserted(item) => {
                let own = item.turn_id.as_str() == self.run;
                if own {
                    self.open = true;
                    self.items.insert(item.id.to_string());
                }
                own
            }
            EngineOutput::ItemDelta(delta) => self.items.contains(delta.item_id.as_str()),
            EngineOutput::TurnUpdated(turn) => {
                let own = turn.turn_id.as_str() == self.run;
                self.open = own && !matches!(turn.status, TurnStatus::Starting);
                own
            }
            EngineOutput::Terminal(end) => {
                let own = end.turn_id.as_str() == self.run;
                if own {
                    self.open = false;
                    self.ended = true;
                }
                own
            }
            _ => self.open,
        }
    }
}

struct Said {
    shown: Vec<Value>,
    last: u64,
    rest: OneRun,
}

fn shown(seq: u64, output: Value) -> Value {
    json!({ "event": "run", "seq": seq, "output": output })
}

/// What a run said after `since`. An item that changed many times is only said as it is now.
fn said_since(journal: &RunJournal, run: &str, since: u64) -> Said {
    let mut rest = OneRun::new(run);
    let mut last = since;
    let mut kept: Vec<(u64, Value)> = Vec::new();
    let mut at = std::collections::HashMap::new();
    for (seq, raw) in journal.outputs_since(0) {
        let Ok(output) = serde_json::from_str::<EngineOutput>(&raw) else {
            continue;
        };
        if !rest.holds(&output) {
            continue;
        }
        if seq <= since && !matches!(output, EngineOutput::Terminal(_)) {
            continue;
        }
        last = last.max(seq);
        let Ok(value) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if let EngineOutput::ItemUpserted(item) = &output {
            let id = item.id.to_string();
            if let Some(&first) = at.get(&id) {
                let (_, before): &mut (u64, Value) = &mut kept[first];
                *before = value;
                // The whole item holds what was added to it before.
                kept.iter_mut().skip(first + 1).for_each(|(_, output)| {
                    if output["type"] == "item_delta" && output["data"]["itemId"] == id.as_str() {
                        *output = Value::Null;
                    }
                });
                continue;
            }
            at.insert(id, kept.len());
        }
        kept.push((seq, value));
    }
    let shown = kept
        .into_iter()
        .filter(|(_, output)| !output.is_null())
        .map(|(seq, output)| shown(seq, output))
        .collect();
    Said { shown, last, rest }
}

/// The end of a run as its agent would have said it, for one that never got to say it.
fn end_of(run: &str, why: Option<String>) -> Value {
    let outcome = match why {
        None => TerminalOutcome::Cancelled,
        Some(why) => TerminalOutcome::Failed {
            failure: Failure::new(
                FailureClass::Unknown,
                if why.is_empty() {
                    "The agent stopped before it finished."
                } else {
                    &why
                },
            ),
        },
    };
    serde_json::to_value(EngineOutput::Terminal(TurnTerminal {
        thread_id: ThreadId::from(run),
        turn_id: TurnId::from(run),
        outcome,
        disposition: Disposition::Reusable,
        prompt_dropped: false,
    }))
    .unwrap_or_default()
}

/// Another computer that follows a run here.
struct Following {
    control: std::sync::Weak<RemoteControl>,
    stream: String,
    client: u64,
    run: String,
    root: PathBuf,
    frame: u64,
    /// The last output it was told.
    last: u64,
}

impl Following {
    async fn to_its_end(mut self) {
        // Until its turn comes there is no agent to listen to.
        let (journal, session) = loop {
            let Some(control) = self.control.upgrade() else {
                return;
            };
            if !lock(&control.streams).contains_key(&self.stream) {
                return;
            }
            let ticket = control.run_in_folder(&self.run, &self.root);
            let journal = control.journal_in(&self.run, &self.root);
            let over = ticket.as_ref().is_none_or(|ticket| ticket.end.is_some());
            if let Some(journal) = journal {
                let session = journal.meta().conversation.unwrap_or_default();
                if over || control.is_live(&session, &journal) {
                    break (journal, session);
                }
            } else if over {
                let end = ticket.and_then(|ticket| ticket.end).unwrap_or_default();
                self.end(end).await;
                return;
            }
            control.a_ticket_changes(LOOK_AGAIN).await;
        };
        let (queue, mut heard) = pieces::StreamQueue::new();
        let overflow = queue.overflow.clone();
        {
            let Some(control) = self.control.upgrade() else {
                return;
            };
            let hears = session.clone();
            control.clients.insert_broadcast_sink(
                self.client,
                Arc::new(move |event| match event {
                    HostEvent::EngineOutput {
                        session,
                        seq,
                        output,
                    } if session == hears => queue.push(json!([seq, output])),
                    HostEvent::EngineClosed { session } if session == hears => {
                        queue.push(Value::Null);
                    }
                    _ => {}
                }),
            );
            // It may have been closed just before the sink was there to be removed with it.
            if !lock(&control.streams).contains_key(&self.stream) {
                control.clients.remove_broadcast_sink(self.client);
                return;
            }
        }
        // Read after listening began, so its end is never missed.
        let (read, run, since) = (journal.clone(), self.run.clone(), self.last);
        let Ok(said) = tokio::task::spawn_blocking(move || said_since(&read, &run, since)).await
        else {
            return;
        };
        self.last = said.last;
        let mut rest = said.rest;
        for value in said.shown {
            if !self.send(&overflow, value).await {
                return;
            }
        }
        if rest.ended {
            return;
        }
        let mut was_over = false;
        loop {
            match tokio::time::timeout(LOOK_AGAIN, heard.recv()).await {
                Ok(Some((value, _room))) => {
                    let (Some(seq), Some(raw)) = (value[0].as_u64(), value[1].as_str()) else {
                        // The program closed. What that means for the run is in its ticket.
                        continue;
                    };
                    let Ok(output) = serde_json::from_str::<EngineOutput>(raw) else {
                        continue;
                    };
                    if seq <= self.last || !rest.holds(&output) {
                        continue;
                    }
                    self.last = seq;
                    let output = serde_json::from_str(raw).unwrap_or(Value::Null);
                    if !self.send(&overflow, shown(seq, output)).await {
                        return;
                    }
                    if rest.ended {
                        return;
                    }
                }
                Ok(None) => return,
                // It is quiet. A run that is over without having said so ends here.
                Err(_) => {
                    let Some(control) = self.control.upgrade() else {
                        return;
                    };
                    let end = match control.run_in_folder(&self.run, &self.root) {
                        Some(ticket) => ticket.end,
                        None if control.is_live(&session, &journal) => None,
                        None => Some(Some(String::new())),
                    };
                    drop(control);
                    match end {
                        Some(end) if was_over => {
                            self.end(end).await;
                            return;
                        }
                        end => was_over = end.is_some(),
                    }
                }
            }
        }
    }

    async fn end(&mut self, why: Option<String>) {
        let output = end_of(&self.run, why);
        let value = shown(self.last + 1, output);
        self.send(&std::sync::atomic::AtomicBool::new(false), value)
            .await;
    }

    async fn send(&mut self, overflow: &std::sync::atomic::AtomicBool, value: Value) -> bool {
        match self.control.upgrade() {
            Some(control) => {
                control
                    .send_value(&self.stream, &mut self.frame, overflow, value)
                    .await
            }
            None => false,
        }
    }
}

impl RemoteControl {
    /// Takes what `owner` sent ahead of a message.
    fn sent_files(&self, owner: &str, files: &[SentFile]) -> Result<Vec<Vec<u8>>, Refusal> {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        if files.len() > MOST_FILES {
            let why = format!("A message can have at most {MOST_FILES} files.");
            return Err(("too_large", why));
        }
        files
            .iter()
            .map(|file| {
                let mut text = String::new();
                for transfer in &file.transfers {
                    text.push_str(&self.project_bridge.whole(owner, transfer)?);
                    if text.len() > MOST_FILE_BYTES.div_ceil(3) * 4 {
                        return Err(("too_large", "A file can have at most 10 MB.".into()));
                    }
                }
                STANDARD
                    .decode(text)
                    .map_err(|_| ("invalid", "An attached file can\u{2019}t be read.".into()))
            })
            .collect()
    }

    /// Takes a message for a chat in a project folder that is open to the owner's devices. It is in the queue when this
    /// answers, and its agent starts when its turn comes.
    pub(super) fn start_project_turn(&self, request: &IncomingRequest) -> Result<Value, Refusal> {
        let args = &request.args;
        let owner = remote_projects::owner_of(request);
        let word = |name: &str| args[name].as_str().unwrap_or_default().trim().to_owned();
        let (thread, run) = (str_arg(args, "session")?.trim(), str_arg(args, "run_id")?);
        let shown = match args["prompt_transfer"].as_str() {
            Some(transfer) => self.project_bridge.whole(&owner, transfer)?,
            None => str_arg(args, "prompt")?.to_owned(),
        };
        let files: Vec<SentFile> = match args.get("files") {
            None => Vec::new(),
            Some(files) => serde_json::from_value(files.clone())
                .map_err(|_| ("invalid", "The files can\u{2019}t be read.".into()))?,
        };
        if !files.is_empty() && !is_plain_id(run) {
            return Err(("invalid", "Missing run_id.".into()));
        }
        let engine = word("provider").to_ascii_lowercase();
        let answer = |outcome: &str| {
            json!({
                "accepted": true, "session": thread, "run_id": run, "request_id": run, "outcome": outcome,
            })
        };
        let folder = self
            .project_bridge
            .folders
            .open(Path::new(str_arg(args, "location")?.trim()))?;
        // One at a time, so a message that is sent again while it is taken in finds the first one.
        let _one = lock(&self.project_starts);
        if self.has_message(run, thread, &shown)? {
            return Ok(answer("started"));
        }
        let mode = normalize_and_cap_approval_policy(
            args["approval_policy"].as_str(),
            self.host_max_approval_policy(),
        )
        .map_err(|why| ("invalid", why))?;
        self.check_agent(&engine, mode)?;

        let journal = self.runs.journal();
        self.queue
            .sweep_run_files(|run| journal.holding(run).is_some() || self.is_waiting(run));
        let contents = self.sent_files(&owner, &files)?;
        let (mut attachments, mut others) = (Vec::new(), Vec::new());
        let kept = self.queue.files_of(thread).join(run);
        let forget = |error: String| {
            if !files.is_empty() {
                let _ = std::fs::remove_dir_all(&kept);
            }
            ("failed", error)
        };
        for (index, (file, bytes)) in files.iter().zip(&contents).enumerate() {
            let named = (file.name.as_str(), file.mime.as_str());
            let path = self.queue.place_of(thread, run, index, named);
            write_file(&path, bytes).map_err(|error| forget(error.to_string()))?;
            let attachment = Attachment {
                name: file.name.clone(),
                mime: Some(file.mime.clone()),
                path: Some(path.to_string_lossy().into_owned()),
                data: None,
            };
            if is_image(&attachment) {
                attachments.push(attachment);
            } else {
                others.push(path);
            }
        }
        let waits = self
            .add_from_elsewhere(Sent {
                run_id: run.to_owned(),
                thread: thread.to_owned(),
                engine,
                folder,
                device: request.from_device_id.clone(),
                text: crate::engine::attached_files::with_attached_files(shown.clone(), &others),
                shown,
                attachments,
                mode,
                model: word("model"),
                effort: word("effort"),
                fresh: args["reset_session"] == true,
            })
            .map_err(|(code, why)| (code, forget(why).1))?;
        Ok(answer(if waits { "waiting" } else { "started" }))
    }

    /// Whether an agent is here, signed in, and may work in this mode for somebody who isn't at this computer.
    fn check_agent(
        &self,
        engine: &str,
        mode: crate::engine::modes::MistyMode,
    ) -> Result<(), Refusal> {
        use misty_core::protocol::AuthState;
        let kind = crate::engine::EngineKind::from_id(engine)
            .ok_or_else(|| ("invalid", format!("Unsupported provider `{engine}`.")))?;
        let here = computer_name();
        if let Some(status) = self.providers.one(&here, engine) {
            let hint = |or: &str| {
                let or = format!("{or} on {here}.");
                status.setup_hint.clone().unwrap_or(or)
            };
            if !status.installed {
                return Err((
                    "provider_not_installed",
                    hint(&format!("Install {}", kind.display_name())),
                ));
            }
            if matches!(status.auth_state, AuthState::SignedOut | AuthState::Expired) {
                return Err((
                    "provider_signed_out",
                    hint(&format!("Sign in to {}", kind.display_name())),
                ));
            }
        }
        match kind.does_unasked() {
            Some(does) if mode != crate::engine::modes::MistyMode::FullAccess => Err((
                "invalid",
                format!(
                    "{} {does} without asking, so it can start from another device only with Full access.",
                    kind.display_name()
                ),
            )),
            _ => Ok(()),
        }
    }

    /// The folder with what came with a chat's messages, once there is one.
    pub(crate) fn files_sent_to(&self, thread: &str) -> Option<PathBuf> {
        Some(self.queue.files_of(thread)).filter(|files| files.is_dir())
    }

    /// One run from what it said after `since` to its end. A run that waits for its turn has nothing to say yet.
    pub(super) fn run_stream(
        self: &Arc<Self>,
        root: &str,
        run: &str,
        since: u64,
    ) -> Result<DispatchOutcome, Refusal> {
        let root = self.project_bridge.folders.open(Path::new(root))?;
        if self.run_in_folder(run, &root).is_none() && self.journal_in(run, &root).is_none() {
            return Ok(DispatchOutcome::Now(json!({ "state": "unknown" })));
        }
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        lock(&self.streams).insert(
            stream_id.clone(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::Run,
            },
        );
        let following = Following {
            control: Arc::downgrade(self),
            stream: stream_id.clone(),
            client: virtual_client,
            run: run.to_owned(),
            root,
            frame: 1,
            last: since,
        };
        let runtime = self.runtime.clone();
        Ok(DispatchOutcome::Stream {
            result: json!({ "state": "found" }),
            stream_id,
            flush: Box::new(move || {
                runtime.spawn(following.to_its_end());
            }),
        })
    }

    /// Whether the program that did a run is open.
    fn is_live(&self, session: &str, journal: &RunJournal) -> bool {
        self.engines
            .session_info(session)
            .is_some_and(|info| info.run_id == journal.meta().run_id)
    }

    fn journal_in(&self, run: &str, root: &Path) -> Option<Arc<RunJournal>> {
        self.runs
            .journal()
            .holding(run)
            .filter(|journal| journal.meta().folder.as_deref() == Some(root))
    }

    /// Takes one frame from a computer that reached this one over SSH.
    pub(crate) fn handle_bridge_frame(
        self: &Arc<Self>,
        client: u64,
        frame: &str,
    ) -> Result<(), Refusal> {
        let invalid = || ("invalid", "That isn\u{2019}t a request.".to_owned());
        let frame: Value = serde_json::from_str(frame).map_err(|_| invalid())?;
        if frame["type"] == "host.stream_close" {
            let stream = frame["stream_id"].as_str().unwrap_or_default();
            let own = lock(&self.bridge_routes).get(stream) == Some(&client);
            if own {
                lock(&self.bridge_routes).remove(stream);
                self.close_stream(stream);
            }
            return Ok(());
        }
        let mut request: IncomingRequest = serde_json::from_value(frame).map_err(|_| invalid())?;
        if request.request_id.is_empty() || request.request_id.len() > 128 {
            return Err(invalid());
        }
        // Whoever signs in over SSH is the owner of this account here, so there is no other proof.
        request.from_device_id = OVER_SSH.to_owned();
        request.from_jkt = client.to_string();
        lock(&self.bridge_routes).insert(request.request_id.clone(), client);
        if !self.settings.kept().remote_control {
            self.reply_error(
                &request.request_id,
                "remote_control_off",
                "Remote control is off on this device.",
            );
        } else if is_run_op(&request.op, &request.args) {
            self.run_request(&request);
        } else {
            let why = format!("Operation {} is not supported.", request.op);
            self.reply_error(&request.request_id, "unsupported", &why);
        }
        Ok(())
    }

    /// Ends what a computer followed here when its SSH connection ends. Its runs go on.
    pub(crate) fn bridge_gone(&self, client: u64) {
        let gone: Vec<String> = {
            let mut routes = lock(&self.bridge_routes);
            let gone = routes.iter().filter(|(_, to)| **to == client);
            let gone = gone.map(|(id, _)| id.clone()).collect();
            routes.retain(|_, to| *to != client);
            gone
        };
        for id in gone {
            self.close_stream(&id);
        }
    }

    pub(super) fn over_bridge(&self, id: &str) -> bool {
        lock(&self.bridge_routes).contains_key(id)
    }

    /// Sends a frame back the way its request or stream came. `then` names a stream that goes the same way,
    /// and `last` says that nothing follows for this ID.
    pub(super) fn send_back(&self, id: &str, then: Option<&str>, last: bool, frame: &Value) {
        let client = {
            let mut routes = lock(&self.bridge_routes);
            let client = if last {
                routes.remove(id)
            } else {
                routes.get(id).copied()
            };
            if let (Some(client), Some(stream)) = (client, then) {
                routes.insert(stream.to_owned(), client);
            }
            client
        };
        let frame = frame.to_string();
        match client {
            Some(client) => self
                .clients
                .send_always(client, HostEvent::DeviceFrame { frame }),
            None => {
                self.realtime.send_raw(frame);
            }
        }
    }
}

#[cfg(all(test, unix))]
#[path = "project_runs_tests.rs"]
mod tests;
