// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), packages/provider-testing/src/replayTranscript.ts and packages/effect-codex-app-server/src/replay.ts. Changed by Misty.
use std::io::{BufRead, Write};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use super::matcher::{Matcher, Mismatch, Placeholders};
use super::transcript::{frame_line, line_frame, Entry, ExitKind, Transcript};

pub const MISMATCH_CODE: i32 = 3;
pub const INPUT_CLOSED_CODE: i32 = 4;

#[derive(Clone, Debug, Default)]
pub struct FakeOptions {
    pub placeholders: Placeholders,
    pub speed: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FakeOutcome {
    Exit(ExitKind),
    Mismatch { entry: usize, mismatch: Mismatch },
    InputClosed { entry: usize, expected: Value },
    Unexpected { frame: Value },
    OutputClosed,
}

impl FakeOutcome {
    pub fn code(&self) -> i32 {
        match self {
            Self::Exit(kind) => kind.code(),
            Self::Mismatch { .. } | Self::Unexpected { .. } => MISMATCH_CODE,
            Self::InputClosed { .. } | Self::OutputClosed => INPUT_CLOSED_CODE,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Self::Exit(kind) => format!("exited as recorded ({kind:?})"),
            Self::Mismatch { entry, mismatch } => {
                format!("outbound frame for entry {entry} did not match: {mismatch}")
            }
            Self::InputClosed { entry, expected } => {
                format!("input closed while entry {entry} expected {expected}")
            }
            Self::Unexpected { frame } => format!("unexpected outbound frame {frame}"),
            Self::OutputClosed => "output closed".into(),
        }
    }
}

fn next_frame(input: &mut impl BufRead) -> Option<Value> {
    let mut line = String::new();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    return Some(line_frame(trimmed));
                }
            }
        }
    }
}

fn wait_for_close(input: &mut impl BufRead) -> Option<FakeOutcome> {
    next_frame(input).map(|frame| FakeOutcome::Unexpected { frame })
}

pub fn run(
    transcript: &Transcript,
    mut input: impl BufRead,
    mut output: impl Write,
    options: &FakeOptions,
) -> FakeOutcome {
    let mut matcher = Matcher::new(options.placeholders.clone());
    for (at, entry) in transcript.entries.iter().enumerate() {
        match entry {
            Entry::ExpectOutbound { frame, .. } => {
                let Some(actual) = next_frame(&mut input) else {
                    return FakeOutcome::InputClosed {
                        entry: at,
                        expected: frame.clone(),
                    };
                };
                if let Err(mismatch) = matcher.check(frame, &actual) {
                    return FakeOutcome::Mismatch {
                        entry: at,
                        mismatch,
                    };
                }
            }
            Entry::EmitInbound {
                frame, after_ms, ..
            } => {
                let delay = after_ms.unwrap_or(0) as f64 * options.speed;
                if delay >= 1.0 {
                    thread::sleep(Duration::from_millis(delay as u64));
                }
                let line = frame_line(&matcher.materialize(frame));
                if writeln!(output, "{line}")
                    .and_then(|_| output.flush())
                    .is_err()
                {
                    return FakeOutcome::OutputClosed;
                }
            }
            Entry::RuntimeExit {
                status,
                after_input_closed,
                ..
            } => {
                if *after_input_closed || *status == ExitKind::Cancelled {
                    if let Some(unexpected) = wait_for_close(&mut input) {
                        return unexpected;
                    }
                }
                return FakeOutcome::Exit(*status);
            }
        }
    }
    wait_for_close(&mut input).unwrap_or(FakeOutcome::Exit(ExitKind::Success))
}

#[cfg(test)]
#[path = "fake_engine_tests.rs"]
mod tests;
