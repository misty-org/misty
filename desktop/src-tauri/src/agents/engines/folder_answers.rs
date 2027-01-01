//! What the person's answers about folders mean for an engine's own file tools, which don't go
//! through Misty's. An engine gets the folders the agent may change as extra folders to work in, and
//! is told to keep out of the ones closed to the agent. Both are read again for each message, and a
//! changed list opens the engine anew, so a new folder counts from the next message on. Taking one
//! back ends the agent's runs (`file_grants::taken_back`). What an engine asks Misty about in between
//! is checked against the answers of that moment.
//!
//! An engine that can't be told about a closed folder doesn't start where it could reach it
//! (`cannot_start`).
pub(crate) use misty_agents::starts::folder_answers::*;
use std::path::{Path, PathBuf};

use super::gate_policy::real_path;
use crate::agents::file_grants;
use crate::files::agent_reach::Reach;

pub(super) fn agent_of(run_id: &str) -> String {
    super::runs::request_of(run_id)
        .and_then(|body| body["agent_id"].as_str().map(str::to_owned))
        .unwrap_or_default()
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
