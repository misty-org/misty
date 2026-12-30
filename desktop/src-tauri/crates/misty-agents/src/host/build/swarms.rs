//! Swarms: one coordinator and the chats that work for it. The coordinator is an ordinary chat that plans; Misty itself
//! starts the others, keeps the limits, joins their branches and brings each of them what it waits for. All of it is in
//! the store, and one loop does what comes next, so it goes on after a restart as if nothing had happened.

mod ask;
mod join;
mod run;
mod setup;
mod show;
mod store;
mod talk;
mod watch;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::Notify;

use super::tools::ToolCall;
use super::{now, text, Caller, RemoteControl, TurnEnd, OWN_FAMILY};
use crate::tools::ChatWorkAction;

/// Chats that work at once when the owner chose nothing, and the most they can choose.
const USUAL_RUNNING: usize = 3;
const MOST_RUNNING: usize = 12;
/// Parts of one swarm. A part can't start a swarm of its own, so this is also all there is below a coordinator.
const MOST_PARTS: usize = 24;
/// How often two chats can write to each other before somebody else decides.
const MOST_ROUNDS: i64 = 16;
const REMIND_AFTER: i64 = 12 * 60 * 60;
/// How often it looks while chats work, and while none does.
const TICK: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_secs(30);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Cuts a text to so many bytes, at the end of a character.
fn short(text: &str, bytes: usize) -> String {
    let text = text.trim();
    if text.len() <= bytes {
        return text.to_owned();
    }
    let mut end = bytes.saturating_sub('…'.len_utf8());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", text[..end].trim_end())
}

/// Why a chat may take no turn now.
#[derive(Clone)]
struct Held {
    why: String,
    /// Its owner's own message isn't held back either way when this is false.
    also_its_owner: bool,
}

#[derive(Default)]
pub(crate) struct Swarms {
    /// Held while something is read, changed and written back.
    changing: Mutex<()>,
    /// By conversation: its swarm, and its part or the coordinator.
    members: Mutex<HashMap<String, (String, String)>>,
    held: Mutex<HashMap<String, Held>>,
    /// Places left in each swarm, for agents its chats want to start themselves.
    free: Mutex<HashMap<String, usize>>,
    heard: watch::Hearing,
    /// What is being made or joined right now.
    jobs: Mutex<HashSet<String>>,
    /// Chats whose use has to be counted again.
    uncounted: Mutex<HashSet<String>>,
    poked: Arc<Notify>,
}

impl Swarms {
    /// Whether this chat coordinates a swarm or is part of one.
    pub(crate) fn has(&self, conversation: &str) -> bool {
        lock(&self.members).contains_key(conversation)
    }

    /// Why this chat may take no turn, or nothing. `by_itself` is false for a message of its owner.
    pub(crate) fn may_take_turn(&self, conversation: &str, by_itself: bool) -> Result<(), String> {
        match lock(&self.held).get(conversation) {
            Some(held) if by_itself || held.also_its_owner => Err(held.why.clone()),
            _ => Ok(()),
        }
    }

    /// Whether a chat of a swarm, or an agent that one started, may start `more` agents of its own. They count as chats
    /// that work at once, and their places are taken right away, so two calls never get the same one.
    pub(crate) fn may_start_agents(&self, conversation: &str, more: usize) -> Result<(), String> {
        let whose = self
            .place_of(conversation)
            .or_else(|| self.heard.place_of_helper(conversation));
        let Some((swarm, _)) = whose else {
            return Ok(());
        };
        self.may_take_turn(conversation, true)?;
        let mut free = lock(&self.free);
        let left = free.entry(swarm).or_insert(0);
        if more <= *left {
            *left -= more;
            return Ok(());
        }
        Err(format!(
            "This swarm can start {left} more agents right now. Do the work yourself, or ask the coordinator for another \
             part."
        ))
    }

    fn is_empty(&self) -> bool {
        lock(&self.members).is_empty()
    }

    fn place_of(&self, conversation: &str) -> Option<(String, String)> {
        lock(&self.members).get(conversation).cloned()
    }

    fn poke(&self) {
        self.poked.notify_one();
    }

    fn count_again(&self, conversation: &str) {
        lock(&self.uncounted).insert(conversation.to_owned());
    }

    /// Takes a job. False while the same one is still going on.
    fn begin(&self, job: &str) -> bool {
        lock(&self.jobs).insert(job.to_owned())
    }

    fn is_at_work(&self, job: &str) -> bool {
        lock(&self.jobs).contains(job)
    }
}

/// A job is free again when this is dropped, also when it failed.
struct Job {
    control: Arc<RemoteControl>,
    name: String,
}

impl Drop for Job {
    fn drop(&mut self) {
        lock(&self.control.build.swarms.jobs).remove(&self.name);
        self.control.build.swarms.poke();
    }
}

impl RemoteControl {
    /// Tells the windows that a swarm changed.
    fn tell_swarm(&self, conversation: &str) {
        if let Some((swarm, _)) = self.build.swarms.place_of(conversation) {
            self.tell_swarm_changed(&swarm);
        }
    }

    fn tell_swarm_changed(&self, swarm: &str) {
        self.tell_build("swarms", json!({ "type": "changed", "swarm": swarm }));
    }
}

/// Reads again which chats belong to a swarm. Called after every change of that.
fn learn_members(control: &RemoteControl) -> Result<(), String> {
    let members = store::members(&store::open(control)?)?
        .into_iter()
        .map(|(conversation, swarm, part)| (conversation, (swarm, part)))
        .collect();
    *lock(&control.build.swarms.members) = members;
    Ok(())
}

pub(super) async fn handle(
    control: &Arc<RemoteControl>,
    asked: Value,
    caller: Caller,
) -> Result<Value, String> {
    ask::answer(control, asked, caller).await
}

pub(super) async fn tool(
    control: &Arc<RemoteControl>,
    work: ChatWorkAction,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    talk::tool(control, work, call).await
}

/// Goes on with what was under way when the program last stopped.
pub(super) fn keep(control: &Arc<RemoteControl>) {
    if let Err(why) = learn_members(control) {
        tracing::warn!(%why, "the swarms of this computer couldn't be read");
    }
    watch::listen(control);
    let weak = Arc::downgrade(control);
    let poked = control.build.swarms.poked.clone();
    control.runtime.spawn(async move {
        loop {
            let wait = {
                let Some(control) = weak.upgrade() else {
                    return;
                };
                match run::advance(&control).await {
                    Ok(true) => TICK,
                    Ok(false) => QUIET,
                    Err(why) => {
                        tracing::warn!(%why, "the swarms couldn't be looked at; it is tried again");
                        QUIET
                    }
                }
            };
            let _ = tokio::time::timeout(wait, poked.notified()).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    });
}

pub(super) fn turn_ended(control: &Arc<RemoteControl>, ended: &TurnEnd<'_>) {
    if !control.build.swarms.has(ended.conversation) {
        return;
    }
    control.build.swarms.count_again(ended.conversation);
    if let Err(why) = run::turn_ended(control, ended) {
        tracing::warn!(%why, "the end of a swarm's turn couldn't be kept");
    }
    control.build.swarms.poke();
}
