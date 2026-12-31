use super::*;
use crate::engine::engine::AcpFlavor;
use crate::engine::gate::AskEverything;
use crate::engine::harness::{EngineSession, NativeSession};
use crate::engine::items::InputIntent;
use crate::engine::output::{EngineOutput, FailureClass, TerminalOutcome};
use crate::engine::providers::acp::AcpAdapter;
use crate::engine::transport::{ProcessControl, Spawned, Spawner};
use futures_util::future::BoxFuture;
use std::io;
use std::time::Duration;
use tokio::io::{duplex, AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::mpsc;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(4);

// A complete ACP exchange over memory pipes. No subprocess, network, or actual home.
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
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        assert_eq!(spec.program, std::path::Path::new("/tools/gemini"));
        assert_eq!(spec.args_text(), ["--acp", "--approval-mode", "default"]);
        assert_eq!(spec.env, vec![("NO_BROWSER".into(), "true".into())]);
        let (client, server) = duplex(8192);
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

fn options() -> OpenSession {
    OpenSession {
        thread: "thread".into(),
        folder: "/workspace".into(),
        extra_dirs: Vec::new(),
        binary: "/tools/gemini".into(),
        env: vec![("no_browser".into(), "false".into())],
        resume: None,
        selection: Selection::default(),
        policy: RuntimePolicy::of(MistyMode::Supervised, true),
        mcp: json!({"misty":{"type":"http","url":"http://localhost/fixture","headers":{"Authorization":"test"}}}),
        system: Some("Private instructions".into()),
        budget_usd: None,
        args: Vec::new(),
    }
}

async fn receive(wire: &mut Wire) -> Value {
    let mut text = String::new();
    timeout(WAIT, wire.read_line(&mut text))
        .await
        .unwrap()
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

async fn send(wire: &mut Wire, frame: Value) {
    wire.get_mut()
        .write_all(format!("{frame}\n").as_bytes())
        .await
        .unwrap();
}

async fn exchange(
    open: OpenSession,
    setup: impl AsyncFnOnce(&mut Wire),
) -> (
    Result<(), AdapterError>,
    Wire,
    mpsc::UnboundedReceiver<EngineOutput>,
    crate::engine::providers::acp::AcpSession,
) {
    let (sender, mut wires) = mpsc::unbounded_channel();
    let adapter = AcpAdapter::new(
        AcpFlavor::Gemini,
        Arc::new(Pipe(sender)),
        Arc::new(AskEverything),
    );
    let (sink, outputs) = mpsc::unbounded_channel();
    let mut session = adapter.open(
        open,
        Arc::new(move |item| {
            let _ = sink.send(item);
        }),
    );
    let turn = TurnInput {
        turn: "turn".into(),
        text: "hello".into(),
        attachments: Vec::new(),
        sender: "person".into(),
        intent: InputIntent::TurnStart,
    };
    let (started, wire) = timeout(WAIT, async {
        tokio::join!(session.start_turn(turn), async {
            let mut wire = wires.recv().await.unwrap();
            assert_eq!(receive(&mut wire).await["method"], "initialize");
            setup(&mut wire).await;
            wire
        })
    })
    .await
    .unwrap();
    (started, wire, outputs, session)
}

async fn initialize(wire: &mut Wire) -> Value {
    send(
        wire,
        json!({"id":1,"result":{"agentCapabilities":{
            "loadSession":true,"mcpCapabilities":{"http":true},"promptCapabilities":{"image":true}
        }}}),
    )
    .await;
    let request = receive(wire).await;
    assert_eq!(request["params"]["cwd"], "/workspace");
    assert_eq!(request["params"]["mcpServers"][0]["name"], "misty");
    assert_eq!(
        request["params"]["mcpServers"][0]["headers"][0]["value"],
        "test"
    );
    request
}

async fn terminal(mut outputs: mpsc::UnboundedReceiver<EngineOutput>) -> TerminalOutcome {
    loop {
        let frame = timeout(WAIT, outputs.recv()).await.unwrap().unwrap();
        if let EngineOutput::ItemDelta(ref delta) = frame {
            assert_ne!(delta.chunk, "old history");
        }
        if let EngineOutput::Terminal(terminal) = frame {
            return terminal.outcome;
        }
    }
}

#[test]
fn gemini_only_allows_supervised_local_sessions() {
    let mut input = options();
    let mut caps = Capabilities::for_engine(EngineKind::GEMINI);
    caps.planning.emits_proposed_plan = true;
    let modes = crate::engine::modes::support(EngineKind::GEMINI, &caps, true, &["auto".into()]);
    assert_eq!(modes.offered, [MistyMode::Supervised]);
    assert_eq!(modes.default, MistyMode::Supervised);
    for mode in MistyMode::ALL {
        input.policy = RuntimePolicy::of(mode, true);
        assert_eq!(validate(&input).is_ok(), mode == MistyMode::Supervised);
    }
    for id in ["latest", "LATEST", "15", "--yolo", "../old", "", "a\nb"] {
        assert!(!session_id(id));
    }
    for selection in [
        Selection::new(None, Some("high".into()), None),
        Selection::new(Some("--yolo".into()), None, None),
        Selection::new(None, None, Some("fast".into())),
    ] {
        assert!(check_selection(&selection).is_err());
    }
    let mut input = options();
    input.args.push("--approval-mode=yolo".into());
    assert!(validate(&input).is_err());
    assert!(check_response(&json!({"modes":{"currentModeId":"unknown"}})).is_err());
    assert!(
        check_response(&json!({"configOptions":[{"category":"mode","currentValue":"auto"}]}))
            .is_err()
    );
}

#[tokio::test]
async fn gemini_launches_a_listed_model_and_limits_approvals_to_its_live_session() {
    let mut open = options();
    open.selection.model = Some("gemini-flash".into());
    let (result, mut wire, outputs, mut session) = exchange(open, async |wire| {
        assert_eq!(initialize(wire).await["method"], "session/new");
        send(
            wire,
            json!({"id":2,"result":{"sessionId":"s1","modes":{"currentModeId":"default"},
            "models":{"availableModels":[{"modelId":"gemini-flash"}]}}}),
        )
        .await;
        let selection = receive(wire).await;
        assert_eq!(selection["method"], "session/set_model");
        assert_eq!(
            selection["params"],
            json!({"sessionId":"s1","modelId":"gemini-flash"})
        );
        send(wire, json!({"id":3,"result":{}})).await;
    })
    .await;
    result.unwrap();
    let prompt = receive(&mut wire).await;
    assert_eq!(prompt["method"], "session/prompt");
    assert_eq!(
        prompt["params"]["prompt"][0]["text"],
        "Private instructions\n\n"
    );
    assert_eq!(prompt["params"]["prompt"][1]["text"], "hello");
    assert!(session.live_capabilities().tools.accepts_images);
    assert!(session.live_capabilities().tools.supports_mcp_tools);
    assert!(session
        .set_mode(RuntimePolicy::of(MistyMode::FullAccess, true))
        .await
        .is_err());
    for (session, kind) in [("other", "allow_once"), ("s1", "unknown")] {
        send(&mut wire,json!({"id":"p1","method":"session/request_permission","params":{
            "sessionId":session,"toolCall":{"kind":"execute"},"options":[{"kind":kind,"optionId":"1"}]
        }})).await;
        assert_eq!(
            receive(&mut wire).await["error"]["code"],
            rpc::INVALID_REQUEST
        );
    }
    send(
        &mut wire,
        json!({"id":prompt["id"],"result":{"stopReason":"end_turn"}}),
    )
    .await;
    assert_eq!(terminal(outputs).await, TerminalOutcome::Completed);
}

#[tokio::test]
async fn gemini_resumes_exact_id_ignores_replay_and_censors_rate_limit_errors() {
    let mut open = options();
    open.resume = Some(NativeSession {
        session_id: "saved-id".into(),
        ..Default::default()
    });
    let (result, mut wire, outputs, session) =
        exchange(open, async |wire| {
            let request = initialize(wire).await;
            assert_eq!(request["method"], "session/load");
            assert_eq!(request["params"]["sessionId"], "saved-id");
            send(wire,json!({"method":"session/update","params":{"sessionId":"saved-id","update":{
            "sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"old history"}
        }}})).await;
            send(wire, json!({"id":2,"result":{}})).await;
        })
        .await;
    result.unwrap();
    assert_eq!(session.native_session().as_deref(), Some("saved-id"));
    let prompt = receive(&mut wire).await;
    assert_eq!(prompt["params"]["sessionId"], "saved-id");
    send(
        &mut wire,
        json!({"id":prompt["id"],"error":{"code":429,"message":"private token"}}),
    )
    .await;
    let TerminalOutcome::Failed { failure } = terminal(outputs).await else {
        panic!("expected a rate limit")
    };
    assert_eq!(failure.class, FailureClass::UsageLimit);
    assert_eq!(failure.message, RATE_LIMIT);
}

#[tokio::test]
async fn gemini_refuses_missing_connector_model_and_failed_load_without_retry() {
    let (result, ..) = exchange(options(), async |wire| {
        send(wire, json!({"id":1,"result":{"agentCapabilities":{}}})).await;
    })
    .await;
    assert!(result.unwrap_err().to_string().contains("MCP"));
    let mut open = options();
    open.selection.model = Some("unavailable".into());
    let (result, ..) = exchange(open, async |wire| {
        initialize(wire).await;
        send(wire, json!({"id":2,"result":{"sessionId":"abc"}})).await;
    })
    .await;
    assert!(result.unwrap_err().to_string().contains(MODEL));
    let mut open = options();
    open.resume = Some(NativeSession {
        session_id: "saved-id".into(),
        ..Default::default()
    });
    let (result, ..) = exchange(open, async |wire| {
        assert_eq!(initialize(wire).await["method"], "session/load");
        send(
            wire,
            json!({"id":2,"error":{"code":401,"message":"private token"}}),
        )
        .await;
    })
    .await;
    let error = result.unwrap_err().to_string();
    assert!(error.contains(SIGN_IN));
    assert!(!error.contains("private token"));
}

#[tokio::test]
async fn gemini_manual_sign_in_does_not_accept_acp_as_an_authorization_code() {
    let (result, ..) = exchange(options(), async |wire| {
        wire.get_mut()
            .write_all(b"https://accounts.google.com/o/oauth2/v2/auth?state=private\n")
            .await
            .unwrap();
    })
    .await;
    let error = result.unwrap_err().to_string();
    assert!(error.contains(SIGN_IN));
    assert!(!error.contains("private"));
}
