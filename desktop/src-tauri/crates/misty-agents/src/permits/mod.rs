//! One question: may this person, or the agent they run, do this here?
//!
//! Every run is started with a `Given`, and the server decides with it. On this computer only its mode and its Spaces
//! count so far, and nothing calls `decide` yet: `tools/permits.rs`, `tools/gate.rs` and the Bot's card do that. They move
//! here one at a time. The server has the same function in `internal/permit`, with the same names and order, and both run
//! the cases in its `cases.json`.

mod decide;
mod narrow;
pub mod person;
pub mod provider_rules;
mod rights;
#[cfg(test)]
mod tests;

pub use decide::{accept, decide, loosens};
pub use narrow::narrow;
pub use rights::RIGHTS;

pub(crate) use rights::group_of;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ordered, so the strictest is the greatest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Yes,
    Ask,
    No,
}

/// What kind of thing a right is. A screen sets seven switches, and a rule may still name one right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    See,
    Make,
    Change,
    Delete,
    Share,
    Manage,
    Run,
    /// What no switch may give away. Only a rule that names the right does.
    Named,
}

/// Who set a rule. None of them may undo another, so between layers the strictest wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// What people may do in a Space.
    Place,
    /// What that Space lets agents do.
    PlaceAgents,
    /// What a person lets their own agents do.
    Own,
    /// What a Bot may do.
    Card,
}

impl Layer {
    /// What a layer means when it says nothing. A Space and a card list what is allowed. The other two only hold back.
    fn silence(self) -> Answer {
        match self {
            Layer::PlaceAgents | Layer::Own => Answer::Yes,
            Layer::Place | Layer::Card => Answer::No,
        }
    }
}

/// What one layer says. A right counts before its group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub groups: BTreeMap<Group, Answer>,
    pub rights: BTreeMap<String, Answer>,
    /// 0 is no limit. It counts for agents only.
    pub changes_per_hour: u32,
}

impl Rules {
    fn about(&self, right: &str) -> Option<Answer> {
        let by_group = || {
            group_of(right)
                .filter(|group| *group != Group::Named)
                .and_then(|group| self.groups.get(&group))
        };
        self.rights.get(right).or_else(by_group).copied()
    }
}

/// One stored rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub layer: Layer,
    /// A key such as `channel:c1`, or empty for everywhere, which only `Own` and `Card` may use.
    pub place: String,
    /// `everyone`, `role:r1`, `person:u1`, `agents` or `bot:b1`.
    #[serde(rename = "for")]
    pub holder: String,
    pub rules: Rules,
}

/// What a list allows. An empty one allows nothing. Everything has to be said with `any`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Only {
    pub any: bool,
    pub these: Vec<String>,
}

/// Something a run can be kept to a list of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Space,
    Project,
    FolderRead,
    FolderWrite,
    McpServer,
    Host,
    Site,
    Secret,
}

/// One thing a call touches. Folders are real paths, written with `/`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Use {
    pub kind: Kind,
    pub id: String,
}

impl Only {
    fn allows(&self, kind: Kind, id: &str) -> bool {
        if self.any || self.these.iter().any(|one| one == id) {
            return true;
        }
        if !matches!(kind, Kind::FolderRead | Kind::FolderWrite)
            || id.split('/').any(|part| part == "..")
        {
            return false;
        }
        self.these.iter().any(|folder| {
            let inside = id.strip_prefix(folder.strip_suffix('/').unwrap_or(folder));
            !folder.is_empty() && inside.is_some_and(|rest| rest.starts_with('/'))
        })
    }
}

/// How much an agent does before it asks. Ordered, so the one that allows least is the smallest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Plan,
    Ask,
    Edits,
    /// A judge looks after this function said yes.
    Auto,
    Full,
}

/// What one run was started with. It may say less than the run above it. Saying more changes nothing, because every run
/// above counts too. The person, the computer and the runs above are kept beside it, with the run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    /// Ended, stopped or withdrawn.
    #[serde(default)]
    pub over: bool,
    pub mode: Mode,
    #[serde(default)]
    pub rules: Rules,
    /// A kind that isn't here allows nothing.
    #[serde(default)]
    pub reach: BTreeMap<Kind, Only>,
    /// Who else this run works for: another person whose agent wanted it, or a shared workspace. Empty when only its own
    /// person did.
    #[serde(default)]
    pub asked_by: String,
    /// The CLI that works, and its model. Both are only told.
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub started_by: StartedBy,
    /// For the run and everything it starts. 0 is no limit.
    #[serde(default)]
    pub minutes: u32,
    #[serde(default)]
    pub cents: u32,
}

impl Kind {
    pub const ALL: [Self; 8] = [
        Self::Space,
        Self::Project,
        Self::FolderRead,
        Self::FolderWrite,
        Self::McpServer,
        Self::Host,
        Self::Site,
        Self::Secret,
    ];
}

impl Given {
    /// Held back by nothing of its own but its mode.
    pub fn open(mode: Mode) -> Self {
        let any = Only {
            any: true,
            these: Vec::new(),
        };
        Self {
            over: false,
            mode,
            rules: Rules::default(),
            reach: Kind::ALL.map(|kind| (kind, any.clone())).into(),
            asked_by: String::new(),
            engine: String::new(),
            model: String::new(),
            started_by: StartedBy::default(),
            minutes: 0,
            cents: 0,
        }
    }
}

/// What made a run begin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartedBy {
    /// From a program that doesn't say yet.
    #[default]
    #[serde(rename = "")]
    Unsaid,
    /// Its person wrote.
    Person,
    /// Another agent of the same person.
    Agent,
    /// A workflow or a set time.
    Automation,
    /// It was named in a Space.
    Mention,
    /// It goes on by itself: a goal, or something it waited for.
    Itself,
}

/// Who acts. With no runs it is the person. Runs start with the one that acts and end with the first one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permit {
    pub person: String,
    /// Also for the agents a Bot started. Empty for everyone else.
    #[serde(default)]
    pub bot: String,
    #[serde(default)]
    pub runs: Vec<Given>,
}

/// What is true about the person and the last place of a call. Facts are looked up, never written as rules.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Facts {
    /// The device is one the person confirmed.
    pub confirmed: bool,
    /// In the Space, which is active, with the second factor it asks for.
    pub member: bool,
    /// Of the Space.
    pub owner: bool,
    pub roles: Vec<String>,
    /// The person's own computer, account or page.
    pub mine: bool,
    /// Only for a list of people: a direct message, private thread or team.
    pub private: bool,
    /// On that list.
    pub listed: bool,
    /// In a timeout, or blocked.
    pub only_look: bool,
    /// The place is archived, locked or closed.
    pub frozen: bool,
    /// The call is about a role or person the caller doesn't stand above.
    pub outranked: bool,
}

/// A place the run and the runs around it have read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Source {
    pub place: String,
    /// Not everyone in its Space can open it.
    pub closed: bool,
    /// People other than the run's person are in it.
    pub others: bool,
}

/// Puts one rule in place of the one with the same layer, place and holder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesChange {
    pub rule: Rule,
    /// Where the rule is, as in `Call`. Empty for a rule that counts everywhere.
    #[serde(default)]
    pub chain: Vec<String>,
}

/// An answer to a question. `by` is whose key signed it, as checked before it gets here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GivenYes {
    pub hash: String,
    pub by: String,
}

/// One thing someone wants to do.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Call {
    pub right: String,
    /// Where, widest first: Space, category, channel, thread. Or `computer:c1` alone.
    pub chain: Vec<String>,
    /// Every folder, project, server, host, site and secret the call touches. The Space is added from `chain`.
    pub uses: Vec<Use>,
    /// The rights the call hands to a role or a person.
    pub gives: Vec<String>,
    /// A new rule about agents that the call would write.
    pub change: Option<RulesChange>,
    /// Anyone but the run's person sees what comes of it.
    pub tells: bool,
    pub read: Vec<Source>,
    /// Made in the last hour.
    pub changes: u32,
    /// Names this exact call, its words included. A yes counts only for the same one.
    pub hash: String,
    pub yes: Option<GivenYes>,
}

/// What a verdict other than yes came from, so a screen can say it: this Space, your own rules, the Bot's card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// No such right, or no place.
    Unknown,
    /// Nobody could look up the facts, so it can't be checked now.
    Offline,
    /// Not confirmed.
    Device,
    /// Only the person can do this, never their agent.
    Person,
    Run,
    Reach,
    Mode,
    Read,
    Limit,
    #[serde(untagged)]
    Layer(Layer),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verdict {
    pub answer: Answer,
    /// None for a yes.
    pub by: Option<Cause>,
    /// The person can't even see the place, so it isn't given away.
    #[serde(default)]
    pub not_found: bool,
    /// The run itself has ended.
    #[serde(default)]
    pub over: bool,
}
