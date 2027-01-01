//! What another device may ask this computer for, one by one. `handle_frame` has checked who asks.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use misty_core::protocol::{HostError, HostEvent, Reply};
use serde_json::{json, Value};

use super::{
    app_requests, computer_name, lock, pieces, random_id, remote_projects, str_arg, this_computer,
    ActiveStream, DispatchOutcome, IncomingRequest, RemoteControl, StreamKind,
};
use crate::engine::turn_runner::StopOutcome;
use crate::host::bots::bot_change;
use crate::host::projects::project_folders::Refusal;
use crate::host::runs::engines::Meant;

pub(super) fn failed(why: impl std::fmt::Display) -> Refusal {
    ("failed", why.to_string())
}

/// What an agent's program answered, for the device that asked.
async fn said_by(engine: BoxFuture<'static, Result<Reply, HostError>>) -> Result<Value, Refusal> {
    match engine.await {
        Ok(Reply::Engine(raw)) => {
            Ok(serde_json::from_str(&raw).unwrap_or_else(|_| json!({ "raw": raw })))
        }
        Ok(_) => Ok(json!({ "ok": true })),
        Err(why) => Err(failed(why)),
    }
}

impl RemoteControl {
    pub(super) fn status_snapshot(&self) -> Value {
        let (running, waiting) = self.runs.live_count();
        json!({
            "remote_control": self.settings.kept().remote_control,
            "running": running,
            "waiting": waiting,
            "terminals": self.terminals.list().len(),
            "engines": self.engines.list().len(),
            "folders": self.authorized_root_strings(),
            "bots_halted": self.device_trust.bots_halted(),
            "stop_all_bots_epoch": self.device_trust.stop_all_bots_epoch(),
        })
    }

    pub(super) fn runs_snapshot(&self) -> Value {
        let runs: Vec<Value> = self
            .runs
            .list()
            .into_iter()
            .map(|run| {
                json!({
                    "run_id": run.run_id,
                    "state": format!("{:?}", run.state).to_lowercase(),
                    "engine": run.engine,
                    "started_at_ms": run.started_at_ms,
                })
            })
            .collect();
        let engines: Vec<Value> = self
            .engines
            .list()
            .into_iter()
            .map(|info| {
                json!({
                    "session": info.session,
                    "run_id": info.run_id,
                    "engine": info.engine,
                    "folder": info.folder.map(|p| p.to_string_lossy().into_owned()),
                    "open_turn": info.open_turn,
                    "waiting": info.waiting,
                })
            })
            .collect();
        json!({ "runs": runs, "engines": engines })
    }

    fn resolve_engine_session(
        &self,
        args: &Value,
        by: &str,
    ) -> Result<String, (&'static str, String)> {
        let given = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
        };
        let (session, run_id) = (given("session"), given("run_id"));
        if session.is_none() && run_id.is_none() {
            return Err(("invalid", "Missing session or run_id.".into()));
        }
        self.engines
            .find(&Meant {
                session,
                run_id,
                request: given("request_id"),
                by,
            })
            .ok_or((
                "not_found",
                "The engine session is no longer active.".into(),
            ))
    }

    pub(super) fn dispatch(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        let op = request.op.as_str();
        let args = &request.args;
        let now = |answer: Value| Ok(DispatchOutcome::Now(answer));
        match op {
            "status.get" => now(self.status_snapshot()),
            "runs.list" => now(self.runs_snapshot()),
            "host.subscribe" => Ok(self.start_host_stream()),
            "bot.stop_all" => {
                let this = self.clone();
                self.answer_when(request, subject, async move {
                    this.stop_all_bots().await.map_err(failed)
                })
            }
            "bot.watch.frame" => {
                let bot_id = str_arg(args, "bot_id")?;
                if self.clients.apps() > 0 {
                    self.ask_app(request, subject)?;
                    return Ok(DispatchOutcome::Async);
                }
                let (url, title) = self
                    .active_jobs
                    .for_bot(bot_id)
                    .map(|job| {
                        let g = lock(&job);
                        let last_page = g
                            .recorded_facts
                            .iter()
                            .rev()
                            .find(|f| f.kind == "page_open");
                        let url = last_page.and_then(|f| f.url.clone()).unwrap_or_default();
                        let title = last_page.map(|f| f.summary.clone()).unwrap_or_default();
                        (url, title)
                    })
                    .unwrap_or_default();
                Ok(DispatchOutcome::Now(json!({
                    "bot_id": bot_id,
                    "tab_id": "",
                    "url": url,
                    "title": title,
                    "is_signin_page": false,
                    "png_base64": "",
                    "captured_at": super::now_secs(),
                })))
            }
            op if op.starts_with("terminal.") => self.terminal_op(request, subject),
            "approval.answer" => self.answer_approval(request, subject),
            "turn.steer" => self.steer_turn(request, subject),
            "turn.stop" => self.stop_turn(request, subject),
            "changes.get" => {
                let folder = self.authorized_path(str_arg(args, "path")?)?;
                self.answer_later(request, subject, move || this_computer::changes_in(&folder))
            }
            "providers.probe" => {
                let refresh = args["refresh"] == true;
                let host_label = computer_name();
                if args["runs"] == true {
                    let (providers, most) = (self.providers(), self.host_max_approval_policy());
                    return self.answer_later(request, subject, move || {
                        let agents = providers.probe(&host_label, refresh);
                        Ok(json!({ "providers": crate::host::runs::agent_models::described(agents, most) }))
                    });
                }
                let list = self.providers.probe(&host_label, refresh);
                self.tell_abilities();
                now(json!({ "providers": list }))
            }
            "environment.get" => {
                let id = lock(&self.device_id).clone();
                let id = id.unwrap_or_else(|| "remote".to_owned());
                now(json!(self.environment_summary(&id, &computer_name())))
            }
            "environment.apply" => now(json!(self.apply_environment(str_arg(args, "toml")?)?)),
            "host.info" => now(this_computer::info(&self.host_dir)),
            "host.update_policy.set" => {
                let (policy, force) = this_computer::update_policy_from(args)?;
                self.answer_when(request, subject, async move {
                    let status = this_computer::check_release(&policy, force).await;
                    status.save();
                    Ok(json!({ "ok": true, "update_policy": policy, "update_status": status }))
                })
            }
            "host.ports" => self.answer_later(request, subject, || {
                Ok(json!({ "ports": this_computer::ports() }))
            }),
            "host.simulators.list" => self.answer_later(request, subject, || {
                Ok(json!({ "simulators": this_computer::simulators() }))
            }),
            "host.restart" => {
                self.restart_program();
                now(json!({
                    "ok": true,
                    "restarting": true,
                    "message": "Restarting Misty host service.",
                }))
            }
            "host.browsers.list" | "host.browser.snapshot" | "host.browser.action" => {
                if self.clients.apps() > 0 {
                    self.ask_app(request, subject)?;
                    return Ok(DispatchOutcome::Async);
                }
                if op == "host.browsers.list" {
                    return now(json!({ "tabs": [] }));
                }
                Err((
                    "unavailable",
                    "The Misty desktop app isn't open on this computer.".into(),
                ))
            }
            "remote.turn.start" if args["project"] == true => {
                let (this, asked) = (self.clone(), request.clone());
                self.answer_later(request, subject, move || this.start_project_turn(&asked))
            }
            "remote.turn.answer" => self.answer_turn(request, subject),
            "bot.change.get" | "bot.change.push" | "bot.change.discard" => {
                let (this, asked) = (self.clone(), request.clone());
                self.answer_later(request, subject, move || match asked.op.as_str() {
                    "bot.change.get" => {
                        bot_change::handle_bot_change_get(&this.host_dir, &asked.args)
                    }
                    "bot.change.push" => {
                        bot_change::handle_bot_change_push(&this.host_dir, &asked.args)
                    }
                    _ => bot_change::handle_bot_change_discard(&this, &asked.args),
                })
            }
            "build.call" => {
                let area = str_arg(args, "area")?.to_owned();
                let ask = args["ask"].clone();
                let caller = crate::host::build::Caller::Device(request.from_device_id.clone());
                let this = self.clone();
                self.answer_when(request, subject, async move {
                    this.handle_build(&area, ask, caller).await.map_err(failed)
                })
            }
            op if remote_projects::is_project_op(op) => self.project_op(request, subject),
            op if app_requests::is_app_op(op) => {
                self.ask_app(request, subject)?;
                Ok(DispatchOutcome::Async)
            }
            _ => Err(("unsupported", format!("Operation {op} is not supported."))),
        }
    }

    /// Answers what an agent asks, as the program that runs it knows the question.
    fn answer_approval(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        let args = &request.args;
        let by = self.owner_actor_id(&request.from_device_id);
        let session = self.resolve_engine_session(args, &by)?;
        if let (Some(ask), Some(verdict)) = (args["ask"].as_u64(), args["verdict"].as_str()) {
            self.engines
                .verdict(&session, ask, verdict)
                .map_err(failed)?;
            return Ok(DispatchOutcome::Now(json!({ "ok": true })));
        }
        let ask_id = str_arg(args, "request_id")?.to_owned();
        let answer = match args.get("answer") {
            Some(Value::String(answer)) => answer.clone(),
            Some(answer) => answer.to_string(),
            None => return Err(("invalid", "Missing answer or verdict.".into())),
        };
        let answered = self
            .engines
            .answer(&session, ask_id, &answer, by)
            .map_err(failed)?;
        self.answer_when(request, subject, said_by(answered))
    }

    /// Answers what the agent of a turn asks. The first answer counts.
    fn answer_turn(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        let args = &request.args;
        let session = str_arg(args, "session")?.to_owned();
        let ask_id = str_arg(args, "request_id")?.to_owned();
        let answer = args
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
        let answered = self.answer_remote_turn(&target, ask_id.clone(), answer, by)?;
        let this = self.clone();
        self.answer_when(request, subject, async move {
            if let Err(why) = answered.await {
                this.clear_answered_ask(&target, &ask_id);
                return Err(failed(why));
            }
            Ok(json!({ "ok": true, "session": session, "request_id": ask_id }))
        })
    }

    fn steer_turn(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        let args = &request.args;
        let sender = self.owner_actor_id(&request.from_device_id);
        let session = self.resolve_engine_session(args, &sender)?;
        if self.is_between_tickets(&session) {
            return Err((
                "not_found",
                "This agent is done. Send it a new message instead.".into(),
            ));
        }
        let text = str_arg(args, "text")?.to_owned();
        let run_id = args["run_id"].as_str().unwrap_or_default().to_owned();
        let turn = match run_id.as_str() {
            "" => random_id("turn_"),
            run => run.to_owned(),
        };
        let message_id = args["client_message_id"]
            .as_str()
            .map_or_else(|| random_id("msg_"), str::to_owned);
        let input = crate::engine::harness::TurnInput {
            turn: crate::engine::TurnId::from(turn.as_str()),
            text,
            attachments: Vec::new(),
            sender,
            intent: crate::engine::items::InputIntent::Steer,
        };
        let input = serde_json::to_string(&input).map_err(failed)?;
        let sent = self
            .engines
            .send(&session, run_id, &input, message_id, Vec::new())
            .map_err(failed)?;
        self.answer_when(request, subject, said_by(sent))
    }

    /// Any confirmed device of the same owner can stop any turn, also one a Bot or a schedule started.
    fn stop_turn(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        let args = &request.args;
        let by = self.owner_actor_id(&request.from_device_id);
        let waits = args["run_id"]
            .as_str()
            .and_then(|run| self.stop_before_start(run));
        if let Some(stopping) = waits {
            return self.answer_when(request, subject, async move {
                Ok(json!({ "confirmed": stopping.await }))
            });
        }
        let session = self.resolve_engine_session(args, &by)?;
        let force = args["force"] == true;
        // Stopping a Bot's turn also stops what it started. Written down here first, so it holds without the server,
        // which is told by the job's end.
        if let Some(job) = self.active_jobs.for_session(&session) {
            let job_id = lock(&job).job_id.clone();
            let this = self.clone();
            self.runtime.spawn(async move {
                this.stop_job(&job_id, "owner_stop").await;
            });
        }
        let ticket = self.hold_for_stop(&session);
        let stopping = self.engines.stop(&session, by, force).map_err(failed)?;
        let this = self.clone();
        self.answer_when(request, subject, async move {
            let Reply::Engine(raw) = stopping.await.map_err(failed)? else {
                return Ok(json!({ "confirmed": true }));
            };
            let outcome = serde_json::from_str(&raw).unwrap_or(StopOutcome::Unresponsive);
            if outcome == StopOutcome::Unresponsive && !force {
                if let Some(ticket) = ticket {
                    this.offer_force_stop(ticket);
                }
            }
            let confirmed = matches!(
                outcome,
                StopOutcome::Interrupted | StopOutcome::ForceStopped | StopOutcome::NothingRunning
            );
            Ok(json!({ "confirmed": confirmed, "outcome": outcome }))
        })
    }

    /// Tells a device at once when a run starts, waits or ends, and what changes in Build.
    fn start_host_stream(self: &Arc<Self>) -> DispatchOutcome {
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let (queue, items) = pieces::StreamQueue::new();
        let overflow = queue.overflow.clone();
        let this = Arc::downgrade(self);
        self.clients.insert_broadcast_sink(
            virtual_client,
            Arc::new(move |event| match event {
                HostEvent::RunsChanged { running, waiting } => {
                    if let Some(this) = this.upgrade() {
                        queue.push(json!({
                            "event": "runs.changed",
                            "running": running,
                            "waiting": waiting,
                            "runs": this.runs_snapshot(),
                        }));
                    }
                }
                HostEvent::Build { event } => {
                    if let Ok(told) = serde_json::from_str::<Value>(&event) {
                        queue.push(json!({
                            "event": "build.changed", "area": told["area"], "change": told["event"],
                        }));
                    }
                }
                _ => {}
            }),
        );
        lock(&self.streams).insert(
            stream_id.clone(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::HostEvents,
            },
        );
        let (result, first) = pieces::whole_or_first(json!({
            "status": self.status_snapshot(),
            "runs": self.runs_snapshot(),
        }));
        let (this, id) = (self.clone(), stream_id.clone());
        DispatchOutcome::Stream {
            result,
            stream_id,
            flush: Box::new(move || this.drain_stream(id, overflow, first, Some(items))),
        }
    }
}
