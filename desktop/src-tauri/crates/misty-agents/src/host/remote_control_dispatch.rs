//! Request dispatch, streaming setup, snapshots, and Bot/Device control ops
//! extracted from `remote_control.rs` to keep every file modular and <= 950 lines.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use misty_core::protocol::Reply;
use serde_json::{json, Value};

use super::{
    app_requests, computer_name, random_id, remote_projects, str_arg, u16_arg, DispatchOutcome,
    IncomingRequest, RemoteControl, MAX_DIFF_BYTES, MAX_LIST_ENTRIES, MAX_READ_BYTES,
};
use crate::host::device_trust::{DeviceConfirmNote, DeviceRevokeNote};
use crate::host::engines::Meant;
use crate::host::terminals::OpenRequest as TerminalOpenRequest;

impl RemoteControl {
    pub(super) fn status_snapshot(&self) -> Value {
        let (running, waiting) = self.runs.live_count();
        let terminals = self.terminals.list();
        let engines = self.engines.list();
        let folders: Vec<String> = self
            .authorized_roots()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        json!({
            "remote_control": self.settings.kept().remote_control,
            "running": running,
            "waiting": waiting,
            "terminals": terminals.len(),
            "engines": engines.len(),
            "folders": folders,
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
                    "agent": run.agent,
                    "request": run.request,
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
                    "request": info.request,
                })
            })
            .collect();
        json!({ "runs": runs, "engines": engines })
    }

    pub(super) fn terminals_snapshot(&self) -> Vec<Value> {
        self.terminals
            .list()
            .into_iter()
            .map(|item| {
                json!({
                    "id": item.id,
                    "title": item.title,
                    "folder": item.folder.to_string_lossy(),
                    "seq": item.seq,
                    "created": item.created,
                    "running": item.running,
                })
            })
            .collect()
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
    ) -> Result<DispatchOutcome, (&'static str, String)> {
        let op = request.op.as_str();
        let args = &request.args;
        let mut viewer = None;
        if op.starts_with("terminal.") {
            if args["scope"] == "personal" && matches!(op, "terminal.list" | "terminal.open") {
                return self.paired_terminal(request, subject);
            }
            if op == "terminal.open" && args["kind"] == "terminal" {
                return Err((
                    "denied",
                    "Terminal requires a paired personal project.".into(),
                ));
            }
            if let Some(id) = args["id"]
                .as_str()
                .filter(|id| misty_core::protocol::private_terminal_id(id))
            {
                viewer = self.check_paired_terminal(request, id)?;
                if let Some(answer) = self.ssh_terminal(op, id, args)? {
                    return Ok(DispatchOutcome::Now(answer));
                }
            }
        }
        match op {
            "status.get" => Ok(DispatchOutcome::Now(self.status_snapshot())),
            "runs.list" => Ok(DispatchOutcome::Now(self.runs_snapshot())),
            "host.subscribe" => self.start_host_stream(),
            "device.confirm" => {
                let note: DeviceConfirmNote = serde_json::from_value(args.clone())
                    .map_err(|err| ("invalid", format!("Invalid confirmation note: {err}")))?;
                let record = self
                    .device_trust
                    .verify_and_trust_confirmation(&note)
                    .map_err(|err| ("denied", err.to_string()))?;
                Ok(DispatchOutcome::Now(json!({ "device": record })))
            }
            "device.revoke" => {
                let note: DeviceRevokeNote = serde_json::from_value(args.clone())
                    .map_err(|err| ("invalid", format!("Invalid revocation note: {err}")))?;
                self.device_trust
                    .verify_and_apply_revocation(&note)
                    .map_err(|err| ("denied", err.to_string()))?;
                Ok(DispatchOutcome::Now(
                    json!({ "revoked": note.target_device_id }),
                ))
            }
            "bot.stop_all" => {
                let this = self.clone();
                let request_id = request.request_id.clone();
                let from_device_id = request.from_device_id.clone();
                let op_name = request.op.clone();
                let subject = subject.to_owned();
                self.runtime.spawn(async move {
                    match this.stop_all_bots().await {
                        Ok(summary) => {
                            this.record_audit(&from_device_id, &op_name, &subject, "allowed", "");
                            this.reply_ok(&request_id, summary);
                        }
                        Err(err) => {
                            this.record_audit(
                                &from_device_id,
                                &op_name,
                                &subject,
                                "refused",
                                "failed",
                            );
                            this.reply_error(&request_id, "failed", &err);
                        }
                    }
                });
                Ok(DispatchOutcome::Async)
            }
            "bot.jobs.list" => Ok(DispatchOutcome::Now(self.active_jobs.snapshot())),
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
                        let g = super::lock(&job);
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
            "terminal.list" => Ok(DispatchOutcome::Now(json!({
                "terminals": self.terminals_snapshot()
            }))),
            "terminal.open" => {
                let folder = match args
                    .get("folder")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    Some(raw) => self.authorized_path(raw)?,
                    None => self.authorized_roots().into_iter().next().ok_or_else(|| {
                        (
                            "denied",
                            "No authorized folder is active on this device.".into(),
                        )
                    })?,
                };
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| random_id("term_"));
                let cols = args
                    .get("cols")
                    .and_then(Value::as_u64)
                    .and_then(|v| u16::try_from(v).ok())
                    .filter(|&v| v >= 2)
                    .unwrap_or(80);
                let rows = args
                    .get("rows")
                    .and_then(Value::as_u64)
                    .and_then(|v| u16::try_from(v).ok())
                    .filter(|&v| v >= 2)
                    .unwrap_or(24);
                let temp_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
                let info = self
                    .terminals
                    .open(
                        temp_client,
                        TerminalOpenRequest {
                            id: id.clone(),
                            account: None,
                            window: "remote".to_owned(),
                            folder: folder.clone(),
                            lent: vec![(folder, true)],
                            engine_folders: self.authorized_roots(),
                            env: crate::engine::run_env::usual_run_env(),
                            cols,
                            rows,
                            pixel_width: 0,
                            pixel_height: 0,
                        },
                    )
                    .map_err(|err| ("failed", err.to_string()))?;
                self.terminals.detach(temp_client, &id);
                Ok(DispatchOutcome::Now(json!({
                    "id": info.id,
                    "title": info.title,
                    "folder": info.folder.to_string_lossy(),
                    "seq": info.seq,
                    "created": info.created,
                    "running": info.running,
                })))
            }
            "terminal.attach" => {
                let id = str_arg(args, "id")?;
                let since_seq = args.get("since_seq").and_then(Value::as_u64);
                match viewer {
                    Some(viewer) if args["snapshot_chunks"] == true => {
                        self.start_paired_stream(id, since_seq, viewer)
                    }
                    other => self.start_terminal_stream(id, since_seq, other),
                }
            }
            "terminal.input" => {
                let id = str_arg(args, "id")?;
                let input = str_arg(args, "data")?;
                self.terminals
                    .write(id, input.as_bytes().to_vec())
                    .map_err(|err| ("failed", err.to_string()))?;
                Ok(DispatchOutcome::Now(json!({ "written": input.len() })))
            }
            "terminal.resize" => {
                let id = str_arg(args, "id")?;
                let cols = u16_arg(args, "cols")?;
                let rows = u16_arg(args, "rows")?;
                self.terminals
                    .resize(id, cols, rows, 0, 0)
                    .map_err(|err| ("failed", err.to_string()))?;
                Ok(DispatchOutcome::Now(json!({ "ok": true })))
            }
            "terminal.close" => {
                let id = str_arg(args, "id")?;
                self.terminals.close(id);
                Ok(DispatchOutcome::Now(json!({ "ok": true })))
            }
            "approval.answer" => {
                let by = self.owner_actor_id(&request.from_device_id);
                let session = self.resolve_engine_session(args, &by)?;
                if let (Some(ask), Some(verdict)) = (
                    args.get("ask").and_then(Value::as_u64),
                    args.get("verdict").and_then(Value::as_str),
                ) {
                    self.engines
                        .verdict(&session, ask, verdict)
                        .map_err(|err| ("failed", err.to_string()))?;
                    return Ok(DispatchOutcome::Now(json!({ "ok": true })));
                }
                let ask_id = str_arg(args, "request_id")?.to_owned();
                let answer_str = match args.get("answer") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => {
                        serde_json::to_string(other).map_err(|err| ("invalid", err.to_string()))?
                    }
                    None => return Err(("invalid", "Missing answer or verdict.".into())),
                };
                let fut = self
                    .engines
                    .answer(&session, ask_id, &answer_str, by)
                    .map_err(|err| ("failed", err.to_string()))?;
                self.spawn_async_reply(request, subject, fut);
                Ok(DispatchOutcome::Async)
            }
            "turn.steer" => {
                let sender = self.owner_actor_id(&request.from_device_id);
                let session = self.resolve_engine_session(args, &sender)?;
                let text = str_arg(args, "text")?;
                let run_id = args
                    .get("run_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let turn_id = if run_id.is_empty() {
                    random_id("turn_")
                } else {
                    run_id.clone()
                };
                let client_msg_id = args
                    .get("client_message_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| random_id("msg_"));
                let turn_input = crate::engine::adapter::TurnInput {
                    turn: crate::engine::TurnId::from(turn_id.as_str()),
                    text: text.to_owned(),
                    attachments: Vec::new(),
                    sender,
                    intent: crate::engine::items::InputIntent::Steer,
                };
                let input_json = serde_json::to_string(&turn_input)
                    .map_err(|err| ("failed", err.to_string()))?;
                let fut = self
                    .engines
                    .send(&session, run_id, &input_json, client_msg_id, Vec::new())
                    .map_err(|err| ("failed", err.to_string()))?;
                self.spawn_async_reply(request, subject, fut);
                Ok(DispatchOutcome::Async)
            }
            "turn.stop" => {
                // Any confirmed device of the same owner can stop any turn (including scheduled/Bot turns).
                let by = self.owner_actor_id(&request.from_device_id);
                let session = self.resolve_engine_session(args, &by)?;
                let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
                // Stopping a Bot's turn also stops what it started. Written down here first, so it holds without the
                // server, which is told by the job's end.
                if let Some(job) = self.active_jobs.for_session(&session) {
                    let job_id = super::lock(&job).job_id.clone();
                    let this = self.clone();
                    self.runtime.spawn(async move {
                        this.stop_job(&job_id, "owner_stop").await;
                    });
                }
                let fut = self
                    .engines
                    .stop(&session, by, force)
                    .map_err(|err| ("failed", err.to_string()))?;
                let this = self.clone();
                let request_id = request.request_id.clone();
                let from_device_id = request.from_device_id.clone();
                let op_name = request.op.clone();
                let subject = subject.to_owned();
                self.runtime.spawn(async move {
                    match fut.await {
                        Ok(Reply::Engine(raw)) => {
                            let outcome: crate::engine::turn_runner::StopOutcome =
                                serde_json::from_str(&raw)
                                    .unwrap_or(crate::engine::turn_runner::StopOutcome::Unresponsive);
                            let confirmed = matches!(
                                outcome,
                                crate::engine::turn_runner::StopOutcome::Interrupted
                                    | crate::engine::turn_runner::StopOutcome::ForceStopped
                                    | crate::engine::turn_runner::StopOutcome::NothingRunning
                            );
                            this.record_audit(&from_device_id, &op_name, &subject, "allowed", "");
                            this.reply_ok(
                                &request_id,
                                json!({
                                    "confirmed": confirmed,
                                    "outcome": outcome,
                                }),
                            );
                        }
                        Ok(_) => {
                            this.record_audit(&from_device_id, &op_name, &subject, "allowed", "");
                            this.reply_ok(&request_id, json!({ "confirmed": true }));
                        }
                        Err(err) => {
                            this.record_audit(
                                &from_device_id,
                                &op_name,
                                &subject,
                                "refused",
                                "failed",
                            );
                            this.reply_error(&request_id, "failed", &err.to_string());
                        }
                    }
                });
                Ok(DispatchOutcome::Async)
            }
            "folder.list" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let mut items = Vec::new();
                let entries =
                    std::fs::read_dir(&target).map_err(|err| ("failed", err.to_string()))?;
                for entry in entries.flatten().take(MAX_LIST_ENTRIES) {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let kind = entry
                        .file_type()
                        .ok()
                        .map(|ft| {
                            if ft.is_dir() {
                                "dir"
                            } else if ft.is_symlink() {
                                "link"
                            } else {
                                "file"
                            }
                        })
                        .unwrap_or("other");
                    items.push(json!({ "name": name, "kind": kind }));
                }
                Ok(DispatchOutcome::Now(json!({ "entries": items })))
            }
            "folder.read" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let bytes = std::fs::read(&target).map_err(|err| ("failed", err.to_string()))?;
                let truncated = bytes.len() > MAX_READ_BYTES;
                let slice = if truncated {
                    &bytes[..MAX_READ_BYTES]
                } else {
                    &bytes[..]
                };
                Ok(DispatchOutcome::Now(json!({
                    "text": String::from_utf8_lossy(slice),
                    "truncated": truncated,
                })))
            }
            "changes.get" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let git_meta = match crate::host::git::info(&target) {
                    Ok(Reply::Git(Some(info))) => json!({
                        "repo_name": info.repo_name,
                        "branch": info.branch,
                        "ahead": info.ahead,
                        "behind": info.behind,
                    }),
                    Ok(_) => Value::Null,
                    Err(err) => return Err(("failed", err.to_string())),
                };
                let status_out = crate::host::processes::hide_console(&mut Command::new("git"))
                    .arg("-C")
                    .arg(&target)
                    .args(["status", "--porcelain=v1", "-uall"])
                    .output()
                    .map_err(|err| ("failed", err.to_string()))?;
                let mut files = Vec::new();
                if status_out.status.success() {
                    for line in String::from_utf8_lossy(&status_out.stdout)
                        .lines()
                        .take(MAX_LIST_ENTRIES)
                    {
                        if line.len() >= 4 {
                            files.push(json!({
                                "status": line[..2].trim(),
                                "path": line[3..].trim(),
                            }));
                        }
                    }
                }
                let diff_out = crate::host::processes::hide_console(&mut Command::new("git"))
                    .arg("-C")
                    .arg(&target)
                    .args(["diff", "--no-color"])
                    .output()
                    .ok();
                let (diff_text, truncated) = match diff_out {
                    Some(out) if out.status.success() => {
                        let truncated = out.stdout.len() > MAX_DIFF_BYTES;
                        let slice = if truncated {
                            &out.stdout[..MAX_DIFF_BYTES]
                        } else {
                            &out.stdout[..]
                        };
                        (String::from_utf8_lossy(slice).into_owned(), truncated)
                    }
                    _ => (String::new(), false),
                };
                Ok(DispatchOutcome::Now(json!({
                    "git": git_meta,
                    "files": files,
                    "diff": diff_text,
                    "truncated": truncated,
                })))
            }
            "usage.get" => {
                let runs = self.runs.list();
                Ok(DispatchOutcome::Now(json!({ "runs": runs.len() })))
            }
            "providers.probe" => {
                let refresh = args
                    .get("refresh")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let host_label = computer_name();
                if args["runs"] == true {
                    let (providers, most) = (self.providers(), self.host_max_approval_policy());
                    self.answer_later(request, subject, move || {
                        let agents = providers.probe(&host_label, refresh);
                        Ok(json!({ "providers": crate::host::agent_models::described(agents, most) }))
                    });
                    return Ok(DispatchOutcome::Async);
                }
                let list = self.providers.probe(&host_label, refresh);
                self.tell_abilities();
                Ok(DispatchOutcome::Now(json!({ "providers": list })))
            }
            "environment.get" => {
                let path = crate::host::environment::environment_toml_path()
                    .unwrap_or_else(|| PathBuf::from(".misty/environment.toml"));
                let fallback_id = self
                    .device_id
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .unwrap_or_else(|| "remote".to_owned());
                let summary =
                    crate::host::environment::load_summary_at(&path, &fallback_id, &computer_name());
                Ok(DispatchOutcome::Now(json!(summary)))
            }
            "environment.apply" => {
                let raw = str_arg(args, "toml")?;
                let parsed = crate::host::environment::parse_environment_toml(raw)
                    .map_err(|err| ("invalid", err))?;
                let path = crate::host::environment::environment_toml_path()
                    .unwrap_or_else(|| PathBuf::from(".misty/environment.toml"));
                let path_display = path.to_string_lossy().into_owned();
                let roots = self.authorized_root_strings();
                let result = crate::host::environment::intersect_with_host_policy(
                    &parsed,
                    path_display,
                    &roots,
                    self.host_max_approval_policy(),
                );
                if result.accepted {
                    crate::host::environment::save_environment_toml(&path, &parsed)
                        .map_err(|err| ("failed", err))?;
                }
                Ok(DispatchOutcome::Now(json!(result)))
            }
            "remote.turn.start" => self.dispatch_remote_turn_start(request, subject),
            "remote.turn.answer" => self.dispatch_remote_turn_answer(request, subject),
            "bot.state.get" => {
                let bot_id = args
                    .get("bot_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                Ok(DispatchOutcome::Now(self.bot_worker.snapshot(bot_id)))
            }
            "bot.delegation.dispatch" => {
                let parsed: crate::host::bot_worker::DispatchDelegationArgs =
                    serde_json::from_value(args.clone())
                        .map_err(|err| ("invalid", format!("Invalid delegation payload: {err}")))?;
                let (delegation, idempotent_replay) = self
                    .bot_worker
                    .dispatch_delegation(parsed)
                    .map_err(|err| ("invalid", err))?;
                Ok(DispatchOutcome::Now(json!({
                    "delegation": delegation,
                    "idempotent_replay": idempotent_replay,
                })))
            }
            "bot.delegation.event" => {
                let delegation_id = str_arg(args, "delegation_id")?;
                let kind = str_arg(args, "kind")?;
                let payload = args.get("payload").cloned().unwrap_or_else(|| json!({}));
                let delegation = self
                    .bot_worker
                    .record_delegation_event(delegation_id, kind, &payload)
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(json!({ "delegation": delegation })))
            }
            "bot.delegation.answer" => {
                let delegation_id = str_arg(args, "delegation_id")?;
                let approval_request_id = str_arg(args, "request_id")?;
                let decision = str_arg(args, "decision")?;
                let note = args
                    .get("note")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let delegation = self
                    .bot_worker
                    .answer_delegation_approval(delegation_id, approval_request_id, decision, note)
                    .map_err(|err| ("denied", err))?;
                Ok(DispatchOutcome::Now(json!({
                    "ok": true,
                    "delegation": delegation,
                })))
            }
            "bot.delegation.cancel" => {
                let delegation_id = str_arg(args, "delegation_id")?;
                let delegation = self
                    .bot_worker
                    .cancel_delegation(delegation_id)
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(json!({
                    "ok": true,
                    "delegation": delegation,
                })))
            }
            "bot.schedule.upsert" => {
                let parsed: crate::host::bot_worker::UpsertScheduleArgs =
                    serde_json::from_value(args.clone())
                        .map_err(|err| ("invalid", format!("Invalid schedule payload: {err}")))?;
                let schedule = self
                    .bot_worker
                    .upsert_schedule(parsed)
                    .map_err(|err| ("invalid", err))?;
                Ok(DispatchOutcome::Now(json!({ "schedule": schedule })))
            }
            "bot.schedule.set_enabled" => {
                let schedule_id = str_arg(args, "schedule_id")?;
                let enabled = args
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| ("invalid", "Missing enabled boolean.".into()))?;
                let schedule = self
                    .bot_worker
                    .set_schedule_enabled(schedule_id, enabled)
                    .map_err(|err| ("not_found", err))?;
                Ok(DispatchOutcome::Now(json!({ "schedule": schedule })))
            }
            "bot.schedule.delete" => {
                let schedule_id = str_arg(args, "schedule_id")?;
                let deleted = self
                    .bot_worker
                    .delete_schedule(schedule_id)
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(json!({ "deleted": deleted })))
            }
            "bot.folder.set" => {
                let session = str_arg(args, "session")?;
                let folder = match args.get("folder").and_then(Value::as_str).map(str::trim) {
                    None | Some("") => None,
                    Some(raw) => Some(self.authorized_path(raw)?.to_string_lossy().into_owned()),
                };
                self.bot_worker
                    .set_folder(session, folder.clone())
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(json!({ "folder": folder })))
            }
            "bot.schedule.run" => {
                let due = self
                    .bot_worker
                    .take_run_now(str_arg(args, "schedule_id")?)
                    .map_err(|err| ("not_found", err))?;
                let run = json!({ "run": due.run });
                self.run_scheduled(due);
                Ok(DispatchOutcome::Now(run))
            }
            "bot.change.get" => {
                let host_dir = self.host_dir.clone();
                let args = args.clone();
                self.answer_later(request, subject, move || {
                    crate::host::bot_change::handle_bot_change_get(&host_dir, &args)
                });
                Ok(DispatchOutcome::Async)
            }
            "bot.change.push" => {
                let host_dir = self.host_dir.clone();
                let args = args.clone();
                self.answer_later(request, subject, move || {
                    crate::host::bot_change::handle_bot_change_push(&host_dir, &args)
                });
                Ok(DispatchOutcome::Async)
            }
            "bot.change.discard" => {
                let this = self.clone();
                let args = args.clone();
                self.answer_later(request, subject, move || {
                    crate::host::bot_change::handle_bot_change_discard(&this, &args)
                });
                Ok(DispatchOutcome::Async)
            }
            op if remote_projects::is_project_op(op) => self.project_op(request, subject),
            op if app_requests::is_app_op(op) => {
                self.ask_app(request, subject)?;
                Ok(DispatchOutcome::Async)
            }
            _ => Err(("unsupported", format!("Operation {op} is not supported."))),
        }
    }
}
