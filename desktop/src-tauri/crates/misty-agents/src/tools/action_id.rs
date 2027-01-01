//! Exhaustive action identifiers for compile-time dispatch completeness.
//!
//! Every action in `CATALOG` has a unique [`ActionId`]. Every action executed by
//! `HostMcpServer` maps to a [`HostAction`], and every window action maps to a
//! [`WindowAction`], so removing any handler or adding an unimplemented action
//! fails to compile.

use serde::Serialize;

use crate::tools::computer::ComputerAction;
use crate::tools::more::{
    DeviceStep, ForgeStep, HubStep, McpStep, OwnStep, PageStep, SpaceStep, WindowStep,
};

/// Every cataloged Misty action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum ActionId {
    // --- SPACES ---
    SpacesList,
    SpacesInfo,
    SpacesChannelsList,
    SpacesChannelCreate,
    SpacesChannelUpdate,
    SpacesCategoryCreate,
    SpacesCategoryUpdate,
    SpacesMessagesRead,
    SpacesThreadRead,
    SpacesMessagesSearch,
    SpacesMessageSend,
    SpacesMessageEdit,
    SpacesInviteCreate,
    SpacesMembersList,
    SpacesRolesList,
    SpacesReact,
    SpacesPin,
    SpacesMarkRead,
    SpacesDelete,
    SpacesRename,
    SpacesChannelArchive,
    SpacesChannelDelete,
    SpacesCategoryDelete,
    SpacesMessageDelete,
    SpacesMemberRemove,
    SpacesMemberBan,
    SpacesMemberTimeout,
    SpacesMemberRoles,
    SpacesRoleSave,
    SpacesRoleDelete,
    SpacesInviteRevoke,

    // --- TEAMS ---
    TeamsList,
    TeamsGet,
    TeamsCreate,
    TeamsUpdate,
    TeamsSetupGet,
    TeamsSetupUpdate,
    TeamsTaskList,
    TeamsTaskGet,
    TeamsTaskSearch,
    TeamsTaskCreate,
    TeamsTaskUpdate,
    TeamsTaskMove,
    TeamsTaskDuplicate,
    TeamsTaskCommentAdd,
    TeamsCommentEdit,
    TeamsTaskAttach,
    TeamsTaskLinkAdd,
    TeamsTaskRelationAdd,
    TeamsLabelManage,
    TeamsLabelDelete,
    TeamsCommentDelete,
    TeamsTaskDelete,
    TeamsDelete,
    TeamsProjectList,
    TeamsProjectGet,
    TeamsProjectCreate,
    TeamsProjectUpdate,
    TeamsProjectUpdateAdd,
    TeamsProjectDelete,

    // --- LIBRARY ---
    LibraryList,
    LibraryGet,
    LibraryRead,
    LibrarySave,
    LibraryRename,
    LibraryVersionsList,
    LibraryVersionRestore,
    LibraryCommentsList,
    LibraryCommentsReply,
    LibraryCommentsResolve,
    LibraryCommentsDelete,
    LibraryDelete,

    // --- MEMORY ---
    MemoryRecall,
    MemoryOpen,
    MemoryRemember,
    MemoryForget,

    // --- CALENDAR ---
    CalendarRead,
    CalendarAvailability,
    CalendarChange,
    CalendarUndo,

    // --- PAGES ---
    PagesList,
    PagesGet,
    PagesCreate,
    PagesUpdate,
    PagesTrash,
    PagesRestore,
    PagesAddToLibrary,

    // --- BOTS ---
    BotsList,
    BotsGet,
    BotsAsk,
    BotsDelegate,
    BotsJobHistory,
    BotsUpdatePermissions,
    BotsPropose,
    BotsUpdateSelf,
    BotsChecklist,

    // --- PROPOSALS & SECRETS ---
    ProposalsCreate,
    SecretsRequest,
    SecretsHttp,

    // --- PERMISSIONS ---
    PermissionsRead,

    // --- PROJECTS & AGENTS ---
    ProjectsList,
    ProjectsSearch,
    AgentsList,
    AgentsStart,
    AgentsWait,
    AgentsMessage,
    AgentsSendMessage,
    AgentsStop,

    // --- AUTOMATIONS ---
    AutomationsList,
    AutomationsGet,
    AutomationsSave,
    AutomationsSetEnabled,
    AutomationsTrash,
    AutomationsRunNow,
    AutomationsHistory,

    // --- BROWSER ---
    BrowserOpen,
    BrowserClose,
    BrowserRead,
    BrowserSnapshot,
    BrowserFind,
    BrowserScroll,
    BrowserVisual,
    BrowserWait,
    BrowserPdf,
    BrowserDownloadsList,
    BrowserSearch,
    BrowserClick,
    BrowserType,
    BrowserSignIn,
    BrowserPay,

    // --- COMMAND ---
    CommandClonePrepare,
    CommandRun,
    CommandInstall,
    CommandTest,
    CommandDiff,

    // --- FORGE ---
    ForgeIssueList,
    ForgeIssueGet,
    ForgeIssueCreate,
    ForgeIssueComment,
    ForgePrList,
    ForgePrGet,
    ForgeBranchPush,
    ForgePrCreateDraft,
    ForgePrCreate,
    ForgePrReview,
    ForgePrMerge,

    // --- WORKTREE ---
    WorktreeList,
    WorktreeStatus,
    WorktreeCreate,
    WorktreeSettle,
    WorktreeRemove,

    // --- FILES ---
    FilesPlaces,
    FilesList,
    FilesSearch,
    FilesInfo,
    FilesStat,
    FilesRead,
    FilesGlob,
    FilesGrep,
    FilesSearchContent,
    FilesReveal,
    FilesCreateFolder,
    FilesRename,
    FilesMove,
    FilesCopy,
    FilesWrite,
    FilesEdit,
    FilesHistory,
    FilesRestore,
    FilesTrash,
    FilesTag,
    FilesZip,
    FilesExtract,
    FilesDelete,

    // --- OFFICE & NOTEBOOK ---
    DocsRead,
    DocsFind,
    DocsEdit,
    DocsRender,
    DocsExport,
    SheetsRead,
    SheetsEdit,
    SlidesRead,
    SlidesEdit,
    SlidesRender,
    NotebookCreate,
    NotebookRead,
    NotebookWrite,
    NotebookMove,
    CanvasRead,
    CanvasDraw,

    // --- DEVICE (CHAT-ONLY LOCAL SIMULATORS) ---
    DeviceList,
    DeviceBoot,
    DeviceOpenUrl,
    DeviceScreenshot,
    DeviceTap,
    DeviceSwipe,
    DeviceTypeText,
    DeviceRotate,
    PortsForward,
    PortsList,
    PortsClose,

    // --- PROOF, WAKING AND SWARMS ---
    ProofRun,
    ProofAdd,
    ProofChecklist,
    ProofRead,
    WakeAt,
    WakeCommand,
    WakeChat,
    WakeList,
    WakeCancel,
    SwarmRead,
    SwarmPlan,
    SwarmNote,
    SwarmMessage,
    SwarmAnswer,
    SwarmReport,
    SwarmAsk,
    SwarmStop,
    SwarmIntegrate,
    SwarmFinish,

    // --- ORCHESTRATION (32 CHAT-ONLY ACTIONS) ---
    OrchestrationRunCreate,
    OrchestrationRunUse,
    OrchestrationRunCurrent,
    OrchestrationRunList,
    OrchestrationRunShow,
    OrchestrationTaskCreate,
    OrchestrationTaskList,
    OrchestrationTaskUpdate,
    OrchestrationGateCreate,
    OrchestrationGateResolve,
    OrchestrationGateList,
    OrchestrationDispatch,
    OrchestrationWorkerStart,
    OrchestrationDispatchShow,
    OrchestrationBrief,
    OrchestrationWorkerShow,
    OrchestrationWorkerRead,
    OrchestrationWorkerList,
    OrchestrationWorkerStop,
    OrchestrationWorkerKeepOpen,
    OrchestrationWorkerRetain,
    OrchestrationWorkerRelease,
    OrchestrationWorkerAbandon,
    OrchestrationApprove,
    OrchestrationDeny,
    OrchestrationRequestShow,
    OrchestrationSend,
    OrchestrationAsk,
    OrchestrationReply,
    OrchestrationInbox,
    OrchestrationCheck,
    OrchestrationReset,

    // --- WINDOW / APP / BUILD / COMPUTERS / WORKSPACES / CHATS / RESTRICTED ---
    AppUiState,
    AppNavigate,
    AppSettingsGet,
    AppSettingsUpdate,
    AppNotify,
    ThemeGet,
    ThemeSet,
    PreviewList,
    PreviewOpen,
    BuildListFolders,
    BuildAddFolder,
    BuildListThreads,
    BuildCreateThread,
    BuildOpenThread,
    WorkspacesList,
    ChatsList,
    ChatsRead,
    ChatsSharedList,
    ChatsSharedRead,
    ComputersList,
    AccountSecurityChange,

    // --- COMPUTER ---
    #[serde(untagged)]
    Computer(ComputerAction),

    // --- THE NEWER COMMANDS, in `tools/more/` ---
    #[serde(untagged)]
    Page(PageStep),
    #[serde(untagged)]
    WindowStep(WindowStep),
    #[serde(untagged)]
    Hub(HubStep),
    #[serde(untagged)]
    Mcp(McpStep),
    #[serde(untagged)]
    DeviceStep(DeviceStep),
    #[serde(untagged)]
    Own(OwnStep),
    #[serde(untagged)]
    ForgeStep(ForgeStep),
    #[serde(untagged)]
    SpaceStep(SpaceStep),
}

/// Every `teams.*` action executed by `HostMcpServer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TeamAction {
    List,
    Get,
    Create,
    Update,
    SetupGet,
    SetupUpdate,
    TaskList,
    TaskGet,
    TaskSearch,
    TaskCreate,
    TaskUpdate,
    TaskMove,
    TaskDuplicate,
    TaskCommentAdd,
    CommentEdit,
    TaskAttach,
    TaskLinkAdd,
    TaskRelationAdd,
    TaskDelete,
    Delete,
    LabelManage,
    LabelDelete,
    CommentDelete,
    ProjectList,
    ProjectGet,
    ProjectCreate,
    ProjectUpdate,
    ProjectUpdateAdd,
    ProjectDelete,
}

/// Every `browser.*` action executed by `HostMcpServer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrowserHostAction {
    Open,
    Close,
    Read,
    Snapshot,
    Find,
    Scroll,
    Visual,
    Wait,
    Pdf,
    DownloadsList,
    Search,
    Click,
    Type,
    SignIn,
    /// One of the newer steps.
    Step(PageStep),
}

impl BrowserHostAction {
    /// The action of that name, unless the catalog keeps it from every agent.
    pub fn named(action: &str) -> Option<Self> {
        match crate::tools::lookup("browser", action)?
            .id
            .as_host_action()?
        {
            HostAction::Browser(action) => Some(action),
            _ => None,
        }
    }

    pub const fn as_action_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Close => "close",
            Self::Read => "read",
            Self::Snapshot => "snapshot",
            Self::Find => "find",
            Self::Scroll => "scroll",
            Self::Visual => "visual",
            Self::Wait => "wait",
            Self::Pdf => "pdf",
            Self::DownloadsList => "downloads_list",
            Self::Search => "search",
            Self::Click => "click",
            Self::Type => "type",
            Self::SignIn => "sign_in",
            Self::Step(step) => step.names().1,
        }
    }
}

/// Every chat-oriented local filesystem action executed on `HostMcpServer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FilesExtraAction {
    Search,
    Info,
    Stat,
    Glob,
    Grep,
    SearchContent,
    CreateFolder,
    Rename,
    Copy,
    Zip,
    Extract,
    Delete,
}

/// Every local mobile simulator/emulator action executed on `HostMcpServer` for chats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceHostAction {
    List,
    Boot,
    OpenUrl,
    Screenshot,
    Tap,
    Swipe,
    TypeText,
    Rotate,
    PortsForward,
    PortsList,
    PortsClose,
}

/// What Misty does for a Build chat itself: proof of its work, turns it takes later, and swarms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatWorkAction {
    ProofRun,
    ProofAdd,
    ProofChecklist,
    ProofRead,
    WakeAt,
    WakeCommand,
    WakeChat,
    WakeList,
    WakeCancel,
    SwarmRead,
    SwarmPlan,
    SwarmNote,
    SwarmMessage,
    SwarmAnswer,
    SwarmReport,
    SwarmAsk,
    SwarmStop,
    SwarmIntegrate,
    SwarmFinish,
}

/// Every `worktree.*` action executed by `HostMcpServer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorktreeHostAction {
    List,
    Status,
    Create,
    Settle,
    Remove,
}

/// Every CLI-backed `forge.*` read/issue/PR action executed by `HostMcpServer` in `mcp_extra.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ForgeExtraAction {
    IssueList,
    IssueGet,
    IssueCreate,
    IssueComment,
    PrList,
    PrGet,
    PrCreate,
    PrReview,
    PrMerge,
}

/// Every `HostMcpServer` server-REST action delegated to `mcp_extra.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostExtraServerAction {
    SpacesChannelCreate,
    SpacesChannelUpdate,
    SpacesCategoryCreate,
    SpacesCategoryUpdate,
    SpacesMessageEdit,
    SpacesInviteCreate,
    SpacesReact,
    SpacesPin,
    SpacesMarkRead,
    SpacesDelete,
    SpacesRename,
    SpacesChannelArchive,
    SpacesChannelDelete,
    SpacesCategoryDelete,
    SpacesMessageDelete,
    SpacesMemberRemove,
    SpacesMemberBan,
    SpacesMemberTimeout,
    SpacesMemberRoles,
    SpacesRoleSave,
    SpacesRoleDelete,
    SpacesInviteRevoke,
    LibrarySave,
    LibraryRename,
    LibraryDelete,
    LibraryCommentsDelete,
    LibraryVersionsList,
    LibraryVersionRestore,
    NotebookCreate,
    NotebookRead,
    NotebookWrite,
    NotebookMove,
    CanvasRead,
    CanvasDraw,
    CalendarUndo,
    PagesAddToLibrary,
}

/// Every headless office action (`docs`, `sheets`, `slides`) executed by `HostMcpServer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HeadlessOfficeAction {
    DocsRead,
    DocsFind,
    DocsEdit,
    DocsRender,
    DocsExport,
    SheetsRead,
    SheetsEdit,
    SlidesRead,
    SlidesEdit,
    SlidesRender,
}

impl HeadlessOfficeAction {
    pub const fn domain_and_action(self) -> (&'static str, &'static str) {
        match self {
            Self::DocsRead => ("docs", "read"),
            Self::DocsFind => ("docs", "find"),
            Self::DocsEdit => ("docs", "edit"),
            Self::DocsRender => ("docs", "render"),
            Self::DocsExport => ("docs", "export"),
            Self::SheetsRead => ("sheets", "read"),
            Self::SheetsEdit => ("sheets", "edit"),
            Self::SlidesRead => ("slides", "read"),
            Self::SlidesEdit => ("slides", "edit"),
            Self::SlidesRender => ("slides", "render"),
        }
    }
}

/// Exhaustive enum of every action executed by `HostMcpServer`.
/// Matching on this enum without `_ =>` guarantees every host action has code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostAction {
    // Local host execution
    CommandClonePrepare,
    CommandRun,
    CommandInstall,
    CommandTest,
    CommandDiff,
    ForgeBranchPush,
    ForgePrCreateDraft,
    ForgeExtra(ForgeExtraAction),
    Worktree(WorktreeHostAction),
    FilesPlaces,
    FilesList,
    FilesRead,
    FilesWrite,
    FilesEdit,
    FilesMove,
    FilesTrash,
    FilesExtra(FilesExtraAction),
    Device(DeviceHostAction),
    ChatWork(ChatWorkAction),
    ProjectsList,
    ProjectsSearch,
    AgentsList,
    AgentsStart,
    AgentsWait,
    AgentsMessage,
    AgentsSendMessage,
    AgentsStop,
    BotsUpdateSelf,
    BotsPropose,
    BotsChecklist,
    ProposalsCreate,
    SecretsRequest,
    SecretsHttp,
    AutomationsList,
    AutomationsGet,
    AutomationsSave,
    AutomationsSetEnabled,
    AutomationsTrash,
    AutomationsRunNow,
    AutomationsHistory,
    Browser(BrowserHostAction),
    Mcp(McpStep),
    DeviceStep(DeviceStep),
    ForgeStep(ForgeStep),
    SpaceStep(SpaceStep),

    // Server REST execution (authenticated via capability-limited run pass)
    PermissionsRead,
    MemoryRecall,
    MemoryOpen,
    MemoryRemember,
    MemoryForget,
    PagesList,
    PagesGet,
    PagesCreate,
    PagesUpdate,
    PagesTrash,
    PagesRestore,
    CalendarRead,
    CalendarAvailability,
    CalendarChange,
    SpacesList,
    SpacesInfo,
    SpacesChannelsList,
    SpacesMessagesRead,
    SpacesThreadRead,
    SpacesMessagesSearch,
    SpacesMembersList,
    SpacesRolesList,
    SpacesMessageSend,
    Team(TeamAction),
    LibraryList,
    LibraryGet,
    LibraryRead,
    LibraryCommentsList,
    LibraryCommentsReply,
    LibraryCommentsResolve,
    BotsList,
    BotsGet,
    BotsJobHistory,
    BotsAsk,
    BotsDelegate,
    Office(HeadlessOfficeAction),
    WorkspacesList,
    ChatsList,
    ChatsRead,
    ChatsSharedList,
    ChatsSharedRead,
    ComputersList,
    ExtraServer(HostExtraServerAction),
}

/// Exhaustive enum of every window-hosted action (`app.*`, `theme.*`, `preview.*`, `build.*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowAction {
    AppUiState,
    AppNavigate,
    AppSettingsGet,
    AppSettingsUpdate,
    AppNotify,
    ThemeGet,
    ThemeSet,
    PreviewList,
    PreviewOpen,
    BuildListFolders,
    BuildAddFolder,
    BuildListThreads,
    BuildCreateThread,
    BuildOpenThread,
    Step(WindowStep),
    Hub(HubStep),
    Own(OwnStep),
}

/// Exhaustive enum of every desktop-app-bridged action (`orchestration.*` and desktop-only
/// `files.{reveal,tag,history,restore}`). Executed via `AppAsk::DesktopTool` when Misty is open,
/// and returns `WINDOW_CLOSED_MESSAGE` immediately when Misty is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesktopAction {
    FilesReveal,
    FilesHistory,
    FilesRestore,
    FilesTag,
    OrchestrationRunCreate,
    OrchestrationRunUse,
    OrchestrationRunCurrent,
    OrchestrationRunList,
    OrchestrationRunShow,
    OrchestrationTaskCreate,
    OrchestrationTaskList,
    OrchestrationTaskUpdate,
    OrchestrationGateCreate,
    OrchestrationGateResolve,
    OrchestrationGateList,
    OrchestrationDispatch,
    OrchestrationWorkerStart,
    OrchestrationDispatchShow,
    OrchestrationBrief,
    OrchestrationWorkerShow,
    OrchestrationWorkerRead,
    OrchestrationWorkerList,
    OrchestrationWorkerStop,
    OrchestrationWorkerKeepOpen,
    OrchestrationWorkerRetain,
    OrchestrationWorkerRelease,
    OrchestrationWorkerAbandon,
    OrchestrationApprove,
    OrchestrationDeny,
    OrchestrationRequestShow,
    OrchestrationSend,
    OrchestrationAsk,
    OrchestrationReply,
    OrchestrationInbox,
    OrchestrationCheck,
    OrchestrationReset,
    /// One of the tools for the owner's own screen.
    Computer(ComputerAction),
}

impl DesktopAction {
    /// Returns the desktop `LocalToolCall` tool name and optional sub-action field value.
    pub const fn desktop_tool_and_action(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::FilesReveal => ("files.reveal", None),
            Self::FilesHistory => ("files.history", None),
            Self::FilesRestore => ("files.restore", None),
            Self::FilesTag => ("files.tag", None),
            Self::OrchestrationRunCreate => ("agent.orchestration", Some("run-create")),
            Self::OrchestrationRunUse => ("agent.orchestration", Some("run-use")),
            Self::OrchestrationRunCurrent => ("agent.orchestration", Some("run-current")),
            Self::OrchestrationRunList => ("agent.orchestration", Some("run-list")),
            Self::OrchestrationRunShow => ("agent.orchestration", Some("run-show")),
            Self::OrchestrationTaskCreate => ("agent.orchestration", Some("task-create")),
            Self::OrchestrationTaskList => ("agent.orchestration", Some("task-list")),
            Self::OrchestrationTaskUpdate => ("agent.orchestration", Some("task-update")),
            Self::OrchestrationGateCreate => ("agent.orchestration", Some("gate-create")),
            Self::OrchestrationGateResolve => ("agent.orchestration", Some("gate-resolve")),
            Self::OrchestrationGateList => ("agent.orchestration", Some("gate-list")),
            Self::OrchestrationDispatch => ("agent.orchestration", Some("dispatch")),
            Self::OrchestrationWorkerStart => ("agent.orchestration", Some("worker-start")),
            Self::OrchestrationDispatchShow => ("agent.orchestration", Some("dispatch-show")),
            Self::OrchestrationBrief => ("agent.orchestration", Some("brief")),
            Self::OrchestrationWorkerShow => ("agent.orchestration", Some("worker-show")),
            Self::OrchestrationWorkerRead => ("agent.orchestration", Some("worker-read")),
            Self::OrchestrationWorkerList => ("agent.orchestration", Some("worker-list")),
            Self::OrchestrationWorkerStop => ("agent.orchestration", Some("worker-stop")),
            Self::OrchestrationWorkerKeepOpen => ("agent.orchestration", Some("worker-keep-open")),
            Self::OrchestrationWorkerRetain => ("agent.orchestration", Some("worker-retain")),
            Self::OrchestrationWorkerRelease => ("agent.orchestration", Some("worker-release")),
            Self::OrchestrationWorkerAbandon => ("agent.orchestration", Some("worker-abandon")),
            Self::OrchestrationApprove => ("agent.orchestration", Some("approve")),
            Self::OrchestrationDeny => ("agent.orchestration", Some("deny")),
            Self::OrchestrationRequestShow => ("agent.orchestration", Some("request-show")),
            Self::OrchestrationSend => ("agent.orchestration", Some("send")),
            Self::OrchestrationAsk => ("agent.orchestration", Some("ask")),
            Self::OrchestrationReply => ("agent.orchestration", Some("reply")),
            Self::OrchestrationInbox => ("agent.orchestration", Some("inbox")),
            Self::OrchestrationCheck => ("agent.orchestration", Some("check")),
            Self::OrchestrationReset => ("agent.orchestration", Some("reset")),
            Self::Computer(action) => (action.tool(), None),
        }
    }
}

impl ActionId {
    /// Maps an `ActionId` to its exhaustive `HostAction` when executed on `HostMcpServer`.
    pub const fn as_host_action(self) -> Option<HostAction> {
        use BrowserHostAction as Br;
        use DeviceHostAction as Dv;
        use FilesExtraAction as Fx;
        use ForgeExtraAction as Fe;
        use HeadlessOfficeAction as Off;
        use HostAction as H;
        use HostExtraServerAction as Ex;
        use TeamAction as Tm;
        use WorktreeHostAction as Wt;

        match self {
            // Local host execution
            Self::CommandClonePrepare => Some(H::CommandClonePrepare),
            Self::CommandRun => Some(H::CommandRun),
            Self::CommandInstall => Some(H::CommandInstall),
            Self::CommandTest => Some(H::CommandTest),
            Self::CommandDiff => Some(H::CommandDiff),
            Self::ForgeBranchPush => Some(H::ForgeBranchPush),
            Self::ForgePrCreateDraft => Some(H::ForgePrCreateDraft),
            Self::ForgeIssueList => Some(H::ForgeExtra(Fe::IssueList)),
            Self::ForgeIssueGet => Some(H::ForgeExtra(Fe::IssueGet)),
            Self::ForgeIssueCreate => Some(H::ForgeExtra(Fe::IssueCreate)),
            Self::ForgeIssueComment => Some(H::ForgeExtra(Fe::IssueComment)),
            Self::ForgePrList => Some(H::ForgeExtra(Fe::PrList)),
            Self::ForgePrGet => Some(H::ForgeExtra(Fe::PrGet)),
            Self::ForgePrCreate => Some(H::ForgeExtra(Fe::PrCreate)),
            Self::ForgePrReview => Some(H::ForgeExtra(Fe::PrReview)),
            Self::ForgePrMerge => Some(H::ForgeExtra(Fe::PrMerge)),
            Self::WorktreeList => Some(H::Worktree(Wt::List)),
            Self::WorktreeStatus => Some(H::Worktree(Wt::Status)),
            Self::WorktreeCreate => Some(H::Worktree(Wt::Create)),
            Self::WorktreeSettle => Some(H::Worktree(Wt::Settle)),
            Self::WorktreeRemove => Some(H::Worktree(Wt::Remove)),
            Self::FilesPlaces => Some(H::FilesPlaces),
            Self::FilesList => Some(H::FilesList),
            Self::FilesRead => Some(H::FilesRead),
            Self::FilesWrite => Some(H::FilesWrite),
            Self::FilesEdit => Some(H::FilesEdit),
            Self::FilesMove => Some(H::FilesMove),
            Self::FilesTrash => Some(H::FilesTrash),
            Self::FilesSearch => Some(H::FilesExtra(Fx::Search)),
            Self::FilesInfo => Some(H::FilesExtra(Fx::Info)),
            Self::FilesStat => Some(H::FilesExtra(Fx::Stat)),
            Self::FilesGlob => Some(H::FilesExtra(Fx::Glob)),
            Self::FilesGrep => Some(H::FilesExtra(Fx::Grep)),
            Self::FilesSearchContent => Some(H::FilesExtra(Fx::SearchContent)),
            Self::FilesCreateFolder => Some(H::FilesExtra(Fx::CreateFolder)),
            Self::FilesRename => Some(H::FilesExtra(Fx::Rename)),
            Self::FilesCopy => Some(H::FilesExtra(Fx::Copy)),
            Self::FilesZip => Some(H::FilesExtra(Fx::Zip)),
            Self::FilesExtract => Some(H::FilesExtra(Fx::Extract)),
            Self::FilesDelete => Some(H::FilesExtra(Fx::Delete)),
            Self::DeviceList => Some(H::Device(Dv::List)),
            Self::DeviceBoot => Some(H::Device(Dv::Boot)),
            Self::DeviceOpenUrl => Some(H::Device(Dv::OpenUrl)),
            Self::DeviceScreenshot => Some(H::Device(Dv::Screenshot)),
            Self::DeviceTap => Some(H::Device(Dv::Tap)),
            Self::DeviceSwipe => Some(H::Device(Dv::Swipe)),
            Self::DeviceTypeText => Some(H::Device(Dv::TypeText)),
            Self::DeviceRotate => Some(H::Device(Dv::Rotate)),
            Self::PortsForward => Some(H::Device(Dv::PortsForward)),
            Self::PortsList => Some(H::Device(Dv::PortsList)),
            Self::PortsClose => Some(H::Device(Dv::PortsClose)),
            Self::ProofRun => Some(H::ChatWork(ChatWorkAction::ProofRun)),
            Self::ProofAdd => Some(H::ChatWork(ChatWorkAction::ProofAdd)),
            Self::ProofChecklist => Some(H::ChatWork(ChatWorkAction::ProofChecklist)),
            Self::ProofRead => Some(H::ChatWork(ChatWorkAction::ProofRead)),
            Self::WakeAt => Some(H::ChatWork(ChatWorkAction::WakeAt)),
            Self::WakeCommand => Some(H::ChatWork(ChatWorkAction::WakeCommand)),
            Self::WakeChat => Some(H::ChatWork(ChatWorkAction::WakeChat)),
            Self::WakeList => Some(H::ChatWork(ChatWorkAction::WakeList)),
            Self::WakeCancel => Some(H::ChatWork(ChatWorkAction::WakeCancel)),
            Self::SwarmRead => Some(H::ChatWork(ChatWorkAction::SwarmRead)),
            Self::SwarmPlan => Some(H::ChatWork(ChatWorkAction::SwarmPlan)),
            Self::SwarmNote => Some(H::ChatWork(ChatWorkAction::SwarmNote)),
            Self::SwarmMessage => Some(H::ChatWork(ChatWorkAction::SwarmMessage)),
            Self::SwarmAnswer => Some(H::ChatWork(ChatWorkAction::SwarmAnswer)),
            Self::SwarmReport => Some(H::ChatWork(ChatWorkAction::SwarmReport)),
            Self::SwarmAsk => Some(H::ChatWork(ChatWorkAction::SwarmAsk)),
            Self::SwarmStop => Some(H::ChatWork(ChatWorkAction::SwarmStop)),
            Self::SwarmIntegrate => Some(H::ChatWork(ChatWorkAction::SwarmIntegrate)),
            Self::SwarmFinish => Some(H::ChatWork(ChatWorkAction::SwarmFinish)),
            Self::ProjectsList => Some(H::ProjectsList),
            Self::ProjectsSearch => Some(H::ProjectsSearch),
            Self::AgentsList => Some(H::AgentsList),
            Self::AgentsStart => Some(H::AgentsStart),
            Self::AgentsWait => Some(H::AgentsWait),
            Self::AgentsMessage => Some(H::AgentsMessage),
            Self::AgentsSendMessage => Some(H::AgentsSendMessage),
            Self::AgentsStop => Some(H::AgentsStop),
            Self::BotsUpdateSelf => Some(H::BotsUpdateSelf),
            Self::BotsPropose => Some(H::BotsPropose),
            Self::BotsChecklist => Some(H::BotsChecklist),
            Self::ProposalsCreate => Some(H::ProposalsCreate),
            Self::SecretsRequest => Some(H::SecretsRequest),
            Self::SecretsHttp => Some(H::SecretsHttp),
            Self::BrowserOpen => Some(H::Browser(Br::Open)),
            Self::BrowserClose => Some(H::Browser(Br::Close)),
            Self::BrowserRead => Some(H::Browser(Br::Read)),
            Self::BrowserSnapshot => Some(H::Browser(Br::Snapshot)),
            Self::BrowserFind => Some(H::Browser(Br::Find)),
            Self::BrowserScroll => Some(H::Browser(Br::Scroll)),
            Self::BrowserVisual => Some(H::Browser(Br::Visual)),
            Self::BrowserWait => Some(H::Browser(Br::Wait)),
            Self::BrowserPdf => Some(H::Browser(Br::Pdf)),
            Self::BrowserDownloadsList => Some(H::Browser(Br::DownloadsList)),
            Self::BrowserSearch => Some(H::Browser(Br::Search)),
            Self::BrowserClick => Some(H::Browser(Br::Click)),
            Self::BrowserType => Some(H::Browser(Br::Type)),
            Self::BrowserSignIn => Some(H::Browser(Br::SignIn)),
            Self::Page(step) => Some(H::Browser(Br::Step(step))),
            Self::Mcp(step) => Some(H::Mcp(step)),
            Self::DeviceStep(step) => Some(H::DeviceStep(step)),
            Self::ForgeStep(step) => Some(H::ForgeStep(step)),
            Self::SpaceStep(step) => Some(H::SpaceStep(step)),

            // Server REST execution
            Self::PermissionsRead => Some(H::PermissionsRead),
            Self::MemoryRecall => Some(H::MemoryRecall),
            Self::MemoryOpen => Some(H::MemoryOpen),
            Self::MemoryRemember => Some(H::MemoryRemember),
            Self::MemoryForget => Some(H::MemoryForget),
            Self::PagesList => Some(H::PagesList),
            Self::PagesGet => Some(H::PagesGet),
            Self::PagesCreate => Some(H::PagesCreate),
            Self::PagesUpdate => Some(H::PagesUpdate),
            Self::PagesTrash => Some(H::PagesTrash),
            Self::PagesRestore => Some(H::PagesRestore),
            Self::PagesAddToLibrary => Some(H::ExtraServer(Ex::PagesAddToLibrary)),
            Self::CalendarRead => Some(H::CalendarRead),
            Self::CalendarAvailability => Some(H::CalendarAvailability),
            Self::CalendarChange => Some(H::CalendarChange),
            Self::CalendarUndo => Some(H::ExtraServer(Ex::CalendarUndo)),
            Self::SpacesList => Some(H::SpacesList),
            Self::SpacesInfo => Some(H::SpacesInfo),
            Self::SpacesChannelsList => Some(H::SpacesChannelsList),
            Self::SpacesChannelCreate => Some(H::ExtraServer(Ex::SpacesChannelCreate)),
            Self::SpacesChannelUpdate => Some(H::ExtraServer(Ex::SpacesChannelUpdate)),
            Self::SpacesCategoryCreate => Some(H::ExtraServer(Ex::SpacesCategoryCreate)),
            Self::SpacesCategoryUpdate => Some(H::ExtraServer(Ex::SpacesCategoryUpdate)),
            Self::SpacesMessagesRead => Some(H::SpacesMessagesRead),
            Self::SpacesThreadRead => Some(H::SpacesThreadRead),
            Self::SpacesMessagesSearch => Some(H::SpacesMessagesSearch),
            Self::SpacesMessageSend => Some(H::SpacesMessageSend),
            Self::SpacesMessageEdit => Some(H::ExtraServer(Ex::SpacesMessageEdit)),
            Self::SpacesInviteCreate => Some(H::ExtraServer(Ex::SpacesInviteCreate)),
            Self::SpacesMembersList => Some(H::SpacesMembersList),
            Self::SpacesRolesList => Some(H::SpacesRolesList),
            Self::SpacesReact => Some(H::ExtraServer(Ex::SpacesReact)),
            Self::SpacesPin => Some(H::ExtraServer(Ex::SpacesPin)),
            Self::SpacesMarkRead => Some(H::ExtraServer(Ex::SpacesMarkRead)),
            Self::SpacesDelete => Some(H::ExtraServer(Ex::SpacesDelete)),
            Self::SpacesRename => Some(H::ExtraServer(Ex::SpacesRename)),
            Self::SpacesChannelArchive => Some(H::ExtraServer(Ex::SpacesChannelArchive)),
            Self::SpacesChannelDelete => Some(H::ExtraServer(Ex::SpacesChannelDelete)),
            Self::SpacesCategoryDelete => Some(H::ExtraServer(Ex::SpacesCategoryDelete)),
            Self::SpacesMessageDelete => Some(H::ExtraServer(Ex::SpacesMessageDelete)),
            Self::SpacesMemberRemove => Some(H::ExtraServer(Ex::SpacesMemberRemove)),
            Self::SpacesMemberBan => Some(H::ExtraServer(Ex::SpacesMemberBan)),
            Self::SpacesMemberTimeout => Some(H::ExtraServer(Ex::SpacesMemberTimeout)),
            Self::SpacesMemberRoles => Some(H::ExtraServer(Ex::SpacesMemberRoles)),
            Self::SpacesRoleSave => Some(H::ExtraServer(Ex::SpacesRoleSave)),
            Self::SpacesRoleDelete => Some(H::ExtraServer(Ex::SpacesRoleDelete)),
            Self::SpacesInviteRevoke => Some(H::ExtraServer(Ex::SpacesInviteRevoke)),
            Self::TeamsList => Some(H::Team(Tm::List)),
            Self::TeamsGet => Some(H::Team(Tm::Get)),
            Self::TeamsCreate => Some(H::Team(Tm::Create)),
            Self::TeamsUpdate => Some(H::Team(Tm::Update)),
            Self::TeamsSetupGet => Some(H::Team(Tm::SetupGet)),
            Self::TeamsSetupUpdate => Some(H::Team(Tm::SetupUpdate)),
            Self::TeamsTaskList => Some(H::Team(Tm::TaskList)),
            Self::TeamsTaskGet => Some(H::Team(Tm::TaskGet)),
            Self::TeamsTaskSearch => Some(H::Team(Tm::TaskSearch)),
            Self::TeamsTaskCreate => Some(H::Team(Tm::TaskCreate)),
            Self::TeamsTaskUpdate => Some(H::Team(Tm::TaskUpdate)),
            Self::TeamsTaskMove => Some(H::Team(Tm::TaskMove)),
            Self::TeamsTaskDuplicate => Some(H::Team(Tm::TaskDuplicate)),
            Self::TeamsTaskCommentAdd => Some(H::Team(Tm::TaskCommentAdd)),
            Self::TeamsCommentEdit => Some(H::Team(Tm::CommentEdit)),
            Self::TeamsTaskAttach => Some(H::Team(Tm::TaskAttach)),
            Self::TeamsTaskLinkAdd => Some(H::Team(Tm::TaskLinkAdd)),
            Self::TeamsTaskRelationAdd => Some(H::Team(Tm::TaskRelationAdd)),
            Self::TeamsTaskDelete => Some(H::Team(Tm::TaskDelete)),
            Self::TeamsDelete => Some(H::Team(Tm::Delete)),
            Self::TeamsLabelManage => Some(H::Team(Tm::LabelManage)),
            Self::TeamsLabelDelete => Some(H::Team(Tm::LabelDelete)),
            Self::TeamsCommentDelete => Some(H::Team(Tm::CommentDelete)),
            Self::TeamsProjectList => Some(H::Team(Tm::ProjectList)),
            Self::TeamsProjectGet => Some(H::Team(Tm::ProjectGet)),
            Self::TeamsProjectCreate => Some(H::Team(Tm::ProjectCreate)),
            Self::TeamsProjectUpdate => Some(H::Team(Tm::ProjectUpdate)),
            Self::TeamsProjectUpdateAdd => Some(H::Team(Tm::ProjectUpdateAdd)),
            Self::TeamsProjectDelete => Some(H::Team(Tm::ProjectDelete)),
            Self::LibraryList => Some(H::LibraryList),
            Self::LibraryGet => Some(H::LibraryGet),
            Self::LibraryRead => Some(H::LibraryRead),
            Self::LibraryCommentsList => Some(H::LibraryCommentsList),
            Self::LibraryCommentsReply => Some(H::LibraryCommentsReply),
            Self::LibraryCommentsResolve => Some(H::LibraryCommentsResolve),
            Self::LibrarySave => Some(H::ExtraServer(Ex::LibrarySave)),
            Self::LibraryRename => Some(H::ExtraServer(Ex::LibraryRename)),
            Self::LibraryDelete => Some(H::ExtraServer(Ex::LibraryDelete)),
            Self::LibraryCommentsDelete => Some(H::ExtraServer(Ex::LibraryCommentsDelete)),
            Self::LibraryVersionsList => Some(H::ExtraServer(Ex::LibraryVersionsList)),
            Self::LibraryVersionRestore => Some(H::ExtraServer(Ex::LibraryVersionRestore)),
            Self::AutomationsList => Some(H::AutomationsList),
            Self::AutomationsGet => Some(H::AutomationsGet),
            Self::AutomationsSave => Some(H::AutomationsSave),
            Self::AutomationsSetEnabled => Some(H::AutomationsSetEnabled),
            Self::AutomationsTrash => Some(H::AutomationsTrash),
            Self::AutomationsRunNow => Some(H::AutomationsRunNow),
            Self::AutomationsHistory => Some(H::AutomationsHistory),
            Self::BotsList => Some(H::BotsList),
            Self::BotsGet => Some(H::BotsGet),
            Self::BotsJobHistory => Some(H::BotsJobHistory),
            Self::BotsAsk => Some(H::BotsAsk),
            Self::BotsDelegate => Some(H::BotsDelegate),
            Self::DocsRead => Some(H::Office(Off::DocsRead)),
            Self::DocsFind => Some(H::Office(Off::DocsFind)),
            Self::DocsEdit => Some(H::Office(Off::DocsEdit)),
            Self::DocsRender => Some(H::Office(Off::DocsRender)),
            Self::DocsExport => Some(H::Office(Off::DocsExport)),
            Self::SheetsRead => Some(H::Office(Off::SheetsRead)),
            Self::SheetsEdit => Some(H::Office(Off::SheetsEdit)),
            Self::SlidesRead => Some(H::Office(Off::SlidesRead)),
            Self::SlidesEdit => Some(H::Office(Off::SlidesEdit)),
            Self::SlidesRender => Some(H::Office(Off::SlidesRender)),
            Self::NotebookCreate => Some(H::ExtraServer(Ex::NotebookCreate)),
            Self::NotebookRead => Some(H::ExtraServer(Ex::NotebookRead)),
            Self::NotebookWrite => Some(H::ExtraServer(Ex::NotebookWrite)),
            Self::NotebookMove => Some(H::ExtraServer(Ex::NotebookMove)),
            Self::CanvasRead => Some(H::ExtraServer(Ex::CanvasRead)),
            Self::CanvasDraw => Some(H::ExtraServer(Ex::CanvasDraw)),
            Self::WorkspacesList => Some(H::WorkspacesList),
            Self::ChatsList => Some(H::ChatsList),
            Self::ChatsRead => Some(H::ChatsRead),
            Self::ChatsSharedList => Some(H::ChatsSharedList),
            Self::ChatsSharedRead => Some(H::ChatsSharedRead),
            Self::ComputersList => Some(H::ComputersList),

            // Non-host actions: Window, DesktopApp (chat-only), or Disallowed
            Self::BotsUpdatePermissions
            | Self::BrowserPay
            | Self::AccountSecurityChange
            | Self::Computer(_)
            | Self::AppUiState
            | Self::AppNavigate
            | Self::AppSettingsGet
            | Self::AppSettingsUpdate
            | Self::AppNotify
            | Self::ThemeGet
            | Self::ThemeSet
            | Self::PreviewList
            | Self::PreviewOpen
            | Self::BuildListFolders
            | Self::BuildAddFolder
            | Self::BuildListThreads
            | Self::BuildCreateThread
            | Self::BuildOpenThread
            | Self::FilesReveal
            | Self::FilesHistory
            | Self::FilesRestore
            | Self::FilesTag
            | Self::OrchestrationRunCreate
            | Self::OrchestrationRunUse
            | Self::OrchestrationRunCurrent
            | Self::OrchestrationRunList
            | Self::OrchestrationRunShow
            | Self::OrchestrationTaskCreate
            | Self::OrchestrationTaskList
            | Self::OrchestrationTaskUpdate
            | Self::OrchestrationGateCreate
            | Self::OrchestrationGateResolve
            | Self::OrchestrationGateList
            | Self::OrchestrationDispatch
            | Self::OrchestrationWorkerStart
            | Self::OrchestrationDispatchShow
            | Self::OrchestrationBrief
            | Self::OrchestrationWorkerShow
            | Self::OrchestrationWorkerRead
            | Self::OrchestrationWorkerList
            | Self::OrchestrationWorkerStop
            | Self::OrchestrationWorkerKeepOpen
            | Self::OrchestrationWorkerRetain
            | Self::OrchestrationWorkerRelease
            | Self::OrchestrationWorkerAbandon
            | Self::OrchestrationApprove
            | Self::OrchestrationDeny
            | Self::OrchestrationRequestShow
            | Self::OrchestrationSend
            | Self::OrchestrationAsk
            | Self::OrchestrationReply
            | Self::OrchestrationInbox
            | Self::OrchestrationCheck
            | Self::OrchestrationReset
            | Self::WindowStep(_)
            | Self::Hub(_)
            | Self::Own(_) => None,
        }
    }

    /// Maps an `ActionId` to its exhaustive `WindowAction` when executed in the desktop window.
    pub const fn as_window_action(self) -> Option<WindowAction> {
        match self {
            Self::AppUiState => Some(WindowAction::AppUiState),
            Self::AppNavigate => Some(WindowAction::AppNavigate),
            Self::AppSettingsGet => Some(WindowAction::AppSettingsGet),
            Self::AppSettingsUpdate => Some(WindowAction::AppSettingsUpdate),
            Self::AppNotify => Some(WindowAction::AppNotify),
            Self::ThemeGet => Some(WindowAction::ThemeGet),
            Self::ThemeSet => Some(WindowAction::ThemeSet),
            Self::PreviewList => Some(WindowAction::PreviewList),
            Self::PreviewOpen => Some(WindowAction::PreviewOpen),
            Self::BuildListFolders => Some(WindowAction::BuildListFolders),
            Self::BuildAddFolder => Some(WindowAction::BuildAddFolder),
            Self::BuildListThreads => Some(WindowAction::BuildListThreads),
            Self::BuildCreateThread => Some(WindowAction::BuildCreateThread),
            Self::BuildOpenThread => Some(WindowAction::BuildOpenThread),
            Self::WindowStep(step) => Some(WindowAction::Step(step)),
            Self::Hub(step) => Some(WindowAction::Hub(step)),
            Self::Own(step) => Some(WindowAction::Own(step)),
            _ => None,
        }
    }

    /// Maps an `ActionId` to its exhaustive `DesktopAction` when bridged via `AppAsk::DesktopTool`.
    pub const fn as_desktop_action(self) -> Option<DesktopAction> {
        use DesktopAction as D;
        match self {
            Self::FilesReveal => Some(D::FilesReveal),
            Self::FilesHistory => Some(D::FilesHistory),
            Self::FilesRestore => Some(D::FilesRestore),
            Self::FilesTag => Some(D::FilesTag),
            Self::OrchestrationRunCreate => Some(D::OrchestrationRunCreate),
            Self::OrchestrationRunUse => Some(D::OrchestrationRunUse),
            Self::OrchestrationRunCurrent => Some(D::OrchestrationRunCurrent),
            Self::OrchestrationRunList => Some(D::OrchestrationRunList),
            Self::OrchestrationRunShow => Some(D::OrchestrationRunShow),
            Self::OrchestrationTaskCreate => Some(D::OrchestrationTaskCreate),
            Self::OrchestrationTaskList => Some(D::OrchestrationTaskList),
            Self::OrchestrationTaskUpdate => Some(D::OrchestrationTaskUpdate),
            Self::OrchestrationGateCreate => Some(D::OrchestrationGateCreate),
            Self::OrchestrationGateResolve => Some(D::OrchestrationGateResolve),
            Self::OrchestrationGateList => Some(D::OrchestrationGateList),
            Self::OrchestrationDispatch => Some(D::OrchestrationDispatch),
            Self::OrchestrationWorkerStart => Some(D::OrchestrationWorkerStart),
            Self::OrchestrationDispatchShow => Some(D::OrchestrationDispatchShow),
            Self::OrchestrationBrief => Some(D::OrchestrationBrief),
            Self::OrchestrationWorkerShow => Some(D::OrchestrationWorkerShow),
            Self::OrchestrationWorkerRead => Some(D::OrchestrationWorkerRead),
            Self::OrchestrationWorkerList => Some(D::OrchestrationWorkerList),
            Self::OrchestrationWorkerStop => Some(D::OrchestrationWorkerStop),
            Self::OrchestrationWorkerKeepOpen => Some(D::OrchestrationWorkerKeepOpen),
            Self::OrchestrationWorkerRetain => Some(D::OrchestrationWorkerRetain),
            Self::OrchestrationWorkerRelease => Some(D::OrchestrationWorkerRelease),
            Self::OrchestrationWorkerAbandon => Some(D::OrchestrationWorkerAbandon),
            Self::OrchestrationApprove => Some(D::OrchestrationApprove),
            Self::OrchestrationDeny => Some(D::OrchestrationDeny),
            Self::OrchestrationRequestShow => Some(D::OrchestrationRequestShow),
            Self::OrchestrationSend => Some(D::OrchestrationSend),
            Self::OrchestrationAsk => Some(D::OrchestrationAsk),
            Self::OrchestrationReply => Some(D::OrchestrationReply),
            Self::OrchestrationInbox => Some(D::OrchestrationInbox),
            Self::OrchestrationCheck => Some(D::OrchestrationCheck),
            Self::OrchestrationReset => Some(D::OrchestrationReset),
            Self::Computer(action) => Some(D::Computer(action)),
            _ => None,
        }
    }
}
