//! What the plain server tools ask Misty's server for, as data. A tool that needs more than one request has its own code.

use crate::tools::{HostAction, HostExtraServerAction as Extra, TeamAction as Team};
use reqwest::Method;
use serde_json::{json, Map, Value};

use super::dispatch::{enc, qs, str_field};

const TASK_FIELDS: &[(&str, &str)] = &[
    ("teamId", "team_id"),
    ("title", "title"),
    ("description", "description"),
    ("status", "status"),
    ("priority", "priority"),
    ("assigneeUserId", "assignee_user_id"),
    ("startOn", "start_on"),
    ("dueOn", "due_on"),
    ("columnId", "column_id"),
    ("parentTaskId", "parent_task_id"),
    ("projectId", "project_id"),
    ("milestoneId", "milestone_id"),
    ("cycleId", "cycle_id"),
    ("estimate", "estimate"),
    ("labelIds", "label_ids"),
    ("fields", "fields"),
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
    ("milestones", "milestones"),
    ("archived", "archived"),
    ("revision", "revision"),
];

pub(super) const PAGE_FIELDS: &[(&str, &str)] = &[
    ("title", "title"),
    ("body", "body"),
    ("sources", "sources_json"),
    ("notChecked", "not_checked_json"),
    ("calendarEventId", "calendar_event_id"),
    ("origin", "origin"),
    ("sourceDetail", "source_detail"),
    ("revision", "expected_revision"),
];

const AUTOMATION_FIELDS: &[(&str, &str)] = &[
    ("botId", "bot_id"),
    ("deviceId", "device_id"),
    ("name", "name"),
    ("cronExpr", "cron_expr"),
    ("timezone", "timezone"),
    ("prompt", "instructions"),
    ("scriptText", "script_text"),
    ("scriptTools", "script_tools_json"),
    ("timeLimitSeconds", "time_limit_seconds"),
];

/// One request, below the server's address.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Ask {
    pub method: Method,
    pub path: String,
    pub body: Option<Value>,
}

pub(super) fn get(path: String) -> Ask {
    Ask {
        method: Method::GET,
        path,
        body: None,
    }
}

pub(super) fn send(method: Method, path: String, body: Value) -> Ask {
    Ask {
        method,
        path,
        body: Some(body),
    }
}

/// The fields an agent gave, under the names the server has for them. What it left out stays as it is.
pub(super) fn given(args: &Value, fields: &[(&str, &str)]) -> Value {
    let given = fields.iter().filter_map(|(field, name)| {
        let value = args.get(field).filter(|value| !value.is_null())?;
        Some(((*name).to_owned(), value.clone()))
    });
    Value::Object(given.collect::<Map<_, _>>())
}

/// A team's columns and fields as `teams_setup_get` shows them. The server takes a place from the order they come in,
/// and an ID only for one that is there.
fn board_setup(args: &Value) -> Value {
    let mut setup = given(args, &[("columns", "columns"), ("fields", "fields")]);
    for list in setup
        .as_object_mut()
        .into_iter()
        .flat_map(|setup| setup.values_mut())
    {
        let Some(list) = list.as_array_mut() else {
            continue;
        };
        if list.iter().all(|item| item["position"].is_i64()) {
            list.sort_by_key(|item| item["position"].as_i64());
        }
        for item in list.iter_mut().filter_map(Value::as_object_mut) {
            item.remove("position");
            item.retain(|field, value| {
                field != "id" || value.as_str().is_some_and(|id| !id.is_empty())
            });
        }
    }
    setup
}

/// Words as a chat message holds them.
fn words(args: &Value) -> Value {
    json!({ "content": [{ "type": "text", "text": str_field(args, "text") }] })
}

fn message(args: &Value) -> Value {
    let mut body = words(args);
    for (field, name) in [
        ("replyToMessageId", "reply_to_message_id"),
        ("threadRootId", "thread_root_id"),
    ] {
        let id = str_field(args, field);
        if !id.is_empty() {
            body[name] = json!(id);
        }
    }
    body
}

/// A Space's chat, or one of its channels.
pub(super) fn chat_path(args: &Value) -> String {
    let space = enc(str_field(args, "spaceId"));
    match str_field(args, "channelId") {
        "" => format!("/spaces/{space}"),
        channel if channel.eq_ignore_ascii_case("general") => format!("/spaces/{space}"),
        channel => format!("/spaces/{space}/conversations/{}", enc(channel)),
    }
}

/// `?a=1&b=2`, from the fields an agent gave.
fn asked(args: &Value, fields: &[(&str, &'static str)]) -> String {
    let given: Vec<(&str, String)> = fields
        .iter()
        .map(|(field, name)| {
            let value = match &args[*field] {
                Value::String(text) => text.trim().to_owned(),
                Value::Number(number) => number.to_string(),
                _ => String::new(),
            };
            (*name, value)
        })
        .collect();
    let pairs: Vec<(&str, &str)> = given
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    qs(&pairs)
}

/// Whether a request would change something and says nothing that has to change.
pub(super) fn changes_nothing(ask: &Ask) -> bool {
    ask.method == Method::PATCH
        && ask
            .body
            .as_ref()
            .and_then(Value::as_object)
            .is_some_and(|body| {
                body.keys()
                    .all(|name| matches!(name.as_str(), "revision" | "expected_revision"))
            })
}

/// The request behind a tool, or none for one that has its own code.
pub(super) fn ask(action: HostAction, args: &Value) -> Option<Ask> {
    let id = |field: &str| enc(str_field(args, field));
    let space = || format!("/spaces/{}", id("spaceId"));
    let empty = || json!({});
    let post = |path: String, body: Value| send(Method::POST, path, body);
    Some(match action {
        HostAction::PagesList => get(format!(
            "/me/pages{}",
            asked(args, &[("botId", "bot_id"), ("limit", "limit")])
        )),
        HostAction::PagesGet => get(format!("/me/pages/{}", id("pageId"))),
        HostAction::PagesUpdate => send(
            Method::PATCH,
            format!("/me/pages/{}", id("pageId")),
            given(args, PAGE_FIELDS),
        ),
        HostAction::PagesTrash => post(format!("/me/pages/{}/trash", id("pageId")), empty()),
        HostAction::PagesRestore => post(format!("/me/pages/{}/restore", id("pageId")), empty()),

        HostAction::CalendarRead => {
            let query = asked(args, &[("from", "from"), ("to", "to")]);
            get(format!("/me/calendar/range{query}"))
        }
        HostAction::CalendarAvailability => {
            let query = asked(
                args,
                &[
                    ("from", "from"),
                    ("to", "to"),
                    ("minMinutes", "min_minutes"),
                ],
            );
            get(format!("/me/calendar/availability{query}"))
        }
        HostAction::CalendarChange => post(
            "/me/calendar/changes".into(),
            given(args, &[("note", "note"), ("items", "items")]),
        ),

        HostAction::SpacesList => get("/spaces".into()),
        HostAction::SpacesInfo => get(space()),
        HostAction::SpacesChannelsList => get(format!("{}/conversations", space())),
        HostAction::SpacesMessagesRead => {
            let query = asked(args, &[("before", "before"), ("limit", "limit")]);
            get(format!("{}/messages{query}", chat_path(args)))
        }
        HostAction::SpacesThreadRead => {
            let query = asked(args, &[("before", "before"), ("limit", "limit")]);
            get(format!(
                "{}/messages/{}/replies{query}",
                space(),
                id("threadRootId")
            ))
        }
        HostAction::SpacesMembersList => get(format!("{}/members", space())),
        HostAction::SpacesRolesList => get(format!("{}/roles", space())),
        HostAction::SpacesMessageSend => {
            post(format!("{}/messages", chat_path(args)), message(args))
        }

        HostAction::LibraryList => {
            let query = asked(args, &[("cursor", "cursor"), ("limit", "limit")]);
            get(format!("{}/artifacts{query}", space()))
        }
        HostAction::LibraryGet => get(format!("{}/artifacts/{}", space(), id("artifactId"))),

        HostAction::AutomationsList => get(format!(
            "/me/automations{}",
            asked(args, &[("botId", "bot_id")])
        )),
        HostAction::AutomationsGet => get(format!("/me/automations/{}", id("automationId"))),
        HostAction::AutomationsSetEnabled => post(
            format!("/me/automations/{}/enabled", id("automationId")),
            given(args, &[("enabled", "enabled")]),
        ),
        HostAction::AutomationsHistory => get(format!(
            "/me/automations/{}/runs{}",
            id("automationId"),
            asked(args, &[("limit", "limit")])
        )),
        HostAction::AutomationsSave => {
            let body = given(args, AUTOMATION_FIELDS);
            match str_field(args, "automationId") {
                "" => post("/me/automations".into(), body),
                id => send(Method::PATCH, format!("/me/automations/{}", enc(id)), body),
            }
        }

        HostAction::BotsList => get("/me/bots".into()),
        HostAction::BotsGet => get(format!("/me/bots/{}", id("botId"))),
        HostAction::BotsJobHistory => {
            let jobs = format!("/me/bots/{}/jobs", id("botId"));
            match str_field(args, "jobId") {
                "" => get(format!("{jobs}{}", asked(args, &[("limit", "limit")]))),
                job => get(format!("{jobs}/{}", enc(job))),
            }
        }

        HostAction::WorkspacesList => get("/me/work-sync".into()),
        HostAction::ComputersList => get("/me/devices".into()),
        HostAction::ChatsRead => get(format!(
            "/me/agent-sessions/{}/turns{}",
            id("sessionId"),
            asked(args, &[("before", "before")])
        )),

        HostAction::Team(action) => return team(action, args),
        HostAction::ExtraServer(action) => return extra(action, args),
        _ => return None,
    })
}

fn team(action: Team, args: &Value) -> Option<Ask> {
    let id = |field: &str| enc(str_field(args, field));
    let space = format!("/spaces/{}", id("spaceId"));
    let team = || format!("{space}/teams/{}", id("teamId"));
    let task = || format!("{space}/tasks/{}", id("taskId"));
    let project = || format!("{space}/projects/{}", id("projectId"));
    let post = |path: String, body: Value| send(Method::POST, path, body);
    Some(match action {
        Team::List => get(format!("{space}/teams")),
        Team::Create => post(
            format!("{space}/teams"),
            given(
                args,
                &[
                    ("name", "name"),
                    ("key", "key"),
                    ("description", "description"),
                ],
            ),
        ),
        Team::Update => send(
            Method::PATCH,
            team(),
            given(args, &[("name", "name"), ("archived", "archived")]),
        ),
        Team::SetupUpdate => send(
            Method::PATCH,
            format!("{}/setup", team()),
            board_setup(args),
        ),
        Team::TaskGet => get(task()),
        Team::TaskCreate => post(format!("{space}/tasks"), given(args, TASK_FIELDS)),
        Team::TaskUpdate => send(Method::PATCH, task(), given(args, TASK_FIELDS)),
        // To another team is one thing. Within its own team it is a change of column or place like any other.
        Team::TaskMove if !str_field(args, "teamId").is_empty() => post(
            format!("{}/move", task()),
            given(args, &[("teamId", "team_id"), ("status", "status")]),
        ),
        Team::TaskMove => send(
            Method::PATCH,
            task(),
            given(
                args,
                &[
                    ("columnId", "column_id"),
                    ("status", "status"),
                    ("afterTaskId", "after"),
                ],
            ),
        ),
        Team::TaskDuplicate => post(
            format!("{}/duplicate", task()),
            given(args, &[("title", "title")]),
        ),
        Team::TaskCommentAdd => post(
            format!("{}/comments", task()),
            given(args, &[("body", "body")]),
        ),
        Team::CommentEdit => send(
            Method::PATCH,
            format!("{space}/task-comments/{}", id("commentId")),
            given(args, &[("body", "body")]),
        ),
        Team::TaskLinkAdd => post(
            format!("{}/links", task()),
            given(args, &[("url", "url"), ("title", "title")]),
        ),
        Team::TaskRelationAdd => post(
            format!("{}/relations", task()),
            given(args, &[("relatedTaskId", "task_id"), ("kind", "kind")]),
        ),
        Team::LabelManage => {
            let body = given(args, &[("name", "name"), ("tone", "tone")]);
            if str_field(args, "op") == "update" {
                send(
                    Method::PATCH,
                    format!("{space}/task-labels/{}", id("labelId")),
                    body,
                )
            } else {
                post(format!("{space}/task-labels"), body)
            }
        }
        Team::ProjectList => get(format!("{space}/projects")),
        Team::ProjectGet => get(project()),
        Team::ProjectCreate => post(format!("{space}/projects"), given(args, PROJECT_FIELDS)),
        Team::ProjectUpdate => send(Method::PATCH, project(), given(args, PROJECT_FIELDS)),
        Team::ProjectUpdateAdd => post(
            format!("{}/updates", project()),
            given(args, &[("health", "health"), ("body", "body")]),
        ),
        Team::Get | Team::SetupGet | Team::TaskList | Team::TaskSearch | Team::TaskAttach => {
            return None
        }
    })
}

fn extra(action: Extra, args: &Value) -> Option<Ask> {
    let id = |field: &str| enc(str_field(args, field));
    let space = || format!("/spaces/{}", id("spaceId"));
    let file = || format!("{}/artifacts/{}", space(), id("artifactId"));
    let message_path = || format!("{}/messages/{}", chat_path(args), id("messageId"));
    let post = |path: String, body: Value| send(Method::POST, path, body);
    Some(match action {
        Extra::SpacesChannelCreate => post(
            format!("{}/conversations", space()),
            given(
                args,
                &[
                    ("title", "title"),
                    ("kind", "kind"),
                    ("categoryId", "category_id"),
                ],
            ),
        ),
        Extra::SpacesChannelUpdate => send(
            Method::PATCH,
            format!("{}/conversations/{}", space(), id("channelId")),
            given(args, &[("title", "title")]),
        ),
        Extra::SpacesCategoryCreate => post(
            format!("{}/categories", space()),
            given(args, &[("name", "name")]),
        ),
        Extra::SpacesCategoryUpdate => send(
            Method::PATCH,
            format!("{}/categories/{}", space(), id("categoryId")),
            given(args, &[("name", "name"), ("afterId", "after_id")]),
        ),
        Extra::SpacesMessageEdit => send(Method::PUT, message_path(), words(args)),
        Extra::SpacesInviteCreate => post(
            format!("{}/invitations", space()),
            given(args, &[("email", "email"), ("username", "username")]),
        ),
        Extra::SpacesReact => send(
            Method::PUT,
            format!("{}/reactions/{}", message_path(), id("emoji")),
            json!({}),
        ),
        Extra::SpacesPin => {
            let method = if args["pinned"] == false {
                Method::DELETE
            } else {
                Method::PUT
            };
            Ask {
                method,
                path: format!("{}/pin", message_path()),
                body: None,
            }
        }
        Extra::LibraryRename => send(Method::PATCH, file(), given(args, &[("name", "name")])),
        Extra::LibraryVersionsList => get(format!("{}/versions", file())),
        Extra::LibraryVersionRestore => post(
            format!("{}/versions/{}/restore", file(), args["version"]),
            json!({}),
        ),
        Extra::CalendarUndo => post(
            format!("/me/calendar/changes/{}/undo", id("changeId")),
            json!({}),
        ),
        Extra::PagesAddToLibrary => post(
            format!("/me/pages/{}/add-to-library", id("pageId")),
            given(args, &[("spaceId", "space_id"), ("name", "name")]),
        ),
        Extra::AutomationsTrash => post(
            format!("/me/automations/{}/trash", id("automationId")),
            json!({}),
        ),
        Extra::AutomationsRestore => post(
            format!("/me/automations/{}/restore", id("automationId")),
            json!({}),
        ),
        Extra::AutomationsRunNow => post(
            format!("/me/automations/{}/run-now", id("automationId")),
            json!({}),
        ),
        Extra::SpacesMarkRead
        | Extra::LibrarySave
        | Extra::NotebookCreate
        | Extra::NotebookRead
        | Extra::NotebookWrite
        | Extra::NotebookMove => return None,
    })
}

/// What an agent is told about taking back what it did.
pub(super) fn undo_hint(action: HostAction, has: impl Fn(&str) -> bool) -> Option<&'static str> {
    let with = |tool: &str, words: &'static str| has(tool).then_some(words);
    match action {
        HostAction::PagesTrash => with("pages.restore", "pages_restore with this pageId brings it back."),
        HostAction::PagesRestore => with("pages.trash", "pages_trash with this pageId puts it back in Trash."),
        HostAction::Team(Team::CommentEdit) => {
            Some("teams_comment_edit again changes this comment back.")
        }
        HostAction::ExtraServer(Extra::SpacesCategoryCreate) => {
            Some("Cannot be undone: only a person deletes a channel category. spaces_category_update renames or moves it.")
        }
        HostAction::ExtraServer(Extra::SpacesCategoryUpdate) => {
            Some("spaces_category_update again renames or moves this category back.")
        }
        HostAction::ExtraServer(Extra::AutomationsTrash) => with(
            "automations.restore",
            "automations_restore with this automationId brings it back.",
        ),
        HostAction::ExtraServer(Extra::AutomationsRestore) => with(
            "automations.trash",
            "automations_trash with this automationId puts it back in Trash.",
        ),
        _ => None,
    }
}

#[cfg(test)]
#[path = "mcp_requests_tests.rs"]
mod tests;
