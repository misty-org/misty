#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "recordings run in a throwaway folder the developer names and write into testdata"
)]
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use engine::replay::{Entry, ExitKind, Header, Recorder, Scrubber, Transcript};
use serde_json::{json, Map, Value};

const WAIT: Duration = Duration::from_secs(180);

struct Live {
    child: Child,
    stdin: Option<ChildStdin>,
    frames: Receiver<Value>,
    recorder: Arc<Recorder>,
    scrubber: Scrubber,
    seen: Vec<Value>,
    next_request: u32,
}

fn scratch() -> PathBuf {
    PathBuf::from(std::env::var("MISTY_RECORD_SCRATCH").expect("MISTY_RECORD_SCRATCH"))
}

fn out_dir() -> PathBuf {
    std::env::var_os("MISTY_RECORD_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/claude"))
}

fn model() -> String {
    std::env::var("MISTY_RECORD_MODEL").unwrap_or_else(|_| "haiku".into())
}

fn claude_version() -> String {
    let output = Command::new("claude").arg("--version").output().unwrap();
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("unknown")
        .to_owned()
}

fn fresh_folder(name: &str) -> PathBuf {
    let folder = scratch().join("claude-rec").join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn new_uuid() -> String {
    let output = Command::new("uuidgen").output().unwrap();
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .to_lowercase()
}

fn base_args(mode: &str) -> Vec<String> {
    [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool",
        "stdio",
        "--safe-mode",
        "--strict-mcp-config",
        "--model",
        &model(),
        "--permission-mode",
        mode,
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect()
}

impl Live {
    fn start(scenario: &str, cwd: &Path, args: Vec<String>) -> Self {
        let mut command = Command::new("claude");
        command
            .args(&args)
            .current_dir(cwd)
            .env_clear()
            .env("CLAUDE_CODE_ENABLE_TODO_TOOLS", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for key in ["PATH", "HOME", "USER", "LOGNAME", "LANG", "TMPDIR", "SHELL"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let scrubber = scrubber_for(cwd)
            .field("plugins", json!([]))
            .field("skills", json!([]))
            .field("slash_commands", json!(["compact"]))
            .field("messaging_socket_path", json!("/tmp/cc-socks/0.sock"))
            .field("credential_expires_at", json!("2027-01-01T00:00:00.000Z"));
        let mut metadata = Map::new();
        metadata.insert("model".into(), json!(model()));
        metadata.insert("recordedArgv".into(), json!(args));
        metadata.insert(
            "scrubbedFields".into(),
            json!([
                "plugins",
                "skills",
                "slash_commands",
                "messaging_socket_path",
                "credential_expires_at"
            ]),
        );
        let header = Header {
            provider: "claude".into(),
            protocol: "stream-json".into(),
            version: claude_version(),
            scenario: scenario.into(),
            metadata,
        };
        let path = out_dir().join(format!("{scenario}.ndjson"));
        let recorder = Arc::new(Recorder::create(&path, &header, scrubber.clone()).unwrap());
        let mut child = command.spawn().expect("claude");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (tx, frames) = channel();
        let reader_recorder = recorder.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                reader_recorder.inbound(&line);
                let frame =
                    serde_json::from_str(&line).unwrap_or_else(|_| Value::String(line.clone()));
                if tx.send(frame).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            frames,
            recorder,
            scrubber,
            seen: Vec::new(),
            next_request: 0,
        }
    }

    fn send(&mut self, frame: Value) {
        let line = frame.to_string();
        self.recorder.outbound(&line);
        let stdin = self.stdin.as_mut().expect("stdin open");
        writeln!(stdin, "{line}").unwrap();
        stdin.flush().unwrap();
    }

    fn user(&mut self, text: &str) {
        self.send(json!({
            "type": "user",
            "message": { "role": "user", "content": text },
            "parent_tool_use_id": null
        }));
    }

    fn control(&mut self, request: Value) -> String {
        self.next_request += 1;
        let id = format!("req_{}", self.next_request);
        self.send(json!({ "type": "control_request", "request_id": id, "request": request }));
        id
    }

    fn respond(&mut self, request_id: &str, response: Value) {
        self.send(json!({
            "type": "control_response",
            "response": { "subtype": "success", "request_id": request_id, "response": response }
        }));
    }

    fn next(&mut self, deadline: Instant) -> Option<Value> {
        let left = deadline.saturating_duration_since(Instant::now());
        match self.frames.recv_timeout(left) {
            Ok(frame) => {
                self.seen.push(frame.clone());
                Some(frame)
            }
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => None,
        }
    }

    fn run_until(
        &mut self,
        wait: Duration,
        mut done: impl FnMut(&Value) -> bool,
        mut ask: impl FnMut(&mut Live, &str, &Value),
    ) -> Option<Value> {
        let deadline = Instant::now() + wait;
        while let Some(frame) = self.next(deadline) {
            if frame["type"] == "control_request" && frame["request"]["subtype"] == "can_use_tool" {
                let id = frame["request_id"].as_str().unwrap_or("").to_owned();
                ask(self, &id, &frame["request"]);
            }
            if done(&frame) {
                return Some(frame);
            }
        }
        None
    }

    fn until_result(&mut self, ask: impl FnMut(&mut Live, &str, &Value)) -> Option<Value> {
        self.run_until(WAIT, |frame| frame["type"] == "result", ask)
    }

    fn close(mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.next(deadline).is_some() {}
        let status = self.child.wait().unwrap();
        if status.success() {
            self.recorder.exit(ExitKind::Success, None, true);
        } else {
            self.recorder
                .exit(ExitKind::Error, Some(&format!("{status}")), true);
        }
        mend_split_deltas(self.recorder.path(), &self.scrubber);
    }

    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.next(deadline).is_some() {}
        self.recorder
            .exit(ExitKind::Error, Some("the process was killed"), false);
        mend_split_deltas(self.recorder.path(), &self.scrubber);
    }

    fn session_id(&self) -> Option<String> {
        self.seen
            .iter()
            .find_map(|frame| frame["session_id"].as_str().map(str::to_owned))
    }
}

fn slug(path: &str) -> String {
    path.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

fn scrubber_for(cwd: &Path) -> Scrubber {
    let scratch = scratch();
    let real_cwd = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_owned());
    let real_scratch = std::fs::canonicalize(&scratch).unwrap_or_else(|_| scratch.clone());
    let mut scrubber = Scrubber::new()
        .folder(cwd)
        .replace(slug(&real_cwd.to_string_lossy()), "$FOLDER_SLUG")
        .replace(real_scratch.to_string_lossy().into_owned(), "$SCRATCH")
        .replace(scratch.to_string_lossy().into_owned(), "$SCRATCH")
        .replace(slug(&real_scratch.to_string_lossy()), "$SCRATCH_SLUG");
    if let Some(claude_tmp) = real_scratch.ancestors().find(|dir| {
        dir.file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("claude-"))
    }) {
        let shown = claude_tmp.to_string_lossy().into_owned();
        scrubber = scrubber
            .replace(slug(&shown), "$CLAUDE_TMP_SLUG")
            .replace(shown.clone(), "$CLAUDE_TMP");
        if let Some(short) = shown.strip_prefix("/private") {
            scrubber = scrubber.replace(short.to_owned(), "$CLAUDE_TMP");
        }
    }
    scrubber
        .person()
        .field("plugins", json!([]))
        .field("skills", json!([]))
        .field("slash_commands", json!(["compact"]))
        .field("messaging_socket_path", json!("/tmp/cc-socks/0.sock"))
        .field("credential_expires_at", json!("2027-01-01T00:00:00.000Z"))
}

fn delta_text_key(frame: &Value) -> Option<(String, &'static str)> {
    if frame["type"] != "stream_event" || frame["event"]["type"] != "content_block_delta" {
        return None;
    }
    let delta = &frame["event"]["delta"];
    let field = ["text", "partial_json", "thinking"]
        .into_iter()
        .find(|field| delta[*field].is_string())?;
    Some((
        format!(
            "{}:{}:{}:{}",
            frame["api_message_id"], frame["parent_tool_use_id"], frame["event"]["index"], field
        ),
        field,
    ))
}

fn mend_split_deltas(path: &Path, scrubber: &Scrubber) {
    let mut transcript = Transcript::load(path).unwrap();
    let mut entries: Vec<Entry> = Vec::with_capacity(transcript.entries.len());
    let mut at = 0;
    while at < transcript.entries.len() {
        let key = match &transcript.entries[at] {
            Entry::EmitInbound { frame, .. } => delta_text_key(frame),
            _ => None,
        };
        let Some((key, field)) = key else {
            entries.push(transcript.entries[at].clone());
            at += 1;
            continue;
        };
        let mut end = at;
        let mut joined = String::new();
        while end < transcript.entries.len() {
            let Entry::EmitInbound { frame, .. } = &transcript.entries[end] else {
                break;
            };
            if delta_text_key(frame).map(|(k, _)| k) != Some(key.clone()) {
                break;
            }
            joined.push_str(frame["event"]["delta"][field].as_str().unwrap_or(""));
            end += 1;
        }
        let scrubbed = scrubber.text(&joined);
        if scrubbed == joined {
            entries.extend(transcript.entries[at..end].iter().cloned());
        } else {
            let mut first = transcript.entries[at].clone();
            if let Entry::EmitInbound { frame, .. } = &mut first {
                frame["event"]["delta"][field] = Value::String(scrubbed);
            }
            entries.push(first);
        }
        at = end;
    }
    transcript.entries = entries;
    std::fs::write(path, transcript.to_ndjson()).unwrap();
}

fn allow(live: &mut Live, id: &str, request: &Value) {
    live.respond(
        id,
        json!({ "behavior": "allow", "updatedInput": request["input"] }),
    );
}

fn allow_for_session(live: &mut Live, id: &str, request: &Value) {
    let mut rules: Vec<Value> = request["permission_suggestions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for rule in &mut rules {
        rule["destination"] = json!("session");
    }
    if rules.is_empty() {
        rules.push(json!({
            "type": "addRules",
            "rules": [{ "toolName": request["tool_name"] }],
            "behavior": "allow",
            "destination": "session"
        }));
    }
    live.respond(
        id,
        json!({ "behavior": "allow", "updatedInput": request["input"], "updatedPermissions": rules }),
    );
}

fn asks(live: &Live) -> usize {
    live.seen
        .iter()
        .filter(|frame| {
            frame["type"] == "control_request" && frame["request"]["subtype"] == "can_use_tool"
        })
        .count()
}

fn tool_started(frame: &Value) -> bool {
    frame["type"] == "assistant"
        && frame["message"]["content"]
            .as_array()
            .is_some_and(|blocks| blocks.iter().any(|block| block["type"] == "tool_use"))
}

fn single(scenario: &str, mode: &str, prompt: &str) {
    let folder = fresh_folder(scenario);
    let mut args = base_args(mode);
    args.push("--no-session-persistence".into());
    let mut live = Live::start(scenario, &folder, args);
    live.user(prompt);
    assert!(live.until_result(allow).is_some(), "{scenario}: no result");
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_plain_answer() {
    single(
        "plain_answer",
        "default",
        "Reply with exactly the word: ready",
    );
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_command_allow_once() {
    single(
        "command_allow_once",
        "acceptEdits",
        "Run the shell command `python3 -c 'print(6*7)'` with the Bash tool and tell me its output.",
    );
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_edit_passes_in_accept_edits() {
    let folder = fresh_folder("edit_passes_accept_edits");
    let mut args = base_args("acceptEdits");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("edit_passes_accept_edits", &folder, args);
    live.user("Create a file named notes.txt in the current folder containing the single line: hello. Use the Write tool.");
    assert!(live.until_result(allow).is_some());
    let asked = asks(&live);
    live.close();
    assert!(folder.join("notes.txt").exists());
    println!("edit_passes_accept_edits: {asked} asks");
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_allow_thread_then_auto_answered() {
    let folder = fresh_folder("allow_thread_then_auto");
    let mut args = base_args("acceptEdits");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("allow_thread_then_auto", &folder, args);
    live.user("Run the shell command `python3 -c 'print(1+1)'` with the Bash tool and tell me its output.");
    assert!(live.until_result(allow_for_session).is_some());
    let first = asks(&live);
    live.user("Run exactly the same shell command `python3 -c 'print(1+1)'` again with the Bash tool and tell me its output.");
    assert!(live.until_result(allow).is_some());
    let second = asks(&live) - first;
    live.close();
    println!("allow_thread_then_auto: {first} asks, then {second}");
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_deny_with_note() {
    let folder = fresh_folder("deny_with_note");
    let mut args = base_args("acceptEdits");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("deny_with_note", &folder, args);
    live.user("Run the shell command `python3 -c 'print(2)'` with the Bash tool and tell me what it prints.");
    let result = live.until_result(|live, id, _| {
        live.respond(
            id,
            json!({
                "behavior": "deny",
                "message": "The person declined this tool call and said:\nDon't run commands, just say you won't."
            }),
        );
    });
    assert!(result.is_some());
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_cancel() {
    let folder = fresh_folder("cancel");
    let mut args = base_args("acceptEdits");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("cancel", &folder, args);
    live.user(
        "Run the shell command `python3 -c 'print(3)'` with the Bash tool and tell me its output.",
    );
    let result = live.until_result(|live, id, _| {
        live.respond(
            id,
            json!({ "behavior": "deny", "message": "The person declined this.", "interrupt": true }),
        );
    });
    assert!(result.is_some());
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_question_answered() {
    let folder = fresh_folder("question_answered");
    let mut args = base_args("acceptEdits");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("question_answered", &folder, args);
    live.user("Use the AskUserQuestion tool to ask me one question: whether I prefer tea or coffee, with those two options. Then reply with only my answer.");
    let result = live.until_result(|live, id, request| {
        if request["tool_name"] == "AskUserQuestion" {
            let mut input = request["input"].clone();
            let question = input["questions"][0]["question"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            let mut answers = Map::new();
            answers.insert(question, json!("Tea"));
            input["answers"] = Value::Object(answers);
            live.respond(id, json!({ "behavior": "allow", "updatedInput": input }));
        } else {
            allow(live, id, request);
        }
    });
    assert!(result.is_some());
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_plan_approved() {
    let folder = fresh_folder("plan_approved");
    let mut args = base_args("plan");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("plan_approved", &folder, args);
    live.user("Plan how to create a file hello.txt containing the word hi. Keep the plan to two short lines, then present it for approval with ExitPlanMode. After approval, create the file.");
    assert!(live.until_result(allow).is_some());
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_steer_mid_turn() {
    let folder = fresh_folder("steer_mid_turn");
    let mut args = base_args("acceptEdits");
    args.extend([
        "--no-session-persistence".into(),
        "--replay-user-messages".into(),
        "--allowedTools".into(),
        "Bash(sleep:*)".into(),
    ]);
    let mut live = Live::start("steer_mid_turn", &folder, args);
    live.user("Run the shell command `sleep 6` with the Bash tool, then say done.");
    let started = live.run_until(WAIT, tool_started, allow);
    assert!(started.is_some());
    live.send(json!({
        "type": "user",
        "message": { "role": "user", "content": "Also, end your reply with the word banana." },
        "parent_tool_use_id": null,
        "priority": "next",
        "uuid": "6f1d1c3e-0c8e-4a51-9a51-2f3b8e0a7c11"
    }));
    assert!(live.until_result(allow).is_some());
    let _ = live.run_until(
        Duration::from_secs(45),
        |frame| frame["type"] == "result",
        allow,
    );
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_interrupt_during_tool() {
    let folder = fresh_folder("interrupt_during_tool");
    let mut args = base_args("acceptEdits");
    args.extend([
        "--no-session-persistence".into(),
        "--allowedTools".into(),
        "Bash(sleep:*)".into(),
    ]);
    let mut live = Live::start("interrupt_during_tool", &folder, args);
    live.user("Run the shell command `sleep 30` with the Bash tool, then say done.");
    assert!(live.run_until(WAIT, tool_started, allow).is_some());
    thread::sleep(Duration::from_secs(2));
    live.control(json!({ "subtype": "interrupt" }));
    assert!(live.until_result(allow).is_some());
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_interrupt_before_started() {
    let folder = fresh_folder("interrupt_before_started");
    let mut args = base_args("acceptEdits");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("interrupt_before_started", &folder, args);
    live.user("Write a haiku about rain.");
    live.control(json!({ "subtype": "interrupt" }));
    let _ = live.run_until(
        Duration::from_secs(60),
        |frame| frame["type"] == "result",
        allow,
    );
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_control_shapes() {
    let folder = fresh_folder("control_shapes");
    let mut args = base_args("default");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("control_shapes", &folder, args);
    live.user("Reply with exactly the word: ready");
    assert!(live.until_result(allow).is_some());
    for request in [
        json!({ "subtype": "get_context_usage" }),
        json!({ "subtype": "set_permission_mode", "mode": "plan" }),
        json!({ "subtype": "get_session_cost" }),
    ] {
        let id = live.control(request);
        let _ = live.run_until(
            Duration::from_secs(20),
            |frame| {
                frame["type"] == "control_response"
                    && frame["response"]["request_id"] == id.as_str()
            },
            allow,
        );
    }
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_rollback_fork_and_resume() {
    let folder = fresh_folder("rollback");
    let session = new_uuid();
    let mut args = base_args("default");
    args.extend(["--session-id".into(), session.clone()]);
    let mut live = Live::start("rollback_setup", &folder, args);
    live.user("Remember the word apple. Reply only: ok");
    assert!(live.until_result(allow).is_some());
    let keep = live
        .seen
        .iter()
        .rev()
        .find(|frame| frame["type"] == "assistant")
        .and_then(|frame| frame["uuid"].as_str().map(str::to_owned))
        .expect("assistant uuid");
    live.user("Also remember the word pear. Reply only: ok");
    assert!(live.until_result(allow).is_some());
    live.close();

    let mut args = base_args("default");
    args.extend([
        "--resume".into(),
        session.clone(),
        "--resume-session-at".into(),
        keep,
    ]);
    let mut live = Live::start("rollback_resume_at", &folder, args);
    live.user("Which words did I ask you to remember? Reply with the words only.");
    assert!(live.until_result(allow).is_some());
    live.close();

    let mut args = base_args("default");
    args.extend(["--resume".into(), session.clone(), "--fork-session".into()]);
    let mut live = Live::start("fork", &folder, args);
    live.user("Reply with exactly the word: forked");
    assert!(live.until_result(allow).is_some());
    let forked = live.session_id();
    live.close();
    assert_ne!(forked.as_deref(), Some(session.as_str()));

    let mut args = base_args("acceptEdits");
    args.extend([
        "--resume".into(),
        session.clone(),
        "--allowedTools".into(),
        "Bash(sleep:*)".into(),
    ]);
    let mut live = Live::start("process_exit_mid_turn", &folder, args);
    live.user("Run the shell command `sleep 30` with the Bash tool, then say done.");
    assert!(live.run_until(WAIT, tool_started, allow).is_some());
    live.kill();

    let mut args = base_args("default");
    args.extend(["--resume".into(), session]);
    let mut live = Live::start("resume_after_death", &folder, args);
    live.user("Reply with exactly the word: back");
    assert!(live.until_result(allow).is_some());
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_symlinked_folder() {
    let folder = fresh_folder("symlinked_folder");
    std::fs::write(folder.join("notes.txt"), "plum\n").unwrap();
    let shown = PathBuf::from(
        folder
            .to_string_lossy()
            .strip_prefix("/private")
            .map(str::to_owned)
            .unwrap_or_else(|| folder.to_string_lossy().into_owned()),
    );
    let mut args = base_args("acceptEdits");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("symlinked_folder", &shown, args);
    live.user("Read the file notes.txt with the Read tool and reply with its content only.");
    assert!(live.until_result(allow).is_some());
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_mcp_unreachable() {
    let folder = fresh_folder("mcp_unreachable");
    let mut args: Vec<String> = base_args("default")
        .into_iter()
        .filter(|arg| arg != "--safe-mode")
        .collect();
    args.extend([
        "--setting-sources".into(),
        "project".into(),
        "--no-session-persistence".into(),
        "--mcp-config".into(),
        json!({ "mcpServers": { "misty": { "type": "http", "url": "http://127.0.0.1:9/mcp" } } })
            .to_string(),
    ]);
    let mut live = Live::start("mcp_unreachable", &folder, args);
    live.user("Reply with exactly the word: ready");
    assert!(live.until_result(allow).is_some());
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_compaction() {
    let folder = fresh_folder("compaction");
    let mut args = base_args("default");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("compaction", &folder, args);
    live.user("Reply with exactly the word: hello");
    assert!(live.until_result(allow).is_some());
    live.user("/compact");
    assert!(live.until_result(allow).is_some());
    live.close();
}

#[test]
#[ignore = "runs the installed claude CLI with the person's own sign-in"]
fn record_subagent() {
    let folder = fresh_folder("subagent");
    let mut args = base_args("acceptEdits");
    args.push("--no-session-persistence".into());
    let mut live = Live::start("subagent", &folder, args);
    live.user("Use the Task tool to start one general-purpose subagent whose only job is to reply with the number 4. Then tell me what it said.");
    assert!(live.until_result(allow).is_some());
    live.close();
}

fn folder_of(scenario: &str) -> &str {
    match scenario {
        "rollback_setup"
        | "rollback_resume_at"
        | "fork"
        | "process_exit_mid_turn"
        | "resume_after_death" => "rollback",
        other => other,
    }
}

#[test]
#[ignore = "scrubs the recorded fixtures again after the scrubber changes"]
fn rescrub_recorded_fixtures() {
    for file in std::fs::read_dir(out_dir()).unwrap().flatten() {
        let path = file.path();
        if path.extension().and_then(|e| e.to_str()) != Some("ndjson") {
            continue;
        }
        let mut transcript = Transcript::load(&path).unwrap();
        let folder = scratch()
            .join("claude-rec")
            .join(folder_of(&transcript.header.scenario));
        let scrubber = scrubber_for(&folder);
        for entry in &mut transcript.entries {
            match entry {
                Entry::ExpectOutbound { frame, .. } | Entry::EmitInbound { frame, .. } => {
                    *frame = scrubber.value(frame);
                }
                Entry::RuntimeExit { .. } => {}
            }
        }
        std::fs::write(&path, transcript.to_ndjson()).unwrap();
        mend_split_deltas(&path, &scrubber);
    }
}
