//! What was said in the chats this computer runs for one project. The app saves them; here they are only read, and
//! nothing is made or moved when they aren't there.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;

use super::*;
use crate::tools::command_line;

/// The newest turns that are looked through. What is older, Misty's own memory still knows.
const MOST_TURNS: i64 = 300;
const MOST_BYTES: usize = 48 * 1024 * 1024;
const BOT: &str = "bot:";
/// Misty's tools whose answers may hold what someone marked private, or a channel, DM or group. The server keeps the
/// same list for its own memory.
const SPACE_DOMAINS: &[&str] = &[
    "spaces", "teams", "library", "calendar", "pages", "docs", "sheets", "slides", "canvas",
    "notebook", "chats", "bots",
];

/// Where the app keeps its conversations.
pub fn app_database() -> Option<PathBuf> {
    let root = misty_core::files::paths::misty_root_dir()?;
    let folder = if cfg!(debug_assertions) {
        misty_core::files::paths::profile().relative()
    } else {
        installed_folder(&root)?
    };
    Some(root.join(folder).join("data").join("misty.db"))
}

/// An installed app has a folder for each version, and says which one it uses.
pub(super) fn installed_folder(root: &Path) -> Option<PathBuf> {
    let named = misty_core::files::conf::read(root).ok()??.root?;
    misty_core::files::conf::folder_of(&named, root)
        .ok()
        .filter(|folder| folder.starts_with(misty_core::files::paths::RELEASE_FOLDER))
}

pub(super) fn open(db: &Path) -> rusqlite::Result<Option<Connection>> {
    if !misty_core::files::fs::is_file(db) {
        return Ok(None);
    }
    let connection =
        misty_core::files::fs::open_sqlite_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.busy_timeout(std::time::Duration::from_secs(2))?;
    Ok(Some(connection))
}

/// The workspace a chat belongs to. None for a Bot's conversation, and for one that this computer doesn't keep.
pub(super) fn workspace_of(
    connection: &Connection,
    chat: &Chat<'_>,
) -> rusqlite::Result<Option<String>> {
    let kept: Option<String> = connection
        .query_row(
            "SELECT workspace_id FROM conversations WHERE account = ?1 AND id = ?2",
            params![chat.account, chat.id],
            |row| row.get(0),
        )
        .optional()?;
    // Some chats go by another name with their agent. Those are known by their project's folder.
    let workspace = match kept {
        Some(workspace) => Some(workspace),
        None => connection
            .query_row(
                "SELECT workspace_id FROM conversations
                 WHERE account = ?1 AND folder <> '' AND folder = ?2 AND workspace_id NOT LIKE 'bot:%' LIMIT 1",
                params![chat.account, chat.folder.to_string_lossy()],
                |row| row.get(0),
            )
            .optional()?,
    };
    Ok(workspace.filter(|workspace| !workspace.is_empty() && !workspace.starts_with(BOT)))
}

#[derive(Deserialize)]
struct SavedTurn {
    run: SavedRun,
    events: Vec<SavedEvent>,
}

#[derive(Deserialize)]
struct SavedRun {
    prompt: String,
    by_itself: Option<bool>,
}

#[derive(Deserialize)]
struct SavedEvent {
    kind: String,
    payload: SavedPayload,
}

#[derive(Deserialize)]
struct SavedPayload {
    text: Option<String>,
    delta: Option<String>,
    item: Option<SavedStep>,
}

#[derive(Deserialize)]
struct SavedStep {
    r#type: Option<String>,
    kind: Option<String>,
    name: Option<String>,
    server: Option<String>,
    input: Option<serde_json::Value>,
    command: Option<String>,
}

/// What may be recalled of a turn.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Said {
    /// What the person typed. Nothing when the chat went on by itself.
    pub asked: String,
    /// The answer. Nothing when the agent opened something of a Space or a calendar on the way, because it could repeat
    /// a private page or message.
    pub answered: String,
    /// The agent read something on the way that others may have written.
    pub outside: bool,
}

/// Reads a saved turn the way the server does for its memory. One that can't be read can't be vouched for.
pub(super) fn said_in(document: &str) -> Option<Said> {
    let turn: SavedTurn = serde_json::from_str(document).ok()?;
    let by_itself = turn.run.by_itself == Some(true);
    let mut said = Said {
        // What the agents of a chat reported is in the request it went on with.
        outside: by_itself,
        ..Said::default()
    };
    let mut private = false;
    for SavedEvent { kind, payload } in turn.events {
        if matches!(kind.as_str(), "message" | "text_delta") {
            let text = payload.delta.unwrap_or_default() + &payload.text.unwrap_or_default();
            if !text.trim().is_empty() {
                text.trim().clone_into(&mut said.answered);
            }
        }
        let Some(step) = payload.item else { continue };
        let (name, server) = (
            step.name.unwrap_or_default(),
            step.server.unwrap_or_default(),
        );
        let mut areas = Vec::new();
        match step.r#type.as_deref() {
            Some("search") => said.outside |= step.kind.as_deref() == Some("web"),
            Some("tool") => {
                let own = name.strip_prefix("mcp__misty__");
                let tool = own.unwrap_or(&name);
                if (server == "misty" || own.is_some()) && tool == "misty" {
                    let run = step.input.as_ref().and_then(|input| input["run"].as_str());
                    // Without its command nobody can say what it read.
                    areas = run.map_or_else(|| vec![None], command_line::areas_typed);
                } else if server == "misty" || own.is_some() {
                    let domain = tool.split(['.', '_']).find(|part| !part.is_empty());
                    private |= domain.is_some_and(|domain| SPACE_DOMAINS.contains(&domain));
                    said.outside |= domain == Some("browser");
                } else {
                    said.outside |=
                        !server.is_empty() || name.starts_with("mcp__") || name.starts_with("Web");
                }
            }
            Some("command") => {
                areas = command_line::areas_in(&step.command.unwrap_or_default());
            }
            _ => {}
        }
        for area in areas {
            private |= area.is_none_or(|area| SPACE_DOMAINS.contains(&area));
            said.outside |= area.is_none_or(|area| area == "browser");
        }
    }
    if private {
        said.answered.clear();
    }
    if !by_itself {
        turn.run.prompt.trim().clone_into(&mut said.asked);
    }
    Some(said)
}

/// The finished turns of a workspace's chats, newest first.
pub(super) fn chat_chunks(
    connection: &Connection,
    account: &str,
    workspace: &str,
    into: &mut Vec<Chunk>,
) -> rusqlite::Result<()> {
    let mut newest = connection.prepare(
        "SELECT turns.conversation, turns.id, strftime('%Y-%m-%d', turns.started_at / 1000, 'unixepoch')
         FROM conversations JOIN conversation_turns AS turns
              ON turns.account = conversations.account AND turns.conversation = conversations.id
         WHERE conversations.account = ?1 AND conversations.workspace_id = ?2 AND conversations.forgotten = 0
         ORDER BY turns.started_at DESC, turns.id DESC LIMIT ?3",
    )?;
    let turns = newest
        .query_map(params![account, workspace, MOST_TURNS], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut document = connection.prepare(
        "SELECT document FROM conversation_turns
         WHERE account = ?1 AND conversation = ?2 AND id = ?3 AND state = 'completed'",
    )?;
    let mut read = 0;
    for (conversation, id, day) in turns {
        let saved: Option<String> = document
            .query_row(params![account, conversation, id], |row| row.get(0))
            .optional()?;
        let Some(saved) = saved else { continue };
        read += saved.len();
        if read > MOST_BYTES {
            break;
        }
        let Some(said) = said_in(&saved) else {
            continue;
        };
        chunks(&format!("chat, you, {day}"), &said.asked, false, into);
        chunks(
            &format!("chat, me, {day}"),
            &said.answered,
            said.outside,
            into,
        );
    }
    Ok(())
}
