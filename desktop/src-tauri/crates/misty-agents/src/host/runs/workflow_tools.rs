//! Local MCP tools for agents and Bots to inspect and schedule Bot workflows in Automations.
//!
//! Each Bot schedule is an ordinary Automations workflow (`schedule -> bot`) stored and run
//! locally in `misty-agents` on the Bot's own computer.

use serde_json::{json, Value};

use crate::host::bots::cron;
use crate::host::mcp::mcp_server::HostMcpRun;
use crate::workflows::Workflows;

use super::queued::Problem;
use super::{now_ms, random_id, RemoteControl};

fn str_arg<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("").trim()
}

fn find_block<'a>(workflow: &'a Value, kind: &str) -> Option<(&'a str, &'a Value)> {
    workflow["blocks"]
        .as_object()?
        .iter()
        .find(|(_, block)| block["type"].as_str() == Some(kind))
        .map(|(id, block)| (id.as_str(), block))
}

fn summarize_bot_workflow(
    workflow: &Value,
    live: Option<i64>,
    paused: bool,
    next_at: Option<i64>,
) -> Option<Value> {
    let (_, bot_block) = find_block(workflow, "bot")?;
    let bot_id = bot_block["values"]["bot"]
        .as_str()
        .unwrap_or_default()
        .trim();
    if bot_id.is_empty() {
        return None;
    }
    let prompt = bot_block["values"]["prompt"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let (cron_expr, timezone) = find_block(workflow, "schedule")
        .map(|(_, sched)| {
            let s = &sched["values"]["schedule"];
            (
                s["cron"].as_str().unwrap_or_default().to_owned(),
                s["timezone"].as_str().unwrap_or("UTC").to_owned(),
            )
        })
        .unwrap_or_default();
    let id = workflow["id"].as_str().unwrap_or_default();
    let name = workflow["name"].as_str().unwrap_or_default();
    let enabled = live.is_some() && !paused;
    let next_run_at = next_at
        .and_then(|ms| u64::try_from(ms).ok())
        .map(cron::iso)
        .unwrap_or_default();
    Some(json!({
        "id": id,
        "workflow_id": id,
        "bot_id": bot_id,
        "name": name,
        "cron_expr": cron_expr,
        "timezone": timezone,
        "prompt": prompt,
        "enabled": enabled,
        "live": live,
        "paused": paused,
        "next_run_at": next_run_at,
    }))
}

fn build_scheduled_bot_workflow(
    id: &str,
    name: &str,
    bot_id: &str,
    cron_expr: &str,
    timezone: &str,
    prompt: &str,
    existing: Option<&Value>,
) -> Value {
    let ts = now_ms();
    let created_at = existing.and_then(|w| w["createdAt"].as_u64()).unwrap_or(ts);
    let folder_id = existing
        .map(|w| w["folderId"].clone())
        .unwrap_or(Value::Null);
    let description = existing
        .and_then(|w| w["description"].as_str())
        .unwrap_or("")
        .to_owned();
    let variables = existing
        .and_then(|w| w["variables"].as_array())
        .cloned()
        .unwrap_or_default();

    // If updating an existing workflow that already has both a `schedule` and `bot` block,
    // preserve any other blocks/edges the person added on the Automations canvas.
    if let Some(prev) = existing {
        if let (Some((sched_id, _)), Some((bot_block_id, _))) =
            (find_block(prev, "schedule"), find_block(prev, "bot"))
        {
            let mut next = prev.clone();
            next["name"] = json!(name);
            next["updatedAt"] = json!(ts);
            if let Some(blocks) = next["blocks"].as_object_mut() {
                if let Some(sched) = blocks.get_mut(sched_id) {
                    sched["values"]["schedule"] =
                        json!({ "cron": cron_expr, "timezone": timezone });
                }
                if let Some(bot_block) = blocks.get_mut(bot_block_id) {
                    bot_block["values"]["bot"] = json!(bot_id);
                    bot_block["values"]["prompt"] = json!(prompt);
                }
            }
            return next;
        }
    }

    json!({
        "id": id,
        "name": name,
        "description": description,
        "folderId": folder_id,
        "blocks": {
            "schedule": {
                "id": "schedule",
                "type": "schedule",
                "name": "Schedule",
                "position": { "x": 80, "y": 140 },
                "values": {
                    "schedule": { "cron": cron_expr, "timezone": timezone },
                    "inputs": []
                },
                "enabled": true
            },
            "bot": {
                "id": "bot",
                "type": "bot",
                "name": "Bot",
                "position": { "x": 420, "y": 140 },
                "values": {
                    "bot": bot_id,
                    "prompt": prompt
                },
                "enabled": true
            }
        },
        "edges": [
            {
                "id": "schedule->bot",
                "source": "schedule",
                "sourceHandle": "source",
                "target": "bot"
            }
        ],
        "variables": variables,
        "locked": false,
        "createdAt": created_at,
        "updatedAt": ts
    })
}

impl RemoteControl {
    fn open_workflows(&self) -> Result<&Workflows, String> {
        self.workflows
            .0
            .get()
            .ok_or_else(|| "Automations are not available on this computer.".into())
    }

    pub(crate) async fn tool_automations_list(
        &self,
        _config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let workflows = self.open_workflows()?;
        let filter_bot = str_arg(args, "botId");
        let overview = workflows.handle(json!({ "do": "overview" })).await?;
        let mut out = Vec::new();
        for item in overview["workflows"].as_array().into_iter().flatten() {
            let Some(id) = item["id"].as_str() else {
                continue;
            };
            let live = item["live"].as_i64();
            let paused = item["paused"].as_bool().unwrap_or(false);
            let next_at = item["nextAt"].as_i64();
            let Ok(body) = workflows.handle(json!({ "do": "get", "id": id })).await else {
                continue;
            };
            let Some(summary) = summarize_bot_workflow(&body, live, paused, next_at) else {
                continue;
            };
            if !filter_bot.is_empty() && summary["bot_id"].as_str() != Some(filter_bot) {
                continue;
            }
            out.push(summary);
        }
        Ok(json!({ "automations": out, "count": out.len() }))
    }

    pub(crate) async fn tool_automations_get(
        &self,
        _config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let workflows = self.open_workflows()?;
        let id = str_arg(args, "automationId");
        if id.is_empty() {
            return Err("automationId is required.".into());
        }
        let overview = workflows.handle(json!({ "do": "overview" })).await?;
        let meta = overview["workflows"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| item["id"].as_str() == Some(id));
        let body = workflows.handle(json!({ "do": "get", "id": id })).await?;
        let live = meta.and_then(|m| m["live"].as_i64());
        let paused = meta.and_then(|m| m["paused"].as_bool()).unwrap_or(false);
        let next_at = meta.and_then(|m| m["nextAt"].as_i64());
        let runs = workflows
            .handle(json!({ "do": "runs", "workflow": id, "limit": 10 }))
            .await
            .unwrap_or_else(|_| json!([]));
        let summary = summarize_bot_workflow(&body, live, paused, next_at).unwrap_or_else(|| {
            json!({
                "id": id,
                "workflow_id": id,
                "name": body["name"],
                "enabled": live.is_some() && !paused,
                "live": live,
                "paused": paused,
            })
        });
        Ok(json!({ "automation": summary, "runs": runs }))
    }

    pub(crate) async fn tool_automations_save(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let workflows = self.open_workflows()?;
        let existing_id = str_arg(args, "automationId");
        let bot_id = match str_arg(args, "botId") {
            "" => config.bot_id.trim(),
            given => given,
        };
        if bot_id.is_empty() {
            return Err("botId is required.".into());
        }
        let name = str_arg(args, "name");
        if name.is_empty() {
            return Err("name is required.".into());
        }
        let cron_expr = str_arg(args, "cronExpr");
        if cron_expr.is_empty() {
            return Err("cronExpr is required.".into());
        }
        let timezone = match str_arg(args, "timezone") {
            "" => "UTC",
            tz => tz,
        };
        cron::check(cron_expr, timezone)?;
        let prompt = str_arg(args, "prompt");
        if prompt.is_empty() {
            return Err("prompt is required.".into());
        }

        // Verify the target Bot lives on this computer (fail closed; no silent fallback).
        let own_device = self.own_device_id();
        if own_device.is_empty() {
            return Err("This computer is not connected to Misty yet.".into());
        }
        let card = self
            .fetch_verified_card("", Some(bot_id), None)
            .await
            .map_err(|p| match p {
                Problem::Later(why) | Problem::Refused(why) => why,
            })?;
        if card.default_device_id.as_deref() != Some(own_device.as_str()) {
            return Err(
                "That Bot lives on another computer, so its automation must be created there."
                    .into(),
            );
        }

        let (id, existing) = if existing_id.is_empty() {
            (random_id("wf"), None)
        } else {
            let prev = workflows
                .handle(json!({ "do": "get", "id": existing_id }))
                .await
                .ok();
            (existing_id.to_owned(), prev)
        };
        let workflow = build_scheduled_bot_workflow(
            &id,
            name,
            bot_id,
            cron_expr,
            timezone,
            prompt,
            existing.as_ref(),
        );
        workflows
            .handle(json!({ "do": "save", "workflow": workflow }))
            .await?;
        workflows
            .handle(json!({ "do": "deploy", "id": id }))
            .await?;

        let next_run_at = cron::next_time(cron_expr, timezone, now_ms())
            .map(cron::iso)
            .unwrap_or_default();
        Ok(json!({
            "automation": {
                "id": id,
                "workflow_id": id,
                "bot_id": bot_id,
                "name": name,
                "cron_expr": cron_expr,
                "timezone": timezone,
                "prompt": prompt,
                "enabled": true,
                "next_run_at": next_run_at,
            }
        }))
    }

    pub(crate) async fn tool_automations_set_enabled(
        &self,
        _config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let workflows = self.open_workflows()?;
        let id = str_arg(args, "automationId");
        if id.is_empty() {
            return Err("automationId is required.".into());
        }
        let Some(enabled) = args.get("enabled").and_then(Value::as_bool) else {
            return Err("enabled must be a boolean.".into());
        };
        if enabled {
            let overview = workflows.handle(json!({ "do": "overview" })).await?;
            let is_live = overview["workflows"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|item| item["id"].as_str() == Some(id))
                .and_then(|item| item["live"].as_i64())
                .is_some();
            if is_live {
                workflows
                    .handle(json!({ "do": "pause", "id": id, "paused": false }))
                    .await?;
            } else {
                workflows
                    .handle(json!({ "do": "deploy", "id": id }))
                    .await?;
            }
        } else {
            workflows
                .handle(json!({ "do": "pause", "id": id, "paused": true }))
                .await?;
        }
        Ok(json!({ "id": id, "workflow_id": id, "enabled": enabled }))
    }

    pub(crate) async fn tool_automations_trash(
        &self,
        _config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let workflows = self.open_workflows()?;
        let id = str_arg(args, "automationId");
        if id.is_empty() {
            return Err("automationId is required.".into());
        }
        workflows
            .handle(json!({ "do": "delete", "id": id }))
            .await?;
        Ok(json!({ "id": id, "workflow_id": id, "deleted": true }))
    }

    pub(crate) async fn tool_automations_run_now(
        &self,
        _config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let workflows = self.open_workflows()?;
        let id = str_arg(args, "automationId");
        if id.is_empty() {
            return Err("automationId is required.".into());
        }
        let run = workflows
            .handle(json!({ "do": "run", "id": id, "live": true }))
            .await?;
        Ok(json!({ "id": id, "workflow_id": id, "run": run }))
    }

    pub(crate) async fn tool_automations_history(
        &self,
        _config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let workflows = self.open_workflows()?;
        let id = str_arg(args, "automationId");
        if id.is_empty() {
            return Err("automationId is required.".into());
        }
        let limit = args
            .get("limit")
            .and_then(Value::as_i64)
            .unwrap_or(20)
            .clamp(1, 100);
        let mut runs = workflows
            .handle(json!({ "do": "runs", "workflow": id, "limit": limit }))
            .await?;
        // What a Bot said has rules of its own, which `bots.job_history` goes by.
        for run in runs.as_array_mut().into_iter().flatten() {
            let jobs = self.jobs_of_workflow_run(run["id"].as_str().unwrap_or_default())?;
            if !jobs.is_empty() {
                run["bot_jobs"] = json!(jobs);
            }
        }
        Ok(json!({ "automation_id": id, "workflow_id": id, "runs": runs }))
    }
}
