//! What Misty does by itself around Build's chats, also with no window open: looking after pull requests, timers and
//! limits, a chat's own computer, and swarms. A window and the owner's other confirmed devices ask through one channel,
//! `RemoteControl::handle_build`, and each area checks for itself what its asker may do.

use std::sync::Arc;

use misty_core::protocol::HostEvent;
use misty_core::storage::store::Store;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::remote::remote_control::RemoteControl;
use super::runs::wakes::{NewWakeEvent, SaveWakeOutcome, WakeKind, WakeSources, WakeTargetKind};

pub(crate) mod chats;
pub(crate) mod fixes;
pub(crate) mod machines;
pub(crate) mod new_chats;
pub(crate) mod proof;
pub(crate) mod shared_preview;
pub(crate) mod sharing;
pub(crate) mod swarms;
mod tools;

/// Who asks. The background program has already checked that a device is the owner's, confirmed and signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Caller {
    App,
    Device(String),
}

impl Caller {
    /// Refuses what needs the owner at this computer, such as reading a secret or a folder dialog.
    pub(crate) fn only_here(&self) -> Result<(), String> {
        match self {
            Self::App => Ok(()),
            Self::Device(_) => Err("That can only be done on the computer itself.".into()),
        }
    }
}

/// The state each area keeps in memory. What has to outlive a restart is in the store.
pub(crate) struct Build {
    pub(crate) store: Store,
    pub(crate) proof: proof::Proofs,
    pub(crate) fixes: fixes::Fixes,
    pub(crate) chats: chats::Chats,
    pub(crate) machines: machines::ChatMachines,
    pub(crate) sharing: sharing::Sharing,
    pub(crate) swarms: swarms::Swarms,
}

impl Build {
    pub(crate) fn new(dir: &std::path::Path) -> Self {
        Self {
            store: Store::at(dir.join("misty.db")),
            proof: proof::Proofs::default(),
            fixes: fixes::Fixes::default(),
            chats: chats::Chats::default(),
            machines: machines::ChatMachines::default(),
            sharing: sharing::Sharing::default(),
            swarms: swarms::Swarms::default(),
        }
    }

    /// Opens the store and makes sure one area's tables are there. `tables` is `CREATE TABLE IF NOT EXISTS …` only.
    pub(crate) fn open(&self, tables: &str) -> Result<Connection, String> {
        let db = self.store.connect().map_err(|error| error.to_string())?;
        db.execute_batch(tables)
            .map_err(|error| error.to_string())?;
        Ok(db)
    }
}

/// A turn a chat takes because Misty has something for it, not because its owner wrote.
#[derive(Debug, Clone)]
pub(crate) struct OwnTurn {
    pub conversation: String,
    /// Says in Misty's own words what the turn is for (`WakeKind::direction`).
    pub kind: WakeKind,
    /// The same key never starts a second turn, also after a restart.
    pub key: String,
    /// What happened, as data. It never counts as the owner's words.
    pub facts: String,
    /// Where the facts came from. Text from a website, a service or another person is `taint_outside`.
    pub sources: WakeSources,
}

/// The family of a turn Misty started. Stop ends this one and nothing the chat did before.
pub(crate) const OWN_FAMILY: &str = "own_";

/// The family of the turn that `give_turn` makes from these.
pub(crate) fn own_family(conversation: &str, kind: WakeKind, key: &str) -> String {
    use sha2::{Digest as _, Sha256};
    let mut hash = Sha256::new();
    for part in [conversation, kind.as_str(), key] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    format!("{OWN_FAMILY}{}", &hex::encode(hash.finalize())[..32])
}

impl RemoteControl {
    /// Gives a chat a turn of its own. It waits while the chat works, and runs with no window open. Answers whether
    /// this is the first time the key was used.
    pub(crate) fn give_turn(self: &Arc<Self>, turn: OwnTurn) -> Result<bool, String> {
        self.rebind_account_from_realtime();
        if self
            .wakes
            .load_chat_wake_context(&turn.conversation)?
            .is_none()
        {
            return Err(
                "Send this chat a message first, so that it knows its agent and folder.".into(),
            );
        }
        let family = own_family(&turn.conversation, turn.kind, &turn.key);
        let saved = self.wakes.save_event(NewWakeEvent {
            target: turn.conversation.clone(),
            target_kind: WakeTargetKind::Chat,
            bot_id: String::new(),
            target_device_id: self.own_device_id(),
            kind: turn.kind,
            dedup_key: turn.key,
            facts: turn.facts,
            run: String::new(),
            family,
            sources: turn.sources,
        })?;
        let first = matches!(saved, SaveWakeOutcome::Saved(_));
        if first {
            self.deliver_wakes_for(&turn.conversation);
        }
        Ok(first)
    }

    /// Answers one question about Build. `asked` is `{ "ask": "...", ... }`.
    pub(crate) async fn handle_build(
        self: &Arc<Self>,
        area: &str,
        asked: Value,
        caller: Caller,
    ) -> Result<Value, String> {
        if self.account_id().is_empty() {
            return Err("Sign in to Misty first.".into());
        }
        match area {
            "proof" => proof::handle(self, asked, caller).await,
            "fixes" => fixes::handle(self, asked, caller).await,
            "chats" => chats::handle(self, asked, caller).await,
            "machines" => machines::handle(self, asked, caller).await,
            "sharing" => sharing::handle(self, asked, caller).await,
            "swarms" => swarms::handle(self, asked, caller).await,
            "triggers" => self.handle_triggers(asked).await,
            "command" => chats::command(self, &asked, &caller),
            _ => Err("This version of Misty doesn't know that.".into()),
        }
    }

    /// Tells every open window, and the owner's devices that follow this computer, that something changed.
    pub(crate) fn tell_build(&self, area: &str, event: Value) {
        if area == "machines" {
            // A preview may have started or stopped, which the people the chat is shared with see too.
            self.build.sharing.look_again();
        }
        let event = json!({ "area": area, "event": event }).to_string();
        self.clients.broadcast(HostEvent::Build { event });
    }

    /// Goes on with what was under way when the program last stopped.
    pub(super) fn keep_build(self: &Arc<Self>) {
        proof::keep(self);
        fixes::keep(self);
        chats::keep(self);
        machines::keep(self);
        sharing::keep(self);
        swarms::keep(self);
    }

    /// A chat's turn is over: `done`, `failed` or `stopped`.
    pub(crate) fn build_turn_ended(
        self: &Arc<Self>,
        conversation: &str,
        run_id: &str,
        family: &str,
        state: &str,
    ) {
        if conversation.is_empty() {
            return;
        }
        let ended = TurnEnd {
            conversation,
            run_id,
            family,
            state,
        };
        chats::turn_ended(self, &ended);
        proof::turn_ended(self, &ended);
        fixes::turn_ended(self, &ended);
        swarms::turn_ended(self, &ended);
        machines::turn_ended(self, &ended);
        sharing::turn_ended(self, &ended);
        self.workflow_chat_ended(&ended);
    }
}

pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| i64::try_from(now.as_secs()).unwrap_or(i64::MAX))
}

pub(crate) struct TurnEnd<'a> {
    pub conversation: &'a str,
    pub run_id: &'a str,
    /// Starts with `OWN_FAMILY` when Misty started the turn.
    pub family: &'a str,
    pub state: &'a str,
}

/// Reads a text field that has to be there.
pub(crate) fn text<'a>(asked: &'a Value, name: &str) -> Result<&'a str, String> {
    asked[name]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("Missing {name}."))
}
