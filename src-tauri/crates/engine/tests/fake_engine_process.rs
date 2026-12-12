#![allow(
    clippy::disallowed_methods,
    reason = "tests build their fixtures in their own temporary folders"
)]
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use engine::replay::{FAKE_FOLDER_ENV, FAKE_TRANSCRIPT_ENV};

const TRANSCRIPT: &str = r#"{"type":"transcript_start","provider":"claude","protocol":"stream-json","version":"test","scenario":"process"}
{"type":"emit_inbound","frame":{"type":"system","subtype":"init","cwd":"$FOLDER"}}
{"type":"expect_outbound","frame":{"type":"user","message":{"role":"user","content":"<string>"}}}
{"type":"emit_inbound","frame":{"type":"result","subtype":"success","is_error":false}}
{"type":"runtime_exit","status":"success","afterInputClosed":true}
"#;

fn fake(transcript: &str) -> (tempfile::TempDir, Command) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.ndjson");
    std::fs::write(&path, transcript).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_fake-engine"));
    command
        .env(FAKE_TRANSCRIPT_ENV, &path)
        .env(FAKE_FOLDER_ENV, "/work/folder")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    (dir, command)
}

#[test]
fn the_fake_engine_plays_a_transcript_over_pipes() {
    let (_dir, mut command) = fake(TRANSCRIPT);
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let init: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(init["cwd"], "/work/folder");
    writeln!(
        stdin,
        r#"{{"type":"user","message":{{"role":"user","content":"hello"}}}}"#
    )
    .unwrap();
    line.clear();
    stdout.read_line(&mut line).unwrap();
    assert!(line.contains("\"result\""));
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_mismatch_exits_with_its_code_and_says_why() {
    let (_dir, mut command) = fake(TRANSCRIPT);
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, r#"{{"type":"control_request"}}"#).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&output.stderr).contains("did not match"));
}

#[test]
fn without_a_transcript_it_refuses() {
    let output = Command::new(env!("CARGO_BIN_EXE_fake-engine"))
        .env_remove(FAKE_TRANSCRIPT_ENV)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn every_recorded_fixture_replays_through_the_fake_engine() {
    use engine::replay::{fake_placeholders, Entry, ExitKind, Matcher, Transcript};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let mut played = 0;
    for engine in std::fs::read_dir(&root).unwrap().flatten() {
        for file in std::fs::read_dir(engine.path()).unwrap().flatten() {
            let path = file.path();
            if path.extension().and_then(|e| e.to_str()) != Some("ndjson") {
                continue;
            }
            let transcript = Transcript::load(&path).unwrap();
            let placeholders =
                fake_placeholders(Some("/work/folder"), Some("/home/test"), Some("tester"));
            let matcher = Matcher::new(placeholders);
            let mut child = Command::new(env!("CARGO_BIN_EXE_fake-engine"))
                .env(FAKE_TRANSCRIPT_ENV, &path)
                .env(FAKE_FOLDER_ENV, "/work/folder")
                .env("HOME", "/home/test")
                .env("USER", "tester")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let stdout = child.stdout.take().unwrap();
            let reader = std::thread::spawn(move || {
                BufReader::new(stdout)
                    .lines()
                    .map_while(Result::ok)
                    .collect::<Vec<String>>()
            });
            let mut stdin = child.stdin.take().unwrap();
            for frame in transcript.outbound() {
                let line = matcher.materialize(frame).to_string();
                let _ = writeln!(stdin, "{line}");
            }
            drop(stdin);
            let output = child.wait_with_output().unwrap();
            let lines = reader.join().unwrap();
            let exit = transcript
                .entries
                .iter()
                .find_map(|entry| match entry {
                    Entry::RuntimeExit { status, .. } => Some(*status),
                    _ => None,
                })
                .unwrap_or(ExitKind::Success);
            assert_eq!(
                output.status.code(),
                Some(exit.code()),
                "{}: {}",
                path.display(),
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                lines.len(),
                transcript.inbound().count(),
                "{}",
                path.display()
            );
            assert!(lines.iter().all(|line| !line.contains("$FOLDER")));
            played += 1;
        }
    }
    assert!(played >= 20, "only {played} fixtures replayed");
}
