//! What a chat waits for, its loop or goal, its limit, and what the Build list keeps for it. All of it is in the store,
//! so it goes on after a restart, and all of it gives turns through `RemoteControl::give_turn`.

mod command;
mod goals;
mod spending;
mod waits;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rusqlite::Connection;
use serde_json::{json, Value};
use tokio::sync::Notify;

use super::tools::ToolCall;
use super::{now, text, Caller, RemoteControl, TurnEnd};
use crate::host::runs::wakes::{WakeEvent, WakeKind, WakeState};
use crate::tools::ChatWorkAction;

const TABLES: &str = "
CREATE TABLE IF NOT EXISTS build_chat_waits (
    account TEXT NOT NULL, id TEXT NOT NULL, conversation TEXT NOT NULL, run_id TEXT NOT NULL,
    request_id TEXT NOT NULL, kind TEXT NOT NULL, note TEXT NOT NULL, due_at INTEGER,
    argv TEXT NOT NULL, cwd TEXT NOT NULL, other TEXT NOT NULL, sources TEXT NOT NULL,
    state TEXT NOT NULL, result TEXT NOT NULL DEFAULT '', output TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL, ended_at INTEGER, PRIMARY KEY (account, id));
CREATE UNIQUE INDEX IF NOT EXISTS build_chat_waits_once
    ON build_chat_waits (account, conversation, request_id);
CREATE INDEX IF NOT EXISTS build_chat_waits_open ON build_chat_waits (account, state);
CREATE TABLE IF NOT EXISTS build_chat_alone (
    account TEXT NOT NULL, conversation TEXT NOT NULL, turns INTEGER NOT NULL,
    PRIMARY KEY (account, conversation));
CREATE TABLE IF NOT EXISTS build_chat_loops (
    account TEXT NOT NULL, conversation TEXT NOT NULL, prompt TEXT NOT NULL, every_minutes INTEGER,
    until INTEGER NOT NULL, round INTEGER NOT NULL, next_at INTEGER, event TEXT NOT NULL,
    round_at INTEGER NOT NULL, first INTEGER NOT NULL, failures INTEGER NOT NULL, state TEXT NOT NULL,
    why TEXT NOT NULL, made TEXT NOT NULL, PRIMARY KEY (account, conversation));
CREATE TABLE IF NOT EXISTS build_chat_goals (
    account TEXT NOT NULL, conversation TEXT NOT NULL, made TEXT NOT NULL, objective TEXT NOT NULL,
    state TEXT NOT NULL, why TEXT NOT NULL, waiting INTEGER NOT NULL, token_budget INTEGER,
    tokens_before INTEGER NOT NULL, tokens INTEGER NOT NULL, turns INTEGER NOT NULL, next_at INTEGER,
    event TEXT NOT NULL, first INTEGER NOT NULL, idle INTEGER NOT NULL, failures INTEGER NOT NULL,
    mark TEXT NOT NULL, started_at INTEGER NOT NULL, ended_at INTEGER, PRIMARY KEY (account, conversation));
CREATE TABLE IF NOT EXISTS build_chat_limits (
    account TEXT NOT NULL, conversation TEXT NOT NULL, tokens INTEGER, cost_usd REAL,
    PRIMARY KEY (account, conversation));
CREATE TABLE IF NOT EXISTS build_chat_use (
    account TEXT NOT NULL, conversation TEXT NOT NULL, turn TEXT NOT NULL, tokens INTEGER NOT NULL,
    cost_usd REAL, at INTEGER NOT NULL, PRIMARY KEY (account, conversation, turn));
CREATE TABLE IF NOT EXISTS build_chat_failed (
    account TEXT NOT NULL, conversation TEXT NOT NULL, at INTEGER NOT NULL,
    PRIMARY KEY (account, conversation));";

/// How long nothing is looked at when nothing is due.
const QUIET: i64 = 30;
const MOST_ASKED: usize = 500;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Chats {
    hearing: spending::Hearing,
    running: waits::Running,
    /// Something changed that may be due now.
    poked: Arc<Notify>,
    /// The turns Misty gave that were already looked at when they ended.
    seen: Mutex<HashSet<String>>,
    /// Chats whose pull request still has checks under way.
    checks: Mutex<HashSet<String>>,
    started_at: i64,
}

impl Default for Chats {
    fn default() -> Self {
        Self {
            hearing: spending::Hearing::default(),
            running: waits::Running::default(),
            poked: Arc::default(),
            seen: Mutex::default(),
            checks: Mutex::default(),
            started_at: now(),
        }
    }
}

impl Chats {
    fn has_pending_checks(&self, conversation: &str) -> bool {
        lock(&self.checks).contains(conversation)
    }
}

/// Tells the windows, and looks at once whether something is due.
fn changed(control: &RemoteControl, conversation: &str) {
    control.build.chats.poked.notify_one();
    control.tell_build(
        "chats",
        json!({ "type": "state", "conversation": conversation }),
    );
}

/// Whether the chat may take a turn now, by its owner's message or by itself. The answer is why it may not, in words for
/// its owner. A limit that can't be read counts as reached.
pub(crate) fn may_take_turn(control: &RemoteControl, conversation: &str) -> Result<(), String> {
    let account = control.account_id();
    if account.is_empty() || conversation.is_empty() {
        return Ok(());
    }
    let paused = control
        .build
        .open(TABLES)
        .and_then(|db| spending::why_paused(control, &db, &account, conversation));
    match paused {
        Ok(None) => Ok(()),
        Ok(Some(why)) => Err(why),
        Err(why) => {
            tracing::warn!(%why, "a chat's limit couldn't be read");
            Err("Misty couldn't read this chat's limit. Try again.".into())
        }
    }
}

fn state(
    control: &RemoteControl,
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<Value, String> {
    let spent = spending::spent(control, db, account, conversation)?;
    let tells_cost = spending::chat_tells_cost(control, conversation).unwrap_or(false);
    Ok(json!({
        "conversation": conversation,
        "waits": waits::list(db, account, conversation)?,
        "loop": goals::loop_json(db, account, conversation)?,
        "goal": goals::goal_json(db, account, conversation)?,
        "limit": spending::limit(db, account, conversation)?.json(),
        "spent": { "tokens": spent.tokens, "cost_usd": spent.cost.filter(|_| tells_cost) },
        "tells_cost": tells_cost,
        "paused": spending::why_paused(control, db, account, conversation)?,
    }))
}

fn ids(asked: &Value, name: &str) -> Result<Vec<String>, String> {
    let ids: Vec<String> = asked[name]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(str::to_owned))
        .collect();
    if ids.len() > MOST_ASKED {
        return Err(format!("Ask for {MOST_ASKED} chats at most."));
    }
    Ok(ids)
}

/// Chats whose last turn failed.
fn failed(db: &Connection, account: &str) -> Result<HashSet<String>, String> {
    let said = |why: rusqlite::Error| why.to_string();
    let mut read = db
        .prepare("SELECT conversation FROM build_chat_failed WHERE account = ?1")
        .map_err(said)?;
    let rows = read.query_map([account], |row| row.get(0)).map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

fn keep_outcome(
    db: &Connection,
    account: &str,
    conversation: &str,
    state: &str,
) -> Result<(), String> {
    let kept = if state == "failed" {
        db.execute(
            "INSERT OR REPLACE INTO build_chat_failed (account, conversation, at) VALUES (?1, ?2, ?3)",
            rusqlite::params![account, conversation, now()],
        )
    } else {
        db.execute(
            "DELETE FROM build_chat_failed WHERE account = ?1 AND conversation = ?2",
            [account, conversation],
        )
    };
    kept.map(|_| ()).map_err(|why| why.to_string())
}

/// Only the chats something goes on in, so a long list costs little.
fn states(
    control: &RemoteControl,
    db: &Connection,
    account: &str,
    asked: &Value,
) -> Result<Value, String> {
    let waiting = waits::counts(db, account)?;
    let (loops, goals) = goals::marks(db, account)?;
    let failed = failed(db, account)?;
    let mut chats = serde_json::Map::new();
    for id in ids(asked, "conversations")? {
        let waits = waiting.get(&id).copied().unwrap_or(0);
        let paused = spending::why_paused(control, db, account, &id)?;
        let goal = goals.get(&id);
        let in_loop = loops.contains(&id);
        let failed = failed.contains(&id);
        if waits > 0 || in_loop || failed || goal.is_some() || paused.is_some() {
            let mark = json!({
                "waits": waits, "loop": in_loop, "goal": goal, "paused": paused, "failed": failed,
            });
            chats.insert(id, mark);
        }
    }
    Ok(json!({ "chats": chats }))
}

pub(super) async fn handle(
    control: &Arc<RemoteControl>,
    asked: Value,
    caller: Caller,
) -> Result<Value, String> {
    let ask = text(&asked, "ask")?.to_owned();
    match ask.as_str() {
        "new_chats" => return control.new_build_chats(),
        // Another device has a list of its own. It mustn't take a chat out of this computer's.
        "new_chats_shown" => {
            caller.only_here()?;
            return control.build_chats_shown(&ids(&asked, "ids")?);
        }
        // Sessions the owner handed over with the `misty` command, for a window here to bring in.
        "handed_over" => {
            caller.only_here()?;
            return command::handed_over(control);
        }
        "handed_over_taken" => {
            caller.only_here()?;
            return command::handed_over_taken(control, &asked);
        }
        _ => {}
    }
    let account = control.account_id();
    let db = control.build.open(TABLES)?;
    if ask == "states" {
        return states(control, &db, &account, &asked);
    }
    let conversation = text(&asked, "conversation")?.to_owned();
    let mut first_message = None;
    match ask.as_str() {
        "state" => return state(control, &db, &account, &conversation),
        "loop_state" => {
            return Ok(json!({ "loop": goals::loop_json(&db, &account, &conversation)? }))
        }
        "goal_state" => {
            return Ok(json!({ "goal": goals::goal_json(&db, &account, &conversation)? }))
        }
        "wake_cancel" => waits::cancel(control, &db, &account, &conversation, text(&asked, "id")?)?,
        "loop_set" => {
            first_message = Some(goals::set_loop(control, &account, &conversation, &asked)?)
        }
        "loop_stop" => goals::stop_loop(control, &account, &conversation)?,
        "goal_set" => {
            first_message = Some(goals::set_goal(control, &account, &conversation, &asked)?)
        }
        "goal_pause" => goals::pause_goal(control, &account, &conversation)?,
        "goal_resume" => goals::resume_goal(control, &account, &conversation)?,
        "goal_clear" => goals::clear_goal(control, &account, &conversation)?,
        "limit_set" => {
            spending::set_limit(control, &db, &account, &conversation, &asked)?;
            // What waited for the limit goes on now.
            control.deliver_wakes_for(&conversation);
        }
        _ => return Err("This version of Misty doesn't know that.".into()),
    }
    changed(control, &conversation);
    let mut answer = state(control, &db, &account, &conversation)?;
    if let Some(message) = first_message {
        answer["first_message"] = Value::String(message);
    }
    Ok(answer)
}

/// Answers the `misty` command.
pub(super) fn command(
    control: &Arc<RemoteControl>,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    command::handle(control, asked, caller)
}

pub(super) async fn tool(
    control: &Arc<RemoteControl>,
    work: ChatWorkAction,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    match work {
        ChatWorkAction::WakeAt => waits::wake_at(control, call),
        ChatWorkAction::WakeCommand => waits::wake_command(control, call),
        ChatWorkAction::WakeChat => waits::wake_chat(control, call),
        ChatWorkAction::WakeList => waits::wake_list(control, call),
        ChatWorkAction::WakeCancel => waits::wake_cancel(control, call),
        _ => Err("This version of Misty doesn't know that.".into()),
    }
}

/// Goes on with what was under way when the program last stopped.
pub(super) fn keep(control: &Arc<RemoteControl>) {
    spending::listen(control);
    let weak = Arc::downgrade(control);
    let poked = control.build.chats.poked.clone();
    control.runtime.spawn(async move {
        loop {
            let wait = {
                let Some(control) = weak.upgrade() else { return };
                look_at_checks(&control).await;
                match tick(&control) {
                    Ok(at) => at.map_or(QUIET, |at| (at - now()).clamp(1, QUIET)),
                    Err(why) => {
                        tracing::warn!(%why, "what chats wait for couldn't be read; it is tried again");
                        QUIET
                    }
                }
            };
            let wait = Duration::from_secs(u64::try_from(wait).unwrap_or(1));
            // It ends early when something changed. A second between two looks is enough for everybody.
            let _ = tokio::time::timeout(wait, poked.notified()).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    });
}

fn tick(control: &Arc<RemoteControl>) -> Result<Option<i64>, String> {
    let account = control.account_id();
    if account.is_empty() {
        return Ok(None);
    }
    control.rebind_account_from_realtime();
    let db = control.build.open(TABLES)?;
    let waits = waits::tick(control, &db, &account)?;
    let goals = goals::tick(control, &db, &account)?;
    Ok(match (waits, goals) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    })
}

/// A goal doesn't prompt again while its pull request's checks run.
async fn look_at_checks(control: &Arc<RemoteControl>) {
    let account = control.account_id();
    if account.is_empty() {
        return;
    }
    let chats = control
        .build
        .open(TABLES)
        .and_then(|db| goals::chats_with_goals(&db, &account))
        .unwrap_or_default();
    let mut pending = HashSet::new();
    // It answers for a hundred chats at a time.
    for some in chats.chunks(100) {
        let ask = json!({ "ask": "states", "conversations": some });
        // Without an answer the goal goes on. It must not rest because a service can't be reached.
        if let Ok(answer) = super::fixes::handle(control, ask, Caller::App).await {
            let states: HashMap<String, Value> =
                serde_json::from_value(answer["states"].clone()).unwrap_or_default();
            pending.extend(
                states
                    .into_iter()
                    .filter(|(_, pull)| {
                        matches!(pull["state"].as_str(), Some("open" | "draft"))
                            && pull["checks"] == "pending"
                    })
                    .map(|(id, _)| id),
            );
        }
    }
    *lock(&control.build.chats.checks) = pending;
}

/// What Misty gave this chat since its last turn ended. Nothing means that the turn was its owner's, written in the app
/// or with the `misty` command.
fn given(control: &RemoteControl, conversation: &str) -> Vec<WakeEvent> {
    let chats = &control.build.chats;
    let events = control
        .wakes
        .events_for_target(conversation, None)
        .unwrap_or_default();
    let mut seen = lock(&chats.seen);
    events
        .into_iter()
        .filter(|event| {
            matches!(event.state, WakeState::Started | WakeState::Done)
                && !event.batch_id.is_empty()
                && event.kind != WakeKind::OwnerMessage
                && event.updated_at >= chats.started_at
                && seen.insert(event.id.clone())
        })
        .collect()
}

pub(super) fn turn_ended(control: &Arc<RemoteControl>, ended: &TurnEnd<'_>) {
    if let Err(why) = look_over(control, ended) {
        tracing::warn!(%why, "the end of a chat's turn couldn't be counted");
    }
    control.build.chats.hearing.forget_words(ended.conversation);
    changed(control, ended.conversation);
}

fn look_over(control: &Arc<RemoteControl>, ended: &TurnEnd<'_>) -> Result<(), String> {
    let account = control.account_id();
    if account.is_empty() {
        return Ok(());
    }
    let conversation = ended.conversation;
    let db = control.build.open(TABLES)?;
    keep_outcome(&db, &account, conversation, ended.state)?;
    let given = given(control, conversation);
    let heard = control
        .build
        .chats
        .hearing
        .of(conversation)
        .filter(|heard| heard.turn == ended.run_id);
    if let Some(heard) = &heard {
        spending::save(&db, &account, conversation, heard)?;
    }
    waits::count_turn(&db, &account, conversation, given.is_empty())?;
    if ended.state == "stopped" {
        waits::cancel_of_run(control, &db, &account, conversation, ended.run_id)?;
    }
    goals::turn_ended(control, &db, &account, ended, heard.as_ref(), &given)
}
