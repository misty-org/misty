//! What the person's answers about folders mean for an engine's own file tools, which don't go
//! through Misty's. An engine gets the folders the agent may change as extra folders to work in, and
//! is told to keep out of the ones closed to the agent. Both are read again for each message, and a
//! changed list opens the engine anew, so an answer counts from the next message on. What an engine
//! asks Misty about in between is checked against the answers of that moment.
use std::path::{Path, PathBuf};

use ::files::Access;

use super::gate_policy::{real_path, RequestKind, Touches};
use crate::agents::file_grants;
use crate::files::{
    agent_access::{self, Refusal},
    agent_authorize::{closed_text, inside},
    agent_reach::{Reach, Standing},
};

/// A folder closed to the agent: `Read` for everything, `Write` only for changes.
pub type ClosedFolder = (PathBuf, Access);

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Folders {
    pub(super) dirs: Vec<String>,
    pub(super) closed: Vec<ClosedFolder>,
}

/// Adds the agent's own folders to the ones every engine gets, without any that is closed to it.
pub(super) fn for_agent(
    connection: &rusqlite::Connection,
    agent: &str,
    workspace: &Path,
    shared: Vec<String>,
) -> Result<Folders, String> {
    if agent.is_empty() {
        return Ok(Folders {
            dirs: shared,
            closed: Vec::new(),
        });
    }
    let reach = Reach::load(connection, agent, "", None)?;
    let open = |dir: &Path| {
        let real = real_path(dir).unwrap_or_else(|| dir.to_path_buf());
        !matches!(
            reach.standing(&real, Access::Write),
            Standing::Closed { .. }
        )
    };
    let mut dirs: Vec<String> = shared
        .into_iter()
        .filter(|dir| open(Path::new(dir)))
        .collect();
    for grant in file_grants::live_on(connection, agent)? {
        let root = grant.root.to_string_lossy().into_owned();
        if grant.caps.writes() && open(&grant.root) && !dirs.contains(&root) {
            dirs.push(root);
        }
    }
    // An engine can't open a folder inside one it is kept out of, so a closed folder that holds
    // the run's own folder, or one the person gave, isn't passed on.
    let holds_open = |root: &Path| {
        inside(workspace, root) || dirs.iter().any(|dir| inside(Path::new(dir), root))
    };
    let closed = agent_access::refusals(connection, agent, None)?
        .into_iter()
        .filter(|refusal| !holds_open(&refusal.root))
        .map(|Refusal { root, access, .. }| (root, access))
        .collect();
    Ok(Folders { dirs, closed })
}

pub(super) fn for_launch(
    state: &super::support::EngineState,
    run_id: &str,
    workspace: &str,
) -> Result<Folders, String> {
    let mut shared = Vec::new();
    let attached = super::run_prompt::attached_files_dir(run_id);
    if ::files::fs::is_dir(&attached) {
        shared.push(attached.to_string_lossy().into_owned());
    }
    shared.extend(state.db.granted_roots().unwrap_or_default());
    let agent = agent_of(run_id);
    let Some(app) = super::runs::app() else {
        return Ok(Folders {
            dirs: shared,
            closed: Vec::new(),
        });
    };
    let workspace = real_path(Path::new(workspace)).unwrap_or_else(|| PathBuf::from(workspace));
    crate::files::db::with(&app, |connection| {
        for_agent(connection, &agent, &workspace, shared)
    })
}

fn agent_of(run_id: &str) -> String {
    super::runs::request_of(run_id)
        .and_then(|body| body["agent_id"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn pattern(path: &str) -> String {
    let mut text = String::with_capacity(path.len());
    for c in path.chars() {
        if matches!(c, '*' | '?' | '[' | ']') {
            text.push('\\');
        }
        text.push(c);
    }
    text
}

/// Rules in the form Claude Code and Grok share, that keep their file tools out of a folder.
pub(super) fn deny_rules(
    closed: &[ClosedFolder],
    absolute: impl Fn(&Path) -> String,
) -> Vec<String> {
    closed
        .iter()
        .flat_map(|(root, access)| {
            let path = pattern(&absolute(root));
            let read = (*access == Access::Read).then(|| format!("Read({path}/**)"));
            read.into_iter().chain([format!("Edit({path}/**)")])
        })
        .collect()
}

/// Why an engine may not do what it asks Misty about, when that is in a closed folder.
pub(super) fn refusal(
    reach: &Reach,
    kind: RequestKind,
    touches: &Touches,
    folder: &Path,
) -> Option<String> {
    let Touches::Paths(paths) = touches else {
        return None;
    };
    let access = if kind == RequestKind::FileRead {
        Access::Read
    } else {
        Access::Write
    };
    paths.iter().find_map(|path| {
        let real = real_path(&folder.join(path))?;
        match reach.standing(&real, access) {
            Standing::Closed { folder, .. } => Some(closed_text(&folder, access)),
            _ => None,
        }
    })
}

/// The answers that count for a run now, and which of the folders it was opened with it still has.
pub(super) fn now(
    run_id: &str,
    folder: &Path,
    roots: &[PathBuf],
) -> Result<(Reach, Vec<PathBuf>), String> {
    let app = super::runs::app().ok_or("Misty hasn't started yet.")?;
    let agent = agent_of(run_id);
    let folder = real_path(folder).unwrap_or_else(|| folder.to_path_buf());
    crate::files::db::with(&app, |connection| {
        let reach = Reach::load(connection, &agent, run_id, Some(folder))?;
        Ok((reach, still_given(connection, &agent, roots)?))
    })
}

fn still_given(
    connection: &rusqlite::Connection,
    agent: &str,
    roots: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    let grants = file_grants::listed_on(connection, Some(agent), true)?;
    Ok(roots
        .iter()
        .enumerate()
        .filter(|(at, root)| {
            let mut own = grants
                .iter()
                .filter(|grant| grant.root == **root)
                .peekable();
            *at == 0 || own.peek().is_none() || own.any(|grant| grant.live() && grant.caps.writes())
        })
        .map(|(_, root)| root.clone())
        .collect())
}

#[cfg(all(test, unix))]
#[path = "folder_answers_tests.rs"]
mod tests;
