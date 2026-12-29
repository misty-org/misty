// Pi asks nobody by itself. These check that Misty's extension must load, and that a tool waits.
use super::*;
use crate::engine::adapter::{EngineSession, Selection};
use crate::engine::approvals::ApprovalDecision;
use crate::engine::gate::AskEverything;
use crate::engine::items::{InputIntent, ItemBody};
use crate::engine::modes::MistyMode;
use crate::engine::output::{EngineOutput, TerminalOutcome};
use crate::engine::transport::Spawned;
use std::io;
use tokio::io::{duplex, AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::mpsc;

type Wire = BufReader<DuplexStream>;
struct Pipe(mpsc::UnboundedSender<(CommandSpec, Wire)>);
/// Closes Pi's output when it is told to stop, as a real program would.
struct Control(Arc<tokio::sync::Notify>);

impl ProcessControl for Control {
    fn kill(&self) -> BoxFuture<'static, ()> {
        self.0.notify_one();
        Box::pin(async {})
    }
    fn wait(&self) -> BoxFuture<'static, Option<i32>> {
        Box::pin(async { Some(0) })
    }
}

struct UntilKilled<R>(R, std::pin::Pin<Box<tokio::sync::futures::OwnedNotified>>);

impl<R: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for UntilKilled<R> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        if std::future::Future::poll(self.1.as_mut(), cx).is_ready() {
            return std::task::Poll::Ready(Ok(()));
        }
        std::pin::Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl Spawner for Pipe {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let (client, server) = duplex(8192);
        let (stdout, stdin) = tokio::io::split(client);
        self.0.send((spec, BufReader::new(server))).unwrap();
        let killed = Arc::new(tokio::sync::Notify::new());
        let stdout = UntilKilled(stdout, Box::pin(Arc::clone(&killed).notified_owned()));
        Box::pin(async move {
            Ok(Spawned {
                stdin: Box::new(stdin),
                stdout: Box::new(stdout),
                control: Arc::new(Control(killed)),
            })
        })
    }
}

async fn read(wire: &mut Wire) -> Value {
    let mut text = String::new();
    wire.read_line(&mut text).await.unwrap();
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text:?}"))
}

async fn say(wire: &mut Wire, value: Value) {
    let line = format!("{value}\n");
    wire.get_mut().write_all(line.as_bytes()).await.unwrap();
}

struct Pi {
    session: JsonlSession,
    wires: mpsc::UnboundedReceiver<(CommandSpec, Wire)>,
    outputs: mpsc::UnboundedReceiver<EngineOutput>,
}

fn pi(mode: MistyMode) -> Pi {
    let (sender, wires) = mpsc::unbounded_channel();
    let (out, outputs) = mpsc::unbounded_channel();
    let adapter = JsonlAdapter::new(EngineKind::PI, JsonlProtocol::PiRpc, Arc::new(Pipe(sender)))
        .with_gate(Arc::new(AskEverything), Vec::new());
    let session = adapter.open(
        OpenSession {
            thread: "thread".into(),
            folder: "/workspace".into(),
            extra_dirs: Vec::new(),
            binary: "/tools/pi".into(),
            env: Vec::new(),
            resume: None,
            selection: Selection::default(),
            policy: RuntimePolicy::of(mode, true),
            mcp: Value::Null,
            system: None,
            budget_usd: None,
            args: Vec::new(),
        },
        Arc::new(move |output| drop(out.send(output))),
    );
    Pi {
        session,
        wires,
        outputs,
    }
}

fn hello() -> TurnInput {
    TurnInput {
        turn: "turn".into(),
        text: "hello".into(),
        attachments: Vec::new(),
        sender: "person".into(),
        intent: InputIntent::TurnStart,
    }
}

/// Answers Pi's first questions the way it does with Misty's extension loaded, up to the prompt.
#[allow(
    clippy::disallowed_methods,
    reason = "checks the extension file Misty wrote"
)]
async fn opened(wires: &mut mpsc::UnboundedReceiver<(CommandSpec, Wire)>) -> Wire {
    let (spec, mut wire) = wires.recv().await.unwrap();
    let at = spec.args.iter().position(|arg| arg == "--extension");
    let path = PathBuf::from(&spec.args[at.unwrap() + 1]);
    assert!(path.is_file());
    loop {
        let asked = read(&mut wire).await;
        let data = match asked["type"].as_str().unwrap() {
            "get_commands" => json!({ "commands": [{ "name": pi::READY }] }),
            "get_state" => json!({ "sessionId": "pi-1", "model": { "id": "m" } }),
            "prompt" => return wire,
            other => panic!("{other}"),
        };
        let reply = json!({ "type": "response", "id": asked["id"], "command": asked["type"], "success": true, "data": data });
        say(&mut wire, reply).await;
    }
}

async fn hold(wire: &mut Wire, id: &str, tool: &str, input: Value) {
    let call = json!({ "id": format!("call-{id}"), "tool": tool, "input": input }).to_string();
    let request = json!({ "type": "extension_ui_request", "id": id, "method": "input", "title": "misty-approval", "placeholder": call });
    say(wire, request).await;
}

async fn card(outputs: &mut mpsc::UnboundedReceiver<EngineOutput>) -> RequestId {
    loop {
        if let EngineOutput::ItemUpserted(item) = outputs.recv().await.unwrap() {
            if let ItemBody::ApprovalRequest {
                request_id,
                answer: None,
                ..
            } = item.body
            {
                return request_id;
            }
        }
    }
}

async fn within<T>(work: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(10), work)
        .await
        .expect("Pi took too long")
}

#[tokio::test]
async fn pi_never_gets_a_prompt_without_mistys_extension() {
    within(async {
        let mut pi = pi(MistyMode::Supervised);
        let agent = async {
            let (_spec, mut wire) = pi.wires.recv().await.unwrap();
            let asked = read(&mut wire).await;
            assert_eq!(asked["type"], "get_commands");
            let reply = json!({ "type": "response", "id": asked["id"], "command": "get_commands", "success": true, "data": { "commands": [] } });
            say(&mut wire, reply).await;
            wire
        };
        let (started, mut wire) = tokio::join!(pi.session.start_turn(hello()), agent);
        assert!(started.is_err());
        // Pi was closed without another word.
        let mut rest = String::new();
        let _ = wire.read_line(&mut rest).await;
        assert_eq!(rest, "");
    })
    .await;
}

#[tokio::test]
async fn each_pi_tool_waits_for_its_answer() {
    within(async {
        let mut pi = pi(MistyMode::Supervised);
        let (started, mut wire) =
            tokio::join!(pi.session.start_turn(hello()), opened(&mut pi.wires));
        started.unwrap();

        // Reading inside the folder needs no answer from a person.
        hold(&mut wire, "u1", "read", json!({ "path": "a.txt" })).await;
        let read_reply = read(&mut wire).await;
        assert_eq!((&read_reply["id"], &read_reply["value"]), (&json!("u1"), &json!("allow")));

        hold(&mut wire, "u2", "bash", json!({ "command": "ls" })).await;
        let request = card(&mut pi.outputs).await;
        let allow = RequestAnswer::Approval(ApprovalDecision::AllowOnce);
        pi.session.answer(request, allow).await.unwrap();
        assert_eq!(read(&mut wire).await["value"], "allow");

        hold(&mut wire, "u3", "write", json!({ "path": "a.txt" })).await;
        let request = card(&mut pi.outputs).await;
        let deny = RequestAnswer::Approval(ApprovalDecision::Deny);
        pi.session.answer(request, deny).await.unwrap();
        let refused = read(&mut wire).await;
        assert_eq!(refused["id"], "u3");
        assert!(refused["value"].as_str().is_some_and(|said| said != "allow"));

        // Another extension's question isn't Misty's to answer.
        let other = json!({ "type": "extension_ui_request", "id": "u4", "method": "confirm", "title": "Sure?", "message": "" });
        say(&mut wire, other).await;
        assert_eq!(read(&mut wire).await["cancelled"], true);
    })
    .await;
}

#[tokio::test]
async fn accept_edits_covers_only_pis_edits_in_the_folder() {
    within(async {
        let mut pi = pi(MistyMode::AcceptEdits);
        let (started, mut wire) =
            tokio::join!(pi.session.start_turn(hello()), opened(&mut pi.wires));
        started.unwrap();
        hold(&mut wire, "u1", "edit", json!({ "path": "a.txt" })).await;
        assert_eq!(read(&mut wire).await["value"], "allow");
        hold(&mut wire, "u2", "edit", json!({ "path": "/etc/hosts" })).await;
        card(&mut pi.outputs).await;
    })
    .await;
}

#[tokio::test]
async fn a_pi_run_ends_when_it_settles_and_keeps_its_error() {
    within(async {
        let mut pi = pi(MistyMode::Supervised);
        let (started, mut wire) =
            tokio::join!(pi.session.start_turn(hello()), opened(&mut pi.wires));
        started.unwrap();
        say(&mut wire, json!({ "type": "turn_end" })).await;
        say(&mut wire, json!({ "type": "agent_end", "willRetry": true })).await;
        say(&mut wire, json!({ "type": "message_end", "message": { "role": "assistant", "stopReason": "error", "errorMessage": "No key" } })).await;
        say(&mut wire, json!({ "type": "agent_settled", "aborted": false })).await;
        loop {
            if let EngineOutput::Terminal(end) = pi.outputs.recv().await.unwrap() {
                assert!(matches!(end.outcome, TerminalOutcome::Failed { .. }));
                break;
            }
        }
    })
    .await;
}
