//! What the person's answers about folders mean for an engine's own file tools, which don't go
//! through Misty's. An engine gets the folders the agent may change as extra folders to work in, and
//! is told to keep out of the ones closed to the agent. Both are read again for each message, and a
//! changed list opens the engine anew, so a new folder counts from the next message on. Taking one
//! back ends the agent's runs (`file_grants::taken_back`). What an engine asks Misty about in between
//! is checked against the answers of that moment.
//!
//! An engine that can't be told about a closed folder doesn't start where it could reach it
//! (`cannot_start`).

use super::gate_policy::{real_path, RequestKind, Touches};
use super::{kept_out, SendRequest};
use crate::engine::engine::{AcpFlavor, EngineKind};
use crate::starts::file_grants;
use crate::starts::files::agent_access;
use crate::starts::files::agent_authorize::{closed_text, inside};
use crate::starts::files::agent_reach::{Reach, Standing};
use misty_core::files::Access;
use std::path::{Path, PathBuf};

/// A folder closed to the agent: `Read` for everything, `Write` only for changes.
pub type ClosedFolder = (PathBuf, Access);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Folders {
    pub dirs: Vec<String>,
    pub closed: Vec<ClosedFolder>,
}

/// Adds the agent's own folders to the ones every engine gets, without any that is closed to it.
pub fn for_agent(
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
pub fn cannot_start(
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
             access. Choose another mode, or change the folder in Hub, under Permits.",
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
         be kept out of it. Use Claude Code or Codex here, or change the folder in Hub, under \
         Agents.",
        folder.display()
    ))
}

/// `notes` is where the agent keeps its own notes for the project.
pub fn for_launch(
    agent: &str,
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
    let Some(store) = super::kept::store() else {
        return Ok(Folders {
            dirs: shared,
            closed: Vec::new(),
        });
    };
    let workspace = real_path(Path::new(workspace)).unwrap_or_else(|| PathBuf::from(workspace));
    let connection = store
        .connect()
        .map_err(|error| format!("Misty's data couldn't be opened: {error}"))?;
    for_agent(&connection, agent, &workspace, shared)
}

pub fn pattern(path: &str) -> String {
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
pub fn deny_rules(closed: &[ClosedFolder], absolute: impl Fn(&Path) -> String) -> Vec<String> {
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
pub fn rules_for(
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
pub fn closed_to_reading(closed: &[ClosedFolder], folder: &Path) -> bool {
    closed
        .iter()
        .any(|(root, access)| *access == Access::Read && inside(folder, root))
}

/// Why an engine may not do what it asks Misty about, when that is in a closed folder.
pub fn refusal(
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
