pub mod fake_engine;
pub mod matcher;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a recording is a developer's own file, written only in dev builds where MISTY_ENGINE_RECORD points"
)]
pub mod recorder;
#[allow(
    clippy::disallowed_methods,
    reason = "transcripts are test fixtures the replay harness reads"
)]
pub mod transcript;

pub use fake_engine::{FakeOptions, FakeOutcome};
pub use matcher::{Matcher, Mismatch, Placeholders};
pub use recorder::{Recorder, Scrubber};
pub use transcript::{Entry, ExitKind, Header, Transcript, TranscriptError};

pub const FAKE_TRANSCRIPT_ENV: &str = "MISTY_FAKE_TRANSCRIPT";
pub const FAKE_FOLDER_ENV: &str = "MISTY_FAKE_FOLDER";
pub const FAKE_SPEED_ENV: &str = "MISTY_FAKE_SPEED";

pub fn fake_placeholders(
    folder: Option<&str>,
    home: Option<&str>,
    user: Option<&str>,
) -> Placeholders {
    let mut placeholders = Placeholders::new();
    if let Some(folder) = folder {
        placeholders = placeholders.with("$FOLDER", folder);
    }
    if let Some(home) = home {
        placeholders = placeholders.with("$HOME", home);
    }
    if let Some(user) = user {
        placeholders = placeholders.with("$USER", user);
    }
    placeholders
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "tests read the fixtures in testdata"
)]
#[path = "transcript_tests.rs"]
mod transcript_tests;
