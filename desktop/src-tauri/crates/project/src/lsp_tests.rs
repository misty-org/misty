use super::*;
use serde_json::{json, Value};
use std::sync::mpsc::Receiver;

/// A small server: answers setup, says which text it holds, and exits when told to.
const FAKE: &str = r#"
import json, sys
docs = {}
def send(message):
    body = json.dumps(message).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
while True:
    length = 0
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            sys.exit(0)
        if line == b"\r\n":
            break
        if line.lower().startswith(b"content-length"):
            length = int(line.split(b":")[1])
    message = json.loads(sys.stdin.buffer.read(length))
    method = message.get("method")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": message["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/didOpen":
        document = message["params"]["textDocument"]
        docs[document["uri"]] = document["text"]
    elif method == "test/docs":
        send({"jsonrpc": "2.0", "id": message["id"], "result": docs})
    elif method == "test/crash":
        sys.exit(1)
"#;

fn fake(root: &Path, _: LspLanguage) -> Option<Program> {
    Some(Program {
        program: which::which("python3").ok()?,
        args: vec![root.join("server.py").to_string_lossy().into_owned()],
    })
}

fn manager(root: &Path) -> (Arc<LspManager>, Receiver<LspEvent>) {
    std::fs::write(root.join("server.py"), FAKE).unwrap();
    let (tell, told) = mpsc::channel();
    let tell = Mutex::new(tell);
    let sink: LspEventSink = Arc::new(move |event| {
        let _ = lock(&tell).send(event);
    });
    (LspManager::with_finder(sink, fake), told)
}

fn next(told: &Receiver<LspEvent>, wanted: impl Fn(&LspEvent) -> bool) -> LspEvent {
    loop {
        let event = told.recv_timeout(Duration::from_secs(30)).expect("event");
        if wanted(&event) {
            return event;
        }
    }
}

fn answer(told: &Receiver<LspEvent>, id: u64) -> Value {
    let read = |event: &LspEvent| match event {
        LspEvent::Message { payload, .. } => serde_json::from_str(payload).unwrap(),
        LspEvent::Status { .. } => Value::Null,
    };
    read(&next(told, |event| read(event)["id"] == json!(id)))
}

#[test]
fn a_crash_and_a_rest_go_unnoticed_by_the_page() {
    if which::which("python3").is_err() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let (manager, told) = manager(root);
    let go = LspLanguage::Rust;
    let say = |message: Value| manager.send(root, go, message.to_string());
    assert!(say(json!({ "method": "x" })).is_err());

    manager.start(root, go).unwrap();
    say(json!({ "id": 1, "method": "initialize", "params": {}, "mistyClient": "w|a" })).unwrap();
    assert!(answer(&told, 1)["result"]["capabilities"].is_object());
    say(
        json!({ "method": "textDocument/didOpen", "mistyClient": "w|a", "params": {
        "textDocument": { "uri": "file:///a", "languageId": "rust", "text": "kept" } } }),
    )
    .unwrap();

    say(json!({ "method": "test/crash", "mistyClient": "w|a" })).unwrap();
    next(&told, |event| {
        matches!(
            event,
            LspEvent::Status {
                state: LspState::Restarting,
                ..
            }
        )
    });
    say(json!({ "id": 2, "method": "test/docs", "mistyClient": "w|a" })).unwrap();
    assert_eq!(answer(&told, 2)["result"], json!({ "file:///a": "kept" }));

    // Left alone for long enough, it rests, and the next message wakes it.
    let server = manager.inner.server(root, go).unwrap();
    manager.inner.halt(&server);
    assert_eq!(manager.status(root, go).state, LspState::Stopped);
    say(json!({ "id": 3, "method": "test/docs", "mistyClient": "w|a" })).unwrap();
    assert_eq!(answer(&told, 3)["result"], json!({ "file:///a": "kept" }));

    // Stopped on purpose, it stays stopped until somebody starts it.
    manager.stop(root, go);
    assert!(say(json!({ "id": 4, "method": "test/docs", "mistyClient": "w|a" })).is_err());
    manager.start(root, go).unwrap();
    say(json!({ "id": 5, "method": "test/docs", "mistyClient": "w|a" })).unwrap();
    assert_eq!(answer(&told, 5)["result"], json!({ "file:///a": "kept" }));
    manager.stop_all();
}

#[test]
fn repeated_crashes_end_in_a_state_the_person_can_restart_from() {
    if which::which("python3").is_err() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let (manager, told) = manager(root);
    std::fs::write(root.join("server.py"), "import sys\nsys.exit(1)\n").unwrap();
    manager.start(root, LspLanguage::Rust).unwrap();
    next(&told, |event| {
        matches!(
            event,
            LspEvent::Status {
                state: LspState::Crashed,
                ..
            }
        )
    });
    let message = json!({ "id": 1, "method": "initialize" }).to_string();
    assert!(manager.send(root, LspLanguage::Rust, message).is_err());
    std::fs::write(root.join("server.py"), FAKE).unwrap();
    let status = manager.start(root, LspLanguage::Rust).unwrap();
    assert!(is_active(status.state));
}
