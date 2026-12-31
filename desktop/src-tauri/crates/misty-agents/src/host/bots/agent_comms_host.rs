//! Multi-folder / multi-host agent spawning (`TEAM-31`), same-owner direct agent messaging
//! (`TEAM-33`), cross-computer work-agent cloud relay (`TEAM-34`), and comm event emission.
//!
//! Included from `bot_helpers.rs` so `bot_helpers.rs` stays focused and every new module remains
//! compact. All operations enforce:
//! - One owner per run (never spawn on or message another person's chat or computer).
//! - No silent fallback (offline target host fails on spawn, or queues explicitly for that exact
//!   host on cross-computer messaging — never reroutes to another computer).
//! - Folder access confirmation whenever an agent targets a folder outside the run's current folder.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use misty_core::protocol::agent_runs::{self, AgentNotice};
use misty_core::protocol::HostEvent;
use serde_json::{json, Value};

use super::{clip, Helper, HelperPlan, HelperState, HelperTask};
use crate::host::bots::bot_exchanges::relay::{
    parse_owner_device_peer, poll_pending_for_device, poll_relay_reply, post_relay_reply,
    send_via_relay, AgentRelayMessage, AgentRelaySendParams, DEFAULT_RELAY_WAIT_SECS,
    MAX_AGENT_MESSAGE_HOPS, MAX_RELAY_WAIT_SECS, MIN_RELAY_WAIT_SECS,
};
use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::remote::remote_control::{computer_name, random_id, RemoteControl};
use crate::host::runs::run_family::NewRun;
use misty_core::clock::now_ms_u64 as now_ms;

/// Maximum nesting depth allowed when spawning child workers if not overridden by owner policy.
pub(crate) const HARD_MAX_NESTED_DEPTH: u32 = 4;

/// Result of resolving a requested folder for `agents.start`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedTargetFolder {
    pub path: PathBuf,
    pub outside_current_folder: bool,
}

/// Verified target computer for spawning an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TargetHostCheck {
    Local,
    RemoteOnline { device_id: String, name: String },
}

/// Rejects protected OS, keychain, and Misty internal paths so an agent can never ask to work there.
fn is_forbidden_folder(path: &Path) -> bool {
    // Misty's data can be moved, so the person's own home is found apart from it.
    let default_root = misty_core::protocol::paths::default_misty_root();
    let home = default_root.as_deref().and_then(Path::parent);
    let private = home
        .into_iter()
        .flat_map(|home| [".ssh", ".gnupg", "Library/Keychains"].map(|folder| home.join(folder)));
    if misty_core::protocol::paths::misty_root()
        .into_iter()
        .chain(default_root.clone())
        .chain(private)
        .any(|folder| path.starts_with(folder))
    {
        return true;
    }
    let text = path.to_string_lossy();
    let lower = text.to_ascii_lowercase();
    lower == "/"
        || lower.starts_with("/system")
        || lower.starts_with("/etc")
        || lower.starts_with("/private/etc")
        || lower.starts_with("/var/db")
        || lower.starts_with("c:\\windows")
}

fn validate_outside_folder_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 || trimmed.chars().any(char::is_control) {
        return Err("Invalid target folder path.".into());
    }
    let path = Path::new(trimmed);
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(format!(
            "Target folder “{trimmed}” must be an absolute path without `..` segments."
        ));
    }
    let real = std::fs::canonicalize(path)
        .map_err(|_| format!("Target folder “{trimmed}” does not exist on this computer."))?;
    if !real.is_dir() {
        return Err(format!("“{trimmed}” is not a directory."));
    }
    if is_forbidden_folder(&real) {
        return Err(
            "Agents cannot be started inside system, keychain, or Misty internal folders.".into(),
        );
    }
    Ok(real)
}

impl RemoteControl {
    /// Emits a structured inter-agent communication event to the desktop app so it persists into
    /// `agent_comm_events` and broadcasts live on `"misty://agent-comm-event"`.
    pub(crate) fn emit_comm_event(&self, event: Value) {
        let account = self.account_id();
        self.clients.tell_apps(&HostEvent::AgentNotice {
            notice: agent_runs::write(&AgentNotice::CommEvent { account, event }),
        });
    }

    /// Emits a `"spawn"` event when an agent starts a worker/helper (local or remote).
    pub(crate) fn record_spawn_comm_event(
        &self,
        config: &HostMcpRun,
        child_id: &str,
        child_label: &str,
        child_conversation_id: &str,
        to_host_id: &str,
        summary: &str,
        body: &str,
        status: &str,
    ) {
        let from_host = self.own_device_id();
        let from_host_id = if from_host.is_empty() {
            "local".to_owned()
        } else {
            from_host
        };
        let from_role = if config.caller == crate::tools::CallerKind::Bot {
            "bot"
        } else if !config.parent_job_id.trim().is_empty() {
            "worker"
        } else {
            "thread"
        };
        let from_agent_id = if !config.bot_id.trim().is_empty() {
            config.bot_id.clone()
        } else if !config.session_id.trim().is_empty() {
            config.session_id.clone()
        } else {
            config.job_id.clone()
        };
        let from_label = if !config.bot_id.trim().is_empty() {
            config.bot_id.clone()
        } else {
            config.provider.clone()
        };
        self.emit_comm_event(json!({
            "atMs": now_ms() as i64,
            "kind": "spawn",
            "fromAgentId": from_agent_id,
            "fromLabel": from_label,
            "fromHostId": from_host_id,
            "fromRole": from_role,
            "toAgentId": child_id,
            "toLabel": child_label,
            "toHostId": to_host_id,
            "toRole": "worker",
            "conversationId": child_conversation_id,
            "parentConversationId": config.session_id,
            "summary": clip(summary, 400),
            "body": clip(body, 8_000),
            "status": status,
        }));
    }

    /// Resolves a task's target folder. Folders already bound to the run are immediately permitted;
    /// an absolute folder outside the current folder is allowed ONLY with explicit owner confirmation
    /// (`outside_current_folder: true`) and never inside system/keychain/Misty-internal directories.
    pub(crate) fn resolve_target_folder_for_spawn(
        &self,
        config: &HostMcpRun,
        asked: Option<&str>,
    ) -> Result<ResolvedTargetFolder, String> {
        if let Ok(folder) = self.resolve_agent_folder(config, asked) {
            return Ok(ResolvedTargetFolder {
                path: folder,
                outside_current_folder: false,
            });
        }
        // Only ordinary chats may request an outside local folder (subject to owner confirmation).
        // Bots remain strictly bounded by their signed Bot card (`allowed_projects`).
        if config.caller != crate::tools::CallerKind::OrdinaryChat {
            return self
                .resolve_agent_folder(config, asked)
                .map(|path| ResolvedTargetFolder {
                    path,
                    outside_current_folder: false,
                });
        }
        let Some(raw) = asked.map(str::trim).filter(|s| !s.is_empty()) else {
            return self
                .resolve_agent_folder(config, None)
                .map(|path| ResolvedTargetFolder {
                    path,
                    outside_current_folder: false,
                });
        };
        let real = validate_outside_folder_path(raw)?;
        let already_granted = config
            .card
            .allowed_projects
            .iter()
            .filter_map(|p| std::fs::canonicalize(p).ok())
            .any(|granted| real == granted || real.starts_with(&granted));
        Ok(ResolvedTargetFolder {
            path: real,
            outside_current_folder: !already_granted,
        })
    }

    /// Verifies an optional `target_host_id` for `agents.start`:
    /// - Must belong to the same owner (`/me/devices`), be confirmed, not revoked, and ONLINE.
    /// - If offline, fails explicitly — NEVER silently falls back to this or any other computer!
    pub(crate) async fn verify_spawn_target_host(
        &self,
        target_host_id: Option<&str>,
    ) -> Result<TargetHostCheck, String> {
        let Some(raw) = target_host_id.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(TargetHostCheck::Local);
        };
        let wanted = raw.to_ascii_lowercase();
        let own = self.own_device_id().to_ascii_lowercase();
        if !own.is_empty() && wanted == own {
            return Ok(TargetHostCheck::Local);
        }
        if self.device_trust.is_removed(&wanted) {
            return Err(format!(
                "Computer “{wanted}” was removed from your account and cannot run agents."
            ));
        }
        let devices = self
            .realtime
            .get("/me/devices")
            .await
            .map_err(|err| format!("Could not verify target computer “{wanted}”: {err}"))?;
        let peer = parse_owner_device_peer(&devices, &wanted).ok_or_else(|| {
            format!("Computer “{wanted}” does not belong to your account. Agents can only start on your own confirmed computers.")
        })?;
        if peer.revoked {
            return Err(format!(
                "Computer “{}” ({}) has been revoked and cannot run agents.",
                peer.name, peer.device_id
            ));
        }
        if !peer.confirmed {
            return Err(format!(
                "Computer “{}” ({}) has not been confirmed on a trusted device yet.",
                peer.name, peer.device_id
            ));
        }
        if !peer.online {
            return Err(format!(
                "Computer “{}” ({}) is offline. Start Misty on that computer first — Misty never silently moves work to another computer.",
                peer.name, peer.device_id
            ));
        }
        Ok(TargetHostCheck::RemoteOnline {
            device_id: peer.device_id,
            name: peer.name,
        })
    }

    /// Dispatches a planned agent spawn to another of the owner's confirmed online computers via
    /// `/me/agent-messages` (strictly same owner, no silent fallback) and emits `"spawn"` + `"host_relay"`.
    pub(crate) async fn spawn_agent_on_remote_host(
        &self,
        config: &HostMcpRun,
        task: &HelperTask,
        target_device_id: &str,
        target_device_name: &str,
    ) -> Result<Value, String> {
        let own_device = self.own_device_id();
        if own_device.is_empty() {
            return Err("This computer is not registered with a device ID yet.".into());
        }
        let spawn_id = random_id("rspawn_");
        let target_conv = format!("remote_spawn_{spawn_id}");
        let folder_hint = task
            .target_folder
            .as_deref()
            .or(task.project_id.as_deref())
            .unwrap_or("");
        let relay_body = json!({
            "kind": "agent_spawn",
            "agent": task.engine.id(),
            "title": task.title,
            "task": task.task,
            "target_folder": folder_hint,
            "parent_run_id": config.job_id,
            "parent_conversation_id": config.session_id,
            "depth": config.depth + 1,
        })
        .to_string();

        let outcome = send_via_relay(
            &self.realtime,
            &AgentRelaySendParams {
                id: spawn_id.clone(),
                from_device_id: own_device.clone(),
                from_conversation_id: config.session_id.clone(),
                from_label: if config.bot_id.is_empty() {
                    config.provider.clone()
                } else {
                    config.bot_id.clone()
                },
                to_device_id: target_device_id.to_owned(),
                to_conversation_id: target_conv.clone(),
                to_label: task.title.clone(),
                body: relay_body,
                reply_to_id: None,
                wait_for_reply: false,
            },
        )
        .await?;

        if !outcome.target_online {
            return Err(format!(
                "Computer “{target_device_name}” ({target_device_id}) went offline before accepting the agent. Misty did not fall back to another computer."
            ));
        }

        self.record_spawn_comm_event(
            config,
            &spawn_id,
            &task.title,
            &target_conv,
            target_device_id,
            &format!(
                "Started {} on {target_device_name}: {}",
                task.engine.display_name(),
                task.title
            ),
            &task.task,
            "queued",
        );
        self.emit_comm_event(json!({
            "atMs": now_ms() as i64,
            "kind": "host_relay",
            "fromAgentId": if config.session_id.is_empty() { config.job_id.clone() } else { config.session_id.clone() },
            "fromLabel": computer_name(),
            "fromHostId": own_device,
            "toAgentId": spawn_id,
            "toLabel": task.title,
            "toHostId": target_device_id,
            "conversationId": target_conv,
            "parentConversationId": config.session_id,
            "summary": format!("Relayed agent start to {target_device_name}"),
            "body": clip(&task.task, 4_000),
            "status": outcome.message.status,
            "exchangeId": outcome.message.id,
        }));

        Ok(json!({
            "id": spawn_id,
            "session_id": target_conv,
            "agent": task.engine.id(),
            "title": task.title,
            "target_host_id": target_device_id,
            "target_host_name": target_device_name,
            "relay_message_id": outcome.message.id,
            "state": "queued_on_remote_host",
        }))
    }

    /// TEAM-33 & TEAM-34: Sends a message from this agent to ANY other active chat/agent owned by
    /// the SAME owner — locally on this computer OR relayed across the owner's confirmed computers
    /// via `/v1/me/agent-messages`.
    pub(crate) async fn send_agent_message(
        self: &Arc<Self>,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let opt_str = |keys: &[&str]| -> Option<String> {
            keys.iter()
                .find_map(|k| args.get(*k).and_then(Value::as_str))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let target_conv = opt_str(&["targetConversationId", "target_conversation_id"]);
        let target_agent = opt_str(&["targetAgentId", "target_agent_id", "to"]);
        let target_device = opt_str(&[
            "targetDeviceId",
            "target_device_id",
            "targetHostId",
            "target_host_id",
        ])
        .map(|s| s.to_ascii_lowercase());
        let target_label = opt_str(&["targetLabel", "target_label"]);
        let reply_to_id = opt_str(&["replyToId", "reply_to_id"]);
        let body = opt_str(&["body", "message"])
            .ok_or_else(|| "agent_send_message requires a non-empty `body`.".to_owned())?;
        if body.chars().count() > 32_000 {
            return Err("Message body exceeds the 32,000-character limit.".into());
        }
        let target_key = target_conv
            .clone()
            .or_else(|| target_agent.clone())
            .ok_or_else(|| {
                "agent_send_message requires `targetConversationId` or `targetAgentId`.".to_owned()
            })?;
        let wait_for_reply = args
            .get("waitForReply")
            .or_else(|| args.get("wait_for_reply"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let timeout_secs = args
            .get("timeoutSecs")
            .or_else(|| args.get("timeout_secs"))
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_RELAY_WAIT_SECS)
            .clamp(MIN_RELAY_WAIT_SECS, MAX_RELAY_WAIT_SECS);

        let from_id = if !config.session_id.trim().is_empty() {
            config.session_id.trim().to_owned()
        } else {
            config.job_id.clone()
        };
        let from_label = if !config.bot_id.trim().is_empty() {
            config.bot_id.clone()
        } else {
            config.provider.clone()
        };
        let from_role = if config.caller == crate::tools::CallerKind::Bot {
            "bot"
        } else if !config.parent_job_id.trim().is_empty() {
            "worker"
        } else {
            "thread"
        };

        // Cycle & hop-depth guard across active inter-agent message chains.
        let _hop_lease =
            self.exchanges
                .message_cycles()
                .enter(&from_id, &target_key, MAX_AGENT_MESSAGE_HOPS)?;

        let own_device = self.own_device_id();
        let own_lower = own_device.to_ascii_lowercase();
        let is_remote = target_device
            .as_deref()
            .is_some_and(|dev| !dev.is_empty() && dev != own_lower);

        // --- TEAM-34: Cross-computer relay via /v1/me/agent-messages ---
        if is_remote {
            let to_device = target_device.expect("checked is_some");
            if own_lower.is_empty() {
                return Err(
                    "This computer has no registered device ID for cross-host relay.".into(),
                );
            }
            if self.device_trust.is_removed(&to_device) {
                return Err(format!(
                    "Target computer “{to_device}” was removed from your account."
                ));
            }
            // Verify target device belongs to this owner, is confirmed, and is not revoked.
            let devices =
                self.realtime.get("/me/devices").await.map_err(|err| {
                    format!("Could not verify target computer “{to_device}”: {err}")
                })?;
            let peer = parse_owner_device_peer(&devices, &to_device).ok_or_else(|| {
                format!("Computer “{to_device}” does not belong to your account; cross-owner messaging is prohibited.")
            })?;
            if peer.revoked {
                return Err(format!(
                    "Computer “{}” ({to_device}) is revoked.",
                    peer.name
                ));
            }
            if !peer.confirmed {
                return Err(format!(
                    "Computer “{}” ({to_device}) is not confirmed yet.",
                    peer.name
                ));
            }

            let exchange_id = random_id("amsg_");
            let to_label_str = target_label
                .clone()
                .unwrap_or_else(|| format!("{} ({})", target_key, peer.name));
            let sent = send_via_relay(
                &self.realtime,
                &AgentRelaySendParams {
                    id: exchange_id.clone(),
                    from_device_id: own_lower.clone(),
                    from_conversation_id: from_id.clone(),
                    from_label: from_label.clone(),
                    to_device_id: to_device.clone(),
                    to_conversation_id: target_key.clone(),
                    to_label: to_label_str.clone(),
                    body: body.clone(),
                    reply_to_id,
                    wait_for_reply,
                },
            )
            .await?;

            self.emit_comm_event(json!({
                "atMs": now_ms() as i64,
                "kind": "host_relay",
                "fromAgentId": from_id,
                "fromLabel": from_label,
                "fromHostId": own_lower,
                "fromRole": from_role,
                "toAgentId": target_key,
                "toLabel": to_label_str,
                "toHostId": to_device,
                "conversationId": target_key,
                "parentConversationId": config.session_id,
                "summary": format!("Relayed message to {} on {}", to_label_str, peer.name),
                "body": clip(&body, 8_000),
                "status": sent.message.status,
                "exchangeId": sent.message.id,
            }));

            if !wait_for_reply {
                let mut res = json!({
                    "sent": true,
                    "relayed": true,
                    "exchange_id": sent.message.id,
                    "status": sent.message.status,
                    "target_device_id": to_device,
                    "target_device_name": peer.name,
                    "target_conversation_id": target_key,
                    "target_online": sent.target_online,
                });
                if !sent.target_online {
                    res["note"] = json!(format!(
                        "Computer “{}” looked offline at send time. The message stays queued for that exact computer for up to 24 hours and will not be moved elsewhere.",
                        peer.name
                    ));
                }
                return Ok(res);
            }

            let final_msg = poll_relay_reply(
                &self.realtime,
                &sent.message.id,
                Duration::from_secs(timeout_secs),
            )
            .await?;
            if final_msg.status == "replied" {
                self.emit_comm_event(json!({
                    "atMs": now_ms() as i64,
                    "kind": "reply",
                    "fromAgentId": target_key,
                    "fromLabel": to_label_str,
                    "fromHostId": to_device,
                    "toAgentId": from_id,
                    "toLabel": from_label,
                    "toHostId": own_lower,
                    "toRole": from_role,
                    "conversationId": config.session_id,
                    "summary": format!("Reply from {} on {}", to_label_str, peer.name),
                    "body": clip(final_msg.reply_body.as_deref().unwrap_or(""), 8_000),
                    "status": "replied",
                    "exchangeId": final_msg.id,
                }));
            }
            return Ok(json!({
                "sent": true,
                "relayed": true,
                "exchange_id": final_msg.id,
                "status": final_msg.status,
                "target_device_id": to_device,
                "target_device_name": peer.name,
                "target_conversation_id": target_key,
                "target_online": sent.target_online,
                "reply_body": final_msg.reply_body,
            }));
        }

        // --- TEAM-33: Same-computer direct agent messaging (same owner only) ---
        let caller_account = self.account_id();
        let target_session = self
            .resolve_local_same_owner_target(
                &caller_account,
                target_conv.as_deref(),
                target_agent.as_deref(),
            )
            .ok_or_else(|| {
                format!(
                    "No active chat or agent owned by you matches “{target_key}” on this computer."
                )
            })?;

        let exchange_id = random_id("msg_");
        let turn_id = random_id("amsgt_");
        let host_id = if own_lower.is_empty() {
            "local".to_owned()
        } else {
            own_lower
        };
        let resolved_to_label = target_label.unwrap_or_else(|| target_session.label.clone());

        self.emit_comm_event(json!({
            "atMs": now_ms() as i64,
            "kind": "message",
            "fromAgentId": from_id,
            "fromLabel": from_label,
            "fromHostId": host_id,
            "fromRole": from_role,
            "toAgentId": target_session.session_key,
            "toLabel": resolved_to_label,
            "toHostId": host_id,
            "toRole": target_session.role,
            "conversationId": target_session.session_key,
            "parentConversationId": config.session_id,
            "summary": format!("Sent message to {resolved_to_label}"),
            "body": clip(&body, 8_000),
            "status": "sent",
            "exchangeId": exchange_id,
        }));

        let wrapped_text =
            format!("[Message from your owner's agent “{from_label}” ({from_id})]\n{body}");
        let input = crate::engine::harness::TurnInput {
            turn: crate::engine::TurnId::from(turn_id.as_str()),
            text: wrapped_text,
            attachments: Vec::new(),
            sender: self.owner_actor_id("agent-comm"),
            intent: crate::engine::items::InputIntent::TurnStart,
        };
        let raw_input = serde_json::to_string(&input).map_err(|err| err.to_string())?;

        // Subscribe BEFORE sending when waiting for a reply so no output events are missed.
        let listener = wait_for_reply.then(|| self.hear_session(&target_session.session_key));
        let send_result = self
            .engines
            .send(
                &target_session.session_key,
                turn_id.clone(),
                &raw_input,
                turn_id.clone(),
                Vec::new(),
            )
            .map_err(|err| format!("Could not deliver message to “{target_key}”: {err}"));
        let fut = match send_result {
            Ok(fut) => fut,
            Err(err) => {
                if let Some((sink, _)) = listener {
                    self.clients.remove_broadcast_sink(sink);
                }
                return Err(err);
            }
        };
        if let Err(err) = fut.await {
            if let Some((sink, _)) = listener {
                self.clients.remove_broadcast_sink(sink);
            }
            return Err(format!(
                "Could not deliver message to “{target_key}”: {err}"
            ));
        }

        let Some((sink, mut events)) = listener else {
            return Ok(json!({
                "sent": true,
                "relayed": false,
                "exchange_id": exchange_id,
                "status": "delivered",
                "target_conversation_id": target_session.session_key,
                "turn_id": turn_id,
            }));
        };

        let mut reply_text = String::new();
        let mut status = "timed_out";
        let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
        loop {
            let received = tokio::time::timeout_at(deadline, events.recv()).await;
            let Ok(Some(HostEvent::EngineOutput { output, .. })) = received else {
                break;
            };
            let Ok(parsed) = serde_json::from_str::<Value>(&output) else {
                continue;
            };
            let data = &parsed["data"];
            if data["turnId"].as_str() != Some(turn_id.as_str()) {
                continue;
            }
            match parsed["type"].as_str() {
                Some("item_upserted") if data["type"].as_str() == Some("assistant_message") => {
                    if let Some(text) = data["text"].as_str().filter(|s| !s.trim().is_empty()) {
                        reply_text = text.to_owned();
                    }
                }
                Some("terminal") => {
                    status = match data["outcome"].as_str() {
                        Some("completed") => "replied",
                        Some("failed") => {
                            if reply_text.is_empty() {
                                reply_text = data["failure"]["message"]
                                    .as_str()
                                    .unwrap_or("Target agent turn failed.")
                                    .to_owned();
                            }
                            "failed"
                        }
                        _ => "stopped",
                    };
                    break;
                }
                _ => {}
            }
        }
        self.clients.remove_broadcast_sink(sink);

        self.emit_comm_event(json!({
            "atMs": now_ms() as i64,
            "kind": "reply",
            "fromAgentId": target_session.session_key,
            "fromLabel": resolved_to_label,
            "fromHostId": host_id,
            "fromRole": target_session.role,
            "toAgentId": from_id,
            "toLabel": from_label,
            "toHostId": host_id,
            "toRole": from_role,
            "conversationId": config.session_id,
            "summary": format!("Reply from {resolved_to_label}"),
            "body": clip(&reply_text, 8_000),
            "status": status,
            "exchangeId": exchange_id,
        }));

        Ok(json!({
            "sent": true,
            "relayed": false,
            "exchange_id": exchange_id,
            "status": status,
            "target_conversation_id": target_session.session_key,
            "turn_id": turn_id,
            "reply_body": reply_text,
        }))
    }

    /// Coalesced trigger for polling `/v1/me/agent-messages` on connect, realtime events, or timer.
    pub(crate) fn look_for_agent_messages(self: &Arc<Self>) {
        let this = Arc::clone(self);
        self.runtime.spawn(async move {
            this.delivering_agent_messages
                .run(|| async {
                    let _ = this.deliver_pending_agent_messages().await;
                })
                .await;
        });
    }

    /// Background fallback poller so relayed agent messages and remote spawns still arrive
    /// if a realtime `"agent_messages"` event was missed during a reconnect gap.
    pub(crate) fn spawn_agent_messages_poller(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(15));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            interval.tick().await;
            loop {
                interval.tick().await;
                let Some(this) = weak.upgrade() else { break };
                if !this.realtime.status().connected {
                    continue;
                }
                this.delivering_agent_messages
                    .run(|| async {
                        let _ = this.deliver_pending_agent_messages().await;
                    })
                    .await;
            }
        });
    }

    /// Resolves a target folder for a remote `agent_spawn` strictly against folders the owner
    /// has already linked/allowed on THIS computer (never opens ungranted folders silently).
    fn resolve_remote_spawn_folder(&self, asked: &str) -> Result<PathBuf, String> {
        let folders = &self.project_bridge.folders;
        let asked = asked.trim();
        let resolved = if !asked.is_empty() {
            if Path::new(asked).is_absolute() {
                folders
                    .open(Path::new(asked))
                    .or_else(|_| self.authorized_path(asked))
                    .map_err(|(_, why)| why)?
            } else {
                let linked = folders.linked();
                let by_workspace: Vec<PathBuf> = linked
                    .iter()
                    .filter(|p| folders.workspace_of(p).as_deref() == Some(asked))
                    .cloned()
                    .collect();
                if by_workspace.len() == 1 {
                    by_workspace[0].clone()
                } else {
                    let by_name: Vec<PathBuf> = linked
                        .into_iter()
                        .filter(|p| p.file_name().is_some_and(|n| n == asked))
                        .collect();
                    match by_name.as_slice() {
                        [only] => only.clone(),
                        [] => {
                            return Err(format!(
                                "Folder “{asked}” is not linked or allowed on this computer."
                            ));
                        }
                        _ => {
                            return Err(format!(
                                "More than one linked folder on this computer is named “{asked}”; pass its full path."
                            ));
                        }
                    }
                }
            }
        } else {
            let linked = folders.linked();
            match linked.as_slice() {
                [only] => only.clone(),
                [] => {
                    return Err(
                        "No project folder is linked on this computer for remote agent start."
                            .into(),
                    );
                }
                _ => {
                    return Err(
                        "Multiple project folders are linked on this computer; pass `target_folder` explicitly."
                            .into(),
                    );
                }
            }
        };
        if is_forbidden_folder(&resolved) {
            return Err(
                "Agents cannot be started inside system, keychain, or Misty internal folders."
                    .into(),
            );
        }
        Ok(resolved)
    }

    async fn reject_remote_spawn(&self, msg_id: &str, own_device: &str, reason: impl AsRef<str>) {
        let _ = post_relay_reply(&self.realtime, msg_id, own_device, reason.as_ref(), true).await;
    }

    /// Validates owner, confirmed sender device, nesting depth, engine, and local folder grant,
    /// then starts the requested child agent locally on this computer and posts the relay result.
    async fn handle_remote_agent_spawn(
        self: &Arc<Self>,
        msg: &AgentRelayMessage,
        payload: &Value,
        own_device: &str,
        account: &str,
    ) {
        let from_dev = msg.from_device_id.trim().to_ascii_lowercase();
        if from_dev.is_empty() || self.device_trust.is_removed(&from_dev) {
            self.reject_remote_spawn(
                &msg.id,
                own_device,
                "Sender computer is unknown or removed from your account.",
            )
            .await;
            return;
        }
        if !from_dev.eq_ignore_ascii_case(own_device) {
            let Ok(devices) = self.realtime.get("/me/devices").await else {
                self.reject_remote_spawn(
                    &msg.id,
                    own_device,
                    "Could not verify sender computer against your account devices.",
                )
                .await;
                return;
            };
            let Some(peer) = parse_owner_device_peer(&devices, &from_dev) else {
                self.reject_remote_spawn(
                    &msg.id,
                    own_device,
                    "Sender computer does not belong to your account.",
                )
                .await;
                return;
            };
            if peer.revoked || !peer.confirmed {
                self.reject_remote_spawn(
                    &msg.id,
                    own_device,
                    "Sender computer is revoked or not confirmed on a trusted device.",
                )
                .await;
                return;
            }
        }

        let depth = payload["depth"]
            .as_u64()
            .and_then(|d| u32::try_from(d).ok())
            .unwrap_or(1);
        let max_depth = self
            .helpers
            .nested_worker_max_depth()
            .min(HARD_MAX_NESTED_DEPTH);
        if depth > max_depth {
            self.reject_remote_spawn(
                &msg.id,
                own_device,
                format!("Worker nesting depth limit ({max_depth}) exceeded for remote spawn."),
            )
            .await;
            return;
        }

        let agent_id = payload["agent"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let Some(engine) = crate::engine::EngineKind::from_id(&agent_id) else {
            self.reject_remote_spawn(
                &msg.id,
                own_device,
                format!("Unknown agent “{agent_id}” for remote spawn."),
            )
            .await;
            return;
        };
        if let Some(problem) = engine.chat_problem() {
            self.reject_remote_spawn(&msg.id, own_device, problem).await;
            return;
        }
        if crate::engine::bot_lockdown::helper_run(engine).is_none() {
            self.reject_remote_spawn(
                &msg.id,
                own_device,
                format!(
                    "{} has no sandbox Misty can use on this computer.",
                    engine.display_name()
                ),
            )
            .await;
            return;
        }

        let task = payload["task"].as_str().unwrap_or("").trim();
        if task.is_empty() || task.chars().count() > super::TASK_CHARS {
            self.reject_remote_spawn(
                &msg.id,
                own_device,
                format!(
                    "Remote spawn requires instructions of 1 to {} characters.",
                    super::TASK_CHARS
                ),
            )
            .await;
            return;
        }
        let title_raw = payload["title"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| task.lines().next().unwrap_or(task));
        let title = clip(title_raw, super::TITLE_CHARS);

        let folder_hint = payload["target_folder"].as_str().unwrap_or("");
        let folder = match self.resolve_remote_spawn_folder(folder_hint) {
            Ok(folder) => folder,
            Err(why) => {
                self.reject_remote_spawn(&msg.id, own_device, why).await;
                return;
            }
        };

        let parent_run_id = payload["parent_run_id"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_owned();
        let parent_conv_id = payload["parent_conversation_id"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| msg.from_conversation_id.trim())
            .to_owned();
        let family_id = if parent_run_id.is_empty() {
            format!("rfam_{}", msg.id)
        } else {
            parent_run_id.clone()
        };
        if self.helpers.started_by_family(&family_id) >= super::PER_JOB {
            self.reject_remote_spawn(
                &msg.id,
                own_device,
                format!("One job can start up to {} agents.", super::PER_JOB),
            )
            .await;
            return;
        }

        let id = if msg.id.trim().is_empty() {
            random_id("rspawn_")
        } else {
            msg.id.trim().to_owned()
        };
        let run_id = random_id("bhrun_");
        let session_id = if msg.to_conversation_id.trim().is_empty() {
            format!("remote_spawn_{id}")
        } else {
            msg.to_conversation_id.trim().to_owned()
        };
        let workspace_id = self
            .project_bridge
            .folders
            .workspace_of(&folder)
            .unwrap_or_default();
        let project_name = HelperPlan::folder_name(&folder);
        let helper = Helper {
            id: id.clone(),
            job_id: parent_run_id.clone(),
            family_id: family_id.clone(),
            bot_id: String::new(),
            target_kind: crate::host::runs::wakes::WakeTargetKind::Chat,
            run_id: run_id.clone(),
            thread: parent_conv_id.clone(),
            turn: parent_run_id.clone(),
            session: session_id.clone(),
            workspace_id: workspace_id.clone(),
            project_name: project_name.clone(),
            engine,
            title: title.clone(),
            task: task.to_owned(),
            state: HelperState::Working,
            answer: String::new(),
            started_ms: now_ms(),
            stop: Arc::new(tokio::sync::Notify::new()),
        };

        let parent_config = HostMcpRun {
            run_token: String::new(),
            job_id: parent_run_id.clone(),
            bot_id: String::new(),
            session_id: parent_conv_id.clone(),
            provider: engine.id().to_owned(),
            caller: crate::tools::CallerKind::OrdinaryChat,
            mode: crate::tools::PermissionMode::Ask,
            card: crate::tools::BotCardScope {
                allowed_projects: vec![folder.to_string_lossy().into_owned()],
                ..Default::default()
            },
            daily_minutes_limit: 0,
            daily_usd_limit_cents: 0,
            run_pass_token: String::new(),
            api_base: self.realtime.status().api_base,
            active_job: None,
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: "remote_spawn".to_owned(),
            parent_job_id: parent_run_id.clone(),
            family_id: family_id.clone(),
            depth: depth.saturating_sub(1),
            inside_ask_turn: false,
        };

        let scope = super::BotHelpers::scope_key(&parent_conv_id, &parent_run_id);
        self.helpers.add(&scope, helper.clone());
        self.keep_helper(&helper);
        self.show_helper(&helper);

        let granted = match self
            .begin_run(NewRun {
                id: helper.run_id.clone(),
                session_id: helper.session.clone(),
                title: helper.title.clone(),
                spaces: Vec::new(),
                parent_run_id: parent_run_id.clone(),
                family_id: family_id.clone(),
                depth,
                ..NewRun::default()
            })
            .await
        {
            Ok(granted) => granted,
            Err((_, why)) => {
                self.end_helper(
                    &parent_config,
                    &helper.run_id,
                    HelperState::Failed,
                    why.clone(),
                )
                .await;
                self.reject_remote_spawn(&msg.id, own_device, why).await;
                return;
            }
        };

        if let Err(why) = self
            .start_helper(&parent_config, &helper, &folder, granted)
            .await
        {
            self.end_helper(
                &parent_config,
                &helper.run_id,
                HelperState::Failed,
                why.clone(),
            )
            .await;
            self.reject_remote_spawn(&msg.id, own_device, why).await;
            return;
        }

        let _ = account;
        self.emit_comm_event(json!({
            "atMs": now_ms() as i64,
            "kind": "spawn",
            "fromAgentId": parent_conv_id,
            "fromLabel": msg.from_label,
            "fromHostId": msg.from_device_id,
            "fromRole": "thread",
            "toAgentId": helper.id,
            "toLabel": helper.title,
            "toHostId": own_device,
            "toRole": "worker",
            "conversationId": helper.session,
            "parentConversationId": parent_conv_id,
            "summary": format!(
                "Started {} in {project_name}: {}",
                helper.engine.display_name(),
                helper.title
            ),
            "body": clip(&helper.task, 8_000),
            "status": "running",
            "exchangeId": msg.id,
        }));

        let ack = json!({
            "started": true,
            "id": helper.id,
            "run_id": helper.run_id,
            "session_id": helper.session,
            "agent": helper.engine.id(),
            "folder": folder.to_string_lossy(),
        })
        .to_string();
        let _ = post_relay_reply(&self.realtime, &msg.id, own_device, &ack, false).await;
    }

    /// Polls inbound cross-computer messages queued for this computer (`/v1/me/agent-messages`)
    /// and delivers each one to its local same-owner active session (or starts a validated
    /// `agent_spawn` child agent), posting replies back when requested.
    pub(crate) async fn deliver_pending_agent_messages(self: &Arc<Self>) -> usize {
        let own_device = self.own_device_id();
        if own_device.is_empty() {
            return 0;
        }
        let Ok(pending) = poll_pending_for_device(&self.realtime, &own_device, 10).await else {
            return 0;
        };
        let account = self.account_id();
        let mut handled = 0;
        for msg in pending {
            handled += 1;
            if !account.is_empty()
                && !msg.owner_user_id.trim().is_empty()
                && msg.owner_user_id.trim() != account
            {
                let _ = post_relay_reply(
                    &self.realtime,
                    &msg.id,
                    &own_device,
                    "Rejected cross-owner relayed message.",
                    true,
                )
                .await;
                continue;
            }
            if self.device_trust.is_removed(&msg.from_device_id) {
                let _ = post_relay_reply(
                    &self.realtime,
                    &msg.id,
                    &own_device,
                    "Rejected relayed message from a removed device.",
                    true,
                )
                .await;
                continue;
            }
            if let Ok(payload) = serde_json::from_str::<Value>(&msg.body) {
                if payload["kind"].as_str() == Some("agent_spawn") {
                    self.handle_remote_agent_spawn(&msg, &payload, &own_device, &account)
                        .await;
                    continue;
                }
            }
            let Some(target) = self.resolve_local_same_owner_target(
                &account,
                Some(&msg.to_conversation_id),
                Some(&msg.to_conversation_id),
            ) else {
                let _ = post_relay_reply(
                    &self.realtime,
                    &msg.id,
                    &own_device,
                    "No active local session matched the target conversation on this computer.",
                    true,
                )
                .await;
                continue;
            };
            let turn_id = random_id("rlyt_");
            let prompt = format!(
                "[Relayed message from your owner's agent “{}” on device {}]\n{}",
                msg.from_label, msg.from_device_id, msg.body
            );
            let input = crate::engine::harness::TurnInput {
                turn: crate::engine::TurnId::from(turn_id.as_str()),
                text: prompt,
                attachments: Vec::new(),
                sender: self.owner_actor_id("agent-relay"),
                intent: crate::engine::items::InputIntent::TurnStart,
            };
            let Ok(raw_input) = serde_json::to_string(&input) else {
                continue;
            };
            let listener = msg
                .wait_for_reply
                .then(|| self.hear_session(&target.session_key));
            let sent = self.engines.send(
                &target.session_key,
                turn_id.clone(),
                &raw_input,
                turn_id.clone(),
                Vec::new(),
            );
            let Ok(fut) = sent else {
                if let Some((sink, _)) = listener {
                    self.clients.remove_broadcast_sink(sink);
                }
                let _ = post_relay_reply(
                    &self.realtime,
                    &msg.id,
                    &own_device,
                    "Could not deliver relayed message to the local engine session.",
                    true,
                )
                .await;
                continue;
            };
            if let Err(err) = fut.await {
                if let Some((sink, _)) = listener {
                    self.clients.remove_broadcast_sink(sink);
                }
                let _ = post_relay_reply(
                    &self.realtime,
                    &msg.id,
                    &own_device,
                    &format!("Local delivery failed: {err}"),
                    true,
                )
                .await;
                continue;
            }
            if let Some((sink, mut events)) = listener {
                let this = Arc::clone(self);
                let own_dev = own_device.clone();
                let msg_id = msg.id.clone();
                let from_dev = msg.from_device_id.clone();
                let from_conv = msg.from_conversation_id.clone();
                let to_label = target.label.clone();
                self.runtime.spawn(async move {
                    let mut reply = String::new();
                    let failed;
                    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
                    loop {
                        let Ok(Some(HostEvent::EngineOutput { output, .. })) =
                            tokio::time::timeout_at(deadline, events.recv()).await
                        else {
                            failed = reply.is_empty();
                            break;
                        };
                        let Ok(parsed) = serde_json::from_str::<Value>(&output) else {
                            continue;
                        };
                        let data = &parsed["data"];
                        if data["turnId"].as_str() != Some(turn_id.as_str()) {
                            continue;
                        }
                        if parsed["type"].as_str() == Some("item_upserted")
                            && data["type"].as_str() == Some("assistant_message")
                        {
                            if let Some(t) = data["text"].as_str().filter(|s| !s.trim().is_empty())
                            {
                                reply = t.to_owned();
                            }
                        } else if parsed["type"].as_str() == Some("terminal") {
                            failed = data["outcome"].as_str() != Some("completed");
                            if failed && reply.is_empty() {
                                reply = data["failure"]["message"]
                                    .as_str()
                                    .unwrap_or("Target agent failed.")
                                    .to_owned();
                            }
                            break;
                        }
                    }
                    this.clients.remove_broadcast_sink(sink);
                    let _ =
                        post_relay_reply(&this.realtime, &msg_id, &own_dev, &reply, failed).await;
                    this.emit_comm_event(json!({
                        "atMs": now_ms() as i64,
                        "kind": "reply",
                        "fromAgentId": target.session_key,
                        "fromLabel": to_label,
                        "fromHostId": own_dev,
                        "toAgentId": from_conv,
                        "toHostId": from_dev,
                        "conversationId": target.session_key,
                        "summary": format!("Posted cross-host reply from {to_label}"),
                        "body": clip(&reply, 8_000),
                        "status": if failed { "failed" } else { "replied" },
                        "exchangeId": msg_id,
                    }));
                });
            }
        }
        handled
    }

    fn resolve_local_same_owner_target(
        &self,
        caller_account: &str,
        target_conv: Option<&str>,
        target_agent: Option<&str>,
    ) -> Option<ResolvedLocalTarget> {
        let matches_id = |candidate: &str| {
            target_conv.is_some_and(|want| candidate == want)
                || target_agent.is_some_and(|want| candidate == want)
        };
        // 1. Check helpers started on this computer first (always same owner on this host).
        let helper = self
            .helpers
            .that(|h| matches_id(&h.id) || matches_id(&h.run_id) || matches_id(&h.session));
        if let Some(h) = helper.into_iter().next() {
            return Some(ResolvedLocalTarget {
                session_key: h.session,
                label: h.title,
                role: "worker".to_owned(),
            });
        }
        // 2. Check ANY active engine session belonging to the SAME owner account.
        for info in self.engines.list() {
            if !caller_account.is_empty()
                && !info.account.is_empty()
                && info.account != caller_account
            {
                continue;
            }
            if matches_id(&info.session)
                || matches_id(&info.run_id)
                || info.native_session.as_deref().is_some_and(matches_id)
            {
                return Some(ResolvedLocalTarget {
                    session_key: info.session,
                    label: info.engine,
                    role: "thread".to_owned(),
                });
            }
        }
        None
    }
}

struct ResolvedLocalTarget {
    session_key: String,
    label: String,
    role: String,
}

pub(crate) fn format_plan_extra_confirmation(plan: &HelperPlan) -> Option<String> {
    let mut notes = Vec::new();
    let outside: Vec<String> = plan.outside_folder_names();
    if !outside.is_empty() {
        notes.push(format!(
            "Folder access outside this chat's current folder: {}",
            outside.join(", ")
        ));
    }
    let remote = plan.remote_host_ids();
    if !remote.is_empty() {
        notes.push(format!("Remote computer target: {}", remote.join(", ")));
    }
    if notes.is_empty() {
        None
    } else {
        Some(notes.join(". "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forbidden_system_and_misty_folders_are_rejected() {
        assert!(is_forbidden_folder(Path::new("/")));
        assert!(is_forbidden_folder(Path::new("/etc")));
        assert!(is_forbidden_folder(Path::new("/System/Library")));
        if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
            assert!(is_forbidden_folder(&home.join(".misty/data")));
            assert!(is_forbidden_folder(&home.join(".ssh")));
        }
    }

    #[test]
    fn relative_and_parent_traversal_paths_are_rejected() {
        assert!(validate_outside_folder_path("relative/path").is_err());
        assert!(validate_outside_folder_path("/tmp/../etc").is_err());
        assert!(validate_outside_folder_path("").is_err());
    }
}
