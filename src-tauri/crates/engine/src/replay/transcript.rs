// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), packages/contracts/src/orchestrationV2.ts and packages/provider-testing/src/replayTranscript.ts. Changed by Misty.
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExitKind {
    Success,
    Error,
    Cancelled,
}

impl ExitKind {
    pub fn code(self) -> i32 {
        match self {
            Self::Success => 0,
            Self::Error => 1,
            Self::Cancelled => 130,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Entry {
    ExpectOutbound {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        frame: Value,
    },
    EmitInbound {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        frame: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after_ms: Option<u64>,
    },
    RuntimeExit {
        status: ExitKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<Value>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        after_input_closed: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub provider: String,
    pub protocol: String,
    pub version: String,
    pub scenario: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub metadata: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transcript {
    pub header: Header,
    pub entries: Vec<Entry>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TranscriptError {
    Empty,
    MissingHeader,
    Line { line: usize, message: String },
    Io(String),
}

impl fmt::Display for TranscriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("the transcript has no records"),
            Self::MissingHeader => f.write_str("the transcript has no transcript_start header"),
            Self::Line { line, message } => write!(f, "line {line}: {message}"),
            Self::Io(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for TranscriptError {}

#[derive(Serialize)]
struct HeaderRecord<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(flatten)]
    header: &'a Header,
}

pub fn line_frame(line: &str) -> Value {
    serde_json::from_str(line).unwrap_or_else(|_| Value::String(line.to_owned()))
}

pub fn frame_line(frame: &Value) -> String {
    match frame {
        Value::String(raw) => raw.clone(),
        other => other.to_string(),
    }
}

impl Transcript {
    pub fn parse(input: &str) -> Result<Self, TranscriptError> {
        let mut lines = input
            .lines()
            .enumerate()
            .map(|(at, line)| (at + 1, line.trim()))
            .filter(|(_, line)| !line.is_empty());
        let (first_line, first) = lines.next().ok_or(TranscriptError::Empty)?;
        let first: Value = serde_json::from_str(first).map_err(|error| TranscriptError::Line {
            line: first_line,
            message: error.to_string(),
        })?;
        if first["type"] != "transcript_start" {
            return Err(TranscriptError::MissingHeader);
        }
        let header: Header =
            serde_json::from_value(first).map_err(|error| TranscriptError::Line {
                line: first_line,
                message: error.to_string(),
            })?;
        let mut entries = Vec::new();
        for (line, text) in lines {
            let value: Value =
                serde_json::from_str(text).map_err(|error| TranscriptError::Line {
                    line,
                    message: error.to_string(),
                })?;
            if value["type"] == "transcript_start" {
                return Err(TranscriptError::Line {
                    line,
                    message: "transcript_start is only valid as the first record".into(),
                });
            }
            let entry: Entry =
                serde_json::from_value(value).map_err(|error| TranscriptError::Line {
                    line,
                    message: error.to_string(),
                })?;
            entries.push(entry);
        }
        Ok(Self { header, entries })
    }

    pub fn load(path: &Path) -> Result<Self, TranscriptError> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| TranscriptError::Io(format!("{}: {error}", path.display())))?;
        Self::parse(&text)
    }

    pub fn header_line(header: &Header) -> String {
        serde_json::to_string(&HeaderRecord {
            kind: "transcript_start",
            header,
        })
        .unwrap_or_default()
    }

    pub fn to_ndjson(&self) -> String {
        let mut out = Self::header_line(&self.header);
        out.push('\n');
        for entry in &self.entries {
            out.push_str(&serde_json::to_string(entry).unwrap_or_default());
            out.push('\n');
        }
        out
    }

    pub fn inbound(&self) -> impl Iterator<Item = &Value> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::EmitInbound { frame, .. } => Some(frame),
            _ => None,
        })
    }

    pub fn outbound(&self) -> impl Iterator<Item = &Value> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::ExpectOutbound { frame, .. } => Some(frame),
            _ => None,
        })
    }
}
