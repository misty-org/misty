//! The permit a person gives their own agents on this computer: where they may go, what they may spend, how long a yes
//! counts, and what holds one agent, project or chat tighter. Everything is open at first.
//!
//! It is one file in the folder agents can't open, next to the guard's switches. Only the person's own window writes it,
//! so an agent can neither read nor change its permit. A file that can't be read asks about everything.
//!
//! It only ever holds back. What the mode, the pages' rules, the guard or the agent's own program refuse stays refused.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "keeps the person's permit in Misty's own folder"
)]

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Answer, StartedBy};
use crate::tools::{ActionSafety, ActionSpec};

const FILE: &str = "permit.json";
const SPENT: &str = "permit-spent.json";
const RECORD: &str = "permit-record.jsonl";
/// The record is cut to its newest lines once it is larger than this.
const RECORD_BYTES: u64 = 4 * 1024 * 1024;
const RECORD_KEPT: usize = 5_000;
/// How the ID of a tab the person opened themselves begins.
pub const OWN_TAB: &str = "page-";
pub const DAY: u64 = 24 * 60 * 60;

/// Somewhere an agent can go, with one switch each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    Websites,
    LocalServers,
    SignedInTabs,
    Screen,
    Terminals,
    OtherComputers,
    McpServers,
}

impl Reach {
    pub const ALL: [Self; 7] = [
        Self::Websites,
        Self::LocalServers,
        Self::SignedInTabs,
        Self::Screen,
        Self::Terminals,
        Self::OtherComputers,
        Self::McpServers,
    ];

    /// What an agent does there, after "An agent wants to".
    fn doing(self) -> &'static str {
        match self {
            Self::Websites => "open websites",
            Self::LocalServers => "open a server on this computer",
            Self::SignedInTabs => "use your signed-in tabs",
            Self::Screen => "use this computer's screen",
            Self::Terminals => "use your open terminals",
            Self::OtherComputers => "work on another of your computers",
            Self::McpServers => "use an MCP server",
        }
    }
}

/// What one part of the permit says. What it leaves out holds nothing back.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Part {
    pub reach: BTreeMap<Reach, Answer>,
    /// Changes by work the person didn't start themselves: a schedule, a mention, another agent.
    pub alone: Option<Answer>,
    /// What agents may spend by themselves in 30 days, in cents. Nothing without it.
    pub month_cents: Option<u32>,
    /// The most for one purchase.
    pub purchase_cents: Option<u32>,
}

impl Part {
    /// Whether this lets an agent do more than `before` did. Without a limit everyone may spend nothing, while an
    /// exception without one just follows what holds for everyone.
    pub fn loosens(&self, before: &Self, for_everyone: bool) -> bool {
        let says = |part: &Self, reach| part.reach.get(&reach).copied().unwrap_or(Answer::Yes);
        let unset = if for_everyone { 0 } else { u32::MAX };
        let month = |part: &Self| part.month_cents.unwrap_or(unset);
        let purchase = |part: &Self| part.purchase_cents.unwrap_or(u32::MAX);
        Reach::ALL
            .into_iter()
            .any(|reach| says(self, reach) < says(before, reach))
            || stricter(self.alone, None) < stricter(before.alone, None)
            || month(self) > month(before)
            || (purchase(self) > purchase(before) && month(self) > 0)
    }
}

/// Whom an exception is for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Whom {
    /// An agent's program, such as `codex`.
    Provider(String),
    /// A project's folder.
    Project(String),
    Chat(String),
    Bot(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Exception {
    #[serde(rename = "for")]
    pub whom: Whom,
    #[serde(default)]
    pub name: String,
    pub part: Part,
}

/// Something the person said yes to for longer than once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Yes {
    pub id: String,
    /// What was asked, in the words the person saw.
    pub label: String,
    /// Everything the question rested on. A call is covered only by the same.
    pub about: Value,
    /// Empty when it counts in every chat.
    #[serde(default)]
    pub chat: String,
    pub since: u64,
    /// None until the person takes it back.
    #[serde(default)]
    pub until: Option<u64>,
}

/// A folder whose agents the person started outside Misty and lets in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct OutsideFolder {
    pub folder: String,
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct PersonPermit {
    /// For every agent.
    pub everyone: Part,
    /// Each can only hold its agent, project or chat tighter.
    pub exceptions: Vec<Exception>,
    /// The currency the limits are in.
    pub currency: String,
    pub yeses: Vec<Yes>,
    pub outside: Vec<OutsideFolder>,
}

impl Default for PersonPermit {
    fn default() -> Self {
        Self {
            everyone: Part::default(),
            exceptions: Vec::new(),
            currency: "USD".to_owned(),
            yeses: Vec::new(),
            outside: Vec::new(),
        }
    }
}

/// An agent, for the exceptions.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    pub provider: String,
    pub folders: Vec<String>,
    pub chat: String,
    pub bot: String,
}

/// The agent that acts, and then each agent above it that had it started. What holds one of them holds it too, so a
/// helper never may do more than the agent it works for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub who: Vec<Who>,
    /// What set off the work of the whole line.
    pub started_by: StartedBy,
}

impl Line {
    fn chat(&self) -> &str {
        self.who.first().map_or("", |who| &who.chat)
    }

    /// The person didn't start any of it.
    fn is_alone(&self) -> bool {
        matches!(
            self.started_by,
            StartedBy::Agent | StartedBy::Automation | StartedBy::Mention
        )
    }
}

impl Whom {
    fn is(&self, who: &Who) -> bool {
        match self {
            Self::Provider(name) => name.eq_ignore_ascii_case(&who.provider),
            Self::Project(folder) => who
                .folders
                .iter()
                .any(|one| Path::new(one).starts_with(folder)),
            Self::Chat(id) => *id == who.chat,
            Self::Bot(id) => *id == who.bot,
        }
    }
}

/// The stricter of two. Nothing said is a yes.
fn stricter(one: Option<Answer>, other: Option<Answer>) -> Answer {
    one.max(other).unwrap_or(Answer::Yes)
}

/// The smaller of two limits, where one that isn't set is none.
fn smaller(one: Option<u32>, other: Option<u32>) -> Option<u32> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.min(other)),
        (one, other) => one.or(other),
    }
}

/// What the permit says about one call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Yes,
    Ask {
        /// The places it asks about, and whether also because the work began without the person.
        reach: Vec<Reach>,
        alone: bool,
        why: String,
    },
    No(String),
}

impl PersonPermit {
    fn parts<'a>(&'a self, line: &'a Line) -> impl Iterator<Item = &'a Part> + 'a {
        std::iter::once(&self.everyone).chain(
            self.exceptions
                .iter()
                .filter(|one| line.who.iter().any(|who| one.whom.is(who)))
                .map(|one| &one.part),
        )
    }

    /// Whether this agent may go there.
    pub fn reaches(&self, line: &Line, reach: Reach) -> Answer {
        self.parts(line).fold(Answer::Yes, |so_far, part| {
            stricter(Some(so_far), part.reach.get(&reach).copied())
        })
    }

    /// What one call may do, as far as this permit goes.
    pub fn says(&self, line: &Line, spec: &ActionSpec, input: &Value) -> Said {
        let mut asks = Vec::new();
        let mut whys = Vec::new();
        for reach in reaches_of(spec, input) {
            match self.reaches(line, reach) {
                Answer::Yes => {}
                Answer::Ask => {
                    asks.push(reach);
                    whys.push(format!("An agent wants to {}.", reach.doing()));
                }
                Answer::No => {
                    return Said::No(format!(
                        "The person's permit doesn't let agents {}. They can change that in Hub, Permits.",
                        reach.doing()
                    ))
                }
            }
        }
        let mut alone = false;
        if line.is_alone() && spec.effective_safety(input) != ActionSafety::Read {
            let says = self.parts(line).fold(Answer::Yes, |so_far, part| {
                stricter(Some(so_far), part.alone)
            });
            match says {
                Answer::Yes => {}
                Answer::Ask => {
                    alone = true;
                    whys.push(format!(
                        "{}, in work that began without you.",
                        spec.title
                    ));
                }
                Answer::No => {
                    return Said::No(
                        "The person's permit lets work they didn't start only look, not change anything."
                            .to_owned(),
                    )
                }
            }
        }
        if whys.is_empty() {
            Said::Yes
        } else {
            Said::Ask {
                reach: asks,
                alone,
                why: whys.join(" "),
            }
        }
    }

    /// What this agent may still spend by itself on one purchase, in cents.
    fn may_spend(&self, line: &Line, spent: u64) -> u64 {
        let (month, purchase) = self
            .parts(line)
            .fold((None, None), |(month, purchase), part| {
                (
                    smaller(month, part.month_cents),
                    smaller(purchase, part.purchase_cents),
                )
            });
        // An exception alone gives nothing: without a limit for everyone there is nothing to spend.
        if self.everyone.month_cents.is_none() {
            return 0;
        }
        let left = u64::from(month.unwrap_or(0)).saturating_sub(spent);
        purchase.map_or(left, |most| left.min(u64::from(most)))
    }

    /// The yeses that still count in this chat.
    pub fn counting<'a>(&'a self, chat: &'a str, now: u64) -> impl Iterator<Item = &'a Yes> + 'a {
        self.yeses.iter().filter(move |yes| {
            (yes.chat.is_empty() || yes.chat == chat) && yes.until.is_none_or(|until| now < until)
        })
    }

    /// Whether agents the person started in this folder outside Misty are let in.
    pub fn lets_in(&self, folder: &Path) -> bool {
        // A yes for the home folder, or one around it, is only for that folder itself, not for every project in it.
        let home = std::env::home_dir();
        self.outside.iter().any(|one| {
            let around = home
                .as_ref()
                .is_some_and(|home| home.starts_with(&one.folder));
            folder == Path::new(&one.folder) || (!around && folder.starts_with(&one.folder))
        })
    }
}

/// The other computers a call names: where a message goes, or where an agent is started.
pub fn computers_of(input: &Value) -> Vec<String> {
    const FIELDS: [&str; 5] = [
        "targetDeviceId",
        "target_device_id",
        "targetHostId",
        "target_host_id",
        "hostId",
    ];
    let tasks = input["tasks"].as_array().into_iter().flatten();
    let mut named: Vec<String> = std::iter::once(input)
        .chain(tasks)
        .flat_map(|from| FIELDS.iter().filter_map(|field| from[*field].as_str()))
        .map(|id| id.trim().to_ascii_lowercase())
        .filter(|id| !id.is_empty())
        .collect();
    named.sort();
    named.dedup();
    named
}

/// Where a call goes.
pub fn reaches_of(spec: &ActionSpec, input: &Value) -> Vec<Reach> {
    let mut reaches = Vec::new();
    let in_own_tab = input["tabId"]
        .as_str()
        .is_some_and(|tab| tab.trim().starts_with(OWN_TAB));
    if spec.domain == "browser" && (in_own_tab || input["mine"] == true) {
        reaches.push(Reach::SignedInTabs);
    }
    match (spec.domain, spec.action) {
        ("browser", "open" | "goto") => {
            let host = crate::tools::extract_host(input["url"].as_str().unwrap_or_default());
            reaches.push(if crate::tools::is_this_computer(&host) {
                Reach::LocalServers
            } else {
                Reach::Websites
            });
        }
        ("browser", "search") => reaches.push(Reach::Websites),
        ("computer", _) => reaches.push(Reach::Screen),
        ("terminals", _) => reaches.push(Reach::Terminals),
        ("mcp", "call" | "read") => reaches.push(Reach::McpServers),
        _ => {}
    }
    if !computers_of(input).is_empty() {
        reaches.push(Reach::OtherComputers);
    }
    reaches
}

/// One line of the record: what an agent did, and what let it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    pub at: u64,
    pub action: String,
    /// What it did, in words for the person.
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub target: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provider: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chat: String,
    /// `permit`, `you`, `earlier_yes`, or the rule that refused it.
    pub by: String,
    /// `done`, `failed`, `refused` or `unknown`.
    pub result: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Purchase {
    pub id: String,
    pub at: u64,
    pub cents: u64,
    pub site: String,
    #[serde(default)]
    pub chat: String,
}

/// What became of asking to spend something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spend {
    /// Written down already, so nothing else can use the same money. Given back with `refund` if nothing was bought.
    Within(String),
    Ask,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The file, its purchases and its record. One process writes at a time, and each file is replaced whole.
pub struct PermitFile(PathBuf);

impl Default for PermitFile {
    fn default() -> Self {
        Self(crate::engine::private_files::home())
    }
}

static WRITING: Mutex<()> = Mutex::new(());

/// Held while a file is read and written back, in this process and in Misty's other one.
struct Alone {
    _here: std::sync::MutexGuard<'static, ()>,
    _everywhere: std::fs::File,
}

impl PermitFile {
    pub fn at(folder: &Path) -> Self {
        Self(folder.to_owned())
    }

    fn alone(&self) -> io::Result<Alone> {
        let here = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&self.0)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.0.join("permit.lock"))?;
        file.lock()?;
        Ok(Alone {
            _here: here,
            _everywhere: file,
        })
    }

    fn get<T: serde::de::DeserializeOwned + Default>(&self, name: &str) -> io::Result<T> {
        match std::fs::read(self.0.join(name)) {
            Ok(text) => Ok(serde_json::from_slice(&text)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
            Err(error) => Err(error),
        }
    }

    fn put(&self, name: &str, value: &impl Serialize) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(&self.0)?;
        file.write_all(&serde_json::to_vec(value)?)?;
        file.persist(self.0.join(name))?;
        Ok(())
    }

    pub fn read(&self) -> io::Result<PersonPermit> {
        self.get(FILE)
    }

    /// The permit, where one that can't be read asks about everything and lets nothing be spent.
    pub fn read_or_ask(&self) -> PersonPermit {
        self.read().unwrap_or_else(|error| {
            tracing::warn!(%error, "the person's permit can't be read, so agents ask about everything");
            PersonPermit {
                everyone: Part {
                    reach: Reach::ALL.map(|reach| (reach, Answer::Ask)).into(),
                    alone: Some(Answer::Ask),
                    ..Part::default()
                },
                ..PersonPermit::default()
            }
        })
    }

    /// Changes the permit as it is now. Yeses that are over go at the same time.
    pub fn change<T>(&self, how: impl FnOnce(&mut PersonPermit) -> T) -> io::Result<T> {
        let _alone = self.alone()?;
        let mut permit = self.read()?;
        let out = how(&mut permit);
        let now = now();
        permit
            .yeses
            .retain(|yes| yes.until.is_none_or(|until| now < until));
        self.put(FILE, &permit)?;
        Ok(out)
    }

    /// What was bought in the last 30 days, the newest last.
    pub fn purchases(&self) -> io::Result<Vec<Purchase>> {
        let since = now().saturating_sub(30 * DAY);
        let mut all: Vec<Purchase> = self.get(SPENT)?;
        all.retain(|one| one.at >= since);
        Ok(all)
    }

    /// Takes the money for a purchase from what is left, if the permit allows that much without asking.
    pub fn spend(&self, line: &Line, cents: u64, currency: &str, site: &str) -> io::Result<Spend> {
        let _alone = self.alone()?;
        let permit = self.read()?;
        let mut all = self.purchases()?;
        let spent = all.iter().map(|one| one.cents).sum();
        let fits = cents > 0
            && currency.eq_ignore_ascii_case(&permit.currency)
            && cents <= permit.may_spend(line, spent);
        if !fits {
            return Ok(Spend::Ask);
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        all.push(Purchase {
            id: id.clone(),
            at: now(),
            cents,
            site: site.to_owned(),
            chat: line.chat().to_owned(),
        });
        self.put(SPENT, &all)?;
        Ok(Spend::Within(id))
    }

    /// Nothing was bought after all.
    pub fn refund(&self, id: &str) -> io::Result<()> {
        let _alone = self.alone()?;
        let mut all = self.purchases()?;
        all.retain(|one| one.id != id);
        self.put(SPENT, &all)
    }

    /// Writes down what an agent did. It never stops the work when it can't.
    pub fn record(&self, done: &Done) {
        if let Err(error) = self.try_record(done) {
            tracing::warn!(%error, "what an agent did couldn't be written down");
        }
    }

    fn try_record(&self, done: &Done) -> io::Result<()> {
        let _alone = self.alone()?;
        let path = self.0.join(RECORD);
        let mut line = serde_json::to_vec(done)?;
        line.push(b'\n');
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        file.write_all(&line)?;
        if file.metadata()?.len() > RECORD_BYTES {
            drop(file);
            let newest = self.recorded(RECORD_KEPT)?;
            let mut kept = tempfile::NamedTempFile::new_in(&self.0)?;
            for done in newest.iter().rev() {
                serde_json::to_writer(&mut kept, done)?;
                kept.write_all(b"\n")?;
            }
            kept.persist(path)?;
        }
        Ok(())
    }

    /// What agents did, the newest first.
    pub fn recorded(&self, most: usize) -> io::Result<Vec<Done>> {
        let file = match std::fs::File::open(self.0.join(RECORD)) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut all = std::collections::VecDeque::new();
        for line in io::BufReader::new(file).lines() {
            if let Ok(done) = serde_json::from_str::<Done>(&line?) {
                all.push_front(done);
                all.truncate(most);
            }
        }
        Ok(all.into())
    }
}

#[cfg(test)]
#[path = "person_tests.rs"]
mod tests;
