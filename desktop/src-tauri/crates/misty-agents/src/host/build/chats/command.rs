//! What the `misty` command asks: which chats there are, a new one, a message to one, how one goes, and a session of an
//! agent in the owner's terminal to take over. Only the owner's own terminal on this computer gets here.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use misty_core::project::git::Repo;
use misty_core::protocol::AuthState;
use rusqlite::{params, OpenFlags, OptionalExtension as _};
use serde_json::{json, Value};

use super::{ids, now, text, RemoteControl, TABLES};
use crate::engine::items::{ItemBody, ItemStatus};
use crate::engine::output::EngineOutput;
use crate::engine::EngineKind;
use crate::host::build::new_chats::{NewChat, StartedBy};
use crate::host::build::{Caller, OwnTurn};
use crate::host::remote::remote_control::computer_name;
use crate::host::runs::wakes::{WakeKind, WakeSources};

const HANDED: &str = "CREATE TABLE IF NOT EXISTS build_chat_handed (
    account TEXT NOT NULL, id TEXT NOT NULL, engine TEXT NOT NULL, session TEXT NOT NULL,
    path TEXT NOT NULL, folder TEXT NOT NULL, title TEXT NOT NULL, at INTEGER NOT NULL,
    PRIMARY KEY (account, id));";

/// As much as a chat takes in one message of its owner (`WakeKind::most_facts`).
const MOST_MESSAGE: usize = 16_000;
const LISTED: usize = 200;
const TITLE: usize = 60;
const MOST_ITEM: usize = 8_000;

struct Known {
    id: String,
    title: String,
    engine: String,
    folder: String,
    at_ms: i64,
}

fn said(why: impl std::fmt::Display) -> String {
    why.to_string()
}

/// The Build chats of this computer, newest first. The app keeps them; here they are only read.
fn known(control: &RemoteControl) -> Result<Vec<Known>, String> {
    let account = control.account_id();
    let mut chats: Vec<Known> = Vec::new();
    let kept = crate::recall::app_database().filter(|db| misty_core::files::fs::is_file(db));
    if let Some(path) = kept {
        let db =
            misty_core::files::fs::open_sqlite_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(said)?;
        db.busy_timeout(std::time::Duration::from_secs(2))
            .map_err(said)?;
        let mut read = db
            .prepare(
                "SELECT c.id, c.title, c.engine_id, c.folder, MAX(t.started_at) AS at
                 FROM conversations AS c JOIN conversation_turns AS t
                   ON t.account = c.account AND t.conversation = c.id
                 WHERE c.account = ?1 AND c.forgotten = 0 AND c.id LIKE 'bthr!_%' ESCAPE '!'
                 GROUP BY c.id ORDER BY at DESC LIMIT 1000",
            )
            .map_err(said)?;
        let rows = read
            .query_map([&account], |row| {
                Ok(Known {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    engine: row.get(2)?,
                    folder: row.get(3)?,
                    at_ms: row.get(4)?,
                })
            })
            .map_err(said)?;
        for row in rows {
            chats.push(row.map_err(said)?);
        }
    }
    // A chat Misty started is only in the app's store once a window showed it.
    if let Some(new) = control.new_build_chats()?["chats"].as_array() {
        for chat in new {
            let field = |name: &str| chat[name].as_str().unwrap_or_default().to_owned();
            if chats.iter().any(|known| known.id == field("id")) {
                continue;
            }
            chats.insert(
                0,
                Known {
                    id: field("id"),
                    title: field("title"),
                    engine: field("engine"),
                    folder: field("checkout"),
                    at_ms: 0,
                },
            );
        }
    }
    Ok(chats)
}

/// The chat meant by its id, or by the start of it.
fn one(control: &RemoteControl, asked: &Value) -> Result<Known, String> {
    let wanted = text(asked, "conversation")?;
    let mut fits: Vec<Known> = known(control)?
        .into_iter()
        .filter(|chat| {
            chat.id.starts_with(wanted)
                || chat
                    .id
                    .strip_prefix("bthr_")
                    .is_some_and(|short| short.starts_with(wanted))
        })
        .collect();
    match fits.len() {
        0 => Err(format!(
            "There is no chat {wanted} on this computer. See `misty list`."
        )),
        1 => Ok(fits.remove(0)),
        _ => Err(format!(
            "More than one chat starts with {wanted}. Write more of it."
        )),
    }
}

fn list(control: &RemoteControl, asked: &Value) -> Result<Value, String> {
    let folder = asked["folder"].as_str().map(Path::new);
    let chats: Vec<Value> = known(control)?
        .into_iter()
        .filter(|chat| folder.is_none_or(|folder| Path::new(&chat.folder).starts_with(folder)))
        .take(LISTED)
        .map(|chat| {
            json!({
                "id": chat.id, "title": chat.title, "engine": chat.engine, "folder": chat.folder,
                "at_ms": chat.at_ms, "working": control.turn_is_open(&chat.id),
            })
        })
        .collect();
    Ok(json!({ "chats": chats }))
}

fn message(asked: &Value) -> Result<String, String> {
    let message = text(asked, "text")?;
    if message.chars().count() > MOST_MESSAGE {
        return Err(format!("Write {MOST_MESSAGE} characters at most."));
    }
    Ok(message.to_owned())
}

/// The agents that are installed here and not signed out.
fn agent(control: &RemoteControl, wanted: &str) -> Result<EngineKind, String> {
    let agents = control.providers.probe(&computer_name(), false);
    let mut ready = EngineKind::ALL.into_iter().filter(|kind| {
        agents.iter().any(|agent| {
            agent.id == kind.id()
                && agent.installed
                && !matches!(agent.auth_state, AuthState::SignedOut | AuthState::Expired)
        })
    });
    if wanted.is_empty() {
        return ready
            .next()
            .ok_or_else(|| "No agent is signed in on this computer.".into());
    }
    ready
        .find(|kind| kind.id() == wanted)
        .ok_or_else(|| format!("{wanted} isn't installed or signed in on this computer."))
}

struct Place {
    folder: PathBuf,
    checkout: PathBuf,
    branch: String,
}

/// Where a chat started in a folder belongs: its repository, or the worktree of it the owner stands in. The folder has
/// to be open in Misty already, so the command opens nothing by itself.
fn place(control: &RemoteControl, raw: &str) -> Result<Place, String> {
    let open = |path: &Path| control.project_bridge.folders.open(path).ok();
    let asked = open(Path::new(raw)).ok_or_else(|| {
        format!("{raw} isn't open in Misty on this computer. Add it to Build first.")
    })?;
    let root = crate::host::projects::git::repository(&asked)
        .ok()
        .and_then(|(root, _)| open(&root));
    let Some(checkout) = root else {
        return Ok(Place {
            folder: asked.clone(),
            checkout: asked,
            branch: String::new(),
        });
    };
    let branch = Repo::read(&checkout)
        .ok()
        .and_then(|repo| repo.branch())
        .unwrap_or_default();
    // Misty's own worktrees are in `.worktrees` of the repository they belong to.
    let folder = checkout
        .parent()
        .filter(|parent| parent.file_name().is_some_and(|name| name == ".worktrees"))
        .and_then(Path::parent)
        .and_then(open)
        .unwrap_or_else(|| checkout.clone());
    Ok(Place {
        folder,
        checkout,
        branch,
    })
}

fn title_of(message: &str) -> String {
    let line = message.lines().map(str::trim).find(|line| !line.is_empty());
    let line = line.unwrap_or_default();
    match line.char_indices().nth(TITLE) {
        Some((at, _)) => format!("{}…", line[..at].trim_end()),
        None => line.to_owned(),
    }
}

fn start(control: &Arc<RemoteControl>, asked: &Value) -> Result<Value, String> {
    let message = message(asked)?;
    let engine = agent(control, asked["agent"].as_str().unwrap_or_default().trim())?;
    // Full access is given in the app, where it says what that means.
    let mode = match asked["mode"].as_str().unwrap_or("ask") {
        mode @ ("ask" | "approved_ahead") => mode,
        _ => return Err("Choose full access for a chat in Misty itself.".into()),
    };
    let place = place(control, text(asked, "folder")?)?;
    let id = format!("bthr_{}", &uuid::Uuid::new_v4().simple().to_string()[..16]);
    let chat = NewChat {
        id: id.clone(),
        title: title_of(&message),
        engine: engine.id().to_owned(),
        model: asked["model"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned(),
        effort: String::new(),
        mode: mode.to_owned(),
        folder: place.folder.to_string_lossy().into_owned(),
        checkout: place.checkout.to_string_lossy().into_owned(),
        branch: place.branch,
        base_branch: String::new(),
        parent: String::new(),
        started_by: StartedBy::Command,
        instructions: String::new(),
        space_ids: Vec::new(),
    };
    control.start_build_chat(
        &chat,
        WakeKind::OwnerMessage,
        &format!("command:{id}"),
        &message,
        WakeSources::default(),
    )?;
    Ok(json!({ "id": id, "title": chat.title, "engine": chat.engine, "folder": chat.checkout }))
}

fn resume(control: &Arc<RemoteControl>, asked: &Value) -> Result<Value, String> {
    let message = message(asked)?;
    let chat = one(control, asked)?;
    super::may_take_turn(control, &chat.id)?;
    // A chat with full access asks nobody, so what it is told comes from a window of Misty's own.
    let context = control.wakes.load_chat_wake_context(&chat.id)?;
    if context.is_some_and(|chat| {
        crate::host::runs::agent_runs::parse_mode(&chat.mode)
            == crate::tools::PermissionMode::Bypass
    }) {
        return Err("This chat has full access. Write to it in Misty itself.".into());
    }
    let waits = control.turn_is_open(&chat.id);
    control.give_turn(OwnTurn {
        conversation: chat.id.clone(),
        kind: WakeKind::OwnerMessage,
        key: format!("command:{}", uuid::Uuid::new_v4().simple()),
        facts: message,
        sources: WakeSources::default(),
    })?;
    Ok(json!({ "id": chat.id, "title": chat.title, "waits": waits }))
}

fn clipped(text: &str) -> String {
    crate::engine::redact::clip(text.trim(), MOST_ITEM)
}

/// One line of what the agent did, or its words.
fn told(body: &ItemBody, status: ItemStatus) -> Option<(&'static str, String)> {
    let open = matches!(
        status,
        ItemStatus::Pending | ItemStatus::Running | ItemStatus::Waiting
    );
    Some(match body {
        ItemBody::AssistantMessage { text, .. } if !text.trim().is_empty() => {
            ("words", clipped(text))
        }
        ItemBody::Command { command, .. } => ("command", clipped(command)),
        ItemBody::FileChange { path, .. } => ("file", path.clone()),
        ItemBody::Tool { name, .. } => ("tool", name.clone()),
        ItemBody::ApprovalRequest {
            prompt,
            answer: None,
            ..
        } if open => ("question", clipped(prompt)),
        ItemBody::InputRequest {
            questions: _,
            answers: None,
            ..
        } if open => ("question", "The agent has a question for you.".to_owned()),
        _ => return None,
    })
}

/// The turn a chat is in, or its last one.
fn turn_of(control: &RemoteControl, conversation: &str) -> Result<String, String> {
    let heard = control.build.chats.hearing.of(conversation);
    if let Some(heard) = heard.filter(|heard| !heard.turn.is_empty()) {
        return Ok(heard.turn);
    }
    let turn: Option<String> = control
        .build
        .open(TABLES)?
        .query_row(
            "SELECT turn FROM build_chat_use WHERE account = ?1 AND conversation = ?2
             ORDER BY at DESC, rowid DESC LIMIT 1",
            [control.account_id(), conversation.to_owned()],
            |row| row.get(0),
        )
        .optional()
        .map_err(said)?;
    Ok(turn.unwrap_or_default())
}

/// What a chat's turn did since the last look. An agent's text comes whole, once it is finished.
fn follow(control: &RemoteControl, asked: &Value) -> Result<Value, String> {
    let chat = one(control, asked)?;
    let turn = turn_of(control, &chat.id)?;
    let after = if asked["turn"].as_str() == Some(turn.as_str()) {
        asked["after"].as_u64().unwrap_or(0)
    } else {
        0
    };
    // Looked at before the output is read, so the last words can't be missed.
    let working = control.turn_is_open(&chat.id);
    let mut next = after;
    let mut items: Vec<Value> = Vec::new();
    if let Some(journal) = control.runs.journal().holding(&turn) {
        for (seq, output) in journal.outputs_since(after) {
            next = next.max(seq);
            if output.starts_with("{\"type\":\"item_delta\"") {
                continue;
            }
            let Ok(EngineOutput::ItemUpserted(item)) = serde_json::from_str(&output) else {
                continue;
            };
            if item.turn_id.as_str() != turn || item.parent_id.is_some() {
                continue;
            }
            let Some((kind, words)) = told(&item.body, item.status) else {
                continue;
            };
            let unfinished = matches!(item.status, ItemStatus::Pending | ItemStatus::Running);
            if working && unfinished && kind == "words" {
                continue;
            }
            let id = item.id.as_str().to_owned();
            items.retain(|known| known["id"] != id.as_str());
            items.push(json!({ "id": id, "kind": kind, "text": words }));
        }
    }
    let paused = super::may_take_turn(control, &chat.id).err();
    Ok(json!({
        "id": chat.id, "title": chat.title, "turn": turn, "next": next, "working": working,
        "paused": paused, "items": items,
    }))
}

/// Keeps a session of an agent in the owner's terminal for a window to bring in. The window reads the session's file
/// itself, with the same checks and the same blanking of keys as when chats are imported.
fn hand_over(control: &RemoteControl, asked: &Value) -> Result<Value, String> {
    let engine = text(asked, "engine")?;
    if !matches!(engine, "claude" | "codex") {
        return Err("Only sessions of Claude Code and Codex can be handed over.".into());
    }
    let session = text(asked, "session")?;
    let path = text(asked, "path")?;
    let plain = Path::new(path)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let right = plain
        && path.ends_with(".jsonl")
        && path.len() <= 512
        && session.len() <= 128
        && !session.chars().any(char::is_control)
        && !path.chars().any(char::is_control);
    if !right {
        return Err("That session can't be handed over.".into());
    }
    let place = place(control, text(asked, "folder")?)?;
    let id = format!("{engine}:{session}");
    let title = title_of(asked["title"].as_str().unwrap_or_default());
    control
        .build
        .open(HANDED)?
        .execute(
            "INSERT OR REPLACE INTO build_chat_handed (account, id, engine, session, path, folder, title, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                control.account_id(),
                id,
                engine,
                session,
                path,
                place.checkout.to_string_lossy(),
                title,
                now()
            ],
        )
        .map_err(said)?;
    control.tell_build("chats", json!({ "type": "handed_over" }));
    Ok(json!({ "id": id }))
}

/// The sessions handed over that no window has brought in yet.
pub(super) fn handed_over(control: &RemoteControl) -> Result<Value, String> {
    let db = control.build.open(HANDED)?;
    let mut read = db
        .prepare(
            "SELECT id, engine, session, path, folder, title FROM build_chat_handed
             WHERE account = ?1 ORDER BY at LIMIT 100",
        )
        .map_err(said)?;
    let sessions = read
        .query_map([control.account_id()], |row| {
            Ok(json!({
                "id": row.get::<_, String>(0)?, "engine": row.get::<_, String>(1)?,
                "session": row.get::<_, String>(2)?, "path": row.get::<_, String>(3)?,
                "folder": row.get::<_, String>(4)?, "title": row.get::<_, String>(5)?,
            }))
        })
        .map_err(said)?
        .collect::<rusqlite::Result<Vec<Value>>>()
        .map_err(said)?;
    Ok(json!({ "sessions": sessions }))
}

pub(super) fn handed_over_taken(control: &RemoteControl, asked: &Value) -> Result<Value, String> {
    let db = control.build.open(HANDED)?;
    for id in ids(asked, "ids")? {
        db.execute(
            "DELETE FROM build_chat_handed WHERE account = ?1 AND id = ?2",
            [control.account_id(), id],
        )
        .map_err(said)?;
    }
    Ok(json!({ "ok": true }))
}

pub(super) fn handle(
    control: &Arc<RemoteControl>,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    caller.only_here()?;
    match text(asked, "ask")? {
        "list" => list(control, asked),
        "start" => start(control, asked),
        "resume" => resume(control, asked),
        "follow" => follow(control, asked),
        "hand_over" => hand_over(control, asked),
        _ => Err("This version of Misty doesn't know that.".into()),
    }
}
