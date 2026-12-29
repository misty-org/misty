//! Host client message dispatch extracted from `server.rs`.

use std::sync::atomic::Ordering;
use std::time::Duration;

use misty_core::protocol::wire::{check_client_version, VersionCheck};
use misty_core::protocol::{ClientKind, ClientMessage, HostError, Reply, Welcome, PROTOCOL_VERSION};

use crate::host::engines;
use crate::host::peer::{Peer, PeerClass};
use crate::host::processes;
use crate::host::shells;
use crate::host::terminals;

use super::{admits, json_reply, refused, terminal_may, Handled, Host, VERSION};

impl Host {
    pub(super) fn handle(
        &self,
        client: u64,
        req: u64,
        peer: &Peer,
        hello: &mut Option<ClientKind>,
        body: ClientMessage,
    ) -> Handled {
        if let ClientMessage::Hello { protocol, kind, .. } = &body {
            if let VersionCheck::Incompatible(reason) = check_client_version(*protocol) {
                return Handled::Now(Err(HostError::Incompatible(reason)), true);
            }
            let kind = match peer.class {
                PeerClass::Bridge => ClientKind::Bridge,
                PeerClass::App | PeerClass::Tool | PeerClass::Terminal => *kind,
            };
            if kind == ClientKind::Bridge
                && !admits(PeerClass::Bridge, self.settings.kept().remote_control)
            {
                return Handled::Now(
                    Err(HostError::Denied(
                        "control from other devices is off on this device".into(),
                    )),
                    true,
                );
            }
            *hello = Some(kind);
            return Handled::Now(
                Ok(Reply::Welcome(Welcome {
                    protocol: PROTOCOL_VERSION,
                    host_version: VERSION.to_owned(),
                    session: self.paths.session.clone(),
                    pid: std::process::id(),
                    started_at_ms: self.started_at_ms,
                })),
                false,
            );
        }
        if hello.is_none() {
            return Handled::Now(Err(HostError::NoHello), true);
        }
        if self.handing_off.load(Ordering::SeqCst) {
            return Handled::Now(Err(HostError::Gone), true);
        }
        let may = match peer.class {
            PeerClass::App | PeerClass::Bridge => true,
            PeerClass::Tool => matches!(body, ClientMessage::Ping | ClientMessage::Info),
            PeerClass::Terminal => terminal_may(&body),
        };
        if !may {
            return Handled::Now(
                Err(HostError::Denied(format!(
                    "{} is only for Misty itself",
                    body.name()
                ))),
                false,
            );
        }
        if matches!(
            body,
            ClientMessage::AppRequestTake { .. }
                | ClientMessage::AppRequestAnswer { .. }
                | ClientMessage::AgentRunStart { .. }
                | ClientMessage::AgentRunCheck { .. }
                | ClientMessage::AgentRunEnd { .. }
                | ClientMessage::AppCallAnswer { .. }
                | ClientMessage::ChatTurns { .. }
                | ClientMessage::Workflows { .. }
                | ClientMessage::BotComputer { .. }
                | ClientMessage::StopAllBots
        ) && (peer.class != PeerClass::App || *hello != Some(ClientKind::App))
        {
            return Handled::Now(
                Err(HostError::Denied(
                    "Only Misty on this computer handles app runs and answers.".into(),
                )),
                false,
            );
        }
        if matches!(body, ClientMessage::RemoteControlOwnSignIn { .. })
            && (peer.class != PeerClass::App || *hello != Some(ClientKind::App))
        {
            return Handled::Now(
                Err(HostError::Denied(
                    "Only Misty on this computer says which key it signs with.".into(),
                )),
                false,
            );
        }
        if peer.class == PeerClass::Bridge && !self.bridge_may(client, &body) {
            return Handled::Now(
                Err(HostError::Denied(format!(
                    "{} isn't open to other devices yet",
                    body.name()
                ))),
                false,
            );
        }
        let done = |result: Result<(), HostError>| result.map(|()| Reply::Done);
        let now = |result| Handled::Now(result, false);
        match body {
            ClientMessage::Ping => now(Ok(Reply::Pong)),
            ClientMessage::Info => now(Ok(Reply::Info(self.info()))),
            ClientMessage::Stop { runs } => now(Ok(self.stop_asked(peer, runs))),
            ClientMessage::EndRuns => {
                self.end_runs();
                now(Ok(Reply::Done))
            }
            ClientMessage::TerminalScratchOpen {
                id,
                owner,
                window,
                env,
                cols,
                rows,
                pixel_width,
                pixel_height,
            } => now(self
                .terminals
                .open_scratch(
                    client,
                    terminals::OpenRequest {
                        id,
                        account: (!owner.account.is_empty()).then(|| owner.account.clone()),
                        window,
                        folder: Default::default(),
                        engine_folders: Vec::new(),
                        lent: Vec::new(),
                        env,
                        cols,
                        rows,
                        pixel_width,
                        pixel_height,
                    },
                    owner,
                )
                .map(Reply::Terminal)),
            ClientMessage::TerminalOpen {
                id,
                account,
                window,
                folder,
                lent,
                engine_folders,
                env,
                cols,
                rows,
                pixel_width,
                pixel_height,
            } => now(self
                .terminals
                .open(
                    client,
                    terminals::OpenRequest {
                        id,
                        account: (!account.is_empty()).then_some(account),
                        window,
                        folder,
                        lent,
                        engine_folders,
                        env,
                        cols,
                        rows,
                        pixel_width,
                        pixel_height,
                    },
                )
                .map(Reply::Terminal)),
            ClientMessage::TerminalAttach { id, since_seq } => now(self
                .terminals
                .attach(client, &id, since_seq)
                .map(Reply::Terminal)),
            ClientMessage::TerminalDetach { id } => {
                self.terminals.detach(client, &id);
                now(Ok(Reply::Done))
            }
            ClientMessage::TerminalWrite { id, bytes } => {
                now(done(self.terminals.write(&id, bytes)))
            }
            ClientMessage::TerminalPaste { id, text } => now(done(self.terminals.paste(&id, text))),
            ClientMessage::TerminalResize {
                id,
                cols,
                rows,
                pixel_width,
                pixel_height,
            } => now(done(
                self.terminals
                    .resize(&id, cols, rows, pixel_width, pixel_height),
            )),
            ClientMessage::TerminalClose { id } => {
                self.terminals.close(&id);
                now(Ok(Reply::Done))
            }
            ClientMessage::TerminalList => now(Ok(Reply::Terminals(self.terminals.list()))),
            ClientMessage::TerminalSetLabel { id, label } => {
                now(self.terminals.set_label(&id, label).map(Reply::Terminal))
            }
            ClientMessage::TerminalResume { id } => now(self
                .terminals
                .resume_agent(&id)
                .map(|argv| Reply::Json(serde_json::to_string(&argv).unwrap_or_default()))),
            ClientMessage::TerminalRead { id, lines } => now(self
                .terminals
                .read_text(&id, lines)
                .map(|text| Reply::TerminalText { id, text })),
            ClientMessage::ShellRun {
                job,
                workspace,
                command,
                timeout_ms,
                folder,
            } => {
                let shells = self.shells.clone();
                let clients = self.clients.clone();
                let request = shells::ShellRequest {
                    command,
                    timeout: Some(Duration::from_millis(timeout_ms)),
                    folder: folder.map(|(root, writable)| shells::SharedFolder { root, writable }),
                };
                self.runtime().spawn(async move {
                    let result = shells
                        .run(job, workspace, request)
                        .await
                        .map(|outcome| {
                            Reply::Shell(misty_core::protocol::ShellResult {
                                exit_code: outcome.exit_code,
                                stdout: outcome.stdout,
                                stderr: outcome.stderr,
                                timed_out: outcome.timed_out,
                                truncated: outcome.truncated,
                                shared_folder: outcome.shared_folder.map(str::to_owned),
                            })
                        })
                        .map_err(HostError::Failed);
                    clients.reply(client, req, result);
                });
                Handled::Later
            }
            ClientMessage::ShellCancel { job } => {
                self.shells.cancel(&job);
                now(Ok(Reply::Done))
            }
            ClientMessage::ShellForget { workspace } => now(done(
                self.shells.forget(&workspace).map_err(HostError::Failed),
            )),
            ClientMessage::ProcessSpawn {
                process,
                run_id,
                account,
                spec,
                stdin,
                grants,
            } => {
                let _entered = self.runtime().enter();
                now(self.processes.spawn(
                    client,
                    processes::SpawnRequest {
                        process,
                        run_id,
                        account,
                        spec,
                        stdin,
                        grants,
                    },
                ))
            }
            ClientMessage::ProcessAttach {
                process,
                stdout_from,
                stderr_from,
            } => now(self
                .processes
                .attach(client, &process, stdout_from, stderr_from)),
            ClientMessage::ProcessStdin { process, bytes } => {
                let clients = self.clients.clone();
                self.processes.stdin(
                    &process,
                    bytes,
                    Box::new(move |result| clients.reply(client, req, done(result))),
                );
                Handled::Later
            }
            ClientMessage::ProcessCloseStdin { process } => {
                let clients = self.clients.clone();
                self.processes.close_stdin(
                    &process,
                    Box::new(move |result| clients.reply(client, req, done(result))),
                );
                Handled::Later
            }
            ClientMessage::ProcessKill { process } => now(self.processes.kill(&process)),
            ClientMessage::ProcessForget { process } => now(self.processes.forget(&process)),
            ClientMessage::ProcessList => now(Ok(Reply::Processes(self.processes.list()))),
            ClientMessage::RunList => now(Ok(Reply::Runs(self.runs.list()))),
            ClientMessage::Handoff { import_exe } => now(self.hand_off(import_exe)),
            ClientMessage::HostSession(misty_core::protocol::HostSessionRequest::End) => {
                let (clients, realtime) = (self.clients.clone(), self.realtime.clone());
                self.runtime().spawn(async move {
                    realtime.sign_out().await;
                    clients.reply(client, req, Ok(Reply::Done));
                });
                Handled::Later
            }
            ClientMessage::HostSession(request) => now(self.host_session(request)),
            ClientMessage::RunNote { run_id, note } => now(done(
                self.runs.note(&run_id, note).map_err(HostError::Denied),
            )),
            ClientMessage::RunForget { run_id } => {
                self.runs.forget(&run_id);
                now(Ok(Reply::Done))
            }
            ClientMessage::Notify {
                title,
                body,
                route,
                sound,
            } => {
                self.runs
                    .notices()
                    .asked_by_app(&title, &body, &route, sound);
                now(Ok(Reply::Done))
            }
            ClientMessage::Settings(patch) => {
                let remote_changed = patch.remote_control.is_some();
                let applied = self
                    .settings
                    .apply(patch)
                    .map_err(|error| HostError::Failed(error.to_string()));
                if applied.is_ok() && remote_changed {
                    let enabled = self.settings.kept().remote_control;
                    if enabled {
                        self.remote.read_queue();
                    } else {
                        self.remote.close_all_streams();
                    }
                    self.remote.send_hello();
                }
                now(done(applied))
            }
            ClientMessage::Worktree(request) => {
                let worktrees = self.worktrees.clone();
                self.later(client, req, move || worktrees.handle(request));
                Handled::Later
            }
            ClientMessage::GitInfo { path } => {
                self.later(client, req, move || crate::host::git::info(&path));
                Handled::Later
            }
            ClientMessage::EngineOpen {
                session,
                run_id,
                account,
                spec,
                grants,
                wake,
            } => now(self.engines.open(
                client,
                engines::OpenRequest {
                    session,
                    run_id,
                    account,
                    spec,
                    grants,
                    wake,
                },
            )),
            ClientMessage::EngineSend {
                session,
                run_id,
                input,
                client_message_id,
                skills,
            } => self.engine_later(
                client,
                req,
                self.engines
                    .send(&session, run_id, &input, client_message_id, skills),
            ),
            ClientMessage::EngineStop { session, by, force } => {
                self.engine_later(client, req, self.engines.stop(&session, by, force))
            }
            ClientMessage::EngineAnswer {
                session,
                request,
                answer,
                by,
            } => self.engine_later(
                client,
                req,
                self.engines.answer(&session, request, &answer, by),
            ),
            ClientMessage::EngineCall { session, call } => {
                self.engine_later(client, req, self.engines.call(&session, &call))
            }
            ClientMessage::EngineClose { session } => {
                self.engine_later(client, req, Ok(self.engines.close(&session)))
            }
            ClientMessage::EngineAttach { session, since } => {
                now(self.engines.attach(client, &session, since))
            }
            ClientMessage::EngineVerdict {
                session,
                ask,
                verdict,
            } => now(self.engines.verdict(&session, ask, &verdict)),
            ClientMessage::EngineList => now(Ok(Reply::Engines(self.engines.list()))),
            ClientMessage::EngineWaker { session, wake } => {
                now(self.engines.set_waker(&session, wake))
            }
            ClientMessage::McpTokens => now(Ok(Reply::McpTokens(self.runs.journal().mcp_tokens()))),
            ClientMessage::RemoteControlGet => now(Ok(Reply::RemoteControl(
                self.settings.kept().remote_control,
            ))),
            ClientMessage::RemoteControlAudit { limit } => now(Ok(Reply::RemoteControlAudit(
                self.remote.audit(limit as usize),
            ))),
            ClientMessage::RemoteControlTrusted => now(Ok(Reply::RemoteControlTrusted(
                self.remote.device_trust.trusted_keys(),
            ))),
            ClientMessage::RemoteControlTrust {
                device_id,
                user_present_jkt,
                background_jkt,
            } => now(done(
                self.remote
                    .trust(device_id, user_present_jkt, background_jkt)
                    .map_err(|error| HostError::Failed(error.to_string())),
            )),
            ClientMessage::RemoteControlOwnKeys {
                device_id,
                user_present_jkt,
                background_key,
            } => now(done(
                self.remote
                    .know_own_keys(&device_id, &user_present_jkt, &background_key)
                    .map_err(HostError::Failed),
            )),
            ClientMessage::RemoteControlOwnSignIn { device_id, jkt } => now(done(
                self.remote
                    .know_own_sign_in(&device_id, &jkt)
                    .map_err(HostError::Failed),
            )),
            ClientMessage::ProvidersProbe { refresh } => {
                let providers = self.providers.clone();
                let label = self.paths.session.clone();
                let remote = self.remote.clone();
                self.later(client, req, move || {
                    let found = providers.probe(&label, refresh);
                    remote.tell_abilities();
                    Ok(Reply::Providers(found))
                });
                Handled::Later
            }
            ClientMessage::EnvironmentGet => {
                let path = crate::host::environment::environment_toml_path()
                    .unwrap_or_else(|| self.paths.dir.join("environment.toml"));
                let summary = crate::host::environment::load_summary_at(
                    &path,
                    &self.paths.session,
                    &self.paths.session,
                );
                now(Ok(Reply::Environment(summary)))
            }
            ClientMessage::EnvironmentApply { toml } => {
                let result = (|| -> Result<Reply, HostError> {
                    let parsed = crate::host::environment::parse_environment_toml(&toml)
                        .map_err(HostError::Failed)?;
                    let path = crate::host::environment::environment_toml_path()
                        .unwrap_or_else(|| self.paths.dir.join("environment.toml"));
                    let path_display = path.to_string_lossy().into_owned();
                    let roots = self.remote.authorized_root_strings();
                    let applied = crate::host::environment::intersect_with_host_policy(
                        &parsed,
                        path_display,
                        &roots,
                        self.remote.host_max_approval_policy(),
                    );
                    if applied.accepted {
                        crate::host::environment::save_environment_toml(&path, &parsed)
                            .map_err(HostError::Failed)?;
                    }
                    Ok(Reply::EnvironmentApplied(applied))
                })();
                now(result)
            }
            ClientMessage::QueuedTake { id } => {
                let remote = self.remote.clone();
                let taken = Box::pin(async move { remote.take_for_app(&id).await });
                self.engine_later(client, req, Ok(taken))
            }
            ClientMessage::QueuedFinish { id, refusal } => {
                let remote = self.remote.clone();
                let finished =
                    Box::pin(async move { remote.finish_for_app(&id, refusal.as_deref()).await });
                self.engine_later(client, req, Ok(finished))
            }
            ClientMessage::AppRequestTake { id } => now(self.remote.take_app_request(&id)),
            ClientMessage::AppRequestAnswer { id, result } => {
                now(self.remote.answer_app_request(&id, result))
            }
            ClientMessage::AppCallAnswer { id, result } => {
                self.remote.app_calls().answer(&id, result);
                now(Ok(Reply::Done))
            }
            ClientMessage::AgentRunStart { run } => {
                let remote = self.remote.clone();
                let fut = Box::pin(async move { remote.handle_agent_run_start(&run).await });
                self.engine_later(client, req, Ok(fut))
            }
            ClientMessage::AgentRunCheck { call } => {
                let remote = self.remote.clone();
                let fut = Box::pin(async move { remote.handle_agent_run_check(&call).await });
                self.engine_later(client, req, Ok(fut))
            }
            ClientMessage::AgentRunEnd { ended } => {
                let remote = self.remote.clone();
                let fut = Box::pin(async move { remote.handle_agent_run_end(&ended).await });
                self.engine_later(client, req, Ok(fut))
            }
            ClientMessage::ChatTurns { ask } => now(self.remote.handle_chat_turns(&ask)),
            ClientMessage::Workflows { ask } => {
                let remote = self.remote.clone();
                let fut = Box::pin(async move { remote.handle_workflows(&ask).await });
                self.engine_later(client, req, Ok(fut))
            }
            ClientMessage::BotComputer { ask } => {
                let remote = self.remote.clone();
                let fut = Box::pin(async move { remote.handle_bot_computer(&ask).await });
                self.engine_later(client, req, Ok(fut))
            }
            ClientMessage::StopAllBots => {
                let remote = self.remote.clone();
                let stop = async move {
                    let stopped = remote.stop_all_bots().await.map_err(HostError::Failed)?;
                    Ok(Reply::Count(
                        stopped["stopped_jobs"].as_u64().unwrap_or(0) as usize
                    ))
                };
                self.engine_later(client, req, Ok(Box::pin(stop)))
            }
            ClientMessage::ProjectFolders => {
                let bridge = self.project_bridge.clone();
                self.project(client, req, move || Ok(json_reply(&bridge.open_folders())))
            }
            ClientMessage::ProjectFoldersLinked {
                folders,
                ssh,
                workspaces,
            } => {
                let bridge = self.project_bridge.clone();
                self.later(client, req, move || {
                    let folders_here = &bridge.folders;
                    folders_here
                        .link(folders, ssh)
                        .and_then(|()| workspaces.map_or(Ok(()), |them| folders_here.place(them)))
                        .map(|()| Reply::Done)
                        .map_err(HostError::Failed)
                });
                Handled::Later
            }
            ClientMessage::ProjectCall { root, request_json } => {
                let bridge = self.project_bridge.clone();
                self.project(client, req, move || {
                    let answer = bridge.call(&root, &request_json)?;
                    Ok(Reply::Json(bridge.answer_for(&client.to_string(), answer)))
                })
            }
            ClientMessage::ProjectPart {
                transfer,
                index,
                total,
                chunk,
            } => now(self
                .project_bridge
                .part(&client.to_string(), &transfer, index, total, chunk)
                .map(|()| Reply::Done)
                .map_err(refused)),
            ClientMessage::ProjectCallParts { root, transfer } => {
                let bridge = self.project_bridge.clone();
                self.project(client, req, move || {
                    let owner = client.to_string();
                    let answer = bridge.call(&root, &bridge.whole(&owner, &transfer)?)?;
                    Ok(Reply::Json(bridge.answer_for(&owner, answer)))
                })
            }
            ClientMessage::ProjectAnswerPart { answer, part } => now(self
                .project_bridge
                .answer_part(&client.to_string(), &answer, part)
                .map(Reply::Json)
                .map_err(refused)),
            // Its answers and what follows come as events, in order.
            ClientMessage::DeviceFrame { frame } => now(self
                .remote
                .handle_bridge_frame(client, &frame)
                .map(|()| Reply::Done)
                .map_err(refused)),
            #[allow(unreachable_patterns)]
            other => now(Err(HostError::Unsupported(other.name().to_owned()))),
        }
    }

    pub(crate) fn bridge_may(&self, client: u64, body: &ClientMessage) -> bool {
        match body {
            ClientMessage::Ping
            | ClientMessage::Info
            | ClientMessage::ProvidersProbe { .. }
            | ClientMessage::EnvironmentGet
            | ClientMessage::EnvironmentApply { .. }
            | ClientMessage::ProjectFolders
            | ClientMessage::ProjectPart { .. }
            | ClientMessage::ProjectCallParts { .. }
            | ClientMessage::ProjectAnswerPart { .. }
            | ClientMessage::DeviceFrame { .. }
            | ClientMessage::ProjectCall { .. } => true,
            ClientMessage::TerminalOpen { id, .. } => {
                id.starts_with("bridge-") && !self.terminals.has_terminal(id)
            }
            ClientMessage::TerminalRead { id, .. } => {
                id.starts_with("bridge-") && self.terminals.subscribed(client, id)
            }
            ClientMessage::TerminalWrite { id, .. }
            | ClientMessage::TerminalResize { id, .. }
            | ClientMessage::TerminalClose { id } => self.terminals.subscribed(client, id),
            _ => false,
        }
    }
}
