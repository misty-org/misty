//! What Codex answers about itself.

use crate::engine::capabilities::{
    ApprovalCapabilities, Capabilities, CapsCapabilities, CheckpointCapabilities, Enforcement,
    IdentityCapabilities, LimitsCapabilities, LimitsSource, PlanningCapabilities, RefStrength,
    RuntimePolicyCapabilities, SessionCapabilities, StreamingCapabilities, SubagentCapabilities,
    TerminalQuality, ThreadCapabilities, ToolCapabilities, TurnCapabilities,
};
use crate::engine::harness::{Provider, Trust};
use crate::engine::modes::{MistyMode, NativeMode};

const ABILITIES: Capabilities = Capabilities {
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

pub struct Codex;

impl Provider for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }
    fn name(&self) -> &'static str {
        "Codex"
    }
    fn binary(&self) -> &'static str {
        "codex"
    }
    fn args(&self) -> &'static [&'static str] {
        &["app-server"]
    }
    fn capabilities(&self) -> Capabilities {
        ABILITIES
    }
    fn compacts(&self) -> bool {
        true
    }
    fn usual_context(&self) -> u64 {
        256_000
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust::EVERY
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        let (approval, sandbox) = match mode {
            MistyMode::Supervised => ("untrusted", "read-only"),
            MistyMode::AcceptEdits | MistyMode::Plan => ("untrusted", "workspace-write"),
            MistyMode::Auto => ("on-request", "workspace-write"),
            MistyMode::FullAccess => ("never", "workspace-write"),
        };
        Some(NativeMode::Codex {
            approval_policy: approval.to_owned(),
            sandbox: sandbox.to_owned(),
            plan: mode == MistyMode::Plan,
        })
    }
}
