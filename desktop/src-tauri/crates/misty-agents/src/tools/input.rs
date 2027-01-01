//! What each tool takes: the schema an agent is told, and the check of what it sends. Nothing it sends is dropped
//! without a word, because a tool that leaves something out does the wrong thing and says that it went well.

use serde_json::{json, Map, Value};

use crate::tools::catalog::{valid_desktop_pages, ActionSpec};
use crate::tools::setting_keys::{writable_setting_allowlist, SETTING_VALUES};
use crate::tools::ActionId;

const TASK_STATUS: [&str; 7] = [
    "triage",
    "backlog",
    "todo",
    "in_progress",
    "in_review",
    "done",
    "canceled",
];
const PROJECT_STATUS: [&str; 5] = ["backlog", "planned", "in_progress", "completed", "canceled"];
const PRIORITY: [&str; 5] = ["none", "low", "medium", "high", "urgent"];
const WEEKDAYS: &str = "0 is Sunday and 6 is Saturday";

fn one_of(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

/// The type of a field that means the same in every tool.
pub fn field_json_schema(field: &str) -> Value {
    match field {
        "scriptTools" => json!({
            "type": "array", "items": { "type": "string" },
            "description": "The actions the script uses, such as teams.task_list. The owner approves it with these",
        }),
        "argv" | "notChecked" | "networkHosts" | "spaceIds" | "teamIds" | "kinds" | "subjects"
        | "paths" | "tags" | "deps" | "options" | "types" | "attachmentIds" | "labelIds"
        | "roleIds" | "permissions" | "mentions" | "allowedDomains" => {
            json!({ "type": "array", "items": { "type": "string" } })
        }
        "tasks" => json!({
            "type": "array",
            "minItems": 1,
            "maxItems": 6,
            "items": {
                "type": "object",
                "properties": {
                    "agent": { "type": "string", "description": "The agent's ID from agents.list" },
                    "title": { "type": "string", "description": "A few words the owner sees while it works" },
                    "task": { "type": "string", "description": "Complete instructions" },
                    "projectId": { "type": "string", "description": "The project it works in, from projects.list. Left out, it is the project of this job" },
                    "targetFolder": { "type": "string", "description": "Optional absolute folder path for the child agent (asks owner confirmation if outside the current folder)" },
                    "targetHostId": { "type": "string", "description": "Optional confirmed online computer ID from computers.list to run the child agent on" },
                    "folder": { "type": "string", "description": "Alias for targetFolder" },
                    "hostId": { "type": "string", "description": "Alias for targetHostId" },
                },
                "required": ["agent", "title", "task"],
                "additionalProperties": false,
            },
        }),
        "items" | "ops" | "sources" | "columns" | "fields" | "milestones" => {
            json!({ "type": "array", "items": { "type": "object" } })
        }
        "expectedVersion" | "version" | "revision" | "limit" | "minMinutes" | "timeoutSecs"
        | "timeoutSeconds" | "timeoutMs" | "deltaY" | "page" | "slide" | "slideIndex"
        | "number" | "line" | "seq" | "timeLimitSeconds" | "tone" | "baseVersion" | "estimate"
        | "offset" | "length" | "startLine" | "lineCount" | "maxBytes" | "port" | "inMinutes"
        | "x" | "y" | "x1" | "y1" | "width" | "height" | "x2" | "y2" | "durationMs"
        | "remotePort" | "localPort" => {
            json!({ "type": "integer" })
        }
        "includeTeammates" | "includeTrash" | "includeSuggestions" | "includeArchived"
        | "archived" | "pinned" | "force" | "matchCase" | "newTab" | "enabled" | "replaceAll"
        | "all" | "hidden" | "gitignore" | "literal" | "caseInsensitive" | "ready" | "brief"
        | "keepOpen" | "followUp" | "unread" | "peek" | "wait" | "draft" | "open"
        | "mirrorToWorkspace" | "resolved" | "waitForReply" | "background" | "again"
        | "askOwner" | "show" | "fresh" | "enter" | "mobile" | "offline" | "reset" => {
            json!({ "type": "boolean" })
        }
        "value" | "payload" => json!({ "type": "object" }),
        "headers" => json!({ "type": "object", "additionalProperties": { "type": "string" } }),
        _ => json!({ "type": "string" }),
    }
}

/// Where the ID in a field comes from, and how a date or a time is written.
fn about(domain: &str, field: &str) -> Option<&'static str> {
    Some(match (domain, field) {
        ("agents", "taskId") => "From agents_start",
        ("wake", "wakeId") => "From wake_list, or the answer that set it",
        ("wake", "sessionId") => "From chats_list or build_list_threads",
        ("swarm", "partId") => "The id of a part, from swarm_read. \"coordinator\" is the coordinator",
        ("swarm", "questionId") => "From swarm_read",
        ("swarm", "work") => "New instructions for the part, together with again",
        ("agents", "to") => "A taskId from agents_start",
        ("calendar", "from" | "to") => "A time such as 2026-03-09T00:00:00Z",
        ("teams", "projectId") => "From teams_project_list",
        ("teams", "taskId" | "parentTaskId" | "relatedTaskId") => {
            "A task's id, not its key such as ENG-12"
        }
        ("build", "folderId") => "From build_list_folders",
        ("build", "threadId") => "From build_list_threads",
        ("build", "path") => "Absolute path to an already-linked local folder (from projects_list)",
        ("build", "engine") => "Optional agent engine ID (e.g. claude, codex, gemini)",
        ("projects" | "command" | "forge" | "worktree", "projectId") => "From projects_list",
        ("docs" | "sheets" | "slides", "copyName") => {
            "Only for a file that can't be changed as it is, such as .csv, .odt or .doc: what to call the changed copy, ending in .xlsx, .docx or .pptx"
        }
        (_, "spaceId") => "From spaces_list",
        (_, "spaceIds") => "From spaces_list",
        (_, "userId") => "From spaces_members_list",
        (_, "roleId" | "roleIds") => "From spaces_roles_list",
        ("spaces", "inviteId") => "From the answer of spaces_invite_create",
        (_, "channelId") => "From spaces_channels_list, or \"general\"",
        (_, "categoryId") => "From spaces_channels_list",
        (_, "messageId" | "threadRootId" | "replyToMessageId") => "The id of a message",
        (_, "teamId" | "teamIds") => "From teams_list",
        (_, "columnId" | "cycleId" | "labelId" | "labelIds") => "From teams_setup_get",
        (_, "milestoneId") => "From teams_project_get",
        (_, "assigneeUserId" | "leadUserId") => "From spaces_members_list",
        (_, "startOn" | "dueOn" | "targetOn") => "A day such as 2026-03-09. \"\" takes it away",
        (_, "artifactId") => "From library_list",
        (_, "notebookId") => "The artifactId of a notebook",
        (_, "baseVersion") => {
            "The version you read. The change is refused when there is a newer one. Left out, it is made on the newest"
        }
        (_, "revision") => "The revision you read. The change is refused when there is a newer one",
        (_, "botId" | "toBotId") => "From bots_list",
        (_, "automationId") => "From automations_list",
        (_, "deviceId") => "From computers_list",
        (_, "pageId") => "From pages_list",
        (_, "changeId") => "From the answer of calendar_change",
        (_, "sessionId") => "From chats_list",
        (_, "tabId") => "From browser_open",
        ("browser", "selector") => "A ref from browser_snapshot, such as e12, or a CSS selector",
        ("browser", "label") => "What the control says, when there is no ref for it",
        ("browser", "text") => "What the field holds afterwards, or the option to choose in a list",
        (_, "cursor") => "`next` or `next_cursor` of the answer before, for what comes after it",
        (_, "contentBase64") => "For a file that isn't text",
        (_, "cronExpr") => "Minute, hour, day, month and weekday, such as 0 9 * * 1-5",
        (_, "timezone") => "Such as Europe/Paris. Left out, it is the owner's",
        (_, "requestId") => "Any ID you make up. A repeat with the same one isn't done twice",
        (_, "sources") => "What it is based on",
        (_, "notChecked") => "What you couldn't check",
        _ => return None,
    })
}

fn calendar_items() -> Value {
    json!({
        "type": "array",
        "minItems": 1,
        "description": "Every change is made, or none is",
        "items": {
            "type": "object",
            "properties": {
                "op": one_of(&["create", "update", "trash", "restore"]),
                "id": text("Of the event, for anything but create"),
                "kind": one_of(&["event", "due_item", "work_session"]),
                "title": { "type": "string" },
                "start_at": text("A time such as 2026-03-09T14:00:00Z"),
                "end_at": { "type": "string" },
                "due_at": text("When a due_item has to be done"),
                "all_day": { "type": "boolean" },
                "recurrence": {
                    "type": "object",
                    "properties": {
                        "freq": one_of(&["daily", "weekly", "monthly", "yearly"]),
                        "interval": { "type": "integer" },
                        "by_weekday": { "type": "array", "items": number(WEEKDAYS) },
                        "until": { "type": "string" },
                    },
                    "required": ["freq"],
                    "additionalProperties": true,
                },
                "link": { "type": "string" },
                "location": text("Where it is"),
                "reminder_minutes": {
                    "type": "integer",
                    "description": "How long before the start to remind the owner. 0 is never. Left out, it is as their settings say",
                },
                "source_site": { "type": "string" },
                "source_id": { "type": "string" },
                "linked_due_id": text("The due_item a work_session is for"),
                "linked_task_id": { "type": "string" },
                "attached_page_id": { "type": "string" },
                "estimated_minutes": { "type": "integer" },
                "done": { "type": "boolean" },
                "note": { "type": "string" },
                "moved_note": { "type": "string" },
                "unscheduled_reason": { "type": "string" },
                "revision": number("The one you read. The change is refused when there is a newer one"),
            },
            "required": ["op"],
            "additionalProperties": false,
        },
    })
}

/// The fields that mean something else, or only allow certain values, in one tool.
fn special_field(domain: &str, action: &str, field: &str) -> Option<Value> {
    Some(match (domain, action, field) {
        ("permissions", "read", "page") => one_of(&crate::tools::permits::Page::ALL.map(crate::tools::permits::Page::as_str)),
        ("app", "navigate", "page") => one_of(valid_desktop_pages()),
        ("app", "settings_update", "key") => one_of(writable_setting_allowlist()),
        ("app", "settings_update", "value") => json!({
            "type": ["string", "number", "boolean"],
            "description": SETTING_VALUES,
        }),
        ("theme", "set", "theme") => one_of(&["dark", "light", "system"]),
        ("browser", "type", "key") => json!({
            "type": "string",
            "enum": crate::tools::page_keys::NAMES,
            "description": "Pressed after the text, in the same field. Without a field it goes to what has the focus",
        }),
        ("browser", "open", "place") => one_of(&["chat", "browser", "float"]),
        ("browser", "visual", "fullPage" | "labels") => json!({ "type": "boolean" }),
        ("browser", "wait", "text") => text("Words that have to be on the page"),
        ("browser", "wait", "url") => text("A part of the address, or the whole of it with * for anything"),
        ("browser", "wait", "state") => json!({
            "type": "string",
            "enum": ["loaded", "quiet", "gone"],
            "description": "quiet waits until nothing changes anymore. gone waits until the element or the words are gone",
        }),
        ("browser", "open", "mode") => one_of(&["my_sites", "open_web"]),
        ("notebook", "create", "kind") => one_of(&["page", "notebook"]),
        ("notebook", "write", "mode") => one_of(&["append", "replace"]),
        ("notebook", "write", "find") => {
            text("Replace this passage of the Markdown you read. Left out, `mode` says what to do")
        }
        ("notebook", "move", "notebookId") => text("The artifactId of a notebook. Left out, it leaves its notebook"),
        ("canvas", "draw", "elements") => json!({
            "type": "array",
            "description": "Canvas elements to add or update (rectangle, ellipse, diamond, text, arrow, line, frame)",
            "items": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "type": { "type": "string", "enum": ["rectangle", "ellipse", "diamond", "text", "arrow", "line", "frame"] },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "width": { "type": "number" },
                    "height": { "type": "number" },
                    "text": { "type": "string" },
                    "name": { "type": "string" },
                    "strokeColor": { "type": "string" },
                    "backgroundColor": { "type": "string" }
                },
                "required": ["type"]
            }
        }),
        ("canvas", "draw", "flows") => json!({
            "type": "array",
            "description": "Optional play-through flows referencing element IDs",
            "items": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "steps": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "elementId": { "type": "string" },
                                "label": { "type": "string" },
                                "note": { "type": "string" }
                            },
                            "required": ["elementId", "label"]
                        }
                    }
                },
                "required": ["name", "steps"]
            }
        }),
        ("canvas", "draw", "replace") => json!({
            "type": "boolean",
            "description": "When true, replaces existing canvas elements instead of appending",
        }),
        ("spaces", "channel_create", "kind") => one_of(&["text", "voice"]),
        ("spaces", "messages_read" | "thread_read", "before") => {
            number("The seq of the oldest message you have, for older ones")
        }
        ("spaces", "mark_read", "seq") => number("The seq of a message. Left out, all of it is read"),
        ("spaces", "category_update", "afterId") => text("The category it comes after. \"\" puts it first"),
        ("spaces", "member_ban", "op") => one_of(&["ban", "unban"]),
        ("spaces", "member_timeout", "timeoutSeconds") => number("0 ends it"),
        ("spaces", "role_save", "permissions") => json!({
            "type": "array", "items": { "type": "string" },
            "description": "Every right the role gives afterwards, in the words spaces_roles_list uses",
        }),
        ("chats", "read", "before") => text("The id of the oldest turn you have, for older ones"),
        ("teams", "task_list", "status") => {
            let mut values = vec!["open", "closed"];
            values.extend(TASK_STATUS);
            json!({
                "type": "string",
                "enum": values,
                "description": "Left out, every open task. Done and canceled ones come only when asked for",
            })
        }
        ("teams", "task_create" | "task_update" | "task_move", "status") => one_of(&TASK_STATUS),
        ("teams", "project_create" | "project_update", "status") => one_of(&PROJECT_STATUS),
        ("teams", _, "priority") => one_of(&PRIORITY),
        ("teams", "task_relation_add", "kind") => {
            one_of(&["blocks", "blocked_by", "related", "duplicate", "duplicated_by"])
        }
        ("teams", "project_update_add", "health") => one_of(&["on_track", "at_risk", "off_track"]),
        ("teams", "label_manage", "op") => one_of(&["create", "update"]),
        ("teams", "label_manage", "tone") => json!({
            "type": "integer", "minimum": 0, "maximum": 7, "description": "Its color",
        }),
        ("teams", "task_move", "teamId") => text("Another team, from teams_list"),
        ("teams", "task_move", "afterTaskId") => {
            text("The task it comes right after in its column. \"\" puts it first")
        }
        ("teams", "task_create" | "task_update", "fields") => json!({
            "type": "object",
            "additionalProperties": { "type": "string" },
            "description": "The team's own fields: the field's id from teams_setup_get, and its value",
        }),
        ("teams", "setup_update", "columns") => json!({
            "type": "array",
            "description": "Every column the team has afterwards",
            "items": {
                "type": "object",
                "properties": {
                    "id": text("Of a column that is there. Left out, it is a new one"),
                    "name": { "type": "string" },
                    "kind": one_of(&["todo", "in_progress", "in_review", "done"]),
                    "position": { "type": "integer" },
                },
                "required": ["name", "kind"],
                "additionalProperties": false,
            },
        }),
        ("teams", "setup_update", "fields") => json!({
            "type": "array",
            "description": "Every field of its own the team has afterwards",
            "items": {
                "type": "object",
                "properties": {
                    "id": text("Of a field that is there. Left out, it is a new one"),
                    "name": { "type": "string" },
                    "kind": one_of(&["text", "number", "date", "select", "multiselect", "checkbox"]),
                    "options": { "type": "array", "items": { "type": "string" } },
                    "hidden_options": { "type": "array", "items": { "type": "string" } },
                    "required": { "type": "boolean" },
                    "default_value": { "type": "string" },
                    "position": { "type": "integer" },
                },
                "required": ["name", "kind"],
                "additionalProperties": false,
            },
        }),
        ("teams", _, "milestones") => json!({
            "type": "array",
            "description": "Every milestone the project has afterwards",
            "items": {
                "type": "object",
                "properties": {
                    "id": text("Of a milestone that is there. Left out, it is a new one"),
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "target_on": text("A day such as 2026-03-09"),
                },
                "required": ["name"],
                "additionalProperties": false,
            },
        }),
        ("calendar", "change", "items") => calendar_items(),
        ("proof", "run", "checkKind") => one_of(&["test", "typecheck", "lint", "build", "other"]),
        ("proof" | "wake", _, "argv") => json!({
            "type": "array", "minItems": 1, "items": { "type": "string" },
            "description": "The program and its arguments, one by one. For a pipe, use [\"sh\", \"-c\", \"…\"]",
        }),
        ("proof" | "wake", _, "cwd") => text("A folder inside this chat's folder. Left out, the folder itself"),
        ("proof", "add", "path") => text("A picture or a video inside this chat's folder"),
        ("proof", "checklist", "items") => json!({
            "type": "array",
            "minItems": 1,
            "maxItems": 30,
            "items": {
                "type": "object",
                "properties": {
                    "id": text("Of an item that is there. Left out, it is a new one"),
                    "label": text("What has to be true when the work is done. A new item needs it"),
                    "done": { "type": "boolean" },
                    "proofIds": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "The proofs that show it, from proof_run and proof_add. Done needs one that passed",
                    },
                    "skip": text("Why you can't do it"),
                },
                "additionalProperties": false,
            },
        }),
        ("wake", "at", "at") => text("A time such as 2026-03-09T14:00:00Z"),
        ("wake", "at", "inMinutes") => json!({ "type": "integer", "minimum": 1, "maximum": 43_200 }),
        ("wake", _, "note") => text("What to do in that turn, written for yourself"),
        ("swarm", "plan", "parts") => json!({
            "type": "array",
            "minItems": 1,
            "maxItems": 24,
            "items": {
                "type": "object",
                "properties": {
                    "id": text("A short name such as api or phone-ui. One that is there is changed"),
                    "title": text("A few words the owner sees"),
                    "work": text("Complete instructions for its chat"),
                    "dependsOn": { "type": "array", "items": { "type": "string" }, "description": "The ids of parts that have to be done first" },
                    "files": { "type": "array", "items": { "type": "string" }, "description": "The files and folders only this part changes, such as src/api/" },
                    "agent": text("An agent's ID from agents_list. Left out, the one the owner chose"),
                    "model": { "type": "string" },
                    "drop": { "type": "boolean", "description": "Take a part that hasn't started out of the plan" },
                },
                "required": ["id"],
                "additionalProperties": false,
            },
        }),
        ("swarm", "note", "noteKind") => one_of(&["note", "rule"]),
        ("swarm", "report", "outcome") => one_of(&["done", "blocked"]),
        ("swarm", "integrate", "checks") => json!({
            "type": "array",
            "maxItems": 8,
            "description": "Commands to run on the joined branch, each as a program and its arguments",
            "items": { "type": "array", "minItems": 1, "items": { "type": "string" } },
        }),
        ("bots", "checklist", "items") => json!({
            "type": "array",
            "minItems": 1,
            "maxItems": 20,
            "items": {
                "type": "object",
                "properties": {
                    "id": text("Of an item that is there. Left out, the label says which one"),
                    "label": text("What has to be true at the end. A new item needs it"),
                    "done": { "type": "boolean" },
                    "facts": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "The factIds that prove it, from the answers of the tools you used in this job",
                    },
                    "skip": text("Why you can't do it"),
                },
                "additionalProperties": false,
            },
        }),
        ("pages", "create" | "update", "sources") => json!({
            "type": "array",
            "description": "What it is based on",
            "items": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "url": { "type": "string" },
                    "checked_at": { "type": "string" },
                },
                "required": ["title"],
                "additionalProperties": true,
            },
        }),
        ("pages", "create", "origin") => one_of(&["agent", "website", "teammate"]),
        ("pages", "create", "calendarEventId") => text("The event it is for, from calendar_read"),
        ("docs" | "sheets" | "slides", "edit", "ops") => return crate::tools::office_ops::ops_schema(domain),
        ("docs", "export", "format") => json!({
            "type": "string",
            "enum": ["md", "txt", "html", "docx", "pdf", "odt"],
            "description": "Text formats come back at once. The others need saveName",
        }),
        ("docs", "export", "saveName") => text("Save it in the Library under this name"),
        ("docs", "render", "page") => json!({
            "type": "integer", "minimum": 1, "description": "The first page is 1",
        }),
        ("slides", "read", "slide") => json!({
            "type": "integer", "minimum": 0,
            "description": "Read only this one, when a long deck was cut. The first slide is 0",
        }),
        ("slides", "render", "slideIndex") => json!({
            "type": "integer", "minimum": 0, "description": "The first slide is 0",
        }),
        ("sheets", "read", "sheet") => text("Its name. Left out, the first one"),
        ("sheets", "read", "range") => text("Such as A1:D20"),
        ("library", "version_restore", "version") => json!({
            "type": "integer", "minimum": 1, "description": "From library_versions_list",
        }),
        ("library", "save", "artifactId") => text("The file that gets a new version. Left out, it is a new file"),
        ("library", "save", "name") => text("With its ending, such as report.md. A new file needs it, or `path`"),
        ("library", "save", "content") => {
            text("Text. For a new .docx or .pptx it is Markdown, and for a new .xlsx it is CSV. A page is written with notebook_create")
        }
        ("library", "save", "path") => text("A file on this computer to save, instead of content"),
        ("forge", "issue_list", "state") => one_of(&["open", "closed", "all"]),
        ("forge", "pr_list", "state") => one_of(&["open", "closed", "merged", "all"]),
        ("forge", "pr_review", "event") => one_of(&["approve", "request-changes", "comment"]),
        ("forge", "pr_merge", "method") => one_of(&["squash", "merge", "rebase"]),
        ("build", "create_thread", "mode") => json!({
            "type": "string",
            "enum": ["local", "worktree"],
            "description": "Local main checkout or isolated git worktree (defaults to local)",
        }),
        ("build", "create_thread", "open") => json!({
            "type": "boolean",
            "description": "Open the new thread tab in Build immediately (defaults to true)",
        }),
        ("proposals", "create", "kind") => {
            one_of(&["trigger", "connector", "skill_change", "dashboard_metric"])
        }
        ("proposals", "create", "payload") => json!({
            "type": "object",
            "description": "Structured proposal fields for the chosen kind",
        }),
        ("memory", "remember", "replacesId") => text("The fact this takes the place of, from memory_recall"),
        ("memory", "remember", "title") => text("Keeps it as a How-to under this name, instead of as a fact"),
        ("memory", "open" | "forget", "id") => text("From memory_recall"),
        _ => return None,
    })
}

fn field_schema(spec: &ActionSpec, field: &str) -> Value {
    let special = crate::tools::more::field(spec.id, field)
        .or_else(|| special_field(spec.domain, spec.action, field));
    if let Some(special) = special {
        return special;
    }
    let mut schema = field_json_schema(field);
    if let Some(about) = about(spec.domain, field) {
        schema["description"] = json!(about);
    }
    schema
}

/// Compacts a JSON schema for MCP tool advertisement without weakening `check_input` validation:
/// omits empty `required` lists, drops redundant `additionalProperties: true`, strips non-string
/// enums (which some providers reject), and removes optional `null` `anyOf` branches.
fn compact_schema(schema: &Value, optional: bool) -> Value {
    match schema {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| compact_schema(item, false))
                .collect(),
        ),
        Value::Object(map) => {
            let required: std::collections::HashSet<&str> = map
                .get("required")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let mut out = Map::new();
            for (key, value) in map {
                if key == "additionalProperties" && value == &Value::Bool(true) {
                    continue;
                }
                if key == "required" && value.as_array().is_some_and(Vec::is_empty) {
                    continue;
                }
                if key == "enum"
                    && value
                        .as_array()
                        .is_some_and(|items| items.iter().any(|item| !item.is_string()))
                {
                    continue;
                }
                if key == "properties" {
                    if let Some(props) = value.as_object() {
                        let compacted_props: Map<String, Value> = props
                            .iter()
                            .map(|(name, prop)| {
                                (
                                    name.clone(),
                                    compact_schema(prop, !required.contains(name.as_str())),
                                )
                            })
                            .collect();
                        out.insert(key.clone(), Value::Object(compacted_props));
                        continue;
                    }
                }
                out.insert(key.clone(), compact_schema(value, false));
            }
            if let Some(Value::Array(branches)) = out.remove("anyOf") {
                let mut flat: Vec<Value> = Vec::new();
                for branch in branches {
                    let is_null = branch.as_object().is_some_and(|obj| {
                        obj.len() == 1 && obj.get("type") == Some(&json!("null"))
                    });
                    if optional && is_null {
                        continue;
                    }
                    if !flat.contains(&branch) {
                        flat.push(branch);
                    }
                }
                if flat.len() == 1 {
                    if let Value::Object(only) = flat.remove(0) {
                        for (k, v) in only {
                            out.entry(k).or_insert(v);
                        }
                    }
                } else if !flat.is_empty() {
                    out.insert("anyOf".to_owned(), Value::Array(flat));
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Compact input schema of an action.
/// Server-side `check_input` continues validating against the full `input_schema`.
pub fn advertised_input_schema(spec: &ActionSpec) -> Value {
    compact_schema(&input_schema(spec), false)
}

/// The whole input of an action, as an agent program is told it.
pub fn input_schema(spec: &ActionSpec) -> Value {
    if let ActionId::Computer(action) = spec.id {
        return action.input_schema();
    }
    if spec.domain == "orchestration" {
        if let Some(schema) = crate::tools::orchestration::input_schema(spec.action) {
            return schema;
        }
    }
    let properties: Map<String, Value> = spec
        .allowed_fields
        .iter()
        .map(|field| ((*field).to_owned(), field_schema(spec, field)))
        .collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": spec.required_fields,
        "additionalProperties": false,
    })
}

/// Fields that say something when they are empty: a file with nothing in it, or a passage that is taken out.
fn may_be_empty(spec: &ActionSpec, field: &str) -> bool {
    matches!(field, "content" | "newText" | "markdown")
        || (spec.domain == "pages" && field == "body")
        || (spec.domain == "swarm" && field == "text")
        || (spec.domain == "engines" && field == "text")
        || (spec.domain == "app" && field == "value")
        || spec.domain == "computer"
}

/// Why an action can't take this input, in words an agent can act on.
pub fn check_input(spec: &ActionSpec, input: &Value) -> Result<(), String> {
    let tool = spec.full_name();
    let nothing = Map::new();
    let given = match input {
        Value::Null if spec.required_fields.is_empty() => &nothing,
        Value::Object(given) => given,
        _ => return Err(format!("Expected JSON object arguments for {tool}.")),
    };
    for field in spec.required_fields {
        match given.get(*field) {
            None | Some(Value::Null) => {
                return Err(format!("Missing required field '{field}' for {tool}."));
            }
            Some(Value::String(text)) if text.trim().is_empty() && !may_be_empty(spec, field) => {
                return Err(format!("'{field}' is empty, and {tool} needs it."));
            }
            Some(_) => {}
        }
    }
    let schema = input_schema(spec);
    for (field, value) in given {
        if !spec.allowed_fields.contains(&field.as_str()) {
            return Err(format!("Unknown field '{field}' is not allowed on {tool}."));
        }
        // What is null isn't there.
        if value.is_null() {
            continue;
        }
        let steps = (field == "ops")
            .then(|| crate::tools::office_ops::steps_to_check(spec.domain, value))
            .flatten();
        let value = steps.as_ref().unwrap_or(value);
        if let Err(why) = fits(&schema["properties"][field], value, field) {
            return Err(format!("{why} ({tool})"));
        }
    }
    Ok(())
}

fn type_fits(name: &str, value: &Value) -> bool {
    match name {
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        "null" => value.is_null(),
        _ => true,
    }
}

fn words_for(types: &[&str]) -> String {
    let words: Vec<&str> = types
        .iter()
        .map(|name| match *name {
            "string" => "text",
            "integer" => "a whole number",
            "number" => "a number",
            "boolean" => "true or false",
            "array" => "a list",
            "object" => "an object",
            other => other,
        })
        .collect();
    words.join(" or ")
}

/// Whether a value is what its schema says. `at` is where it stands, such as `items[0].op`.
fn fits(schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    let types: Vec<&str> = match &schema["type"] {
        Value::String(name) => vec![name.as_str()],
        Value::Array(names) => names.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if !types.is_empty() && !types.iter().any(|name| type_fits(name, value)) {
        return Err(format!("'{at}' has to be {}.", words_for(&types)));
    }
    if let Some(allowed) = schema["enum"].as_array() {
        if !allowed.contains(value) {
            let allowed: Vec<String> = allowed
                .iter()
                .map(|value| {
                    value
                        .as_str()
                        .map_or_else(|| value.to_string(), str::to_owned)
                })
                .collect();
            return Err(format!("'{at}' has to be one of: {}.", allowed.join(", ")));
        }
    }
    if let Some(options) = schema["anyOf"].as_array() {
        if !options.iter().any(|option| fits(option, value, at).is_ok()) {
            return Err(format!("'{at}' isn't in a form this takes."));
        }
    }
    if let Some(number) = value.as_f64() {
        let below = schema["minimum"].as_f64().filter(|least| number < *least);
        let above = schema["maximum"].as_f64().filter(|most| number > *most);
        if let Some(least) = below {
            return Err(format!("'{at}' has to be {least} or more."));
        }
        if let Some(most) = above {
            return Err(format!("'{at}' has to be {most} or less."));
        }
    }
    if let Some(items) = value.as_array() {
        let count = items.len() as u64;
        if schema["minItems"]
            .as_u64()
            .is_some_and(|least| count < least)
        {
            return Err(format!("'{at}' has nothing in it."));
        }
        if let Some(most) = schema["maxItems"].as_u64().filter(|most| count > *most) {
            return Err(format!("'{at}' takes {most} at most."));
        }
        if schema["items"].is_object() {
            for (place, item) in items.iter().enumerate() {
                fits(&schema["items"], item, &format!("{at}[{place}]"))?;
            }
        }
    }
    if let Some(parts) = value.as_object() {
        for name in schema["required"].as_array().into_iter().flatten() {
            let name = name.as_str().unwrap_or_default();
            if parts.get(name).is_none_or(Value::is_null) {
                return Err(format!("'{at}' needs '{name}'."));
            }
        }
        for (name, part) in parts {
            let inside = format!("{at}.{name}");
            let known = &schema["properties"][name];
            if known.is_object() {
                if !part.is_null() {
                    fits(known, part, &inside)?;
                }
            } else if schema["additionalProperties"] == false {
                // An agent in the shell sees no form, so it is told what there is.
                let names = schema["properties"].as_object().into_iter().flatten();
                let names: Vec<&str> = names.map(|(name, _)| name.as_str()).collect();
                return Err(format!(
                    "'{at}' has no '{name}'. It takes: {}.",
                    names.join(", ")
                ));
            } else if schema["additionalProperties"].is_object() {
                fits(&schema["additionalProperties"], part, &inside)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
