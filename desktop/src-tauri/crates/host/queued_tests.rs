use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt as _;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use session::ProofKey;

use super::super::tests::{device_fixture, use_test_agent};
use super::*;

const PHONE: &str = "dev-phone";
const COMPUTER: &str = "dev-computer";

/// The parts of the server the queue uses.
#[derive(Default)]
struct Server {
    messages: Vec<Value>,
    files: HashMap<String, Vec<u8>>,
    two_factor: bool,
    /// Answers `finish` with an error, like a connection that drops.
    lose_finish: bool,
    /// What was taken and finished, in order.
    heard: Vec<String>,
}

impl Server {
    fn answer(&mut self, method: &str, path: &str, body: &Value) -> (u16, Vec<u8>) {
        let json = |value: Value| (200, value.to_string().into_bytes());
        if (method, path) == ("GET", PATH) {
            return json(json!({ "messages": self.messages }));
        }
        if let Some(id) = path.strip_prefix("/me/queued-attachments/") {
            return match self.files.get(id) {
                Some(bytes) => (200, bytes.clone()),
                None => (404, Vec::new()),
            };
        }
        let Some((id, then)) = path
            .strip_prefix("/me/queued-messages/")
            .and_then(|rest| rest.split_once('/'))
        else {
            return (404, Vec::new());
        };
        if then == "finish" && self.lose_finish {
            return (503, Vec::new());
        }
        let refusal = body["refusal"].as_str().unwrap_or("");
        self.heard
            .push(format!("{then} {id} {refusal}").trim().to_owned());
        if then == "take" {
            return json(json!({ "two_factor_verified": self.two_factor }));
        }
        if refusal.is_empty() {
            self.messages.retain(|message| message["id"] != id);
        } else if let Some(message) = self.messages.iter_mut().find(|message| message["id"] == id) {
            message["state"] = json!("refused");
        }
        (204, Vec::new())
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
            let mut stream = reader.into_inner();
            let head = format!(
                "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                answer.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&answer);
        }
    });
    origin
}

struct World {
    _dir: tempfile::TempDir,
    folder: PathBuf,
    runtime: tokio::runtime::Runtime,
    remote: Arc<RemoteControl>,
    server: Arc<Mutex<Server>>,
    phone: ProofKey,
}

/// Answers every message after a moment and writes down what it was told.
const AGENT: &str = r#"#!/bin/sh
echo '{"type":"system","subtype":"init","session_id":"s","model":"haiku","tools":[],"mcp_servers":[]}'
while read -r line; do
  printf '%s\n' "$line" >> "$PWD/heard.jsonl"
  sleep 0.3
  echo '{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"text","text":"Done."}]}}'
  echo '{"type":"result","subtype":"success","is_error":false,"result":"Done.","session_id":"s","usage":{"input_tokens":1,"output_tokens":1}}'
done
"#;

impl World {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("work");
        std::fs::create_dir_all(&folder).unwrap();
        let folder = std::fs::canonicalize(&folder).unwrap();
        let cli = dir.path().join("fake-claude");
        std::fs::write(&cli, AGENT).unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let server = Arc::new(Mutex::new(Server {
            two_factor: true,
            ..Server::default()
        }));
        let origin = serve(server.clone());
        let (remote, settings, _) = device_fixture(dir.path(), &runtime, &origin, "owner");
        remote.set_device_id(Some(COMPUTER.to_owned()));
        settings
            .apply(protocol::HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        remote
            .realtime
            .keep(origin, "owner".into(), "access".into(), "refresh".into())
            .unwrap();
        use_test_agent(&remote, dir.path(), &folder, cli);
        Self {
            _dir: dir,
            folder,
            runtime,
            remote,
            server,
            phone: ProofKey::generate().unwrap(),
        }
    }

    fn message(&self, id: &str, op: &str, sent_at: u64, args: &Value) -> Value {
        let text = args.to_string();
        let proof = self
            .phone
            .host_proof(&session::HostRequest {
                request_id: id,
                target_device_id: COMPUTER,
                op,
                args: text.as_bytes(),
                issued_at: sent_at,
            })
            .unwrap();
        json!({
            "id": id, "session_id": args["session"], "target_device_id": COMPUTER,
            "from_device_id": PHONE, "from_jkt": self.phone.thumbprint(),
            "op": op, "args": text, "proof": proof, "state": "waiting",
        })
    }

    fn bot(&self, id: &str, text: &str) -> Value {
        self.message(id, BOT_MESSAGE, now_secs(), &self.bot_args(text))
    }

    fn bot_args(&self, text: &str) -> Value {
        json!({ "session": "bot-1", "text": text, "provider": "claude", "location": self.folder })
    }

    fn queue(&self, message: Value) {
        lock(&self.server).messages.push(message);
    }

    fn attach(&self, id: &str, name: &str, mime: &str, bytes: &[u8]) -> Value {
        lock(&self.server).files.insert(id.into(), bytes.into());
        let sha256 = format!("{:x}", Sha256::digest(bytes));
        json!({ "id": id, "name": name, "mime": mime, "sha256": sha256 })
    }

    fn server_heard(&self) -> Vec<String> {
        lock(&self.server).heard.clone()
    }

    fn agent_heard(&self) -> Vec<String> {
        std::fs::read_to_string(self.folder.join("heard.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn read(&self) {
        self.remote
            .handle_frame(&json!({ "type": "host.queue", "session_id": "bot-1" }));
    }

    fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let began = Instant::now();
        while !done(self) {
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "{what} never happened: {:?} {:?}",
                self.server_heard(),
                self.agent_heard()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn take(&self, id: &str) -> Value {
        let taken = self.runtime.block_on(self.remote.take_for_app(id)).unwrap();
        let Reply::Json(text) = taken else {
            panic!("{taken:?}")
        };
        serde_json::from_str(&text).unwrap()
    }
}

#[test]
fn a_bot_works_through_its_messages_in_order_and_runs_each_one_once() {
    let world = World::new();
    let mut args = world.bot_args("What is in these?");
    args["attachments"] = json!([
        world.attach("att_photo", "photo.png", "image/png", b"pixels"),
        world.attach("att_notes", "../notes.txt", "text/plain", b"buy milk"),
    ]);
    world.queue(world.message("req_first", BOT_MESSAGE, now_secs(), &args));
    world.queue(world.bot("req_second", "And then this"));
    lock(&world.server).lose_finish = true;
    world.read();
    world.until("the first message", |world| world.agent_heard().len() == 1);
    lock(&world.server).lose_finish = false;
    world.read();
    world.until("both messages", |world| {
        lock(&world.server).messages.is_empty() && world.agent_heard().len() == 2
    });
    world.read();
    std::thread::sleep(Duration::from_millis(600));

    let heard = world.agent_heard();
    assert_eq!(heard.len(), 2);
    assert!(heard[0].contains("What is in these?") && heard[1].contains("And then this"));
    assert!(heard[0].contains(&STANDARD.encode(b"pixels")));
    let kept = world
        .remote
        .queue
        .files_of("bot-1")
        .join("queued_req_first");
    assert_eq!(
        std::fs::read(kept.join("2-notes.txt")).unwrap(),
        b"buy milk"
    );
    assert!(heard[0].contains("2-notes.txt") && !heard[0].contains("../notes"));
    assert_eq!(
        world.server_heard(),
        [
            "take req_first",
            "finish req_first",
            "take req_second",
            "finish req_second"
        ]
    );
}

#[test]
fn a_message_that_was_changed_or_may_not_run_is_refused_and_never_starts() {
    let world = World::new();
    let mut changed = world.bot("req_changed", "List the files");
    changed["args"] = json!(world.bot_args("Delete the files").to_string());
    let mut moved = world.bot("req_moved", "Hi");
    moved["session_id"] = json!("bot-2");
    let old = now_secs() - MAX_AGE_SECS - 60;
    let old = world.message("req_old", BOT_MESSAGE, old, &world.bot_args("Hi"));
    let mut swapped = world.bot_args("Look");
    swapped["attachments"] = json!([world.attach("att_1", "a.png", "image/png", b"one")]);
    lock(&world.server)
        .files
        .insert("att_1".into(), b"two".to_vec());
    let swapped = world.message("req_swapped", BOT_MESSAGE, now_secs(), &swapped);
    let mut elsewhere = world.bot_args("Hi");
    elsewhere["location"] = json!("/etc");
    let elsewhere = world.message("req_elsewhere", BOT_MESSAGE, now_secs(), &elsewhere);
    for (message, why) in [
        (
            changed,
            "finish req_changed The message's signature isn't valid.",
        ),
        (
            moved,
            "finish req_moved The message names another conversation.",
        ),
        (old, "finish req_old The message's signature isn't valid."),
        (
            swapped,
            "finish req_swapped An attached file isn't the one that was sent.",
        ),
        (
            elsewhere,
            "finish req_elsewhere That path is not inside an active agent folder.",
        ),
    ] {
        world.queue(message);
        world.read();
        world.until(why, |world| {
            world.server_heard().last().is_some_and(|last| last == why)
        });
    }

    lock(&world.server).two_factor = false;
    world.queue(world.bot("req_plain", "Hi"));
    world.read();
    world.until("the refusal without two-factor", |world| {
        let heard = world.server_heard();
        heard
            .last()
            .unwrap()
            .starts_with("finish req_plain Turn on two-factor")
    });

    lock(&world.server).two_factor = true;
    let stranger = World {
        phone: ProofKey::generate().unwrap(),
        ..World::new()
    };
    world.queue(stranger.message(
        "req_new_key",
        BOT_MESSAGE,
        now_secs(),
        &world.bot_args("Hi"),
    ));
    world.read();
    world.until("the refusal of another key", |world| {
        let heard = world.server_heard();
        heard
            .last()
            .unwrap()
            .starts_with("finish req_new_key That device's key changed")
    });
    assert!(world.agent_heard().is_empty());
    let refused = world.remote.audit(1).remove(0);
    assert_eq!(refused.op, BOT_MESSAGE);
    assert_eq!(refused.detail, "device_key_changed");
}

#[test]
fn a_message_to_a_conversation_waits_for_the_app_and_is_given_out_until_it_starts() {
    let world = World::new();
    let photo = world.attach("att_photo", "photo.png", "image/png", b"pixels");
    let args =
        json!({ "session": "chat-1", "text": "Fix it", "effort": "high", "attachments": [photo] });
    let two_weeks_ago = now_secs() - 14 * 24 * 60 * 60;
    world.queue(world.message("req_chat", CONVERSATION_MESSAGE, two_weeks_ago, &args));
    world.read();
    std::thread::sleep(Duration::from_millis(300));
    assert!(world.server_heard().is_empty());

    let taken = world.take("req_chat");
    assert_eq!(taken["turn"], "queued_req_chat");
    assert_eq!(taken["args"], args);
    let path = taken["files"][0]["path"].as_str().unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"pixels");
    // The app can stop before the turn starts, so it is given the same turn again.
    assert_eq!(world.take("req_chat"), taken);

    lock(&world.server).lose_finish = true;
    let finish = world.remote.finish_for_app("req_chat", None);
    assert!(world.runtime.block_on(finish).is_err());
    lock(&world.server).lose_finish = false;
    assert_eq!(world.take("req_chat"), Value::Null);
    assert!(lock(&world.server).messages.is_empty());
    assert_eq!(world.take("req_missing"), Value::Null);
}

#[test]
fn nothing_is_read_while_remote_control_is_off() {
    let world = World::new();
    world
        .remote
        .settings
        .apply(protocol::HostSettingsPatch {
            remote_control: Some(false),
            ..Default::default()
        })
        .unwrap();
    world.queue(world.bot("req_first", "Hi"));
    world.read();
    std::thread::sleep(Duration::from_millis(300));
    assert!(world.server_heard().is_empty() && world.agent_heard().is_empty());
}
