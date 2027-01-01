//! The side of `misty` that runs in the agent's shell. It passes on what was typed and prints what comes back.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::{json, Value};

use crate::host::api::{MOST_LINE, SOCKET_ENV, TOKEN_ENV};
use crate::host::runs::run_table::APP_COMMAND_ENV;
use crate::host::terminal::ipc;

/// Set on what one `misty` hands to the other, so it is never handed back.
const PASSED_ON: &str = "MISTY_PASSED_ON";

/// Commands of the `misty` that comes with Misty's own code (the misty-cli crate). People who work on Misty have both.
const FOR_MISTYS_CODE: [&str; 15] = [
    "setup", "doctor", "env", "check", "hook", "cloud", "desktop", "mobile", "website", "server",
    "release", "login", "logout", "terminal", "pane",
];

/// Commands about this computer, for the person. They work in a chat too.
const ABOUT_THIS_COMPUTER: [&str; 6] = [
    "host",
    "link-phone",
    "data",
    "accounts",
    "profiles",
    "comments",
];

/// Runs a command an agent typed in its chat. None when this isn't a chat, or the command isn't one for agents.
pub(crate) fn run(words: &[String]) -> Option<i32> {
    std::env::var_os(APP_COMMAND_ENV).filter(|path| !path.is_empty())?;
    let first = words.first().map(String::as_str).unwrap_or_default();
    let builds = first == "build" && words.get(1).is_none_or(|next| next.starts_with('-'));
    if builds || FOR_MISTYS_CODE.contains(&first) {
        return Some(with_mistys_code(words));
    }
    if ABOUT_THIS_COMPUTER.contains(&first)
        || crate::host::cli_tools::chats::VERBS.contains(&first)
        || is_raw(words)
    {
        return None;
    }
    Some(ask(words).unwrap_or_else(|why| {
        eprintln!("misty: {why}");
        1
    }))
}

/// `misty terminal.list` and the like ask the background program directly, with JSON.
fn is_raw(words: &[String]) -> bool {
    let first = words.first().map(String::as_str).unwrap_or_default();
    let domain = first.split_once('.').map(|(domain, _)| domain);
    matches!(first, "ping" | "schema")
        || matches!(
            domain,
            Some("terminal" | "git" | "notification" | "status" | "events")
        )
        || (domain == Some("worktree") && words.get(1).is_some_and(|next| next.starts_with('{')))
}

fn with_mistys_code(words: &[String]) -> i32 {
    let me = std::env::current_exe()
        .ok()
        .and_then(|me| std::fs::canonicalize(me).ok());
    let name = if cfg!(windows) { "misty.exe" } else { "misty" };
    let other = std::env::var_os("PATH")
        .filter(|_| std::env::var_os(PASSED_ON).is_none())
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|folder| folder.join(name))
                .filter(|program| program.is_file())
                .find(|program| std::fs::canonicalize(program).ok() != me)
        });
    let Some(other) = other else {
        eprintln!(
            "misty: `misty {}` works on Misty's own code and isn't installed here. Install it with: cargo install --git https://github.com/misty-org/misty misty-cli --locked",
            words.first().map(String::as_str).unwrap_or_default()
        );
        return 1;
    };
    let status = std::process::Command::new(&other)
        .args(words)
        .env(PASSED_ON, "1")
        .status();
    match status {
        Ok(status) => status.code().unwrap_or(1),
        Err(error) => {
            eprintln!("misty: couldn't start {}: {error}", other.display());
            1
        }
    }
}

fn typed_in(words: &[String]) -> Result<Option<String>, String> {
    if !words.iter().any(|word| word == "-" || word.ends_with("=-")) {
        return Ok(None);
    }
    let most = MOST_LINE as u64 / 2;
    let mut text = String::new();
    std::io::stdin()
        .take(most + 1)
        .read_to_string(&mut text)
        .map_err(|error| format!("couldn't read standard input: {error}"))?;
    if text.len() as u64 > most {
        return Err("that is too much text at once. Give a file with --path instead.".to_owned());
    }
    Ok(Some(text))
}

fn ask(words: &[String]) -> Result<i32, String> {
    let (Some(socket), Ok(token)) = (std::env::var_os(SOCKET_ENV), std::env::var(TOKEN_ENV)) else {
        return Err("this works only in a chat Misty started.".to_owned());
    };
    let folder = std::env::current_dir().unwrap_or_default();
    let request = json!({
        "id": 1,
        "token": token,
        "method": "command",
        "params": { "words": words, "input": typed_in(words)?, "folder": folder },
    });
    let mut stream = ipc::connect_local_stream(Path::new(&socket))
        .map_err(|error| format!("Misty isn't answering: {error}"))?;
    writeln!(stream, "{request}")
        .and_then(|()| stream.flush())
        .map_err(|error| format!("couldn't ask Misty: {error}"))?;
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { break };
        let heard: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        if let Some(why) = heard["error"]["message"].as_str() {
            return Err(why.to_owned());
        }
        if let Some(said) = heard.get("result") {
            return Ok(print(said));
        }
    }
    Err("Misty stopped answering. The result is unknown, so check before repeating it.".to_owned())
}

fn print(said: &Value) -> i32 {
    let mut text = said["text"]
        .as_str()
        .unwrap_or_default()
        .trim_end()
        .to_owned();
    for picture in said["pictures"].as_array().into_iter().flatten() {
        text.push_str(&match save(picture) {
            Ok(path) => format!("\npicture: {} (open this file to see it)", path.display()),
            Err(why) => format!("\nThe picture couldn't be saved: {why}"),
        });
    }
    let code = said["code"]
        .as_i64()
        .and_then(|code| i32::try_from(code).ok())
        .unwrap_or(1);
    // Whoever reads the output may have stopped, as `| head` does.
    let _ = if code == 1 || code == 2 {
        writeln!(std::io::stderr(), "{text}")
    } else {
        writeln!(std::io::stdout(), "{text}")
    };
    code
}

fn save(picture: &Value) -> Result<PathBuf, String> {
    let ending = match picture["type"].as_str() {
        Some("image/jpeg") => ".jpg",
        Some("image/webp") => ".webp",
        _ => ".png",
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(picture["data"].as_str().unwrap_or_default())
        .map_err(|error| error.to_string())?;
    let mut file = tempfile::Builder::new()
        .prefix("misty-page-")
        .suffix(ending)
        .tempfile()
        .map_err(|error| error.to_string())?;
    file.write_all(&bytes).map_err(|error| error.to_string())?;
    let (_, path) = file.keep().map_err(|error| error.to_string())?;
    Ok(path)
}
