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

const ALL_DOMAINS: [&str; 20] = [
    "help",
    "docs",
    "sheets",
    "slides",
    "canvas",
    "whiteboard",
    "spaces",
    "library",
    "projects",
    "agents",
    "memory",
    "app",
    "files",
    "apps",
    "integrations",
    "worktree",
    "preview",
    "device",
    "theme",
    "forge",
];

const MAX_UPLOAD_BYTES: u64 = 50 * 1024 * 1024;

pub fn is_domain_tool(name: &str) -> bool {
    ALL_DOMAINS.contains(&name)
}

pub fn internal_name(name: &str) -> String {
    format!("app.misty.{name}")
}

/// Classify any (domain, action) pair into its safety tier for `tool_policy.rs` and Plan-mode filtering.
pub fn action_safety(domain: &str, action: &str) -> ActionSafety {
    if domain == "help" {
        return ActionSafety::Read;
    }
    // Explicit read-only actions across all 14 domains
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
                "channels"
                    | "messages_read"
                    | "messages_search"
                    | "threads_list"
                    | "members"
                    | "roles_list"
                    | "invitations_list"
            )
            | ("library", "versions_list" | "usage")
            | (
                "projects",
                "members_list"
                    | "task_list"
                    | "task_search"
                    | "task_get"
                    | "task_feed"
                    | "labels_list"
            )
            | (
                "agents",
                "inbox_read" | "wait" | "run_status" | "run_read" | "task_status"
            )
            | ("memory", "recall" | "space_claims")
            | ("app", "tabs_list" | "ui_state" | "settings_get")
            | (
                "files",
                "info" | "stat" | "glob" | "grep" | "search_content" | "history"
            )
            | ("apps", "tools")
            | ("integrations", "schemas" | "connected")
            | ("worktree", "status")
            | ("preview", "logs")
            | ("device", "screenshot")
            | ("forge", "issue_list" | "issue_get" | "pr_list" | "pr_get")
    );
    if is_read {
        return ActionSafety::Read;
    }

    // Explicit destructive actions — always require user confirmation
    let is_destructive = matches!(
        (domain, action),
        (_, "delete" | "remove" | "clear")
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
            | (
                "projects",
                "task_delete" | "task_comment_delete" | "task_link_delete"
            )
            | ("files", "trash")
            | ("forge", "pr_merge")
    );
    if is_destructive {
        return ActionSafety::Destructive;
    }

    // Explicit admin / config / human-facing actions — approval-gated unless NoAsking
    let is_admin = matches!(
        (domain, action),
        (
            "spaces",
            "create"
                | "update"
                | "channel_create"
                | "channel_update"
                | "category_manage"
                | "message_send"
                | "message_edit"
                | "member_roles_set"
                | "role_manage"
                | "invite_create"
                | "join_request_decide"
        ) | ("library", "set_visibility")
            | ("projects", "member_manage" | "setup_update")
            | ("agents", "save" | "set_wake")
            | ("app", "settings_update" | "status_set")
            | ("integrations", "connect" | "execute")
            | ("worktree", "settle")
            | ("forge", "pr_create" | "pr_review" | "issue_create")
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

const FALLBACK_DOMAINS: &[DomainMeta] = &[
    DomainMeta {
        name: "docs",
        description: "Live collaborative Docs (.docx/.odt/.rtf) editor.",
        actions: &[
            "list", "create", "read", "find", "insert", "replace", "suggest", "revision_decide",
            "comment_add", "comment_resolve", "comment_delete", "format", "table_insert", "table_edit",
            "insert_break", "insert_hyperlink", "insert_toc", "insert_note", "insert_image",
            "insert_textbox", "page_setup", "set_header_footer", "export", "undo", "redo",
        ],
    },
    DomainMeta {
        name: "sheets",
        description: "Live collaborative Sheets (.xlsx/.ods/.csv) spreadsheet editor.",
        actions: &[
            "list", "create", "read", "find", "set_cells", "clear_range", "copy_range", "replace",
            "insert_rows", "delete_rows", "insert_cols", "delete_cols", "sheet_add", "sheet_rename",
            "sheet_delete", "sheet_duplicate", "sheet_move", "format", "merge", "freeze", "resize",
            "sort", "filter", "remove_duplicates", "table_create", "table_delete", "chart_create",
            "chart_update", "chart_delete", "conditional_format", "data_validation", "named_range",
            "comment_set", "recalculate", "export", "undo", "redo",
        ],
    },
    DomainMeta {
        name: "slides",
        description: "Live collaborative Slides (.pptx) presentation editor.",
        actions: &[
            "list", "create", "read", "find_text", "slide_add", "slide_duplicate", "slide_move",
            "slide_delete", "slide_layout", "slide_background", "apply_theme", "shape_add",
            "shape_update", "shape_delete", "shape_arrange", "text_set", "text_format", "text_replace",
            "insert_picture", "table_insert", "table_edit", "chart_insert", "set_notes",
            "set_transition", "comment_manage", "export", "undo", "redo",
        ],
    },
    DomainMeta {
        name: "canvas",
        description: "Live collaborative Canvas (.canvas) block pages and embedded boards.",
        actions: &[
            "list", "create", "read", "write", "board_read", "board_add", "board_update",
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
            "list", "info", "create", "update", "delete", "search", "channels", "channel_create",
            "channel_update", "channel_delete", "category_manage", "messages_read", "messages_search",
            "message_send", "message_edit", "message_delete", "message_react", "message_pin",
            "mark_read", "threads_list", "members", "member_roles_set", "member_remove", "roles_list",
            "role_manage", "invitations_list", "invite_create", "invite_revoke", "join_request_decide",
        ],
    },
    DomainMeta {
        name: "library",
        description: "Space Library files and artifacts: browse, read, save local outputs, manage versions, and visibility.",
        actions: &[
            "list", "get", "read", "save", "rename", "delete", "versions_list", "version_restore",
            "version_delete", "set_visibility", "usage",
        ],
    },
    DomainMeta {
        name: "projects",
        description: "Projects tracker for tasks, comments, labels, relations, links, members, and progress.",
        actions: &[
            "list", "get", "create", "update", "delete", "members_list", "member_manage",
            "setup_update", "task_list", "task_search", "task_get", "task_create", "task_update",
            "task_delete", "task_move", "task_duplicate", "task_feed", "task_comment_add",
            "task_comment_update", "task_comment_delete", "labels_list", "label_manage",
            "task_link_add", "task_link_delete", "task_relate",
        ],
    },
    DomainMeta {
        name: "agents",
        description: "Manage Space agents, create/archive agent channels, start/read runs, delegate tasks, check task status, and message other agents.",
        actions: &[
            "list", "save", "delete", "set_wake", "activity", "channel_create", "channel_archive",
            "run_start", "run_status", "run_read", "delegate", "delegate_task", "task_status",
            "wait", "message_send", "inbox_read",
        ],
    },
    DomainMeta {
        name: "memory",
        description: "Read, search, write, edit, and forget agent memory and shared Space claims.",
        actions: &["recall", "read", "write", "edit", "forget", "space_claims"],
    },
    DomainMeta {
        name: "app",
        description: "Control the Misty desktop app UI: open editors/views, manage tabs/panes, settings, status, and notifications.",
        actions: &[
            "open_artifact", "open_channel", "open_project", "navigate", "tabs_list", "tab_focus",
            "tab_close", "pane_split", "pane_resize", "notify", "ui_state", "settings_get",
            "settings_update", "status_set",
        ],
    },
    DomainMeta {
        name: "files",
        description: "Files on this computer: list, search, read, write, move, copy, archive, and version history.",
        actions: &[
            "list", "search", "info", "stat", "read", "glob", "grep", "search_content", "reveal",
            "create_folder", "rename", "move", "copy", "write", "history", "restore", "trash", "tag",
            "zip", "extract", "delete",
        ],
    },
    DomainMeta {
        name: "apps",
        description: "Discover and call tools on third-party apps installed inside Misty.",
        actions: &["list", "tools", "call"],
    },
    DomainMeta {
        name: "integrations",
        description: "Search, inspect, connect, and execute tools on user-connected external apps (Notion, Linear, Gmail, etc.).",
        actions: &["search", "schemas", "connected", "connect", "execute"],
    },
    DomainMeta {
        name: "worktree",
        description: "Manage Git worktrees with automatic misty.json setup, copy/symlink, and settle lifecycle hooks.",
        actions: &["list", "status", "create", "settle", "remove"],
    },
    DomainMeta {
        name: "preview",
        description: "Open, inspect, reload, and manage live web previews for running dev servers.",
        actions: &["list", "open", "reload", "close", "logs"],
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
        description: "List, read, create, review, and merge Git forge issues and pull requests in the working repository.",
        actions: &[
            "issue_list", "issue_get", "issue_create", "issue_comment", "pr_list", "pr_get",
            "pr_create", "pr_review", "pr_merge",
        ],
    },
];

fn build_domain_tool(
    name: &str,
    description: &str,
    actions: &[String],
    planning: bool,
) -> Option<Value> {
    let filtered: Vec<String> = if planning {
        actions
            .iter()
            .filter(|a| action_safety(name, a) == ActionSafety::Read)
            .cloned()
            .collect()
    } else {
        actions.to_vec()
    };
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
    Some(json!({
        "name": name,
        "description": format!(
            "{description} Actions: {}. Call help({{ domain: \"{name}\", action }}) for exact parameters.",
            filtered.join(", ")
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": filtered,
                    "description": "The action to perform in this domain."
                }
            },
            "required": ["action"],
            "additionalProperties": true
        },
        "annotations": annotations,
    }))
}

/// Build the unified MCP tool list (`help` + 14 domains).
/// Prefers live standby schemas registered by `misty-sdk` when available, falling back to `FALLBACK_DOMAINS`,
/// and filters action enums to read-only actions in Plan mode (`planning == true`).
pub fn tools(planning: bool) -> Vec<Value> {
    let live_sdk = crate::apps::mcp::live_tools("misty", None).unwrap_or_default();
    let mut offered = Vec::new();
    let mut active_names: Vec<&str> = Vec::new();

    for meta in FALLBACK_DOMAINS {
        let mut actions: Vec<String> = meta.actions.iter().map(|s| (*s).to_string()).collect();
        let mut description = meta.description.to_string();

        // Single source of truth: merge action list & description from live misty-sdk standby tools when registered.
        if let Some(live) = live_sdk
            .iter()
            .find(|t| t["name"].as_str() == Some(meta.name))
        {
            if let Some(live_actions) =
                live["inputSchema"]["properties"]["action"]["enum"].as_array()
            {
                let mut merged: Vec<String> = live_actions
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect();
                // For hybrid `agents`, keep Rust-native actions alongside SDK actions.
                if meta.name == "agents" {
                    for extra in [
                        "delegate",
                        "delegate_task",
                        "task_status",
                        "wait",
                        "message_send",
                        "inbox_read",
                    ] {
                        if !merged.iter().any(|a| a == extra) {
                            merged.push(extra.to_string());
                        }
                    }
                }
                if !merged.is_empty() {
                    actions = merged;
                }
            }
            if let Some(live_desc) = live["description"].as_str() {
                if !live_desc.is_empty() && meta.name != "agents" {
                    description = live_desc
                        .split(" Actions:")
                        .next()
                        .unwrap_or(live_desc)
                        .to_string();
                }
            }
        }

        if let Some(tool) = build_domain_tool(meta.name, &description, &actions, planning) {
            active_names.push(meta.name);
            offered.push(tool);
        }
    }

    let help = json!({
        "name": "help",
        "description": "Inspect available Misty domains, their actions, safety tiers, and exact input schemas.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "domain": {
                    "type": "string",
                    "enum": active_names,
                    "description": "Domain name to inspect."
                },
                "action": {
                    "type": "string",
                    "description": "Optional action name within the domain to inspect its full schema."
                }
            },
            "additionalProperties": false
        },
        "annotations": { "readOnlyHint": true }
    });

    let mut result = Vec::with_capacity(offered.len() + 1);
    result.push(help);
    result.extend(offered);
    result
}

/// Handle `help` for Rust-native domains (`files`, `memory`, `apps`, `integrations`) or top-level overview.
/// Returns `Some(Value)` if handled directly in Rust; `None` means forward to SDK `app.misty.help`.
pub fn rust_help(arguments: &Value) -> Option<Value> {
    let domain = arguments["domain"].as_str().unwrap_or("").trim();
    let action = arguments["action"].as_str().unwrap_or("").trim();

    if domain.is_empty() {
        let overview: Vec<Value> = FALLBACK_DOMAINS
            .iter()
            .map(|d| {
                json!({
                    "name": d.name,
                    "description": d.description,
                    "actions": d.actions,
                })
            })
            .collect();
        return Some(json!({
            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&json!({ "domains": overview })).unwrap_or_default() }]
        }));
    }

    if !matches!(
        domain,
        "files" | "memory" | "apps" | "integrations" | "worktree" | "preview" | "device" | "theme" | "forge"
    ) && !(domain == "agents"
        && matches!(
            action,
            "delegate" | "delegate_task" | "task_status" | "wait" | "message_send" | "inbox_read"
        ))
    {
        return None;
    }

    let meta = FALLBACK_DOMAINS.iter().find(|d| d.name == domain)?;
    if action.is_empty() {
        let actions: Vec<Value> = meta
            .actions
            .iter()
            .map(|a| {
                let safety = action_safety(domain, a);
                json!({
                    "name": a,
                    "readOnly": safety == ActionSafety::Read,
                    "safety": format!("{safety:?}").to_lowercase(),
                })
            })
            .collect();
        let body = json!({
            "domain": meta.name,
            "description": meta.description,
            "actions": actions,
        });
        return Some(json!({
            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&body).unwrap_or_default() }]
        }));
    }

    let schema = rust_action_schema(domain, action)?;
    let safety = action_safety(domain, action);
    let body = json!({
        "domain": domain,
        "action": action,
        "readOnly": safety == ActionSafety::Read,
        "safety": format!("{safety:?}").to_lowercase(),
        "description": schema["description"],
        "inputSchema": schema["inputSchema"],
    });
    Some(json!({
        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&body).unwrap_or_default() }]
    }))
}

fn rust_action_schema(domain: &str, action: &str) -> Option<Value> {
    const CATALOG: &str = include_str!("catalog.json");
    let catalog: Vec<Value> = serde_json::from_str(CATALOG).unwrap_or_default();
    let catalog_name = match domain {
        "files" => Some(format!("files.{action}")),
        "integrations" => Some(format!("integration.{action}")),
        "agents" if action == "delegate" => Some("agent.delegate".to_string()),
        "agents" if action == "wait" => Some("agent.wait".to_string()),
        _ => None,
    };
    if let Some(target) = catalog_name {
        if let Some(found) = catalog
            .iter()
            .find(|t| t["name"].as_str() == Some(target.as_str()))
        {
            return Some(found.clone());
        }
    }
    match (domain, action) {
        ("memory", "recall") => Some(super::recall::tool()),
        ("memory", "read") => Some(
            json!({ "description": "Read agent memory notes.", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" } } } }),
        ),
        ("memory", "write") => Some(
            json!({ "description": "Write an agent memory note.", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "content": { "type": "string" } }, "required": ["name", "content"] } }),
        ),
        ("memory", "edit") => Some(
            json!({ "description": "Edit an existing memory note.", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "old_text": { "type": "string" }, "new_text": { "type": "string" } }, "required": ["name", "old_text", "new_text"] } }),
        ),
        ("memory", "forget") => Some(
            json!({ "description": "Delete an agent memory note.", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] } }),
        ),
        ("memory", "space_claims") => Some(
            json!({ "description": "List shared claims in this Space.", "inputSchema": { "type": "object", "properties": {} } }),
        ),
        ("agents", "message_send") => Some(
            json!({ "description": "Send a short note to another agent in this Project.", "inputSchema": { "type": "object", "properties": { "to": { "type": "string" }, "body": { "type": "string" } }, "required": ["to", "body"] } }),
        ),
        ("agents", "inbox_read") => Some(
            json!({ "description": "Read notes sent to this agent.", "inputSchema": { "type": "object", "properties": {} } }),
        ),
        ("apps", "list") => Some(
            json!({ "description": "List installed Misty apps.", "inputSchema": { "type": "object", "properties": { "search": { "type": "string" } } } }),
        ),
        ("apps", "tools") => Some(
            json!({ "description": "List tools offered by an installed Misty app.", "inputSchema": { "type": "object", "properties": { "app": { "type": "string" } }, "required": ["app"] } }),
        ),
        ("agents", "delegate_task") => Some(json!({
            "description": "Delegate a scoped subtask to a background agent with an optional engine/model target.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "goal": { "type": "string" },
                    "context": { "type": "string" },
                    "engine": { "type": "string" },
                    "model": { "type": "string" }
                },
                "required": ["goal"]
            }
        })),
        ("agents", "task_status") => Some(json!({
            "description": "Check the live status of delegated background agent tasks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "taskId": { "type": "string" }
                }
            }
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
            "description": "Create a new Git worktree and run misty.json copyFiles, symlinkFiles, and setup hooks.",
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
            "description": "Run misty.json settle hooks and optionally remove the worktree when removeOnSettle is enabled.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        })),
        ("worktree", "remove") => Some(json!({
            "description": "Force-remove a Git worktree by path.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        })),
        ("preview", "open") => Some(json!({
            "description": "Open a live web preview URL in Misty.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string" },
                    "title": { "type": "string" }
                },
                "required": ["url"]
            }
        })),
        ("preview", "list" | "reload" | "close" | "logs") => Some(json!({
            "description": "Inspect or control active Misty web previews.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "string" }, "url": { "type": "string" } }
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
                "properties": {
                    "udid": { "type": "string" },
                    "url": { "type": "string" }
                },
                "required": ["url"]
            }
        })),
        ("device", "screenshot") => Some(json!({
            "description": "Capture a PNG screenshot from a booted simulator into the working folder.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "udid": { "type": "string" },
                    "path": { "type": "string" }
                }
            }
        })),
        ("theme", "get" | "list") => Some(json!({
            "description": "Read the active Misty theme or list built-in themes.",
            "inputSchema": { "type": "object", "properties": {} }
        })),
        ("theme", "set") => Some(json!({
            "description": "Switch the Misty desktop theme.",
            "inputSchema": {
                "type": "object",
                "properties": { "theme": { "type": "string" } },
                "required": ["theme"]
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
                "properties": {
                    "number": { "type": "integer" },
                    "body": { "type": "string" }
                },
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
            "description": "Merge a pull request.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "number": { "type": "integer" },
                    "method": { "type": "string", "enum": ["merge", "squash", "rebase"] }
                },
                "required": ["number"]
            }
        })),
        ("apps", "call") => Some(
            json!({ "description": "Call a tool on an installed Misty app.", "inputSchema": { "type": "object", "properties": { "app": { "type": "string" }, "tool": { "type": "string" }, "input": { "type": "object" } }, "required": ["app", "tool"] } }),
        ),
        _ => None,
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
    let canon_folder = folder
        .canonicalize()
        .map_err(|_| "Working folder is unavailable.".to_string())?;
    let canon_file = normalized
        .canonicalize()
        .map_err(|_| format!("File not found: {raw}"))?;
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
    let meta = std::fs::metadata(&path).map_err(|e| format!("Couldn't inspect {raw_path}: {e}"))?;
    if meta.len() > MAX_UPLOAD_BYTES {
        return Err("That file exceeds the 50 MB Library upload limit.".to_string());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Couldn't read {raw_path}: {e}"))?;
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
    fn exposes_twenty_unified_domain_tools_including_help() {
        let offered = tools(false);
        let names: Vec<&str> = offered.iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(
            names,
            vec![
                "help",
                "docs",
                "sheets",
                "slides",
                "canvas",
                "whiteboard",
                "spaces",
                "library",
                "projects",
                "agents",
                "memory",
                "app",
                "files",
                "apps",
                "integrations",
                "worktree",
                "preview",
                "device",
                "theme",
                "forge"
            ]
        );
        for name in names {
            assert!(is_domain_tool(name));
            assert_eq!(internal_name(name), format!("app.misty.{name}"));
        }
        assert!(!is_domain_tool("misty_docs"));
    }

    #[test]
    fn filters_to_read_only_actions_in_plan_mode() {
        let offered = tools(true);
        let spaces = offered.iter().find(|t| t["name"] == "spaces").unwrap();
        let actions: Vec<&str> = spaces["inputSchema"]["properties"]["action"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(actions.contains(&"info"));
        assert!(actions.contains(&"messages_read"));
        assert!(!actions.contains(&"delete"));
        assert!(!actions.contains(&"message_send"));
        assert_eq!(spaces["annotations"]["readOnlyHint"], json!(true));
    }

    #[test]
    fn classifies_action_safety_tiers_accurately() {
        assert_eq!(action_safety("spaces", "info"), ActionSafety::Read);
        assert_eq!(action_safety("spaces", "delete"), ActionSafety::Destructive);
        assert_eq!(action_safety("spaces", "role_manage"), ActionSafety::Admin);
        assert_eq!(action_safety("docs", "insert"), ActionSafety::Write);
        assert_eq!(
            action_safety("library", "delete"),
            ActionSafety::Destructive
        );
        assert_eq!(action_safety("app", "settings_update"), ActionSafety::Admin);
        assert_eq!(action_safety("app", "settings_get"), ActionSafety::Read);
    }
}
