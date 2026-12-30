//! The tools a Build chat's own agent has for these areas. The gate has already let the call through.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;

use super::{chats, machines, proof, swarms, RemoteControl};
use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::runs::wakes::WakeSources;
use crate::tools::{ChatWorkAction as Work, TaintState};

/// The chat that called a tool.
pub(crate) struct ToolCall<'a> {
    pub run: &'a HostMcpRun,
    pub conversation: &'a str,
    /// Where the chat works. Paths an agent gives have to be inside it.
    pub folder: Option<PathBuf>,
    pub args: &'a Value,
    /// What the chat has read so far. What it writes down for later, or for another chat, carries this on.
    pub sources: WakeSources,
}

impl RemoteControl {
    pub(crate) async fn chat_work(
        self: &Arc<Self>,
        run: &HostMcpRun,
        work: Work,
        args: &Value,
        taint: &TaintState,
    ) -> Result<Value, String> {
        let conversation = run.session_id.trim();
        if conversation.is_empty() {
            return Err("Only a chat can use this.".into());
        }
        let call = ToolCall {
            run,
            conversation,
            folder: run.card.allowed_projects.first().map(PathBuf::from),
            args,
            sources: WakeSources::from_taint(taint),
        };
        match work {
            Work::ProofRun | Work::ProofAdd | Work::ProofChecklist | Work::ProofRead => {
                proof::tool(self, work, &call).await
            }
            Work::WakeAt
            | Work::WakeCommand
            | Work::WakeChat
            | Work::WakeList
            | Work::WakeCancel => chats::tool(self, work, &call).await,
            Work::SwarmRead
            | Work::SwarmPlan
            | Work::SwarmNote
            | Work::SwarmMessage
            | Work::SwarmAnswer
            | Work::SwarmReport
            | Work::SwarmAsk
            | Work::SwarmStop
            | Work::SwarmIntegrate
            | Work::SwarmFinish => swarms::tool(self, work, &call).await,
            Work::MachineRun
            | Work::MachineProcesses
            | Work::MachineOutput
            | Work::MachineStop
            | Work::MachinePreview => machines::tool(self, work, &call).await,
        }
    }
}
