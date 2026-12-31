//! What goes around every agent, whoever made it: what is asked of one, what a provider answers about itself, and the
//! commands Misty checks before anything reaches a provider.
//!
//! This file must stay small and never name an agent. It knows that agents have commands, plans, questions and
//! helpers, and asks the provider which.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::approvals::ApprovalDecision;
use crate::engine::capabilities::Capabilities;
use crate::engine::engine::EngineKind;
use crate::engine::ids::{RequestId, ThreadId, TurnId};
use crate::engine::items::{Attachment, InputIntent, Item};
use crate::engine::modes::{InteractionMode, MistyMode, ModeSupport, NativeMode, RuntimeMode};
use crate::engine::output::OutputSink;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeSession {
    pub session_id: String,
    pub last_turn: Option<String>,
    pub last_message: Option<String>,
    #[serde(default)]
    pub fork: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub service_tier: Option<String>,
}

pub const DEFAULT_SENTINEL: &str = "Default";

fn real_choice(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case(DEFAULT_SENTINEL))
}

impl Selection {
    pub fn new(
        model: Option<String>,
        effort: Option<String>,
        service_tier: Option<String>,
    ) -> Self {
        Self {
            model: real_choice(model),
            effort: real_choice(effort),
            service_tier: real_choice(service_tier),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimePolicy {
    pub runtime: RuntimeMode,
    pub interaction: InteractionMode,
    pub sandboxed: bool,
}

impl RuntimePolicy {
    pub fn of(mode: MistyMode, sandboxed: bool) -> Self {
        Self {
            runtime: mode.runtime(),
            interaction: mode.interaction(),
            sandboxed,
        }
    }

    pub fn mode(&self) -> MistyMode {
        MistyMode::of(self.runtime, self.interaction)
    }
}

#[derive(Clone, Debug)]
pub struct OpenSession {
    pub thread: ThreadId,
    pub folder: PathBuf,
    pub extra_dirs: Vec<PathBuf>,
    pub binary: PathBuf,
    pub env: Vec<(OsString, OsString)>,
    pub resume: Option<NativeSession>,
    pub selection: Selection,
    pub policy: RuntimePolicy,
    pub mcp: Value,
    pub system: Option<String>,
    pub budget_usd: Option<f64>,
    pub args: Vec<OsString>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnInput {
    pub turn: TurnId,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub sender: String,
    pub intent: InputIntent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteerInput {
    pub turn: TurnId,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub sender: String,
    pub client_message_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "target",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RollbackTarget {
    ThreadStart,
    BeforeTurn {
        turn: TurnId,
        native_turn: Option<String>,
        native_message: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkInput {
    pub at: Option<TurnId>,
    pub native_turn: Option<String>,
    pub target_thread: ThreadId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_folder: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "plan", rename_all = "snake_case")]
pub enum PlanDecision {
    Approve,
    KeepPlanning { note: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "answer", rename_all = "snake_case")]
pub enum RequestAnswer {
    Approval(ApprovalDecision),
    Input(Value),
    Plan(PlanDecision),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub native: Option<NativeSession>,
    pub native_turns: Vec<String>,
    pub items: Vec<Item>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Applied {
    Now,
    NextTurn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdapterError {
    Unsupported(&'static str),
    ThreadInUse,
    SessionStopped,
    UnknownRequest(RequestId),
    TurnStart {
        refused_before_prompt: bool,
        message: String,
    },
    Rollback(String),
    Transport(String),
    Protocol(String),
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "This engine can't {what}."),
            Self::ThreadInUse => f.write_str("This thread already has a turn running."),
            Self::SessionStopped => f.write_str("The engine's session has stopped."),
            Self::UnknownRequest(id) => write!(f, "Nothing is waiting for an answer as {id}."),
            Self::TurnStart { message, .. } => write!(f, "The turn couldn't start: {message}"),
            Self::Rollback(message) => write!(f, "The thread couldn't be set back: {message}"),
            Self::Transport(message) => write!(f, "The engine stopped answering: {message}"),
            Self::Protocol(message) => write!(f, "The engine sent something unexpected: {message}"),
        }
    }
}

impl std::error::Error for AdapterError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SteerError {
    Unsupported,
    Declined(String),
    NotActive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InterruptError {
    Timeout,
    NotActive,
    Transport(String),
}

/// How far a provider can be trusted to act without asking, for the modes a person may pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trust {
    pub accept_edits: bool,
    pub auto: bool,
    /// Only offered in a sandbox.
    pub full_access: bool,
}

impl Trust {
    pub const EVERY: Self = Self {
        accept_edits: true,
        auto: true,
        full_access: true,
    };
}

/// What every provider answers about itself. Nothing here knows which providers there are: `providers` does.
pub trait Provider: Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn binary(&self) -> &'static str;
    /// What its program is always started with.
    fn args(&self) -> &'static [&'static str];
    fn capabilities(&self) -> Capabilities;
    /// Why it can't hold a chat in Misty, or `None` when it can. Its terminal still works.
    fn chat_problem(&self) -> Option<&'static str> {
        None
    }
    /// What it does without asking even in its strictest mode, to follow its name.
    fn does_unasked(&self) -> Option<&'static str> {
        None
    }
    /// Whether it takes `/compact`, which shortens the chat so far.
    fn compacts(&self) -> bool {
        false
    }
    /// The context it starts with, in tokens, for when no turn has said it yet.
    fn usual_context(&self) -> u64 {
        128_000
    }
    /// `listed` are the modes the running agent says it has.
    fn trust(&self, listed: &[String]) -> Trust;
    /// How it is put in one of Misty's modes, or `None` when it can't be.
    fn native_mode(&self, mode: MistyMode, listed: &[String]) -> Option<NativeMode>;
}

// Misty's own commands. They are looked for in what a person typed, before anything reaches a provider, and never in
// what an agent, a file or a web page says.

/// Who does a command in the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DoneBy {
    /// Misty, by itself.
    Misty,
    /// The agent, which is told something else than what was typed.
    Rewritten,
    /// The agent, with a command of its own that means the same.
    Agent,
    /// The person, in what the command opens.
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedCommand {
    pub name: &'static str,
    pub about: &'static str,
    /// It says nothing without words after it.
    pub needs_words: bool,
    pub done_by: DoneBy,
}

const fn listed(name: &'static str, about: &'static str, done_by: DoneBy) -> ListedCommand {
    ListedCommand {
        name,
        about,
        needs_words: false,
        done_by,
    }
}

const COMMANDS: [ListedCommand; 12] = [
    listed("goal", "Keep working until this is done", DoneBy::Misty),
    listed(
        "loop",
        "Repeat a prompt, also with no window open",
        DoneBy::Misty,
    ),
    listed(
        "pr",
        "Commit, push this branch and open a pull request",
        DoneBy::Rewritten,
    ),
    listed(
        "swarm",
        "Split big work between several agents",
        DoneBy::Screen,
    ),
    listed(
        "debate",
        "Have several agents argue a question and reach a verdict",
        DoneBy::Screen,
    ),
    listed(
        "autobuild",
        "Build, check against your list, and repeat until it all passes",
        DoneBy::Screen,
    ),
    listed(
        "role",
        "Turn this chat into a Bot or another chat’s worker",
        DoneBy::Screen,
    ),
    listed("call", "Talk with the agent out loud", DoneBy::Screen),
    listed("retry", "Ask the last thing again", DoneBy::Misty),
    listed("stop", "Stop the agent", DoneBy::Misty),
    listed(
        "compact",
        "Shorten the chat so far to free up room",
        DoneBy::Agent,
    ),
    ListedCommand {
        needs_words: true,
        ..listed("rename", "Give this chat another name", DoneBy::Misty)
    },
];

/// Misty's commands in a chat with this provider.
pub fn commands(provider: &dyn Provider) -> Vec<ListedCommand> {
    COMMANDS
        .into_iter()
        .filter(|listed| listed.done_by != DoneBy::Agent || provider.compacts())
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GoalCommand {
    Open,
    Pause,
    Resume,
    Clear,
    Set { objective: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum LoopCommand {
    Open {
        prompt: String,
    },
    Stop,
    Start {
        prompt: String,
        every_minutes: Option<u32>,
    },
}

/// What a person told the chat instead of the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "name", rename_all = "snake_case")]
pub enum Command {
    Rename {
        title: String,
    },
    Retry,
    Stop,
    Goal {
        goal: GoalCommand,
    },
    Loop {
        #[serde(rename = "loop")]
        repeat: LoopCommand,
    },
    /// The app has to show something first.
    Open {
        screen: &'static str,
    },
    /// The agent is told this instead of what was typed.
    Tell {
        text: String,
    },
}

/// The command a message is, or `None` when it is for the agent just as it is.
pub fn command(text: &str, provider: &dyn Provider) -> Option<Command> {
    let text = text.trim();
    let Some(typed) = text.strip_prefix('/') else {
        // A prompt that is already written becomes the goal when "/goal" is added after it.
        let (before, last) = text.rsplit_once(char::is_whitespace)?;
        let goal = GoalCommand::Set {
            objective: before.trim_end().to_owned(),
        };
        return last
            .eq_ignore_ascii_case("/goal")
            .then_some(Command::Goal { goal });
    };
    let (name, words) = match typed.split_once(char::is_whitespace) {
        Some((name, words)) => (name, words.trim_start()),
        None => (typed, ""),
    };
    let name = name.to_ascii_lowercase();
    // "/<agent>:goal" is the agent's own command, for when both have one with that name.
    if let Some((agent, _)) = name.split_once(':') {
        return (agent == provider.id()).then(|| Command::Tell {
            text: format!("/{}", &typed[agent.len() + 1..]),
        });
    }
    let listed = COMMANDS.iter().find(|listed| listed.name == name)?;
    match listed.name {
        "rename" => Some(Command::Rename {
            title: words.split_whitespace().collect::<Vec<_>>().join(" "),
        }),
        "goal" => Some(Command::Goal {
            goal: goal_command(words),
        }),
        "loop" => Some(Command::Loop {
            repeat: loop_command(words),
        }),
        "pr" => Some(Command::Tell {
            text: pull_request(words),
        }),
        // "/stop using tabs" is a sentence for the agent.
        _ if !words.is_empty() => None,
        "retry" => Some(Command::Retry),
        "stop" => Some(Command::Stop),
        "compact" => provider.compacts().then(|| Command::Tell {
            text: "/compact".to_owned(),
        }),
        screen => Some(Command::Open { screen }),
    }
}

fn goal_command(words: &str) -> GoalCommand {
    match words.to_ascii_lowercase().as_str() {
        "" => GoalCommand::Open,
        "pause" => GoalCommand::Pause,
        "resume" | "continue" => GoalCommand::Resume,
        "clear" | "off" | "stop" => GoalCommand::Clear,
        _ => GoalCommand::Set {
            objective: words.to_owned(),
        },
    }
}

/// The longest time between two repeats is a week, and the shortest a minute.
const MOST_MINUTES: u32 = 7 * 24 * 60;

fn loop_command(words: &str) -> LoopCommand {
    match words.to_ascii_lowercase().as_str() {
        "" => {
            return LoopCommand::Open {
                prompt: String::new(),
            }
        }
        "stop" | "off" | "clear" => return LoopCommand::Stop,
        _ => {}
    }
    match every(words) {
        None => LoopCommand::Start {
            prompt: words.to_owned(),
            every_minutes: None,
        },
        Some((_, "")) => LoopCommand::Open {
            prompt: String::new(),
        },
        Some((minutes, prompt)) => LoopCommand::Start {
            prompt: prompt.to_owned(),
            every_minutes: Some(minutes.clamp(1, MOST_MINUTES)),
        },
    }
}

/// Reads "10m check the deploy" and "every 2 hours check the deploy": how often, and the rest.
fn every(words: &str) -> Option<(u32, &str)> {
    let first = words.split_whitespace().next()?;
    let rest = if first.eq_ignore_ascii_case("every") {
        words[first.len()..].trim_start()
    } else {
        words
    };
    let digits = rest.find(|letter: char| !letter.is_ascii_digit())?;
    let count: u32 = rest
        .get(..digits)
        .filter(|digits| digits.len() <= 5)?
        .parse()
        .ok()?;
    let rest = rest[digits..].trim_start();
    let (unit, prompt) = match rest.split_once(char::is_whitespace) {
        Some((unit, prompt)) => (unit, prompt.trim()),
        None => (rest, ""),
    };
    let minutes = match unit.to_ascii_lowercase().as_str() {
        "m" | "min" | "mins" | "minute" | "minutes" => 1,
        "h" | "hr" | "hrs" | "hour" | "hours" => 60,
        "d" | "day" | "days" => 24 * 60,
        _ => return None,
    };
    Some((count * minutes, prompt))
}

/// What `/pr` asks. It never touches the main branch or overwrites what was pushed.
fn pull_request(more: &str) -> String {
    let steps = "Open a pull request for the work in this folder.\n\
        1. Look at what changed, and commit only what belongs to this work, with clear messages.\n\
        2. If this is the main branch, make a new branch first. Never push to the main branch.\n\
        3. Push the branch under its own name, and never force a push.\n\
        4. If the branch already has an open pull request, update that one.\n\
        5. Write a short title, and say what changed, why, and how it was checked.\n\
        6. Give me the link. If you can't push or sign in, stop and say what is missing.";
    if more.is_empty() {
        steps.to_owned()
    } else {
        format!("{steps}\n\n{more}")
    }
}

/// Whether a message is a command for the agent, which it only reads at the start of a turn.
pub fn is_agent_command(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with('/') && !text.starts_with("//")
}

pub trait EngineAdapter: Send + Sync {
    fn engine(&self) -> EngineKind;
    fn static_capabilities(&self) -> Capabilities;
    fn modes(&self, caps: &Capabilities, sandboxed: bool) -> ModeSupport;
    /// Whether this message can only start a turn, and never join one.
    fn needs_own_turn(&self, text: &str) -> bool {
        is_agent_command(text)
    }
    fn open_session<'a>(
        &'a self,
        input: OpenSession,
        out: OutputSink,
    ) -> BoxFuture<'a, Result<Box<dyn EngineSession>, AdapterError>>;
}

pub trait EngineSession: Send {
    fn capabilities(&self) -> &Capabilities;
    fn start_turn(&mut self, input: TurnInput) -> BoxFuture<'_, Result<(), AdapterError>>;
    fn steer(&mut self, input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>>;
    fn interrupt(&mut self, turn: TurnId) -> BoxFuture<'_, Result<(), InterruptError>>;
    fn force_stop(&mut self) -> BoxFuture<'_, ()>;
    fn answer(
        &mut self,
        request: RequestId,
        answer: RequestAnswer,
    ) -> BoxFuture<'_, Result<(), AdapterError>>;
    fn rollback(&mut self, target: RollbackTarget)
        -> BoxFuture<'_, Result<Snapshot, AdapterError>>;
    fn fork(&mut self, input: ForkInput) -> BoxFuture<'_, Result<NativeSession, AdapterError>>;
    fn read_snapshot(&mut self) -> BoxFuture<'_, Result<Snapshot, AdapterError>>;
    fn set_mode(&mut self, policy: RuntimePolicy) -> BoxFuture<'_, Result<Applied, AdapterError>>;
    fn set_selection(
        &mut self,
        selection: Selection,
    ) -> BoxFuture<'_, Result<Applied, AdapterError>>;
    fn background_pending(&self) -> u32;
    fn close(self: Box<Self>) -> BoxFuture<'static, ()>;
}

#[cfg(test)]
#[path = "harness_tests.rs"]
mod tests;
