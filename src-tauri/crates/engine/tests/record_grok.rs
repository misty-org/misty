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

use engine::acp::{client_policy, rpc};
use engine::replay::{ExitKind, Header, Recorder, Scrubber};
use serde_json::{json, Map, Value};

const WAIT: Duration = Duration::from_secs(180);

fn scratch() -> PathBuf {
    PathBuf::from(std::env::var("MISTY_RECORD_SCRATCH").expect("MISTY_RECORD_SCRATCH"))
}

fn out_dir() -> PathBuf {
    std::env::var_os("MISTY_RECORD_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/grok"))
}

fn grok_version() -> String {
    let output = Command::new("grok").arg("--version").output().unwrap();
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .nth(1)
        .unwrap_or("unknown")
        .to_owned()
}

fn fresh_folder(name: &str) -> PathBuf {
    let folder = scratch().join("grok-rec").join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn scrubber_for(cwd: &Path) -> Scrubber {
    let scratch = scratch();
    let real_scratch = std::fs::canonicalize(&scratch).unwrap_or_else(|_| scratch.clone());
    Scrubber::new()
        .folder(cwd)
        .replace(real_scratch.to_string_lossy().into_owned(), "$SCRATCH")
        .replace(scratch.to_string_lossy().into_owned(), "$SCRATCH")
        .person()
        .field("availableCommands", json!([]))
        .field("hostname", json!("host.local"))
        .field("agentId", json!("00000000-0000-4000-8000-000000000001"))
        .field(
            "agentInstanceId",
            json!("00000000-0000-4000-8000-000000000002"),
        )
}

struct Live {
    child: Child,
    stdin: Option<ChildStdin>,
    frames: Receiver<Value>,
    recorder: Arc<Recorder>,
    next_id: u64,
    session: Option<String>,
}

impl Live {
    fn start(scenario: &str, cwd: &Path, always_approve: bool) -> Self {
        let mut args = vec!["agent".to_owned(), "--no-leader".to_owned()];
        if always_approve {
            args.push("--always-approve".into());
        }
        args.push("stdio".into());
        let mut command = Command::new("grok");
        command
            .args(&args)
            .current_dir(cwd)
            .env_clear()
            .env("GROK_DISABLE_AUTOUPDATER", "1")
            .env("GROK_MEMORY", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if always_approve {
            command.env("GROK_SANDBOX", "workspace");
        }
        for key in ["PATH", "HOME", "USER", "LOGNAME", "LANG", "TMPDIR", "SHELL"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let mut metadata = Map::new();
        metadata.insert("recordedArgv".into(), json!(args));
        metadata.insert(
            "scrubbedFields".into(),
            json!([
                "availableCommands",
                "hostname",
                "agentId",
                "agentInstanceId"
            ]),
        );
        let header = Header {
            provider: "grok".into(),
            protocol: "acp".into(),
            version: grok_version(),
            scenario: scenario.into(),
            metadata,
        };
        let path = out_dir().join(format!("{scenario}.ndjson"));
        let recorder = Arc::new(Recorder::create(&path, &header, scrubber_for(cwd)).unwrap());
        let mut child = command.spawn().expect("grok");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (tx, frames) = channel();
        let reader = recorder.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                reader.inbound(&line);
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
            next_id: 0,
            session: None,
        }
    }

    fn send(&mut self, frame: Value) {
        let line = frame.to_string();
        self.recorder.outbound(&line);
        let stdin = self.stdin.as_mut().expect("stdin open");
        writeln!(stdin, "{line}").unwrap();
        stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    fn respond(&mut self, id: &Value, result: Value) {
        self.send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    fn until_response(
        &mut self,
        id: u64,
        mut agent: impl FnMut(&mut Live, &Value),
    ) -> Option<Value> {
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let frame = match self.frames.recv_timeout(left) {
                Ok(frame) => frame,
                Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => {
                    return None
                }
            };
            if frame.get("method").is_some() && frame.get("id").is_some() {
                agent(self, &frame);
                continue;
            }
            if frame.get("method").is_some() {
                agent(self, &frame);
                continue;
            }
            if frame["id"].as_u64() == Some(id) {
                return Some(frame);
            }
        }
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.request(method, params);
        self.until_response(id, |_, _| {}).expect(method)
    }

    fn open(&mut self, cwd: &Path) {
        self.call(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": { "fs": { "readTextFile": true, "writeTextFile": true } }
            }),
        );
        let result = self.call(
            "session/new",
            json!({ "cwd": cwd.to_string_lossy(), "mcpServers": [] }),
        );
        self.session = result["result"]["sessionId"].as_str().map(str::to_owned);
    }

    fn prompt(&mut self, text: &str, agent: impl FnMut(&mut Live, &Value)) -> Option<Value> {
        let session = self.session.clone().unwrap();
        let id = self.request(
            "session/prompt",
            json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] }),
        );
        self.until_response(id, agent)
    }

    fn close(mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(20);
        while self
            .frames
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .is_ok()
        {}
        match self.child.try_wait() {
            Ok(Some(status)) if status.success() => {
                self.recorder.exit(ExitKind::Success, None, true);
            }
            Ok(Some(status)) => {
                self.recorder
                    .exit(ExitKind::Error, Some(&format!("{status}")), true);
            }
            _ => {
                let _ = self.child.kill();
                let _ = self.child.wait();
                self.recorder
                    .exit(ExitKind::Error, Some("the process was killed"), true);
            }
        }
    }
}

fn pick(request: &Value, kind: &str) -> Value {
    let id = request["params"]["options"]
        .as_array()
        .and_then(|options| options.iter().find(|option| option["kind"] == kind))
        .and_then(|option| option["optionId"].as_str())
        .unwrap_or("")
        .to_owned();
    json!({ "outcome": { "outcome": "selected", "optionId": id } })
}

fn serve_fs(live: &mut Live, cwd: &Path, request: &Value) -> bool {
    let id = request["id"].clone();
    let roots = vec![cwd.to_path_buf()];
    let served = match request["method"].as_str() {
        Some("fs/read_text_file") => client_policy::fs_read(&roots, &request["params"]),
        Some("fs/write_text_file") => client_policy::fs_write(&roots, &request["params"]),
        _ => return false,
    };
    match served {
        Ok(result) => live.respond(&id, result),
        Err(message) => live.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": rpc::INVALID_PARAMS, "message": message },
        })),
    }
    true
}

fn answering(
    cwd: PathBuf,
    mut permission: impl FnMut(&mut Live, &Value),
) -> impl FnMut(&mut Live, &Value) {
    move |live, frame| {
        if frame.get("id").is_none() {
            return;
        }
        if serve_fs(live, &cwd, frame) {
            return;
        }
        if frame["method"] == "session/request_permission" {
            permission(live, frame);
        }
    }
}

#[test]
#[ignore = "runs the installed grok CLI under the person's own sign-in"]
fn record_plain_answer() {
    let cwd = fresh_folder("plain_answer");
    let mut live = Live::start("plain_answer", &cwd, false);
    live.open(&cwd);
    live.prompt(
        "Reply with the single word apple and nothing else.",
        answering(cwd.clone(), |_, _| {}),
    )
    .expect("prompt");
    live.close();
}

#[test]
#[ignore = "runs the installed grok CLI under the person's own sign-in"]
fn record_command_allow_once() {
    let cwd = fresh_folder("command_allow_once");
    let mut live = Live::start("command_allow_once", &cwd, false);
    live.open(&cwd);
    live.prompt(
        "Run the shell command `python3 -c 'print(6*7)'` and reply with its output only.",
        answering(cwd.clone(), |live, request| {
            let answer = pick(request, "allow_once");
            live.respond(&request["id"], answer);
        }),
    )
    .expect("prompt");
    live.close();
}

#[test]
#[ignore = "runs the installed grok CLI under the person's own sign-in"]
fn record_edit_rejected() {
    let cwd = fresh_folder("edit_rejected");
    let mut live = Live::start("edit_rejected", &cwd, false);
    live.open(&cwd);
    live.prompt(
        "Create a file named notes.txt containing the word pear. If you are not allowed to, reply with the word refused and stop.",
        answering(cwd.clone(), |live, request| {
            let answer = pick(request, "reject_once");
            live.respond(&request["id"], answer);
        }),
    )
    .expect("prompt");
    live.close();
}

#[test]
#[ignore = "runs the installed grok CLI under the person's own sign-in"]
fn record_edit_always_approve() {
    let cwd = fresh_folder("edit_always_approve");
    let mut live = Live::start("edit_always_approve", &cwd, true);
    live.open(&cwd);
    live.prompt(
        "Create a file named notes.txt containing the word pear, then reply with the word done.",
        answering(cwd.clone(), |live, request| {
            let answer = pick(request, "allow_once");
            live.respond(&request["id"], answer);
        }),
    )
    .expect("prompt");
    live.close();
}

#[test]
#[ignore = "runs the installed grok CLI under the person's own sign-in"]
fn record_cancel_during_tool() {
    let cwd = fresh_folder("cancel_during_tool");
    let mut live = Live::start("cancel_during_tool", &cwd, false);
    live.open(&cwd);
    let session = live.session.clone().unwrap();
    let mut cancelled = false;
    live.prompt(
        "Run the shell command `sleep 30` and then reply with the word awake.",
        move |live, frame| {
            if frame["method"] == "session/request_permission" {
                let answer = pick(frame, "allow_once");
                live.respond(&frame["id"], answer);
                return;
            }
            let update = &frame["params"]["update"];
            let running =
                update["sessionUpdate"] == "tool_call_update" && update["status"] == "in_progress";
            if !cancelled && running {
                cancelled = true;
                live.notify("session/cancel", json!({ "sessionId": session }));
            }
        },
    )
    .expect("prompt");
    live.close();
}

#[test]
#[ignore = "runs the installed grok CLI under the person's own sign-in"]
fn record_resume_load() {
    let cwd = fresh_folder("resume_load");
    let mut first = Live::start("resume_setup", &cwd, false);
    first.open(&cwd);
    first
        .prompt(
            "Remember the word plum. Reply with the word ok.",
            answering(cwd.clone(), |_, _| {}),
        )
        .expect("prompt");
    let session = first.session.clone().unwrap();
    first.close();
    let mut second = Live::start("resume_load", &cwd, false);
    second.call(
        "initialize",
        json!({
            "protocolVersion": 1,
            "clientCapabilities": { "fs": { "readTextFile": true, "writeTextFile": true } }
        }),
    );
    second.call(
        "session/load",
        json!({ "sessionId": session, "cwd": cwd.to_string_lossy(), "mcpServers": [] }),
    );
    second.session = Some(session);
    second
        .prompt(
            "Which word did I ask you to remember? Reply with that word only.",
            answering(cwd.clone(), |_, _| {}),
        )
        .expect("prompt");
    second.close();
}
