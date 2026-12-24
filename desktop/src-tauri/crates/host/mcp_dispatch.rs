//! Real host-side MCP action execution dispatcher for `HostMcpServer`.
//!
//! - Local code/file actions execute directly inside `crates/host` (`code_work` clean clone +
//!   OS-locked command runner, bounded scratch/project files) and record Misty proof facts.
//! - Server actions hit real Misty Server REST routes authenticated STRICTLY with the job's
//!   short-lived capability-limited run pass (`Authorization: Bearer mrp_<token>`).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use documents::headless_office::{
    ArtifactKey, HeadlessOfficeWorker, InMemoryArtifactStore, OfficeCommand, OfficeWorkerRequest,
    StoredArtifact, TypedDocOp, TypedSheetOp,
};
use reqwest::Method;
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use crate::bot_exchanges::{AskRequest, DelegateRequest};
use crate::bot_jobs::RecordedFact;
use crate::code_work::{
    create_draft_pr, prepare_clean_clone, push_working_branch, run_locked_command,
    validate_pr_merge, LockedCommandRequest,
};
use crate::mcp_server::{DispatchContext, HostMcpRun, HostMcpServer};

fn str_field<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("").trim()
}

fn enc(raw: &str) -> String {
    url::form_urlencoded::byte_serialize(raw.as_bytes()).collect()
}

fn qs(pairs: &[(&str, &str)]) -> String {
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

impl HostMcpServer {
    pub(crate) async fn dispatch_action(
        &self,
        config: &HostMcpRun,
        domain: &str,
        action: &str,
        args: &Value,
        ctx: &DispatchContext<'_>,
    ) -> Result<Value, String> {
        // 1. Local host execution (code work, real forge push/PR, bounded scratch/project files, browser routing).
        match (domain, action) {
            ("command", "clone_prepare") => return self.exec_clone_prepare(config, args),
            ("command", "run") => return self.exec_locked_command(config, args, false),
            ("command", "test") => return self.exec_locked_command(config, args, true),
            ("command", "diff") => return self.exec_command_diff(config, args),
            ("forge", "branch_push") => return self.exec_forge_branch_push(config, args),
            ("forge", "pr_create_draft") => return self.exec_forge_pr_create_draft(config, args),
            ("forge", "pr_merge") => {
                validate_pr_merge().map_err(|e| e.to_string())?;
                return Ok(json!({}));
            }
            ("files", "list") => return self.exec_files_list(config, args),
            ("files", "read") => return self.exec_files_read(config, args),
            ("files", "write") => return self.exec_files_write(config, args),
            ("browser", _) => return self.exec_browser_action(config, action, args).await,
            _ => {}
        }

        // 2. Server REST dispatch using STRICTLY the job's run pass (`mrp_<token>`).
        let Some(base) = config.api_base.as_deref().filter(|b| !b.is_empty()) else {
            return Err("Server connection is unavailable for this action.".into());
        };
        if !config.run_pass_token.starts_with("mrp_") {
            return Err(
                "Refused server call: Bot run must authenticate with a capability-limited run pass (mrp_...)."
                    .into(),
            );
        }
        let base = base.trim_end_matches('/');

        match (domain, action) {
            // --- MEMORY AS FILES ---
            ("memory", "list") => {
                let q = qs(&[
                    ("space_id", str_field(args, "spaceId")),
                    ("prefix", str_field(args, "prefix")),
                    (
                        "include_teammates",
                        if args["includeTeammates"].as_bool() == Some(true) {
                            "true"
                        } else {
                            ""
                        },
                    ),
                    (
                        "include_trashed",
                        if args["includeTrash"].as_bool() == Some(true) {
                            "true"
                        } else {
                            ""
                        },
                    ),
                ]);
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/memory-files{q}"),
                    None,
                )
                .await
            }
            ("memory", "read") => {
                let file_id = str_field(args, "fileId");
                if !file_id.is_empty() {
                    return self
                        .run_pass_json(
                            config,
                            Method::GET,
                            &format!("{base}/me/memory-files/{}", enc(file_id)),
                            None,
                        )
                        .await;
                }
                let path = str_field(args, "path");
                let q = qs(&[
                    ("space_id", str_field(args, "spaceId")),
                    ("prefix", path),
                    ("include_teammates", "true"),
                ]);
                let listed = self
                    .run_pass_json(
                        config,
                        Method::GET,
                        &format!("{base}/me/memory-files{q}"),
                        None,
                    )
                    .await?;
                let found_id = listed["files"]
                    .as_array()
                    .and_then(|arr| arr.iter().find(|f| f["path"].as_str() == Some(path)))
                    .and_then(|f| f["id"].as_str())
                    .map(str::to_owned);
                match found_id {
                    Some(id) => {
                        self.run_pass_json(
                            config,
                            Method::GET,
                            &format!("{base}/me/memory-files/{}", enc(&id)),
                            None,
                        )
                        .await
                    }
                    None => Ok(listed),
                }
            }
            ("memory", "search") => {
                let limit_str = args["limit"]
                    .as_i64()
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                let q = qs(&[
                    ("q", str_field(args, "query")),
                    ("space_id", str_field(args, "spaceId")),
                    (
                        "include_teammates",
                        if args["includeTeammates"].as_bool() == Some(true) {
                            "true"
                        } else {
                            ""
                        },
                    ),
                    ("limit", &limit_str),
                ]);
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/memory-files/search{q}"),
                    None,
                )
                .await
            }
            ("memory", "write") => {
                self.run_pass_json(
                    config,
                    Method::PUT,
                    &format!("{base}/me/memory-files"),
                    Some(json!({
                        "space_id": str_field(args, "spaceId"),
                        "path": str_field(args, "path"),
                        "content": args["content"].as_str().unwrap_or(""),
                        "expected_version": args["expectedVersion"].as_i64().unwrap_or(0),
                        "origin": str_field(args, "origin"),
                        "source_detail": str_field(args, "sourceDetail"),
                    })),
                )
                .await
            }
            ("memory", "move") => {
                let id = str_field(args, "fileId");
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/me/memory-files/{}/move", enc(id)),
                    Some(json!({
                        "target_space_id": str_field(args, "targetSpaceId"),
                        "target_path": str_field(args, "targetPath"),
                        "expected_version": args["expectedVersion"].as_i64().unwrap_or(0),
                    })),
                )
                .await
            }
            ("memory", "trash") => {
                let id = str_field(args, "fileId");
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/me/memory-files/{}/trash", enc(id)),
                    Some(json!({ "expected_version": args["expectedVersion"].as_i64().unwrap_or(0) })),
                )
                .await
            }
            ("memory", "restore") => {
                let id = str_field(args, "fileId");
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/me/memory-files/{}/restore", enc(id)),
                    Some(json!({})),
                )
                .await
            }
            ("memory", "request_public") => {
                let id = str_field(args, "fileId");
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/me/memory-files/{}/request-public", enc(id)),
                    Some(json!({
                        "expected_version": args["expectedVersion"].as_i64().unwrap_or(0),
                        "reason": str_field(args, "reason"),
                    })),
                )
                .await
            }

            // --- OWNER PAGES ---
            ("pages", "list") => {
                let q = qs(&[
                    ("bot_id", str_field(args, "botId")),
                    ("job_id", str_field(args, "jobId")),
                ]);
                self.run_pass_json(config, Method::GET, &format!("{base}/me/pages{q}"), None)
                    .await
            }
            ("pages", "get") => {
                let id = str_field(args, "pageId");
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/pages/{}", enc(id)),
                    None,
                )
                .await
            }
            ("pages", "create") => {
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/me/pages"),
                    Some(json!({
                        "title": str_field(args, "title"),
                        "body": args["body"].as_str().unwrap_or(""),
                        "sources_json": args.get("sources").cloned().unwrap_or(json!([])),
                        "not_checked_json": args.get("notChecked").cloned().unwrap_or(json!([])),
                        "origin": str_field(args, "origin"),
                        "source_detail": str_field(args, "sourceDetail"),
                    })),
                )
                .await
            }
            ("pages", "update") => {
                let id = str_field(args, "pageId");
                self.run_pass_json(
                    config,
                    Method::PATCH,
                    &format!("{base}/me/pages/{}", enc(id)),
                    Some(json!({
                        "expected_revision": args["revision"].as_i64().unwrap_or(0),
                        "title": args.get("title"),
                        "body": args.get("body"),
                        "sources_json": args.get("sources"),
                        "not_checked_json": args.get("notChecked"),
                    })),
                )
                .await
            }
            ("pages", "trash") => {
                let id = str_field(args, "pageId");
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/me/pages/{}/trash", enc(id)),
                    Some(json!({})),
                )
                .await
            }

            // --- CALENDAR ---
            ("calendar", "read") => {
                let q = qs(&[
                    ("from", str_field(args, "from")),
                    ("to", str_field(args, "to")),
                ]);
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/calendar/range{q}"),
                    None,
                )
                .await
            }
            ("calendar", "availability") => {
                let q = qs(&[
                    ("from", str_field(args, "from")),
                    ("to", str_field(args, "to")),
                ]);
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/calendar/availability{q}"),
                    None,
                )
                .await
            }
            ("calendar", "change") => {
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/me/calendar/changes"),
                    Some(json!({
                        "note": str_field(args, "note"),
                        "items": args.get("items").cloned().unwrap_or(json!([])),
                    })),
                )
                .await
            }

            // --- SPACES (direct message posting is NEVER called; message_send saves owner draft!) ---
            ("spaces", "list") => {
                self.run_pass_json(config, Method::GET, &format!("{base}/spaces"), None)
                    .await
            }
            ("spaces", "info") => {
                let sp = enc(str_field(args, "spaceId"));
                self.run_pass_json(config, Method::GET, &format!("{base}/spaces/{sp}"), None)
                    .await
            }
            ("spaces", "channels_list") => {
                let sp = enc(str_field(args, "spaceId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/conversations"),
                    None,
                )
                .await
            }
            ("spaces", "messages_read") => {
                let sp = enc(str_field(args, "spaceId"));
                let ch = str_field(args, "channelId");
                let path = if ch.is_empty() || ch.eq_ignore_ascii_case("general") {
                    format!("{base}/spaces/{sp}/messages")
                } else {
                    format!("{base}/spaces/{sp}/conversations/{}/messages", enc(ch))
                };
                self.run_pass_json(config, Method::GET, &path, None).await
            }
            ("spaces", "thread_read") => {
                let sp = enc(str_field(args, "spaceId"));
                let root = enc(str_field(args, "threadRootId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/messages/{root}/replies"),
                    None,
                )
                .await
            }
            ("spaces", "messages_search") => {
                let sp = enc(str_field(args, "spaceId"));
                let q = qs(&[("q", str_field(args, "query"))]);
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/messages/search{q}"),
                    None,
                )
                .await
            }
            ("spaces", "members_list") => {
                let sp = enc(str_field(args, "spaceId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/members"),
                    None,
                )
                .await
            }
            ("spaces", "roles_list") => {
                let sp = enc(str_field(args, "spaceId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/roles"),
                    None,
                )
                .await
            }
            ("spaces", "message_send") => {
                let mention_id = str_field(args, "mentionId");
                let text = str_field(args, "text");
                if !mention_id.is_empty() {
                    self.run_pass_json(
                        config,
                        Method::PATCH,
                        &format!(
                            "{base}/me/bots/{}/mentions/{}",
                            enc(&config.bot_id),
                            enc(mention_id)
                        ),
                        Some(json!({ "status": "draft_ready", "draft_body": text })),
                    )
                    .await
                } else {
                    // Save a private owner draft page for review — Bots NEVER post directly to Space chat!
                    self.run_pass_json(
                        config,
                        Method::POST,
                        &format!("{base}/me/pages"),
                        Some(json!({
                            "title": format!("Draft Space reply ({})", str_field(args, "channelId")),
                            "body": text,
                            "origin": "agent",
                            "source_detail": format!("space:{}/{}", str_field(args, "spaceId"), str_field(args, "channelId")),
                        })),
                    )
                    .await
                }
            }

            // --- PROJECTS & TASKS ---
            ("projects", "list") => {
                let sp = enc(str_field(args, "spaceId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/projects"),
                    None,
                )
                .await
            }
            ("projects", "task_list") => {
                let sp = enc(str_field(args, "spaceId"));
                let q = qs(&[("project", str_field(args, "projectId"))]);
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/tasks{q}"),
                    None,
                )
                .await
            }
            ("projects", "task_get") => {
                let sp = enc(str_field(args, "spaceId"));
                let tid = enc(str_field(args, "taskId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/tasks/{tid}"),
                    None,
                )
                .await
            }
            ("projects", "task_search") => {
                let sp = enc(str_field(args, "spaceId"));
                let q = qs(&[
                    ("q", str_field(args, "query")),
                    ("project", str_field(args, "projectId")),
                ]);
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/tasks/search{q}"),
                    None,
                )
                .await
            }
            ("projects", "task_create") => {
                let sp = enc(str_field(args, "spaceId"));
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/spaces/{sp}/tasks"),
                    Some(json!({
                        "project_id": str_field(args, "projectId"),
                        "title": str_field(args, "title"),
                        "description": args.get("description"),
                        "status": args.get("status"),
                        "priority": args.get("priority"),
                        "assignee_user_id": args.get("assigneeUserId"),
                        "due_on": args.get("dueOn"),
                        "column_id": args.get("columnId"),
                    })),
                )
                .await
            }
            ("projects", "task_update") => {
                let sp = enc(str_field(args, "spaceId"));
                let tid = enc(str_field(args, "taskId"));
                self.run_pass_json(
                    config,
                    Method::PATCH,
                    &format!("{base}/spaces/{sp}/tasks/{tid}"),
                    Some(json!({
                        "expected_revision": args["revision"].as_i64().unwrap_or(0),
                        "title": args.get("title"),
                        "description": args.get("description"),
                        "status": args.get("status"),
                        "priority": args.get("priority"),
                        "assignee_user_id": args.get("assigneeUserId"),
                        "due_on": args.get("dueOn"),
                        "column_id": args.get("columnId"),
                        "archived": args.get("archived"),
                    })),
                )
                .await
            }
            ("projects", "task_comment_add") => {
                let sp = enc(str_field(args, "spaceId"));
                let tid = enc(str_field(args, "taskId"));
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/spaces/{sp}/tasks/{tid}/comments"),
                    Some(json!({ "body": str_field(args, "body") })),
                )
                .await
            }

            // --- LIBRARY ---
            ("library", "list") => {
                let sp = enc(str_field(args, "spaceId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/artifacts"),
                    None,
                )
                .await
            }
            ("library", "get") => {
                let sp = enc(str_field(args, "spaceId"));
                let aid = enc(str_field(args, "artifactId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/artifacts/{aid}"),
                    None,
                )
                .await
            }
            ("library", "read") => {
                let sp = enc(str_field(args, "spaceId"));
                let aid = enc(str_field(args, "artifactId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/spaces/{sp}/artifacts/{aid}/content"),
                    None,
                )
                .await
            }

            // --- AUTOMATIONS ---
            ("automations", "list") => {
                let q = qs(&[("bot_id", str_field(args, "botId"))]);
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/automations{q}"),
                    None,
                )
                .await
            }
            ("automations", "get") => {
                let id = enc(str_field(args, "automationId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/automations/{id}"),
                    None,
                )
                .await
            }
            ("automations", "save") => {
                let id = str_field(args, "automationId");
                let body = json!({
                    "bot_id": str_field(args, "botId"),
                    "device_id": str_field(args, "deviceId"),
                    "name": str_field(args, "name"),
                    "cron_expr": str_field(args, "cronExpr"),
                    "timezone": str_field(args, "timezone"),
                    "instructions": args.get("prompt").or_else(|| args.get("instructions")),
                    "script_text": args.get("scriptText"),
                    "script_tools_json": args.get("scriptTools"),
                    "time_limit_seconds": args.get("timeLimitSeconds"),
                });
                if id.is_empty() {
                    self.run_pass_json(
                        config,
                        Method::POST,
                        &format!("{base}/me/automations"),
                        Some(body),
                    )
                    .await
                } else {
                    self.run_pass_json(
                        config,
                        Method::PATCH,
                        &format!("{base}/me/automations/{}", enc(id)),
                        Some(body),
                    )
                    .await
                }
            }
            ("automations", "set_enabled") => {
                let id = enc(str_field(args, "automationId"));
                self.run_pass_json(
                    config,
                    Method::POST,
                    &format!("{base}/me/automations/{id}/enabled"),
                    Some(json!({ "enabled": args["enabled"].as_bool().unwrap_or(false) })),
                )
                .await
            }
            ("automations", "history") => {
                let id = enc(str_field(args, "automationId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/automations/{id}/runs"),
                    None,
                )
                .await
            }

            // --- BOTS & BOT-TO-BOT ---
            ("bots", "list") => {
                self.run_pass_json(config, Method::GET, &format!("{base}/me/bots"), None)
                    .await
            }
            ("bots", "get") => {
                let id = enc(str_field(args, "botId"));
                self.run_pass_json(config, Method::GET, &format!("{base}/me/bots/{id}"), None)
                    .await
            }
            ("bots", "job_history") => {
                let bot_id = enc(str_field(args, "botId"));
                let job_id = str_field(args, "jobId");
                let url = if job_id.is_empty() {
                    format!("{base}/me/bots/{bot_id}/jobs")
                } else {
                    format!("{base}/me/bots/{bot_id}/jobs/{}", enc(job_id))
                };
                self.run_pass_json(config, Method::GET, &url, None).await
            }
            ("bots", "ask") => {
                let ask_req = AskRequest {
                    from_bot_id: config.bot_id.clone(),
                    from_job_id: config.job_id.clone(),
                    from_provider: config.provider.clone(),
                    from_daily_minutes_limit: config.daily_minutes_limit,
                    from_daily_usd_limit_cents: config.daily_usd_limit_cents,
                    to_bot_id: str_field(args, "toBotId").to_owned(),
                    question: str_field(args, "question").to_owned(),
                    inside_ask_turn: config.inside_ask_turn || config.origin_kind == "bot_ask",
                };
                let plan = self
                    .exchanges_ref()
                    .plan_ask(&ask_req, self.local_db_ref())
                    .map_err(|e| e.to_string())?;
                let mut reply = self
                    .run_pass_json(
                        config,
                        Method::POST,
                        &format!("{base}/me/bots/exchanges/ask"),
                        Some(json!({
                            "id": plan.exchange_id,
                            "kind": "ask",
                            "to_bot_id": plan.to_bot_id,
                            "request_text": ask_req.question,
                            "taint_private": ctx.taint.private,
                            "taint_outside": ctx.taint.from_outside,
                            "taint_sources": ctx.taint.sources,
                        })),
                    )
                    .await?;
                if let Some(obj) = reply.as_object_mut() {
                    obj.insert("run_beside_queue".into(), json!(plan.run_beside_queue));
                    obj.insert("allowed_tools".into(), json!(plan.allowed_tools));
                    obj.insert("may_ask_user".into(), json!(plan.may_ask_user));
                    obj.insert("billed_to_bot_id".into(), json!(plan.billed_to_bot_id));
                }
                Ok(reply)
            }
            ("bots", "delegate") => {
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
                let space_ids: Vec<String> = args["spaceIds"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                let delegate_req = DelegateRequest {
                    from_bot_id: config.bot_id.clone(),
                    from_job_id: config.job_id.clone(),
                    from_origin_kind: origin_kind,
                    from_parent_job_id: parent_job_id,
                    from_mode: config.mode,
                    from_card: config.card.clone(),
                    from_taint: ctx.taint.clone(),
                    to_bot_id: target.bot_id.clone(),
                    to_default_device_id: target.default_device_id.clone(),
                    to_mode: target.permission_mode,
                    to_card: target.scope.clone(),
                    prompt: str_field(args, "prompt").to_owned(),
                    space_ids,
                };
                let plan = self
                    .exchanges_ref()
                    .plan_delegate_with_approval(&delegate_req, ctx.owner_approved)
                    .map_err(|e| e.to_string())?;
                let mut reply = self
                    .run_pass_json(
                        config,
                        Method::POST,
                        &format!("{base}/me/bots/exchanges/delegate"),
                        Some(json!({
                            "id": plan.exchange_id,
                            "kind": "delegate",
                            "to_bot_id": plan.to_bot_id,
                            "device_id": plan.target_device_id,
                            "request_text": delegate_req.prompt,
                            "taint_private": plan.taint_private,
                            "taint_outside": plan.taint_outside,
                            "taint_sources": plan.taint_sources,
                            "ttl_seconds": crate::bot_exchanges::DELEGATE_EXPIRY_SECS,
                        })),
                    )
                    .await?;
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
                    obj.insert(
                        "release_sender_queue_lock".into(),
                        json!(plan.release_sender_queue_lock),
                    );
                    obj.insert("target_device_id".into(), json!(plan.target_device_id));
                }
                Ok(reply)
            }

            // --- HEADLESS OFFICE (M14: Docs, Sheets, Slides via pure-Rust HeadlessOfficeWorker) ---
            ("docs", "read" | "find" | "edit" | "render" | "export")
            | ("sheets", "read" | "edit")
            | ("slides", "read" | "edit" | "render") => {
                self.exec_headless_office(config, base, domain, action, args)
                    .await
            }

            // --- WORKSPACES / CHATS / COMPUTERS ---
            ("workspaces", "list") => {
                self.run_pass_json(config, Method::GET, &format!("{base}/me/work-sync"), None)
                    .await
            }
            ("chats", "list") => {
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/agent-sessions"),
                    None,
                )
                .await
            }
            ("chats", "read") => {
                let sid = enc(str_field(args, "sessionId"));
                self.run_pass_json(
                    config,
                    Method::GET,
                    &format!("{base}/me/agent-sessions/{sid}/turns"),
                    None,
                )
                .await
            }
            ("computers", "list") => {
                self.run_pass_json(config, Method::GET, &format!("{base}/me/devices"), None)
                    .await
            }

            _ => Err(format!(
                "Action '{domain}.{action}' is not executable in headless host mode."
            )),
        }
    }

    async fn run_pass_json(
        &self,
        config: &HostMcpRun,
        method: Method,
        url: &str,
        body: Option<Value>,
    ) -> Result<Value, String> {
        let mut req = self.http_client().request(method, url).header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", config.run_pass_token),
        );
        if let Some(payload) = body {
            req = req.json(&payload);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("Could not reach Misty server: {}", e.without_url()))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!("Server rejected action ({status}): {text}"));
        }
        if text.trim().is_empty() {
            return Ok(json!({ "ok": true }));
        }
        serde_json::from_str(&text).map_err(|e| format!("Could not decode server reply: {e}"))
    }

    fn job_scratch_dir(&self, config: &HostMcpRun) -> Result<PathBuf, String> {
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

    #[allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "bounded strictly to canonicalized job scratch dir or card allowed_projects"
    )]
    fn resolve_bounded_path(&self, config: &HostMcpRun, raw: &str) -> Result<PathBuf, String> {
        let scratch = self.job_scratch_dir(config)?;
        let candidate = Path::new(raw);
        if candidate
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return Err("Parent directory traversal ('..') is refused.".into());
        }
        let target = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            scratch.join(candidate)
        };
        let mut allowed_roots = vec![std::fs::canonicalize(&scratch).unwrap_or(scratch)];
        for proj in &config.card.allowed_projects {
            if let Ok(canon) = std::fs::canonicalize(proj) {
                allowed_roots.push(canon);
            }
        }
        let check_path = if target.exists() {
            std::fs::canonicalize(&target).map_err(|e| e.to_string())?
        } else {
            let parent = target
                .parent()
                .ok_or_else(|| "Invalid file path.".to_owned())?;
            let canon_parent = std::fs::canonicalize(parent).map_err(|e| e.to_string())?;
            canon_parent.join(
                target
                    .file_name()
                    .ok_or_else(|| "Invalid file name.".to_owned())?,
            )
        };
        if allowed_roots
            .iter()
            .any(|root| check_path.starts_with(root))
        {
            Ok(check_path)
        } else {
            Err("Path is outside this Bot job's scratch folder and allowed projects.".into())
        }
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
        let clone = prepare_clean_clone(Path::new(project), &dest, base_branch)
            .map_err(|e| e.to_string())?;
        Ok(serde_json::to_value(clone).unwrap_or(json!({})))
    }

    fn exec_locked_command(
        &self,
        config: &HostMcpRun,
        args: &Value,
        is_test: bool,
    ) -> Result<Value, String> {
        let argv: Vec<String> = args["argv"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if argv.is_empty() {
            return Err("Missing argv array for locked command.".into());
        }
        let scratch = self.job_scratch_dir(config)?;
        let cwd_raw = str_field(args, "cwd");
        let clone_dir = if cwd_raw.is_empty() {
            let repo = scratch.join("repo");
            if repo.exists() {
                repo
            } else {
                scratch
            }
        } else {
            self.resolve_bounded_path(config, cwd_raw)?
        };
        let network_hosts: Vec<String> = args["networkHosts"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let timeout = args["timeoutSecs"].as_u64().map(Duration::from_secs);
        let outcome = run_locked_command(&LockedCommandRequest {
            clone_dir,
            argv,
            is_test,
            network_hosts,
            timeout,
            setup_diff_approved: false,
            baseline_setup_hashes: BTreeMap::new(),
        })
        .map_err(|e| e.to_string())?;
        self.record_fact_public(config, outcome.proof_fact.clone());
        Ok(serde_json::to_value(outcome).unwrap_or(json!({})))
    }

    fn exec_command_diff(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let scratch = self.job_scratch_dir(config)?;
        let cwd_raw = str_field(args, "cwd");
        let dir = if cwd_raw.is_empty() {
            scratch.join("repo")
        } else {
            self.resolve_bounded_path(config, cwd_raw)?
        };
        let out = crate::terminal::noninteractive_process::command("git")
            .arg("-C")
            .arg(&dir)
            .args(["diff", "--stat"])
            .output()
            .map_err(|e| e.to_string())?;
        Ok(json!({
            "diff_stat": String::from_utf8_lossy(&out.stdout).trim(),
        }))
    }

    #[allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "bounded strictly by resolve_bounded_path"
    )]
    fn exec_files_list(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let dir = self.resolve_bounded_path(config, str_field(args, "path"))?;
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            entries.push(json!({
                "name": entry.file_name().to_string_lossy(),
                "is_dir": entry.path().is_dir(),
            }));
        }
        Ok(json!({ "entries": entries }))
    }

    #[allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "bounded strictly by resolve_bounded_path"
    )]
    fn exec_files_read(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let path = self.resolve_bounded_path(config, str_field(args, "path"))?;
        let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        Ok(json!({ "path": path.to_string_lossy(), "content": content }))
    }

    #[allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "bounded strictly by resolve_bounded_path"
    )]
    fn exec_files_write(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let path = self.resolve_bounded_path(config, str_field(args, "path"))?;
        let content = args["content"].as_str().unwrap_or("");
        std::fs::write(&path, content).map_err(|e| e.to_string())?;
        Ok(json!({ "path": path.to_string_lossy(), "bytes": content.len() }))
    }

    #[allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "bounded strictly to job scratch repo or signed-card allowed projects"
    )]
    fn resolve_forge_repo_dir(&self, config: &HostMcpRun, args: &Value) -> Result<PathBuf, String> {
        if let Ok(scratch) = self.job_scratch_dir(config) {
            let clone_repo = scratch.join("repo");
            if clone_repo.join(".git").exists() {
                return Ok(clone_repo);
            }
        }
        let project = str_field(args, "projectId");
        if project.is_empty() {
            return Err(
                "No cloned repository or projectId is available for this forge action.".into(),
            );
        }
        if !config.card.allowed_projects.is_empty()
            && !config.card.allowed_projects.iter().any(|p| p == project)
        {
            return Err(format!(
                "Project '{project}' is not on this Bot's signed card."
            ));
        }
        let canon = std::fs::canonicalize(project).map_err(|e| e.to_string())?;
        if !canon.join(".git").exists() {
            return Err(format!(
                "Project '{}' is not a git repository.",
                canon.display()
            ));
        }
        Ok(canon)
    }

    fn exec_forge_branch_push(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let branch = str_field(args, "branch");
        let repo_dir = self.resolve_forge_repo_dir(config, args)?;
        let outcome = push_working_branch(&repo_dir, branch, &config.card.default_branches)
            .map_err(|e| e.to_string())?;
        self.record_fact_public(config, outcome.proof_fact.clone());
        serde_json::to_value(outcome).map_err(|e| e.to_string())
    }

    fn exec_forge_pr_create_draft(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let branch = str_field(args, "branch");
        let base_branch = {
            let b = str_field(args, "baseBranch");
            (!b.is_empty()).then_some(b)
        };
        let title = str_field(args, "title");
        let body = args["body"].as_str().unwrap_or("");
        let repo_dir = self.resolve_forge_repo_dir(config, args)?;
        let outcome = create_draft_pr(
            &repo_dir,
            branch,
            base_branch,
            title,
            body,
            &config.card.default_branches,
        )
        .map_err(|e| e.to_string())?;
        self.record_fact_public(config, outcome.proof_fact.clone());
        serde_json::to_value(outcome).map_err(|e| e.to_string())
    }

    /// Routes `ActionHome::Browser` actions to the desktop app's CEF MCP upstream when connected;
    /// when closed on macOS, attempts to launch `--hidden-bot-browser` and wait briefly for it to
    /// attach, returning an actionable error otherwise.
    async fn exec_browser_action(
        &self,
        config: &HostMcpRun,
        action: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let proxy = self.mcp_proxy_ref();
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut upstream = proxy.as_ref().and_then(|p| p.upstream_port());
        #[cfg(target_os = "macos")]
        if upstream.is_none() {
            if let Some(ref p) = proxy {
                if try_spawn_hidden_bot_browser() {
                    for _ in 0..20 {
                        tokio::time::sleep(Duration::from_millis(150)).await;
                        if let Some(port) = p.upstream_port() {
                            upstream = Some(port);
                            break;
                        }
                    }
                }
            }
        }
        let Some(port) = upstream else {
            #[cfg(target_os = "macos")]
            return Err(
                "Misty's Bot browser (`--hidden-bot-browser`) is not connected yet. Open Misty on this Mac or verify the Misty app bundle is installed so CEF can run."
                    .into(),
            );
            #[cfg(not(target_os = "macos"))]
            return Err(
                "Bot browser actions require Misty on macOS with the sandboxed CEF browser engine."
                    .into(),
            );
        };

        let rpc = json!({
            "jsonrpc": "2.0",
            "id": crate::remote_control::random_id("bmcp_"),
            "method": "tools/call",
            "params": {
                "name": format!("browser_{action}"),
                "arguments": args,
                "_meta": {
                    "bot_id": config.bot_id,
                    "job_id": config.job_id,
                }
            }
        });
        let resp = self
            .http_client()
            .post(format!("http://127.0.0.1:{port}/mcp"))
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", config.run_token),
            )
            .json(&rpc)
            .send()
            .await
            .map_err(|e| {
                format!(
                    "Could not reach Misty browser MCP upstream: {}",
                    e.without_url()
                )
            })?;
        let status = resp.status();
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Could not decode browser MCP reply ({status}): {e}"))?;
        if !status.is_success() {
            return Err(format!("Browser MCP upstream returned {status}: {body}"));
        }
        if let Some(err) = body.get("error") {
            let msg = err["message"]
                .as_str()
                .unwrap_or("Browser action failed in Misty CEF.");
            return Err(msg.to_owned());
        }
        let result = &body["result"];
        if result["isError"].as_bool() == Some(true) {
            let msg = result["content"][0]["text"]
                .as_str()
                .unwrap_or("Browser action reported an error.");
            return Err(msg.to_owned());
        }
        if matches!(action, "open" | "search") {
            let url = args["url"].as_str().map(str::to_owned);
            let summary = if action == "search" {
                format!("browser.search: {}", str_field(args, "query"))
            } else {
                format!("browser.open: {}", str_field(args, "url"))
            };
            self.record_fact_public(
                config,
                RecordedFact {
                    at: crate::cron::iso(
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0),
                    ),
                    kind: if action == "search" {
                        "search".into()
                    } else {
                        "page_open".into()
                    },
                    summary,
                    exit_code: None,
                    passed: Some(true),
                    url,
                    details: None,
                },
            );
        }
        if let Some(text) = result["content"][0]["text"].as_str() {
            Ok(serde_json::from_str::<Value>(text)
                .unwrap_or_else(|_| Value::String(text.to_owned())))
        } else {
            Ok(result.clone())
        }
    }

    /// Executes `docs.*`, `sheets.*`, and `slides.*` headlessly using `documents::headless_office::HeadlessOfficeWorker`
    /// on Space artifact bytes fetched strictly with the job's run pass (`mrp_<token>`).
    async fn exec_headless_office(
        &self,
        config: &HostMcpRun,
        base: &str,
        domain: &str,
        action: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let space_id = str_field(args, "spaceId");
        let artifact_id = str_field(args, "artifactId");
        if space_id.is_empty() || artifact_id.is_empty() {
            return Err("Missing spaceId or artifactId.".into());
        }
        let sp = enc(space_id);
        let aid = enc(artifact_id);

        // 1. Fetch artifact metadata (best-effort fallback filename/version if endpoint omits fields).
        let default_name = match domain {
            "docs" => "document.docx",
            "sheets" => "spreadsheet.xlsx",
            _ => "presentation.pptx",
        };
        let meta = self
            .run_pass_json(
                config,
                Method::GET,
                &format!("{base}/spaces/{sp}/artifacts/{aid}"),
                None,
            )
            .await
            .unwrap_or(Value::Null);
        let filename = meta["name"]
            .as_str()
            .or_else(|| meta["artifact"]["name"].as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(default_name)
            .to_owned();
        let current_version = meta["version"]
            .as_u64()
            .or_else(|| meta["current_version"].as_u64())
            .or_else(|| meta["artifact"]["version"].as_u64())
            .unwrap_or(1)
            .max(1);

        // 2. Fetch raw artifact bytes via run pass (`GET /spaces/{spaceId}/artifacts/{artifactId}/content`).
        let bytes = self
            .run_pass_bytes(
                config,
                &format!("{base}/spaces/{sp}/artifacts/{aid}/content"),
            )
            .await?;

        // 3. Build typed OfficeCommand.
        let command = match (domain, action) {
            ("docs", "read") => OfficeCommand::DocsRead,
            ("docs", "find") => OfficeCommand::DocsFind {
                query: str_field(args, "query").to_owned(),
                match_case: args["matchCase"].as_bool().unwrap_or(false),
            },
            ("docs", "edit") => {
                let ops: Vec<TypedDocOp> =
                    serde_json::from_value(args.get("ops").cloned().unwrap_or_else(|| json!([])))
                        .map_err(|e| format!("Invalid docs.edit ops: {e}"))?;
                OfficeCommand::DocsEdit { ops }
            }
            ("docs", "render") => OfficeCommand::DocsRenderPage {
                page_index: args["page"].as_u64().unwrap_or(0) as u32,
                width_px: Some(1024),
            },
            ("docs", "export") => OfficeCommand::DocsExport {
                format: {
                    let f = str_field(args, "format");
                    if f.is_empty() { "docx" } else { f }.to_owned()
                },
            },
            ("sheets", "read") => OfficeCommand::SheetsRead {
                sheet: args.get("sheet").cloned(),
                range: args.get("range").and_then(Value::as_str).map(str::to_owned),
            },
            ("sheets", "edit") => {
                let ops: Vec<TypedSheetOp> =
                    serde_json::from_value(args.get("ops").cloned().unwrap_or_else(|| json!([])))
                        .map_err(|e| format!("Invalid sheets.edit ops: {e}"))?;
                OfficeCommand::SheetsEdit { ops }
            }
            ("slides", "read") => OfficeCommand::SlidesRead { slide: None },
            ("slides", "edit") => {
                let ops: Vec<Value> =
                    serde_json::from_value(args.get("ops").cloned().unwrap_or_else(|| json!([])))
                        .map_err(|e| format!("Invalid slides.edit ops: {e}"))?;
                OfficeCommand::SlidesEdit { ops }
            }
            ("slides", "render") => OfficeCommand::SlidesRenderSlide {
                slide_index: args["slideIndex"].as_u64().unwrap_or(0) as u32,
                width_px: Some(1024),
            },
            _ => return Err(format!("Unsupported office action '{domain}.{action}'.")),
        };

        let key = ArtifactKey::new(space_id, artifact_id);
        let store = Arc::new(InMemoryArtifactStore::default());
        store.insert(StoredArtifact {
            key: key.clone(),
            filename: filename.clone(),
            version: current_version,
            bytes,
        });
        let worker = HeadlessOfficeWorker::new(Arc::clone(&store));
        let base_version = if command.is_mutating() {
            Some(args["baseVersion"].as_u64().unwrap_or(current_version))
        } else {
            None
        };
        let result = worker
            .execute(OfficeWorkerRequest {
                key: key.clone(),
                base_version,
                author: Some(format!("bot:{}", config.bot_id)),
                converted_copy_name: None,
                command,
            })
            .await
            .map_err(|e| e.to_string())?;

        // 4. For edits that changed bytes, upload the new version back via run pass!
        let mut uploaded_reply: Option<Value> = None;
        if result.changed && result.saved {
            let updated_bytes = if let Some(ref copy) = result.converted_copy {
                store
                    .get(&ArtifactKey::new(space_id, &copy.artifact_id))
                    .map(|a| a.bytes)
                    .ok_or_else(|| "Converted office copy missing from worker store.".to_owned())?
            } else {
                store
                    .get(&key)
                    .map(|a| a.bytes)
                    .ok_or_else(|| "Updated office bytes missing from worker store.".to_owned())?
            };
            let reply = self
                .upload_artifact_version(
                    config,
                    base,
                    space_id,
                    artifact_id,
                    result.version,
                    &updated_bytes,
                )
                .await?;
            uploaded_reply = Some(reply);
        }

        // 5. For docs.export with `saveName`, write exported bytes into the job scratch folder.
        let mut saved_export_path: Option<String> = None;
        if domain == "docs" && action == "export" {
            let save_name = str_field(args, "saveName");
            if !save_name.is_empty() {
                if let Some(ref bin) = result.binary_output {
                    let clean_name = Path::new(save_name)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .ok_or_else(|| "Invalid saveName for export.".to_owned())?;
                    let scratch = self.job_scratch_dir(config)?;
                    let dest = scratch.join(clean_name);
                    std::fs::write(&dest, bin).map_err(|e| e.to_string())?;
                    saved_export_path = Some(dest.to_string_lossy().into_owned());
                }
            }
        }

        let mut out = json!({
            "version": result.version,
            "changed": result.changed,
            "saved": result.saved,
            "data": result.data,
        });
        if let Some(copy) = result.converted_copy {
            out["converted_copy"] = serde_json::to_value(copy).unwrap_or(Value::Null);
        }
        if let Some(mime) = result.mime_type {
            out["mime_type"] = json!(mime);
        }
        if let Some(bin) = result.binary_output {
            out["byte_size"] = json!(bin.len());
            out["binary_base64"] = json!(base64::engine::general_purpose::STANDARD.encode(&bin));
        }
        if let Some(path) = saved_export_path {
            out["saved_path"] = json!(path);
        }
        if let Some(up) = uploaded_reply {
            out["artifact"] = up;
        }
        Ok(out)
    }

    async fn run_pass_bytes(&self, config: &HostMcpRun, url: &str) -> Result<Vec<u8>, String> {
        let resp = self
            .http_client()
            .get(url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", config.run_pass_token),
            )
            .send()
            .await
            .map_err(|e| format!("Could not download artifact bytes: {}", e.without_url()))?;
        let status = resp.status();
        // Handle 302 presigned object-storage redirect without leaking the run pass header!
        if status.is_redirection() {
            if let Some(loc) = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
            {
                let redir = self.http_client().get(loc).send().await.map_err(|e| {
                    format!(
                        "Could not follow artifact download URL: {}",
                        e.without_url()
                    )
                })?;
                if !redir.status().is_success() {
                    return Err(format!(
                        "Artifact storage download failed ({}).",
                        redir.status()
                    ));
                }
                return redir
                    .bytes()
                    .await
                    .map(|b| b.to_vec())
                    .map_err(|e| e.to_string());
            }
        }
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(format!(
                "Could not fetch artifact content ({status}): {text}"
            ));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| e.to_string())
    }

    async fn upload_artifact_version(
        &self,
        config: &HostMcpRun,
        base: &str,
        space_id: &str,
        artifact_id: &str,
        version: u64,
        bytes: &[u8],
    ) -> Result<Value, String> {
        let sp = enc(space_id);
        let aid = enc(artifact_id);
        let sha = hex::encode(Sha256::digest(bytes));
        let start_url = format!("{base}/spaces/{sp}/artifacts/uploads");
        let start_resp = self
            .http_client()
            .post(&start_url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", config.run_pass_token),
            )
            .json(&json!({
                "sha256": sha,
                "size": bytes.len(),
            }))
            .send()
            .await;

        if let Ok(resp) = start_resp {
            if resp.status().is_success() {
                if let Ok(started) = resp.json::<Value>().await {
                    if let Some(upload_id) = started["upload_id"].as_str() {
                        if started["present"].as_bool() != Some(true) {
                            if let Some(single) = started.get("single") {
                                if let Some(put_url) = single["url"].as_str() {
                                    let method = single["method"]
                                        .as_str()
                                        .and_then(|m| Method::from_bytes(m.as_bytes()).ok())
                                        .unwrap_or(Method::PUT);
                                    let mut put_req = self.http_client().request(method, put_url);
                                    if let Some(hdrs) = single["headers"].as_object() {
                                        for (k, v) in hdrs {
                                            if let Some(vs) = v.as_str() {
                                                put_req = put_req.header(k, vs);
                                            }
                                        }
                                    }
                                    let put_res =
                                        put_req.body(bytes.to_vec()).send().await.map_err(|e| {
                                            format!(
                                                "Artifact upload PUT failed: {}",
                                                e.without_url()
                                            )
                                        })?;
                                    if !put_res.status().is_success() {
                                        return Err(format!(
                                            "Artifact upload PUT rejected ({}).",
                                            put_res.status()
                                        ));
                                    }
                                }
                            }
                            let _ = self
                                .run_pass_json(
                                    config,
                                    Method::POST,
                                    &format!(
                                        "{base}/spaces/{sp}/artifacts/uploads/{}/complete",
                                        enc(upload_id)
                                    ),
                                    Some(json!({})),
                                )
                                .await?;
                        }
                        return self
                            .run_pass_json(
                                config,
                                Method::POST,
                                &format!("{base}/spaces/{sp}/artifacts/{aid}/versions"),
                                Some(json!({
                                    "upload_id": upload_id,
                                    "version": version,
                                })),
                            )
                            .await;
                    }
                }
            }
        }

        // Direct fallback when presigned upload endpoints are not configured (e.g. local/test server).
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        self.run_pass_json(
            config,
            Method::POST,
            &format!("{base}/spaces/{sp}/artifacts/{aid}/versions"),
            Some(json!({
                "content_base64": b64,
                "version": version,
                "sha256": sha,
                "size": bytes.len(),
            })),
        )
        .await
    }
}

#[cfg(target_os = "macos")]
fn try_spawn_hidden_bot_browser() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent() else {
        return false;
    };
    let candidates = [
        dir.join("misty-desktop"),
        dir.join("Misty"),
        dir.join("../MacOS/misty-desktop"),
        dir.join("../MacOS/Misty"),
    ];
    let Some(app_bin) = candidates.into_iter().find(|p| p.is_file()) else {
        return false;
    };
    crate::terminal::noninteractive_process::command(app_bin)
        .arg("--hidden-bot-browser")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
}
