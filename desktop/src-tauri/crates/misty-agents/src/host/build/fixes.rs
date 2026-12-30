//! Looking after pull requests: auto-fix, auto-merge, and the one-time fix. It goes on with no window open and after a
//! restart. GitHub is read with the owner's own sign-in, the chat that wrote the code gets a turn for what is wrong, and
//! Misty itself checks and pushes the result.

mod asks;
mod blockers;
mod decide;
mod store;
mod work;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use misty_core::project::forge::branch;
use misty_core::project::forge::watch::{self, Repository};
use serde_json::{json, Value};

use super::{now, Caller, RemoteControl, TurnEnd, OWN_FAMILY};
use store::{Defaults, Row};

const TICK: Duration = Duration::from_secs(10);
/// Pull requests read at the same time.
const AT_ONCE: usize = 4;
/// A pull request nobody watches and nobody looked at for this long isn't read by itself.
const LOOKED_AT: Duration = Duration::from_secs(60 * 60);
/// How often a chat without a pull request is checked for one.
const SEARCH_AGAIN: Duration = Duration::from_secs(120);

#[derive(Default)]
pub(crate) struct Fixes {
    /// Held while one row is read, changed and written back.
    writing: Mutex<()>,
    /// Chats whose pull request is being read or worked on right now.
    busy: Mutex<HashSet<String>>,
    /// When a window or a phone last asked about a chat.
    asked: Mutex<HashMap<String, Instant>>,
    searched: Mutex<HashMap<String, Instant>>,
    /// Who may write to which repository, for a few minutes.
    writers: Mutex<HashMap<(String, String), (bool, Instant)>>,
}

/// One chat at a time. It is free again when this is dropped.
struct Busy {
    control: Arc<RemoteControl>,
    conversation: String,
}

impl Drop for Busy {
    fn drop(&mut self) {
        lock(&self.control.build.fixes.busy).remove(&self.conversation);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl RemoteControl {
    fn hold_pull(self: &Arc<Self>, conversation: &str) -> Option<Busy> {
        lock(&self.build.fixes.busy)
            .insert(conversation.to_owned())
            .then(|| Busy {
                control: self.clone(),
                conversation: conversation.to_owned(),
            })
    }

    /// Waits a moment for work on the same pull request to end.
    async fn wait_for_pull(self: &Arc<Self>, conversation: &str) -> Result<Busy, String> {
        for _ in 0..120 {
            if let Some(busy) = self.hold_pull(conversation) {
                return Ok(busy);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        Err("Misty is still working on this pull request. Try again in a moment.".into())
    }

    fn tell_pull(&self, conversation: &str) {
        self.tell_build("fixes", json!({ "conversation": conversation }));
    }

    /// Links the pull request of a chat's branch, with what its repository starts new ones with.
    async fn find_pull(
        self: &Arc<Self>,
        conversation: &str,
        folder: &str,
    ) -> Result<Option<Row>, String> {
        let place = std::path::PathBuf::from(folder);
        let found = blocking(move || {
            let branch = branch::branch_of(&place)?;
            Ok(match branch {
                Some(branch) => Some((Repository::of(&place)?, branch)),
                None => None,
            })
        })
        .await?;
        let Some((repository, branch)) = found else {
            return Ok(None);
        };
        let Some(number) = watch::for_branch(&repository, &branch).await? else {
            return Ok(None);
        };
        if self.was_unlinked(conversation, number)? {
            return Ok(None);
        }
        self.link_pull(conversation, folder, &repository, number)
            .await
            .map(Some)
    }

    async fn link_pull(
        self: &Arc<Self>,
        conversation: &str,
        folder: &str,
        repository: &Repository,
        number: u64,
    ) -> Result<Row, String> {
        let pull = watch::read(repository, number).await?;
        let place = std::path::PathBuf::from(folder);
        let shared = blocking(move || branch::shared_folder(&place)).await?;
        let defaults = self.pull_defaults(&shared)?;
        let mut row = Row {
            conversation: conversation.to_owned(),
            repository: repository.key(),
            shared,
            folder: folder.to_owned(),
            number,
            method: defaults.method.clone().unwrap_or_default(),
            ..Row::default()
        };
        // What it is like now. The switches come after it, so that nothing starts before the row is kept.
        decide::decide(&mut row, &pull, Vec::new(), now());
        let others = self.others_with_pull(&row)?;
        let started =
            pull.author.eq_ignore_ascii_case(&pull.viewer) && !pull.from_fork && pull.is_open();
        // Only pull requests the owner opened themselves start by themselves, and one chat at a time looks after one.
        if started && defaults.auto_fix && !others.iter().any(|other| other.auto_fix) {
            decide::begin_fixing(&mut row);
        }
        if started && defaults.auto_merge && !others.iter().any(|other| other.auto_merge) {
            decide::begin_merging(&mut row);
        }
        if row.auto_fix || row.auto_merge {
            row.next_look = now();
        }
        self.save_pull(&row)?;
        self.tell_pull(conversation);
        Ok(row)
    }

    fn defaults_of(&self, row: &Row) -> Defaults {
        self.pull_defaults(&row.shared).unwrap_or_default()
    }
}

/// Git and files, away from the threads everything else shares.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

pub(super) async fn handle(
    control: &Arc<RemoteControl>,
    asked: Value,
    caller: Caller,
) -> Result<Value, String> {
    asks::answer(control, asked, caller).await
}

/// Goes on with what was under way when the program last stopped. Rows are kept with the time of their next look, so
/// there is nothing else to bring back.
pub(super) fn keep(control: &Arc<RemoteControl>) {
    let weak = Arc::downgrade(control);
    control.runtime.spawn(async move {
        loop {
            tokio::time::sleep(TICK).await;
            let Some(control) = weak.upgrade() else {
                return;
            };
            if control.account_id().is_empty() {
                continue;
            }
            match control.due_pulls() {
                Ok(rows) => look_at(&control, rows),
                Err(why) => {
                    tracing::warn!(%why, "the pull requests to look after couldn't be read")
                }
            }
        }
    });
}

fn look_at(control: &Arc<RemoteControl>, rows: Vec<Row>) {
    for row in rows {
        let watched = row.auto_fix || row.auto_merge || row.pass.is_some();
        let looked_at = lock(&control.build.fixes.asked)
            .get(&row.conversation)
            .is_some_and(|at| at.elapsed() < LOOKED_AT);
        if !watched && !looked_at {
            continue;
        }
        if lock(&control.build.fixes.busy).len() >= AT_ONCE {
            return;
        }
        let Some(busy) = control.hold_pull(&row.conversation) else {
            continue;
        };
        let this = control.clone();
        control.runtime.spawn(async move {
            work::look(&this, &row.conversation).await;
            drop(busy);
        });
    }
}

pub(super) fn turn_ended(control: &Arc<RemoteControl>, ended: &TurnEnd<'_>) {
    let conversation = ended.conversation.to_owned();
    let family = ended.family.to_owned();
    let state = ended.state.to_owned();
    let this = control.clone();
    control.runtime.spawn(async move {
        let row = match this.pull_row(&conversation) {
            Ok(row) => row,
            Err(why) => {
                tracing::warn!(%why, "a chat's pull request couldn't be read");
                return;
            }
        };
        let Some(row) = row else {
            look_for_one(&this, &conversation).await;
            return;
        };
        if row.pass.as_ref().is_some_and(|pass| pass.family == family) {
            match this.wait_for_pull(&conversation).await {
                Ok(busy) => {
                    work::end_pass(&this, &conversation, &family, &state).await;
                    drop(busy);
                }
                // The loop finds a pass whose turn is gone and ends it.
                Err(why) => tracing::warn!(%why, "a pass has to end later"),
            }
            return;
        }
        if !family.starts_with(OWN_FAMILY) {
            // The owner, or another person they let write here, did something: the passes count from the start again.
            let changed = this.change_pull(&conversation, |row| {
                row.passes = 0;
                if row.auto_fix || row.auto_merge {
                    row.next_look = row.next_look.min(now() + 5);
                }
            });
            if let Err(why) = changed {
                tracing::warn!(%why, "a chat's pull request couldn't be kept");
            }
        }
    });
}

/// The agent may have opened a pull request in this turn.
async fn look_for_one(control: &Arc<RemoteControl>, conversation: &str) {
    {
        let mut searched = lock(&control.build.fixes.searched);
        searched.retain(|_, at| at.elapsed() < SEARCH_AGAIN);
        if searched.contains_key(conversation) {
            return;
        }
        searched.insert(conversation.to_owned(), Instant::now());
    }
    let folder = match control.wakes.load_chat_wake_context(conversation) {
        Ok(Some(context)) if !context.folder.trim().is_empty() => context.folder,
        _ => return,
    };
    let Some(_busy) = control.hold_pull(conversation) else {
        return;
    };
    if let Err(why) = control.find_pull(conversation, folder.trim()).await {
        // Most folders have no pull request on GitHub, so this isn't something to tell anyone.
        tracing::debug!(%why, "no pull request was found for a chat");
    }
}
