use std::io::Cursor;

use serde_json::json;

use super::*;
use crate::engine::replay::matcher::Placeholders;

fn transcript(lines: &[Value], exit: Option<Entry>) -> Transcript {
    let mut text = String::from(
        r#"{"type":"transcript_start","provider":"test","protocol":"ndjson","version":"1","scenario":"t"}"#,
    );
    text.push('\n');
    for line in lines {
        text.push_str(&line.to_string());
        text.push('\n');
    }
    if let Some(exit) = exit {
        text.push_str(&serde_json::to_string(&exit).unwrap());
        text.push('\n');
    }
    Transcript::parse(&text).unwrap()
}

fn run_with(t: &Transcript, input: &str, options: &FakeOptions) -> (FakeOutcome, String) {
    let mut out = Vec::new();
    let outcome = run(t, Cursor::new(input.to_owned()), &mut out, options);
    (outcome, String::from_utf8(out).unwrap())
}

fn exit(status: ExitKind, after_input_closed: bool) -> Option<Entry> {
    Some(Entry::RuntimeExit {
        status,
        error: None,
        after_input_closed,
    })
}

#[test]
fn it_answers_as_recorded() {
    let t = transcript(
        &[
            json!({ "type": "emit_inbound", "frame": { "type": "system", "cwd": "$FOLDER" } }),
            json!({ "type": "expect_outbound", "frame": { "type": "user", "id": "<capture:msg>" } }),
            json!({ "type": "emit_inbound", "frame": { "type": "ack", "id": "<ref:msg>" }, "afterMs": 5000 }),
        ],
        exit(ExitKind::Success, true),
    );
    let options = FakeOptions {
        placeholders: Placeholders::new().with("$FOLDER", "/x/y"),
        speed: 0.0,
    };
    let (outcome, out) = run_with(&t, "\n{\"type\":\"user\",\"id\":\"m-7\"}\n", &options);
    assert_eq!(outcome, FakeOutcome::Exit(ExitKind::Success));
    assert_eq!(outcome.code(), 0);
    let lines: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines[0]["cwd"], "/x/y");
    assert_eq!(lines[1]["id"], "m-7");
}

#[test]
fn a_wrong_frame_stops_it() {
    let t = transcript(
        &[json!({ "type": "expect_outbound", "frame": { "type": "user" } })],
        exit(ExitKind::Success, false),
    );
    let (outcome, _) = run_with(
        &t,
        "{\"type\":\"control_request\"}\n",
        &FakeOptions::default(),
    );
    assert!(matches!(outcome, FakeOutcome::Mismatch { entry: 0, .. }));
    assert_eq!(outcome.code(), MISMATCH_CODE);
    assert!(outcome.describe().contains("did not match"));
}

#[test]
fn closing_input_early_is_reported() {
    let t = transcript(
        &[json!({ "type": "expect_outbound", "frame": { "type": "user" } })],
        None,
    );
    let (outcome, _) = run_with(&t, "", &FakeOptions::default());
    assert!(matches!(outcome, FakeOutcome::InputClosed { entry: 0, .. }));
    assert_eq!(outcome.code(), INPUT_CLOSED_CODE);
}

#[test]
fn frames_after_the_end_are_unexpected() {
    let t = transcript(&[], exit(ExitKind::Success, true));
    let (outcome, _) = run_with(&t, "{\"late\":true}\n", &FakeOptions::default());
    assert_eq!(
        outcome,
        FakeOutcome::Unexpected {
            frame: json!({ "late": true })
        }
    );
    let t = transcript(&[], None);
    let (outcome, _) = run_with(&t, "", &FakeOptions::default());
    assert_eq!(outcome, FakeOutcome::Exit(ExitKind::Success));
}

#[test]
fn errors_exit_at_once_and_cancels_wait_for_close() {
    let t = transcript(&[], exit(ExitKind::Error, false));
    let (outcome, _) = run_with(&t, "{\"ignored\":true}\n", &FakeOptions::default());
    assert_eq!(outcome, FakeOutcome::Exit(ExitKind::Error));
    assert_eq!(outcome.code(), 1);
    let t = transcript(&[], exit(ExitKind::Cancelled, false));
    let (outcome, _) = run_with(&t, "", &FakeOptions::default());
    assert_eq!(outcome.code(), 130);
}

#[test]
fn raw_frames_are_written_as_they_were() {
    let t = transcript(
        &[json!({ "type": "emit_inbound", "frame": "Warning: plain text" })],
        exit(ExitKind::Success, false),
    );
    let (_, out) = run_with(&t, "", &FakeOptions::default());
    assert_eq!(out, "Warning: plain text\n");
}
