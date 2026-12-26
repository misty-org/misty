use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};

/// Safety tier for every action in Misty's unified domain router.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionSafety {
    Read,
    Write,
    Admin,
    Destructive,
}

impl From<misty_tools::ActionSafety> for ActionSafety {
    fn from(value: misty_tools::ActionSafety) -> Self {
        match value {
            misty_tools::ActionSafety::Read => Self::Read,
            misty_tools::ActionSafety::Write => Self::Write,
            misty_tools::ActionSafety::Admin => Self::Admin,
            misty_tools::ActionSafety::Destructive => Self::Destructive,
        }
    }
}

const ALL_DOMAINS: &[&str] = &[
    "help",
    "docs",
    "sheets",
    "slides",
    "canvas",
    "whiteboard",
    "spaces",
    "library",
    "teams",
    "agents",
    "memory",
    "calendar",
    "pages",
    "bots",
    "automations",
    "app",
    "files",
    "worktree",
    "preview",
    "device",
    "theme",
    "forge",
    "orchestration",
    "command",
    "workspaces",
    "chats",
    "computers",
    "events",
];

const MAX_UPLOAD_BYTES: u64 = 50 * 1024 * 1024;

pub fn is_domain_tool(name: &str) -> bool {
    ALL_DOMAINS.contains(&name)
}

pub fn internal_name(name: &str) -> String {
    format!("app.misty.{name}")
}

/// The window trims action names before lookup. Use the same action for routing,
/// per-skill checks and approval decisions, including a Unicode BOM.
pub(crate) fn action_of(input: &Value) -> &str {
    input["action"]
        .as_str()
        .unwrap_or("")
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// Returns true if `(domain, action)` is defined in `misty-tools` or in Misty's
/// explicit live-editor / local-orchestration / native-host action table.
pub fn is_known_action(domain: &str, action: &str) -> bool {
    if domain == "help" {
        return true;
    }
    if domain == "orchestration" {
        return orchestration_schema(action).is_some();
    }
    if misty_tools::lookup(domain, action).is_some() {
        return true;
    }
    FALLBACK_DOMAINS
        .iter()
        .find(|meta| meta.name == domain)
        .is_some_and(|meta| meta.actions.contains(&action))
}

/// Classify any `(domain, action)` pair into its safety tier, delegating to `misty-tools`
/// as the single source of truth whenever an action is cataloged there.
pub fn action_safety(domain: &str, action: &str) -> ActionSafety {
    action_safety_for_input(domain, action, &Value::Null)
}

/// Classify `(domain, action, input)` including input-dependent effective safety
/// (e.g. `op: "delete"`, `export` with `saveName`, `memory` with `is_public: true`).
pub fn action_safety_for_input(domain: &str, action: &str, input: &Value) -> ActionSafety {
    if domain == "help" {
        return ActionSafety::Read;
    }
    if domain == "orchestration" {
        if matches!(action, "reset" | "worker-stop" | "worker-abandon") {
            return ActionSafety::Destructive;
        }
        return if orchestration_schema(action).is_some_and(|schema| schema["read"] == true) {
            ActionSafety::Read
        } else {
            ActionSafety::Write
        };
    }
    if let Some(spec) = misty_tools::lookup(domain, action) {
        return spec.effective_safety(input).into();
    }

    let is_read = matches!(
        (domain, action),
        (
            _,
            "list" | "get" | "read" | "find" | "search" | "info" | "export" | "activity"
        ) | ("docs", "render_page")
            | ("sheets", "column_stats")
            | ("slides", "find_text" | "render_slide")
            | ("canvas", "board_read")
            | (
                "spaces",
                "channels" | "threads_list" | "members" | "invitations_list"
            )
            | ("library", "usage")
            | ("teams", "members_list" | "task_feed" | "labels_list")
            | ("agents", "wait" | "task_status")
            | ("memory", "recall")
            | ("app", "tabs_list")
            | (
                "files",
                "stat" | "glob" | "grep" | "search_content" | "history"
            )
            | ("device", "screenshot")
    );
    if is_read {
        return ActionSafety::Read;
    }

    let is_destructive = matches!(
        (domain, action),
        (_, "delete" | "remove" | "clear")
            | ("agents", "task_stop")
            | ("docs", "comment_delete")
            | (
                "sheets",
                "delete_rows" | "delete_cols" | "sheet_delete" | "table_delete" | "chart_delete"
            )
            | ("slides", "slide_delete" | "shape_delete")
            | ("canvas", "board_remove")
            | (
                "spaces",
                "channel_delete" | "message_delete" | "member_remove" | "invite_revoke"
            )
            | ("library", "version_delete")
            | ("teams", "task_comment_delete" | "task_link_delete")
    );
    if is_destructive {
        return ActionSafety::Destructive;
    }

    let is_admin = matches!(
        (domain, action),
        (
            "spaces",
            "create"
                | "update"
                | "category_manage"
                | "member_roles_set"
                | "role_manage"
                | "join_request_decide"
        ) | ("library", "set_visibility")
            | ("teams", "member_manage")
            | ("agents", "save" | "set_wake")
            | ("app", "status_set")
            | ("worktree", "settle")
            | ("forge", "pr_create" | "pr_review")
    );
    if is_admin {
        return ActionSafety::Admin;
    }

    ActionSafety::Write
}

struct DomainMeta {
    name: &'static str,
    description: &'static str,
    actions: &'static [&'static str],
}

// The action schemas are generated by the same strict parser used by the local tool host.
pub(crate) fn orchestration_schema(action: &str) -> Option<&'static Value> {
    static SCHEMAS: std::sync::OnceLock<Vec<Value>> = std::sync::OnceLock::new();
    SCHEMAS
        .get_or_init(|| {
            serde_json::from_str(include_str!("orchestration.json")).expect("orchestration catalog")
        })
        .iter()
        .find(|row| row["action"] == action)
}

const FALLBACK_DOMAINS: &[DomainMeta] = &[
    DomainMeta {
        name: "docs",
        description: "Live collaborative Docs (.docx/.odt/.rtf) editor.",
        actions: &[
            "list", "create", "read", "find", "edit", "render", "insert", "replace", "suggest",
            "revision_decide", "comment_add", "comment_resolve", "comment_delete", "format",
            "table_insert", "table_edit", "insert_break", "insert_hyperlink", "insert_toc",
            "insert_note", "insert_image", "insert_textbox", "page_setup", "set_header_footer",
            "export", "undo", "redo",
        ],
    },
    DomainMeta {
        name: "sheets",
        description: "Live collaborative Sheets (.xlsx/.ods/.csv) spreadsheet editor.",
        actions: &[
            "list", "create", "read", "edit", "find", "set_cells", "clear_range", "copy_range",
            "replace", "insert_rows", "delete_rows", "insert_cols", "delete_cols", "sheet_add",
            "sheet_rename", "sheet_delete", "sheet_duplicate", "sheet_move", "format", "merge",
            "freeze", "resize", "sort", "filter", "remove_duplicates", "table_create",
            "table_delete", "chart_create", "chart_update", "chart_delete", "conditional_format",
            "data_validation", "named_range", "comment_set", "recalculate", "export", "undo",
            "redo",
        ],
    },
    DomainMeta {
        name: "slides",
        description: "Live collaborative Slides (.pptx) presentation editor.",
        actions: &[
            "list", "create", "read", "edit", "render", "find_text", "slide_add",
            "slide_duplicate", "slide_move", "slide_delete", "slide_layout", "slide_background",
            "apply_theme", "shape_add", "shape_update", "shape_delete", "shape_arrange",
            "text_set", "text_format", "text_replace", "insert_picture", "table_insert",
            "table_edit", "chart_insert", "set_notes", "set_transition", "comment_manage",
            "export", "undo", "redo",
        ],
    },
    DomainMeta {
        name: "canvas",
        description: "Live collaborative Misty Canvas (.canvas) block pages and embedded boards (not a school website).",
        actions: &[
            "list", "create", "read", "edit", "write", "board_read", "board_add", "board_update",
            "board_remove", "undo", "redo",
        ],
    },
    DomainMeta {
        name: "whiteboard",
        description: "Live collaborative Whiteboard (.excalidraw) diagramming editor.",
        actions: &[
            "list", "create", "read", "add", "add_mermaid", "update", "remove", "clear", "undo",
            "redo",
        ],
    },
    DomainMeta {
        name: "spaces",
        description: "Space chat, channels, categories, threads, members, roles, and invitations.",
        actions: &[
            "list", "info", "create", "update", "search", "channels", "channels_list",
            "channel_create", "channel_update", "channel_delete", "category_manage",
            "messages_read", "thread_read", "messages_search", "message_send", "message_edit",
            "message_delete", "react", "pin", "message_react", "message_pin", "mark_read",
            "threads_list", "members", "members_list", "member_roles_set", "member_remove",
            "roles_list", "role_manage", "invitations_list", "invite_create", "invite_revoke",
            "join_request_decide",
        ],
    },
    DomainMeta {
        name: "library",
        description: "Space Library files and artifacts: browse, read, save local outputs, and manage versions.",
        actions: &[
            "list", "get", "read", "save", "rename", "versions_list", "version_restore",
            "version_delete", "set_visibility", "usage",
        ],
    },
    DomainMeta {
        name: "teams",
        description: "Teams with their tasks, comments, labels, relations, links and members, and the projects teams share.",
        actions: &[
            "list", "get", "create", "update", "setup_get", "setup_update", "members_list",
            "member_manage", "task_list", "task_search", "task_get", "task_create", "task_update",
            "task_move", "task_duplicate", "task_feed", "task_comment_add", "task_comment_update",
            "task_comment_delete", "labels_list", "label_manage", "task_link_add",
            "task_link_delete", "task_relation_add", "task_relate", "project_list", "project_get",
            "project_create", "project_update", "project_update_add",
        ],
    },
    DomainMeta {
        name: "agents",
        description: "Delegate tasks to local agents, and check, wait for or stop them.",
        actions: &["delegate", "delegate_task", "task_status", "task_stop", "wait"],
    },
    DomainMeta {
        name: "memory",
        description: "Search past chats and read or update owner memory files (private by default).",
        actions: &[
            "recall", "list", "read", "search", "write", "move", "trash", "restore",
            "request_public", "save", "update",
        ],
    },
    DomainMeta {
        name: "calendar",
        description: "Owner's private calendar events, availability, work sessions, and undoable changes.",
        actions: &["read", "availability", "change", "undo"],
    },
    DomainMeta {
        name: "pages",
        description: "Owner's private Markdown pages attached to Bot reports or calendar sessions.",
        actions: &["list", "get", "create", "update", "trash", "add_to_library"],
    },
    DomainMeta {
        name: "bots",
        description: "List owner's Bots, read reports, ask read-only questions, or delegate jobs.",
        actions: &["list", "get", "ask", "delegate", "job_history"],
    },
    DomainMeta {
        name: "automations",
        description: "Inspect and manage Bot scheduled automations.",
        actions: &["list", "get", "save", "set_enabled", "trash", "run_now", "history"],
    },
    DomainMeta {
        name: "app",
        description: "Control the Misty desktop app UI: open views, manage tabs/panes, safe preferences, and notifications.",
        actions: &[
            "open_artifact", "open_channel", "open_team", "navigate", "tabs_list", "tab_focus",
            "tab_close", "pane_split", "pane_resize", "notify", "ui_state", "settings_get",
            "settings_update", "status_set",
        ],
    },
    DomainMeta {
        name: "files",
        description: "Files on this device: list, search, read, write, move, copy, archive, version history, and OS Trash.",
        actions: &[
            "places", "list", "search", "info", "stat", "read", "glob", "grep", "search_content",
            "reveal", "create_folder", "rename", "move", "copy", "write", "history", "restore",
            "trash", "tag", "zip", "extract",
        ],
    },
    DomainMeta {
        name: "worktree",
        description: "Manage Git worktrees with automatic misty.json setup, copy/symlink, and settle lifecycle hooks.",
        actions: &["list", "status", "create", "settle", "remove"],
    },
    DomainMeta {
        name: "preview",
        description: "See the open Work workspace and show a running dev server in its live preview.",
        actions: &["list", "open"],
    },
    DomainMeta {
        name: "device",
        description: "Discover and control local mobile simulators and emulators (iOS Simulator / Android ADB).",
        actions: &["list", "boot", "open_url", "screenshot"],
    },
    DomainMeta {
        name: "theme",
        description: "Inspect and switch the Misty desktop appearance theme.",
        actions: &["get", "list", "set"],
    },
    DomainMeta {
        name: "forge",
        description: "List, read, create, push feature branches, review, and manage Git forge issues and pull requests.",
        actions: &[
            "issue_list", "issue_get", "issue_create", "issue_comment", "pr_list", "pr_get",
            "branch_push", "pr_create_draft", "pr_create", "pr_review", "pr_merge",
        ],
    },
    DomainMeta {
        name: "orchestration",
        description: "Coordinate local workers in this thread. Use run-create, task-create with deps, dispatch and worker-show. Reuse requestId for recovery. Private inbox messages never post to Team.",
        actions: &[
            "run-create", "run-use", "run-current", "run-list", "run-show", "task-create",
            "task-list", "task-update", "gate-create", "gate-resolve", "gate-list", "dispatch",
            "worker-start", "dispatch-show", "brief", "worker-show", "worker-read", "worker-list",
            "worker-stop", "worker-keep-open", "worker-retain", "worker-release", "worker-abandon",
            "approve", "deny", "request-show", "send", "ask", "reply", "inbox", "check", "reset",
        ],
    },
];

fn build_domain_tool(
    name: &str,
    description: &str,
    actions: &[String],
    planning: bool,
    live: Option<&Value>,
) -> Option<Value> {
    let filtered: Vec<String> = actions
        .iter()
        .filter(|a| {
            !misty_tools::lookup(name, a)
                .is_some_and(|spec| spec.fixed_limit == misty_tools::FixedLimit::Never)
        })
        .filter(|a| !planning || action_safety(name, a) == ActionSafety::Read)
        .cloned()
        .collect();
    if filtered.is_empty() {
        return None;
    }
    let all_read = filtered
        .iter()
        .all(|a| action_safety(name, a) == ActionSafety::Read);
    let any_destructive = filtered
        .iter()
        .any(|a| action_safety(name, a) == ActionSafety::Destructive);
    let mut annotations = json!({ "readOnlyHint": all_read });
    if any_destructive {
        annotations["destructiveHint"] = json!(true);
    }
    let mut properties = json!({
        "action": {
            "type": "string",
            "enum": filtered,
            "description": "The action to perform in this domain."
        }
    });
    if name == "orchestration" {
        for action in &filtered {
            if let Some(fields) = orchestration_schema(action)
                .and_then(|schema| schema["inputSchema"]["properties"].as_object())
            {
                for (key, field) in fields {
                    if key != "action" {
                        if let Some(ty) = field.get("type").and_then(Value::as_str) {
                            properties[key] = json!({ "type": ty });
                            if ty == "array" {
                                properties[key]["items"] = field["items"].clone();
                            }
                        } else if let Some(any_of) = field.get("anyOf") {
                            properties[key] = json!({ "anyOf": any_of });
                        } else if let Some(one_of) = field.get("oneOf") {
                            properties[key] = json!({ "oneOf": one_of });
                        }
                    }
                }
            }
        }
    }
    if !planning {
        if name == "whiteboard" {
            properties["elements"] = json!({"type":"array","minItems":1,"items":{"type":"object"}});
            properties["ids"] = json!({"type":"array","items":{"type":"string"}});
            properties["patch"] = json!({"type":"object"});
        }
        if let Some(fields) = live.and_then(|tool| tool["inputSchema"]["properties"].as_object()) {
            for (key, field) in fields {
                if key != "action" && matches!(field["type"].as_str(), Some("array" | "object")) {
                    properties[key] = field.clone();
                }
            }
        }
        if name == "agents" && filtered.iter().any(|a| a == "delegate") {
            if let Some(schema) = rust_action_schema(name, "delegate") {
                properties["tasks"] = schema["inputSchema"]["properties"]["tasks"].clone();
                properties["browser"] = schema["inputSchema"]["properties"]["browser"].clone();
            }
        }
    }
    Some(json!({
        "name": name,
        "description": format!(
            "{description} Actions: {}. Call help({{ domain: \"{name}\", action }}) for exact parameters.",
            filtered.join(", ")
        ),
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": ["action"],
            "additionalProperties": true
        },
        "annotations": annotations,
    }))
}

#[path = "domain_catalog.rs"]
mod catalog;
pub(crate) use catalog::Catalog;

fn rust_action_schema(domain: &str, action: &str) -> Option<Value> {
    if domain == "orchestration" {
        return orchestration_schema(action).cloned();
    }
    const CATALOG: &str = include_str!("catalog.json");
    let catalog: Vec<Value> = serde_json::from_str(CATALOG).unwrap_or_default();
    let catalog_name = match domain {
        "files" => Some(format!("files.{action}")),
        "agents" if action == "delegate" => Some("agent.delegate".to_string()),
        "agents" if action == "wait" => Some("agent.wait".to_string()),
        _ => None,
    };
    if let Some(target) = catalog_name {
        if let Some(found) = catalog
            .iter()
            .find(|t| t["name"].as_str() == Some(target.as_str()))
        {
            let mut schema = found.clone();
            if target == "agent.delegate" {
                let fields =
                    &mut schema["inputSchema"]["properties"]["tasks"]["items"]["properties"];
                for key in ["engine", "model", "effort"] {
                    fields[key] = json!({"type":"string","minLength":1,"maxLength":200});
                }
            }
            return Some(schema);
        }
    }
    match (domain, action) {
        ("memory", "recall") => Some(super::recall::tool()),
        ("agents", "delegate_task") => Some(json!({
            "description": "Delegate a scoped subtask to a local agent with optional engine, model and effort. A worker must set browser false. Nested tasks require user approval and stop at four levels.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "goal": { "type": "string" },
                    "context": { "type": "string" },
                    "engine": { "type": "string" },
                    "model": { "type": "string" },
                    "effort": { "type": "string" },
                    "browser": { "type": "boolean" }
                },
                "required": ["goal"]
            }
        })),
        ("agents", "task_stop") => Some(json!({
            "description": "Ask the person to stop one live task delegated by this run. Use the taskId from delegation.",
            "inputSchema": {
                "type": "object",
                "properties": {"taskId": {"type": "string", "minLength": 1}},
                "required": ["taskId"],
                "additionalProperties": false
            }
        })),
        ("agents", "task_status") => Some(json!({
            "description": "Check the live status of delegated background agent tasks.",
            "inputSchema": { "type": "object", "properties": { "taskId": { "type": "string" } } }
        })),
        ("worktree", "list") => Some(json!({
            "description": "List Git worktrees for the current repository.",
            "inputSchema": { "type": "object", "properties": {} }
        })),
        ("worktree", "status") => Some(json!({
            "description": "Show git status and branch for a worktree.",
            "inputSchema": { "type": "object", "properties": { "path": { "type": "string" } } }
        })),
        ("worktree", "create") => Some(json!({
            "description": "Create a new Git worktree and run misty.json setup hooks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "branch": { "type": "string" },
                    "path": { "type": "string" },
                    "base": { "type": "string" }
                },
                "required": ["branch"]
            }
        })),
        ("worktree", "settle") => Some(json!({
            "description": "Run misty.json settle hooks on a worktree.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        })),
        ("worktree", "remove") => Some(json!({
            "description": "Remove a clean Git worktree by path (force removal is prohibited for Bots).",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        })),
        ("device", "list") => Some(json!({
            "description": "List available local iOS Simulators and Android emulators.",
            "inputSchema": { "type": "object", "properties": {} }
        })),
        ("device", "boot") => Some(json!({
            "description": "Boot a simulator device by UDID.",
            "inputSchema": {
                "type": "object",
                "properties": { "udid": { "type": "string" } },
                "required": ["udid"]
            }
        })),
        ("device", "open_url") => Some(json!({
            "description": "Open a URL inside a booted simulator device.",
            "inputSchema": {
                "type": "object",
                "properties": { "udid": { "type": "string" }, "url": { "type": "string" } },
                "required": ["url"]
            }
        })),
        ("device", "screenshot") => Some(json!({
            "description": "Capture a PNG screenshot from a booted simulator into the working folder.",
            "inputSchema": {
                "type": "object",
                "properties": { "udid": { "type": "string" }, "path": { "type": "string" } }
            }
        })),
        ("forge", "issue_list") => Some(json!({
            "description": "List issues in the current Git forge repository via gh CLI.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "state": { "type": "string", "enum": ["open", "closed", "all"] },
                    "limit": { "type": "integer" }
                }
            }
        })),
        ("forge", "issue_get") => Some(json!({
            "description": "Read details for a single issue number.",
            "inputSchema": {
                "type": "object",
                "properties": { "number": { "type": "integer" } },
                "required": ["number"]
            }
        })),
        ("forge", "issue_create") => Some(json!({
            "description": "Create a new forge issue.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "body": { "type": "string" },
                    "labels": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["title"]
            }
        })),
        ("forge", "issue_comment") => Some(json!({
            "description": "Post a comment on a forge issue.",
            "inputSchema": {
                "type": "object",
                "properties": { "number": { "type": "integer" }, "body": { "type": "string" } },
                "required": ["number", "body"]
            }
        })),
        ("forge", "pr_list") => Some(json!({
            "description": "List pull requests in the current repository.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "state": { "type": "string", "enum": ["open", "closed", "merged", "all"] },
                    "limit": { "type": "integer" }
                }
            }
        })),
        ("forge", "pr_get") => Some(json!({
            "description": "Read details and checks for a pull request.",
            "inputSchema": {
                "type": "object",
                "properties": { "number": { "type": "integer" } },
                "required": ["number"]
            }
        })),
        ("forge", "branch_push") => Some(json!({
            "description": "Push a non-main working branch to origin (Bots can never push main/master).",
            "inputSchema": {
                "type": "object",
                "properties": { "branch": { "type": "string" } },
                "required": ["branch"]
            }
        })),
        ("forge", "pr_create_draft") => Some(json!({
            "description": "Open a draft pull request from a working branch.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "body": { "type": "string" },
                    "branch": { "type": "string" },
                    "baseBranch": { "type": "string" }
                },
                "required": ["branch", "title"]
            }
        })),
        ("forge", "pr_create") => Some(json!({
            "description": "Create a pull request from the current branch.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "body": { "type": "string" },
                    "base": { "type": "string" },
                    "draft": { "type": "boolean" }
                },
                "required": ["title"]
            }
        })),
        ("forge", "pr_review") => Some(json!({
            "description": "Submit a review (comment, approve, or request-changes) on a pull request.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "number": { "type": "integer" },
                    "event": { "type": "string", "enum": ["comment", "approve", "request-changes"] },
                    "body": { "type": "string" }
                },
                "required": ["number"]
            }
        })),
        ("forge", "pr_merge") => Some(json!({
            "description": "Merge a pull request (prohibited for Bots).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "number": { "type": "integer" },
                    "method": { "type": "string", "enum": ["merge", "squash", "rebase"] }
                },
                "required": ["number"]
            }
        })),
        _ => misty_tools::lookup(domain, action).map(|spec| {
            let mut props = serde_json::Map::new();
            for field in spec.allowed_fields {
                props.insert((*field).to_owned(), json!({}));
            }
            json!({
                "description": spec.summary,
                "inputSchema": {
                    "type": "object",
                    "properties": props,
                    "required": spec.required_fields,
                }
            })
        }),
    }
}

fn resolve_local_file(folder: &Path, raw: &str) -> Result<PathBuf, String> {
    let candidate = Path::new(raw);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        folder.join(candidate)
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other),
        }
    }
    let canon_folder = ::files::fs::canonicalize(folder)
        .map_err(|_| "Working folder is unavailable.".to_string())?;
    let canon_file =
        ::files::fs::canonicalize(&normalized).map_err(|_| format!("File not found: {raw}"))?;
    if !canon_file.starts_with(&canon_folder) {
        return Err(
            "Only files inside this run's working folder can be saved to the Library.".to_string(),
        );
    }
    Ok(canon_file)
}

pub fn hydrate_local_upload(run_id: &str, tool: &str, mut input: Value) -> Result<Value, String> {
    let is_library_save = tool == "library" && input["action"].as_str() == Some("save");
    let is_legacy_save = tool == "spaces" && input["action"].as_str() == Some("file_save");
    if !is_library_save && !is_legacy_save {
        return Ok(input);
    }
    let Some(raw_path) = input["path"]
        .as_str()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    else {
        return Ok(input);
    };
    let Some(folder) = super::runs::folder_of(run_id) else {
        return Err("Saving a local file path requires a run working folder.".to_string());
    };
    let path = resolve_local_file(&folder, raw_path)?;
    let meta =
        ::files::fs::metadata(&path).map_err(|e| format!("Couldn't inspect {raw_path}: {e}"))?;
    if meta.len() > MAX_UPLOAD_BYTES {
        return Err("That file exceeds the 50 MB Library upload limit.".to_string());
    }
    let bytes = ::files::fs::read(&path).map_err(|e| format!("Couldn't read {raw_path}: {e}"))?;
    if let Some(obj) = input.as_object_mut() {
        obj.insert("base64".into(), json!(BASE64.encode(bytes)));
        obj.remove("path");
    }
    Ok(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_structured_fields_without_replacing_action_permissions() {
        let live = json!({"inputSchema":{"properties":{
            "action":{"type":"object"}, "cells":{"type":"object"}
        }}});
        let actions = ["read".to_string(), "add".to_string()];
        let board = build_domain_tool("whiteboard", "", &actions, false, None).unwrap();
        assert_eq!(
            board["inputSchema"]["properties"]["elements"]["items"]["type"],
            "object"
        );
        let tool = build_domain_tool("sheets", "", &actions, false, Some(&live)).unwrap();
        assert_eq!(tool["inputSchema"]["properties"]["cells"]["type"], "object");
        assert_eq!(
            tool["inputSchema"]["properties"]["action"]["type"],
            "string"
        );
        let plan = build_domain_tool("whiteboard", "", &actions, true, Some(&live)).unwrap();
        assert_eq!(
            plan["inputSchema"]["properties"]["action"]["enum"],
            json!(["read"])
        );
        assert!(plan["inputSchema"]["properties"].get("elements").is_none());
    }

    #[test]
    fn unified_catalog_drops_ghost_integrations_and_permanent_deletes() {
        assert!(!is_domain_tool("integrations"));
        assert!(!is_known_action("integrations", "execute"));
        assert!(!is_known_action("spaces", "nonexistent_ghost"));
        let offered = Catalog::fixture(false).tools;
        let names: Vec<&str> = offered.iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(!names.contains(&"integrations"));
        for (domain, banned) in [
            ("spaces", "delete"),
            ("library", "delete"),
            ("memory", "delete"),
            ("files", "delete"),
            ("teams", "task_delete"),
            ("teams", "delete"),
            ("teams", "project_delete"),
        ] {
            let tool = offered
                .iter()
                .find(|t| t["name"] == domain)
                .unwrap_or_else(|| panic!("missing domain {domain}"));
            let actions = tool["inputSchema"]["properties"]["action"]["enum"]
                .as_array()
                .unwrap();
            assert!(
                !actions.iter().any(|a| a == banned),
                "{domain}.{banned} must never be offered"
            );
        }
    }

    #[test]
    fn safety_classification_matches_misty_tools_catalog() {
        for spec in misty_tools::catalog() {
            let expected: ActionSafety = spec.safety.into();
            assert_eq!(
                action_safety(spec.domain, spec.action),
                expected,
                "{}.{}",
                spec.domain,
                spec.action
            );
        }
        assert_eq!(
            action_safety_for_input("docs", "export", &json!({ "saveName": "out.pdf" })),
            ActionSafety::Write
        );
        assert_eq!(
            action_safety_for_input("memory", "write", &json!({ "is_public": true })),
            ActionSafety::Admin
        );
    }
}
