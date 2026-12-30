//! What comes next in each swarm. One loop does it all: it looks at the turns it gave, counts what they used, joins what
//! is finished and gives the next turns, as many at once as the owner allows. It decides from what the store says, so it
//! makes no difference whether this program was started again in between.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use misty_core::protocol::NotificationSeverity;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::store::{
    self, Mail, Part, PartState, Place, Question, Report, Swarm, SwarmState, Turn, TurnState,
    COORDINATOR,
};
use super::{join, lock, now, short, Held, Job, RemoteControl, TurnEnd, OWN_FAMILY, REMIND_AFTER};
use crate::host::build::new_chats::{NewChat, StartedBy};
use crate::host::build::{chats, machines, own_family, Caller, OwnTurn};
use crate::host::remote::remote_control::random_id;
use crate::host::runs::agent_runs::parse_mode;
use crate::host::runs::wakes::{WakeEvent, WakeKind, WakeSources, WakeState};
use crate::tools::PermissionMode;

const MOST_FAILURES: u32 = 5;
const MOST_CONFLICTS: u32 = 5;
/// A turn that started and whose end nobody saw, because this program stopped meanwhile.
const LOST_TURN: i64 = 120;
/// Until a usage limit without a time is tried again.
const UNKNOWN_RESET: i64 = 30 * 60;
const MACHINE_AGAIN: i64 = 5 * 60;
/// How long a chat has to stop by itself before it is ended by force.
const STOP_WITHIN: i64 = 60;
const MOST_FACTS: usize = 15_000;

pub(super) const START_AGAIN: &str = "Start it again";
pub(super) const LEAVE_OUT: &str = "Leave it out";

/// What every chat of a swarm is told about working in one.
const HOW: &str = "You work in a swarm: several chats work on one goal at the same time, and a coordinator plans it. \
                   Work only in your own checkout, on your own branch, and change only the files you were given. Never \
                   push, never switch to another branch, and never change the main branch. When your part is done and you checked it, or when you can't go on, call swarm_report \
                   and then end your answer. When you need a decision, call swarm_ask and end your answer: the answer \
                   comes as a new turn. swarm_read shows the plan, the shared rules and what the others do, and \
                   swarm_message writes to one of them.";

const WITH_GIT: &str =
    "Commit your work in small, clear steps, and commit everything before you report.";
const WITHOUT_GIT: &str =
    "There is no Git on your computer. Misty commits what you changed when you report.";

/// Whether the swarm's chats work on small computers of their own. When the coordinator does, its chats do too, because
/// they never get more than it has.
pub(super) fn on_own_computers(control: &RemoteControl, swarm: &Swarm) -> bool {
    swarm.setup.place == Place::Machine || control.build.machines.has(&swarm.coordinator)
}

/// Something the owner should see now, also with no window open.
pub(super) struct Notice {
    pub title: String,
    pub body: String,
    pub severity: NotificationSeverity,
}

pub(super) fn notify(control: &RemoteControl, notices: Vec<Notice>) {
    for notice in notices {
        control.runs.notices().asked_by_app_with_severity(
            &notice.title,
            &notice.body,
            "/",
            None,
            notice.severity,
        );
    }
}

fn needs_owner(title: String, body: &str) -> Notice {
    Notice {
        title,
        body: short(body, 300),
        severity: NotificationSeverity::NeedsAction,
    }
}

/// Text from another chat. Whoever reads it hasn't got it from the owner.
pub(super) fn outside(of: &str, sources: &WakeSources) -> WakeSources {
    let mut all = sources.clone();
    all.merge(&WakeSources {
        taint_outside: true,
        outside: vec![of.to_owned()],
        ..WakeSources::default()
    });
    all
}

/// Writes to the coordinator or a part. It is read in the next turn.
#[allow(clippy::too_many_arguments)]
pub(super) fn write_to(
    db: &Connection,
    account: &str,
    swarm: &str,
    to: &str,
    kind: &str,
    from: &str,
    text: String,
    sources: WakeSources,
) -> Result<(), String> {
    store::send(
        db,
        account,
        swarm,
        to,
        &random_id("mail_"),
        &Mail {
            kind: kind.to_owned(),
            from: from.to_owned(),
            text,
            sources,
            at: now(),
            ..Mail::default()
        },
    )
    .map(drop)
}

/// Puts something on the owner's list. It stays there until they answer.
pub(super) fn ask_owner(
    db: &Connection,
    account: &str,
    swarm: &Swarm,
    part: &str,
    text: &str,
    options: &[&str],
) -> Result<Notice, String> {
    let asked = Question {
        id: random_id("ask_"),
        swarm: swarm.id.clone(),
        part: part.to_owned(),
        kind: "stuck".into(),
        text: short(text, 2_000),
        options: options.iter().map(|option| (*option).to_owned()).collect(),
        state: "owner".into(),
        created_at: now(),
        owner_since: Some(now()),
        ..Question::default()
    };
    store::save_question(db, account, &asked)?;
    Ok(needs_owner(
        format!("{} needs you", short(&swarm.title, 60)),
        text,
    ))
}

/// Writes down a turn that is given when there is a place for it.
pub(super) fn new_turn(
    db: &Connection,
    account: &str,
    swarm: &mut Swarm,
    part: Option<&mut Part>,
    mut turn: Turn,
) -> Result<(), String> {
    let kind = match part {
        Some(part) => {
            part.step += 1;
            turn.part.clone_from(&part.id);
            turn.conversation.clone_from(&part.conversation);
            turn.id = format!("{}:{}:{}:{}", swarm.id, part.id, part.created_at, part.step);
            WakeKind::SwarmWork
        }
        None => {
            swarm.coordinator_step += 1;
            turn.part = COORDINATOR.to_owned();
            turn.conversation.clone_from(&swarm.coordinator);
            turn.id = format!("{}:{COORDINATOR}:{}", swarm.id, swarm.coordinator_step);
            WakeKind::SwarmNews
        }
    };
    turn.swarm.clone_from(&swarm.id);
    turn.family = own_family(&turn.conversation, kind, &turn.id);
    turn.state = TurnState::ToGive;
    turn.created_at = now();
    store::save_turn(db, account, &turn)
}

/// The same work once more, for a turn that didn't get to its end.
fn give_again(
    db: &Connection,
    account: &str,
    swarm: &mut Swarm,
    part: Option<&mut Part>,
    turn: &Turn,
    why: &str,
    not_before: i64,
) -> Result<(), String> {
    new_turn(
        db,
        account,
        swarm,
        part,
        Turn {
            facts: turn.facts.clone(),
            cut: why.to_owned(),
            sources: turn.sources.clone(),
            before: turn.before,
            not_before,
            ..Turn::default()
        },
    )
}

/// The end of a chat's turn. It is only written down here, and looked at in the loop.
pub(super) fn turn_ended(control: &Arc<RemoteControl>, ended: &TurnEnd<'_>) -> Result<(), String> {
    let account = control.account_id();
    let swarms = &control.build.swarms;
    let Some((swarm, part)) = swarms.place_of(ended.conversation) else {
        return Ok(());
    };
    let words = short(&swarms.heard.words(ended.conversation), 4_000);
    let broke = swarms.heard.broke(ended.conversation);
    let by_its_owner = !ended.family.starts_with(OWN_FAMILY);
    store::change(control, |db| {
        if let Some(mut turn) = store::turn_of_family(db, &account, ended.family)? {
            turn.state = TurnState::Ended;
            turn.result = ended.state.to_owned();
            turn.words = words;
            turn.broke = broke.filter(|_| ended.state == "failed");
            return store::save_turn(db, &account, &turn);
        }
        let mut of = store::swarm(db, &account, &swarm)?;
        if part == COORDINATOR {
            if by_its_owner && (of.coordinator_rests || of.told_idle) {
                of.coordinator_rests = false;
                of.told_idle = false;
                store::save_swarm(db, &account, &of)?;
            }
            return Ok(());
        }
        let mut it = store::part(db, &account, &swarm, &part)?;
        it.look_again = true;
        it.let_go |= by_its_owner && of.state != SwarmState::Running;
        store::save_part(db, &account, &swarm, &it)
    })
}

/// Does what is due everywhere. Answers whether something is going on, so that it looks again soon.
pub(super) async fn advance(control: &Arc<RemoteControl>) -> Result<bool, String> {
    let account = control.account_id();
    if account.is_empty() {
        return Ok(false);
    }
    control.rebind_account_from_realtime();
    let all = store::swarms(&store::open(control)?, &account)?;
    let mut active = false;
    let mut held = HashMap::new();
    let mut free = HashMap::new();
    for swarm in &all {
        match look_at(control, &account, &swarm.id).await {
            Ok(goes_on) => active |= goes_on,
            Err(why) => {
                active = true;
                tracing::warn!(swarm = %swarm.id, %why, "a swarm couldn't be looked at; it is tried again");
            }
        }
        if let Err(why) = learn_limits(control, &account, &swarm.id, &mut held, &mut free) {
            tracing::warn!(swarm = %swarm.id, %why, "a swarm's limits couldn't be read");
        }
    }
    *lock(&control.build.swarms.held) = held;
    *lock(&control.build.swarms.free) = free;
    remind(control, &account)?;
    Ok(active)
}

async fn look_at(control: &Arc<RemoteControl>, account: &str, id: &str) -> Result<bool, String> {
    follow_given(control, account, id).await?;
    count_tokens(control, account, id).await?;
    settle_ended(control, account, id).await?;
    if keep_limit(control, account, id).await? {
        return Ok(true);
    }
    let state = store::swarm(&store::open(control)?, account, id)?.state;
    if state != SwarmState::Running {
        return Ok(!store::open_turns(&store::open(control)?, account, id)?.is_empty());
    }
    let joining = join_next(control, account, id)?;
    Ok(give_next(control, account, id)? || joining)
}

fn event_of(control: &RemoteControl, turn: &Turn) -> Result<Option<WakeEvent>, String> {
    let kind = if turn.part == COORDINATOR {
        WakeKind::SwarmNews
    } else {
        WakeKind::SwarmWork
    };
    let id = WakeEvent::deterministic_id(&turn.conversation, kind, &turn.id);
    Ok(control
        .wakes
        .events_for_target(&turn.conversation, None)?
        .into_iter()
        .find(|event| event.id == id))
}

/// Looks at the turns that were given: whether one was lost, goes in circles, or doesn't stop when it should.
async fn follow_given(control: &Arc<RemoteControl>, account: &str, id: &str) -> Result<(), String> {
    let turns = store::open_turns(&store::open(control)?, account, id)?;
    // Whoever waits for its owner's yes doesn't stand still.
    let asks_its_owner: HashSet<String> = control
        .wakes
        .list_pending_questions()?
        .into_iter()
        .map(|question| question.target)
        .collect();
    for turn in turns {
        if turn.state != TurnState::Given {
            continue;
        }
        let busy = control.is_target_busy(&turn.conversation);
        let event = event_of(control, &turn)?;
        let took_it_at = event
            .as_ref()
            .filter(|event| event.state == WakeState::Done)
            .map(|event| event.updated_at);
        let ended = match &event {
            _ if busy => None,
            None => (now() - turn.given_at > LOST_TURN).then_some("lost"),
            Some(event) => match event.state {
                WakeState::Waiting | WakeState::Started => None,
                WakeState::Cancelled => Some("stopped"),
                WakeState::Done => (now() - event.updated_at > LOST_TURN).then_some("lost"),
            },
        };
        if let Some(result) = ended {
            store::change(control, |db| {
                let Some(mut turn) = store::turn(db, account, &turn.id)? else {
                    return Ok(());
                };
                if turn.state == TurnState::Given {
                    turn.state = TurnState::Ended;
                    turn.result = result.to_owned();
                    store::save_turn(db, account, &turn)?;
                }
                Ok(())
            })?;
            continue;
        }
        if !turn.ending.is_empty() {
            if busy && now() - turn.ending_at > STOP_WITHIN {
                end_later(control, account, &turn, &turn.ending, true)?;
            }
            continue;
        }
        let can_be_stuck =
            busy && turn.part != COORDINATOR && !asks_its_owner.contains(&turn.conversation);
        let Some(since) = took_it_at.filter(|_| can_be_stuck) else {
            continue;
        };
        if let Some(trouble) = control
            .build
            .swarms
            .heard
            .trouble(&turn.conversation, since)
        {
            store::change(control, |db| {
                let mut part = store::part(db, account, id, &turn.part)?;
                part.why = trouble;
                store::save_part(db, account, id, &part)
            })?;
            end_later(control, account, &turn, "stuck", false)?;
        }
    }
    Ok(())
}

/// Ends a turn that Misty gave. How it goes on is decided when it has ended.
fn end_later(
    control: &Arc<RemoteControl>,
    account: &str,
    turn: &Turn,
    ending: &str,
    by_force: bool,
) -> Result<(), String> {
    store::change(control, |db| {
        let Some(mut turn) = store::turn(db, account, &turn.id)? else {
            return Ok(());
        };
        if turn.state == TurnState::Given {
            turn.ending = ending.to_owned();
            turn.ending_at = now();
            store::save_turn(db, account, &turn)?;
        }
        Ok(())
    })?;
    if !control.is_target_busy(&turn.conversation) {
        // It still waits to start.
        let _ = control.wakes.stop_family(&turn.family, "swarm_held");
        return Ok(());
    }
    let (this, conversation) = (control.clone(), turn.conversation.clone());
    control.runtime.spawn(async move {
        stop_answer(&this, &conversation, by_force).await;
    });
    Ok(())
}

/// Stops what a chat's agent is answering right now, the way its owner's Stop does.
async fn stop_answer(control: &Arc<RemoteControl>, conversation: &str, by_force: bool) {
    let by = control.owner_actor_id("swarm");
    for session in control.engines.of_conversation(conversation) {
        if session.open_turn.is_none() {
            continue;
        }
        if let Ok(stopping) = control.engines.stop(&session.session, by.clone(), by_force) {
            let _ = tokio::time::timeout(Duration::from_secs(30), stopping).await;
        }
    }
    for helper in control.helpers.working_for(conversation) {
        control.stop_run_branch(&helper.id, "swarm_stopped").await;
    }
}

/// Stops a chat for good: its turn, the agents it started, and everything that would wake it.
async fn stop_all_of(control: &Arc<RemoteControl>, conversation: &str) {
    match control
        .wakes
        .events_for_target(conversation, Some(WakeState::Waiting))
    {
        Ok(events) => {
            for event in events {
                let _ = control.wakes.stop_family(&event.family, "swarm_stopped");
            }
        }
        Err(why) => tracing::warn!(%why, "what waits for a chat couldn't be read"),
    }
    for run in control.agent_runs.all() {
        if run.session_id != conversation && run.parent_session != conversation {
            continue;
        }
        let of_a_helper = !run.parent_run_id.is_empty();
        if of_a_helper {
            control.stop_run_branch(&run.run_id, "swarm_stopped").await;
        } else {
            let family = if run.family_id.is_empty() {
                &run.run_id
            } else {
                &run.family_id
            };
            control.stop_run_family(family, "swarm_stopped").await;
        }
        control.stop_run_on_server(&run.run_id, of_a_helper).await;
    }
    stop_answer(control, conversation, false).await;
    // What it set up for itself would wake it later.
    let ask = |ask: Value| chats::handle(control, ask, Caller::App);
    if let Ok(state) = ask(json!({ "ask": "state", "conversation": conversation })).await {
        for wait in state["waits"].as_array().into_iter().flatten() {
            let cancel =
                json!({ "ask": "wake_cancel", "conversation": conversation, "id": wait["id"] });
            let _ = ask(cancel).await;
        }
        if state["loop"]["state"] == "running" {
            let _ = ask(json!({ "ask": "loop_stop", "conversation": conversation })).await;
        }
        if state["goal"]["state"] == "active" {
            let _ = ask(json!({ "ask": "goal_pause", "conversation": conversation })).await;
        }
    }
    if control.build.machines.has(conversation) {
        let sleep = json!({ "ask": "sleep", "conversation": conversation });
        let _ = machines::handle(control, sleep, Caller::App).await;
    }
}

async fn count_tokens(control: &Arc<RemoteControl>, account: &str, id: &str) -> Result<(), String> {
    let (swarm, parts, helpers) = {
        let db = store::open(control)?;
        (
            store::swarm(&db, account, id)?,
            store::parts(&db, account, id)?,
            store::helpers(&db, account, id)?,
        )
    };
    let chats: Vec<String> = std::iter::once(swarm.coordinator.clone())
        .chain(parts.iter().map(|part| part.conversation.clone()))
        .chain(
            helpers
                .iter()
                .map(|(_, conversation, _)| conversation.clone()),
        )
        .filter(|conversation| !conversation.is_empty())
        .collect();
    let mut used = HashMap::new();
    for conversation in chats {
        let asked = lock(&control.build.swarms.uncounted).remove(&conversation);
        if !asked && !control.turn_is_open(&conversation) {
            continue;
        }
        let ask = json!({ "ask": "state", "conversation": conversation });
        match chats::handle(control, ask, Caller::App).await {
            Ok(state) => {
                let tokens = state["spent"]["tokens"].as_u64().unwrap_or(0);
                used.insert(conversation, tokens);
            }
            Err(why) => {
                control.build.swarms.count_again(&conversation);
                tracing::warn!(%why, "what a chat of a swarm used couldn't be read");
            }
        }
    }
    if used.is_empty() {
        return Ok(());
    }
    let changed = store::change(control, |db| {
        let mut changed = false;
        let mut swarm = store::swarm(db, account, id)?;
        if let Some(tokens) = used.get(&swarm.coordinator) {
            if *tokens != swarm.coordinator_tokens {
                swarm.coordinator_tokens = *tokens;
                store::save_swarm(db, account, &swarm)?;
                changed = true;
            }
        }
        for mut part in store::parts(db, account, id)? {
            if let Some(tokens) = used
                .get(&part.conversation)
                .filter(|tokens| **tokens != part.tokens)
            {
                part.tokens = *tokens;
                store::save_part(db, account, id, &part)?;
                changed = true;
            }
        }
        for (_, conversation, before) in &helpers {
            if let Some(tokens) = used.get(conversation).filter(|tokens| *tokens != before) {
                store::save_helper_tokens(db, account, conversation, *tokens)?;
                changed = true;
            }
        }
        Ok(changed)
    })?;
    if changed {
        control.tell_swarm_changed(id);
    }
    Ok(())
}

/// Everything the swarm used: its coordinator since it began, its parts, and the agents those started themselves.
pub(super) fn tokens_used(
    db: &Connection,
    account: &str,
    swarm: &Swarm,
    parts: &[Part],
) -> Result<u64, String> {
    let helpers: u64 = store::helpers(db, account, &swarm.id)?
        .iter()
        .map(|(_, _, tokens)| *tokens)
        .sum();
    let of_parts: u64 = parts
        .iter()
        .map(|part| part.tokens.saturating_sub(part.tokens_before))
        .sum();
    Ok(swarm
        .coordinator_tokens
        .saturating_sub(swarm.coordinator_before)
        .saturating_add(of_parts)
        .saturating_add(helpers))
}

/// Pauses a swarm that used up its limit, and ends what still runs. Answers whether it did.
async fn keep_limit(control: &Arc<RemoteControl>, account: &str, id: &str) -> Result<bool, String> {
    let paused = store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        let Some(most) = swarm
            .setup
            .token_limit
            .filter(|_| swarm.state == SwarmState::Running)
        else {
            return Ok(None);
        };
        let parts = store::parts(db, account, id)?;
        if tokens_used(db, account, &swarm, &parts)? < most {
            return Ok(None);
        }
        swarm.state = SwarmState::Paused;
        swarm.at_limit = true;
        swarm.why = "It reached its token limit. Raise the limit to go on.".into();
        store::save_swarm(db, account, &swarm)?;
        Ok(Some((
            swarm.title,
            store::open_turns(db, account, id)?,
            parts,
        )))
    })?;
    let Some((title, turns, parts)) = paused else {
        return Ok(false);
    };
    for turn in turns.iter().filter(|turn| turn.state == TurnState::Given) {
        end_later(control, account, turn, "limit", false)?;
    }
    // A turn a chat took by itself or for its owner uses the same tokens.
    for part in parts {
        let given = turns
            .iter()
            .any(|turn| turn.state == TurnState::Given && turn.conversation == part.conversation);
        if !given && control.is_target_busy(&part.conversation) {
            let this = control.clone();
            control.runtime.spawn(async move {
                stop_answer(&this, &part.conversation, false).await;
            });
        }
    }
    notify(
        control,
        vec![needs_owner(
            format!("{} is paused", short(&title, 60)),
            "It reached its token limit. Raise the limit to go on.",
        )],
    );
    control.tell_swarm_changed(id);
    Ok(true)
}

/// What a chat still waits for by itself, so that the end of its turn isn't the end of its part.
async fn rests_on(control: &Arc<RemoteControl>, conversation: &str) -> Option<String> {
    let helped = !control.helpers.working_for(conversation).is_empty()
        || control
            .agent_runs
            .all()
            .iter()
            .any(|run| run.parent_session == conversation);
    if helped {
        return Some("Waits for agents it started.".into());
    }
    let ask = json!({ "ask": "state", "conversation": conversation });
    let state = chats::handle(control, ask, Caller::App).await.ok()?;
    let wait = state["waits"].as_array()?.first()?.clone();
    Some(match wait["kind"].as_str() {
        Some("time") => "Waits for a time it set.".into(),
        Some("command") => "Waits for a command it left running.".into(),
        _ => "Waits for another chat.".into(),
    })
}

async fn settle_ended(control: &Arc<RemoteControl>, account: &str, id: &str) -> Result<(), String> {
    let (turns, loose) = {
        let db = store::open(control)?;
        let turns = store::open_turns(&db, account, id)?;
        let loose: Vec<Part> = store::parts(&db, account, id)?
            .into_iter()
            .filter(|part| {
                part.look_again
                    && !turns.iter().any(|turn| turn.part == part.id)
                    && !control.is_target_busy(&part.conversation)
            })
            .collect();
        (turns, loose)
    };
    let mut changed = false;
    for turn in turns {
        if turn.state != TurnState::Ended {
            continue;
        }
        let rests = rests_on(control, &turn.conversation).await;
        let notices = store::change(control, |db| {
            let mut swarm = store::swarm(db, account, id)?;
            let mut notices = Vec::new();
            if turn.part == COORDINATOR {
                settle_coordinator(db, account, &mut swarm, &turn, &mut notices)?;
            } else if let Ok(mut part) = store::part(db, account, id, &turn.part) {
                settle_part(
                    db,
                    account,
                    &mut swarm,
                    &mut part,
                    &turn,
                    rests,
                    &mut notices,
                )?;
                store::save_part(db, account, id, &part)?;
            }
            store::save_swarm(db, account, &swarm)?;
            store::save_turn(
                db,
                account,
                &Turn {
                    state: TurnState::Over,
                    ..turn.clone()
                },
            )?;
            Ok(notices)
        })?;
        notify(control, notices);
        changed = true;
    }
    for part in loose {
        let rests = rests_on(control, &part.conversation).await;
        store::change(control, |db| {
            let mut swarm = store::swarm(db, account, id)?;
            let mut part = store::part(db, account, id, &part.id)?;
            part.look_again = false;
            let words = short(&control.build.swarms.heard.words(&part.conversation), 4_000);
            if part.reported.is_some()
                || matches!(part.state, PartState::Resting | PartState::Asking)
            {
                ended_well(db, account, &mut swarm, &mut part, &words, None, rests)?;
            }
            store::save_part(db, account, id, &part)
        })?;
        changed = true;
    }
    if changed {
        control.tell_swarm_changed(id);
    }
    Ok(())
}

fn settle_coordinator(
    db: &Connection,
    account: &str,
    swarm: &mut Swarm,
    turn: &Turn,
    notices: &mut Vec<Notice>,
) -> Result<(), String> {
    if turn.ending == "limit" && turn.result != "done" {
        return give_again(
            db,
            account,
            swarm,
            None,
            turn,
            "the swarm reached its token limit",
            0,
        );
    }
    match turn.result.as_str() {
        "done" => {
            swarm.coordinator_failures = 0;
            Ok(())
        }
        // The owner pressed Stop. It rests until they write to it.
        "stopped" => {
            swarm.coordinator_rests = true;
            Ok(())
        }
        "failed" => {
            let broke = turn.broke.clone().unwrap_or_default();
            swarm.coordinator_failures += 1;
            if broke.kind == "usage_limit" {
                swarm.coordinator_failures = 0;
                let until = until_reset(broke.reset_at);
                return give_again(
                    db,
                    account,
                    swarm,
                    None,
                    turn,
                    "its usage limit was reached",
                    until,
                );
            }
            let again_at = now() + backoff(swarm.coordinator_failures);
            give_again(db, account, swarm, None, turn, "its agent failed", again_at)?;
            if broke.kind == "owner" || swarm.coordinator_failures > MOST_FAILURES {
                swarm.coordinator_rests = true;
                notices.push(ask_owner(
                    db,
                    account,
                    swarm,
                    COORDINATOR,
                    &format!("The coordinator can't go on. {}", broke.message),
                    &[START_AGAIN],
                )?);
            }
            Ok(())
        }
        _ => give_again(
            db,
            account,
            swarm,
            None,
            turn,
            "Misty or this computer was stopped",
            0,
        ),
    }
}

fn until_reset(reset_at: Option<i64>) -> i64 {
    reset_at.map_or(now() + UNKNOWN_RESET, |at| (at + 60).max(now() + 60))
}

fn backoff(failures: u32) -> i64 {
    60 * (1 << failures.saturating_sub(1).min(5))
}

fn settle_part(
    db: &Connection,
    account: &str,
    swarm: &mut Swarm,
    part: &mut Part,
    turn: &Turn,
    rests: Option<String>,
    notices: &mut Vec<Notice>,
) -> Result<(), String> {
    part.look_again = false;
    if part.reported.is_some() || turn.result == "done" {
        return ended_well(db, account, swarm, part, &turn.words, turn.before, rests);
    }
    match (turn.ending.as_str(), turn.result.as_str()) {
        ("limit", _) => {
            part.state = PartState::Held;
            part.why = "The swarm reached its token limit.".into();
            let why = "the swarm reached its token limit";
            give_again(db, account, swarm, Some(part), turn, why, 0)
        }
        ("stuck", _) => step_in(db, account, swarm, part, turn, notices),
        (_, "stopped") => {
            part.state = PartState::Stopped;
            part.why = "You stopped it.".into();
            part.ended_at = Some(now());
            write_to(
                db,
                account,
                &swarm.id,
                COORDINATOR,
                "news",
                "Misty",
                format!(
                    "The owner stopped \"{}\" ({}). Don't start it again unless they ask for it.",
                    part.title, part.id
                ),
                WakeSources::default(),
            )
        }
        (_, "failed") => {
            let broke = turn.broke.clone().unwrap_or_default();
            if broke.kind == "usage_limit" {
                let until = until_reset(broke.reset_at);
                // Every chat with this agent would hit the same limit.
                swarm.holds.insert(part.engine.clone(), until);
                part.state = PartState::Held;
                part.why = "Its agent's usage limit was reached.".into();
                part.retry_at = until;
                let why = "its usage limit was reached";
                return give_again(db, account, swarm, Some(part), turn, why, until);
            }
            part.failures += 1;
            if broke.kind == "owner" || part.failures > MOST_FAILURES {
                let why = format!("Its agent can't go on. {}", broke.message);
                return give_up(db, account, swarm, part, &why, notices);
            }
            part.state = PartState::Held;
            part.why = short(&format!("Its agent failed. {}", broke.message), 300);
            part.retry_at = now() + backoff(part.failures);
            let at = part.retry_at;
            give_again(db, account, swarm, Some(part), turn, "its agent failed", at)
        }
        _ => {
            part.failures += 1;
            if part.failures > MOST_FAILURES {
                let why = "It was cut off again and again.";
                return give_up(db, account, swarm, part, why, notices);
            }
            part.state = PartState::Held;
            part.why = "It was cut off, and goes on by itself.".into();
            let why = "Misty or this computer was stopped";
            give_again(db, account, swarm, Some(part), turn, why, 0)
        }
    }
}

/// Only its owner can say how it goes on.
fn give_up(
    db: &Connection,
    account: &str,
    swarm: &Swarm,
    part: &mut Part,
    why: &str,
    notices: &mut Vec<Notice>,
) -> Result<(), String> {
    part.state = PartState::Failed;
    part.why = short(why, 300);
    part.ended_at = Some(now());
    notices.push(ask_owner(
        db,
        account,
        swarm,
        &part.id,
        &format!("\"{}\" stopped. {why}", part.title),
        &[START_AGAIN, LEAVE_OUT],
    )?);
    write_to(
        db,
        account,
        &swarm.id,
        COORDINATOR,
        "news",
        "Misty",
        format!(
            "\"{}\" ({}) stopped. {why} The owner was asked what to do with it.",
            part.title, part.id
        ),
        outside(&part.title, &part.sources),
    )
}

/// It went in circles or stood still. The first time the chat hears it, the second time the coordinator, and the third
/// time it ends and the owner decides.
fn step_in(
    db: &Connection,
    account: &str,
    swarm: &mut Swarm,
    part: &mut Part,
    turn: &Turn,
    notices: &mut Vec<Notice>,
) -> Result<(), String> {
    part.stuck += 1;
    let trouble = part.why.clone();
    match part.stuck {
        1 => {
            part.state = PartState::Queued;
            new_turn(
                db,
                account,
                swarm,
                Some(part),
                Turn {
                    facts: format!(
                        "Misty stopped your last turn. {trouble}\n\nLook at what you have so far and try another way. \
                         If you can't go on, ask the coordinator with swarm_ask, or report with swarm_report that you \
                         are blocked. What you were working on:\n\n{}",
                        turn.facts
                    ),
                    sources: turn.sources.clone(),
                    ..Turn::default()
                },
            )
        }
        2 => {
            part.state = PartState::Held;
            part.why = "It didn't get any further. The coordinator looks at it.".into();
            write_to(
                db,
                account,
                &swarm.id,
                COORDINATOR,
                "news",
                "Misty",
                format!(
                    "\"{}\" ({}) was stopped for the second time. {trouble}\nDecide how it goes on: write to it with \
                     swarm_message, change its work with swarm_plan, or stop it with swarm_stop. Its last words:\n{}",
                    part.title,
                    part.id,
                    short(&turn.words, 1_500)
                ),
                outside(&part.title, &part.sources),
            )
        }
        _ => give_up(db, account, swarm, part, &trouble, notices),
    }
}

/// A turn came to its end by itself. What that means depends on what the chat said and still waits for.
fn ended_well(
    db: &Connection,
    account: &str,
    swarm: &mut Swarm,
    part: &mut Part,
    words: &str,
    before: Option<PartState>,
    rests: Option<String>,
) -> Result<(), String> {
    part.failures = 0;
    part.why.clear();
    if let Some(report) = part.reported.take() {
        return finish_part(db, account, swarm, part, report);
    }
    let asked = store::open_questions(db, account, &swarm.id)?
        .into_iter()
        .find(|question| question.part == part.id);
    if let Some(asked) = asked {
        part.state = PartState::Asking;
        part.why = if asked.state == "owner" {
            "Waits for your decision.".into()
        } else {
            "Asked the coordinator.".into()
        };
        return Ok(());
    }
    if let Some(why) = rests {
        part.state = PartState::Resting;
        part.why = why;
        return Ok(());
    }
    if let Some(before) = before {
        part.state = before;
        return Ok(());
    }
    if store::has_mail(db, account, &swarm.id)?.contains(&part.id) {
        part.state = PartState::Queued;
        return Ok(());
    }
    if part.silent_ends == 0 {
        part.silent_ends = 1;
        part.state = PartState::Queued;
        return write_to(
            db,
            account,
            &swarm.id,
            &part.id,
            "news",
            "Misty",
            "Your last turn ended without a report. Go on if there is something left to do. When your part is done, or \
             you can't go on, call swarm_report. When you wait for a decision, call swarm_ask."
                .into(),
            WakeSources::default(),
        );
    }
    let report = Report {
        outcome: "blocked".into(),
        summary: short(words, 2_000),
        not_checked: "It ended twice without a report. These are its last words.".into(),
        at: now(),
    };
    finish_part(db, account, swarm, part, report)
}

fn finish_part(
    db: &Connection,
    account: &str,
    swarm: &Swarm,
    part: &mut Part,
    report: Report,
) -> Result<(), String> {
    let done = report.outcome == "done";
    part.state = if done {
        PartState::Done
    } else {
        PartState::Blocked
    };
    part.why = if done {
        String::new()
    } else {
        short(&report.summary, 300)
    };
    part.ended_at = Some(now());
    part.retry_at = 0;
    if done {
        part.silent_ends = 0;
        part.stuck = 0;
    }
    let left = if report.not_checked.is_empty() {
        String::new()
    } else {
        format!("\nNot checked: {}", report.not_checked)
    };
    let text = format!(
        "\"{}\" ({}) reports that it is {}.\n{}{left}",
        part.title,
        part.id,
        if done { "done" } else { "blocked" },
        report.summary
    );
    let sources = outside(&part.title, &part.sources);
    part.report = Some(report);
    write_to(
        db,
        account,
        &swarm.id,
        COORDINATOR,
        "report",
        &part.title,
        text,
        sources,
    )
}

/// Brings finished branches together, one at a time. Answers whether something is being joined.
fn join_next(control: &Arc<RemoteControl>, account: &str, id: &str) -> Result<bool, String> {
    let job = format!("join:{id}");
    if control.build.swarms.is_at_work(&job) {
        return Ok(true);
    }
    let next = store::parts(&store::open(control)?, account, id)?
        .into_iter()
        .find(|part| part.state == PartState::Done && !part.is_in() && part.retry_at <= now());
    let Some(part) = next else {
        return Ok(false);
    };
    if !control.build.swarms.begin(&job) {
        return Ok(true);
    }
    let working = Job {
        control: control.clone(),
        name: job,
    };
    let (account, id) = (account.to_owned(), id.to_owned());
    control.runtime.spawn(async move {
        if let Err(why) = join_part(&working.control, &account, &id, &part.id).await {
            tracing::warn!(%why, "a part of a swarm couldn't be joined");
        }
        working.control.tell_swarm_changed(&id);
        drop(working);
    });
    Ok(true)
}

/// Joins one finished part. A conflict goes back to the chat that made it.
pub(super) async fn join_part(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    part_id: &str,
) -> Result<(), String> {
    let (swarm, mut part) = {
        let db = store::open(control)?;
        (
            store::swarm(&db, account, id)?,
            store::part(&db, account, id, part_id)?,
        )
    };
    let (of, it) = (swarm.clone(), part.clone());
    let without_git = control.build.machines.has(&part.conversation);
    let joined = join::blocking(move || {
        let head = join::tip(&it)?;
        let it = Part {
            head: head.clone(),
            ..it
        };
        let joined = join::join(&of, &it)?;
        if without_git && matches!(joined, join::Joined::Conflict(_)) {
            join::leave_conflict(&of, &it)?;
        }
        Ok((head, joined))
    })
    .await;
    store::change(control, |db| {
        // It may have been told to go on meanwhile.
        part = store::part(db, account, id, part_id)?;
        if part.state != PartState::Done {
            return Ok(());
        }
        match joined {
            Ok((head, join::Joined::Done { strayed })) => {
                if !strayed.is_empty() && strayed != part.strayed {
                    write_to(
                        db,
                        account,
                        id,
                        COORDINATOR,
                        "news",
                        "Misty",
                        format!(
                            "\"{}\" ({}) also changed files that weren't its own: {}. They are joined. Look whether \
                             that is right.",
                            part.title,
                            part.id,
                            short(&strayed.join(", "), 1_500)
                        ),
                        outside(&part.title, &part.sources),
                    )?;
                }
                part.head.clone_from(&head);
                part.joined = head;
                part.strayed = strayed;
                part.failures = 0;
                part.why.clear();
            }
            Ok((_, join::Joined::Conflict(files))) => {
                part.conflicts += 1;
                let files = short(&files.join(", "), 2_000);
                if part.conflicts > MOST_CONFLICTS {
                    part.state = PartState::Blocked;
                    part.why = "Its branch keeps getting in conflict with the others.".into();
                    write_to(
                        db,
                        account,
                        id,
                        COORDINATOR,
                        "news",
                        "Misty",
                        format!(
                            "The branch of \"{}\" ({}) still doesn't fit after {MOST_CONFLICTS} tries. Conflicts in: \
                             {files}. Decide who changes what, and change the plan.",
                            part.title, part.id
                        ),
                        outside(&part.title, &part.sources),
                    )?;
                } else {
                    part.state = PartState::Queued;
                    part.why = "Its branch has conflicts with the others.".into();
                    write_to(
                        db,
                        account,
                        id,
                        &part.id,
                        "conflict",
                        "Misty",
                        if without_git {
                            format!(
                                "What you did doesn't fit with what others finished. Misty put both versions into \
                                 these files of yours, with the conflicts marked: {files}.\nSolve them so that both \
                                 sides keep what they are for, take the marks out, check it, and report again."
                            )
                        } else {
                            format!(
                                "Your branch {} doesn't fit with what others finished. Conflicts in: {files}.\nMerge \
                                 the local branch {} into yours in your own checkout, solve the conflicts so that \
                                 both sides keep what they are for, check it, commit, and report again.",
                                part.branch, swarm.branch
                            )
                        },
                        WakeSources::default(),
                    )?;
                }
            }
            Err(why) => {
                part.failures += 1;
                part.why = short(&format!("It isn't joined yet. {why}"), 300);
                part.retry_at = now() + backoff(part.failures);
                if part.failures >= 3 {
                    part.state = PartState::Blocked;
                    write_to(
                        db,
                        account,
                        id,
                        COORDINATOR,
                        "news",
                        "Misty",
                        format!(
                            "The branch of \"{}\" ({}) couldn't be joined: {why}\nWhen the cause is gone, call \
                             swarm_integrate to try it again. If only the owner can put it right, tell them.",
                            part.title, part.id
                        ),
                        WakeSources::default(),
                    )?;
                }
            }
        }
        store::save_part(db, account, id, &part)
    })
}

/// How many agents a chat started that still work. One can be known in two places, and counts once.
fn helpers_of(control: &RemoteControl, conversation: &str) -> usize {
    if conversation.is_empty() {
        return 0;
    }
    let mut runs: HashSet<String> = control
        .helpers
        .working_for(conversation)
        .into_iter()
        .map(|helper| helper.id)
        .collect();
    runs.extend(
        control
            .agent_runs
            .all()
            .into_iter()
            .filter(|run| run.parent_session == conversation)
            .map(|run| run.run_id),
    );
    runs.len()
}

/// How many of the swarm's places are taken.
pub(super) fn places_taken(
    control: &RemoteControl,
    swarm: &Swarm,
    parts: &[Part],
    turns: &[Turn],
) -> usize {
    let working = parts
        .iter()
        .filter(|part| {
            part.state == PartState::Preparing
                || turns
                    .iter()
                    .any(|turn| turn.part == part.id && turn.state == TurnState::Given)
                || (!part.conversation.is_empty() && control.is_target_busy(&part.conversation))
        })
        .count();
    let helpers: usize = parts
        .iter()
        .map(|part| helpers_of(control, &part.conversation))
        .sum();
    // Agents can start agents too, and those work for the swarm just the same.
    let below: usize = control
        .build
        .swarms
        .heard
        .helpers_of(&swarm.id)
        .iter()
        .map(|helper| helpers_of(control, helper))
        .sum();
    working + helpers + below + helpers_of(control, &swarm.coordinator)
}

fn learn_limits(
    control: &RemoteControl,
    account: &str,
    id: &str,
    held: &mut HashMap<String, Held>,
    free: &mut HashMap<String, usize>,
) -> Result<(), String> {
    let db = store::open(control)?;
    let swarm = store::swarm(&db, account, id)?;
    let parts = store::parts(&db, account, id)?;
    let turns = store::open_turns(&db, account, id)?;
    let left = swarm
        .setup
        .max_running
        .saturating_sub(places_taken(control, &swarm, &parts, &turns));
    let runs = swarm.state == SwarmState::Running;
    free.insert(swarm.id.clone(), if runs { left } else { 0 });
    if swarm.at_limit {
        let limit = Held {
            why: "This swarm reached its token limit. Raise the limit to go on.".into(),
            also_its_owner: true,
        };
        held.insert(swarm.coordinator.clone(), limit.clone());
        for part in &parts {
            held.insert(part.conversation.clone(), limit.clone());
        }
        return Ok(());
    }
    for part in &parts {
        let has_a_place = turns
            .iter()
            .any(|turn| turn.part == part.id && turn.state == TurnState::Given);
        let why = match swarm.state {
            SwarmState::Stopped if !part.let_go => "This swarm was stopped.",
            SwarmState::Paused if !part.let_go => "This swarm is paused.",
            SwarmState::Running if left == 0 && !has_a_place => {
                "All places of this swarm are taken."
            }
            _ => continue,
        };
        held.insert(
            part.conversation.clone(),
            Held {
                why: why.to_owned(),
                also_its_owner: false,
            },
        );
    }
    Ok(())
}

/// Opens the turns that something came in for, starts parts that can start, and gives what there is a place for.
fn give_next(control: &Arc<RemoteControl>, account: &str, id: &str) -> Result<bool, String> {
    let coordinator_busy = {
        let swarm = store::swarm(&store::open(control)?, account, id)?;
        control.is_target_busy(&swarm.coordinator)
    };
    let (swarm, parts, turns) = store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        let mut parts = store::parts(db, account, id)?;
        open_turns_for_mail(control, db, account, &mut swarm, &mut parts)?;
        tell_when_idle(db, account, &mut swarm, &parts, coordinator_busy)?;
        store::save_swarm(db, account, &swarm)?;
        let turns = store::open_turns(db, account, id)?;
        Ok((swarm, parts, turns))
    })?;
    let mut free = swarm
        .setup
        .max_running
        .saturating_sub(places_taken(control, &swarm, &parts, &turns));
    let on_hold = |engine: &str| swarm.holds.get(engine).is_some_and(|until| *until > now());
    let mut changed = false;
    for turn in turns.iter().filter(|turn| turn.state == TurnState::ToGive) {
        if turn.not_before > now() {
            continue;
        }
        if turn.part == COORDINATOR {
            if !swarm.coordinator_rests {
                give(control, account, &swarm, None, turn)?;
                changed = true;
            }
            continue;
        }
        let Some(part) = parts.iter().find(|part| part.id == turn.part) else {
            continue;
        };
        // A part that was just prepared has its place already, and so has one that answers its owner.
        let has_a_place =
            part.state == PartState::Preparing || control.is_target_busy(&part.conversation);
        if on_hold(&part.engine) || (!has_a_place && free == 0) {
            continue;
        }
        if !has_a_place {
            free -= 1;
        }
        give(control, account, &swarm, Some(part), turn)?;
        changed = true;
    }
    for part in &parts {
        let can_start = part.state == PartState::Queued
            && !part.started
            && part.retry_at <= now()
            && !turns.iter().any(|turn| turn.part == part.id);
        if !can_start || free == 0 || on_hold(&part.engine) {
            continue;
        }
        if start_preparing(control, account, id, &part.id)? {
            free -= 1;
            changed = true;
        }
    }
    if changed {
        control.tell_swarm_changed(id);
    }
    Ok(!turns.is_empty()
        || parts.iter().any(|part| {
            matches!(
                part.state,
                PartState::Queued | PartState::Preparing | PartState::Working | PartState::Resting
            )
        }))
}

fn open_turns_for_mail(
    control: &RemoteControl,
    db: &Connection,
    account: &str,
    swarm: &mut Swarm,
    parts: &mut [Part],
) -> Result<(), String> {
    let written_to = store::has_mail(db, account, &swarm.id)?;
    let open: HashSet<String> = store::open_turns(db, account, &swarm.id)?
        .into_iter()
        .map(|turn| turn.part)
        .collect();
    let there: HashSet<String> = parts
        .iter()
        .filter(|part| part.is_in())
        .map(|part| part.id.clone())
        .collect();
    let everyone = parts.to_vec();
    for part in parts {
        let mut changed = false;
        if part.state == PartState::Waiting && part.depends_on.iter().all(|on| there.contains(on)) {
            part.state = PartState::Queued;
            part.why.clear();
            changed = true;
        }
        let preparing = format!("prepare:{}:{}", swarm.id, part.id);
        if part.state == PartState::Preparing
            && !open.contains(&part.id)
            && !control.build.swarms.is_at_work(&preparing)
        {
            // This program was stopped while it prepared it. Making it again finds what is there.
            part.state = PartState::Queued;
            changed = true;
        }
        let answers = part.started
            && written_to.contains(&part.id)
            && !open.contains(&part.id)
            && part.state != PartState::Stopped
            && part.state != PartState::Failed;
        if answers {
            let mail = store::mail_for(db, account, &swarm.id, &part.id)?;
            let only_words = mail.iter().all(|mail| mail.kind == "message");
            let before = Some(part.state).filter(|state| only_words && state.over());
            let (facts, sources) = letter(db, account, swarm, part, &mail)?;
            part.state = PartState::Queued;
            part.why.clear();
            part.notes_seen = now();
            new_turn(
                db,
                account,
                swarm,
                Some(&mut *part),
                Turn {
                    facts,
                    sources,
                    before,
                    ..Turn::default()
                },
            )?;
            let turn = format!("{}:{}:{}:{}", swarm.id, part.id, part.created_at, part.step);
            let ids: Vec<i64> = mail.iter().map(|mail| mail.id).collect();
            store::mail_in(db, account, &turn, &ids)?;
            changed = true;
        }
        if changed {
            store::save_part(db, account, &swarm.id, part)?;
        }
    }
    if written_to.contains(COORDINATOR) && !open.contains(COORDINATOR) {
        let mail = store::mail_for(db, account, &swarm.id, COORDINATOR)?;
        let (facts, sources) = news(swarm, &everyone, &mail);
        new_turn(
            db,
            account,
            swarm,
            None,
            Turn {
                facts,
                sources,
                ..Turn::default()
            },
        )?;
        let turn = format!("{}:{COORDINATOR}:{}", swarm.id, swarm.coordinator_step);
        let ids: Vec<i64> = mail.iter().map(|mail| mail.id).collect();
        store::mail_in(db, account, &turn, &ids)?;
    }
    Ok(())
}

/// When nothing runs any more and the coordinator didn't finish, it hears that once. After that it is up to the owner.
fn tell_when_idle(
    db: &Connection,
    account: &str,
    swarm: &mut Swarm,
    parts: &[Part],
    coordinator_busy: bool,
) -> Result<(), String> {
    let quiet = !parts.is_empty()
        && !swarm.told_idle
        && !swarm.coordinator_rests
        && !coordinator_busy
        && parts.iter().all(|part| {
            part.state == PartState::Waiting
                || (part.state.over() && (part.state != PartState::Done || part.is_in()))
        })
        && parts.iter().any(|part| part.state != PartState::Idle)
        && store::open_turns(db, account, &swarm.id)?.is_empty()
        && store::has_mail(db, account, &swarm.id)?.is_empty()
        && store::open_questions(db, account, &swarm.id)?.is_empty();
    if !quiet {
        return Ok(());
    }
    swarm.told_idle = true;
    write_to(
        db,
        account,
        &swarm.id,
        COORDINATOR,
        "news",
        "Misty",
        "Nothing runs in the swarm now, and nothing can start. If the goal is reached, join and check the result with \
         swarm_integrate and end with swarm_finish. If not, change the plan. If you need the owner, ask them in your \
         answer."
            .into(),
        WakeSources::default(),
    )
}

fn describe(mail: &Mail) -> String {
    match mail.kind.as_str() {
        "work" => format!("New work from the coordinator:\n{}", mail.text),
        "message" => format!("A message from {}:\n{}", mail.from, mail.text),
        "answer" => format!("The answer from {}:\n{}", mail.from, mail.text),
        "question" => format!("A question from {}:\n{}", mail.from, mail.text),
        _ => mail.text.clone(),
    }
}

/// What a part gets when something came in for it.
fn letter(
    db: &Connection,
    account: &str,
    swarm: &Swarm,
    part: &Part,
    mail: &[Mail],
) -> Result<(String, WakeSources), String> {
    let mut sources = part.sources.clone();
    let mut text = String::new();
    for mail in mail {
        sources.merge(&mail.sources);
        text.push_str(&describe(mail));
        text.push_str("\n\n");
    }
    let new: Vec<store::Note> = store::notes(db, account, &swarm.id)?
        .into_iter()
        .filter(|note| note.updated_at > part.notes_seen)
        .collect();
    if !new.is_empty() {
        text.push_str("New or changed notes and rules of the swarm:\n");
        for note in &new {
            sources.merge(&note.sources);
            text.push_str(&format!("- {}: {}\n", note.kind, short(&note.text, 600)));
        }
        text.push('\n');
    }
    text.push_str(&format!(
        "Your part is \"{}\" ({}). When it is done again, report with swarm_report.",
        part.title, part.id
    ));
    Ok((short(&text, MOST_FACTS), sources))
}

/// What the coordinator gets when something happened.
fn news(swarm: &Swarm, parts: &[Part], mail: &[Mail]) -> (String, WakeSources) {
    let mut sources = WakeSources::default();
    let mut text = String::new();
    let each = (10_000 / mail.len().max(1)).max(300);
    for mail in mail {
        sources.merge(&mail.sources);
        text.push_str(&short(&describe(mail), each));
        text.push_str("\n\n");
    }
    text.push_str("Where the parts stand:\n");
    for part in parts {
        text.push_str(&format!(
            "- {} \"{}\": {}{}\n",
            part.id,
            short(&part.title, 60),
            part.state.word(),
            if part.state == PartState::Done && !part.branch.is_empty() {
                if part.is_in() {
                    ", joined"
                } else {
                    ", not joined yet"
                }
            } else {
                ""
            }
        ));
    }
    text.push_str(&format!(
        "\nThe swarm's own branch is {}. swarm_read shows everything.",
        swarm.branch
    ));
    (short(&text, MOST_FACTS), sources)
}

/// Everything a part needs to begin.
fn briefing(
    db: &Connection,
    account: &str,
    swarm: &Swarm,
    part: &Part,
    parts: &[Part],
    note: &str,
    mail: &[Mail],
) -> Result<(String, WakeSources), String> {
    let mut sources = part.sources.clone();
    let mut text = format!(
        "The goal of the swarm \"{}\":\n{}\n\nYour part, \"{}\" ({}):\n{}\n\n",
        swarm.title,
        short(&swarm.goal, 1_800),
        part.title,
        part.id,
        short(&part.work, 7_000),
    );
    text.push_str(&if part.files.is_empty() {
        "Nobody gave you files of your own. Before you change one that another part owns, ask that chat.\n".to_owned()
    } else {
        format!("The files that are yours: {}\n", part.files.join(", "))
    });
    text.push_str(&format!(
        "Your checkout: {}\nYour branch: {}\n",
        part.checkout, part.branch
    ));
    if !note.is_empty() {
        text.push_str(note);
        text.push('\n');
    }
    let notes = store::notes(db, account, &swarm.id)?;
    if !notes.is_empty() {
        text.push_str("\nShared notes and rules:\n");
        for note in &notes {
            sources.merge(&note.sources);
            text.push_str(&format!("- {}: {}\n", note.kind, short(&note.text, 400)));
        }
    }
    let others: Vec<&Part> = parts.iter().filter(|other| other.id != part.id).collect();
    if !others.is_empty() {
        text.push_str("\nWhat the others do:\n");
        for other in others {
            let files = if other.files.is_empty() {
                String::new()
            } else {
                format!(", owns {}", short(&other.files.join(", "), 160))
            };
            text.push_str(&format!(
                "- {} \"{}\" ({}){files}\n",
                other.id,
                short(&other.title, 70),
                other.state.word()
            ));
        }
    }
    for mail in mail {
        sources.merge(&mail.sources);
        text.push('\n');
        text.push_str(&describe(mail));
        text.push('\n');
    }
    Ok((short(&text, MOST_FACTS), sources))
}

fn mode_word(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Ask => "ask",
        PermissionMode::ApprovedAhead => "approved_ahead",
        PermissionMode::Bypass => "bypass",
    }
}

/// Gives a turn that is written down. The wake queue knows its key, so giving it twice starts it once.
fn give(
    control: &Arc<RemoteControl>,
    account: &str,
    swarm: &Swarm,
    part: Option<&Part>,
    turn: &Turn,
) -> Result<(), String> {
    let given = try_give(control, swarm, part, turn);
    store::change(control, |db| {
        let Some(mut kept) = store::turn(db, account, &turn.id)? else {
            return Ok(());
        };
        let mut part = match part {
            Some(part) => Some(store::part(db, account, &swarm.id, &part.id)?),
            None => None,
        };
        match &given {
            Ok(()) => {
                if kept.state == TurnState::ToGive {
                    kept.state = TurnState::Given;
                }
                kept.given_at = now();
                if let Some(part) = &mut part {
                    part.state = PartState::Working;
                    part.why.clear();
                    part.started = true;
                    part.started_at = part.started_at.or(Some(now()));
                    part.ended_at = None;
                }
            }
            Err(why) => {
                kept.not_before = now() + 60;
                if let Some(part) = &mut part {
                    part.state = PartState::Held;
                    part.why = short(why, 300);
                    part.retry_at = kept.not_before;
                }
            }
        }
        if let Some(part) = &part {
            store::save_part(db, account, &swarm.id, part)?;
        }
        store::save_turn(db, account, &kept)
    })
}

fn try_give(
    control: &Arc<RemoteControl>,
    swarm: &Swarm,
    part: Option<&Part>,
    turn: &Turn,
) -> Result<(), String> {
    // The chat's own limit counts as well as the swarm's.
    chats::may_take_turn(control, &turn.conversation)?;
    control.build.swarms.heard.forget(&turn.conversation);
    // It has a place now, so what the last look said about it no longer holds.
    lock(&control.build.swarms.held).remove(&turn.conversation);
    let facts = if turn.cut.is_empty() {
        turn.facts.clone()
    } else {
        format!(
            "Your last turn was cut off, because {}. Some of the work below may be done already. Look at your checkout, \
             its commits and swarm_read first, and don't do again what is done.\n\n{}",
            turn.cut, turn.facts
        )
    };
    let Some(part) = part else {
        return control
            .give_turn(OwnTurn {
                conversation: turn.conversation.clone(),
                kind: WakeKind::SwarmNews,
                key: turn.id.clone(),
                facts,
                sources: turn.sources.clone(),
            })
            .map(drop);
    };
    let above = control
        .wakes
        .load_chat_wake_context(&swarm.coordinator)?
        .ok_or(
            "Send the coordinator a message first, so that Misty knows what its chats may do.",
        )?;
    let most = parse_mode(&above.mode);
    if part.started || part.joined_chat {
        // The owner can have made the coordinator stricter since the chat began.
        if let Some(mut own) = control.wakes.load_chat_wake_context(&part.conversation)? {
            let mode = parse_mode(&own.mode).stricter(most);
            if mode != parse_mode(&own.mode) {
                own.mode = mode_word(mode).to_owned();
                control.wakes.save_chat_wake_context(&own)?;
            }
        }
        return control
            .give_turn(OwnTurn {
                conversation: turn.conversation.clone(),
                kind: WakeKind::SwarmWork,
                key: turn.id.clone(),
                facts,
                sources: turn.sources.clone(),
            })
            .map(drop);
    }
    if !Path::new(&part.checkout).is_dir() {
        return Err(format!("{} isn't there any more.", part.checkout));
    }
    let commits = if on_own_computers(control, swarm) {
        WITHOUT_GIT
    } else {
        WITH_GIT
    };
    let instructions = [HOW, commits, swarm.setup.instructions.trim()]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    let chat = NewChat {
        id: part.conversation.clone(),
        title: part.title.clone(),
        engine: part.engine.clone(),
        model: part.model.clone(),
        effort: swarm.setup.effort.clone(),
        mode: mode_word(most).to_owned(),
        folder: swarm.folder.clone(),
        checkout: part.checkout.clone(),
        branch: part.branch.clone(),
        base_branch: swarm.branch.clone(),
        parent: swarm.coordinator.clone(),
        started_by: StartedBy::Swarm,
        instructions,
        space_ids: above.space_ids,
    };
    control.start_build_chat(
        &chat,
        WakeKind::SwarmWork,
        &turn.id,
        &facts,
        turn.sources.clone(),
    )
}

/// Makes a part's checkout, and its own computer when the swarm has those. Answers whether it began.
fn start_preparing(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    part_id: &str,
) -> Result<bool, String> {
    let name = format!("prepare:{id}:{part_id}");
    if !control.build.swarms.begin(&name) {
        return Ok(false);
    }
    let working = Job {
        control: control.clone(),
        name,
    };
    store::change(control, |db| {
        let mut part = store::part(db, account, id, part_id)?;
        part.state = PartState::Preparing;
        part.why = "Getting its folder ready.".into();
        store::save_part(db, account, id, &part)
    })?;
    let (account, id, part_id) = (account.to_owned(), id.to_owned(), part_id.to_owned());
    control.runtime.spawn(async move {
        let control = &working.control;
        if let Err(why) = prepare(control, &account, &id, &part_id).await {
            if let Err(why) = not_ready(control, &account, &id, &part_id, &why) {
                tracing::warn!(%why, "why a part couldn't start couldn't be kept");
            }
        }
        control.tell_swarm_changed(&id);
        drop(working);
    });
    Ok(true)
}

async fn prepare(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    part_id: &str,
) -> Result<(), String> {
    let (swarm, part) = {
        let db = store::open(control)?;
        (
            store::swarm(&db, account, id)?,
            store::part(&db, account, id, part_id)?,
        )
    };
    let own_computers = on_own_computers(control, &swarm);
    let (of, branch) = (swarm.clone(), part.branch.clone());
    let (made, own) = join::blocking(move || {
        let made = join::make_checkout(&of, &branch, own_computers)?;
        Ok((made, join::own_checkout(&of)?))
    })
    .await?;
    let part = store::change(control, |db| {
        let mut part = store::part(db, account, id, part_id)?;
        part.checkout.clone_from(&made.checkout);
        part.base.clone_from(&made.base);
        store::save_part(db, account, id, &part)?;
        let mut swarm = store::swarm(db, account, id)?;
        swarm.checkout = own.to_string_lossy().into_owned();
        store::save_swarm(db, account, &swarm)?;
        Ok(part)
    })?;
    if own_computers {
        let said = |why: &str| {
            let kept = store::change(control, |db| {
                let mut part = store::part(db, account, id, part_id)?;
                if part.state == PartState::Preparing && part.why != why {
                    part.why = short(why, 300);
                    store::save_part(db, account, id, &part)?;
                }
                let runs = store::swarm(db, account, id)?.state == SwarmState::Running;
                Ok(runs && part.state == PartState::Preparing)
            });
            control.tell_swarm_changed(id);
            kept.unwrap_or(false)
        };
        join::start_machine(control, &swarm, &part, said).await?;
    }
    store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        let mut part = store::part(db, account, id, part_id)?;
        if part.state != PartState::Preparing {
            return Ok(());
        }
        let parts = store::parts(db, account, id)?;
        let mail = store::mail_for(db, account, id, part_id)?;
        let (facts, sources) = briefing(db, account, &swarm, &part, &parts, &made.note, &mail)?;
        part.notes_seen = now();
        part.failures = 0;
        new_turn(
            db,
            account,
            &mut swarm,
            Some(&mut part),
            Turn {
                facts,
                sources,
                ..Turn::default()
            },
        )?;
        let ids: Vec<i64> = mail.iter().map(|mail| mail.id).collect();
        let turn = format!("{}:{}:{}:{}", id, part.id, part.created_at, part.step);
        store::mail_in(db, account, &turn, &ids)?;
        store::save_part(db, account, id, &part)
    })
}

/// A part that couldn't be prepared waits and says why. It never starts somewhere else instead.
fn not_ready(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    part_id: &str,
    why: &str,
) -> Result<(), String> {
    let notices = store::change(control, |db| {
        let swarm = store::swarm(db, account, id)?;
        let mut part = store::part(db, account, id, part_id)?;
        let mut notices = Vec::new();
        if part.state != PartState::Preparing {
            return Ok(notices);
        }
        part.failures += 1;
        if on_own_computers(control, &swarm) {
            part.state = PartState::Queued;
            part.why = short(why, 300);
            part.retry_at = now() + MACHINE_AGAIN;
        } else if part.failures >= 3 {
            let why = format!("Its folder couldn't be made ready. {why}");
            give_up(db, account, &swarm, &mut part, &why, &mut notices)?;
        } else {
            part.state = PartState::Queued;
            part.why = short(why, 300);
            part.retry_at = now() + 60;
        }
        store::save_part(db, account, id, &part)?;
        Ok(notices)
    })?;
    notify(control, notices);
    Ok(())
}

fn close_turns_of(
    db: &Connection,
    account: &str,
    id: &str,
    is_meant: impl Fn(&Turn) -> bool,
) -> Result<Vec<Turn>, String> {
    let mut closed = Vec::new();
    for turn in store::open_turns(db, account, id)? {
        if is_meant(&turn) {
            store::save_turn(
                db,
                account,
                &Turn {
                    state: TurnState::Over,
                    ending: "stopped".into(),
                    ..turn.clone()
                },
            )?;
            closed.push(turn);
        }
    }
    Ok(closed)
}

fn close_questions_of(
    db: &Connection,
    account: &str,
    id: &str,
    is_meant: impl Fn(&Question) -> bool,
) -> Result<(), String> {
    for mut question in store::open_questions(db, account, id)? {
        if is_meant(&question) {
            question.state = "closed".into();
            question.answered_at = Some(now());
            store::save_question(db, account, &question)?;
        }
    }
    Ok(())
}

/// Stops one part and everything it started. It is written down first, so it holds also when this program ends now.
pub(super) async fn stop_part(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    part_id: &str,
    why: &str,
) -> Result<(), String> {
    let (conversation, turns) = store::change(control, |db| {
        let mut part = store::part(db, account, id, part_id)?;
        part.state = PartState::Stopped;
        part.why = why.to_owned();
        part.with_swarm = false;
        part.reported = None;
        part.ended_at = Some(now());
        store::save_part(db, account, id, &part)?;
        close_questions_of(db, account, id, |question| question.part == part_id)?;
        let turns = close_turns_of(db, account, id, |turn| turn.part == part_id)?;
        Ok((part.conversation, turns))
    })?;
    for turn in &turns {
        let _ = control.wakes.stop_family(&turn.family, "swarm_stopped");
    }
    if !conversation.is_empty() {
        stop_all_of(control, &conversation).await;
    }
    control.build.swarms.poke();
    control.tell_swarm_changed(id);
    Ok(())
}

/// Stops the whole swarm: every chat that works, everything in line, and every agent one of them started.
pub(super) async fn stop_swarm(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
) -> Result<(), String> {
    let (coordinator, chats, turns) = store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        swarm.state = SwarmState::Stopped;
        swarm.at_limit = false;
        swarm.why = "You stopped it.".into();
        swarm.ended_at = Some(now());
        store::save_swarm(db, account, &swarm)?;
        let turns = close_turns_of(db, account, id, |_| true)?;
        store::drop_mail(db, account, id)?;
        close_questions_of(db, account, id, |_| true)?;
        let mut chats = Vec::new();
        for mut part in store::parts(db, account, id)? {
            if part.started || part.joined_chat {
                chats.push(part.conversation.clone());
            }
            if !part.state.over() {
                part.with_swarm = true;
                part.state = PartState::Stopped;
                part.why = "The swarm was stopped.".into();
                part.reported = None;
                part.ended_at = Some(now());
            }
            part.let_go = false;
            store::save_part(db, account, id, &part)?;
        }
        Ok((swarm.coordinator, chats, turns))
    })?;
    // Nothing of it can start from here on, also not in the moment before the loop looks again.
    {
        let mut held = lock(&control.build.swarms.held);
        for chat in &chats {
            held.insert(
                chat.clone(),
                Held {
                    why: "This swarm was stopped.".into(),
                    also_its_owner: false,
                },
            );
        }
        lock(&control.build.swarms.free).insert(id.to_owned(), 0);
    }
    for turn in &turns {
        let _ = control.wakes.stop_family(&turn.family, "swarm_stopped");
    }
    let coordinator_worked_for_it = turns
        .iter()
        .any(|turn| turn.part == COORDINATOR && turn.state == TurnState::Given);
    let stopping = chats.iter().map(|chat| stop_all_of(control, chat));
    futures_util::future::join_all(stopping).await;
    if coordinator_worked_for_it {
        stop_answer(control, &coordinator, false).await;
    }
    if let Ok(swarm) = store::open(control).and_then(|db| store::swarm(&db, account, id)) {
        let_go_of_result_machine(control, &swarm);
    }
    control.tell_swarm_changed(id);
    control.build.swarms.poke();
    Ok(())
}

/// Takes away the small computer where the joined files were checked. The files themselves stay in the swarm's folder.
pub(super) fn let_go_of_result_machine(control: &Arc<RemoteControl>, swarm: &Swarm) {
    let conversation = join::result_machine(swarm);
    if !on_own_computers(control, swarm) || !control.build.machines.has(&conversation) {
        return;
    }
    let this = control.clone();
    control.runtime.spawn(async move {
        let remove = json!({ "ask": "remove", "conversation": conversation, "sure": true });
        if let Err(why) = machines::handle(&this, remove, Caller::App).await {
            tracing::warn!(%why, "a swarm's small computer couldn't be taken away");
        }
    });
}

/// Lets a paused or stopped swarm go on where it was.
pub(super) fn go_on(control: &Arc<RemoteControl>, account: &str, id: &str) -> Result<(), String> {
    store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        let parts = store::parts(db, account, id)?;
        if let Some(most) = swarm.setup.token_limit {
            if tokens_used(db, account, &swarm, &parts)? >= most {
                return Err("This swarm reached its token limit. Raise the limit first.".into());
            }
        }
        swarm.state = SwarmState::Running;
        swarm.at_limit = false;
        swarm.why.clear();
        swarm.ended_at = None;
        swarm.coordinator_rests = false;
        swarm.told_idle = false;
        store::save_swarm(db, account, &swarm)?;
        for mut part in parts {
            if !part.with_swarm {
                continue;
            }
            part.with_swarm = false;
            part.let_go = false;
            start_part_again(db, account, id, &mut part, "The swarm goes on.")?;
        }
        Ok(())
    })?;
    lock(&control.build.swarms.held).clear();
    control.build.swarms.poke();
    control.tell_swarm_changed(id);
    Ok(())
}

/// Puts a part back in line. One that worked before hears why and goes on from what it has.
pub(super) fn start_part_again(
    db: &Connection,
    account: &str,
    id: &str,
    part: &mut Part,
    why: &str,
) -> Result<(), String> {
    part.reported = None;
    part.failures = 0;
    part.silent_ends = 0;
    part.retry_at = 0;
    part.ended_at = None;
    part.why.clear();
    if part.started {
        part.state = PartState::Queued;
        let sources = part.sources.clone();
        write_to(
            db,
            account,
            id,
            &part.id,
            "work",
            "the coordinator",
            format!(
                "{why} Look at your checkout and its commits first, and don't do again what is done. Your work:\n{}",
                part.work
            ),
            sources,
        )?;
    } else {
        part.state = PartState::Waiting;
    }
    store::save_part(db, account, id, part)
}

/// Reminds the owner once of what still waits for them. That it did is kept, so a restart doesn't do it again.
fn remind(control: &Arc<RemoteControl>, account: &str) -> Result<(), String> {
    let due = store::owner_questions(&store::open(control)?, account)?
        .into_iter()
        .any(|question| is_due(&question));
    if !due {
        return Ok(());
    }
    let notices = store::change(control, |db| {
        let mut notices = Vec::new();
        for mut question in store::owner_questions(db, account)? {
            if !is_due(&question) {
                continue;
            }
            question.reminded_at = Some(now());
            store::save_question(db, account, &question)?;
            if let Ok(swarm) = store::swarm(db, account, &question.swarm) {
                notices.push(needs_owner(
                    format!("{} still waits for you", short(&swarm.title, 60)),
                    &question.text,
                ));
            }
        }
        Ok(notices)
    })?;
    notify(control, notices);
    Ok(())
}

fn is_due(question: &Question) -> bool {
    question.reminded_at.is_none()
        && question
            .owner_since
            .is_some_and(|since| now() - since >= REMIND_AFTER)
}
