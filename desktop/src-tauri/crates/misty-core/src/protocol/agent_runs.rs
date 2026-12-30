//! What the app and Misty's background program tell each other about agents' runs, as JSON inside a frame, so that a
//! new field never breaks an older program.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An agent's run in a thread. Its Space and account tools, and its questions, come from the background
/// program.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentRun {
    pub run_id: String,
    pub account: String,
    /// The chat's conversation ID.
    pub session_id: String,
    pub title: String,
    pub engine: String,
    /// `ask`, `approved_ahead` or `bypass`.
    pub mode: String,
    pub folder: Option<PathBuf>,
    pub parent_run_id: String,
    /// The Spaces the run may reach. Empty is every Space the person is in.
    pub space_ids: Vec<String>,
    /// What the agent was started with, so a turn that goes on while Misty is closed is the same agent.
    pub model: String,
    pub effort: String,
    pub instructions: String,
    /// Buddy's own run, the only one that may use the screen (`computer` tools).
    pub buddy: bool,
    /// True when the chat is in read-only Plan mode.
    pub planning: bool,
    /// True when Misty's browser is attached to this chat turn.
    pub browser: bool,
    /// The open Space ID for this chat, if any.
    pub space_id: String,
    /// Where the memory its first message starts with came from, as the server says: `spaces` and `private`. Null
    /// when it starts without any.
    pub memory: Value,
}

/// One tool call, or one check of a call that the app carries out itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentCall {
    pub run_id: String,
    pub call_id: String,
    /// `teams.task_create`.
    pub action: String,
    pub arguments: Value,
    /// Text from outside that the run read in the app, such as a website, by the name the owner sees.
    pub read_outside: Vec<String>,
}

/// What a run has read so far, for the checks the app makes itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentReads {
    pub private: bool,
    pub outside: bool,
    pub sources: Vec<String>,
}

/// The answer to a call: an MCP tool result. The answer to a check: `allowed`, and why not in the result's text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentAnswer {
    pub allowed: bool,
    /// The owner was asked and said yes to this call.
    pub approved: bool,
    pub result: Value,
    pub reads: AgentReads,
}

/// A website on a Bot's signed card.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BotSite {
    pub origin: String,
    pub click_allowed: bool,
}

/// What a Bot's job needs from the app on the same computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum AppAsk {
    /// One step in the Bot's own browser. The gate has already allowed it.
    Browser {
        account: String,
        bot_id: String,
        job_id: String,
        /// `open`, `read`, `click`: an action of the `browser` tools.
        action: String,
        arguments: Value,
        sites: Vec<BotSite>,
        /// The Bot may open any website, signed out.
        open_web: bool,
        /// The job's own folder, for a PDF or a download.
        folder: PathBuf,
        /// The chat's conversation ID when an ordinary chat asks instead of a Bot. Its pages show in the strip of
        /// tabs beside the chat and stay there for its next message.
        #[serde(default)]
        chat: String,
    },
    /// The job ended, so the pages it opened close.
    BrowserDone {
        account: String,
        bot_id: String,
        job_id: String,
    },
    /// Signs a Bot's card with this device's background key, which can't add to a Bot's power.
    SignCard {
        account: String,
        /// The canonical card record, as text.
        payload: String,
        version: i64,
    },
    /// Runs a window-owned tool (`app`, `theme`, `preview`) in the open Misty window for this run.
    WindowTool {
        account: String,
        run_id: String,
        domain: String,
        action: String,
        arguments: Value,
    },
    /// Runs a desktop-app-managed tool (`agent.orchestration`, desktop-only `files.*`) in the open Misty app.
    DesktopTool {
        account: String,
        run_id: String,
        tool: String,
        arguments: Value,
        /// The owner was asked about exactly this call and said yes, so the app doesn't ask again.
        #[serde(default)]
        approved: bool,
    },
    /// Nobody waits for an earlier ask any more. The app ends it if it can, and does nothing more for it.
    Withdraw {
        /// The ID the earlier `HostEvent::AppCall` came with.
        id: String,
    },
}

/// An agent a chat started, which goes on after the chat's reply.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatAgent {
    pub id: String,
    pub title: String,
    /// `queued`, `running` or `waiting` for its owner.
    pub state: String,
}

/// The app's answer to `AppAsk::SignCard`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SignedCard {
    pub signature: String,
    pub device_id: String,
}

/// What the background program tells the app about the runs it registered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentNotice {
    /// A run waits for its owner. The question is in the server's own shape.
    Question {
        run_id: String,
        question: Value,
    },
    QuestionClosed {
        run_id: String,
        id: String,
    },
    /// An agent that a chat started began, waits or ended.
    ChatAgents {
        session_id: String,
    },
    /// A chat or Bot that went on by itself won't any more, and why, in words for the owner.
    WakeEnded {
        session_id: String,
        message: String,
    },
    /// Inter-agent communication event (spawn, message, reply, status, role_change, host_relay)
    /// persisted to `agent_comm_events` and streamed to the UI as `"misty://agent-comm-event"`.
    CommEvent {
        account: String,
        event: Value,
    },
}

/// Reads one of the shapes above from a frame.
pub fn read<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|error| error.to_string())
}

/// One of the shapes above, for a frame.
pub fn write<T: Serialize>(shape: &T) -> String {
    serde_json::to_string(shape).unwrap_or_default()
}
