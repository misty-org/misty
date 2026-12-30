//! Async turn dispatch and host/terminal streaming setup extracted from `remote_control_dispatch.rs`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use misty_core::protocol::{HostEvent, Reply};
use serde_json::{json, Value};

use super::{
    computer_name, extract_outcome, lock, paired_terminal, pieces, project_runs, random_id,
    remote_projects, str_arg, terminal_payload, ActiveStream, BufferedStreamState, DispatchOutcome,
    IncomingRequest, RemoteControl, RemoteTurnStartParams, RemoteTurnStartResult, StreamKind,
    REMOTE_ENGINE_CLIENT,
};
use crate::host::runs::engines::Meant;

impl RemoteControl {
    pub(super) fn dispatch_remote_turn_start(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, (&'static str, String)> {
        let args = &request.args;
        let provider = str_arg(args, "provider")?.to_owned();
        let session = str_arg(args, "session")?.to_owned();
        let prompt = match args.get("prompt_transfer").and_then(Value::as_str) {
            Some(transfer) => self
                .project_bridge
                .whole(&remote_projects::owner_of(request), transfer)?,
            None => str_arg(args, "prompt")?.to_owned(),
        };
        let run_id = args
            .get("run_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let ledger_request_id = args
            .get("request_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                args.get("client_message_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or(&request.request_id)
            .to_owned();
        let client_message_id = args
            .get("client_message_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| ledger_request_id.clone());
        let carried_history = args
            .get("carried_history")
            .or_else(|| args.get("carriedHistory"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("{s}\n\n"));
        let reset_session = args
            .get("reset_session")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || args
                .get("resetSession")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            || args.get("fresh").and_then(Value::as_bool).unwrap_or(false)
            || carried_history.is_some();
        let params = RemoteTurnStartParams {
            session,
            run_id,
            request_id: ledger_request_id,
            client_message_id,
            provider,
            model: args.get("model").and_then(Value::as_str).map(str::to_owned),
            effort: args
                .get("effort")
                .and_then(Value::as_str)
                .map(str::to_owned),
            location: args
                .get("location")
                .and_then(Value::as_str)
                .map(str::to_owned),
            instructions: args
                .get("instructions")
                .and_then(Value::as_str)
                .map(str::to_owned),
            approval_policy: args
                .get("approval_policy")
                .or_else(|| args.get("mode"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            prompt,
            prompt_prefix: carried_history,
            reset_session,
            attachments: Vec::new(),
            files: Vec::new(),
            sender: self.owner_actor_id(&request.from_device_id),
            owner_client: REMOTE_ENGINE_CLIENT,
            host_label: computer_name(),
            project: args["project"] == true,
            approved_here: false,
            verified_card: None,
            bot_id: args
                .get("bot_id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            origin_kind: "user".to_owned(),
        };
        let files: Vec<project_runs::SentFile> = match args.get("files") {
            None => Vec::new(),
            Some(_) if !params.project => {
                return Err(("unsupported", "Files can\u{2019}t be sent here.".into()));
            }
            Some(files) => serde_json::from_value(files.clone())
                .map_err(|_| ("invalid", "The files can\u{2019}t be read.".into()))?,
        };
        let owner = remote_projects::owner_of(request);
        let this = self.clone();
        let envelope_request_id = request.request_id.clone();
        let from_device_id = request.from_device_id.clone();
        let op = request.op.clone();
        let subject = subject.to_owned();
        self.runtime.spawn(async move {
            let audit = |result: &str, code: &str| {
                this.record_audit(&from_device_id, &op, &subject, result, code);
            };
            let answered = |session: String, run_id: String, request_id: String, outcome: Value| {
                audit("allowed", "");
                this.reply_ok(
                    &envelope_request_id,
                    json!({
                        "accepted": true,
                        "session": session,
                        "run_id": run_id,
                        "request_id": request_id,
                        "outcome": outcome,
                    }),
                );
            };
            let project = params.project;
            let started = if project {
                this.start_project_turn(params, &owner, files).await
            } else {
                this.start_bot_turn(params).await
            };
            match started {
                Err((code, message)) => {
                    audit("refused", code);
                    this.reply_error(&envelope_request_id, code, &message);
                }
                Ok(RemoteTurnStartResult::Replayed(entry)) => answered(
                    entry.session,
                    entry.run_id,
                    entry.request_id,
                    entry.outcome.unwrap_or_else(|| json!("started")),
                ),
                Ok(RemoteTurnStartResult::Dispatched {
                    session,
                    run_id,
                    request_id,
                    fut,
                }) => match fut.await {
                    Ok(reply) => {
                        let outcome = match reply {
                            Reply::Engine(raw) => extract_outcome(&raw).0,
                            _ => json!("started"),
                        };
                        if outcome == "queue" {
                            if project {
                                this.rollback_remote_turn_ledger(&request_id);
                                audit("refused", "busy");
                                this.reply_error(
                                    &envelope_request_id,
                                    "busy",
                                    "The agent is still working on the last message.",
                                );
                                return;
                            }
                            // Milestone 1: busy Bot NEVER drops the message — returns outcome: "waiting"
                            // and drains when the active turn completes!
                            this.rollback_remote_turn_ledger(&request_id);
                            this.read_queue_after_turn(&session);
                            answered(session, run_id, request_id, json!("waiting"));
                            return;
                        }
                        this.complete_remote_turn_ledger(&request_id, outcome.clone());
                        answered(session, run_id, request_id, outcome);
                    }
                    Err(error) => {
                        this.rollback_remote_turn_ledger(&request_id);
                        audit("refused", "failed");
                        this.reply_error(&envelope_request_id, "failed", &error.to_string());
                    }
                },
            }
        });
        Ok(DispatchOutcome::Async)
    }

    pub(super) fn dispatch_remote_turn_answer(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, (&'static str, String)> {
        let args = &request.args;
        let session = str_arg(args, "session")?.to_owned();
        let ask_id = str_arg(args, "request_id")?.to_owned();
        let raw_answer = args
            .get("answer")
            .ok_or_else(|| ("invalid", "Missing answer.".into()))?;
        let by = self.owner_actor_id(&request.from_device_id);
        let target = self
            .engines
            .find(&Meant {
                session: Some(session.trim()),
                run_id: None,
                request: Some(&ask_id),
                by: &by,
            })
            .unwrap_or_else(|| session.clone());
        let fut = self.answer_remote_turn(&target, ask_id.clone(), raw_answer, by)?;
        let this = self.clone();
        let envelope_request_id = request.request_id.clone();
        let from_device_id = request.from_device_id.clone();
        let op = request.op.clone();
        let subject = subject.to_owned();
        self.runtime.spawn(async move {
            match fut.await {
                Ok(_) => {
                    this.record_audit(&from_device_id, &op, &subject, "allowed", "");
                    this.reply_ok(
                        &envelope_request_id,
                        json!({
                            "ok": true,
                            "session": session,
                            "request_id": ask_id,
                        }),
                    );
                }
                Err(err) => {
                    this.clear_answered_ask(&target, &ask_id);
                    this.record_audit(&from_device_id, &op, &subject, "refused", "failed");
                    this.reply_error(&envelope_request_id, "failed", &err.to_string());
                }
            }
        });
        Ok(DispatchOutcome::Async)
    }

    pub(super) fn spawn_async_reply(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
        fut: futures_util::future::BoxFuture<
            'static,
            Result<Reply, misty_core::protocol::HostError>,
        >,
    ) {
        let this = self.clone();
        let request_id = request.request_id.clone();
        let from_device_id = request.from_device_id.clone();
        let op = request.op.clone();
        let subject = subject.to_owned();
        self.runtime.spawn(async move {
            match fut.await {
                Ok(Reply::Engine(raw)) => {
                    let parsed = serde_json::from_str::<Value>(&raw)
                        .unwrap_or_else(|_| json!({ "raw": raw }));
                    this.record_audit(&from_device_id, &op, &subject, "allowed", "");
                    this.reply_ok(&request_id, parsed);
                }
                Ok(_) => {
                    this.record_audit(&from_device_id, &op, &subject, "allowed", "");
                    this.reply_ok(&request_id, json!({ "ok": true }));
                }
                Err(err) => {
                    this.record_audit(&from_device_id, &op, &subject, "refused", "failed");
                    this.reply_error(&request_id, "failed", &err.to_string());
                }
            }
        });
    }

    pub(super) fn start_host_stream(
        self: &Arc<Self>,
    ) -> Result<DispatchOutcome, (&'static str, String)> {
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let (queue, items) = pieces::StreamQueue::new();
        let overflow = queue.overflow.clone();
        let this = Arc::downgrade(self);
        self.clients.insert_broadcast_sink(
            virtual_client,
            Arc::new(move |event| {
                let payload = match event {
                    HostEvent::TerminalState { ref id, .. }
                    | HostEvent::TerminalClosed { ref id, .. }
                        if misty_core::protocol::private_terminal_id(id) =>
                    {
                        return
                    }
                    HostEvent::RunsChanged { running, waiting } => {
                        let Some(this) = this.upgrade() else {
                            return;
                        };
                        json!({
                            "event": "runs.changed",
                            "running": running,
                            "waiting": waiting,
                            "runs": this.runs_snapshot(),
                        })
                    }
                    HostEvent::Build { event } => {
                        let Ok(told) = serde_json::from_str::<Value>(&event) else {
                            return;
                        };
                        json!({ "event": "build.changed", "area": told["area"], "change": told["event"] })
                    }
                    HostEvent::TerminalState {
                        id,
                        agent,
                        state,
                        title,
                        cwd,
                        custom_label,
                        resume_command,
                    } => json!({
                        "event": "terminal.state",
                        "id": id,
                        "agent": agent,
                        "state": format!("{state:?}").to_lowercase(),
                        "title": title,
                        "custom_label": custom_label,
                        "resume_command": resume_command,
                        "cwd": cwd.map(|p| p.to_string_lossy().into_owned()),
                    }),
                    HostEvent::TerminalClosed { id, code } => json!({
                        "event": "terminal.closed",
                        "id": id,
                        "code": code,
                    }),
                    HostEvent::RunInterrupted { run_id } => json!({
                        "event": "run.interrupted",
                        "run_id": run_id,
                    }),
                    HostEvent::EngineOutput {
                        session,
                        seq,
                        output,
                    } => json!({
                        "event": "engine.output",
                        "session": session,
                        "engine_seq": seq,
                        "output": serde_json::from_str::<Value>(&output).unwrap_or(Value::String(output)),
                    }),
                    HostEvent::EngineGate { session, ask, gate } => json!({
                        "event": "engine.gate",
                        "session": session,
                        "ask": ask,
                        "gate": serde_json::from_str::<Value>(&gate).unwrap_or(Value::String(gate)),
                    }),
                    HostEvent::EngineGranted { session, grant } => json!({
                        "event": "engine.granted",
                        "session": session,
                        "grant": serde_json::from_str::<Value>(&grant).unwrap_or(Value::String(grant)),
                    }),
                    HostEvent::EngineClosed { session } => json!({
                        "event": "engine.closed",
                        "session": session,
                    }),
                    _ => return,
                };
                queue.push(payload);
            }),
        );
        lock(&self.streams).insert(
            stream_id.clone(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::HostEvents,
            },
        );
        let snapshot = json!({
            "status": self.status_snapshot(),
            "runs": self.runs_snapshot(),
            "terminals": self.terminals_snapshot(),
        });
        let (result, first) = pieces::whole_or_first(snapshot);
        let this = self.clone();
        let sid = stream_id.clone();
        Ok(DispatchOutcome::Stream {
            result,
            stream_id,
            flush: Box::new(move || this.drain_stream(sid, overflow, first, Some(items))),
        })
    }

    pub(super) fn register_terminal_stream(
        &self,
        stream_id: &str,
        virtual_client: u64,
        terminal_id: &str,
        since_seq: Option<u64>,
    ) -> Result<Value, (&'static str, String)> {
        let attached = match self.over_ssh(terminal_id) {
            Some(ssh) => ssh
                .attach_terminal(virtual_client, terminal_id)
                .map_err(|(_, why)| misty_core::protocol::HostError::NotFound(why)),
            None => self
                .terminals
                .attach(virtual_client, terminal_id, since_seq),
        };
        let info = match attached {
            Ok(info) => info,
            Err(err) => {
                self.clients.remove_sink(virtual_client);
                return Err(("not_found", err.to_string()));
            }
        };
        lock(&self.streams).insert(
            stream_id.to_owned(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::Terminal {
                    terminal_id: terminal_id.to_owned(),
                },
            },
        );
        Ok(json!({
            "id": info.id,
            "title": info.title,
            "folder": info.folder.to_string_lossy(),
            "seq": info.seq,
            "running": info.running,
        }))
    }

    pub(super) fn start_terminal_stream(
        self: &Arc<Self>,
        terminal_id: &str,
        since_seq: Option<u64>,
        viewer: Option<paired_terminal::Viewer>,
    ) -> Result<DispatchOutcome, (&'static str, String)> {
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let seq = Arc::new(AtomicU64::new(1));
        let buffer = Arc::new(Mutex::new(BufferedStreamState {
            ready: false,
            closed: false,
            buffered: Vec::new(),
        }));
        let this = self.clone();
        let sid = stream_id.clone();
        let buf_for_sink = buffer.clone();
        let seq_for_sink = seq.clone();
        self.clients.insert_sink(
            virtual_client,
            Arc::new(move |event| {
                if viewer.as_ref().is_some_and(|viewer| !viewer.active(&this)) {
                    let mut guard = lock(&buf_for_sink);
                    if guard.closed {
                        return;
                    }
                    guard.closed = true;
                    guard.buffered.clear();
                    if guard.ready {
                        drop(guard);
                        this.end_terminal_stream(&sid);
                    }
                    return;
                }
                let Some((payload, end_stream)) = terminal_payload(event) else {
                    return;
                };
                let mut guard = lock(&buf_for_sink);
                if guard.closed {
                    return;
                }
                if !guard.ready {
                    guard.buffered.push(payload);
                    if end_stream {
                        guard.closed = true;
                    }
                    return;
                }
                if end_stream {
                    guard.closed = true;
                }
                drop(guard);
                let next_seq = seq_for_sink.fetch_add(1, Ordering::Relaxed);
                this.emit_stream(&sid, next_seq, payload);
                if end_stream {
                    this.end_terminal_stream(&sid);
                }
            }),
        );
        let result =
            self.register_terminal_stream(&stream_id, virtual_client, terminal_id, since_seq)?;
        let this_flush = self.clone();
        let sid_flush = stream_id.clone();
        Ok(DispatchOutcome::Stream {
            result,
            stream_id,
            flush: Box::new(move || {
                let mut guard = lock(&buffer);
                for item in std::mem::take(&mut guard.buffered) {
                    let next_seq = seq.fetch_add(1, Ordering::Relaxed);
                    this_flush.emit_stream(&sid_flush, next_seq, item);
                }
                let ended = guard.closed;
                guard.ready = true;
                drop(guard);
                if ended {
                    this_flush.emit_stream_close(&sid_flush);
                    this_flush.close_stream(&sid_flush);
                }
            }),
        })
    }

    fn end_terminal_stream(self: &Arc<Self>, id: &str) {
        self.emit_stream_close(id);
        let this = self.clone();
        let id = id.to_owned();
        self.runtime.spawn(async move {
            this.close_stream(&id);
        });
    }
}
