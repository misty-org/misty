//! Kimi answers a turn that failed as if it were done. What really happened is only in the log it keeps of the chat,
//! which Misty reads and never writes.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads the log Kimi keeps of this very chat"
)]

use std::ffi::OsString;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::agent::{set, Agent, Diary, Env};
use crate::engine::providers::acp::consent::Setting;
use crate::engine::providers::acp::dialect::{command_told, exit_line, has_ended, parts_mut};
use futures_util::future::BoxFuture;

const LOOKS: u32 = 40;
const LOOK_EVERY: Duration = Duration::from_millis(50);
const FAILED: &str = "Kimi stopped this turn because of an error.";

/// Where the log of a chat was before a prompt.
#[derive(Debug)]
pub struct Log {
    sessions: PathBuf,
    session: String,
    from: u64,
}

fn sessions(env: &[(OsString, OsString)]) -> Option<PathBuf> {
    let get = |key: &str| {
        env.iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| PathBuf::from(value))
            .filter(|path| !path.as_os_str().is_empty())
    };
    get("KIMI_CODE_HOME")
        .or_else(|| {
            get("HOME")
                .or_else(|| get("USERPROFILE"))
                .map(|home| home.join(".kimi-code"))
        })
        .map(|home| home.join("sessions"))
}

fn file_of(sessions: &Path, session: &str) -> Option<PathBuf> {
    std::fs::read_dir(sessions)
        .ok()?
        .flatten()
        .map(|workspace| {
            workspace
                .path()
                .join(session)
                .join("agents")
                .join("main")
                .join("wire.jsonl")
        })
        .find(|file| file.is_file())
}

/// The last end of a turn written after `from`.
fn ended(file: &Path, from: u64) -> Option<Value> {
    let mut file = std::fs::File::open(file).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let whole = bytes.iter().rposition(|byte| *byte == b'\n')?;
    String::from_utf8_lossy(&bytes[..whole])
        .lines()
        .rev()
        .filter(|line| line.contains("\"turn.ended\""))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|entry| entry["type"] == "turn.ended" && entry["agentId"] == "main")
}

fn failure(ended: &Value) -> Option<Failure> {
    if ended["reason"] != "failed" {
        return None;
    }
    let error = &ended["error"];
    let code = error["code"].as_str();
    let class = match code {
        Some("provider.rate_limit") => FailureClass::UsageLimit,
        Some("provider.connection_error") => FailureClass::TransportError,
        _ => FailureClass::ProviderError,
    };
    let mut failure = Failure::new(class, error["message"].as_str().unwrap_or(FAILED));
    failure.code = code.map(str::to_owned);
    failure.retryable = error["retryable"].as_bool();
    Some(failure)
}

impl Log {
    /// Remembers where the log ends now, so only this prompt's end is read later.
    pub fn mark(env: &[(OsString, OsString)], session: &str) -> Option<Self> {
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
        if session.is_empty() || !session.chars().all(plain) {
            return None;
        }
        let sessions = sessions(env)?;
        let from = file_of(&sessions, session)
            .and_then(|file| file.metadata().ok())
            .map_or(0, |about| about.len());
        Some(Self {
            sessions,
            session: session.to_owned(),
            from,
        })
    }

    /// Why the prompt failed, if it did. Kimi writes it down just after it answers.
    pub async fn failure(self) -> Option<Failure> {
        let file = file_of(&self.sessions, &self.session)?;
        for _ in 0..LOOKS {
            if let Some(ended) = ended(&file, self.from) {
                return failure(&ended);
            }
            tokio::time::sleep(LOOK_EVERY).await;
        }
        None
    }
}

impl Diary for Log {
    fn failure(self: Box<Self>) -> BoxFuture<'static, Option<Failure>> {
        Box::pin(Log::failure(*self))
    }
}

/// The output and the exit code of a command, out of the one text Kimi makes of them.
fn printed(told: &str, failed: bool) -> Option<(&str, i64)> {
    if !failed {
        return (told == "Command executed successfully.").then_some(("", 0));
    }
    let (output, code) = exit_line(told, "Command failed with exit code: ", ".")?;
    let bare = output == format!("Process exited with code {code}");
    Some((if bare { "" } else { output }, code))
}

fn tidy(update: &mut Value) {
    if !has_ended(update) {
        // The text of a call that runs is only its input as it is being written.
        let runs = matches!(update["status"].as_str(), Some("pending" | "in_progress"));
        if let (true, Some(parts)) = (runs, parts_mut(update)) {
            parts.retain(|part| part["content"]["type"] != "text");
        }
        return;
    }
    let failed = update["status"] == "failed";
    let told = update["rawOutput"]
        .as_str()
        .and_then(|told| printed(told, failed))
        .map(|(output, code)| (output.to_owned(), code));
    if let Some((output, code)) = told {
        command_told(update, &output, Some(code));
    }
}

pub struct Kimi;

impl Agent for Kimi {
    fn id(&self) -> &'static str {
        "kimi"
    }
    fn name(&self) -> &'static str {
        "Kimi"
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    // Its own names: `yolo` still stops for risky steps and `auto` never does.
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("default", Some("yolo"), "auto"))
    }
    fn asking_env(&self, _asks: bool, env: &mut Env) {
        set(env, "KIMI_CODE_NO_AUTO_UPDATE", "1");
    }
    fn diary(&self, env: &[(OsString, OsString)], session: &str) -> Option<Box<dyn Diary>> {
        Some(Box::new(Log::mark(env, session)?))
    }
    /// Its title names only the tool. What it wants to do is in the text below it.
    fn reason(&self, call: &Value) -> Option<String> {
        let content = call["content"].as_array()?;
        content
            .iter()
            .find_map(|entry| entry["content"]["text"].as_str())
            .map(str::to_owned)
    }
}

#[cfg(test)]
mod tests;
