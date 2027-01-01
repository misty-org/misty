use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde_json::{json, Value};

use super::*;
use crate::engine::output::FailureClass;
use crate::engine::providers::acp::agent::Diary;
use crate::engine::providers::antigravity::outcome::Steps;

const ROOT: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const CHILD: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const SWARM_CHILD: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";

fn write_json(path: &Path, value: &Value) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, serde_json::to_string(value).unwrap()).unwrap();
}

fn append_jsonl(path: &Path, lines: &[Value]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    use std::io::Write;
    for line in lines {
        writeln!(file, "{}", serde_json::to_string(line).unwrap()).unwrap();
    }
}

fn transcript_path(base: &Path, session: &str) -> std::path::PathBuf {
    base.join("brain")
        .join(session)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl")
}

#[test]
fn home_of_resolves_default_and_flag_overrides_and_rejects_relative_and_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    let env = vec![(OsString::from("HOME"), root.as_os_str().to_os_string())];
    let default_home = Home::of(&env, &[]).expect("default home");
    fs::create_dir_all(root.join(".gemini/antigravity-cli/conversations")).unwrap();
    fs::write(
        root.join(".gemini/antigravity-cli/conversations/ok.txt"),
        "hi",
    )
    .unwrap();
    assert!(default_home.file(&["conversations", "ok.txt"]).is_some());

    // --gemini-dir and --app-data-dir override the default location.
    let custom = root.join("custom-gemini");
    fs::create_dir_all(custom.join("alt-profile/sub")).unwrap();
    fs::write(custom.join("alt-profile/sub/a.json"), r#"{"ok":true}"#).unwrap();
    let args: Vec<OsString> = vec![
        "--gemini-dir".into(),
        custom.as_os_str().to_os_string(),
        "--app-data-dir=alt-profile".into(),
    ];
    let custom_home = Home::of(&[], &args).expect("flag home");
    assert_eq!(
        custom_home.json(&["sub", "a.json"], 1024),
        Some(json!({ "ok": true }))
    );

    // Relative --gemini-dir is rejected.
    assert!(Home::of(&[], &[OsString::from("--gemini-dir=relative/path")]).is_none());

    // Symlinked file and symlinked folder are refused.
    #[cfg(unix)]
    {
        let secret = root.join("outside.json");
        fs::write(&secret, r#"{"secret":1}"#).unwrap();
        std::os::unix::fs::symlink(&secret, custom.join("alt-profile/sub/link.json")).unwrap();
        assert!(custom_home.file(&["sub", "link.json"]).is_none());
        assert!(custom_home.json(&["sub", "link.json"], 1024).is_none());

        let outside_dir = root.join("outside_dir");
        fs::create_dir_all(&outside_dir).unwrap();
        fs::write(outside_dir.join("x.json"), "{}").unwrap();
        std::os::unix::fs::symlink(&outside_dir, custom.join("alt-profile/linked_dir")).unwrap();
        assert!(custom_home.file(&["linked_dir", "x.json"]).is_none());
        assert!(custom_home.names(&["linked_dir"], ".json").is_empty());
    }

    assert!(plain_id(ROOT));
    assert!(!plain_id("../escape"));
    assert!(!plain_id(""));
    assert!(!plain_id("has/slash"));
}

#[test]
fn tail_reads_appends_partial_lines_and_handles_truncation() {
    let dir = tempfile::tempdir().unwrap();
    let home = Home::at(dir.path());
    let log = transcript_path(dir.path(), CHILD);
    fs::create_dir_all(log.parent().unwrap()).unwrap();

    // Write one complete line and one partial line.
    fs::write(&log, "{\"step_index\":1}\n{\"step_index\":2").unwrap();
    let mut tail = Tail::of(CHILD, None);
    let first = tail.more(&home);
    assert_eq!(first, vec![json!({ "step_index": 1 })]);

    // Finish the partial line and add another.
    let mut f = fs::OpenOptions::new().append(true).open(&log).unwrap();
    use std::io::Write;
    write!(f, "}}\n{{\"step_index\":3}}\n").unwrap();
    let second = tail.more(&home);
    assert_eq!(
        second,
        vec![json!({ "step_index": 2 }), json!({ "step_index": 3 })]
    );

    // Truncate/rewrite with shorter content -> Tail resets from start.
    fs::write(&log, "{\"step_index\":9}\n").unwrap();
    let third = tail.more(&home);
    assert_eq!(third, vec![json!({ "step_index": 9 })]);
}

#[test]
fn story_parses_planner_tools_background_tasks_exit_codes_and_errors() {
    let mut story = Story::of(ROOT);
    let out = story.read(&json!({
        "step_index": 1,
        "type": "PLANNER_RESPONSE",
        "status": "COMPLETED",
        "model": "gemini-3.8-pro",
        "content": "Running build",
        "tool_calls": [
            {
                "name": "run_command",
                "args": { "CommandLine": "\"cargo check\"" }
            },
            {
                "name": "search_web",
                "args": { "Query": "\"rust acp\"" }
            }
        ]
    }));
    assert_eq!(story.model.as_deref(), Some("gemini-3.8-pro"));
    assert!(!story.quiet);
    assert_eq!(out.len(), 3);
    assert_eq!(out[1]["kind"], "execute");
    assert_eq!(out[2]["rawInput"]["query"], "rust acp");

    // First tool goes to background task.
    let bg = story.read(&json!({
        "step_index": 2,
        "type": "RUN_COMMAND",
        "status": "RUNNING",
        "created_at": "2026-01-01T00:00:10Z",
        "content": "Created At: 2026-01-01T00:00:10Z\nTool is running as a background task with task id: task-9"
    }));
    assert!(bg.is_empty());
    assert!(story.tasks_run());

    // Second tool finishes normally.
    let search_done = story.read(&json!({
        "step_index": 3,
        "type": "SEARCH_WEB",
        "status": "COMPLETED",
        "content": "Found 3 results"
    }));
    assert_eq!(search_done.len(), 1);
    assert_eq!(search_done[0]["status"], "completed");

    // SYSTEM_MESSAGE finishes background task with real Antigravity wording ("Command exited with code 0.").
    let done = story.read(&json!({
        "step_index": 4,
        "type": "SYSTEM_MESSAGE",
        "status": "COMPLETED",
        "content": "[Message] timestamp=2026-01-01T00:00:12Z sender=task-9 priority=LOW content=Task id \"task-9\" finished with result:\nall good\nCommand exited with code 0.</SYSTEM_MESSAGE>"
    }));
    assert_eq!(done.len(), 1);
    assert_eq!(done[0]["status"], "completed");
    assert_eq!(done[0]["rawOutput"]["exitCode"], 0);
    assert!(!story.tasks_run());

    // Both "The command exited with code 1." and "Command failed with exit code: 2" parse exitCode.
    assert_eq!(printed("The command exited with code 1.")["exitCode"], 1);
    assert_eq!(printed("Command failed with exit code: 2")["exitCode"], 2);

    // ERROR_MESSAGE sets quiet + error.
    let _ = story.read(&json!({
        "step_index": 5,
        "type": "ERROR_MESSAGE",
        "status": "COMPLETED",
        "error": "RESOURCE_EXHAUSTED (code 429): quota reached"
    }));
    assert!(story.quiet);
    assert!(story
        .error
        .as_deref()
        .is_some_and(|e| e.contains("RESOURCE_EXHAUSTED")));

    // Closing cancels any remaining open tools/tasks.
    let _ = story.read(&json!({
        "step_index": 6,
        "type": "PLANNER_RESPONSE",
        "status": "COMPLETED",
        "tool_calls": [{ "name": "read_file", "args": { "Path": "\"/a\"" } }]
    }));
    let closed = story.close();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0]["status"], "cancelled");
}

#[test]
fn work_links_helper_delays_steps_one_look_and_finishes_on_idle_report() {
    let dir = tempfile::tempdir().unwrap();
    let home = Home::at(dir.path());
    let mut work = Work::new(home, ROOT);

    work.take(Order::Launch(vec![Worker {
        native: "call-1".to_owned(),
        call: "call-1".to_owned(),
        name: None,
        role: "Auditor".to_owned(),
        prompt: "Check crates".to_owned(),
    }]));
    work.take(Order::Detached("call-1".to_owned()));

    // Write subagent record + child launch message + child transcript.
    write_json(
        &dir.path().join(format!(
            "brain/{ROOT}/.system_generated/subagents/{CHILD}.json"
        )),
        &json!({
            "state": "SUBAGENT_STATE_RUNNING",
            "subagentDescriptor": { "role": "Auditor" }
        }),
    );
    write_json(
        &dir.path()
            .join(format!("brain/{CHILD}/.system_generated/messages/001.json")),
        &json!({
            "timestamp": "2026-01-01T00:00:01Z",
            "sender": ROOT,
            "content": "Check crates",
            "sourceMetadata": {
                "tool": {
                    "stepIndex": 2,
                    "toolCall": {
                        "id": "call-1",
                        "name": "invoke_subagent",
                        "argumentsJson": "{\"Role\":\"Auditor\",\"Prompt\":\"Check crates\"}"
                    }
                }
            }
        }),
    );
    append_jsonl(
        &transcript_path(dir.path(), CHILD),
        &[json!({
            "step_index": 1,
            "type": "PLANNER_RESPONSE",
            "status": "COMPLETED",
            "content": "Short summary"
        })],
    );

    // First look links CHILD and buffers the transcript step in `later`.
    let first = work.look();
    assert!(first.iter().any(
        |n| matches!(n, News::Linked { child, native } if child == CHILD && native == "call-1")
    ));
    assert!(!first.iter().any(|n| matches!(n, News::Step { .. })));

    // Write root inbox message from CHILD with a fuller report so second look flushes step and ends helper.
    write_json(
        &dir.path()
            .join(format!("brain/{ROOT}/.system_generated/messages/002.json")),
        &json!({
            "timestamp": "2026-01-01T00:00:05Z",
            "sender": CHILD,
            "content": "Detailed audit report from helper"
        }),
    );
    let second = work.look();
    assert!(second
        .iter()
        .any(|n| matches!(n, News::Step { native, update } if native == "call-1" && update["sessionUpdate"] == "agent_message")));
    assert!(second.iter().any(|n| matches!(
        n,
        News::Ended { native, status: ItemStatus::Completed, answer: Some(a) }
            if native == "call-1" && a == "Detailed audit report from helper"
    )));
}

#[test]
fn work_tracks_swarm_members_and_background_commands_and_reply_idle() {
    let dir = tempfile::tempdir().unwrap();
    let home = Home::at(dir.path());
    let mut work = Work::new(home, ROOT);

    // 1. Swarm member linked from members.json and marked stopped when killed.
    write_json(
        &dir.path()
            .join(format!("brain/{ROOT}/.system_generated/swarm/members.json")),
        &json!({
            "members": {
                "coordinator": { "role": "coordinator", "conversation_id": ROOT },
                "@worker-1": {
                    "role": "worker",
                    "conversation_id": SWARM_CHILD,
                    "desired_state": "KILLED"
                }
            }
        }),
    );
    work.take(Order::Launch(vec![Worker {
        native: "swarm-1".to_owned(),
        call: "swarm-1".to_owned(),
        name: Some("worker-1".to_owned()),
        role: String::new(),
        prompt: "Build".to_owned(),
    }]));
    work.take(Order::Detached("swarm-1".to_owned()));
    let swarm_news = work.look();
    assert!(swarm_news
        .iter()
        .any(|n| matches!(n, News::Linked { child, native } if child == SWARM_CHILD && native == "swarm-1")));
    assert!(swarm_news
        .iter()
        .any(|n| matches!(n, News::Ended { native, status: ItemStatus::Interrupted, .. } if native == "swarm-1")));

    // 2. Background command matching ignores empty lines and emits News::Command when finished.
    work.take(Order::Command {
        native: "cmd-empty".to_owned(),
        line: String::new(),
    });
    work.take(Order::Command {
        native: "cmd-real".to_owned(),
        line: "sleep 10".to_owned(),
    });
    for cmd in &mut work.commands {
        cmd.since = Instant::now() - Duration::from_secs(10);
    }
    append_jsonl(
        &transcript_path(dir.path(), ROOT),
        &[
            json!({
                "step_index": 10,
                "type": "PLANNER_RESPONSE",
                "status": "COMPLETED",
                "model": "gemini-3.8-flash",
                "tool_calls": [{ "name": "run_command", "args": { "CommandLine": "\"sleep 10\"" } }]
            }),
            json!({
                "step_index": 11,
                "type": "RUN_COMMAND",
                "status": "RUNNING",
                "created_at": chrono::Utc::now().to_rfc3339(),
                "content": "Tool is running as a background task with task id: bg-7"
            }),
            json!({
                "step_index": 12,
                "type": "SYSTEM_MESSAGE",
                "status": "COMPLETED",
                "content": "[Message] sender=bg-7 content=Task id \"bg-7\" finished with result:\ndone\nCommand exited with code 0."
            }),
        ],
    );
    let cmd_news = work.look();
    let cmd_done: Vec<&Value> = cmd_news
        .iter()
        .filter_map(|n| match n {
            News::Command(u) => Some(u),
            _ => None,
        })
        .collect();
    assert_eq!(cmd_done.len(), 1);
    assert_eq!(cmd_done[0]["toolCallId"], "cmd-real");
    assert_eq!(cmd_done[0]["rawOutput"]["exitCode"], 0);

    // 3. Reply idle & model detection.
    work.commands.clear();
    work.take(Order::Replied);
    work.replied = Some(Instant::now() - UNANSWERED - Duration::from_secs(1));
    append_jsonl(
        &transcript_path(dir.path(), ROOT),
        &[json!({
            "step_index": 13,
            "type": "PLANNER_RESPONSE",
            "status": "COMPLETED",
            "model": "gemini-3.8-pro",
            "content": "All done."
        })],
    );
    let reply_news = work.look();
    assert!(reply_news
        .iter()
        .any(|n| matches!(n, News::Model(m) if m == "gemini-3.8-pro")));
    assert!(reply_news.iter().any(|n| matches!(n, News::Idle(None))));
}

#[test]
fn offers_matches_both_flat_and_grouped_model_options() {
    let options = json!([
        {
            "id": "model",
            "category": "model",
            "options": [
                { "value": "gemini-3.8-flash" },
                {
                    "group": "Pro",
                    "options": [{ "value": "gemini-3.8-pro" }]
                }
            ]
        }
    ]);
    assert!(offers(&options, "gemini-3.8-flash"));
    assert!(offers(&options, "gemini-3.8-pro"));
    assert!(!offers(&options, "MODEL_PLACEHOLDER_99"));
}

#[tokio::test]
async fn steps_reads_wal_db_immutably_without_creating_sidecars_and_detects_post_mark_error() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("conversations").join(format!("{ROOT}.db"));
    fs::create_dir_all(db_path.parent().unwrap()).unwrap();

    // Create a WAL-mode database, populate step 1, and close it cleanly so no -wal/-shm exist.
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.execute(
            "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, step_payload BLOB)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO steps (idx, step_type, step_payload) VALUES (1, 17, ?1)",
            [b"old error RESOURCE_EXHAUSTED".as_slice()],
        )
        .unwrap();
    }
    let wal_path = dir
        .path()
        .join("conversations")
        .join(format!("{ROOT}.db-wal"));
    let shm_path = dir
        .path()
        .join("conversations")
        .join(format!("{ROOT}.db-shm"));
    let _ = fs::remove_file(&wal_path);
    let _ = fs::remove_file(&shm_path);

    let home = Home::at(dir.path());
    let marked = Steps::mark(home.clone(), ROOT).expect("mark steps");
    // Immutable read must not create -wal or -shm files.
    assert!(!wal_path.exists());
    assert!(!shm_path.exists());

    // Without any new step after mark, failure() returns None (does not pick up old step 1).
    let none = Box::new(marked).failure().await;
    assert!(none.is_none());
    assert!(!wal_path.exists());
    assert!(!shm_path.exists());

    // Now mark, then insert a new error step (step_type = 17) with quota reset timestamp.
    let marked_again = Steps::mark(home, ROOT).expect("mark again");
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO steps (idx, step_type, step_payload) VALUES (2, 17, ?1)",
            [b"reason: QUOTA_EXHAUSTED quotaResetTimeStamp: \"2026-06-01T12:00:00Z\"".as_slice()],
        )
        .unwrap();
    }
    let failure = Box::new(marked_again)
        .failure()
        .await
        .expect("expected quota failure from newest step");
    assert_eq!(failure.class, FailureClass::UsageLimit);
    assert_eq!(failure.code.as_deref(), Some("QUOTA_EXHAUSTED"));
    assert!(failure.reset_at_ms.is_some());
}
