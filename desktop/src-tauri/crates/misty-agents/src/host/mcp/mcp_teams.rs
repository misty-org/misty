//! What a Bot's job does with a Space's teams, their tasks and the projects they share.
//!
//! The server knows which Space a job may reach, but not which teams its card names. That limit is kept here: the gate
//! gets the teams behind the ids an agent gives, and lists come back without what belongs to other teams.

use crate::tools::{names_an_id, BotCardScope, TeamAction, PROJECT_ID_FIELD, TASK_ID_FIELDS};
use base64::Engine as _;
use reqwest::Method;
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use super::dispatch::{enc, qs, str_field};
use super::requests::{get, Ask};
use super::{DispatchContext, HostMcpRun, HostMcpServer};

/// Maximum single task attachment size (matches server `UploadPurposeChatAttachment` limit: 10 MiB).
const MAX_TASK_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;

fn project_is_ours(card: &BotCardScope, project: &Value) -> bool {
    project["team_ids"].as_array().is_some_and(|teams| {
        !teams.is_empty()
            && teams
                .iter()
                .all(|id| id.as_str().is_some_and(|id| card.allows_team(id)))
    })
}

/// How many tasks an agent gets when it doesn't say.
const TASKS_AT_ONCE: usize = 100;
/// How many pages of closed tasks one call goes through. The agent can go on from where it stopped.
const MOST_LOOKS: usize = 20;

fn limit_of(args: &Value, otherwise: usize) -> usize {
    args["limit"]
        .as_u64()
        .and_then(|limit| usize::try_from(limit).ok())
        .filter(|limit| *limit > 0)
        .unwrap_or(otherwise)
}

fn page_len(answer: &Value) -> usize {
    answer["tasks"].as_array().map_or(0, Vec::len)
}

/// Leaves out of a list what isn't for this Bot.
const NO_TEAM: &str = "There is no team with that ID in this Space.";

fn the_one(answer: &mut Value, list: &str, ours: impl Fn(&Value) -> bool) -> Option<Value> {
    let items = answer.get_mut(list)?.as_array_mut()?;
    items.iter_mut().find(|item| ours(item)).map(Value::take)
}

/// Where the closed tasks after this one begin, as the server says it.
fn after(task: &Value) -> Option<String> {
    let at = ["completed_at", "updated_at"]
        .iter()
        .find_map(|at| task[at].as_str())?;
    Some(format!("{at},{}", task["id"].as_str()?))
}

fn keep(answer: &mut Value, list: &str, ours: impl Fn(&Value) -> bool) {
    if let Some(items) = answer.get_mut(list).and_then(Value::as_array_mut) {
        items.retain(ours);
    }
}

impl HostMcpServer {
    /// The teams behind the tasks and the project an input names by id, for the gate to check against the card.
    /// None when the card names no teams or the input names nothing by id.
    pub(crate) async fn lookup_involved_teams(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Option<Vec<String>>, String> {
        let tasks = TASK_ID_FIELDS
            .iter()
            .filter(|field| names_an_id(args, field))
            .map(|field| ("tasks", *field));
        let project = names_an_id(args, PROJECT_ID_FIELD).then_some(("projects", PROJECT_ID_FIELD));
        let named: Vec<_> = tasks.chain(project).collect();
        if named.is_empty() || !config.card.limits_teams() {
            return Ok(None);
        }
        let Some(base) = config.api_base.as_deref().filter(|b| !b.is_empty()) else {
            crate::host::mcp::mcp_call::note_unreachable();
            return Err("Server connection is unavailable to check whose task that is.".into());
        };
        if !config.run_pass_token.starts_with("mrp_") {
            return Err("Missing capability-limited run pass to check whose task that is.".into());
        }
        let space = format!(
            "{}/spaces/{}",
            base.trim_end_matches('/'),
            enc(str_field(args, "spaceId"))
        );
        let mut teams = Vec::new();
        for (kind, field) in named {
            let id = str_field(args, field);
            if id.is_empty() {
                return Err(format!("{field} has to be an id."));
            }
            let url = format!("{space}/{kind}/{}", enc(id));
            let found = self.run_pass_json(config, Method::GET, &url, None).await?;
            let owners: Vec<String> = if kind == "tasks" {
                found["task"]["team_id"]
                    .as_str()
                    .map(str::to_owned)
                    .into_iter()
                    .collect()
            } else {
                serde_json::from_value(found["project"]["team_ids"].clone()).unwrap_or_default()
            };
            if owners.is_empty() {
                return Err(format!(
                    "Misty couldn't tell which team {field} belongs to."
                ));
            }
            teams.extend(owners);
        }
        Ok(Some(teams))
    }

    /// What has to be right before a team's request goes out, beyond what the gate looked at.
    pub(super) async fn check_team_request(
        &self,
        config: &HostMcpRun,
        action: TeamAction,
        args: &Value,
    ) -> Result<(), String> {
        match action {
            TeamAction::TaskMove => {
                let to = str_field(args, "teamId");
                let within =
                    str_field(args, "columnId").len() + str_field(args, "afterTaskId").len();
                if to.is_empty() && within == 0 && str_field(args, "status").is_empty() {
                    return Err("Say where to: teamId for another team, or columnId, status or afterTaskId within its own.".into());
                }
                if !to.is_empty() && within > 0 {
                    return Err("Move it to the other team first, then to a place in it.".into());
                }
            }
            TeamAction::LabelManage
                if str_field(args, "op") == "create" && str_field(args, "name").is_empty() =>
            {
                return Err("Say what the label is called in name.".into());
            }
            TeamAction::LabelManage
                if str_field(args, "op") == "update" && str_field(args, "labelId").is_empty() =>
            {
                return Err("Say which label in labelId.".into());
            }
            // The gate looked at the task that was named, and the server goes by the comment alone.
            TeamAction::CommentEdit if config.card.limits_teams() => {
                let base = self.require_server_base(config)?;
                let space = enc(str_field(args, "spaceId"));
                let task = enc(str_field(args, "taskId"));
                let url = format!("{base}/spaces/{space}/tasks/{task}");
                let found = self.run_pass_json(config, Method::GET, &url, None).await?;
                let there = found["comments"].as_array().is_some_and(|comments| {
                    comments
                        .iter()
                        .any(|comment| comment["id"] == str_field(args, "commentId"))
                });
                if !there {
                    return Err("That comment isn't on that task.".into());
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Leaves out of an answer the teams and projects that aren't for this Bot.
    pub(super) fn keep_our_teams(config: &HostMcpRun, action: TeamAction, answer: &mut Value) {
        match action {
            TeamAction::List => keep(answer, "teams", |team| {
                config
                    .card
                    .allows_team(team["id"].as_str().unwrap_or_default())
            }),
            TeamAction::ProjectList if config.card.limits_teams() => {
                keep(answer, "projects", |project| {
                    project_is_ours(&config.card, project)
                });
            }
            _ => {}
        }
    }

    /// The team tools that take more than one request.
    pub(crate) async fn dispatch_team_action(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        action: TeamAction,
        args: &Value,
    ) -> Result<Value, String> {
        let base = self.require_server_base(config)?;
        let space = format!("/spaces/{}", enc(str_field(args, "spaceId")));
        let look = |path: String| self.send_ask(config, ctx, get(path));
        match action {
            TeamAction::Get => {
                let id = str_field(args, "teamId");
                let mut team = look(format!("{space}/teams")).await?;
                let team = the_one(&mut team, "teams", |team| team["id"] == id).ok_or(NO_TEAM)?;
                let members = look(format!("{space}/teams/{}/members", enc(id))).await?;
                Ok(json!({ "team": team, "members": members["members"] }))
            }
            TeamAction::SetupGet => {
                let team = str_field(args, "teamId");
                let mut setup = look(format!("{space}/team-setups")).await?;
                let setup = the_one(&mut setup, "setups", |setup| setup["team_id"] == team)
                    .ok_or(NO_TEAM)?;
                let labels = look(format!("{space}/task-labels")).await?;
                let mut cycles = look(format!("{space}/team-cycles?team={}", enc(team))).await?;
                keep(&mut cycles, "cycles", |cycle| cycle["team_id"] == team);
                Ok(json!({
                    "team_id": team,
                    "setup": setup,
                    "labels": labels["labels"],
                    "cycles": cycles["cycles"],
                }))
            }
            TeamAction::TaskList => self.list_tasks(config, ctx, &space, args).await,
            TeamAction::TaskSearch => {
                let query = qs(&[
                    ("q", str_field(args, "query")),
                    ("team", str_field(args, "teamId")),
                ]);
                let mut answer = look(format!("{space}/tasks/search{query}")).await?;
                if let Some(hits) = answer["hits"].as_array_mut() {
                    hits.truncate(limit_of(args, hits.len()));
                }
                Ok(answer)
            }
            TeamAction::TaskAttach => {
                let task = format!("{base}{space}/tasks/{}", enc(str_field(args, "taskId")));
                self.exec_task_attach(config, ctx, &format!("{base}{space}"), &task, args)
                    .await
            }
            other => Err(format!("{other:?} has no request of its own.")),
        }
    }

    /// The server keeps open tasks, closed ones and the ones in the archive apart, and looks at a team, a project and
    /// a cycle. The rest of what an agent asks for is picked out here.
    async fn list_tasks(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        space: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let status = str_field(args, "status");
        let person = str_field(args, "assigneeUserId");
        let closed = matches!(status, "closed" | "done" | "canceled");
        let scope = if args["archived"] == true {
            "archived"
        } else if closed {
            "closed"
        } else {
            ""
        };
        let most = limit_of(args, TASKS_AT_ONCE);
        let ours = |task: &Value| {
            (matches!(status, "" | "open" | "closed") || task["status"] == status)
                && (person.is_empty() || task["assignee_user_id"] == person)
        };
        // Only what the server picks out itself can be asked for by the number.
        let picks = !person.is_empty() || !matches!(status, "" | "open" | "closed");
        let ask = |cursor: &str| -> Ask {
            let limit = if scope == "closed" && !picks {
                most.to_string()
            } else {
                String::new()
            };
            let query = qs(&[
                ("team", str_field(args, "teamId")),
                ("project", str_field(args, "projectId")),
                ("cycle", str_field(args, "cycleId")),
                ("scope", scope),
                ("before", cursor),
                ("limit", &limit),
            ]);
            get(format!("{space}/tasks{query}"))
        };
        if scope != "closed" {
            // These come all at once, so the cursor is only how many the agent has had.
            let had: usize = str_field(args, "cursor").parse().unwrap_or(0);
            let mut all = self.send_ask(config, ctx, ask("")).await?;
            keep(&mut all, "tasks", ours);
            let tasks = all["tasks"].as_array().cloned().unwrap_or_default();
            let page: Vec<Value> = tasks.iter().skip(had).take(most).cloned().collect();
            let mut out = json!({ "tasks": page, "total": tasks.len() });
            if had + page_len(&out) < tasks.len() {
                out["next"] = json!((had + page_len(&out)).to_string());
            }
            return Ok(out);
        }
        let mut tasks: Vec<Value> = Vec::new();
        let mut cursor = str_field(args, "cursor").to_owned();
        for _ in 0..MOST_LOOKS {
            let mut page = self.send_ask(config, ctx, ask(&cursor)).await?;
            keep(&mut page, "tasks", ours);
            tasks.extend(page["tasks"].as_array().cloned().unwrap_or_default());
            cursor = page["next"].as_str().unwrap_or_default().to_owned();
            if cursor.is_empty() || tasks.len() >= most {
                break;
            }
        }
        if tasks.len() > most {
            tasks.truncate(most);
            cursor = tasks.last().and_then(after).unwrap_or_default();
        }
        let mut out = json!({ "tasks": tasks });
        if !cursor.is_empty() {
            out["next"] = json!(cursor);
        }
        Ok(out)
    }

    async fn exec_task_attach(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        space_url: &str,
        task_url: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let existing_ids: Vec<String> = args
            .get("attachmentIds")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        if !existing_ids.is_empty() {
            let mut task_res = self
                .run_pass_json_ctx(
                    config,
                    ctx,
                    Method::POST,
                    &format!("{task_url}/attachments"),
                    Some(json!({ "attachment_ids": existing_ids })),
                )
                .await?;
            if let Some(obj) = task_res.as_object_mut() {
                obj.insert(
                    "undo".into(),
                    json!(
                        "Cannot be undone by an agent; only a person can remove a task attachment."
                    ),
                );
            }
            return Ok(task_res);
        }

        let (bytes, filename, mime) = self.read_task_attachment_input(config, args)?;
        if bytes.is_empty() {
            return Err("Cannot attach an empty file to a task.".into());
        }
        if bytes.len() > MAX_TASK_ATTACHMENT_BYTES {
            return Err("That file exceeds the 10 MB task attachment limit.".into());
        }

        let sha = hex::encode(Sha256::digest(&bytes));
        // The task it is for, so that the server decides about the right team.
        let about = format!("?task_id={}", enc(str_field(args, "taskId")));
        let initiated = self
            .run_pass_json_ctx(
                config,
                ctx,
                Method::POST,
                &format!("{space_url}/library/uploads{about}"),
                Some(json!({
                    "filename": filename,
                    "mime_type": mime,
                    "byte_size": bytes.len(),
                    "sha256": sha,
                    "purpose": "attachment",
                })),
            )
            .await?;

        let upload_id = initiated["upload"]["id"]
            .as_str()
            .or_else(|| initiated["upload_id"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Server did not return an upload ID for task attachment.".to_owned())?
            .to_owned();

        let finalize_headers: Vec<(String, String)> = initiated["finalize"]["headers"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
            .collect();

        if let Some(transfer) = initiated.get("transfer") {
            if let Some(put_url) = transfer["url"].as_str().filter(|s| !s.trim().is_empty()) {
                let method = transfer["method"]
                    .as_str()
                    .and_then(|m| Method::from_bytes(m.as_bytes()).ok())
                    .unwrap_or(Method::PUT);
                let mut req = self.http_client().request(method, put_url);
                if let Some(hdrs) = transfer["headers"].as_object() {
                    for (k, v) in hdrs {
                        let lower = k.to_ascii_lowercase();
                        if matches!(
                            lower.as_str(),
                            "host" | "content-length" | "connection" | "origin"
                        ) {
                            continue;
                        }
                        if let Some(vs) = v.as_str().filter(|s| !s.is_empty()) {
                            req = req.header(k.as_str(), vs);
                        }
                    }
                }
                let put_res = req
                    .body(bytes.clone())
                    .send()
                    .await
                    .map_err(|e| format!("Task attachment upload failed: {}", e.without_url()));
                let ok_put = match put_res {
                    Ok(resp) if resp.status().is_success() => Ok(()),
                    Ok(resp) => Err(format!(
                        "Task attachment upload was rejected ({}).",
                        resp.status()
                    )),
                    Err(err) => Err(err),
                };
                if let Err(err) = ok_put {
                    let _ = self
                        .run_pass_json_with_headers(
                            config,
                            ctx,
                            &finalize_headers,
                            Method::POST,
                            &format!(
                                "{space_url}/library/uploads/{}/abort{about}",
                                enc(&upload_id)
                            ),
                            Some(json!({})),
                        )
                        .await;
                    return Err(err);
                }
            }
        }

        let finalized = match self
            .run_pass_json_with_headers(
                config,
                ctx,
                &finalize_headers,
                Method::POST,
                &format!(
                    "{space_url}/library/uploads/{}/finalize{about}",
                    enc(&upload_id)
                ),
                Some(json!({})),
            )
            .await
        {
            Ok(res) => res,
            Err(err) => {
                let _ = self
                    .run_pass_json_with_headers(
                        config,
                        ctx,
                        &finalize_headers,
                        Method::POST,
                        &format!(
                            "{space_url}/library/uploads/{}/abort{about}",
                            enc(&upload_id)
                        ),
                        Some(json!({})),
                    )
                    .await;
                return Err(err);
            }
        };

        let attachment_id = finalized["attachment"]["id"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                "Server did not return an attachment ID after upload finalize.".to_owned()
            })?
            .to_owned();

        let task_res = self
            .run_pass_json_ctx(
                config,
                ctx,
                Method::POST,
                &format!("{task_url}/attachments"),
                Some(json!({ "attachment_ids": [attachment_id] })),
            )
            .await?;

        Ok(json!({
            "task": task_res,
            "attachment": {
                "id": attachment_id,
                "name": filename,
                "mimeType": mime,
                "byteSize": bytes.len(),
            },
            "undo": "Cannot be undone by an agent; only a person can remove a task attachment.",
        }))
    }

    fn read_task_attachment_input(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<(Vec<u8>, String, String), String> {
        let explicit_name = str_field(args, "name");
        let explicit_mime = str_field(args, "mime");
        let path_str = str_field(args, "path");

        if !path_str.is_empty() {
            let (bytes, own_name) = self
                .run_folders(config)
                .read_bytes(path_str, MAX_TASK_ATTACHMENT_BYTES)?;
            let filename = if explicit_name.is_empty() {
                own_name
            } else {
                explicit_name.to_owned()
            };
            let mime = if !explicit_mime.is_empty() {
                explicit_mime.to_owned()
            } else {
                guess_attachment_mime(&filename).to_owned()
            };
            return Ok((bytes, filename, mime));
        }

        if let Some(b64) = args["contentBase64"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
        {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map_err(|e| format!("Invalid contentBase64: {e}"))?;
            let filename = if !explicit_name.is_empty() {
                explicit_name.to_owned()
            } else {
                "attachment.bin".to_owned()
            };
            let mime = if !explicit_mime.is_empty() {
                explicit_mime.to_owned()
            } else {
                guess_attachment_mime(&filename).to_owned()
            };
            return Ok((bytes, filename, mime));
        }

        if let Some(text) = args["content"].as_str() {
            let filename = if !explicit_name.is_empty() {
                explicit_name.to_owned()
            } else {
                "attachment.txt".to_owned()
            };
            let mime = if !explicit_mime.is_empty() {
                explicit_mime.to_owned()
            } else {
                guess_attachment_mime(&filename).to_owned()
            };
            return Ok((text.as_bytes().to_vec(), filename, mime));
        }

        Err(
            "Provide path, content, contentBase64, or attachmentIds to attach a file to the task."
                .into(),
        )
    }
}

fn guess_attachment_mime(filename: &str) -> &'static str {
    let ext = filename
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "txt" | "log" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "json" => "application/json",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
#[path = "mcp_teams_tests.rs"]
mod tests;
