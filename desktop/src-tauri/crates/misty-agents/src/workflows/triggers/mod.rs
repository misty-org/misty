//! What starts a live workflow besides its schedule: something new in GitHub, Linear, Slack or Sentry, or a chat of
//! Misty's that finished.
//!
//! Nothing here can be reached from outside. Slack comes over a connection this computer opens itself, and the others
//! are asked every minute with the person's own key. What happened is written down before anything starts, under a key
//! that can be there only once, so the same event never starts two runs, also after a restart.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use tokio::sync::Notify;

use crate::workflows::runner::Start;
use crate::workflows::store::{new_id, now, parsed, text, Done, Store};
use crate::workflows::Inner;

mod chats;
mod github;
mod linear;
mod requests;
mod sentry;
mod slack;

pub use chats::{ChatEnded, ChatMade, ChatStart, NoStart, Starting, TurnState};
use requests::Trouble;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS triggers (
    workflow_id TEXT NOT NULL REFERENCES workflows(id) ON DELETE CASCADE, block_id TEXT NOT NULL, kind TEXT NOT NULL,
    account TEXT NOT NULL, settings TEXT NOT NULL, same TEXT NOT NULL, cursor TEXT NOT NULL, next_at INTEGER NOT NULL,
    tries INTEGER NOT NULL DEFAULT 0, looked_at INTEGER, error TEXT, PRIMARY KEY (workflow_id, block_id));
CREATE TABLE IF NOT EXISTS events (
    workflow_id TEXT NOT NULL REFERENCES workflows(id) ON DELETE CASCADE, block_id TEXT NOT NULL, key TEXT NOT NULL,
    kind TEXT NOT NULL, title TEXT NOT NULL, body TEXT, about TEXT NOT NULL, at INTEGER NOT NULL,
    depth INTEGER NOT NULL, state TEXT NOT NULL, why TEXT, tries INTEGER NOT NULL DEFAULT 0, first_at INTEGER NOT NULL,
    next_at INTEGER NOT NULL, run_id TEXT, chat TEXT, PRIMARY KEY (workflow_id, block_id, key));
CREATE INDEX IF NOT EXISTS events_by_state ON events (state, next_at);
CREATE INDEX IF NOT EXISTS events_by_run ON events (run_id);
CREATE TABLE IF NOT EXISTS alive (one INTEGER PRIMARY KEY CHECK (one = 1), at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS away (from_at INTEGER PRIMARY KEY, to_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS inbox (
    account TEXT NOT NULL, key TEXT NOT NULL, body TEXT NOT NULL, came_at INTEGER NOT NULL, PRIMARY KEY (account, key));
CREATE TABLE IF NOT EXISTS event_chats (
    id TEXT PRIMARY KEY, run_id TEXT NOT NULL, key TEXT NOT NULL, workflow_id TEXT NOT NULL, block_id TEXT NOT NULL,
    depth INTEGER NOT NULL, about TEXT NOT NULL, folder TEXT NOT NULL, branch TEXT NOT NULL, title TEXT NOT NULL,
    started INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, UNIQUE (run_id, key));
CREATE TABLE IF NOT EXISTS event_turns (
    chat TEXT NOT NULL, family TEXT NOT NULL, first INTEGER NOT NULL, given_at INTEGER NOT NULL, quiet_since INTEGER,
    ended_at INTEGER, state TEXT, answer TEXT, PRIMARY KEY (chat, family));
CREATE TABLE IF NOT EXISTS folder_asks (
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE, key TEXT NOT NULL, workflow_id TEXT NOT NULL,
    block_id TEXT NOT NULL, about TEXT NOT NULL, folders TEXT NOT NULL, PRIMARY KEY (run_id, key));
CREATE TABLE IF NOT EXISTS places (
    account TEXT NOT NULL, place TEXT NOT NULL, service TEXT NOT NULL, name TEXT NOT NULL,
    replies INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (account, place));
CREATE TABLE IF NOT EXISTS drafts (
    id TEXT PRIMARY KEY, chat TEXT NOT NULL, workflow_id TEXT NOT NULL, title TEXT NOT NULL, about TEXT NOT NULL,
    body TEXT NOT NULL, state TEXT NOT NULL, why TEXT, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS own_posts (account TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (account, id));
";

/// The types of the blocks that listen, the service whose account they use and what a run they start is called.
pub(crate) const KINDS: [(&str, &str, &str); 5] = [
    ("github_trigger", "github_v3", "github"),
    ("linear_trigger", "linear_v2", "linear"),
    ("slack_trigger", "slack_v2", "slack"),
    ("sentry_trigger", "sentry_v2", "sentry"),
    ("chat_trigger", "", "finished"),
];

/// How often a service is asked. Nothing asks more often than this.
const EVERY: i64 = 60_000;
const LONGEST_PAUSE: i64 = 15 * 60_000;
/// Two looks overlap by this much, for what a service shows a little late. The keys keep it from counting twice.
const OVERLAP: i64 = 2 * 60_000;
/// Without a sign of life for this long, the computer was off or asleep.
pub(crate) const AWAY: i64 = 5 * 60_000;
/// Automations that start each other stop here.
const DEEPEST: i64 = 16;
/// A start that fails is tried again for this long.
const TRY_FOR: i64 = 30 * 60_000;
/// How far the clocks of a service and this computer may be apart.
const CLOCKS: i64 = 10_000;
const KEEP: i64 = 90 * 24 * 60 * 60_000;

pub(crate) fn kind_of(block: &str) -> Option<&'static str> {
    KINDS
        .iter()
        .find(|(kind, ..)| *kind == block)
        .map(|(kind, ..)| *kind)
}

pub(crate) fn run_name(kind: &str) -> &'static str {
    KINDS
        .iter()
        .find(|(each, ..)| *each == kind)
        .map_or("manual", |(.., name)| name)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The time of an ISO date, in milliseconds. What can't be read happened long ago.
fn time_of(date: &Value) -> i64 {
    date.as_str()
        .and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok())
        .map_or(0, |date| date.timestamp_millis())
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn clip(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// What keeps in memory only.
#[derive(Default)]
pub(crate) struct Triggers {
    looking: Mutex<HashSet<(String, String)>>,
    /// Until when an account's service wants no more questions.
    holds: Mutex<HashMap<String, i64>>,
    lines: Mutex<HashMap<String, tokio::task::AbortHandle>>,
    reading: tokio::sync::Mutex<()>,
    /// What Slack said about a person or a channel, by account and ID.
    known: Mutex<HashMap<(String, String), Value>>,
    /// A chat's turn ended.
    turns: Notify,
}

/// One block that listens, of a live version.
#[derive(Clone)]
pub(crate) struct Trigger {
    pub workflow: String,
    pub block: String,
    pub kind: String,
    pub account: String,
    pub values: Value,
    pub cursor: Value,
}

impl Trigger {
    fn text(&self, name: &str) -> &str {
        self.values[name].as_str().unwrap_or_default().trim()
    }

    fn lines(&self, name: &str) -> Vec<String> {
        lines(&self.values[name])
    }

    /// The event it waits for.
    fn event(&self) -> &str {
        self.text("event")
    }

    /// Whether the person listed whoever this is.
    fn lists(&self, names: &[String]) -> bool {
        let plain = |name: &str| name.trim().trim_start_matches('@').to_lowercase();
        let listed: Vec<String> = self
            .lines("people")
            .iter()
            .map(|name| plain(name))
            .collect();
        names
            .iter()
            .map(|name| plain(name))
            .any(|name| !name.is_empty() && listed.contains(&name))
    }

    fn allows(&self, who: &Who) -> bool {
        match who {
            Who::Nobody | Who::Owner => true,
            Who::Person(names) => self.lists(names),
            Who::Unknown => false,
        }
    }
}

/// One name per line, or with commas between them.
fn lines(value: &Value) -> Vec<String> {
    value
        .as_str()
        .unwrap_or_default()
        .split(['\n', ','])
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

fn same_name(left: &str, right: &str) -> bool {
    let plain = |name: &str| name.trim().trim_start_matches('#').to_lowercase();
    plain(left) == plain(right)
}

/// Who did it. Only names nobody can give themselves count: a GitHub login, an email address or a Slack member ID.
pub(crate) enum Who {
    /// The service itself, such as a new error.
    Nobody,
    /// The account the key belongs to.
    Owner,
    Person(Vec<String>),
    Unknown,
}

/// Something that happened in a service.
pub(crate) struct Happened {
    pub key: String,
    pub at: i64,
    pub title: String,
    pub who: Who,
    /// What the block answers with.
    pub output: Value,
    /// Where it happened: `place`, `placeName`, `thread`, `channel`, `labels`, `project`, `repository`, `url`.
    pub about: Value,
    /// The chat this is a message for, when it goes on with one.
    pub chat: Option<String>,
}

/// What one look at a service found, and where the next one goes on.
pub(crate) struct Seen {
    pub events: Vec<Happened>,
    pub cursor: Value,
}

struct Waiting {
    workflow: String,
    block: String,
    key: String,
    kind: String,
    body: Option<String>,
    about: String,
    depth: i64,
    tries: i64,
    first_at: i64,
    chat: Option<String>,
}

fn trigger_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Trigger> {
    Ok(Trigger {
        workflow: row.get(0)?,
        block: row.get(1)?,
        kind: row.get(2)?,
        account: row.get(3)?,
        values: parsed(&row.get::<_, String>(4)?),
        cursor: parsed(&row.get::<_, String>(5)?),
    })
}

const TRIGGER: &str = "SELECT workflow_id, block_id, kind, account, settings, cursor FROM triggers";

impl Store {
    fn triggers(&self, with: &str, value: impl rusqlite::Params) -> Done<Vec<Trigger>> {
        self.rows(&format!("{TRIGGER} WHERE {with}"), value, trigger_row)
    }

    #[cfg(test)]
    pub(crate) fn trigger(&self, workflow: &str, block: &str) -> Done<Option<Trigger>> {
        Ok(self
            .triggers(
                "workflow_id = ?1 AND block_id = ?2",
                params![workflow, block],
            )?
            .into_iter()
            .next())
    }
}

/// The blocks of a version that listen, and are on.
fn listeners(body: &Value) -> Vec<(&String, &'static str, &Value)> {
    body["blocks"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, block)| block["enabled"] != false)
        .filter_map(|(id, block)| Some((id, kind_of(block["type"].as_str()?)?, &block["values"])))
        .collect()
}

impl Inner {
    /// What an account keeps sealed.
    pub(crate) fn account_values(&self, id: &str) -> Done<Value> {
        self.outside
            .secret(&format!("account:{id}"))
            .map(|kept| parsed(&kept)["values"].clone())
            .filter(Value::is_object)
            .ok_or_else(|| "Its account is gone. Choose another one.".into())
    }

    /// Says what a version still needs before it can listen.
    pub(crate) fn check_triggers(&self, body: &Value) -> Done<()> {
        for (id, kind, values) in listeners(body) {
            let name = body["blocks"][id]["name"].as_str().unwrap_or("A block");
            let missing = |what: &str| Err(format!("{name}: {what}"));
            let has = |field: &str| !lines(&values[field]).is_empty();
            if kind == "chat_trigger" {
                continue;
            }
            let account = values["account"].as_str().unwrap_or_default().trim();
            if account.is_empty() {
                return missing("choose an account.");
            }
            let kept = self.account_values(account)?;
            match kind {
                "github_trigger" if !has("repository") => {
                    return missing("say which repository, such as owner/name.")
                }
                "github_trigger" => github::check(&lines(&values["repository"]))?,
                "sentry_trigger" if !has("organization") || !has("project") => {
                    return missing("say which organization and project.")
                }
                "sentry_trigger" => {
                    for field in ["organization", "project"] {
                        sentry::check(values[field].as_str().unwrap_or_default().trim())?;
                    }
                }
                "slack_trigger"
                    if !kept["appToken"]
                        .as_str()
                        .is_some_and(|token| token.trim().starts_with("xapp-")) =>
                {
                    return missing(
                        "the Slack account needs an app-level token, which starts with xapp-. Add it under Accounts.",
                    )
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Keeps the listening blocks of the version that is live. One that is new, or now looks somewhere else, starts
    /// from now, so nothing that happened before is taken for new.
    pub(crate) fn keep_triggers(&self, id: &str) -> Done<()> {
        let body = match self.store.live(id)? {
            Some(version) if !self.store.paused(id)? => self.store.version(id, version)?,
            _ => Value::Null,
        };
        let wanted = listeners(&body);
        for kept in self.store.triggers("workflow_id = ?1", [id])? {
            if !wanted.iter().any(|(block, ..)| **block == kept.block) {
                self.store.run(
                    "DELETE FROM triggers WHERE workflow_id = ?1 AND block_id = ?2",
                    params![id, kept.block],
                )?;
            }
        }
        for (block, kind, values) in wanted {
            let account = values["account"].as_str().unwrap_or_default().trim();
            let same = json!([
                kind,
                account,
                values["event"],
                values["repository"],
                values["organization"],
                values["project"],
                values["team"]
            ]);
            self.store.run(
                "INSERT INTO triggers (workflow_id, block_id, kind, account, settings, same, cursor, next_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)
                 ON CONFLICT (workflow_id, block_id) DO UPDATE SET kind = ?3, account = ?4, settings = ?5,
                    cursor = CASE WHEN same = ?6 THEN cursor ELSE ?7 END, same = ?6, next_at = 0, tries = 0,
                    error = CASE WHEN kind = 'slack_trigger' AND account = ?4 THEN error END",
                params![
                    id,
                    block,
                    kind,
                    account,
                    values.to_string(),
                    same.to_string(),
                    json!({ "start": now() }).to_string()
                ],
            )?;
        }
        Ok(())
    }

    /// Goes on with what was cut off when the program last stopped.
    pub(crate) fn take_up_events(&self) -> Done<()> {
        // A start that was cut off counts when its run is there. Otherwise nothing ran yet, so it may start.
        self.store.run(
            "UPDATE events SET state = 'started' WHERE state = 'starting' AND run_id IN (SELECT id FROM runs)",
            [],
        )?;
        self.store.run(
            "UPDATE events SET state = 'waiting', run_id = NULL WHERE state = 'starting'",
            [],
        )?;
        self.take_up_drafts()?;
        let old = now() - KEEP;
        for sql in [
            "DELETE FROM events WHERE at < ?1 AND state IN ('started', 'dismissed')",
            "DELETE FROM own_posts WHERE at < ?1",
            "DELETE FROM drafts WHERE at < ?1 AND state != 'waiting'",
            "DELETE FROM away WHERE to_at < ?1",
        ] {
            self.store.run(sql, [old])?;
        }
        Ok(())
    }

    /// One round: what waits is started, and the services whose turn it is are asked.
    pub(crate) fn listen(self: &Arc<Self>) -> Done<()> {
        self.start_waiting()?;
        self.look_at_turns()?;
        slack::keep_lines(self)?;
        let due = self.store.triggers(
            "next_at <= ?1 AND kind IN ('github_trigger', 'linear_trigger', 'sentry_trigger')",
            [now()],
        )?;
        for trigger in due {
            let at = (trigger.workflow.clone(), trigger.block.clone());
            if !lock(&self.triggers.looking).insert(at.clone()) {
                continue;
            }
            let inner = self.clone();
            self.runtime.spawn(async move {
                let found = inner.look(&trigger).await;
                if let Err(why) = inner.looked(&trigger, found) {
                    tracing::warn!(%why, "what a trigger found couldn't be kept");
                }
                lock(&inner.triggers.looking).remove(&at);
            });
        }
        Ok(())
    }

    async fn look(&self, trigger: &Trigger) -> Result<Seen, Trouble> {
        let account = self
            .account_values(&trigger.account)
            .map_err(Trouble::Failed)?;
        match trigger.kind.as_str() {
            "github_trigger" => github::look(self, trigger, &account).await,
            "linear_trigger" => linear::look(self, trigger, &account).await,
            "sentry_trigger" => sentry::look(self, trigger, &account).await,
            _ => Err(Trouble::Failed("Misty can't ask that service.".into())),
        }
    }

    /// Writes down what a look found. The events come first, so none is lost when the program stops in between.
    fn looked(self: &Arc<Self>, trigger: &Trigger, found: Result<Seen, Trouble>) -> Done<()> {
        let (workflow, block) = (&trigger.workflow, &trigger.block);
        // It can have been turned off, or changed to look elsewhere, while the service was asked.
        let kept: Option<(String, i64, Option<String>)> = self
            .store
            .db()
            .query_row(
                "SELECT settings, tries, error FROM triggers WHERE workflow_id = ?1 AND block_id = ?2",
                params![workflow, block],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(text)?;
        let Some((settings, tries, error)) = kept else {
            return Ok(());
        };
        if parsed(&settings) != trigger.values {
            return Ok(());
        }
        match found {
            Ok(seen) => {
                self.happened(trigger, seen.events)?;
                self.store.run(
                    "UPDATE triggers SET cursor = ?3, next_at = ?4, looked_at = ?5, tries = 0, error = NULL
                     WHERE workflow_id = ?1 AND block_id = ?2 AND settings = ?6",
                    params![workflow, block, seen.cursor.to_string(), now() + EVERY, now(), settings],
                )?;
                if error.is_some() {
                    self.tell_changed("triggers");
                }
            }
            Err(Trouble::Wait(until)) => {
                self.store.run(
                    "UPDATE triggers SET next_at = ?3 WHERE workflow_id = ?1 AND block_id = ?2",
                    params![workflow, block, until.max(now() + EVERY)],
                )?;
            }
            Err(Trouble::Failed(why)) => {
                let wait = (EVERY << tries.clamp(0, 5)).min(LONGEST_PAUSE);
                self.store.run(
                    "UPDATE triggers SET next_at = ?3, tries = tries + 1, error = ?4
                     WHERE workflow_id = ?1 AND block_id = ?2",
                    params![workflow, block, now() + wait, why],
                )?;
                if error.as_deref() != Some(why.as_str()) {
                    self.tell_changed("triggers");
                }
            }
        }
        Ok(())
    }

    /// Writes down what happened and starts what it starts.
    pub(crate) fn happened(self: &Arc<Self>, trigger: &Trigger, events: Vec<Happened>) -> Done<()> {
        let mut missed = false;
        for event in events {
            if !trigger.allows(&event.who) {
                continue;
            }
            let made = self.made_by(trigger, &event)?;
            if made.itself {
                continue;
            }
            let why = if made.depth > DEEPEST {
                Some("Automations started each other 16 times in a row, so Misty stopped here.")
            } else if self.was_away(event.at)? {
                Some("This computer was off or asleep.")
            } else if made.perhaps {
                Some("This automation was working when it happened, so Misty can't tell whether it did this itself. Run it if it was you.")
            } else {
                None
            };
            let mut about = event.about;
            about["account"] = json!(trigger.account);
            about["service"] = json!(run_name(&trigger.kind));
            let added = self.store.run(
                "INSERT OR IGNORE INTO events (workflow_id, block_id, key, kind, title, body, about, at, depth, state,
                                               why, first_at, next_at, chat)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12, ?13)",
                params![
                    trigger.workflow,
                    trigger.block,
                    event.key,
                    trigger.kind,
                    clip(&event.title, 200),
                    crate::workflows::fit(event.output, 100_000).to_string(),
                    about.to_string(),
                    event.at,
                    made.depth,
                    if why.is_some() { "missed" } else { "waiting" },
                    why,
                    now(),
                    event.chat,
                ],
            )?;
            missed |= added > 0 && why.is_some();
        }
        if missed {
            self.tell_changed("missed");
        }
        self.start_waiting()
    }

    /// Whether an automation did this, and how long the chain is that led here.
    fn made_by(&self, trigger: &Trigger, event: &Happened) -> Done<Made> {
        let mut made = Made::default();
        let by = |workflow: &str, depth: i64, sure: bool, made: &mut Made| {
            if workflow == trigger.workflow {
                made.itself |= sure;
                made.perhaps |= !sure;
            }
            made.depth = made.depth.max(depth + 1);
        };
        // A message for a chat goes on with it. That isn't a new link in the chain.
        if let Some(chat) = &event.chat {
            let depth = self.store.rows(
                "SELECT depth FROM event_chats WHERE id = ?1",
                [chat],
                |row| row.get::<_, i64>(0),
            )?;
            made.depth = depth.first().copied().unwrap_or(0);
            made.perhaps = event.about["perhaps"] == true;
            return Ok(made);
        }
        let branch = event.output["branch"].as_str().unwrap_or_default();
        let chat = event.output["chat"].as_str().unwrap_or_default();
        let chats = self.store.rows(
            "SELECT workflow_id, depth FROM event_chats WHERE (?1 != '' AND branch = ?1) OR (?2 != '' AND id = ?2)",
            params![branch, chat],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )?;
        for (workflow, depth) in chats {
            by(&workflow, depth, true, &mut made);
        }
        if !matches!(event.who, Who::Owner) || trigger.kind == "chat_trigger" {
            return Ok(made);
        }
        // The key belongs to the owner and to their automations alike. What happened while one worked may be its doing.
        let working = self.store.rows(
            "SELECT workflow_id, depth FROM runs
              WHERE status != 'waiting' AND started_at <= ?1 + ?2 AND coalesce(ended_at, ?1) >= ?1 - ?2
             UNION ALL
             SELECT workflow_id, depth FROM event_chats JOIN event_turns ON chat = id
              WHERE given_at <= ?1 + ?2 AND coalesce(ended_at, ?1) >= ?1 - ?2",
            params![event.at, CLOCKS],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )?;
        for (workflow, depth) in working {
            by(&workflow, depth, false, &mut made);
        }
        Ok(made)
    }

    fn was_away(&self, at: i64) -> Done<bool> {
        let found = self.store.rows(
            "SELECT 1 FROM away WHERE from_at < ?1 AND to_at > ?1 LIMIT 1",
            [at],
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// Notices that the computer was off or asleep. Call it before anything else in a round.
    pub(crate) fn notice_away(&self) -> Done<()> {
        let at = now();
        let before = self
            .store
            .rows("SELECT at FROM alive", [], |row| row.get::<_, i64>(0))?;
        self.store.run(
            "INSERT INTO alive (one, at) VALUES (1, ?1) ON CONFLICT (one) DO UPDATE SET at = ?1",
            [at],
        )?;
        let Some(before) = before.first().copied().filter(|before| at - before > AWAY) else {
            return Ok(());
        };
        self.store.run(
            "INSERT OR REPLACE INTO away (from_at, to_at) VALUES (?1, ?2)",
            params![before, at],
        )?;
        // Slack doesn't say later what was written meanwhile, so the page says since when nobody listened.
        let quiet = self.store.run(
            "INSERT OR IGNORE INTO events (workflow_id, block_id, key, kind, title, body, about, at, depth, state, why,
                                           first_at, next_at)
             SELECT workflow_id, block_id, 'away:' || ?1, kind, 'Slack', NULL, ?3, ?1, 0, 'missed',
                    'This computer was off or asleep, so it didn''t hear Slack.', ?2, ?2
             FROM triggers WHERE kind = 'slack_trigger'",
            params![before, at, json!({ "until": at }).to_string()],
        )?;
        if quiet > 0 {
            self.tell_changed("missed");
        }
        Ok(())
    }

    /// Keeps a scheduled time that passed while the computer was off, for the person to run or leave.
    pub(crate) fn miss_schedule(
        &self,
        workflow: &str,
        block: &str,
        first: i64,
        cron: &str,
        timezone: &str,
    ) -> Done<()> {
        let (mut times, mut last) = (1, first);
        while let Ok(Some(next)) = self.outside.next_time(cron, timezone, last) {
            if next <= last || next > now() || times >= 1000 {
                break;
            }
            (times, last) = (times + 1, next);
        }
        self.store.run(
            "INSERT OR IGNORE INTO events (workflow_id, block_id, key, kind, title, body, about, at, depth, state, why,
                                           first_at, next_at)
             VALUES (?1, ?2, ?3, 'schedule', 'Schedule', '{}', ?4, ?5, 0, 'missed',
                     'This computer was off or asleep.', ?6, ?6)",
            params![
                workflow,
                block,
                format!("schedule:{first}"),
                json!({ "times": times, "first": first }).to_string(),
                last,
                now()
            ],
        )?;
        self.tell_changed("missed");
        Ok(())
    }

    /// Starts what waits. A start that fails is tried again for half an hour. A run that started never is.
    pub(crate) fn start_waiting(self: &Arc<Self>) -> Done<()> {
        let waiting = self.store.rows(
            "SELECT workflow_id, block_id, key, kind, body, about, depth, tries, first_at, chat FROM events
             WHERE state = 'waiting' AND next_at <= ?1 ORDER BY at LIMIT 50",
            [now()],
            |row| {
                Ok(Waiting {
                    workflow: row.get(0)?,
                    block: row.get(1)?,
                    key: row.get(2)?,
                    kind: row.get(3)?,
                    body: row.get(4)?,
                    about: row.get(5)?,
                    depth: row.get(6)?,
                    tries: row.get(7)?,
                    first_at: row.get(8)?,
                    chat: row.get(9)?,
                })
            },
        )?;
        for event in waiting {
            let run = new_id();
            // Whoever changes the state has it. Two rounds at once can't start it twice.
            let taken = self.store.run(
                "UPDATE events SET state = 'starting', run_id = ?4
                 WHERE workflow_id = ?1 AND block_id = ?2 AND key = ?3 AND state = 'waiting'",
                params![event.workflow, event.block, event.key, run],
            )?;
            if taken == 0 {
                continue;
            }
            let (state, why, next) = match self.start_event(&event, &run) {
                Ok(true) => ("started", None, 0),
                Ok(false) => (
                    "dismissed",
                    Some("The workflow was turned off.".to_owned()),
                    0,
                ),
                // The run is there, so it began, whatever went wrong after that.
                Err(_) if self.began(&run)? => ("started", None, 0),
                Err(why) => {
                    let next = now() + (30_000 << event.tries.clamp(0, 5)).min(10 * 60_000);
                    if next - event.first_at > TRY_FOR {
                        ("missed", Some(why), 0)
                    } else {
                        ("waiting", Some(why), next)
                    }
                }
            };
            self.store.run(
                "UPDATE events SET state = ?4, why = ?5, next_at = ?6, tries = tries + 1,
                        run_id = CASE WHEN ?4 = 'started' AND chat IS NULL THEN run_id END
                 WHERE workflow_id = ?1 AND block_id = ?2 AND key = ?3",
                params![event.workflow, event.block, event.key, state, why, next],
            )?;
            if state == "missed" {
                self.tell_changed("missed");
            }
        }
        Ok(())
    }

    fn began(&self, run: &str) -> Done<bool> {
        let found = self
            .store
            .rows("SELECT 1 FROM runs WHERE id = ?1", [run], |_| Ok(()))?;
        Ok(!found.is_empty())
    }

    /// Starts one run, or gives a message to the chat it is for. False when its workflow doesn't listen any more.
    fn start_event(self: &Arc<Self>, event: &Waiting, run: &str) -> Done<bool> {
        let (Some(version), false) = (
            self.store.live(&event.workflow)?,
            self.store.paused(&event.workflow)?,
        ) else {
            return Ok(false);
        };
        let output = event.body.as_deref().map_or(Value::Null, parsed);
        if let Some(chat) = &event.chat {
            self.steer(chat, &event.key, &output, &parsed(&event.about))?;
            return Ok(true);
        }
        let workflow = self.live_body(&event.workflow, version)?;
        let block = &workflow["blocks"][&event.block];
        if block.is_null() || block["enabled"] == false {
            return Ok(false);
        }
        let schedule = event.kind == "schedule";
        self.start(Start {
            id: Some(run.to_owned()),
            first: (!schedule).then(|| first_step(&event.block, block, &output)),
            workflow: workflow.clone(),
            version: Some(version),
            trigger: if schedule {
                "schedule"
            } else {
                run_name(&event.kind)
            },
            journal: if schedule {
                Value::Null
            } else {
                json!({ &event.block: output })
            },
            input: if schedule { json!({}) } else { output.clone() },
            from: Some(event.block.clone()),
            until: None,
            conversation: None,
            depth: event.depth,
            outside: !schedule,
        })?;
        Ok(true)
    }

    /// Gives a run by hand something to work with: what last happened, or the newest thing the service has. It never
    /// moves where the trigger goes on from.
    pub(crate) async fn fill_run(&self, asked: &mut Value) -> Done<()> {
        if asked["again"].is_string() {
            return Ok(());
        }
        let from = asked["from"].as_str().map(str::to_owned);
        let id = asked["id"].as_str().unwrap_or_default().to_owned();
        let version = if asked["live"] == true {
            self.store.live(&id)?
        } else {
            None
        };
        let body = match version {
            Some(version) => self.store.version(&id, version)?,
            None => self.store.workflow(&id)?,
        };
        let starts = body["blocks"]
            .as_object()
            .into_iter()
            .flatten()
            .any(|(_, block)| {
                matches!(block["type"].as_str(), Some("start" | "schedule"))
                    && block["enabled"] != false
            });
        // The block the person chose to run from, or the only way in.
        let chosen = listeners(&body).into_iter().find(|(id, ..)| match &from {
            Some(from) => *id == from,
            None => !starts,
        });
        let Some((block, kind, values)) = chosen else {
            return Ok(());
        };
        let last = self.store.rows(
            "SELECT body FROM events WHERE workflow_id = ?1 AND block_id = ?2 AND kind = ?3 AND body IS NOT NULL
               AND chat IS NULL ORDER BY at DESC LIMIT 1",
            params![id, block, kind],
            |row| row.get::<_, String>(0),
        )?;
        let output = match last.first() {
            Some(body) => parsed(body),
            None if matches!(kind, "github_trigger" | "linear_trigger" | "sentry_trigger") => {
                self.check_triggers(&json!({ "blocks": { block: body["blocks"][block] } }))?;
                let trigger = Trigger {
                    workflow: id,
                    block: block.clone(),
                    kind: kind.to_owned(),
                    account: values["account"]
                        .as_str()
                        .unwrap_or_default()
                        .trim()
                        .to_owned(),
                    values: values.clone(),
                    cursor: json!({ "start": now() - 14 * 24 * 60 * 60_000, "clock": 0, "trial": true }),
                };
                let seen = self.look(&trigger).await.map_err(Trouble::words)?;
                let newest = seen.events.into_iter().max_by_key(|event| event.at);
                newest.map(|event| event.output).unwrap_or(Value::Null)
            }
            None => Value::Null,
        };
        if output.is_null() {
            return Err(
                "Nothing it could start with has happened yet. It runs when something does.".into(),
            );
        }
        asked["event"] = json!({ "block": block, "output": output, "kind": kind });
        Ok(())
    }

    // The Automations page

    /// The blocks that listen, for the page and the owner's phone. No keys, only the names of accounts.
    fn trigger_list(&self) -> Done<Value> {
        let rows = self.store.rows(
            "SELECT triggers.workflow_id, workflows.name, block_id, kind, settings, looked_at, error,
                    (SELECT name FROM accounts WHERE id = account),
                    (SELECT max(at) FROM events WHERE events.workflow_id = triggers.workflow_id
                        AND events.block_id = triggers.block_id AND run_id IS NOT NULL)
             FROM triggers JOIN workflows ON workflows.id = triggers.workflow_id ORDER BY workflows.position",
            [],
            |row| {
                let settings = parsed(&row.get::<_, String>(4)?);
                Ok(json!({
                    "workflowId": row.get::<_, String>(0)?,
                    "workflowName": row.get::<_, String>(1)?,
                    "block": row.get::<_, String>(2)?,
                    "kind": row.get::<_, String>(3)?,
                    "event": settings["event"],
                    "people": lines(&settings["people"]),
                    "lookedAt": row.get::<_, Option<i64>>(5)?,
                    "error": row.get::<_, Option<String>>(6)?,
                    "accountName": row.get::<_, Option<String>>(7)?,
                    "lastAt": row.get::<_, Option<i64>>(8)?,
                }))
            },
        )?;
        Ok(json!(rows))
    }

    fn missed_list(&self) -> Done<Value> {
        let rows = self.store.rows(
            "SELECT events.workflow_id, workflows.name, block_id, key, kind, title, at, why, events.body IS NOT NULL,
                    about, live IS NOT NULL AND paused = 0
             FROM events JOIN workflows ON workflows.id = events.workflow_id
             WHERE state = 'missed' ORDER BY at DESC LIMIT 200",
            [],
            |row| {
                let about = parsed(&row.get::<_, String>(9)?);
                Ok(json!({
                    "workflowId": row.get::<_, String>(0)?,
                    "workflowName": row.get::<_, String>(1)?,
                    "block": row.get::<_, String>(2)?,
                    "key": row.get::<_, String>(3)?,
                    "kind": row.get::<_, String>(4)?,
                    "title": row.get::<_, String>(5)?,
                    "at": row.get::<_, i64>(6)?,
                    "why": row.get::<_, Option<String>>(7)?,
                    "canRun": row.get::<_, bool>(8)? && row.get::<_, bool>(10)?,
                    "times": about["times"],
                    "until": about["until"],
                    "url": about["url"],
                }))
            },
        )?;
        Ok(json!(rows))
    }

    /// Moves missed events along: run them, put them away or bring them back.
    fn move_missed(&self, asked: &Value, from: &str, to: &str) -> Done<usize> {
        let mut moved = 0;
        for each in asked["events"].as_array().into_iter().flatten() {
            moved += self.store.run(
                "UPDATE events SET state = ?5, first_at = ?6, next_at = ?6, tries = 0
                 WHERE workflow_id = ?1 AND block_id = ?2 AND key = ?3 AND state = ?4
                   AND (?5 != 'waiting' OR body IS NOT NULL)",
                params![
                    each["workflowId"].as_str(),
                    each["block"].as_str(),
                    each["key"].as_str(),
                    from,
                    to,
                    now()
                ],
            )?;
        }
        self.tell_changed("missed");
        Ok(moved)
    }

    /// Answers a question about what starts by itself. None when it isn't one.
    pub(crate) fn answer_triggers(self: &Arc<Self>, asked: &Value) -> Option<Done<Value>> {
        let said = |key: &str| asked[key].as_str().unwrap_or_default();
        let done = |result: Done<()>| result.map(|()| Value::Null);
        Some(match said("do") {
            "triggers" => self.trigger_list(),
            "missed" => self.missed_list(),
            "missed.run" => self
                .move_missed(asked, "missed", "waiting")
                .and_then(|moved| {
                    if moved == 0 {
                        return Err("That can't be run any more.".into());
                    }
                    self.start_waiting()?;
                    Ok(Value::Null)
                }),
            "missed.dismiss" => self
                .move_missed(asked, "missed", "dismissed")
                .map(|_| Value::Null),
            "missed.restore" => self
                .move_missed(asked, "dismissed", "missed")
                .map(|_| Value::Null),
            "pause" => done(self.pause(said("id"), asked["paused"] == true)),
            "folders" => Ok(self.outside.folders()),
            "drafts" => self.draft_list(),
            "draft.drop" => done(self.move_draft(said("id"), "waiting", "dropped")),
            "draft.restore" => done(self.move_draft(said("id"), "dropped", "waiting")),
            "places" => self.place_list(),
            "place.set" => done(self.set_place(asked)),
            "questions" => self.open_questions(),
            _ => return None,
        })
    }

    pub(crate) fn pause(&self, id: &str, paused: bool) -> Done<()> {
        if paused {
            self.store
                .run("UPDATE workflows SET paused = 1 WHERE id = ?1", params![id])?;
        } else {
            self.store.run(
                "UPDATE workflows SET paused = 0, schedule_failures = 0 WHERE id = ?1",
                params![id],
            )?;
        }
        self.keep_times(id)?;
        self.keep_triggers(id)?;
        self.tell_changed("workflows");
        self.tell_changed("triggers");
        Ok(())
    }

    /// The runs that wait for the person, each with its question.
    fn open_questions(&self) -> Done<Value> {
        let rows = self.store.rows(
            "SELECT run_id, key, question, workflow_id, workflow_name, started_at FROM waits
             JOIN runs ON runs.id = run_id WHERE question IS NOT NULL ORDER BY started_at DESC LIMIT 200",
            [],
            |row| {
                let mut question = parsed(&row.get::<_, String>(2)?);
                question["key"] = json!(row.get::<_, String>(1)?);
                Ok(json!({
                    "run": row.get::<_, String>(0)?,
                    "question": question,
                    "workflowId": row.get::<_, String>(3)?,
                    "workflowName": row.get::<_, String>(4)?,
                    "startedAt": row.get::<_, i64>(5)?,
                }))
            },
        )?;
        Ok(json!(rows))
    }
}

#[derive(Default)]
struct Made {
    itself: bool,
    /// It may have been the automation itself.
    perhaps: bool,
    depth: i64,
}

/// The step of a block that listens. It is done when the run starts, because it already knows its answer.
pub(crate) fn first_step(id: &str, block: &Value, output: &Value) -> Value {
    json!({
        "key": id, "blockId": id, "type": block["type"], "name": block["name"], "status": "done",
        "startedAt": now(), "endedAt": now(), "output": output,
    })
}
