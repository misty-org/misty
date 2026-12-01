#![allow(clippy::disallowed_methods)]

use super::*;
use serde_json::{json, Value};

fn varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn field(out: &mut Vec<u8>, number: u64, bytes: &[u8]) {
    varint(out, (number << 3) | 2);
    varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn wrapped(inner: &[u8]) -> Vec<u8> {
    let mut blob = Vec::new();
    field(&mut blob, 20, inner);
    blob
}

fn user_step(text: &str) -> Vec<u8> {
    let mut inner = Vec::new();
    field(&mut inner, 2, text.as_bytes());
    wrapped(&inner)
}

fn assistant_step(text: &str) -> Vec<u8> {
    let mut inner = Vec::new();
    field(&mut inner, 1, text.as_bytes());
    wrapped(&inner)
}

struct AgyHome {
    dir: tempfile::TempDir,
    previous: Option<std::ffi::OsString>,
    _held: parking_lot::MutexGuard<'static, ()>,
}

impl AgyHome {
    fn new() -> Self {
        let held = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let dir = tempfile::tempdir().unwrap();
        let previous = std::env::var_os("ANTIGRAVITY_HOME");
        std::env::set_var("ANTIGRAVITY_HOME", dir.path());
        Self {
            dir,
            previous,
            _held: held,
        }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn conversation(&self, id: &str, steps: &[(i64, Vec<u8>)]) -> std::path::PathBuf {
        let path = self.path().join(format!("{id}.db"));
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE steps(idx INTEGER, step_type INTEGER, step_payload BLOB);",
        )
        .unwrap();
        for (index, (step_type, blob)) in steps.iter().enumerate().rev() {
            conn.execute(
                "INSERT INTO steps VALUES(?1, ?2, ?3)",
                rusqlite::params![index as i64, step_type, blob],
            )
            .unwrap();
        }
        path
    }
}

impl Drop for AgyHome {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(value) => std::env::set_var("ANTIGRAVITY_HOME", value),
            None => std::env::remove_var("ANTIGRAVITY_HOME"),
        }
    }
}

const FIRST_REPLY: &str = "Here is the plan for the migration, step by step with the risks noted.";

#[test]
fn a_summary_takes_its_title_from_the_first_prompt_and_its_times_from_the_cli_log() {
    let home = AgyHome::new();
    let long_prompt = format!("Plan the database migration {}", "carefully ".repeat(10));
    let history = [
        json!({"conversationId": "conv-1", "timestamp": 1_764_583_200_000_i64, "display": long_prompt}),
        json!({"conversationId": "other", "timestamp": 1, "display": "not this chat"}),
        json!({"conversationId": "conv-1", "timestamp": 1_764_583_260_000_i64, "display": "   "}),
        json!({"conversationId": "conv-1", "timestamp": 1_764_583_320_000_i64, "display": "Now write it"}),
        json!({"conversationId": "conv-1", "timestamp": 1_764_583_380_000_i64, "display": "And test it"}),
    ]
    .iter()
    .map(Value::to_string)
    .chain(["not json".to_string()])
    .collect::<Vec<_>>()
    .join("\n");
    std::fs::write(home.path().join("history.jsonl"), history).unwrap();
    let path = home.conversation(
        "conv-1",
        &[
            (STEP_USER, user_step("step text the log replaces")),
            (STEP_ASSISTANT, assistant_step(FIRST_REPLY)),
            (99, assistant_step(FIRST_REPLY)),
            (STEP_USER, user_step("second step text")),
        ],
    );

    let parsed = parse_agy_session(&path);
    let turns: Vec<(&str, &str)> = parsed
        .messages
        .iter()
        .map(|m| (m.role.as_str(), m.text.as_str()))
        .collect();
    assert_eq!(
        turns,
        [
            ("user", long_prompt.trim()),
            ("assistant", FIRST_REPLY),
            ("user", "Now write it"),
            ("user", "And test it"),
        ]
    );
    let seqs: Vec<i64> = parsed.messages.iter().map(|m| m.seq).collect();
    assert_eq!(seqs, [1, 2, 3, 4]);

    let summary = scan_agy_summary(&path);
    assert_eq!(summary.title.chars().count(), 80);
    assert!(summary.title.starts_with("Plan the database migration"));
    assert_eq!(summary.preview, "And test it");
    assert_eq!(summary.first_ts, Some(1_764_583_200_000));
    assert_eq!(summary.last_ts, Some(1_764_583_380_000));
    assert_eq!(summary.message_count, 4);
}

#[test]
fn a_summary_without_turns_falls_back_to_agys_own_summary_row() {
    let home = AgyHome::new();
    let path = home.conversation("conv-2", &[]);
    let bare = scan_agy_summary(&path);
    assert_eq!(bare.title, "Antigravity");
    assert_eq!(bare.message_count, 0);
    assert_eq!(bare.first_ts, None);

    let conn = rusqlite::Connection::open(home.path().join("conversation_summaries.db")).unwrap();
    conn.execute_batch(
        "CREATE TABLE conversation_summaries(conversation_id TEXT, title TEXT, preview TEXT, step_count INTEGER);
         INSERT INTO conversation_summaries VALUES('conv-2', 'Fix the login bug', 'Looked at auth.rs', 7);",
    )
    .unwrap();
    drop(conn);
    let stored = scan_agy_summary(&path);
    assert_eq!(stored.title, "Fix the login bug");
    assert_eq!(stored.preview, "Looked at auth.rs");
    assert_eq!(stored.message_count, 0);

    let missing = parse_agy_session(&home.path().join("never-written.db"));
    assert!(missing.messages.is_empty());
}

#[test]
fn replies_are_found_past_numbers_and_fixed_width_fields() {
    let mut inner = Vec::new();
    varint(&mut inner, 3 << 3);
    varint(&mut inner, 300);
    varint(&mut inner, (4 << 3) | 1);
    inner.extend_from_slice(&[0xff; 8]);
    varint(&mut inner, (5 << 3) | 5);
    inner.extend_from_slice(&[0x01; 4]);
    field(
        &mut inner,
        1,
        "Done: <FONT color=\"info\">the release notes</Font> are drafted for <@ana.k> and <@ two words>."
            .as_bytes(),
    );
    field(
        &mut inner,
        1,
        b"Waiting for the build to finish before replying further.",
    );
    field(&mut inner, 1, b"123e4567-e89b-12d3-a456-426614174000");
    let mut payload = wrapped(&inner);
    varint(&mut payload, (6 << 3) | 2);
    varint(&mut payload, 500);
    payload.extend_from_slice(b"cut short");

    let texts = proto_strings(&payload);
    assert_eq!(
        pick_assistant(&texts).as_deref(),
        Some("Done: the release notes are drafted for @ana.k and <@ two words>.")
    );
    assert!(read_varint(&[0xff; 11], 0).is_none());
    assert!(read_varint(&[0x80], 0).is_none());
}

#[test]
fn chinese_progress_pings_and_short_lines_are_not_replies() {
    for text in [
        "正在检查配置，请稍候",
        "正在处理…",
        "I will wait until the tests finish running here.",
        "short reply",
        "{\"json\": \"blob that is long enough to count\"}",
        "file:///Users/ana/project/notes/very/long/path.md",
    ] {
        assert!(!looks_like_assistant(text), "{text}");
    }
    assert!(looks_like_assistant("已经完成了配置检查，一切正常。"));
}
