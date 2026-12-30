use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::engine::{AcpFlavor, EngineKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCapabilities {
    pub supports_model_switch_in_session: bool,
    pub supports_runtime_mode_switch_in_session: bool,
    pub pending_requests_survive_restart: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadCapabilities {
    pub can_read_thread_snapshot: bool,
    pub can_rollback_thread: bool,
    pub can_fork_thread: bool,
    pub can_fork_from_turn: bool,
    pub exposes_native_thread_id: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalQuality {
    Strong,
    Weak,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnCapabilities {
    pub exposes_native_turn_id: bool,
    pub emits_turn_started: bool,
    pub emits_turn_completed: bool,
    pub supports_interrupt: bool,
    pub supports_native_resume: bool,
    pub supports_active_steering: bool,
    pub active_steering_interrupts_tools: bool,
    pub active_steering_accepts_attachments: bool,
    pub active_steering_during_compaction: bool,
    pub supports_queued_messages: bool,
    pub terminal_status_quality: TerminalQuality,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingCapabilities {
    pub streams_assistant_text: bool,
    pub streams_reasoning: bool,
    pub streams_tool_output: bool,
    pub streams_plan_text: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCapabilities {
    pub exposes_tool_item_ids: bool,
    pub emits_tool_started: bool,
    pub emits_tool_completed: bool,
    pub supports_mcp_tools: bool,
    pub accepts_images: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalCapabilities {
    pub supports_command_approval: bool,
    pub supports_file_read_approval: bool,
    pub supports_file_change_approval: bool,
    pub approvals_have_native_request_ids: bool,
    pub approval_callbacks_are_live_only: bool,
    pub approvals_can_originate_from_subagents: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanningCapabilities {
    pub emits_todo_list: bool,
    pub emits_proposed_plan: bool,
    pub supports_structured_questions: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentCapabilities {
    pub supports_subagents: bool,
    pub emits_subagent_lifecycle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointCapabilities {
    pub provider_can_rollback_conversation: bool,
    pub provider_can_read_conversation_snapshot: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefStrength {
    Strong,
    Weak,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentityCapabilities {
    pub native_thread_ids: RefStrength,
    pub native_turn_ids: RefStrength,
    pub native_item_ids: RefStrength,
    pub native_request_ids: RefStrength,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Enforcement {
    Native,
    ClientBoundary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimePolicyCapabilities {
    pub enforcement: Enforcement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitsSource {
    Native,
    UsageReader,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitsCapabilities {
    pub reports_limits: bool,
    pub source: LimitsSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsCapabilities {
    pub native_budget: bool,
    pub reports_cost: bool,
    pub counts_during_turn: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub sessions: SessionCapabilities,
    pub threads: ThreadCapabilities,
    pub turns: TurnCapabilities,
    pub streaming: StreamingCapabilities,
    pub tools: ToolCapabilities,
    pub approvals: ApprovalCapabilities,
    pub planning: PlanningCapabilities,
    pub subagents: SubagentCapabilities,
    pub checkpointing: CheckpointCapabilities,
    pub identity: IdentityCapabilities,
    pub runtime_policy: RuntimePolicyCapabilities,
    pub limits: LimitsCapabilities,
    pub caps: CapsCapabilities,
}

const CLAUDE: Capabilities = Capabilities {
    sessions: SessionCapabilities {
        supports_model_switch_in_session: false,
        supports_runtime_mode_switch_in_session: true,
        pending_requests_survive_restart: false,
    },
    threads: ThreadCapabilities {
        can_read_thread_snapshot: false,
        can_rollback_thread: true,
        can_fork_thread: true,
        can_fork_from_turn: true,
        exposes_native_thread_id: true,
    },
    turns: TurnCapabilities {
        exposes_native_turn_id: false,
        emits_turn_started: true,
        emits_turn_completed: true,
        supports_interrupt: true,
        supports_native_resume: true,
        supports_active_steering: true,
        active_steering_interrupts_tools: false,
        active_steering_accepts_attachments: true,
        active_steering_during_compaction: false,
        supports_queued_messages: true,
        terminal_status_quality: TerminalQuality::Strong,
    },
    streaming: StreamingCapabilities {
        streams_assistant_text: true,
        streams_reasoning: true,
        streams_tool_output: false,
        streams_plan_text: false,
    },
    tools: ToolCapabilities {
        exposes_tool_item_ids: true,
        emits_tool_started: true,
        emits_tool_completed: true,
        supports_mcp_tools: true,
        accepts_images: true,
    },
    approvals: ApprovalCapabilities {
        supports_command_approval: true,
        supports_file_read_approval: true,
        supports_file_change_approval: true,
        approvals_have_native_request_ids: true,
        approval_callbacks_are_live_only: true,
        approvals_can_originate_from_subagents: true,
    },
    planning: PlanningCapabilities {
        emits_todo_list: true,
        emits_proposed_plan: true,
        supports_structured_questions: true,
    },
    subagents: SubagentCapabilities {
        supports_subagents: true,
        emits_subagent_lifecycle: true,
    },
    checkpointing: CheckpointCapabilities {
        provider_can_rollback_conversation: true,
        provider_can_read_conversation_snapshot: false,
    },
    identity: IdentityCapabilities {
        native_thread_ids: RefStrength::Strong,
        native_turn_ids: RefStrength::None,
        native_item_ids: RefStrength::Strong,
        native_request_ids: RefStrength::Strong,
    },
    runtime_policy: RuntimePolicyCapabilities {
        enforcement: Enforcement::Native,
    },
    limits: LimitsCapabilities {
        reports_limits: true,
        source: LimitsSource::Native,
    },
    caps: CapsCapabilities {
        native_budget: true,
        reports_cost: true,
        counts_during_turn: true,
    },
};

const CODEX: Capabilities = Capabilities {
    sessions: SessionCapabilities {
        supports_model_switch_in_session: true,
        supports_runtime_mode_switch_in_session: true,
        pending_requests_survive_restart: false,
    },
    threads: ThreadCapabilities {
        can_read_thread_snapshot: true,
        can_rollback_thread: true,
        can_fork_thread: true,
        can_fork_from_turn: true,
        exposes_native_thread_id: true,
    },
    turns: TurnCapabilities {
        exposes_native_turn_id: true,
        emits_turn_started: true,
        emits_turn_completed: true,
        supports_interrupt: true,
        supports_native_resume: true,
        supports_active_steering: true,
        active_steering_interrupts_tools: false,
        active_steering_accepts_attachments: true,
        active_steering_during_compaction: false,
        supports_queued_messages: true,
        terminal_status_quality: TerminalQuality::Strong,
    },
    streaming: StreamingCapabilities {
        streams_assistant_text: true,
        streams_reasoning: true,
        streams_tool_output: true,
        streams_plan_text: true,
    },
    tools: ToolCapabilities {
        exposes_tool_item_ids: true,
        emits_tool_started: true,
        emits_tool_completed: true,
        supports_mcp_tools: true,
        accepts_images: true,
    },
    approvals: ApprovalCapabilities {
        supports_command_approval: true,
        supports_file_read_approval: true,
        supports_file_change_approval: true,
        approvals_have_native_request_ids: true,
        approval_callbacks_are_live_only: true,
        approvals_can_originate_from_subagents: true,
    },
    planning: PlanningCapabilities {
        emits_todo_list: true,
        emits_proposed_plan: true,
        supports_structured_questions: true,
    },
    subagents: SubagentCapabilities {
        supports_subagents: true,
        emits_subagent_lifecycle: true,
    },
    checkpointing: CheckpointCapabilities {
        provider_can_rollback_conversation: true,
        provider_can_read_conversation_snapshot: true,
    },
    identity: IdentityCapabilities {
        native_thread_ids: RefStrength::Strong,
        native_turn_ids: RefStrength::Strong,
        native_item_ids: RefStrength::Strong,
        native_request_ids: RefStrength::Strong,
    },
    runtime_policy: RuntimePolicyCapabilities {
        enforcement: Enforcement::Native,
    },
    limits: LimitsCapabilities {
        reports_limits: true,
        source: LimitsSource::Native,
    },
    caps: CapsCapabilities {
        native_budget: false,
        reports_cost: false,
        counts_during_turn: true,
    },
};

const ACP_GENERIC: Capabilities = Capabilities {
    sessions: SessionCapabilities {
        supports_model_switch_in_session: false,
        supports_runtime_mode_switch_in_session: false,
        pending_requests_survive_restart: false,
    },
    threads: ThreadCapabilities {
        can_read_thread_snapshot: false,
        can_rollback_thread: false,
        can_fork_thread: false,
        can_fork_from_turn: false,
        exposes_native_thread_id: true,
    },
    turns: TurnCapabilities {
        exposes_native_turn_id: false,
        emits_turn_started: false,
        emits_turn_completed: true,
        supports_interrupt: true,
        supports_native_resume: false,
        supports_active_steering: true,
        active_steering_interrupts_tools: true,
        active_steering_accepts_attachments: false,
        active_steering_during_compaction: false,
        supports_queued_messages: true,
        terminal_status_quality: TerminalQuality::Strong,
    },
    streaming: StreamingCapabilities {
        streams_assistant_text: true,
        streams_reasoning: true,
        streams_tool_output: true,
        streams_plan_text: false,
    },
    tools: ToolCapabilities {
        exposes_tool_item_ids: true,
        emits_tool_started: true,
        emits_tool_completed: true,
        supports_mcp_tools: true,
        accepts_images: false,
    },
    approvals: ApprovalCapabilities {
        supports_command_approval: true,
        supports_file_read_approval: true,
        supports_file_change_approval: true,
        approvals_have_native_request_ids: false,
        approval_callbacks_are_live_only: true,
        approvals_can_originate_from_subagents: false,
    },
    planning: PlanningCapabilities {
        emits_todo_list: true,
        emits_proposed_plan: false,
        supports_structured_questions: true,
    },
    subagents: SubagentCapabilities {
        supports_subagents: false,
        emits_subagent_lifecycle: false,
    },
    checkpointing: CheckpointCapabilities {
        provider_can_rollback_conversation: false,
        provider_can_read_conversation_snapshot: false,
    },
    identity: IdentityCapabilities {
        native_thread_ids: RefStrength::Strong,
        native_turn_ids: RefStrength::None,
        native_item_ids: RefStrength::Weak,
        native_request_ids: RefStrength::Weak,
    },
    runtime_policy: RuntimePolicyCapabilities {
        enforcement: Enforcement::ClientBoundary,
    },
    limits: LimitsCapabilities {
        reports_limits: false,
        source: LimitsSource::None,
    },
    caps: CapsCapabilities {
        native_budget: false,
        reports_cost: false,
        counts_during_turn: false,
    },
};

fn grok() -> Capabilities {
    let mut caps = ACP_GENERIC;
    caps.planning.emits_proposed_plan = true;
    caps.runtime_policy.enforcement = Enforcement::Native;
    caps
}

fn gemini() -> Capabilities {
    let mut caps = ACP_GENERIC;
    caps.turns.supports_native_resume = true;
    caps.planning.supports_structured_questions = false;
    caps
}

fn agy() -> Capabilities {
    let mut caps = ACP_GENERIC;
    caps.sessions.supports_model_switch_in_session = true;
    caps.sessions.supports_runtime_mode_switch_in_session = true;
    caps.turns.supports_native_resume = true;
    caps.turns.supports_active_steering = true;
    caps.turns.active_steering_interrupts_tools = false;
    caps.turns.active_steering_accepts_attachments = true;
    caps.subagents.supports_subagents = true;
    caps.subagents.emits_subagent_lifecycle = true;
    caps.runtime_policy.enforcement = Enforcement::Native;
    caps
}

fn devin() -> Capabilities {
    let mut caps = named_acp(false, false);
    caps.turns.supports_active_steering = true;
    caps.turns.active_steering_interrupts_tools = false;
    caps.turns.active_steering_accepts_attachments = false;
    caps
}

fn named_acp(supports_resume: bool, supports_plan: bool) -> Capabilities {
    let mut caps = ACP_GENERIC;
    caps.sessions.supports_model_switch_in_session = true;
    caps.sessions.supports_runtime_mode_switch_in_session = true;
    caps.turns.supports_native_resume = supports_resume;
    caps.planning.emits_proposed_plan = supports_plan;
    caps.runtime_policy.enforcement = Enforcement::ClientBoundary;
    caps
}

fn pi() -> Capabilities {
    let mut caps = named_acp(true, false);
    caps.planning.emits_todo_list = false;
    caps.planning.supports_structured_questions = false;
    caps.tools.supports_mcp_tools = false;
    caps.tools.accepts_images = true;
    caps.caps.reports_cost = true;
    caps
}

impl Capabilities {
    pub fn for_engine(engine: EngineKind) -> Self {
        match engine {
            EngineKind::Claude => CLAUDE,
            EngineKind::Codex => CODEX,
            EngineKind::Acp(AcpFlavor::Generic) => ACP_GENERIC,
            EngineKind::Acp(AcpFlavor::Grok) => grok(),
            EngineKind::Acp(AcpFlavor::Agy) => agy(),
            EngineKind::Acp(AcpFlavor::Gemini) => gemini(),
            EngineKind::Acp(AcpFlavor::OpenCode) => named_acp(true, true),
            EngineKind::Acp(AcpFlavor::Cursor) => named_acp(true, true),
            EngineKind::Acp(AcpFlavor::Kiro) => named_acp(true, false),
            EngineKind::Acp(AcpFlavor::Pi) => pi(),
            EngineKind::Acp(AcpFlavor::Muse) => named_acp(false, false),
            EngineKind::Acp(AcpFlavor::Fx) => named_acp(false, false),
            EngineKind::Acp(AcpFlavor::Devin) => devin(),
            EngineKind::Acp(AcpFlavor::Ante) => {
                let mut caps = named_acp(false, false);
                caps.tools.supports_mcp_tools = false;
                caps
            }
            // Whether each can resume is read from its own handshake.
            EngineKind::Acp(_) => named_acp(false, false),
        }
    }

    pub fn apply_acp_initialize(&mut self, result: &Value) {
        let agent = &result["agentCapabilities"];
        let session = &agent["sessionCapabilities"];
        let advertised = |value: &Value| !value.is_null() && value != &Value::Bool(false);
        let load = agent["loadSession"].as_bool().unwrap_or(false);
        self.turns.supports_native_resume = load || advertised(&session["resume"]);
        let fork = advertised(&session["fork"]);
        self.threads.can_fork_thread = fork;
        self.threads.can_fork_from_turn = false;
        let accepts_images = agent["promptCapabilities"]["image"]
            .as_bool()
            .unwrap_or(false);
        self.tools.accepts_images = accepts_images;
        self.turns.active_steering_accepts_attachments = accepts_images;
        if advertised(&session["steer"]) || advertised(&agent["promptCapabilities"]["steer"]) {
            self.turns.supports_active_steering = true;
            self.turns.active_steering_interrupts_tools = false;
        }
    }

    pub fn apply_acp_session(&mut self, result: &Value) {
        let modes = result["modes"]["availableModes"]
            .as_array()
            .is_some_and(|modes| !modes.is_empty());
        self.sessions.supports_runtime_mode_switch_in_session = modes;
        let switchable = |id: &str| {
            result["configOptions"].as_array().is_some_and(|options| {
                options
                    .iter()
                    .any(|option| option["id"].as_str() == Some(id))
            })
        };
        if result.get("models").is_some_and(|models| !models.is_null()) || switchable("model") {
            self.sessions.supports_model_switch_in_session = true;
        }
    }
}

pub fn acp_mode_ids(session_result: &Value) -> Vec<String> {
    session_result["modes"]["availableModes"]
        .as_array()
        .map(|modes| {
            modes
                .iter()
                .filter_map(|mode| mode["id"].as_str())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "capabilities_tests.rs"]
mod tests;
