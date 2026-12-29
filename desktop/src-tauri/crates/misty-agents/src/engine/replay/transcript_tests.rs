use serde_json::json;

use super::transcript::*;

const SAMPLE: &str = r#"
{"type":"transcript_start","provider":"claude","protocol":"stream-json","version":"2.1.334","scenario":"plain_answer","metadata":{"model":"haiku"}}
{"type":"expect_outbound","frame":{"type":"user","message":{"role":"user","content":"hi"}}}
{"type":"emit_inbound","frame":{"type":"system","subtype":"init"},"afterMs":40}
{"type":"emit_inbound","label":"answer","frame":"a plain line"}
{"type":"runtime_exit","status":"success","afterInputClosed":true}
"#;

#[test]
fn a_transcript_parses_and_round_trips() {
    let transcript = Transcript::parse(SAMPLE).unwrap();
    assert_eq!(transcript.header.provider, "claude");
    assert_eq!(transcript.header.metadata["model"], "haiku");
    assert_eq!(transcript.entries.len(), 4);
    assert_eq!(
        transcript.entries[1],
        Entry::EmitInbound {
            label: None,
            frame: json!({ "type": "system", "subtype": "init" }),
            after_ms: Some(40)
        }
    );
    assert_eq!(
        transcript.entries[3],
        Entry::RuntimeExit {
            status: ExitKind::Success,
            error: None,
            after_input_closed: true
        }
    );
    assert_eq!(transcript.inbound().count(), 2);
    assert_eq!(transcript.outbound().count(), 1);
    let again = Transcript::parse(&transcript.to_ndjson()).unwrap();
    assert_eq!(again, transcript);
}

#[test]
fn a_transcript_needs_its_header_first() {
    assert_eq!(Transcript::parse(" \n"), Err(TranscriptError::Empty));
    assert_eq!(
        Transcript::parse(r#"{"type":"emit_inbound","frame":{}}"#),
        Err(TranscriptError::MissingHeader)
    );
    let twice = format!(
        "{}\n{}",
        SAMPLE.trim(),
        r#"{"type":"transcript_start","provider":"x","protocol":"x","version":"x","scenario":"x"}"#
    );
    assert!(matches!(
        Transcript::parse(&twice),
        Err(TranscriptError::Line { line: 6, .. })
    ));
    assert!(matches!(
        Transcript::parse(&format!("{}\nnot json", SAMPLE.trim())),
        Err(TranscriptError::Line { .. })
    ));
}

#[test]
fn raw_lines_stay_raw() {
    assert_eq!(line_frame("hello"), json!("hello"));
    assert_eq!(frame_line(&json!("hello")), "hello");
    assert_eq!(line_frame(r#"{"a":1}"#), json!({ "a": 1 }));
    assert_eq!(frame_line(&json!({ "a": 1 })), r#"{"a":1}"#);
    assert_eq!(ExitKind::Cancelled.code(), 130);
}

#[test]
fn every_recorded_fixture_parses() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let mut seen = 0;
    for engine in std::fs::read_dir(&root).unwrap().flatten() {
        if !engine.path().is_dir() {
            continue;
        }
        for file in std::fs::read_dir(engine.path()).unwrap().flatten() {
            let path = file.path();
            if path.extension().and_then(|e| e.to_str()) != Some("ndjson") {
                continue;
            }
            let transcript = Transcript::load(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert!(
                transcript
                    .entries
                    .iter()
                    .any(|entry| matches!(entry, Entry::RuntimeExit { .. })),
                "{} has no runtime_exit",
                path.display()
            );
            let text = std::fs::read_to_string(&path).unwrap();
            if let Ok(home) = std::env::var("HOME") {
                assert!(
                    !text.contains(&home),
                    "{} names the home folder",
                    path.display()
                );
            }
            seen += 1;
        }
    }
    assert!(seen > 0, "no recorded fixtures found");
}
