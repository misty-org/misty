//! Real host-side MCP action execution dispatcher for `HostMcpServer`.
//!
//! - Local code/file actions execute directly inside `crates/host` (`code_work` clean clone +
//!   OS-locked command runner, bounded scratch/project files) and record Misty proof facts.
//! - Server actions hit real Misty Server REST routes authenticated STRICTLY with the job's
//!   short-lived capability-limited run pass (`Authorization: Bearer mrp_<token>`).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::tools::{CallerKind, HostAction};
use reqwest::Method;
use serde_json::{json, Value};

use crate::host::bots::bot_exchanges::{AskRequest, DelegateRequest};
use crate::host::bots::bot_helpers::HelperPlan;
use crate::host::bots::bot_jobs::RecordedFact;
use crate::host::mcp::mcp_call::{blocking, change_sent, note_unreachable};
use crate::host::mcp::mcp_server::{
    report_progress, DispatchContext, DispatchOutput, HostMcpRun, HostMcpServer,
};
use crate::host::projects::code_work::{
    create_draft_pr, inspect_job_change, load_change_meta, now_iso, prepare_clean_clone_for_job,
    push_job_change, push_working_branch, run_locked_command_until, save_change_meta,
    CodeWorkError, CommandOutcome, JobChangeMeta, LockedCommandRequest,
};
use crate::host::projects::open_files::RunFolders;

#[path = "mcp_recall.rs"]
mod recall_here;

use super::pass::PassFailure;
use super::requests::{
    ask, changes_nothing, get, given, send, shared_build_chats_list_ask,
    shared_workspace_chat_read_ask, shared_workspace_chats_list_ask, undo_hint,
    wrap_shared_workspace_chat_reference, Ask, PAGE_FIELDS,
};

pub(super) fn str_field<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("").trim()
}

/// One part of a path. A part of only dots would lead somewhere else, so it becomes one that names nothing.
pub(super) fn enc(raw: &str) -> String {
    if matches!(raw, "." | "..") {
        return "_".to_owned();
    }
    let part: String = url::form_urlencoded::byte_serialize(raw.as_bytes()).collect();
    part.replace('+', "%20")
}

/// The texts in a list an agent gave.
pub(super) fn texts(args: &Value, key: &str) -> Vec<String> {
    let list = args[key].as_array().into_iter().flatten();
    list.filter_map(|v| v.as_str().map(str::to_owned)).collect()
}

/// Something a tool did, for the proof of its run.
pub(super) fn fact(kind: &str, summary: String, passed: bool) -> RecordedFact {
    RecordedFact {
        id: String::new(),
        at: now_iso(),
        kind: kind.to_owned(),
        summary,
        exit_code: None,
        passed: Some(passed),
        url: None,
        details: None,
        data: None,
    }
}

/// Waits for something slow, and says every two seconds that it isn't there yet.
async fn waiting<T>(work: impl Future<Output = T>, still: &str) -> T {
    let mut work = std::pin::pin!(work);
    let mut ticker = tokio::time::interval(Duration::from_secs(2));
    ticker.tick().await;
    loop {
        tokio::select! {
            done = &mut work => return done,
            _ = ticker.tick() => report_progress(still).await,
        }
    }
}

pub(super) fn qs(pairs: &[(&str, &str)]) -> String {
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    let mut any = false;
    for (k, v) in pairs {
        if !v.is_empty() {
            ser.append_pair(k, v);
            any = true;
        }
    }
    if any {
        format!("?{}", ser.finish())
    } else {
        String::new()
    }
}

/// The words of a chat: what was asked, what was answered and which tools were used on the way.
fn readable_turns(args: &Value, answer: &Value) -> Value {
    let read = crate::host::remote::remote_control::parse_saved_turns("", answer);
    let limit = args["limit"]
        .as_u64()
        .and_then(|limit| usize::try_from(limit).ok())
        .unwrap_or(usize::MAX);
    let left_out = read.len().saturating_sub(limit);
    let turns: Vec<Value> = read
        .iter()
        .skip(left_out)
        .map(|turn| {
            json!({
                "id": turn.id,
                "started_at": turn.started_at,
                "asked": turn.prompt,
                "answered": turn.assistant_reply,
                "tools": turn.tool_summaries,
                "taint_outside": turn.taint_outside,
            })
        })
        .collect();
    json!({
        "turns": turns,
        "has_more": left_out > 0 || answer["has_more"] == true,
    })
}

/// A patch short enough for an agent to read, and whether some of it was left out.
fn short_patch(mut patch: String) -> (String, bool) {
    const MOST: usize = 100_000;
    let is_cut = patch.len() > MOST;
    patch.truncate(patch.floor_char_boundary(MOST));
    (patch, is_cut)
}

/// What changed in a folder since its last commit. New files are named, as Git names them.
fn folder_diff(folder: &Path) -> Result<Value, String> {
    let git = |args: &[&str]| super::extra::git_in(folder, args);
    let new_files = git(&["ls-files", "--others", "--exclude-standard"])?;
    // A project without a commit yet has nothing to compare with.
    let has_commit = git(&["rev-parse", "--verify", "-q", "HEAD"]).is_ok();
    let since: &[&str] = if has_commit { &["HEAD"] } else { &["--cached"] };
    let diff = |more: &[&str]| {
        let mut args = vec!["diff", "--no-ext-diff"];
        args.extend(more);
        args.extend(since);
        git(&args)
    };
    let (patch, cut) = short_patch(diff(&[])?);
    Ok(json!({
        "diff_stat": diff(&["--stat"])?.trim(),
        "patch": patch,
        "patch_cut": cut,
        "new_files": new_files.lines().take(200).collect::<Vec<_>>(),
    }))
}

/// Kills a command when the call that started it is given up.
#[derive(Default)]
pub(super) struct StopOnDrop(pub(super) Arc<std::sync::atomic::AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl HostMcpServer {
    pub(super) fn require_server_base<'a>(
        &self,
        config: &'a HostMcpRun,
    ) -> Result<&'a str, String> {
        let Some(base) = config.api_base.as_deref().filter(|b| !b.is_empty()) else {
            note_unreachable();
            return Err("Server connection is unavailable for this action.".into());
        };
        let active_pass = self.current_run_pass(config);
        // What the person typed goes with their own sign-in instead.
        if !active_pass.starts_with("mrp_") && !super::person::is_person(config) {
            return Err(
                "Refused server call: run must authenticate with a capability-limited run pass (mrp_...)."
                    .into(),
            );
        }
        Ok(base.trim_end_matches('/'))
    }

    pub(crate) async fn dispatch_action(
        &self,
        config: &HostMcpRun,
        action: HostAction,
        helper_plan: Option<HelperPlan>,
        args: &Value,
        ctx: &DispatchContext<'_>,
    ) -> Result<DispatchOutput, String> {
        match action {
            // Actions that may return MCP images directly:
            HostAction::Browser(browser_action) => {
                self.exec_browser_via_app(config, browser_action, args)
                    .await
            }
            HostAction::Office(office_action) => {
                self.exec_headless_office(config, ctx, office_action, args)
                    .await
            }
            HostAction::LibraryRead => self.exec_library_read(config, ctx, args).await,
            HostAction::Mcp(step) => self.exec_mcp_step(config, step, args).await,
            other => self
                .dispatch_json_action(config, other, helper_plan, args, ctx)
                .await
                .map(DispatchOutput::json),
        }
    }

    async fn dispatch_json_action(
        &self,
        config: &HostMcpRun,
        action: HostAction,
        helper_plan: Option<HelperPlan>,
        args: &Value,
        ctx: &DispatchContext<'_>,
    ) -> Result<Value, String> {
        if let Some(ask) = ask(action, args) {
            return self.exec_ask(config, ctx, action, args, ask).await;
        }
        let files =
            |tool: &str| blocking(|| self.files_tool(config, tool, args, ctx.owner_approved));
        match action {
            // On this computer: commands, Git, files, agents and Bots.
            HostAction::CommandClonePrepare => {
                report_progress("Preparing clean project copy...").await;
                self.exec_clone_prepare(config, args)
            }
            HostAction::CommandRun => self.exec_locked_command_async(config, args, false).await,
            HostAction::CommandTest => self.exec_locked_command_async(config, args, true).await,
            HostAction::CommandInstall => self.exec_command_install_async(config, args).await,
            HostAction::CommandDiff => blocking(|| self.exec_command_diff(config, args)),
            HostAction::ForgeBranchPush => blocking(|| self.exec_forge_branch_push(config, args)),
            HostAction::ForgePrCreateDraft => {
                blocking(|| self.exec_forge_pr_create_draft(config, args))
            }
            HostAction::ForgeExtra(forge_action) => {
                blocking(|| self.exec_forge_extra(config, forge_action, args))
            }
            HostAction::Worktree(worktree_action) => blocking(|| {
                self.exec_worktree_action(config, worktree_action, args, ctx.owner_approved)
            }),
            HostAction::FilesPlaces => blocking(|| self.exec_files_places(config)),
            HostAction::FilesList => files("files.list"),
            HostAction::FilesRead => files("files.read"),
            HostAction::FilesWrite => files("files.write"),
            HostAction::FilesEdit => files("files.edit"),
            HostAction::FilesMove => files("files.move"),
            HostAction::FilesTrash => files("files.trash"),
            HostAction::FilesExtra(extra) => files(super::chat_local::files_tool_name(extra)),
            HostAction::Device(device_action) => {
                blocking(|| self.exec_device_action(config, device_action, args))
            }
            HostAction::DeviceStep(step) => blocking(|| self.exec_device_step(config, step, args)),
            HostAction::ForgeStep(step) => blocking(|| self.exec_forge_step(config, step, args)),
            HostAction::ChatWork(work) => {
                self.control()?
                    .chat_work(config, work, args, ctx.taint)
                    .await
            }
            HostAction::ProjectsList => blocking(|| self.exec_projects_list(config)),
            HostAction::ProjectsSearch => {
                blocking(|| self.exec_projects_search(config, args, ctx.owner_approved))
            }
            HostAction::AgentsList => self.control()?.list_ticket_agents(config),
            HostAction::AgentsStart => {
                let control = self.control()?;
                let plan = match helper_plan {
                    Some(plan) => plan,
                    None => control.plan_agents(config, args)?,
                };
                control.start_ticket_agents(config, plan).await
            }
            HostAction::AgentsWait => {
                let control = self.control()?;
                report_progress("Waiting for agents to finish...").await;
                let work = control.wait_for_ticket_agents(config);
                waiting(work, "Still waiting for agents to finish...").await
            }
            HostAction::AgentsMessage => self.control()?.message_ticket_agent(config, args),
            HostAction::AgentsSendMessage => {
                let control = self.control()?;
                control.send_agent_message(config, args).await
            }
            HostAction::AgentsStop => {
                let control = self.control()?;
                control.stop_ticket_agent(config, args).await
            }
            HostAction::BotsUpdateSelf => self.exec_bots_update_self(config, args).await,
            HostAction::BotsPropose => blocking(|| self.exec_bots_propose(config, args)),
            HostAction::BotsChecklist => self.exec_bots_checklist(config, args).await,
            HostAction::ProposalsCreate => blocking(|| self.exec_proposals_create(config, args)),
            HostAction::SecretsRequest => blocking(|| self.exec_secrets_request(config, args)),
            HostAction::SecretsHttp => self.exec_secrets_http(config, args).await,
            HostAction::AutomationsList => {
                self.control()?.tool_automations_list(config, args).await
            }
            HostAction::AutomationsGet => self.control()?.tool_automations_get(config, args).await,
            HostAction::AutomationsSave => {
                let answer = self.control()?.tool_automations_save(config, args).await?;
                self.note_schedule(config, args, &answer);
                Ok(answer)
            }
            HostAction::AutomationsSetEnabled => {
                self.control()?
                    .tool_automations_set_enabled(config, args)
                    .await
            }
            HostAction::AutomationsTrash => {
                self.control()?.tool_automations_trash(config, args).await
            }
            HostAction::AutomationsRunNow => {
                self.control()?.tool_automations_run_now(config, args).await
            }
            HostAction::AutomationsHistory => {
                self.control()?.tool_automations_history(config, args).await
            }
            HostAction::Browser(_)
            | HostAction::Office(_)
            | HostAction::LibraryRead
            | HostAction::Mcp(_) => {
                unreachable!("handled directly by dispatch_action")
            }

            // On the server, always with the run's own pass.
            HostAction::PermissionsRead => self.exec_permissions_read(config, ctx, args).await,

            HostAction::MemoryRecall => self.exec_memory_recall(config, ctx, args).await,
            HostAction::MemoryOpen => {
                let base = self.require_server_base(config)?;
                let place = crate::engine::memory_brief::place(str_field(args, "id"))?;
                self.run_pass_json_ctx(config, ctx, Method::GET, &format!("{base}{place}"), None)
                    .await
            }
            HostAction::MemoryRemember => {
                let base = self.require_server_base(config)?;
                let (path, body) =
                    crate::engine::memory_brief::kept(args, "", ctx.taint.from_outside)?;
                self.run_pass_json_ctx(
                    config,
                    ctx,
                    Method::POST,
                    &format!("{base}{path}"),
                    Some(body),
                )
                .await
            }
            HostAction::MemoryForget => {
                let base = self.require_server_base(config)?;
                let id = str_field(args, "id");
                let place = crate::engine::memory_brief::place(id)?;
                if id.starts_with("evt_") {
                    return Err("Only the owner can take a past chat or job out of memory.".into());
                }
                if !id.starts_with("mf_") {
                    return self
                        .run_pass_json_ctx(
                            config,
                            ctx,
                            Method::DELETE,
                            &format!("{base}{place}"),
                            None,
                        )
                        .await;
                }
                let file = self
                    .run_pass_json_ctx(config, ctx, Method::GET, &format!("{base}{place}"), None)
                    .await?;
                self.run_pass_json_ctx(
                    config,
                    ctx,
                    Method::POST,
                    &format!("{base}{place}/trash"),
                    Some(json!({ "expected_version": file["version"] })),
                )
                .await
            }

            HostAction::PagesCreate => self.exec_pages_create(config, ctx, args).await,
            HostAction::SpacesMessagesSearch => self.exec_messages_search(config, ctx, args).await,
            HostAction::Team(team_action) => {
                self.dispatch_team_action(config, ctx, team_action, args)
                    .await
            }

            // --- BOTS & BOT-TO-BOT ---
            HostAction::BotsAsk => {
                let base = self.require_server_base(config)?;
                let control = self.control()?;
                let card = ctx.target_bot.ok_or_else(|| {
                    "That Bot's card could not be checked, so it can't be asked.".to_owned()
                })?;
                let ask_req = AskRequest {
                    from_bot_id: config.bot_id.clone(),
                    from_job_id: config.job_id.clone(),
                    from_provider: config.provider.clone(),
                    from_daily_minutes_limit: config.daily_minutes_limit,
                    from_daily_usd_limit_cents: config.daily_usd_limit_cents,
                    to_bot_id: card.bot_id.clone(),
                    question: str_field(args, "question").to_owned(),
                    inside_ask_turn: config.inside_ask_turn,
                };
                let plan = self
                    .exchanges_ref()
                    .plan_ask(&ask_req, self.local_db_ref())
                    .map_err(|e| e.to_string())?;
                self.run_pass_json_ctx(
                    config,
                    ctx,
                    Method::POST,
                    &format!("{base}/me/bots/exchanges/ask"),
                    Some(json!({
                        "id": plan.exchange_id,
                        "kind": "ask",
                        "to_bot_id": plan.to_bot_id,
                        "request_text": ask_req.question,
                        "taint_private": ctx.taint.is_private(),
                        "taint_outside": ctx.taint.from_outside,
                        "taint_sources": ctx.taint.labels(),
                    })),
                )
                .await?;
                report_progress("Waiting for the other Bot's answer...").await;
                let question = crate::host::threads::bot_questions::Question {
                    exchange_id: plan.exchange_id,
                    card: card.clone(),
                    text: ask_req.question,
                    allowed_tools: plan.allowed_tools,
                };
                waiting(
                    control.ask_bot(config, question),
                    "Still waiting for the other Bot's answer...",
                )
                .await
            }
            HostAction::BotsDelegate => {
                let base = self.require_server_base(config)?;
                let target = ctx.target_bot.ok_or_else(|| {
                    "Target Bot card could not be verified before delegation.".to_owned()
                })?;
                let (origin_kind, parent_job_id) = config
                    .active_job
                    .as_ref()
                    .map(|j| {
                        let g = j.lock().unwrap_or_else(|e| e.into_inner());
                        (g.origin_kind.clone(), g.parent_job_id.clone())
                    })
                    .unwrap_or_else(|| (config.origin_kind.clone(), config.parent_job_id.clone()));
                if config.caller == crate::tools::CallerKind::OrdinaryChat
                    && config.origin_kind == "agent"
                {
                    // It is gone when the Bot is done, so nobody would hear the answer.
                    return Err("Only the chat or Bot that started you can hand work to a Bot. Say in your reply what you need from it.".into());
                }
                let delegate_req = DelegateRequest {
                    from_caller: config.caller,
                    from_session_id: config.session_id.clone(),
                    from_family_id: config.family().to_owned(),
                    request_id: ctx.idempotency_key.unwrap_or_default().to_owned(),
                    from_bot_id: config.bot_id.clone(),
                    from_job_id: config.job_id.clone(),
                    from_origin_kind: origin_kind,
                    from_parent_job_id: parent_job_id,
                    from_depth: config.depth,
                    from_mode: config.mode,
                    from_card: config.card.clone(),
                    from_taint: ctx.taint.clone(),
                    to_bot_id: target.bot_id.clone(),
                    to_default_device_id: target.default_device_id.clone(),
                    to_mode: target.permission_mode,
                    to_card: target.scope.clone(),
                    prompt: str_field(args, "prompt").to_owned(),
                    space_ids: texts(args, "spaceIds"),
                };
                let plan = self
                    .exchanges_ref()
                    .plan_delegate_with_approval(&delegate_req, ctx.owner_approved, ctx.permit)
                    .map_err(|e| e.to_string())?;
                let asked = self
                    .run_pass_json_ctx(
                        config,
                        ctx,
                        Method::POST,
                        &format!("{base}/me/bots/exchanges/delegate"),
                        Some(json!({
                            "id": plan.exchange_id,
                            "kind": "delegate",
                            "to_bot_id": plan.to_bot_id,
                            "device_id": plan.target_device_id,
                            "parent_run_id": plan.parent_run_id,
                            "request_text": delegate_req.prompt,
                            "taint_private": plan.taint_private,
                            "taint_outside": plan.taint_outside,
                            "taint_sources": plan.taint_sources,
                            "ttl_seconds": crate::host::bots::bot_exchanges::DELEGATE_EXPIRY_SECS,
                        })),
                    )
                    .await;
                // Nothing is sent to the other Bot's computer for a request the server didn't take.
                let mut reply = asked.inspect_err(|_| {
                    self.exchanges_ref().answered(&plan.exchange_id);
                })?;
                let child_queue_id = reply["queue_entry_id"]
                    .as_str()
                    .or_else(|| reply["id"].as_str())
                    .unwrap_or(&plan.exchange_id)
                    .to_owned();
                self.exchanges_ref().bind_child_queue_entry(
                    &config.job_id,
                    &plan.exchange_id,
                    child_queue_id,
                );
                if let Some(obj) = reply.as_object_mut() {
                    obj.insert("effective_mode".into(), json!(plan.effective_mode));
                    obj.insert("depth".into(), json!(plan.depth));
                    obj.insert("parent_run_id".into(), json!(plan.parent_run_id));
                    obj.insert(
                        "release_sender_queue_lock".into(),
                        json!(plan.release_sender_queue_lock),
                    );
                    obj.insert("target_device_id".into(), json!(plan.target_device_id));
                }
                Ok(reply)
            }

            HostAction::ChatsList => {
                let mut chats = self
                    .send_ask(config, ctx, get("/me/agent-sessions".into()))
                    .await?;
                if let (Some(limit), Some(list)) =
                    (args["limit"].as_u64(), chats["sessions"].as_array_mut())
                {
                    list.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
                }
                if let Ok(shared_raw) = self
                    .send_ask(config, ctx, shared_build_chats_list_ask(args))
                    .await
                {
                    let shared = &shared_raw["chats"];
                    if shared.as_array().is_some_and(|list| !list.is_empty()) && chats.is_object() {
                        chats["shared_with_me"] = shared.clone();
                    }
                }
                Ok(chats)
            }
            HostAction::ChatsSharedList => {
                self.send_ask(config, ctx, shared_workspace_chats_list_ask(args))
                    .await
            }
            HostAction::ChatsSharedRead => {
                let raw = self
                    .send_ask(config, ctx, shared_workspace_chat_read_ask(args))
                    .await?;
                self.record_outside_read(
                    &config.run_token,
                    &format!("shared workspace chat {}", str_field(args, "chatId")),
                );
                Ok(wrap_shared_workspace_chat_reference(
                    str_field(args, "spaceId"),
                    str_field(args, "workspaceId"),
                    str_field(args, "chatId"),
                    &raw,
                ))
            }
            HostAction::LibraryCommentsList => {
                let req = crate::tools::comments::build_comments_list_request(args)?;
                let mut answer = self.send_ask(config, ctx, get(req.path)).await?;
                if args.get("mirrorToWorkspace").and_then(Value::as_bool) == Some(true) {
                    let space_id = str_field(args, "spaceId");
                    let artifact_id = str_field(args, "artifactId");
                    let workspace_dir = match str_field(args, "workspaceFolder") {
                        "" => config
                            .card
                            .allowed_projects
                            .first()
                            .map_or("", |p| p.trim()),
                        named => named,
                    };
                    if !artifact_id.is_empty() && !workspace_dir.is_empty() {
                        if let Some(threads) = answer.get("threads").and_then(Value::as_array) {
                            let artifact_name = threads
                                .first()
                                .and_then(|t| t.get("artifact_name").and_then(Value::as_str))
                                .unwrap_or(artifact_id);
                            let parsed_threads: Vec<crate::tools::comments::MirroredCommentThread> =
                                serde_json::from_value(Value::Array(threads.clone()))
                                    .unwrap_or_default();
                            if let Ok(path) =
                                crate::tools::comments::mirror_open_comments_to_workspace(
                                    Path::new(workspace_dir),
                                    space_id,
                                    artifact_id,
                                    artifact_name,
                                    &parsed_threads,
                                )
                            {
                                if let Some(obj) = answer.as_object_mut() {
                                    obj.insert(
                                        "mirroredPath".into(),
                                        Value::String(path.to_string_lossy().into_owned()),
                                    );
                                }
                            }
                        }
                    }
                }
                Ok(answer)
            }
            HostAction::LibraryCommentsReply => {
                let req = crate::tools::comments::build_comments_reply_request(args)?;
                let body = req.body.unwrap_or_else(|| json!({}));
                self.send_ask(config, ctx, send(Method::POST, req.path, body))
                    .await
            }
            HostAction::LibraryCommentsResolve => {
                let mut given = args.clone();
                if let (None, Some(resolved)) = (args.get("status"), args["resolved"].as_bool()) {
                    given["status"] = json!(if resolved { "resolved" } else { "open" });
                }
                let req = crate::tools::comments::build_comments_resolve_request(&given)?;
                let body = req.body.unwrap_or_else(|| json!({}));
                self.send_ask(config, ctx, send(Method::POST, req.path, body))
                    .await
            }
            HostAction::ExtraServer(extra_action) => {
                self.dispatch_extra_server_action(config, ctx, extra_action, args)
                    .await
            }
            other => Err(format!("{other:?} has no request of its own.")),
        }
    }

    pub(super) async fn send_ask(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        ask: Ask,
    ) -> Result<Value, String> {
        let base = self.require_server_base(config)?;
        let url = format!("{base}{}", ask.path);
        self.run_pass_json_ctx(config, ctx, ask.method, &url, ask.body)
            .await
    }

    /// One of the tools that are a single request, with what has to be looked at before and after it.
    async fn exec_ask(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        action: HostAction,
        args: &Value,
        ask: Ask,
    ) -> Result<Value, String> {
        if let HostAction::Team(action) = action {
            self.check_team_request(config, action, args).await?;
        }
        if changes_nothing(&ask) {
            return Err("Nothing to change was given.".into());
        }
        let mut answer = self.send_ask(config, ctx, ask).await?;
        match action {
            HostAction::Team(action) => Self::keep_our_teams(config, action, &mut answer),
            HostAction::ChatsRead => answer = readable_turns(args, &answer),
            _ => {}
        }
        let has = |tool: &str| self.run_has_tool(&config.run_token, tool);
        if let (Some(hint), Some(answer)) = (undo_hint(action, has), answer.as_object_mut()) {
            answer.insert("undo".into(), json!(hint));
        }
        Ok(answer)
    }

    /// A finding. It carries what the run had read, so whoever opens it later is as careful with it.
    async fn exec_pages_create(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let mut page = given(args, PAGE_FIELDS);
        page["taint_private"] = json!(ctx.taint.is_private());
        page["taint_outside"] = json!(ctx.taint.from_outside);
        self.send_ask(config, ctx, send(Method::POST, "/me/pages".into(), page))
            .await
    }

    async fn exec_messages_search(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let space = enc(str_field(args, "spaceId"));
        let channel = str_field(args, "channelId");
        let limit = args["limit"].as_u64().unwrap_or(20).clamp(1, 50);
        // The server looks through the whole Space, so for one channel it is asked for as much as it gives.
        let most = if channel.is_empty() { limit } else { 50 };
        let query = qs(&[
            ("q", str_field(args, "query")),
            ("limit", &most.to_string()),
        ]);
        let search = get(format!("/spaces/{space}/messages/search{query}"));
        let mut found = self.send_ask(config, ctx, search).await?;
        if let Some(messages) = found["messages"].as_array_mut() {
            if !channel.is_empty() {
                let general = channel.eq_ignore_ascii_case("general");
                messages.retain(|message| {
                    let place = message["conversation_id"].as_str().unwrap_or_default();
                    place == channel || (general && place.is_empty())
                });
            }
            messages.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
            found["count"] = json!(messages.len());
        }
        Ok(found)
    }

    /// Writes down that a schedule was made or changed, for the job's card.
    fn note_schedule(&self, config: &HostMcpRun, args: &Value, saved: &Value) {
        let kept = saved.get("automation").unwrap_or(saved);
        let said = |field: &str, asked: &str| {
            kept[field]
                .as_str()
                .unwrap_or_else(|| str_field(args, asked))
                .to_owned()
        };
        let created = str_field(args, "automationId").is_empty();
        let (name, cron) = (said("name", "name"), said("cron_expr", "cronExpr"));
        let verb = if created { "Created" } else { "Updated" };
        self.record_fact_public(
            config,
            RecordedFact {
                data: Some(json!({
                    "automation_id": said("id", "automationId"),
                    "name": name,
                    "cron_expr": cron,
                    "timezone": said("timezone", "timezone"),
                    "next_run_at": kept["next_run_at"].as_str().unwrap_or_default(),
                    "enabled": kept["enabled"].as_bool().unwrap_or(true),
                    "created": created,
                })),
                ..fact(
                    "schedule",
                    format!("{verb} schedule \"{name}\" ({cron})"),
                    true,
                )
            },
        );
    }

    pub(super) fn job_scratch_dir(&self, config: &HostMcpRun) -> Result<PathBuf, String> {
        config
            .active_job
            .as_ref()
            .map(|j| {
                j.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .scratch_dir
                    .clone()
            })
            .ok_or_else(|| "No isolated job scratch folder is bound to this run.".into())
    }

    /// The folders this run may use, as they really are on the disk.
    pub(super) fn run_folders(&self, config: &HostMcpRun) -> RunFolders {
        let projects = &config.card.allowed_projects;
        if config.caller == CallerKind::OrdinaryChat {
            return RunFolders::of_chat(projects);
        }
        let job = self.job_scratch_dir(config).ok();
        let makes_copies = self.run_has_tool(&config.run_token, "command.clone_prepare");
        RunFolders::of_job(job.as_deref(), projects, makes_copies)
    }

    /// The real path of something to read in the run's folders.
    pub(super) fn resolve_read_path(
        &self,
        config: &HostMcpRun,
        raw: &str,
    ) -> Result<PathBuf, String> {
        self.run_folders(config)
            .resolve(raw, misty_core::files::Access::Read)
    }

    /// The real path of something to change. A Bot changes only its clean copy (`repo`), never the owner's own project
    /// folder, and a chat only the folders it was given.
    pub(super) fn resolve_write_path(
        &self,
        config: &HostMcpRun,
        raw: &str,
    ) -> Result<PathBuf, String> {
        self.run_folders(config)
            .resolve(raw, misty_core::files::Access::Write)
    }

    fn exec_clone_prepare(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let project = str_field(args, "projectId");
        if project.is_empty() {
            return Err("Missing projectId.".into());
        }
        if !config.card.allowed_projects.iter().any(|p| p == project) {
            return Err(format!(
                "Project '{project}' is not on this Bot's signed card."
            ));
        }
        let base_branch = {
            let b = str_field(args, "baseBranch");
            if b.is_empty() {
                "main"
            } else {
                b
            }
        };
        let scratch = self.job_scratch_dir(config)?;
        let dest = scratch.join("repo");
        let source_path = Path::new(project);
        let clone = prepare_clean_clone_for_job(source_path, &dest, base_branch, &config.job_id)
            .map_err(|e| e.to_string())?;

        let project_name = source_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| project.to_owned());
        let meta = JobChangeMeta {
            project_id: project.to_owned(),
            project: project_name.clone(),
            source_repo: source_path.to_path_buf(),
            branch: clone.branch.clone(),
            base_branch: clone.base_branch.clone(),
            base_commit: clone.base_commit.clone(),
            pushed: false,
            pr_url: String::new(),
        };
        let _ = save_change_meta(&scratch, &meta);

        if let Some(job) = config.active_job.as_ref() {
            let mut g = job.lock().unwrap_or_else(|e| e.into_inner());
            g.clone_project_id = Some(project.to_owned());
            g.clone_project_name = Some(project_name);
            g.clone_branch = Some(clone.branch.clone());
            g.clone_base_branch = Some(clone.base_branch.clone());
            g.baseline_setup_hashes = clone.setup_file_hashes.clone();
        }
        Ok(serde_json::to_value(clone).unwrap_or(json!({})))
    }

    /// The folder a job's command may change, and the one in it that it starts in. The first is always one Misty made in
    /// a folder that no command can write in, so a command can't have put a link to somewhere else in its place.
    #[allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "only says where a locked command starts"
    )]
    pub(super) fn command_place(
        &self,
        config: &HostMcpRun,
        cwd: &str,
    ) -> Result<(PathBuf, Option<PathBuf>), String> {
        let scratch = self.job_scratch_dir(config)?;
        let root =
            crate::host::projects::job_copy::command_root(&scratch).map_err(|e| e.to_string())?;
        let cwd = cwd.trim();
        if cwd.is_empty() {
            return Ok((root, None));
        }
        let canon = |path: &Path| std::fs::canonicalize(path).map_err(|e| e.to_string());
        let (real_root, asked) = (canon(&root)?, canon(&root.join(cwd))?);
        if asked == real_root || asked == canon(&scratch)? {
            return Ok((root, None));
        }
        if !asked.starts_with(&real_root) {
            return Err(
                "Commands may only run inside this job's clean copy, never in the owner's project folder."
                    .into(),
            );
        }
        Ok((root, Some(asked)))
    }

    async fn exec_locked_command_async(
        &self,
        config: &HostMcpRun,
        args: &Value,
        is_test: bool,
    ) -> Result<Value, String> {
        let argv = texts(args, "argv");
        if argv.is_empty() {
            return Err("Missing argv array for locked command.".into());
        }
        let label = if is_test {
            "command.test"
        } else {
            "command.run"
        };
        let mut req = self.locked_request(config, args, argv)?;
        req.is_test = is_test;
        req.network_hosts = texts(args, "networkHosts");
        req.timeout = args["timeoutSecs"].as_u64().map(Duration::from_secs);
        report_progress(format!("Running {label}: {}...", req.argv.join(" "))).await;
        let outcome = self
            .run_locked(config, req, &format!("Still running {label}..."))
            .await?;
        self.record_fact_public(config, outcome.proof_fact.clone());
        Ok(serde_json::to_value(outcome).unwrap_or(json!({})))
    }

    /// A command in this job's folder, without any network until a caller names it.
    pub(super) fn locked_request(
        &self,
        config: &HostMcpRun,
        args: &Value,
        argv: Vec<String>,
    ) -> Result<LockedCommandRequest, String> {
        let (clone_dir, work_dir) = self.command_place(config, str_field(args, "cwd"))?;
        let baseline_setup_hashes = config
            .active_job
            .as_ref()
            .map(|job| {
                job.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .baseline_setup_hashes
                    .clone()
            })
            .unwrap_or_default();
        Ok(LockedCommandRequest {
            clone_dir,
            work_dir,
            argv,
            is_test: false,
            network_hosts: Vec::new(),
            timeout: None,
            setup_diff_approved: false,
            baseline_setup_hashes,
        })
    }

    /// Runs a command inside the operating system's lock, and stops it when the call is given up.
    pub(super) async fn run_locked(
        &self,
        config: &HostMcpRun,
        req: LockedCommandRequest,
        still: &str,
    ) -> Result<CommandOutcome, String> {
        let words = req.argv.join(" ");
        let sent = change_sent(false);
        let stop = StopOnDrop::default();
        let stopped = Arc::clone(&stop.0);
        let running = tokio::task::spawn_blocking(move || run_locked_command_until(&req, &stopped));
        let outcome = waiting(running, still)
            .await
            .map_err(|e| format!("Command task failed: {e}"))?;
        sent.answered();
        let why = match outcome {
            Ok(outcome) => return Ok(outcome),
            Err(CodeWorkError::CannotRunHere(why)) => why,
            Err(err) => return Err(err.to_string()),
        };
        self.record_fact_public(
            config,
            RecordedFact {
                details: Some(why.clone()),
                ..fact("refused", words, false)
            },
        );
        note_unreachable();
        let mut msg = format!("can't run here: {why}");
        if self.run_has_tool(&config.run_token, "agents.start") {
            msg.push_str(" Offer to start an ordinary agent with agents_start instead.");
        }
        Err(msg)
    }

    /// What changed: in this job's copy since the job started, or in a chat's folder since its last commit.
    fn exec_command_diff(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let cwd = str_field(args, "cwd");
        if config.caller == CallerKind::OrdinaryChat {
            let folder = self.resolve_read_path(config, if cwd.is_empty() { "." } else { cwd })?;
            return folder_diff(&folder);
        }
        let scratch = self.job_scratch_dir(config)?;
        let meta = load_change_meta(&scratch).map_err(|_| self.needs_copy(config))?;
        let (change, patch, cut) = inspect_job_change(
            &scratch.join("repo"),
            &meta.project_id,
            &meta.project,
            &meta.branch,
            &meta.base_branch,
            &meta.base_commit,
            meta.pushed,
            &meta.pr_url,
        )
        .map_err(|e| e.to_string())?;
        let (patch, cut_here) = short_patch(patch);
        let mut answer = serde_json::to_value(change).map_err(|e| e.to_string())?;
        answer["patch"] = json!(patch);
        answer["patch_cut"] = json!(cut || cut_here);
        Ok(answer)
    }

    pub(super) fn needs_copy(&self, config: &HostMcpRun) -> String {
        let mut why = String::from("This job has no copy of a project yet.");
        if self.run_has_tool(&config.run_token, "command.clone_prepare") {
            why.push_str(" Make one with command_clone_prepare first.");
        }
        why
    }

    #[allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "bounded strictly to job scratch repo or signed-card allowed projects"
    )]
    /// The owner's own project folder, for a tool that asks GitHub or GitLab about it. Nothing there is changed.
    pub(super) fn resolve_forge_repo_dir(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<PathBuf, String> {
        let project = str_field(args, "projectId");
        let project_path = if !project.is_empty() {
            let allowed = if config.caller == CallerKind::OrdinaryChat {
                self.resolve_read_path(config, project).is_ok()
            } else {
                config.card.allowed_projects.iter().any(|p| p == project)
            };
            if !allowed {
                return Err(format!(
                    "Project '{project}' is not authorized for this run."
                ));
            }
            project.to_owned()
        } else if config.caller == CallerKind::OrdinaryChat {
            config
                .card
                .allowed_projects
                .first()
                .cloned()
                .ok_or_else(|| {
                    "No working folder or projectId is available for this forge/git action."
                        .to_owned()
                })?
        } else {
            // The project this job has a copy of.
            self.job_scratch_dir(config)
                .ok()
                .and_then(|scratch| load_change_meta(&scratch).ok())
                .map(|meta| meta.source_repo.to_string_lossy().into_owned())
                .ok_or("Say which project with projectId.")?
        };
        let canon = std::fs::canonicalize(&project_path).map_err(|e| e.to_string())?;
        if !canon.join(".git").exists() {
            return Err(format!(
                "Project '{}' is not a git repository.",
                canon.display()
            ));
        }
        Ok(canon)
    }

    /// Notes what became of a job's change, for its report and for the owner who looks at it later.
    fn keep_change(&self, config: &HostMcpRun, scratch: &Path, meta: &JobChangeMeta) {
        if let Err(error) = save_change_meta(scratch, meta) {
            tracing::warn!(%error, "a Bot's change couldn't be noted");
        }
        if let Some(job) = config.active_job.as_ref() {
            let mut job = job.lock().unwrap_or_else(|e| e.into_inner());
            job.change_pushed = meta.pushed;
            job.change_pr_url.clone_from(&meta.pr_url);
            job.clone_branch = Some(meta.branch.clone());
        }
    }

    fn exec_forge_branch_push(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let branch = str_field(args, "branch");
        let outcome = if config.caller == CallerKind::OrdinaryChat {
            let repo_dir = self.resolve_forge_repo_dir(config, args)?;
            push_working_branch(&repo_dir, branch).map_err(|e| e.to_string())?
        } else {
            let scratch = self.job_scratch_dir(config)?;
            let mut meta = load_change_meta(&scratch).map_err(|_| self.needs_copy(config))?;
            let outcome = push_job_change(&scratch.join("repo"), &meta, branch, None)
                .map_err(|e| e.to_string())?;
            meta.pushed = true;
            meta.branch.clone_from(&outcome.branch);
            self.keep_change(config, &scratch, &meta);
            outcome
        };
        self.record_fact_public(config, outcome.proof_fact.clone());
        serde_json::to_value(outcome).map_err(|e| e.to_string())
    }

    fn exec_forge_pr_create_draft(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let branch = str_field(args, "branch");
        let title = str_field(args, "title");
        let body = args["body"].as_str().unwrap_or("");
        let repo_dir = self.resolve_forge_repo_dir(config, args)?;
        let copy = self.job_scratch_dir(config).ok().and_then(|scratch| {
            let meta = load_change_meta(&scratch).ok()?;
            Some((scratch, meta))
        });
        let base_branch = Some(str_field(args, "baseBranch"))
            .filter(|base| !base.is_empty())
            .or_else(|| copy.as_ref().map(|(_, meta)| meta.base_branch.as_str()));
        let outcome = create_draft_pr(&repo_dir, branch, base_branch, title, body)
            .map_err(|e| e.to_string())?;
        if let (Some((scratch, mut meta)), Some(url)) = (copy, &outcome.url) {
            if meta.branch == outcome.branch {
                meta.pr_url.clone_from(url);
                self.keep_change(config, &scratch, &meta);
            }
        }
        self.record_fact_public(config, outcome.proof_fact.clone());
        serde_json::to_value(outcome).map_err(|e| e.to_string())
    }
}
