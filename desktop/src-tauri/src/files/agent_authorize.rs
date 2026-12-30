// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! The one check every agent's file tool passes, for every path it names, after the disk gate's
//! own: the path is spelled without `..`; it resolves, through every link, to where the agent is
//! allowed (inside a folder lent to it with the access it needs, its own chat's folder or the one its
//! run works in, and not in one the person closed to it; `agent_ask.rs` asks them first about any
//! other); a write never touches the files that tell agents how to work (`misty_core::files::agent_names`,
//! alongside the secrets and `.git` the disk gate already closes); and the decision, allowed or
//! not, is written to `agent_file_audit` before the tool answers. A tool call runs on one blocking thread, so the
//! caller travels with it there (`within`), and every `admit` on that thread is checked against it, as
//! is every folder and file the tool then opens.
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use misty_core::files::{
    agent_files::Want,
    agent_names::{protected, THEIRS},
    disk::{agent_rule::Shut, with_agent_rule, AgentRule},
    Access,
};
use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::{
    agent_access,
    agent_reach::{Reach, Standing},
    db,
};

pub(crate) use misty_core::files::agent_names::{inside, shown};

/// Where the answers about a caller are kept.
#[derive(Clone)]
pub(crate) enum Kept {
    App(AppHandle),
    #[cfg(test)]
    Store(misty_core::storage::store::Store),
}

#[derive(Clone)]
pub(crate) struct AgentCaller {
    pub(crate) kept: Kept,
    pub(crate) agent: String,
    pub(crate) chat: String,
    pub(crate) run: String,
    pub(crate) op: String,
}

impl AgentCaller {
    pub(crate) fn app(&self) -> Result<&AppHandle, String> {
        match &self.kept {
            Kept::App(app) => Ok(app),
            #[cfg(test)]
            Kept::Store(_) => Err("Misty isn't running here.".into()),
        }
    }

    pub(crate) fn db<T>(
        &self,
        work: impl FnOnce(&mut rusqlite::Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        match &self.kept {
            Kept::App(app) => db::with(app, work),
            #[cfg(test)]
            Kept::Store(store) => work(&mut store.connect().map_err(|error| error.to_string())?),
        }
    }
}

thread_local! {
    static CALLER: RefCell<Option<AgentCaller>> = const { RefCell::new(None) };
}

struct Clear;

impl Drop for Clear {
    fn drop(&mut self) {
        CALLER.with(|caller| caller.borrow_mut().take());
    }
}

/// Does an agent's work on this thread. What it opens is checked against the person's answers where
/// it really is, and not only by the path the call named.
pub(crate) fn within<T>(caller: AgentCaller, work: impl FnOnce() -> T) -> T {
    let rule = AgentRule {
        own: own_among_mistys(&caller),
        shut: Some(shut_to(&caller)),
    };
    CALLER.with(|slot| *slot.borrow_mut() = Some(caller));
    let _clear = Clear;
    with_agent_rule(rule, work)
}

/// Looks at paths for an agent, before its call is let through.
pub(crate) fn looking_for<T>(caller: &AgentCaller, work: impl FnOnce() -> T) -> T {
    let rule = AgentRule {
        own: own_among_mistys(caller),
        shut: None,
    };
    with_agent_rule(rule, work)
}

/// How long a call goes by the answers it read. One that takes long sees a folder taken back.
const ANSWERS_HOLD: Duration = Duration::from_secs(1);

fn shut_to(caller: &AgentCaller) -> Shut {
    let caller = caller.clone();
    let known: RefCell<Option<(Instant, Option<Reach>)>> = RefCell::new(None);
    Rc::new(move |path, access| {
        if access == Access::Write && protected(path).is_some() {
            return Some(THEIRS);
        }
        let mut known = known.borrow_mut();
        if known
            .as_ref()
            .is_none_or(|(read, _)| read.elapsed() > ANSWERS_HOLD)
        {
            *known = Some((Instant::now(), reach(&caller).ok()));
        }
        let reach = known.as_ref().and_then(|(_, reach)| reach.as_ref());
        match reach.map(|reach| reach.standing(path, access)) {
            Some(Standing::Open { .. }) => None,
            _ => Some("The person hasn't let you use that folder."),
        }
    })
}

pub(crate) fn caller() -> Option<AgentCaller> {
    CALLER.with(|slot| slot.borrow().clone())
}

/// Where a path really is, written as the person's answers are.
pub(crate) fn resolve(path: &Path) -> Result<PathBuf, String> {
    real_of(&Want::one(path, Access::Read))
}

/// `resolve` for a path a call names.
pub(crate) fn real_of(want: &Want) -> Result<PathBuf, String> {
    want.real()
        .map(|real| crate::agents::shared_folders::plain_path(&real))
}

pub(crate) fn chat_folder(caller: &AgentCaller) -> Option<PathBuf> {
    let store = match &caller.kept {
        Kept::App(app) => app
            .try_state::<crate::app::runtime::MistyRuntime>()?
            .environment
            .store(),
        #[cfg(test)]
        Kept::Store(store) => store.clone(),
    };
    let folder = if caller.chat.is_empty() {
        crate::engines::chat_folder::run_folder(&store, &caller.run)
    } else {
        crate::engines::chat_folder::current(&store, &caller.chat)
    };
    folder.and_then(|folder| crate::agents::canonical(folder).ok())
}

/// The folders that are the agent's own: its chat's, and the one its run works in now.
fn own_folders(caller: &AgentCaller) -> Vec<PathBuf> {
    let works_in = crate::engines::runs::folder_of(&caller.run)
        .filter(|folder| folder.is_absolute())
        .and_then(|folder| crate::agents::canonical(folder).ok());
    chat_folder(caller).into_iter().chain(works_in).collect()
}

/// Those of them that Misty made among its own data.
fn own_among_mistys(caller: &AgentCaller) -> Vec<PathBuf> {
    let misty = misty_core::files::paths::misty_root_dir()
        .and_then(|root| misty_core::files::resolve_real_path(&root).ok());
    let Some(misty) = misty else {
        return Vec::new();
    };
    own_folders(caller)
        .into_iter()
        .filter(|folder| inside(folder, &misty) && !inside(&misty, folder))
        .collect()
}

pub(crate) struct Decision {
    grant: Option<String>,
    /// Where the path led when this was decided.
    real: PathBuf,
}

/// What the person's answers say about this agent now.
pub(crate) fn reach(caller: &AgentCaller) -> Result<Reach, String> {
    let own = own_folders(caller);
    caller.db(|connection| Reach::load(connection, &caller.agent, &caller.run, own))
}

pub(crate) fn doing(access: Access) -> &'static str {
    match access {
        Access::Read => "read",
        Access::Write => "change",
    }
}

pub(crate) fn closed_text(folder: &Path, access: Access) -> String {
    format!(
        "The person said you may not {} files in {}, so they aren't asked again. Work without them. \
Nothing was done.",
        doing(access),
        shown(folder)
    )
}

/// An agent never changes the files that tell agents how to work.
pub(crate) fn instructions_stay(
    path: &Path,
    resolved: &Path,
    access: Access,
) -> Result<(), String> {
    if access == Access::Write {
        if let Some(name) = protected(path).or_else(|| protected(resolved)) {
            return Err(format!(
                "Agents don't change {name}: it tells agents how to work, so it stays the person's. Nothing was done."
            ));
        }
    }
    Ok(())
}

pub(crate) fn decide(caller: &AgentCaller, want: &Want) -> Result<Decision, String> {
    let (real, access) = (real_of(want)?, want.access);
    instructions_stay(&want.path, &real, access)?;
    let reach = reach(caller)?;
    let grant = match reach.standing(&real, access) {
        Standing::Open { grant } => grant,
        Standing::Closed { refusal, folder } => {
            caller.db(|connection| agent_access::follow(connection, &refusal, &folder))?;
            return Err(closed_text(&folder, access));
        }
        Standing::Outside => {
            return Err(format!(
            "You may not {} {} now. If you still need it, call the tool again and the person is \
asked. Nothing was done.",
            doing(access),
            shown(&real)
        ))
        }
    };
    if want.whole {
        whole(caller, &reach, &real, access)?;
    }
    Ok(Decision { grant, real })
}

/// What holds besides for a change or a copy that takes a folder with everything in it.
fn whole(caller: &AgentCaller, reach: &Reach, real: &Path, access: Access) -> Result<(), String> {
    if access == Access::Write && own_folders(caller).iter().any(|own| inside(own, real)) {
        return Err(
            "That is the whole folder this chat works in, so it stays where it is. Nothing was \
done."
                .into(),
        );
    }
    match reach.closed_within(real, access)? {
        Some(folder) => Err(holds_closed_text(&folder, access)),
        None => Ok(()),
    }
}

pub(crate) fn holds_closed_text(folder: &Path, access: Access) -> String {
    format!(
        "{} is inside, and the person said you may not {} files there. Take the other items one by \
one. Nothing was done.",
        shown(folder),
        doing(access)
    )
}

/// Decides about a path for the agent this thread works for, notes it, and says where the path leads.
pub(crate) fn authorize(want: &Want) -> Result<PathBuf, String> {
    let Some(caller) = caller() else {
        return real_of(want);
    };
    let decided = decide(&caller, want);
    let (grant, result, reason) = match &decided {
        Ok(decision) => (decision.grant.clone(), "ok", None),
        Err(reason) => (None, "denied", Some(reason.clone())),
    };
    record(
        &caller,
        &Entry {
            grant: grant.as_deref(),
            op: &caller.op,
            path: &want.path,
            result,
            reason: reason.as_deref(),
            content_hash: None,
            replaced: None,
            bytes: None,
        },
    )?;
    decided.map(|decision| decision.real)
}

pub(crate) struct Entry<'a> {
    pub(crate) grant: Option<&'a str>,
    pub(crate) op: &'a str,
    pub(crate) path: &'a Path,
    pub(crate) result: &'a str,
    pub(crate) reason: Option<&'a str>,
    pub(crate) content_hash: Option<&'a str>,
    pub(crate) replaced: Option<&'a str>,
    pub(crate) bytes: Option<u64>,
}

pub(crate) fn record(caller: &AgentCaller, entry: &Entry<'_>) -> Result<(), String> {
    caller.db(|connection| record_on(connection, &caller.agent, &caller.chat, entry))
}

pub(crate) fn record_on(
    connection: &rusqlite::Connection,
    agent: &str,
    chat: &str,
    entry: &Entry<'_>,
) -> Result<(), String> {
    connection
            .execute(
                "INSERT INTO agent_file_audit
                 (at, agent_id, chat_id, grant_id, op, path, result, reason, content_hash, replaced, bytes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    db::now_ms(),
                    agent,
                    chat,
                    entry.grant,
                    entry.op,
                    entry.path.to_string_lossy(),
                    entry.result,
                    entry.reason,
                    entry.content_hash,
                    entry.replaced,
                    entry.bytes.map(|bytes| bytes as i64),
                ],
            )
            .map_err(|error| format!("Misty couldn't note what the agent did: {error}"))?;
    connection
        .execute(
            "DELETE FROM agent_file_audit WHERE at < ?1",
            params![db::now_ms() - 30 * 24 * 60 * 60 * 1000],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// What an agent changed at a path, as `files.history` tells it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Change {
    at: i64,
    agent_id: String,
    op: String,
    content_hash: String,
    pub(crate) replaced: Option<String>,
    bytes: Option<i64>,
}

pub(crate) fn changes_at(path: &Path, most: usize) -> Result<Vec<Change>, String> {
    let caller = caller().ok_or("No agent is asking.")?;
    caller.db(|connection| {
        let mut statement = connection
            .prepare(
                "SELECT at, agent_id, op, content_hash, replaced, bytes FROM agent_file_audit
                 WHERE path = ?1 AND result = 'ok' AND content_hash IS NOT NULL
                 ORDER BY at DESC, id DESC
                 LIMIT ?2",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![path.to_string_lossy(), most as i64], |row| {
                Ok(Change {
                    at: row.get(0)?,
                    agent_id: row.get(1)?,
                    op: row.get(2)?,
                    content_hash: row.get(3)?,
                    replaced: row.get(4)?,
                    bytes: row.get(5)?,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|error| error.to_string())
    })
}

#[cfg(all(test, unix))]
#[path = "agent_authorize_tests.rs"]
mod path_tests;
