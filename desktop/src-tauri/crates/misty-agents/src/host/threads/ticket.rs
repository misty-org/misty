//! A ticket: one piece of work an agent does in a thread.

use std::path::PathBuf;

use misty_core::protocol::agent_runs::AgentRun;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::bot_agents::StartedFor;
use super::bot_questions::BotQuestion;
use super::elsewhere::Meanwhile;
use super::jobs::BotJob;
use super::shared_turn::{self, Shared, SharedStart};
use crate::engine::harness::NativeSession;
use crate::engine::hosted::HostedSpec;
use crate::engine::items::Attachment;
use crate::engine::turn_runner::Caps;
use crate::host::bots::bot_card::VerifiedBotCard;
use crate::host::runs::wakes::WakeSources;
use crate::permits::StartedBy;
use crate::tools::TaintState;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    #[default]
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

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde asks for it")]
fn is_zero(number: &usize) -> bool {
    *number == 0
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
    /// How many messages agents passed on to each other since their person last wrote one.
    #[serde(skip_serializing_if = "is_zero")]
    pub hops: usize,
    /// The message of an agent on another computer that waits for this answer.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answers: String,
}

/// What is kept about starting the agent's program. No key is ever in it: the rest is filled in when the
/// ticket's turn comes (`Prepared`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Setup {
    /// What the permission wall and the agent's tools go by.
    pub run: AgentRun,
    /// What the window asked for, which the start is made from.
    pub request: Value,
    /// Where the program keeps its settings and sign-in, when that isn't its usual place.
    pub env: Vec<(String, String)>,
    pub after_limit: Option<AfterLimit>,
    pub caps: Caps,
    /// Misty's own limits for an agent that another agent started.
    pub locked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<FromElsewhere>,
    /// It is a turn in a shared workspace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared: Option<Shared>,
    /// It is a question to a Bot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<BotQuestion>,
    /// It is something a Bot does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<BotJob>,
    /// A Bot started its agent, or another computer did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_for: Option<StartedFor>,
}

/// The owner sent the message from another of their devices. Whether that device still may is looked at again when the
/// ticket's turn comes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct FromElsewhere {
    pub device: String,
    /// The mode that was asked for. This computer may allow less.
    pub mode: String,
    /// The chat was carried on somewhere else meanwhile, so the agent begins a new session of its own.
    pub fresh: bool,
}

/// Goes on by itself once a usage limit resets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct AfterLimit {
    pub longest_wait_ms: i64,
    pub text: String,
}

/// Files a program is started with. They go when it is closed, or when it never started.
#[derive(Default)]
pub(crate) struct Staged(pub Vec<PathBuf>);

impl Staged {
    pub(crate) fn add(&mut self, mut more: Self) {
        self.0.append(&mut more.0);
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        crate::starts::reader::cleanup_staged_files(&self.0);
    }
}

/// What a ticket whose turn has come is started with. It can hold keys, so it is never saved.
pub(crate) struct Prepared {
    pub spec: HostedSpec,
    /// A program that is still open is used again only when it was started with the same.
    pub fingerprint: String,
    /// What the agent reads, with where the person is and the files they added.
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub skills: Vec<(String, String)>,
    pub run: AgentRun,
    /// What its first words hold of the person's own and of others, for the rules on what may leave the run.
    pub read: TaintState,
    /// Read only by a new session of the agent: its memory of the project.
    pub first: String,
    /// What was said on another device before this one had the thread.
    pub history: String,
    /// Forget the agent's own session and begin a new one.
    pub fresh: bool,
    /// Go on from a certain session, such as a copy or one that was set back.
    pub resume: Option<NativeSession>,
    pub rollback_before_turn: Option<String>,
    pub after_limit: Option<AfterLimit>,
    pub staged: Staged,
    /// What the agents of this chat did since its last message, told with this one.
    pub meanwhile: Vec<Meanwhile>,
    /// What a turn in a shared workspace needs to know at its end.
    pub shared: Option<SharedStart>,
    /// The card of the Bot that works on it, as its owner signed it.
    pub card: Option<Box<VerifiedBotCard>>,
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

impl Setup {
    /// Remembers how the program was started, for what goes on by itself later. Keys stay out.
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
        self.run = prepared.run.clone();
        self.after_limit.clone_from(&prepared.after_limit);
        self.caps = prepared.spec.caps;
        if let Some(shared) = &mut self.shared {
            shared.start.clone_from(&prepared.shared);
        }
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
    /// `person`, `ticket`, `result`, `wake`, `limit_reset`, `workflow`, `message`, `shared` or `question`.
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
    /// What made its run begin, as the run's permit says it.
    pub(crate) fn begun_by(&self) -> StartedBy {
        if self.work.by_itself {
            StartedBy::Itself
        } else if self.started_by == "workflow" {
            StartedBy::Automation
        } else if self.written_by.agent.is_some() {
            StartedBy::Agent
        } else {
            StartedBy::Person
        }
    }

    /// The name of the agent's open program. All of the thread's tickets for one agent share it, but each turn in a
    /// shared workspace has one of its own, and a Bot's is known by its conversation.
    pub(crate) fn session_key(&self) -> String {
        if self.is_apart() {
            return shared_turn::session_of(&self.id);
        }
        if self.setup.job.is_some() {
            return self.thread.clone();
        }
        session_key(&self.account, &self.thread, &self.engine)
    }

    /// The conversation its run belongs to.
    pub(crate) fn conversation(&self) -> String {
        if self.is_apart() {
            self.session_key()
        } else {
            self.thread.clone()
        }
    }

    /// Whether its turn isn't kept in a thread of this computer: everyone in a shared workspace reads it there.
    pub(crate) fn is_apart(&self) -> bool {
        self.setup.shared.is_some()
    }

    /// Whether no window of this computer shows it.
    pub(crate) fn is_hidden(&self) -> bool {
        self.is_apart() || self.setup.question.is_some() || self.setup.job.is_some()
    }

    /// Who the agent's program works for. On a server nobody is signed in, and whoever reaches it is its owner.
    pub(crate) fn owner(&self) -> &str {
        if self.account.is_empty() {
            "owner"
        } else {
            &self.account
        }
    }

    /// Whether it is from a chat with Buddy. The app names those after no folder or workspace (`buddyWorkspaceId`).
    pub(crate) fn is_buddys(&self) -> bool {
        self.setup.run.buddy
            || self.setup.request["agent_id"]
                .as_str()
                .is_some_and(|agent| agent.starts_with("workspace-agent:page:global:"))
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

/// The person and the thread an open program of the queue works for.
pub(crate) fn of_session_key(key: &str) -> Option<(&str, &str)> {
    let mut parts = key.split('\n');
    let (_, account, thread) = (parts.next()?, parts.next()?, parts.next()?);
    is_session_key(key).then_some((account, thread))
}

/// Whether an open program is one of the queue's.
pub(crate) fn is_session_key(key: &str) -> bool {
    key.ends_with("\ntickets")
}
