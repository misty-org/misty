// Generated once from codex-cli 0.173.0 --experimental (`codex app-server generate-json-schema`) by a generator that is not in this repository. Edit by hand, with care.
#![allow(clippy::large_enum_variant, clippy::enum_variant_names)]
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: &str = "codex-cli 0.173.0 --experimental";

pub mod client_request {
    pub const INITIALIZE: &str = "initialize";
    pub const SERVER_DIAGNOSTICS: &str = "server/diagnostics";
    pub const USER_VERIFICATION_STATUS: &str = "userVerification/status";
    pub const USER_VERIFICATION_ENROLL: &str = "userVerification/enroll";
    pub const USER_VERIFICATION_DELETE: &str = "userVerification/delete";
    pub const USER_VERIFICATION_VERIFY: &str = "userVerification/verify";
    pub const USER_VERIFICATION_CANCEL: &str = "userVerification/cancel";
    pub const THREAD_START: &str = "thread/start";
    pub const THREAD_RESUME: &str = "thread/resume";
    pub const THREAD_FORK: &str = "thread/fork";
    pub const THREAD_SAMPLE: &str = "thread/sample";
    pub const THREAD_SAMPLE_CANCEL: &str = "thread/sample/cancel";
    pub const THREAD_ARCHIVE: &str = "thread/archive";
    pub const THREAD_DELETE: &str = "thread/delete";
    pub const THREAD_UNSUBSCRIBE: &str = "thread/unsubscribe";
    pub const THREAD_INCREMENT_ELICITATION: &str = "thread/increment_elicitation";
    pub const THREAD_DECREMENT_ELICITATION: &str = "thread/decrement_elicitation";
    pub const THREAD_NAME_SET: &str = "thread/name/set";
    pub const THREAD_PREDICTION_REQUEST: &str = "thread/prediction/request";
    pub const THREAD_GOAL_SET: &str = "thread/goal/set";
    pub const THREAD_GOAL_GET: &str = "thread/goal/get";
    pub const THREAD_GOAL_CLEAR: &str = "thread/goal/clear";
    pub const THREAD_QUEUE_ADD: &str = "thread/queue/add";
    pub const THREAD_QUEUE_LIST: &str = "thread/queue/list";
    pub const THREAD_QUEUE_UPDATE: &str = "thread/queue/update";
    pub const THREAD_QUEUE_DELETE: &str = "thread/queue/delete";
    pub const THREAD_QUEUE_REORDER: &str = "thread/queue/reorder";
    pub const THREAD_QUEUE_START: &str = "thread/queue/start";
    pub const THREAD_METADATA_UPDATE: &str = "thread/metadata/update";
    pub const THREAD_ATTACHMENT_ADD: &str = "thread/attachment/add";
    pub const THREAD_ATTACHMENT_LIST: &str = "thread/attachment/list";
    pub const THREAD_ATTACHMENT_OWNER_LIST: &str = "thread/attachmentOwner/list";
    pub const THREAD_ATTACHMENT_REMOVE: &str = "thread/attachment/remove";
    pub const THREAD_SECTION_MOVE: &str = "thread/section/move";
    pub const THREAD_SETTINGS_UPDATE: &str = "thread/settings/update";
    pub const THREAD_MEMORY_MODE_SET: &str = "thread/memoryMode/set";
    pub const THREAD_MEMORY_READ: &str = "thread/memory/read";
    pub const MEMORY_STATUS: &str = "memory/status";
    pub const MEMORY_RESET: &str = "memory/reset";
    pub const ROLLOUT_COMPRESS: &str = "rollout/compress";
    pub const THREAD_UNARCHIVE: &str = "thread/unarchive";
    pub const THREAD_COMPACT_START: &str = "thread/compact/start";
    pub const THREAD_SHELL_COMMAND: &str = "thread/shellCommand";
    pub const THREAD_APPROVE_GUARDIAN_DENIED_ACTION: &str = "thread/approveGuardianDeniedAction";
    pub const THREAD_BACKGROUND_TERMINALS_CLEAN: &str = "thread/backgroundTerminals/clean";
    pub const THREAD_BACKGROUND_TERMINALS_LIST: &str = "thread/backgroundTerminals/list";
    pub const THREAD_BACKGROUND_TERMINALS_TERMINATE: &str = "thread/backgroundTerminals/terminate";
    pub const THREAD_REVERT: &str = "thread/revert";
    pub const THREAD_LIST: &str = "thread/list";
    pub const PROJECT_LIST: &str = "project/list";
    pub const PROJECT_READ: &str = "project/read";
    pub const PROJECT_CREATE: &str = "project/create";
    pub const PROJECT_IMPORT: &str = "project/import";
    pub const PROJECT_UPDATE: &str = "project/update";
    pub const PROJECT_MOVE: &str = "project/move";
    pub const PROJECT_DELETE: &str = "project/delete";
    pub const THREAD_SECTION_LIST: &str = "threadSection/list";
    pub const THREAD_SECTION_CREATE: &str = "threadSection/create";
    pub const THREAD_SECTION_UPDATE: &str = "threadSection/update";
    pub const THREAD_SECTION_DELETE: &str = "threadSection/delete";
    pub const THREAD_SEARCH: &str = "thread/search";
    pub const THREAD_SEARCH_STREAM: &str = "thread/search/stream";
    pub const THREAD_SEARCH_CANCEL: &str = "thread/search/cancel";
    pub const THREAD_SEARCH_STREAM_CANCEL: &str = "thread/search/stream/cancel";
    pub const THREAD_SEARCH_OCCURRENCES: &str = "thread/searchOccurrences";
    pub const THREAD_LOADED_LIST: &str = "thread/loaded/list";
    pub const THREAD_READ: &str = "thread/read";
    pub const THREAD_READ_STATE_UPDATE: &str = "thread/readState/update";
    pub const THREAD_TURNS_LIST: &str = "thread/turns/list";
    pub const THREAD_ITEMS_LIST: &str = "thread/items/list";
    pub const THREAD_ITEMS_READ: &str = "thread/items/read";
    pub const THREAD_GUARDIAN_REVIEW: &str = "thread/guardianReview";
    pub const THREAD_INJECT_ITEMS: &str = "thread/inject_items";
    pub const THREAD_PREPARE_APPROVED_PLAN: &str = "thread/prepareApprovedPlan";
    pub const SKILLS_LIST: &str = "skills/list";
    pub const SKILLS_EXTRA_ROOTS_SET: &str = "skills/extraRoots/set";
    pub const HOOKS_LIST: &str = "hooks/list";
    pub const MARKETPLACE_ADD: &str = "marketplace/add";
    pub const MARKETPLACE_REMOVE: &str = "marketplace/remove";
    pub const MARKETPLACE_UPGRADE: &str = "marketplace/upgrade";
    pub const PLUGIN_LIST: &str = "plugin/list";
    pub const PLUGIN_SEARCH: &str = "plugin/search";
    pub const PLUGIN_INSTALLED: &str = "plugin/installed";
    pub const PLUGIN_RECONCILE: &str = "plugin/reconcile";
    pub const PLUGIN_READ: &str = "plugin/read";
    pub const PLUGIN_SKILL_READ: &str = "plugin/skill/read";
    pub const PLUGIN_SHARE_SAVE: &str = "plugin/share/save";
    pub const PLUGIN_SHARE_UPDATE_TARGETS: &str = "plugin/share/updateTargets";
    pub const PLUGIN_SHARE_LIST: &str = "plugin/share/list";
    pub const PLUGIN_SHARE_CHECKOUT: &str = "plugin/share/checkout";
    pub const PLUGIN_SHARE_DELETE: &str = "plugin/share/delete";
    pub const APP_READ: &str = "app/read";
    pub const APP_LIST: &str = "app/list";
    pub const APP_INSTALLED: &str = "app/installed";
    pub const FS_READ_FILE: &str = "fs/readFile";
    pub const FS_WRITE_FILE: &str = "fs/writeFile";
    pub const FS_CREATE_DIRECTORY: &str = "fs/createDirectory";
    pub const FS_GET_METADATA: &str = "fs/getMetadata";
    pub const FS_READ_DIRECTORY: &str = "fs/readDirectory";
    pub const FS_REMOVE: &str = "fs/remove";
    pub const FS_COPY: &str = "fs/copy";
    pub const FS_WATCH: &str = "fs/watch";
    pub const FS_UNWATCH: &str = "fs/unwatch";
    pub const SKILLS_CONFIG_WRITE: &str = "skills/config/write";
    pub const PLUGIN_INSTALL: &str = "plugin/install";
    pub const PLUGIN_UNINSTALL: &str = "plugin/uninstall";
    pub const TURN_START: &str = "turn/start";
    pub const TURN_SETTINGS_UPDATE: &str = "turn/settings/update";
    pub const TURN_STEER: &str = "turn/steer";
    pub const TURN_INTERRUPT: &str = "turn/interrupt";
    pub const THREAD_REALTIME_START: &str = "thread/realtime/start";
    pub const THREAD_REALTIME_APPEND_AUDIO: &str = "thread/realtime/appendAudio";
    pub const THREAD_REALTIME_APPEND_TEXT: &str = "thread/realtime/appendText";
    pub const THREAD_REALTIME_APPEND_SPEECH: &str = "thread/realtime/appendSpeech";
    pub const THREAD_REALTIME_STOP: &str = "thread/realtime/stop";
    pub const THREAD_TIMELINE_LIST: &str = "thread/timeline/list";
    pub const THREAD_REALTIME_LIST: &str = "thread/realtime/list";
    pub const THREAD_REALTIME_LIST_VOICES: &str = "thread/realtime/listVoices";
    pub const REVIEW_START: &str = "review/start";
    pub const MODEL_LIST: &str = "model/list";
    pub const ACCOUNT_GATEWAY_OAUTH_READ: &str = "account/gatewayOAuth/read";
    pub const ACCOUNT_GATEWAY_OAUTH_LOGIN: &str = "account/gatewayOAuth/login";
    pub const ACCOUNT_GATEWAY_OAUTH_CANCEL: &str = "account/gatewayOAuth/cancel";
    pub const MODEL_PROVIDER_LIST: &str = "modelProvider/list";
    pub const MODEL_PROVIDER_CONFIG_WRITE: &str = "modelProvider/config/write";
    pub const MODEL_PROVIDER_DEFAULT_SET: &str = "modelProvider/default/set";
    pub const MODEL_PROVIDER_CAPABILITIES_READ: &str = "modelProvider/capabilities/read";
    pub const EXPERIMENTAL_FEATURE_LIST: &str = "experimentalFeature/list";
    pub const PERMISSION_PROFILE_LIST: &str = "permissionProfile/list";
    pub const EXPERIMENTAL_FEATURE_ENABLEMENT_SET: &str = "experimentalFeature/enablement/set";
    pub const REMOTE_CONTROL_ENABLE: &str = "remoteControl/enable";
    pub const REMOTE_CONTROL_DISABLE: &str = "remoteControl/disable";
    pub const REMOTE_CONTROL_STATUS_READ: &str = "remoteControl/status/read";
    pub const REMOTE_CONTROL_PAIRING_START: &str = "remoteControl/pairing/start";
    pub const REMOTE_CONTROL_PAIRING_STATUS: &str = "remoteControl/pairing/status";
    pub const REMOTE_CONTROL_CLIENT_LIST: &str = "remoteControl/client/list";
    pub const REMOTE_CONTROL_CLIENT_REVOKE: &str = "remoteControl/client/revoke";
    pub const COLLABORATION_MODE_LIST: &str = "collaborationMode/list";
    pub const MOCK_EXPERIMENTAL_METHOD: &str = "mock/experimentalMethod";
    pub const ENVIRONMENT_ADD: &str = "environment/add";
    pub const ENVIRONMENT_INFO: &str = "environment/info";
    pub const ENVIRONMENT_STATUS: &str = "environment/status";
    pub const MCP_SERVER_OAUTH_LOGIN: &str = "mcpServer/oauth/login";
    pub const CONFIG_MCP_SERVER_RELOAD: &str = "config/mcpServer/reload";
    pub const MCP_SERVER_STATUS_LIST: &str = "mcpServerStatus/list";
    pub const MCP_SERVER_RESOURCE_READ: &str = "mcpServer/resource/read";
    pub const MCP_SERVER_EVENT_STREAM_START: &str = "mcpServer/event/stream/start";
    pub const MCP_SERVER_EVENT_STREAM_STOP: &str = "mcpServer/event/stream/stop";
    pub const MCP_SERVER_TOOL_CALL: &str = "mcpServer/tool/call";
    pub const WINDOWS_SANDBOX_SETUP_START: &str = "windowsSandbox/setupStart";
    pub const WINDOWS_SANDBOX_READINESS: &str = "windowsSandbox/readiness";
    pub const ACCOUNT_LOGIN_START: &str = "account/login/start";
    pub const ACCOUNT_BEDROCK_DISCOVER: &str = "account/bedrock/discover";
    pub const ACCOUNT_BEDROCK_SETUP: &str = "account/bedrock/setup";
    pub const ACCOUNT_GCP_SETUP: &str = "account/gcp/setup";
    pub const ACCOUNT_BEDROCK_CHECK_GOV_CLOUD_REQUIREMENTS: &str =
        "account/bedrock/checkGovCloudRequirements";
    pub const ACCOUNT_LOGIN_CANCEL: &str = "account/login/cancel";
    pub const ACCOUNT_SESSION_LIST: &str = "accountSession/list";
    pub const ACCOUNT_SESSION_SWITCH: &str = "accountSession/switch";
    pub const ACCOUNT_LOGOUT: &str = "account/logout";
    pub const ACCOUNT_SECURITY_SETUP_READ: &str = "account/securitySetup/read";
    pub const ACCOUNT_RATE_LIMITS_READ: &str = "account/rateLimits/read";
    pub const ACCOUNT_RATE_LIMIT_RESET_CREDIT_CONSUME: &str =
        "account/rateLimitResetCredit/consume";
    pub const ACCOUNT_USAGE_READ: &str = "account/usage/read";
    pub const ACCOUNT_WORKSPACE_MESSAGES_READ: &str = "account/workspaceMessages/read";
    pub const ACCOUNT_SEND_ADD_CREDITS_NUDGE_EMAIL: &str = "account/sendAddCreditsNudgeEmail";
    pub const FEEDBACK_UPLOAD: &str = "feedback/upload";
    pub const FEEDBACK_SAVE: &str = "feedback/save";
    pub const COMMAND_EXEC: &str = "command/exec";
    pub const COMMAND_EXEC_WRITE: &str = "command/exec/write";
    pub const COMMAND_EXEC_TERMINATE: &str = "command/exec/terminate";
    pub const COMMAND_EXEC_RESIZE: &str = "command/exec/resize";
    pub const PROCESS_SPAWN: &str = "process/spawn";
    pub const PROCESS_WRITE_STDIN: &str = "process/writeStdin";
    pub const PROCESS_KILL: &str = "process/kill";
    pub const PROCESS_RESIZE_PTY: &str = "process/resizePty";
    pub const CONFIG_READ: &str = "config/read";
    pub const EXTERNAL_AGENT_CONFIG_DETECT: &str = "externalAgentConfig/detect";
    pub const EXTERNAL_AGENT_CONFIG_IMPORT: &str = "externalAgentConfig/import";
    pub const EXTERNAL_AGENT_CONFIG_IMPORT_RECORD_HISTORY: &str =
        "externalAgentConfig/import/recordHistory";
    pub const EXTERNAL_AGENT_CONFIG_IMPORT_READ_HISTORIES: &str =
        "externalAgentConfig/import/readHistories";
    pub const CONFIG_VALUE_WRITE: &str = "config/value/write";
    pub const CONFIG_BATCH_WRITE: &str = "config/batchWrite";
    pub const CONFIG_REQUIREMENTS_READ: &str = "configRequirements/read";
    pub const ACCOUNT_READ: &str = "account/read";
    pub const FUZZY_FILE_SEARCH: &str = "fuzzyFileSearch";
    pub const FUZZY_FILE_SEARCH_SESSION_START: &str = "fuzzyFileSearch/sessionStart";
    pub const FUZZY_FILE_SEARCH_SESSION_UPDATE: &str = "fuzzyFileSearch/sessionUpdate";
    pub const FUZZY_FILE_SEARCH_SESSION_STOP: &str = "fuzzyFileSearch/sessionStop";
}

pub mod server_request {
    pub const ITEM_COMMAND_EXECUTION_REQUEST_APPROVAL: &str =
        "item/commandExecution/requestApproval";
    pub const ITEM_FILE_CHANGE_REQUEST_APPROVAL: &str = "item/fileChange/requestApproval";
    pub const ITEM_TOOL_REQUEST_USER_INPUT: &str = "item/tool/requestUserInput";
    pub const MCP_SERVER_ELICITATION_REQUEST: &str = "mcpServer/elicitation/request";
    pub const ITEM_PERMISSIONS_REQUEST_APPROVAL: &str = "item/permissions/requestApproval";
    pub const ITEM_TOOL_CALL: &str = "item/tool/call";
    pub const ACCOUNT_CHATGPT_AUTH_TOKENS_REFRESH: &str = "account/chatgptAuthTokens/refresh";
    pub const ATTESTATION_GENERATE: &str = "attestation/generate";
    pub const APPLY_PATCH_APPROVAL: &str = "applyPatchApproval";
    pub const EXEC_COMMAND_APPROVAL: &str = "execCommandApproval";
}

pub mod notification {
    pub const ERROR: &str = "error";
    pub const THREAD_STARTED: &str = "thread/started";
    pub const THREAD_STATUS_CHANGED: &str = "thread/status/changed";
    pub const THREAD_READ_STATE_CHANGED: &str = "thread/readState/changed";
    pub const THREAD_ARCHIVED: &str = "thread/archived";
    pub const THREAD_DELETED: &str = "thread/deleted";
    pub const THREAD_UNARCHIVED: &str = "thread/unarchived";
    pub const THREAD_CLOSED: &str = "thread/closed";
    pub const THREAD_REVERTED: &str = "thread/reverted";
    pub const SKILLS_CHANGED: &str = "skills/changed";
    pub const THREAD_NAME_UPDATED: &str = "thread/name/updated";
    pub const THREAD_SECTION_CHANGED: &str = "thread/section/changed";
    pub const THREAD_ATTACHMENT_UPDATED: &str = "thread/attachment/updated";
    pub const THREAD_GOAL_UPDATED: &str = "thread/goal/updated";
    pub const THREAD_PREDICTION_UPDATED: &str = "thread/prediction/updated";
    pub const THREAD_GOAL_CLEARED: &str = "thread/goal/cleared";
    pub const THREAD_QUEUE_CHANGED: &str = "thread/queue/changed";
    pub const PROJECT_CHANGED: &str = "project/changed";
    pub const THREAD_PROJECT_UPDATED: &str = "thread/project/updated";
    pub const THREAD_ENVIRONMENT_CONNECTED: &str = "thread/environment/connected";
    pub const THREAD_ENVIRONMENT_DISCONNECTED: &str = "thread/environment/disconnected";
    pub const THREAD_SETTINGS_UPDATED: &str = "thread/settings/updated";
    pub const THREAD_TOKEN_USAGE_UPDATED: &str = "thread/tokenUsage/updated";
    pub const TURN_STARTED: &str = "turn/started";
    pub const HOOK_STARTED: &str = "hook/started";
    pub const TURN_COMPLETED: &str = "turn/completed";
    pub const HOOK_COMPLETED: &str = "hook/completed";
    pub const TURN_DIFF_UPDATED: &str = "turn/diff/updated";
    pub const TURN_PLAN_UPDATED: &str = "turn/plan/updated";
    pub const ITEM_STARTED: &str = "item/started";
    pub const ITEM_AUTO_APPROVAL_REVIEW_STARTED: &str = "item/autoApprovalReview/started";
    pub const ITEM_AUTO_APPROVAL_REVIEW_COMPLETED: &str = "item/autoApprovalReview/completed";
    pub const AUTO_APPROVAL_REVIEW_STRICT_REVIEW_REQUIRED: &str =
        "autoApprovalReview/strictReviewRequired";
    pub const ITEM_COMPLETED: &str = "item/completed";
    pub const ITEM_AGENT_MESSAGE_DELTA: &str = "item/agentMessage/delta";
    pub const ITEM_PLAN_DELTA: &str = "item/plan/delta";
    pub const COMMAND_EXEC_OUTPUT_DELTA: &str = "command/exec/outputDelta";
    pub const PROCESS_OUTPUT_DELTA: &str = "process/outputDelta";
    pub const THREAD_SEARCH_PARTIAL: &str = "thread/search/partial";
    pub const PROCESS_EXITED: &str = "process/exited";
    pub const ITEM_COMMAND_EXECUTION_OUTPUT_DELTA: &str = "item/commandExecution/outputDelta";
    pub const ITEM_COMMAND_EXECUTION_TERMINAL_INTERACTION: &str =
        "item/commandExecution/terminalInteraction";
    pub const ITEM_FILE_CHANGE_OUTPUT_DELTA: &str = "item/fileChange/outputDelta";
    pub const ITEM_FILE_CHANGE_PATCH_UPDATED: &str = "item/fileChange/patchUpdated";
    pub const SERVER_REQUEST_RESOLVED: &str = "serverRequest/resolved";
    pub const ITEM_MCP_TOOL_CALL_PROGRESS: &str = "item/mcpToolCall/progress";
    pub const MCP_SERVER_OAUTH_LOGIN_COMPLETED: &str = "mcpServer/oauthLogin/completed";
    pub const MCP_SERVER_STARTUP_STATUS_UPDATED: &str = "mcpServer/startupStatus/updated";
    pub const MCP_SERVER_EVENT_STREAM_NOTIFICATION: &str = "mcpServer/event/stream/notification";
    pub const ACCOUNT_UPDATED: &str = "account/updated";
    pub const ACCOUNT_GATEWAY_OAUTH_CHANGED: &str = "account/gatewayOAuth/changed";
    pub const ACCOUNT_RATE_LIMITS_UPDATED: &str = "account/rateLimits/updated";
    pub const APP_LIST_UPDATED: &str = "app/list/updated";
    pub const REMOTE_CONTROL_STATUS_CHANGED: &str = "remoteControl/status/changed";
    pub const EXTERNAL_AGENT_CONFIG_IMPORT_PROGRESS: &str = "externalAgentConfig/import/progress";
    pub const EXTERNAL_AGENT_CONFIG_IMPORT_COMPLETED: &str = "externalAgentConfig/import/completed";
    pub const FS_CHANGED: &str = "fs/changed";
    pub const ITEM_REASONING_SUMMARY_TEXT_DELTA: &str = "item/reasoning/summaryTextDelta";
    pub const ITEM_REASONING_SUMMARY_PART_ADDED: &str = "item/reasoning/summaryPartAdded";
    pub const ITEM_REASONING_TEXT_DELTA: &str = "item/reasoning/textDelta";
    pub const THREAD_COMPACTED: &str = "thread/compacted";
    pub const MODEL_REROUTED: &str = "model/rerouted";
    pub const MODEL_VERIFICATION: &str = "model/verification";
    pub const MODEL_PROVIDER_AUTH_RECOVERY_STARTED: &str = "modelProvider/authRecoveryStarted";
    pub const MODEL_PROVIDER_AUTH_RECOVERY_COMPLETED: &str = "modelProvider/authRecoveryCompleted";
    pub const TURN_MODERATION_METADATA: &str = "turn/moderationMetadata";
    pub const MODEL_SAFETY_BUFFERING_UPDATED: &str = "model/safetyBuffering/updated";
    pub const WARNING: &str = "warning";
    pub const GUARDIAN_WARNING: &str = "guardianWarning";
    pub const DEPRECATION_NOTICE: &str = "deprecationNotice";
    pub const CONFIG_WARNING: &str = "configWarning";
    pub const FUZZY_FILE_SEARCH_SESSION_UPDATED: &str = "fuzzyFileSearch/sessionUpdated";
    pub const FUZZY_FILE_SEARCH_SESSION_COMPLETED: &str = "fuzzyFileSearch/sessionCompleted";
    pub const THREAD_REALTIME_STARTED: &str = "thread/realtime/started";
    pub const THREAD_REALTIME_ITEM_ADDED: &str = "thread/realtime/itemAdded";
    pub const THREAD_REALTIME_ITEM_STARTED: &str = "thread/realtime/item/started";
    pub const THREAD_REALTIME_ITEM_TRANSCRIPT_DELTA: &str = "thread/realtime/item/transcript/delta";
    pub const THREAD_REALTIME_ITEM_COMPLETED: &str = "thread/realtime/item/completed";
    pub const THREAD_REALTIME_TRANSCRIPT_DELTA: &str = "thread/realtime/transcript/delta";
    pub const THREAD_REALTIME_TRANSCRIPT_DONE: &str = "thread/realtime/transcript/done";
    pub const THREAD_REALTIME_OUTPUT_AUDIO_DELTA: &str = "thread/realtime/outputAudio/delta";
    pub const THREAD_REALTIME_SDP: &str = "thread/realtime/sdp";
    pub const THREAD_REALTIME_ERROR: &str = "thread/realtime/error";
    pub const THREAD_REALTIME_CLOSED: &str = "thread/realtime/closed";
    pub const WINDOWS_WORLD_WRITABLE_WARNING: &str = "windows/worldWritableWarning";
    pub const WINDOWS_SANDBOX_SETUP_COMPLETED: &str = "windowsSandbox/setupCompleted";
    pub const ACCOUNT_LOGIN_COMPLETED: &str = "account/login/completed";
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InitializeResponse {
    #[serde(rename = "codexHome")]
    pub codex_home: AbsolutePathBuf,
    #[serde(rename = "platformFamily")]
    pub platform_family: String,
    #[serde(rename = "platformOs")]
    pub platform_os: String,
    #[serde(rename = "userAgent")]
    pub user_agent: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadStartParams {
    #[serde(
        rename = "allowProviderModelFallback",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub allow_provider_model_fallback: Option<bool>,
    #[serde(
        rename = "approvalPolicy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approval_policy: Option<AskForApproval>,
    #[serde(
        rename = "approvalsReviewer",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approvals_reviewer: Option<ApprovalsReviewer>,
    #[serde(
        rename = "baseInstructions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub base_instructions: Option<String>,
    #[serde(rename = "config", default, skip_serializing_if = "Option::is_none")]
    pub config: Option<serde_json::Value>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(
        rename = "daybreakEnabled",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub daybreak_enabled: Option<bool>,
    #[serde(
        rename = "daybreakProgramPropagationEnrolled",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub daybreak_program_propagation_enrolled: Option<bool>,
    #[serde(
        rename = "developerInstructions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub developer_instructions: Option<String>,
    #[serde(
        rename = "dynamicTools",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub dynamic_tools: Option<Vec<DynamicToolSpec>>,
    #[serde(
        rename = "environments",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub environments: Option<Vec<TurnEnvironmentParams>>,
    #[serde(rename = "ephemeral", default, skip_serializing_if = "Option::is_none")]
    pub ephemeral: Option<bool>,
    #[serde(
        rename = "experimentalRawEvents",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub experimental_raw_events: Option<bool>,
    #[serde(
        rename = "historyMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub history_mode: Option<ThreadHistoryMode>,
    #[serde(
        rename = "mockExperimentalField",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub mock_experimental_field: Option<String>,
    #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(
        rename = "modelProvider",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub model_provider: Option<String>,
    #[serde(
        rename = "multiAgentMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub multi_agent_mode: Option<MultiAgentMode>,
    #[serde(
        rename = "permissions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub permissions: Option<String>,
    #[serde(
        rename = "personality",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub personality: Option<Personality>,
    #[serde(rename = "projectId", default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(
        rename = "runtimeWorkspaceRoots",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub runtime_workspace_roots: Option<Vec<AbsolutePathBuf>>,
    #[serde(rename = "sandbox", default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<SandboxMode>,
    #[serde(
        rename = "selectedCapabilityRoots",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub selected_capability_roots: Option<Vec<SelectedCapabilityRoot>>,
    #[serde(
        rename = "serviceName",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_name: Option<String>,
    #[serde(
        rename = "serviceTier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier: Option<String>,
    #[serde(
        rename = "sessionStartSource",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub session_start_source: Option<ThreadStartSource>,
    #[serde(
        rename = "threadSource",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub thread_source: Option<ThreadSource>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadStartResponse {
    #[serde(
        rename = "activePermissionProfile",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub active_permission_profile: Option<ActivePermissionProfile>,
    #[serde(rename = "approvalPolicy")]
    pub approval_policy: AskForApproval,
    #[serde(rename = "approvalsReviewer")]
    pub approvals_reviewer: ApprovalsReviewer,
    #[serde(rename = "cwd")]
    pub cwd: AbsolutePathBuf,
    #[serde(
        rename = "disabledPluginIds",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub disabled_plugin_ids: Option<Vec<String>>,
    #[serde(
        rename = "instructionSources",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub instruction_sources: Option<Vec<LegacyAppPathString>>,
    #[serde(rename = "model")]
    pub model: String,
    #[serde(rename = "modelProvider")]
    pub model_provider: String,
    #[serde(
        rename = "multiAgentMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub multi_agent_mode: Option<MultiAgentMode>,
    #[serde(
        rename = "reasoningEffort",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_effort: Option<ReasoningEffort>,
    #[serde(
        rename = "runtimeWorkspaceRoots",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub runtime_workspace_roots: Option<Vec<AbsolutePathBuf>>,
    #[serde(rename = "sandbox")]
    pub sandbox: SandboxPolicy,
    #[serde(
        rename = "serviceTier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier: Option<String>,
    #[serde(rename = "thread")]
    pub thread: Thread,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadResumeParams {
    #[serde(
        rename = "approvalPolicy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approval_policy: Option<AskForApproval>,
    #[serde(
        rename = "approvalsReviewer",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approvals_reviewer: Option<ApprovalsReviewer>,
    #[serde(
        rename = "baseInstructions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub base_instructions: Option<String>,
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
    #[serde(rename = "history", default, skip_serializing_if = "Option::is_none")]
    pub history: Option<Vec<ResponseItem>>,
    #[serde(
        rename = "initialTurnsPage",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub initial_turns_page: Option<ThreadResumeInitialTurnsPageParams>,
    #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(
        rename = "modelProvider",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub model_provider: Option<String>,
    #[serde(rename = "path", default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(
        rename = "permissions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub permissions: Option<String>,
    #[serde(
        rename = "personality",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub personality: Option<Personality>,
    #[serde(
        rename = "runtimeWorkspaceRoots",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub runtime_workspace_roots: Option<Vec<AbsolutePathBuf>>,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadResumeResponse {
    #[serde(
        rename = "activePermissionProfile",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub active_permission_profile: Option<ActivePermissionProfile>,
    #[serde(rename = "approvalPolicy")]
    pub approval_policy: AskForApproval,
    #[serde(rename = "approvalsReviewer")]
    pub approvals_reviewer: ApprovalsReviewer,
    #[serde(
        rename = "collaborationMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub collaboration_mode: Option<CollaborationMode>,
    #[serde(rename = "cwd")]
    pub cwd: AbsolutePathBuf,
    #[serde(
        rename = "disabledPluginIds",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub disabled_plugin_ids: Option<Vec<String>>,
    #[serde(
        rename = "initialTurnsPage",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub initial_turns_page: Option<TurnsPage>,
    #[serde(
        rename = "instructionSources",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub instruction_sources: Option<Vec<LegacyAppPathString>>,
    #[serde(
        rename = "itemsBackwardsCursor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub items_backwards_cursor: Option<String>,
    #[serde(rename = "model")]
    pub model: String,
    #[serde(rename = "modelProvider")]
    pub model_provider: String,
    #[serde(
        rename = "multiAgentMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub multi_agent_mode: Option<MultiAgentMode>,
    #[serde(
        rename = "reasoningEffort",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_effort: Option<ReasoningEffort>,
    #[serde(
        rename = "runtimeWorkspaceRoots",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub runtime_workspace_roots: Option<Vec<AbsolutePathBuf>>,
    #[serde(rename = "sandbox")]
    pub sandbox: SandboxPolicy,
    #[serde(
        rename = "serviceTier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier: Option<String>,
    #[serde(rename = "thread")]
    pub thread: Thread,
    #[serde(
        rename = "turnsBackwardsCursor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub turns_backwards_cursor: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadForkParams {
    #[serde(
        rename = "approvalPolicy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approval_policy: Option<AskForApproval>,
    #[serde(
        rename = "approvalsReviewer",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approvals_reviewer: Option<ApprovalsReviewer>,
    #[serde(
        rename = "attachToSource",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub attach_to_source: Option<bool>,
    #[serde(
        rename = "baseInstructions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub base_instructions: Option<String>,
    #[serde(
        rename = "beforeTurnId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub before_turn_id: Option<String>,
    #[serde(rename = "config", default, skip_serializing_if = "Option::is_none")]
    pub config: Option<serde_json::Value>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(
        rename = "deferGoalContinuation",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub defer_goal_continuation: Option<bool>,
    #[serde(
        rename = "developerInstructions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub developer_instructions: Option<String>,
    #[serde(rename = "ephemeral", default, skip_serializing_if = "Option::is_none")]
    pub ephemeral: Option<bool>,
    #[serde(
        rename = "excludeTurns",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub exclude_turns: Option<bool>,
    #[serde(
        rename = "experimentalDisablePredictionMcp",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub experimental_disable_prediction_mcp: Option<bool>,
    #[serde(
        rename = "experimentalPredictionMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub experimental_prediction_mode: Option<bool>,
    #[serde(
        rename = "lastTurnId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub last_turn_id: Option<String>,
    #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(
        rename = "modelProvider",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub model_provider: Option<String>,
    #[serde(rename = "path", default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(
        rename = "permissions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub permissions: Option<String>,
    #[serde(
        rename = "runtimeWorkspaceRoots",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub runtime_workspace_roots: Option<Vec<AbsolutePathBuf>>,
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
    #[serde(
        rename = "threadSource",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub thread_source: Option<ThreadSource>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadForkResponse {
    #[serde(
        rename = "activePermissionProfile",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub active_permission_profile: Option<ActivePermissionProfile>,
    #[serde(rename = "approvalPolicy")]
    pub approval_policy: AskForApproval,
    #[serde(rename = "approvalsReviewer")]
    pub approvals_reviewer: ApprovalsReviewer,
    #[serde(rename = "cwd")]
    pub cwd: AbsolutePathBuf,
    #[serde(
        rename = "disabledPluginIds",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub disabled_plugin_ids: Option<Vec<String>>,
    #[serde(
        rename = "instructionSources",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub instruction_sources: Option<Vec<LegacyAppPathString>>,
    #[serde(rename = "model")]
    pub model: String,
    #[serde(rename = "modelProvider")]
    pub model_provider: String,
    #[serde(
        rename = "multiAgentMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub multi_agent_mode: Option<MultiAgentMode>,
    #[serde(
        rename = "reasoningEffort",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_effort: Option<ReasoningEffort>,
    #[serde(
        rename = "runtimeWorkspaceRoots",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub runtime_workspace_roots: Option<Vec<AbsolutePathBuf>>,
    #[serde(rename = "sandbox")]
    pub sandbox: SandboxPolicy,
    #[serde(
        rename = "serviceTier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier: Option<String>,
    #[serde(rename = "thread")]
    pub thread: Thread,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadRevertParams {
    #[serde(rename = "beforeTurnId")]
    pub before_turn_id: String,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadRevertResponse {
    #[serde(
        rename = "itemsBackwardsCursor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub items_backwards_cursor: Option<String>,
    #[serde(rename = "thread")]
    pub thread: Thread,
    #[serde(
        rename = "turnsBackwardsCursor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub turns_backwards_cursor: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadReadParams {
    #[serde(
        rename = "includeTurns",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub include_turns: Option<bool>,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadReadResponse {
    #[serde(rename = "readState", default, skip_serializing_if = "Option::is_none")]
    pub read_state: Option<ThreadReadState>,
    #[serde(rename = "thread")]
    pub thread: Thread,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadCompactStartParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnStartParams {
    #[serde(
        rename = "additionalContext",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_context: Option<std::collections::BTreeMap<String, AdditionalContextEntry>>,
    #[serde(
        rename = "approvalPolicy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approval_policy: Option<AskForApproval>,
    #[serde(
        rename = "approvalsReviewer",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approvals_reviewer: Option<ApprovalsReviewer>,
    #[serde(
        rename = "clientUserMessageId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub client_user_message_id: Option<String>,
    #[serde(
        rename = "collaborationMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub collaboration_mode: Option<CollaborationMode>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(
        rename = "cyberAccessProgram",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub cyber_access_program: Option<CyberAccessProgram>,
    #[serde(
        rename = "disabledPluginIds",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub disabled_plugin_ids: Option<Vec<String>>,
    #[serde(rename = "effort", default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<ReasoningEffort>,
    #[serde(
        rename = "environments",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub environments: Option<Vec<TurnEnvironmentParams>>,
    #[serde(rename = "input")]
    pub input: Vec<UserInput>,
    #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(
        rename = "multiAgentMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub multi_agent_mode: Option<MultiAgentMode>,
    #[serde(
        rename = "outputSchema",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub output_schema: Option<serde_json::Value>,
    #[serde(
        rename = "parentTurnId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_turn_id: Option<String>,
    #[serde(
        rename = "permissions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub permissions: Option<String>,
    #[serde(
        rename = "personality",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub personality: Option<Personality>,
    #[serde(
        rename = "responsesapiClientMetadata",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub responsesapi_client_metadata: Option<std::collections::BTreeMap<String, String>>,
    #[serde(
        rename = "responsesapiClientMetadataPatch",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub responsesapi_client_metadata_patch: Option<std::collections::BTreeMap<String, String>>,
    #[serde(
        rename = "rootTurnId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub root_turn_id: Option<String>,
    #[serde(
        rename = "runtimeWorkspaceRoots",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub runtime_workspace_roots: Option<Vec<AbsolutePathBuf>>,
    #[serde(
        rename = "sandboxPolicy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sandbox_policy: Option<SandboxPolicy>,
    #[serde(
        rename = "serviceTier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier: Option<String>,
    #[serde(
        rename = "serviceTierForTurn",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub service_tier_for_turn: Option<String>,
    #[serde(rename = "summary", default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<ReasoningSummary>,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(
        rename = "toolOutput",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub tool_output: Option<TurnToolOutput>,
    #[serde(
        rename = "turnTrigger",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub turn_trigger: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnStartResponse {
    #[serde(rename = "turn")]
    pub turn: Turn,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnSteerParams {
    #[serde(
        rename = "additionalContext",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_context: Option<std::collections::BTreeMap<String, AdditionalContextEntry>>,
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
    #[serde(
        rename = "responsesapiClientMetadata",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub responsesapi_client_metadata: Option<std::collections::BTreeMap<String, String>>,
    #[serde(
        rename = "responsesapiClientMetadataPatch",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub responsesapi_client_metadata_patch: Option<std::collections::BTreeMap<String, String>>,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnSteerResponse {
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnInterruptParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

pub type TurnInterruptResponse = serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CommandExecutionRequestApprovalParams {
    #[serde(
        rename = "additionalPermissions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_permissions: Option<AdditionalPermissionProfile>,
    #[serde(
        rename = "approvalId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub approval_id: Option<String>,
    #[serde(
        rename = "availableDecisions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub available_decisions: Option<Vec<CommandExecutionApprovalDecision>>,
    #[serde(rename = "command", default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(
        rename = "commandActions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub command_actions: Option<Vec<CommandAction>>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<LegacyAppPathString>,
    #[serde(
        rename = "environmentId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub environment_id: Option<String>,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "kind", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<CommandExecutionApprovalKind>,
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
    #[serde(
        rename = "proposedNetworkPolicyAmendments",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub proposed_network_policy_amendments: Option<Vec<NetworkPolicyAmendment>>,
    #[serde(rename = "reason", default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(rename = "startedAtMs")]
    pub started_at_ms: i64,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandExecutionRequestApprovalResponse {
    #[serde(rename = "decision")]
    pub decision: CommandExecutionApprovalDecision,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileChangeRequestApprovalParams {
    #[serde(rename = "grantRoot", default, skip_serializing_if = "Option::is_none")]
    pub grant_root: Option<String>,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "reason", default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(rename = "startedAtMs")]
    pub started_at_ms: i64,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileChangeRequestApprovalResponse {
    #[serde(rename = "decision")]
    pub decision: FileChangeApprovalDecision,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PermissionsRequestApprovalParams {
    #[serde(rename = "cwd")]
    pub cwd: LegacyAppPathString,
    #[serde(
        rename = "environmentId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub environment_id: Option<String>,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "permissions")]
    pub permissions: RequestPermissionProfile,
    #[serde(rename = "reason", default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(rename = "startedAtMs")]
    pub started_at_ms: i64,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PermissionsRequestApprovalResponse {
    #[serde(rename = "permissions")]
    pub permissions: GrantedPermissionProfile,
    #[serde(rename = "scope", default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<PermissionGrantScope>,
    #[serde(
        rename = "strictAutoReview",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub strict_auto_review: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode")]
pub enum McpServerElicitationRequestParams {
    #[serde(rename = "openai/userVerification")]
    OpenaiUserVerification {
        #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
        meta: Option<serde_json::Value>,
        #[serde(rename = "challenge")]
        challenge: String,
        #[serde(rename = "description")]
        description: String,
        #[serde(rename = "title")]
        title: String,
    },
    #[serde(rename = "form")]
    Form {
        #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
        meta: Option<serde_json::Value>,
        #[serde(rename = "message")]
        message: String,
        #[serde(rename = "requestedSchema")]
        requested_schema: McpElicitationSchema,
    },
    #[serde(rename = "openai/form")]
    OpenaiForm {
        #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
        meta: Option<serde_json::Value>,
        #[serde(rename = "message")]
        message: String,
        #[serde(rename = "requestedSchema")]
        requested_schema: serde_json::Value,
    },
    #[serde(rename = "openaiForm")]
    OpenaiForm_ {
        #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
        meta: Option<serde_json::Value>,
        #[serde(rename = "message")]
        message: String,
        #[serde(rename = "requestedSchema")]
        requested_schema: serde_json::Value,
    },
    #[serde(rename = "url")]
    Url {
        #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
        meta: Option<serde_json::Value>,
        #[serde(rename = "elicitationId")]
        elicitation_id: String,
        #[serde(rename = "message")]
        message: String,
        #[serde(rename = "url")]
        url: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpServerElicitationRequestResponse {
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Value>,
    #[serde(rename = "action")]
    pub action: McpServerElicitationAction,
    #[serde(rename = "content", default, skip_serializing_if = "Option::is_none")]
    pub content: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolRequestUserInputParams {
    #[serde(
        rename = "autoResolutionMs",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auto_resolution_ms: Option<u64>,
    #[serde(rename = "isBlocking")]
    pub is_blocking: bool,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "questions")]
    pub questions: Vec<ToolRequestUserInputQuestion>,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolRequestUserInputResponse {
    #[serde(rename = "answers")]
    pub answers: std::collections::BTreeMap<String, ToolRequestUserInputAnswer>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DynamicToolCallResponse {
    #[serde(rename = "contentItems")]
    pub content_items: Vec<DynamicToolCallOutputContentItem>,
    #[serde(rename = "success")]
    pub success: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ErrorNotification {
    #[serde(rename = "error")]
    pub error: TurnError,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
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
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "tokenUsage")]
    pub token_usage: ThreadTokenUsage,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnStartedNotification {
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turn")]
    pub turn: Turn,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnCompletedNotification {
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turn")]
    pub turn: Turn,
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
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemStartedNotification {
    #[serde(rename = "item")]
    pub item: ThreadItem,
    #[serde(rename = "startedAtMs")]
    pub started_at_ms: i64,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemCompletedNotification {
    #[serde(rename = "completedAtMs")]
    pub completed_at_ms: i64,
    #[serde(
        rename = "contentTokenCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub content_token_count: Option<u64>,
    #[serde(rename = "item")]
    pub item: ThreadItem,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentMessageDeltaNotification {
    #[serde(rename = "delta")]
    pub delta: String,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanDeltaNotification {
    #[serde(rename = "delta")]
    pub delta: String,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CommandExecutionOutputDeltaNotification {
    #[serde(rename = "delta")]
    pub delta: String,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileChangeOutputDeltaNotification {
    #[serde(rename = "delta")]
    pub delta: String,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServerRequestResolvedNotification {
    #[serde(rename = "requestId")]
    pub request_id: RequestId,
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccountRateLimitsUpdatedNotification {
    #[serde(rename = "rateLimits")]
    pub rate_limits: RateLimitSnapshot,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReasoningSummaryTextDeltaNotification {
    #[serde(rename = "delta")]
    pub delta: String,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "summaryIndex")]
    pub summary_index: i64,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReasoningTextDeltaNotification {
    #[serde(rename = "contentIndex")]
    pub content_index: i64,
    #[serde(rename = "delta")]
    pub delta: String,
    #[serde(rename = "itemId")]
    pub item_id: String,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContextCompactedNotification {
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelReroutedNotification {
    #[serde(rename = "fromModel")]
    pub from_model: String,
    #[serde(rename = "reason")]
    pub reason: ModelRerouteReason,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "toModel")]
    pub to_model: String,
    #[serde(rename = "turnId")]
    pub turn_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WarningNotification {
    #[serde(rename = "message")]
    pub message: String,
    #[serde(rename = "threadId", default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InitializeCapabilities {
    #[serde(
        rename = "experimentalApi",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub experimental_api: Option<bool>,
    #[serde(
        rename = "explicitGatewayOauth",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub explicit_gateway_oauth: Option<bool>,
    #[serde(
        rename = "extensions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub extensions: Option<serde_json::Value>,
    #[serde(
        rename = "mcpServerOpenaiFormElicitation",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub mcp_server_openai_form_elicitation: Option<bool>,
    #[serde(
        rename = "optOutNotificationMethods",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub opt_out_notification_methods: Option<Vec<String>>,
    #[serde(
        rename = "requestAttestation",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub request_attestation: Option<bool>,
    #[serde(
        rename = "requiredHumanApproval",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub required_human_approval: Option<bool>,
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
pub enum ApprovalsReviewer {
    #[serde(rename = "user")]
    User,
    #[serde(rename = "auto_review")]
    AutoReview,
    #[serde(rename = "guardian_subagent")]
    GuardianSubagent,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DynamicToolSpec {
    #[serde(rename = "function")]
    Function {
        #[serde(
            rename = "deferLoading",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        defer_loading: Option<bool>,
        #[serde(rename = "description")]
        description: String,
        #[serde(rename = "inputSchema")]
        input_schema: serde_json::Value,
        #[serde(rename = "name")]
        name: String,
    },
    #[serde(rename = "namespace")]
    Namespace {
        #[serde(rename = "description")]
        description: String,
        #[serde(rename = "name")]
        name: String,
        #[serde(rename = "tools")]
        tools: Vec<DynamicToolNamespaceTool>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnEnvironmentParams {
    #[serde(rename = "cwd")]
    pub cwd: LegacyAppPathString,
    #[serde(rename = "environmentId")]
    pub environment_id: String,
    #[serde(
        rename = "runtimeWorkspaceRoots",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub runtime_workspace_roots: Option<Vec<LegacyAppPathString>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ThreadHistoryMode {
    #[serde(rename = "legacy")]
    Legacy,
    #[serde(rename = "paginated")]
    Paginated,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MultiAgentMode {
    Named(MultiAgentModeName),
    Custom {
        #[serde(rename = "custom")]
        custom: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Personality {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "friendly")]
    Friendly,
    #[serde(rename = "pragmatic")]
    Pragmatic,
    #[serde(other)]
    Unknown,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SelectedCapabilityRoot {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "location")]
    pub location: CapabilityRootLocation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ThreadStartSource {
    #[serde(rename = "startup")]
    Startup,
    #[serde(rename = "clear")]
    Clear,
    #[serde(other)]
    Unknown,
}

pub type ThreadSource = String;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ActivePermissionProfile {
    #[serde(rename = "extends", default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[serde(rename = "id")]
    pub id: String,
}

pub type LegacyAppPathString = String;

pub type ReasoningEffort = String;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum SandboxPolicy {
    #[serde(rename = "dangerFullAccess")]
    DangerFullAccess,
    #[serde(rename = "readOnly")]
    ReadOnly {
        #[serde(
            rename = "networkAccess",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        network_access: Option<bool>,
    },
    #[serde(rename = "externalSandbox")]
    ExternalSandbox {
        #[serde(
            rename = "networkAccess",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        network_access: Option<NetworkAccess>,
    },
    #[serde(rename = "workspaceWrite")]
    WorkspaceWrite {
        #[serde(
            rename = "excludeSlashTmp",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        exclude_slash_tmp: Option<bool>,
        #[serde(
            rename = "excludeTmpdirEnvVar",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        exclude_tmpdir_env_var: Option<bool>,
        #[serde(
            rename = "networkAccess",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        network_access: Option<bool>,
        #[serde(
            rename = "writableRoots",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        writable_roots: Option<Vec<AbsolutePathBuf>>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    #[serde(
        rename = "agentNickname",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub agent_nickname: Option<String>,
    #[serde(rename = "agentRole", default, skip_serializing_if = "Option::is_none")]
    pub agent_role: Option<String>,
    #[serde(
        rename = "attachedToThreadId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub attached_to_thread_id: Option<String>,
    #[serde(
        rename = "canAcceptDirectInput",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub can_accept_direct_input: Option<bool>,
    #[serde(rename = "cliVersion")]
    pub cli_version: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(rename = "cwd")]
    pub cwd: AbsolutePathBuf,
    #[serde(
        rename = "daybreakEnabled",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub daybreak_enabled: Option<bool>,
    #[serde(
        rename = "daybreakProgramPropagationEnrolled",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub daybreak_program_propagation_enrolled: Option<bool>,
    #[serde(
        rename = "environments",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub environments: Option<Vec<ThreadEnvironment>>,
    #[serde(rename = "ephemeral")]
    pub ephemeral: bool,
    #[serde(rename = "extra", default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<ThreadExtra>,
    #[serde(
        rename = "forkedFromId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub forked_from_id: Option<String>,
    #[serde(rename = "gitInfo", default, skip_serializing_if = "Option::is_none")]
    pub git_info: Option<GitInfo>,
    #[serde(
        rename = "historyMode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub history_mode: Option<ThreadHistoryMode>,
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "model", default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(rename = "modelProvider")]
    pub model_provider: String,
    #[serde(rename = "name", default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(
        rename = "originator",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub originator: Option<String>,
    #[serde(
        rename = "parentThreadId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_thread_id: Option<String>,
    #[serde(rename = "path", default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(rename = "preview")]
    pub preview: String,
    #[serde(rename = "projectId", default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(
        rename = "reasoningEffort",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_effort: Option<ReasoningEffort>,
    #[serde(rename = "recencyAt", default, skip_serializing_if = "Option::is_none")]
    pub recency_at: Option<i64>,
    #[serde(rename = "section", default, skip_serializing_if = "Option::is_none")]
    pub section: Option<ThreadSection>,
    #[serde(
        rename = "sectionEnteredAt",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub section_entered_at: Option<i64>,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "source")]
    pub source: SessionSource,
    #[serde(rename = "status")]
    pub status: ThreadStatus,
    #[serde(
        rename = "threadSource",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub thread_source: Option<ThreadSource>,
    #[serde(rename = "turns")]
    pub turns: Vec<Turn>,
    #[serde(rename = "updatedAt")]
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ResponseItem {
    #[serde(rename = "additional_tools")]
    AdditionalTools {
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(rename = "role")]
        role: String,
        #[serde(rename = "tools")]
        tools: Vec<serde_json::Value>,
    },
    #[serde(rename = "message")]
    Message {
        #[serde(rename = "content")]
        content: Vec<ContentItem>,
        #[serde(
            rename = "encrypted_content",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_content: Option<String>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "phase", default, skip_serializing_if = "Option::is_none")]
        phase: Option<MessagePhase>,
        #[serde(rename = "role")]
        role: String,
        #[serde(rename = "status", default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
    },
    #[serde(rename = "agent_message")]
    AgentMessage {
        #[serde(rename = "author")]
        author: String,
        #[serde(rename = "content")]
        content: Vec<AgentMessageInputContent>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "recipient")]
        recipient: String,
    },
    #[serde(rename = "reasoning")]
    Reasoning {
        #[serde(rename = "content", default, skip_serializing_if = "Option::is_none")]
        content: Option<Vec<ReasoningItemContent>>,
        #[serde(
            rename = "encrypted_content",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_content: Option<String>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "summary")]
        summary: Vec<ReasoningItemReasoningSummary>,
    },
    #[serde(rename = "local_shell_call")]
    LocalShellCall {
        #[serde(rename = "action")]
        action: LocalShellAction,
        #[serde(rename = "call_id", default, skip_serializing_if = "Option::is_none")]
        call_id: Option<String>,
        #[serde(
            rename = "encrypted_content",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_content: Option<String>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "status")]
        status: LocalShellStatus,
    },
    #[serde(rename = "function_call")]
    FunctionCall {
        #[serde(rename = "arguments")]
        arguments: String,
        #[serde(rename = "call_id")]
        call_id: String,
        #[serde(
            rename = "encrypted_content",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_content: Option<String>,
        #[serde(
            rename = "encrypted_function_args",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_function_args: Option<Vec<String>>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "name")]
        name: String,
        #[serde(rename = "namespace", default, skip_serializing_if = "Option::is_none")]
        namespace: Option<String>,
        #[serde(rename = "status", default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
    },
    #[serde(rename = "tool_search_call")]
    ToolSearchCall {
        #[serde(rename = "arguments")]
        arguments: serde_json::Value,
        #[serde(rename = "call_id", default, skip_serializing_if = "Option::is_none")]
        call_id: Option<String>,
        #[serde(
            rename = "encrypted_content",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_content: Option<String>,
        #[serde(rename = "execution")]
        execution: String,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "status", default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
    },
    #[serde(rename = "function_call_output")]
    FunctionCallOutput {
        #[serde(rename = "call_id", default, skip_serializing_if = "Option::is_none")]
        call_id: Option<String>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "name", default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(rename = "namespace", default, skip_serializing_if = "Option::is_none")]
        namespace: Option<String>,
        #[serde(rename = "output")]
        output: FunctionCallOutputBody,
    },
    #[serde(rename = "custom_tool_call")]
    CustomToolCall {
        #[serde(rename = "call_id")]
        call_id: String,
        #[serde(
            rename = "encrypted_content",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_content: Option<String>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(rename = "input")]
        input: String,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "name")]
        name: String,
        #[serde(rename = "namespace", default, skip_serializing_if = "Option::is_none")]
        namespace: Option<String>,
        #[serde(rename = "status", default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
    },
    #[serde(rename = "custom_tool_call_output")]
    CustomToolCallOutput {
        #[serde(rename = "call_id")]
        call_id: String,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "name", default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(rename = "output")]
        output: FunctionCallOutputBody,
    },
    #[serde(rename = "tool_search_output")]
    ToolSearchOutput {
        #[serde(rename = "call_id", default, skip_serializing_if = "Option::is_none")]
        call_id: Option<String>,
        #[serde(rename = "execution")]
        execution: String,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "status")]
        status: String,
        #[serde(rename = "tools")]
        tools: Vec<serde_json::Value>,
    },
    #[serde(rename = "web_search_call")]
    WebSearchCall {
        #[serde(rename = "action", default, skip_serializing_if = "Option::is_none")]
        action: Option<ResponsesApiWebSearchAction>,
        #[serde(
            rename = "encrypted_content",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_content: Option<String>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "status", default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
    },
    #[serde(rename = "image_generation_call")]
    ImageGenerationCall {
        #[serde(
            rename = "encrypted_content",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_content: Option<String>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
        #[serde(rename = "result")]
        result: String,
        #[serde(
            rename = "revised_prompt",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        revised_prompt: Option<String>,
        #[serde(rename = "status")]
        status: String,
    },
    #[serde(rename = "compaction")]
    Compaction {
        #[serde(rename = "encrypted_content")]
        encrypted_content: String,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
    },
    #[serde(rename = "configuration_update")]
    ConfigurationUpdate {
        #[serde(rename = "reasoning")]
        reasoning: ConfigurationReasoning,
    },
    #[serde(rename = "compaction_trigger")]
    CompactionTrigger,
    #[serde(rename = "context_compaction")]
    ContextCompaction {
        #[serde(
            rename = "encrypted_content",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        encrypted_content: Option<String>,
        #[serde(rename = "id", default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(
            rename = "internal_chat_message_metadata_passthrough",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        internal_chat_message_metadata_passthrough: Option<InternalChatMessageMetadataPassthrough>,
    },
    #[serde(rename = "other")]
    Other,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadResumeInitialTurnsPageParams {
    #[serde(rename = "itemsView", default, skip_serializing_if = "Option::is_none")]
    pub items_view: Option<TurnItemsView>,
    #[serde(rename = "limit", default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
    #[serde(
        rename = "sortDirection",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sort_direction: Option<SortDirection>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollaborationMode {
    #[serde(rename = "mode")]
    pub mode: ModeKind,
    #[serde(rename = "settings")]
    pub settings: Settings,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnsPage {
    #[serde(
        rename = "backwardsCursor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub backwards_cursor: Option<String>,
    #[serde(rename = "data")]
    pub data: Vec<Turn>,
    #[serde(
        rename = "nextCursor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadReadState {
    #[serde(
        rename = "firstUnread",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub first_unread: Option<ThreadUnreadPosition>,
    #[serde(rename = "revision")]
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdditionalContextEntry {
    #[serde(rename = "kind")]
    pub kind: AdditionalContextKind,
    #[serde(rename = "name", default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "value")]
    pub value: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CyberAccessProgram {
    #[serde(rename = "standard")]
    Standard,
    #[serde(rename = "daybreakBlue")]
    DaybreakBlue,
    #[serde(rename = "daybreakRed")]
    DaybreakRed,
    #[serde(other)]
    Unknown,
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
    #[serde(rename = "concise")]
    Concise,
    #[serde(rename = "detailed")]
    Detailed,
    #[serde(rename = "none")]
    None,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnToolOutput {
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "namespace", default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    #[serde(rename = "output")]
    pub output: FunctionCallOutputBody,
    #[serde(rename = "retain", default, skip_serializing_if = "Option::is_none")]
    pub retain: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    #[serde(
        rename = "completedAt",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub completed_at: Option<i64>,
    #[serde(
        rename = "durationMs",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub duration_ms: Option<i64>,
    #[serde(rename = "error", default, skip_serializing_if = "Option::is_none")]
    pub error: Option<TurnError>,
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "items")]
    pub items: Vec<ThreadItem>,
    #[serde(rename = "itemsView", default, skip_serializing_if = "Option::is_none")]
    pub items_view: Option<TurnItemsView>,
    #[serde(
        rename = "rootTurnId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub root_turn_id: Option<String>,
    #[serde(rename = "startedAt", default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    #[serde(rename = "status")]
    pub status: TurnStatus,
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
#[serde(untagged)]
pub enum CommandExecutionApprovalDecision {
    Named(CommandExecutionApprovalDecisionName),
    AcceptWithExecpolicyAmendment {
        #[serde(rename = "acceptWithExecpolicyAmendment")]
        accept_with_execpolicy_amendment:
            CommandExecutionApprovalDecisionAcceptWithExecpolicyAmendment,
    },
    ApplyNetworkPolicyAmendment {
        #[serde(rename = "applyNetworkPolicyAmendment")]
        apply_network_policy_amendment: CommandExecutionApprovalDecisionApplyNetworkPolicyAmendment,
    },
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CommandExecutionApprovalKind {
    #[serde(rename = "command")]
    Command,
    #[serde(rename = "writeStdin")]
    WriteStdin,
    #[serde(rename = "humanCommand")]
    HumanCommand,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetworkApprovalContext {
    #[serde(rename = "host")]
    pub host: String,
    #[serde(rename = "protocol")]
    pub protocol: NetworkApprovalProtocol,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetworkPolicyAmendment {
    #[serde(rename = "action")]
    pub action: NetworkPolicyRuleAction,
    #[serde(rename = "host")]
    pub host: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FileChangeApprovalDecision {
    #[serde(rename = "accept")]
    Accept,
    #[serde(rename = "acceptForSession")]
    AcceptForSession,
    #[serde(rename = "decline")]
    Decline,
    #[serde(rename = "cancel")]
    Cancel,
    #[serde(other)]
    Unknown,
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
pub struct GrantedPermissionProfile {
    #[serde(
        rename = "fileSystem",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub file_system: Option<AdditionalFileSystemPermissions>,
    #[serde(rename = "network", default, skip_serializing_if = "Option::is_none")]
    pub network: Option<AdditionalNetworkPermissions>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PermissionGrantScope {
    #[serde(rename = "turn")]
    Turn,
    #[serde(rename = "session")]
    Session,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationSchema {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    #[serde(rename = "properties")]
    pub properties: std::collections::BTreeMap<String, McpElicitationPrimitiveSchema>,
    #[serde(rename = "required", default, skip_serializing_if = "Option::is_none")]
    pub required: Option<Vec<String>>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationObjectType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpServerElicitationAction {
    #[serde(rename = "accept")]
    Accept,
    #[serde(rename = "decline")]
    Decline,
    #[serde(rename = "cancel")]
    Cancel,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolRequestUserInputQuestion {
    #[serde(rename = "header")]
    pub header: String,
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "isOther", default, skip_serializing_if = "Option::is_none")]
    pub is_other: Option<bool>,
    #[serde(rename = "isSecret", default, skip_serializing_if = "Option::is_none")]
    pub is_secret: Option<bool>,
    #[serde(rename = "options", default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<ToolRequestUserInputOption>>,
    #[serde(rename = "question")]
    pub question: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolRequestUserInputAnswer {
    #[serde(rename = "answers")]
    pub answers: Vec<String>,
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
    #[serde(
        rename = "misalignment",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub misalignment: Option<MisalignmentErrorDetails>,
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
        #[serde(rename = "fragments")]
        fragments: Vec<HookPromptFragment>,
        #[serde(rename = "id")]
        id: String,
    },
    #[serde(rename = "agentMessage")]
    AgentMessage {
        #[serde(rename = "delivery", default, skip_serializing_if = "Option::is_none")]
        delivery: Option<AgentMessageDelivery>,
        #[serde(rename = "id")]
        id: String,
        #[serde(
            rename = "memoryCitation",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        memory_citation: Option<MemoryCitation>,
        #[serde(
            rename = "moderation",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        moderation: Option<AgentMessageModeration>,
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
        #[serde(
            rename = "durationMs",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        duration_ms: Option<i64>,
        #[serde(rename = "exitCode", default, skip_serializing_if = "Option::is_none")]
        exit_code: Option<i64>,
        #[serde(rename = "id")]
        id: String,
        #[serde(rename = "pluginId", default, skip_serializing_if = "Option::is_none")]
        plugin_id: Option<String>,
        #[serde(rename = "processId", default, skip_serializing_if = "Option::is_none")]
        process_id: Option<String>,
        #[serde(
            rename = "scriptPath",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        script_path: Option<String>,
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
        #[serde(
            rename = "durationMs",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        duration_ms: Option<i64>,
        #[serde(
            rename = "environmentId",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        environment_id: Option<String>,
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
        #[serde(rename = "pluginId", default, skip_serializing_if = "Option::is_none")]
        plugin_id: Option<String>,
        #[serde(
            rename = "readOnlyHint",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        read_only_hint: Option<bool>,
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
        #[serde(
            rename = "durationMs",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        duration_ms: Option<i64>,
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
        #[serde(rename = "senderThreadId")]
        sender_thread_id: String,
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
        #[serde(rename = "durationMs")]
        duration_ms: u64,
        #[serde(rename = "id")]
        id: String,
    },
    #[serde(rename = "imageGeneration")]
    ImageGeneration {
        #[serde(rename = "failure", default, skip_serializing_if = "Option::is_none")]
        failure: Option<ImageGenerationFailure>,
        #[serde(rename = "fileId", default, skip_serializing_if = "Option::is_none")]
        file_id: Option<String>,
        #[serde(
            rename = "generationId",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        generation_id: Option<String>,
        #[serde(rename = "id")]
        id: String,
        #[serde(
            rename = "inputImages",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        input_images: Option<Vec<ImageGenerationInputImage>>,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RequestId {
    V0(String),
    V1(i64),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RateLimitSnapshot {
    #[serde(rename = "credits", default, skip_serializing_if = "Option::is_none")]
    pub credits: Option<CreditsSnapshot>,
    #[serde(
        rename = "individualLimit",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub individual_limit: Option<SpendControlLimitSnapshot>,
    #[serde(rename = "limitId", default, skip_serializing_if = "Option::is_none")]
    pub limit_id: Option<String>,
    #[serde(rename = "limitName", default, skip_serializing_if = "Option::is_none")]
    pub limit_name: Option<String>,
    #[serde(
        rename = "normalModelSlug",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub normal_model_slug: Option<String>,
    #[serde(rename = "planType", default, skip_serializing_if = "Option::is_none")]
    pub plan_type: Option<PlanType>,
    #[serde(rename = "primary", default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<RateLimitWindow>,
    #[serde(
        rename = "rateLimitReachedType",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub rate_limit_reached_type: Option<RateLimitReachedType>,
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
pub enum ModelRerouteReason {
    #[serde(rename = "highRiskCyberActivity")]
    HighRiskCyberActivity,
    #[serde(other)]
    Unknown,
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
#[serde(tag = "type")]
pub enum DynamicToolNamespaceTool {
    #[serde(rename = "function")]
    Function {
        #[serde(
            rename = "deferLoading",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        defer_loading: Option<bool>,
        #[serde(rename = "description")]
        description: String,
        #[serde(rename = "inputSchema")]
        input_schema: serde_json::Value,
        #[serde(rename = "name")]
        name: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MultiAgentModeName {
    #[serde(rename = "explicitRequestOnly")]
    ExplicitRequestOnly,
    #[serde(rename = "proactive")]
    Proactive,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CapabilityRootLocation {
    #[serde(rename = "environment")]
    Environment {
        #[serde(rename = "environmentId")]
        environment_id: String,
        #[serde(rename = "path")]
        path: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NetworkAccess {
    #[serde(rename = "restricted")]
    Restricted,
    #[serde(rename = "enabled")]
    Enabled,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadEnvironment {
    #[serde(rename = "cwd")]
    pub cwd: LegacyAppPathString,
    #[serde(rename = "environmentId")]
    pub environment_id: String,
    #[serde(rename = "runtimeWorkspaceRoots")]
    pub runtime_workspace_roots: Vec<LegacyAppPathString>,
}

pub type ThreadExtra = serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GitInfo {
    #[serde(rename = "branch", default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(rename = "originUrl", default, skip_serializing_if = "Option::is_none")]
    pub origin_url: Option<String>,
    #[serde(rename = "sha", default, skip_serializing_if = "Option::is_none")]
    pub sha: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadSection {
    #[serde(
        rename = "appearance",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub appearance: Option<ThreadSectionAppearance>,
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "name")]
    pub name: String,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ThreadStatus {
    #[serde(rename = "notLoaded")]
    NotLoaded,
    #[serde(rename = "idle")]
    Idle,
    #[serde(rename = "systemError")]
    SystemError,
    #[serde(rename = "active")]
    Active {
        #[serde(rename = "activeFlags")]
        active_flags: Vec<ThreadActiveFlag>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ContentItem {
    #[serde(rename = "input_text")]
    InputText {
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(rename = "input_image")]
    InputImage {
        #[serde(rename = "detail", default, skip_serializing_if = "Option::is_none")]
        detail: Option<ImageDetail>,
        #[serde(rename = "file_id", default, skip_serializing_if = "Option::is_none")]
        file_id: Option<String>,
        #[serde(rename = "image_url", default, skip_serializing_if = "Option::is_none")]
        image_url: Option<String>,
    },
    #[serde(rename = "input_audio")]
    InputAudio {
        #[serde(rename = "audio_url", default, skip_serializing_if = "Option::is_none")]
        audio_url: Option<String>,
        #[serde(rename = "file_id", default, skip_serializing_if = "Option::is_none")]
        file_id: Option<String>,
    },
    #[serde(rename = "output_text")]
    OutputText {
        #[serde(
            rename = "annotations",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        annotations: Option<Vec<serde_json::Value>>,
        #[serde(rename = "logprobs", default, skip_serializing_if = "Option::is_none")]
        logprobs: Option<Vec<serde_json::Value>>,
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InternalChatMessageMetadataPassthrough {
    #[serde(rename = "turn_id", default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MessagePhase {
    #[serde(rename = "commentary")]
    Commentary,
    #[serde(rename = "partial_answer")]
    PartialAnswer,
    #[serde(rename = "final_answer")]
    FinalAnswer,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AgentMessageInputContent {
    #[serde(rename = "input_text")]
    InputText {
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(rename = "encrypted_content")]
    EncryptedContent {
        #[serde(rename = "encrypted_content")]
        encrypted_content: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ReasoningItemContent {
    #[serde(rename = "reasoning_text")]
    ReasoningText {
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(rename = "text")]
    Text {
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ReasoningItemReasoningSummary {
    #[serde(rename = "summary_text")]
    SummaryText {
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum LocalShellAction {
    #[serde(rename = "exec")]
    Exec {
        #[serde(rename = "command")]
        command: Vec<String>,
        #[serde(rename = "env", default, skip_serializing_if = "Option::is_none")]
        env: Option<std::collections::BTreeMap<String, String>>,
        #[serde(
            rename = "timeout_ms",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        timeout_ms: Option<u64>,
        #[serde(rename = "user", default, skip_serializing_if = "Option::is_none")]
        user: Option<String>,
        #[serde(
            rename = "working_directory",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        working_directory: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LocalShellStatus {
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "in_progress")]
    InProgress,
    #[serde(rename = "incomplete")]
    Incomplete,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FunctionCallOutputBody {
    V0(String),
    V1(Vec<FunctionCallOutputContentItem>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ResponsesApiWebSearchAction {
    #[serde(rename = "search")]
    Search {
        #[serde(rename = "queries", default, skip_serializing_if = "Option::is_none")]
        queries: Option<Vec<String>>,
        #[serde(rename = "query", default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
    },
    #[serde(rename = "open_page")]
    OpenPage {
        #[serde(rename = "url", default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    #[serde(rename = "find_in_page")]
    FindInPage {
        #[serde(rename = "pattern", default, skip_serializing_if = "Option::is_none")]
        pattern: Option<String>,
        #[serde(rename = "url", default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    #[serde(rename = "other")]
    Other,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigurationReasoning {
    #[serde(rename = "effort")]
    pub effort: ReasoningEffort,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TurnItemsView {
    #[serde(rename = "notLoaded")]
    NotLoaded,
    #[serde(rename = "summary")]
    Summary,
    #[serde(rename = "full")]
    Full,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortDirection {
    #[serde(rename = "asc")]
    Asc,
    #[serde(rename = "desc")]
    Desc,
    #[serde(other)]
    Unknown,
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
#[serde(tag = "type")]
pub enum ThreadUnreadPosition {
    #[serde(rename = "threadStart")]
    ThreadStart,
    #[serde(rename = "turn")]
    Turn {
        #[serde(rename = "turnId")]
        turn_id: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AdditionalContextKind {
    #[serde(rename = "untrusted")]
    Untrusted,
    #[serde(rename = "application")]
    Application,
    #[serde(other)]
    Unknown,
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
    #[serde(
        rename = "globScanMaxDepth",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub glob_scan_max_depth: Option<u64>,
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
pub enum CommandExecutionApprovalDecisionName {
    #[serde(rename = "accept")]
    Accept,
    #[serde(rename = "acceptForSession")]
    AcceptForSession,
    #[serde(rename = "decline")]
    Decline,
    #[serde(rename = "cancel")]
    Cancel,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CommandExecutionApprovalDecisionAcceptWithExecpolicyAmendment {
    #[serde(rename = "execpolicy_amendment")]
    pub execpolicy_amendment: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandExecutionApprovalDecisionApplyNetworkPolicyAmendment {
    #[serde(rename = "network_policy_amendment")]
    pub network_policy_amendment: NetworkPolicyAmendment,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NetworkPolicyRuleAction {
    #[serde(rename = "allow")]
    Allow,
    #[serde(rename = "deny")]
    Deny,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum McpElicitationPrimitiveSchema {
    V0(McpElicitationEnumSchema),
    V1(McpElicitationStringSchema),
    V2(McpElicitationNumberSchema),
    V3(McpElicitationBooleanSchema),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpElicitationObjectType {
    #[serde(rename = "object")]
    Object,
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
pub struct MisalignmentErrorDetails {
    #[serde(
        rename = "detailedExplanation",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub detailed_explanation: Option<String>,
    #[serde(rename = "errorType", default, skip_serializing_if = "Option::is_none")]
    pub error_type: Option<String>,
    #[serde(
        rename = "reviewTarget",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub review_target: Option<String>,
    #[serde(rename = "steer", default, skip_serializing_if = "Option::is_none")]
    pub steer: Option<MisalignmentSteer>,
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HookPromptFragment {
    #[serde(rename = "hookRunId")]
    pub hook_run_id: String,
    #[serde(rename = "text")]
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentMessageDelivery {
    #[serde(rename = "async")]
    Async,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryCitation {
    #[serde(rename = "entries")]
    pub entries: Vec<MemoryCitationEntry>,
    #[serde(rename = "threadIds")]
    pub thread_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentMessageModeration {
    #[serde(rename = "display", default, skip_serializing_if = "Option::is_none")]
    pub display: Option<AgentMessageDisplay>,
    #[serde(rename = "moderated")]
    pub moderated: bool,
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
    #[serde(rename = "agent")]
    Agent,
    #[serde(rename = "userShell")]
    UserShell,
    #[serde(rename = "unifiedExecStartup")]
    UnifiedExecStartup,
    #[serde(rename = "unifiedExecInteraction")]
    UnifiedExecInteraction,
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
        rename = "actionName",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub action_name: Option<String>,
    #[serde(rename = "appName", default, skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    #[serde(rename = "connectorId")]
    pub connector_id: String,
    #[serde(rename = "linkId", default, skip_serializing_if = "Option::is_none")]
    pub link_id: Option<String>,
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
    #[serde(rename = "preferredModelDisplayMode")]
    pub preferred_model_display_mode: McpAppDisplayMode,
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
    #[serde(rename = "wait")]
    Wait,
    #[serde(rename = "closeAgent")]
    CloseAgent,
    #[serde(rename = "sendMessage")]
    SendMessage,
    #[serde(rename = "followupTask")]
    FollowupTask,
    #[serde(rename = "interruptAgent")]
    InterruptAgent,
    #[serde(rename = "listAgents")]
    ListAgents,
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
    #[serde(rename = "other")]
    Other,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageGenerationInputImage {
    #[serde(rename = "path")]
    pub path: AbsolutePathBuf,
    #[serde(rename = "sha256")]
    pub sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CreditsSnapshot {
    #[serde(rename = "balance", default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<String>,
    #[serde(rename = "hasCredits")]
    pub has_credits: bool,
    #[serde(rename = "unlimited")]
    pub unlimited: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpendControlLimitSnapshot {
    #[serde(rename = "limit")]
    pub limit: String,
    #[serde(rename = "remainingPercent")]
    pub remaining_percent: i64,
    #[serde(rename = "resetsAt")]
    pub resets_at: i64,
    #[serde(rename = "used")]
    pub used: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlanType {
    #[serde(rename = "free")]
    Free,
    #[serde(rename = "go")]
    Go,
    #[serde(rename = "plus")]
    Plus,
    #[serde(rename = "pro")]
    Pro,
    #[serde(rename = "prolite")]
    Prolite,
    #[serde(rename = "promax")]
    Promax,
    #[serde(rename = "team")]
    Team,
    #[serde(rename = "self_serve_business_prolite")]
    SelfServeBusinessProlite,
    #[serde(rename = "self_serve_business_usage_based")]
    SelfServeBusinessUsageBased,
    #[serde(rename = "business")]
    Business,
    #[serde(rename = "ent26")]
    Ent26,
    #[serde(rename = "enterprise_cbp_automation")]
    EnterpriseCbpAutomation,
    #[serde(rename = "enterprise_cbp_usage_based")]
    EnterpriseCbpUsageBased,
    #[serde(rename = "enterprise")]
    Enterprise,
    #[serde(rename = "edu")]
    Edu,
    #[serde(rename = "edu_plus")]
    EduPlus,
    #[serde(rename = "edu_pro")]
    EduPro,
    #[serde(rename = "sci")]
    Sci,
    #[serde(rename = "sci_plus")]
    SciPlus,
    #[serde(rename = "unknown")]
    Unknown,
    #[serde(other)]
    Unrecognized,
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
pub enum RateLimitReachedType {
    #[serde(rename = "rate_limit_reached")]
    RateLimitReached,
    #[serde(rename = "workspace_owner_credits_depleted")]
    WorkspaceOwnerCreditsDepleted,
    #[serde(rename = "workspace_member_credits_depleted")]
    WorkspaceMemberCreditsDepleted,
    #[serde(rename = "workspace_owner_usage_limit_reached")]
    WorkspaceOwnerUsageLimitReached,
    #[serde(rename = "workspace_member_usage_limit_reached")]
    WorkspaceMemberUsageLimitReached,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadSectionAppearance {
    #[serde(rename = "color", default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(rename = "icon", default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SessionSourceName {
    #[serde(rename = "cli")]
    Cli,
    #[serde(rename = "vscode")]
    Vscode,
    #[serde(rename = "exec")]
    Exec,
    #[serde(rename = "appServer")]
    AppServer,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ThreadActiveFlag {
    #[serde(rename = "waitingOnApproval")]
    WaitingOnApproval,
    #[serde(rename = "waitingOnUserInput")]
    WaitingOnUserInput,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum FunctionCallOutputContentItem {
    #[serde(rename = "input_text")]
    InputText {
        #[serde(rename = "text")]
        text: String,
    },
    #[serde(rename = "input_image")]
    InputImage {
        #[serde(rename = "detail", default, skip_serializing_if = "Option::is_none")]
        detail: Option<ImageDetail>,
        #[serde(rename = "file_id", default, skip_serializing_if = "Option::is_none")]
        file_id: Option<String>,
        #[serde(rename = "image_url", default, skip_serializing_if = "Option::is_none")]
        image_url: Option<String>,
    },
    #[serde(rename = "input_audio")]
    InputAudio {
        #[serde(rename = "audio_url", default, skip_serializing_if = "Option::is_none")]
        audio_url: Option<String>,
        #[serde(rename = "file_id", default, skip_serializing_if = "Option::is_none")]
        file_id: Option<String>,
    },
    #[serde(rename = "encrypted_content")]
    EncryptedContent {
        #[serde(rename = "encrypted_content")]
        encrypted_content: String,
    },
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum McpElicitationEnumSchema {
    V0(McpElicitationSingleSelectEnumSchema),
    V1(McpElicitationMultiSelectEnumSchema),
    V2(McpElicitationLegacyTitledEnumSchema),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationStringSchema {
    #[serde(rename = "default", default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(
        rename = "description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(rename = "format", default, skip_serializing_if = "Option::is_none")]
    pub format: Option<McpElicitationStringFormat>,
    #[serde(rename = "maxLength", default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u64>,
    #[serde(rename = "minLength", default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u64>,
    #[serde(rename = "title", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationStringType,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationNumberSchema {
    #[serde(rename = "default", default, skip_serializing_if = "Option::is_none")]
    pub default: Option<f64>,
    #[serde(
        rename = "description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(rename = "maximum", default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<f64>,
    #[serde(rename = "minimum", default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<f64>,
    #[serde(rename = "title", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationNumberType,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationBooleanSchema {
    #[serde(rename = "default", default, skip_serializing_if = "Option::is_none")]
    pub default: Option<bool>,
    #[serde(
        rename = "description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(rename = "title", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationBooleanType,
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MisalignmentSteer {
    #[serde(rename = "message")]
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryCitationEntry {
    #[serde(rename = "lineEnd")]
    pub line_end: u64,
    #[serde(rename = "lineStart")]
    pub line_start: u64,
    #[serde(rename = "note")]
    pub note: String,
    #[serde(rename = "path")]
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode")]
pub enum AgentMessageDisplay {
    #[serde(rename = "show")]
    Show {
        #[serde(
            rename = "annotation",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        annotation: Option<AnswerAnnotation>,
        #[serde(rename = "trustedContacts")]
        trusted_contacts: TrustedContacts,
        #[serde(rename = "version")]
        version: u64,
    },
    #[serde(rename = "hide")]
    Hide {
        #[serde(rename = "replacement")]
        replacement: AnswerReplacement,
        #[serde(rename = "version")]
        version: u64,
    },
    #[serde(rename = "block")]
    Block {
        #[serde(rename = "reason")]
        reason: BlockReason,
        #[serde(rename = "version")]
        version: u64,
    },
    #[serde(other)]
    Unknown,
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
pub enum McpAppDisplayMode {
    #[serde(rename = "inline")]
    Inline,
    #[serde(rename = "fullscreen")]
    Fullscreen,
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
    #[serde(rename = "review")]
    Review,
    #[serde(rename = "compact")]
    Compact,
    #[serde(rename = "memory_consolidation")]
    MemoryConsolidation,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubAgentSourceThreadSpawn {
    #[serde(
        rename = "agent_nickname",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub agent_nickname: Option<String>,
    #[serde(
        rename = "agent_path",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub agent_path: Option<AgentPath>,
    #[serde(
        rename = "agent_role",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub agent_role: Option<String>,
    #[serde(rename = "depth")]
    pub depth: i64,
    #[serde(rename = "parent_thread_id")]
    pub parent_thread_id: ThreadId,
}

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum McpElicitationSingleSelectEnumSchema {
    V0(McpElicitationUntitledSingleSelectEnumSchema),
    V1(McpElicitationTitledSingleSelectEnumSchema),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum McpElicitationMultiSelectEnumSchema {
    V0(McpElicitationUntitledMultiSelectEnumSchema),
    V1(McpElicitationTitledMultiSelectEnumSchema),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationLegacyTitledEnumSchema {
    #[serde(rename = "default", default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(
        rename = "description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(rename = "enum")]
    pub r#enum: Vec<String>,
    #[serde(rename = "enumNames", default, skip_serializing_if = "Option::is_none")]
    pub enum_names: Option<Vec<String>>,
    #[serde(rename = "title", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationStringType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpElicitationStringFormat {
    #[serde(rename = "email")]
    Email,
    #[serde(rename = "uri")]
    Uri,
    #[serde(rename = "date")]
    Date,
    #[serde(rename = "date-time")]
    DateTime,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpElicitationStringType {
    #[serde(rename = "string")]
    String,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpElicitationNumberType {
    #[serde(rename = "number")]
    Number,
    #[serde(rename = "integer")]
    Integer,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpElicitationBooleanType {
    #[serde(rename = "boolean")]
    Boolean,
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
pub enum AnswerAnnotation {
    #[serde(rename = "wellbeingHelpline")]
    WellbeingHelpline {
        #[serde(rename = "subject")]
        subject: HelplineSubject,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrustedContacts {
    #[serde(rename = "check")]
    Check,
    #[serde(rename = "skip")]
    Skip,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum AnswerReplacement {
    #[serde(rename = "wellbeingPromptHelpline")]
    WellbeingPromptHelpline,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum BlockReason {
    #[serde(rename = "protection")]
    Protection {
        #[serde(rename = "protectionType")]
        protection_type: String,
    },
    #[serde(rename = "cyber")]
    Cyber {
        #[serde(
            rename = "trustedAccess",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        trusted_access: Option<bool>,
    },
    #[serde(other)]
    Unknown,
}

pub type AgentPath = String;

pub type ThreadId = String;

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationUntitledSingleSelectEnumSchema {
    #[serde(rename = "default", default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(
        rename = "description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(rename = "enum")]
    pub r#enum: Vec<String>,
    #[serde(rename = "title", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationStringType,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationTitledSingleSelectEnumSchema {
    #[serde(rename = "default", default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(
        rename = "description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(rename = "oneOf")]
    pub one_of: Vec<McpElicitationConstOption>,
    #[serde(rename = "title", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationStringType,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationUntitledMultiSelectEnumSchema {
    #[serde(rename = "default", default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Vec<String>>,
    #[serde(
        rename = "description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(rename = "items")]
    pub items: McpElicitationUntitledEnumItems,
    #[serde(rename = "maxItems", default, skip_serializing_if = "Option::is_none")]
    pub max_items: Option<u64>,
    #[serde(rename = "minItems", default, skip_serializing_if = "Option::is_none")]
    pub min_items: Option<u64>,
    #[serde(rename = "title", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationArrayType,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationTitledMultiSelectEnumSchema {
    #[serde(rename = "default", default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Vec<String>>,
    #[serde(
        rename = "description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(rename = "items")]
    pub items: McpElicitationTitledEnumItems,
    #[serde(rename = "maxItems", default, skip_serializing_if = "Option::is_none")]
    pub max_items: Option<u64>,
    #[serde(rename = "minItems", default, skip_serializing_if = "Option::is_none")]
    pub min_items: Option<u64>,
    #[serde(rename = "title", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationArrayType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HelplineSubject {
    #[serde(rename = "answer")]
    Answer,
    #[serde(rename = "prompt")]
    Prompt,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationConstOption {
    #[serde(rename = "const")]
    pub r#const: String,
    #[serde(rename = "title")]
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationUntitledEnumItems {
    #[serde(rename = "enum")]
    pub r#enum: Vec<String>,
    #[serde(rename = "type")]
    pub r#type: McpElicitationStringType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpElicitationArrayType {
    #[serde(rename = "array")]
    Array,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct McpElicitationTitledEnumItems {
    #[serde(rename = "anyOf")]
    pub any_of: Vec<McpElicitationConstOption>,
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
pub struct ThreadGoalGetResponse {
    #[serde(rename = "goal", default)]
    pub goal: Option<ThreadGoal>,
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
pub struct ThreadGoalSetResponse {
    #[serde(rename = "goal", default)]
    pub goal: Option<ThreadGoal>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadGoalClearParams {
    #[serde(rename = "threadId")]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadGoalUpdatedNotification {
    #[serde(rename = "threadId", default)]
    pub thread_id: String,
    #[serde(rename = "goal", default)]
    pub goal: Option<ThreadGoal>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadGoalClearedNotification {
    #[serde(rename = "threadId", default)]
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
