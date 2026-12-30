//! What an agent's own session says. After a crash: did the message reach the agent, and did the agent finish? And before
//! a session goes on: does somebody have it open somewhere else? It is only read.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use super::store::AgentSession;
use super::ticket::Ticket;

/// Far more than a session of one program gets.
const MOST_BYTES: u64 = 256 * 1024 * 1024;
/// Enough of the message to know it again, and free of what a program may do to its end.
const SAME: usize = 200;
/// A session written in this recently is taken to be open.
const STILL_OPEN: Duration = Duration::from_secs(10 * 60);
/// The program still writes a little after its turn is over here.
const OWN_LAST_WORDS_MS: i64 = 30_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found {
    /// The agent never got the message.
    NotThere,
    /// It got the message and answered this.
    Ended(String),
    /// It got the message, and stopped before it was done.
    Began,
    CantTell,
}

pub(crate) fn look(ticket: &Ticket, session: Option<&AgentSession>) -> Found {
    let Some(session) = session else {
        return Found::CantTell;
    };
    match ticket.engine.as_str() {
        "claude" => place(ticket, "CLAUDE_CONFIG_DIR", ".claude")
            .and_then(|root| claude_file(&root, &session.session_id))
            .map_or(Found::CantTell, |file| {
                read(&file, &ticket.work.text, claude)
            }),
        "codex" => place(ticket, "CODEX_HOME", ".codex")
            .and_then(|root| codex_file(&root.join("sessions"), &session.session_id, 4))
            .map_or(Found::CantTell, |file| {
                read(&file, &ticket.work.text, codex)
            }),
        _ => Found::CantTell,
    }
}

/// Whether another program, such as a terminal, has this session open. Two programs that write one session lose turns,
/// so Misty goes on in a copy then. `last_here` is when this thread's agent was last done here.
pub(crate) fn is_open_elsewhere(ticket: &Ticket, session: &AgentSession, last_here: i64) -> bool {
    match ticket.engine.as_str() {
        "claude" => place(ticket, "CLAUDE_CONFIG_DIR", ".claude")
            .is_some_and(|root| claude_has_open(&root.join("sessions"), &session.session_id)),
        // Codex keeps no list of what is open, so a session somebody else wrote in just now counts.
        "codex" => place(ticket, "CODEX_HOME", ".codex")
            .and_then(|root| codex_file(&root.join("sessions"), &session.session_id, 4))
            .and_then(|file| std::fs::metadata(file).ok()?.modified().ok())
            .is_some_and(|written| was_just_written(written, last_here)),
        _ => false,
    }
}

/// Claude Code keeps a file for every session that is open, named after its process.
fn claude_has_open(folder: &Path, session: &str) -> bool {
    let Ok(files) = std::fs::read_dir(folder) else {
        return false;
    };
    files
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "json"))
        .filter_map(|path| serde_json::from_slice::<Value>(&std::fs::read(path).ok()?).ok())
        .any(|open| {
            open["sessionId"] == session
                && open["entrypoint"] != "misty"
                && open["pid"].as_i64().is_some_and(runs)
        })
}

/// A program that crashed leaves its file behind.
#[cfg(unix)]
fn runs(pid: i64) -> bool {
    let Some(pid) = libc::pid_t::try_from(pid).ok().filter(|pid| *pid > 0) else {
        return false;
    };
    // SAFETY: signal 0 sends nothing and only asks whether the process is there.
    let there = unsafe { libc::kill(pid, 0) } == 0;
    there || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(not(unix))]
fn runs(pid: i64) -> bool {
    pid > 0
}

fn was_just_written(written: SystemTime, last_here: i64) -> bool {
    let by_others = written
        .duration_since(SystemTime::UNIX_EPOCH)
        .is_ok_and(|at| {
            i64::try_from(at.as_millis()).unwrap_or(i64::MAX) > last_here + OWN_LAST_WORDS_MS
        });
    by_others && written.elapsed().is_ok_and(|ago| ago < STILL_OPEN)
}

/// The folder of the agent's program, which another account of the person's has somewhere else.
fn place(ticket: &Ticket, name: &str, usual: &str) -> Option<PathBuf> {
    ticket
        .setup
        .env
        .iter()
        .find(|(known, _)| known == name)
        .map(|(_, value)| PathBuf::from(value))
        .or_else(|| {
            ["HOME", "USERPROFILE"]
                .into_iter()
                .find_map(std::env::var_os)
                .map(|home| PathBuf::from(home).join(usual))
        })
}

fn is_name(session: &str) -> bool {
    !session.is_empty()
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn claude_file(root: &Path, session: &str) -> Option<PathBuf> {
    if !is_name(session) {
        return None;
    }
    std::fs::read_dir(root.join("projects"))
        .ok()?
        .filter_map(Result::ok)
        .map(|folder| folder.path().join(format!("{session}.jsonl")))
        .find(|file| file.is_file())
}

/// Codex keeps its sessions by year, month and day.
fn codex_file(folder: &Path, session: &str, depth: usize) -> Option<PathBuf> {
    if !is_name(session) || depth == 0 {
        return None;
    }
    let mut folders = Vec::new();
    for entry in std::fs::read_dir(folder).ok()?.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            folders.push(path);
        } else if entry
            .file_name()
            .to_string_lossy()
            .ends_with(&format!("{session}.jsonl"))
        {
            return Some(path);
        }
    }
    folders.sort();
    folders
        .into_iter()
        .rev()
        .find_map(|folder| codex_file(&folder, session, depth - 1))
}

/// What one line of a session says.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    Asked(String),
    Said(String),
    Ended(Option<String>),
    Other,
}

fn text_in(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn claude(line: &Value) -> Line {
    // Agents inside this one write to the same file.
    if line["isSidechain"] == true {
        return Line::Other;
    }
    let message = &line["message"];
    match line["type"].as_str() {
        Some("user") => {
            let text = text_in(&message["content"]);
            if text.is_empty() {
                Line::Other
            } else {
                Line::Asked(text)
            }
        }
        Some("assistant") => {
            let text = text_in(&message["content"]);
            match message["stop_reason"].as_str() {
                Some("end_turn" | "stop_sequence") => Line::Ended(Some(text)),
                _ if text.is_empty() => Line::Other,
                _ => Line::Said(text),
            }
        }
        _ => Line::Other,
    }
}

fn codex(line: &Value) -> Line {
    let payload = &line["payload"];
    if line["type"] != "event_msg" {
        return Line::Other;
    }
    match payload["type"].as_str() {
        Some("user_message") => {
            Line::Asked(payload["message"].as_str().unwrap_or_default().to_owned())
        }
        Some("agent_message") => {
            Line::Said(payload["message"].as_str().unwrap_or_default().to_owned())
        }
        Some("task_complete" | "turn_complete") => {
            Line::Ended(payload["last_agent_message"].as_str().map(str::to_owned))
        }
        _ => Line::Other,
    }
}

fn mark_of(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(SAME)
        .collect()
}

fn read(file: &Path, asked: &str, line_of: fn(&Value) -> Line) -> Found {
    let mark = mark_of(asked);
    if mark.is_empty() {
        return Found::CantTell;
    }
    let Ok(open) = std::fs::File::open(file) else {
        return Found::CantTell;
    };
    if open.metadata().is_ok_and(|about| about.len() > MOST_BYTES) {
        return Found::CantTell;
    }
    let mut found = Found::NotThere;
    let mut said = String::new();
    for line in BufReader::new(open).split(b'\n') {
        let Ok(line) = line else {
            return Found::CantTell;
        };
        // The last line may be cut off, when the computer went down while it was written.
        let Ok(line) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        match line_of(&line) {
            Line::Asked(text) => {
                // The newest one counts, since the same can be asked twice.
                if text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .contains(&mark)
                {
                    found = Found::Began;
                    said.clear();
                } else if found == Found::Began {
                    found = Found::CantTell;
                }
            }
            Line::Said(text) if found == Found::Began => said = text,
            Line::Ended(last) if found == Found::Began => {
                found = Found::Ended(
                    last.filter(|text| !text.is_empty())
                        .unwrap_or_else(|| said.clone()),
                );
            }
            _ => {}
        }
    }
    found
}
