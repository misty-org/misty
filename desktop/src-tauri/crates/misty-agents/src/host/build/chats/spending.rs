//! What a chat used, and the limit its owner gave it. Every answer an agent gives here passes, from a window, a phone or
//! by itself, so nothing gets around the limit.

use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, Mutex, PoisonError};

use misty_core::protocol::HostEvent;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use super::{now, RemoteControl, TABLES};
use crate::engine::items::ItemBody;
use crate::engine::output::EngineOutput;
use crate::engine::turn_runner::UsageCounting;
use crate::engine::usage::TokenUsage;
use crate::engine::EngineKind;

const MOST_TOKENS: u64 = 100_000_000_000;
const MOST_COST: f64 = 1_000_000.0;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The newest turn of a chat, as its agent tells it.
#[derive(Debug, Clone, Default)]
pub(super) struct Heard {
    pub turn: String,
    pub tokens: u64,
    pub cost: Option<f64>,
    /// What the whole conversation had used before this turn, for an agent that only tells its sum.
    before: Option<u64>,
    /// The agent's newest words in this turn.
    pub answer: String,
    pub changed_files: bool,
    /// What it did in this turn, to notice an agent that does the same thing again and again.
    done: std::collections::BTreeMap<String, u64>,
}

impl Heard {
    fn of(turn: &str) -> Self {
        Self {
            turn: turn.to_owned(),
            ..Self::default()
        }
    }

    fn count(&mut self, counting: UsageCounting, usage: &TokenUsage) {
        match (counting, usage.thread_total) {
            (UsageCounting::PerCall, Some(all)) => {
                let before = *self.before.get_or_insert(all.saturating_sub(usage.total));
                self.tokens = self.tokens.max(all.saturating_sub(before));
                self.cost = most(self.cost, usage.cost_usd);
            }
            (UsageCounting::PerCall, None) => {
                self.tokens = self.tokens.saturating_add(usage.total);
                self.cost = match (self.cost, usage.cost_usd) {
                    (Some(a), Some(b)) => Some(a + b),
                    (a, b) => a.or(b),
                };
            }
            (UsageCounting::TurnTotal, _) => {
                self.tokens = self.tokens.max(usage.total);
                self.cost = most(self.cost, usage.cost_usd);
            }
        }
    }

    /// Equal for two turns that did and said the same.
    pub(super) fn mark(&self) -> String {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        self.answer.trim().hash(&mut hash);
        let mut did: Vec<u64> = self.done.values().copied().collect();
        did.sort_unstable();
        did.hash(&mut hash);
        format!("{:016x}", hash.finish())
    }

    pub(super) fn did_something(&self) -> bool {
        self.changed_files || !self.done.is_empty()
    }
}

fn most(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

fn hashed(parts: &[&str]) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut hash);
    hash.finish()
}

#[derive(Default)]
pub(super) struct Hearing {
    /// By conversation. What a chat used in earlier turns is in the store.
    turns: Mutex<HashMap<String, Heard>>,
}

impl Hearing {
    pub(super) fn of(&self, conversation: &str) -> Option<Heard> {
        lock(&self.turns).get(conversation).cloned()
    }

    fn change(&self, conversation: &str, turn: &str, change: impl FnOnce(&mut Heard)) {
        let mut turns = lock(&self.turns);
        let heard = turns
            .entry(conversation.to_owned())
            .or_insert_with(|| Heard::of(turn));
        if heard.turn != turn {
            *heard = Heard::of(turn);
        }
        change(heard);
    }

    /// The agent's words aren't needed once its turn was looked at.
    pub(super) fn forget_words(&self, conversation: &str) {
        if let Some(heard) = lock(&self.turns).get_mut(conversation) {
            heard.answer.clear();
            heard.done.clear();
        }
    }
}

pub(super) fn engine_named(raw: &str) -> Option<EngineKind> {
    let raw = raw.trim().to_ascii_lowercase();
    EngineKind::ALL.into_iter().find(|kind| kind.id() == raw)
}

fn tells_cost(kind: EngineKind) -> bool {
    crate::engine::capabilities::Capabilities::for_engine(kind)
        .caps
        .reports_cost
}

/// Listens to every agent of this program.
pub(super) fn listen(control: &Arc<RemoteControl>) {
    let id = control
        .next_virtual_client
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let weak = Arc::downgrade(control);
    control.clients.insert_broadcast_sink(
        id,
        Arc::new(move |event| {
            let HostEvent::EngineOutput {
                session, output, ..
            } = event
            else {
                return;
            };
            // Most of what an agent sends is small pieces of text. None of it matters here.
            if output.starts_with("{\"type\":\"item_delta\"") {
                return;
            }
            if let Some(control) = weak.upgrade() {
                hear(&control, &session, &output);
            }
        }),
    );
}

fn hear(control: &Arc<RemoteControl>, session: &str, output: &str) {
    let Ok(output) = serde_json::from_str::<EngineOutput>(output) else {
        return;
    };
    let conversation = crate::host::runs::journal::conversation_of(session);
    let hearing = &control.build.chats.hearing;
    match output {
        EngineOutput::TurnUpdated(turn) => {
            hearing.change(conversation, turn.turn_id.as_str(), |_| {});
        }
        EngineOutput::ItemUpserted(item) => {
            let id = item.id.as_str().to_owned();
            let did = match &item.body {
                ItemBody::AssistantMessage { text, .. } => {
                    hearing.change(conversation, item.turn_id.as_str(), |heard| {
                        heard.answer.clone_from(text);
                    });
                    return;
                }
                ItemBody::FileChange { path, .. } => {
                    hearing.change(conversation, item.turn_id.as_str(), |heard| {
                        heard.changed_files = true;
                    });
                    hashed(&["file", path])
                }
                ItemBody::Command { command, .. } => hashed(&["command", command]),
                ItemBody::Tool { name, input, .. } => hashed(&["tool", name, &input.to_string()]),
                _ => return,
            };
            hearing.change(conversation, item.turn_id.as_str(), |heard| {
                heard.done.insert(id, did);
            });
        }
        EngineOutput::UsageUpdated(usage) => {
            let Some(info) = control.engines.session_info(session) else {
                return;
            };
            let Some(turn) = info
                .open_turn
                .or_else(|| hearing.of(conversation).map(|heard| heard.turn))
            else {
                return;
            };
            let counting = engine_named(&info.engine)
                .map_or(UsageCounting::TurnTotal, UsageCounting::for_engine);
            hearing.change(conversation, &turn, |heard| heard.count(counting, &usage));
        }
        EngineOutput::Terminal(_) => {
            let Some(heard) = hearing.of(conversation) else {
                return;
            };
            let account = control.account_id();
            let saved = control
                .build
                .open(TABLES)
                .and_then(|db| save(&db, &account, conversation, &heard));
            if let Err(why) = saved {
                tracing::warn!(%why, "what a chat used couldn't be kept");
            }
        }
        _ => {}
    }
}

pub(super) fn save(
    db: &Connection,
    account: &str,
    conversation: &str,
    heard: &Heard,
) -> Result<(), String> {
    if account.is_empty() || heard.turn.is_empty() || (heard.tokens == 0 && heard.cost.is_none()) {
        return Ok(());
    }
    db.execute(
        "INSERT INTO build_chat_use (account, conversation, turn, tokens, cost_usd, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (account, conversation, turn) DO UPDATE SET
            tokens = MAX(tokens, excluded.tokens), cost_usd = COALESCE(excluded.cost_usd, cost_usd)",
        params![
            account,
            conversation,
            heard.turn,
            i64::try_from(heard.tokens).unwrap_or(i64::MAX),
            heard.cost,
            now()
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Spent {
    pub tokens: u64,
    pub cost: Option<f64>,
}

/// Everything the chat used, with what its open turn used so far.
pub(super) fn spent(
    control: &RemoteControl,
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<Spent, String> {
    let open = control
        .build
        .chats
        .hearing
        .of(conversation)
        .unwrap_or_default();
    let (tokens, cost): (i64, Option<f64>) = db
        .query_row(
            "SELECT COALESCE(SUM(tokens), 0), SUM(cost_usd) FROM build_chat_use
             WHERE account = ?1 AND conversation = ?2 AND turn <> ?3",
            params![account, conversation, open.turn],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| error.to_string())?;
    Ok(Spent {
        tokens: u64::try_from(tokens)
            .unwrap_or(0)
            .saturating_add(open.tokens),
        cost: match (cost, open.cost) {
            (Some(a), Some(b)) => Some(a + b),
            (a, b) => a.or(b),
        },
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Limit {
    pub tokens: Option<u64>,
    pub cost: Option<f64>,
}

impl Limit {
    pub(super) fn json(self) -> Value {
        json!({ "tokens": self.tokens, "cost_usd": self.cost })
    }
}

pub(super) fn limit(db: &Connection, account: &str, conversation: &str) -> Result<Limit, String> {
    db.query_row(
        "SELECT tokens, cost_usd FROM build_chat_limits WHERE account = ?1 AND conversation = ?2",
        params![account, conversation],
        |row| {
            Ok(Limit {
                tokens: row
                    .get::<_, Option<i64>>(0)?
                    .and_then(|tokens| u64::try_from(tokens).ok()),
                cost: row.get(1)?,
            })
        },
    )
    .optional()
    .map(Option::unwrap_or_default)
    .map_err(|error| error.to_string())
}

/// None when nothing says which agent the chat has.
pub(super) fn chat_tells_cost(control: &RemoteControl, conversation: &str) -> Option<bool> {
    let context = control.wakes.load_chat_wake_context(conversation).ok()??;
    engine_named(&context.engine).map(tells_cost)
}

fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Why the chat may take no turn, in words for its owner.
pub(super) fn why_paused(
    control: &RemoteControl,
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<Option<String>, String> {
    let limit = limit(db, account, conversation)?;
    if limit == Limit::default() {
        return Ok(None);
    }
    let spent = spent(control, db, account, conversation)?;
    if let Some(most) = limit.tokens.filter(|most| spent.tokens >= *most) {
        return Ok(Some(format!(
            "This chat reached its limit of {} tokens. Raise the limit to go on.",
            grouped(most)
        )));
    }
    if let Some(most) = limit.cost {
        if chat_tells_cost(control, conversation) == Some(false) {
            return Ok(Some(
                "This chat's agent doesn't say what it costs, so a limit in money can't be kept. Set one in tokens \
                 instead."
                    .into(),
            ));
        }
        if spent.cost.unwrap_or(0.0) >= most {
            return Ok(Some(format!(
                "This chat reached its limit of ${most:.2}. Raise the limit to go on."
            )));
        }
    }
    Ok(None)
}

pub(super) fn set_limit(
    control: &RemoteControl,
    db: &Connection,
    account: &str,
    conversation: &str,
    asked: &Value,
) -> Result<(), String> {
    let tokens = match &asked["tokens"] {
        Value::Null => None,
        given => Some(
            given
                .as_u64()
                .filter(|tokens| (1..=MOST_TOKENS).contains(tokens))
                .ok_or("Give the limit as a whole number of tokens.")?,
        ),
    };
    let cost = match &asked["cost_usd"] {
        Value::Null => None,
        given => Some(
            given
                .as_f64()
                .filter(|cost| cost.is_finite() && *cost > 0.0 && *cost <= MOST_COST)
                .ok_or("Give the limit as an amount in dollars.")?,
        ),
    };
    if cost.is_some() {
        match chat_tells_cost(control, conversation) {
            Some(true) => {}
            Some(false) => {
                return Err(
                    "This chat's agent doesn't say what it costs. Set a limit in tokens instead."
                        .into(),
                )
            }
            None => return Err("Send this chat a message first, then set a limit in money.".into()),
        }
    }
    if tokens.is_none() && cost.is_none() {
        db.execute(
            "DELETE FROM build_chat_limits WHERE account = ?1 AND conversation = ?2",
            params![account, conversation],
        )
    } else {
        db.execute(
            "INSERT INTO build_chat_limits (account, conversation, tokens, cost_usd) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, conversation) DO UPDATE SET
                tokens = excluded.tokens, cost_usd = excluded.cost_usd",
            params![account, conversation, tokens.and_then(|n| i64::try_from(n).ok()), cost],
        )
    }
    .map_err(|error| error.to_string())?;
    Ok(())
}
