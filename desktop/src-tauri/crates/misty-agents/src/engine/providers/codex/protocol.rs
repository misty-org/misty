// Generated once from codex-cli 0.173.0 --experimental (`codex app-server generate-json-schema`) by a generator that is not in this repository. Edit by hand, with care.
#![allow(clippy::large_enum_variant, clippy::enum_variant_names)]
use serde::{Deserialize, Serialize};

pub mod client_request {
    pub const INITIALIZE: &str = "initialize";
    pub const THREAD_START: &str = "thread/start";
    pub const THREAD_RESUME: &str = "thread/resume";
    pub const THREAD_FORK: &str = "thread/fork";
    pub const THREAD_GOAL_SET: &str = "thread/goal/set";
    pub const THREAD_GOAL_GET: &str = "thread/goal/get";
    pub const THREAD_GOAL_CLEAR: &str = "thread/goal/clear";
    pub const THREAD_COMPACT_START: &str = "thread/compact/start";
    pub const THREAD_BACKGROUND_TERMINALS_CLEAN: &str = "thread/backgroundTerminals/clean";
    pub const THREAD_BACKGROUND_TERMINALS_LIST: &str = "thread/backgroundTerminals/list";
    pub const THREAD_BACKGROUND_TERMINALS_TERMINATE: &str = "thread/backgroundTerminals/terminate";
    pub const THREAD_REVERT: &str = "thread/revert";
    pub const TURN_START: &str = "turn/start";
    pub const TURN_STEER: &str = "turn/steer";
    pub const TURN_INTERRUPT: &str = "turn/interrupt";
    pub const REVIEW_START: &str = "review/start";
    pub const ACCOUNT_RATE_LIMITS_READ: &str = "account/rateLimits/read";
}

pub mod server_request {
    pub const ITEM_COMMAND_EXECUTION_REQUEST_APPROVAL: &str =
        "item/commandExecution/requestApproval";
    pub const ITEM_FILE_CHANGE_REQUEST_APPROVAL: &str = "item/fileChange/requestApproval";
    pub const ITEM_TOOL_REQUEST_USER_INPUT: &str = "item/tool/requestUserInput";
    pub const MCP_SERVER_ELICITATION_REQUEST: &str = "mcpServer/elicitation/request";
    pub const ITEM_PERMISSIONS_REQUEST_APPROVAL: &str = "item/permissions/requestApproval";
    pub const ITEM_TOOL_CALL: &str = "item/tool/call";
}

pub mod notification {
    pub const ERROR: &str = "error";
    pub const THREAD_STARTED: &str = "thread/started";
    pub const THREAD_GOAL_UPDATED: &str = "thread/goal/updated";
    pub const THREAD_GOAL_CLEARED: &str = "thread/goal/cleared";
    pub const THREAD_TOKEN_USAGE_UPDATED: &str = "thread/tokenUsage/updated";
    pub const TURN_STARTED: &str = "turn/started";
    pub const TURN_COMPLETED: &str = "turn/completed";
    pub const HOOK_COMPLETED: &str = "hook/completed";
    pub const TURN_PLAN_UPDATED: &str = "turn/plan/updated";
    pub const ITEM_STARTED: &str = "item/started";
    pub const ITEM_COMPLETED: &str = "item/completed";
    pub const ITEM_AGENT_MESSAGE_DELTA: &str = "item/agentMessage/delta";
    pub const ITEM_PLAN_DELTA: &str = "item/plan/delta";
    pub const ITEM_COMMAND_EXECUTION_OUTPUT_DELTA: &str = "item/commandExecution/outputDelta";
    pub const SERVER_REQUEST_RESOLVED: &str = "serverRequest/resolved";
    pub const MCP_SERVER_STARTUP_STATUS_UPDATED: &str = "mcpServer/startupStatus/updated";
    pub const ACCOUNT_RATE_LIMITS_UPDATED: &str = "account/rateLimits/updated";
    pub const ITEM_REASONING_SUMMARY_TEXT_DELTA: &str = "item/reasoning/summaryTextDelta";
    pub const ITEM_REASONING_TEXT_DELTA: &str = "item/reasoning/textDelta";
    pub const THREAD_COMPACTED: &str = "thread/compacted";
    pub const MODEL_REROUTED: &str = "model/rerouted";
    pub const WARNING: &str = "warning";
    pub const DEPRECATION_NOTICE: &str = "deprecationNotice";
    pub const CONFIG_WARNING: &str = "configWarning";
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InitializeParams {
    #[serde(
        rename = "capabilities",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub capabilities: Option<InitializeCapabilities>,
    #[serde(rename = "clientInfo")]
    pub client_info: ClientInfo,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadStartParams {
    #[serde(
        rename = "approvalPolicy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approval_policy: Option<AskForApproval>,
    #[serde(rename = "config", default, skip_serializing_if = "Option::is_none")]
    pub config: Option<serde_json::Value>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(
        rename = "developerInstructions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub developer_instructions: Option<String>,
    #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(rename = "sandbox", default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<SandboxMode>,
    #[serde(
        rename = "serviceTier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadResumeParams {
    #[serde(
        rename = "approvalPolicy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approval_policy: Option<AskForApproval>,
    #[serde(rename = "config", default, skip_serializing_if = "Option::is_none")]
    pub config: Option<serde_json::Value>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(
        rename = "excludeTurns",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub exclude_turns: Option<bool>,
    #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(rename = "sandbox", default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<SandboxMode>,
    #[serde(
        rename = "serviceTier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier: Option<String>,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadForkParams {
    #[serde(
        rename = "approvalPolicy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approval_policy: Option<AskForApproval>,
    #[serde(rename = "config", default, skip_serializing_if = "Option::is_none")]
    pub config: Option<serde_json::Value>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(
        rename = "developerInstructions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub developer_instructions: Option<String>,
    #[serde(
        rename = "excludeTurns",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub exclude_turns: Option<bool>,
    #[serde(
        rename = "lastTurnId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub last_turn_id: Option<String>,
    #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(rename = "sandbox", default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<SandboxMode>,
    #[serde(
        rename = "serviceTier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier: Option<String>,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadRevertParams {
    #[serde(rename = "beforeTurnId")]
    pub before_turn_id: String,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadCompactStartParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnStartParams {
    #[serde(
        rename = "approvalPolicy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approval_policy: Option<AskForApproval>,
    #[serde(
        rename = "collaborationMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub collaboration_mode: Option<CollaborationMode>,
    #[serde(rename = "effort", default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<ReasoningEffort>,
    #[serde(rename = "input")]
    pub input: Vec<UserInput>,
    #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(
        rename = "serviceTier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier: Option<String>,
    #[serde(rename = "summary", default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<ReasoningSummary>,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnStartResponse {
    #[serde(rename = "turn")]
    pub turn: Turn,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnSteerParams {
    #[serde(
        rename = "clientUserMessageId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub client_user_message_id: Option<String>,
    #[serde(rename = "expectedTurnId")]
    pub expected_turn_id: String,
    #[serde(rename = "input")]
    pub input: Vec<UserInput>,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnInterruptParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CommandExecutionRequestApprovalParams {
    #[serde(
        rename = "additionalPermissions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_permissions: Option<AdditionalPermissionProfile>,
    #[serde(rename = "command", default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<LegacyAppPathString>,
    #[serde(
        rename = "networkApprovalContext",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub network_approval_context: Option<NetworkApprovalContext>,
    #[serde(
        rename = "proposedExecpolicyAmendment",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub proposed_execpolicy_amendment: Option<Vec<String>>,
    #[serde(rename = "reason", default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolRequestUserInputParams {
    #[serde(rename = "questions")]
    pub questions: Vec<ToolRequestUserInputQuestion>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ErrorNotification {
    #[serde(rename = "error")]
    pub error: TurnError,
    #[serde(rename = "willRetry")]
    pub will_retry: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadStartedNotification {
    #[serde(rename = "thread")]
    pub thread: Thread,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadTokenUsageUpdatedNotification {
    #[serde(rename = "tokenUsage")]
    pub token_usage: ThreadTokenUsage,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnPlanUpdatedNotification {
    #[serde(
        rename = "explanation",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub explanation: Option<String>,
    #[serde(rename = "plan")]
    pub plan: Vec<TurnPlanStep>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccountRateLimitsUpdatedNotification {
    #[serde(rename = "rateLimits")]
    pub rate_limits: RateLimitSnapshot,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InitializeCapabilities {
    #[serde(
        rename = "experimentalApi",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub experimental_api: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClientInfo {
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "title", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "version")]
    pub version: String,
}

pub type AbsolutePathBuf = String;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AskForApproval {
    Named(AskForApprovalName),
    Granular {
        #[serde(rename = "granular")]
        granular: AskForApprovalGranular,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SandboxMode {
    #[serde(rename = "read-only")]
    ReadOnly,
    #[serde(rename = "workspace-write")]
    WorkspaceWrite,
    #[serde(rename = "danger-full-access")]
    DangerFullAccess,
    #[serde(other)]
    Unknown,
}

pub type LegacyAppPathString = String;

pub type ReasoningEffort = String;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(
        rename = "parentThreadId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_thread_id: Option<String>,
    #[serde(rename = "source")]
    pub source: SessionSource,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollaborationMode {
    #[serde(rename = "mode")]
    pub mode: ModeKind,
    #[serde(rename = "settings")]
    pub settings: Settings,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum UserInput {
    #[serde(rename = "text")]
    Text {
        #[serde(rename = "text")]
        text: String,
        #[serde(
            rename = "text_elements",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        text_elements: Option<Vec<TextElement>>,
    },
    #[serde(rename = "image")]
    Image {
        #[serde(rename = "detail", default, skip_serializing_if = "Option::is_none")]
        detail: Option<ImageDetail>,
        #[serde(rename = "fileId", default, skip_serializing_if = "Option::is_none")]
        file_id: Option<String>,
        #[serde(rename = "url", default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    #[serde(rename = "localImage")]
    LocalImage {
        #[serde(rename = "detail", default, skip_serializing_if = "Option::is_none")]
        detail: Option<ImageDetail>,
        #[serde(rename = "path")]
        path: String,
    },
    #[serde(rename = "audio")]
    Audio {
        #[serde(rename = "fileId", default, skip_serializing_if = "Option::is_none")]
        file_id: Option<String>,
        #[serde(rename = "url", default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    #[serde(rename = "localAudio")]
    LocalAudio {
        #[serde(rename = "path")]
        path: String,
    },
    #[serde(rename = "skill")]
    Skill {
        #[serde(rename = "name")]
        name: String,
        #[serde(rename = "path")]
        path: String,
    },
    #[serde(rename = "mention")]
    Mention {
        #[serde(rename = "name")]
        name: String,
        #[serde(rename = "path")]
        path: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReasoningSummary {
    #[serde(rename = "auto")]
    Auto,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    #[serde(rename = "id")]
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AdditionalPermissionProfile {
    #[serde(
        rename = "fileSystem",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub file_system: Option<AdditionalFileSystemPermissions>,
    #[serde(rename = "network", default, skip_serializing_if = "Option::is_none")]
    pub network: Option<AdditionalNetworkPermissions>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CommandAction {
    #[serde(rename = "read")]
    Read {
        #[serde(rename = "command")]
        command: String,
        #[serde(rename = "name")]
        name: String,
        #[serde(rename = "path")]
        path: LegacyAppPathString,
    },
    #[serde(rename = "listFiles")]
    ListFiles {
        #[serde(rename = "command")]
        command: String,
        #[serde(rename = "path", default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    #[serde(rename = "search")]
    Search {
        #[serde(rename = "command")]
        command: String,
        #[serde(rename = "path", default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        #[serde(rename = "query", default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
    },
    #[serde(rename = "unknown")]
    Unknown {
        #[serde(rename = "command")]
        command: String,
    },
    #[serde(other)]
    Unrecognized,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetworkApprovalContext {
    #[serde(rename = "host")]
    pub host: String,
    #[serde(rename = "protocol")]
    pub protocol: NetworkApprovalProtocol,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RequestPermissionProfile {
    #[serde(
        rename = "fileSystem",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub file_system: Option<AdditionalFileSystemPermissions>,
    #[serde(rename = "network", default, skip_serializing_if = "Option::is_none")]
    pub network: Option<AdditionalNetworkPermissions>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolRequestUserInputQuestion {
    #[serde(rename = "header")]
    pub header: String,
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "isOther", default, skip_serializing_if = "Option::is_none")]
    pub is_other: Option<bool>,
    #[serde(rename = "options", default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<ToolRequestUserInputOption>>,
    #[serde(rename = "question")]
    pub question: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DynamicToolCallOutputContentItem {
    #[serde(rename = "inputText")]
    InputText {
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(rename = "inputImage")]
    InputImage {
        #[serde(rename = "imageUrl")]
        image_url: String,
    },
    #[serde(rename = "inputAudio")]
    InputAudio {
        #[serde(rename = "audioUrl")]
        audio_url: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnError {
    #[serde(
        rename = "additionalDetails",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_details: Option<String>,
    #[serde(
        rename = "codexErrorInfo",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub codex_error_info: Option<CodexErrorInfo>,
    #[serde(rename = "message")]
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadTokenUsage {
    #[serde(rename = "last")]
    pub last: TokenUsageBreakdown,
    #[serde(
        rename = "modelContextWindow",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub model_context_window: Option<i64>,
    #[serde(rename = "total")]
    pub total: TokenUsageBreakdown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnPlanStep {
    #[serde(rename = "status")]
    pub status: TurnPlanStepStatus,
    #[serde(rename = "step")]
    pub step: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ThreadItem {
    #[serde(rename = "userMessage")]
    UserMessage {
        #[serde(rename = "clientId", default, skip_serializing_if = "Option::is_none")]
        client_id: Option<String>,
        #[serde(rename = "content")]
        content: Vec<UserInput>,
        #[serde(rename = "id")]
        id: String,
    },
    #[serde(rename = "hookPrompt")]
    HookPrompt {
        #[serde(rename = "id")]
        id: String,
    },
    #[serde(rename = "agentMessage")]
    AgentMessage {
        #[serde(rename = "delivery", default, skip_serializing_if = "Option::is_none")]
        delivery: Option<AgentMessageDelivery>,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "phase", default, skip_serializing_if = "Option::is_none")]
        phase: Option<MessagePhase>,
        #[serde(rename = "questions", default, skip_serializing_if = "Option::is_none")]
        questions: Option<Vec<AsyncUserInputQuestion>>,
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(rename = "functionCallOutput")]
    FunctionCallOutput {
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "name")]
        name: String,
        #[serde(rename = "namespace", default, skip_serializing_if = "Option::is_none")]
        namespace: Option<String>,
        #[serde(rename = "output")]
        output: FunctionCallOutputBody,
    },
    #[serde(rename = "plan")]
    Plan {
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(rename = "reasoning")]
    Reasoning {
        #[serde(rename = "content", default, skip_serializing_if = "Option::is_none")]
        content: Option<Vec<String>>,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "summary", default, skip_serializing_if = "Option::is_none")]
        summary: Option<Vec<String>>,
    },
    #[serde(rename = "commandExecution")]
    CommandExecution {
        #[serde(
            rename = "aggregatedOutput",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        aggregated_output: Option<String>,
        #[serde(rename = "command")]
        command: String,
        #[serde(rename = "commandActions")]
        command_actions: Vec<CommandAction>,
        #[serde(rename = "cwd")]
        cwd: LegacyAppPathString,
        #[serde(rename = "exitCode", default, skip_serializing_if = "Option::is_none")]
        exit_code: Option<i64>,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "processId", default, skip_serializing_if = "Option::is_none")]
        process_id: Option<String>,
        #[serde(rename = "source", default, skip_serializing_if = "Option::is_none")]
        source: Option<CommandExecutionSource>,
        #[serde(rename = "status")]
        status: CommandExecutionStatus,
    },
    #[serde(rename = "fileChange")]
    FileChange {
        #[serde(rename = "changes")]
        changes: Vec<FileUpdateChange>,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "status")]
        status: PatchApplyStatus,
    },
    #[serde(rename = "mcpToolCall")]
    McpToolCall {
        #[serde(
            rename = "appContext",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        app_context: Option<McpToolCallAppContext>,
        #[serde(rename = "arguments")]
        arguments: serde_json::Value,
        #[serde(rename = "error", default, skip_serializing_if = "Option::is_none")]
        error: Option<McpToolCallError>,
        #[serde(rename = "id")]
        id: String,
        #[serde(
            rename = "mcpAppResourceUri",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        mcp_app_resource_uri: Option<String>,
        #[serde(rename = "mcpAppUi", default, skip_serializing_if = "Option::is_none")]
        mcp_app_ui: Option<McpAppUi>,
        #[serde(rename = "result", default, skip_serializing_if = "Option::is_none")]
        result: Option<McpToolCallResult>,
        #[serde(rename = "server")]
        server: String,
        #[serde(rename = "status")]
        status: McpToolCallStatus,
        #[serde(rename = "tool")]
        tool: String,
    },
    #[serde(rename = "dynamicToolCall")]
    DynamicToolCall {
        #[serde(rename = "arguments")]
        arguments: serde_json::Value,
        #[serde(
            rename = "contentItems",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        content_items: Option<Vec<DynamicToolCallOutputContentItem>>,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "namespace", default, skip_serializing_if = "Option::is_none")]
        namespace: Option<String>,
        #[serde(rename = "status")]
        status: DynamicToolCallStatus,
        #[serde(rename = "success", default, skip_serializing_if = "Option::is_none")]
        success: Option<bool>,
        #[serde(rename = "tool")]
        tool: String,
    },
    #[serde(rename = "collabAgentToolCall")]
    CollabAgentToolCall {
        #[serde(rename = "agentsStates")]
        agents_states: std::collections::BTreeMap<String, CollabAgentState>,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(rename = "prompt", default, skip_serializing_if = "Option::is_none")]
        prompt: Option<String>,
        #[serde(
            rename = "reasoningEffort",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        reasoning_effort: Option<ReasoningEffort>,
        #[serde(rename = "receiverThreadIds")]
        receiver_thread_ids: Vec<String>,
        #[serde(rename = "status")]
        status: CollabAgentToolCallStatus,
        #[serde(rename = "tool")]
        tool: CollabAgentTool,
    },
    #[serde(rename = "subAgentActivity")]
    SubAgentActivity {
        #[serde(rename = "agentPath")]
        agent_path: String,
        #[serde(rename = "agentThreadId")]
        agent_thread_id: String,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "kind")]
        kind: SubAgentActivityKind,
        #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(
            rename = "reasoningEffort",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        reasoning_effort: Option<ReasoningEffort>,
    },
    #[serde(rename = "webSearch")]
    WebSearch {
        #[serde(rename = "action", default, skip_serializing_if = "Option::is_none")]
        action: Option<WebSearchAction>,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "query")]
        query: String,
        #[serde(rename = "results", default, skip_serializing_if = "Option::is_none")]
        results: Option<Vec<serde_json::Value>>,
    },
    #[serde(rename = "imageView")]
    ImageView {
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "path")]
        path: LegacyAppPathString,
    },
    #[serde(rename = "sleep")]
    Sleep {
        #[serde(rename = "id")]
        id: String,
    },
    #[serde(rename = "imageGeneration")]
    ImageGeneration {
        #[serde(rename = "failure", default, skip_serializing_if = "Option::is_none")]
        failure: Option<ImageGenerationFailure>,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "result", default, skip_serializing_if = "Option::is_none")]
        result: Option<String>,
        #[serde(
            rename = "revisedPrompt",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        revised_prompt: Option<String>,
        #[serde(rename = "savedPath", default, skip_serializing_if = "Option::is_none")]
        saved_path: Option<AbsolutePathBuf>,
        #[serde(rename = "status")]
        status: String,
        #[serde(
            rename = "transparentBackground",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        transparent_background: Option<bool>,
    },
    #[serde(rename = "enteredReviewMode")]
    EnteredReviewMode {
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "review")]
        review: String,
    },
    #[serde(rename = "exitedReviewMode")]
    ExitedReviewMode {
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "review")]
        review: String,
    },
    #[serde(rename = "contextCompaction")]
    ContextCompaction {
        #[serde(rename = "id")]
        id: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RateLimitSnapshot {
    #[serde(
        rename = "individualLimit",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub individual_limit: Option<SpendControlLimitSnapshot>,
    #[serde(rename = "limitId", default, skip_serializing_if = "Option::is_none")]
    pub limit_id: Option<String>,
    #[serde(rename = "primary", default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<RateLimitWindow>,
    #[serde(rename = "secondary", default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<RateLimitWindow>,
    #[serde(
        rename = "spendControlReached",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub spend_control_reached: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AskForApprovalName {
    #[serde(rename = "untrusted")]
    Untrusted,
    #[serde(rename = "on-request")]
    OnRequest,
    #[serde(rename = "never")]
    Never,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AskForApprovalGranular {
    #[serde(rename = "mcp_elicitations")]
    pub mcp_elicitations: bool,
    #[serde(
        rename = "request_permissions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub request_permissions: Option<bool>,
    #[serde(rename = "rules")]
    pub rules: bool,
    #[serde(rename = "sandbox_approval")]
    pub sandbox_approval: bool,
    #[serde(
        rename = "skill_approval",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub skill_approval: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SessionSource {
    Named(SessionSourceName),
    Custom {
        #[serde(rename = "custom")]
        custom: String,
    },
    SubAgent {
        #[serde(rename = "subAgent")]
        sub_agent: SubAgentSource,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MessagePhase {
    #[serde(rename = "final_answer")]
    FinalAnswer,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FunctionCallOutputBody {
    V0(String),
    V1(Vec<FunctionCallOutputContentItem>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModeKind {
    #[serde(rename = "plan")]
    Plan,
    #[serde(rename = "default")]
    Default,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(
        rename = "developer_instructions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub developer_instructions: Option<String>,
    #[serde(rename = "model")]
    pub model: String,
    #[serde(
        rename = "reasoning_effort",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_effort: Option<ReasoningEffort>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextElement {
    #[serde(rename = "byteRange")]
    pub byte_range: ByteRange,
    #[serde(
        rename = "placeholder",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub placeholder: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageDetail {
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "low")]
    Low,
    #[serde(rename = "high")]
    High,
    #[serde(rename = "original")]
    Original,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TurnStatus {
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "interrupted")]
    Interrupted,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "inProgress")]
    InProgress,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AdditionalFileSystemPermissions {
    #[serde(rename = "entries", default, skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<FileSystemSandboxEntry>>,
    #[serde(rename = "read", default, skip_serializing_if = "Option::is_none")]
    pub read: Option<Vec<LegacyAppPathString>>,
    #[serde(rename = "write", default, skip_serializing_if = "Option::is_none")]
    pub write: Option<Vec<LegacyAppPathString>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AdditionalNetworkPermissions {
    #[serde(rename = "enabled", default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NetworkApprovalProtocol {
    #[serde(rename = "http")]
    Http,
    #[serde(rename = "https")]
    Https,
    #[serde(rename = "socks5Tcp")]
    Socks5Tcp,
    #[serde(rename = "socks5Udp")]
    Socks5Udp,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolRequestUserInputOption {
    #[serde(rename = "description")]
    pub description: String,
    #[serde(rename = "label")]
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CodexErrorInfo {
    Named(CodexErrorInfoName),
    HttpConnectionFailed {
        #[serde(rename = "httpConnectionFailed")]
        http_connection_failed: CodexErrorInfoHttpConnectionFailed,
    },
    ResponseStreamConnectionFailed {
        #[serde(rename = "responseStreamConnectionFailed")]
        response_stream_connection_failed: CodexErrorInfoResponseStreamConnectionFailed,
    },
    ResponseStreamDisconnected {
        #[serde(rename = "responseStreamDisconnected")]
        response_stream_disconnected: CodexErrorInfoResponseStreamDisconnected,
    },
    ResponseTooManyFailedAttempts {
        #[serde(rename = "responseTooManyFailedAttempts")]
        response_too_many_failed_attempts: CodexErrorInfoResponseTooManyFailedAttempts,
    },
    ActiveTurnNotSteerable {
        #[serde(rename = "activeTurnNotSteerable")]
        active_turn_not_steerable: CodexErrorInfoActiveTurnNotSteerable,
    },
    V5(serde_json::Value),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TokenUsageBreakdown {
    #[serde(
        rename = "cacheWriteInputTokens",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub cache_write_input_tokens: Option<i64>,
    #[serde(rename = "cachedInputTokens")]
    pub cached_input_tokens: i64,
    #[serde(rename = "inputTokens")]
    pub input_tokens: i64,
    #[serde(rename = "outputTokens")]
    pub output_tokens: i64,
    #[serde(rename = "reasoningOutputTokens")]
    pub reasoning_output_tokens: i64,
    #[serde(rename = "totalTokens")]
    pub total_tokens: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TurnPlanStepStatus {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "inProgress")]
    InProgress,
    #[serde(rename = "completed")]
    Completed,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentMessageDelivery {
    #[serde(rename = "async")]
    Async,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AsyncUserInputQuestion {
    #[serde(rename = "options", default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(rename = "title")]
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CommandExecutionSource {
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CommandExecutionStatus {
    #[serde(rename = "inProgress")]
    InProgress,
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "declined")]
    Declined,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileUpdateChange {
    #[serde(rename = "diff")]
    pub diff: String,
    #[serde(rename = "kind")]
    pub kind: PatchChangeKind,
    #[serde(rename = "path")]
    pub path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PatchApplyStatus {
    #[serde(rename = "inProgress")]
    InProgress,
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "declined")]
    Declined,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct McpToolCallAppContext {
    #[serde(
        rename = "resourceUri",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub resource_uri: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct McpToolCallError {
    #[serde(rename = "message")]
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpAppUi {
    #[serde(rename = "resourceUri")]
    pub resource_uri: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct McpToolCallResult {
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Value>,
    #[serde(rename = "content")]
    pub content: Vec<serde_json::Value>,
    #[serde(
        rename = "structuredContent",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub structured_content: Option<serde_json::Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpToolCallStatus {
    #[serde(rename = "inProgress")]
    InProgress,
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DynamicToolCallStatus {
    #[serde(rename = "inProgress")]
    InProgress,
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollabAgentState {
    #[serde(rename = "message", default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(rename = "status")]
    pub status: CollabAgentStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CollabAgentToolCallStatus {
    #[serde(rename = "inProgress")]
    InProgress,
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "interrupted")]
    Interrupted,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CollabAgentTool {
    #[serde(rename = "spawnAgent")]
    SpawnAgent,
    #[serde(rename = "sendInput")]
    SendInput,
    #[serde(rename = "resumeAgent")]
    ResumeAgent,
    #[serde(rename = "followupTask")]
    FollowupTask,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SubAgentActivityKind {
    #[serde(rename = "started")]
    Started,
    #[serde(rename = "interacted")]
    Interacted,
    #[serde(rename = "interrupted")]
    Interrupted,
    #[serde(rename = "completed")]
    Completed,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum WebSearchAction {
    #[serde(rename = "search")]
    Search {
        #[serde(rename = "queries", default, skip_serializing_if = "Option::is_none")]
        queries: Option<Vec<String>>,
        #[serde(rename = "query", default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
    },
    #[serde(rename = "openPage")]
    OpenPage {
        #[serde(rename = "url", default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    #[serde(rename = "findInPage")]
    FindInPage {
        #[serde(rename = "pattern", default, skip_serializing_if = "Option::is_none")]
        pattern: Option<String>,
        #[serde(rename = "url", default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ImageGenerationFailure {
    #[serde(rename = "usageLimitExceeded")]
    UsageLimitExceeded {
        #[serde(rename = "limitId")]
        limit_id: String,
        #[serde(rename = "resetsAt", default, skip_serializing_if = "Option::is_none")]
        resets_at: Option<i64>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpendControlLimitSnapshot {
    #[serde(rename = "remainingPercent")]
    pub remaining_percent: i64,
    #[serde(rename = "resetsAt")]
    pub resets_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RateLimitWindow {
    #[serde(rename = "resetsAt", default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    #[serde(rename = "usedPercent")]
    pub used_percent: i64,
    #[serde(
        rename = "windowDurationMins",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub window_duration_mins: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SessionSourceName {
    #[serde(rename = "unknown")]
    Unknown,
    #[serde(other)]
    Unrecognized,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SubAgentSource {
    Named(SubAgentSourceName),
    ThreadSpawn {
        #[serde(rename = "thread_spawn")]
        thread_spawn: SubAgentSourceThreadSpawn,
    },
    Other {
        #[serde(rename = "other")]
        other: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum FunctionCallOutputContentItem {
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ByteRange {
    #[serde(rename = "end")]
    pub end: u64,
    #[serde(rename = "start")]
    pub start: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileSystemSandboxEntry {
    #[serde(rename = "access")]
    pub access: FileSystemAccessMode,
    #[serde(rename = "path")]
    pub path: FileSystemPath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CodexErrorInfoName {
    #[serde(rename = "contextWindowExceeded")]
    ContextWindowExceeded,
    #[serde(rename = "sessionBudgetExceeded")]
    SessionBudgetExceeded,
    #[serde(rename = "usageLimitExceeded")]
    UsageLimitExceeded,
    #[serde(rename = "apiKeySpendLimitExceeded")]
    ApiKeySpendLimitExceeded,
    #[serde(rename = "projectSpendLimitExceeded")]
    ProjectSpendLimitExceeded,
    #[serde(rename = "organizationSpendLimitExceeded")]
    OrganizationSpendLimitExceeded,
    #[serde(rename = "rateLimitExceeded")]
    RateLimitExceeded,
    #[serde(rename = "flexUnavailable")]
    FlexUnavailable,
    #[serde(rename = "serverOverloaded")]
    ServerOverloaded,
    #[serde(rename = "modelNotFound")]
    ModelNotFound,
    #[serde(rename = "policyCapacityUnavailable")]
    PolicyCapacityUnavailable,
    #[serde(rename = "cyberPolicy")]
    CyberPolicy,
    #[serde(rename = "bioPolicy")]
    BioPolicy,
    #[serde(rename = "misalignmentPolicyViolation")]
    MisalignmentPolicyViolation,
    #[serde(rename = "tooManyDenials")]
    TooManyDenials,
    #[serde(rename = "internalServerError")]
    InternalServerError,
    #[serde(rename = "unauthorized")]
    Unauthorized,
    #[serde(rename = "badRequest")]
    BadRequest,
    #[serde(rename = "threadRollbackFailed")]
    ThreadRollbackFailed,
    #[serde(rename = "sandboxError")]
    SandboxError,
    #[serde(rename = "other")]
    Other,
    #[serde(rename = "inferenceHookDenied")]
    InferenceHookDenied,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CodexErrorInfoHttpConnectionFailed {
    #[serde(
        rename = "httpStatusCode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub http_status_code: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CodexErrorInfoResponseStreamConnectionFailed {
    #[serde(
        rename = "httpStatusCode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub http_status_code: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CodexErrorInfoResponseStreamDisconnected {
    #[serde(
        rename = "httpStatusCode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub http_status_code: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CodexErrorInfoResponseTooManyFailedAttempts {
    #[serde(
        rename = "httpStatusCode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub http_status_code: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CodexErrorInfoActiveTurnNotSteerable {
    #[serde(rename = "turnKind")]
    pub turn_kind: NonSteerableTurnKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum PatchChangeKind {
    #[serde(rename = "add")]
    Add,
    #[serde(rename = "delete")]
    Delete,
    #[serde(rename = "update")]
    Update {
        #[serde(rename = "move_path", default, skip_serializing_if = "Option::is_none")]
        move_path: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CollabAgentStatus {
    #[serde(rename = "pendingInit")]
    PendingInit,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "interrupted")]
    Interrupted,
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "errored")]
    Errored,
    #[serde(rename = "shutdown")]
    Shutdown,
    #[serde(rename = "notFound")]
    NotFound,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SubAgentSourceName {
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubAgentSourceThreadSpawn {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FileSystemAccessMode {
    #[serde(rename = "read")]
    Read,
    #[serde(rename = "write")]
    Write,
    #[serde(rename = "deny")]
    Deny,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum FileSystemPath {
    #[serde(rename = "path")]
    Path {
        #[serde(rename = "path")]
        path: LegacyAppPathString,
    },
    #[serde(rename = "glob_pattern")]
    GlobPattern {
        #[serde(rename = "pattern")]
        pattern: String,
    },
    #[serde(rename = "special")]
    Special {
        #[serde(rename = "value")]
        value: FileSystemSpecialPath,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NonSteerableTurnKind {
    #[serde(rename = "review")]
    Review,
    #[serde(rename = "compact")]
    Compact,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum FileSystemSpecialPath {
    #[serde(rename = "root")]
    Root,
    #[serde(rename = "minimal")]
    Minimal,
    #[serde(rename = "project_roots")]
    ProjectRoots {
        #[serde(rename = "subpath", default, skip_serializing_if = "Option::is_none")]
        subpath: Option<LegacyAppPathString>,
    },
    #[serde(rename = "tmpdir")]
    Tmpdir,
    #[serde(rename = "slash_tmp")]
    SlashTmp,
    #[serde(rename = "unknown")]
    Unknown {
        #[serde(rename = "path")]
        path: String,
        #[serde(rename = "subpath", default, skip_serializing_if = "Option::is_none")]
        subpath: Option<LegacyAppPathString>,
    },
    #[serde(other)]
    Unrecognized,
}

// Experimental Codex thread goal and background terminal wire types.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CodexGoalStatus {
    #[serde(rename = "active")]
    Active,
    #[serde(rename = "paused")]
    Paused,
    #[serde(rename = "blocked")]
    Blocked,
    #[serde(rename = "usageLimited", alias = "usage_limited")]
    UsageLimited,
    #[serde(rename = "budgetLimited", alias = "budget_limited")]
    BudgetLimited,
    #[serde(rename = "complete", alias = "completed")]
    Complete,
    #[default]
    #[serde(other)]
    Unknown,
}

impl CodexGoalStatus {
    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw.trim() {
            "active" => Some(Self::Active),
            "paused" => Some(Self::Paused),
            "blocked" => Some(Self::Blocked),
            "usageLimited" | "usage_limited" => Some(Self::UsageLimited),
            "budgetLimited" | "budget_limited" => Some(Self::BudgetLimited),
            "complete" | "completed" => Some(Self::Complete),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }

    pub const fn as_wire(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Blocked => "blocked",
            Self::UsageLimited => "usageLimited",
            Self::BudgetLimited => "budgetLimited",
            Self::Complete => "complete",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadGoal {
    #[serde(rename = "objective", alias = "goal", default)]
    pub objective: String,
    #[serde(rename = "status", default)]
    pub status: CodexGoalStatus,
    #[serde(
        rename = "tokenBudget",
        alias = "token_budget",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub token_budget: Option<u64>,
    #[serde(rename = "tokensUsed", alias = "tokens_used", default)]
    pub tokens_used: u64,
    #[serde(rename = "timeUsedSeconds", alias = "time_used_seconds", default)]
    pub time_used_seconds: u64,
    #[serde(rename = "updatedAt", alias = "updated_at", default)]
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadGoalGetParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadGoalSetParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "objective", default, skip_serializing_if = "Option::is_none")]
    pub objective: Option<String>,
    #[serde(rename = "status", default, skip_serializing_if = "Option::is_none")]
    pub status: Option<CodexGoalStatus>,
    #[serde(
        rename = "tokenBudget",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub token_budget: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadGoalClearParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadBackgroundTerminalsListParams {
    #[serde(rename = "cursor", default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadBackgroundTerminalsCleanParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadBackgroundTerminalsTerminateParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(
        rename = "terminalId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub terminal_id: Option<String>,
    #[serde(rename = "processId", default, skip_serializing_if = "Option::is_none")]
    pub process_id: Option<String>,
}
