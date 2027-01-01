//! Commands that use Misty: open a page, make a task, and everything else the app has tools for. They go to the Misty
//! that runs the chat, which checks the agent's permits, asks the person when it has to, and answers. Nothing is decided
//! here.

use std::ffi::OsString;
use std::io::{self, BufRead as _, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::{json, Value};

/// Set by Misty in the chats of its agents.
const COMMAND: &str = "MISTY_APP_COMMAND";
const SOCKET: &str = "MISTY_HOST_API";
const TOKEN: &str = "MISTY_HOST_TOKEN";
/// Half of what Misty reads in one request, which leaves room for how the text is written in it.
const MOST_TYPED: u64 = 2 * 1024 * 1024;

pub(crate) fn in_chat() -> bool {
    std::env::var_os(COMMAND).is_some_and(|path| !path.is_empty())
}

pub(crate) fn run(words: &[OsString]) -> i32 {
    let words: Vec<String> = words
        .iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    for_agent(&words).unwrap_or_else(|trouble| {
        if words.iter().any(|word| word == "--json") {
            let code = if trouble.is_refused {
                "refused"
            } else {
                "failed"
            };
            let error = json!({ "code": code, "message": trouble.why });
            println!("{}", json!({ "ok": false, "error": error }));
        } else {
            eprintln!("misty: {}", trouble.why);
        }
        if trouble.is_refused {
            4
        } else {
            1
        }
    })
}

/// Why Misty gave no answer.
#[derive(Debug)]
pub struct Trouble {
    pub why: String,
    /// It doesn't take commands from here.
    pub is_refused: bool,
}

impl From<String> for Trouble {
    fn from(why: String) -> Self {
        Self {
            why,
            is_refused: false,
        }
    }
}

/// The text on standard input, for a command that has a `-` in its place, or for a batch.
pub fn typed_in(words: &[String]) -> Result<Option<String>, String> {
    let is_batch = words.first().is_some_and(|word| word == "batch");
    if !is_batch && !words.iter().any(|word| word == "-" || word.ends_with("=-")) {
        return Ok(None);
    }
    let mut text = String::new();
    io::stdin()
        .take(MOST_TYPED + 1)
        .read_to_string(&mut text)
        .map_err(|error| format!("couldn't read standard input: {error}"))?;
    if text.len() as u64 > MOST_TYPED {
        return Err("that is too much text at once. Give a file with --path instead.".to_owned());
    }
    Ok(Some(text))
}

#[cfg(unix)]
fn connect(socket: &Path) -> io::Result<impl Read + Write> {
    std::os::unix::net::UnixStream::connect(socket)
}

#[cfg(windows)]
fn connect(socket: &Path) -> io::Result<impl Read + Write> {
    use std::os::windows::fs::OpenOptionsExt as _;
    /// Every place of the pipe is taken for a moment.
    const PIPE_BUSY: i32 = 231;
    /// Whoever holds the pipe may learn who asks, and never act as them.
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    let mut pipe = OsString::from(r"\\.\pipe\");
    pipe.push(socket);
    let mut tries = 0;
    loop {
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(&pipe);
        match opened {
            Err(error) if error.raw_os_error() == Some(PIPE_BUSY) && tries < 40 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            opened => return opened,
        }
    }
}

fn for_agent(words: &[String]) -> Result<i32, Trouble> {
    let (true, Some(socket), Ok(token)) =
        (in_chat(), std::env::var_os(SOCKET), std::env::var(TOKEN))
    else {
        return Err("This chat is over, so its commands don't work any more."
            .to_owned()
            .into());
    };
    let folder = std::env::current_dir().unwrap_or_default();
    let request = json!({
        "id": 1,
        "token": token,
        "method": "command",
        "params": { "words": words, "input": typed_in(words)?, "folder": folder },
    });
    Ok(print(&ask(Path::new(&socket), &request)?))
}

/// Sends one request and waits for what Misty says to it.
pub fn ask(socket: &Path, request: &Value) -> Result<Value, Trouble> {
    let mut stream = connect(socket).map_err(|error| format!("Misty isn't answering: {error}"))?;
    writeln!(stream, "{request}")
        .and_then(|()| stream.flush())
        .map_err(|error| format!("couldn't ask Misty: {error}"))?;
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { break };
        let mut heard: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        if let Some(why) = heard["error"]["message"].as_str() {
            return Err(Trouble {
                why: why.to_owned(),
                is_refused: heard["error"]["code"] == "not_allowed",
            });
        }
        if let Some(said) = heard.get_mut("result") {
            return Ok(said.take());
        }
    }
    let why = "Misty stopped answering. The result is unknown, so check before repeating it.";
    Err(why.to_owned().into())
}

/// Shows what Misty said, and gives the exit code.
pub fn print(said: &Value) -> i32 {
    let code = said["code"]
        .as_i64()
        .and_then(|code| i32::try_from(code).ok())
        .unwrap_or(1);
    if said["json"] == true {
        // Programs read one line from standard output, whatever came of it.
        let _ = writeln!(io::stdout(), "{}", with_pictures(said));
        return code;
    }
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
    // Whoever reads the output may have stopped, as `| head` does.
    let _ = if matches!(code, 1 | 2 | 4) {
        writeln!(io::stderr(), "{text}")
    } else {
        writeln!(io::stdout(), "{text}")
    };
    code
}

/// The answer for programs, with where its pictures were saved.
fn with_pictures(said: &Value) -> String {
    let text = said["text"].as_str().unwrap_or_default();
    let saved: Vec<String> = said["pictures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|picture| save(picture).ok())
        .map(|path| path.display().to_string())
        .collect();
    let Ok(mut answer) = serde_json::from_str::<Value>(text) else {
        return text.to_owned();
    };
    if !saved.is_empty() {
        answer["pictures"] = json!(saved);
    }
    answer.to_string()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_for_programs_stays_one_object_with_pictures_in_it() {
        let text = json!({ "ok": true, "result": {} }).to_string();
        let plain = json!({ "text": text, "code": 0, "json": true, "pictures": [] });
        assert_eq!(with_pictures(&plain), text);
        let picture = json!({ "data": "aGk=", "type": "image/png" });
        let drawn = json!({ "text": text, "json": true, "pictures": [picture] });
        let answer: Value = serde_json::from_str(&with_pictures(&drawn)).unwrap();
        let path = answer["pictures"][0].as_str().unwrap();
        assert!(path.ends_with(".png"));
        std::fs::remove_file(path).unwrap();
    }
}
