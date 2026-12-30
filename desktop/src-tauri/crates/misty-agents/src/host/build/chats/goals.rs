//! A request that comes again and again (a loop), and one the chat works on until it is reached (a goal). Both work the
//! same with every agent: the owner's message starts them, and Misty gives the turns after it. While the chat waits for
//! something, neither prompts it again.

use std::sync::Arc;

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use super::spending::{self, Heard};
use super::{now, waits, RemoteControl, TABLES};
use crate::host::build::{text, OwnTurn, TurnEnd};
use crate::host::runs::wakes::{clip_text, WakeEvent, WakeKind, WakeSources, WakeState};

/// How often a goal may go on before its owner has to look at it.
const MOST_TURNS: i64 = 100;
/// Turns in a row that change nothing and say nothing new.
const MOST_IDLE: i64 = 3;
const MOST_FAILURES: i64 = 3;
/// How long a loop runs when its owner gave no end.
const USUAL_LOOP: i64 = 7 * 24 * 60 * 60;
const LONGEST_LOOP: i64 = 90 * 24 * 60 * 60;
const MOST_MINUTES: i64 = 30 * 24 * 60;
/// When the agent picks its own pace and asked for nothing.
const OWN_PACE: i64 = 10 * 60;
/// The owner's message starts it. When none came by then, Misty starts it.
const FIRST_MESSAGE: i64 = 90;
/// A turn that was given and never ended, because something stopped meanwhile.
const LOST_TURN: i64 = 2 * 60;
const LOOK_AGAIN: i64 = 30;
const MOST_WORDS: usize = 20_000;
/// A report about finished work is short, so a long request is told in part. All of it stands in the chat.
const TOLD_WORDS: usize = 1_300;

/// Whether the owner's message that starts it is still to come, and whether an earlier turn has to end before it.
const NO_MESSAGE: i64 = 0;
const MESSAGE_COMES: i64 = 1;
const AFTER_THIS_TURN: i64 = 2;

const GOAL_REACHED: &str = "goal reached";
const GOAL_BLOCKED: &str = "goal blocked";
const LOOP_FINISHED: &str = "loop finished";

struct Loop {
    prompt: String,
    every_minutes: Option<i64>,
    until: i64,
    round: i64,
    next_at: Option<i64>,
    event: String,
    round_at: i64,
    first: i64,
    failures: i64,
    state: String,
    why: String,
    made: String,
}

struct Goal {
    made: String,
    objective: String,
    state: String,
    why: String,
    waiting: bool,
    token_budget: Option<i64>,
    tokens_before: i64,
    tokens: i64,
    turns: i64,
    next_at: Option<i64>,
    event: String,
    first: i64,
    idle: i64,
    failures: i64,
    mark: String,
    started_at: i64,
    ended_at: Option<i64>,
}

fn said(error: rusqlite::Error) -> String {
    error.to_string()
}

fn read_loop(db: &Connection, account: &str, conversation: &str) -> Result<Option<Loop>, String> {
    db.query_row(
        "SELECT prompt, every_minutes, until, round, next_at, event, round_at, first, failures, state, why, made
         FROM build_chat_loops WHERE account = ?1 AND conversation = ?2",
        params![account, conversation],
        |row| {
            Ok(Loop {
                prompt: row.get(0)?,
                every_minutes: row.get(1)?,
                until: row.get(2)?,
                round: row.get(3)?,
                next_at: row.get(4)?,
                event: row.get(5)?,
                round_at: row.get(6)?,
                first: row.get(7)?,
                failures: row.get(8)?,
                state: row.get(9)?,
                why: row.get(10)?,
                made: row.get(11)?,
            })
        },
    )
    .optional()
    .map_err(said)
}

fn write_loop(db: &Connection, account: &str, conversation: &str, it: &Loop) -> Result<(), String> {
    db.execute(
        "INSERT OR REPLACE INTO build_chat_loops (account, conversation, prompt, every_minutes, until, round, next_at,
                                                  event, round_at, first, failures, state, why, made)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            account,
            conversation,
            it.prompt,
            it.every_minutes,
            it.until,
            it.round,
            it.next_at,
            it.event,
            it.round_at,
            it.first,
            it.failures,
            it.state,
            it.why,
            it.made
        ],
    )
    .map_err(said)?;
    Ok(())
}

fn read_goal(db: &Connection, account: &str, conversation: &str) -> Result<Option<Goal>, String> {
    db.query_row(
        "SELECT made, objective, state, why, waiting, token_budget, tokens_before, tokens, turns, next_at, event, first,
                idle, failures, mark, started_at, ended_at
         FROM build_chat_goals WHERE account = ?1 AND conversation = ?2",
        params![account, conversation],
        |row| {
            Ok(Goal {
                made: row.get(0)?,
                objective: row.get(1)?,
                state: row.get(2)?,
                why: row.get(3)?,
                waiting: row.get(4)?,
                token_budget: row.get(5)?,
                tokens_before: row.get(6)?,
                tokens: row.get(7)?,
                turns: row.get(8)?,
                next_at: row.get(9)?,
                event: row.get(10)?,
                first: row.get(11)?,
                idle: row.get(12)?,
                failures: row.get(13)?,
                mark: row.get(14)?,
                started_at: row.get(15)?,
                ended_at: row.get(16)?,
            })
        },
    )
    .optional()
    .map_err(said)
}

fn write_goal(db: &Connection, account: &str, conversation: &str, it: &Goal) -> Result<(), String> {
    db.execute(
        "INSERT OR REPLACE INTO build_chat_goals (account, conversation, made, objective, state, why, waiting,
                                                  token_budget, tokens_before, tokens, turns, next_at, event, first,
                                                  idle, failures, mark, started_at, ended_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
        params![
            account,
            conversation,
            it.made,
            it.objective,
            it.state,
            it.why,
            it.waiting,
            it.token_budget,
            it.tokens_before,
            it.tokens,
            it.turns,
            it.next_at,
            it.event,
            it.first,
            it.idle,
            it.failures,
            it.mark,
            it.started_at,
            it.ended_at
        ],
    )
    .map_err(said)?;
    Ok(())
}

impl Loop {
    fn runs(&self) -> bool {
        self.state == "running"
    }

    fn end(&mut self, why: &str) {
        self.state = "ended".into();
        self.why = why.to_owned();
        self.next_at = None;
        self.first = NO_MESSAGE;
    }

    fn json(&self) -> Value {
        json!({
            "prompt": self.prompt,
            "every_minutes": self.every_minutes,
            "until": self.until,
            "round": self.round,
            "next_at": self.next_at,
            "state": self.state,
            "why": self.why,
        })
    }
}

impl Goal {
    fn is_active(&self) -> bool {
        self.state == "active"
    }

    fn rest(&mut self, state: &str, why: &str) {
        self.state = state.to_owned();
        self.why = why.to_owned();
        self.waiting = false;
        self.next_at = None;
        self.first = NO_MESSAGE;
        self.ended_at = Some(now());
    }

    fn json(&self) -> Value {
        let until = self.ended_at.unwrap_or_else(now);
        json!({
            "objective": self.objective,
            "state": self.state,
            "why": self.why,
            "waiting": self.waiting,
            "token_budget": self.token_budget,
            "tokens": self.tokens,
            "turns": self.turns,
            "started_at": self.started_at,
            "seconds": until.saturating_sub(self.started_at).max(0),
        })
    }
}

pub(super) fn loop_json(
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<Value, String> {
    Ok(read_loop(db, account, conversation)?.map_or(Value::Null, |it| it.json()))
}

pub(super) fn goal_json(
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<Value, String> {
    Ok(read_goal(db, account, conversation)?.map_or(Value::Null, |it| it.json()))
}

fn first_message(control: &RemoteControl, conversation: &str) -> i64 {
    if control.is_target_busy(conversation) {
        AFTER_THIS_TURN
    } else {
        MESSAGE_COMES
    }
}

/// Takes back a turn that was given and hasn't started yet.
fn take_back(control: &RemoteControl, event: &str) {
    if !event.is_empty() {
        if let Err(why) = control.wakes.mark_done(&[event.to_owned()]) {
            tracing::warn!(%why, "a turn a chat no longer needs couldn't be taken back");
        }
    }
}

fn words(asked: &Value, name: &str) -> Result<String, String> {
    let words = text(asked, name)?;
    if words.chars().count() > MOST_WORDS {
        return Err("That is too long. Put the details in a file and name it.".into());
    }
    Ok(words.to_owned())
}

/// Sets a loop, and answers with the message its owner's chat starts it with.
pub(super) fn set_loop(
    control: &Arc<RemoteControl>,
    account: &str,
    conversation: &str,
    asked: &Value,
) -> Result<String, String> {
    let prompt = words(asked, "prompt")?;
    let every_minutes = match &asked["every_minutes"] {
        Value::Null => None,
        given => Some(
            given
                .as_i64()
                .filter(|minutes| (1..=MOST_MINUTES).contains(minutes))
                .ok_or("Give the time between two rounds in minutes, 30 days at most.")?,
        ),
    };
    let start = now();
    let until = match &asked["until"] {
        Value::Null => start + USUAL_LOOP,
        given => given
            .as_i64()
            .filter(|until| *until > start && until - start <= LONGEST_LOOP)
            .ok_or("A loop has to end in the next 90 days.")?,
    };
    let db = control.build.open(TABLES)?;
    if read_goal(&db, account, conversation)?.is_some_and(|goal| goal.is_active()) {
        return Err("This chat works on a goal. Pause or clear it first.".into());
    }
    if let Some(before) = read_loop(&db, account, conversation)? {
        take_back(control, &before.event);
    }
    write_loop(
        &db,
        account,
        conversation,
        &Loop {
            prompt: prompt.clone(),
            every_minutes,
            until,
            round: 0,
            next_at: Some(start + FIRST_MESSAGE),
            event: String::new(),
            round_at: start,
            first: first_message(control, conversation),
            failures: 0,
            state: "running".into(),
            why: String::new(),
            made: crate::host::remote::remote_control::random_id(""),
        },
    )?;
    let again = every_minutes.map_or_else(
        || {
            "Misty asks for this again after each round. To choose when, use the wake tools."
                .to_owned()
        },
        |minutes| format!("Misty asks for this again every {}.", spoken(minutes)),
    );
    Ok(format!(
        "{prompt}\n\n{again} When there is nothing left to do, end your answer with the line \"Loop finished.\""
    ))
}

fn spoken(minutes: i64) -> String {
    match minutes {
        1 => "minute".to_owned(),
        60 => "hour".to_owned(),
        1440 => "day".to_owned(),
        _ if minutes % 1440 == 0 => format!("{} days", minutes / 1440),
        _ if minutes % 60 == 0 => format!("{} hours", minutes / 60),
        _ => format!("{minutes} minutes"),
    }
}

pub(super) fn stop_loop(
    control: &Arc<RemoteControl>,
    account: &str,
    conversation: &str,
) -> Result<(), String> {
    let db = control.build.open(TABLES)?;
    if let Some(mut it) = read_loop(&db, account, conversation)?.filter(Loop::runs) {
        take_back(control, &it.event);
        it.end("You stopped it.");
        write_loop(&db, account, conversation, &it)?;
    }
    Ok(())
}

const GOAL_RULES: &str = "Keep working on this until it is done. When it is done and you checked it, end your answer \
                          with the line \"Goal reached.\" If you need me, end it with \"Goal blocked:\" and why. To \
                          wait for a time, a long command or another chat, use the wake tools instead of checking \
                          again and again.";

/// Sets a goal, and answers with the message its owner's chat starts it with.
pub(super) fn set_goal(
    control: &Arc<RemoteControl>,
    account: &str,
    conversation: &str,
    asked: &Value,
) -> Result<String, String> {
    let objective = words(asked, "objective")?;
    let token_budget = match &asked["token_budget"] {
        Value::Null => None,
        given => Some(
            given
                .as_i64()
                .filter(|tokens| *tokens > 0)
                .ok_or("Give the budget as a whole number of tokens.")?,
        ),
    };
    let db = control.build.open(TABLES)?;
    if read_loop(&db, account, conversation)?.is_some_and(|it| it.runs()) {
        return Err("This chat runs a loop. Stop it first.".into());
    }
    if let Some(before) = read_goal(&db, account, conversation)? {
        take_back(control, &before.event);
    }
    let start = now();
    let used = spending::spent(control, &db, account, conversation)?.tokens;
    write_goal(
        &db,
        account,
        conversation,
        &Goal {
            made: crate::host::remote::remote_control::random_id(""),
            objective: objective.clone(),
            state: "active".into(),
            why: String::new(),
            waiting: false,
            token_budget,
            tokens_before: i64::try_from(used).unwrap_or(i64::MAX),
            tokens: 0,
            turns: 0,
            next_at: Some(start + FIRST_MESSAGE),
            event: String::new(),
            first: first_message(control, conversation),
            idle: 0,
            failures: 0,
            mark: String::new(),
            started_at: start,
            ended_at: None,
        },
    )?;
    Ok(format!("{objective}\n\n{GOAL_RULES}"))
}

pub(super) fn pause_goal(
    control: &Arc<RemoteControl>,
    account: &str,
    conversation: &str,
) -> Result<(), String> {
    let db = control.build.open(TABLES)?;
    if let Some(mut it) = read_goal(&db, account, conversation)?.filter(Goal::is_active) {
        take_back(control, &it.event);
        it.rest("paused", "You paused it.");
        write_goal(&db, account, conversation, &it)?;
    }
    Ok(())
}

pub(super) fn resume_goal(
    control: &Arc<RemoteControl>,
    account: &str,
    conversation: &str,
) -> Result<(), String> {
    let db = control.build.open(TABLES)?;
    let mut it = read_goal(&db, account, conversation)?.ok_or("This chat has no goal.")?;
    if it.is_active() {
        return Ok(());
    }
    if it.state == "reached" {
        return Err("This goal was reached. Set a new one.".into());
    }
    if read_loop(&db, account, conversation)?.is_some_and(|it| it.runs()) {
        return Err("This chat runs a loop. Stop it first.".into());
    }
    if it.token_budget.is_some_and(|most| it.tokens >= most) {
        return Err("This goal used its budget. Set it again with a larger one.".into());
    }
    // A goal that goes on after a rest has its whole count of turns again.
    it.made = crate::host::remote::remote_control::random_id("");
    it.state = "active".into();
    it.why.clear();
    it.turns = 0;
    it.idle = 0;
    it.failures = 0;
    it.event.clear();
    it.next_at = Some(now());
    it.ended_at = None;
    write_goal(&db, account, conversation, &it)
}

pub(super) fn clear_goal(
    control: &Arc<RemoteControl>,
    account: &str,
    conversation: &str,
) -> Result<(), String> {
    let db = control.build.open(TABLES)?;
    if let Some(it) = read_goal(&db, account, conversation)? {
        take_back(control, &it.event);
        db.execute(
            "DELETE FROM build_chat_goals WHERE account = ?1 AND conversation = ?2",
            params![account, conversation],
        )
        .map_err(said)?;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum Marker {
    None,
    Done,
    Blocked(String),
}

/// Reads the marker from the last line of an answer. Agents like to make it bold or a heading.
fn marker(answer: &str, done: &str, blocked: Option<&str>) -> Marker {
    let Some(line) = answer.lines().map(str::trim).rfind(|line| !line.is_empty()) else {
        return Marker::None;
    };
    let trim = |text: &str| -> String {
        text.trim_matches(|c: char| c.is_whitespace() || "*_`#>\"“”.!".contains(c))
            .to_owned()
    };
    let line = trim(line);
    let small = line.to_ascii_lowercase();
    if small == done {
        return Marker::Done;
    }
    if let Some(rest) = blocked.and_then(|blocked| small.strip_prefix(blocked)) {
        let rest = rest.trim_start_matches(['*', '_', ' ']);
        if rest.is_empty() || rest.starts_with(':') {
            // Its own spelling, from the same place in the line as it was written.
            let from = line.len() - rest.len();
            let why = line.get(from..).unwrap_or_default().trim_start_matches(':');
            return Marker::Blocked(clip_text(&trim(why), 300));
        }
    }
    Marker::None
}

/// Goes over one chat after its turn ended. `given` is what started the turn when Misty did.
pub(super) fn turn_ended(
    control: &Arc<RemoteControl>,
    db: &Connection,
    account: &str,
    ended: &TurnEnd<'_>,
    heard: Option<&Heard>,
    given: &[WakeEvent],
) -> Result<(), String> {
    let conversation = ended.conversation;
    let by_owner = given.is_empty();
    if let Some(mut it) = read_loop(db, account, conversation)?.filter(Loop::runs) {
        loop_turn_ended(control, &mut it, ended, heard, given, by_owner);
        write_loop(db, account, conversation, &it)?;
    }
    if let Some(mut it) = read_goal(db, account, conversation)?.filter(Goal::is_active) {
        let used = spending::spent(control, db, account, conversation)?.tokens;
        it.tokens = i64::try_from(used)
            .unwrap_or(i64::MAX)
            .saturating_sub(it.tokens_before)
            .max(0);
        goal_turn_ended(control, &mut it, ended, heard, by_owner);
        write_goal(db, account, conversation, &it)?;
    }
    Ok(())
}

fn loop_turn_ended(
    control: &RemoteControl,
    it: &mut Loop,
    ended: &TurnEnd<'_>,
    heard: Option<&Heard>,
    given: &[WakeEvent],
    by_owner: bool,
) {
    if it.first == AFTER_THIS_TURN {
        it.first = MESSAGE_COMES;
        it.next_at = Some(now() + FIRST_MESSAGE);
        return;
    }
    if ended.state == "stopped" {
        take_back(control, &it.event);
        it.end("You stopped it.");
        return;
    }
    let own = given.iter().any(|event| event.id == it.event);
    let first = it.first == MESSAGE_COMES && by_owner;
    // The owner can write in between. The loop's own rounds stay as they are.
    if !own && !first && !given.iter().any(|event| event.kind == WakeKind::Timer) {
        return;
    }
    if own {
        it.event.clear();
    }
    if first {
        it.first = NO_MESSAGE;
        it.round_at = now();
    }
    if own || first {
        it.round = it.round.max(1);
    }
    if ended.state == "failed" {
        it.failures += 1;
        if it.failures >= MOST_FAILURES {
            it.end("The agent failed three times in a row.");
            return;
        }
    } else {
        it.failures = 0;
    }
    if heard.is_some_and(|heard| marker(&heard.answer, LOOP_FINISHED, None) == Marker::Done) {
        it.end("The agent says there is nothing left to do.");
        return;
    }
    let next = match it.every_minutes {
        Some(minutes) => (it.round_at + minutes * 60).max(now()),
        None => now() + OWN_PACE,
    };
    it.next_at = Some(next);
}

fn goal_turn_ended(
    control: &RemoteControl,
    it: &mut Goal,
    ended: &TurnEnd<'_>,
    heard: Option<&Heard>,
    by_owner: bool,
) {
    if it.first == AFTER_THIS_TURN {
        it.first = MESSAGE_COMES;
        it.next_at = Some(now() + FIRST_MESSAGE);
        return;
    }
    if ended.state == "stopped" {
        take_back(control, &it.event);
        it.rest("paused", "You stopped it.");
        return;
    }
    let first = std::mem::take(&mut it.first) == MESSAGE_COMES;
    if by_owner && !first {
        take_back(control, &it.event);
        // What the agent says still counts: the owner's message may be what it was blocked by.
        match heard.map(|heard| marker(&heard.answer, GOAL_REACHED, Some(GOAL_BLOCKED))) {
            Some(Marker::Done) => it.rest("reached", ""),
            _ => it.rest(
                "paused",
                "You sent a message. Resume it when you are ready.",
            ),
        }
        return;
    }
    it.event.clear();
    it.turns += 1;
    if ended.state == "failed" {
        it.failures += 1;
        if it.failures >= MOST_FAILURES {
            it.rest("paused", "The agent failed three times in a row.");
            return;
        }
        it.next_at = Some(now() + 60 * (1 << it.failures.min(6)));
        return;
    }
    it.failures = 0;
    if let Some(heard) = heard {
        match marker(&heard.answer, GOAL_REACHED, Some(GOAL_BLOCKED)) {
            Marker::Done => {
                it.rest("reached", "");
                return;
            }
            Marker::Blocked(why) => {
                let why = if why.is_empty() {
                    "The agent needs you.".to_owned()
                } else {
                    why
                };
                it.rest("blocked", &why);
                return;
            }
            Marker::None => {}
        }
        let mark = heard.mark();
        if heard.changed_files || (heard.did_something() && mark != it.mark) {
            it.idle = 0;
        } else {
            it.idle += 1;
        }
        it.mark = mark;
    }
    if it.token_budget.is_some_and(|most| it.tokens >= most) {
        it.rest("used_up", "It used its budget.");
        return;
    }
    if it.idle >= MOST_IDLE {
        it.rest("paused", "Three turns in a row changed nothing.");
        return;
    }
    if it.turns >= MOST_TURNS {
        it.rest(
            "paused",
            "It went on for 100 turns. Look at it, then resume it.",
        );
        return;
    }
    it.next_at = Some(now());
}

/// What became of the turn that was given.
enum Given {
    None,
    /// It hasn't started, or its chat still works on it.
    Under,
    /// It was refused, so it never ran.
    Refused,
    /// It started, and nothing says how it ended.
    Lost,
}

fn look_at(control: &RemoteControl, conversation: &str, event: &str) -> Result<Given, String> {
    if event.is_empty() {
        return Ok(Given::None);
    }
    let kept = control
        .wakes
        .events_for_target(conversation, None)?
        .into_iter()
        .find(|kept| kept.id == event);
    Ok(match kept {
        None => Given::Refused,
        Some(kept) => match kept.state {
            WakeState::Waiting | WakeState::Started => Given::Under,
            WakeState::Cancelled => Given::Refused,
            WakeState::Done
                if control.is_target_busy(conversation) || now() - kept.updated_at < LOST_TURN =>
            {
                Given::Under
            }
            WakeState::Done => Given::Lost,
        },
    })
}

/// What the chat already waits for. Nothing prompts it again until that is over.
fn waits_for(
    control: &RemoteControl,
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<Option<String>, String> {
    if let Some(what) = waits::what_for(db, account, conversation)? {
        return Ok(Some(format!("Waits for {what}.")));
    }
    let helped = !control.helpers.working_for(conversation).is_empty()
        || control
            .agent_runs
            .all()
            .iter()
            .any(|run| run.parent_session == conversation)
        || children(db, account, conversation)
            .iter()
            .any(|child| control.is_target_busy(child));
    if helped {
        return Ok(Some("Waits for its other agents.".into()));
    }
    if control.build.chats.has_pending_checks(conversation) {
        return Ok(Some("Waits for the pull request's checks.".into()));
    }
    Ok(None)
}

/// The chats this one started. A store that never had any has no such table.
fn children(db: &Connection, account: &str, conversation: &str) -> Vec<String> {
    let read = || -> rusqlite::Result<Vec<String>> {
        db.prepare(
            "SELECT id FROM build_new_chats
             WHERE account = ?1 AND json_extract(chat, '$.parent') = ?2 LIMIT 200",
        )?
        .query_map(params![account, conversation], |row| row.get(0))?
        .collect()
    };
    read().unwrap_or_default()
}

/// The chats with a goal that is due, so their pull requests are looked at first.
pub(super) fn chats_with_goals(db: &Connection, account: &str) -> Result<Vec<String>, String> {
    let mut read = db
        .prepare("SELECT conversation FROM build_chat_goals WHERE account = ?1 AND state = 'active' AND event = ''")
        .map_err(said)?;
    let rows = read
        .query_map(params![account], |row| row.get::<_, String>(0))
        .map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

fn own_turn(conversation: &str, key: &str, facts: String) -> OwnTurn {
    OwnTurn {
        conversation: conversation.to_owned(),
        kind: WakeKind::Timer,
        key: key.to_owned(),
        facts,
        // What the chat itself read stays with it. The owner's own request adds nothing to that.
        sources: WakeSources::default(),
    }
}

/// Gives the turns that are due. Answers when to look again.
pub(super) fn tick(
    control: &Arc<RemoteControl>,
    db: &Connection,
    account: &str,
) -> Result<Option<i64>, String> {
    let mut next: Option<i64> = None;
    let mut look = |at: i64| next = Some(next.map_or(at, |now: i64| now.min(at)));
    let running = |table: &str, state: &str| -> Result<Vec<String>, String> {
        let mut read = db
            .prepare(&format!(
                "SELECT conversation FROM {table} WHERE account = ?1 AND state = ?2"
            ))
            .map_err(said)?;
        let rows = read
            .query_map(params![account, state], |row| row.get::<_, String>(0))
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    };
    for conversation in running("build_chat_loops", "running")? {
        match loop_tick(control, db, account, &conversation) {
            Ok(at) => look(at),
            Err(why) => {
                tracing::warn!(%why, "a loop couldn't go on; it is tried again");
                look(now() + LOOK_AGAIN);
            }
        }
    }
    for conversation in running("build_chat_goals", "active")? {
        match goal_tick(control, db, account, &conversation) {
            Ok(at) => look(at),
            Err(why) => {
                tracing::warn!(%why, "a goal couldn't go on; it is tried again");
                look(now() + LOOK_AGAIN);
            }
        }
    }
    Ok(next)
}

fn loop_tick(
    control: &Arc<RemoteControl>,
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<i64, String> {
    let later = now() + LOOK_AGAIN;
    let Some(mut it) = read_loop(db, account, conversation)?.filter(Loop::runs) else {
        return Ok(later);
    };
    match look_at(control, conversation, &it.event)? {
        Given::Under => return Ok(later),
        Given::Refused => {
            it.end("The chat couldn't go on by itself.");
            write_loop(db, account, conversation, &it)?;
            super::changed(control, conversation);
            return Ok(later);
        }
        Given::Lost => it.event.clear(),
        Given::None => {}
    }
    if now() >= it.until {
        it.end("Its time is over.");
        write_loop(db, account, conversation, &it)?;
        super::changed(control, conversation);
        return Ok(later);
    }
    let due = it.next_at.unwrap_or_else(now);
    if due > now() {
        return Ok(due.min(it.until));
    }
    if control.is_target_busy(conversation)
        || waits_for(control, db, account, conversation)?.is_some()
    {
        return Ok(later);
    }
    let round = it.round + 1;
    let key = format!("loop:{}:{round}", it.made);
    let facts = format!(
        "This is round {round} of the loop the owner of this chat started. They asked:\n{}\nDo it now. When there is \
         nothing left to do, end your answer with the line \"Loop finished.\"",
        clip_text(&it.prompt, TOLD_WORDS)
    );
    it.round = round;
    it.round_at = now();
    it.first = NO_MESSAGE;
    it.next_at = None;
    it.event = WakeEvent::deterministic_id(conversation, WakeKind::Timer, &key);
    control.give_turn(own_turn(conversation, &key, facts))?;
    write_loop(db, account, conversation, &it)?;
    super::changed(control, conversation);
    Ok(later)
}

fn goal_tick(
    control: &Arc<RemoteControl>,
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<i64, String> {
    let later = now() + LOOK_AGAIN;
    let Some(mut it) = read_goal(db, account, conversation)?.filter(Goal::is_active) else {
        return Ok(later);
    };
    match look_at(control, conversation, &it.event)? {
        Given::Under => return Ok(later),
        Given::Refused => {
            it.rest("paused", "The chat couldn't go on by itself.");
            write_goal(db, account, conversation, &it)?;
            super::changed(control, conversation);
            return Ok(later);
        }
        Given::Lost => {
            it.event.clear();
            it.turns += 1;
        }
        Given::None => {}
    }
    let due = it.next_at.unwrap_or_else(now);
    if due > now() {
        return Ok(due);
    }
    if control.is_target_busy(conversation) {
        return Ok(later);
    }
    let waits = waits_for(control, db, account, conversation)?;
    if let Some(why) = waits {
        if !it.waiting || it.why != why {
            it.waiting = true;
            it.why = why;
            write_goal(db, account, conversation, &it)?;
            super::changed(control, conversation);
        }
        return Ok(later);
    }
    let turn = it.turns + 1;
    let key = format!("goal:{}:{turn}", it.made);
    let facts = format!(
        "The owner of this chat set this goal, and it isn't reached yet:\n{}\nGo on with it. Look at what is done \
         before you repeat anything. When it is done and you checked it, end your answer with the line \"Goal \
         reached.\" If you need the owner, end it with \"Goal blocked:\" and why. To wait for something, use the wake \
         tools.",
        clip_text(&it.objective, TOLD_WORDS)
    );
    it.waiting = false;
    it.why.clear();
    it.first = NO_MESSAGE;
    it.next_at = None;
    it.event = WakeEvent::deterministic_id(conversation, WakeKind::Timer, &key);
    control.give_turn(own_turn(conversation, &key, facts))?;
    write_goal(db, account, conversation, &it)?;
    super::changed(control, conversation);
    Ok(later)
}

/// Which of the owner's chats have a loop or a goal, for the list.
pub(super) fn marks(
    db: &Connection,
    account: &str,
) -> Result<
    (
        std::collections::HashSet<String>,
        std::collections::HashMap<String, String>,
    ),
    String,
> {
    let loops = {
        let mut read = db
            .prepare("SELECT conversation FROM build_chat_loops WHERE account = ?1 AND state = 'running'")
            .map_err(said)?;
        let rows = read
            .query_map(params![account], |row| row.get::<_, String>(0))
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)?
    };
    let mut read = db
        .prepare("SELECT conversation, state FROM build_chat_goals WHERE account = ?1")
        .map_err(said)?;
    let rows = read
        .query_map(params![account], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(said)?;
    let goals = rows.collect::<Result<_, _>>().map_err(said)?;
    Ok((loops, goals))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_line_of_an_answer_says_that_a_goal_is_over() {
        let read = |answer: &str| marker(answer, GOAL_REACHED, Some(GOAL_BLOCKED));
        assert_eq!(
            read("All checks pass.\n\n**Goal reached.**\n"),
            Marker::Done
        );
        assert_eq!(
            read("Goal blocked: I need the Sentry address."),
            Marker::Blocked("I need the Sentry address".into())
        );
        assert_eq!(
            read("**Goal blocked:** which branch?"),
            Marker::Blocked("which branch?".into())
        );
        assert_eq!(
            read("Goal reached.\nBut one test still fails."),
            Marker::None
        );
        assert_eq!(read("The goal blocked us for a while."), Marker::None);
        assert_eq!(read(""), Marker::None);
    }
}
