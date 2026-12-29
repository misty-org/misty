use serde_json::json;

use super::*;
use crate::engine::replay::transcript::{Entry, ExitKind, Header, Transcript};

fn header() -> Header {
    Header {
        provider: "claude".into(),
        protocol: "stream-json".into(),
        version: "test".into(),
        scenario: "scrub".into(),
        metadata: Default::default(),
    }
}

#[test]
fn the_scrubber_hides_paths_people_and_secrets() {
    let scrubber = Scrubber::new()
        .replace("/private/tmp/scratch/run", "$FOLDER")
        .replace("/tmp/scratch/run", "$FOLDER")
        .replace("/Users/someone", "$HOME")
        .replace("someone", "$USER");
    let value = scrubber.value(&json!({
        "cwd": "/private/tmp/scratch/run",
        "other": "/tmp/scratch/run/a.txt",
        "home": "/Users/someone/.claude/x",
        "who": "made by someone",
        "mail": "write to someone.else@example.org",
        "key": "sk-live_abcdef",
        "n": 4
    }));
    assert_eq!(value["cwd"], "$FOLDER");
    assert_eq!(value["other"], "$FOLDER/a.txt");
    assert_eq!(value["home"], "$HOME/.claude/x");
    assert_eq!(value["who"], "made by $USER");
    assert_eq!(value["mail"], "write to person@example.com");
    assert_eq!(value["key"], "***");
    assert_eq!(value["n"], 4);
}

#[test]
fn named_fields_are_replaced_wherever_they_are() {
    let scrubber = Scrubber::new()
        .field("plugins", json!([]))
        .field("plugins", json!(["kept last"]));
    let value = scrubber.value(&json!({
        "frame": { "plugins": [{ "path": "/Users/x/plugin" }], "tools": ["Bash"] }
    }));
    assert_eq!(value["frame"]["plugins"], json!(["kept last"]));
    assert_eq!(value["frame"]["tools"], json!(["Bash"]));
}

#[test]
fn folders_are_scrubbed_through_their_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let scrubber = Scrubber::new().folder(dir.path());
    let real = std::fs::canonicalize(dir.path()).unwrap();
    assert_eq!(scrubber.text(&real.to_string_lossy()), "$FOLDER");
    assert_eq!(
        scrubber.text(&format!("{}/x", dir.path().display())),
        "$FOLDER/x"
    );
}

#[test]
fn a_recording_reads_back_as_a_transcript() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out/claude-scrub.ndjson");
    let scrubber = Scrubber::new().replace("/work/here", "$FOLDER");
    let recorder = Recorder::create(&path, &header(), scrubber).unwrap();
    recorder.outbound(r#"{"type":"user","cwd":"/work/here"}"#);
    recorder.inbound("");
    recorder.inbound(r#"{"type":"result","is_error":false}"#);
    recorder.inbound("plain stderr-ish line");
    recorder.exit(ExitKind::Success, None, true);
    assert_eq!(recorder.path(), path);
    let transcript = Transcript::load(&path).unwrap();
    assert_eq!(transcript.header.scenario, "scrub");
    assert_eq!(transcript.entries.len(), 4);
    assert!(matches!(
        &transcript.entries[0],
        Entry::ExpectOutbound { frame, .. } if frame["cwd"] == "$FOLDER"
    ));
    assert!(matches!(
        &transcript.entries[2],
        Entry::EmitInbound { frame, .. } if frame == &json!("plain stderr-ish line")
    ));
    assert!(matches!(
        transcript.entries[3],
        Entry::RuntimeExit {
            status: ExitKind::Success,
            after_input_closed: true,
            ..
        }
    ));
}
