use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionSafety {
    Read,
    Write,
    Destructive,
    Admin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadSensitivity {
    Public,
    Private,
    Outside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionHome {
    Host,
    Window,
    Browser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UndoKind {
    None,
    ReverseAction,
    EarlierVersion,
    Trash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultAudience {
    OwnerOnly,
    SpaceMembers,
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixedLimit {
    None,
    AlwaysAsk,
    NeverForBots,
    Never,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionSpec {
    pub domain: &'static str,
    pub action: &'static str,
    pub summary: &'static str,
    pub safety: ActionSafety,
    pub read_sensitivity: ReadSensitivity,
    pub home: ActionHome,
    pub undo: UndoKind,
    pub audience: ResultAudience,
    pub fixed_limit: FixedLimit,
    pub allowed_fields: &'static [&'static str],
    pub required_fields: &'static [&'static str],
    pub card_covered: bool,
}

impl ActionSpec {
    pub fn full_name(&self) -> String {
        format!("{}.{}", self.domain, self.action)
    }

    /// Computes input-dependent effective safety (e.g. `op: "delete"`, `saveName`, `is_public: true`).
    pub fn effective_safety(&self, input: &Value) -> ActionSafety {
        if let Some(obj) = input.as_object() {
            if obj.get("op").and_then(Value::as_str) == Some("delete") {
                return ActionSafety::Destructive;
            }
            if self.action == "export"
                && obj
                    .get("saveName")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty())
            {
                return ActionSafety::Write;
            }
            if self.domain == "memory"
                && obj.get("is_public").and_then(Value::as_bool) == Some(true)
            {
                return ActionSafety::Admin;
            }
        }
        self.safety
    }
}

/// Real desktop pages accepted by `app.navigate`. Removed pages (`automations`, `plugins`,
/// `activity`, `shell`) are intentionally absent and rejected.
pub fn valid_desktop_pages() -> &'static [&'static str] {
    &[
        "work", "tasks", "calendar", "memory", "hub", "chats", "library", "browser", "mobile",
        "settings",
    ]
}

/// Explicit allowlist of non-security settings an agent may update via `app.settings_update`.
/// Blocks `agents.turn_cost_cap`, `agents.nested_worker_max_depth`, `agents.resume_after_limit`,
/// `remote.allow_control`, passwords, 2FA, sign-in, and Bot limits.
pub fn writable_setting_allowlist() -> &'static [&'static str] {
    &[
        "appearance.theme",
        "appearance.font_size",
        "appearance.compact_sidebar",
        "notifications.sound",
    ]
}

#[allow(clippy::too_many_arguments)]
const fn spec(
    domain: &'static str,
    action: &'static str,
    summary: &'static str,
    safety: ActionSafety,
    read_sensitivity: ReadSensitivity,
    home: ActionHome,
    undo: UndoKind,
    audience: ResultAudience,
    fixed_limit: FixedLimit,
    allowed_fields: &'static [&'static str],
    required_fields: &'static [&'static str],
    card_covered: bool,
) -> ActionSpec {
    ActionSpec {
        domain,
        action,
        summary,
        safety,
        read_sensitivity,
        home,
        undo,
        audience,
        fixed_limit,
        allowed_fields,
        required_fields,
        card_covered,
    }
}

pub fn catalog() -> &'static [ActionSpec] {
    CATALOG
}

const CATALOG: &[ActionSpec] = {
    use ActionHome::*;
    use ActionSafety::*;
    use FixedLimit::*;
    use ReadSensitivity::*;
    use ResultAudience::*;
    use UndoKind::*;

    &[
        // --- SPACES ---
        spec("spaces", "list", "List Spaces the owner belongs to", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),
        spec("spaces", "info", "Get Space details", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId"], &["spaceId"], true),
        spec("spaces", "channels_list", "List channels in a Space including general", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId"], &["spaceId"], true),
        spec("spaces", "channel_create", "Create a channel in a Space", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "title", "kind", "categoryId"], &["spaceId", "title"], false),
        spec("spaces", "channel_update", "Rename a Space channel", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "channelId", "title"], &["spaceId", "channelId", "title"], false),
        spec("spaces", "messages_read", "Read messages from a channel (use 'general' for General)", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "channelId", "before", "limit"], &["spaceId", "channelId"], true),
        spec("spaces", "thread_read", "Read replies in a message thread", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "channelId", "threadRootId", "before", "limit"], &["spaceId", "threadRootId"], true),
        spec("spaces", "messages_search", "Search messages in a Space", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "query", "channelId", "cursor", "limit"], &["spaceId", "query"], true),
        spec("spaces", "message_send", "Save a private draft reply for owner approval (never posts directly)", Write, Public, Host, ReverseAction, OwnerOnly, AlwaysAsk, &["spaceId", "channelId", "text", "replyToMessageId", "threadRootId", "mentionId"], &["spaceId", "channelId", "text"], false),
        spec("spaces", "message_edit", "Propose an edit to a message (always asks owner)", Admin, Public, Host, EarlierVersion, SpaceMembers, AlwaysAsk, &["spaceId", "channelId", "messageId", "text"], &["spaceId", "messageId", "text"], false),
        spec("spaces", "invite_create", "Propose a Space invitation (always asks owner)", Admin, Public, Host, ReverseAction, External, AlwaysAsk, &["spaceId", "email", "username"], &["spaceId"], false),
        spec("spaces", "members_list", "List members in a Space", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId"], &["spaceId"], true),
        spec("spaces", "roles_list", "List roles in a Space", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId"], &["spaceId"], true),
        spec("spaces", "react", "Add a reaction to a message", Write, Public, Host, ReverseAction, SpaceMembers, AlwaysAsk, &["spaceId", "channelId", "messageId", "emoji"], &["spaceId", "messageId", "emoji"], false),
        spec("spaces", "pin", "Pin or unpin a message", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "channelId", "messageId", "pinned"], &["spaceId", "messageId", "pinned"], false),
        spec("spaces", "mark_read", "Mark a channel read for owner", Write, Public, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "channelId", "seq"], &["spaceId", "channelId"], true),
        spec("spaces", "delete", "Delete a Space (permanently prohibited for agents)", Destructive, Public, Host, UndoKind::None, SpaceMembers, Never, &["spaceId"], &["spaceId"], false),

        // --- TEAMS, THEIR TASKS AND THE PROJECTS THEY SHARE ---
        spec("teams", "list", "List teams in a Space", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId"], &["spaceId"], true),
        spec("teams", "get", "Get team details", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "teamId"], &["spaceId", "teamId"], true),
        spec("teams", "create", "Create a team in a Space", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "name", "key", "description"], &["spaceId", "name"], false),
        spec("teams", "update", "Update or archive a team", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "teamId", "name", "archived"], &["spaceId", "teamId"], false),
        spec("teams", "setup_get", "Get a team's columns, fields and settings", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "teamId"], &["spaceId", "teamId"], true),
        spec("teams", "setup_update", "Update a team's columns and fields", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "teamId", "columns", "fields"], &["spaceId", "teamId"], false),
        spec("teams", "task_list", "List tasks in a Space, or in one team, project or cycle", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "teamId", "projectId", "cycleId", "status", "assigneeUserId", "cursor", "limit"], &["spaceId"], true),
        spec("teams", "task_get", "Get full task details", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "taskId"], &["spaceId", "taskId"], true),
        spec("teams", "task_search", "Search tasks in a Space", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "query", "teamId", "limit"], &["spaceId", "query"], true),
        spec("teams", "task_create", "Create a task in a team. Status is triage, backlog, todo, in_progress, in_review, done or canceled", Write, Public, Host, Trash, SpaceMembers, FixedLimit::None, &["spaceId", "teamId", "title", "description", "status", "priority", "assigneeUserId", "dueOn", "columnId", "parentTaskId", "projectId", "milestoneId", "cycleId", "estimate", "requestId"], &["spaceId", "teamId", "title"], true),
        spec("teams", "task_update", "Update a task (status, due date, priority, assignee, title, description, project, milestone, cycle, estimate)", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "taskId", "revision", "title", "description", "status", "priority", "assigneeUserId", "dueOn", "columnId", "projectId", "milestoneId", "cycleId", "estimate", "archived"], &["spaceId", "taskId"], true),
        spec("teams", "task_move", "Reorder or move a task column", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "taskId", "columnId", "rank"], &["spaceId", "taskId"], true),
        spec("teams", "task_duplicate", "Duplicate a task", Write, Public, Host, Trash, SpaceMembers, FixedLimit::None, &["spaceId", "taskId"], &["spaceId", "taskId"], true),
        spec("teams", "task_comment_add", "Post a comment on a task (speaking for owner; always asks)", Admin, Public, Host, ReverseAction, SpaceMembers, AlwaysAsk, &["spaceId", "taskId", "body", "requestId"], &["spaceId", "taskId", "body"], false),
        spec("teams", "task_link_add", "Attach a URL link to a task", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "taskId", "url", "title"], &["spaceId", "taskId", "url"], true),
        spec("teams", "task_relation_add", "Link two tasks. Kind is blocks, blocked_by, related, duplicate or duplicated_by", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "taskId", "relatedTaskId", "kind"], &["spaceId", "taskId", "relatedTaskId", "kind"], true),
        spec("teams", "label_manage", "Create or update a task label (delete requires Destructive check)", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "teamId", "op", "labelId", "name", "tone"], &["spaceId", "op"], false),
        spec("teams", "task_delete", "Permanently delete a task (prohibited; archive instead)", Destructive, Public, Host, UndoKind::None, SpaceMembers, Never, &["spaceId", "taskId"], &["spaceId", "taskId"], false),
        spec("teams", "delete", "Permanently delete a team (prohibited; archive instead)", Destructive, Public, Host, UndoKind::None, SpaceMembers, Never, &["spaceId", "teamId"], &["spaceId", "teamId"], false),
        spec("teams", "project_list", "List projects in a Space. A project is a piece of work with an end that one or more teams share", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId"], &["spaceId"], true),
        spec("teams", "project_get", "Read a project with its description, milestones, updates and resources", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "projectId"], &["spaceId", "projectId"], true),
        spec("teams", "project_create", "Create a project for one or more teams. Status is backlog, planned, in_progress, completed or canceled", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "name", "teamIds", "summary", "description", "status", "priority", "leadUserId", "startOn", "targetOn"], &["spaceId", "name", "teamIds"], false),
        spec("teams", "project_update", "Change or archive a project (name, summary, description, status, priority, lead, teams, dates)", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "projectId", "revision", "name", "teamIds", "summary", "description", "status", "priority", "leadUserId", "startOn", "targetOn", "archived"], &["spaceId", "projectId"], false),
        spec("teams", "project_update_add", "Post an update on how a project is going (speaking for owner; always asks). Health is on_track, at_risk or off_track", Admin, Public, Host, ReverseAction, SpaceMembers, AlwaysAsk, &["spaceId", "projectId", "health", "body"], &["spaceId", "projectId", "health", "body"], false),
        spec("teams", "project_delete", "Permanently delete a project (prohibited; archive instead)", Destructive, Public, Host, UndoKind::None, SpaceMembers, Never, &["spaceId", "projectId"], &["spaceId", "projectId"], false),

        // --- LIBRARY ---
        spec("library", "list", "List files in a Space Library", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "cursor", "limit"], &["spaceId"], true),
        spec("library", "get", "Get Library file metadata", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true),
        spec("library", "read", "Read Library file contents", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId", "version"], &["spaceId", "artifactId"], true),
        spec("library", "save", "Upload or save a new version of a Library file", Write, Public, Host, EarlierVersion, SpaceMembers, FixedLimit::None, &["spaceId", "artifactId", "name", "mime", "content", "contentBase64", "baseVersion"], &["spaceId", "name"], false),
        spec("library", "rename", "Rename a Library file", Write, Public, Host, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "artifactId", "name"], &["spaceId", "artifactId", "name"], false),
        spec("library", "versions_list", "List saved versions of a Library file", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true),
        spec("library", "version_restore", "Restore an earlier version of a Library file", Write, Public, Host, EarlierVersion, SpaceMembers, FixedLimit::None, &["spaceId", "artifactId", "version"], &["spaceId", "artifactId", "version"], false),
        spec("library", "delete", "Permanently delete a Library file (prohibited)", Destructive, Public, Host, UndoKind::None, SpaceMembers, Never, &["spaceId", "artifactId"], &["spaceId", "artifactId"], false),

        // --- MEMORY AS FILES (M3) ---
        spec("memory", "list", "List owner's memory files and teammates' public files across Spaces", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "prefix", "includeTeammates", "includeTrash"], &[], true),
        spec("memory", "read", "Read a memory file (owner's private/public or teammate's public file)", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["fileId", "spaceId", "path", "ownerUserId"], &[], true),
        spec("memory", "search", "Search memory files across accessible Spaces (returns paths and snippets)", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["query", "spaceId", "includeTeammates", "limit"], &["query"], true),
        spec("memory", "write", "Create or update an owner's memory file (private by default; editing public asks)", Write, Public, Host, EarlierVersion, OwnerOnly, FixedLimit::None, &["spaceId", "path", "content", "expectedVersion", "origin", "sourceDetail"], &["spaceId", "path", "content"], true),
        spec("memory", "move", "Move or rename an owner's memory file (arrives private if changing Space)", Write, Public, Host, ReverseAction, OwnerOnly, FixedLimit::None, &["fileId", "targetSpaceId", "targetPath", "expectedVersion"], &["fileId", "targetPath", "expectedVersion"], true),
        spec("memory", "trash", "Move an owner's memory file to Trash (30-day retention)", Write, Public, Host, Trash, OwnerOnly, FixedLimit::None, &["fileId", "expectedVersion"], &["fileId", "expectedVersion"], true),
        spec("memory", "restore", "Restore a memory file from Trash (always restores as private)", Write, Public, Host, ReverseAction, OwnerOnly, FixedLimit::None, &["fileId"], &["fileId"], true),
        spec("memory", "request_public", "Ask owner to switch a memory file to public (human tap only; version-pinned)", Admin, Public, Host, ReverseAction, SpaceMembers, AlwaysAsk, &["fileId", "expectedVersion", "reason"], &["fileId", "expectedVersion"], false),
        spec("memory", "delete", "Permanently erase a memory file (prohibited for agents)", Destructive, Public, Host, UndoKind::None, OwnerOnly, Never, &["fileId"], &["fileId"], false),

        // --- CALENDAR (M7) ---
        spec("calendar", "read", "Read owner's private calendar events, due items, work sessions, usable hours and shortfalls", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["from", "to", "includeSuggestions"], &["from", "to"], true),
        spec("calendar", "availability", "Compute free usable time slots in owner's calendar", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["from", "to", "minMinutes"], &["from", "to"], true),
        spec("calendar", "change", "Apply Bot work sessions/due items or propose suggestions for owner-touched items", Write, Public, Host, ReverseAction, OwnerOnly, FixedLimit::None, &["note", "items", "requestId"], &["items"], true),
        spec("calendar", "undo", "Undo a previous Bot calendar update", Write, Public, Host, ReverseAction, OwnerOnly, FixedLimit::None, &["changeId"], &["changeId"], true),

        // --- PAGES (Owner-only private pages, M5/M8) ---
        spec("pages", "list", "List owner's private pages", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["botId", "jobId", "limit"], &[], true),
        spec("pages", "get", "Read one private page", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["pageId"], &["pageId"], true),
        spec("pages", "create", "Create a private Markdown page attached to a Bot report or calendar session", Write, Public, Host, Trash, OwnerOnly, FixedLimit::None, &["title", "body", "sources", "notChecked", "calendarEventId", "origin", "sourceDetail"], &["title", "body"], true),
        spec("pages", "update", "Update a private page", Write, Public, Host, EarlierVersion, OwnerOnly, FixedLimit::None, &["pageId", "title", "body", "sources", "notChecked", "revision"], &["pageId", "revision"], true),
        spec("pages", "trash", "Move a private page to Trash", Write, Public, Host, Trash, OwnerOnly, FixedLimit::None, &["pageId"], &["pageId"], true),
        spec("pages", "add_to_library", "Publish a private page into a Space Library (always asks owner)", Admin, Public, Host, ReverseAction, SpaceMembers, AlwaysAsk, &["pageId", "spaceId", "name"], &["pageId", "spaceId"], false),

        // --- BOTS & BOT-TO-BOT (M4/M5/M11) ---
        spec("bots", "list", "List owner's Bots and capabilities", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),
        spec("bots", "get", "Get a Bot's card summary and recent job reports", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["botId"], &["botId"], true),
        spec("bots", "ask", "Ask another Bot a read-only question (runs beside its queue; never asks user)", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["toBotId", "question"], &["toBotId", "question"], true),
        spec("bots", "delegate", "Send a job to another Bot (depth 1; asks if tainted and target has more power)", Write, Public, Host, ReverseAction, OwnerOnly, FixedLimit::None, &["toBotId", "prompt", "spaceIds"], &["toBotId", "prompt"], true),
        spec("bots", "job_history", "Read an older job report or reply (imports its taint labels)", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["botId", "jobId", "turnId"], &["botId"], true),
        spec("bots", "update_permissions", "Change a Bot's permissions or limits (prohibited for agents)", Admin, Public, Host, UndoKind::None, OwnerOnly, Never, &["botId"], &["botId"], false),

        // --- AGENTS A BOT STARTS FOR PARTS OF ITS JOB ---
        spec("helpers", "start", "Start up to 3 local agents (agent: claude, codex or grok) on separate parts of this job in a project folder from your card. The owner approves the exact tasks first. Say everything the agent needs in task, and give agents that work at the same time different files", Admin, Public, Host, UndoKind::None, OwnerOnly, AlwaysAsk, &["tasks", "folder"], &["tasks"], false),
        spec("helpers", "wait", "Wait for the agents this job started and read what they did. Call it again until all_finished is true. Agents that still work when your turn ends are stopped", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),

        // --- AUTOMATIONS (M9/M13) ---
        spec("automations", "list", "List a Bot's automations", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["botId"], &[], true),
        spec("automations", "get", "Get one automation and its recent runs", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["automationId"], &["automationId"], true),
        spec("automations", "save", "Create or update a prompt or script automation (scripts always require owner approval)", Write, Public, Host, ReverseAction, OwnerOnly, FixedLimit::None, &["automationId", "botId", "deviceId", "name", "cronExpr", "timezone", "prompt", "scriptText", "scriptTools", "timeLimitSeconds"], &["botId", "deviceId", "name", "cronExpr"], false),
        spec("automations", "set_enabled", "Enable or disable an automation", Write, Public, Host, ReverseAction, OwnerOnly, FixedLimit::None, &["automationId", "enabled"], &["automationId", "enabled"], false),
        spec("automations", "trash", "Soft-delete an automation (30-day retention)", Write, Public, Host, Trash, OwnerOnly, FixedLimit::None, &["automationId"], &["automationId"], false),
        spec("automations", "run_now", "Queue an immediate run of an automation", Write, Public, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["automationId"], &["automationId"], false),
        spec("automations", "history", "Get run history for an automation", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["automationId", "limit"], &["automationId"], true),

        // --- BROWSER (M8/M14) ---
        spec("browser", "open", "Open a URL in Bot's My sites or Open web browser profile (look-only by default)", Read, Outside, Browser, UndoKind::None, OwnerOnly, FixedLimit::None, &["url", "mode", "tabId"], &["url"], true),
        spec("browser", "close", "Close a Bot browser tab", Write, Public, Browser, UndoKind::None, OwnerOnly, FixedLimit::None, &["tabId"], &["tabId"], true),
        spec("browser", "read", "Read visible text, headings and links from a browser tab", Read, Outside, Browser, UndoKind::None, OwnerOnly, FixedLimit::None, &["tabId", "selector"], &["tabId"], true),
        spec("browser", "snapshot", "Take a structured accessibility/DOM snapshot of a tab", Read, Outside, Browser, UndoKind::None, OwnerOnly, FixedLimit::None, &["tabId"], &["tabId"], true),
        spec("browser", "find", "Find text or elements on the current page", Read, Outside, Browser, UndoKind::None, OwnerOnly, FixedLimit::None, &["tabId", "query"], &["tabId", "query"], true),
        spec("browser", "scroll", "Scroll a read-only browser tab", Read, Outside, Browser, UndoKind::None, OwnerOnly, FixedLimit::None, &["tabId", "deltaY"], &["tabId", "deltaY"], true),
        spec("browser", "visual", "Capture a visual image of a browser tab", Read, Outside, Browser, UndoKind::None, OwnerOnly, FixedLimit::None, &["tabId"], &["tabId"], true),
        spec("browser", "wait", "Wait for page content to finish loading", Read, Outside, Browser, UndoKind::None, OwnerOnly, FixedLimit::None, &["tabId", "selector", "timeoutMs"], &["tabId"], true),
        spec("browser", "pdf", "Save a read-only PDF of the current page into the job scratch folder", Write, Outside, Browser, Trash, OwnerOnly, FixedLimit::None, &["tabId", "filename"], &["tabId"], true),
        spec("browser", "downloads_list", "List document downloads saved during this job", Read, Private, Browser, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),
        spec("browser", "search", "Search the open web using the configured search engine (signed out)", Read, Outside, Browser, UndoKind::None, External, FixedLimit::None, &["query"], &["query"], true),
        spec("browser", "click", "Click a non-destructive element on a site with opt-in clicking enabled (M14)", Write, Outside, Browser, UndoKind::None, External, FixedLimit::None, &["tabId", "selector", "label"], &["tabId", "selector"], false),
        spec("browser", "pay", "Perform a payment or checkout (permanently prohibited)", Destructive, Public, Browser, UndoKind::None, External, Never, &[], &[], false),
        spec("browser", "submit_form", "Submit a website form or irreversible action (permanently prohibited for Bots)", Destructive, Public, Browser, UndoKind::None, External, NeverForBots, &[], &[], false),

        // --- LOCKED COMMAND TOOL (M6/M14) ---
        spec("command", "clone_prepare", "Create a clean credential-stripped local clone of an allowed project", Write, Outside, Host, Trash, OwnerOnly, FixedLimit::None, &["projectId", "baseBranch"], &["projectId"], true),
        spec("command", "run", "Run a command inside Misty's locked command sandbox on the job's project copy", Write, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["argv", "cwd", "networkHosts", "timeoutSecs"], &["argv"], false),
        spec("command", "test", "Run project test suite inside Misty's locked command sandbox", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["argv", "cwd", "timeoutSecs"], &["argv"], true),
        spec("command", "diff", "Inspect git diff and changed files in the job's project copy", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["cwd"], &[], true),

        // --- FORGE & GIT (M6) ---
        spec("forge", "issue_list", "List repository issues", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["projectId", "state", "limit"], &["projectId"], true),
        spec("forge", "issue_get", "Get one repository issue", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["projectId", "number"], &["projectId", "number"], true),
        spec("forge", "issue_create", "Create an issue (always asks owner)", Admin, Public, Host, ReverseAction, External, AlwaysAsk, &["projectId", "title", "body"], &["projectId", "title"], false),
        spec("forge", "issue_comment", "Comment on an issue or PR (always asks owner)", Admin, Public, Host, ReverseAction, External, AlwaysAsk, &["projectId", "number", "body"], &["projectId", "number", "body"], false),
        spec("forge", "pr_list", "List pull requests", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["projectId", "state", "limit"], &["projectId"], true),
        spec("forge", "pr_get", "Get one pull request", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["projectId", "number"], &["projectId", "number"], true),
        spec("forge", "branch_push", "Push a non-main working branch (follows permission mode; never pushes main)", Write, Public, Host, ReverseAction, External, FixedLimit::None, &["projectId", "branch"], &["projectId", "branch"], false),
        spec("forge", "pr_create_draft", "Open a draft pull request (follows permission mode)", Write, Public, Host, ReverseAction, External, FixedLimit::None, &["projectId", "branch", "baseBranch", "title", "body"], &["projectId", "branch", "title"], false),
        spec("forge", "pr_merge", "Merge a pull request (prohibited for Bots)", Destructive, Public, Host, UndoKind::None, External, NeverForBots, &["projectId", "number"], &["projectId", "number"], false),

        // --- WORKTREES & FILES ---
        spec("worktree", "list", "List git worktrees", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["projectId"], &[], true),
        spec("worktree", "status", "Get git worktree status", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["path"], &["path"], true),
        spec("worktree", "create", "Create a git worktree", Write, Public, Host, ReverseAction, OwnerOnly, FixedLimit::None, &["projectId", "branch"], &["projectId", "branch"], false),
        spec("worktree", "remove", "Remove a clean git worktree (force prohibited for Bots)", Destructive, Public, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["path", "force"], &["path"], false),
        spec("files", "places", "List the folders the agent may use on this computer", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),
        spec("files", "list", "List files in an authorized folder", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["path"], &["path"], false),
        spec("files", "read", "Read a file from an authorized folder", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["path"], &["path"], false),
        spec("files", "write", "Write a file in an authorized folder (keeps version)", Write, Public, Host, EarlierVersion, OwnerOnly, FixedLimit::None, &["path", "content"], &["path", "content"], false),
        spec("files", "move", "Move or rename a file", Write, Public, Host, ReverseAction, OwnerOnly, FixedLimit::None, &["from", "to"], &["from", "to"], false),
        spec("files", "trash", "Move a file to OS Trash", Write, Public, Host, Trash, OwnerOnly, FixedLimit::None, &["path"], &["path"], false),
        spec("files", "delete", "Permanently delete a file (prohibited; use trash)", Destructive, Public, Host, UndoKind::None, OwnerOnly, Never, &["path"], &["path"], false),

        // --- OFFICE EDITORS (Headless Rust worker in M14, window-hosted earlier) ---
        spec("docs", "read", "Read a Misty Docs document", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true),
        spec("docs", "find", "Find passages in a Misty Docs document", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId", "query", "matchCase"], &["spaceId", "artifactId", "query"], true),
        spec("docs", "edit", "Apply typed edits to a Misty Docs document with optimistic base version", Write, Public, Host, EarlierVersion, SpaceMembers, FixedLimit::None, &["spaceId", "artifactId", "baseVersion", "ops"], &["spaceId", "artifactId", "ops"], false),
        spec("docs", "render", "Render a document page as an image block", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId", "page"], &["spaceId", "artifactId"], true),
        spec("docs", "export", "Export a document (write if saveName set)", Read, Outside, Host, EarlierVersion, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId", "format", "saveName"], &["spaceId", "artifactId"], true),
        spec("sheets", "read", "Read cells or a range from a spreadsheet", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId", "sheet", "range"], &["spaceId", "artifactId"], true),
        spec("sheets", "edit", "Apply typed spreadsheet edits with optimistic base version", Write, Public, Host, EarlierVersion, SpaceMembers, FixedLimit::None, &["spaceId", "artifactId", "baseVersion", "ops"], &["spaceId", "artifactId", "ops"], false),
        spec("slides", "read", "Read slides including shape text, table cells and chart data", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true),
        spec("slides", "edit", "Apply typed slide edits (EMU coordinates: 914400/inch)", Write, Public, Host, EarlierVersion, SpaceMembers, FixedLimit::None, &["spaceId", "artifactId", "baseVersion", "ops"], &["spaceId", "artifactId", "ops"], false),
        spec("slides", "render", "Render a slide as an image block", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId", "slideIndex"], &["spaceId", "artifactId"], true),
        spec("canvas", "read", "Read a Misty Canvas whiteboard (NOT a school website)", Read, Outside, Window, UndoKind::None, OwnerOnly, FixedLimit::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true),
        spec("canvas", "edit", "Edit a Misty Canvas whiteboard (NOT a school website)", Write, Public, Window, ReverseAction, SpaceMembers, FixedLimit::None, &["spaceId", "artifactId", "ops"], &["spaceId", "artifactId", "ops"], false),

        // --- WINDOW / APP / COMPUTERS / WORKSPACES / CHATS / TERMINALS / BUDDY ---
        spec("app", "ui_state", "Read open tabs and pane tree IDs", Read, Private, Window, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),
        spec("app", "navigate", "Open or focus a valid desktop page", Write, Public, Window, ReverseAction, OwnerOnly, FixedLimit::None, &["page", "newTab"], &["page"], true),
        spec("app", "settings_get", "Read desktop settings schema and current values", Read, Private, Window, UndoKind::None, OwnerOnly, FixedLimit::None, &["key"], &[], true),
        spec("app", "settings_update", "Update a safe appearance preference (explicit allowlist only)", Write, Public, Window, ReverseAction, OwnerOnly, FixedLimit::None, &["key", "value"], &["key", "value"], false),
        spec("app", "notify", "Show an in-app notification to owner", Write, Public, Window, UndoKind::None, OwnerOnly, FixedLimit::None, &["title", "body"], &["title"], true),
        spec("theme", "get", "Get active UI theme", Read, Public, Window, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),
        spec("theme", "set", "Change active UI theme", Write, Public, Window, ReverseAction, OwnerOnly, FixedLimit::None, &["theme"], &["theme"], false),
        spec("preview", "list", "List workspace preview URLs", Read, Private, Window, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),
        spec("preview", "open", "Open a URL in the workspace preview pane", Write, Public, Window, ReverseAction, OwnerOnly, FixedLimit::None, &["url"], &["url"], false),
        spec("workspaces", "list", "List owner's workspaces", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),
        spec("chats", "list", "List owner's recent chats", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["limit"], &[], true),
        spec("chats", "read", "Read messages from one of owner's chats", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["sessionId", "limit"], &["sessionId"], true),
        spec("computers", "list", "List reachable computers and their capabilities", Read, Private, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &[], &[], true),
        spec("events", "wait", "Wait briefly for a matching Space or local run event", Read, Outside, Host, UndoKind::None, OwnerOnly, FixedLimit::None, &["kinds", "about", "cursor", "timeoutSecs"], &["kinds"], true),
        spec("terminals", "open", "Open or control a workspace terminal (prohibited for Bots)", Admin, Private, Host, UndoKind::None, OwnerOnly, NeverForBots, &["cwd", "command"], &[], false),
        spec("buddy", "screen_control", "Control owner's desktop mouse/keyboard (prohibited for Bots)", Admin, Private, Window, UndoKind::None, OwnerOnly, NeverForBots, &[], &[], false),
        spec("account", "security_change", "Modify password, 2FA, sign-in, or remote control (permanently prohibited)", Admin, Private, Host, UndoKind::None, OwnerOnly, Never, &[], &[], false),
    ]
};

pub fn lookup(domain: &str, action: &str) -> Option<&'static ActionSpec> {
    catalog()
        .iter()
        .find(|spec| spec.domain == domain && spec.action == action)
}

/// Returns an accurate JSON Schema definition for a catalog argument field name.
pub fn field_json_schema(field: &str) -> Value {
    match field {
        "argv" | "notChecked" | "scriptTools" | "networkHosts" | "spaceIds" | "teamIds"
        | "kinds" => {
            serde_json::json!({ "type": "array", "items": { "type": "string" } })
        }
        "tasks" => serde_json::json!({
            "type": "array",
            "minItems": 1,
            "maxItems": 3,
            "items": {
                "type": "object",
                "properties": {
                    "agent": { "type": "string", "description": "The agent's ID: claude, codex or grok" },
                    "title": { "type": "string", "description": "A few words the owner sees while it works" },
                    "task": { "type": "string", "description": "Complete instructions" },
                },
                "required": ["agent", "title", "task"],
                "additionalProperties": false,
            },
        }),
        "items" | "ops" | "sources" | "columns" | "fields" => {
            serde_json::json!({ "type": "array", "items": { "type": "object" } })
        }
        "expectedVersion" | "version" | "revision" | "limit" | "minMinutes" | "timeoutSecs"
        | "timeoutMs" | "deltaY" | "page" | "slideIndex" | "number" | "line" | "seq"
        | "timeLimitSeconds" | "tone" | "baseVersion" | "estimate" => {
            serde_json::json!({ "type": "integer" })
        }
        "includeTeammates" | "includeTrash" | "includeSuggestions" | "archived" | "pinned"
        | "force" | "matchCase" | "newTab" | "enabled" => {
            serde_json::json!({ "type": "boolean" })
        }
        "value" => serde_json::json!({ "type": "object" }),
        _ => serde_json::json!({ "type": "string" }),
    }
}

pub fn export_actions_json() -> String {
    let payload = serde_json::json!({
        "version": 1,
        "valid_desktop_pages": valid_desktop_pages(),
        "writable_setting_allowlist": writable_setting_allowlist(),
        "actions": catalog(),
    });
    serde_json::to_string_pretty(&payload).expect("serialize action catalog")
}
