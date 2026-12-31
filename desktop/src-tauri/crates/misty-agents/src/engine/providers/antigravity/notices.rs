//! Why a turn of Antigravity's failed. It ends such a turn as if it were done, and says why only in a line with a
//! warning sign. Only the lines it is known to write count, so an answer that quotes one stays an answer.

use std::sync::LazyLock;

use chrono::DateTime;
use regex::{Captures, Regex};
use serde_json::Value;

use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::failures::reset_at;

const NETWORK_LINE: &str =
    "\u{26a0} There was a network issue connecting to the server, please try again.";
const NETWORK: &str = "There was a network issue connecting to Antigravity. Retry this turn.";
const TIMED_OUT: &str =
    "Antigravity timed out waiting for a response from the server. Retry this turn.";
const VERIFY: &str = "Verify your Google account, then retry this turn.";
const MODELS_LOST: &str =
    "Antigravity lost track of its models. Send your message again to restart it and continue this chat.";
const NO_MODEL: &str =
    "Antigravity has no model for this turn. Choose one and send your message again.";
const THOUGHTS_LOST: &str =
    "The model can\u{2019}t read what was thought earlier in this chat. Choose another model or start a new chat.";
const LIMIT: &str = "You have reached your Antigravity quota for now.";
pub const FAILED: &str = "Antigravity stopped this turn because of an error.";
const LONGEST: usize = 16_384;

type Pattern = LazyLock<Option<Regex>>;

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: Pattern = LazyLock::new(|| Regex::new($pattern).ok());
    };
}

macro_rules! statuses {
    () => {
        "CANCELLED|UNKNOWN|INVALID_ARGUMENT|DEADLINE_EXCEEDED|NOT_FOUND|ALREADY_EXISTS|PERMISSION_DENIED|RESOURCE_EXHAUSTED|FAILED_PRECONDITION|ABORTED|OUT_OF_RANGE|UNIMPLEMENTED|INTERNAL|UNAVAILABLE|DATA_LOSS|UNAUTHENTICATED"
    };
}

pattern!(
    STATUS_LINE,
    concat!(
        r"^\u{26a0} (?:",
        statuses!(),
        r") \(code (?:[45]\d{2}|[1-9]|1[0-6])\)(?::(?: |$|\r?\n)|$)"
    )
);
pattern!(
    EXECUTOR_LINE,
    r"^\u{26a0} (?:(?:agent executor error|failed to construct executor|request failed \(code [45]\d{2}\)|request failed with status [45]\d{2}):(?: |$|\r?\n)|request failed with empty body \(code [45]\d{2}\)$)"
);
pattern!(
    BARE_LINE,
    r"^(?:\u{26a0} (?:agent executor error|failed to construct executor): [^\n]*|API key not valid\. Please pass a valid API key\.|Agent execution error: failed to create Gemini client: [^\n]*|Agent connection was lost and could not be re-established: Failed to rebuild agent: [\s\S]*)$"
);
pattern!(
    VERIFY_LINE,
    r"^\u{26a0}[\u{fe0e}\u{fe0f}]?[ \t]+Verification Required$"
);
pattern!(
    QUOTA_LINE,
    r"^\u{26a0} (?:(?:Individual|Third-party|Weekly) quota reached|(?:5-hour|Weekly) (?:third-party )?(?:(?:usage|quota) )?limit reached|(?:Third-party (?:usage|quota)|Usage|Quota) limit reached|You have exhausted your (?:quota|capacity) on this model|Your organization's prepaid balance is insufficient)\b"
);
pattern!(RETRY_LINE, r"^\u{26a0} (Model produced invalid output\.)$");
pattern!(EMPTY_LINE, r"\r?\n[ \t]*\r?\n");

pattern!(NEEDS_CHECK, r#"\breason"?\s*:\s*"?VALIDATION_REQUIRED\b"#);
pattern!(DENIED, r"PERMISSION_DENIED|\(403\)|Error 403|code 403");
pattern!(USED_UP, r#"\breason"?\s*:\s*"?QUOTA_EXHAUSTED\b"#);
pattern!(
    QUOTA_WORDS,
    r"(?i)(?:individual|third-party|weekly) quota reached|exhausted your (?:quota|capacity) on this model|RESOURCE_EXHAUSTED|exceeded your current quota|quota exceeded for|(?:(?:5-hour|weekly) (?:third-party )?|(?:usage|quota) )limit reached|prepaid balance is insufficient"
);
pattern!(
    THOUGHTS,
    r"\bmessages\.\d+\.content\.\d+(?:\.thinking\.signature: Field required|: Invalid `signature` in `thinking` block)|Corrupted thought signature"
);
pattern!(
    NO_PLAN_MODEL,
    r"^failed to construct executor: plan model not specified(?:; you must specify a valid model)?$"
);
pattern!(
    ERROR_TOLD,
    r"Error (\d{3}), Message: ([^\n]*?), Status: ([A-Z_]+|\d{3}[^,\n]*)"
);
pattern!(
    STATUS_TOLD,
    concat!(
        "(",
        statuses!(),
        r") \(code (\d{1,3})\)(?::[ \r\n]*([^\n\x00-\x08\x0e-\x1f]*))?"
    )
);
pattern!(
    ASSIST_TOLD,
    r"^Cloud Code Assist API error \((\d{3})\):\s*(\{[\s\S]*\})\s*$"
);
pattern!(KEY_REFUSED, r"\breason:API_KEY_|API key not valid");
pattern!(IDLE_STREAM, r"\brequest failed: stream idle timeout\b");
pattern!(
    BROKEN_LINE,
    r#"(?:stream reading error|request failed: (?:Post|Get) "https?:[^"\n]*"):[^\n]*?(?:unexpected EOF|EOF|connection reset by peer|broken pipe|network is unreachable|no such host|TLS handshake timeout|i/o timeout|context deadline exceeded|connection refused|use of closed network connection)"#
);
pattern!(
    RESET_TIME,
    r#"quotaResetTimeStamp"?\s*:\s*"?([0-9][0-9TZ:.+-]*)"#
);
pattern!(RESET_WAIT, r#"quotaResetDelay"?\s*:\s*"?([0-9][0-9a-z.]*)"#);
pattern!(RETRY_WAIT, r#"retryDelay"?\s*:\s*"?([0-9][0-9a-z.]*)"#);

fn fits(pattern: &Pattern, text: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(text))
}

fn parts<'a>(pattern: &Pattern, text: &'a str) -> Option<Captures<'a>> {
    pattern.as_ref()?.captures(text)
}

/// A line of Antigravity's own among its words.
#[derive(Debug, PartialEq)]
pub enum Notice {
    Failed(Failure),
    /// It tries again by itself.
    Retry(String),
}

/// The text between the line breaks Antigravity puts around such a line.
fn framed(text: &str) -> Option<&str> {
    let text = text
        .strip_prefix("\r\n")
        .or_else(|| text.strip_prefix('\n'))?;
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))?;
    (text.starts_with('\u{26a0}') && !text.ends_with('\n')).then_some(text)
}

/// What a piece of the answer says when it is such a line and nothing else. `named` when it belongs to a message with
/// an ID, where a line of Antigravity's own always stands between line breaks.
pub fn read(text: &str, named: bool) -> Option<Notice> {
    if text.len() > LONGEST {
        return None;
    }
    let frame = framed(text);
    if named && frame.is_none() {
        return None;
    }
    let line = frame.unwrap_or(text).trim();
    if let Some(told) = parts(&RETRY_LINE, line) {
        return Some(Notice::Retry(told[1].to_owned()));
    }
    let one = !line.contains('\n');
    let whole = frame.is_some_and(|frame| {
        !fits(&EMPTY_LINE, frame)
            && (frame == NETWORK_LINE || fits(&STATUS_LINE, frame) || fits(&EXECUTOR_LINE, frame))
    });
    let quota = one && line.len() <= 2_048 && fits(&QUOTA_LINE, line);
    let verify = line.len() <= 256 && fits(&VERIFY_LINE, line);
    if verify {
        return Some(Notice::Failed(check_account()));
    }
    (whole || quota || fits(&BARE_LINE, line)).then(|| {
        let said = line.trim_start_matches('\u{26a0}').trim();
        let failure = explain(line).unwrap_or_else(|| {
            Failure::new(
                FailureClass::ProviderError,
                first_line(said).unwrap_or(FAILED),
            )
        });
        Notice::Failed(failure)
    })
}

/// The first line of an error, unless it came out of a record that isn't text.
fn first_line(words: &str) -> Option<&str> {
    let line = words.lines().next()?.trim();
    let text = !line.contains(|c: char| c.is_control() || c == '\u{fffd}');
    (text && !line.is_empty()).then_some(line)
}

fn check_account() -> Failure {
    Failure::new(FailureClass::SignInNeeded, VERIFY).with_code("VALIDATION_REQUIRED")
}

/// When a quota is back, which is told as a time, as how long that takes, or only in the sentence.
fn back_at(words: &str) -> Option<i64> {
    let wait = |pattern: &Pattern| {
        parts(pattern, words).and_then(|told| reset_at(&format!("resets in {}", &told[1])))
    };
    parts(&RESET_TIME, words)
        .and_then(|told| DateTime::parse_from_rfc3339(&told[1]).ok())
        .map(|at| at.timestamp_millis())
        .or_else(|| wait(&RESET_WAIT))
        .or_else(|| reset_at(words))
        .or_else(|| wait(&RETRY_WAIT))
}

fn used_up(message: &str, words: &str) -> Failure {
    Failure::usage_limit(message, back_at(words)).with_code("QUOTA_EXHAUSTED")
}

/// The sentence in an error, which can be another error written as JSON.
fn sentence(message: &str) -> String {
    let inner = serde_json::from_str::<Value>(message)
        .ok()
        .and_then(|told| told["error"]["message"].as_str().map(str::to_owned));
    inner
        .unwrap_or_else(|| message.to_owned())
        .trim()
        .to_owned()
}

fn told_by_google(status: &str, code: &str, message: &str, words: &str) -> Failure {
    let message = sentence(message);
    if code == "429" || status == "RESOURCE_EXHAUSTED" || fits(&QUOTA_WORDS, &message) {
        let said = if message.is_empty() { LIMIT } else { &message };
        return used_up(said, words);
    }
    if fits(&KEY_REFUSED, words) || status == "UNAUTHENTICATED" {
        let said = format!("Google rejected the sign-in: {message}");
        return Failure::new(FailureClass::SignInNeeded, &said).with_code(status);
    }
    let said = if message.is_empty() {
        format!("Google returned error {code} ({status}).")
    } else {
        format!("Google returned an error: {message}")
    };
    Failure::new(FailureClass::ProviderError, &said).with_code(status)
}

/// What an error of Antigravity's means, as far as its words tell.
pub fn explain(words: &str) -> Option<Failure> {
    let said = words.trim().trim_start_matches('\u{26a0}').trim();
    if fits(&DENIED, words) && fits(&NEEDS_CHECK, words) {
        return Some(check_account());
    }
    if fits(&THOUGHTS, words) {
        return Some(Failure::new(FailureClass::ProviderError, THOUGHTS_LOST));
    }
    if words.contains("unknown model key MODEL_PLACEHOLDER_") {
        return Some(Failure::new(FailureClass::ProviderError, MODELS_LOST));
    }
    if fits(&NO_PLAN_MODEL, said) {
        return Some(Failure::new(FailureClass::ValidationError, NO_MODEL));
    }
    if let Some(told) = parts(&ASSIST_TOLD, said) {
        let error = serde_json::from_str::<Value>(&told[2]).unwrap_or(Value::Null);
        let message = error["error"]["message"].as_str().unwrap_or("");
        let status = error["error"]["status"].as_str().unwrap_or("");
        return Some(told_by_google(status, &told[1], message, words));
    }
    if let Some(told) = parts(&ERROR_TOLD, words) {
        return Some(told_by_google(&told[3], &told[1], &told[2], words));
    }
    if let Some(told) = parts(&STATUS_TOLD, words) {
        let message = told.get(3).map_or("", |message| message.as_str());
        return Some(told_by_google(&told[1], &told[2], message, words));
    }
    if fits(&USED_UP, words) || fits(&QUOTA_WORDS, said) {
        return Some(used_up(first_line(said).unwrap_or(LIMIT), words));
    }
    if fits(&KEY_REFUSED, words) {
        return Some(Failure::new(
            FailureClass::SignInNeeded,
            first_line(said).unwrap_or("Google rejected the API key."),
        ));
    }
    if fits(&IDLE_STREAM, words) {
        return Some(Failure::new(FailureClass::TransportError, TIMED_OUT));
    }
    let broken = words.contains(NETWORK_LINE.trim_start_matches(['\u{26a0}', ' ']));
    (broken || fits(&BROKEN_LINE, words))
        .then(|| Failure::new(FailureClass::TransportError, NETWORK))
}
