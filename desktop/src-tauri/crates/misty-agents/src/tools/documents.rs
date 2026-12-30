//! Permissions documents: what each page lets an agent do, which page and rule a tool falls under, and the one
//! decision both the computer and the server make. The server has the same table and the same order.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::tools::catalog::ResultAudience;

/// The rule name of reading a page. Every other rule is one of the page's groups of changes.
pub const READ: &str = "read";

/// Stricter to the right.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum RuleValue {
    #[default]
    Yes,
    Ask,
    No,
}

impl RuleValue {
    /// Anything that isn't one of the three words is the strictest.
    fn read(value: &Value) -> Option<Self> {
        match value {
            Value::Null => None,
            Value::String(word) => Some(match word.as_str() {
                "yes" => Self::Yes,
                "ask" => Self::Ask,
                _ => Self::No,
            }),
            _ => Some(Self::No),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    Social,
    Tasks,
    Library,
    Work,
    MyWork,
    Bots,
    Calendar,
    Memory,
    Hub,
    Settings,
}

impl Page {
    pub const ALL: [Self; 10] = [
        Self::Social,
        Self::Tasks,
        Self::Library,
        Self::Work,
        Self::MyWork,
        Self::Bots,
        Self::Calendar,
        Self::Memory,
        Self::Hub,
        Self::Settings,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Social => "social",
            Self::Tasks => "tasks",
            Self::Library => "library",
            Self::Work => "work",
            Self::MyWork => "my_work",
            Self::Bots => "bots",
            Self::Calendar => "calendar",
            Self::Memory => "memory",
            Self::Hub => "hub",
            Self::Settings => "settings",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        let name = name.trim();
        Self::ALL.into_iter().find(|page| page.as_str() == name)
    }

    /// The name people see.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Social => "Social",
            Self::Tasks => "Tasks",
            Self::Library => "Library",
            Self::Work => "Shared workspaces",
            Self::MyWork => "Build",
            Self::Bots => "Bots",
            Self::Calendar => "Calendar",
            Self::Memory => "Memory",
            Self::Hub => "Hub",
            Self::Settings => "Settings",
        }
    }

    /// Whether the page belongs to a Space. The others are the owner's alone.
    pub const fn is_space(self) -> bool {
        matches!(
            self,
            Self::Social | Self::Tasks | Self::Library | Self::Work
        )
    }

    /// The groups of changes, with what each one starts as.
    pub const fn groups(self) -> &'static [(&'static str, RuleValue)] {
        use RuleValue::{Ask, Yes};
        match self {
            Self::Social => &[("organize", Ask)],
            Self::Tasks | Self::Library => &[("create", Ask), ("edit", Ask), ("organize", Ask)],
            Self::Work => &[("run", Ask), ("edit", Ask), ("push", Ask)],
            Self::MyWork => &[
                ("start_agents", Yes),
                ("edit_files", Yes),
                ("commands", Yes),
                ("worktrees", Yes),
                ("push", Ask),
            ],
            Self::Bots => &[("ask_bots", Yes), ("schedules", Yes), ("notes", Yes)],
            Self::Calendar => &[("plan", Yes)],
            Self::Memory => &[("forget", Yes)],
            Self::Hub => &[("extensions", Ask)],
            Self::Settings => &[("appearance", Ask)],
        }
    }

    const fn share_outside(self) -> RuleValue {
        match self {
            Self::Social
            | Self::Tasks
            | Self::Library
            | Self::Work
            | Self::Calendar
            | Self::Memory => RuleValue::Ask,
            Self::MyWork | Self::Bots | Self::Hub | Self::Settings => RuleValue::Yes,
        }
    }

    const fn changes_per_hour(self) -> u32 {
        if self.is_space() {
            60
        } else {
            0
        }
    }
}

/// What one channel, team, Library page or shared workspace says for itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaceRules {
    pub read: RuleValue,
    pub change: RuleValue,
    pub share_outside: RuleValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub read: RuleValue,
    pub change: BTreeMap<String, RuleValue>,
    pub share_outside: RuleValue,
    /// 0 = no limit.
    pub changes_per_hour: u32,
    pub notes: String,
    pub places: BTreeMap<String, PlaceRules>,
}

impl Rules {
    /// What a page starts with. For a Space's page these are the Space's rules, not the owner's own.
    pub fn defaults(page: Page) -> Self {
        Self {
            read: RuleValue::Yes,
            change: page
                .groups()
                .iter()
                .map(|(group, value)| ((*group).to_owned(), *value))
                .collect(),
            share_outside: page.share_outside(),
            changes_per_hour: page.changes_per_hour(),
            notes: String::new(),
            places: BTreeMap::new(),
        }
    }

    /// What an owner's own document starts with. For a Space's page it says yes to everything, because it only exists
    /// to be stricter than the Space.
    pub fn own_defaults(page: Page) -> Self {
        let mut rules = Self::defaults(page);
        if page.is_space() {
            rules.change.values_mut().for_each(|value| {
                *value = RuleValue::Yes;
            });
            rules.share_outside = RuleValue::Yes;
            rules.changes_per_hour = 0;
        }
        rules
    }

    /// What holds when the owner's document can't be trusted: every change and everything that leaves asks.
    pub fn untrusted(page: Page) -> Self {
        let mut rules = Self::own_defaults(page);
        rules.change.values_mut().for_each(|value| {
            *value = RuleValue::Ask;
        });
        rules.share_outside = RuleValue::Ask;
        rules
    }

    /// These rules, and nothing that the others don't allow too.
    #[must_use]
    pub fn and(mut self, others: &Self) -> Self {
        self.read = self.read.max(others.read);
        self.share_outside = self.share_outside.max(others.share_outside);
        for (group, value) in &mut self.change {
            *value = (*value).max(others.change.get(group).copied().unwrap_or_default());
        }
        self.changes_per_hour = match (self.changes_per_hour, others.changes_per_hour) {
            (0, limit) | (limit, 0) => limit,
            (one, other) => one.min(other),
        };
        for (place, said) in &others.places {
            let place = self.places.entry(place.clone()).or_default();
            place.read = place.read.max(said.read);
            place.change = place.change.max(said.change);
            place.share_outside = place.share_outside.max(said.share_outside);
        }
        self
    }

    /// Reads the owner's own rules. A part that is missing starts as `own_defaults` has it.
    pub fn own_from_json(page: Page, value: &Value) -> Self {
        Self::own_defaults(page).with(value)
    }

    /// Reads a Space's rules.
    pub fn from_json(page: Page, value: &Value) -> Self {
        Self::defaults(page).with(value)
    }

    fn with(mut self, value: &Value) -> Self {
        if let Some(read) = RuleValue::read(&value["read"]) {
            self.read = read;
        }
        for (group, rule) in &mut self.change {
            if let Some(said) = RuleValue::read(&value["change"][group.as_str()]) {
                *rule = said;
            }
        }
        if let Some(share) = RuleValue::read(&value["share_outside"]) {
            self.share_outside = share;
        }
        if let Some(limit) = value["changes_per_hour"].as_u64() {
            self.changes_per_hour = u32::try_from(limit).unwrap_or(u32::MAX);
        }
        if let Some(notes) = value["notes"].as_str() {
            notes.clone_into(&mut self.notes);
        }
        for (place, said) in value["places"].as_object().into_iter().flatten() {
            self.places.insert(
                place.clone(),
                PlaceRules {
                    read: RuleValue::read(&said["read"]).unwrap_or_default(),
                    change: RuleValue::read(&said["change"]).unwrap_or_default(),
                    share_outside: RuleValue::read(&said["share_outside"]).unwrap_or_default(),
                },
            );
        }
        self
    }

    /// What the document says about a rule, with the place's own say when it has one. Whoever may not read something
    /// may not change it either. A group the page doesn't have is refused.
    pub fn value(&self, rule: &str, place: Option<&str>) -> RuleValue {
        let place = place.and_then(|place| self.places.get(place));
        let reading = self.read.max(place.map_or(RuleValue::Yes, |p| p.read));
        if rule == READ {
            return reading;
        }
        let Some(group) = self.change.get(rule) else {
            return RuleValue::No;
        };
        reading
            .max(*group)
            .max(place.map_or(RuleValue::Yes, |p| p.change))
    }

    pub fn shares(&self, place: Option<&str>) -> RuleValue {
        self.share_outside.max(
            place
                .and_then(|place| self.places.get(place))
                .map_or(RuleValue::Yes, |place| place.share_outside),
        )
    }
}

/// The exact text the owner's device signs for one of their own documents, with sorted keys.
pub fn own_document_payload(page: Page, revision: i64, rules: &Value) -> Vec<u8> {
    json!({ "page": page.as_str(), "revision": revision, "rules": sorted(rules) })
        .to_string()
        .into_bytes()
}

fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let keys: BTreeMap<_, _> = map.iter().collect();
            Value::Object(
                keys.into_iter()
                    .map(|(key, value)| (key.clone(), sorted(value)))
                    .collect::<Map<_, _>>(),
            )
        }
        Value::Array(list) => Value::Array(list.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

/// The page and rule a tool falls under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    pub page: Page,
    /// `READ`, or one of the page's groups of changes.
    pub rule: &'static str,
}

impl Need {
    pub fn reads(self) -> bool {
        self.rule == READ
    }
}

/// Which document decides about a tool. None when no document does.
pub fn need_of(domain: &str, action: &str, params: &Value) -> Option<Need> {
    crate::tools::catalog::lookup(domain, action)?
        .permission
        .evaluate(params)
}

/// The channel, team or Library page a tool names, as documents name it.
pub fn place_of(page: Page, params: &Value) -> Option<String> {
    let named = |field: &str| {
        params[field]
            .as_str()
            .map(str::trim)
            .filter(|id| !id.is_empty())
    };
    match page {
        Page::Social => named("channelId").map(|id| format!("channel:{id}")),
        Page::Tasks => named("teamId").map(|id| format!("team:{id}")),
        Page::Library => named("notebookId")
            .or_else(|| named("artifactId"))
            .map(|id| format!("page:{id}")),
        Page::Work => named("workspaceId").map(|id| format!("workspace:{id}")),
        _ => None,
    }
}

/// Whether what the tool answers is private to the owner, whatever it says. A person's direct messages and private
/// channels are private too, but only the server knows which those are.
pub fn reads_private(domain: &str, action: &str) -> bool {
    crate::tools::catalog::lookup(domain, action).is_some_and(|spec| {
        spec.safety == crate::tools::catalog::ActionSafety::Read && spec.private_rule
    })
}

/// Something a run, or another run of its family, read before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadSource {
    /// "" for the owner's own pages.
    #[serde(default)]
    pub space_id: String,
    /// What the owner is told it is, such as the Space's name.
    #[serde(default)]
    pub name: String,
    pub page: Page,
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub private: bool,
    /// Whether it may go to another Space or leave Misty.
    #[serde(default)]
    pub share_outside: RuleValue,
}

/// A Space or page whose content an action would carry somewhere else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedFrom {
    #[serde(default)]
    pub space_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub page: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Yes,
    Ask,
    No,
    /// The page's document has to be read first.
    ReadFirst,
    LimitReached,
}

impl Verdict {
    pub fn parse(word: &str) -> Self {
        match word {
            "yes" => Self::Yes,
            "ask" => Self::Ask,
            "read_first" => Self::ReadFirst,
            "limit_reached" => Self::LimitReached,
            _ => Self::No,
        }
    }

    const fn rank(self) -> u8 {
        match self {
            Self::Yes => 0,
            Self::Ask => 1,
            Self::LimitReached => 2,
            Self::No => 3,
            Self::ReadFirst => 4,
        }
    }
}

impl From<RuleValue> for Verdict {
    fn from(value: RuleValue) -> Self {
        match value {
            RuleValue::Yes => Self::Yes,
            RuleValue::Ask => Self::Ask,
            RuleValue::No => Self::No,
        }
    }
}

/// What the documents say about one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentDecision {
    pub page: Page,
    pub rule: String,
    pub space_id: String,
    pub space_name: String,
    pub verdict: Verdict,
    /// One plain sentence.
    pub reason: String,
    pub version: String,
    pub from: Vec<CarriedFrom>,
    /// Only the owner can open where this goes, such as their private page in a Space.
    pub kept: bool,
}

impl DocumentDecision {
    /// Both have a say, and the stricter one wins. What would be carried outside is told from both.
    pub fn stricter(self, other: Self) -> Self {
        let (mut kept, more) = if other.verdict.rank() > self.verdict.rank() {
            (other, self.from)
        } else {
            (self, other.from)
        };
        for source in more {
            if !kept.from.contains(&source) {
                kept.from.push(source);
            }
        }
        kept
    }
}

/// Everything one decision depends on.
#[derive(Debug, Clone)]
pub struct DocumentInput<'a> {
    pub need: Need,
    pub space_id: &'a str,
    pub space_name: &'a str,
    pub place: Option<&'a str>,
    /// The Space's rules. None for the owner's own pages.
    pub space: Option<&'a Rules>,
    pub own: &'a Rules,
    pub version: &'a str,
    /// The version this run has read. None when it hasn't read the document.
    pub read_version: Option<&'a str>,
    /// The tool speaks to people in the owner's name.
    pub always_ask: bool,
    pub audience: ResultAudience,
    /// The server says that only the owner can open where this goes.
    pub kept: bool,
    pub sources: &'a [ReadSource],
    pub changes_this_hour: u32,
}

/// What an action would take out of the places a run read, and whether it may.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Carried {
    pub value: RuleValue,
    pub reason: String,
    pub from: Vec<CarriedFrom>,
}

/// Everything read may go back where it came from. Private things ask even there, unless it is `kept` where only the
/// owner can open it.
pub fn carries(
    sources: &[ReadSource],
    to_space: &str,
    audience: ResultAudience,
    kept: bool,
) -> Carried {
    let mut carried = Carried::default();
    if audience == ResultAudience::OwnerOnly {
        return carried;
    }
    for source in sources {
        // What came from another Space still asks before it leaves that Space.
        if kept && (source.space_id.is_empty() || source.space_id == to_space) {
            continue;
        }
        let elsewhere = source.space_id.is_empty()
            || source.space_id != to_space
            || audience == ResultAudience::External;
        let mut says = if elsewhere {
            source.share_outside
        } else {
            RuleValue::Yes
        };
        if source.private {
            says = says.max(RuleValue::Ask);
        }
        if says == RuleValue::Yes {
            continue;
        }
        let from = CarriedFrom {
            space_id: source.space_id.clone(),
            name: source.name.clone(),
            page: source.page.as_str().to_owned(),
        };
        if !carried.from.contains(&from) {
            carried.from.push(from);
        }
        if says > carried.value {
            carried.value = says;
            carried.reason = if says == RuleValue::No {
                format!(
                    "What was read in {} may not be shared outside.",
                    source.told()
                )
            } else {
                format!(
                    "This run read {}, and would share it with others.",
                    source.told()
                )
            };
        }
    }
    carried
}

/// Decides one call from the documents alone, in the order the server uses.
pub fn decide(input: &DocumentInput<'_>) -> DocumentDecision {
    let Need { page, rule } = input.need;
    let where_ = if input.space_name.is_empty() {
        format!("your {} document", page.title())
    } else {
        format!("{}\u{2019}s {} document", input.space_name, page.title())
    };
    let mut decision = DocumentDecision {
        page,
        rule: rule.to_owned(),
        space_id: input.space_id.to_owned(),
        space_name: input.space_name.to_owned(),
        verdict: Verdict::Yes,
        reason: String::new(),
        version: input.version.to_owned(),
        from: Vec::new(),
        kept: input.kept,
    };
    if input.read_version != Some(input.version) {
        decision.verdict = Verdict::ReadFirst;
        decision.reason = format!("Read {where_} first.");
        return decision;
    }

    let mut value = input.own.value(rule, input.place);
    if let Some(space) = input.space {
        value = value.max(space.value(rule, input.place));
    }
    let what = if rule == READ { "Reading this" } else { "This" };
    let mut reason = match value {
        RuleValue::Yes => String::new(),
        RuleValue::Ask => format!("{what} needs your yes in {where_}."),
        RuleValue::No => format!("{what} is off in {where_}."),
    };
    if input.always_ask && value == RuleValue::Yes {
        value = RuleValue::Ask;
        reason = "Speaking to other people always needs your yes.".to_owned();
    }

    let speaks = input.always_ask;
    if !input.need.reads() || speaks {
        let carried = carries(input.sources, input.space_id, input.audience, input.kept);
        decision.from = carried.from;
        if carried.value > value {
            value = carried.value;
            reason = carried.reason;
        }
    }

    decision.verdict = value.into();
    let limit = match (
        input.space.map_or(0, |space| space.changes_per_hour),
        input.own.changes_per_hour,
    ) {
        (0, own) => own,
        (space, 0) => space,
        (space, own) => space.min(own),
    };
    if value != RuleValue::No
        && (!input.need.reads() || speaks)
        && limit > 0
        && input.changes_this_hour >= limit
    {
        decision.verdict = Verdict::LimitReached;
        reason = format!("Agents have used up the {limit} changes an hour that {where_} allows.");
    }
    decision.reason = reason;
    decision
}

impl ReadSource {
    /// What the owner is told it is.
    pub fn told(&self) -> String {
        if self.name.is_empty() {
            format!("your {}", self.page.title())
        } else {
            format!("{} in {}", self.page.title(), self.name)
        }
    }
}

#[cfg(test)]
#[path = "documents_tests.rs"]
mod tests;
