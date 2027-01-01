use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use super::super::tests::{harness, next_frame, signed_frame, use_test_agent};
use super::*;

/// Stands in for an agent's program. It answers each message, and asks first when the message says so.
const AGENT: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> "$PWD/../started.log"
said=
while read -r line; do
  case "$line" in *'"type":"user"'*) ;; *) continue ;; esac
  printf '%s\n' "$line" >> "$PWD/../messages.log"
  if [ -z "$said" ]; then
    said=yes
    echo '{"type":"system","subtype":"init","session_id":"sess-far","model":"haiku","tools":[],"mcp_servers":[]}'
  fi
  case "$line" in
    *'ask me'*)
      echo '{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"touch made","description":"Make a file"},"tool_use_id":"toolu_1","display_name":"Bash"}}'
      read -r answer
      ;;
    *'ask a question'*)
      echo '{"type":"control_request","request_id":"q1","request":{"subtype":"can_use_tool","tool_name":"AskUserQuestion","input":{"questions":[{"question":"Which?","header":"Color","options":[{"label":"Blue","description":""},{"label":"Red","description":""}],"multiSelect":false}]},"tool_use_id":"toolu_q"}}'
      read -r answer
      printf '%s\n' "$answer" >> "$PWD/../answers.log"
      ;;
    *'propose a plan'*)
      asks=$((asks + 1))
      echo '{"type":"control_request","request_id":"p'$asks'","request":{"subtype":"can_use_tool","tool_name":"ExitPlanMode","input":{"plan":"Do it in steps"},"tool_use_id":"toolu_p'$asks'"}}'
      read -r answer
      printf '%s\n' "$answer" >> "$PWD/../answers.log"
      ;;
  esac
  echo made > "$PWD/made.txt"
  echo '{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"text","text":"All done."}]},"session_id":"sess-far"}'
  echo '{"type":"result","subtype":"success","is_error":false,"result":"All done.","session_id":"sess-far","usage":{"input_tokens":1,"output_tokens":1}}'
done
"#;

struct Far {
    dir: tempfile::TempDir,
    site: PathBuf,
    runtime: tokio::runtime::Runtime,
    remote: Arc<RemoteControl>,
    frames: tokio::sync::mpsc::UnboundedReceiver<String>,
    key: misty_core::auth::ProofKey,
    asked: u32,
}

impl Far {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let site = std::fs::canonicalize(dir.path()).unwrap().join("site");
        std::fs::create_dir(&site).unwrap();
        let agent = dir.path().join("agent");
        std::fs::write(&agent, AGENT).unwrap();
        std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, _, frames) = harness(dir.path(), &runtime);
        use_test_agent(&remote, dir.path(), &site, agent);
        settings
            .apply(misty_core::protocol::HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        remote
            .project_bridge
            .folders
            .link(vec![site.clone()], None)
            .unwrap();
        let key = misty_core::auth::ProofKey::generate().unwrap();
        remote
            .trust(
                "dev-laptop".into(),
                key.thumbprint().into(),
                key.thumbprint().into(),
            )
            .unwrap();
        Self {
            dir,
            site,
            runtime,
            remote,
            frames,
            key,
            asked: 0,
        }
    }

    fn ask(&mut self, op: &str, args: Value) -> Value {
        self.asked += 1;
        let id = format!("req_{:020}", self.asked);
        let mut frame = signed_frame(&self.key, &id, "dev-laptop", "dev-computer", op, args);
        frame["two_factor_verified"] = json!(true);
        self.remote.handle_frame(&frame);
        loop {
            let frame = next_frame(&self.runtime, &mut self.frames);
            if frame["type"] == "host.answer" && frame["request_id"] == id.as_str() {
                return frame;
            }
        }
    }

    fn turn(&self, run: &str, prompt: &str) -> Value {
        json!({
            "project": true, "session": "chat-1", "run_id": run, "request_id": run, "provider": "claude",
            "location": self.site, "approval_policy": "accept-edits", "prompt": prompt,
        })
    }

    /// Follows a run until `done` finds what it waits for.
    fn follow(&mut self, run: &str, since: u64, done: impl Fn(&Value) -> bool) -> Vec<Value> {
        let args = json!({ "root": self.site, "run_id": run, "since": since });
        let answer = self.ask("project.subscribe", args);
        assert_eq!(answer["result"]["state"], "found", "{answer}");
        let stream = answer["stream_id"].as_str().unwrap().to_owned();
        let mut heard = Vec::new();
        loop {
            let frame = next_frame(&self.runtime, &mut self.frames);
            if frame["type"] == "host.stream" && frame["stream_id"] == stream.as_str() {
                heard.push(frame["data"].clone());
                if done(&frame["data"]) {
                    self.remote.close_stream(&stream);
                    return heard;
                }
            }
        }
    }

    /// Closes the program that works for the chat.
    fn close(&self) {
        for open in self.remote.engines.list() {
            self.runtime
                .block_on(self.remote.engines.close(&open.session))
                .unwrap();
        }
    }

    fn log(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }
}

fn ended(event: &Value) -> bool {
    event["output"]["type"] == "terminal" || event["event"] == "run.over"
}

fn waiting(event: &Value) -> bool {
    let item = &event["output"]["data"];
    item["type"] == "approval_request" && item["status"] != "completed"
}

fn has_text(heard: &[Value], text: &str) -> bool {
    heard
        .iter()
        .any(|event| event["output"]["data"]["text"] == text)
}

#[test]
fn a_conversation_goes_on_after_a_lost_connection_and_after_its_agent_closed() {
    let mut far = Far::new();
    let first = far.turn("run-1", "ask me");
    assert_eq!(
        far.ask("remote.turn.start", first.clone())["result"]["outcome"],
        "started"
    );
    // The answer was lost, so the same message is sent again. The agent hears it once.
    assert_eq!(
        far.ask("remote.turn.start", first)["result"]["run_id"],
        "run-1"
    );
    let heard = far.follow("run-1", 0, waiting);
    let card = heard.last().unwrap();
    let ask = card["output"]["data"]["requestId"]
        .as_str()
        .unwrap()
        .to_owned();
    let since = card["seq"].as_u64().unwrap();
    let answer = json!({ "session": "chat-1", "request_id": ask, "answer": "allow_once" });
    assert_eq!(far.ask("remote.turn.answer", answer)["ok"], true);
    let heard = far.follow("run-1", since, ended);
    assert!(has_text(&heard, "All done."), "{heard:?}");
    assert!(heard
        .iter()
        .all(|event| event["seq"].as_u64().unwrap() > since));
    assert_eq!(far.log("messages.log").lines().count(), 1);

    // Another mode needs a new process, which goes on with the agent's own conversation.
    let mut second = far.turn("run-2", "more");
    second["approval_policy"] = json!("supervised");
    assert_eq!(far.ask("remote.turn.start", second)["ok"], true);
    assert!(has_text(&far.follow("run-2", 0, ended), "All done."));
    let started = far.log("started.log");
    let started: Vec<_> = started.lines().collect();
    assert_eq!(started.len(), 2, "{started:?}");
    assert!(
        !started[0].contains("sess-far") && started[1].contains("sess-far"),
        "{started:?}"
    );
    // The first run can still be shown whole, and holds nothing of the second.
    let again = far.follow("run-1", 0, ended);
    assert!(again
        .iter()
        .all(|event| event["output"]["data"]["turnId"] != "run-2"));
    far.close();
}

#[test]
fn a_run_starts_only_in_an_open_folder_and_never_elsewhere() {
    let mut far = Far::new();
    let closed = far.dir.path().join("closed");
    std::fs::create_dir(&closed).unwrap();
    let mut turn = far.turn("run-1", "hello");
    turn["location"] = json!(closed);
    assert_eq!(
        far.ask("remote.turn.start", turn.clone())["error"]["code"],
        "folder_not_open"
    );
    turn["location"] = Value::Null;
    assert_eq!(
        far.ask("remote.turn.start", turn)["error"]["code"],
        "invalid"
    );
    assert_eq!(far.log("started.log"), "");
    let unknown = json!({ "root": far.site, "run_id": "run-1", "since": 0 });
    assert_eq!(
        far.ask("project.subscribe", unknown)["result"]["state"],
        "unknown"
    );
}

#[test]
fn a_run_that_ended_with_its_host_says_so() {
    let mut far = Far::new();
    let turn = far.turn("run-1", "ask me");
    assert_eq!(far.ask("remote.turn.start", turn)["ok"], true);
    far.follow("run-1", 0, waiting);
    let args = json!({ "root": far.site, "run_id": "run-1", "since": 0 });
    assert_eq!(
        far.ask("project.subscribe", args)["result"]["state"],
        "found"
    );
    far.close();
    let heard = far.follow("run-1", 0, ended);
    assert!(ended(heard.last().unwrap()));
}

#[test]
fn a_message_waits_for_the_one_before_it_and_is_followed_from_there() {
    let mut far = Far::new();
    let first = far.turn("run-1", "ask me");
    assert_eq!(
        far.ask("remote.turn.start", first)["result"]["outcome"],
        "started"
    );
    let heard = far.follow("run-1", 0, waiting);
    for run in ["run-2", "run-3"] {
        let turn = far.turn(run, run);
        assert_eq!(
            far.ask("remote.turn.start", turn)["result"]["outcome"],
            "waiting"
        );
    }
    assert_eq!(far.log("messages.log").lines().count(), 1);

    // One that is stopped before its turn never reaches the agent, and whoever follows it hears that it is over.
    let stopped = far.ask("turn.stop", json!({ "run_id": "run-2" }));
    assert_eq!(stopped["result"]["confirmed"], true, "{stopped}");
    let over = far.follow("run-2", 0, ended);
    assert_eq!(
        over.last().unwrap()["output"]["data"]["outcome"],
        "cancelled"
    );

    let card = &heard.last().unwrap()["output"]["data"]["requestId"];
    let answer = json!({ "session": "chat-1", "request_id": card, "answer": "allow_once" });
    assert_eq!(far.ask("remote.turn.answer", answer)["ok"], true);
    assert!(has_text(&far.follow("run-3", 0, ended), "All done."));
    let said = far.log("messages.log");
    assert!(said.contains("run-3") && !said.contains("run-2"), "{said}");
    far.close();
}

#[test]
fn files_of_a_message_stay_in_the_hosts_own_folder_and_go_with_their_run() {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let mut far = Far::new();
    let bytes = b"%PDF- a report".repeat(3);
    let text = STANDARD.encode(&bytes);
    let (one, two) = text.split_at(8);
    for (transfer, chunk) in [("f1", one), ("f2", two), ("p1", "AAAA")] {
        let part = json!({ "transfer_id": transfer, "index": 0, "total": 1, "chunk": chunk });
        assert_eq!(far.ask("project.part", part)["ok"], true);
    }
    let mut turn = far.turn("run-1", "Read this");
    turn["files"] = json!([
        { "name": "../../site/re:port.pdf", "mime": "application/pdf", "transfers": ["f1", "f2"] },
        { "name": "photo.png", "mime": "image/png", "transfers": ["p1"] },
    ]);
    let answer = far.ask("remote.turn.start", turn.clone());
    assert_eq!(answer["result"]["outcome"], "started", "{answer}");
    assert!(has_text(&far.follow("run-1", 0, ended), "All done."));
    let kept = far.remote.queue.files_of("chat-1");
    let report = kept.join("run-1/1-report.pdf");
    assert_eq!(std::fs::read(&report).unwrap(), bytes);
    assert_eq!(
        std::fs::read(kept.join("run-1/2-photo.png")).unwrap(),
        [0, 0, 0]
    );
    assert!(!kept.starts_with(&far.site));
    let made: Vec<_> = std::fs::read_dir(&far.site).unwrap().flatten().collect();
    assert_eq!(made.len(), 1, "only what the agent made: {made:?}");
    let said = far.log("messages.log");
    assert!(said.contains(report.to_str().unwrap()), "{said}");
    assert!(
        said.contains("\"image\"") && !said.contains("photo.png"),
        "{said}"
    );
    assert!(far.log("started.log").contains(kept.to_str().unwrap()));

    // Sent again without an answer, it is the same message and nothing has to come with it.
    assert_eq!(
        far.ask("remote.turn.start", turn)["result"]["run_id"],
        "run-1"
    );
    assert_eq!(far.log("messages.log").lines().count(), 1);

    // What a refused message brought isn't kept.
    let mut missing = far.turn("run-2", "And this");
    missing["files"] = json!([{ "name": "a", "mime": "text/plain", "transfers": ["gone"] }]);
    let answer = far.ask("remote.turn.start", missing);
    assert_eq!(answer["error"]["code"], "parts_missing");
    let mut many = far.turn("run-3", "And these");
    many["files"] = json!(vec![
        json!({ "name": "a", "mime": "text/plain", "transfers": [] });
        MOST_FILES + 1
    ]);
    let answer = far.ask("remote.turn.start", many);
    assert_eq!(answer["error"]["code"], "too_large");
    assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 1);

    let long_ago = std::time::SystemTime::now() - Duration::from_secs(48 * 60 * 60);
    std::fs::create_dir(kept.join("queued_one")).unwrap();
    for run in ["run-1", "queued_one"] {
        let folder = std::fs::File::open(kept.join(run)).unwrap();
        folder.set_modified(long_ago).unwrap();
    }
    far.remote.queue.sweep_run_files(|run| run == "run-1");
    assert!(report.exists());
    far.remote.queue.sweep_run_files(|_| false);
    assert!(!report.exists() && kept.join("queued_one").exists());
    far.close();
}

fn over_ssh(far: &Far) -> Receiver<Value> {
    let (heard, frames) = std::sync::mpsc::channel();
    far.remote.clients.insert_sink(
        7,
        Arc::new(move |event| {
            if let HostEvent::DeviceFrame { frame } = event {
                let _ = heard.send(serde_json::from_str(&frame).unwrap());
            }
        }),
    );
    frames
}

fn send(far: &Far, id: &str, op: &str, args: Value) {
    let frame = json!({ "type": "host.request", "request_id": id, "from_device_id": "", "op": op, "args": args });
    far.remote
        .handle_bridge_frame(7, &frame.to_string())
        .unwrap();
}

#[test]
fn the_same_requests_work_over_ssh_and_nothing_else_does() {
    let far = Far::new();
    let frames = over_ssh(&far);
    let next = || {
        frames
            .recv_timeout(Duration::from_secs(5))
            .expect("nothing was sent")
    };
    send(&far, "one", "terminal.list", json!({}));
    assert_eq!(next()["error"]["code"], "unsupported");
    let mut bot = far.turn("run-0", "hello");
    bot["project"] = json!(false);
    send(&far, "two", "remote.turn.start", bot);
    assert_eq!(next()["error"]["code"], "unsupported");

    send(&far, "agents", "providers.probe", json!({ "runs": true }));
    let agent = next()["result"]["providers"][0].clone();
    assert_eq!(
        agent["modes"],
        json!(["supervised", "accept-edits", "plan"])
    );

    send(
        &far,
        "start",
        "remote.turn.start",
        far.turn("run-1", "hello"),
    );
    assert_eq!(next()["result"]["outcome"], "started");
    send(
        &far,
        "follow",
        "project.subscribe",
        json!({ "root": far.site, "run_id": "run-1", "since": 0 }),
    );
    let stream = next()["stream_id"].clone();
    loop {
        let frame = next();
        assert_eq!(frame["stream_id"], stream);
        if ended(&frame["data"]) {
            break;
        }
    }
    assert_eq!(lock(&far.remote.bridge_routes).len(), 1);
    far.remote.bridge_gone(7);
    assert!(lock(&far.remote.bridge_routes).is_empty() && lock(&far.remote.streams).is_empty());
    far.close();
}

#[test]
fn a_question_and_a_plan_are_answered_from_the_other_computer() {
    let mut far = Far::new();
    let plan = |answer: Value| json!({ "kind": "plan", "answer": answer });
    let answers = [
        (
            "ask a question",
            json!({ "kind": "input", "answer": { "Which?": "Blue" } }),
        ),
        (
            "propose a plan",
            plan(json!({ "plan": "keep_planning", "note": "Smaller steps" })),
        ),
        ("propose a plan", plan(json!({ "plan": "approve" }))),
    ];
    for (at, (prompt, answer)) in answers.into_iter().enumerate() {
        let run = format!("run-{at}");
        let turn = far.turn(&run, prompt);
        assert_eq!(far.ask("remote.turn.start", turn)["ok"], true);
        let request = |event: &Value| {
            let item = &event["output"]["data"];
            [&item["requestId"], &item["review"]["requestId"]]
                .into_iter()
                .find_map(Value::as_str)
                .map(str::to_owned)
        };
        let heard = far.follow(&run, 0, |event| request(event).is_some());
        let ask = request(heard.last().unwrap());
        let answer = json!({ "session": "chat-1", "request_id": ask, "answer": answer });
        let told = far.ask("remote.turn.answer", answer);
        assert_eq!(told["ok"], true, "{told}");
        far.follow(&run, 0, ended);
    }
    let heard: Vec<Value> = far
        .log("answers.log")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["response"]["response"].clone())
        .collect();
    assert_eq!(heard.len(), 3, "{heard:?}");
    assert_eq!(heard[0]["updatedInput"]["answers"]["Which?"], "Blue");
    assert_eq!(heard[1]["behavior"], "deny");
    assert!(heard[1]["message"].to_string().contains("Smaller steps"));
    assert_eq!(heard[2]["behavior"], "allow");
    far.close();
}
