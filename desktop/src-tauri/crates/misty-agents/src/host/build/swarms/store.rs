//! What a swarm keeps on this computer. Everything that has to outlive a restart is here, and a turn is written down
//! before it is given, so that a crash in between never gives it twice or loses it.

use std::collections::BTreeMap;

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::{lock, now, RemoteControl};
use crate::host::runs::wakes::WakeSources;

const TABLES: &str = "
CREATE TABLE IF NOT EXISTS build_swarms (
    account TEXT NOT NULL, id TEXT NOT NULL, coordinator TEXT NOT NULL, state TEXT NOT NULL, body TEXT NOT NULL,
    PRIMARY KEY (account, id));
CREATE TABLE IF NOT EXISTS build_swarm_parts (
    account TEXT NOT NULL, swarm TEXT NOT NULL, id TEXT NOT NULL, conversation TEXT NOT NULL, body TEXT NOT NULL,
    PRIMARY KEY (account, swarm, id));
CREATE TABLE IF NOT EXISTS build_swarm_turns (
    account TEXT NOT NULL, id TEXT NOT NULL, swarm TEXT NOT NULL, part TEXT NOT NULL, conversation TEXT NOT NULL,
    family TEXT NOT NULL, state TEXT NOT NULL, body TEXT NOT NULL, PRIMARY KEY (account, id));
CREATE INDEX IF NOT EXISTS build_swarm_turns_open ON build_swarm_turns (account, swarm, state);
CREATE TABLE IF NOT EXISTS build_swarm_mail (
    id INTEGER PRIMARY KEY AUTOINCREMENT, account TEXT NOT NULL, swarm TEXT NOT NULL, part TEXT NOT NULL,
    turn TEXT NOT NULL DEFAULT '', request TEXT NOT NULL, body TEXT NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS build_swarm_mail_once ON build_swarm_mail (account, swarm, request);
CREATE INDEX IF NOT EXISTS build_swarm_mail_open ON build_swarm_mail (account, swarm, part, turn);
CREATE TABLE IF NOT EXISTS build_swarm_questions (
    account TEXT NOT NULL, id TEXT NOT NULL, swarm TEXT NOT NULL, state TEXT NOT NULL, body TEXT NOT NULL,
    PRIMARY KEY (account, id));
CREATE TABLE IF NOT EXISTS build_swarm_notes (
    account TEXT NOT NULL, swarm TEXT NOT NULL, name TEXT NOT NULL, body TEXT NOT NULL,
    PRIMARY KEY (account, swarm, name));
CREATE TABLE IF NOT EXISTS build_swarm_rounds (
    account TEXT NOT NULL, swarm TEXT NOT NULL, pair TEXT NOT NULL, rounds INTEGER NOT NULL,
    PRIMARY KEY (account, swarm, pair));
CREATE TABLE IF NOT EXISTS build_swarm_helpers (
    account TEXT NOT NULL, swarm TEXT NOT NULL, part TEXT NOT NULL, conversation TEXT NOT NULL,
    tokens INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (account, swarm, conversation));
CREATE TABLE IF NOT EXISTS build_swarm_templates (
    account TEXT NOT NULL, id TEXT NOT NULL, body TEXT NOT NULL, PRIMARY KEY (account, id));";

/// The name the coordinator has wherever a part is named.
pub(super) const COORDINATOR: &str = "coordinator";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SwarmState {
    #[default]
    Running,
    /// Nothing new starts. Why is in `why`.
    Paused,
    Stopped,
    Finished,
    /// Its chats are ordinary chats again.
    Apart,
}

impl SwarmState {
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Stopped => "stopped",
            Self::Finished => "finished",
            Self::Apart => "apart",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Place {
    #[default]
    Worktree,
    Machine,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct CheckResult {
    pub argv: Vec<String>,
    /// `passed`, `failed` or `not_run`.
    pub state: String,
    pub output: String,
    pub at: i64,
}

/// What the owner chooses, for one swarm and in a template.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Setup {
    pub max_running: usize,
    pub token_limit: Option<u64>,
    /// Empty when the coordinator picks one for each part.
    pub engine: String,
    pub model: String,
    pub effort: String,
    pub place: Place,
    pub machine_size: String,
    /// The owner's standing instructions. Every chat of the swarm has them.
    pub instructions: String,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            max_running: super::USUAL_RUNNING,
            token_limit: None,
            engine: String::new(),
            model: String::new(),
            effort: String::new(),
            place: Place::default(),
            machine_size: String::new(),
            instructions: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Swarm {
    pub id: String,
    pub title: String,
    pub goal: String,
    pub state: SwarmState,
    pub why: String,
    /// It paused because of its token limit, so raising that lets it go on.
    pub at_limit: bool,
    pub state_before: Option<SwarmState>,
    pub coordinator: String,
    pub setup: Setup,
    /// The repository, what the owner's branch was at when the swarm began, and the swarm's own branch.
    pub folder: String,
    pub base: String,
    pub base_branch: String,
    pub branch: String,
    pub checkout: String,
    pub coordinator_tokens: u64,
    /// What the coordinator's chat had used before it had a swarm.
    pub coordinator_before: u64,
    pub coordinator_step: u32,
    pub coordinator_failures: u32,
    /// Its owner stopped it. It goes on when they write to it.
    pub coordinator_rests: bool,
    pub told_idle: bool,
    /// Agents whose usage limit was reached, and until when.
    pub holds: BTreeMap<String, i64>,
    pub checked: String,
    pub checks: Vec<CheckResult>,
    pub summary: String,
    pub not_checked: String,
    pub created_at: i64,
    pub ended_at: Option<i64>,
    pub pinned: bool,
    pub section: String,
    pub position: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PartState {
    /// Waits for the parts it depends on.
    #[default]
    Waiting,
    /// In line for a free place.
    Queued,
    Preparing,
    Working,
    /// Asked something and waits for the answer.
    Asking,
    /// Waits for a time, a command or agents of its own.
    Resting,
    /// Waits for a usage limit, a connection or the coordinator.
    Held,
    Done,
    Blocked,
    Failed,
    Stopped,
    /// A chat that joined and has nothing to do yet.
    Idle,
}

impl PartState {
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Queued => "queued",
            Self::Preparing => "preparing",
            Self::Working => "working",
            Self::Asking => "asking",
            Self::Resting => "resting",
            Self::Held => "held",
            Self::Done => "done",
            Self::Blocked => "blocked",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
            Self::Idle => "idle",
        }
    }

    /// Nothing happens to it until somebody decides something.
    pub(super) const fn over(self) -> bool {
        matches!(
            self,
            Self::Done | Self::Blocked | Self::Failed | Self::Stopped | Self::Idle
        )
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Report {
    /// `done` or `blocked`.
    pub outcome: String,
    pub summary: String,
    pub not_checked: String,
    pub at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Part {
    pub id: String,
    pub title: String,
    pub work: String,
    pub depends_on: Vec<String>,
    pub files: Vec<String>,
    pub engine: String,
    pub model: String,
    pub conversation: String,
    /// Empty when the chat works in the folder itself, so there is nothing to join.
    pub branch: String,
    pub checkout: String,
    pub base: String,
    pub state: PartState,
    pub why: String,
    /// Counts its turns, so each has a key of its own.
    pub step: u32,
    /// The chat exists and had a turn.
    pub started: bool,
    /// It was the owner's own chat before it joined.
    pub joined_chat: bool,
    /// How often its turn ended without a report.
    pub silent_ends: u32,
    /// How often it was noticed going in circles or standing still.
    pub stuck: u32,
    pub failures: u32,
    pub conflicts: u32,
    pub retry_at: i64,
    /// Given in a turn that hasn't ended yet.
    pub reported: Option<Report>,
    pub report: Option<Report>,
    /// The commit its last report was about, and the one that is in the swarm's branch.
    pub head: String,
    pub joined: String,
    /// Files it changed that weren't its own.
    pub strayed: Vec<String>,
    pub tokens: u64,
    pub tokens_before: u64,
    /// It was stopped together with the swarm, so it goes on together with it.
    pub with_swarm: bool,
    /// The owner wrote to it after the swarm was stopped, so it is an ordinary chat again.
    pub let_go: bool,
    /// A turn that wasn't the swarm's ended here.
    pub look_again: bool,
    pub notes_seen: i64,
    pub sources: WakeSources,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub pinned: bool,
    pub section: String,
    pub position: i64,
}

impl Part {
    /// Whether what it did is in the swarm's branch, so the parts after it can start.
    pub(super) fn is_in(&self) -> bool {
        self.state == PartState::Done && (self.branch.is_empty() || self.joined == self.head)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TurnState {
    /// Written down, and waits for a free place.
    #[default]
    ToGive,
    Given,
    /// Over, and not looked at yet.
    Ended,
    Over,
}

impl TurnState {
    const fn word(self) -> &'static str {
        match self {
            Self::ToGive => "to_give",
            Self::Given => "given",
            Self::Ended => "ended",
            Self::Over => "over",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Broke {
    /// `usage_limit`, `connection`, `owner` for what only the owner can put right, or `other`.
    pub kind: String,
    pub message: String,
    pub reset_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Turn {
    pub id: String,
    pub swarm: String,
    /// The part's ID, or `COORDINATOR`.
    pub part: String,
    pub conversation: String,
    pub family: String,
    pub state: TurnState,
    pub facts: String,
    /// Why the turn before it with the same facts didn't get to its end. Empty for a first one.
    pub cut: String,
    pub sources: WakeSources,
    /// A message to a part that was finished. Without a new report it is as finished as before.
    pub before: Option<PartState>,
    /// Why Misty itself ended it: `stuck` or `limit`.
    pub ending: String,
    pub ending_at: i64,
    /// `done`, `failed`, `stopped` or `lost`.
    pub result: String,
    pub broke: Option<Broke>,
    pub words: String,
    pub not_before: i64,
    pub created_at: i64,
    pub given_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Mail {
    #[serde(skip)]
    pub id: i64,
    /// `work`, `message`, `answer`, `question`, `report`, `news` or `conflict`.
    pub kind: String,
    /// Who wrote it, in words the reader knows.
    pub from: String,
    pub text: String,
    pub sources: WakeSources,
    pub at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Question {
    pub id: String,
    pub swarm: String,
    pub part: String,
    /// `question`, or `stuck` for one that Misty asks itself.
    pub kind: String,
    pub text: String,
    pub options: Vec<String>,
    /// `coordinator`, `owner`, `answered` or `closed`.
    pub state: String,
    pub answer: String,
    pub answered_by: String,
    pub created_at: i64,
    /// Since when it is the owner's to decide.
    pub owner_since: Option<i64>,
    pub reminded_at: Option<i64>,
    pub answered_at: Option<i64>,
    pub sources: WakeSources,
}

impl Question {
    pub(super) fn is_open(&self) -> bool {
        self.state == "coordinator" || self.state == "owner"
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Note {
    pub name: String,
    /// `note` or `rule`.
    pub kind: String,
    pub text: String,
    /// `owner` or `coordinator`. The coordinator never changes what the owner wrote.
    pub by: String,
    pub sources: WakeSources,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct TemplatePart {
    pub id: String,
    pub title: String,
    pub work: String,
    pub depends_on: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Template {
    pub id: String,
    pub name: String,
    pub setup: Setup,
    pub rules: Vec<String>,
    pub parts: Vec<TemplatePart>,
    pub updated_at: i64,
    /// Taken away. The last one stays for as long as it can be brought back.
    pub removed: bool,
}

fn said(error: rusqlite::Error) -> String {
    error.to_string()
}

fn write_body<T: Serialize>(body: &T) -> Result<String, String> {
    serde_json::to_string(body).map_err(|error| error.to_string())
}

fn bodies<T: DeserializeOwned>(
    db: &Connection,
    sql: &str,
    with: impl rusqlite::Params,
) -> Result<Vec<T>, String> {
    let mut read = db.prepare(sql).map_err(said)?;
    let rows = read
        .query_map(with, |row| row.get::<_, String>(0))
        .map_err(said)?;
    let mut all = Vec::new();
    for row in rows {
        all.push(serde_json::from_str(&row.map_err(said)?).map_err(|error| error.to_string())?);
    }
    Ok(all)
}

pub(super) fn open(control: &RemoteControl) -> Result<Connection, String> {
    control.build.open(TABLES)
}

/// Reads and changes in one step, so a tool, a window and the loop never write over each other. Nothing in `work` may
/// call another part of Misty that writes to the store.
pub(super) fn change<T>(
    control: &RemoteControl,
    work: impl FnOnce(&Connection) -> Result<T, String>,
) -> Result<T, String> {
    let _one_at_a_time = lock(&control.build.swarms.changing);
    let mut db = open(control)?;
    let step = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(said)?;
    let done = work(&step)?;
    step.commit().map_err(said)?;
    Ok(done)
}

pub(super) fn swarm(db: &Connection, account: &str, id: &str) -> Result<Swarm, String> {
    bodies(
        db,
        "SELECT body FROM build_swarms WHERE account = ?1 AND id = ?2",
        params![account, id],
    )?
    .pop()
    .ok_or_else(|| "That swarm isn't there any more.".to_owned())
}

pub(super) fn swarms(db: &Connection, account: &str) -> Result<Vec<Swarm>, String> {
    let mut all: Vec<Swarm> = bodies(
        db,
        "SELECT body FROM build_swarms WHERE account = ?1 AND state <> 'apart'",
        params![account],
    )?;
    all.sort_by_key(|swarm| (!swarm.pinned, swarm.position, -swarm.created_at));
    Ok(all)
}

pub(super) fn save_swarm(db: &Connection, account: &str, swarm: &Swarm) -> Result<(), String> {
    db.execute(
        "INSERT INTO build_swarms (account, id, coordinator, state, body) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (account, id) DO UPDATE SET state = excluded.state, body = excluded.body",
        params![account, swarm.id, swarm.coordinator, swarm.state.word(), write_body(swarm)?],
    )
    .map_err(said)?;
    Ok(())
}

/// Where a chat belongs: its swarm, and its part or `COORDINATOR`. For every account, because a chat's ID is its own.
pub(super) fn members(db: &Connection) -> Result<Vec<(String, String, String)>, String> {
    let mut read = db
        .prepare(
            "SELECT coordinator, id, 'coordinator' FROM build_swarms WHERE state <> 'apart'
             UNION ALL
             SELECT p.conversation, p.swarm, p.id FROM build_swarm_parts p
             JOIN build_swarms s ON s.account = p.account AND s.id = p.swarm
             WHERE s.state <> 'apart' AND p.conversation <> ''",
        )
        .map_err(said)?;
    let rows = read
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

pub(super) fn parts(db: &Connection, account: &str, swarm: &str) -> Result<Vec<Part>, String> {
    let mut all: Vec<Part> = bodies(
        db,
        "SELECT body FROM build_swarm_parts WHERE account = ?1 AND swarm = ?2",
        params![account, swarm],
    )?;
    all.sort_by_key(|part| part.position);
    Ok(all)
}

pub(super) fn part(db: &Connection, account: &str, swarm: &str, id: &str) -> Result<Part, String> {
    bodies(
        db,
        "SELECT body FROM build_swarm_parts WHERE account = ?1 AND swarm = ?2 AND id = ?3",
        params![account, swarm, id],
    )?
    .pop()
    .ok_or_else(|| format!("This swarm has no part \"{id}\"."))
}

pub(super) fn save_part(
    db: &Connection,
    account: &str,
    swarm: &str,
    part: &Part,
) -> Result<(), String> {
    db.execute(
        "INSERT OR REPLACE INTO build_swarm_parts (account, swarm, id, conversation, body)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            account,
            swarm,
            part.id,
            part.conversation,
            write_body(part)?
        ],
    )
    .map_err(said)?;
    Ok(())
}

pub(super) fn drop_part(
    db: &Connection,
    account: &str,
    swarm: &str,
    id: &str,
) -> Result<(), String> {
    db.execute(
        "DELETE FROM build_swarm_parts WHERE account = ?1 AND swarm = ?2 AND id = ?3",
        params![account, swarm, id],
    )
    .map_err(said)?;
    // What was written to it is no longer for anybody.
    db.execute(
        "DELETE FROM build_swarm_mail WHERE account = ?1 AND swarm = ?2 AND part = ?3",
        params![account, swarm, id],
    )
    .map_err(said)?;
    Ok(())
}

pub(super) fn save_turn(db: &Connection, account: &str, turn: &Turn) -> Result<(), String> {
    db.execute(
        "INSERT OR REPLACE INTO build_swarm_turns (account, id, swarm, part, conversation, family, state, body)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            account,
            turn.id,
            turn.swarm,
            turn.part,
            turn.conversation,
            turn.family,
            turn.state.word(),
            write_body(turn)?
        ],
    )
    .map_err(said)?;
    Ok(())
}

/// The turns that aren't over, oldest first.
pub(super) fn open_turns(db: &Connection, account: &str, swarm: &str) -> Result<Vec<Turn>, String> {
    let mut all: Vec<Turn> = bodies(
        db,
        "SELECT body FROM build_swarm_turns WHERE account = ?1 AND swarm = ?2 AND state <> 'over'",
        params![account, swarm],
    )?;
    all.sort_by_key(|turn| turn.created_at);
    Ok(all)
}

pub(super) fn turn(db: &Connection, account: &str, id: &str) -> Result<Option<Turn>, String> {
    Ok(bodies(
        db,
        "SELECT body FROM build_swarm_turns WHERE account = ?1 AND id = ?2",
        params![account, id],
    )?
    .pop())
}

pub(super) fn turn_of_family(
    db: &Connection,
    account: &str,
    family: &str,
) -> Result<Option<Turn>, String> {
    if family.is_empty() {
        return Ok(None);
    }
    Ok(bodies(
        db,
        "SELECT body FROM build_swarm_turns WHERE account = ?1 AND family = ?2 AND state IN ('to_give', 'given')",
        params![account, family],
    )?
    .pop())
}

/// Turns are only kept while something could still ask for them.
pub(super) fn forget_old_turns(db: &Connection, account: &str, swarm: &str) -> Result<(), String> {
    db.execute(
        "DELETE FROM build_swarm_turns WHERE account = ?1 AND swarm = ?2 AND state = 'over'
           AND json_extract(body, '$.created_at') < ?3",
        params![account, swarm, now() - 30 * 24 * 60 * 60],
    )
    .map_err(said)?;
    Ok(())
}

/// Writes to a part or the coordinator. The same `request` is only kept once. Answers whether it was the first.
pub(super) fn send(
    db: &Connection,
    account: &str,
    swarm: &str,
    part: &str,
    request: &str,
    mail: &Mail,
) -> Result<bool, String> {
    let kept = db
        .execute(
            "INSERT OR IGNORE INTO build_swarm_mail (account, swarm, part, request, body)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![account, swarm, part, request, write_body(mail)?],
        )
        .map_err(said)?;
    Ok(kept > 0)
}

pub(super) fn was_sent(
    db: &Connection,
    account: &str,
    swarm: &str,
    request: &str,
) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS (SELECT 1 FROM build_swarm_mail WHERE account = ?1 AND swarm = ?2 AND request = ?3)",
        params![account, swarm, request],
        |row| row.get(0),
    )
    .map_err(said)
}

pub(super) fn mail_for(
    db: &Connection,
    account: &str,
    swarm: &str,
    part: &str,
) -> Result<Vec<Mail>, String> {
    let mut read = db
        .prepare(
            "SELECT id, body FROM build_swarm_mail
             WHERE account = ?1 AND swarm = ?2 AND part = ?3 AND turn = '' ORDER BY id LIMIT 60",
        )
        .map_err(said)?;
    let rows = read
        .query_map(params![account, swarm, part], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(said)?;
    let mut all = Vec::new();
    for row in rows {
        let (id, body) = row.map_err(said)?;
        let mut mail: Mail = serde_json::from_str(&body).map_err(|error| error.to_string())?;
        mail.id = id;
        all.push(mail);
    }
    Ok(all)
}

pub(super) fn has_mail(
    db: &Connection,
    account: &str,
    swarm: &str,
) -> Result<std::collections::HashSet<String>, String> {
    let mut read = db
        .prepare("SELECT DISTINCT part FROM build_swarm_mail WHERE account = ?1 AND swarm = ?2 AND turn = ''")
        .map_err(said)?;
    let rows = read
        .query_map(params![account, swarm], |row| row.get(0))
        .map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

pub(super) fn mail_in(
    db: &Connection,
    account: &str,
    turn: &str,
    mail: &[i64],
) -> Result<(), String> {
    for id in mail {
        db.execute(
            "UPDATE build_swarm_mail SET turn = ?3 WHERE account = ?1 AND id = ?2",
            params![account, id, turn],
        )
        .map_err(said)?;
    }
    Ok(())
}

pub(super) fn drop_mail(db: &Connection, account: &str, swarm: &str) -> Result<(), String> {
    db.execute(
        "UPDATE build_swarm_mail SET turn = 'dropped' WHERE account = ?1 AND swarm = ?2 AND turn = ''",
        params![account, swarm],
    )
    .map_err(said)?;
    Ok(())
}

pub(super) fn save_question(
    db: &Connection,
    account: &str,
    question: &Question,
) -> Result<(), String> {
    db.execute(
        "INSERT OR REPLACE INTO build_swarm_questions (account, id, swarm, state, body)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            account,
            question.id,
            question.swarm,
            question.state,
            write_body(question)?
        ],
    )
    .map_err(said)?;
    Ok(())
}

pub(super) fn question(
    db: &Connection,
    account: &str,
    swarm: &str,
    id: &str,
) -> Result<Option<Question>, String> {
    Ok(bodies(
        db,
        "SELECT body FROM build_swarm_questions WHERE account = ?1 AND swarm = ?2 AND id = ?3",
        params![account, swarm, id],
    )?
    .pop())
}

pub(super) fn open_questions(
    db: &Connection,
    account: &str,
    swarm: &str,
) -> Result<Vec<Question>, String> {
    let mut all: Vec<Question> = bodies(
        db,
        "SELECT body FROM build_swarm_questions
         WHERE account = ?1 AND swarm = ?2 AND state IN ('coordinator', 'owner')",
        params![account, swarm],
    )?;
    all.sort_by_key(|question| question.created_at);
    Ok(all)
}

pub(super) fn owner_questions(db: &Connection, account: &str) -> Result<Vec<Question>, String> {
    bodies(
        db,
        "SELECT body FROM build_swarm_questions WHERE account = ?1 AND state = 'owner'",
        params![account],
    )
}

pub(super) fn notes(db: &Connection, account: &str, swarm: &str) -> Result<Vec<Note>, String> {
    bodies(
        db,
        "SELECT body FROM build_swarm_notes WHERE account = ?1 AND swarm = ?2 ORDER BY name",
        params![account, swarm],
    )
}

pub(super) fn save_note(
    db: &Connection,
    account: &str,
    swarm: &str,
    note: &Note,
) -> Result<(), String> {
    db.execute(
        "INSERT OR REPLACE INTO build_swarm_notes (account, swarm, name, body) VALUES (?1, ?2, ?3, ?4)",
        params![account, swarm, note.name, write_body(note)?],
    )
    .map_err(said)?;
    Ok(())
}

pub(super) fn drop_note(
    db: &Connection,
    account: &str,
    swarm: &str,
    name: &str,
) -> Result<(), String> {
    db.execute(
        "DELETE FROM build_swarm_notes WHERE account = ?1 AND swarm = ?2 AND name = ?3",
        params![account, swarm, name],
    )
    .map_err(said)?;
    Ok(())
}

fn pair(a: &str, b: &str) -> String {
    if a < b {
        format!("{a} {b}")
    } else {
        format!("{b} {a}")
    }
}

/// Counts one more message between two chats. Answers how many there were before it.
pub(super) fn count_round(
    db: &Connection,
    account: &str,
    swarm: &str,
    a: &str,
    b: &str,
) -> Result<i64, String> {
    let pair = pair(a, b);
    let before = db
        .query_row(
            "SELECT rounds FROM build_swarm_rounds WHERE account = ?1 AND swarm = ?2 AND pair = ?3",
            params![account, swarm, pair],
            |row| row.get(0),
        )
        .optional()
        .map_err(said)?
        .unwrap_or(0);
    db.execute(
        "INSERT OR REPLACE INTO build_swarm_rounds (account, swarm, pair, rounds) VALUES (?1, ?2, ?3, ?4)",
        params![account, swarm, pair, before + 1],
    )
    .map_err(said)?;
    Ok(before)
}

pub(super) fn forget_rounds(
    db: &Connection,
    account: &str,
    swarm: &str,
    a: &str,
    b: &str,
) -> Result<(), String> {
    db.execute(
        "DELETE FROM build_swarm_rounds WHERE account = ?1 AND swarm = ?2 AND pair = ?3",
        params![account, swarm, pair(a, b)],
    )
    .map_err(said)?;
    Ok(())
}

pub(super) fn add_helper(
    db: &Connection,
    swarm: &str,
    part: &str,
    conversation: &str,
) -> Result<(), String> {
    db.execute(
        "INSERT OR IGNORE INTO build_swarm_helpers (account, swarm, part, conversation)
         SELECT account, id, ?2, ?3 FROM build_swarms WHERE id = ?1",
        params![swarm, part, conversation],
    )
    .map_err(said)?;
    Ok(())
}

/// The agents that chats of the swarm started themselves: whose they are, their conversation and what they used.
pub(super) fn helpers(
    db: &Connection,
    account: &str,
    swarm: &str,
) -> Result<Vec<(String, String, u64)>, String> {
    let mut read = db
        .prepare("SELECT part, conversation, tokens FROM build_swarm_helpers WHERE account = ?1 AND swarm = ?2")
        .map_err(said)?;
    let rows = read
        .query_map(params![account, swarm], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                u64::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
            ))
        })
        .map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

pub(super) fn save_helper_tokens(
    db: &Connection,
    account: &str,
    conversation: &str,
    tokens: u64,
) -> Result<(), String> {
    db.execute(
        "UPDATE build_swarm_helpers SET tokens = ?3 WHERE account = ?1 AND conversation = ?2",
        params![
            account,
            conversation,
            i64::try_from(tokens).unwrap_or(i64::MAX)
        ],
    )
    .map_err(said)?;
    Ok(())
}

pub(super) fn templates(db: &Connection, account: &str) -> Result<Vec<Template>, String> {
    let mut all: Vec<Template> = bodies(
        db,
        "SELECT body FROM build_swarm_templates WHERE account = ?1",
        params![account],
    )?;
    all.sort_by_key(|template| template.name.to_lowercase());
    Ok(all)
}

pub(super) fn save_template(
    db: &Connection,
    account: &str,
    template: &Template,
) -> Result<(), String> {
    db.execute(
        "INSERT OR REPLACE INTO build_swarm_templates (account, id, body) VALUES (?1, ?2, ?3)",
        params![account, template.id, write_body(template)?],
    )
    .map_err(said)?;
    Ok(())
}

pub(super) fn drop_template(db: &Connection, account: &str, id: &str) -> Result<(), String> {
    db.execute(
        "DELETE FROM build_swarm_templates WHERE account = ?1 AND id = ?2",
        params![account, id],
    )
    .map_err(said)?;
    Ok(())
}
