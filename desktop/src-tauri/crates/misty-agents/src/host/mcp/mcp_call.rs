//! What one tool call has done so far, what the owner let a run do, and which tool token each conversation keeps.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::engine::lock;
use crate::tools::Page;

tokio::task_local! {
    static TRAIL: Arc<CallTrail>;
}

/// Kept beside a call while it runs. A failed call is only safe to repeat when every change it sent got an answer.
#[derive(Default)]
pub(crate) struct CallTrail {
    lost: AtomicBool,
    lost_with_key: AtomicBool,
    unreachable: AtomicBool,
    changes: AtomicU32,
    facts: Mutex<Vec<String>>,
    held: Mutex<Option<Value>>,
    space_name: Mutex<String>,
}

/// How far a call that failed or was cancelled got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeftOff {
    /// Everything it sent got an answer, so it can be tried again.
    Settled,
    /// A change got no answer, but whoever received it knows it by its key and won't do it twice.
    SafeToRepeat,
    /// A change got no answer, and doing it again could do it twice.
    Unknown,
}

impl CallTrail {
    pub(crate) fn left_off(&self) -> LeftOff {
        if self.lost.load(Ordering::SeqCst) {
            LeftOff::Unknown
        } else if self.lost_with_key.load(Ordering::SeqCst) {
            LeftOff::SafeToRepeat
        } else {
            LeftOff::Settled
        }
    }

    /// Something it needs couldn't be reached.
    pub(crate) fn unreachable(&self) -> bool {
        self.unreachable.load(Ordering::SeqCst)
    }

    /// The facts that were written down while it ran.
    pub(crate) fn facts(&self) -> Vec<String> {
        lock(&self.facts).clone()
    }

    /// What the server said when the permissions held one of its requests back.
    pub(crate) fn held(&self) -> Option<Value> {
        lock(&self.held).clone()
    }

    /// The name of the Space it was about, as the server gave it.
    pub(crate) fn space_name(&self) -> String {
        lock(&self.space_name).clone()
    }

    pub(crate) async fn follow<F: std::future::Future>(self: &Arc<Self>, call: F) -> F::Output {
        TRAIL.scope(Arc::clone(self), call).await
    }
}

/// A change on its way. Dropped without an answer, also because the call was cancelled, it may or may not have happened.
pub(crate) struct ChangeSent {
    trail: Option<Arc<CallTrail>>,
    keyed: bool,
}

pub(crate) fn change_sent(keyed: bool) -> ChangeSent {
    ChangeSent {
        trail: TRAIL.try_with(Arc::clone).ok(),
        keyed,
    }
}

impl ChangeSent {
    pub(crate) fn answered(mut self) {
        self.trail = None;
    }

    /// The one who received it can't say what became of it, so its key is no help.
    pub(crate) fn lost_for_good(mut self) {
        self.keyed = false;
    }
}

impl Drop for ChangeSent {
    fn drop(&mut self) {
        if let Some(trail) = self.trail.take() {
            if self.keyed {
                trail.lost_with_key.store(true, Ordering::SeqCst);
            } else {
                trail.lost.store(true, Ordering::SeqCst);
            }
        }
    }
}

pub(crate) fn note_unreachable() {
    let _ = TRAIL.try_with(|trail| trail.unreachable.store(true, Ordering::SeqCst));
}

pub(crate) fn note_held(said: Value) {
    let _ = TRAIL.try_with(|trail| *lock(&trail.held) = Some(said));
}

pub(crate) fn note_space_name(name: String) {
    let _ = TRAIL.try_with(|trail| *lock(&trail.space_name) = name);
}

pub(crate) fn note_fact(id: String) {
    let _ = TRAIL.try_with(|trail| lock(&trail.facts).push(id));
}

/// The key the server recognises a repeated change by. A call that makes several changes gives each its own, always in
/// the same order, because the server ties a key to one route.
pub(crate) fn change_key(request_id: &str) -> String {
    let nth = TRAIL
        .try_with(|trail| trail.changes.fetch_add(1, Ordering::SeqCst))
        .unwrap_or(0);
    if nth == 0 {
        request_id.to_owned()
    } else {
        format!("{request_id}#{}", nth + 1)
    }
}

/// Runs work that blocks without holding up the other calls. A runtime with one thread has no one else to run them.
pub(crate) fn blocking<T>(work: impl FnOnce() -> T) -> T {
    let many = tokio::runtime::Handle::try_current()
        .is_ok_and(|handle| handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread);
    if many {
        tokio::task::block_in_place(work)
    } else {
        work()
    }
}

/// What the owner said yes to. It covers the same action on the same page, place and website for the same people, as long
/// as nothing was read since that they weren't told about.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Approved {
    pub action: String,
    pub page: String,
    pub rule: String,
    pub space_id: String,
    pub place: String,
    pub site: String,
    pub audience: String,
    /// What it is done to, where neither the place nor the website says it: a branch, a Bot, an agent and its folder.
    pub target: String,
    pub sources: HashSet<String>,
    /// What the guard said would be lost. Empty when nothing would.
    pub held: String,
}

impl Approved {
    pub(crate) fn covers(&self, asked: &Self) -> bool {
        self.action == asked.action
            && self.page == asked.page
            && self.rule == asked.rule
            && self.space_id == asked.space_id
            && self.place == asked.place
            && self.site == asked.site
            && self.audience == asked.audience
            && self.target == asked.target
            && asked.sources.is_subset(&self.sources)
            && (asked.held.is_empty() || self.held == asked.held)
    }
}

/// The changes agents made on each page in the last hour, over all runs, as the server counts them.
#[derive(Default)]
pub(crate) struct ChangesThisHour {
    at: Mutex<HashMap<(String, Page), VecDeque<Instant>>>,
}

const HOUR: Duration = Duration::from_secs(60 * 60);
/// More than any limit that can be set, so a page without one doesn't grow without end.
const MOST_CHANGES: usize = 10_000;

impl ChangesThisHour {
    pub(crate) fn add(&self, space_id: &str, page: Page) {
        self.add_at(space_id, page, Instant::now());
    }

    fn add_at(&self, space_id: &str, page: Page, now: Instant) {
        let mut all = lock(&self.at);
        all.retain(|_, times| {
            while times
                .front()
                .is_some_and(|at| now.duration_since(*at) >= HOUR)
            {
                times.pop_front();
            }
            !times.is_empty()
        });
        let times = all.entry((space_id.to_owned(), page)).or_default();
        times.push_back(now);
        while times.len() > MOST_CHANGES {
            times.pop_front();
        }
    }

    pub(crate) fn count(&self, space_id: &str, page: Page) -> u32 {
        self.count_at(space_id, page, Instant::now())
    }

    fn count_at(&self, space_id: &str, page: Page, now: Instant) -> u32 {
        lock(&self.at)
            .get(&(space_id.to_owned(), page))
            .map_or(0, |times| {
                let recent = times
                    .iter()
                    .filter(|at| now.saturating_duration_since(**at) < HOUR)
                    .count();
                u32::try_from(recent).unwrap_or(u32::MAX)
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Conversation {
    pub account: String,
    pub id: String,
    pub engine: String,
}

/// What the tool list depends on. An agent may ask for it between two runs too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolView {
    pub caller: crate::tools::CallerKind,
    pub allowed_tools: Option<Vec<String>>,
    pub planning: bool,
    pub browser_enabled: bool,
    pub space_id: String,
    /// The chat is part of a swarm, or coordinates one.
    pub in_swarm: bool,
}

struct KeptToken {
    whose: Conversation,
    used: Instant,
    view: Option<ToolView>,
}

/// The one tool token each conversation keeps per agent. Its agent stays connected between messages, so the token does
/// too; it opens nothing until the next run is bound to it.
#[derive(Default)]
pub(crate) struct ConversationTokens {
    by_token: Mutex<HashMap<String, KeptToken>>,
}

/// A conversation nobody used for this long gets a new token next time.
pub(crate) const TOKEN_IDLE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// An agent that said nothing for this long connects again by itself.
pub(crate) const CONNECTION_IDLE: Duration = Duration::from_secs(24 * 60 * 60);

impl ConversationTokens {
    pub(crate) fn of(&self, whose: Conversation) -> String {
        let now = Instant::now();
        let mut kept = lock(&self.by_token);
        if let Some((token, entry)) = kept.iter_mut().find(|(_, entry)| entry.whose == whose) {
            entry.used = now;
            return token.clone();
        }
        let token = crate::host::remote::remote_control::random_id("hmcp_");
        kept.insert(
            token.clone(),
            KeptToken {
                whose,
                used: now,
                view: None,
            },
        );
        token
    }

    pub(crate) fn knows(&self, token: &str) -> bool {
        lock(&self.by_token).contains_key(token)
    }

    /// The run bound to a token ended. What its agent sees stays as it was.
    pub(crate) fn rest(&self, token: &str, view: ToolView) {
        if let Some(entry) = lock(&self.by_token).get_mut(token) {
            entry.used = Instant::now();
            entry.view = Some(view);
        }
    }

    pub(crate) fn view_of(&self, token: &str) -> Option<ToolView> {
        lock(&self.by_token).get(token)?.view.clone()
    }

    /// Forgets the tokens nobody used for a while. Those of a run that still goes on stay.
    pub(crate) fn forget_idle(&self, idle: Duration, busy: &HashSet<String>) -> Vec<String> {
        let now = Instant::now();
        let mut taken = Vec::new();
        lock(&self.by_token).retain(|token, entry| {
            let goes = !busy.contains(token) && now.duration_since(entry.used) >= idle;
            if goes {
                taken.push(token.clone());
            }
            !goes
        });
        taken
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        lock(&self.by_token).len()
    }
}

/// How many questions a call here has done with are remembered.
const MOST_SETTLED: usize = 1024;

/// Wakes whoever waits for the owner's answer to a question, so they needn't keep asking the server.
#[derive(Default)]
pub(crate) struct QuestionBells {
    waiting: Mutex<HashMap<String, Arc<tokio::sync::Notify>>>,
    /// What a call here got its answer to, or gave up on. The news of that answer can arrive after the answer itself.
    settled: Mutex<VecDeque<String>>,
}

pub(crate) struct QuestionBell<'a> {
    bells: &'a QuestionBells,
    question: String,
    bell: Arc<tokio::sync::Notify>,
}

impl QuestionBells {
    pub(crate) fn wait_for(&self, question: &str) -> QuestionBell<'_> {
        let bell = Arc::clone(lock(&self.waiting).entry(question.to_owned()).or_default());
        QuestionBell {
            bells: self,
            question: question.to_owned(),
            bell,
        }
    }

    /// Says whether a call here waits for the answer or has it already.
    pub(crate) fn ring(&self, question: &str) -> bool {
        let Some(bell) = lock(&self.waiting).get(question).cloned() else {
            return lock(&self.settled)
                .iter()
                .any(|settled| settled == question);
        };
        bell.notify_one();
        true
    }

    #[cfg(test)]
    pub(crate) fn is_waited_for(&self, question: &str) -> bool {
        lock(&self.waiting).contains_key(question)
    }
}

impl QuestionBell<'_> {
    pub(crate) async fn rang(&self) {
        self.bell.notified().await;
    }

    /// Nobody needs to hear of the answer anymore.
    pub(crate) fn settle(self) {
        let mut settled = lock(&self.bells.settled);
        if settled.len() >= MOST_SETTLED {
            settled.pop_front();
        }
        settled.push_back(self.question.clone());
    }
}

impl Drop for QuestionBell<'_> {
    fn drop(&mut self) {
        lock(&self.bells.waiting).remove(&self.question);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yes(place: &str, sources: &[&str]) -> Approved {
        Approved {
            action: "spaces.message_send".into(),
            page: "messages".into(),
            rule: "send".into(),
            space_id: "sp_1".into(),
            place: place.into(),
            site: String::new(),
            audience: "space".into(),
            target: String::new(),
            sources: sources.iter().map(|s| (*s).to_owned()).collect(),
            held: String::new(),
        }
    }

    #[test]
    fn a_yes_covers_only_what_was_asked() {
        let approved = yes("channel:c_1", &["Harbor"]);
        assert!(approved.covers(&yes("channel:c_1", &["Harbor"])));
        assert!(approved.covers(&yes("channel:c_1", &[])));
        assert!(
            !approved.covers(&yes("channel:c_2", &["Harbor"])),
            "another channel"
        );
        assert!(
            !approved.covers(&yes("channel:c_1", &["Harbor", "your memory"])),
            "something read since"
        );
        let elsewhere = Approved {
            space_id: "sp_2".into(),
            ..yes("channel:c_1", &[])
        };
        assert!(!approved.covers(&elsewhere), "another Space");
        let another = Approved {
            target: "/work/shop feature-2".into(),
            ..yes("channel:c_1", &[])
        };
        assert!(!approved.covers(&another), "another branch");
        let loses = Approved {
            held: "This deletes 2 files.".into(),
            ..yes("channel:c_1", &[])
        };
        assert!(!approved.covers(&loses), "something that is lost for good");
        assert!(loses.covers(&loses));
    }

    #[test]
    fn changes_stop_counting_after_an_hour() {
        let changes = ChangesThisHour::default();
        let start = Instant::now();
        for _ in 0..3 {
            changes.add_at("sp_1", Page::Tasks, start);
        }
        assert_eq!(changes.count_at("sp_1", Page::Tasks, start), 3);
        assert_eq!(changes.count_at("sp_2", Page::Tasks, start), 0);
        assert_eq!(changes.count_at("", Page::Tasks, start), 0);
        let later = start + HOUR;
        assert_eq!(changes.count_at("sp_1", Page::Tasks, later), 0);
        changes.add_at("sp_2", Page::Tasks, later);
        assert_eq!(lock(&changes.at).len(), 1, "old pages aren't kept");
    }

    #[test]
    fn a_conversation_keeps_its_token_until_nobody_uses_it() {
        let tokens = ConversationTokens::default();
        let chat = |id: &str, engine: &str| Conversation {
            account: "acct".into(),
            id: id.into(),
            engine: engine.into(),
        };
        let first = tokens.of(chat("c1", "claude"));
        assert_eq!(first, tokens.of(chat("c1", "claude")));
        assert_ne!(first, tokens.of(chat("c1", "codex")));
        assert_ne!(first, tokens.of(chat("c2", "claude")));
        assert_ne!(
            first,
            tokens.of(Conversation {
                account: "other".into(),
                ..chat("c1", "claude")
            })
        );
        assert_eq!(tokens.len(), 4);
        let hour = Duration::from_secs(60 * 60);
        assert!(tokens.forget_idle(hour, &HashSet::new()).is_empty());
        let other = tokens.of(chat("c1", "codex"));
        let busy = HashSet::from([other.clone()]);
        assert_eq!(tokens.forget_idle(Duration::ZERO, &busy).len(), 3);
        assert!(!tokens.knows(&first));
        assert!(tokens.knows(&other), "a run is using it");
    }

    #[tokio::test]
    async fn each_change_of_a_call_has_its_own_key() {
        let trail = Arc::new(CallTrail::default());
        let keys = trail
            .follow(async { [change_key("r1"), change_key("r1"), change_key("r1")] })
            .await;
        assert_eq!(keys, ["r1", "r1#2", "r1#3"]);
        assert_eq!(change_key("r1"), "r1", "outside a call");
    }

    #[tokio::test]
    async fn only_a_change_without_an_answer_leaves_doubt() {
        let settled = Arc::new(CallTrail::default());
        settled
            .follow(async { change_sent(false).answered() })
            .await;
        assert_eq!(settled.left_off(), LeftOff::Settled);

        let keyed = Arc::new(CallTrail::default());
        keyed.follow(async { drop(change_sent(true)) }).await;
        assert_eq!(keyed.left_off(), LeftOff::SafeToRepeat);
        keyed
            .follow(async { change_sent(true).lost_for_good() })
            .await;
        assert_eq!(keyed.left_off(), LeftOff::Unknown);

        let cancelled = Arc::new(CallTrail::default());
        let slow = cancelled.follow(async {
            let _sent = change_sent(false);
            std::future::pending::<()>().await;
        });
        let _ = tokio::time::timeout(Duration::from_millis(5), slow).await;
        assert_eq!(cancelled.left_off(), LeftOff::Unknown);
    }

    #[tokio::test]
    async fn an_answer_wakes_the_one_who_waits() {
        let bells = QuestionBells::default();
        assert!(!bells.ring("q1"));
        let bell = bells.wait_for("q1");
        assert!(
            bells.ring("q1"),
            "also when it rings just before anyone listens"
        );
        tokio::time::timeout(Duration::from_secs(1), bell.rang())
            .await
            .unwrap();
        drop(bell);
        assert!(!bells.is_waited_for("q1"));
        assert!(!bells.ring("q1"), "nobody waits, so the answer is news");
    }

    #[test]
    fn the_news_of_an_answer_a_call_has_already_is_no_news() {
        let bells = QuestionBells::default();
        bells.wait_for("q1").settle();
        assert!(bells.ring("q1") && !bells.is_waited_for("q1"));
        for n in 0..MOST_SETTLED {
            bells.wait_for(&format!("later {n}")).settle();
        }
        assert!(!bells.ring("q1"));
        assert!(lock(&bells.settled).len() == MOST_SETTLED && lock(&bells.waiting).is_empty());
    }
}
