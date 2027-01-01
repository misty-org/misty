use std::io;

use tokio::io::{duplex, AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::mpsc;
use tokio::time::timeout;

use super::*;
use crate::engine::gate::AskEverything;
use crate::engine::harness::Selection;
use crate::engine::items::{Attachment, InputIntent, ItemBody};
use crate::engine::modes::MistyMode;
use crate::engine::output::{SteerStatus, TerminalOutcome};
use crate::engine::transport::CommandSpec;
use crate::engine::transport::{ProcessControl, Spawned, Spawner};

const WAIT: Duration = Duration::from_secs(4);

type Wire = BufReader<DuplexStream>;
struct Pipe(mpsc::UnboundedSender<Wire>);
struct Control;

impl ProcessControl for Control {
    fn kill(&self) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }

    fn wait(&self) -> BoxFuture<'static, Option<i32>> {
        Box::pin(async { Some(0) })
    }
}

impl Spawner for Pipe {
    fn spawn(&self, _spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let (client, server) = duplex(16_384);
        let (stdout, stdin) = tokio::io::split(client);
        self.0.send(BufReader::new(server)).unwrap();
        Box::pin(async move {
            Ok(Spawned {
                stdin: Box::new(stdin),
                stdout: Box::new(stdout),
                control: Arc::new(Control),
            })
        })
    }
}

async fn recv_frame(wire: &mut Wire) -> Value {
    let mut line = String::new();
    timeout(WAIT, wire.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    serde_json::from_str(&line).unwrap()
}

async fn send_frame(wire: &mut Wire, value: Value) {
    wire.get_mut()
        .write_all(format!("{value}\n").as_bytes())
        .await
        .unwrap();
}

async fn open_running_turn(
    flavor: AcpFlavor,
    agent_capabilities: Value,
) -> (
    AcpSession,
    Wire,
    Value,
    mpsc::UnboundedReceiver<EngineOutput>,
) {
    let (tx, mut wires) = mpsc::unbounded_channel();
    let setup = Setup::new(Arc::new(Pipe(tx)), Arc::new(AskEverything));
    let (out_tx, out_rx) = mpsc::unbounded_channel();
    let mut session = AcpSession::open(
        setup,
        flavor,
        OpenSession {
            thread: "thread-1".into(),
            folder: "/workspace".into(),
            extra_dirs: Vec::new(),
            binary: "/tools/agent".into(),
            env: Vec::new(),
            resume: None,
            selection: Selection::default(),
            policy: RuntimePolicy::of(MistyMode::Supervised, true),
            mcp: Value::Null,
            system: None,
            budget_usd: None,
            args: Vec::new(),
        },
        Arc::new(move |output| {
            let _ = out_tx.send(output);
        }),
    );
    let turn = TurnInput {
        turn: TurnId::from("turn-1"),
        text: "Initial request".into(),
        attachments: Vec::new(),
        sender: "owner".into(),
        intent: InputIntent::TurnStart,
    };
    let (started, wire) = timeout(WAIT, async {
        tokio::join!(session.start_turn(turn), async {
            let mut wire = wires.recv().await.unwrap();
            let init = recv_frame(&mut wire).await;
            assert_eq!(init["method"], "initialize");
            send_frame(
                &mut wire,
                json!({
                    "jsonrpc": "2.0",
                    "id": init["id"],
                    "result": {
                        "protocolVersion": 1,
                        "agentCapabilities": agent_capabilities,
                    }
                }),
            )
            .await;
            let new_sess = recv_frame(&mut wire).await;
            assert_eq!(new_sess["method"], "session/new");
            send_frame(
                &mut wire,
                json!({
                    "jsonrpc": "2.0",
                    "id": new_sess["id"],
                    "result": {
                        "sessionId": "sess-1",
                        "modes": { "currentModeId": "ask", "availableModes": [{ "id": "ask" }] },
                    }
                }),
            )
            .await;
            if flavor == AcpFlavor::Devin {
                let mode = recv_frame(&mut wire).await;
                assert_eq!(mode["method"], "session/set_mode");
                assert_eq!(mode["params"]["modeId"], "ask");
                let done = json!({ "jsonrpc": "2.0", "id": mode["id"], "result": {} });
                send_frame(&mut wire, done).await;
            }
            wire
        })
    })
    .await
    .unwrap();
    started.unwrap();
    let mut wire = wire;
    let prompt = recv_frame(&mut wire).await;
    assert_eq!(prompt["method"], "session/prompt");
    (session, wire, prompt, out_rx)
}

#[tokio::test]
async fn native_session_steer_succeeds_without_cancelling_prompt() {
    let (mut session, mut wire, first_prompt, mut out_rx) = open_running_turn(
        AcpFlavor::Devin,
        json!({ "sessionCapabilities": { "steer": {} } }),
    )
    .await;

    let steer_fut = session.steer(SteerInput {
        turn: TurnId::from("turn-1"),
        text: "Use TypeScript strict mode".into(),
        attachments: Vec::new(),
        sender: "owner".into(),
        client_message_id: "steer-1".into(),
    });
    let (steered, ()) = timeout(WAIT, async {
        tokio::join!(steer_fut, async {
            let req = recv_frame(&mut wire).await;
            assert_eq!(req["method"], "session/steer");
            assert_eq!(req["params"]["sessionId"], "sess-1");
            assert_eq!(
                req["params"]["prompt"][0]["text"],
                "Use TypeScript strict mode"
            );
            send_frame(
                &mut wire,
                json!({ "jsonrpc": "2.0", "id": req["id"], "result": {} }),
            )
            .await;
        })
    })
    .await
    .unwrap();
    steered.unwrap();

    send_frame(
        &mut wire,
        json!({
            "jsonrpc": "2.0",
            "id": first_prompt["id"],
            "result": { "stopReason": "end_turn" }
        }),
    )
    .await;

    let mut saw_steer_message = false;
    let mut saw_steer_completed = false;
    let mut terminal = None;
    while let Some(output) = timeout(WAIT, out_rx.recv()).await.unwrap() {
        match output {
            EngineOutput::ItemUpserted(item) => {
                if let ItemBody::UserMessage { text, intent, .. } = item.body {
                    if intent == InputIntent::Steer && text == "Use TypeScript strict mode" {
                        saw_steer_message = true;
                    }
                }
            }
            EngineOutput::SteerUpdated { status, .. } => {
                if status == SteerStatus::Completed {
                    saw_steer_completed = true;
                }
            }
            EngineOutput::Terminal(done) => {
                terminal = Some(done.outcome);
                break;
            }
            _ => {}
        }
    }
    assert!(saw_steer_message);
    assert!(saw_steer_completed);
    assert_eq!(terminal, Some(TerminalOutcome::Completed));
}

#[tokio::test]
async fn unsupported_session_steer_falls_back_to_interrupt_and_continue() {
    let (mut session, mut wire, first_prompt, mut out_rx) = open_running_turn(
        AcpFlavor::OpenCode,
        json!({ "promptCapabilities": { "image": true } }),
    )
    .await;

    let steer_fut = session.steer(SteerInput {
        turn: TurnId::from("turn-1"),
        text: "Focus on the parser".into(),
        attachments: vec![Attachment {
            name: "spec.md".into(),
            mime: Some("text/markdown".into()),
            path: Some("/workspace/spec.md".into()),
            data: None,
        }],
        sender: "owner".into(),
        client_message_id: "steer-2".into(),
    });
    let (steered, second_prompt) = timeout(WAIT, async {
        tokio::join!(steer_fut, async {
            let rpc_try = recv_frame(&mut wire).await;
            assert_eq!(rpc_try["method"], "session/steer");
            send_frame(
                &mut wire,
                json!({
                    "jsonrpc": "2.0",
                    "id": rpc_try["id"],
                    "error": { "code": rpc::METHOD_NOT_FOUND, "message": "Method not found" }
                }),
            )
            .await;

            let cancel = recv_frame(&mut wire).await;
            assert_eq!(cancel["method"], "session/cancel");
            assert_eq!(cancel["params"]["sessionId"], "sess-1");

            send_frame(
                &mut wire,
                json!({
                    "jsonrpc": "2.0",
                    "id": first_prompt["id"],
                    "result": { "stopReason": "cancelled" }
                }),
            )
            .await;

            let resumed = recv_frame(&mut wire).await;
            assert_eq!(resumed["method"], "session/prompt");
            assert_eq!(resumed["params"]["sessionId"], "sess-1");
            assert_eq!(
                resumed["params"]["prompt"][0]["text"],
                "Focus on the parser"
            );
            assert!(resumed["params"]["prompt"][1]["text"]
                .as_str()
                .unwrap_or("")
                .contains("/workspace/spec.md"));
            resumed
        })
    })
    .await
    .unwrap();
    steered.unwrap();

    // Still the exact same active turn; no premature terminal emitted during pause.
    assert_eq!(session.open_turn(), Some(TurnId::from("turn-1")));

    send_frame(
        &mut wire,
        json!({
            "jsonrpc": "2.0",
            "id": second_prompt["id"],
            "result": { "stopReason": "end_turn" }
        }),
    )
    .await;

    let mut terminals = Vec::new();
    while let Some(output) = timeout(WAIT, out_rx.recv()).await.unwrap() {
        if let EngineOutput::Terminal(done) = output {
            terminals.push(done.outcome);
            break;
        }
    }
    assert_eq!(terminals, vec![TerminalOutcome::Completed]);
}

#[tokio::test]
async fn steer_rejects_slash_commands_and_non_owners() {
    let (mut session, _wire, _prompt, _out_rx) =
        open_running_turn(AcpFlavor::Cursor, json!({})).await;

    let slash_err = session
        .steer(SteerInput {
            turn: TurnId::from("turn-1"),
            text: "/compact".into(),
            attachments: Vec::new(),
            sender: "owner".into(),
            client_message_id: "steer-slash".into(),
        })
        .await;
    assert!(matches!(slash_err, Err(SteerError::Declined(_))));

    let owner_err = session
        .steer(SteerInput {
            turn: TurnId::from("turn-1"),
            text: "Hi".into(),
            attachments: Vec::new(),
            sender: "teammate".into(),
            client_message_id: "steer-other".into(),
        })
        .await;
    assert!(matches!(owner_err, Err(SteerError::Declined(_))));
}
