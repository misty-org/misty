use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tools::action_id::{ActionId, WindowAction};
use crate::tools::computer::ComputerAction;
use crate::tools::gate::CallerKind;
use crate::tools::more;
use crate::tools::permits::{Need, Page, READ};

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

/// Who may be offered and invoke an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionCallers {
    Both,
    ChatOnly,
    BotOnly,
}

/// Where and how an action actually executes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionExecution {
    /// Executed on `HostMcpServer` by calling a dedicated Misty Server REST route in `run_routes.go`.
    HostServer,
    /// Executed on `HostMcpServer` locally on this computer (or via shared artifact/device routes).
    HostLocal,
    /// Executed on `HostMcpServer` via the CEF browser bridge (`AppAsk::Browser` or `browser.sign_in`).
    HostBrowser,
    /// Executed in the Misty desktop window (`app.*`, `theme.*`, `preview.*`).
    Window,
    /// Executed natively by the desktop app for ordinary chats (`files`, `worktree`, `device`, `forge`, `agents`, `orchestration`).
    DesktopApp,
    /// What no agent does (`FixedLimit::Never`).
    Disallowed,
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
    /// Words that reach other people. In a chat of the owner's own the mode decides. A Bot, and a run that works for
    /// others, wait for the owner.
    Speaks,
    /// What no agent does, such as changing the account's protection.
    Never,
}

/// Which page and rule of a permit govern an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    None,
    Rule(Page, &'static str),
    /// Enforced in the server's `agentrules/tools.go`; Rust `need_of` returns `None`
    /// because the server's own remember-switch decides it.
    ServerOnly(Page, &'static str),
    /// `library.save`: `"edit"` when `artifactId` is non-empty, `"create"` otherwise.
    LibrarySave,
    /// `docs.export`: `"create"` when `saveName` is non-empty, `READ` otherwise.
    ExportOrRead,
}

impl Permission {
    /// Static `(page, rule)` used by the Go `agentrules/tools.go` table.
    pub const fn static_rule(self) -> Option<(Page, &'static str)> {
        match self {
            Self::None => None,
            Self::Rule(page, rule) | Self::ServerOnly(page, rule) => Some((page, rule)),
            Self::LibrarySave => Some((Page::Library, "create")),
            Self::ExportOrRead => Some((Page::Library, READ)),
        }
    }

    /// Evaluates the runtime permission need for `documents::need_of`.
    pub fn evaluate(self, params: &Value) -> Option<Need> {
        let has = |field: &str| {
            params[field]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty())
        };
        let (page, rule) = match self {
            Self::None | Self::ServerOnly(_, _) => return None,
            Self::Rule(page, rule) => (page, rule),
            Self::LibrarySave => (
                Page::Library,
                if has("artifactId") { "edit" } else { "create" },
            ),
            Self::ExportOrRead => (Page::Library, if has("saveName") { "create" } else { READ }),
        };
        Some(Need { page, rule })
    }
}

impl Serialize for Permission {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct WirePermission {
            page: &'static str,
            rule: &'static str,
        }
        match self.static_rule() {
            Some((page, rule)) => Some(WirePermission {
                page: page.as_str(),
                rule,
            })
            .serialize(serializer),
            None => Option::<WirePermission>::None.serialize(serializer),
        }
    }
}

/// Non-callable shared-workspace policy rule kept in Rust so `agentrules/tools.go` generation is lossless.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PolicyRuleSpec {
    pub name: &'static str,
    pub page: Page,
    pub rule: &'static str,
    pub description: &'static str,
}

pub const POLICY_ONLY_RULES: &[PolicyRuleSpec] = &[
    PolicyRuleSpec {
        name: "work.read",
        page: Page::Work,
        rule: READ,
        description: "Read files in a shared workspace (policy rule, not an MCP tool)",
    },
    PolicyRuleSpec {
        name: "work.run",
        page: Page::Work,
        rule: "run",
        description: "Run commands in a shared workspace (policy rule, not an MCP tool)",
    },
    PolicyRuleSpec {
        name: "work.edit",
        page: Page::Work,
        rule: "edit",
        description: "Edit files in a shared workspace (policy rule, not an MCP tool)",
    },
    PolicyRuleSpec {
        name: "work.push",
        page: Page::Work,
        rule: "push",
        description: "Commit and push a turn in a shared workspace (policy rule, not an MCP tool)",
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct ActionSpec {
    pub id: ActionId,
    pub domain: &'static str,
    pub action: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub safety: ActionSafety,
    pub idempotent: bool,
    pub read_sensitivity: ReadSensitivity,
    pub home: ActionHome,
    pub callers: ActionCallers,
    pub execution: ActionExecution,
    pub undo: UndoKind,
    pub audience: ResultAudience,
    pub fixed_limit: FixedLimit,
    pub allowed_fields: &'static [&'static str],
    pub required_fields: &'static [&'static str],
    pub card_covered: bool,
    pub ask_read_only: bool,
    pub permission: Permission,
    pub starts_more: bool,
    pub private_rule: bool,
}

impl ActionSpec {
    pub fn full_name(&self) -> String {
        format!("{}.{}", self.domain, self.action)
    }

    pub const fn read_only(&self) -> bool {
        matches!(self.safety, ActionSafety::Read)
    }

    pub const fn destructive(&self) -> bool {
        matches!(self.safety, ActionSafety::Destructive)
    }

    pub const fn host_executable(&self) -> bool {
        matches!(
            self.execution,
            ActionExecution::HostServer | ActionExecution::HostLocal | ActionExecution::HostBrowser
        )
    }

    pub const fn window_executable(&self) -> bool {
        matches!(self.execution, ActionExecution::Window)
    }

    pub const fn desktop_executable(&self) -> bool {
        matches!(self.execution, ActionExecution::DesktopApp)
    }

    pub const fn is_server_routed(&self) -> bool {
        matches!(self.execution, ActionExecution::HostServer)
    }

    /// Whether the tool speaks to other people in the owner's name.
    pub const fn speaks(&self) -> bool {
        matches!(self.fixed_limit, FixedLimit::Speaks)
    }

    /// Whether what it deletes on the server can't be brought back. The guard holds that, here and on the server.
    pub const fn loses(&self) -> bool {
        self.destructive() && self.is_server_routed() && matches!(self.undo, UndoKind::None)
    }

    /// Whether this action is permitted to be offered to `caller` (before per-run allowlists).
    pub const fn offered_to_caller(&self, caller: CallerKind) -> bool {
        if matches!(self.fixed_limit, FixedLimit::Never) {
            return false;
        }
        matches!(
            (self.callers, caller),
            (ActionCallers::Both, _)
                | (ActionCallers::ChatOnly, CallerKind::OrdinaryChat)
                | (ActionCallers::BotOnly, CallerKind::Bot)
        )
    }

    /// Computes input-dependent effective safety (e.g. `op: "delete"`, `saveName`).
    pub fn effective_safety(&self, input: &Value) -> ActionSafety {
        if let Some(obj) = input.as_object() {
            if obj.get("op").and_then(Value::as_str) == Some("delete") {
                return ActionSafety::Destructive;
            }
        }
        if self.saves_an_export(input) {
            return ActionSafety::Write;
        }
        self.safety
    }

    /// Who sees what comes of it. An export that is saved goes into the Space's Library.
    pub fn effective_audience(&self, input: &Value) -> ResultAudience {
        if self.saves_an_export(input) {
            return ResultAudience::SpaceMembers;
        }
        self.audience
    }

    fn saves_an_export(&self, input: &Value) -> bool {
        self.action == "export"
            && input["saveName"]
                .as_str()
                .is_some_and(|name| !name.trim().is_empty())
    }
}

/// Real desktop pages accepted by `app.navigate`. Removed pages (`plugins`, `editor`,
/// `activity`, `shell`, `memory`, `chats`) are intentionally absent and rejected.
pub fn valid_desktop_pages() -> &'static [&'static str] {
    &[
        "build",
        "tasks",
        "calendar",
        "hub",
        "social",
        "library",
        "mobile",
        "settings",
        "bots",
        "automations",
        "browser",
        "files",
    ]
}

/// Strict read-only tool allowlist available during a `bots.ask` beside-the-queue turn,
/// derived directly from the unified action catalog.
pub fn ask_read_only_tools() -> Vec<String> {
    catalog()
        .iter()
        .filter(|spec| spec.ask_read_only)
        .map(ActionSpec::full_name)
        .collect()
}

/// All window-executed actions (`app.*`, `theme.*`, `preview.*`) in catalog order.
pub fn window_action_specs() -> Vec<&'static ActionSpec> {
    catalog()
        .iter()
        .filter(|spec| spec.window_executable())
        .collect()
}

/// Helper to construct an `ActionSpec` with concise defaults for optional flags.
#[allow(clippy::too_many_arguments)]
const fn spec(
    id: ActionId,
    domain: &'static str,
    action: &'static str,
    title: &'static str,
    summary: &'static str,
    safety: ActionSafety,
    idempotent: bool,
    read_sensitivity: ReadSensitivity,
    home: ActionHome,
    callers: ActionCallers,
    execution: ActionExecution,
    undo: UndoKind,
    audience: ResultAudience,
    fixed_limit: FixedLimit,
    allowed_fields: &'static [&'static str],
    required_fields: &'static [&'static str],
    card_covered: bool,
    permission: Permission,
) -> ActionSpec {
    ActionSpec {
        id,
        domain,
        action,
        title,
        summary,
        safety,
        idempotent,
        read_sensitivity,
        home,
        callers,
        execution,
        undo,
        audience,
        fixed_limit,
        allowed_fields,
        required_fields,
        card_covered,
        ask_read_only: false,
        permission,
        starts_more: false,
        private_rule: false,
    }
}

/// A row for a tool on the owner's own screen, which Bots don't get. The owner's permit may hold it back. They need no page's permission, so the mode of the run
/// counts for every one that acts.
const fn on_screen(
    id: ComputerAction,
    action: &'static str,
    title: &'static str,
    summary: &'static str,
    safety: ActionSafety,
    shows_screen: bool,
    allowed_fields: &'static [&'static str],
    required_fields: &'static [&'static str],
) -> ActionSpec {
    spec(
        ActionId::Computer(id),
        "computer",
        action,
        title,
        summary,
        safety,
        matches!(safety, ActionSafety::Read),
        if shows_screen {
            ReadSensitivity::Private
        } else {
            ReadSensitivity::Public
        },
        ActionHome::Window,
        ActionCallers::ChatOnly,
        ActionExecution::DesktopApp,
        UndoKind::None,
        ResultAudience::OwnerOnly,
        FixedLimit::None,
        allowed_fields,
        required_fields,
        false,
        Permission::None,
    )
}

impl ActionSpec {
    const fn ask_ro(mut self) -> Self {
        self.ask_read_only = true;
        self
    }

    const fn priv_rule(mut self) -> Self {
        self.private_rule = true;
        self
    }

    const fn starts_more_flag(mut self) -> Self {
        self.starts_more = true;
        self
    }
}

/// Every command: the ones written here, and the newer ones in `more/`.
pub fn catalog() -> &'static [ActionSpec] {
    static ALL: LazyLock<Vec<ActionSpec>> =
        LazyLock::new(|| CATALOG.iter().chain(more::all()).cloned().collect());
    &ALL
}

const CATALOG: &[ActionSpec] = {
    use crate::tools::permits::Page::{
        Bots, Calendar, Hub, Library, Memory, MyWork, Settings, Social, Tasks, Work,
    };
    use ActionCallers::*;
    use ActionExecution::{DesktopApp, Disallowed, HostBrowser, HostLocal, HostServer};
    use ActionHome::{Browser, Host};
    use ActionId::*;
    use ActionSafety::*;
    use FixedLimit as FL;
    use Permission as Perm;
    use ReadSensitivity::*;
    use ResultAudience::*;
    use UndoKind as U;

    &[
        // --- SPACES ---
        spec(SpacesList, "spaces", "list", "List Spaces", "List every Space the owner belongs to (IDs and names for channels, tasks, and Library)", Read, true, Public, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::None),
        spec(SpacesInfo, "spaces", "info", "Get Space details", "Get details and metadata for one Space", Read, true, Public, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId"], &["spaceId"], true, Perm::None),
        spec(SpacesChannelsList, "spaces", "channels_list", "List chat channels", "List chat channels and categories in a Space including general", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId"], &["spaceId"], true, Perm::Rule(Social, READ)),
        spec(SpacesChannelCreate, "spaces", "channel_create", "Create chat channel", "Create a new chat channel in a Space", Write, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "title", "kind", "categoryId"], &["spaceId", "title"], false, Perm::Rule(Social, "organize")),
        spec(SpacesChannelUpdate, "spaces", "channel_update", "Rename chat channel", "Rename or update a chat channel in a Space", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "channelId", "title"], &["spaceId", "channelId", "title"], false, Perm::Rule(Social, "organize")),
        spec(SpacesCategoryCreate, "spaces", "category_create", "Create channel category", "Create a channel category group in a Space (cannot be undone by an agent; only a person can delete a category)", Write, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "name", "requestId"], &["spaceId", "name"], false, Perm::Rule(Social, "organize")),
        spec(SpacesCategoryUpdate, "spaces", "category_update", "Update channel category", "Rename or reorder a channel category group in a Space", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "categoryId", "name", "afterId", "requestId"], &["spaceId", "categoryId"], false, Perm::Rule(Social, "organize")),
        spec(SpacesMessagesRead, "spaces", "messages_read", "Read channel messages", "Read the newest messages of a channel, or the ones before a message", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "channelId", "before", "limit"], &["spaceId", "channelId"], true, Perm::Rule(Social, READ)),
        spec(SpacesThreadRead, "spaces", "thread_read", "Read message thread replies", "Read replies in a chat message thread", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "channelId", "threadRootId", "before", "limit"], &["spaceId", "threadRootId"], true, Perm::Rule(Social, READ)),
        spec(SpacesMessagesSearch, "spaces", "messages_search", "Search channel messages", "Search chat messages and conversations across a Space", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "query", "channelId", "limit"], &["spaceId", "query"], true, Perm::Rule(Social, READ)),
        spec(SpacesMessageSend, "spaces", "message_send", "Send channel message", "Post a chat message or a reply in a Space channel as the owner.", Admin, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::Speaks, &["spaceId", "channelId", "text", "replyToMessageId", "threadRootId"], &["spaceId", "channelId", "text"], false, Perm::Rule(Social, READ)),
        spec(SpacesMessageEdit, "spaces", "message_edit", "Edit channel message", "Edit a chat message in a channel", Admin, true, Public, Host, Both, HostServer, U::EarlierVersion, SpaceMembers, FL::Speaks, &["spaceId", "channelId", "messageId", "text"], &["spaceId", "messageId", "text"], false, Perm::Rule(Social, READ)),
        spec(SpacesInviteCreate, "spaces", "invite_create", "Invite member to Space", "Invite someone to a Space by email or by username", Admin, false, Public, Host, Both, HostServer, U::ReverseAction, External, FL::Speaks, &["spaceId", "email", "username"], &["spaceId"], false, Perm::Rule(Social, READ)),
        spec(SpacesMembersList, "spaces", "members_list", "List Space members", "List people and teammates who are members of a Space", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId"], &["spaceId"], true, Perm::Rule(Social, READ)),
        spec(SpacesRolesList, "spaces", "roles_list", "List Space roles", "List member roles and permissions in a Space", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId"], &["spaceId"], true, Perm::Rule(Social, READ)),
        spec(SpacesReact, "spaces", "react", "React to message", "Add an emoji reaction to a chat message", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::Speaks, &["spaceId", "channelId", "messageId", "emoji"], &["spaceId", "messageId", "emoji"], false, Perm::Rule(Social, READ)),
        spec(SpacesPin, "spaces", "pin", "Pin or unpin message", "Pin or unpin a chat message in a channel", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "channelId", "messageId", "pinned"], &["spaceId", "messageId", "pinned"], false, Perm::Rule(Social, "organize")),
        spec(SpacesMarkRead, "spaces", "mark_read", "Mark channel read", "Mark a chat channel as read for the owner", Write, true, Public, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "channelId", "seq"], &["spaceId", "channelId"], true, Perm::Rule(Social, "organize")),
        spec(SpacesDelete, "spaces", "delete", "Delete Space", "Delete a Space with everything in it, when the owner of this run owns it. The owner looks at it first. name is the exact name of the Space", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "name"], &["spaceId", "name"], false, Perm::Rule(Social, "organize")),
        spec(SpacesRename, "spaces", "rename", "Rename Space", "Give a Space another name", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "name"], &["spaceId", "name"], false, Perm::Rule(Social, "organize")),
        spec(SpacesChannelArchive, "spaces", "channel_archive", "Archive channel", "Archive a chat channel, or with archived false bring it back", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "channelId", "archived"], &["spaceId", "channelId", "archived"], false, Perm::Rule(Social, "organize")),
        spec(SpacesChannelDelete, "spaces", "channel_delete", "Delete channel", "Delete a chat channel with its messages for good. The owner looks at it first. Archiving keeps it", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "channelId"], &["spaceId", "channelId"], false, Perm::Rule(Social, "organize")),
        spec(SpacesCategoryDelete, "spaces", "category_delete", "Delete channel category", "Delete a channel category. Its channels stay", Write, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "categoryId"], &["spaceId", "categoryId"], false, Perm::Rule(Social, "organize")),
        spec(SpacesMessageDelete, "spaces", "message_delete", "Delete channel message", "Delete a chat message for good. The owner looks at it first", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "channelId", "messageId"], &["spaceId", "channelId", "messageId"], false, Perm::Rule(Social, "organize")),
        spec(SpacesMemberRemove, "spaces", "member_remove", "Remove member from Space", "Take someone out of a Space. The owner looks at it first", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "userId"], &["spaceId", "userId"], false, Perm::Rule(Social, "organize")),
        spec(SpacesMemberBan, "spaces", "member_ban", "Ban or unban member", "Keep someone out of a Space, or let them back in", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "op", "userId", "reason"], &["spaceId", "op", "userId"], false, Perm::Rule(Social, "organize")),
        spec(SpacesMemberTimeout, "spaces", "member_timeout", "Time out member", "Let a member of a Space only read for a while", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "userId", "timeoutSeconds", "reason"], &["spaceId", "userId", "timeoutSeconds"], false, Perm::Rule(Social, "organize")),
        spec(SpacesMemberRoles, "spaces", "member_roles", "Set member roles", "Set every role a member of a Space has", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "userId", "roleIds"], &["spaceId", "userId", "roleIds"], false, Perm::Rule(Social, "organize")),
        spec(SpacesRoleSave, "spaces", "role_save", "Create or change role", "Create a role of a Space, or change the one roleId names", Write, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "roleId", "name", "color", "permissions"], &["spaceId"], false, Perm::Rule(Social, "organize")),
        spec(SpacesRoleDelete, "spaces", "role_delete", "Delete role", "Delete a role of a Space for good. The owner looks at it first", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "roleId"], &["spaceId", "roleId"], false, Perm::Rule(Social, "organize")),
        spec(SpacesInviteRevoke, "spaces", "invite_revoke", "Take back an invitation", "Take back an invitation to a Space that nobody answered", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "inviteId"], &["spaceId", "inviteId"], false, Perm::Rule(Social, "organize")),

        // --- TEAMS, THEIR TASKS AND THE PROJECTS THEY SHARE ---
        spec(TeamsList, "teams", "list", "List teams", "List teams in a Space for organizing tasks and tickets", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId"], &["spaceId"], true, Perm::Rule(Tasks, READ)).ask_ro(),
        spec(TeamsGet, "teams", "get", "Get team details", "Get details and members for a team in a Space", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "teamId"], &["spaceId", "teamId"], true, Perm::Rule(Tasks, READ)).ask_ro(),
        spec(TeamsCreate, "teams", "create", "Create team", "Create a new team in a Space", Write, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "name", "key", "description"], &["spaceId", "name"], false, Perm::Rule(Tasks, "organize")),
        spec(TeamsUpdate, "teams", "update", "Update team", "Rename, update, or archive a team", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "teamId", "name", "archived"], &["spaceId", "teamId"], false, Perm::Rule(Tasks, "organize")),
        spec(TeamsSetupGet, "teams", "setup_get", "Get team board setup", "Get a team's columns, custom fields, task labels and cycles, with the IDs other tools take", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "teamId"], &["spaceId", "teamId"], true, Perm::Rule(Tasks, READ)),
        spec(TeamsSetupUpdate, "teams", "setup_update", "Update team board setup", "Change a team's columns or custom fields. Read them with teams_setup_get first and send the whole list back", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "teamId", "columns", "fields"], &["spaceId", "teamId"], false, Perm::Rule(Tasks, "organize")),
        spec(TeamsTaskList, "teams", "task_list", "List tasks and todos", "List a Space's open tasks, narrowed to a team, a project, a cycle, a person or a status. Closed and archived ones come when asked for", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "teamId", "projectId", "cycleId", "status", "assigneeUserId", "archived", "cursor", "limit"], &["spaceId"], true, Perm::Rule(Tasks, READ)).ask_ro(),
        spec(TeamsTaskGet, "teams", "task_get", "Get task details", "Read full details, comments, links, and attachments for one task or ticket", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "taskId"], &["spaceId", "taskId"], true, Perm::Rule(Tasks, READ)).ask_ro(),
        spec(TeamsTaskSearch, "teams", "task_search", "Search tasks and tickets", "Search tasks, tickets, and todos across a Space or team", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "query", "teamId", "limit"], &["spaceId", "query"], true, Perm::Rule(Tasks, READ)).ask_ro(),
        spec(TeamsTaskCreate, "teams", "task_create", "Create task or todo", "Create a new task, ticket, or todo in a team (status: triage, backlog, todo, in_progress, in_review, done, canceled)", Write, false, Public, Host, Both, HostServer, U::Trash, SpaceMembers, FL::None, &["spaceId", "teamId", "title", "description", "status", "priority", "assigneeUserId", "startOn", "dueOn", "columnId", "parentTaskId", "projectId", "milestoneId", "cycleId", "estimate", "labelIds", "fields", "requestId"], &["spaceId", "teamId", "title"], true, Perm::Rule(Tasks, "create")),
        spec(TeamsTaskUpdate, "teams", "task_update", "Update task or ticket", "Update a task, ticket, or todo (status, due date, priority, assignee, title, description, project, milestone, cycle, estimate, archive)", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "taskId", "revision", "title", "description", "status", "priority", "assigneeUserId", "startOn", "dueOn", "columnId", "parentTaskId", "projectId", "milestoneId", "cycleId", "estimate", "labelIds", "fields", "archived"], &["spaceId", "taskId"], true, Perm::Rule(Tasks, "edit")),
        spec(TeamsTaskMove, "teams", "task_move", "Move task column", "Move a task to another team, or to another column or place in its own team", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "taskId", "teamId", "status", "columnId", "afterTaskId"], &["spaceId", "taskId"], true, Perm::Rule(Tasks, "edit")),
        spec(TeamsTaskDuplicate, "teams", "task_duplicate", "Duplicate task", "Clone or duplicate an existing task or ticket", Write, false, Public, Host, Both, HostServer, U::Trash, SpaceMembers, FL::None, &["spaceId", "taskId", "title"], &["spaceId", "taskId"], true, Perm::Rule(Tasks, "create")),
        spec(TeamsTaskCommentAdd, "teams", "task_comment_add", "Comment on task", "Post a comment on a task or ticket as the owner", Admin, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::Speaks, &["spaceId", "taskId", "body", "requestId"], &["spaceId", "taskId", "body"], false, Perm::Rule(Tasks, READ)),
        spec(TeamsCommentEdit, "teams", "comment_edit", "Edit own task comment", "Edit a task comment that this agent itself wrote (never edits another person's or another agent's comment)", Admin, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::Speaks, &["spaceId", "commentId", "body", "taskId", "requestId"], &["spaceId", "commentId", "body"], false, Perm::Rule(Tasks, "edit")),
        spec(TeamsCommentDelete, "teams", "comment_delete", "Delete task comment", "Delete a comment on a task for good. The owner looks at it first", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "taskId", "commentId"], &["spaceId", "taskId", "commentId"], false, Perm::Rule(Tasks, "edit")),
        spec(TeamsTaskAttach, "teams", "task_attach", "Attach file to task", "Upload and attach a file this run made to a task or ticket (cannot be undone by an agent; only a person can remove a task attachment)", Write, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "taskId", "path", "name", "mime", "content", "contentBase64", "attachmentIds", "requestId"], &["spaceId", "taskId"], true, Perm::Rule(Tasks, "edit")),
        spec(TeamsTaskLinkAdd, "teams", "task_link_add", "Add URL link to task", "Attach an external URL or reference link to a task or ticket", Write, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "taskId", "url", "title"], &["spaceId", "taskId", "url"], true, Perm::Rule(Tasks, "edit")),
        spec(TeamsTaskRelationAdd, "teams", "task_relation_add", "Link related tasks", "Add a dependency or relation between two tasks (blocks, blocked_by, related, duplicate, duplicated_by)", Write, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "taskId", "relatedTaskId", "kind"], &["spaceId", "taskId", "relatedTaskId", "kind"], true, Perm::Rule(Tasks, "edit")),
        spec(TeamsLabelManage, "teams", "label_manage", "Manage task labels", "Create or change a task label of a Space. teams_task_update puts labels on a task with labelIds", Write, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "op", "labelId", "name", "tone"], &["spaceId", "op"], false, Perm::Rule(Tasks, "organize")),
        spec(TeamsLabelDelete, "teams", "label_delete", "Delete task label", "Delete a task label of a Space, and take it off every task. The owner looks at it first", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "labelId"], &["spaceId", "labelId"], false, Perm::Rule(Tasks, "organize")),
        spec(TeamsTaskDelete, "teams", "task_delete", "Delete task", "Delete a task for good. The owner looks at it first. Archiving keeps it", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "taskId"], &["spaceId", "taskId"], false, Perm::Rule(Tasks, "organize")),
        spec(TeamsDelete, "teams", "delete", "Delete team", "Delete a team with its tasks for good. The owner looks at it first. Archiving keeps it", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "teamId"], &["spaceId", "teamId"], false, Perm::Rule(Tasks, "organize")),
        spec(TeamsProjectList, "teams", "project_list", "List team projects", "List shared team projects and roadmaps in a Space", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId"], &["spaceId"], true, Perm::Rule(Tasks, READ)).ask_ro(),
        spec(TeamsProjectGet, "teams", "project_get", "Get team project details", "Read a team project with its description, milestones, updates, and resources", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "projectId"], &["spaceId", "projectId"], true, Perm::Rule(Tasks, READ)).ask_ro(),
        spec(TeamsProjectCreate, "teams", "project_create", "Create team project", "Create a new team project (status: backlog, planned, in_progress, completed, canceled)", Write, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "name", "teamIds", "summary", "description", "status", "priority", "leadUserId", "startOn", "targetOn", "milestones"], &["spaceId", "name", "teamIds"], false, Perm::Rule(Tasks, "create")),
        spec(TeamsProjectUpdate, "teams", "project_update", "Update team project", "Update or archive a team project (name, summary, description, status, priority, lead, teams, target dates)", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "projectId", "revision", "name", "teamIds", "summary", "description", "status", "priority", "leadUserId", "startOn", "targetOn", "milestones", "archived"], &["spaceId", "projectId"], false, Perm::Rule(Tasks, "edit")),
        spec(TeamsProjectUpdateAdd, "teams", "project_update_add", "Post project status update", "Post a status update on a team project as the owner (health: on_track, at_risk, off_track)", Admin, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::Speaks, &["spaceId", "projectId", "health", "body"], &["spaceId", "projectId", "health", "body"], false, Perm::Rule(Tasks, READ)),
        spec(TeamsProjectDelete, "teams", "project_delete", "Delete team project", "Delete a project for good. The owner looks at it first. Archiving keeps it", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "projectId"], &["spaceId", "projectId"], false, Perm::Rule(Tasks, "organize")),

        // --- LIBRARY ---
        spec(LibraryList, "library", "list", "List Library files", "List files, documents, spreadsheets, slides, and notebooks in a Space Library", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "cursor", "limit"], &["spaceId"], true, Perm::Rule(Library, READ)),
        spec(LibraryGet, "library", "get", "Get Library file info", "Get metadata and current version for a file in a Space Library", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(LibraryRead, "library", "read", "Read Library file", "Read the contents of a file in a Space Library", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId", "version"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(LibrarySave, "library", "save", "Save or upload Library file", "Save a file in a Space's Library, or a new version of one that is there. A new file is private to the owner unless it goes into a shared notebook", Write, false, Public, Host, Both, HostServer, U::EarlierVersion, SpaceMembers, FL::None, &["spaceId", "artifactId", "name", "mime", "content", "contentBase64", "path", "baseVersion", "notebookId"], &["spaceId"], false, Perm::LibrarySave),
        spec(LibraryRename, "library", "rename", "Rename Library file", "Rename a file or document in a Space Library", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "artifactId", "name"], &["spaceId", "artifactId", "name"], false, Perm::Rule(Library, "organize")),
        spec(LibraryVersionsList, "library", "versions_list", "List Library file versions", "List saved version history for a Library file", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(LibraryVersionRestore, "library", "version_restore", "Restore Library file version", "Restore an earlier saved version of a Library file", Write, true, Public, Host, Both, HostServer, U::EarlierVersion, SpaceMembers, FL::None, &["spaceId", "artifactId", "version"], &["spaceId", "artifactId", "version"], false, Perm::Rule(Library, "organize")),
        spec(LibraryCommentsList, "library", "comments_list", "List document and canvas comments", "List comment threads on a Library page, document, sheet, slide, canvas, or HTML artifact (optionally mirroring open threads into .misty/comments/)", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId", "status", "limit", "mirrorToWorkspace"], &["spaceId"], true, Perm::Rule(Library, READ)),
        spec(LibraryCommentsReply, "library", "comments_reply", "Reply to a document comment", "Post a reply on a Space Library artifact comment thread as the owner", Admin, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::Speaks, &["spaceId", "threadId", "body", "mentions", "requestId"], &["spaceId", "threadId", "body"], false, Perm::Rule(Library, "edit")),
        spec(LibraryCommentsResolve, "library", "comments_resolve", "Resolve or reopen a document comment", "Mark a Space Library artifact comment thread resolved or open", Write, true, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "threadId", "resolved", "status"], &["spaceId", "threadId"], true, Perm::Rule(Library, "edit")),
        spec(LibraryCommentsDelete, "library", "comments_delete", "Delete a document comment", "Delete a comment thread on a Space Library file for good. The owner looks at it first. Resolving keeps it", Destructive, false, Public, Host, Both, HostServer, U::None, SpaceMembers, FL::None, &["spaceId", "threadId"], &["spaceId", "threadId"], false, Perm::Rule(Library, "edit")),
        spec(LibraryDelete, "library", "delete", "Move Library file to Trash", "Move a file or page of a Space Library to its Trash, where it can be restored", Write, true, Public, Host, Both, HostServer, U::Trash, SpaceMembers, FL::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], false, Perm::Rule(Library, "organize")),

        // --- MEMORY AS FILES (M3) ---
        spec(MemoryRecall, "memory", "recall", "Search and recall memory", "Search everything Misty remembers: saved facts, past chats and jobs, notes, and how-tos (returns one line each with an ID)", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["query", "limit"], &["query"], true, Perm::Rule(Memory, READ)).ask_ro().priv_rule(),
        spec(MemoryOpen, "memory", "open", "Open memory item", "Read one memory in full by the ID memory_recall gave: a fact with its sources, a past chat, or a how-to guide", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["id"], &["id"], true, Perm::Rule(Memory, READ)).ask_ro().priv_rule(),
        spec(MemoryRemember, "memory", "remember", "Remember fact or how-to", "Save one short fact to the owner's private memory (`subjects` names who or what it is about; `replacesId` replaces an older fact; with `title`, proposes a how-to)", Write, false, Public, Host, Both, HostServer, U::ReverseAction, OwnerOnly, FL::None, &["text", "subjects", "replacesId", "title"], &["text"], true, Perm::ServerOnly(Memory, READ)),
        spec(MemoryForget, "memory", "forget", "Forget memory item", "Forget or remove one of the owner's remembered facts or how-tos by ID (kept in Trash for 30 days)", Write, true, Public, Host, Both, HostServer, U::Trash, OwnerOnly, FL::None, &["id"], &["id"], true, Perm::Rule(Memory, "forget")),

        // --- CALENDAR (M7) ---
        spec(CalendarRead, "calendar", "read", "Read calendar events", "Read the owner's private calendar events, meetings, due items, work sessions, usable hours, and shortfalls", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["from", "to"], &["from", "to"], true, Perm::Rule(Calendar, READ)).ask_ro().priv_rule(),
        spec(CalendarAvailability, "calendar", "availability", "Find free calendar slots", "Find free usable time slots and meeting availability in the owner's calendar", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["from", "to", "minMinutes"], &["from", "to"], true, Perm::Rule(Calendar, READ)).ask_ro().priv_rule(),
        spec(CalendarChange, "calendar", "change", "Schedule or update calendar", "Create or update work sessions and due items on the owner's calendar, or propose meeting/event suggestions. Each result has a change_id to take it back with", Write, false, Public, Host, Both, HostServer, U::ReverseAction, OwnerOnly, FL::None, &["note", "items", "requestId"], &["items"], true, Perm::Rule(Calendar, "plan")).priv_rule(),
        spec(CalendarUndo, "calendar", "undo", "Undo calendar change", "Take back a calendar change you made, by the change_id from calendar_change", Write, true, Public, Host, Both, HostServer, U::ReverseAction, OwnerOnly, FL::None, &["changeId"], &["changeId"], true, Perm::Rule(Calendar, "plan")).priv_rule(),

        // --- PAGES (Owner-only private pages, M5/M8) ---
        spec(PagesList, "pages", "list", "List private notes and pages", "List the owner's private Markdown notes and pages", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["botId", "limit"], &[], true, Perm::Rule(Bots, READ)).priv_rule(),
        spec(PagesGet, "pages", "get", "Read private note or page", "Read one private Markdown note or page by pageId", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["pageId"], &["pageId"], true, Perm::Rule(Bots, READ)).priv_rule(),
        spec(PagesCreate, "pages", "create", "Create private note or page", "Create a private Markdown note or page attached to a Bot report or calendar session", Write, false, Public, Host, Both, HostServer, U::Trash, OwnerOnly, FL::None, &["title", "body", "sources", "notChecked", "calendarEventId", "origin", "sourceDetail"], &["title", "body"], true, Perm::Rule(Bots, "notes")).priv_rule(),
        spec(PagesUpdate, "pages", "update", "Update private note or page", "Update the title or Markdown body of a private note or page", Write, true, Public, Host, Both, HostServer, U::EarlierVersion, OwnerOnly, FL::None, &["pageId", "title", "body", "sources", "notChecked", "revision"], &["pageId", "revision"], true, Perm::Rule(Bots, "notes")).priv_rule(),
        spec(PagesTrash, "pages", "trash", "Trash private note or page", "Move a private note or page to Trash (undo with pages_restore)", Write, true, Public, Host, Both, HostServer, U::Trash, OwnerOnly, FL::None, &["pageId"], &["pageId"], true, Perm::Rule(Bots, "notes")).priv_rule(),
        spec(PagesRestore, "pages", "restore", "Restore private note or page", "Restore a trashed private note or page (undoes pages_trash)", Write, true, Public, Host, Both, HostServer, U::ReverseAction, OwnerOnly, FL::None, &["pageId", "requestId"], &["pageId"], true, Perm::Rule(Bots, "notes")).priv_rule(),
        spec(PagesAddToLibrary, "pages", "add_to_library", "Publish note to Space Library", "Publish a private note or page into a shared Space Library", Admin, false, Public, Host, Both, HostServer, U::ReverseAction, SpaceMembers, FL::Speaks, &["pageId", "spaceId", "name"], &["pageId", "spaceId"], false, Perm::Rule(Library, "create")),

        // --- BOTS & BOT-TO-BOT (M4/M5/M11) ---
        spec(BotsList, "bots", "list", "List Bots", "List owner's Bots and capabilities", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::Rule(Bots, READ)),
        spec(BotsGet, "bots", "get", "Get Bot details", "Get a Bot's card summary and recent job reports", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["botId"], &["botId"], true, Perm::Rule(Bots, READ)),
        spec(BotsAsk, "bots", "ask", "Ask another Bot", "Ask another Bot a read-only question (runs beside its queue; never asks user)", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["toBotId", "question"], &["toBotId", "question"], true, Perm::Rule(Bots, "ask_bots")),
        spec(BotsDelegate, "bots", "delegate", "Delegate to Bot", "Give a job to another of the owner's Bots. It asks first when you read outside text and that Bot can do more than you", Write, false, Public, Host, Both, HostServer, U::ReverseAction, OwnerOnly, FL::None, &["toBotId", "prompt", "spaceIds"], &["toBotId", "prompt"], true, Perm::Rule(Bots, "ask_bots")).starts_more_flag(),
        spec(BotsJobHistory, "bots", "job_history", "Read Bot job history", "Read an older job report or reply (imports its taint labels)", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["botId", "jobId", "limit"], &["botId"], true, Perm::Rule(Bots, READ)).ask_ro().priv_rule(),
        spec(BotsUpdatePermissions, "bots", "update_permissions", "Update Bot permissions", "Change a Bot's permissions or limits (prohibited for agents)", Admin, false, Public, Host, Both, Disallowed, U::None, OwnerOnly, FL::Never, &["botId"], &["botId"], false, Perm::None),
        spec(BotsPropose, "bots", "propose", "Propose new Bot", "Suggest a new Bot for work none of the owner's Bots fits. Nothing is made until the owner confirms", Write, false, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["name", "job", "why"], &["name", "job", "why"], true, Perm::None),
        spec(BotsUpdateSelf, "bots", "update_self", "Update own Bot profile", "Change your own name, job or manner when your owner asks for it. They can undo it", Write, true, Public, Host, BotOnly, HostLocal, U::EarlierVersion, OwnerOnly, FL::None, &["name", "job", "manner"], &[], true, Perm::None),
        spec(BotsChecklist, "bots", "checklist", "Update job checklist", "Keep this job's checklist: what has to be true at the end. Mark an item done with the factIds that prove it, or skip it and say why. An item you leave out stays as it is", Write, true, Public, Host, BotOnly, HostLocal, U::None, OwnerOnly, FL::None, &["items"], &["items"], true, Perm::None),

        // --- PROPOSALS & SECRETS ---
        spec(ProposalsCreate, "proposals", "create", "Propose a change for approval", "Propose a trigger, MCP connector, skill change, or dashboard metric as an approval card. Enforces Skill Store governance (Frozen blocks skill changes, Supervised queues for owner approval, Self-evolving applies skill changes with history)", Write, false, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["kind", "title", "summary", "diffPreview", "payload"], &["kind", "title", "summary"], true, Perm::None),
        spec(SecretsRequest, "secrets", "request", "Request a secret securely", "Ask the owner to seal a secret in this computer's local vault via a masked card. The value never enters chat or logs", Write, false, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["secretName", "reason", "allowedDomains"], &["secretName", "reason"], true, Perm::None),
        spec(SecretsHttp, "secrets", "http", "Make a secret-brokered HTTP request", "Send an outbound HTTP/HTTPS request from this computer using a vault secret injected into an HTTP header without exposing the secret value. Enforces secret allowed domains and public-address checks", Write, false, Outside, Host, ChatOnly, HostLocal, U::None, External, FL::None, &["secretName", "url", "method", "headers", "body", "headerName", "headerPrefix"], &["secretName", "url"], true, Perm::None),

        // --- PERMITS ---
        spec(PermissionsRead, "permissions", "read", "Read permit", "Read what you may do on a page. Misty checks every call by itself, so read it only when a refusal says to or the person asks. Call with no page to see where you are (Spaces, computer, owner, pages and what asks). Pages of a Space (social, tasks, library, work) need its spaceId. The owner's own pages are my_work, bots, calendar, hub and settings", Read, true, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["page", "spaceId"], &[], true, Perm::None).ask_ro(),

        // --- PROJECTS AND THE AGENTS STARTED ON THEM ---
        spec(ProjectsList, "projects", "list", "List project folders", "List the project folders on this computer and whether you may already work in them", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::Rule(MyWork, READ)),
        spec(ProjectsSearch, "projects", "search", "Search project files", "Search a project's files for text. Files that git ignores are left out. A Bot searches its own copy once it has one", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["projectId", "query", "path", "limit"], &["projectId", "query"], true, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(AgentsList, "agents", "list", "List coding agents", "List the coding agents on this computer with what each is good at, and the ones this conversation started", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::None),
        spec(AgentsStart, "agents", "start", "Start coding agents", "Start up to 6 coding agents on parts of a big job, in this folder, another folder, or another of the owner's online computers. Each works as its own chat and goes on after your reply", Write, false, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["tasks"], &["tasks"], true, Perm::Rule(MyWork, "start_agents")).starts_more_flag(),
        spec(AgentsWait, "agents", "wait", "Wait for coding agents", "Wait up to a minute for the agents this conversation started and read what they did. Call it again until all_finished is true, or finish your reply and let them work", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["taskId"], &[], true, Perm::None),
        spec(AgentsMessage, "agents", "message", "Message a started agent", "Send a private note or follow-up to a local worker started in this conversation", Write, false, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["to", "body", "followUp", "run", "requestId"], &["to", "body"], false, Perm::None),
        spec(AgentsSendMessage, "agents", "send_message", "Message any of your agents", "Send a message to any other active chat or agent owned by the same owner, locally or across the owner's confirmed computers, optionally waiting for a reply", Write, false, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["targetConversationId", "targetAgentId", "targetDeviceId", "targetLabel", "body", "waitForReply", "timeoutSecs", "replyToId", "requestId"], &["body"], true, Perm::None),
        spec(AgentsStop, "agents", "stop", "Stop a started agent", "Ask the owner to stop one live agent started by this run", Destructive, false, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["taskId"], &["taskId"], false, Perm::None),

        // --- AUTOMATIONS (local workflows on this computer) ---
        spec(AutomationsList, "automations", "list", "List Bot automations", "List scheduled Bot workflows in Automations on this computer", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["botId"], &[], true, Perm::Rule(Bots, READ)),
        spec(AutomationsGet, "automations", "get", "Get Bot automation", "Get details and recent run history for one Bot workflow in Automations", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["automationId"], &["automationId"], true, Perm::Rule(Bots, READ)),
        spec(AutomationsSave, "automations", "save", "Create or update Bot automation", "Create or update a scheduled Bot workflow in Automations on this computer", Write, false, Public, Host, Both, HostLocal, U::ReverseAction, OwnerOnly, FL::None, &["automationId", "botId", "name", "cronExpr", "timezone", "prompt"], &["botId", "name", "cronExpr", "prompt"], false, Perm::Rule(Bots, "schedules")).starts_more_flag(),
        spec(AutomationsSetEnabled, "automations", "set_enabled", "Enable or pause Bot automation", "Pause or resume a scheduled Bot workflow in Automations", Write, true, Public, Host, Both, HostLocal, U::ReverseAction, OwnerOnly, FL::None, &["automationId", "enabled"], &["automationId", "enabled"], false, Perm::Rule(Bots, "schedules")).starts_more_flag(),
        spec(AutomationsTrash, "automations", "trash", "Delete Bot automation", "Delete a scheduled Bot workflow from Automations on this computer", Write, true, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["automationId"], &["automationId"], false, Perm::Rule(Bots, "schedules")),
        spec(AutomationsRunNow, "automations", "run_now", "Run Bot automation now", "Trigger an immediate run of a scheduled Bot workflow in Automations", Write, false, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["automationId"], &["automationId"], false, Perm::Rule(Bots, "schedules")).starts_more_flag(),
        spec(AutomationsHistory, "automations", "history", "Read automation run history", "Get past runs of a workflow in Automations and how they ended, with the ID of each job it gave a Bot. Read what the Bot said with bots.job_history", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["automationId", "limit"], &["automationId"], true, Perm::Rule(Bots, READ)),

        // --- BROWSER (M8/M14) ---
        spec(BrowserOpen, "browser", "open", "Open webpage in browser", "Open a website in a page of the chat's own, signed out, or on one of a Bot's websites. It opens behind what the owner looks at, and a small live picture shows them the work. `place` shows it to them: in the toolkit beside the chat, on the Browser page, or floating", Read, false, Outside, Browser, Both, HostBrowser, U::None, OwnerOnly, FL::None, &["url", "mode", "tabId", "place"], &["url"], true, Perm::None),
        spec(BrowserClose, "browser", "close", "Close browser tab", "Close an open webpage tab in Misty's browser", Write, true, Public, Browser, Both, HostBrowser, U::None, OwnerOnly, FL::None, &["tabId"], &["tabId"], true, Perm::None),
        spec(BrowserRead, "browser", "read", "Read webpage text", "Read visible text, headings, and links from an open browser webpage tab", Read, true, Outside, Browser, Both, HostBrowser, U::None, OwnerOnly, FL::None, &["tabId", "selector"], &["tabId"], true, Perm::None),
        spec(BrowserSnapshot, "browser", "snapshot", "Snapshot webpage DOM", "Take a structured accessibility and DOM snapshot of an open browser webpage", Read, true, Outside, Browser, Both, HostBrowser, U::None, OwnerOnly, FL::None, &["tabId"], &["tabId"], true, Perm::None),
        spec(BrowserFind, "browser", "find", "Find on webpage", "Search for text or elements on an open browser webpage", Read, true, Outside, Browser, Both, HostBrowser, U::None, OwnerOnly, FL::None, &["tabId", "query"], &["tabId", "query"], true, Perm::None),
        spec(BrowserScroll, "browser", "scroll", "Scroll webpage", "Scroll an open browser webpage tab up or down", Read, false, Outside, Browser, Both, HostBrowser, U::None, OwnerOnly, FL::None, &["tabId", "deltaY"], &["tabId", "deltaY"], true, Perm::None),
        spec(BrowserVisual, "browser", "visual", "Take webpage screenshot", "Take a picture of what a webpage shows now, of the whole page with `fullPage`, or of one element with `selector`. `labels` writes the refs to click on it. `view` in the answer is the size that browser_mouse counts in", Read, true, Outside, Browser, Both, HostBrowser, U::None, OwnerOnly, FL::None, &["tabId", "selector", "fullPage", "labels"], &["tabId"], true, Perm::None),
        spec(BrowserWait, "browser", "wait", "Wait for webpage load", "Wait until a webpage has loaded, or shows an element or some words, or is at an address. What you name together has to hold together", Read, true, Outside, Browser, Both, HostBrowser, U::None, OwnerOnly, FL::None, &["tabId", "selector", "text", "url", "state", "timeoutMs"], &["tabId"], true, Perm::None),
        spec(BrowserPdf, "browser", "pdf", "Save webpage as PDF", "Save a PDF snapshot of the current browser webpage into the run folder", Write, false, Outside, Browser, Both, HostBrowser, U::Trash, OwnerOnly, FL::None, &["tabId", "filename"], &["tabId"], true, Perm::None),
        spec(BrowserDownloadsList, "browser", "downloads_list", "List browser downloads", "List files and documents downloaded in the browser during this run", Read, true, Private, Browser, Both, HostBrowser, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::None),
        spec(BrowserSearch, "browser", "search", "Search the web", "Search the open web for websites and pages (signed out)", Read, true, Outside, Browser, Both, HostBrowser, U::None, External, FL::None, &["query"], &["query"], true, Perm::None),
        spec(BrowserClick, "browser", "click", "Click webpage element", "Click a button or link on a webpage, named by a ref from browser_snapshot, a CSS selector or its label. Misty asks the owner before a click that sends, deletes, publishes or pays. A purchase within the limit of their permit goes ahead by itself", Write, false, Outside, Browser, Both, HostBrowser, U::None, External, FL::None, &["tabId", "selector", "label"], &["tabId"], false, Perm::None),
        spec(BrowserType, "browser", "type", "Type on webpage", "Write text in a field of a webpage in place of what it holds, choose from a list, or press a key there. Never for passwords, codes or payment details. Enter in a form counts as sending it", Write, false, Outside, Browser, Both, HostBrowser, U::None, External, FL::None, &["tabId", "selector", "label", "text", "key"], &["tabId"], false, Perm::None),
        spec(BrowserSignIn, "browser", "sign_in", "Request website sign-in", "Ask the owner to sign in to a website themselves (never ask for a password in chat)", Write, false, Public, Host, BotOnly, HostBrowser, U::None, OwnerOnly, FL::None, &["url", "why"], &["url", "why"], true, Perm::None),
        spec(BrowserPay, "browser", "pay", "Pay on website", "Not a way to pay. A checkout is a browser_click, which the owner's permit decides on", Destructive, false, Public, Browser, Both, Disallowed, U::None, External, FL::Never, &[], &[], false, Perm::None),

        // --- LOCKED COMMAND TOOL (M6/M14 — Bot isolated scratch clones only) ---
        spec(CommandClonePrepare, "command", "clone_prepare", "Prepare clean git copy", "Create this job's own clean git clone and working branch before editing files or running commands (never touches the owner's copy)", Write, false, Private, Host, BotOnly, HostLocal, U::Trash, OwnerOnly, FL::None, &["projectId", "baseBranch"], &["projectId"], true, Perm::Rule(MyWork, "commands")),
        spec(CommandRun, "command", "run", "Run locked command", "Run a shell/CLI command inside Misty's OS sandbox on the job's project copy (no network except allowed hosts)", Write, false, Private, Host, BotOnly, HostLocal, U::None, OwnerOnly, FL::None, &["argv", "cwd", "networkHosts", "timeoutSecs"], &["argv"], true, Perm::Rule(MyWork, "commands")),
        spec(CommandInstall, "command", "install", "Install project packages", "Install npm, cargo, pip, or go packages in the job's copy (reaches only exact package registries)", Write, false, Outside, Host, BotOnly, HostLocal, U::None, OwnerOnly, FL::None, &["argv", "cwd"], &["argv"], false, Perm::Rule(MyWork, "commands")),
        spec(CommandTest, "command", "test", "Run project tests", "Run unit or integration tests inside Misty's OS command lock and record the proof result", Read, true, Private, Host, BotOnly, HostLocal, U::None, OwnerOnly, FL::None, &["argv", "cwd", "timeoutSecs"], &["argv"], true, Perm::Rule(MyWork, READ)),
        spec(CommandDiff, "command", "diff", "Show git diff", "Show the git diff of changes made in this job's project copy", Read, true, Private, Host, BotOnly, HostLocal, U::None, OwnerOnly, FL::None, &["cwd"], &[], true, Perm::Rule(MyWork, READ)).priv_rule(),

        // --- FORGE & GIT (M6) ---
        spec(ForgeIssueList, "forge", "issue_list", "List GitHub/GitLab issues", "List issues in the project's GitHub or GitLab repository", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["projectId", "state", "limit"], &["projectId"], true, Perm::Rule(MyWork, READ)),
        spec(ForgeIssueGet, "forge", "issue_get", "Get GitHub/GitLab issue", "Read one issue and its comments from GitHub or GitLab", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["projectId", "number"], &["projectId", "number"], true, Perm::Rule(MyWork, READ)),
        spec(ForgeIssueCreate, "forge", "issue_create", "Create GitHub/GitLab issue", "Open a new repository issue on GitHub or GitLab", Admin, false, Public, Host, Both, HostLocal, U::ReverseAction, External, FL::Speaks, &["projectId", "title", "body"], &["projectId", "title"], false, Perm::Rule(MyWork, READ)),
        spec(ForgeIssueComment, "forge", "issue_comment", "Comment on issue", "Post a comment on a GitHub/GitLab issue. forge_pr_comment is for a pull request", Admin, false, Public, Host, Both, HostLocal, U::ReverseAction, External, FL::Speaks, &["projectId", "number", "body"], &["projectId", "number", "body"], false, Perm::Rule(MyWork, READ)),
        spec(ForgePrList, "forge", "pr_list", "List pull requests (PRs)", "List pull requests or merge requests in the Git repository", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["projectId", "state", "limit"], &["projectId"], true, Perm::Rule(MyWork, READ)),
        spec(ForgePrGet, "forge", "pr_get", "Get pull request (PR)", "Read details, checks, and reviews for one pull request or merge request", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["projectId", "number"], &["projectId", "number"], true, Perm::Rule(MyWork, READ)),
        spec(ForgeBranchPush, "forge", "branch_push", "Push git branch", "Push a non-main git working branch to origin (never pushes main or master)", Write, true, Public, Host, Both, HostLocal, U::ReverseAction, External, FL::None, &["projectId", "branch"], &["projectId", "branch"], false, Perm::Rule(MyWork, "push")),
        spec(ForgePrCreateDraft, "forge", "pr_create_draft", "Open draft pull request (PR)", "Open a draft pull request from a git branch on GitHub or GitLab", Write, false, Public, Host, Both, HostLocal, U::ReverseAction, External, FL::None, &["projectId", "branch", "baseBranch", "title", "body"], &["projectId", "branch", "title"], false, Perm::Rule(MyWork, "push")),
        spec(ForgePrCreate, "forge", "pr_create", "Create pull request (PR)", "Create a pull request from the current git branch", Admin, false, Public, Host, ChatOnly, HostLocal, U::ReverseAction, External, FL::None, &["projectId", "title", "body", "base", "draft"], &["title"], false, Perm::Rule(MyWork, "push")),
        spec(ForgePrReview, "forge", "pr_review", "Review pull request (PR)", "Submit a pull request review (comment, approve, or request changes)", Admin, false, Public, Host, ChatOnly, HostLocal, U::ReverseAction, External, FL::Speaks, &["projectId", "number", "event", "body"], &["number"], false, Perm::Rule(MyWork, READ)),
        spec(ForgePrMerge, "forge", "pr_merge", "Merge pull request (PR)", "Merge a pull request into its base branch (a Bot asks its owner first)", Destructive, false, Public, Host, Both, HostLocal, U::None, External, FL::None, &["projectId", "number", "method"], &["projectId", "number"], false, Perm::Rule(MyWork, "push")),

        // --- WORKTREES & FILES ---
        spec(WorktreeList, "worktree", "list", "List git worktrees", "List git worktrees and branches in a repository", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["projectId"], &[], true, Perm::Rule(MyWork, READ)),
        spec(WorktreeStatus, "worktree", "status", "Get git worktree status", "Check git status and branch for a worktree folder", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["path"], &["path"], true, Perm::Rule(MyWork, READ)),
        spec(WorktreeCreate, "worktree", "create", "Create git worktree", "Create a new git worktree on a new branch", Write, false, Public, Host, Both, HostLocal, U::ReverseAction, OwnerOnly, FL::None, &["projectId", "branch", "path", "base"], &["projectId", "branch"], false, Perm::Rule(MyWork, "worktrees")),
        spec(WorktreeSettle, "worktree", "settle", "Settle git worktree", "Run misty.json settle hooks on a git worktree", Admin, false, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["projectId", "path"], &["path"], false, Perm::Rule(MyWork, "worktrees")),
        spec(WorktreeRemove, "worktree", "remove", "Remove git worktree", "Remove a clean git worktree folder. With force, work that isn't saved in Git waits for the owner", Destructive, false, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["path", "force"], &["path"], false, Perm::Rule(MyWork, "worktrees")),

        spec(FilesPlaces, "files", "places", "List authorized folders", "List the folders the agent may use on this computer", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::Rule(MyWork, READ)),
        spec(FilesList, "files", "list", "List folder files", "List files in an authorized folder", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["path"], &["path"], true, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(FilesSearch, "files", "search", "Search filenames", "Find files and folders whose names contain every word of the query under a folder", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["folder", "query", "limit"], &["folder", "query"], false, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(FilesInfo, "files", "info", "Get file info", "Get metadata and permissions for one item on this device", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["path"], &["path"], false, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(FilesStat, "files", "stat", "Stat file", "Get size, kind, and content hash for one item on this device", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["path"], &["path"], false, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(FilesRead, "files", "read", "Read file", "Read a file from an authorized folder", Read, true, Private, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["path"], &["path"], true, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(FilesGlob, "files", "glob", "Glob files", "Find filenames under one folder matching a glob pattern", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["path", "pattern", "hidden", "gitignore", "limit"], &["path", "pattern"], false, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(FilesGrep, "files", "grep", "Grep file contents", "Find lines matching a regular expression or literal string inside a folder", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["path", "pattern", "literal", "caseInsensitive", "glob", "hidden", "limit"], &["path", "pattern"], false, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(FilesSearchContent, "files", "search_content", "Search file content", "Find lines of text files containing every word of a query", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["query", "folder", "limit"], &["query"], false, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(FilesReveal, "files", "reveal", "Reveal file", "Show one item in Finder or Explorer", Write, true, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["path"], &["path"], false, Perm::Rule(MyWork, "edit_files")),
        spec(FilesCreateFolder, "files", "create_folder", "Create folder", "Create a new folder on this device", Write, false, Public, Host, ChatOnly, HostLocal, U::Trash, OwnerOnly, FL::None, &["path"], &["path"], false, Perm::Rule(MyWork, "edit_files")),
        spec(FilesRename, "files", "rename", "Rename file", "Rename one item in place on this device", Write, true, Public, Host, ChatOnly, HostLocal, U::ReverseAction, OwnerOnly, FL::None, &["path", "name"], &["path", "name"], false, Perm::Rule(MyWork, "edit_files")),
        spec(FilesMove, "files", "move", "Move file", "Move or rename a file", Write, false, Public, Host, Both, HostLocal, U::ReverseAction, OwnerOnly, FL::None, &["from", "to"], &["from", "to"], true, Perm::Rule(MyWork, "edit_files")),
        spec(FilesCopy, "files", "copy", "Copy files", "Copy items into a folder on this device", Write, false, Public, Host, ChatOnly, HostLocal, U::Trash, OwnerOnly, FL::None, &["paths", "to"], &["paths", "to"], false, Perm::Rule(MyWork, "edit_files")),
        spec(FilesWrite, "files", "write", "Write file", "Write a file in an authorized folder (keeps version)", Write, true, Public, Host, Both, HostLocal, U::EarlierVersion, OwnerOnly, FL::None, &["path", "content"], &["path", "content"], true, Perm::Rule(MyWork, "edit_files")),
        spec(FilesEdit, "files", "edit", "Edit file text", "Replace one exact piece of text in a file. `oldText` has to be there exactly once, unless `replaceAll` is true", Write, false, Public, Host, Both, HostLocal, U::EarlierVersion, OwnerOnly, FL::None, &["path", "oldText", "newText", "replaceAll"], &["path", "oldText", "newText"], true, Perm::Rule(MyWork, "edit_files")),
        spec(FilesHistory, "files", "history", "Read file history", "List earlier versions saved when agents changed a file", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["path"], &["path"], false, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(FilesRestore, "files", "restore", "Restore file version", "Restore an earlier version of a file on this device", Write, true, Public, Host, ChatOnly, DesktopApp, U::EarlierVersion, OwnerOnly, FL::None, &["path", "replaced", "version"], &["path"], false, Perm::Rule(MyWork, "edit_files")),
        spec(FilesTrash, "files", "trash", "Trash file", "Move a file to OS Trash", Write, false, Public, Host, Both, HostLocal, U::Trash, OwnerOnly, FL::None, &["path"], &["path"], true, Perm::Rule(MyWork, "edit_files")),
        spec(FilesTag, "files", "tag", "Tag files", "Set Finder tags on items on this device", Write, true, Public, Host, ChatOnly, DesktopApp, U::ReverseAction, OwnerOnly, FL::None, &["paths", "tags"], &["paths", "tags"], false, Perm::Rule(MyWork, "edit_files")),
        spec(FilesZip, "files", "zip", "Zip files", "Compress items on this device into a zip archive", Write, false, Public, Host, ChatOnly, HostLocal, U::Trash, OwnerOnly, FL::None, &["paths", "to"], &["paths"], false, Perm::Rule(MyWork, "edit_files")),
        spec(FilesExtract, "files", "extract", "Extract archive", "Unpack a zip archive on this device", Write, false, Public, Host, ChatOnly, HostLocal, U::Trash, OwnerOnly, FL::None, &["path", "to"], &["path"], false, Perm::Rule(MyWork, "edit_files")),
        spec(FilesDelete, "files", "delete", "Delete file permanently", "Delete a file or folder for good. Outside the work folder, and for what Git doesn't have, the owner looks at it first. files_trash keeps it", Destructive, false, Public, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["path"], &["path"], false, Perm::Rule(MyWork, "edit_files")),

        // --- OFFICE EDITORS & NOTEBOOK (Headless Rust worker on host) ---
        spec(DocsRead, "docs", "read", "Read Word document (doc)", "Read paragraphs, headings, and tables from a Misty Docs / .docx document in Library", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(DocsFind, "docs", "find", "Search text in document (doc)", "Find matching text passages in a Misty Docs / .docx document", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId", "query", "matchCase"], &["spaceId", "artifactId", "query"], true, Perm::Rule(Library, READ)),
        spec(DocsEdit, "docs", "edit", "Edit Word document (doc)", "Apply typed text or formatting edits to a Misty Docs / .docx document with optimistic base version", Write, false, Public, Host, Both, HostLocal, U::EarlierVersion, SpaceMembers, FL::None, &["spaceId", "artifactId", "baseVersion", "copyName", "ops"], &["spaceId", "artifactId", "ops"], false, Perm::Rule(Library, "edit")),
        spec(DocsRender, "docs", "render", "Render document page image", "Render a page of a Misty Docs / .docx document as a visual PNG image", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId", "page"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(DocsExport, "docs", "export", "Export document (docx/PDF)", "Export a Misty Docs document to docx, PDF, or Markdown (writes a file if saveName is set)", Read, false, Outside, Host, Both, HostLocal, U::EarlierVersion, OwnerOnly, FL::None, &["spaceId", "artifactId", "format", "saveName"], &["spaceId", "artifactId"], true, Perm::ExportOrRead),
        spec(SheetsRead, "sheets", "read", "Read spreadsheet cells (sheet)", "Read cells, formulas, or a range from an Excel / .xlsx spreadsheet in Library", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId", "sheet", "range"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(SheetsEdit, "sheets", "edit", "Edit spreadsheet cells (sheet)", "Apply typed cell or formula edits to an Excel / .xlsx spreadsheet with optimistic base version", Write, false, Public, Host, Both, HostLocal, U::EarlierVersion, SpaceMembers, FL::None, &["spaceId", "artifactId", "baseVersion", "copyName", "ops"], &["spaceId", "artifactId", "ops"], false, Perm::Rule(Library, "edit")),
        spec(SlidesRead, "slides", "read", "Read presentation slides (deck)", "Read slides, shape text, tables, and chart data from a PowerPoint / .pptx presentation deck", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId", "slide"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(SlidesEdit, "slides", "edit", "Edit presentation slides (deck)", "Apply typed edits to a PowerPoint / .pptx presentation deck (EMU coordinates: 914400/inch)", Write, false, Public, Host, Both, HostLocal, U::EarlierVersion, SpaceMembers, FL::None, &["spaceId", "artifactId", "baseVersion", "copyName", "ops"], &["spaceId", "artifactId", "ops"], false, Perm::Rule(Library, "edit")),
        spec(SlidesRender, "slides", "render", "Render presentation slide image", "Render a slide of a PowerPoint / .pptx presentation deck as a visual PNG image", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId", "slideIndex"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(NotebookCreate, "notebook", "create", "Create notebook or Markdown page", "Create a Markdown note page, typed planning/review doc (spec, ticket, story, review, walkthrough, brief, plan), or a notebook in a Space Library", Write, false, Public, Host, Both, HostLocal, U::Trash, SpaceMembers, FL::None, &["spaceId", "title", "kind", "docType", "taskId", "threadId", "notebookId", "parentArtifactId", "markdown"], &["spaceId", "title"], false, Perm::Rule(Library, "create")),
        spec(NotebookRead, "notebook", "read", "Read notebook or Markdown page", "Read a Markdown note page or list the pages inside a Space Library notebook", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(NotebookWrite, "notebook", "write", "Write Markdown notebook page", "Append, replace text, or overwrite Markdown content on a notebook page", Write, false, Public, Host, Both, HostLocal, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "artifactId", "markdown", "find", "all", "mode"], &["spaceId", "artifactId", "markdown"], false, Perm::Rule(Library, "edit")),
        spec(NotebookMove, "notebook", "move", "Move notebook page", "Move a Markdown page into or out of a notebook or nest it under another document (never widens visibility)", Write, true, Public, Host, Both, HostLocal, U::ReverseAction, SpaceMembers, FL::None, &["spaceId", "artifactId", "notebookId", "parentArtifactId"], &["spaceId", "artifactId"], false, Perm::Rule(Library, "organize")),
        spec(CanvasRead, "canvas", "read", "Read visual canvas", "Read elements, labels, coordinates, and play-through flows from a Space Library whiteboard canvas", Read, true, Outside, Host, Both, HostLocal, U::None, OwnerOnly, FL::None, &["spaceId", "artifactId"], &["spaceId", "artifactId"], true, Perm::Rule(Library, READ)),
        spec(CanvasDraw, "canvas", "draw", "Draw on visual canvas", "Create or update shapes, frames, text, connectors, and play-through flows on a Space Library whiteboard canvas", Write, false, Public, Host, Both, HostLocal, U::EarlierVersion, SpaceMembers, FL::None, &["spaceId", "artifactId", "title", "elements", "flows", "replace", "taskId", "parentArtifactId"], &["spaceId", "elements"], false, Perm::Rule(Library, "edit")),

        // --- DEVICE (Local mobile simulators / emulators, chat-only) ---
        spec(DeviceList, "device", "list", "List simulator devices", "List available local iOS Simulators and Android emulators", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &[], &[], false, Perm::None),
        spec(DeviceBoot, "device", "boot", "Boot simulator device", "Boot a simulator device by UDID", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["udid"], &["udid"], false, Perm::None),
        spec(DeviceOpenUrl, "device", "open_url", "Open URL on simulator", "Open a URL inside a booted simulator device", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["udid", "url"], &["url"], false, Perm::None),
        spec(DeviceScreenshot, "device", "screenshot", "Capture simulator screenshot", "Capture a PNG screenshot from a booted simulator into the working folder", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["udid", "path"], &[], false, Perm::None),
        spec(DeviceTap, "device", "tap", "Tap on simulator", "Send a tap gesture at (x, y) on a booted iOS Simulator or Android emulator", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["udid", "x", "y", "platform"], &["x", "y"], false, Perm::None),
        spec(DeviceSwipe, "device", "swipe", "Swipe on simulator", "Send a swipe gesture from (x1, y1) to (x2, y2) on a booted simulator", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["udid", "x1", "y1", "x2", "y2", "durationMs", "platform"], &["x1", "y1", "x2", "y2"], false, Perm::None),
        spec(DeviceTypeText, "device", "type_text", "Type text on simulator", "Type text into the focused field on a booted iOS Simulator or Android emulator", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["udid", "text", "platform"], &["text"], false, Perm::None),
        spec(DeviceRotate, "device", "rotate", "Rotate simulator", "Rotate a booted simulator to portrait or landscape", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["udid", "orientation", "platform"], &["orientation"], false, Perm::None),
        spec(PortsForward, "ports", "forward", "Forward remote dev port", "Forward a loopback dev server port (>=1024) from an SSH project host to localhost", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["host", "remotePort", "localPort", "label"], &["host", "remotePort"], false, Perm::None),
        spec(PortsList, "ports", "list", "List forwarded dev ports", "List active localhost dev server port forwards", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &[], &[], false, Perm::None),
        spec(PortsClose, "ports", "close", "Close forwarded dev port", "Stop an active dev server port forward by ID", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["id"], &["id"], false, Perm::None),

        // --- PROOF ---
        spec(ProofRun, "proof", "run", "Run a check and keep its result", "Run a test, a typecheck, a linter or a build in this chat's folder and keep its real result as proof. Misty runs it and records what happened, also when it fails", Write, false, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["argv", "cwd", "checkKind", "label", "timeoutSecs"], &["argv", "checkKind"], false, Perm::Rule(MyWork, "commands")),
        spec(ProofAdd, "proof", "add", "Add a picture or a recording", "Keep a picture or a screen recording from this chat's folder as proof of the work", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["path", "label"], &["path", "label"], true, Perm::None),
        spec(ProofChecklist, "proof", "checklist", "Update the checklist", "Add or update what has to be true when the work is done, and name the proof of each. Only a person can mark one as reviewed", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["items"], &["items"], true, Perm::None),
        spec(ProofRead, "proof", "read", "Read the proof", "Read this chat's checks, pictures, recordings and checklist", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::None),

        // --- WAKING THIS CHAT ---
        spec(WakeAt, "wake", "at", "Go on at a time", "Take a turn in this chat at a time or after some minutes. Say in `note` what to do then", Write, false, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["at", "inMinutes", "note", "requestId"], &["note"], true, Perm::None),
        spec(WakeCommand, "wake", "command", "Go on when a command ends", "Run a long command in the background and take a turn in this chat when it ends, with its result", Write, false, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["argv", "cwd", "note", "timeoutSecs", "requestId"], &["argv", "note"], false, Perm::Rule(MyWork, "commands")),
        spec(WakeChat, "wake", "chat", "Go on when a chat finishes", "Take a turn in this chat when another of the owner's chats on this computer finishes what it is doing", Write, false, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["sessionId", "note", "requestId"], &["sessionId", "note"], true, Perm::None),
        spec(WakeList, "wake", "list", "List what this chat waits for", "List the times, commands and chats this chat waits for", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::None),
        spec(WakeCancel, "wake", "cancel", "Stop waiting", "Stop waiting for one of them. A background command is stopped too", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["wakeId"], &["wakeId"], true, Perm::None),

        // --- SWARMS ---
        spec(SwarmRead, "swarm", "read", "Read the swarm", "Read the plan, what each chat does and which files it owns, the shared notes and rules, the reports and the open questions", Read, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::None),
        spec(SwarmPlan, "swarm", "plan", "Plan the swarm", "Coordinator only. Add or change parts of the plan: each becomes a chat with its own branch, waits for the ones it depends on, and owns the files you name. They start by themselves, as many at once as the owner allows", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["parts"], &["parts"], true, Perm::Rule(MyWork, "start_agents")).starts_more_flag(),
        spec(SwarmNote, "swarm", "note", "Keep a shared note or rule", "Coordinator only. Write a note or a rule that every chat of the swarm reads. The same key replaces it, and empty text takes it away", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["key", "text", "noteKind"], &["key", "text"], true, Perm::None),
        spec(SwarmMessage, "swarm", "message", "Message a chat of the swarm", "Send another chat of the swarm a message. Two chats can write to each other 16 times, and then the coordinator decides", Write, false, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["partId", "body", "requestId"], &["partId", "body"], true, Perm::None),
        spec(SwarmAnswer, "swarm", "answer", "Answer a question", "Coordinator only. Answer what a chat of the swarm asked, or pass it to the owner when it is the owner's to decide", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["questionId", "answer", "askOwner"], &["questionId"], true, Perm::None),
        spec(SwarmReport, "swarm", "report", "Report your part", "Say what you did, what you checked and what is left, when your part of the swarm is done or can't go on. Commit first", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["outcome", "summary", "notChecked"], &["outcome", "summary"], true, Perm::None),
        spec(SwarmAsk, "swarm", "ask", "Ask the coordinator", "Ask the coordinator what you can't decide. Finish your reply after it. The answer comes as a new turn", Write, false, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["question", "options", "requestId"], &["question"], true, Perm::None),
        spec(SwarmStop, "swarm", "stop", "Stop a part of the swarm", "Coordinator only. Stop the chat of one part, or start it again with new instructions", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["partId", "again", "work"], &["partId"], true, Perm::None),
        spec(SwarmIntegrate, "swarm", "integrate", "Join the finished branches", "Coordinator only. Join the finished branches into the swarm's own branch and run its checks there. A conflict goes back to the chat that made it", Write, true, Private, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["checks"], &[], true, Perm::Rule(MyWork, "worktrees")),
        spec(SwarmFinish, "swarm", "finish", "Finish the swarm", "Coordinator only. End the swarm with a report for the owner, once its branch is joined and checked", Write, true, Public, Host, ChatOnly, HostLocal, U::None, OwnerOnly, FL::None, &["summary", "notChecked"], &["summary"], true, Perm::None),

        // --- ORCHESTRATION (32 chat-only local coordinator actions) ---
        spec(OrchestrationRunCreate, "orchestration", "run-create", "Create coordinator run", "Create and bind a local coordinator run to this thread", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["objective", "requestId"], &["objective"], false, Perm::None),
        spec(OrchestrationRunUse, "orchestration", "run-use", "Switch coordinator run", "Switch the active run in this thread", Write, true, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "requestId"], &["run"], false, Perm::None),
        spec(OrchestrationRunCurrent, "orchestration", "run-current", "Get current run", "Read the active run", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &[], &[], false, Perm::None),
        spec(OrchestrationRunList, "orchestration", "run-list", "List coordinator runs", "List runs newest first, continuing before the last ID", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["limit", "before"], &[], false, Perm::None),
        spec(OrchestrationRunShow, "orchestration", "run-show", "Show coordinator run", "Inspect a run and its work", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run"], &["run"], false, Perm::None),
        spec(OrchestrationTaskCreate, "orchestration", "task-create", "Create coordinator task", "Queue a task, optionally dependent on earlier tasks in the run", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["spec", "taskTitle", "displayName", "deps", "parent", "run", "requestId"], &["spec"], false, Perm::None),
        spec(OrchestrationTaskList, "orchestration", "task-list", "List coordinator tasks", "List tasks and their dependency status", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "status", "ready", "brief"], &[], false, Perm::None),
        spec(OrchestrationTaskUpdate, "orchestration", "task-update", "Update coordinator task", "Update an idle task. Active workers must settle first", Write, true, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "task", "status", "result", "requestId"], &["task", "status"], false, Perm::None),
        spec(OrchestrationGateCreate, "orchestration", "gate-create", "Create decision gate", "Block an idle task pending a decision", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "task", "question", "options", "requestId"], &["task", "question"], false, Perm::None),
        spec(OrchestrationGateResolve, "orchestration", "gate-resolve", "Resolve decision gate", "Resolve a pending decision once. This does not grant tool permissions", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "gate", "resolution", "requestId"], &["gate", "resolution"], false, Perm::None),
        spec(OrchestrationGateList, "orchestration", "gate-list", "List decision gates", "List decisions for this run or task", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "task", "status"], &[], false, Perm::None),
        spec(OrchestrationDispatch, "orchestration", "dispatch", "Dispatch ready task", "Start one ready task in a local child on an installed CLI", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "task", "engine", "model", "effort", "worktree", "repo", "baseBranch", "keepOpen", "requestId"], &["task"], false, Perm::None),
        spec(OrchestrationWorkerStart, "orchestration", "worker-start", "Start coordinator worker", "Create and launch a local task. Without an active run, creates a run", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "spec", "taskTitle", "displayName", "engine", "model", "effort", "worktree", "repo", "baseBranch", "keepOpen", "requestId"], &["spec"], false, Perm::None),
        spec(OrchestrationDispatchShow, "orchestration", "dispatch-show", "Show dispatch receipt", "Inspect a dispatch receipt and latest outcome", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch"], &["dispatch"], false, Perm::None),
        spec(OrchestrationBrief, "orchestration", "brief", "Read worker brief", "Retrieve the assignment sent to this worker", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch"], &["dispatch"], false, Perm::None),
        spec(OrchestrationWorkerShow, "orchestration", "worker-show", "Show coordinator worker", "Inspect one local worker and its task", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch"], &["dispatch"], false, Perm::None),
        spec(OrchestrationWorkerRead, "orchestration", "worker-read", "Read worker output", "Read local assistant output with cursor pagination", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch", "source", "cursor", "limit"], &["dispatch"], false, Perm::None),
        spec(OrchestrationWorkerList, "orchestration", "worker-list", "List coordinator workers", "List the run's local workers", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run"], &[], false, Perm::None),
        spec(OrchestrationWorkerStop, "orchestration", "worker-stop", "Stop coordinator worker", "Request confirmation to stop this parent's live worker", Destructive, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch", "workerId", "requestId"], &["dispatch", "workerId"], false, Perm::None),
        spec(OrchestrationWorkerKeepOpen, "orchestration", "worker-keep-open", "Keep worker open", "Keep the worker's local result open in Tasks", Write, true, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch", "requestId"], &["dispatch"], false, Perm::None),
        spec(OrchestrationWorkerRetain, "orchestration", "worker-retain", "Retain worker display", "Alias for worker-keep-open", Write, true, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch", "requestId"], &["dispatch"], false, Perm::None),
        spec(OrchestrationWorkerRelease, "orchestration", "worker-release", "Release worker display", "Release a settled worker display while preserving history", Write, true, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch", "requestId"], &["dispatch"], false, Perm::None),
        spec(OrchestrationWorkerAbandon, "orchestration", "worker-abandon", "Abandon worker assignment", "Request confirmation to fence the assignment and block the task", Destructive, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch", "requestId"], &["dispatch"], false, Perm::None),
        spec(OrchestrationApprove, "orchestration", "approve", "Recommend prompt approval", "Recommend allowing a pending prompt in Tasks (only a person grants permissions)", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch", "prompt", "reason", "requestId"], &["dispatch", "prompt", "reason"], false, Perm::None),
        spec(OrchestrationDeny, "orchestration", "deny", "Recommend prompt denial", "Recommend denying a pending prompt in Tasks (the person decides)", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "dispatch", "prompt", "reason", "requestId"], &["dispatch", "prompt", "reason"], false, Perm::None),
        spec(OrchestrationRequestShow, "orchestration", "request-show", "Show mutation receipt", "Look up a mutation receipt, including outcomes lost on disconnect", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["requestId"], &["requestId"], false, Perm::None),
        spec(OrchestrationSend, "orchestration", "send", "Send worker message", "Leave a private note for a worker or coordinator", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "to", "body", "followUp", "type", "priority", "requestId"], &["to", "body"], false, Perm::None),
        spec(OrchestrationAsk, "orchestration", "ask", "Ask worker question", "Post a timed question to a worker or coordinator", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "to", "body", "timeoutSeconds", "requestId"], &["to", "body"], false, Perm::None),
        spec(OrchestrationReply, "orchestration", "reply", "Reply to worker message", "Reply to an addressed message or open question", Write, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "message", "body", "requestId"], &["message", "body"], false, Perm::None),
        spec(OrchestrationInbox, "orchestration", "inbox", "Read worker inbox", "Read a page of private messages without marking them read", Read, true, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "unread", "types", "before", "limit"], &[], false, Perm::None),
        spec(OrchestrationCheck, "orchestration", "check", "Check worker inbox", "Take one unread batch, or use peek or all without consuming", Write, false, Private, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "requestId", "types", "limit", "unread", "peek", "all", "ack", "wait", "timeoutMs"], &[], false, Perm::None),
        spec(OrchestrationReset, "orchestration", "reset", "Reset coordinator run", "Request confirmation to clear scoped coordinator data for a named idle run", Destructive, false, Public, Host, ChatOnly, DesktopApp, U::None, OwnerOnly, FL::None, &["run", "scope", "requestId"], &["run", "scope"], false, Perm::None),

        // --- WINDOW / APP / BUILD / COMPUTERS / WORKSPACES / CHATS / RESTRICTED ---
        spec(AppUiState, "app", "ui_state", "Read desktop app UI state", "Read open tabs, active page, and pane tree IDs in the Misty desktop window", Read, true, Private, ActionHome::Window, ChatOnly, ActionExecution::Window, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::None),
        spec(AppNavigate, "app", "navigate", "Open desktop page", "Navigate to or focus a page in the Misty desktop app (build, tasks, social, library, calendar, bots, automations, browser, files, hub, settings)", Write, true, Public, ActionHome::Window, ChatOnly, ActionExecution::Window, U::ReverseAction, OwnerOnly, FL::None, &["page", "newTab"], &["page"], true, Perm::None),
        spec(AppSettingsGet, "app", "settings_get", "Read app settings", "Read Misty's settings on this computer. With a whole key, also what that setting takes", Read, true, Private, ActionHome::Window, ChatOnly, ActionExecution::Window, U::None, OwnerOnly, FL::None, &["key"], &[], true, Perm::Rule(Settings, READ)),
        spec(AppSettingsUpdate, "app", "settings_update", "Change app setting", "Change a setting of Misty on this computer. Only the owner changes what protects them, limits agents or costs money", Write, true, Public, ActionHome::Window, ChatOnly, ActionExecution::Window, U::ReverseAction, OwnerOnly, FL::None, &["key", "value"], &["key", "value"], false, Perm::Rule(Settings, "appearance")),
        spec(AppNotify, "app", "notify", "Show app notification", "Show an in-app toast notification to the owner", Write, false, Public, ActionHome::Window, ChatOnly, ActionExecution::Window, U::None, OwnerOnly, FL::None, &["title", "body"], &["title"], true, Perm::None),
        spec(ThemeGet, "theme", "get", "Get active UI theme", "Read the current Misty desktop light/dark appearance theme", Read, true, Public, ActionHome::Window, ChatOnly, ActionExecution::Window, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::Rule(Settings, READ)),
        spec(ThemeSet, "theme", "set", "Switch UI theme", "Change the active Misty desktop light/dark appearance theme", Write, true, Public, ActionHome::Window, ChatOnly, ActionExecution::Window, U::ReverseAction, OwnerOnly, FL::None, &["theme"], &["theme"], false, Perm::Rule(Settings, "appearance")),
        spec(PreviewList, "preview", "list", "List workspace live previews", "List running dev-server live preview URLs in the open Build workspace", Read, true, Private, ActionHome::Window, ChatOnly, ActionExecution::Window, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::None),
        spec(PreviewOpen, "preview", "open", "Open workspace live preview", "Open a dev-server URL in the Build workspace live preview pane", Write, true, Public, ActionHome::Window, ChatOnly, ActionExecution::Window, U::ReverseAction, OwnerOnly, FL::None, &["url"], &["url"], false, Perm::None),
        spec(BuildListFolders, "build", "list_folders", "List Build folders", "List the personal project folders currently added in Build on this computer", Read, true, Private, ActionHome::Window, ChatOnly, ActionExecution::Window, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::Rule(MyWork, READ)),
        spec(BuildAddFolder, "build", "add_folder", "Add folder to Build", "Add an already-linked local project folder on this computer to Build (use projects_list to see linked folders)", Write, true, Public, ActionHome::Window, ChatOnly, ActionExecution::Window, U::ReverseAction, OwnerOnly, FL::None, &["path", "name"], &["path"], false, Perm::None),
        spec(BuildListThreads, "build", "list_threads", "List Build threads", "List personal agent threads in Build, optionally filtered by folderId", Read, true, Private, ActionHome::Window, ChatOnly, ActionExecution::Window, U::None, OwnerOnly, FL::None, &["folderId", "includeArchived"], &[], true, Perm::Rule(MyWork, READ)),
        spec(BuildCreateThread, "build", "create_thread", "Create Build thread", "Create a new Build thread for a folder (by folderId or linked folder path) and optionally open it", Write, false, Public, ActionHome::Window, ChatOnly, ActionExecution::Window, U::ReverseAction, OwnerOnly, FL::None, &["folderId", "path", "title", "mode", "engine", "open"], &[], false, Perm::None),
        spec(BuildOpenThread, "build", "open_thread", "Open Build thread", "Open and focus an existing Build thread tab in the Misty desktop window", Write, true, Public, ActionHome::Window, ChatOnly, ActionExecution::Window, U::ReverseAction, OwnerOnly, FL::None, &["threadId", "newTab"], &["threadId"], true, Perm::None),
        spec(WorkspacesList, "workspaces", "list", "List legacy synced workspaces", "List legacy synced Work workspaces (for personal Build folders and threads, use build_list_folders and build_list_threads)", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::Rule(MyWork, READ)),
        spec(ChatsList, "chats", "list", "List recent agent chats", "List the owner's recent coding-agent chats and conversations", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["limit"], &[], true, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(ChatsRead, "chats", "read", "Read agent chat messages", "Read the words of one of the owner's chats: what was asked, what was answered and which tools were used", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["sessionId", "before", "limit"], &["sessionId"], true, Perm::Rule(MyWork, READ)).priv_rule(),
        spec(ChatsSharedList, "chats", "shared_list", "List shared workspace chats", "List shared workspaces in a Space, or list chats inside one shared workspace (read-only)", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "workspaceId"], &["spaceId"], true, Perm::Rule(Work, READ)),
        spec(ChatsSharedRead, "chats", "shared_read", "Read a shared workspace chat", "Read collaborator turns from a shared workspace chat as marked reference data (read-only)", Read, true, Outside, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &["spaceId", "workspaceId", "chatId", "before", "limit"], &["spaceId", "workspaceId", "chatId"], true, Perm::Rule(Work, READ)),
        spec(ComputersList, "computers", "list", "List Misty computers", "List the owner's reachable computers, devices, and their capabilities", Read, true, Private, Host, Both, HostServer, U::None, OwnerOnly, FL::None, &[], &[], true, Perm::Rule(Hub, READ)),
        spec(AccountSecurityChange, "account", "security_change", "Change account security", "Modify password, 2FA, sign-in, or remote control (permanently prohibited)", Admin, false, Private, Host, Both, Disallowed, U::None, OwnerOnly, FL::Never, &[], &[], false, Perm::None),

        // --- COMPUTER: the owner's own screen ---
        on_screen(ComputerAction::Screenshot, "screenshot", "See the screen", "Capture a screenshot of a display. Returns a JPEG; every coordinate the other tools take is in its pixels.", Read, true, &["display_id"], &[]),
        on_screen(ComputerAction::ListDisplays, "list_displays", "List displays", "List the connected displays with their ids, sizes and scale factors.", Read, false, &[], &[]),
        on_screen(ComputerAction::GetAppState, "get_app_state", "Read the app in front", "Read the frontmost app's accessibility tree (macOS): a short text snapshot of its controls (role, label, position, actions) with refs for computer_press_element and computer_set_element_value. Much cheaper than a screenshot; try it first for app work.", Read, true, &[], &[]),
        on_screen(ComputerAction::Wait, "wait", "Wait for the screen", "Wait for the screen to settle (after opening an app, say), then take a fresh screenshot.", Read, true, &["ms"], &["ms"]),
        on_screen(ComputerAction::Annotate, "annotate", "Point something out", "Draw visual guidance on the screen (\"label\" beacon, \"box\" frame, \"highlight\" marker, \"circle\", \"ellipse\", \"line\", \"arrow\", numbered \"step\" badge, floating \"card\", \"math\" LaTeX equation via KaTeX, or sanitized \"svg\" vector diagram). Never clicks or acts. Coordinates are in screenshot pixels.", Read, false, &["kind", "x", "y", "width", "height", "radius", "to_x", "to_y", "step", "color", "text", "latex", "svg", "sketchy", "anchor", "keep", "clear_previous", "display_id"], &["kind", "x", "y"]),
        on_screen(ComputerAction::ClearAnnotations, "clear_annotations", "Clear drawings", "Clear all active drawings, labels, equations, and highlights from the screen.", Read, false, &[], &[]),
        on_screen(ComputerAction::ShowDiagram, "show_diagram", "Show a diagram", "Open a floating draggable card rendering a Mermaid diagram (flowchart, sequence, class, state, erDiagram) with optional Excalidraw sketch toggle.", Read, false, &["title", "mermaid", "sketch", "caption"], &["title", "mermaid"]),
        on_screen(ComputerAction::ShowImage, "show_image", "Show a picture", "Open a floating draggable card showing a rendered raster image (PNG/JPEG/WebP/GIF data URL or local file path).", Read, false, &["title", "data_url", "path", "caption"], &["title"]),
        on_screen(ComputerAction::Show3D, "show_3d", "Show a 3D model", "Open an interactive draggable 3D card using a validated Three.js Scene Spec JSON (orbit, explode slider, click-a-part to ask). Zero arbitrary JS.", Read, false, &["title", "spec", "caption"], &["title", "spec"]),
        on_screen(ComputerAction::DismissCard, "dismiss_card", "Close the card", "Close and destroy the floating diagram/image/3D card window.", Read, false, &[], &[]),
        on_screen(ComputerAction::Say, "say", "Say it out loud", "Speak a short helpful reply out loud on-device when the user has Speak replies turned on (no-op when muted; never acts).", Read, false, &["text"], &["text"]),
        on_screen(ComputerAction::MouseMove, "mouse_move", "Move the cursor", "Move the cursor to a point, in screenshot pixels.", Write, false, &["x", "y", "display_id"], &["x", "y"]),
        on_screen(ComputerAction::LeftClick, "left_click", "Click", "Left-click at a point (screenshot pixels), or where the cursor is when x and y are left out.", Write, true, &["x", "y", "display_id"], &[]),
        on_screen(ComputerAction::RightClick, "right_click", "Right-click", "Right-click at a point (screenshot pixels), or where the cursor is when x and y are left out.", Write, true, &["x", "y", "display_id"], &[]),
        on_screen(ComputerAction::MiddleClick, "middle_click", "Middle-click", "Middle-click at a point (screenshot pixels), or where the cursor is when x and y are left out.", Write, true, &["x", "y", "display_id"], &[]),
        on_screen(ComputerAction::DoubleClick, "double_click", "Double-click", "Double-click at a point (screenshot pixels), or where the cursor is when x and y are left out.", Write, true, &["x", "y", "display_id"], &[]),
        on_screen(ComputerAction::Drag, "drag", "Drag", "Drag with the left button from one point to another (screenshot pixels).", Write, true, &["from_x", "from_y", "to_x", "to_y", "display_id"], &["from_x", "from_y", "to_x", "to_y"]),
        on_screen(ComputerAction::Scroll, "scroll", "Scroll", "Scroll the wheel, optionally over a point first (screenshot pixels). A positive delta_y scrolls content down.", Write, true, &["x", "y", "delta_x", "delta_y", "display_id"], &[]),
        on_screen(ComputerAction::TypeText, "type_text", "Type text", "Type text where the keyboard focus is. Any Unicode works; this clicks nothing first.", Write, true, &["text", "display_id"], &["text"]),
        on_screen(ComputerAction::PressKey, "press_key", "Press a key", "Press a key or chord: \"enter\", \"tab\", \"esc\", \"backspace\", \"delete\", arrows, \"f1\" to \"f12\", or chords such as \"cmd+c\", \"ctrl+shift+t\" or \"alt+tab\".", Write, true, &["key", "display_id"], &["key"]),
        on_screen(ComputerAction::PressElement, "press_element", "Press a control", "Press an accessibility element by its ref from computer_get_app_state. Exact, with no pixel coordinates.", Write, true, &["state", "ref"], &["state", "ref"]),
        on_screen(ComputerAction::SetElementValue, "set_element_value", "Fill in a field", "Set a text field's value by its ref from computer_get_app_state, with no click and no typing.", Write, true, &["state", "ref", "value"], &["state", "ref", "value"]),
        on_screen(ComputerAction::OpenApp, "open_app", "Open an app", "Open an allowlisted desktop application or standard user folder (calendar, mail, calculator, notes, files, browser, settings, music, camera, spotify, chrome, slack, terminal, messages, photos, desktop, downloads, documents, pictures, videos).", Write, true, &["app"], &["app"]),
        on_screen(ComputerAction::Sequence, "sequence", "Do several steps", "Run several actions in one call (clicks, typing, keys, scrolls, drags, waits). Much faster than one call each: plan the steps from one screenshot, and only the last screenshot comes back. Stops at the first step that fails.", Write, true, &["actions", "screenshot_after", "display_id"], &["actions"]),
    ]
};

pub fn lookup(domain: &str, action: &str) -> Option<&'static ActionSpec> {
    catalog()
        .iter()
        .find(|spec| spec.domain == domain && spec.action == action)
}

pub fn lookup_id(id: ActionId) -> &'static ActionSpec {
    catalog()
        .iter()
        .find(|spec| spec.id == id)
        .expect("every ActionId variant is present in CATALOG")
}

pub fn window_action_spec(action: WindowAction) -> &'static ActionSpec {
    let id = match action {
        WindowAction::AppUiState => ActionId::AppUiState,
        WindowAction::AppNavigate => ActionId::AppNavigate,
        WindowAction::AppSettingsGet => ActionId::AppSettingsGet,
        WindowAction::AppSettingsUpdate => ActionId::AppSettingsUpdate,
        WindowAction::AppNotify => ActionId::AppNotify,
        WindowAction::ThemeGet => ActionId::ThemeGet,
        WindowAction::ThemeSet => ActionId::ThemeSet,
        WindowAction::PreviewList => ActionId::PreviewList,
        WindowAction::PreviewOpen => ActionId::PreviewOpen,
        WindowAction::BuildListFolders => ActionId::BuildListFolders,
        WindowAction::BuildAddFolder => ActionId::BuildAddFolder,
        WindowAction::BuildListThreads => ActionId::BuildListThreads,
        WindowAction::BuildCreateThread => ActionId::BuildCreateThread,
        WindowAction::BuildOpenThread => ActionId::BuildOpenThread,
        WindowAction::Step(step) => ActionId::WindowStep(step),
        WindowAction::Hub(step) => ActionId::Hub(step),
        WindowAction::Own(step) => ActionId::Own(step),
    };
    lookup_id(id)
}

/// The JSON Schema of an action's structured output.
pub fn output_schema(spec: &ActionSpec) -> Value {
    match spec.id {
        ActionId::BrowserVisual => serde_json::json!({
            "type": "object",
            "properties": {
                "tabId": { "type": "string" },
                "url": { "type": "string" },
                "image": {
                    "type": "object",
                    "properties": {
                        "data": { "type": "string" },
                        "mime": { "type": "string" },
                    },
                },
            },
            "additionalProperties": true,
        }),
        ActionId::PermissionsRead => serde_json::json!({
            "type": "object",
            "properties": {
                "page": { "type": "string" },
                "version": { "type": "string" },
                "text": { "type": "string" },
            },
            "additionalProperties": true,
        }),
        _ => serde_json::json!({
            "type": "object",
            "additionalProperties": true,
        }),
    }
}
