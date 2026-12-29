use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use regex::Regex;
use serde_json::Value;

use super::transcript::{line_frame, Entry, ExitKind, Header, Transcript};
use crate::engine::redact::redact_secrets;

pub const RECORD_ENV: &str = "MISTY_ENGINE_RECORD";

static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").expect("email pattern")
});

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scrubber {
    pairs: Vec<(String, String)>,
    fields: Vec<(String, Value)>,
}

impl Scrubber {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn replace(mut self, real: impl Into<String>, placeholder: &str) -> Self {
        let real = real.into();
        if real.len() > 1 && !self.pairs.iter().any(|(kept, _)| *kept == real) {
            self.pairs.push((real, placeholder.to_owned()));
            self.pairs
                .sort_by_key(|pair| std::cmp::Reverse(pair.0.len()));
        }
        self
    }

    pub fn field(mut self, key: &str, replacement: Value) -> Self {
        self.fields.retain(|(kept, _)| kept != key);
        self.fields.push((key.to_owned(), replacement));
        self
    }

    pub fn folder(self, folder: &Path) -> Self {
        let mut scrubber = self;
        let shown = folder.to_string_lossy().into_owned();
        if let Ok(real) = fs::canonicalize(folder) {
            scrubber = scrubber.replace(real.to_string_lossy().into_owned(), "$FOLDER");
        }
        if let Some(rest) = shown.strip_prefix("/private/") {
            scrubber = scrubber.replace(format!("/{rest}"), "$FOLDER");
        } else if shown.starts_with("/tmp/") || shown.starts_with("/var/") {
            scrubber = scrubber.replace(format!("/private{shown}"), "$FOLDER");
        }
        scrubber.replace(shown, "$FOLDER")
    }

    pub fn person(self) -> Self {
        let mut scrubber = self;
        if let Some(home) = std::env::var_os("HOME") {
            let home = home.to_string_lossy().into_owned();
            if home.len() > 1 {
                scrubber = scrubber.replace(home, "$HOME");
            }
        }
        for key in ["USER", "LOGNAME"] {
            if let Ok(name) = std::env::var(key) {
                if name.len() > 2 {
                    scrubber = scrubber.replace(name, "$USER");
                }
            }
        }
        scrubber
    }

    pub fn text(&self, text: &str) -> String {
        let mut out = EMAIL
            .replace_all(&redact_secrets(text), "person@example.com")
            .into_owned();
        for (real, placeholder) in &self.pairs {
            if out.contains(real.as_str()) {
                out = out.replace(real.as_str(), placeholder);
            }
        }
        out
    }

    pub fn value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.text(text)),
            Value::Array(items) => Value::Array(items.iter().map(|v| self.value(v)).collect()),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, value)| {
                        let value = match self.fields.iter().find(|(field, _)| field == key) {
                            Some((_, replacement)) => replacement.clone(),
                            None => self.value(value),
                        };
                        (self.text(key), value)
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

struct State {
    file: File,
    last: Instant,
}

pub struct Recorder {
    path: PathBuf,
    scrubber: Scrubber,
    state: Mutex<State>,
}

impl Recorder {
    pub fn create(path: &Path, header: &Header, scrubber: Scrubber) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create(path)?;
        let header = Header {
            metadata: match scrubber.value(&Value::Object(header.metadata.clone())) {
                Value::Object(map) => map,
                _ => Default::default(),
            },
            ..header.clone()
        };
        writeln!(file, "{}", Transcript::header_line(&header))?;
        Ok(Self {
            path: path.to_owned(),
            scrubber,
            state: Mutex::new(State {
                file,
                last: Instant::now(),
            }),
        })
    }

    pub fn from_env(header: &Header, scrubber: Scrubber) -> Option<Self> {
        if !cfg!(debug_assertions) {
            return None;
        }
        let dir = std::env::var_os(RECORD_ENV)?;
        let name = format!(
            "{}-{}.ndjson",
            header.provider,
            header
                .scenario
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                })
                .collect::<String>()
        );
        Self::create(&Path::new(&dir).join(name), header, scrubber).ok()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, entry: Entry) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if let Ok(line) = serde_json::to_string(&entry) {
            let _ = writeln!(state.file, "{line}");
            let _ = state.file.flush();
        }
    }

    fn since_last(&self) -> u64 {
        let Ok(mut state) = self.state.lock() else {
            return 0;
        };
        let now = Instant::now();
        let elapsed = now.duration_since(state.last).as_millis() as u64;
        state.last = now;
        elapsed
    }

    pub fn outbound(&self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        self.since_last();
        self.write(Entry::ExpectOutbound {
            label: None,
            frame: self.scrubber.value(&line_frame(line)),
        });
    }

    pub fn inbound(&self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let after_ms = self.since_last();
        self.write(Entry::EmitInbound {
            label: None,
            frame: self.scrubber.value(&line_frame(line)),
            after_ms: (after_ms > 0).then_some(after_ms),
        });
    }

    pub fn exit(&self, status: ExitKind, error: Option<&str>, after_input_closed: bool) {
        self.write(Entry::RuntimeExit {
            status,
            error: error.map(|error| Value::String(self.scrubber.text(error))),
            after_input_closed,
        });
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "tests build their fixtures in their own temporary folders"
)]
#[path = "recorder_tests.rs"]
mod tests;
