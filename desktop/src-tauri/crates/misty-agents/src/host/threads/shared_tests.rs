use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use misty_core::project::shared_workspace::save_json;

use super::*;
use crate::host::remote::remote_control::tests::{device_fixture, use_test_agent};

const COMPUTER: &str = "dev-computer";
const BRANCH: &str = "misty/shared/app";
const AT: &str = "/spaces/space-1/shared-workspaces/ws-1";

/// Stands in for an agent. It writes down what it was told next to the checkout, and changes a file.
const AGENT: &str = r#"#!/bin/sh
echo '{"type":"system","subtype":"init","session_id":"s","model":"haiku","tools":[],"mcp_servers":[]}'
while read -r line; do
  case "$line" in *'"type":"user"'*) ;; *) continue ;; esac
  printf '%s\n' "$line" >> "$PWD/../heard.jsonl"
  case "$line" in
    *'leave a key'*) printf 'api_key: %s%s\n' 'q7RzK2mX9vBt' '4LpWs8Nd' > config.yml ;;
    *'take long'*)
      echo part > part.txt
      while read -r next; do
        case "$next" in *interrupt*) exit 0 ;; esac
      done
      ;;
    *'just answer'*) ;;
    *) echo made > made.txt ;;
  esac
  echo '{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"text","text":"All done."}]}}'
  echo '{"type":"result","subtype":"success","is_error":false,"result":"All done.","session_id":"s","usage":{"input_tokens":1,"output_tokens":1}}'
done
"#;

/// The parts of the server a shared turn uses.
struct Server {
    workspace: Value,
    queue: Vec<Value>,
    chat: Vec<Value>,
    /// What it answers while a turn runs.
    stop: bool,
    over: bool,
    /// The person was taken out of the Space.
    removed: bool,
    lose_finish: bool,
    /// What the Space's rules for Work say about sending changes to the shared branch.
    push: &'static str,
    /// What they say about starting an agent at all.
    run: &'static str,
    heard: Vec<(String, Value)>,
}

impl Server {
    fn answer(&mut self, method: &str, path: &str, body: &Value) -> (u16, Value) {
        let path = path.split('?').next().unwrap_or("");
        if path == "/spaces/space-1/members" {
            let members = json!([
                { "user_id": "owner", "name": "Ana" },
                { "user_id": "ben", "name": "Ben" },
            ]);
            return (200, json!({ "members": members }));
        }
        if path == "/spaces/space-1/permission-documents" {
            let rules = json!({ "read": "yes", "change": { "run": self.run, "edit": "yes", "push": self.push } });
            return (
                200,
                json!({ "documents": [{ "page": "work", "version": "1", "rules": rules }] }),
            );
        }
        if path == "/me/runs" {
            let run = json!({ "id": body["id"], "root_run_id": body["id"], "depth": 0 });
            self.heard.push(("POST /me/runs".into(), body.clone()));
            return (200, json!({ "run": run, "pass": { "token": "mrp_test" } }));
        }
        if path.starts_with("/me/runs/") {
            self.heard.push((format!("{method} {path}"), body.clone()));
            return (200, json!({}));
        }
        if path == "/me/permission-documents" {
            let own = json!([{ "page": "work", "version": "0", "revision": 0, "rules": {} }]);
            return (200, json!({ "documents": own }));
        }
        // The owner is asked, and hasn't answered yet.
        if path.starts_with("/me/bots/questions") {
            self.heard.push((format!("{method} {path}"), body.clone()));
            let id = body["id"].as_str().or(path.rsplit('/').next());
            return (200, json!({ "id": id, "state": "open" }));
        }
        let Some(rest) = path.strip_prefix(AT) else {
            return (404, Value::Null);
        };
        if self.removed {
            return (403, Value::Null);
        }
        let turn = rest.strip_prefix("/turns/");
        if turn.is_some_and(|turn| turn.ends_with("/finish")) && self.lose_finish {
            return (503, Value::Null);
        }
        if method != "GET" {
            self.heard.push((format!("{method} {rest}"), body.clone()));
        }
        match (method, rest) {
            ("GET", "") => (200, self.workspace.clone()),
            ("GET", "/chats/chat-1/turns") => {
                (200, json!({ "turns": self.chat, "has_more": false }))
            }
            ("GET", "/chats") => (
                200,
                json!({ "chats": [{ "id": "chat-1", "title": "First" }] }),
            ),
            ("GET", "/queue") => (200, json!({ "turns": self.queue })),
            ("POST", "/turns") => {
                let mut turn = body.clone();
                turn["user_id"] = json!("owner");
                turn["device_id"] = json!(COMPUTER);
                turn["engine_id"] = json!("claude");
                self.queue.push(turn.clone());
                (201, turn)
            }
            ("POST", "/next") if self.queue.is_empty() => (204, Value::Null),
            ("POST", "/next") => (200, self.queue.remove(0)),
            ("PUT", "/me") => (200, json!({})),
            _ if turn.is_some() && self.over => (409, json!({ "code": "turn_over" })),
            _ if turn.is_some() => (200, json!({ "stop": self.stop })),
            _ => (404, Value::Null),
        }
    }
}

fn serve(server: Arc<Mutex<Server>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; length];
            let _ = reader.read_exact(&mut body);
            let mut words = first.split_whitespace();
            let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
            let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let (status, answer) = lock(&server).answer(method, path, &body);
            let answer = if answer.is_null() {
                String::new()
            } else {
                answer.to_string()
            };
            let head = format!(
                "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                answer.len()
            );
            let mut stream = reader.into_inner();
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    origin
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Ana",
            "-c",
            "user.email=ana@example.com",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

struct World {
    dir: tempfile::TempDir,
    origin: String,
    bare: PathBuf,
    root: PathBuf,
    known: Known,
    runtime: tokio::runtime::Runtime,
    remote: Arc<RemoteControl>,
    server: Arc<Mutex<Server>>,
}

/// The host as it starts, maybe after an earlier one worked in the same folder.
fn computer(
    dir: &Path,
    runtime: &tokio::runtime::Runtime,
    origin: &str,
    root: &Path,
) -> Arc<RemoteControl> {
    let (remote, _, _) = device_fixture(dir, runtime, origin, "owner");
    runtime.block_on(remote.threads.looked.notified());
    remote.set_device_id(Some(COMPUTER.to_owned()));
    remote
        .realtime
        .keep(
            origin.to_owned(),
            "owner".into(),
            "access".into(),
            "refresh".into(),
        )
        .unwrap();
    use_test_agent(&remote, dir, root, dir.join("fake-claude"));
    remote
}

impl World {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (bare, first) = (dir.path().join("app.git"), dir.path().join("first"));
        std::fs::create_dir(&first).unwrap();
        git(&first, &["init", "-q", "-b", "main"]);
        std::fs::write(first.join("file.txt"), "one\n").unwrap();
        git(&first, &["add", "."]);
        git(&first, &["commit", "-q", "-m", "start"]);
        git(&first, &["branch", BRANCH]);
        git(dir.path(), &["clone", "-q", "--bare", "first", "app.git"]);

        let place = Place::of(dir.path(), "ws-1");
        std::fs::create_dir_all(place.dir()).unwrap();
        let url = bare.to_string_lossy().into_owned();
        git(place.dir(), &["clone", "-q", "-b", BRANCH, &url, "app"]);
        let root = place.dir().join("app");
        git(&root, &["config", "user.name", "Ana"]);
        git(&root, &["config", "user.email", "ana@example.com"]);
        let about = json!({ "id": "ws-1", "space_id": "space-1", "folder": "app" });
        save_json(&place.file("about.json"), &about).unwrap();
        let known = Place::all(dir.path()).remove(0);

        let cli = dir.path().join("fake-claude");
        std::fs::write(&cli, AGENT).unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let server = Arc::new(Mutex::new(Server {
            workspace: json!({
                "id": "ws-1", "space_id": "space-1", "name": "App", "repo_url": url, "base_branch": "main",
                "branch": BRANCH, "setup": [], "setup_version": 1, "engine_id": "claude",
                "members": [{ "user_id": "owner", "device_id": COMPUTER, "project_ready": true, "setup_version": 1, "agent_ready": true }],
            }),
            queue: Vec::new(),
            chat: Vec::new(),
            stop: false,
            over: false,
            removed: false,
            lose_finish: false,
            push: "yes",
            run: "yes",
            heard: Vec::new(),
        }));
        let origin = serve(server.clone());
        let remote = computer(dir.path(), &runtime, &origin, &root);
        Self {
            dir,
            origin,
            bare,
            root,
            known,
            runtime,
            remote,
            server,
        }
    }

    fn wants(&self, id: &str, text: &str) {
        lock(&self.server).queue.push(json!({
            "id": id, "chat_id": "chat-1", "user_id": "owner", "device_id": COMPUTER, "engine_id": "claude",
            "text": text, "state": "running",
        }));
    }

    /// Somebody else has all the workers of this computer.
    fn has_no_workers(&self) {
        let all = u32::try_from(super::super::WORKERS).unwrap();
        let workers = self.remote.threads.workers.clone();
        let all = self.runtime.block_on(workers.acquire_many_owned(all));
        std::mem::forget(all.unwrap());
    }

    /// The program stops here and starts again.
    fn restart(&mut self) {
        self.runtime = tokio::runtime::Runtime::new().unwrap();
        self.remote = computer(self.dir.path(), &self.runtime, &self.origin, &self.root);
    }

    fn ticket(&self, id: &str) -> Option<Ticket> {
        self.remote.threads.store().unwrap().get(id).unwrap()
    }

    /// A turn whose agent was at work when the program stopped.
    fn was_working(&self, id: &str, text: &str) {
        let project = lock(&self.server).workspace.clone();
        let ticket = Ticket {
            id: id.to_owned(),
            thread: thread_of("ws-1"),
            setup: serde_json::from_value(json!({ "shared": {
                "space": "space-1", "workspace": "ws-1", "chat": "chat-1", "asked": true,
                "start": {
                    "project": project, "head": null, "who": "Ana", "message": text,
                    "policy": { "run": "yes", "edit": "yes", "push": "yes", "notes": "" },
                },
            } }))
            .unwrap(),
            ..self.remote.empty_ticket()
        };
        let store = self.remote.threads.store().unwrap();
        self.has_no_workers();
        store.add(&ticket, &[], false).unwrap();
        store.set_state(id, State::Running, "").unwrap();
        save_json(&self.known.place.file(TURN), &json!({ "turn": id })).unwrap();
    }

    fn take(&self) {
        self.runtime
            .block_on(self.remote.take_turns(&self.known, COMPUTER));
    }

    /// Takes turns on the side, so the test can change what the server says meanwhile.
    fn start(&self) -> tokio::task::JoinHandle<()> {
        let (remote, known) = (self.remote.clone(), self.known.clone());
        self.runtime
            .spawn(async move { remote.take_turns(&known, COMPUTER).await })
    }

    fn end(&self, taking: tokio::task::JoinHandle<()>) {
        let wait = Duration::from_secs(40);
        self.runtime
            .block_on(async { tokio::time::timeout(wait, taking).await })
            .expect("the turn never ended")
            .unwrap();
    }

    fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let began = Instant::now();
        while !done(self) {
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "{what} never happened"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn heard(&self, what: &str) -> Vec<Value> {
        lock(&self.server)
            .heard
            .iter()
            .filter(|(call, _)| call == what)
            .map(|(_, body)| body.clone())
            .collect()
    }

    fn finish(&self, turn: &str) -> Value {
        let mut all = self.heard(&format!("POST /turns/{turn}/finish"));
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    }

    fn agent_heard(&self) -> String {
        std::fs::read_to_string(self.known.place.file("heard.jsonl")).unwrap_or_default()
    }

    fn pushed(&self) -> String {
        git(&self.bare, &["rev-parse", BRANCH])
    }
}

#[test]
fn an_own_turn_goes_on_with_the_chat_and_is_saved_and_pushed() {
    let world = World::new();
    let main = git(&world.bare, &["rev-parse", "main"]);
    lock(&world.server).chat = vec![json!({
        "id": "turn-0", "chat_id": "chat-1", "user_id": "ben", "engine_id": "codex", "state": "done", "text": "What should it be called?",
        "created_at": "2026-12-26T10:00:00Z",
        "document": { "run": { "id": "turn-0" }, "status": "completed",
            "events": [{ "kind": "message", "seq": 1, "payload": { "text": "Call it made.txt" } }] },
    })];
    std::fs::write(world.root.join("typed.txt"), "by hand\n").unwrap();
    world.wants("turn-1", "Add the file");
    world.take();

    let told = world.agent_heard();
    for part in ["Add the file", "Ben", "Call it made.txt"] {
        assert!(told.contains(part), "{part}: {told}");
    }
    let finish = world.finish("turn-1");
    assert_eq!(
        (&finish["state"], &finish["reason"]),
        (&json!("done"), &json!(""))
    );
    assert_eq!(finish["commit"], world.pushed());
    assert_eq!(finish["document"]["run"]["id"], "turn-1");
    // It has a pass for this Space only, and its end is on the server too.
    let run = world.heard("POST /me/runs").remove(0);
    assert_eq!(run["given"]["reach"]["space"]["these"], json!(["space-1"]));
    assert_eq!(run["session_id"], "shared-turn-turn-1");
    world.until("the run's end", |world| {
        world
            .heard("PATCH /me/runs/turn-1")
            .iter()
            .any(|end| end["state"] == "done")
    });
    assert_eq!(
        finish["document"]["run"]["session_id"],
        "shared-turn-turn-1"
    );
    assert_eq!(finish["document"]["status"], "completed");
    assert!(finish["document"].to_string().contains("All done."));
    let log = git(
        &world.bare,
        &["log", "--format=%an: %s", &format!("main..{BRANCH}")],
    );
    assert_eq!(log, "Ana: Add the file\nAna: Edit typed.txt");
    assert_eq!(git(&world.bare, &["rev-parse", "main"]), main);
    assert!(!world.known.place.file("turn.json").exists());
}

#[test]
fn a_shared_turn_is_saved_waits_survives_a_crash_and_is_held_by_stop() {
    let mut world = World::new();
    world.has_no_workers();
    world.wants("turn-1", "Add the file");
    let taking = world.start();
    // It is in the queue, with nothing done for it yet.
    world.until("it is saved", |world| world.ticket("turn-1").is_some());
    let saved = world.ticket("turn-1").unwrap();
    assert_eq!(saved.state, State::Waiting);
    assert_eq!(saved.started_by, "shared");
    assert_eq!(world.agent_heard(), "");
    assert!(world.known.place.in_turn());
    // No window shows it, since everyone reads it in the workspace.
    let open = world.remote.handle_threads(r#"{"ask":"open"}"#);
    let open = world.runtime.block_on(open).unwrap();
    assert!(!format!("{open:?}").contains("turn-1"));
    taking.abort();

    // It runs once after the restart, as it is still this computer's turn.
    world.restart();
    world.take();
    assert_eq!(world.finish("turn-1")["state"], "done");
    assert_eq!(world.finish("turn-1")["commit"], world.pushed());
    assert_eq!(world.agent_heard().lines().count(), 1);
    assert_eq!(world.ticket("turn-1").unwrap().state, State::Done);
    assert!(!world.known.place.in_turn());

    // Someone cancels the next one before its agent starts.
    world.has_no_workers();
    lock(&world.server).stop = true;
    world.wants("turn-2", "never do this");
    let taking = world.start();
    world.until("it is saved", |world| world.ticket("turn-2").is_some());
    lock(&world.remote.threads.shared.claims)["turn-2"]
        .ask
        .notify_one();
    world.end(taking);
    assert_eq!(world.finish("turn-2")["state"], "canceled");
    assert_eq!(world.ticket("turn-2").unwrap().state, State::Stopped);

    // One that isn't this computer's anymore after a restart never runs.
    lock(&world.server).stop = false;
    world.wants("turn-3", "never do this either");
    let taking = world.start();
    world.until("it is saved", |world| world.ticket("turn-3").is_some());
    taking.abort();
    world.restart();
    lock(&world.server).over = true;
    world.take();
    assert_eq!(world.ticket("turn-3").unwrap().state, State::Stopped);
    assert!(world.heard("POST /turns/turn-3/finish").is_empty());
    assert_eq!(world.agent_heard().lines().count(), 1);
}

#[test]
fn a_question_makes_no_commit() {
    let world = World::new();
    let before = world.pushed();
    world.wants("turn-1", "just answer");
    world.take();
    let finish = world.finish("turn-1");
    assert_eq!(
        (&finish["state"], &finish["commit"]),
        (&json!("done"), &json!(""))
    );
    assert_eq!(world.pushed(), before);
}

#[test]
fn only_the_owners_own_messages_for_this_computer_run() {
    let world = World::new();
    for (name, value) in [("user_id", "ben"), ("device_id", "dev-laptop")] {
        world.wants("turn-1", "Add the file");
        lock(&world.server).queue[0][name] = json!(value);
        world.take();
    }
    assert_eq!(world.agent_heard(), "");
    assert!(world.heard("POST /turns/turn-1/finish").is_empty());
}

#[test]
fn a_changed_setup_is_not_run_and_has_to_be_approved_again() {
    let world = World::new();
    {
        let mut server = lock(&world.server);
        server.workspace["setup"] = json!([{ "argv": ["touch", "ran.txt"] }]);
        server.workspace["setup_version"] = json!(2);
    }
    world.wants("turn-1", "Add the file");
    world.take();
    let finish = world.finish("turn-1");
    assert_eq!(finish["state"], "failed");
    assert!(finish["reason"]
        .as_str()
        .unwrap()
        .starts_with("setup_changed: "));
    let row = world.heard("PUT /me").remove(0);
    assert_eq!(
        (&row["setup_version"], &row["project_ready"]),
        (&json!(0), &json!(true))
    );
    assert_eq!(world.agent_heard(), "");
    assert!(!world.root.join("ran.txt").exists());
}

#[test]
fn a_canceled_turn_stops_and_still_saves_what_was_done() {
    let world = World::new();
    world.wants("turn-1", "take long");
    let taking = world.start();
    world.until("the agent's work", |world| {
        world.root.join("part.txt").exists()
    });
    world.until("a live document", |world| {
        !world.heard("PUT /turns/turn-1").is_empty()
    });
    lock(&world.server).stop = true;
    // The server says so in the Space, and answers it to the next heartbeat.
    world.remote.handle_frame(
        &json!({ "type": "event", "event": { "type": "shared_workspace", "space_id": "space-1",
        "payload": { "workspace_id": "ws-1", "turn_id": "turn-1", "stop": true } } }),
    );
    world.end(taking);
    let finish = world.finish("turn-1");
    assert_eq!(finish["state"], "canceled");
    assert_eq!(finish["commit"], world.pushed());
    assert!(git(&world.bare, &["ls-tree", "--name-only", BRANCH]).contains("part.txt"));
}

#[test]
fn a_turn_that_waits_for_its_owners_yes_takes_no_worker_from_other_work() {
    let world = World::new();
    lock(&world.server).run = "ask";
    world.wants("turn-1", "Add the file");
    let taking = world.start();
    world.until("the question", |world| {
        !world.heard("POST /me/bots/questions").is_empty()
    });
    let free = world.remote.threads.workers.available_permits();
    assert_eq!(free, super::super::WORKERS);
    assert!(world.agent_heard().is_empty());
    lock(&world.server).stop = true;
    world.remote.handle_frame(
        &json!({ "type": "event", "event": { "type": "shared_workspace", "space_id": "space-1",
        "payload": { "workspace_id": "ws-1", "turn_id": "turn-1", "stop": true } } }),
    );
    world.end(taking);
    assert_eq!(world.ticket("turn-1").unwrap().state, State::Stopped);
    assert!(world.agent_heard().is_empty());
}

#[test]
fn a_turn_that_was_given_up_sends_nothing_more() {
    let world = World::new();
    let before = world.pushed();
    world.wants("turn-1", "take long");
    let taking = world.start();
    world.until("the agent's work", |world| {
        world.root.join("part.txt").exists()
    });
    lock(&world.server).over = true;
    lock(&world.remote.threads.shared.claims)["turn-1"]
        .ask
        .notify_one();
    world.end(taking);
    assert!(world.heard("POST /turns/turn-1/finish").is_empty());
    assert_eq!(world.pushed(), before);
    // The work stays, and goes with this person's next turn.
    assert!(world.root.join("part.txt").exists());
    assert_eq!(world.ticket("turn-1").unwrap().state, State::Stopped);
    lock(&world.server).over = false;
    world.wants("turn-2", "Add the file");
    world.take();
    let files = git(&world.bare, &["ls-tree", "--name-only", BRANCH]);
    assert!(
        files.contains("part.txt") && files.contains("made.txt"),
        "{files}"
    );
}

#[test]
fn an_answer_that_got_lost_is_sent_later_and_the_turn_never_runs_twice() {
    let mut world = World::new();
    world.wants("turn-1", "Add the file");
    lock(&world.server).lose_finish = true;
    let taking = world.start();
    world.until("the end of the work", |world| {
        world
            .ticket("turn-1")
            .is_some_and(|ticket| ticket.state.is_over())
    });
    // The app leaves the checkout alone until everyone knows.
    assert!(world.known.place.in_turn());
    // This program stops here, and starts again when the server can be reached.
    taking.abort();
    world.restart();
    lock(&world.server).lose_finish = false;
    world.take();
    assert_eq!(world.finish("turn-1")["state"], "done");
    assert_eq!(world.agent_heard().lines().count(), 1);
    world.take();
    assert_eq!(world.heard("POST /turns/turn-1/finish").len(), 1);
}

#[test]
fn a_turn_cut_off_by_a_restart_is_saved_and_marked() {
    let world = World::new();
    world.was_working("turn-1", "Add the file");
    std::fs::write(world.root.join("half.txt"), "half\n").unwrap();
    world.take();
    let finish = world.finish("turn-1");
    assert_eq!(finish["state"], "failed");
    assert!(finish["reason"]
        .as_str()
        .unwrap()
        .starts_with("interrupted: "));
    assert_eq!(finish["commit"], world.pushed(), "{}", finish["reason"]);
    assert!(git(&world.bare, &["ls-tree", "--name-only", BRANCH]).contains("half.txt"));
    assert!(!world.known.place.file("turn.json").exists());
}

#[test]
fn a_turn_cut_off_is_sent_only_where_the_space_lets_agents_push() {
    for push in ["ask", "no"] {
        let world = World::new();
        lock(&world.server).push = push;
        let before = world.pushed();
        world.was_working("turn-1", "Add the file");
        std::fs::write(world.root.join("half.txt"), "half\n").unwrap();
        world.take();
        let finish = world.finish("turn-1");
        assert_eq!(finish["state"], "failed");
        let reason = finish["reason"].as_str().unwrap();
        assert!(
            reason.starts_with("interrupted: ") && reason.contains("sent"),
            "{reason}"
        );
        assert_eq!(world.pushed(), before);
        assert!(world.root.join("half.txt").exists());
    }
}

#[test]
fn a_key_in_the_agents_work_is_never_pushed_or_repeated() {
    let world = World::new();
    let before = world.pushed();
    world.wants("turn-1", "leave a key");
    world.take();
    let finish = world.finish("turn-1");
    assert_eq!(finish["state"], "failed");
    let reason = finish["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("secret_found: ") && reason.contains("config.yml"),
        "{reason}"
    );
    assert!(!finish.to_string().contains("q7RzK2mX9vBt"));
    assert_eq!(world.pushed(), before);
    assert!(world.root.join("config.yml").exists());
}

#[test]
fn a_missing_agent_ends_the_turn_and_says_so() {
    let world = World::new();
    world
        .remote
        .providers
        .set_test_statuses(vec![misty_core::protocol::HostProviderStatus {
            id: "claude".into(),
            installed: true,
            version: None,
            auth_state: misty_core::protocol::AuthState::SignedOut,
            checked_at_ms: now_ms(),
            setup_hint: Some("Run `claude login`.".into()),
        }]);
    world.wants("turn-1", "Add the file");
    world.take();
    let reason = world.finish("turn-1")["reason"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        reason.starts_with("agent_missing: ") && reason.contains("claude login"),
        "{reason}"
    );
    assert_eq!(world.heard("PUT /me").remove(0)["agent_ready"], false);
    assert_eq!(world.agent_heard(), "");
}

#[test]
fn someone_elses_running_agent_wakes_nobody() {
    let world = World::new();
    let says = |payload: Value| {
        lock(&world.remote.threads.shared.asked).ids.clear();
        world
            .remote
            .heard_shared_workspace(&json!({ "type": "shared_workspace", "payload": payload }));
        lock(&world.remote.threads.shared.asked)
            .ids
            .contains("ws-1")
    };
    assert!(!says(
        json!({ "workspace_id": "ws-1", "turn_id": "t", "state": "running" })
    ));
    assert!(says(
        json!({ "workspace_id": "ws-1", "turn_id": "t", "state": "done" })
    ));
    assert!(says(json!({ "workspace_id": "ws-1" })));
}

#[test]
fn a_change_while_working_is_looked_at_afterwards() {
    let shared = SharedWorkspaces::default();
    assert!(shared.enter("ws-1", false));
    assert!(!shared.enter("ws-1", true));
    assert!(!shared.leave("ws-1", 0));
    assert!(shared.leave("ws-1", now_ms() + 60_000));
    // Rests until its time, unless something changed.
    assert!(!shared.enter("ws-1", false));
    assert!(shared.enter("ws-1", true));
}

#[test]
fn a_later_order_wins() {
    let realtime = Realtime::new(
        "test",
        Arc::new(crate::host::remote::realtime::MemoryVault::new()),
    );
    let known = Known {
        id: "a b".into(),
        space_id: "s/1".into(),
        place: Place::of(Path::new("/tmp"), "a b"),
    };
    let claim = Claim::new(realtime, &known, "t?1");
    assert_eq!(
        claim.path,
        "/spaces/s%2F1/shared-workspaces/a+b/turns/t%3F1"
    );
    claim.hear(&Ok(json!({ "stop": true })));
    assert_eq!(claim.order(), Order::Stop);
    claim.hear(&Err(Failure::Server("/x answered 503".into())));
    assert_eq!(claim.order(), Order::Stop);
    claim.hear(&Err(Failure::Server("/x answered 409".into())));
    claim.hear(&Ok(json!({ "stop": true })));
    assert_eq!(claim.order(), Order::Gone);
}

#[test]
fn an_agent_can_write_in_a_shared_chat_as_far_as_its_person_lets_it() {
    use super::super::tests::agent_in;
    let world = World::new();
    let one = agent_in("one");
    world.remote.mcp_server.register_run(one.clone());
    let send = |body: &str, wait: Option<Duration>| {
        let sent = world.remote.message_chat(&one, &["chat-1"], body, wait);
        world.runtime.block_on(sent)
    };
    let sent = send("Add the file", None).unwrap();
    assert_eq!(sent["status"], "queued", "{sent}");
    let id = sent["turn_id"].as_str().unwrap().to_owned();
    // It waits in the workspace's queue, where everyone sees that an agent wrote it.
    let asked = world.heard("POST /turns").remove(0);
    assert_eq!(asked["id"], id.as_str());
    assert!(asked["text"]
        .as_str()
        .unwrap()
        .contains("Written by the agent Codex"));
    let ticket = world.ticket(&id).unwrap();
    assert_eq!(
        (ticket.state, ticket.held.as_str()),
        (State::Waiting, "shared")
    );
    world.take();
    assert_eq!(world.finish(&id)["state"], "done");
    assert!(world.agent_heard().contains("<written_by>"));
    let over = world.ticket(&id).unwrap();
    assert_eq!(world.remote.answer_of(&over), "All done.");

    // One that somebody cancels while it waits is gone here too.
    let sent = send("Never mind", None).unwrap();
    lock(&world.server).queue.clear();
    world.take();
    let gone = world.ticket(sent["turn_id"].as_str().unwrap()).unwrap();
    assert_eq!(gone.state, State::Stopped);

    // So is one whose person is taken out of the Space meanwhile.
    let sent = send("Too late", None).unwrap();
    lock(&world.server).removed = true;
    world
        .runtime
        .block_on(world.remote.settle_shared(&world.known));
    lock(&world.server).removed = false;
    lock(&world.server).queue.clear();
    let gone = world.ticket(sent["turn_id"].as_str().unwrap()).unwrap();
    assert_eq!(gone.state, State::Stopped);

    // What it read somewhere else doesn't reach the others without its person's yes.
    world
        .remote
        .mcp_server
        .record_outside_read(&one.run_token, "a website");
    assert!(send("Look at this", None).is_err());
    assert_eq!(world.heard("POST /turns").len(), 3);
    assert_eq!(world.agent_heard().lines().count(), 1);
}
