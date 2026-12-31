//! A ticket: one piece of work an agent does in a thread.

use std::path::PathBuf;

use misty_core::protocol::agent_runs::AgentRun;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::harness::NativeSession;
use crate::engine::hosted::HostedSpec;
use crate::engine::items::Attachment;
use crate::engine::turn_runner::Caps;
use crate::host::runs::wakes::WakeSources;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Waiting,
    /// A worker has it and asks the permission wall.
    Checking,
    /// The message is on its way to the agent. After a crash nobody knows yet whether it arrived.
    Sending,
    Running,
    NeedsYou,
    Done,
    Failed,
    Stopped,
    /// This computer stopped in the middle, and the agent's own session doesn't say how it ended.
    Unknown,
}

impl State {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Checking => "checking",
            Self::Sending => "sending",
            Self::Running => "running",
            Self::NeedsYou => "needs_you",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
            Self::Unknown => "unknown",
        }
    }

    pub(crate) fn named(name: &str) -> Self {
        match name {
            "waiting" => Self::Waiting,
            "checking" => Self::Checking,
            "sending" => Self::Sending,
            "running" => Self::Running,
            "needs_you" => Self::NeedsYou,
            "done" => Self::Done,
            "failed" => Self::Failed,
            "stopped" => Self::Stopped,
            _ => Self::Unknown,
        }
    }

    pub(crate) fn is_over(self) -> bool {
        matches!(
            self,
            Self::Done | Self::Failed | Self::Stopped | Self::Unknown
        )
    }

    /// What the thread's saved turn says while the ticket is in this state.
    pub(crate) fn of_turn(self) -> &'static str {
        match self {
            Self::Waiting | Self::Checking | Self::Sending | Self::Running => "running",
            Self::NeedsYou => "needs_you",
            Self::Done => "completed",
            Self::Stopped => "canceled",
            Self::Failed | Self::Unknown => "failed",
        }
    }

    /// What the server's record of the run says at its end.
    pub(crate) fn of_run(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Stopped => "stopped",
            _ => "failed",
        }
    }
}

/// Who wrote the message. The human is always the one signed in here, and the host itself fills in the agent: neither a
/// window nor an agent can say who it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct WrittenBy {
    pub human: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<WritingAgent>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct WritingAgent {
    /// The program, such as `claude`.
    pub engine: String,
    pub name: String,
    pub thread: String,
    pub ticket: String,
}

/// What the agent is asked to do.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Work {
    /// What the thread shows.
    pub shown: String,
    /// What the agent reads.
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    /// The files the thread shows with the message, as the window sent them.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub files: Value,
    /// Nobody pressed send for this one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_itself: bool,
    /// Where the news it brings came from, for the rules on what may leave a Space.
    pub sources: WakeSources,
    /// The run it goes on from.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub continues: String,
    /// The family of runs Misty itself started it for, such as a goal.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub own_family: String,
}

/// What is kept about starting the agent's program. No key is ever in it: an open app fills in the rest when the ticket's
/// turn comes (`Prepared`), and without one the program starts with the person's own settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Setup {
    /// What the permission wall and the agent's tools go by.
    pub run: AgentRun,
    /// What the window asked for, which the app makes the start from.
    pub request: Value,
    /// Where the program keeps its settings and sign-in, when that isn't its usual place.
    pub env: Vec<(String, String)>,
    /// The program needs a key that only the app has.
    pub needs_app: bool,
    pub after_limit: Option<AfterLimit>,
    pub caps: Caps,
    /// Misty's own limits for an agent that another agent started.
    pub locked: bool,
}

/// Goes on by itself once a usage limit resets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct AfterLimit {
    pub longest_wait_ms: i64,
    pub text: String,
}

/// What an open app makes for a ticket whose turn has come. It can hold keys, so it is never saved.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Prepared {
    pub spec: HostedSpec,
    /// A program that is still open is used again only when it was started with the same.
    #[serde(default)]
    pub fingerprint: String,
    /// What the agent reads, with where the person is and the files they added.
    pub text: String,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub skills: Vec<(String, String)>,
    #[serde(default)]
    pub grants: Vec<(PathBuf, bool)>,
    pub run: AgentRun,
    /// Read only by a new session of the agent: its memory of the project.
    #[serde(default)]
    pub first: String,
    /// What was said on another device before this one had the thread.
    #[serde(default)]
    pub history: String,
    /// Forget the agent's own session and begin a new one.
    #[serde(default)]
    pub fresh: bool,
    /// Go on from a certain session, such as a copy or one that was set back.
    #[serde(default)]
    pub resume: Option<NativeSession>,
    #[serde(default)]
    pub rollback_before_turn: Option<String>,
    #[serde(default)]
    pub after_limit: Option<AfterLimit>,
}

impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prepared")
            .field("engine", &self.spec.engine)
            .field("folder", &self.spec.folder)
            .finish_non_exhaustive()
    }
}

/// Variables that only say where a program keeps its things.
fn is_place(name: &str) -> bool {
    name.ends_with("_HOME") || name.ends_with("_CONFIG_DIR")
}

/// Variables that name a key, by the words programs use for them.
fn is_key(name: &str) -> bool {
    ["KEY", "TOKEN", "SECRET", "PASSWORD"]
        .iter()
        .any(|word| name.contains(word))
}

impl Setup {
    /// Remembers how an app started the program, for the times no app is open. Keys stay out, and are only noted.
    pub(crate) fn remember(&mut self, prepared: &Prepared, usual: &[(String, String)]) {
        let own: Vec<&(String, String)> = prepared
            .spec
            .env
            .iter()
            .filter(|pair| !usual.contains(pair))
            .collect();
        self.env = own
            .iter()
            .filter(|(name, _)| is_place(name))
            .map(|pair| (*pair).clone())
            .collect();
        self.needs_app = own.iter().any(|(name, _)| is_key(name));
        self.run = prepared.run.clone();
        self.after_limit.clone_from(&prepared.after_limit);
        self.caps = prepared.spec.caps;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Ticket {
    /// Also the ID of the run and of the turn it makes.
    pub id: String,
    pub account: String,
    pub thread: String,
    pub engine: String,
    pub folder: String,
    pub state: State,
    pub why: String,
    pub held: String,
    pub position: i64,
    pub written_by: WrittenBy,
    pub device: String,
    /// `person`, `ticket`, `result`, `wake`, `limit_reset` or `workflow`.
    pub started_by: String,
    pub parent: String,
    pub work: Work,
    #[serde(skip)]
    pub setup: Setup,
    pub not_before: i64,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
}

impl Ticket {
    /// The name of the agent's open program. All of the thread's tickets for one agent share it.
    pub(crate) fn session_key(&self) -> String {
        session_key(&self.account, &self.thread, &self.engine)
    }

    /// Everything a window needs to show it. How the agent is started stays here.
    pub(crate) fn told(&self) -> Value {
        let mut told = serde_json::to_value(self).unwrap_or_default();
        told["settings"] = self.setup.request["turn_settings"].clone();
        told
    }
}

pub(crate) fn session_key(account: &str, thread: &str, engine: &str) -> String {
    format!("{engine}\n{account}\n{thread}\ntickets")
}
