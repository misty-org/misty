//! Agents the owner starts in a project here from another computer, in Work.
//!
//! The other computer keeps the conversation. This one runs the agent, checks that the folder is
//! open to the owner's devices, and can say again what a run did after a connection was lost.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::engine::items::Attachment;
use crate::engine::output::{EngineOutput, TurnStatus};
use misty_core::protocol::HostEvent;
use serde_json::{json, Value};

use super::queued::{is_image, is_plain_id, write_file};
use super::{
    lock, normalize_and_cap_approval_policy, pieces, random_id, ActiveStream, DispatchOutcome,
    IncomingRequest, Ordering, RemoteControl, RemoteTurnStartParams, RemoteTurnStartResult,
    StreamKind,
};
use crate::host::projects::project_folders::Refusal;
use crate::host::runs::journal::RunJournal;

/// What a conversation's agent was started with. Another choice needs a new process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Started {
    folder: PathBuf,
    provider: String,
    model: Option<String>,
    effort: Option<String>,
    mode: &'static str,
    /// Whether it may read the folder with files that came with messages.
    files: bool,
}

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
}

impl OneRun {
    fn new(run: &str) -> Self {
        Self {
            run: run.to_owned(),
            items: HashSet::new(),
            open: false,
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
    ended: bool,
    rest: OneRun,
}

fn shown(seq: u64, output: Value) -> Value {
    json!({ "event": "run", "seq": seq, "output": output })
}

fn over(state: &str) -> Value {
    json!({ "event": "run.over", "state": state })
}

/// What a run said after `since`. An item that changed many times is only said as it is now.
fn said_since(journal: &RunJournal, run: &str, since: u64) -> Said {
    let mut rest = OneRun::new(run);
    let (mut last, mut ended) = (since, false);
    let mut kept: Vec<(u64, Value)> = Vec::new();
    let mut at = std::collections::HashMap::new();
    for (seq, raw) in journal.outputs_since(0) {
        let Ok(output) = serde_json::from_str::<EngineOutput>(&raw) else {
            continue;
        };
        if !rest.holds(&output) {
            continue;
        }
        let end = matches!(output, EngineOutput::Terminal(_));
        ended |= end;
        if seq <= since && !end {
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
    Said {
        shown,
        last,
        ended,
        rest,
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

    /// Starts a turn in a project folder that is open to the owner's devices.
    pub(super) async fn start_project_turn(
        self: &Arc<Self>,
        mut params: RemoteTurnStartParams,
        owner: &str,
        files: Vec<SentFile>,
    ) -> Result<RemoteTurnStartResult, Refusal> {
        let folder = params.location.as_deref().unwrap_or_default().trim();
        if folder.is_empty() {
            return Err(("invalid", "Missing location.".into()));
        }
        let folder = self.project_bridge.folders.open(Path::new(folder))?;
        let mode = normalize_and_cap_approval_policy(
            params.approval_policy.as_deref(),
            self.host_max_approval_policy(),
        )
        .map_err(|why| ("invalid", why))?;
        let session = params.session.trim().to_owned();
        let run = params.run_id.trim().to_owned();
        if !files.is_empty() && !is_plain_id(&run) {
            return Err(("invalid", "Missing run_id.".into()));
        }
        let mut paths = Vec::with_capacity(files.len());
        for (index, file) in files.iter().enumerate() {
            let named = (file.name.as_str(), file.mime.as_str());
            let path = self.queue.place_of(&session, &run, index, named);
            let attachment = Attachment {
                name: file.name.clone(),
                mime: Some(file.mime.clone()),
                path: Some(path.to_string_lossy().into_owned()),
                data: None,
            };
            if is_image(&attachment) {
                params.attachments.push(attachment);
            } else {
                params.files.push(path.clone());
            }
            paths.push(path);
        }
        params.prompt =
            crate::engine::attached_files::with_attached_files(params.prompt, &params.files);
        let mut wanted = Started {
            folder: folder.clone(),
            provider: params.provider.trim().to_ascii_lowercase(),
            model: params.model.clone(),
            effort: params.effort.clone(),
            mode: mode.id(),
            files: false,
        };
        params.project = true;
        params.location = Some(folder.to_string_lossy().into_owned());
        // One at a time, so a message that is sent again while it starts finds the first one.
        let _starting = self.project_starts.lock().await;
        let first = !lock(&self.request_ledger).contains_key(params.request_id.trim());
        let kept_files = self.queue.files_of(&session);
        if first {
            let journal = self.runs.journal();
            self.queue
                .sweep_run_files(|run| journal.holding(run).is_some());
            let contents = self.sent_files(owner, &files)?;
            wanted.files = !files.is_empty() || kept_files.is_dir();
            let reset_session = params.reset_session
                || Self::prompt_has_carried_history(
                    &params.prompt,
                    params.prompt_prefix.as_deref(),
                );
            if let Some(open) = self.engines.session_info(&session) {
                let before = lock(&self.project_sessions).get(&session).cloned();
                let Some(before) = before.filter(|before| {
                    before.folder == wanted.folder && before.provider == wanted.provider
                }) else {
                    return Err((
                        "in_use",
                        "That conversation is already open somewhere else on that computer.".into(),
                    ));
                };
                if open.open_turn.is_some() {
                    return Err((
                        "busy",
                        "The agent is still working on the last message.".into(),
                    ));
                }
                if before != wanted || reset_session {
                    let _ = self.engines.close(&session).await;
                    lock(&self.project_sessions).remove(&session);
                }
            }
            for (path, bytes) in paths.iter().zip(&contents) {
                write_file(path, bytes).map_err(|error| ("failed", error.to_string()))?;
            }
        }
        // M12: When starting a non-Bot project/chat turn without a local engine session,
        // seed recent server turns via `crate::engine::history_seed::build_history_seed`.
        let memory = self.seed_chat_history_if_needed(&mut params).await;
        let tools = if first {
            self.project_tools(&mut params, &folder, mode, memory).await
        } else {
            None
        };
        let mcp = tools.as_ref().map(|tools| tools.mcp.clone());
        let started = self.start_remote_turn_with_opts(params, None, mcp);
        let started = match tools {
            Some(tools) => self.follow_project_run(tools, started).await,
            None => started,
        };
        if first && started.is_err() && !files.is_empty() {
            let _ = std::fs::remove_dir_all(kept_files.join(&run));
        }
        if matches!(started, Ok(RemoteTurnStartResult::Dispatched { .. })) {
            // Nobody else owns it, so it closes when it has nothing to do for a while.
            self.engines.leave(&session);
            lock(&self.project_sessions).insert(session, wanted);
        }
        started
    }

    /// The agent's own conversation, so it still knows what was said after it closed.
    pub(super) fn earlier_session(
        &self,
        session: &str,
        engine: &str,
        folder: &Path,
    ) -> Option<crate::engine::adapter::NativeSession> {
        let session_id = self
            .runs
            .journal()
            .last_of(session, engine, folder)?
            .session_id?;
        Some(crate::engine::adapter::NativeSession {
            session_id,
            last_turn: None,
            last_message: None,
            fork: false,
        })
    }

    /// One run from what it said after `since` to its end.
    pub(super) fn run_stream(
        self: &Arc<Self>,
        root: &str,
        run: &str,
        since: u64,
    ) -> Result<DispatchOutcome, Refusal> {
        let root = self.project_bridge.folders.open(Path::new(root))?;
        let journal = self.runs.journal().holding(run);
        let Some(journal) =
            journal.filter(|journal| journal.meta().folder.as_deref() == Some(root.as_path()))
        else {
            return Ok(DispatchOutcome::Now(json!({ "state": "unknown" })));
        };
        let meta = journal.meta();
        let session = meta.conversation.clone().unwrap_or_default();
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let (queue, mut heard) = pieces::StreamQueue::new();
        let overflow = queue.overflow.clone();
        let hears = session.clone();
        self.clients.insert_broadcast_sink(
            virtual_client,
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
        lock(&self.streams).insert(
            stream_id.clone(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::Run,
            },
        );
        // Asked after listening began, so its end is never missed.
        let live = self
            .engines
            .session_info(&session)
            .is_some_and(|info| info.run_id == meta.run_id);
        let control = Arc::downgrade(self);
        let (runtime, sid, run) = (self.runtime.clone(), stream_id.clone(), run.to_owned());
        Ok(DispatchOutcome::Stream {
            result: json!({ "state": "found" }),
            stream_id,
            flush: Box::new(move || {
                runtime.spawn(async move {
                    let read =
                        tokio::task::spawn_blocking(move || said_since(&journal, &run, since));
                    let Ok(Said {
                        mut shown,
                        last,
                        ended,
                        mut rest,
                    }) = read.await
                    else {
                        return;
                    };
                    if !ended && !live {
                        shown.push(over("interrupted"));
                    }
                    let mut frame = 1;
                    let mut send = async |value: Value| match control.upgrade() {
                        Some(host) => host.send_value(&sid, &mut frame, &overflow, value).await,
                        None => false,
                    };
                    for value in shown {
                        if !send(value).await {
                            return;
                        }
                    }
                    if ended || !live {
                        return;
                    }
                    while let Some((value, _room)) = heard.recv().await {
                        let (Some(seq), Some(raw)) = (value[0].as_u64(), value[1].as_str()) else {
                            let _ = send(over("interrupted")).await;
                            return;
                        };
                        let Ok(output) = serde_json::from_str::<EngineOutput>(raw) else {
                            continue;
                        };
                        if seq <= last || !rest.holds(&output) {
                            continue;
                        }
                        let output = serde_json::from_str(raw).unwrap_or(Value::Null);
                        if !send(self::shown(seq, output)).await {
                            return;
                        }
                    }
                });
            }),
        })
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
        request.from_device_id = "ssh".to_owned();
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
