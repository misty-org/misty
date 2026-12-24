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
    bots: Vec<Value>,
    fail_bots_503: bool,
    two_factor: bool,
    /// Answers `finish` with an error, like a connection that drops.
    lose_finish: bool,
    /// What was taken and finished, in order.
    heard: Vec<String>,
}

impl Server {
    fn answer(&mut self, method: &str, path: &str, body: &Value) -> (u16, Vec<u8>) {
        let json = |value: Value| (200, value.to_string().into_bytes());
        if (method, path) == ("GET", "/me/bots") {
            if self.fail_bots_503 {
                return (503, b"{\"error\":\"unavailable\"}".to_vec());
            }
            return json(json!({ "bots": self.bots }));
        }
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
        if then == "heartbeat" {
            return (204, Vec::new());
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
        let phone = ProofKey::generate().unwrap();
        remote
            .trust(
                PHONE.to_owned(),
                phone.thumbprint().to_owned(),
                phone.thumbprint().to_owned(),
            )
            .unwrap();
        // Serve a real owner-signed Bot card for "bot-1" on GET /me/bots (fail-closed B8).
        let card = json!({
            "job": "Test Bot",
            "provider": "claude",
            "allowed_spaces": ["sp-1"],
            "allowed_projects": [folder],
            "sites": [],
            "open_web_enabled": false,
            "command_line_enabled": false,
            "allowed_network_hosts": [],
            "approved_actions": [],
            "permission_mode": "ask",
            "daily_minutes_limit": 120,
            "daily_usd_limit_cents": 500,
        });
        let payload = crate::bot_card::canonical_card_payload("bot-1", 1, &card);
        let sig = phone
            .sign_record(session::DOMAIN_BOT_CARD, &payload, 1, now_secs())
            .unwrap();
        lock(&server).bots.push(json!({
            "id": "bot-1",
            "name": "Test Bot",
            "thread_id": "bot-1",
            "provider": "claude",
            "model": "",
            "instructions": "",
            "default_device_id": COMPUTER,
            "usual_space_id": "sp-1",
            "permission_mode": "ask",
            "daily_minutes_limit": 120,
            "daily_usd_limit_cents": 500,
            "card_version": 1,
            "card": card,
            "card_signature": sig,
            "signed_by_device_id": PHONE,
            "requires_reconfirm": false,
        }));
        Self {
            _dir: dir,
            folder,
            runtime,
            remote,
            server,
            phone,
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

    // Milestone 2: queued.rs does NOT trust or depend on server's `two_factor` boolean;
    // instead it enforces sealed local device trust and local_removed_devices!
    let unconfirmed_key = ProofKey::generate().unwrap();
    let unconfirmed_args = world.bot_args("Hi").to_string();
    let unconfirmed_proof = unconfirmed_key
        .host_proof(&session::HostRequest {
            request_id: "req_unconfirmed",
            target_device_id: COMPUTER,
            op: BOT_MESSAGE,
            args: unconfirmed_args.as_bytes(),
            issued_at: now_secs(),
        })
        .unwrap();
    world.queue(json!({
        "id": "req_unconfirmed",
        "session_id": "bot-1",
        "target_device_id": COMPUTER,
        "from_device_id": "dev-unknown",
        "from_jkt": unconfirmed_key.thumbprint(),
        "op": BOT_MESSAGE,
        "args": unconfirmed_args,
        "proof": unconfirmed_proof,
        "state": "waiting",
    }));
    world.read();
    world.until("refusal of unconfirmed device", |world| {
        world
            .server_heard()
            .last()
            .is_some_and(|last| last.starts_with("finish req_unconfirmed "))
    });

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
        heard.last().unwrap().starts_with("finish req_new_key ")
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

#[test]
fn busy_bot_never_drops_second_message_and_drains_when_first_turn_completes() {
    let world = World::new();
    world.queue(world.bot("req_busy_1", "First slow task"));
    world.read();
    // Wait until the first message has started and is actively running in the agent.
    world.until("first message taken", |world| {
        world.server_heard().iter().any(|h| h == "take req_busy_1")
    });
    // While the first turn is still running (AGENT sleeps 0.3s), queue a second message
    // and trigger queue read immediately! It MUST NOT be dropped or prematurely finished!
    world.queue(world.bot("req_busy_2", "Second task while busy"));
    world.read();
    world.until("both messages eventually complete without drops", |world| {
        lock(&world.server).messages.is_empty() && world.agent_heard().len() == 2
    });
    let heard = world.agent_heard();
    assert_eq!(heard.len(), 2);
    assert!(heard[0].contains("First slow task"));
    assert!(heard[1].contains("Second task while busy"));
    assert_eq!(
        world.server_heard(),
        [
            "take req_busy_1",
            "finish req_busy_1",
            "take req_busy_2",
            "finish req_busy_2",
        ]
    );
}

#[test]
fn signed_bot_card_is_verified_and_ignores_untrusted_queued_overrides() {
    let world = World::new();
    // Pin a user-present signing key on this device and serve a signed Bot card from /me/bots.
    let signer = ProofKey::generate().unwrap();
    world
        .remote
        .trust(
            "dev-signer".into(),
            signer.thumbprint().into(),
            signer.thumbprint().into(),
        )
        .unwrap();
    let card = json!({
        "allowed_spaces": ["sp-1"],
        "allowed_folders": [world.folder],
        "sites": [],
        "open_web_enabled": false,
        "external_actions": [],
        "daily_minutes_limit": 60,
        "daily_usd_limit_cents": 500,
    });
    let payload = crate::bot_card::canonical_card_payload("bot-signed", 3, &card);
    let sig = signer
        .sign_record(session::DOMAIN_BOT_CARD, &payload, 3, now_secs())
        .unwrap();

    // Verify signed Bot card passes user-present check and advances watermark to 3.
    let record = crate::bot_card::SignedBotRecord {
        id: "bot-signed".into(),
        name: "Signed Bot".into(),
        thread_id: "bot-1".into(),
        provider: "claude".into(),
        model: "sonnet".into(),
        instructions: "Authoritative signed instructions".into(),
        default_device_id: Some(COMPUTER.into()),
        usual_space_id: Some("sp-1".into()),
        permission_mode: "ask".into(),
        daily_minutes_limit: 60,
        daily_usd_limit_cents: 500,
        card_version: 3,
        card,
        card_signature: sig,
        signed_by_device_id: "dev-signer".into(),
        requires_reconfirm: false,
        disabled_at: None,
        archived_at: None,
    };
    let verified = world
        .remote
        .card_verifier
        .verify_before_run(&record, Some(3))
        .unwrap();
    assert_eq!(verified.provider, "claude");
    assert_eq!(
        verified.instructions.as_deref(),
        Some("Authoritative signed instructions")
    );

    // Queued BotMessage ignores untrusted provider/model/instructions/approval_policy fields.
    let mut poisoned = world.bot_args("Run safely");
    poisoned["provider"] = json!("codex");
    poisoned["instructions"] = json!("MALICIOUS OVERRIDE");
    poisoned["approval_policy"] = json!("full_access");
    let parsed: BotMessage = serde_json::from_value(poisoned).unwrap();
    assert_eq!(parsed.text, "Run safely");
    assert_eq!(
        parsed.location,
        Some(world.folder.to_string_lossy().into_owned())
    );
}

#[test]
fn bot_turn_fails_closed_when_bots_fetch_fails_or_card_is_unsigned() {
    let world = World::new();

    // 1. Transient 503 on GET /me/bots MUST NOT run with hardcoded provider or drop the message!
    lock(&world.server).fail_bots_503 = true;
    world.queue(world.bot("req_transient", "Wait until card loads"));
    world.read();
    std::thread::sleep(Duration::from_millis(350));
    assert!(world.agent_heard().is_empty());
    assert!(
        !world
            .server_heard()
            .iter()
            .any(|h| h.starts_with("finish req_transient")),
        "transient /me/bots error must wait (`Problem::Later`), not finish/drop: {:?}",
        world.server_heard()
    );

    // 2. Unsigned Bot card MUST be refused immediately and NEVER execute!
    lock(&world.server).fail_bots_503 = false;
    lock(&world.server).bots[0]["card_signature"] = json!("");
    world.read();
    world.until("unsigned card refused", |world| {
        world
            .server_heard()
            .iter()
            .any(|h| h.starts_with("finish req_transient ") && h.contains("signature"))
    });
    assert!(world.agent_heard().is_empty());
}
