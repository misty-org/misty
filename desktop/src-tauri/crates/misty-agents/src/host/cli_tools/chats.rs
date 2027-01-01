//! `misty start|list|resume|follow|hand-over`: the owner's Build chats, from their own terminal.
//!
//! It talks to the Misty that runs on this computer over Misty's own local socket, which lets in only Misty's signed
//! programs of the same person. An agent's run and a terminal inside Misty are refused, here and by Misty itself, and
//! nothing listens for other apps.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a command of the owner's that reads their agents' own session files and Misty's folder of sockets"
)]

use std::io::{BufRead as _, BufReader, IsTerminal as _, Read as _};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use misty_core::clock::now_ms;
use misty_core::protocol::{ClientKind, ClientMessage, HostClient, Reply, SessionPaths};
use serde_json::{json, Value};

use super::{flag_value, has_flag, print_output};
use crate::engine::redact::{clip, redact_secrets};
use crate::host::sign_in::guard;

pub(crate) const VERBS: &[&str] = &["start", "list", "resume", "follow", "hand-over"];

const USAGE: &str = "misty start <message> [--folder <folder>] [--agent <agent>] [--model <model>] [--edits] [--follow]
   or: misty list [--here] [--json]
   or: misty resume <chat> <message> [--follow]
   or: misty follow <chat>
   or: misty hand-over [--session <id>] [--folder <folder>] [--dry-run]
Each also takes --account <name> when more than one person is signed in to Misty here.";

const WITH_VALUES: &[&str] = &["--folder", "--agent", "--model", "--session", "--account"];
const PLAIN: &[&str] = &["--edits", "--follow", "--here", "--json", "--dry-run"];
const LOOK: Duration = Duration::from_millis(700);
/// A turn that was just given may take a moment to begin.
const TO_BEGIN: Duration = Duration::from_secs(20);
/// How much of a session's file is read to say what it is.
const MOST_READ: u64 = 4 << 20;
const MOST_SESSIONS: usize = 400;

/// Becomes `misty-agents host chats …`, so that Misty sees one of the owner's commands and not a tool of an agent.
pub(crate) fn hand_on(args: &[String]) -> i32 {
    let program = match std::env::current_exe().and_then(std::fs::canonicalize) {
        Ok(program) => program,
        Err(error) => {
            eprintln!("misty: Misty's program can't be found: {error}");
            return 1;
        }
    };
    let mut command = std::process::Command::new(program);
    command.args(["host", "chats"]).args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        let error = command.arg0("misty-agents").exec();
        eprintln!("misty: {error}");
        1
    }
    #[cfg(not(unix))]
    match command.status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(error) => {
            eprintln!("misty: {error}");
            1
        }
    }
}

/// Runs what comes after `misty-agents host chats`.
pub(crate) fn run(args: &[String]) -> i32 {
    let done = check().and_then(|()| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        runtime.block_on(told(args))
    });
    match done {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("misty: {why}");
            1
        }
    }
}

/// The owner at a terminal of their own. Misty checks who started the program once more when it connects.
fn check() -> Result<(), String> {
    let set = |name: &str| std::env::var_os(name).is_some();
    if set(crate::host::api::SOCKET_ENV) || set(crate::host::api::TOKEN_ENV) {
        return Err("an agent's run can't use this command".into());
    }
    if guard::started_by_misty(std::process::id()) {
        return Err("this command works in this computer's own terminal, not inside Misty".into());
    }
    // The answer may be piped on, but a person has to be there.
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        return Err("this command needs a person at a terminal".into());
    }
    Ok(())
}

/// The words that aren't options, and an error for an option that doesn't exist.
fn words(args: &[String]) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            words.extend(args.cloned());
            break;
        }
        if WITH_VALUES.contains(&arg.as_str()) {
            args.next()
                .filter(|value| !value.starts_with("--"))
                .ok_or_else(|| format!("{arg} needs a value"))?;
        } else if arg.starts_with("--") {
            if !PLAIN.contains(&arg.as_str()) {
                return Err(format!("{arg} isn't known\nusage: {USAGE}"));
            }
        } else {
            words.push(arg.clone());
        }
    }
    Ok(words)
}

async fn told(args: &[String]) -> Result<(), String> {
    let verb = args.first().map(String::as_str).unwrap_or_default();
    let rest = args.get(1..).unwrap_or_default();
    // What follows `--` is the message, whatever it looks like.
    let options = rest
        .iter()
        .position(|arg| arg == "--")
        .map_or(rest, |at| &rest[..at]);
    let words = words(rest)?;
    match verb {
        "start" => start(options, &words).await,
        "list" => list(options, &words).await,
        "resume" => resume(options, &words).await,
        "follow" => match words.as_slice() {
            [chat] => {
                let host = connect(options).await?;
                follow(&host, chat, false).await
            }
            _ => Err(format!("name one chat\nusage: {USAGE}")),
        },
        "hand-over" => hand_over(options, &words).await,
        _ => Err(format!("usage: {USAGE}")),
    }
}

// ---- Misty on this computer ----

fn reachable(paths: &SessionPaths) -> bool {
    crate::host::terminal::ipc::connect_local_stream(&paths.client_socket).is_ok()
}

pub(crate) fn running() -> Result<Vec<SessionPaths>, String> {
    let root = misty_core::protocol::paths::misty_root().ok_or("no home folder was found")?;
    let shared = misty_core::protocol::paths::host_root(&root, "x");
    let shared = shared.parent().ok_or("no home folder was found")?;
    let mut channels: Vec<String> = Vec::new();
    if cfg!(debug_assertions) {
        // A development copy runs under one name for each kind of it.
        for entry in std::fs::read_dir(shared).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("dev-") {
                channels.push(name);
            }
        }
    } else {
        channels.push(misty_core::protocol::paths::RELEASE_CHANNEL.to_owned());
    }
    let mut found = Vec::new();
    for channel in channels {
        let folder = misty_core::protocol::paths::host_root(&root, &channel);
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let session = entry.file_name().to_string_lossy().into_owned();
            let Ok(paths) = SessionPaths::new(&root, &channel, &session) else {
                continue;
            };
            if paths.info.is_file() && reachable(&paths) {
                found.push(paths);
            }
        }
    }
    Ok(found)
}

async fn connect(options: &[String]) -> Result<HostClient, String> {
    let mut running = running()?;
    if let Some(wanted) = flag_value(options, "--account") {
        running.retain(|paths| paths.session == wanted);
    }
    let paths = match running.as_slice() {
        [] => {
            return Err("Misty isn't running for you on this computer. Open it and sign in.".into())
        }
        [one] => one,
        several => {
            let names: Vec<&str> = several.iter().map(|paths| paths.session.as_str()).collect();
            return Err(format!(
                "more than one person is signed in to Misty here. Add --account with one of: {}",
                names.join(", ")
            ));
        }
    };
    HostClient::connect(
        &paths.client_socket,
        env!("CARGO_PKG_VERSION"),
        ClientKind::App,
    )
    .await
    .map_err(|error| error.to_string())
}

async fn ask(host: &HostClient, ask: Value) -> Result<Value, String> {
    let reply = host
        .request(ClientMessage::Build {
            area: "command".into(),
            ask: ask.to_string(),
        })
        .await
        .map_err(|error| error.to_string())?;
    match reply {
        Reply::Json(answer) => serde_json::from_str(&answer).map_err(|error| error.to_string()),
        _ => Err("Misty gave an answer that can't be read".into()),
    }
}

// ---- Showing ----

/// What an agent or a chat says is only text here. A terminal would act on its control characters.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

fn line(text: &str) -> String {
    plain(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn short(id: &str) -> &str {
    let id = id.strip_prefix("bthr_").unwrap_or(id);
    id.get(..8).unwrap_or(id)
}

fn ago(at_ms: i64) -> String {
    if at_ms <= 0 {
        return "new".into();
    }
    let minutes = (now_ms() - at_ms).max(0) / 60_000;
    match minutes {
        0 => "now".into(),
        1..=59 => format!("{minutes}m"),
        60..=1439 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

fn folder(options: &[String]) -> Result<PathBuf, String> {
    let named = flag_value(options, "--folder").unwrap_or_else(|| ".".into());
    std::fs::canonicalize(&named)
        .map(|path| PathBuf::from(shown_path(&path)))
        .map_err(|_| format!("{named} isn't there"))
}

/// Windows writes a real path with a prefix that other programs don't know.
fn shown_path(path: &Path) -> String {
    let path = path.to_string_lossy().into_owned();
    path.strip_prefix(r"\\?\")
        .map(str::to_owned)
        .unwrap_or(path)
}

// ---- The commands ----

async fn start(options: &[String], words: &[String]) -> Result<(), String> {
    let message = words.join(" ");
    if message.trim().is_empty() {
        return Err(format!("write what the agent should do\nusage: {USAGE}"));
    }
    let host = connect(options).await?;
    let chat = ask(
        &host,
        json!({
            "ask": "start",
            "text": message,
            "folder": folder(options)?,
            "agent": flag_value(options, "--agent").unwrap_or_default(),
            "model": flag_value(options, "--model").unwrap_or_default(),
            "mode": if has_flag(options, "--edits") { "approved_ahead" } else { "ask" },
        }),
    )
    .await?;
    let id = chat["id"].as_str().unwrap_or_default();
    println!(
        "Started {} with {} in {}",
        short(id),
        line(chat["engine"].as_str().unwrap_or_default()),
        line(chat["folder"].as_str().unwrap_or_default()),
    );
    if has_flag(options, "--follow") {
        return follow(&host, id, true).await;
    }
    println!("See it with: misty follow {}", short(id));
    Ok(())
}

async fn list(options: &[String], words: &[String]) -> Result<(), String> {
    if !words.is_empty() {
        return Err(format!("usage: {USAGE}"));
    }
    let mut question = json!({ "ask": "list" });
    if has_flag(options, "--here") {
        question["folder"] = json!(folder(options)?);
    }
    let host = connect(options).await?;
    let answer = ask(&host, question).await?;
    let chats = answer["chats"].as_array().cloned().unwrap_or_default();
    let mut human = String::new();
    for chat in &chats {
        let field = |name: &str| line(chat[name].as_str().unwrap_or_default());
        let state = if chat["working"] == true {
            "working".to_owned()
        } else {
            ago(chat["at_ms"].as_i64().unwrap_or(0))
        };
        let name = Path::new(chat["folder"].as_str().unwrap_or_default())
            .file_name()
            .map(|name| line(&name.to_string_lossy()))
            .unwrap_or_default();
        human.push_str(&format!(
            "{:<8}  {:<8}  {:<8}  {:<20}  {}\n",
            short(chat["id"].as_str().unwrap_or_default()),
            state,
            field("engine"),
            clip(&name, 20),
            clip(&field("title"), 80),
        ));
    }
    if chats.is_empty() {
        human.push_str("No chats.");
    }
    print_output(has_flag(options, "--json"), &answer, human.trim_end());
    Ok(())
}

async fn resume(options: &[String], words: &[String]) -> Result<(), String> {
    let [chat, message @ ..] = words else {
        return Err(format!("name a chat\nusage: {USAGE}"));
    };
    if message.is_empty() {
        return Err(format!(
            "write what the agent should do next\nusage: {USAGE}"
        ));
    }
    let host = connect(options).await?;
    let answer = ask(
        &host,
        json!({ "ask": "resume", "conversation": chat, "text": message.join(" ") }),
    )
    .await?;
    let id = answer["id"].as_str().unwrap_or_default();
    if answer["waits"] == true {
        println!("Sent. It goes on with this when it is done with what it does now.");
    } else {
        println!(
            "Sent to {}",
            line(answer["title"].as_str().unwrap_or_default())
        );
    }
    if has_flag(options, "--follow") {
        if answer["waits"] == true {
            // First what it does now, then the turn with this message.
            follow(&host, id, false).await?;
        }
        return follow(&host, id, true).await;
    }
    Ok(())
}

/// Shows what a chat does until its turn is over. Control-C only stops looking.
async fn follow(host: &HostClient, chat: &str, just_sent: bool) -> Result<(), String> {
    let mut turn = String::new();
    let mut after = 0_u64;
    let mut shown = std::collections::HashSet::new();
    let begun_by = std::time::Instant::now() + TO_BEGIN;
    // The turn before the one that was just sent is over already and isn't the one to show.
    let mut before: Option<String> = None;
    let mut waiting = just_sent;
    loop {
        let answer = ask(
            host,
            json!({ "ask": "follow", "conversation": chat, "turn": turn, "after": after }),
        )
        .await?;
        let now = answer["turn"].as_str().unwrap_or_default().to_owned();
        let working = answer["working"] == true;
        if waiting {
            let old =
                before.get_or_insert_with(|| if working { String::new() } else { now.clone() });
            if !working && (*old == now || now.is_empty()) {
                if let Some(why) = answer["paused"].as_str() {
                    return Err(line(why));
                }
                if std::time::Instant::now() > begun_by {
                    println!(
                        "It hasn't started yet. Look again with: misty follow {}",
                        short(chat)
                    );
                    return Ok(());
                }
                tokio::time::sleep(LOOK).await;
                continue;
            }
            waiting = false;
        }
        if now != turn {
            turn = now;
            shown.clear();
        }
        after = answer["next"].as_u64().unwrap_or(after);
        for item in answer["items"].as_array().into_iter().flatten() {
            let id = item["id"].as_str().unwrap_or_default().to_owned();
            if !shown.insert(id) {
                continue;
            }
            let text = item["text"].as_str().unwrap_or_default();
            match item["kind"].as_str() {
                Some("words") => println!("\n{}\n", plain(text).trim()),
                Some("command") => println!("$ {}", line(text)),
                Some("file") => println!("Changed {}", line(text)),
                Some("tool") => println!("Used {}", line(text)),
                Some("question") => println!("Waiting for your answer in Misty: {}", line(text)),
                _ => {}
            }
        }
        if !working {
            if turn.is_empty() {
                println!("Nothing has happened in this chat since Misty started.");
            }
            return Ok(());
        }
        tokio::time::sleep(LOOK).await;
    }
}

// ---- Handing over ----

struct Found {
    engine: &'static str,
    session: String,
    path: String,
    folder: PathBuf,
    title: String,
    messages: usize,
    changed_ms: i64,
}

fn changed_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |time| i64::try_from(time.as_millis()).unwrap_or(0))
}

fn session_files(folder: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        // A link could lead anywhere, so none is followed.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() && depth > 0 {
            session_files(&path, depth - 1, out);
        } else if kind.is_file() && path.extension().is_some_and(|end| end == "jsonl") {
            out.push(path);
        }
    }
}

/// The words a person wrote, from one line of a session. Notes that the agent put there itself begin with a `<`.
fn person_said(line: &Value) -> Option<String> {
    let content = if line["type"] == "user" && line["isMeta"] != true {
        &line["message"]["content"]
    } else if line["type"] == "response_item"
        && line["payload"]["type"] == "message"
        && line["payload"]["role"] == "user"
    {
        &line["payload"]["content"]
    } else {
        return None;
    };
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|part| part["type"] == "text" || part["type"] == "input_text")
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join(" "),
        _ => return None,
    };
    let text = text.trim();
    let written = !text.is_empty() && !text.starts_with('<') && !text.starts_with("# AGENTS.md");
    written.then(|| text.to_owned())
}

/// What a session is about and where it worked. Nothing for a helper's session, or one nobody wrote in.
fn read_session(engine: &'static str, root: &Path, path: &Path) -> Option<Found> {
    let file = std::fs::File::open(path).ok()?;
    let mut session = String::new();
    let mut folder = None;
    let mut title = String::new();
    let mut messages = 0;
    for line in BufReader::new(file.take(MOST_READ)).lines() {
        // The last line may be cut off by the limit, or still being written.
        let Ok(line) = line else { break };
        let Ok(line) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if line["isSidechain"] == true {
            return None;
        }
        let about = if engine == "codex" {
            &line["payload"]
        } else {
            &line
        };
        if folder.is_none() {
            folder = about["cwd"].as_str().map(PathBuf::from);
        }
        if session.is_empty() {
            let id = if engine == "codex" {
                &about["id"]
            } else {
                &about["sessionId"]
            };
            if engine != "codex" || line["type"] == "session_meta" {
                session = id.as_str().unwrap_or_default().to_owned();
            }
        }
        if let Some(said) = person_said(&line) {
            messages += 1;
            if title.is_empty() {
                title = clip(&self::line(&redact_secrets(&said)), 80);
            }
        }
    }
    let parts: Vec<String> = path
        .strip_prefix(root)
        .ok()?
        .components()
        .filter_map(|part| match part {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    (messages > 0 && !session.is_empty()).then(|| Found {
        engine,
        session,
        path: parts.join("/"),
        folder: folder.unwrap_or_default(),
        title,
        messages,
        changed_ms: changed_ms(path),
    })
}

/// The newest session of a folder, or the one with the given id.
fn find_session(folder: &Path, wanted: Option<&str>) -> Result<Found, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or("no home folder was found")?;
    let mut files: Vec<(&'static str, PathBuf, PathBuf, i64)> = Vec::new();
    for (engine, root, depth) in [
        ("claude", home.join(".claude").join("projects"), 1),
        ("codex", home.join(".codex").join("sessions"), 3),
    ] {
        let mut some = Vec::new();
        session_files(&root, depth, &mut some);
        files.extend(some.into_iter().map(|path| {
            let changed = changed_ms(&path);
            (engine, root.clone(), path, changed)
        }));
    }
    files.sort_by_key(|(_, _, _, changed)| std::cmp::Reverse(*changed));
    for (engine, root, path, _) in files.into_iter().take(MOST_SESSIONS) {
        let named = path
            .file_stem()
            .is_some_and(|name| wanted.is_some_and(|id| name.to_string_lossy().contains(id)));
        if wanted.is_some() && !named {
            continue;
        }
        let Some(found) = read_session(engine, &root, &path) else {
            continue;
        };
        let here = std::fs::canonicalize(&found.folder)
            .is_ok_and(|real| Path::new(&shown_path(&real)) == folder);
        if wanted.map_or(here, |id| found.session == id) {
            return Ok(found);
        }
    }
    Err(match wanted {
        Some(id) => format!("there is no session {id} of Claude Code or Codex on this computer"),
        None => format!(
            "there is no session of Claude Code or Codex in {}",
            folder.display()
        ),
    })
}

async fn hand_over(options: &[String], words: &[String]) -> Result<(), String> {
    if !words.is_empty() {
        return Err(format!("usage: {USAGE}"));
    }
    let wanted = flag_value(options, "--session");
    let found = find_session(&folder(options)?, wanted.as_deref())?;
    let name = if found.engine == "claude" {
        "Claude Code"
    } else {
        "Codex"
    };
    println!("{name} session {}", line(&found.session));
    println!("  {}", found.title);
    println!("  {}", line(&found.folder.to_string_lossy()));
    println!(
        "  {} from you, last used {}",
        if found.messages == 1 {
            "1 message".to_owned()
        } else {
            format!("{} messages", found.messages)
        },
        match ago(found.changed_ms).as_str() {
            "now" => "just now".to_owned(),
            time => format!("{time} ago"),
        },
    );
    if has_flag(options, "--dry-run") {
        println!("Nothing was handed over. Without --dry-run this becomes a chat in Misty, with any keys in it blanked.");
        return Ok(());
    }
    let host = connect(options).await?;
    ask(
        &host,
        json!({
            "ask": "hand_over",
            "engine": found.engine,
            "session": found.session,
            "path": found.path,
            "folder": found.folder,
            "title": found.title,
        }),
    )
    .await?;
    println!(
        "Handed over. Go on with it in Misty, and close the agent here first if it is still open."
    );
    Ok(())
}
