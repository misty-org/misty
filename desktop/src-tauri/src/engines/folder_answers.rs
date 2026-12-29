//! What the person's answers about folders mean for an engine's own file tools, which don't go
//! through Misty's. An engine gets the folders the agent may change as extra folders to work in, and
//! is told to keep out of the ones closed to the agent. Both are read again for each message, and a
//! changed list opens the engine anew, so a new folder counts from the next message on. Taking one
//! back ends the agent's runs (`file_grants::taken_back`). What an engine asks Misty about in between
//! is checked against the answers of that moment.
//!
//! An engine that can't be told about a closed folder doesn't start where it could reach it
//! (`cannot_start`).
use std::path::{Path, PathBuf};

use misty_core::files::Access;

use misty_agents::engine::engine::{AcpFlavor, EngineKind};

use super::gate_policy::{real_path, RequestKind, Touches};
use super::{kept_out, SendRequest};
use crate::agents::file_grants;
use crate::files::{
    agent_access,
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
    // An engine can't open a folder inside one it is kept out of. Where a closed folder holds the
    // run's own folder, or one the person gave, everything beside that one is closed instead.
    let mut used: Vec<PathBuf> = dirs.iter().map(PathBuf::from).collect();
    used.push(workspace.to_path_buf());
    let mut closed = Vec::new();
    for refusal in agent_access::refusals(connection, agent)? {
        let moved = agent_access::moved_to(&refusal);
        if let Some(now) = &moved {
            agent_access::follow(connection, &refusal, now)?;
        }
        for root in std::iter::once(refusal.root).chain(moved) {
            for shut in kept_out::around(&root, &used)? {
                closed.push((shut, refusal.access));
            }
        }
    }
    Ok(Folders { dirs, closed })
}

/// Why an engine can't start: a folder is closed to the agent, and the engine could still get in.
/// Claude Code and Codex are kept out by their sandbox. Grok's own tools take rules, but what it
/// runs doesn't. The others take neither, and only ask before they leave the folders they work in.
pub(super) fn cannot_start(
    kind: EngineKind,
    full_access: bool,
    workspace: &str,
    folders: &Folders,
) -> Option<String> {
    let (told, name) = match kind {
        EngineKind::Claude | EngineKind::Codex => return None,
        EngineKind::Acp(flavor) => (flavor == AcpFlavor::Grok, super::engine_name(kind.id())),
    };
    if full_access {
        let (folder, _) = folders.closed.first()?;
        return Some(format!(
            "\u{201c}{}\u{201d} is closed to this agent, and {name} can't be kept out of it in Full \
             access. Choose another mode, or change the folder in Settings, under Agents.",
            folder.display()
        ));
    }
    let works_in = |folder: &Path| {
        let own = std::iter::once(workspace).chain(folders.dirs.iter().map(String::as_str));
        own.map(Path::new)
            .any(|dir| inside(folder, &real_path(dir).unwrap_or_else(|| dir.to_path_buf())))
    };
    let (folder, _) = folders
        .closed
        .iter()
        .find(|(folder, _)| !told && works_in(folder))?;
    Some(format!(
        "\u{201c}{}\u{201d} is closed to this agent and is in a folder it works in, and {name} can't \
         be kept out of it. Use Claude Code or Codex here, or change the folder in Settings, under \
         Agents.",
        folder.display()
    ))
}

/// `notes` is where the agent keeps its own notes for the project.
pub(super) fn for_launch(
    run_id: &str,
    workspace: &str,
    notes: Option<&Path>,
) -> Result<Folders, String> {
    let mut shared: Vec<String> = notes
        .filter(|folder| misty_core::files::fs::is_dir(folder))
        .map(|folder| folder.to_string_lossy().into_owned())
        .into_iter()
        .collect();
    let attached = super::run_prompt::attached_files_dir(run_id);
    if misty_core::files::fs::is_dir(&attached) {
        shared.push(attached.to_string_lossy().into_owned());
    }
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

/// Rules in the form Claude Code and Grok share, that keep their file tools out of a folder, or away
/// from a file.
#[allow(
    clippy::disallowed_methods,
    reason = "looks only at whether a path that is closed to the agent is a file"
)]
pub(super) fn deny_rules(
    closed: &[ClosedFolder],
    absolute: impl Fn(&Path) -> String,
) -> Vec<String> {
    closed
        .iter()
        .flat_map(|(root, access)| {
            let mut path = pattern(&absolute(root));
            if !root.is_file() {
                path.push_str("/**");
            }
            let read = (*access == Access::Read).then(|| format!("Read({path})"));
            read.into_iter().chain([format!("Edit({path})")])
        })
        .collect()
}

/// Every rule a run of Claude Code or Grok starts with: other chats, what no engine may read, and
/// the folders closed to the agent.
pub(super) fn rules_for(
    req: &SendRequest,
    absolute: impl Fn(&Path) -> String,
) -> Result<Vec<String>, String> {
    let mut closed: Vec<ClosedFolder> = kept_out::apart(req)?
        .into_iter()
        .map(|place| (place, Access::Read))
        .collect();
    closed.extend(req.closed_folders.iter().cloned());
    let mut rules = super::transcripts::tool_read_rules(&absolute);
    rules.extend(deny_rules(&closed, &absolute));
    Ok(rules)
}

/// Whether a folder is inside one that is closed to reading.
pub(super) fn closed_to_reading(closed: &[ClosedFolder], folder: &Path) -> bool {
    closed
        .iter()
        .any(|(root, access)| *access == Access::Read && inside(folder, root))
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
