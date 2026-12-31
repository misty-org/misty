//! What Muse's server says and is told: one JSON-RPC message per line.

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;

/// The one version of its messages Misty reads.
pub const SCHEMA_VERSION: u64 = 1;
pub const PROVIDER_ID: &str = "meta";
/// Lets a session have its own MCP servers. Muse says at the start whether it can.
pub const SESSION_MCP: &str = "sessionMcp";
/// JSON-RPC's code for a request nobody here answers.
pub const UNKNOWN_REQUEST: i64 = -32601;

pub fn read<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HelperResult {
    pub summary: String,
    pub text: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkflowChild {
    pub child_id: String,
    pub status: String,
    /// Only said the first time.
    pub label: Option<String>,
    pub terminal: Option<String>,
    /// Said when an attempt failed, also when `terminal` says it completed.
    pub failure_kind: Option<String>,
    pub failure_reason: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub item_id: String,
    pub kind: String,
    pub turn_id: Option<String>,
    pub revision: u64,
    pub status: String,
    pub text: Option<String>,
    pub summary: Option<Vec<String>>,
    pub tool: Option<String>,
    pub args: Value,
    pub visible_output: Option<String>,
    pub truncated: Option<bool>,
    pub failure_reason: Option<String>,
    pub reason: Option<String>,
    pub outcome: Option<String>,
    pub fallback_text: Option<String>,
    pub command_text: Option<String>,
    pub exit_code: Option<i32>,
    pub subagent_id: Option<String>,
    pub role: Option<String>,
    pub objective: Option<String>,
    pub child_session_id: Option<String>,
    pub control_status: Option<String>,
    pub result: Option<HelperResult>,
    pub entry_id: Option<String>,
    pub workflow_run_id: Option<String>,
    pub children: Option<Vec<WorkflowChild>>,
    pub final_summary: Option<String>,
}

impl Item {
    pub fn is_open(&self) -> bool {
        self.status == "inProgress"
    }

    pub fn why(&self) -> Option<&str> {
        self.failure_reason
            .as_deref()
            .or(self.reason.as_deref())
            .filter(|why| !why.trim().is_empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choice {
    pub choice_id: String,
    pub decision: String,
    pub scope: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Origin {
    pub subagent_id: String,
    pub child_session_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Approval {
    pub approval_id: String,
    pub turn_id: Option<String>,
    pub item_id: Option<String>,
    pub tool_name: Option<String>,
    pub raw_args: Value,
    pub subject: Value,
    pub current_requirement_id: Value,
    pub available_choices: Vec<Choice>,
    pub protected_write: bool,
    pub judge_escalated: bool,
    /// Said when a helper asks. `turn_id` is then the helper's own run.
    pub subagent_origin: Option<Origin>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Offered {
    pub label: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choosing {
    pub mode: String,
    pub min_selections: Option<usize>,
    pub max_selections: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Asked {
    pub id: String,
    pub header: String,
    pub question: String,
    pub options: Vec<Offered>,
    pub selection: Choosing,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UserInput {
    pub user_input_id: String,
    pub questions: Vec<Asked>,
}
