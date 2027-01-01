use std::io;
use std::path::PathBuf;

use tokio::io::{duplex, DuplexStream};
use tokio::sync::{mpsc, Notify};

use super::*;
use crate::engine::gate::{Gate, GateAsk, GateVerdict};
use crate::engine::harness::{RuntimePolicy, Selection};
use crate::engine::items::InputIntent;
use crate::engine::modes::MistyMode;
use crate::engine::transport::{CommandSpec, Spawned};

const TOKEN: &str = "Bearer run-token-1";

struct Ask;

impl Gate for Ask {
    fn decide(&self, _: GateAsk) -> BoxFuture<'static, GateVerdict> {
        Box::pin(async { GateVerdict::Ask })
    }
}

/// A program that runs until its input closes or it is killed.
struct Running(Arc<Notify>);

impl ProcessControl for Running {
    fn kill(&self) -> BoxFuture<'static, ()> {
        self.0.notify_one();
        Box::pin(async {})
    }

    fn wait(&self) -> BoxFuture<'static, Option<i32>> {
        Box::pin(async { Some(0) })
    }
}

type Started = (CommandSpec, DuplexStream, DuplexStream);

struct Pipe(mpsc::UnboundedSender<Started>);

impl Spawner for Pipe {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let (stdin, reads) = duplex(8192);
        let (stdout, writes) = duplex(8192);
        self.0.send((spec, reads, writes)).unwrap();
        Box::pin(async move {
            Ok(Spawned {
                stdin: Box::new(stdin),
                stdout: Box::new(stdout),
                control: Arc::new(Running(Arc::default())),
            })
        })
    }
}

fn session(mcp: Value) -> (ClaudeSession, mpsc::UnboundedReceiver<Started>) {
    let (sender, started) = mpsc::unbounded_channel();
    let session = ClaudeAdapter::new(Arc::new(Pipe(sender)), Arc::new(Ask)).open(
        OpenSession {
            thread: "thread".into(),
            folder: "/workspace".into(),
            extra_dirs: Vec::new(),
            binary: "/tools/claude".into(),
            env: Vec::new(),
            resume: None,
            selection: Selection::default(),
            policy: RuntimePolicy::of(MistyMode::Supervised, false),
            mcp,
            system: None,
            budget_usd: None,
            args: Vec::new(),
        },
        Arc::new(|_| {}),
    );
    (session, started)
}

fn hello(turn: &str) -> TurnInput {
    TurnInput {
        turn: turn.into(),
        text: "hello".into(),
        attachments: Vec::new(),
        sender: "person".into(),
        intent: InputIntent::TurnStart,
    }
}

fn config_of(spec: &CommandSpec) -> Option<PathBuf> {
    let args = spec.args_text();
    let at = args.iter().position(|arg| arg == "--mcp-config")?;
    Some(PathBuf::from(&args[at + 1]))
}

#[allow(
    clippy::disallowed_methods,
    reason = "checks the file Misty wrote for the program"
)]
#[tokio::test]
async fn the_token_for_misty_s_tools_is_in_a_file_and_never_an_argument() {
    let servers = json!({ "misty": {
        "type": "http",
        "url": "http://127.0.0.1:1/mcp",
        "headers": { "Authorization": TOKEN },
    } });
    let (mut session, mut started) = session(servers.clone());
    session.start_turn(hello("turn-1")).await.unwrap();
    let (spec, _reads, writes) = started.recv().await.unwrap();
    assert!(spec
        .args_text()
        .iter()
        .all(|arg| !arg.contains("run-token")));
    let config = config_of(&spec).unwrap();
    let written: Value = serde_json::from_slice(&std::fs::read(&config).unwrap()).unwrap();
    assert_eq!(written, json!({ "mcpServers": servers }));

    drop(writes);
    while session.running().await {
        tokio::task::yield_now().await;
    }
    assert!(!config.exists());

    // The next message starts it again, with a file of its own.
    let mut second = session.clone();
    second.start_turn(hello("turn-2")).await.unwrap();
    let (spec, _reads, _writes) = started.recv().await.unwrap();
    let again = config_of(&spec).unwrap();
    assert!(again.is_file() && again != config);
}

#[tokio::test]
async fn a_run_without_servers_gets_no_config() {
    let (mut session, mut started) = session(Value::Null);
    session.start_turn(hello("turn-1")).await.unwrap();
    assert!(config_of(&started.recv().await.unwrap().0).is_none());
}
