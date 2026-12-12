use std::io::{self, BufReader};
use std::path::PathBuf;
use std::process::ExitCode;

use engine::replay::{
    fake_engine, fake_placeholders, FakeOptions, Transcript, FAKE_FOLDER_ENV, FAKE_SPEED_ENV,
    FAKE_TRANSCRIPT_ENV,
};

fn main() -> ExitCode {
    let Some(path) = std::env::var_os(FAKE_TRANSCRIPT_ENV).map(PathBuf::from) else {
        eprintln!("fake-engine: set {FAKE_TRANSCRIPT_ENV} to a transcript");
        return ExitCode::from(2);
    };
    let transcript = match Transcript::load(&path) {
        Ok(transcript) => transcript,
        Err(error) => {
            eprintln!("fake-engine: {error}");
            return ExitCode::from(2);
        }
    };
    let folder = std::env::var(FAKE_FOLDER_ENV).ok().or_else(|| {
        std::env::current_dir()
            .ok()
            .map(|dir| dir.to_string_lossy().into_owned())
    });
    let home = std::env::var("HOME").ok();
    let user = std::env::var("USER").ok();
    let options = FakeOptions {
        placeholders: fake_placeholders(folder.as_deref(), home.as_deref(), user.as_deref()),
        speed: std::env::var(FAKE_SPEED_ENV)
            .ok()
            .and_then(|speed| speed.parse().ok())
            .unwrap_or(0.0),
    };
    let outcome = fake_engine::run(
        &transcript,
        BufReader::new(io::stdin().lock()),
        io::stdout().lock(),
        &options,
    );
    if outcome.code() != 0 {
        eprintln!(
            "fake-engine: {} ({})",
            outcome.describe(),
            transcript.header.scenario
        );
    }
    ExitCode::from(outcome.code().clamp(0, 255) as u8)
}
