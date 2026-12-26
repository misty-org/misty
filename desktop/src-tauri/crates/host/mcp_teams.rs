//! What a Bot's job does with a Space's teams, their tasks and the projects they share.
//!
//! The server knows which Space a job may reach, but not which teams its card names. That limit is kept here: the gate
//! gets the teams behind the ids an agent gives, and lists come back without what belongs to other teams.

use misty_tools::{names_an_id, BotCardScope, PROJECT_ID_FIELD, TASK_ID_FIELDS};
use reqwest::Method;
use serde_json::{json, Map, Value};

use super::dispatch::{enc, qs, str_field};
use super::{HostMcpRun, HostMcpServer};

const TASK_FIELDS: &[(&str, &str)] = &[
    ("teamId", "team_id"),
    ("title", "title"),
    ("description", "description"),
    ("status", "status"),
    ("priority", "priority"),
    ("assigneeUserId", "assignee_user_id"),
    ("dueOn", "due_on"),
    ("columnId", "column_id"),
    ("parentTaskId", "parent_task_id"),
    ("projectId", "project_id"),
    ("milestoneId", "milestone_id"),
    ("cycleId", "cycle_id"),
    ("estimate", "estimate"),
    ("archived", "archived"),
    ("revision", "revision"),
];

const PROJECT_FIELDS: &[(&str, &str)] = &[
    ("name", "name"),
    ("teamIds", "team_ids"),
    ("summary", "summary"),
    ("description", "description"),
    ("status", "status"),
    ("priority", "priority"),
    ("leadUserId", "lead_user_id"),
    ("startOn", "start_on"),
    ("targetOn", "target_on"),
    ("archived", "archived"),
    ("revision", "revision"),
];

/// The fields an agent gave, under the names the server has for them. What it left out stays as it is.
fn body(args: &Value, fields: &[(&str, &str)]) -> Value {
    let given = fields.iter().filter_map(|(field, name)| {
        let value = args.get(field).filter(|value| !value.is_null())?;
        Some(((*name).to_owned(), value.clone()))
    });
    Value::Object(given.collect::<Map<_, _>>())
}

fn project_is_ours(card: &BotCardScope, project: &Value) -> bool {
    project["team_ids"].as_array().is_some_and(|teams| {
        !teams.is_empty()
            && teams
                .iter()
                .all(|id| id.as_str().is_some_and(|id| card.allows_team(id)))
    })
}

/// Leaves out of a list what isn't for this Bot.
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

    pub(crate) async fn dispatch_team_action(
        &self,
        config: &HostMcpRun,
        base: &str,
        action: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let space = format!("{base}/spaces/{}", enc(str_field(args, "spaceId")));
        let task = || format!("{space}/tasks/{}", enc(str_field(args, "taskId")));
        let project = || format!("{space}/projects/{}", enc(str_field(args, "projectId")));
        let get =
            |url: String| async move { self.run_pass_json(config, Method::GET, &url, None).await };
        let send = |method: Method, url: String, body: Value| async move {
            self.run_pass_json(config, method, &url, Some(body)).await
        };

        match action {
            "list" => {
                let mut answer = get(format!("{space}/teams")).await?;
                keep(&mut answer, "teams", |team| {
                    let id = team["id"].as_str().unwrap_or_default();
                    config.card.allows_team(id)
                });
                Ok(answer)
            }
            "task_list" => {
                let query = qs(&[
                    ("team", str_field(args, "teamId")),
                    ("project", str_field(args, "projectId")),
                    ("cycle", str_field(args, "cycleId")),
                ]);
                get(format!("{space}/tasks{query}")).await
            }
            "task_get" => get(task()).await,
            "task_search" => {
                let query = qs(&[("q", str_field(args, "query"))]);
                let mut answer = get(format!("{space}/tasks/search{query}")).await?;
                let wanted = str_field(args, "teamId");
                if !wanted.is_empty() {
                    // The server searches every team, and an answer names its team only by the letters of its key.
                    let teams = get(format!("{space}/teams")).await?;
                    let key = teams["teams"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|team| team["id"] == wanted)
                        .and_then(|team| team["key"].as_str())
                        .ok_or("No team with that id in this Space.")?;
                    keep(&mut answer, "hits", |hit| {
                        let found = hit["task"]["key"].as_str().unwrap_or_default();
                        found.rsplit_once('-').is_some_and(|(team, _)| team == key)
                    });
                }
                Ok(answer)
            }
            "task_create" => {
                send(
                    Method::POST,
                    format!("{space}/tasks"),
                    body(args, TASK_FIELDS),
                )
                .await
            }
            "task_update" => send(Method::PATCH, task(), body(args, TASK_FIELDS)).await,
            "task_comment_add" => {
                let words = json!({ "body": str_field(args, "body") });
                send(Method::POST, format!("{}/comments", task()), words).await
            }
            "project_list" => {
                let mut answer = get(format!("{space}/projects")).await?;
                if config.card.limits_teams() {
                    keep(&mut answer, "projects", |project| {
                        project_is_ours(&config.card, project)
                    });
                }
                Ok(answer)
            }
            "project_get" => get(project()).await,
            "project_create" => {
                let wanted = body(args, PROJECT_FIELDS);
                send(Method::POST, format!("{space}/projects"), wanted).await
            }
            "project_update" => send(Method::PATCH, project(), body(args, PROJECT_FIELDS)).await,
            "project_update_add" => {
                let words = body(args, &[("health", "health"), ("body", "body")]);
                send(Method::POST, format!("{}/updates", project()), words).await
            }
            _ => Err(format!(
                "Action 'teams.{action}' is not executable in headless host mode."
            )),
        }
    }
}

#[cfg(test)]
#[path = "mcp_teams_tests.rs"]
mod tests;
